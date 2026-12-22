//! Comment-pin sync decisions and listener registry, ported from
//! `src/renderer/helpers/sync-comment-pins.js` (pure logic).
//!
//! Caller boundary: fetching and uploading pins, the datastore
//! handlers, normalizing and merging pin records
//! (`src/commentPins.js`), JSON serialization, and actually calling
//! listeners stay with the caller. Listeners are identified here by
//! caller-chosen IDs, mirroring the JavaScript `Set` of functions:
//! adding the same listener twice keeps one entry, and notification
//! order is insertion order. There is no JavaScript unit test for
//! this module itself (`tests/unit/comment-pins.test.mjs` covers the
//! merge in `src/commentPins.js`); the tests below follow the source
//! branches.

/// The two listener sets of the source module: notified after this
/// window saved pins, and notified with records sync or another
/// window changed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CommentPinListeners {
    saved: Vec<u64>,
    changed: Vec<u64>,
}

impl CommentPinListeners {
    pub fn new() -> Self {
        Self::default()
    }

    /// `onCommentPinsSaved`: registers a listener; registering the
    /// same one again is a no-op, as with a JavaScript `Set`.
    /// Returns whether it was newly added.
    pub fn on_saved(&mut self, listener: u64) -> bool {
        add_listener(&mut self.saved, listener)
    }

    /// The remover `onCommentPinsSaved` returns. Removing a listener
    /// that is not registered is a no-op.
    pub fn remove_saved(&mut self, listener: u64) -> bool {
        remove_listener(&mut self.saved, listener)
    }

    /// `onCommentPinsChanged`: registers a listener; registering the
    /// same one again is a no-op. Returns whether it was newly
    /// added.
    pub fn on_changed(&mut self, listener: u64) -> bool {
        add_listener(&mut self.changed, listener)
    }

    /// The remover `onCommentPinsChanged` returns.
    pub fn remove_changed(&mut self, listener: u64) -> bool {
        remove_listener(&mut self.changed, listener)
    }

    /// Listeners `emitCommentPinsSaved` calls, in registration order.
    pub fn saved_listeners(&self) -> &[u64] {
        &self.saved
    }

    /// Listeners `emitCommentPinsChanged` calls, in registration
    /// order; empty when there are no changed records, as the source
    /// returns before notifying anyone then.
    pub fn changed_listeners_for(&self, changed_records: usize) -> &[u64] {
        if changed_records == 0 {
            &[]
        } else {
            &self.changed
        }
    }
}

fn add_listener(listeners: &mut Vec<u64>, listener: u64) -> bool {
    if listeners.contains(&listener) {
        false
    } else {
        listeners.push(listener);
        true
    }
}

fn remove_listener(listeners: &mut Vec<u64>, listener: u64) -> bool {
    match listeners.iter().position(|other| *other == listener) {
        Some(index) => {
            listeners.remove(index);
            true
        }
        None => false,
    }
}

/// Whether the merged pins are uploaded: the source compares the
/// `JSON.stringify` of merged and remote, so any difference in the
/// serialized form, key order included, uploads. The caller passes
/// both serialized strings.
pub fn should_upload_merged_pins(merged_json: &str, remote_json: &str) -> bool {
    merged_json != remote_json
}

/// How many videos and posts have pins after a sync: the merged
/// states whose `commentIds` is non-empty. The caller passes one
/// comment count per merged state.
pub fn count_pinned_entries(comment_counts: &[usize]) -> usize {
    comment_counts.iter().filter(|count| **count > 0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listeners_register_once_in_insertion_order() {
        let mut listeners = CommentPinListeners::new();
        assert!(listeners.on_saved(1));
        assert!(listeners.on_saved(2));
        assert!(!listeners.on_saved(1));
        assert_eq!(listeners.saved_listeners(), [1, 2]);
    }

    #[test]
    fn removers_unregister_and_tolerate_unknown_listeners() {
        let mut listeners = CommentPinListeners::new();
        listeners.on_saved(1);
        listeners.on_saved(2);
        assert!(listeners.remove_saved(1));
        assert!(!listeners.remove_saved(1));
        assert!(!listeners.remove_saved(99));
        assert_eq!(listeners.saved_listeners(), [2]);
        // Re-registering after removal appends at the end.
        assert!(listeners.on_saved(1));
        assert_eq!(listeners.saved_listeners(), [2, 1]);
    }

    #[test]
    fn saved_and_changed_sets_are_independent() {
        let mut listeners = CommentPinListeners::new();
        listeners.on_saved(1);
        listeners.on_changed(1);
        assert!(listeners.remove_saved(1));
        assert_eq!(listeners.saved_listeners(), [] as [u64; 0]);
        assert_eq!(listeners.changed_listeners_for(1), [1]);
    }

    #[test]
    fn changed_notification_is_skipped_without_records() {
        let mut listeners = CommentPinListeners::new();
        listeners.on_changed(7);
        assert_eq!(listeners.changed_listeners_for(0), [] as [u64; 0]);
        assert_eq!(listeners.changed_listeners_for(3), [7]);
    }

    #[test]
    fn upload_only_when_serialized_merge_differs_from_remote() {
        assert!(!should_upload_merged_pins("{\"a\":1}", "{\"a\":1}"));
        assert!(should_upload_merged_pins("{\"a\":2}", "{\"a\":1}"));
        // Key order alone differs in JSON.stringify output, so the
        // source uploads then too.
        assert!(should_upload_merged_pins(
            "{\"a\":1,\"b\":2}",
            "{\"b\":2,\"a\":1}"
        ));
        assert!(!should_upload_merged_pins("{}", "{}"));
    }

    #[test]
    fn pinned_count_counts_only_non_empty_states() {
        assert_eq!(count_pinned_entries(&[]), 0);
        assert_eq!(count_pinned_entries(&[0, 0]), 0);
        assert_eq!(count_pinned_entries(&[2, 0, 1]), 2);
    }
}
