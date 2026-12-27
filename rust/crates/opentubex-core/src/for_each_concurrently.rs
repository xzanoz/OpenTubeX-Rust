//! Grouped bounded concurrency, ported from
//! `src/renderer/helpers/forEachConcurrently.js`.
//!
//! JavaScript runs the tasks as promises on one thread; here each group
//! worker is a scoped thread and the overall limit is a counting semaphore
//! whose slots are handed on to the next waiting value, in the order they
//! asked. Workers are started one at a time, each registering its first
//! attempt to take a slot before the next starts, so the values that start
//! first are the ones JavaScript would start first. Aborting is an
//! [`AbortSignal`] the caller flips, as with the original's `AbortSignal`:
//! values not yet started never run, values already running finish.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// The abort half of the pair, shared with the caller.
#[derive(Debug, Clone, Default)]
pub struct AbortSignal {
    aborted: Arc<AtomicBool>,
}

impl AbortSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
    }

    pub fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }
}

struct Semaphore {
    state: Mutex<SemaphoreState>,
    changed: Condvar,
    limit: usize,
}

#[derive(Default)]
struct SemaphoreState {
    active: usize,
    waiting: VecDeque<u64>,
    next_ticket: u64,
    granted: VecDeque<u64>,
}

impl Semaphore {
    fn acquire(&self, registered: &dyn Fn()) {
        let mut state = self.state.lock().unwrap();
        if state.active < self.limit && state.waiting.is_empty() && state.granted.is_empty() {
            state.active += 1;
            drop(state);
            registered();
            return;
        }
        let ticket = state.next_ticket;
        state.next_ticket += 1;
        state.waiting.push_back(ticket);
        registered();
        while !state.granted.contains(&ticket) {
            state = self.changed.wait(state).unwrap();
        }
        state.granted.retain(|granted| *granted != ticket);
        // The released slot was handed straight to this waiter, so the
        // active count does not change.
    }

    // Hands the slot on to the next waiting value, in the order they asked.
    fn release(&self) {
        let mut state = self.state.lock().unwrap();
        match state.waiting.pop_front() {
            Some(ticket) => {
                state.granted.push_back(ticket);
                self.changed.notify_all();
            }
            None => state.active -= 1,
        }
    }
}

/// Runs the task for every value until the signal aborts, at most `limit`
/// at a time, and at most `per_group` at a time for the values of one
/// group, so that a slow group, such as an unresponsive server, holds up
/// only its own values.
///
/// Groups keep the order their first value appears in, and each group's
/// values run in their original order. A `per_group` of zero runs nothing,
/// as in JavaScript; a `limit` of zero waits forever, also as there.
pub fn for_each_concurrently<T, G, F>(
    values: &[T],
    signal: &AbortSignal,
    task: F,
    limit: usize,
    per_group: usize,
    group: G,
) where
    T: Sync,
    G: Fn(&T) -> String,
    F: Fn(&T) + Sync,
{
    let mut groups: Vec<(String, Vec<&T>)> = Vec::new();
    for value in values {
        let key = group(value);
        match groups.iter_mut().find(|(name, _)| *name == key) {
            Some((_, members)) => members.push(value),
            None => groups.push((key, vec![value])),
        }
    }

    let semaphore = Semaphore {
        state: Mutex::new(SemaphoreState::default()),
        changed: Condvar::new(),
        limit,
    };
    // Workers register once, when they first ask for a slot or find there
    // is nothing to ask for, so the spawner can start them in order.
    let registered = Mutex::new(0usize);
    let registered_changed = Condvar::new();
    let mut started = 0usize;

    let nexts: Vec<AtomicUsize> = groups.iter().map(|_| AtomicUsize::new(0)).collect();
    std::thread::scope(|scope| {
        for ((_, members), next) in groups.iter().zip(&nexts) {
            for _ in 0..per_group.min(members.len()) {
                let semaphore = &semaphore;
                let registered = &registered;
                let registered_changed = &registered_changed;
                let task = &task;
                scope.spawn(move || {
                    let once = AtomicBool::new(false);
                    let register = || {
                        if !once.swap(true, Ordering::SeqCst) {
                            *registered.lock().unwrap() += 1;
                            registered_changed.notify_all();
                        }
                    };
                    loop {
                        if signal.is_aborted() {
                            register();
                            return;
                        }
                        let index = next.fetch_add(1, Ordering::SeqCst);
                        if index >= members.len() {
                            register();
                            return;
                        }
                        semaphore.acquire(&register);
                        if !signal.is_aborted() {
                            task(members[index]);
                        }
                        semaphore.release();
                    }
                });
                started += 1;
                let mut count = registered.lock().unwrap();
                while *count < started {
                    count = registered_changed.wait(count).unwrap();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::mpsc;

    /// Tasks that finish when the test answers them, by value.
    struct Controlled {
        started: Mutex<Vec<String>>,
        pending: Mutex<HashMap<String, mpsc::Sender<()>>>,
    }

    impl Controlled {
        fn task(&self, value: &str) {
            let (sender, receiver) = mpsc::channel();
            self.pending
                .lock()
                .unwrap()
                .insert(value.to_owned(), sender);
            self.started.lock().unwrap().push(value.to_owned());
            receiver.recv().unwrap();
        }

        fn finish(&self, value: &str) {
            self.pending
                .lock()
                .unwrap()
                .remove(value)
                .unwrap()
                .send(())
                .unwrap();
        }

        fn started(&self) -> Vec<String> {
            self.started.lock().unwrap().clone()
        }

        fn pending(&self) -> Vec<String> {
            self.pending.lock().unwrap().keys().cloned().collect()
        }
    }

    fn settle() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // A fixed settle is not enough on a loaded runner: if the
    // assert below panics inside the scope, the scope joins the
    // worker thread, whose controlled tasks block forever, and
    // the whole test job hangs until its timeout. Wait for the
    // started count instead, with a generous deadline.
    fn wait_for_started(controlled: &Controlled, count: usize) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while controlled.started().len() < count {
            assert!(
                std::time::Instant::now() < deadline,
                "only {:?} started, wanted {count}",
                controlled.started()
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        settle();
    }

    fn sorted(mut values: Vec<String>) -> Vec<String> {
        values.sort();
        values
    }

    #[test]
    fn keeps_loading_other_servers_while_one_server_stalls() {
        let values: Vec<String> = [
            "stuck/1", "stuck/2", "stuck/3", "stuck/4", "stuck/5", "fast/1", "fast/2", "other/1",
        ]
        .iter()
        .map(|value| value.to_string())
        .collect();
        let controlled = Controlled {
            started: Mutex::new(Vec::new()),
            pending: Mutex::new(HashMap::new()),
        };
        let signal = AbortSignal::new();
        std::thread::scope(|scope| {
            let done = scope.spawn(|| {
                for_each_concurrently(
                    &values,
                    &signal,
                    |value| controlled.task(value),
                    6,
                    2,
                    |value| value.split('/').next().unwrap().to_string(),
                )
            });
            wait_for_started(&controlled, 5);
            // Two from each server, within the overall limit
            assert_eq!(
                sorted(controlled.started()),
                ["fast/1", "fast/2", "other/1", "stuck/1", "stuck/2"]
            );

            // The stalled server's values wait for its own slots, not for
            // the other servers
            controlled.finish("fast/1");
            controlled.finish("other/1");
            settle();
            assert_eq!(controlled.started().len(), 5);
            controlled.finish("stuck/1");
            wait_for_started(&controlled, 6);
            assert_eq!(controlled.started()[5..], ["stuck/3"]);

            for value in ["fast/2", "stuck/2", "stuck/3"] {
                controlled.finish(value);
            }
            settle();
            for value in ["stuck/4", "stuck/5"] {
                controlled.finish(value);
            }
            done.join().unwrap();
            assert_eq!(sorted(controlled.started()), sorted(values.clone()));
        });
    }

    #[test]
    fn runs_no_more_than_the_overall_limit_and_stops_when_aborted() {
        let values: Vec<String> = (0..6).map(|index| format!("server-{index}/1")).collect();
        let controlled = Controlled {
            started: Mutex::new(Vec::new()),
            pending: Mutex::new(HashMap::new()),
        };
        let signal = AbortSignal::new();
        std::thread::scope(|scope| {
            let done = scope.spawn(|| {
                for_each_concurrently(
                    &values,
                    &signal,
                    |value| controlled.task(value),
                    2,
                    4,
                    |value| value.split('/').next().unwrap().to_string(),
                )
            });
            wait_for_started(&controlled, 2);
            assert_eq!(controlled.started(), ["server-0/1", "server-1/1"]);

            controlled.finish("server-0/1");
            wait_for_started(&controlled, 3);
            assert_eq!(
                controlled.started(),
                ["server-0/1", "server-1/1", "server-2/1"]
            );

            signal.abort();
            for value in controlled.pending() {
                controlled.finish(&value);
            }
            done.join().unwrap();
            assert_eq!(controlled.started().len(), 3);
        });
    }
}
