//! Port of the pure logic in
//! `src/renderer/components/FtPlaylistSelector/FtPlaylistSelector.vue`.
//!
//! Caller boundary: rendering, the store getters, the first-visible
//! directive, `playlistTakesVideo`, `getSavedVideoThumbnailUrl`, and
//! translation stay with the caller. This module holds the title
//! truncation, the video presence counts and which message they pick,
//! the thumbnail choice, and the toggle guard.

/// Default of the `appearance` prop.
pub const DEFAULT_APPEARANCE: &str = "grid";
/// The two appearances the prop validator accepts.
pub const APPEARANCES: [&str; 2] = ["grid", "list"];
/// Longest title shown before it is cut with an ellipsis, in UTF-16
/// code units as JavaScript counts string length.
pub const TITLE_LIMIT: usize = 255;
/// Root class of the selector row.
pub const ROOT_CLASS: &str = "ft-playlist-selector";
/// Extra root class while the playlist is selected.
pub const SELECTED_CLASS: &str = "selected";
/// Class blurring the thumbnail when thumbnails are blurred.
pub const BLUR_CLASS: &str = "blur";

/// The `appearance` prop validator.
pub fn valid_appearance(appearance: &str) -> bool {
    APPEARANCES.contains(&appearance)
}

/// The thumbnail `sizes` attribute: narrower in list appearance.
pub fn thumbnail_sizes(appearance: &str) -> &'static str {
    if appearance == "list" {
        "112px"
    } else {
        "245px"
    }
}

/// The root classes in template order: the base class, the appearance,
/// and `selected` while selected.
pub fn root_classes(appearance: &str, selected: bool) -> Vec<&str> {
    let mut classes = vec![ROOT_CLASS, appearance];
    if selected {
        classes.push(SELECTED_CLASS);
    }
    classes
}

/// `titleForDisplay`: a missing or non-string title (`None`) shows as
/// empty, a title over the limit is cut to the limit plus `...`.
/// Length and cutting count UTF-16 code units, as in JavaScript; a cut
/// through a surrogate pair yields the replacement character where
/// JavaScript would keep a lone surrogate.
pub fn title_for_display(title: Option<&str>) -> String {
    let Some(title) = title else {
        return String::new();
    };
    let units: Vec<u16> = title.encode_utf16().collect();
    if units.len() <= TITLE_LIMIT {
        title.to_string()
    } else {
        let mut cut = String::from_utf16_lossy(&units[..TITLE_LIMIT]);
        cut.push_str("...");
        cut
    }
}

/// Whether a YouTube-synced playlist refuses some of the videos to be
/// added: fewer are taken than are waiting.
pub fn refuses_some_videos(taken_count: usize, to_add_count: usize) -> bool {
    taken_count < to_add_count
}

/// How often the single video to be added already sits in the
/// playlist, duplicates included. Zero unless exactly one video is
/// waiting.
pub fn lone_presence_count(to_add_ids: &[&str], playlist_video_ids: &[&str]) -> usize {
    if to_add_ids.len() != 1 {
        return 0;
    }
    playlist_video_ids
        .iter()
        .filter(|video_id| **video_id == to_add_ids[0])
        .count()
}

/// How many of the taken videos are already in the playlist, counting
/// a waiting video once per time it waits. Zero unless at least two
/// videos are waiting (`to_add_count` is the full waiting list, before
/// refused videos are dropped).
pub fn multi_presence_count(
    to_add_count: usize,
    taken_ids: &[&str],
    playlist_video_ids: &[&str],
) -> usize {
    if to_add_count < 2 {
        return 0;
    }
    taken_ids
        .iter()
        .filter(|video_id| playlist_video_ids.contains(video_id))
        .count()
}

/// Which presence message shows, with the counts the caller feeds to
/// the translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceText {
    /// "Added {count} Times" for the single waiting video.
    Lone { count: usize },
    /// "{videoCount}/{totalVideoCount} Videos Already Added".
    AlreadyAdded {
        video_count: usize,
        total_video_count: usize,
    },
    /// "{videoCount}/{totalVideoCount} Videos Will Be Added".
    WillBeAdded {
        video_count: usize,
        total_video_count: usize,
    },
}

/// The presence message decision. The lone message wins when it
/// exists; otherwise the multi message says how many are already
/// added when duplicates are allowed or everything taken is already
/// there, and how many will be added otherwise. The total is the full
/// waiting list, refused videos included.
pub fn presence_text(
    lone_count: usize,
    multi_count: usize,
    adding_duplicates_enabled: bool,
    taken_count: usize,
    to_add_count: usize,
) -> Option<PresenceText> {
    if lone_count > 0 {
        return Some(PresenceText::Lone { count: lone_count });
    }
    if multi_count == 0 {
        return None;
    }
    if adding_duplicates_enabled || taken_count == multi_count {
        Some(PresenceText::AlreadyAdded {
            video_count: multi_count,
            total_video_count: to_add_count,
        })
    } else {
        Some(PresenceText::WillBeAdded {
            video_count: taken_count - multi_count,
            total_video_count: to_add_count,
        })
    }
}

/// The presence line shows only once the row has first scrolled into
/// view and there is a message.
pub fn presence_text_visible(first_visible_seen: bool, has_text: bool) -> bool {
    first_visible_seen && has_text
}

/// Where the row's thumbnail comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thumbnail<'a> {
    /// The placeholder image.
    Placeholder,
    /// The playlist's custom thumbnail.
    Custom(&'a str),
    /// The first video's saved thumbnail, as resolved by the caller.
    FirstVideo(&'a str),
}

/// The `thumbnail` computed: hidden thumbnails and an empty playlist
/// use the placeholder, a custom thumbnail (an empty string counts as
/// none, as in JavaScript) wins over the first video's, and a first
/// video without a resolvable thumbnail falls back to the placeholder.
pub fn thumbnail<'a>(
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

/// Toggling emits `selected` with the playlist ID, unless disabled.
pub fn toggle_selection(disabled: bool, playlist_id: &str) -> Option<&str> {
    if disabled {
        None
    } else {
        Some(playlist_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_validator_and_sizes() {
        assert!(valid_appearance("grid"));
        assert!(valid_appearance("list"));
        assert!(!valid_appearance("compact"));
        assert_eq!(thumbnail_sizes("list"), "112px");
        assert_eq!(thumbnail_sizes("grid"), "245px");
        // Anything that is not list gets the grid size.
        assert_eq!(thumbnail_sizes("compact"), "245px");
    }

    #[test]
    fn root_classes_follow_selection() {
        assert_eq!(
            root_classes("grid", true),
            vec!["ft-playlist-selector", "grid", "selected"]
        );
        assert_eq!(
            root_classes("list", false),
            vec!["ft-playlist-selector", "list"]
        );
    }

    #[test]
    fn short_and_missing_titles_show_as_they_are() {
        assert_eq!(title_for_display(None), "");
        assert_eq!(title_for_display(Some("")), "");
        assert_eq!(title_for_display(Some("Mix")), "Mix");
        let at_limit = "a".repeat(255);
        assert_eq!(title_for_display(Some(&at_limit)), at_limit);
    }

    #[test]
    fn long_titles_are_cut_with_an_ellipsis() {
        let over = "a".repeat(256);
        assert_eq!(
            title_for_display(Some(&over)),
            format!("{}...", "a".repeat(255))
        );
    }

    #[test]
    fn title_length_counts_utf16_units() {
        // Each crab is two UTF-16 units, so 128 of them are over.
        let crabs = "🦀".repeat(128);
        let shown = title_for_display(Some(&crabs));
        assert!(shown.ends_with("..."));
        // 127 whole crabs plus the replacement for the split pair.
        assert_eq!(shown.chars().count(), 127 + 1 + 3);
        let fits = "🦀".repeat(127);
        assert_eq!(title_for_display(Some(&fits)), fits);
    }

    #[test]
    fn refuses_only_when_some_videos_are_left_out() {
        assert!(refuses_some_videos(1, 2));
        assert!(!refuses_some_videos(2, 2));
        assert!(!refuses_some_videos(0, 0));
    }

    #[test]
    fn lone_presence_counts_duplicates() {
        assert_eq!(lone_presence_count(&["a"], &["a", "b", "a"]), 2);
        assert_eq!(lone_presence_count(&["a"], &["b"]), 0);
        assert_eq!(lone_presence_count(&[], &["a"]), 0);
        assert_eq!(lone_presence_count(&["a", "b"], &["a", "b"]), 0);
    }

    #[test]
    fn multi_presence_counts_each_waiting_video() {
        assert_eq!(multi_presence_count(3, &["a", "b", "c"], &["a", "c"]), 2);
        // A video waiting twice counts twice.
        assert_eq!(multi_presence_count(2, &["a", "a"], &["a"]), 2);
        // Under two waiting videos the count is not computed.
        assert_eq!(multi_presence_count(1, &["a"], &["a"]), 0);
        assert_eq!(multi_presence_count(0, &[], &["a"]), 0);
    }

    #[test]
    fn presence_text_prefers_the_lone_message() {
        assert_eq!(
            presence_text(2, 0, false, 1, 1),
            Some(PresenceText::Lone { count: 2 })
        );
        assert_eq!(presence_text(0, 0, false, 2, 2), None);
    }

    #[test]
    fn presence_text_already_added_branches() {
        // Duplicates allowed: report what is already there.
        assert_eq!(
            presence_text(0, 1, true, 3, 3),
            Some(PresenceText::AlreadyAdded {
                video_count: 1,
                total_video_count: 3
            })
        );
        // Everything taken is already there, even without duplicates.
        assert_eq!(
            presence_text(0, 2, false, 2, 4),
            Some(PresenceText::AlreadyAdded {
                video_count: 2,
                total_video_count: 4
            })
        );
        // Otherwise report how many new ones will be added; the total
        // still counts the refused videos.
        assert_eq!(
            presence_text(0, 1, false, 3, 4),
            Some(PresenceText::WillBeAdded {
                video_count: 2,
                total_video_count: 4
            })
        );
    }

    #[test]
    fn presence_text_waits_for_first_visibility() {
        assert!(presence_text_visible(true, true));
        assert!(!presence_text_visible(false, true));
        assert!(!presence_text_visible(true, false));
    }

    #[test]
    fn thumbnail_choice_order() {
        assert_eq!(
            thumbnail(true, Some("custom"), Some("first"), true),
            Thumbnail::Placeholder
        );
        assert_eq!(
            thumbnail(false, Some("custom"), Some("first"), true),
            Thumbnail::Custom("custom")
        );
        // An empty custom thumbnail is falsy in JavaScript.
        assert_eq!(
            thumbnail(false, Some(""), Some("first"), true),
            Thumbnail::FirstVideo("first")
        );
        assert_eq!(thumbnail(false, None, None, true), Thumbnail::Placeholder);
        assert_eq!(
            thumbnail(false, None, Some("first"), false),
            Thumbnail::Placeholder
        );
    }

    #[test]
    fn toggle_emits_unless_disabled() {
        assert_eq!(toggle_selection(false, "pl1"), Some("pl1"));
        assert_eq!(toggle_selection(true, "pl1"), None);
    }
}
