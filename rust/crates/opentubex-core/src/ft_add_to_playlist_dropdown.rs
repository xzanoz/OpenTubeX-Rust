//! Port of the pure logic in
//! `src/renderer/components/FtAddToPlaylistDropdown/FtAddToPlaylistDropdown.vue`.
//!
//! Caller boundary: rendering the sheet and rows, the store getters
//! and dispatches, `filterPlaylistsBySearch`, `playlistTakesVideo`,
//! `getSavedVideoThumbnailUrl`, toasts, measuring the DOM for the
//! locked search size, and the window resize listener stay with the
//! caller. This module holds the layout decisions, the frozen row
//! order, which playlists contain or refuse the video, and the toggle
//! and toast decisions.

use std::cmp::Ordering;

/// Default of the `belowPlayer` prop.
pub const DEFAULT_BELOW_PLAYER: bool = true;
/// Default of the `forceSheet` prop.
pub const DEFAULT_FORCE_SHEET: bool = false;
/// Root class of the dropdown.
pub const ROOT_CLASS: &str = "addToPlaylistDropdown";
/// Extra root class in the phone layout.
pub const PHONE_CLASS: &str = "phonePlaylistPicker";
/// Class of a row whose playlist refuses the video.
pub const REFUSED_CLASS: &str = "refused";
/// Thumbnail `sizes` attribute of a row.
pub const THUMBNAIL_SIZES: &str = "48px";

/// The phone layout is forced or the compact layout is on.
pub fn phone_layout(force_sheet: bool, compact_layout: bool) -> bool {
    force_sheet || compact_layout
}

/// What closing the sheet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetClose {
    /// Phone layout: hide the sheet, which then closes the dropdown.
    HideSheet,
    /// Outside phones the sheet only wraps the dropdown, so closing
    /// it closes the dropdown right away.
    CloseDropdown,
}

/// `handleSheetClose`.
pub fn sheet_close(is_phone_layout: bool) -> SheetClose {
    if is_phone_layout {
        SheetClose::HideSheet
    } else {
        SheetClose::CloseDropdown
    }
}

/// On the watch page the sheet docks below the player; that needs the
/// `belowPlayer` prop and a phone panel player above it.
pub fn docked(below_player: bool, has_phone_panel_player: bool) -> bool {
    below_player && has_phone_panel_player
}

/// The search text the watcher reacts to: trimmed. JavaScript also
/// trims some characters Rust does not, such as U+FEFF; the caller
/// passes the already trimmed text if that matters.
pub fn processed_search(search: &str) -> &str {
    search.trim()
}

/// Whether a locked search size applies: never for the docked sheet,
/// which has a fixed size already.
pub fn search_size_applies(is_phone_layout: bool, is_docked: bool, has_locked_size: bool) -> bool {
    has_locked_size && !(is_phone_layout && is_docked)
}

/// The root keeps its pre-search inline size only outside the phone
/// layout; the list keeps its block size in both.
pub fn root_min_inline_size(search_size_applies: bool, is_phone_layout: bool) -> bool {
    search_size_applies && !is_phone_layout
}

/// What the search watcher does to the locked size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSizeAction {
    /// The search cleared, so the lock is released.
    Release,
    /// Searching started and the rows can be measured, so lock the
    /// size they had before searching.
    Lock,
    /// Keep the lock as it is.
    Keep,
}

/// The `processedSearch` watcher decision.
pub fn search_size_action(
    processed_search: &str,
    has_locked_size: bool,
    has_root: bool,
    has_list_scroller: bool,
) -> SearchSizeAction {
    if processed_search.is_empty() {
        SearchSizeAction::Release
    } else if !has_locked_size && has_root && has_list_scroller {
        SearchSizeAction::Lock
    } else {
        SearchSizeAction::Keep
    }
}

/// Playlist IDs newest first, by `lastUpdatedAt` with a missing value
/// counting as 0. The sort is stable, as in JavaScript, so equal
/// timestamps keep their input order; a NaN timestamp compares equal
/// to everything, as a NaN comparator result does.
pub fn sorted_playlist_ids<'a>(playlists: &[(&'a str, Option<f64>)]) -> Vec<&'a str> {
    let mut rows: Vec<(&str, f64)> = playlists
        .iter()
        .map(|(id, updated)| (*id, updated.unwrap_or(0.0)))
        .collect();
    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    rows.into_iter().map(|(id, _)| id).collect()
}

/// The row order while the dropdown is open: the frozen initial order
/// for playlists that still exist, then playlists created since, in
/// their current order. IDs are assumed unique, as playlist IDs are.
pub fn playlist_row_order<'a>(initial_order: &[&'a str], current_ids: &[&'a str]) -> Vec<&'a str> {
    let mut rows: Vec<&str> = Vec::new();
    for id in initial_order {
        if current_ids.contains(id) && !rows.contains(id) {
            rows.push(id);
        }
    }
    for id in current_ids {
        if !rows.contains(id) {
            rows.push(id);
        }
    }
    rows
}

/// IDs of the playlists that already contain the video, in playlist
/// order. Each entry is a playlist ID and its video IDs.
pub fn contained_ids<'a>(playlists: &[(&'a str, &[&str])], video_id: &str) -> Vec<&'a str> {
    playlists
        .iter()
        .filter(|(_, video_ids)| video_ids.contains(&video_id))
        .map(|(id, _)| *id)
        .collect()
}

/// A playlist synced with YouTube refuses a video it does not take,
/// unless a copy is already saved there, which can still be removed.
pub fn refuses_video(contained: bool, takes_video: bool) -> bool {
    !contained && !takes_video
}

/// What activating a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleAction {
    /// The playlist refuses the video; nothing happens.
    Ignore,
    /// Remove every copy of the video from the playlist.
    Remove,
    /// Save the video to the playlist.
    Add,
}

/// `togglePlaylist`'s branch.
pub fn toggle_action(refused: bool, contained: bool) -> ToggleAction {
    if refused {
        ToggleAction::Ignore
    } else if contained {
        ToggleAction::Remove
    } else {
        ToggleAction::Add
    }
}

/// The toast after a toggle: the translation key and the icon name
/// (both `fas` in the source). `removed` is the removal branch,
/// otherwise the save branch; `success` is what the store returned.
pub fn toggle_toast(removed: bool, success: bool) -> (&'static str, &'static str) {
    match (removed, success) {
        (true, true) => ("Video.Video has been removed from {playlistName}", "trash"),
        (true, false) => (
            "Video.There was a problem removing the video from {playlistName}",
            "circle-exclamation",
        ),
        (false, true) => ("Video.Video has been saved to {playlistName}", "bookmark"),
        (false, false) => (
            "Video.There was a problem saving the video to {playlistName}",
            "circle-exclamation",
        ),
    }
}

/// The row's state icon: a solid bookmark when the video is in the
/// playlist, an outline one otherwise. Returns the icon prefix and
/// name.
pub fn state_icon(contained: bool) -> (&'static str, &'static str) {
    if contained {
        ("fas", "bookmark")
    } else {
        ("far", "bookmark")
    }
}

/// Where a row's thumbnail comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thumbnail<'a> {
    /// The placeholder image.
    Placeholder,
    /// The playlist's custom thumbnail.
    Custom(&'a str),
    /// The first video's saved thumbnail, as resolved by the caller.
    FirstVideo(&'a str),
}

/// `playlistThumbnail`: hidden thumbnails and an empty playlist use
/// the placeholder, a custom thumbnail (an empty string counts as
/// none) wins over the first video's, and an unresolvable first
/// thumbnail falls back to the placeholder.
pub fn playlist_thumbnail<'a>(
    thumbnails_hidden: bool,
    custom_thumbnail: Option<&'a str>,
    first_video_thumbnail: Option<&'a str>,
    has_videos: bool,
) -> Thumbnail<'a> {
    if thumbnails_hidden {
        return Thumbnail::Placeholder;
    }
    if let Some(custom) = custom_thumbnail.filter(|custom| !custom.is_empty()) {
        return Thumbnail::Custom(custom);
    }
    if has_videos {
        if let Some(first) = first_video_thumbnail {
            return Thumbnail::FirstVideo(first);
        }
    }
    Thumbnail::Placeholder
}

/// The title the create-playlist prompt starts with: the configured
/// default, or empty when there is none.
pub fn create_prompt_title(default_title: Option<&str>) -> &str {
    default_title.unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_decisions() {
        assert!(phone_layout(true, false));
        assert!(phone_layout(false, true));
        assert!(!phone_layout(false, false));
        assert_eq!(sheet_close(true), SheetClose::HideSheet);
        assert_eq!(sheet_close(false), SheetClose::CloseDropdown);
        assert!(docked(true, true));
        assert!(!docked(true, false));
        assert!(!docked(false, true));
    }

    #[test]
    fn search_is_trimmed() {
        assert_eq!(processed_search("  mix  "), "mix");
        assert_eq!(processed_search("   "), "");
        assert_eq!(processed_search(""), "");
    }

    #[test]
    fn locked_search_size_skips_the_docked_sheet() {
        assert!(search_size_applies(false, false, true));
        assert!(search_size_applies(true, false, true));
        assert!(!search_size_applies(true, true, true));
        assert!(!search_size_applies(false, false, false));
        assert!(root_min_inline_size(true, false));
        assert!(!root_min_inline_size(true, true));
        assert!(!root_min_inline_size(false, false));
    }

    #[test]
    fn search_watcher_locks_once_and_releases_on_clear() {
        assert_eq!(
            search_size_action("", true, true, true),
            SearchSizeAction::Release
        );
        assert_eq!(
            search_size_action("mix", false, true, true),
            SearchSizeAction::Lock
        );
        // Already locked, or nothing to measure: keep as is.
        assert_eq!(
            search_size_action("mix", true, true, true),
            SearchSizeAction::Keep
        );
        assert_eq!(
            search_size_action("mix", false, false, true),
            SearchSizeAction::Keep
        );
        assert_eq!(
            search_size_action("mix", false, true, false),
            SearchSizeAction::Keep
        );
    }

    #[test]
    fn playlists_sort_newest_first_missing_counts_as_zero() {
        let playlists = [
            ("old", Some(10.0)),
            ("new", Some(30.0)),
            ("never", None),
            ("mid", Some(20.0)),
        ];
        assert_eq!(
            sorted_playlist_ids(&playlists),
            vec!["new", "mid", "old", "never"]
        );
    }

    #[test]
    fn equal_timestamps_keep_input_order() {
        let playlists = [
            ("a", Some(5.0)),
            ("b", None),
            ("c", Some(0.0)),
            ("d", Some(5.0)),
        ];
        assert_eq!(sorted_playlist_ids(&playlists), vec!["a", "d", "b", "c"]);
        assert_eq!(sorted_playlist_ids(&[]), Vec::<&str>::new());
    }

    #[test]
    fn row_order_freezes_then_appends_new_playlists() {
        // "b" was deleted while open, "d" was created: it goes last
        // even though it is first in the current order.
        assert_eq!(
            playlist_row_order(&["a", "b", "c"], &["d", "c", "a"]),
            vec!["a", "c", "d"]
        );
        assert_eq!(playlist_row_order(&[], &["a", "b"]), vec!["a", "b"]);
        assert_eq!(playlist_row_order(&["a"], &[]), Vec::<&str>::new());
    }

    #[test]
    fn contained_ids_finds_playlists_holding_the_video() {
        let playlists: [(&str, &[&str]); 3] = [
            ("p1", &["v1", "v2"]),
            ("p2", &["v3"]),
            ("p3", &["v2", "v2"]),
        ];
        assert_eq!(contained_ids(&playlists, "v2"), vec!["p1", "p3"]);
        assert_eq!(contained_ids(&playlists, "nope"), Vec::<&str>::new());
    }

    #[test]
    fn refusal_and_toggle_branches() {
        assert!(refuses_video(false, false));
        assert!(!refuses_video(true, false));
        assert!(!refuses_video(false, true));
        assert_eq!(toggle_action(true, false), ToggleAction::Ignore);
        assert_eq!(toggle_action(false, true), ToggleAction::Remove);
        assert_eq!(toggle_action(false, false), ToggleAction::Add);
    }

    #[test]
    fn toggle_toasts_cover_both_branches() {
        assert_eq!(
            toggle_toast(true, true),
            ("Video.Video has been removed from {playlistName}", "trash")
        );
        assert_eq!(toggle_toast(true, false).1, "circle-exclamation");
        assert_eq!(
            toggle_toast(false, true),
            ("Video.Video has been saved to {playlistName}", "bookmark")
        );
        assert_eq!(toggle_toast(false, false).1, "circle-exclamation");
        assert_eq!(state_icon(true), ("fas", "bookmark"));
        assert_eq!(state_icon(false), ("far", "bookmark"));
    }

    #[test]
    fn thumbnail_choice_order() {
        assert_eq!(
            playlist_thumbnail(true, Some("custom"), Some("first"), true),
            Thumbnail::Placeholder
        );
        assert_eq!(
            playlist_thumbnail(false, Some("custom"), Some("first"), true),
            Thumbnail::Custom("custom")
        );
        assert_eq!(
            playlist_thumbnail(false, Some(""), Some("first"), true),
            Thumbnail::FirstVideo("first")
        );
        assert_eq!(
            playlist_thumbnail(false, None, None, false),
            Thumbnail::Placeholder
        );
    }

    #[test]
    fn create_prompt_title_defaults_to_empty() {
        assert_eq!(create_prompt_title(Some("My Playlist")), "My Playlist");
        assert_eq!(create_prompt_title(Some("")), "");
        assert_eq!(create_prompt_title(None), "");
    }
}
