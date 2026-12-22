//! Pure merge core of `src/renderer/helpers/sync-search-history.js`:
//! combining devices' searches, removals, and clears.
//!
//! Caller boundary: entry normalization and key derivation
//! (`search-history.js`), the sync-marks storage, locks, and the sync
//! client/store walk stay with the caller, which passes normalized
//! entries with their keys. No JS unit test was mirrored; tests follow
//! the source rules.

use std::collections::BTreeMap;

pub const MARKS_STORAGE_KEY: &str = "opentubex.search-history-sync-marks";
pub const SYNCED_SCOPES_STORAGE_KEY: &str = "opentubex.search-history-synced-scopes";

/// A synced search, named by its key because devices give the same
/// search their own local ID. `sort_text` is the caller's canonical
/// serialization, used to pick alike on every device.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncedSearch {
    pub key: String,
    pub query: String,
    pub last_updated_at: f64,
    pub title: Option<String>,
    pub sort_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Removal {
    pub key: String,
    pub at: f64,
}

/// One device's collection, or its searches with its removals.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchHistorySync {
    /// Newest first after a merge.
    pub entries: Vec<SyncedSearch>,
    pub removals: Vec<Removal>,
    /// When the history was last cleared, or 0.
    pub cleared_at: f64,
}

fn is_time(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// Whether the removals, the clear, or the retention cutoff hide a search.
/// A removal or clear hides searches last made at or before its time.
pub fn is_search_removed(
    last_updated_at: f64,
    key: &str,
    removals: &BTreeMap<String, f64>,
    cleared_at: f64,
    cutoff: Option<f64>,
) -> bool {
    last_updated_at <= cleared_at
        || last_updated_at <= removals.get(key).copied().unwrap_or(0.0)
        || cutoff.is_some_and(|cutoff| last_updated_at < cutoff)
}

/// Removals that still hide something: after the clear and not expired,
/// sorted by key. A removal at or before the clear, or before the
/// retention cutoff, hides no search the clear or retention leaves.
pub fn live_removals(
    removals: &BTreeMap<String, f64>,
    cleared_at: f64,
    cutoff: Option<f64>,
) -> Vec<Removal> {
    removals
        .iter()
        .filter(|(_, at)| **at > cleared_at && cutoff.is_none_or(|cutoff| **at >= cutoff))
        .map(|(key, at)| Removal {
            key: key.clone(),
            at: *at,
        })
        .collect()
}

/// Orders two copies of the same use of a search, the preferred one
/// first: the one with a title, then canonical text order.
fn compare_same_use(a: &SyncedSearch, b: &SyncedSearch) -> std::cmp::Ordering {
    match (a.title.is_none(), b.title.is_none()) {
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        _ => a.sort_text.cmp(&b.sort_text),
    }
}

/// Combine the searches, removals, and clears of devices: the newest use
/// of each search, unless a later removal or clear, or the retention
/// period, hides it. Invalid entries and removals are skipped, as in JS.
pub fn merge_search_history_sync(
    values: &[SearchHistorySync],
    cutoff: Option<f64>,
) -> SearchHistorySync {
    let mut entries: BTreeMap<String, SyncedSearch> = BTreeMap::new();
    let mut removals: BTreeMap<String, f64> = BTreeMap::new();
    let mut cleared_at: f64 = 0.0;
    for value in values {
        if is_time(value.cleared_at) {
            cleared_at = cleared_at.max(value.cleared_at);
        }
        for removal in &value.removals {
            if is_time(removal.at) {
                let slot = removals.entry(removal.key.clone()).or_insert(0.0);
                *slot = slot.max(removal.at);
            }
        }
        for entry in &value.entries {
            if !is_time(entry.last_updated_at) {
                continue;
            }
            let replace = match entries.get(&entry.key) {
                None => true,
                Some(existing) => {
                    entry.last_updated_at > existing.last_updated_at
                        || (entry.last_updated_at == existing.last_updated_at
                            && compare_same_use(entry, existing) == std::cmp::Ordering::Less)
                }
            };
            if replace {
                entries.insert(entry.key.clone(), entry.clone());
            }
        }
    }
    let mut kept: Vec<SyncedSearch> = entries
        .into_values()
        .filter(|entry| {
            !is_search_removed(
                entry.last_updated_at,
                &entry.key,
                &removals,
                cleared_at,
                cutoff,
            )
        })
        .collect();
    kept.sort_by(|a, b| {
        b.last_updated_at
            .partial_cmp(&a.last_updated_at)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.key.cmp(&b.key))
    });
    SearchHistorySync {
        entries: kept,
        removals: live_removals(&removals, cleared_at, cutoff),
        cleared_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(key: &str, at: f64) -> SyncedSearch {
        SyncedSearch {
            key: key.to_string(),
            query: key.to_string(),
            last_updated_at: at,
            title: None,
            sort_text: key.to_string(),
        }
    }

    fn sync(entries: Vec<SyncedSearch>) -> SearchHistorySync {
        SearchHistorySync {
            entries,
            removals: Vec::new(),
            cleared_at: 0.0,
        }
    }

    #[test]
    fn newest_use_wins_and_sorts_newest_first() {
        let merged = merge_search_history_sync(
            &[
                sync(vec![search("a", 10.0), search("b", 30.0)]),
                sync(vec![search("a", 20.0)]),
            ],
            None,
        );
        let keys: Vec<&str> = merged.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["b", "a"]);
        assert_eq!(merged.entries[1].last_updated_at, 20.0);
    }

    #[test]
    fn removal_and_clear_hide_at_or_before() {
        let mut device = sync(vec![
            search("a", 10.0),
            search("b", 20.0),
            search("c", 30.0),
        ]);
        device.removals = vec![Removal {
            key: "b".to_string(),
            at: 20.0,
        }];
        device.cleared_at = 10.0;
        let merged = merge_search_history_sync(&[device], None);
        let keys: Vec<&str> = merged.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["c"]);
        assert_eq!(merged.cleared_at, 10.0);
        // The removal after the clear stays live; one at the clear would not.
        assert_eq!(merged.removals.len(), 1);
    }

    #[test]
    fn cutoff_expires_entries_and_removals() {
        let mut device = sync(vec![search("a", 10.0), search("b", 50.0)]);
        device.removals = vec![
            Removal {
                key: "x".to_string(),
                at: 20.0,
            },
            Removal {
                key: "y".to_string(),
                at: 40.0,
            },
        ];
        let merged = merge_search_history_sync(&[device], Some(40.0));
        let keys: Vec<&str> = merged.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["b"]);
        // Removal exactly at the cutoff is still live.
        assert_eq!(merged.removals.len(), 1);
        assert_eq!(merged.removals[0].key, "y");
    }

    #[test]
    fn same_use_prefers_title_then_text() {
        let mut titled = search("a", 10.0);
        titled.title = Some("Title".to_string());
        titled.sort_text = "z".to_string();
        let merged = merge_search_history_sync(&[sync(vec![search("a", 10.0), titled])], None);
        assert_eq!(merged.entries[0].title.as_deref(), Some("Title"));
    }

    #[test]
    fn invalid_times_are_skipped() {
        let merged = merge_search_history_sync(
            &[sync(vec![
                search("a", 0.0),
                search("b", f64::NAN),
                search("c", 5.0),
            ])],
            None,
        );
        assert_eq!(merged.entries.len(), 1);
        assert_eq!(merged.entries[0].key, "c");
    }
}
