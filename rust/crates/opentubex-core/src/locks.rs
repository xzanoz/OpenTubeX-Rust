//! Port of `src/renderer/helpers/locks.js` (the local fallback used where
//! Web Locks are missing, as in the Apple TV app's runtime).
//! The unit test below mirrors `tests/unit/locks.test.mjs`.
//!
//! The JavaScript original queues promises; here the callback runs
//! synchronously on the calling thread, which waits its turn per lock name.

use std::collections::{HashMap, VecDeque};
use std::sync::{Condvar, Mutex};

/// Named locks shared by all callers, like the original's module-level map.
#[derive(Default)]
pub struct LocalLocks {
    queues: Mutex<HashMap<String, VecDeque<u64>>>,
    released: Condvar,
    next_ticket: Mutex<u64>,
}

impl LocalLocks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `callback` while holding the lock `name`. With `if_available`,
    /// returns `None` instead of running `callback` while other work holds
    /// or waits for the lock. The lock is released before the caller
    /// continues, even if `callback` panics, like Web Locks.
    pub fn with_lock<T>(
        &self,
        name: &str,
        if_available: bool,
        callback: impl FnOnce() -> T,
    ) -> Option<T> {
        let ticket = {
            let mut next = self.next_ticket.lock().unwrap();
            *next += 1;
            *next
        };
        {
            let mut queues = self.queues.lock().unwrap();
            let queue = queues.entry(name.to_owned()).or_default();
            if if_available && !queue.is_empty() {
                return None;
            }
            queue.push_back(ticket);
            while queues[name].front() != Some(&ticket) {
                queues = self.released.wait(queues).unwrap();
            }
        }
        // Released on drop, so a panicking callback still frees the lock.
        struct Release<'a> {
            locks: &'a LocalLocks,
            name: &'a str,
            ticket: u64,
        }
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                let mut queues = self.locks.queues.lock().unwrap();
                if let Some(queue) = queues.get_mut(self.name) {
                    queue.retain(|queued| *queued != self.ticket);
                    if queue.is_empty() {
                        queues.remove(self.name);
                    }
                }
                self.locks.released.notify_all();
            }
        }
        let _release = Release {
            locks: self,
            name,
            ticket,
        };
        Some(callback())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier, Mutex as StdMutex};

    #[test]
    fn work_takes_turns_per_lock_and_if_available_skips_while_held() {
        let locks = Arc::new(LocalLocks::new());
        let order = Arc::new(StdMutex::new(Vec::new()));
        let started = Arc::new(Barrier::new(2));
        let finish = Arc::new(Barrier::new(2));

        let first = {
            let (locks, order, started, finish) = (
                locks.clone(),
                order.clone(),
                started.clone(),
                finish.clone(),
            );
            std::thread::spawn(move || {
                locks.with_lock("test", false, || {
                    order.lock().unwrap().push("first");
                    started.wait();
                    finish.wait();
                    Err::<(), _>("failed")
                })
            })
        };
        started.wait();
        let waiting = {
            let (locks, order) = (locks.clone(), order.clone());
            std::thread::spawn(move || {
                locks.with_lock("test", false, || order.lock().unwrap().push("second"))
            })
        };
        // Other locks are independent, and if-available work skips.
        assert_eq!(
            locks.with_lock("test-other", false, || "other"),
            Some("other")
        );
        assert_eq!(
            locks.with_lock("test", true, || order.lock().unwrap().push("skipped")),
            None
        );

        finish.wait();
        // A failure releases the lock.
        assert_eq!(first.join().unwrap(), Some(Err("failed")));
        waiting.join().unwrap();
        assert_eq!(locks.with_lock("test", true, || "free"), Some("free"));
        assert_eq!(*order.lock().unwrap(), ["first", "second"]);
        // The lock is free as soon as its work ends, as with Web Locks.
        let next = locks
            .with_lock("test", false, || "held")
            .map(|_| locks.with_lock("test", true, || "next"));
        assert_eq!(next, Some(Some("next")));
    }
}
