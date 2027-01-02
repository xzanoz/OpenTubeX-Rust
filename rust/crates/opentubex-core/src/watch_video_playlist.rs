//! Port of `src/renderer/components/WatchVideoPlaylist/WatchVideoPlaylist.vue`.
//!
//! Caller boundary: Vue reactivity, the store, fetching playlist
//! pages, routing, drag reorder, and rendering stay with the
//! caller, which passes counts, indices, and flags in. This
//! module holds the pure playlist rules: reverse-state keys,
//! position and count math, next/upcoming selection, when more
//! pages are needed, and when videos may move.

/// Sequential playback loads the next page while this many videos
/// are still ahead.
pub const PLAYLIST_PRELOAD_DISTANCE: i64 = 50;
/// Move animations are retained only below this many items.
pub const MAX_ENHANCED_PLAYLIST_ITEMS: usize = 200;
pub const REMOVE_WATCHED_VIDEOS_PROMPT_VALUES: [&str; 2] = ["delete", "cancel"];
/// YouTube's Liked-videos playlist id, whose order is fixed.
pub const LIKED_VIDEOS_PLAYLIST_ID: &str = "LL";

/// Key under which a playlist's reverse state is stored; `None`
/// without a playlist id. A missing type reads as `default`.
pub fn playlist_reverse_state_key(
    playlist_type: Option<&str>,
    playlist_id: Option<&str>,
) -> Option<String> {
    let id = playlist_id.filter(|id| !id.is_empty())?;
    Some(format!("{}:{id}", playlist_type.unwrap_or("default")))
}

/// Stored reverse state: only an explicit `true` counts.
pub fn stored_reverse_playlist(stored: Option<bool>) -> bool {
    stored == Some(true)
}

/// The quick-bookmark button is enabled when there is no selected
/// user playlist, or it is not already the bookmark target.
pub fn quick_bookmark_button_enabled(
    selected_playlist_id: Option<&str>,
    bookmark_target_id: Option<&str>,
) -> bool {
    match selected_playlist_id {
        None => true,
        Some(id) => Some(id) != bookmark_target_id,
    }
}

/// Watched videos in a user playlist; other playlist kinds count 0.
/// `watched` is the caller's per-video history check.
pub fn user_playlist_watched_count(is_user_playlist: bool, watched: &[bool]) -> usize {
    if !is_user_playlist {
        0
    } else {
        watched.iter().filter(|w| **w).count()
    }
}

pub fn playlist_collapsed(is_collapsed: bool, fullscreen_overlay: bool, phone_panel: bool) -> bool {
    is_collapsed && !fullscreen_overlay && !phone_panel
}

/// Total videos counting unloaded pages, while more can load and
/// the total is known; never below the loaded count.
pub fn playlist_video_count(loaded: i64, total: f64, can_load_more: bool) -> i64 {
    if can_load_more && total.is_finite() {
        loaded.max(total as i64)
    } else {
        loaded
    }
}

/// Unavailable videos once everything is loaded; while pages
/// remain unloaded the count is not yet known and reads 0. The
/// source subtracts in floating point, so a fractional total
/// stays fractional.
pub fn playlist_unavailable_count(has_unloaded: bool, total: f64, loaded: i64) -> f64 {
    if has_unloaded {
        0.0
    } else {
        total - loaded as f64
    }
}

/// 1-based position of the current video. Reversed playlists add
/// later pages at the start, so unloaded videos come first.
pub fn current_playlist_position(
    current_index_zero_based: i64,
    reverse: bool,
    video_count: i64,
    loaded: i64,
) -> i64 {
    current_index_zero_based + 1 + if reverse { video_count - loaded } else { 0 }
}

pub fn video_is_last_item(index_in_items: i64, loaded: i64) -> bool {
    index_in_items == loaded - 1
}

pub fn video_is_not_item(index_in_items: i64) -> bool {
    index_in_items == -1
}

pub fn can_load_more(has_unloaded: bool, continuation_failed: bool) -> bool {
    has_unloaded && !continuation_failed
}

/// Until the last page loads, the loaded videos are not the whole
/// playlist. A mix has no last page to sort or reverse from, so those
/// orders cover its loaded videos and never load more.
pub fn can_load_more_playlist_videos(
    has_unloaded: bool,
    continuation_failed: bool,
    is_mix: bool,
    reverse: bool,
    sort_is_custom: bool,
) -> bool {
    can_load_more(has_unloaded, continuation_failed) && !(is_mix && (reverse || !sort_is_custom))
}

/// While later pages can still load, do not select or wrap to the
/// next video from the end, from outside the list, or under a
/// non-custom sort (a later page may reorder the neighbors).
pub fn is_waiting_for_next_video(
    can_load_more: bool,
    is_last: bool,
    is_not_item: bool,
    sort_is_custom: bool,
) -> bool {
    can_load_more && (is_last || is_not_item || !sort_is_custom)
}

/// As [`is_waiting_for_next_video`], except that YouTube generates a
/// mix anew each time, which can leave the current video out: its
/// absence never waits for a later page.
pub fn is_waiting_for_next_video_in_mix(
    can_load_more: bool,
    is_last: bool,
    is_not_item: bool,
    sort_is_custom: bool,
    is_mix: bool,
) -> bool {
    can_load_more && (is_last || (is_not_item && !is_mix) || !sort_is_custom)
}

/// The current video may still be on an unloaded page.
pub fn current_video_may_be_unloaded(has_unloaded: bool, is_not_item: bool) -> bool {
    has_unloaded && is_not_item
}

/// As [`current_video_may_be_unloaded`], except a mix regenerated
/// without the current video does not hold it on an unloaded page.
pub fn current_video_may_be_unloaded_in_mix(
    has_unloaded: bool,
    is_not_item: bool,
    is_mix: bool,
) -> bool {
    has_unloaded && is_not_item && !is_mix
}

/// Finding the current video by its playlist item index: a found
/// index stands, and so does a miss while later pages may hold it,
/// except in a mix, where a miss falls through to the video-id
/// search. `None` means fall through.
pub fn exact_index_result(index: i64, has_unloaded: bool, is_mix: bool) -> Option<i64> {
    if index != -1 || (has_unloaded && !is_mix) {
        Some(index)
    } else {
        None
    }
}

/// Whether another playlist page is needed now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NeedsMoreInputs {
    pub can_load_more: bool,
    pub reverse: bool,
    pub shuffle: bool,
    pub panel_near_end: bool,
    pub sort_is_custom: bool,
    pub loaded: i64,
    pub requested_count: i64,
    pub current_index_zero_based: i64,
    pub loop_enabled: bool,
    /// An endless mix (`RD…`, not `RDCL…`); see
    /// `crate::playlist::is_endless_mix`.
    pub is_mix: bool,
    /// Index in the playlist items, which the mix preload distance
    /// measures from.
    pub index_in_items: i64,
}

pub fn needs_more_playlist_videos(inputs: NeedsMoreInputs) -> bool {
    if !inputs.can_load_more {
        return false;
    }
    if inputs.panel_near_end || inputs.loaded < inputs.requested_count {
        return true;
    }
    if inputs.is_mix {
        // A mix never ends, so reverse, shuffle, and sort cover the
        // loaded videos; sequential playback alone pages ahead.
        return inputs.index_in_items >= inputs.loaded - PLAYLIST_PRELOAD_DISTANCE;
    }
    // Reversed playback starts at the end, shuffle picks from the
    // whole playlist, and a sorted remote playlist needs every
    // page to order its videos accurately.
    if inputs.reverse || inputs.shuffle || !inputs.sort_is_custom {
        return true;
    }
    // -1: the current video is on a later page. Loop steps back
    // from the first video to the last.
    inputs.current_index_zero_based == -1
        || inputs.current_index_zero_based >= inputs.loaded - PLAYLIST_PRELOAD_DISTANCE
        || (inputs.loop_enabled && inputs.current_index_zero_based == 0)
}

/// Index of the next video in the target list, wrapping to the
/// start from outside or the end; `None` while waiting for a page
/// or when the current video may be unloaded. The caller reads
/// the item (an empty list yields no item there, as in the source).
pub fn next_video_index(
    waiting_for_next: bool,
    may_be_unloaded: bool,
    is_not_item: bool,
    is_last: bool,
    index_in_items: i64,
) -> Option<i64> {
    if waiting_for_next || may_be_unloaded {
        return None;
    }
    Some(if is_not_item || is_last {
        0
    } else {
        index_in_items + 1
    })
}

/// Indices of upcoming videos in the target list: everything after
/// the current video (from the start when it is not in the list),
/// wrapping around under loop once no more pages can load.
/// Entries before an unloaded current video are not upcoming.
pub fn upcoming_video_indices(
    may_be_unloaded: bool,
    list_len: i64,
    current_index: i64,
    loop_enabled: bool,
    can_load_more: bool,
) -> Vec<i64> {
    if may_be_unloaded {
        return Vec::new();
    }
    let start = if current_index == -1 {
        0
    } else {
        current_index + 1
    };
    let mut indices: Vec<i64> = (start..list_len).collect();
    if loop_enabled && !can_load_more && current_index != -1 {
        indices.extend(0..start);
    }
    indices
}

/// Videos may move only in a user playlist with custom sort, more
/// than one item, and not YouTube's Liked-videos order.
pub fn can_move_videos(
    is_user_playlist: bool,
    sort_is_custom: bool,
    item_count: usize,
    youtube_playlist_id: Option<&str>,
) -> bool {
    is_user_playlist
        && sort_is_custom
        && item_count > 1
        && youtube_playlist_id != Some(LIKED_VIDEOS_PLAYLIST_ID)
}

pub fn animate_playlist_items(can_move: bool, item_count: usize) -> bool {
    can_move && item_count < MAX_ENHANCED_PLAYLIST_ITEMS
}

/// Route query for the playlist page link.
pub fn playlist_page_query_type(is_user_playlist: bool) -> &'static str {
    if is_user_playlist {
        "user"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_key_and_bookmark() {
        assert_eq!(
            playlist_reverse_state_key(Some("user"), Some("PL1")).as_deref(),
            Some("user:PL1")
        );
        assert_eq!(
            playlist_reverse_state_key(None, Some("PL1")).as_deref(),
            Some("default:PL1")
        );
        assert_eq!(playlist_reverse_state_key(Some("user"), Some("")), None);
        assert_eq!(playlist_reverse_state_key(Some("user"), None), None);
        assert!(stored_reverse_playlist(Some(true)));
        assert!(!stored_reverse_playlist(None));
        assert!(quick_bookmark_button_enabled(None, Some("a")));
        assert!(!quick_bookmark_button_enabled(Some("a"), Some("a")));
        assert!(quick_bookmark_button_enabled(Some("a"), None));
    }

    #[test]
    fn counts_and_position() {
        assert_eq!(user_playlist_watched_count(true, &[true, false, true]), 2);
        assert_eq!(user_playlist_watched_count(false, &[true]), 0);
        assert_eq!(playlist_video_count(30, 100.0, true), 100);
        assert_eq!(playlist_video_count(30, 20.0, true), 30);
        assert_eq!(playlist_video_count(30, f64::INFINITY, true), 30);
        assert_eq!(playlist_video_count(30, 100.0, false), 30);
        assert_eq!(playlist_unavailable_count(true, 100.0, 30), 0.0);
        assert_eq!(playlist_unavailable_count(false, 100.0, 97), 3.0);
        assert_eq!(current_playlist_position(4, false, 100, 30), 5);
        assert_eq!(current_playlist_position(4, true, 100, 30), 75);
        assert!(playlist_collapsed(true, false, false));
        assert!(!playlist_collapsed(true, true, false));
    }

    #[test]
    fn waiting_and_needs_more() {
        assert!(can_load_more(true, false));
        assert!(!can_load_more(true, true));
        assert!(is_waiting_for_next_video(true, true, false, true));
        assert!(is_waiting_for_next_video(true, false, false, false));
        assert!(!is_waiting_for_next_video(false, true, true, false));
        assert!(current_video_may_be_unloaded(true, true));
        let base = NeedsMoreInputs {
            can_load_more: true,
            sort_is_custom: true,
            loaded: 100,
            requested_count: 100,
            current_index_zero_based: 10,
            ..Default::default()
        };
        assert!(!needs_more_playlist_videos(base));
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            current_index_zero_based: 50,
            ..base
        }));
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            current_index_zero_based: -1,
            ..base
        }));
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            shuffle: true,
            ..base
        }));
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            loaded: 90,
            ..base
        }));
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            loop_enabled: true,
            current_index_zero_based: 0,
            ..base
        }));
        assert!(!needs_more_playlist_videos(NeedsMoreInputs {
            can_load_more: false,
            shuffle: true,
            ..base
        }));
    }

    #[test]
    fn endless_mix_watch_guards() {
        // Reverse and sort never load a mix; plain order still can.
        assert!(!can_load_more_playlist_videos(
            true, false, true, true, true
        ));
        assert!(!can_load_more_playlist_videos(
            true, false, true, false, false
        ));
        assert!(can_load_more_playlist_videos(
            true, false, true, false, true
        ));
        assert!(can_load_more_playlist_videos(
            true, false, false, true, false
        ));
        assert!(!can_load_more_playlist_videos(
            true, true, false, false, true
        ));
        // A current video absent from a regenerated mix is not
        // waiting on an unloaded page.
        assert!(!is_waiting_for_next_video_in_mix(
            true, false, true, true, true
        ));
        assert!(is_waiting_for_next_video_in_mix(
            true, false, true, true, false
        ));
        assert!(is_waiting_for_next_video_in_mix(
            true, true, false, true, true
        ));
        assert!(!current_video_may_be_unloaded_in_mix(true, true, true));
        assert!(current_video_may_be_unloaded_in_mix(true, true, false));
        assert_eq!(exact_index_result(-1, true, true), None);
        assert_eq!(exact_index_result(-1, true, false), Some(-1));
        assert_eq!(exact_index_result(3, true, true), Some(3));
        assert_eq!(exact_index_result(-1, false, false), None);
    }

    #[test]
    fn endless_mix_preloads_only_near_the_loaded_end() {
        let mix = NeedsMoreInputs {
            can_load_more: true,
            sort_is_custom: true,
            loaded: 100,
            requested_count: 100,
            current_index_zero_based: 10,
            is_mix: true,
            index_in_items: 10,
            ..Default::default()
        };
        // Shuffle and reverse do not page a mix in the background.
        assert!(!needs_more_playlist_videos(NeedsMoreInputs {
            shuffle: true,
            ..mix
        }));
        assert!(!needs_more_playlist_videos(NeedsMoreInputs {
            reverse: true,
            ..mix
        }));
        assert!(!needs_more_playlist_videos(NeedsMoreInputs {
            sort_is_custom: false,
            ..mix
        }));
        // Sequential playback pages ahead within the preload distance.
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            index_in_items: 50,
            ..mix
        }));
        // Panel near its end and a short loaded list still page.
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            panel_near_end: true,
            ..mix
        }));
        assert!(needs_more_playlist_videos(NeedsMoreInputs {
            loaded: 90,
            ..mix
        }));
        // No unloaded pages, no load, whatever the mode.
        assert!(!needs_more_playlist_videos(NeedsMoreInputs {
            can_load_more: false,
            panel_near_end: true,
            ..mix
        }));
    }

    #[test]
    fn next_and_upcoming() {
        assert_eq!(next_video_index(false, false, false, false, 3), Some(4));
        assert_eq!(next_video_index(false, false, false, true, 9), Some(0));
        assert_eq!(next_video_index(false, false, true, false, -1), Some(0));
        assert_eq!(next_video_index(true, false, false, false, 3), None);
        assert_eq!(
            upcoming_video_indices(false, 5, 2, false, false),
            vec![3, 4]
        );
        assert_eq!(
            upcoming_video_indices(false, 5, 2, true, false),
            vec![3, 4, 0, 1, 2]
        );
        assert_eq!(
            upcoming_video_indices(false, 5, -1, true, false),
            vec![0, 1, 2, 3, 4]
        );
        assert!(upcoming_video_indices(true, 5, 2, true, false).is_empty());
        assert!(video_is_last_item(4, 5));
        assert!(video_is_not_item(-1));
    }

    #[test]
    fn moving_and_animating() {
        assert!(can_move_videos(true, true, 3, None));
        assert!(!can_move_videos(true, true, 3, Some("LL")));
        assert!(!can_move_videos(true, true, 1, None));
        assert!(!can_move_videos(false, true, 3, None));
        assert!(animate_playlist_items(true, 199));
        assert!(!animate_playlist_items(true, 200));
        assert_eq!(playlist_page_query_type(true), "user");
        assert_eq!(playlist_page_query_type(false), "");
    }
}
