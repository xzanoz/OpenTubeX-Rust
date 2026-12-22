//! Setting write ordering decisions, ported from
//! `src/renderer/helpers/settingUpdateQueue.js` (pure logic).
//!
//! Caller boundary: promises, the actual writes, reading/committing
//! values, and the cross-window lock stay with the caller. Tokens
//! here are caller-visible IDs standing in for the source's token
//! objects and pending promises, whose identity the source compares.
//! This module owns which queued write may run, when queue entries
//! are dropped, and the rollback/commit decisions of the optimistic
//! updater, the saved-value editor, and the write tracker.
//! `tests/unit/setting-update-queue.test.mjs` covers the integrated
//! behavior; the tests below follow the source branches.

use std::collections::HashMap;

/// `createSettingUpdateQueue` state: the latest token and the
/// pending write per setting. Writes run in order per setting while
/// queued values that have already been superseded are dropped.
#[derive(Debug, Default)]
pub struct SettingUpdateQueue {
    latest: HashMap<String, u64>,
    pending: HashMap<String, u64>,
    next_token: u64,
}

impl SettingUpdateQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a write for `setting_id` and returns its token. The
    /// new token becomes the latest and the pending write, as in the
    /// source; the caller chains it after the previous pending
    /// write for the setting, ignoring that write's failure.
    pub fn enqueue(&mut self, setting_id: &str) -> u64 {
        self.next_token += 1;
        let token = self.next_token;
        self.latest.insert(setting_id.to_string(), token);
        self.pending.insert(setting_id.to_string(), token);
        token
    }

    /// Whether a queued write is still the latest for its setting:
    /// the check that decides if `update` runs at all, and the
    /// `isLatest` callback it receives while in flight.
    pub fn is_latest(&self, setting_id: &str, token: u64) -> bool {
        self.latest.get(setting_id) == Some(&token)
    }

    /// The `finally` cleanup of a settled write: the pending and
    /// latest entries are dropped only when they still hold this
    /// write's token, so a newer queued write keeps its entries.
    pub fn finish(&mut self, setting_id: &str, token: u64) {
        if self.pending.get(setting_id) == Some(&token) {
            self.pending.remove(setting_id);
        }
        if self.latest.get(setting_id) == Some(&token) {
            self.latest.remove(setting_id);
        }
    }

    /// Whether any write for the setting is still queued or running.
    pub fn has_pending(&self, setting_id: &str) -> bool {
        self.pending.contains_key(setting_id)
    }
}

/// Which value an optimistic edit rolls back to on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimisticBaseline {
    /// The previous edit's saved record is reused: its optimistic
    /// value is still what `read()` returns, so its last persisted
    /// value is the baseline.
    PreviousSaved,
    /// A fresh baseline of the current value: there is no previous
    /// edit, or something else (such as sync) changed the value
    /// since, so the current value is the baseline.
    CurrentValue,
}

/// `createOptimisticSettingUpdater` baseline choice. The caller
/// passes whether a previous edit is pending and whether its
/// optimistic value still equals the current value (identity for
/// lists, as in the source).
pub fn optimistic_baseline(
    has_previous: bool,
    previous_optimistic_is_current: bool,
) -> OptimisticBaseline {
    if has_previous && previous_optimistic_is_current {
        OptimisticBaseline::PreviousSaved
    } else {
        OptimisticBaseline::CurrentValue
    }
}

/// Whether a failed optimistic write restores the baseline: only
/// when it is still the latest edit and the shown value is still
/// its optimistic value, so a newer edit or synchronized value is
/// never rolled back.
pub fn should_roll_back(is_latest: bool, current_is_optimistic: bool) -> bool {
    is_latest && current_is_optimistic
}

/// Whether a pending optimistic record is dropped when an edit
/// settles: only when it is still the record for the setting and
/// this edit is its latest.
pub fn should_drop_pending_optimistic(is_same_record: bool, is_latest_token: bool) -> bool {
    is_same_record && is_latest_token
}

/// `createSavedSettingEditor` group state for one setting: how many
/// edits are in flight. The edits share the last value known to be
/// saved, which the caller keeps.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SavedSettingEditGroup {
    count: usize,
}

impl SavedSettingEditGroup {
    pub fn new() -> Self {
        Self::default()
    }

    /// An edit applied locally; counted once it applies, so one that
    /// throws leaves no edit pending (the caller counts only after
    /// the local commit succeeds).
    pub fn edit_applied(&mut self) {
        self.count += 1;
    }

    /// Whether this is the window's last edit of the setting, the
    /// one that shows the saved value when it finishes.
    pub fn is_last(&self) -> bool {
        self.count == 1
    }

    /// An edit settled; returns whether the group is done and can be
    /// dropped from the pending map.
    pub fn edit_settled(&mut self) -> bool {
        self.count = self.count.saturating_sub(1);
        self.count == 0
    }

    pub fn in_flight(&self) -> usize {
        self.count
    }
}

/// Whether a saved-value edit writes: an edit that returns the saved
/// value itself has nothing to save. The caller passes the identity
/// comparison, as in the source.
pub fn should_write_saved_edit(edited_is_saved_value: bool) -> bool {
    !edited_is_saved_value
}

/// `createSettingWriteTracker` entry state for one setting: writes
/// in flight and whether another window's save is waiting to be
/// shown (`apply`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SettingWriteEntry {
    count: usize,
    apply_pending: bool,
}

impl SettingWriteEntry {
    pub fn new() -> Self {
        Self::default()
    }

    /// A write started.
    pub fn write_started(&mut self) {
        self.count += 1;
    }

    /// Another window saved the setting; the apply callback is
    /// recorded only while this window is writing it. The caller
    /// passes whether an entry exists, mirroring `savedElsewhere`.
    pub fn saved_elsewhere(&mut self) {
        self.apply_pending = true;
    }

    /// Whether a finishing write should read and show the saved
    /// value: only the last write in flight, with a waiting apply.
    /// The caller re-checks after reading, as a newer write or save
    /// may have taken over meanwhile.
    pub fn should_apply_saved(&self) -> bool {
        self.count == 1 && self.apply_pending
    }

    /// The waiting apply was shown; it does not fire again.
    pub fn applied(&mut self) {
        self.apply_pending = false;
    }

    /// A write settled; returns whether the entry is done and can
    /// be dropped from the writes map.
    pub fn write_settled(&mut self) -> bool {
        self.count = self.count.saturating_sub(1);
        self.count == 0
    }

    pub fn in_flight(&self) -> usize {
        self.count
    }
}

/// Whether sync waits for setting writes: `settled` is a promise
/// only when writes are in flight, otherwise `null`.
pub fn has_writes_in_flight(running: usize) -> bool {
    running > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_queued_write_runs() {
        let mut queue = SettingUpdateQueue::new();
        let first = queue.enqueue("theme");
        let second = queue.enqueue("theme");
        assert_ne!(first, second);
        assert!(!queue.is_latest("theme", first));
        assert!(queue.is_latest("theme", second));
        // Other settings are independent.
        let other = queue.enqueue("locale");
        assert!(queue.is_latest("locale", other));
        assert!(queue.is_latest("theme", second));
    }

    #[test]
    fn finishing_a_superseded_write_keeps_the_newer_entries() {
        let mut queue = SettingUpdateQueue::new();
        let first = queue.enqueue("theme");
        let second = queue.enqueue("theme");
        queue.finish("theme", first);
        assert!(queue.is_latest("theme", second));
        assert!(queue.has_pending("theme"));
        queue.finish("theme", second);
        assert!(!queue.is_latest("theme", second));
        assert!(!queue.has_pending("theme"));
    }

    #[test]
    fn finishing_an_unknown_write_is_a_no_op() {
        let mut queue = SettingUpdateQueue::new();
        queue.finish("theme", 42);
        assert!(!queue.has_pending("theme"));
        let token = queue.enqueue("theme");
        queue.finish("other", token);
        assert!(queue.is_latest("theme", token));
    }

    #[test]
    fn optimistic_baseline_reuses_previous_only_when_still_shown() {
        assert_eq!(
            optimistic_baseline(true, true),
            OptimisticBaseline::PreviousSaved
        );
        assert_eq!(
            optimistic_baseline(true, false),
            OptimisticBaseline::CurrentValue
        );
        assert_eq!(
            optimistic_baseline(false, true),
            OptimisticBaseline::CurrentValue
        );
        assert_eq!(
            optimistic_baseline(false, false),
            OptimisticBaseline::CurrentValue
        );
    }

    #[test]
    fn rollback_needs_latest_and_unchanged_optimistic_value() {
        assert!(should_roll_back(true, true));
        assert!(!should_roll_back(false, true));
        assert!(!should_roll_back(true, false));
        assert!(!should_roll_back(false, false));
    }

    #[test]
    fn pending_optimistic_drops_only_for_its_latest_edit() {
        assert!(should_drop_pending_optimistic(true, true));
        assert!(!should_drop_pending_optimistic(true, false));
        assert!(!should_drop_pending_optimistic(false, true));
    }

    #[test]
    fn saved_editor_group_tracks_the_last_edit() {
        let mut group = SavedSettingEditGroup::new();
        assert!(!group.is_last());
        group.edit_applied();
        assert!(group.is_last());
        group.edit_applied();
        assert!(!group.is_last());
        assert_eq!(group.in_flight(), 2);
        assert!(!group.edit_settled());
        assert!(group.is_last());
        assert!(group.edit_settled());
        assert_eq!(group.in_flight(), 0);
    }

    #[test]
    fn unchanged_saved_edit_writes_nothing() {
        assert!(!should_write_saved_edit(true));
        assert!(should_write_saved_edit(false));
    }

    #[test]
    fn write_tracker_applies_saved_value_after_the_last_write() {
        let mut entry = SettingWriteEntry::new();
        entry.write_started();
        entry.write_started();
        entry.saved_elsewhere();
        assert!(!entry.should_apply_saved());
        assert!(!entry.write_settled());
        assert!(entry.should_apply_saved());
        entry.applied();
        assert!(!entry.should_apply_saved());
        assert!(entry.write_settled());
    }

    #[test]
    fn write_tracker_without_elsewhere_save_applies_nothing() {
        let mut entry = SettingWriteEntry::new();
        entry.write_started();
        assert!(!entry.should_apply_saved());
        assert!(entry.write_settled());
        assert_eq!(entry.in_flight(), 0);
    }

    #[test]
    fn sync_waits_only_while_writes_run() {
        assert!(!has_writes_in_flight(0));
        assert!(has_writes_in_flight(1));
        assert!(has_writes_in_flight(5));
    }
}
