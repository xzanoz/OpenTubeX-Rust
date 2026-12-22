//! Port of `src/renderer/composables/useMediaPlaylistSaving.js`.
//!
//! Caller boundary: Vue reactivity, the store getters and dispatches,
//! `playlistTakesVideo`, i18n translation, and showing the toast stay with
//! the caller. This module decides the derived state, which label and icon
//! apply, whether the quick bookmark toggle adds or removes, and which
//! toast follows the write.

/// Whether media can be saved at all: there is a playlist entry for it and
/// playlists are not hidden.
pub fn can_save(has_entry: bool, hide_playlists: bool) -> bool {
    has_entry && !hide_playlists
}

/// Whether any playlist already holds the media.
pub fn is_in_any_playlist(can_save: bool, in_playlist_counts: bool) -> bool {
    can_save && in_playlist_counts
}

/// Whether there is a quick bookmark playlist to toggle.
pub fn has_quick_bookmark_playlist(can_save: bool, has_playlist: bool) -> bool {
    can_save && has_playlist
}

/// Whether the media is already in the quick bookmark playlist.
pub fn is_quick_bookmarked(has_quick_bookmark_playlist: bool, in_quick_bookmark_ids: bool) -> bool {
    has_quick_bookmark_playlist && in_quick_bookmark_ids
}

/// A playlist synced with YouTube only takes YouTube videos, but removing
/// media that is already in it always stays possible.
pub fn quick_bookmark_enabled(
    has_quick_bookmark_playlist: bool,
    is_quick_bookmarked: bool,
    playlist_takes_video: bool,
) -> bool {
    has_quick_bookmark_playlist && (is_quick_bookmarked || playlist_takes_video)
}

/// Whether the quick bookmark button shows but refuses the media.
pub fn quick_bookmark_refused(
    has_quick_bookmark_playlist: bool,
    quick_bookmark_enabled: bool,
) -> bool {
    has_quick_bookmark_playlist && !quick_bookmark_enabled
}

/// The i18n key for the quick bookmark button, empty when there is no
/// quick bookmark playlist. The caller translates it with the playlist
/// name.
pub fn quick_bookmark_label_key(
    has_quick_bookmark_playlist: bool,
    quick_bookmark_refused: bool,
    is_quick_bookmarked: bool,
) -> &'static str {
    if !has_quick_bookmark_playlist {
        return "";
    }
    if quick_bookmark_refused {
        return "User Playlists.Only YouTube Videos Can Be Saved In {playlistName}";
    }
    if is_quick_bookmarked {
        "User Playlists.Remove from Favorites"
    } else {
        "User Playlists.Add to Favorites"
    }
}

/// The add-to-playlist button icon, checked when a playlist has the media.
pub fn add_to_playlist_icon(is_in_any_playlist: bool) -> [&'static str; 2] {
    if is_in_any_playlist {
        ["fac", "playlist-check"]
    } else {
        ["fac", "playlist-add"]
    }
}

/// What toggling the quick bookmark does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickBookmarkToggle {
    Add,
    Remove,
}

/// The toggle action, or `None` when the button is disabled. Removing
/// takes out every entry of the media, like the button of YouTube videos.
pub fn toggle_quick_bookmark(
    quick_bookmark_enabled: bool,
    is_quick_bookmarked: bool,
) -> Option<QuickBookmarkToggle> {
    if !quick_bookmark_enabled {
        return None;
    }
    Some(if is_quick_bookmarked {
        QuickBookmarkToggle::Remove
    } else {
        QuickBookmarkToggle::Add
    })
}

/// The toast after the write: its i18n key and icon. `succeeded` is what
/// the store dispatch resolved to; the caller translates the key with the
/// playlist name.
pub fn toggle_toast(
    toggle: QuickBookmarkToggle,
    succeeded: bool,
) -> (&'static str, [&'static str; 2]) {
    match (toggle, succeeded) {
        (QuickBookmarkToggle::Remove, true) => (
            "Video.Video has been removed from {playlistName}",
            ["fas", "trash"],
        ),
        (QuickBookmarkToggle::Remove, false) => (
            "Video.There was a problem removing the video from {playlistName}",
            ["fas", "circle-exclamation"],
        ),
        (QuickBookmarkToggle::Add, true) => (
            "Video.Video has been saved to {playlistName}",
            ["fas", "bookmark"],
        ),
        (QuickBookmarkToggle::Add, false) => (
            "Video.There was a problem saving the video to {playlistName}",
            ["fas", "circle-exclamation"],
        ),
    }
}

/// The image the toast shows: the thumbnail, or none when the source's
/// `getThumbnail() || null` falls back, which an empty string also does.
pub fn toast_image(thumbnail: Option<&str>) -> Option<&str> {
    thumbnail.filter(|image| !image.is_empty())
}

/// Whether the add-to-playlist prompt may open.
pub fn open_add_to_playlist_prompt(can_save: bool) -> bool {
    can_save
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_needs_an_entry_and_visible_playlists() {
        assert!(can_save(true, false));
        assert!(!can_save(false, false));
        assert!(!can_save(true, true));
        assert!(!can_save(false, true));
    }

    #[test]
    fn membership_needs_saving_to_be_possible_first() {
        assert!(is_in_any_playlist(true, true));
        assert!(!is_in_any_playlist(false, true));
        assert!(!is_in_any_playlist(true, false));
        assert!(has_quick_bookmark_playlist(true, true));
        assert!(!has_quick_bookmark_playlist(false, true));
        assert!(is_quick_bookmarked(true, true));
        assert!(!is_quick_bookmarked(false, true));
    }

    #[test]
    fn a_refusing_playlist_still_allows_removing() {
        assert!(quick_bookmark_enabled(true, false, true));
        assert!(quick_bookmark_enabled(true, true, false));
        assert!(!quick_bookmark_enabled(true, false, false));
        assert!(!quick_bookmark_enabled(false, true, true));
        assert!(quick_bookmark_refused(true, false));
        assert!(!quick_bookmark_refused(true, true));
        assert!(!quick_bookmark_refused(false, false));
    }

    #[test]
    fn label_keys_follow_refusal_then_membership() {
        assert_eq!(quick_bookmark_label_key(false, true, true), "");
        assert_eq!(
            quick_bookmark_label_key(true, true, true),
            "User Playlists.Only YouTube Videos Can Be Saved In {playlistName}"
        );
        assert_eq!(
            quick_bookmark_label_key(true, false, true),
            "User Playlists.Remove from Favorites"
        );
        assert_eq!(
            quick_bookmark_label_key(true, false, false),
            "User Playlists.Add to Favorites"
        );
    }

    #[test]
    fn add_icon_is_checked_when_a_playlist_has_it() {
        assert_eq!(add_to_playlist_icon(true), ["fac", "playlist-check"]);
        assert_eq!(add_to_playlist_icon(false), ["fac", "playlist-add"]);
    }

    #[test]
    fn toggle_adds_removes_or_does_nothing() {
        assert_eq!(
            toggle_quick_bookmark(true, false),
            Some(QuickBookmarkToggle::Add)
        );
        assert_eq!(
            toggle_quick_bookmark(true, true),
            Some(QuickBookmarkToggle::Remove)
        );
        assert_eq!(toggle_quick_bookmark(false, false), None);
        assert_eq!(toggle_quick_bookmark(false, true), None);
    }

    #[test]
    fn toasts_cover_success_and_failure_both_ways() {
        assert_eq!(
            toggle_toast(QuickBookmarkToggle::Remove, true),
            (
                "Video.Video has been removed from {playlistName}",
                ["fas", "trash"]
            )
        );
        assert_eq!(
            toggle_toast(QuickBookmarkToggle::Remove, false).1,
            ["fas", "circle-exclamation"]
        );
        assert_eq!(
            toggle_toast(QuickBookmarkToggle::Add, true),
            (
                "Video.Video has been saved to {playlistName}",
                ["fas", "bookmark"]
            )
        );
        assert_eq!(
            toggle_toast(QuickBookmarkToggle::Add, false).0,
            "Video.There was a problem saving the video to {playlistName}"
        );
    }

    #[test]
    fn empty_thumbnail_falls_back_to_no_image() {
        assert_eq!(toast_image(Some("thumb.jpg")), Some("thumb.jpg"));
        assert_eq!(toast_image(Some("")), None);
        assert_eq!(toast_image(None), None);
        assert!(open_add_to_playlist_prompt(true));
        assert!(!open_add_to_playlist_prompt(false));
    }
}
