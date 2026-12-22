//! Port of `src/renderer/store/modules/recommendations.js` (pure
//! logic).
//!
//! Caller boundary: the datastore handlers, the data scope, and
//! dispatching stay with the caller; this module owns the state
//! shape, the update mutation, and the decisions the actions make
//! before touching the datastore. Each profile's evidence has its
//! own epoch and revisions, so a stale or foreign-epoch update
//! never lands. There is no JavaScript unit test for this module
//! itself; the tests below follow the source branches.

/// One recommendation record; the caller keeps its other fields in
/// `data`, the store only keys records by `videoId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecommendationRecord<T> {
    pub video_id: String,
    pub data: T,
}

/// An update from the datastore: either a full `records` snapshot
/// for `epoch`, or one `record` plus `removed` ids within the
/// current epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecommendationUpdate<T> {
    pub revision: i64,
    pub epoch: Option<String>,
    pub records: Option<Vec<RecommendationRecord<T>>>,
    pub record: Option<RecommendationRecord<T>>,
    pub removed: Vec<String>,
}

/// The module state. A fresh or cleared state has no records, no
/// epoch, and revision `-1`, so a first update at revision `0`
/// lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecommendationsState<T> {
    records: Vec<RecommendationRecord<T>>,
    epoch: Option<String>,
    revision: i64,
}

impl<T> Default for RecommendationsState<T> {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            epoch: None,
            revision: -1,
        }
    }
}

impl<T> RecommendationsState<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `getRecommendationRecords`: `Object.values(...)`, in
    /// first-insertion order.
    pub fn records(&self) -> &[RecommendationRecord<T>] {
        &self.records
    }

    /// `getRecommendationEpoch`.
    pub fn epoch(&self) -> Option<&str> {
        self.epoch.as_deref()
    }

    pub fn revision(&self) -> i64 {
        self.revision
    }

    /// `applyRecommendationUpdate`. Returns whether the update
    /// landed; a rejected update leaves the state, including the
    /// revision, untouched.
    pub fn apply_update(&mut self, update: RecommendationUpdate<T>) -> bool {
        if update.revision < self.revision {
            return false;
        }
        if let Some(records) = update.records {
            // `Object.fromEntries`: a repeated videoId keeps its
            // first position and takes the last record.
            let mut deduped: Vec<RecommendationRecord<T>> = Vec::new();
            for record in records {
                if let Some(existing) = deduped
                    .iter_mut()
                    .find(|kept| kept.video_id == record.video_id)
                {
                    *existing = record;
                } else {
                    deduped.push(record);
                }
            }
            self.records = deduped;
            self.epoch = update.epoch;
        } else if update.epoch == self.epoch {
            if let Some(record) = update.record {
                if let Some(existing) = self
                    .records
                    .iter_mut()
                    .find(|kept| kept.video_id == record.video_id)
                {
                    *existing = record;
                } else {
                    self.records.push(record);
                }
            }
            self.records
                .retain(|kept| !update.removed.contains(&kept.video_id));
        } else {
            return false;
        }
        self.revision = update.revision;
        true
    }

    /// `clearRecommendationState`.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// What `receiveRecommendationUpdate` does with an update: a
/// partial update from another epoch reloads first, anything else
/// (including no update at all) commits straight to the mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiveAction {
    LoadRecommendations,
    ApplyUpdate,
}

pub fn receive_action<T>(
    state: &RecommendationsState<T>,
    update: Option<&RecommendationUpdate<T>>,
) -> ReceiveAction {
    match update {
        Some(update) if update.records.is_none() && update.epoch.as_deref() != state.epoch() => {
            ReceiveAction::LoadRecommendations
        }
        _ => ReceiveAction::ApplyUpdate,
    }
}

/// `loadRecommendations` reuses the in-flight request only while it
/// belongs to the same data scope.
pub fn should_start_load(loading_scope: Option<&str>, scope: &str) -> bool {
    loading_scope != Some(scope)
}

/// A finished load commits only while its scope is still the
/// current one.
pub fn should_commit_load(load_scope: &str, current_scope: &str) -> bool {
    load_scope == current_scope
}

/// `recordRecommendationEvent` records only while home
/// recommendations and history remembering are both on; the caller
/// checks again after any load it had to wait for.
pub fn should_record_event(enable_home_recommendations: bool, remember_history: bool) -> bool {
    enable_home_recommendations && remember_history
}

/// The epoch a recorded event carries: its own when it has one,
/// otherwise the state's (`event.epoch ?? state.recommendationEpoch`).
pub fn event_epoch<'a>(
    event_epoch: Option<&'a str>,
    state_epoch: Option<&'a str>,
) -> Option<&'a str> {
    event_epoch.or(state_epoch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(video_id: &str, data: i32) -> RecommendationRecord<i32> {
        RecommendationRecord {
            video_id: video_id.to_string(),
            data,
        }
    }

    fn snapshot(
        revision: i64,
        epoch: Option<&str>,
        records: Vec<RecommendationRecord<i32>>,
    ) -> RecommendationUpdate<i32> {
        RecommendationUpdate {
            revision,
            epoch: epoch.map(str::to_string),
            records: Some(records),
            record: None,
            removed: Vec::new(),
        }
    }

    fn partial(
        revision: i64,
        epoch: Option<&str>,
        record: Option<RecommendationRecord<i32>>,
        removed: Vec<&str>,
    ) -> RecommendationUpdate<i32> {
        RecommendationUpdate {
            revision,
            epoch: epoch.map(str::to_string),
            records: None,
            record,
            removed: removed.into_iter().map(str::to_string).collect(),
        }
    }

    #[test]
    fn snapshot_replaces_records_and_epoch() {
        let mut state = RecommendationsState::new();
        assert!(state.apply_update(snapshot(
            0,
            Some("epoch-a"),
            vec![record("v1", 1), record("v2", 2), record("v1", 3)],
        )));
        assert_eq!(state.records(), [record("v1", 3), record("v2", 2)]);
        assert_eq!(state.epoch(), Some("epoch-a"));
        assert_eq!(state.revision(), 0);
    }

    #[test]
    fn older_revision_is_rejected_without_touching_state() {
        let mut state = RecommendationsState::new();
        assert!(state.apply_update(snapshot(5, Some("epoch-a"), vec![record("v1", 1)])));
        assert!(!state.apply_update(snapshot(4, Some("epoch-b"), vec![record("v2", 2)])));
        assert_eq!(state.records(), [record("v1", 1)]);
        assert_eq!(state.epoch(), Some("epoch-a"));
        assert_eq!(state.revision(), 5);
    }

    #[test]
    fn partial_update_upserts_and_removes_within_the_epoch() {
        let mut state = RecommendationsState::new();
        assert!(state.apply_update(snapshot(
            0,
            Some("epoch-a"),
            vec![record("v1", 1), record("v2", 2)],
        )));
        assert!(state.apply_update(partial(
            1,
            Some("epoch-a"),
            Some(record("v2", 20)),
            vec!["v1", "missing"],
        )));
        assert_eq!(state.records(), [record("v2", 20)]);
        assert_eq!(state.revision(), 1);
    }

    #[test]
    fn partial_update_from_another_epoch_is_rejected() {
        let mut state = RecommendationsState::new();
        assert!(state.apply_update(snapshot(0, Some("epoch-a"), vec![record("v1", 1)])));
        assert!(!state.apply_update(partial(1, Some("epoch-b"), Some(record("v2", 2)), vec![])));
        assert_eq!(state.records(), [record("v1", 1)]);
        assert_eq!(state.revision(), 0);
    }

    #[test]
    fn partial_update_without_any_epoch_lands_on_a_fresh_state() {
        let mut state: RecommendationsState<i32> = RecommendationsState::new();
        assert!(state.apply_update(partial(0, None, Some(record("v1", 1)), vec![])));
        assert_eq!(state.records(), [record("v1", 1)]);
        assert_eq!(state.epoch(), None);
    }

    #[test]
    fn clear_restores_the_fresh_state() {
        let mut state = RecommendationsState::new();
        assert!(state.apply_update(snapshot(3, Some("epoch-a"), vec![record("v1", 1)])));
        state.clear();
        assert!(state.records().is_empty());
        assert_eq!(state.epoch(), None);
        assert_eq!(state.revision(), -1);
    }

    #[test]
    fn receive_reloads_only_for_a_foreign_partial_update() {
        let mut state = RecommendationsState::new();
        assert!(state.apply_update(snapshot(0, Some("epoch-a"), vec![])));
        let foreign = partial(1, Some("epoch-b"), None, vec![]);
        let same = partial(1, Some("epoch-a"), None, vec![]);
        let full = snapshot(1, Some("epoch-b"), vec![]);
        assert_eq!(
            receive_action(&state, Some(&foreign)),
            ReceiveAction::LoadRecommendations
        );
        assert_eq!(
            receive_action(&state, Some(&same)),
            ReceiveAction::ApplyUpdate
        );
        assert_eq!(
            receive_action(&state, Some(&full)),
            ReceiveAction::ApplyUpdate
        );
        assert_eq!(
            receive_action::<i32>(&state, None),
            ReceiveAction::ApplyUpdate
        );
    }

    #[test]
    fn load_dedupes_by_scope_and_commits_only_while_current() {
        assert!(should_start_load(None, "profile-a"));
        assert!(!should_start_load(Some("profile-a"), "profile-a"));
        assert!(should_start_load(Some("profile-a"), "profile-b"));
        assert!(should_commit_load("profile-a", "profile-a"));
        assert!(!should_commit_load("profile-a", "profile-b"));
    }

    #[test]
    fn recording_needs_both_settings_and_prefers_the_event_epoch() {
        assert!(should_record_event(true, true));
        assert!(!should_record_event(true, false));
        assert!(!should_record_event(false, true));
        assert_eq!(event_epoch(Some("event"), Some("state")), Some("event"));
        assert_eq!(event_epoch(None, Some("state")), Some("state"));
        assert_eq!(event_epoch(None, None), None);
    }
}
