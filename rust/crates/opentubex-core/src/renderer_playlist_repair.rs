//! Port of `src/renderer/helpers/playlistRepair.js`: the renderer
//! wiring that starts a playlist metadata repair for a selected set
//! of playlists. The repair engine itself is
//! [`crate::playlist_repair`] / [`crate::history_repair`]; this
//! module is only the selection, deduplication, and patch shaping
//! the helper performs before handing work to that engine.
//!
//! Caller boundary: the Vuex store (`getAllPlaylists`,
//! `repairPlaylistMetadata` dispatch), Vue reactivity (the computed
//! lookup that reacts to entries being removed, replaced, or
//! repaired mid-request), fetching metadata, and the shared repair
//! state stay with the caller. The caller re-runs
//! [`records_by_id`] on the current playlists whenever it needs a
//! fresh lookup, as the computed does. No JavaScript unit test
//! covers this helper, so tests follow its code. Preserved quirk:
//! deduplication is a JS `Map` keyed by video ID, so a later
//! occurrence replaces the record but keeps the first occurrence's
//! position.

use std::collections::HashSet;

/// Records saved per batch (`saveBatchSize: 100`).
pub const SAVE_BATCH_SIZE: usize = 100;

/// One selected playlist as the helper sees it: its ID. Video
/// entries come from the caller's repair-records extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRef {
    pub id: String,
}

/// Options of `startPlaylistRepair({ playlistIds, useCookies })`;
/// `use_cookies` defaults to `false` in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOptions {
    pub playlist_ids: Vec<String>,
    pub use_cookies: bool,
}

impl StartOptions {
    pub fn new(playlist_ids: Vec<String>) -> Self {
        Self {
            playlist_ids,
            use_cookies: false,
        }
    }
}

/// The playlists a repair run covers: those whose ID is selected,
/// in store order. Duplicate selected IDs select a playlist once,
/// as the source builds a `Set` first.
pub fn selected_playlists<'a>(
    all_playlists: &'a [PlaylistRef],
    playlist_ids: &[String],
) -> Vec<&'a PlaylistRef> {
    let selected: HashSet<&str> = playlist_ids.iter().map(String::as_str).collect();
    all_playlists
        .iter()
        .filter(|playlist| selected.contains(playlist.id.as_str()))
        .collect()
}

/// Deduplicate repair records by video ID with JS `Map` semantics:
/// the last record for an ID wins, at the first occurrence's
/// position. `records` is the caller's flattened
/// `playlistRepairRecords(selected playlists)` output.
pub fn records_by_id<T: Clone>(records: &[(String, T)]) -> Vec<(String, T)> {
    let mut deduped: Vec<(String, T)> = Vec::new();
    for (video_id, record) in records {
        match deduped.iter_mut().find(|(id, _)| id == video_id) {
            Some(slot) => slot.1 = record.clone(),
            None => deduped.push((video_id.clone(), record.clone())),
        }
    }
    deduped
}

/// Look one record up in a deduplicated list, as
/// `recordsById.value.get(id)` does during a run.
pub fn get_record<'a, T>(records: &'a [(String, T)], video_id: &str) -> Option<&'a T> {
    records
        .iter()
        .find(|(id, _)| id == video_id)
        .map(|(_, record)| record)
}

/// A metadata patch for one saved occurrence: the public metadata
/// with the occurrence's own video ID forced over it
/// (`{ ...metadata, videoId: video.videoId }`), so each occurrence
/// is patched in the datastore as it currently stands rather than
/// from a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairPatch<M> {
    pub metadata: M,
    pub video_id: String,
}

pub fn create_patch<M>(video_id: &str, metadata: M) -> RepairPatch<M> {
    RepairPatch {
        metadata,
        video_id: video_id.to_string(),
    }
}

/// What the caller passes to the repair engine for one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairRun<M> {
    pub use_cookies: bool,
    pub records: Vec<(String, M)>,
    pub save_batch_size: usize,
    /// Playlist IDs the save dispatch targets, as selected.
    pub playlist_ids: Vec<String>,
}

/// Build the run inputs from the current playlists and their
/// extracted records, mirroring `startPlaylistRepair`.
pub fn plan_run<M: Clone>(options: &StartOptions, records: &[(String, M)]) -> RepairRun<M> {
    RepairRun {
        use_cookies: options.use_cookies,
        records: records_by_id(records),
        save_batch_size: SAVE_BATCH_SIZE,
        playlist_ids: options.playlist_ids.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlists(ids: &[&str]) -> Vec<PlaylistRef> {
        ids.iter()
            .map(|id| PlaylistRef { id: id.to_string() })
            .collect()
    }

    #[test]
    fn selection_keeps_store_order_and_dedupes_ids() {
        let all = playlists(&["a", "b", "c"]);
        let selected = selected_playlists(&all, &["c".into(), "a".into(), "c".into()]);
        let ids: Vec<&str> = selected.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["a", "c"]);
        assert!(selected_playlists(&all, &[]).is_empty());
        assert!(selected_playlists(&all, &["missing".into()]).is_empty());
    }

    #[test]
    fn records_dedupe_like_a_js_map() {
        let records = vec![
            ("v1".to_string(), 1),
            ("v2".to_string(), 2),
            ("v1".to_string(), 3),
        ];
        assert_eq!(
            records_by_id(&records),
            vec![("v1".to_string(), 3), ("v2".to_string(), 2)]
        );
        assert_eq!(get_record(&records_by_id(&records), "v1"), Some(&3));
        assert_eq!(get_record(&records, "nope"), None);
    }

    #[test]
    fn patch_forces_the_occurrence_video_id() {
        let patch = create_patch("v9", "metadata");
        assert_eq!(patch.video_id, "v9");
        assert_eq!(patch.metadata, "metadata");
    }

    #[test]
    fn plan_defaults_and_batch_size() {
        let options = StartOptions::new(vec!["a".into()]);
        assert!(!options.use_cookies);
        let run = plan_run(&options, &[("v1".to_string(), 1)]);
        assert_eq!(run.save_batch_size, 100);
        assert_eq!(run.playlist_ids, ["a"]);
        assert_eq!(run.records.len(), 1);
    }
}
