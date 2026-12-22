//! The pure decisions of the watch queue store module
//! (`src/renderer/store/modules/watch-queue.js`): where the queue
//! persists, which shared snapshots apply, and which queued
//! downloads get pruned.
//!
//! Caller boundary: the Vuex store, the shared queue itself
//! (Electron IPC or IndexedDB), `localStorage`, JSON parsing, the
//! queue mutations from `watchQueue.js`, and warning logs stay with
//! the caller. There is no JavaScript unit test for this module
//! (the watch-queue tests cover the shared queue logic), so the
//! tests below follow its rules. Preserved quirks: snapshots of
//! another profile's scope are ignored, local edits stay visible
//! until their transactions commit, and removals only reach the
//! queue shown at the time.

/// The `localStorage` key of the default profile's queue.
pub const STORAGE_KEY: &str = "opentubex-watch-queue";

/// Each separate profile has its own queue under its scope; the
/// default profile (no scope) uses the bare key.
pub fn storage_key(scope: Option<&str>) -> String {
    match scope {
        None => STORAGE_KEY.to_string(),
        Some(scope) => format!("{STORAGE_KEY}:{scope}"),
    }
}

/// Where the queue is shared between windows and tabs, when it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedQueue {
    /// Electron's `window.ftElectron.watchQueue`.
    Electron,
    /// The browser queue over IndexedDB.
    Browser,
    /// No shared queue: `localStorage` only (Capacitor, or no
    /// IndexedDB).
    None,
}

/// Picks the shared queue when the caller did not supply one.
pub fn shared_queue_choice(
    is_electron: bool,
    is_capacitor: bool,
    has_indexed_db: bool,
) -> SharedQueue {
    if is_electron {
        SharedQueue::Electron
    } else if !is_capacitor && has_indexed_db {
        SharedQueue::Browser
    } else {
        SharedQueue::None
    }
}

/// Whether a shared snapshot applies: other windows and tabs can
/// show another profile's queue, and only a newer revision (or a
/// settled reply to this window's own update) replaces the latest.
pub fn snapshot_applies(
    snapshot_scope: Option<&str>,
    scope: Option<&str>,
    snapshot_revision: i64,
    latest_revision: i64,
    settled: bool,
) -> bool {
    snapshot_scope == scope && (snapshot_revision > latest_revision || settled)
}

/// Whether applying a snapshot changes the shown queue, comparing
/// item IDs in order; an unchanged queue is not committed again, so
/// cards only update when their item itself is new.
pub fn queue_changed(current_ids: &[&str], next_ids: &[&str]) -> bool {
    current_ids != next_ids
}

/// The download IDs to prune from the queue: queued items whose
/// download no longer exists, once downloads have loaded. Each ID
/// is pruned once, in queue order.
pub fn removed_download_ids<'a>(
    downloads_loaded: bool,
    queued_download_ids: &[Option<&'a str>],
    existing_download_ids: &[&str],
) -> Vec<&'a str> {
    if !downloads_loaded {
        return Vec::new();
    }
    let mut removed: Vec<&str> = Vec::new();
    for id in queued_download_ids.iter().flatten() {
        if !existing_download_ids.contains(id) && !removed.contains(id) {
            removed.push(id);
        }
    }
    removed
}

/// Where an added video's queue item ID is read from for the shared
/// payload: the front when it plays next, else the end.
pub fn added_item_index(play_next: bool, queue_len: usize) -> Option<usize> {
    if queue_len == 0 {
        None
    } else if play_next {
        Some(0)
    } else {
        Some(queue_len - 1)
    }
}

/// Where the queue item IDs of a batch add start: the last
/// `added_count` items.
pub fn added_batch_start(queue_len: usize, added_count: usize) -> usize {
    queue_len.saturating_sub(added_count)
}

/// How a separate profile's queue is forgotten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgetScope {
    /// Electron deletes the queue file with the profile's other
    /// data, so nothing happens here.
    WithProfileData,
    /// The shared queue forgets the scope.
    Shared,
    /// The scope's `localStorage` key is removed.
    StorageKey,
}

pub fn forget_scope_action(is_electron: bool, has_shared_queue: bool) -> ForgetScope {
    if is_electron {
        ForgetScope::WithProfileData
    } else if has_shared_queue {
        ForgetScope::Shared
    } else {
        ForgetScope::StorageKey
    }
}

/// How a persisted mutation is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistAction {
    /// Not a persisted mutation: nothing is saved.
    Ignore,
    /// Sent to the shared queue as a request.
    SharedUpdate,
    /// The whole queue is written to `localStorage`.
    WriteStorage,
}

pub fn persist_action(is_persisted_mutation: bool, has_shared_queue: bool) -> PersistAction {
    if !is_persisted_mutation {
        PersistAction::Ignore
    } else if has_shared_queue {
        PersistAction::SharedUpdate
    } else {
        PersistAction::WriteStorage
    }
}

/// Switching scope is a no-op for the scope already shown; a real
/// switch clears the queue, the latest snapshot and the pending
/// requests, which keep their own scope.
pub fn scope_switch_needed(current: Option<&str>, next: Option<&str>) -> bool {
    current != next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_keys_carry_the_scope() {
        assert_eq!(storage_key(None), "opentubex-watch-queue");
        assert_eq!(storage_key(Some("p1")), "opentubex-watch-queue:p1");
    }

    #[test]
    fn shared_queue_choice_by_platform() {
        assert_eq!(
            shared_queue_choice(true, false, false),
            SharedQueue::Electron
        );
        assert_eq!(
            shared_queue_choice(false, false, true),
            SharedQueue::Browser
        );
        assert_eq!(shared_queue_choice(false, true, true), SharedQueue::None);
        assert_eq!(shared_queue_choice(false, false, false), SharedQueue::None);
    }

    #[test]
    fn snapshots_need_the_scope_and_a_newer_revision() {
        assert!(snapshot_applies(None, None, 2, 1, false));
        assert!(!snapshot_applies(Some("p1"), None, 2, 1, false));
        assert!(!snapshot_applies(None, None, 1, 1, false));
        assert!(snapshot_applies(None, None, 1, 1, true));
        assert!(queue_changed(&["a"], &["a", "b"]));
        assert!(!queue_changed(&["a"], &["a"]));
    }

    #[test]
    fn prunes_only_missing_downloads_once_loaded() {
        let queued = [Some("1"), None, Some("2"), Some("2"), Some("3")];
        assert_eq!(removed_download_ids(true, &queued, &["1", "3"]), ["2"]);
        assert!(removed_download_ids(false, &queued, &[]).is_empty());
    }

    #[test]
    fn added_item_positions() {
        assert_eq!(added_item_index(true, 3), Some(0));
        assert_eq!(added_item_index(false, 3), Some(2));
        assert_eq!(added_item_index(false, 0), None);
        assert_eq!(added_batch_start(5, 2), 3);
        assert_eq!(added_batch_start(1, 2), 0);
    }

    #[test]
    fn forget_and_persist_actions() {
        assert_eq!(
            forget_scope_action(true, true),
            ForgetScope::WithProfileData
        );
        assert_eq!(forget_scope_action(false, true), ForgetScope::Shared);
        assert_eq!(forget_scope_action(false, false), ForgetScope::StorageKey);
        assert_eq!(persist_action(false, true), PersistAction::Ignore);
        assert_eq!(persist_action(true, true), PersistAction::SharedUpdate);
        assert_eq!(persist_action(true, false), PersistAction::WriteStorage);
        assert!(scope_switch_needed(None, Some("p1")));
        assert!(!scope_switch_needed(Some("p1"), Some("p1")));
    }
}
