//! The history Vuex module's pure rules, ported from
//! `src/renderer/store/modules/history.js`: the expired-record check,
//! the mutation sets that gate revision bumps, the record rebase, and
//! the deferred-load decision.
//!
//! Caller boundary: the caller owns the store, the datastore handlers,
//! and reactivity. It passes record fields in as plain values (record
//! fields as their `JSON.stringify` text, which is what the rebase
//! compares) and applies the returned fields to its own record object.
//! Loading, dispatching, and the continue-watching cache stay with the
//! caller; only the decisions they branch on live here.

/// Mutations that keep every record's identity, channel, and watched
/// status, so views derived from those skip the frequent playback
/// saves.
pub const PLAYBACK_MUTATIONS: &[&str] = &[
    "setHistoryDeferred",
    "updateRecordWatchProgressInHistoryCache",
    "updateRecordLastViewedPlaylistIdInHistoryCache",
    "unsetRecordsLastViewedPlaylistIdInHistoryCache",
    "unsetRecordsLastViewedPlaylistIdsInHistoryCache",
];

/// Mutations that can change the continue-watching shelf by adding or
/// removing a record.
pub const CONTINUE_WATCHING_MUTATIONS: &[&str] = &[
    "setHistoryCacheSorted",
    "upsertToHistoryCache",
    "removeFromHistoryCacheById",
    "removeMultipleFromHistoryCache",
    "applyHistorySyncChanges",
];

pub fn is_playback_mutation(name: &str) -> bool {
    PLAYBACK_MUTATIONS.contains(&name)
}

pub fn is_continue_watching_mutation(name: &str) -> bool {
    CONTINUE_WATCHING_MUTATIONS.contains(&name)
}

/// `hasExpiredHistory`: whether any record was watched before the
/// retention cutoff, so the datastore's cleanup query can be skipped
/// when nothing has expired. A record without a watch time (`None`)
/// never matches, and neither does a `NaN` watch time, matching the
/// JavaScript `<` comparison.
pub fn has_expired_history(time_watched: &[Option<f64>], cutoff: f64) -> bool {
    time_watched
        .iter()
        .any(|time| time.is_some_and(|time| time < cutoff))
}

/// `rebaseHistoryRecord`: applies the fields `record` changed from the
/// `base` entry it was built from to the `current` entry. A field is
/// taken from `record` when it is listed in `explicit_fields` or its
/// value differs from `base`; fields `record` left out of `base` are
/// removed. Without a current entry the record itself is the result.
/// Field order follows the JavaScript object: current's fields keep
/// their positions, new fields append in record order.
pub fn rebase_history_record(
    record: &[(&str, &str)],
    base: &[(&str, &str)],
    current: Option<&[(&str, &str)]>,
    explicit_fields: &[&str],
) -> Vec<(String, String)> {
    let Some(current) = current else {
        return record
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
    };
    let mut rebased: Vec<(String, String)> = current
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    for (key, value) in record {
        let base_value = base.iter().find(|(base_key, _)| base_key == key);
        if explicit_fields.contains(key) || base_value.is_none_or(|(_, base)| base != value) {
            match rebased
                .iter_mut()
                .find(|(rebased_key, _)| rebased_key == key)
            {
                Some(entry) => entry.1 = value.to_string(),
                None => rebased.push((key.to_string(), value.to_string())),
            }
        }
    }
    rebased.retain(|(key, _)| {
        !base.iter().any(|(base_key, _)| base_key == key)
            || record.iter().any(|(record_key, _)| record_key == key)
    });
    rebased
}

/// How `ensureHistoryLoaded` proceeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryLoad {
    /// Nothing was deferred; history is already writable.
    AlreadyLoaded,
    /// A load for the current data scope is already running; await it.
    AwaitRunningLoad,
    /// Dispatch a fresh `grabHistory`.
    StartLoad,
}

/// The `ensureHistoryLoaded` decision: a deferred load is awaited only
/// when the running load promise belongs to the current data scope.
pub fn history_load(deferred: bool, load_running: bool, load_scope_matches: bool) -> HistoryLoad {
    if !deferred {
        HistoryLoad::AlreadyLoaded
    } else if load_running && load_scope_matches {
        HistoryLoad::AwaitRunningLoad
    } else {
        HistoryLoad::StartLoad
    }
}

/// The module's initial revision counters and deferred flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HistoryStoreState {
    pub history_entries_revision: u64,
    pub continue_watching_revision: u64,
    pub history_deferred: bool,
    /// Changes when the progress of a continue-watching record changes.
    pub continue_watching_progress_revision: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutation_sets_match_source() {
        assert!(is_playback_mutation("setHistoryDeferred"));
        assert!(is_playback_mutation(
            "unsetRecordsLastViewedPlaylistIdsInHistoryCache"
        ));
        assert!(!is_playback_mutation("upsertToHistoryCache"));
        assert!(is_continue_watching_mutation("applyHistorySyncChanges"));
        assert!(!is_continue_watching_mutation(
            "updateRecordWatchProgressInHistoryCache"
        ));
        assert_eq!(PLAYBACK_MUTATIONS.len(), 5);
        assert_eq!(CONTINUE_WATCHING_MUTATIONS.len(), 5);
    }

    #[test]
    fn expired_history_needs_a_watch_time_before_the_cutoff() {
        assert!(!has_expired_history(&[], 100.0));
        assert!(!has_expired_history(&[None, Some(100.0)], 100.0));
        assert!(!has_expired_history(&[Some(f64::NAN)], 100.0));
        assert!(has_expired_history(&[None, Some(99.0)], 100.0));
    }

    #[test]
    fn rebase_without_current_returns_the_record() {
        let record = [("title", "\"a\"")];
        assert_eq!(
            rebase_history_record(&record, &[], None, &[]),
            [("title".to_string(), "\"a\"".to_string())]
        );
    }

    #[test]
    fn rebase_applies_changed_and_explicit_fields_only() {
        let base = [("title", "\"old\""), ("progress", "10"), ("gone", "1")];
        let record = [("title", "\"old\""), ("progress", "20")];
        let current = [
            ("title", "\"renamed elsewhere\""),
            ("progress", "15"),
            ("gone", "1"),
            ("extra", "true"),
        ];
        assert_eq!(
            rebase_history_record(&record, &base, Some(&current), &[]),
            [
                ("title".to_string(), "\"renamed elsewhere\"".to_string()),
                ("progress".to_string(), "20".to_string()),
                ("extra".to_string(), "true".to_string()),
            ]
        );
        // An explicit field wins even when it equals the base value.
        let rebased = rebase_history_record(&record, &base, Some(&current), &["title"]);
        assert_eq!(rebased[0].1, "\"old\"");
    }

    #[test]
    fn rebase_appends_new_fields_in_record_order() {
        let record = [("b", "2"), ("a", "1")];
        let current = [("id", "\"x\"")];
        assert_eq!(
            rebase_history_record(&record, &[], Some(&current), &[]),
            [
                ("id".to_string(), "\"x\"".to_string()),
                ("b".to_string(), "2".to_string()),
                ("a".to_string(), "1".to_string()),
            ]
        );
    }

    #[test]
    fn deferred_load_decision() {
        assert_eq!(
            history_load(false, false, false),
            HistoryLoad::AlreadyLoaded
        );
        assert_eq!(
            history_load(true, true, true),
            HistoryLoad::AwaitRunningLoad
        );
        assert_eq!(history_load(true, true, false), HistoryLoad::StartLoad);
        assert_eq!(history_load(true, false, true), HistoryLoad::StartLoad);
    }

    #[test]
    fn initial_state_is_zeroed_and_not_deferred() {
        let state = HistoryStoreState::default();
        assert_eq!(state.history_entries_revision, 0);
        assert!(!state.history_deferred);
    }
}
