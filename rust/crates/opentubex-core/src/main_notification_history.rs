//! Port of `createNotificationHistory` in `src/main/notificationHistory.js`:
//! the desktop history's load sharing, change planning, and dismissal
//! bookkeeping. The entry/dismissal transforms themselves
//! (`addNotificationHistoryEntries`, `applyNotificationDismissals`, …) live
//! in `notification_history`; the caller runs them and hands the resulting
//! state in, exactly as the JavaScript closures do. Reference inequality in
//! the source ("the same arrays for unchanged parts") becomes value
//! inequality here, so a transform that rebuilds an equal list counts as
//! unchanged instead of triggering a redundant write.
//!
//! Caller boundary: file reads/writes (atomic, mode `0o600`), JSON, the
//! serial queue, and the `onChange`/`onDismissalsChange`/`onStale`
//! callbacks stay with the caller, which executes the [`ChangePlan`] in
//! order — entries file first, then dismissals — and reports each write
//! back. A failed write leaves its part unsaved, so the next change saves
//! it again even when that change itself changes nothing; the error is
//! logged by the caller, never propagated, matching the source's `catch`.
//! The unit tests below mirror the desktop-history cases of
//! `tests/unit/notification-history.test.mjs` at this decision level; the
//! file-system parts of those cases stay with the caller.

/// The part of a history entry this module decides on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub read: bool,
}

/// The dismissals shared with other devices, reduced to what equality and
/// reporting need; the full record shape lives in `notification_history`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dismissals {
    pub read_through: i64,
    pub cleared_through: i64,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub entries: Vec<Entry>,
    pub dismissals: Dismissals,
}

/// What one `change` call asks the caller to do, in source order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangePlan {
    /// Fire `onChange` with the new entries.
    pub notify_change: bool,
    /// Unread entries that were read or removed: fire `onStale` when
    /// non-empty, so their system notifications can be closed.
    pub stale: Vec<Entry>,
    /// Fire `onDismissalsChange`: a local change altered the dismissals.
    pub notify_dismissals: bool,
    pub write_entries: bool,
    pub write_dismissals: bool,
}

/// Entries whose system notifications are outdated: unread before, and
/// read or gone after (`getDismissedNotificationEntries`).
pub fn dismissed_entries(previous: &[Entry], next: &[Entry]) -> Vec<Entry> {
    previous
        .iter()
        .filter(|entry| {
            !entry.read
                && next
                    .iter()
                    .find(|item| item.id == entry.id)
                    .is_none_or(|item| item.read)
        })
        .cloned()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Load {
    #[default]
    NotStarted,
    InFlight,
    Done,
}

#[derive(Clone, Debug, Default)]
pub struct DesktopHistory {
    state: Option<State>,
    load: Load,
    unsaved_entries: bool,
    unsaved_dismissals: bool,
}

impl DesktopHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every caller shares the first read, so a slow one cannot replace
    /// newer entries. Returns true only for the caller that must actually
    /// read both files.
    pub fn begin_load(&mut self) -> bool {
        if self.load == Load::NotStarted {
            self.load = Load::InFlight;
            true
        } else {
            false
        }
    }

    pub fn finish_load(&mut self, state: State) {
        self.state = Some(state);
        self.load = Load::Done;
    }

    /// A failed read retries on the next use instead of saving over files
    /// that could not be read.
    pub fn fail_load(&mut self) {
        self.load = Load::NotStarted;
    }

    pub fn state(&self) -> Option<&State> {
        self.state.as_ref()
    }

    /// The `change` core: compare `next` with the current state, adopt it
    /// when anything must be written, and say what to report and save.
    /// `since` is the entry list dismissed ones are looked for among (the
    /// list before room was made for new entries); `local` marks a change
    /// that dismisses notifications on this device. `None` means nothing
    /// changed and nothing is unsaved, so nothing happens at all.
    pub fn change(
        &mut self,
        next: State,
        since: Option<Vec<Entry>>,
        local: bool,
    ) -> Option<ChangePlan> {
        let current = self.state.as_ref().expect("change after load");
        let entries_changed = next.entries != current.entries;
        let dismissals_changed = next.dismissals != current.dismissals;
        // The state already shows a change whose write failed, so the next
        // change saves it again.
        let write_entries = entries_changed || self.unsaved_entries;
        let write_dismissals = dismissals_changed || self.unsaved_dismissals;
        if !write_entries && !write_dismissals {
            return None;
        }
        let stale = if entries_changed {
            dismissed_entries(since.as_deref().unwrap_or(&current.entries), &next.entries)
        } else {
            Vec::new()
        };
        let plan = ChangePlan {
            notify_change: entries_changed,
            stale,
            notify_dismissals: local && dismissals_changed,
            write_entries,
            write_dismissals,
        };
        self.state = Some(next);
        self.unsaved_entries = write_entries;
        self.unsaved_dismissals = write_dismissals;
        Some(plan)
    }

    /// The entries file was written; a failure simply never calls this,
    /// and the dismissals write behind it is not attempted either.
    pub fn entries_written(&mut self) {
        self.unsaved_entries = false;
    }

    pub fn dismissals_written(&mut self) {
        self.unsaved_dismissals = false;
    }

    pub fn unsaved(&self) -> (bool, bool) {
        (self.unsaved_entries, self.unsaved_dismissals)
    }
}

/// What `add` resolves to once the caller has run the transforms:
/// `with_entry` is the history after adding, `after_dismissals` after
/// applying other devices' dismissals to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddOutcome {
    /// Nothing was created (the entry was already there): no change.
    NoChange,
    /// Another device removed it: the state stays as it was.
    RemovedByOtherDevice,
    /// Saved, possibly already read by another device. `since` is
    /// `with_entry`, so entries that made room are not dismissed.
    Saved(Entry),
}

pub fn add_outcome(
    current: &[Entry],
    with_entry: &[Entry],
    after_dismissals: &[Entry],
) -> AddOutcome {
    let Some(created) = with_entry
        .iter()
        .find(|item| !current.iter().any(|old| old.id == item.id))
    else {
        return AddOutcome::NoChange;
    };
    match after_dismissals.iter().find(|item| item.id == created.id) {
        Some(entry) => AddOutcome::Saved(entry.clone()),
        None => AddOutcome::RemovedByOtherDevice,
    }
}

/// The entries `markRead` records as read for other devices, and whether
/// it also covers entries elsewhere (`through` when marking all).
pub fn mark_read_plan(entries: &[Entry], id: Option<&str>) -> (Vec<Entry>, bool) {
    let read = entries
        .iter()
        .filter(|entry| !entry.read && id.is_none_or(|id| entry.id == id))
        .cloned()
        .collect();
    (read, id.is_none())
}

/// The entries `remove` records as removed for other devices.
pub fn remove_plan(entries: &[Entry], id: &str) -> Vec<Entry> {
    entries
        .iter()
        .filter(|entry| entry.id == id)
        .cloned()
        .collect()
}

/// `clear` on an empty history is no change at all; otherwise every entry
/// is recorded as removed, covering entries elsewhere too.
pub fn clear_plan(entries: &[Entry]) -> Option<Vec<Entry>> {
    if entries.is_empty() {
        None
    } else {
        Some(entries.to_vec())
    }
}

/// `mergeDismissals` keeps the current dismissals object when the merge
/// adds nothing, so no write or report follows. Returns the dismissals to
/// use and whether they changed.
pub fn merge_plan(current: &Dismissals, merged: Dismissals) -> (Dismissals, bool) {
    if merged == *current {
        (current.clone(), false)
    } else {
        (merged, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, read: bool) -> Entry {
        Entry {
            id: id.to_string(),
            read,
        }
    }

    fn loaded(entries: Vec<Entry>) -> DesktopHistory {
        let mut history = DesktopHistory::new();
        assert!(history.begin_load());
        history.finish_load(State {
            entries,
            dismissals: Dismissals::default(),
        });
        history
    }

    #[test]
    fn every_caller_shares_the_first_read_and_a_failure_retries() {
        let mut history = DesktopHistory::new();
        assert!(history.begin_load());
        // A second caller while the read is in flight shares it.
        assert!(!history.begin_load());
        history.fail_load();
        assert!(history.begin_load());
        history.finish_load(State::default());
        assert!(!history.begin_load());
        assert_eq!(history.state(), Some(&State::default()));
    }

    #[test]
    fn unchanged_changes_report_and_write_nothing() {
        // Mirrors "the desktop history persists changes and reports each
        // one": marking all read twice reports only the first time, and
        // removing twice reports once.
        let mut history = loaded(vec![entry("upload", false), entry("live", false)]);
        let read_all = State {
            entries: vec![entry("upload", true), entry("live", true)],
            dismissals: Dismissals {
                read_through: 5,
                ..Default::default()
            },
        };
        let plan = history.change(read_all.clone(), None, true).unwrap();
        assert!(plan.notify_change && plan.notify_dismissals);
        assert!(plan.write_entries && plan.write_dismissals);
        assert_eq!(
            plan.stale,
            vec![entry("upload", false), entry("live", false)]
        );
        history.entries_written();
        history.dismissals_written();
        assert_eq!(history.change(read_all, None, true), None);

        let removed = State {
            entries: vec![entry("live", true)],
            dismissals: Dismissals {
                read_through: 5,
                keys: vec!["video:/watch/abc".to_string()],
                ..Default::default()
            },
        };
        assert!(history.change(removed.clone(), None, true).is_some());
        history.entries_written();
        history.dismissals_written();
        assert_eq!(history.change(removed, None, true), None);
    }

    #[test]
    fn a_failed_write_is_saved_by_the_next_change_even_one_that_changes_nothing() {
        let mut history = loaded(vec![entry("upload", false)]);
        let read = State {
            entries: vec![entry("upload", true)],
            dismissals: Dismissals::default(),
        };
        let plan = history.change(read.clone(), None, true).unwrap();
        assert!(plan.write_entries && !plan.write_dismissals);
        // The write fails: neither marker is reported back.
        assert_eq!(history.unsaved(), (true, false));
        // The same change again writes the entries, without re-reporting.
        let retry = history.change(read, None, true).unwrap();
        assert!(retry.write_entries && !retry.notify_change && retry.stale.is_empty());
        history.entries_written();
        assert_eq!(history.unsaved(), (false, false));
    }

    #[test]
    fn entries_that_made_room_keep_their_system_notifications() {
        // `since` starts after the room was made, so the evicted entry is
        // not stale; without it, it would be.
        let mut history = loaded(vec![entry("old", false), entry("kept", false)]);
        let next = State {
            entries: vec![entry("new", false), entry("kept", false)],
            dismissals: Dismissals::default(),
        };
        let since = vec![entry("new", false), entry("kept", false)];
        let plan = history.change(next, Some(since), false).unwrap();
        assert!(plan.stale.is_empty());
        assert_eq!(
            dismissed_entries(
                &[entry("old", false), entry("kept", false)],
                &[entry("new", false), entry("kept", true)]
            ),
            vec![entry("old", false), entry("kept", false)]
        );
        // Already-read entries are never stale.
        assert!(dismissed_entries(&[entry("a", true)], &[]).is_empty());
    }

    #[test]
    fn remote_dismissals_are_not_reported_as_local_ones() {
        let mut history = loaded(vec![entry("second", false), entry("third", false)]);
        let merged = State {
            entries: vec![entry("second", true)],
            dismissals: Dismissals {
                keys: vec!["video:/watch/b".to_string(), "post:/post/c".to_string()],
                ..Default::default()
            },
        };
        let plan = history.change(merged, None, false).unwrap();
        assert!(plan.notify_change && !plan.notify_dismissals);
        assert_eq!(
            plan.stale,
            vec![entry("second", false), entry("third", false)]
        );
    }

    #[test]
    fn add_resolves_to_the_saved_entry_null_or_no_change() {
        let current = vec![entry("a", false)];
        let with_entry = vec![entry("b", false), entry("a", false)];
        assert_eq!(
            add_outcome(
                &current,
                &with_entry,
                &[entry("b", true), entry("a", false)]
            ),
            AddOutcome::Saved(entry("b", true))
        );
        assert_eq!(
            add_outcome(&current, &with_entry, &current),
            AddOutcome::RemovedByOtherDevice
        );
        assert_eq!(
            add_outcome(&current, &current, &current),
            AddOutcome::NoChange
        );
    }

    #[test]
    fn mark_read_remove_and_clear_plans() {
        let entries = vec![entry("a", false), entry("b", true), entry("c", false)];
        assert_eq!(
            mark_read_plan(&entries, Some("a")),
            (vec![entry("a", false)], false)
        );
        assert_eq!(mark_read_plan(&entries, Some("b")), (vec![], false));
        assert_eq!(
            mark_read_plan(&entries, None),
            (vec![entry("a", false), entry("c", false)], true)
        );
        assert_eq!(remove_plan(&entries, "b"), vec![entry("b", true)]);
        assert!(remove_plan(&entries, "missing").is_empty());
        assert_eq!(clear_plan(&entries), Some(entries.clone()));
        assert_eq!(clear_plan(&[]), None);
    }

    #[test]
    fn merging_nothing_new_keeps_the_current_dismissals() {
        let current = Dismissals {
            keys: vec!["video:/watch/a".to_string()],
            ..Default::default()
        };
        assert_eq!(
            merge_plan(&current, current.clone()),
            (current.clone(), false)
        );
        let merged = Dismissals {
            read_through: 9,
            ..current.clone()
        };
        assert_eq!(merge_plan(&current, merged.clone()), (merged, true));
    }
}
