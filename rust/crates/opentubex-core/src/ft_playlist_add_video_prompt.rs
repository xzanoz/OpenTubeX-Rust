//! Port of the pure preview, selection, and containment logic in
//! `src/renderer/components/FtPlaylistAddVideoPrompt/FtPlaylistAddVideoPrompt.vue`
//! (`maxPreviewVideos`, `hiddenVideoCount`, `processedQuery`,
//! `getPlaylistIdsFiltered` with its some/all variants, `countSelected`,
//! and `playlistDisabled`).
//!
//! Caller boundary: Vue reactivity, the store, playlist search
//! (`filterPlaylistsBySearchAsync`), thumbnails, i18n, and
//! `playlistTakesVideo` stay in the caller; the caller passes its verdict
//! per video. JavaScript quirks kept: an empty list of videos to add yields
//! no containing playlists at all (the early return beats `every`), while a
//! YouTube-synced playlist that takes none of the videos has an empty
//! filtered list, so `every` makes it "contain all" and `some` makes it
//! contain none.

use std::collections::HashSet;

/// The playlist fields the containment logic reads.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistVideos<'a> {
    pub id: &'a str,
    pub video_ids: &'a [&'a str],
    /// Synced with YouTube: only takes YouTube videos.
    pub you_tube: bool,
}

/// `maxPreviewVideos`: phones preview one video, wider layouts three.
pub fn max_preview_videos(phone_layout: bool) -> usize {
    if phone_layout {
        1
    } else {
        3
    }
}

/// `hiddenVideoCount`: `Math.max(0, count - maxPreviewVideos)`.
pub fn hidden_video_count(video_count: i64, phone_layout: bool) -> i64 {
    (video_count - max_preview_videos(phone_layout) as i64).max(0)
}

/// `processedQuery`: the search query trimmed.
pub fn processed_query(query: &str) -> &str {
    query.trim()
}

/// `countSelected` (a toggle despite the name): removes the playlist from
/// the selection when present, appends it otherwise.
pub fn toggle_selected_playlist(selected: &mut Vec<String>, playlist_id: &str) {
    match selected.iter().position(|id| id == playlist_id) {
        Some(index) => {
            selected.remove(index);
        }
        None => selected.push(playlist_id.to_string()),
    }
}

/// `getPlaylistIdsFiltered`: ids of playlists whose filtered video list
/// passes `filter`, in playlist order (JavaScript `Set` insertion order).
/// For YouTube-synced playlists the videos to add are first narrowed to
/// those `playlist_takes_video` accepts.
pub fn playlist_ids_filtered(
    playlists: &[PlaylistVideos],
    video_ids_to_add: &[&str],
    playlist_takes_video: impl Fn(&PlaylistVideos, &str) -> bool,
    filter: impl Fn(&[&str], &HashSet<&str>) -> bool,
) -> Vec<String> {
    if video_ids_to_add.is_empty() {
        return Vec::new();
    }
    let mut ids = Vec::new();
    for playlist in playlists {
        let playlist_video_ids: HashSet<&str> = playlist.video_ids.iter().copied().collect();
        let filtered: Vec<&str> = if playlist.you_tube {
            video_ids_to_add
                .iter()
                .copied()
                .filter(|video_id| playlist_takes_video(playlist, video_id))
                .collect()
        } else {
            video_ids_to_add.to_vec()
        };
        if filter(&filtered, &playlist_video_ids) && !ids.iter().any(|id| id == playlist.id) {
            ids.push(playlist.id.to_string());
        }
    }
    ids
}

/// `playlistIdsContainingVideosToBeAdded`: playlists already holding at
/// least one of the videos.
pub fn playlist_ids_containing_videos(
    playlists: &[PlaylistVideos],
    video_ids_to_add: &[&str],
    playlist_takes_video: impl Fn(&PlaylistVideos, &str) -> bool,
) -> Vec<String> {
    playlist_ids_filtered(
        playlists,
        video_ids_to_add,
        playlist_takes_video,
        |ids, held| ids.iter().any(|id| held.contains(id)),
    )
}

/// `playlistIdsContainingAllVideosToBeAdded`: playlists already holding
/// every (applicable) video.
pub fn playlist_ids_containing_all_videos(
    playlists: &[PlaylistVideos],
    video_ids_to_add: &[&str],
    playlist_takes_video: impl Fn(&PlaylistVideos, &str) -> bool,
) -> Vec<String> {
    playlist_ids_filtered(
        playlists,
        video_ids_to_add,
        playlist_takes_video,
        |ids, held| ids.iter().all(|id| held.contains(id)),
    )
}

/// `anyPlaylistContainsVideosToBeAdded`.
pub fn any_playlist_contains_videos(containing_ids: &[String]) -> bool {
    !containing_ids.is_empty()
}

/// `playlistDisabled`: disabled when the playlist takes none of the videos,
/// or (unless adding duplicates is enabled) when it already contains all
/// of them. `takes_video` is the caller's `playlistTakesVideo` verdict per
/// video to add, in order.
pub fn playlist_disabled(
    takes_video: &[bool],
    adding_duplicate_videos_enabled: bool,
    contains_all_videos: bool,
) -> bool {
    if !takes_video.is_empty() && takes_video.iter().all(|takes| !takes) {
        return true;
    }
    if adding_duplicate_videos_enabled {
        return false;
    }
    contains_all_videos
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlists() -> Vec<PlaylistVideos<'static>> {
        vec![
            PlaylistVideos {
                id: "all",
                video_ids: &["a", "b", "c"],
                you_tube: false,
            },
            PlaylistVideos {
                id: "some",
                video_ids: &["a"],
                you_tube: false,
            },
            PlaylistVideos {
                id: "none",
                video_ids: &["z"],
                you_tube: false,
            },
        ]
    }

    #[test]
    fn preview_counts_follow_layout() {
        assert_eq!(max_preview_videos(true), 1);
        assert_eq!(max_preview_videos(false), 3);
        assert_eq!(hidden_video_count(5, true), 4);
        assert_eq!(hidden_video_count(2, false), 0);
        assert_eq!(processed_query("  jazz \n"), "jazz");
    }

    #[test]
    fn toggle_selected_adds_and_removes() {
        let mut selected = vec!["a".to_string()];
        toggle_selected_playlist(&mut selected, "b");
        assert_eq!(selected, vec!["a", "b"]);
        toggle_selected_playlist(&mut selected, "a");
        assert_eq!(selected, vec!["b"]);
    }

    #[test]
    fn containing_some_and_all() {
        let lists = playlists();
        let some = playlist_ids_containing_videos(&lists, &["a", "b"], |_, _| true);
        assert_eq!(some, vec!["all", "some"]);
        assert!(any_playlist_contains_videos(&some));
        let all = playlist_ids_containing_all_videos(&lists, &["a", "b"], |_, _| true);
        assert_eq!(all, vec!["all"]);
    }

    #[test]
    fn empty_add_list_contains_nothing() {
        let lists = playlists();
        assert!(playlist_ids_containing_all_videos(&lists, &[], |_, _| true).is_empty());
        assert!(playlist_ids_containing_videos(&lists, &[], |_, _| true).is_empty());
        assert!(!any_playlist_contains_videos(&[]));
    }

    #[test]
    fn youtube_playlist_taking_nothing_contains_all_vacuously() {
        let lists = vec![PlaylistVideos {
            id: "synced",
            video_ids: &[],
            you_tube: true,
        }];
        // The only video is not a YouTube video, so the filtered list is
        // empty: `every` passes, `some` does not.
        let takes = |_: &PlaylistVideos, _: &str| false;
        assert_eq!(
            playlist_ids_containing_all_videos(&lists, &["ext:1"], takes),
            vec!["synced"]
        );
        assert!(playlist_ids_containing_videos(&lists, &["ext:1"], takes).is_empty());
    }

    #[test]
    fn disabled_rules_in_order() {
        // Takes none of the videos: disabled even with duplicates enabled.
        assert!(playlist_disabled(&[false, false], true, false));
        // Takes some, duplicates enabled: enabled even if it contains all.
        assert!(!playlist_disabled(&[true, false], true, true));
        // Takes some, duplicates off: disabled only when it contains all.
        assert!(playlist_disabled(&[true], false, true));
        assert!(!playlist_disabled(&[true], false, false));
        // No videos known yet: only the contains-all rule can disable.
        assert!(!playlist_disabled(&[], false, false));
    }
}
