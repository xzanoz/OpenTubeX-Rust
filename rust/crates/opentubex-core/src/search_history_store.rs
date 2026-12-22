//! The store rules of search history
//! (`src/renderer/store/modules/search-history.js`): loading, matching,
//! retention, sync marks, and the list mutations.
//!
//! Caller boundary: Vuex, the datastore handlers, entry matching and
//! merging (ported with `src/search-history.js`), retention cutoffs,
//! and the sync-marks store stay with the caller. There is no
//! JavaScript unit test for this store module itself, so the tests
//! below follow its rules. Preserved quirks: removals and clears are
//! marked for the account while sync is off too, once it holds this
//! device's searches, so turning sync back on does not bring removed
//! searches back; a mark is stamped later than the search even when
//! the clock went back; and matching collects at most the display
//! limit in stored order before sorting those by query length, so a
//! shorter match past the limit never displaces an earlier one.

/// Matches shown for a mixed search-history list.
pub const MIXED_DISPLAY_LIMIT: usize = 4;

/// A stored search, as far as the store's own rules care.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub query: String,
    pub last_updated_at: i64,
}

/// Sync settings the mark rule reads.
#[derive(Debug, Clone, Copy)]
pub struct SyncSettings {
    pub server_enabled: bool,
    pub has_token: bool,
    pub sync_search_history: bool,
}

/// Whether removals and clears are recorded as sync marks: sync
/// configured, and either search-history sync on or the account
/// already holding this device's searches. Until then, no removed
/// query stays behind as a mark.
pub fn records_sync_marks(settings: &SyncSettings, has_synced: bool) -> bool {
    settings.server_enabled && settings.has_token && (settings.sync_search_history || has_synced)
}

/// Indices of the entries matching a query: collected in stored order
/// up to the display limit, then sorted by query length (JavaScript
/// string length, UTF-16 code units) so concise matches come first.
/// The sort is stable, keeping stored order among equal lengths.
pub fn matching_indices(entries: &[Entry], matches: &[bool]) -> Vec<usize> {
    let mut found: Vec<usize> = entries
        .iter()
        .zip(matches)
        .enumerate()
        .filter(|(_, (_, matched))| **matched)
        .map(|(index, _)| index)
        .take(MIXED_DISPLAY_LIMIT)
        .collect();
    found.sort_by_key(|index| entries[*index].query.encode_utf16().count());
    found
}

/// Loading replaces the list after a profile switch, merges otherwise;
/// a load finishing after the data scope changed is dropped, and a
/// failed load reports false without touching the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOutcome {
    Replace,
    Merge,
    DroppedScopeChanged,
    Failed,
}

pub fn load_outcome(loaded: bool, scope_unchanged: bool, replace: bool) -> LoadOutcome {
    if !loaded {
        LoadOutcome::Failed
    } else if !scope_unchanged {
        LoadOutcome::DroppedScopeChanged
    } else if replace {
        LoadOutcome::Replace
    } else {
        LoadOutcome::Merge
    }
}

/// Retention cleanup runs only when a cutoff exists and some entry is
/// older than it; the list mirrors the datastore, so the query is
/// skipped when nothing expired. A null remaining list changes
/// nothing.
pub fn should_delete_older(cutoff: Option<i64>, entries: &[Entry]) -> bool {
    cutoff.is_some_and(|cutoff| entries.iter().any(|entry| entry.last_updated_at < cutoff))
}

pub fn apply_remaining<T>(remaining: Option<T>) -> Option<T> {
    remaining
}

/// An updated entry is committed as persisted, falling back to the
/// resolved entry; a null persisted entry means the history was
/// cleared or the entry removed after the search was made, and
/// nothing is committed.
pub fn committed_update<T>(persisted: Option<Option<T>>, resolved: T) -> Option<T> {
    match persisted {
        None => None,
        Some(Some(entry)) => Some(entry),
        Some(None) => Some(resolved),
    }
}

/// Importing reports success only when the merge completed.
pub fn import_succeeded(merged: bool) -> bool {
    merged
}

/// A synced merge is applied only when it produced a list and the
/// data scope it merged is still the one shown.
pub fn should_apply_synced(merged: bool, scope_unchanged: bool) -> bool {
    merged && scope_unchanged
}

/// The stamp for a removal mark: later than the search, also when the
/// clock went back since.
pub fn removal_mark_stamp(now: i64, last_updated_at: i64) -> i64 {
    now.max(last_updated_at + 1)
}

/// The stamp for a clear mark: later than every search shown.
pub fn clear_mark_stamp(now: i64, entries: &[Entry]) -> i64 {
    let newest = entries
        .iter()
        .map(|entry| entry.last_updated_at + 1)
        .max()
        .unwrap_or(0);
    now.max(newest)
}

/// A removal or clear commits to the list only when the profile it
/// was made in is still shown; the datastore change stands either way.
pub fn should_commit_removal(scope_unchanged: bool) -> bool {
    scope_unchanged
}

/// Where an upserted entry lands: after removing any entry with the
/// same id, before the first entry no newer than it, so the list
/// stays newest-first. A link save that waited for its title can
/// finish after newer searches and lands behind them.
pub fn upsert_index(entries: &[Entry], updated: &Entry) -> usize {
    entries
        .iter()
        .filter(|entry| entry.id != updated.id)
        .position(|entry| entry.last_updated_at <= updated.last_updated_at)
        .unwrap_or_else(|| {
            entries
                .iter()
                .filter(|entry| entry.id != updated.id)
                .count()
        })
}

/// The list after an upsert, built as one replacement rather than
/// shifting entries through the reactive proxy one by one.
pub fn upsert(entries: &[Entry], updated: Entry) -> Vec<Entry> {
    let index = upsert_index(entries, &updated);
    let mut next: Vec<Entry> = entries
        .iter()
        .filter(|entry| entry.id != updated.id)
        .cloned()
        .collect();
    next.insert(index, updated);
    next
}

/// The list after removing one entry by id.
pub fn remove(entries: &[Entry], id: &str) -> Vec<Entry> {
    entries
        .iter()
        .filter(|entry| entry.id != id)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, query: &str, at: i64) -> Entry {
        Entry {
            id: id.to_string(),
            query: query.to_string(),
            last_updated_at: at,
        }
    }

    #[test]
    fn sync_marks_recorded_once_the_account_holds_searches() {
        let base = SyncSettings {
            server_enabled: true,
            has_token: true,
            sync_search_history: false,
        };
        assert!(!records_sync_marks(&base, false));
        assert!(records_sync_marks(&base, true));
        assert!(records_sync_marks(
            &SyncSettings {
                sync_search_history: true,
                ..base
            },
            false
        ));
        assert!(!records_sync_marks(
            &SyncSettings {
                has_token: false,
                sync_search_history: true,
                ..base
            },
            true
        ));
        assert!(!records_sync_marks(
            &SyncSettings {
                server_enabled: false,
                ..base
            },
            true
        ));
    }

    #[test]
    fn matching_caps_before_sorting_by_length() {
        let entries = vec![
            entry("1", "longer query", 5),
            entry("2", "mid", 4),
            entry("3", "a much longer one", 3),
            entry("4", "tiny", 2),
            entry("5", "x", 1),
        ];
        let matches = [true, true, true, true, true];
        // The one-letter match is past the limit and never collected.
        assert_eq!(matching_indices(&entries, &matches), [1, 3, 0, 2]);
        let matches = [false, true, false, true, false];
        assert_eq!(matching_indices(&entries, &matches), [1, 3]);
    }

    #[test]
    fn load_and_retention_decisions() {
        assert_eq!(load_outcome(true, true, true), LoadOutcome::Replace);
        assert_eq!(load_outcome(true, true, false), LoadOutcome::Merge);
        assert_eq!(
            load_outcome(true, false, true),
            LoadOutcome::DroppedScopeChanged
        );
        assert_eq!(load_outcome(false, true, false), LoadOutcome::Failed);
        let entries = vec![entry("1", "q", 10), entry("2", "q", 20)];
        assert!(!should_delete_older(None, &entries));
        assert!(!should_delete_older(Some(10), &entries));
        assert!(should_delete_older(Some(11), &entries));
        assert_eq!(apply_remaining(Some(3)), Some(3));
        assert_eq!(apply_remaining::<i32>(None), None);
    }

    #[test]
    fn update_commit_falls_back_or_drops() {
        assert_eq!(
            committed_update(Some(Some("persisted")), "resolved"),
            Some("persisted")
        );
        assert_eq!(committed_update(Some(None), "resolved"), Some("resolved"));
        assert_eq!(committed_update(None, "resolved"), None);
        assert!(import_succeeded(true));
        assert!(!should_apply_synced(true, false));
        assert!(should_apply_synced(true, true));
    }

    #[test]
    fn mark_stamps_stay_ahead_of_searches() {
        assert_eq!(removal_mark_stamp(100, 50), 100);
        assert_eq!(removal_mark_stamp(40, 50), 51);
        let entries = vec![entry("1", "q", 50), entry("2", "q", 80)];
        assert_eq!(clear_mark_stamp(100, &entries), 100);
        assert_eq!(clear_mark_stamp(10, &entries), 81);
        assert_eq!(clear_mark_stamp(10, &[]), 10);
        assert!(should_commit_removal(true));
        assert!(!should_commit_removal(false));
    }

    #[test]
    fn upsert_keeps_newest_first_and_replaces_same_id() {
        let entries = vec![
            entry("1", "a", 30),
            entry("2", "b", 20),
            entry("3", "c", 10),
        ];
        let next = upsert(&entries, entry("4", "d", 25));
        assert_eq!(
            next.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["1", "4", "2", "3"]
        );
        let next = upsert(&entries, entry("2", "b2", 40));
        assert_eq!(
            next.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["2", "1", "3"]
        );
        let next = upsert(&entries, entry("4", "d", 5));
        assert_eq!(next.last().map(|e| e.id.as_str()), Some("4"));
        assert_eq!(remove(&entries, "2").len(), 2);
    }
}
