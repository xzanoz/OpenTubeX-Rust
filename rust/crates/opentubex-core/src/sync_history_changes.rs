//! Port of `src/renderer/helpers/sync-history-changes.js`.
//! Tests mirror the tracker cases of `tests/unit/sync-history-changes.test.mjs`
//! (the merge cases belong to `sync-history-merge.js`).

use std::collections::HashSet;

/// A history store mutation, named as in the JS store.
#[derive(Debug, Clone, PartialEq)]
pub enum Mutation {
    SetHistoryDeferred,
    /// Record video IDs being merged in.
    MergeHistoryEntriesById(Vec<String>),
    UpsertToHistoryCache(String),
    UpdateRecordWatchProgressInHistoryCache(String),
    RemoveFromHistoryCacheById(String),
    RemoveMultipleFromHistoryCache(Vec<String>),
    ApplyHistorySyncChanges {
        insertions: Vec<String>,
        updates: Vec<String>,
        deletions: Vec<String>,
    },
    UpdateRecordLastViewedPlaylistIdInHistoryCache(String),
    UnsetRecordsLastViewedPlaylistIdInHistoryCache(Vec<String>),
    /// Playlist IDs; which records they touch is unknown.
    UnsetRecordsLastViewedPlaylistIdsInHistoryCache(Vec<String>),
    /// Any other mutation: any record may have changed.
    Other,
}

impl Mutation {
    /// Mutations that change only fields history sync does not carry.
    fn is_unsynced(&self) -> bool {
        matches!(
            self,
            Mutation::SetHistoryDeferred
                | Mutation::MergeHistoryEntriesById(_)
                | Mutation::UpdateRecordLastViewedPlaylistIdInHistoryCache(_)
                | Mutation::UnsetRecordsLastViewedPlaylistIdInHistoryCache(_)
                | Mutation::UnsetRecordsLastViewedPlaylistIdsInHistoryCache(_)
        )
    }

    /// The changed video IDs, or `None` when any record may have changed.
    fn changed_video_ids(&self) -> Option<Vec<String>> {
        match self {
            Mutation::SetHistoryDeferred => Some(Vec::new()),
            Mutation::MergeHistoryEntriesById(ids) => Some(ids.clone()),
            Mutation::UpsertToHistoryCache(id)
            | Mutation::UpdateRecordWatchProgressInHistoryCache(id)
            | Mutation::RemoveFromHistoryCacheById(id)
            | Mutation::UpdateRecordLastViewedPlaylistIdInHistoryCache(id) => {
                Some(vec![id.clone()])
            }
            Mutation::RemoveMultipleFromHistoryCache(ids) => Some(ids.clone()),
            Mutation::ApplyHistorySyncChanges {
                insertions,
                updates,
                deletions,
            } => Some(
                insertions
                    .iter()
                    .chain(updates)
                    .chain(deletions)
                    .cloned()
                    .collect(),
            ),
            Mutation::UnsetRecordsLastViewedPlaylistIdInHistoryCache(ids) => Some(ids.clone()),
            Mutation::UnsetRecordsLastViewedPlaylistIdsInHistoryCache(_) | Mutation::Other => None,
        }
    }
}

/// Records which history entries changed since the last sync took them, so a
/// sync can merge only those entries. Everything counts as changed until the
/// first sync takes the changes, because the tracker cannot know what happened
/// before it was created.
#[derive(Debug)]
pub struct HistoryChangeTracker {
    /// `None` means every entry may have changed.
    changed: Option<HashSet<String>>,
    watchers: Vec<Option<(usize, Option<HashSet<String>>)>>,
    next_watcher: usize,
}

impl Default for HistoryChangeTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryChangeTracker {
    pub fn new() -> Self {
        Self {
            changed: None,
            watchers: Vec::new(),
            next_watcher: 0,
        }
    }

    pub fn record(&mut self, mutation: &Mutation) {
        let ids = mutation.changed_video_ids();
        for watcher in self.watchers.iter_mut().flatten() {
            match (&ids, &mut watcher.1) {
                (None, seen) => *seen = None,
                (Some(ids), Some(seen)) => seen.extend(ids.iter().cloned()),
                (Some(_), None) => {}
            }
        }
        if mutation.is_unsynced() {
            return;
        }
        match (&ids, &mut self.changed) {
            (Some(ids), Some(changed)) => changed.extend(ids.iter().cloned()),
            (None, changed) => *changed = None,
            (Some(_), None) => {}
        }
    }

    /// The changes so far, which are then cleared.
    pub fn take(&mut self) -> Option<HashSet<String>> {
        self.changed.replace(HashSet::new())
    }

    /// Restores changes a failed sync took.
    pub fn restore(&mut self, taken: Option<HashSet<String>>) {
        match (taken, &mut self.changed) {
            (Some(taken), Some(changed)) => changed.extend(taken),
            _ => self.changed = None,
        }
    }

    /// Collects the entries changed from now on, including fields sync does
    /// not carry, so a sync can tell whether its result would overwrite an
    /// edit. Returns a watcher id for [`Self::watcher_changed`] and
    /// [`Self::stop_watching`].
    pub fn watch(&mut self) -> usize {
        let id = self.next_watcher;
        self.next_watcher += 1;
        self.watchers.push(Some((id, Some(HashSet::new()))));
        id
    }

    pub fn watcher_changed(&self, id: usize) -> Option<&HashSet<String>> {
        self.watchers
            .iter()
            .flatten()
            .find(|watcher| watcher.0 == id)
            .and_then(|watcher| watcher.1.as_ref())
    }

    pub fn stop_watching(&mut self, id: usize) {
        for watcher in &mut self.watchers {
            if watcher.as_ref().is_some_and(|watcher| watcher.0 == id) {
                *watcher = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(ids: Option<&HashSet<String>>) -> Vec<String> {
        let mut ids: Vec<String> = ids.unwrap().iter().cloned().collect();
        ids.sort();
        ids
    }

    #[test]
    fn history_changes_are_tracked_by_video_id_until_a_mutation_may_change_any_entry() {
        let mut tracker = HistoryChangeTracker::new();
        // Nothing is known before the first sync takes the changes.
        assert_eq!(tracker.take(), None);
        tracker.record(&Mutation::UpsertToHistoryCache("a".into()));
        tracker.record(&Mutation::UpdateRecordWatchProgressInHistoryCache(
            "b".into(),
        ));
        tracker.record(&Mutation::RemoveFromHistoryCacheById("c".into()));
        tracker.record(&Mutation::RemoveMultipleFromHistoryCache(vec!["d".into()]));
        tracker.record(&Mutation::ApplyHistorySyncChanges {
            insertions: vec!["e".into()],
            updates: vec!["f".into()],
            deletions: vec!["g".into()],
        });
        tracker.record(&Mutation::UpdateRecordLastViewedPlaylistIdInHistoryCache(
            "h".into(),
        ));
        let taken = tracker.take();
        assert_eq!(sorted(taken.as_ref()), ["a", "b", "c", "d", "e", "f", "g"]);
        assert_eq!(sorted(tracker.take().as_ref()), Vec::<String>::new());

        tracker.record(&Mutation::UpsertToHistoryCache("z".into()));
        tracker.restore(taken);
        assert_eq!(
            sorted(tracker.take().as_ref()),
            ["a", "b", "c", "d", "e", "f", "g", "z"]
        );
        tracker.record(&Mutation::Other); // setHistoryCacheSorted
        tracker.record(&Mutation::UpsertToHistoryCache("y".into()));
        assert_eq!(tracker.take(), None);
        tracker.restore(Some(["x".to_string()].into()));
        tracker.restore(None);
        assert_eq!(tracker.take(), None);
    }

    #[test]
    fn watching_history_changes_includes_fields_sync_does_not_carry() {
        let mut tracker = HistoryChangeTracker::new();
        tracker.take();
        let edits = tracker.watch();
        tracker.record(&Mutation::UpdateRecordWatchProgressInHistoryCache(
            "a".into(),
        ));
        tracker.record(&Mutation::UpdateRecordLastViewedPlaylistIdInHistoryCache(
            "b".into(),
        ));
        tracker.record(&Mutation::UnsetRecordsLastViewedPlaylistIdInHistoryCache(
            vec!["c".into()],
        ));
        assert_eq!(sorted(tracker.watcher_changed(edits)), ["a", "b", "c"]);
        assert_eq!(sorted(tracker.take().as_ref()), ["a"]);
        tracker.record(&Mutation::UnsetRecordsLastViewedPlaylistIdsInHistoryCache(
            vec!["playlist".into()],
        ));
        assert_eq!(tracker.watcher_changed(edits), None);
        tracker.stop_watching(edits);
        let later = tracker.watch();
        tracker.record(&Mutation::UpsertToHistoryCache("d".into()));
        assert_eq!(tracker.watcher_changed(edits), None);
        assert_eq!(sorted(tracker.watcher_changed(later)), ["d"]);
        tracker.stop_watching(later);
    }
}
