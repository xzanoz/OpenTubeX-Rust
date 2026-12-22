//! Port of `src/renderer/composables/usePlaylistItemEditing.js`
//! (pure logic).
//!
//! Caller boundary: the store dispatches, toasts, timers, drag and
//! loading watchers, data-scope holding, thumbnail URLs, and the
//! ordered-items helpers (`applyEntryOrder`, `droppedIndex`) stay
//! with the caller, which passes their results in. The JS unit test
//! drives the composable with a fake store; the tests below follow
//! the same branches on plain entries.

/// How long a removal can be undone.
pub const UNDO_TIMEOUT_MS: u64 = 5000;

pub const UPDATE_FAILED_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast[\"There was an issue with updating this playlist.\"]";
pub const REMOVAL_FAILED_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast.There was a problem with removing this video";
pub const NO_VIDEOS_TO_REMOVE_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast[\"There were no videos to remove.\"]";
pub const VIDEOS_REMOVED_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast.{videoCount} video(s) have been removed";
pub const VIDEO_REMOVED_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast.Video has been removed";
pub const VIDEO_REMOVED_UNDO_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast[\"Video has been removed. Click here to undo.\"]";
pub const CANNOT_MOVE_UP_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast[\"This video cannot be moved up.\"]";
pub const CANNOT_MOVE_DOWN_LABEL_KEY: &str =
    "User Playlists.SinglePlaylistView.Toast[\"This video cannot be moved down.\"]";
pub const ERROR_ICON_NAME: &str = "circle-exclamation";
pub const TRASH_ICON_NAME: &str = "trash";

/// One playlist entry, by the IDs the editing logic matches on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub video_id: String,
    pub playlist_item_id: String,
}

impl Entry {
    pub fn new(video_id: &str, playlist_item_id: &str) -> Self {
        Self {
            video_id: video_id.to_string(),
            playlist_item_id: playlist_item_id.to_string(),
        }
    }
}

/// The index of an entry by video and playlist item ID, or -1.
pub fn index_of(entries: &[Entry], video_id: &str, playlist_item_id: &str) -> Option<usize> {
    entries
        .iter()
        .position(|entry| entry.video_id == video_id && entry.playlist_item_id == playlist_item_id)
}

/// Which entry's thumbnail is read: the matching entry of the named
/// playlist (by playlist item ID when given, else by video ID), or
/// a bare video-ID fallback when there is no such entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailEntry {
    Found(usize),
    Fallback,
}

pub fn thumbnail_entry(
    playlist_entries: Option<&[Entry]>,
    video_id: &str,
    playlist_item_id: Option<&str>,
) -> ThumbnailEntry {
    let found = playlist_entries.and_then(|entries| {
        entries.iter().position(|entry| match playlist_item_id {
            Some(item_id) => entry.playlist_item_id == item_id,
            None => entry.video_id == video_id,
        })
    });
    match found {
        Some(index) => ThumbnailEntry::Found(index),
        None => ThumbnailEntry::Fallback,
    }
}

/// The watched entries of a playlist, as the removal dispatch takes
/// them: playlist item IDs and video IDs in playlist order.
pub fn watched_removal(entries: &[Entry], watched: &[bool]) -> (Vec<String>, Vec<String>) {
    let mut playlist_item_ids = Vec::new();
    let mut video_ids = Vec::new();
    for (entry, is_watched) in entries.iter().zip(watched) {
        if *is_watched {
            playlist_item_ids.push(entry.playlist_item_id.clone());
            video_ids.push(entry.video_id.clone());
        }
    }
    (playlist_item_ids, video_ids)
}

/// What moving an entry does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveOutcome {
    /// The new order of all entries, to show and save.
    Moved(Vec<Entry>),
    /// The entry is not among the shown entries.
    NotShown,
    /// Already at the edge; the toast key says which way.
    CannotMove(&'static str),
}

/// Swaps a video with the one shown next to it (`offset` -1 or 1).
/// Entries that are not shown keep their places: the swap happens
/// at the two entries' places in the full list.
pub fn swap_with_shown_neighbor(
    entries: &[Entry],
    shown: &[Entry],
    video_id: &str,
    playlist_item_id: &str,
    offset: i32,
) -> MoveOutcome {
    let Some(shown_index) = index_of(shown, video_id, playlist_item_id) else {
        return MoveOutcome::NotShown;
    };
    let neighbor_index = shown_index as i32 + offset;
    let neighbor = if neighbor_index < 0 {
        None
    } else {
        shown.get(neighbor_index as usize)
    };
    let Some(neighbor) = neighbor else {
        return MoveOutcome::CannotMove(if offset < 0 {
            CANNOT_MOVE_UP_LABEL_KEY
        } else {
            CANNOT_MOVE_DOWN_LABEL_KEY
        });
    };
    let index = entries
        .iter()
        .position(|entry| entry.playlist_item_id == playlist_item_id);
    let neighbor_place = entries
        .iter()
        .position(|entry| entry.playlist_item_id == neighbor.playlist_item_id);
    let (Some(index), Some(neighbor_place)) = (index, neighbor_place) else {
        return MoveOutcome::NotShown;
    };
    let mut reordered = entries.to_vec();
    reordered.swap(index, neighbor_place);
    MoveOutcome::Moved(reordered)
}

/// Moves the entry at `index` to `target_index`, as the source's
/// splice pair does. Both indexes are in range.
pub fn move_entry(entries: &[Entry], index: usize, target_index: usize) -> Vec<Entry> {
    let mut reordered = entries.to_vec();
    let entry = reordered.remove(index);
    reordered.insert(target_index, entry);
    reordered
}

pub fn move_to_top(entries: &[Entry], video_id: &str, playlist_item_id: &str) -> MoveOutcome {
    match index_of(entries, video_id, playlist_item_id) {
        None => MoveOutcome::NotShown,
        Some(0) => MoveOutcome::CannotMove(CANNOT_MOVE_UP_LABEL_KEY),
        Some(index) => MoveOutcome::Moved(move_entry(entries, index, 0)),
    }
}

pub fn move_to_bottom(entries: &[Entry], video_id: &str, playlist_item_id: &str) -> MoveOutcome {
    match index_of(entries, video_id, playlist_item_id) {
        None => MoveOutcome::NotShown,
        Some(index) if index == entries.len() - 1 => {
            MoveOutcome::CannotMove(CANNOT_MOVE_DOWN_LABEL_KEY)
        }
        Some(index) => MoveOutcome::Moved(move_entry(entries, index, entries.len() - 1)),
    }
}

/// The shown order after a drop, given the dropped index the
/// ordered-items helper computed. `None` when the entry is not
/// shown, the drop has no index, or it lands where it started; the
/// caller applies the shown order to all entries.
pub fn dropped_shown_order(
    shown: &[Entry],
    playlist_item_id: &str,
    dropped_index: Option<usize>,
) -> Option<Vec<String>> {
    let from = shown
        .iter()
        .position(|entry| entry.playlist_item_id == playlist_item_id)?;
    let index = dropped_index?;
    if from == index {
        return None;
    }
    let mut ids: Vec<String> = shown
        .iter()
        .map(|entry| entry.playlist_item_id.clone())
        .collect();
    let id = ids.remove(from);
    ids.insert(index, id);
    Some(ids)
}

/// The queued order saves of one playlist: how many are queued, and
/// the last one's order, which saved entries are shown in meanwhile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueuedOrderSaves {
    pub count: usize,
    pub playlist_item_ids: Vec<String>,
}

impl QueuedOrderSaves {
    /// Queueing another save bumps the count and replaces the order.
    pub fn queue(&mut self, playlist_item_ids: Vec<String>) {
        self.count += 1;
        self.playlist_item_ids = playlist_item_ids;
    }

    /// A save finished. When the last queued save finishes, the
    /// queue is dropped and the shown playlist reloads (which drops
    /// an order that failed to save).
    pub fn finish(&mut self, is_shown_playlist: bool) -> bool {
        self.count -= 1;
        self.count == 0 && is_shown_playlist
    }
}

/// Whether pending removals wait: while the playlist they belong to
/// loads, or while a video is dragged, unless forced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingRemoval {
    RunNow,
    AfterLoad,
    AfterDrag,
}

pub fn pending_removal(
    now: bool,
    is_loading: bool,
    removal_playlist_is_shown: bool,
    is_dragging: bool,
) -> PendingRemoval {
    if !now && is_loading && removal_playlist_is_shown {
        PendingRemoval::AfterLoad
    } else if !now && is_dragging {
        PendingRemoval::AfterDrag
    } else {
        PendingRemoval::RunNow
    }
}

/// The pending removals a batch saves: those not already saving,
/// with their video IDs in the same order.
pub fn pending_batch(
    playlist_item_ids: &[String],
    video_ids: &[String],
    saving: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut batch_items = Vec::new();
    let mut batch_videos = Vec::new();
    for (index, item_id) in playlist_item_ids.iter().enumerate() {
        if saving.contains(item_id) {
            continue;
        }
        batch_items.push(item_id.clone());
        batch_videos.push(video_ids[index].clone());
    }
    (batch_items, batch_videos)
}

/// Undoing keeps only the removals an earlier batch already saves;
/// they stay hidden.
pub fn undo_keeps(
    playlist_item_ids: &[String],
    video_ids: &[String],
    saving: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut kept_items = Vec::new();
    let mut kept_videos = Vec::new();
    for (index, item_id) in playlist_item_ids.iter().enumerate() {
        if saving.contains(item_id) {
            kept_items.push(item_id.clone());
            kept_videos.push(video_ids[index].clone());
        }
    }
    (kept_items, kept_videos)
}

/// After a batch saves, its entries leave both pending lists; later
/// removals stay.
pub fn after_batch_saved(
    playlist_item_ids: &[String],
    video_ids: &[String],
    saved: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut kept_items = Vec::new();
    let mut kept_videos = Vec::new();
    for (index, item_id) in playlist_item_ids.iter().enumerate() {
        if !saved.contains(item_id) {
            kept_items.push(item_id.clone());
            kept_videos.push(video_ids[index].clone());
        }
    }
    (kept_items, kept_videos)
}

/// A removal with undo starts only for an entry in the list.
pub fn can_remove_with_undo(entries: &[Entry], video_id: &str, playlist_item_id: &str) -> bool {
    index_of(entries, video_id, playlist_item_id).is_some()
}

/// The undo toast shows only when none is already shown.
pub fn show_undo_toast(toast_already_shown: bool) -> bool {
    !toast_already_shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Entry> {
        vec![
            Entry::new("v1", "i1"),
            Entry::new("v2", "i2"),
            Entry::new("v1", "i3"),
            Entry::new("v4", "i4"),
        ]
    }

    fn ids(entries: &[Entry]) -> Vec<&str> {
        entries
            .iter()
            .map(|entry| entry.playlist_item_id.as_str())
            .collect()
    }

    #[test]
    fn index_matches_both_ids() {
        let entries = entries();
        assert_eq!(index_of(&entries, "v1", "i3"), Some(2));
        assert_eq!(index_of(&entries, "v1", "i2"), None);
        assert_eq!(index_of(&entries, "v9", "i1"), None);
        assert!(can_remove_with_undo(&entries, "v2", "i2"));
        assert!(!can_remove_with_undo(&entries, "v2", "i9"));
    }

    #[test]
    fn thumbnail_entry_lookup() {
        let entries = entries();
        assert_eq!(
            thumbnail_entry(Some(&entries), "v1", Some("i3")),
            ThumbnailEntry::Found(2)
        );
        assert_eq!(
            thumbnail_entry(Some(&entries), "v1", None),
            ThumbnailEntry::Found(0)
        );
        assert_eq!(
            thumbnail_entry(Some(&entries), "v9", Some("i9")),
            ThumbnailEntry::Fallback
        );
        assert_eq!(
            thumbnail_entry(None, "v1", Some("i1")),
            ThumbnailEntry::Fallback
        );
    }

    #[test]
    fn watched_removal_in_order() {
        let (items, videos) = watched_removal(&entries(), &[true, false, true, false]);
        assert_eq!(items, ["i1", "i3"]);
        assert_eq!(videos, ["v1", "v1"]);
        let (items, videos) = watched_removal(&entries(), &[false; 4]);
        assert!(items.is_empty() && videos.is_empty());
    }

    #[test]
    fn swap_with_shown_neighbor_skips_hidden() {
        let entries = entries();
        // i2 is hidden, so i1 swaps with i3 across it.
        let shown = vec![entries[0].clone(), entries[2].clone(), entries[3].clone()];
        match swap_with_shown_neighbor(&entries, &shown, "v1", "i1", 1) {
            MoveOutcome::Moved(reordered) => assert_eq!(ids(&reordered), ["i3", "i2", "i1", "i4"]),
            other => panic!("expected move, got {other:?}"),
        }
        assert_eq!(
            swap_with_shown_neighbor(&entries, &shown, "v1", "i1", -1),
            MoveOutcome::CannotMove(CANNOT_MOVE_UP_LABEL_KEY)
        );
        assert_eq!(
            swap_with_shown_neighbor(&entries, &shown, "v4", "i4", 1),
            MoveOutcome::CannotMove(CANNOT_MOVE_DOWN_LABEL_KEY)
        );
        assert_eq!(
            swap_with_shown_neighbor(&entries, &shown, "v2", "i2", 1),
            MoveOutcome::NotShown
        );
    }

    #[test]
    fn move_to_edges() {
        let entries = entries();
        match move_to_top(&entries, "v1", "i3") {
            MoveOutcome::Moved(reordered) => assert_eq!(ids(&reordered), ["i3", "i1", "i2", "i4"]),
            other => panic!("expected move, got {other:?}"),
        }
        match move_to_bottom(&entries, "v2", "i2") {
            MoveOutcome::Moved(reordered) => assert_eq!(ids(&reordered), ["i1", "i3", "i4", "i2"]),
            other => panic!("expected move, got {other:?}"),
        }
        assert_eq!(
            move_to_top(&entries, "v1", "i1"),
            MoveOutcome::CannotMove(CANNOT_MOVE_UP_LABEL_KEY)
        );
        assert_eq!(
            move_to_bottom(&entries, "v4", "i4"),
            MoveOutcome::CannotMove(CANNOT_MOVE_DOWN_LABEL_KEY)
        );
        assert_eq!(move_to_top(&entries, "v9", "i9"), MoveOutcome::NotShown);
        assert_eq!(ids(&move_entry(&entries, 0, 2)), ["i2", "i3", "i1", "i4"]);
    }

    #[test]
    fn dropped_order_branches() {
        let entries = entries();
        assert_eq!(
            dropped_shown_order(&entries, "i1", Some(2)),
            Some(vec![
                "i2".to_string(),
                "i3".to_string(),
                "i1".to_string(),
                "i4".to_string()
            ])
        );
        assert_eq!(dropped_shown_order(&entries, "i2", Some(1)), None);
        assert_eq!(dropped_shown_order(&entries, "i2", None), None);
        assert_eq!(dropped_shown_order(&entries, "i9", Some(0)), None);
    }

    #[test]
    fn queued_saves_reload_when_drained() {
        let mut queued = QueuedOrderSaves::default();
        queued.queue(vec!["i2".to_string(), "i1".to_string()]);
        queued.queue(vec!["i1".to_string(), "i2".to_string()]);
        assert_eq!(queued.count, 2);
        assert_eq!(queued.playlist_item_ids, ["i1", "i2"]);
        assert!(!queued.finish(true));
        assert!(queued.finish(true));
        let mut other = QueuedOrderSaves::default();
        other.queue(vec![]);
        // A playlist no longer shown does not reload.
        assert!(!other.finish(false));
    }

    #[test]
    fn pending_removal_waits() {
        assert_eq!(
            pending_removal(false, true, true, false),
            PendingRemoval::AfterLoad
        );
        assert_eq!(
            pending_removal(false, true, false, true),
            PendingRemoval::AfterDrag
        );
        assert_eq!(
            pending_removal(false, false, true, false),
            PendingRemoval::RunNow
        );
        assert_eq!(
            pending_removal(true, true, true, true),
            PendingRemoval::RunNow
        );
    }

    #[test]
    fn pending_batches_and_undo() {
        let items = vec!["i1".to_string(), "i2".to_string(), "i3".to_string()];
        let videos = vec!["v1".to_string(), "v2".to_string(), "v3".to_string()];
        let saving = vec!["i2".to_string()];
        let (batch_items, batch_videos) = pending_batch(&items, &videos, &saving);
        assert_eq!(batch_items, ["i1", "i3"]);
        assert_eq!(batch_videos, ["v1", "v3"]);
        let (kept_items, kept_videos) = undo_keeps(&items, &videos, &saving);
        assert_eq!(kept_items, ["i2"]);
        assert_eq!(kept_videos, ["v2"]);
        let (kept_items, kept_videos) = after_batch_saved(&items, &videos, &batch_items);
        assert_eq!(kept_items, ["i2"]);
        assert_eq!(kept_videos, ["v2"]);
        assert!(show_undo_toast(false));
        assert!(!show_undo_toast(true));
    }
}
