//! Datastore request tracking, ported from `src/main/datastoreRequests.js`.
//!
//! Tracks datastore requests while they run. A request can take several
//! queued steps, so waiting for a single datastore queue is not enough.
//! JavaScript tracks the request promises themselves; here the caller
//! registers a request with [`DatastoreRequestTracker::track`] and
//! reports it finished, successfully or not, with
//! [`DatastoreRequestTracker::finish`].

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex};

/// One tracked request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DatastoreRequestId(u64);

#[derive(Default)]
struct Inner {
    pending: HashSet<DatastoreRequestId>,
    next_id: u64,
}

/// Tracks running datastore requests; clones share the same set, as the
/// closures of one JavaScript tracker share theirs.
#[derive(Clone, Default)]
pub struct DatastoreRequestTracker {
    inner: Arc<(Mutex<Inner>, Condvar)>,
}

impl DatastoreRequestTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a request that is about to run.
    pub fn track(&self) -> DatastoreRequestId {
        let mut inner = self.inner.0.lock().unwrap();
        let id = DatastoreRequestId(inner.next_id);
        inner.next_id += 1;
        inner.pending.insert(id);
        id
    }

    /// Marks a tracked request finished, whether it succeeded or failed.
    pub fn finish(&self, id: DatastoreRequestId) {
        let mut inner = self.inner.0.lock().unwrap();
        inner.pending.remove(&id);
        self.inner.1.notify_all();
    }

    /// Blocks until every request that already started has finished.
    /// Requests started after this call are not waited for, matching
    /// `Promise.allSettled(pending)` over the set as it then stood.
    pub fn settled(&self) {
        let mut inner = self.inner.0.lock().unwrap();
        let waiting: Vec<DatastoreRequestId> = inner.pending.iter().copied().collect();
        while waiting.iter().any(|id| inner.pending.contains(id)) {
            inner = self.inner.1.wait(inner).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn waits_for_every_request_that_already_started_including_failed_ones() {
        let tracker = DatastoreRequestTracker::new();
        let write = tracker.track();
        let failed = tracker.track();
        // The failed request is finished, so it is not waited for.
        tracker.finish(failed);

        let (done, settled) = mpsc::channel::<()>();
        let waiting_tracker = tracker.clone();
        let waiting = std::thread::spawn(move || {
            waiting_tracker.settled();
            let _ = done.send(());
        });
        assert!(settled
            .recv_timeout(std::time::Duration::from_millis(100))
            .is_err());

        tracker.finish(write);
        settled.recv().unwrap();
        waiting.join().unwrap();

        // Requests that finished are not waited for again.
        tracker.settled();
    }

    #[test]
    fn does_not_wait_for_requests_started_after_the_call() {
        let tracker = DatastoreRequestTracker::new();
        let first = tracker.track();
        let (done, settled) = mpsc::channel::<()>();
        let waiting_tracker = tracker.clone();
        let waiting = std::thread::spawn(move || {
            waiting_tracker.settled();
            let _ = done.send(());
        });
        // Started after settled() took its snapshot; it stays pending
        // while settled() still returns once the first request finishes.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let later = tracker.track();
        tracker.finish(first);
        settled
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        waiting.join().unwrap();
        tracker.finish(later);
    }
}
