//! Port of `src/renderer/helpers/browserWatchQueue.js`.
//!
//! Caller boundary: IndexedDB and the `BroadcastChannel` stay with the
//! caller, which opens the database, runs the transaction in the mode
//! named here, applies the watch-queue mutation (`src/watchQueue.js`) to
//! the items, stores the snapshot when told to, and broadcasts it after
//! the transaction completes. Each separate profile has its own queue,
//! keyed by its scope.

pub const CHANNEL_NAME: &str = "opentubex-watch-queue";
pub const DATABASE_NAME: &str = "opentubex-watch-queue";
pub const DATABASE_VERSION: u32 = 1;
pub const STORE_NAME: &str = "state";

/// `PERSISTED_MUTATIONS` from `src/watchQueue.js`: the mutations that
/// change the stored queue, and so take a write transaction and a
/// broadcast.
pub const PERSISTED_MUTATIONS: &[&str] = &[
    "addVideoToWatchQueue",
    "addVideosToWatchQueue",
    "removeVideoFromWatchQueue",
    "moveVideoInWatchQueue",
    "clearWatchQueue",
    "removeYtDlpDownload",
];

pub fn is_persisted_mutation(request_type: &str) -> bool {
    PERSISTED_MUTATIONS.contains(&request_type)
}

/// The record key of a scope's queue; the main profile's is plain `queue`.
pub fn queue_key(scope: Option<&str>) -> String {
    match scope {
        None => "queue".to_string(),
        Some(scope) => format!("queue:{scope}"),
    }
}

/// The IndexedDB transaction mode for a request.
pub fn transaction_mode(changes_queue: bool) -> &'static str {
    if changes_queue {
        "readwrite"
    } else {
        "readonly"
    }
}

/// A stored queue snapshot, with the scope it was read for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchQueueSnapshot<T> {
    pub revision: u64,
    pub items: Vec<T>,
    pub scope: Option<String>,
}

/// What one `update` call does with the snapshot it read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchQueueUpdate<T> {
    pub snapshot: WatchQueueSnapshot<T>,
    /// Store the snapshot back under [`queue_key`] in the transaction.
    pub store: bool,
    /// Broadcast the snapshot once the transaction completes.
    pub broadcast: bool,
}

/// Applies one update to the record the caller read (`None` when the store
/// held none yet). `mutate` is the caller's watch-queue mutation, run on
/// the items only when the request changes the queue; the revision then
/// advances by one, as in the original.
pub fn apply_watch_queue_update<T>(
    stored: Option<(u64, Vec<T>)>,
    request_type: &str,
    scope: Option<&str>,
    mutate: impl FnOnce(&mut Vec<T>),
) -> WatchQueueUpdate<T> {
    let changes_queue = is_persisted_mutation(request_type);
    let (mut revision, mut items) = stored.unwrap_or((0, Vec::new()));
    if changes_queue {
        mutate(&mut items);
        revision += 1;
    }
    WatchQueueUpdate {
        snapshot: WatchQueueSnapshot {
            revision,
            items,
            scope: scope.map(str::to_string),
        },
        store: changes_queue,
        broadcast: changes_queue,
    }
}

/// The warning the caller logs when broadcasting the snapshot fails.
pub const BROADCAST_FAILURE_WARNING: &str = "Could not broadcast the watch queue";

/// What `forget` deletes: the scope's record, in a write transaction.
pub fn forget_plan(scope: Option<&str>) -> (String, &'static str) {
    (queue_key(scope), transaction_mode(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_scoped_per_profile() {
        assert_eq!(queue_key(None), "queue");
        assert_eq!(queue_key(Some("kids")), "queue:kids");
        assert_eq!(
            forget_plan(Some("kids")),
            ("queue:kids".to_string(), "readwrite")
        );
    }

    #[test]
    fn persisted_mutations_take_write_transactions() {
        for mutation in PERSISTED_MUTATIONS {
            assert!(is_persisted_mutation(mutation));
        }
        assert!(!is_persisted_mutation("setWatchQueue"));
        assert_eq!(transaction_mode(true), "readwrite");
        assert_eq!(transaction_mode(false), "readonly");
    }

    #[test]
    fn changing_update_mutates_bumps_revision_stores_and_broadcasts() {
        let update = apply_watch_queue_update(
            Some((3, vec!["a"])),
            "addVideoToWatchQueue",
            Some("kids"),
            |items| items.push("b"),
        );
        assert_eq!(update.snapshot.revision, 4);
        assert_eq!(update.snapshot.items, vec!["a", "b"]);
        assert_eq!(update.snapshot.scope.as_deref(), Some("kids"));
        assert!(update.store && update.broadcast);
    }

    #[test]
    fn read_only_update_leaves_the_stored_queue_alone() {
        let update = apply_watch_queue_update(
            Some((3, vec!["a"])),
            "setWatchQueue",
            None,
            |items: &mut Vec<&str>| items.push("b"),
        );
        assert_eq!(update.snapshot.revision, 3);
        assert_eq!(update.snapshot.items, vec!["a"]);
        assert_eq!(update.snapshot.scope, None);
        assert!(!update.store && !update.broadcast);
    }

    #[test]
    fn missing_record_starts_from_an_empty_queue() {
        let update = apply_watch_queue_update(None, "clearWatchQueue", None, |_: &mut Vec<()>| {});
        assert_eq!(update.snapshot.revision, 1);
        assert!(update.snapshot.items.is_empty());
    }
}
