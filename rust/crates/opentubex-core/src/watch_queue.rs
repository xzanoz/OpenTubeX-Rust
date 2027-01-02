//! Watch queue state, getters, and mutations, ported from
//! `src/watchQueue.js`. The unit tests below mirror the queue-core
//! cases of `tests/unit/watch-queue.test.mjs`.
//!
//! In JavaScript a queued item is the video object spread together
//! with its `queueItemId`, so it carries whatever metadata the video
//! had. Here the video stays a caller-owned payload `V` beside the
//! ID; the only fields the queue itself reads are exposed through
//! [`WatchQueueVideo`]. Persistence, the Vuex store wiring, and the
//! Watch view's playback advancement live outside `watchQueue.js`
//! and are not ported here.

use std::collections::HashSet;
use std::fmt::Display;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

/// Mutations after which the queue is persisted, as a JavaScript `Set`.
pub const PERSISTED_MUTATIONS: [&str; 6] = [
    "addVideoToWatchQueue",
    "addVideosToWatchQueue",
    "removeVideoFromWatchQueue",
    "moveVideoInWatchQueue",
    "clearWatchQueue",
    "removeYtDlpDownload",
];

/// Whether a mutation name is in [`PERSISTED_MUTATIONS`].
pub fn is_persisted_mutation(name: &str) -> bool {
    PERSISTED_MUTATIONS.contains(&name)
}

/// A queued item keeps its identity across tabs, including while its
/// write is pending. Random IDs avoid collisions between independently
/// running stores: 16 random bytes as hex, like the original's
/// `crypto.getRandomValues`. Without a dependency the bytes come from
/// `/dev/urandom`; where that is unavailable, a time, process, and
/// counter mix keeps IDs distinct within and across runs, though not
/// unpredictable.
pub fn create_queue_item_id() -> String {
    let mut bytes = [0u8; 16];
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_err()
    {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos() as u64);
        let mut state = nanos
            ^ (u64::from(std::process::id()) << 32)
            ^ COUNTER
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for chunk in bytes.chunks_mut(8) {
            // xorshift64*, enough to spread the seed over 16 bytes.
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            chunk.copy_from_slice(
                &state.wrapping_mul(0x2545_f491_4f6c_dd1d).to_le_bytes()[..chunk.len()],
            );
        }
    }
    bytes.iter().fold(String::new(), |mut acc, byte| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{byte:02x}");
        acc
    })
}

/// The video fields the queue itself reads: its ID, which restored
/// entries must have, and the download ID of its route query, which
/// deleting a download matches against.
pub trait WatchQueueVideo {
    fn video_id(&self) -> &str;

    /// The route's `downloadId` query value, if the video plays from
    /// a download.
    fn download_id(&self) -> Option<&str> {
        None
    }
}

/// One queued video with the identity it keeps across tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem<V> {
    pub video: V,
    pub queue_item_id: String,
}

impl<V> QueueItem<V> {
    pub fn new(video: V, queue_item_id: String) -> Self {
        Self {
            video,
            queue_item_id,
        }
    }
}

/// The watch queue: `createWatchQueueState` in the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchQueueState<V> {
    pub items: Vec<QueueItem<V>>,
}

impl<V> Default for WatchQueueState<V> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

/// An empty watch queue state.
pub fn create_watch_queue_state<V>() -> WatchQueueState<V> {
    WatchQueueState::default()
}

impl<V: WatchQueueVideo> WatchQueueState<V> {
    /// `getWatchQueue`.
    pub fn items(&self) -> &[QueueItem<V>] {
        &self.items
    }

    /// `getWatchQueueLength`.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `getNextQueuedVideo`: the front of the queue, if any.
    pub fn next_queued_video(&self) -> Option<&QueueItem<V>> {
        self.items.first()
    }

    pub fn set_watch_queue(&mut self, items: Vec<QueueItem<V>>) {
        self.items = items;
    }

    /// Restores persisted videos in order, dropping entries without a
    /// non-empty video ID and giving every entry a fresh queue item
    /// ID, so duplicates stay distinct. Entries whose video ID was
    /// not a string cannot be represented here; dropping those is
    /// left to whoever builds the videos from stored data.
    pub fn restore_watch_queue(&mut self, items: Vec<V>) {
        self.items = items
            .into_iter()
            .filter(|video| !video.video_id().is_empty())
            .map(|video| QueueItem::new(video, create_queue_item_id()))
            .collect();
    }

    /// Queues one video at the end, or at the front with `play_next`.
    /// A `queue_item_id` that is already queued is ignored, so a
    /// replayed add does not duplicate the entry; `None` generates a
    /// fresh ID.
    pub fn add_video_to_watch_queue(
        &mut self,
        video: V,
        play_next: bool,
        queue_item_id: Option<String>,
    ) {
        let queue_item_id = queue_item_id.unwrap_or_else(create_queue_item_id);
        if self
            .items
            .iter()
            .any(|item| item.queue_item_id == queue_item_id)
        {
            return;
        }
        let item = QueueItem::new(video, queue_item_id);
        if play_next {
            self.items.insert(0, item);
        } else {
            self.items.push(item);
        }
    }

    /// Appends many videos as one persisted operation, e.g. a whole
    /// playlist. Entries whose queue item ID is already queued are
    /// ignored, so a replayed batch adds nothing; IDs repeated inside
    /// the batch itself are kept, as in the original. `None` (or a
    /// missing entry) generates a fresh ID.
    pub fn add_videos_to_watch_queue(
        &mut self,
        videos: Vec<V>,
        queue_item_ids: Option<Vec<String>>,
    ) {
        self.add_videos_to_watch_queue_in_place_of(videos, false, &[], queue_item_ids);
    }

    /// Adds many videos as one persisted operation, at the front
    /// with `play_next`, in place of the items in `replaced_item_ids`:
    /// those are removed first, so a video that was queued already
    /// moves to the front instead of playing twice. Entries whose
    /// queue item ID is already queued (and not replaced) are
    /// ignored, as in the appending form.
    pub fn add_videos_to_watch_queue_in_place_of(
        &mut self,
        videos: Vec<V>,
        play_next: bool,
        replaced_item_ids: &[String],
        queue_item_ids: Option<Vec<String>>,
    ) {
        if !replaced_item_ids.is_empty() {
            let replaced: HashSet<&str> = replaced_item_ids.iter().map(String::as_str).collect();
            self.items
                .retain(|item| !replaced.contains(item.queue_item_id.as_str()));
        }
        let existing_ids: HashSet<&str> = self
            .items
            .iter()
            .map(|item| item.queue_item_id.as_str())
            .collect();
        let mut queue_item_ids = queue_item_ids.map(Vec::into_iter);
        let added: Vec<QueueItem<V>> = videos
            .into_iter()
            .map(|video| {
                let queue_item_id = queue_item_ids
                    .as_mut()
                    .and_then(Iterator::next)
                    .unwrap_or_else(create_queue_item_id);
                QueueItem::new(video, queue_item_id)
            })
            .filter(|item| !existing_ids.contains(item.queue_item_id.as_str()))
            .collect();
        if play_next {
            let mut items = added;
            items.append(&mut self.items);
            self.items = items;
        } else {
            self.items.extend(added);
        }
    }

    pub fn remove_video_from_watch_queue(&mut self, queue_item_id: &str) {
        if let Some(index) = self
            .items
            .iter()
            .position(|item| item.queue_item_id == queue_item_id)
        {
            self.items.remove(index);
        }
    }

    /// Moves an entry before its target, or after it with `after`.
    /// Unknown entries, unknown targets, and moving an entry onto
    /// itself do nothing.
    pub fn move_video_in_watch_queue(
        &mut self,
        queue_item_id: &str,
        target_queue_item_id: &str,
        after: bool,
    ) {
        let Some(index) = self
            .items
            .iter()
            .position(|item| item.queue_item_id == queue_item_id)
        else {
            return;
        };
        if queue_item_id == target_queue_item_id
            || !self
                .items
                .iter()
                .any(|item| item.queue_item_id == target_queue_item_id)
        {
            return;
        }
        let item = self.items.remove(index);
        let target_index = self
            .items
            .iter()
            .position(|item| item.queue_item_id == target_queue_item_id)
            .expect("target checked above")
            + usize::from(after);
        self.items.insert(target_index, item);
    }

    pub fn clear_watch_queue(&mut self) {
        self.items.clear();
    }

    /// Vuex broadcasts this mutation to both downloads and the watch
    /// queue, so clearing history or deleting files also discards
    /// their queued copies. The ID is compared as a string, as the
    /// original's `String(id)`, so a numeric download ID matches its
    /// route query value.
    pub fn remove_yt_dlp_download(&mut self, id: impl Display) {
        let id = id.to_string();
        self.items
            .retain(|item| item.video.download_id() != Some(id.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Video {
        video_id: String,
        title: String,
        download_id: Option<String>,
    }

    impl WatchQueueVideo for Video {
        fn video_id(&self) -> &str {
            &self.video_id
        }

        fn download_id(&self) -> Option<&str> {
            self.download_id.as_deref()
        }
    }

    fn video(video_id: &str) -> Video {
        Video {
            video_id: video_id.to_string(),
            title: format!("Video {video_id}"),
            download_id: None,
        }
    }

    fn downloaded(video_id: &str, download_id: &str) -> Video {
        Video {
            download_id: Some(download_id.to_string()),
            ..video(video_id)
        }
    }

    fn queued_ids<V: WatchQueueVideo>(state: &WatchQueueState<V>) -> Vec<&str> {
        state
            .items()
            .iter()
            .map(|item| item.video.video_id())
            .collect()
    }

    #[test]
    fn adds_videos_to_the_end_or_front_of_the_watch_queue() {
        let mut state = create_watch_queue_state();
        state.add_video_to_watch_queue(video("one"), false, None);
        state.add_video_to_watch_queue(video("two"), false, None);
        state.add_video_to_watch_queue(video("next"), true, None);

        assert_eq!(queued_ids(&state), ["next", "one", "two"]);
        assert_eq!(state.next_queued_video().unwrap().video.video_id(), "next");
        assert_eq!(state.len(), 3);
        // Generated IDs are 16 random bytes as hex, and distinct.
        let ids: HashSet<&str> = state
            .items()
            .iter()
            .map(|item| item.queue_item_id.as_str())
            .collect();
        assert_eq!(ids.len(), 3);
        assert!(ids
            .iter()
            .all(|id| id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())));
    }

    #[test]
    fn a_replayed_add_does_not_duplicate_the_entry() {
        let mut state = create_watch_queue_state();
        state.add_video_to_watch_queue(video("one"), false, Some("a".to_string()));
        state.add_video_to_watch_queue(video("one"), true, Some("a".to_string()));
        assert_eq!(queued_ids(&state), ["one"]);
    }

    #[test]
    fn appends_a_batch_of_videos_in_order_and_ignores_a_replayed_batch() {
        let mut state = create_watch_queue_state();
        state.add_video_to_watch_queue(video("queued"), false, None);
        let batch = || {
            (
                vec![video("one"), video("two"), video("one")],
                Some(vec!["a".to_string(), "b".to_string(), "c".to_string()]),
            )
        };
        let (videos, queue_item_ids) = batch();
        state.add_videos_to_watch_queue(videos, queue_item_ids);
        let (videos, queue_item_ids) = batch();
        state.add_videos_to_watch_queue(videos, queue_item_ids);

        assert_eq!(queued_ids(&state), ["queued", "one", "two", "one"]);
        assert_eq!(
            state.items()[1..]
                .iter()
                .map(|item| item.queue_item_id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        state.add_videos_to_watch_queue(vec![video("three")], None);
        let ids: HashSet<&str> = state
            .items()
            .iter()
            .map(|item| item.queue_item_id.as_str())
            .collect();
        assert_eq!(ids.len(), 5);
    }

    #[test]
    fn reorders_removes_and_clears_queued_videos() {
        let mut state = create_watch_queue_state();
        for id in ["one", "two", "three"] {
            state.add_video_to_watch_queue(video(id), false, None);
        }

        let second_id = state.items()[1].queue_item_id.clone();
        let first_id = state.items()[0].queue_item_id.clone();
        state.move_video_in_watch_queue(&second_id, &first_id, false);
        assert_eq!(queued_ids(&state), ["two", "one", "three"]);

        // Moving after the target, and the no-op guards.
        let third_id = state.items()[2].queue_item_id.clone();
        state.move_video_in_watch_queue(&second_id, &third_id, true);
        assert_eq!(queued_ids(&state), ["one", "three", "two"]);
        state.move_video_in_watch_queue(&second_id, &second_id, false);
        state.move_video_in_watch_queue("missing", &first_id, false);
        state.move_video_in_watch_queue(&second_id, "missing", false);
        assert_eq!(queued_ids(&state), ["one", "three", "two"]);

        state.remove_video_from_watch_queue(&second_id);
        state.remove_video_from_watch_queue("missing");
        assert_eq!(queued_ids(&state), ["one", "three"]);

        state.clear_watch_queue();
        assert!(state.is_empty());
        assert_eq!(state.next_queued_video(), None);
    }

    #[test]
    fn removing_a_download_also_removes_its_queued_copies() {
        let mut state = create_watch_queue_state();
        for download_id in [Some("1"), Some("2"), Some("1"), None] {
            let video = match download_id {
                Some(id) => downloaded("same-video", id),
                None => video("same-video"),
            };
            state.add_video_to_watch_queue(video, false, None);
        }
        // The numeric ID matches the route query's string, as String(id).
        state.remove_yt_dlp_download(1);
        assert_eq!(
            state
                .items()
                .iter()
                .map(|item| item.video.download_id())
                .collect::<Vec<_>>(),
            [Some("2"), None]
        );
    }

    #[test]
    fn restores_pending_videos_in_order_with_distinct_duplicate_ids() {
        let mut state = create_watch_queue_state();
        state.restore_watch_queue(vec![
            downloaded("download", "42"),
            downloaded("download", "42"),
            video("one"),
        ]);
        assert_eq!(queued_ids(&state), ["download", "download", "one"]);
        assert_eq!(state.items()[0].video.title, "Video download");
        let ids: HashSet<&str> = state
            .items()
            .iter()
            .map(|item| item.queue_item_id.as_str())
            .collect();
        assert_eq!(ids.len(), 3);
        state.add_video_to_watch_queue(video("new"), false, None);
        let ids: HashSet<&str> = state
            .items()
            .iter()
            .map(|item| item.queue_item_id.as_str())
            .collect();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn restore_drops_entries_without_a_video_id() {
        let mut state = create_watch_queue_state();
        state.restore_watch_queue(vec![video(""), video("valid")]);
        assert_eq!(queued_ids(&state), ["valid"]);

        state.set_watch_queue(vec![QueueItem::new(video("set"), "x".to_string())]);
        assert_eq!(queued_ids(&state), ["set"]);
    }

    #[test]
    fn persisted_mutations_are_the_queue_writes() {
        for name in PERSISTED_MUTATIONS {
            assert!(is_persisted_mutation(name), "{name}");
        }
        assert!(!is_persisted_mutation("setWatchQueue"));
        assert!(!is_persisted_mutation("restoreWatchQueue"));
    }

    #[test]
    fn a_batch_at_the_front_replaces_queued_items() {
        // Mirrors the upstream shared-watch-queue batch test, on one
        // queue: the replaced copy moves to the front with the batch.
        let mut state = create_watch_queue_state();
        for id in ["one", "two", "three"] {
            state.add_video_to_watch_queue(video(id), false, Some(id.to_string()));
        }
        state.add_videos_to_watch_queue_in_place_of(
            vec![video("new"), video("two")],
            true,
            &["two".to_string()],
            Some(vec!["new".to_string(), "two-again".to_string()]),
        );
        assert_eq!(queued_ids(&state), ["new", "two", "one", "three"]);
        assert_eq!(
            state
                .items()
                .iter()
                .map(|item| item.queue_item_id.as_str())
                .collect::<Vec<_>>(),
            ["new", "two-again", "one", "three"]
        );
        // Replacing nothing and appending keeps the old behavior,
        // and an empty batch still removes the replaced items.
        state.add_videos_to_watch_queue_in_place_of(Vec::new(), true, &["one".to_string()], None);
        assert_eq!(queued_ids(&state), ["new", "two", "three"]);
    }
}
