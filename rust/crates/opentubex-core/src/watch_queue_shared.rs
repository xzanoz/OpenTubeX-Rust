//! Port of `src/main/watchQueue.js`: the shared (all-windows) watch
//! queue and its per-profile scoped file queues.
//!
//! Caller boundary: the serial queue that orders requests, the queue
//! mutations themselves (`src/watchQueue.js`, ported in
//! `watch_queue.rs`), JSON state reading, atomic file writing, path
//! joining on the host platform, and file removal stay with the
//! caller. Items are caller-owned values; the change check compares
//! them with `PartialEq`, where JavaScript compares object identity
//! (`!==`), so the caller passes values whose equality means "the
//! same queued item" (for example their queue item IDs beside the
//! payload). There is no JavaScript unit test for this module; the
//! tests below come from the source branches.

/// Mutations after which the queue is persisted, imported from
/// `src/watchQueue.js` in the original and duplicated here so this
/// file stands alone.
pub const PERSISTED_MUTATIONS: [&str; 6] = [
    "addVideoToWatchQueue",
    "addVideosToWatchQueue",
    "removeVideoFromWatchQueue",
    "moveVideoInWatchQueue",
    "clearWatchQueue",
    "removeYtDlpDownload",
];

/// Whether a request type persists. A missing `type` (the empty
/// request used to wait for pending writes) never does.
pub fn is_persisted_mutation(request_type: Option<&str>) -> bool {
    request_type.is_some_and(|name| PERSISTED_MUTATIONS.contains(&name))
}

/// One queue reply: the current items in order and the revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchQueueSnapshot<T> {
    pub items: Vec<T>,
    pub revision: u64,
}

/// The result of applying one request. `write_failed` mirrors the
/// original catching the storage error, warning, and rolling the
/// items back while keeping the already-incremented revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyOutcome<T> {
    pub snapshot: WatchQueueSnapshot<T>,
    pub write_failed: bool,
}

/// `createSharedWatchQueue`: one queue shared by every window, with
/// requests applied in order by the caller's serial queue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedWatchQueue<T> {
    /// `None` until the first request restores the stored items.
    items: Option<Vec<T>>,
    revision: u64,
}

impl<T: Clone + PartialEq> SharedWatchQueue<T> {
    pub fn new() -> Self {
        Self {
            items: None,
            revision: 0,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_restored(&self) -> bool {
        self.items.is_some()
    }

    /// Apply one request. `restore` runs only on the first request,
    /// whatever its type; `mutate` runs only for a persisted
    /// mutation; `write` runs only when the mutation actually
    /// changed the item order, so a repeated shared event from
    /// another window neither writes nor bumps the revision.
    pub fn apply<E>(
        &mut self,
        request_type: Option<&str>,
        restore: impl FnOnce() -> Vec<T>,
        mutate: impl FnOnce(&mut Vec<T>),
        write: impl FnOnce(&[T]) -> Result<(), E>,
    ) -> ApplyOutcome<T> {
        let items = self.items.get_or_insert_with(restore);
        let mut write_failed = false;
        if is_persisted_mutation(request_type) {
            // Mutations only add, remove, and reorder items and never
            // edit one, so the previous order is enough to detect
            // changes and roll them back.
            let previous = items.clone();
            mutate(items);
            if items_changed(&previous, items) {
                self.revision += 1;
                if write(items).is_err() {
                    *items = previous;
                    write_failed = true;
                }
            }
        }
        ApplyOutcome {
            snapshot: WatchQueueSnapshot {
                items: items.clone(),
                revision: self.revision,
            },
            write_failed,
        }
    }
}

/// Whether two item orders differ in length or in any position.
pub fn items_changed<T: PartialEq>(previous: &[T], current: &[T]) -> bool {
    previous.len() != current.len()
        || previous
            .iter()
            .zip(current)
            .any(|(before, after)| before != after)
}

/// The file name for one scope inside `directory`: the shared queue
/// is `watch-queue.json`, a separate profile is
/// `<prefix>-watch-queue.json`. The prefix is only asked for a
/// named scope. Joining follows `path.join` for the common cases;
/// the caller may still join with its platform rules instead.
pub fn scoped_filename(
    directory: &str,
    scope: Option<&str>,
    scope_file_prefix: impl FnOnce(&str) -> String,
) -> String {
    let name = match scope {
        None => "watch-queue.json".to_string(),
        Some(scope) => format!("{}-watch-queue.json", scope_file_prefix(scope)),
    };
    if directory.is_empty() {
        name
    } else if directory.ends_with('/') {
        format!("{directory}{name}")
    } else {
        format!("{directory}/{name}")
    }
}

/// The registry behind `createScopedFileWatchQueues`: one queue per
/// scope, created on first use, in creation order. `None` is the
/// shared queue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopedQueues {
    scopes: Vec<Option<String>>,
}

impl ScopedQueues {
    pub fn new() -> Self {
        Self { scopes: Vec::new() }
    }

    /// The index of `scope`'s queue, creating it on first use.
    /// Returns the index and whether it was just created, which is
    /// when the caller builds the file queue for it.
    pub fn queue(&mut self, scope: Option<&str>) -> (usize, bool) {
        let scope = scope.map(str::to_string);
        match self.scopes.iter().position(|known| *known == scope) {
            Some(index) => (index, false),
            None => {
                self.scopes.push(scope);
                (self.scopes.len() - 1, true)
            }
        }
    }

    pub fn scopes(&self) -> &[Option<String>] {
        &self.scopes
    }

    /// The scopes `settled()` sends an empty request to, in order:
    /// the shared queue first (created if needed), then every queue
    /// in creation order, which includes the shared queue again.
    /// The original really does ask it twice.
    pub fn settled_call_order(&mut self) -> Vec<Option<String>> {
        self.queue(None);
        let mut order = vec![None];
        order.extend(self.scopes.iter().cloned());
        order
    }

    /// Forget one scope: drop its queue if it has one and report
    /// whether it did. The caller waits for that queue's pending
    /// writes (an empty request) and then removes the scope's file
    /// with `force`, whether or not a queue existed.
    pub fn forget(&mut self, scope: &str) -> bool {
        let scope = Some(scope.to_string());
        match self.scopes.iter().position(|known| *known == scope) {
            Some(index) => {
                self.scopes.remove(index);
                true
            }
            None => false,
        }
    }
}

/// `createFileWatchQueue`'s read: a missing or corrupt state file
/// starts empty instead of retrying the read on every request.
pub fn restored_items<T>(stored: Option<Vec<T>>) -> Vec<T> {
    stored.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn queue_with(items: Vec<&str>) -> SharedWatchQueue<&str> {
        let mut queue = SharedWatchQueue::new();
        queue.apply(None, || items, |_| {}, |_| Ok::<(), ()>(()));
        queue
    }

    #[test]
    fn first_request_restores_even_without_a_type() {
        let mut queue = SharedWatchQueue::new();
        assert!(!queue.is_restored());
        let outcome = queue.apply(
            None,
            || vec!["a", "b"],
            |_| panic!("no mutation for a typeless request"),
            |_| -> Result<(), ()> { panic!("no write for a typeless request") },
        );
        assert!(queue.is_restored());
        assert_eq!(outcome.snapshot.items, ["a", "b"]);
        assert_eq!(outcome.snapshot.revision, 0);
        assert!(!outcome.write_failed);
    }

    #[test]
    fn restore_runs_only_once() {
        let restores = Cell::new(0);
        let mut queue = SharedWatchQueue::new();
        for _ in 0..3 {
            queue.apply(
                Some("getWatchQueue"),
                || {
                    restores.set(restores.get() + 1);
                    vec!["a"]
                },
                |_| {},
                |_| Ok::<(), ()>(()),
            );
        }
        assert_eq!(restores.get(), 1);
    }

    #[test]
    fn persisted_mutations_are_the_six_from_the_source() {
        for name in PERSISTED_MUTATIONS {
            assert!(is_persisted_mutation(Some(name)), "{name}");
        }
        assert!(!is_persisted_mutation(None));
        assert!(!is_persisted_mutation(Some("")));
        assert!(!is_persisted_mutation(Some("restoreWatchQueue")));
        // The Set lookup is case sensitive.
        assert!(!is_persisted_mutation(Some("addvideotowatchqueue")));
    }

    #[test]
    fn a_change_bumps_the_revision_and_writes_the_new_order() {
        let mut queue = queue_with(vec!["a"]);
        let written = Cell::new(Vec::new());
        let outcome = queue.apply(
            Some("addVideoToWatchQueue"),
            || panic!("already restored"),
            |items| items.push("b"),
            |items| {
                written.set(items.to_vec());
                Ok::<(), ()>(())
            },
        );
        assert_eq!(written.take(), ["a", "b"]);
        assert_eq!(outcome.snapshot.items, ["a", "b"]);
        assert_eq!(outcome.snapshot.revision, 1);
    }

    #[test]
    fn an_unchanged_mutation_neither_writes_nor_bumps() {
        // Every window forwards shared events; only the first one
        // changes the queue.
        let mut queue = queue_with(vec!["a"]);
        let outcome = queue.apply(
            Some("removeYtDlpDownload"),
            Vec::new,
            |_| {},
            |_| -> Result<(), ()> { panic!("unchanged order must not write") },
        );
        assert_eq!(outcome.snapshot.revision, 0);
        assert_eq!(outcome.snapshot.items, ["a"]);
    }

    #[test]
    fn a_reorder_counts_as_a_change() {
        let mut queue = queue_with(vec!["a", "b"]);
        let outcome = queue.apply(
            Some("moveVideoInWatchQueue"),
            Vec::new,
            |items| items.reverse(),
            |_| Ok::<(), ()>(()),
        );
        assert_eq!(outcome.snapshot.items, ["b", "a"]);
        assert_eq!(outcome.snapshot.revision, 1);
    }

    #[test]
    fn a_failed_write_rolls_back_items_but_keeps_the_revision() {
        let mut queue = queue_with(vec!["a"]);
        let outcome = queue.apply(
            Some("clearWatchQueue"),
            Vec::new,
            |items| items.clear(),
            |_| Err::<(), _>("disk full"),
        );
        assert!(outcome.write_failed);
        assert_eq!(outcome.snapshot.items, ["a"]);
        // The increment happens before the write and is not undone.
        assert_eq!(outcome.snapshot.revision, 1);
        assert_eq!(queue.revision(), 1);
    }

    #[test]
    fn non_persisted_requests_never_mutate() {
        let mut queue = queue_with(vec!["a"]);
        let outcome = queue.apply(
            Some("somethingElse"),
            Vec::new,
            |_| panic!("unknown types are not applied"),
            |_| -> Result<(), ()> { panic!("unknown types are not written") },
        );
        assert_eq!(outcome.snapshot.items, ["a"]);
        assert_eq!(outcome.snapshot.revision, 0);
    }

    #[test]
    fn items_changed_compares_length_then_positions() {
        assert!(!items_changed::<&str>(&[], &[]));
        assert!(!items_changed(&["a"], &["a"]));
        assert!(items_changed(&["a"], &["a", "b"]));
        assert!(items_changed(&["a", "b"], &["a"]));
        assert!(items_changed(&["a", "b"], &["b", "a"]));
    }

    #[test]
    fn scoped_filenames() {
        let prefix = |scope: &str| format!("profile-{scope}");
        assert_eq!(
            scoped_filename("/data", None, prefix),
            "/data/watch-queue.json"
        );
        assert_eq!(
            scoped_filename("/data", Some("kids"), prefix),
            "/data/profile-kids-watch-queue.json"
        );
        assert_eq!(
            scoped_filename("/data/", None, prefix),
            "/data/watch-queue.json"
        );
        assert_eq!(scoped_filename("", None, prefix), "watch-queue.json");
        // An empty scope is still a named scope.
        assert_eq!(
            scoped_filename("/data", Some(""), |_| String::new()),
            "/data/-watch-queue.json"
        );
    }

    #[test]
    fn the_shared_scope_never_asks_for_a_prefix() {
        let name = scoped_filename("/data", None, |_| panic!("no prefix for null"));
        assert_eq!(name, "/data/watch-queue.json");
    }

    #[test]
    fn queues_are_created_once_per_scope_in_order() {
        let mut queues = ScopedQueues::new();
        assert_eq!(queues.queue(Some("kids")), (0, true));
        assert_eq!(queues.queue(None), (1, true));
        assert_eq!(queues.queue(Some("kids")), (0, false));
        assert_eq!(queues.queue(None), (1, false));
        assert_eq!(queues.scopes(), [Some("kids".to_string()), None].as_slice());
    }

    #[test]
    fn settled_asks_the_shared_queue_twice() {
        let mut queues = ScopedQueues::new();
        queues.queue(Some("kids"));
        // The shared queue does not exist yet; settled creates it,
        // then the values list includes it after "kids".
        assert_eq!(
            queues.settled_call_order(),
            [None, Some("kids".to_string()), None]
        );
        assert_eq!(
            queues.settled_call_order(),
            [None, Some("kids".to_string()), None]
        );
    }

    #[test]
    fn forget_drops_only_that_scope() {
        let mut queues = ScopedQueues::new();
        queues.queue(None);
        queues.queue(Some("kids"));
        assert!(queues.forget("kids"));
        assert!(!queues.forget("kids"));
        assert_eq!(queues.scopes(), [None].as_slice());
        // A forgotten scope is created afresh next time.
        assert_eq!(queues.queue(Some("kids")), (1, true));
    }

    #[test]
    fn a_missing_or_corrupt_file_starts_empty() {
        assert_eq!(restored_items::<&str>(None), Vec::<&str>::new());
        assert_eq!(restored_items(Some(vec!["a"])), ["a"]);
        assert_eq!(restored_items(Some(Vec::<&str>::new())), Vec::<&str>::new());
    }
}
