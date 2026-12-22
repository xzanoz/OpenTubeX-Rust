//! Port of the pure logic in
//! `src/renderer/components/WatchTvUpNext/WatchTvUpNext.vue`: building the
//! deduplicated, capped Up Next row and the queued-play decisions.
//!
//! Caller boundary: videos arrive as id triples (a missing `videoId` is
//! `None`, matching the source's `video?.videoId == null` skip; empty
//! strings are kept, as in JS). Store commits, navigation, scrolling and
//! the external-player call stay with the caller, which acts on the
//! decisions returned here.

/// A row longer than this is more than a remote would ever reach.
pub const MAX_VIDEOS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Queue,
    Playlist,
    Recommendation,
}

impl EntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EntryKind::Queue => "queue",
            EntryKind::Playlist => "playlist",
            EntryKind::Recommendation => "recommendation",
        }
    }
}

/// The id fields of one candidate video.
#[derive(Debug, Clone, Copy)]
pub struct VideoIds<'a> {
    pub video_id: Option<&'a str>,
    pub queue_item_id: Option<&'a str>,
    pub playlist_item_id: Option<&'a str>,
}

/// One row entry: which list and position it came from, plus its Vue key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub kind: EntryKind,
    pub index: usize,
    pub queued: bool,
    pub playlist: bool,
}

/// In the order they play: the queue, the rest of the playlist, then
/// recommendations. The current video and repeats are dropped, missing
/// video ids are skipped, and the row stops at `MAX_VIDEOS`.
pub fn entries(
    current_video_id: &str,
    queued_videos: &[VideoIds<'_>],
    playlist_videos: &[VideoIds<'_>],
    recommendations: &[VideoIds<'_>],
) -> Vec<Entry> {
    let mut seen: Vec<&str> = vec![current_video_id];
    let mut result: Vec<Entry> = Vec::new();
    for (videos, kind) in [
        (queued_videos, EntryKind::Queue),
        (playlist_videos, EntryKind::Playlist),
        (recommendations, EntryKind::Recommendation),
    ] {
        for (index, video) in videos.iter().enumerate() {
            if result.len() >= MAX_VIDEOS {
                return result;
            }
            let Some(video_id) = video.video_id else {
                continue;
            };
            if seen.contains(&video_id) {
                continue;
            }
            seen.push(video_id);
            // `queueItemId ?? playlistItemId ?? videoId`: only nullish
            // values fall through, an empty string is kept.
            let key_id = video
                .queue_item_id
                .or(video.playlist_item_id)
                .unwrap_or(video_id);
            result.push(Entry {
                key: format!("{}:{}", kind.as_str(), key_id),
                kind,
                index,
                queued: kind == EntryKind::Queue,
                playlist: kind == EntryKind::Playlist,
            });
        }
    }
    result
}

/// Playlist props are only passed for playlist entries, else `null`.
pub fn playlist_prop(entry_is_playlist: bool, value: Option<&str>) -> Option<&str> {
    if entry_is_playlist {
        value
    } else {
        None
    }
}

/// The external entry's link target: its own route, else the watch route.
pub fn external_route(route: Option<&str>, video_id: &str) -> String {
    match route {
        Some(route) => route.to_string(),
        None => format!("/watch/{video_id}"),
    }
}

/// The external thumbnail is blanked when thumbnails are hidden.
pub fn external_thumbnail<'a>(thumbnail_preference: &str, thumbnail: Option<&'a str>) -> &'a str {
    if thumbnail_preference == "hidden" {
        ""
    } else {
        thumbnail.unwrap_or("")
    }
}

/// Playing from the queue removes it there; the played id is only set
/// when a Watch page opens (external players load none to take it).
/// Returns `(remove_from_queue, set_played_queue_video_id)`.
pub fn play_queued_video(opens_watch_page: bool) -> (bool, bool) {
    (true, opens_watch_page)
}

/// A plain left click on an external entry that does not open in an
/// external player plays it from the queue like anywhere else.
pub fn external_click_plays_queued(opens_in_external_player: bool, plain_left_click: bool) -> bool {
    !opens_in_external_player && plain_left_click
}

/// Opening queued media in an external player pauses first, and only a
/// successful open plays (removes) it from the queue, without a Watch
/// page. Returns `(pause_player, play_queued_without_watch_page)`.
pub fn external_open_outcome(opens_in_external_player: bool, open_succeeded: bool) -> (bool, bool) {
    if opens_in_external_player {
        (true, open_succeeded)
    } else {
        (false, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(video_id: Option<&str>) -> VideoIds<'_> {
        VideoIds {
            video_id,
            queue_item_id: None,
            playlist_item_id: None,
        }
    }

    #[test]
    fn orders_queue_playlist_recommendations() {
        let result = entries("cur", &[v(Some("q1"))], &[v(Some("p1"))], &[v(Some("r1"))]);
        let keys: Vec<&str> = result.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["queue:q1", "playlist:p1", "recommendation:r1"]);
        assert!(result[0].queued && !result[0].playlist);
        assert!(result[1].playlist && !result[1].queued);
        assert!(!result[2].queued && !result[2].playlist);
    }

    #[test]
    fn drops_current_repeats_and_missing_ids() {
        let result = entries(
            "cur",
            &[v(Some("cur")), v(None), v(Some("a")), v(Some("a"))],
            &[v(Some("a")), v(Some("b"))],
            &[v(Some("b")), v(Some("c"))],
        );
        let keys: Vec<&str> = result.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["queue:a", "playlist:b", "recommendation:c"]);
        assert_eq!(result[0].index, 2);
    }

    #[test]
    fn empty_string_id_is_kept_unless_it_is_current() {
        assert_eq!(entries("cur", &[v(Some(""))], &[], &[]).len(), 1);
        assert_eq!(entries("", &[v(Some(""))], &[], &[]).len(), 0);
    }

    #[test]
    fn key_prefers_queue_then_playlist_item_id() {
        let queued = VideoIds {
            video_id: Some("a"),
            queue_item_id: Some("q9"),
            playlist_item_id: Some("p9"),
        };
        let playlist = VideoIds {
            video_id: Some("b"),
            queue_item_id: None,
            playlist_item_id: Some("p8"),
        };
        let empty_queue_id = VideoIds {
            video_id: Some("c"),
            queue_item_id: Some(""),
            playlist_item_id: Some("p7"),
        };
        let result = entries("cur", &[queued], &[playlist, empty_queue_id], &[]);
        assert_eq!(result[0].key, "queue:q9");
        assert_eq!(result[1].key, "playlist:p8");
        // `??` keeps the empty string instead of falling through.
        assert_eq!(result[2].key, "playlist:");
    }

    #[test]
    fn caps_at_twenty_across_lists() {
        let ids: Vec<String> = (0..30).map(|i| format!("v{i}")).collect();
        let videos: Vec<VideoIds<'_>> = ids.iter().map(|id| v(Some(id.as_str()))).collect();
        let result = entries("cur", &videos[..15], &videos[15..], &videos);
        assert_eq!(result.len(), MAX_VIDEOS);
        assert_eq!(result[19].kind, EntryKind::Playlist);
    }

    #[test]
    fn playlist_props_only_for_playlist_entries() {
        assert_eq!(playlist_prop(true, Some("PL1")), Some("PL1"));
        assert_eq!(playlist_prop(false, Some("PL1")), None);
        assert_eq!(playlist_prop(true, None), None);
    }

    #[test]
    fn external_route_and_thumbnail() {
        assert_eq!(external_route(Some("/twitch/x"), "abc"), "/twitch/x");
        assert_eq!(external_route(None, "abc"), "/watch/abc");
        assert_eq!(external_route(Some(""), "abc"), "");
        assert_eq!(external_thumbnail("hidden", Some("t.jpg")), "");
        assert_eq!(external_thumbnail("default", Some("t.jpg")), "t.jpg");
        assert_eq!(external_thumbnail("default", None), "");
    }

    #[test]
    fn play_decisions() {
        assert_eq!(play_queued_video(true), (true, true));
        assert_eq!(play_queued_video(false), (true, false));
        assert!(external_click_plays_queued(false, true));
        assert!(!external_click_plays_queued(true, true));
        assert!(!external_click_plays_queued(false, false));
        assert_eq!(external_open_outcome(false, true), (false, false));
        assert_eq!(external_open_outcome(true, true), (true, true));
        assert_eq!(external_open_outcome(true, false), (true, false));
    }
}
