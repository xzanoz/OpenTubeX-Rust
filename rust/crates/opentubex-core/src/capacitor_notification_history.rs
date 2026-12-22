//! Port of the storage and listener decisions in
//! `src/renderer/helpers/capacitorNotificationHistory.js`.
//!
//! Caller boundary: local storage, JSON, the pure history/dismissal
//! transforms of `src/notificationHistory.js` (already ported), and closing
//! or suppressing system notifications stay with the caller. Entries and
//! targets are identified here by the keys and IDs those transforms use;
//! object identity, which the original compares with `!==` and `includes`,
//! is passed in as caller-assigned identity tokens or change flags. The
//! tests mirror `tests/unit/capacitor-notification-history.test.mjs`.

/// Storage key of the history entries.
pub const STORAGE_KEY: &str = "opentubex-notification-history";
/// Storage key of the dismissals.
pub const DISMISSALS_STORAGE_KEY: &str = "opentubex-notification-dismissals";

/// What reading the stored entries yields before normalization: the stored
/// value, or an empty history when storage is missing or unparseable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntriesRead {
    Stored,
    Empty,
}

pub fn entries_read(stored: Option<&str>, parse_succeeded: bool) -> EntriesRead {
    match stored {
        // A missing key reads as `[]`, which parses to an empty history.
        None => EntriesRead::Empty,
        Some(_) if parse_succeeded => EntriesRead::Stored,
        Some(_) => EntriesRead::Empty,
    }
}

/// What reading the stored dismissals yields before normalization: the
/// stored value, or the empty dismissals of a `null` input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DismissalsRead {
    Stored,
    Empty,
}

pub fn dismissals_read(stored: Option<&str>, parse_succeeded: bool) -> DismissalsRead {
    match stored {
        None => DismissalsRead::Empty,
        Some(_) if parse_succeeded => DismissalsRead::Stored,
        Some(_) => DismissalsRead::Empty,
    }
}

/// Side effects of saving a change made on this device, in the original's
/// order: dismissals first (so Android suppresses them), then the entries
/// (which notifies listeners and closes stale system notifications), then
/// the dismissal listeners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DismissPlan {
    pub write_dismissals: bool,
    pub write_entries: bool,
    pub notify_dismissed: bool,
}

pub fn dismiss_plan(entries_changed: bool, dismissals_changed: bool) -> DismissPlan {
    DismissPlan {
        write_dismissals: dismissals_changed,
        write_entries: entries_changed,
        notify_dismissed: dismissals_changed,
    }
}

/// How an `add` finishes once the caller computed the entries with the
/// additions and applied the dismissals to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddPlan {
    /// No additions: nothing is read or written.
    Empty,
    /// Write the result, closing system notifications of entries the
    /// dismissals removed. Entries that only made room keep theirs,
    /// because the stale check runs against the pre-dismissal list.
    Write { added: Vec<u64> },
    /// Nothing was added (all additions were dismissed): only close the
    /// stale system notifications.
    CloseStaleOnly,
}

/// `current` and `next` are identity tokens of the entry objects before
/// adding and after applying dismissals to the additions. The added entries
/// are the ones in `next` that were not already in `current`.
pub fn add_plan(additions_empty: bool, current: &[u64], next: &[u64]) -> AddPlan {
    if additions_empty {
        return AddPlan::Empty;
    }
    let added: Vec<u64> = next
        .iter()
        .copied()
        .filter(|identity| !current.contains(identity))
        .collect();
    if added.is_empty() {
        AddPlan::CloseStaleOnly
    } else {
        AddPlan::Write { added }
    }
}

/// Whether recording a notification the app showed itself writes anything:
/// only when the history did not already hold it. The write compares the
/// new list with itself, so entries that made room keep their system
/// notifications.
pub fn record_writes(next_differs_from_current: bool) -> bool {
    next_differs_from_current
}

/// An entry as far as marking targets read is concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryMark {
    pub id: String,
    pub key: String,
    pub read: bool,
}

/// Selection for marking targets read, including targets without an entry
/// (such as reminders shown only by the system), which still reach other
/// devices through the dismissals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkTargetsRead {
    /// IDs of entries that become read.
    pub newly_read_ids: Vec<String>,
    /// Keys recorded in the dismissals: newly read entries, then unlisted
    /// targets, in order.
    pub dismissal_keys: Vec<String>,
}

impl MarkTargetsRead {
    /// Whether anything changes at all.
    pub fn is_noop(&self) -> bool {
        self.dismissal_keys.is_empty()
    }
}

pub fn mark_targets_read(entries: &[EntryMark], target_keys: &[String]) -> MarkTargetsRead {
    let newly_read: Vec<&EntryMark> = entries
        .iter()
        .filter(|entry| !entry.read && target_keys.contains(&entry.key))
        .collect();
    let listed: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
    let unlisted: Vec<&String> = target_keys
        .iter()
        .filter(|key| !listed.contains(&key.as_str()))
        .collect();
    if newly_read.is_empty() && unlisted.is_empty() {
        return MarkTargetsRead::default();
    }
    MarkTargetsRead {
        newly_read_ids: newly_read.iter().map(|entry| entry.id.clone()).collect(),
        dismissal_keys: newly_read
            .iter()
            .map(|entry| entry.key.clone())
            .chain(unlisted.into_iter().cloned())
            .collect(),
    }
}

/// Dismissal recording options, as passed to `recordNotificationDismissals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordOptions {
    pub removed: bool,
    /// Record a through-time (marking or clearing everything).
    pub through: bool,
}

/// Entries a mark-read touches and how their dismissal is recorded.
/// `id` is `None` to mark every entry read.
pub fn mark_read(entries: &[EntryMark], id: Option<&str>) -> (Vec<String>, RecordOptions) {
    let newly_read = entries
        .iter()
        .filter(|entry| !entry.read && id.is_none_or(|wanted| entry.id == wanted))
        .map(|entry| entry.key.clone())
        .collect();
    (
        newly_read,
        RecordOptions {
            removed: false,
            through: id.is_none(),
        },
    )
}

/// Entries a remove touches and how their dismissal is recorded.
pub fn remove(entries: &[EntryMark], id: &str) -> (Vec<String>, RecordOptions) {
    let removed = entries
        .iter()
        .filter(|entry| entry.id == id)
        .map(|entry| entry.key.clone())
        .collect();
    (
        removed,
        RecordOptions {
            removed: true,
            through: false,
        },
    )
}

/// Clearing an empty history does nothing; otherwise every entry's
/// dismissal is recorded as removed through now.
pub fn clear(entries: &[EntryMark]) -> Option<(Vec<String>, RecordOptions)> {
    if entries.is_empty() {
        return None;
    }
    Some((
        entries.iter().map(|entry| entry.key.clone()).collect(),
        RecordOptions {
            removed: true,
            through: true,
        },
    ))
}

/// Side effects of merging another device's dismissals: write them when
/// they changed, and write the entries when applying them changed the
/// history. The merged dismissals are returned either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergePlan {
    pub write_dismissals: bool,
    pub write_entries: bool,
}

pub fn merge_plan(dismissals_changed: bool, entries_changed: bool) -> MergePlan {
    MergePlan {
        write_dismissals: dismissals_changed,
        write_entries: entries_changed,
    }
}

/// Listener registry mirroring a JavaScript `Set` of callbacks: adding the
/// same listener twice keeps one registration, listeners run in insertion
/// order, and the returned unsubscribe removes by identity.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listeners {
    ids: Vec<u64>,
}

impl Listeners {
    pub fn new() -> Listeners {
        Listeners { ids: Vec::new() }
    }

    pub fn add(&mut self, listener: u64) {
        if !self.ids.contains(&listener) {
            self.ids.push(listener);
        }
    }

    /// Whether the listener was registered.
    pub fn remove(&mut self, listener: u64) -> bool {
        match self.ids.iter().position(|id| *id == listener) {
            Some(index) => {
                self.ids.remove(index);
                true
            }
            None => false,
        }
    }

    /// Listeners to call, in registration order.
    pub fn notify_order(&self) -> &[u64] {
        &self.ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, read: bool) -> EntryMark {
        EntryMark {
            id: id.to_string(),
            key: format!("video:/watch/{id}"),
            read,
        }
    }

    #[test]
    fn unreadable_storage_reads_as_empty() {
        assert_eq!(entries_read(None, false), EntriesRead::Empty);
        assert_eq!(entries_read(Some("[]"), true), EntriesRead::Stored);
        assert_eq!(entries_read(Some("{"), false), EntriesRead::Empty);
        assert_eq!(dismissals_read(None, false), DismissalsRead::Empty);
        assert_eq!(dismissals_read(Some("{}"), true), DismissalsRead::Stored);
        assert_eq!(dismissals_read(Some("{"), false), DismissalsRead::Empty);
    }

    #[test]
    fn dismiss_plan_follows_what_changed() {
        assert_eq!(
            dismiss_plan(true, true),
            DismissPlan {
                write_dismissals: true,
                write_entries: true,
                notify_dismissed: true
            }
        );
        assert_eq!(
            dismiss_plan(false, true),
            DismissPlan {
                write_dismissals: true,
                write_entries: false,
                notify_dismissed: true
            }
        );
        assert_eq!(dismiss_plan(false, false), DismissPlan::default());
    }

    #[test]
    fn add_plan_reports_only_new_identities() {
        assert_eq!(add_plan(true, &[], &[]), AddPlan::Empty);
        // b was dismissed by another device, c is new, a was already there.
        assert_eq!(
            add_plan(false, &[1], &[3, 1]),
            AddPlan::Write { added: vec![3] }
        );
        // Every addition was already dismissed.
        assert_eq!(add_plan(false, &[1], &[1]), AddPlan::CloseStaleOnly);
        assert!(record_writes(true));
        assert!(!record_writes(false));
    }

    #[test]
    fn mark_targets_read_includes_unlisted_targets() {
        // Mirrors the JS test: c is listed and unread, unknown is not listed.
        let entries = vec![entry("c", false), entry("a", true)];
        let targets = vec![
            "video:/watch/c".to_string(),
            "video:/watch/unknown".to_string(),
        ];
        let plan = mark_targets_read(&entries, &targets);
        assert_eq!(plan.newly_read_ids, vec!["c".to_string()]);
        assert_eq!(plan.dismissal_keys, targets);
        assert!(!plan.is_noop());
    }

    #[test]
    fn mark_targets_read_noop_and_system_only_reminder() {
        let entries = vec![entry("a", true)];
        let plan = mark_targets_read(&entries, &["video:/watch/a".to_string()]);
        assert!(plan.is_noop());
        // A reminder the system showed alone still reaches other devices.
        let plan = mark_targets_read(&[], &["live-reminder:/watch/premiere".to_string()]);
        assert!(plan.newly_read_ids.is_empty());
        assert_eq!(plan.dismissal_keys.len(), 1);
    }

    #[test]
    fn mark_read_remove_and_clear_options() {
        let entries = vec![entry("a", false), entry("b", true), entry("c", false)];
        let (keys, options) = mark_read(&entries, Some("a"));
        assert_eq!(keys, vec!["video:/watch/a".to_string()]);
        assert_eq!(
            options,
            RecordOptions {
                removed: false,
                through: false
            }
        );
        let (keys, options) = mark_read(&entries, None);
        assert_eq!(keys.len(), 2);
        assert_eq!(
            options,
            RecordOptions {
                removed: false,
                through: true
            }
        );
        // Marking an already-read or unknown ID records nothing.
        assert!(mark_read(&entries, Some("b")).0.is_empty());
        assert!(mark_read(&entries, Some("missing")).0.is_empty());

        let (keys, options) = remove(&entries, "b");
        assert_eq!(keys, vec!["video:/watch/b".to_string()]);
        assert_eq!(
            options,
            RecordOptions {
                removed: true,
                through: false
            }
        );
        assert!(remove(&entries, "missing").0.is_empty());

        assert_eq!(clear(&[]), None);
        let (keys, options) = clear(&entries).expect("non-empty");
        assert_eq!(keys.len(), 3);
        assert_eq!(
            options,
            RecordOptions {
                removed: true,
                through: true
            }
        );
    }

    #[test]
    fn merge_plan_writes_only_what_changed() {
        assert_eq!(
            merge_plan(true, true),
            MergePlan {
                write_dismissals: true,
                write_entries: true
            }
        );
        assert_eq!(merge_plan(false, false), MergePlan::default());
    }

    #[test]
    fn listeners_keep_insertion_order_without_duplicates() {
        let mut listeners = Listeners::new();
        listeners.add(1);
        listeners.add(2);
        listeners.add(1);
        assert_eq!(listeners.notify_order(), &[1, 2]);
        assert!(listeners.remove(1));
        assert!(!listeners.remove(1));
        assert_eq!(listeners.notify_order(), &[2]);
        // Re-adding after removal appends at the end, like a Set.
        listeners.add(1);
        assert_eq!(listeners.notify_order(), &[2, 1]);
    }
}
