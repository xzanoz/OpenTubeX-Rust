//! Port of `src/renderer/components/FtElementList/FtElementList.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtAutoGrid`/`FtListLazyWrapper`, the
//! list-type and thumbnail-size composables, store settings, and
//! `getFirstScreenItemCount` (ported separately from
//! `listFirstScreen.js`) stay with the caller, which passes their
//! results in. This module owns the display resolution, the per-item
//! key and flags, and the move/remove emit names. There is no JS unit
//! test for this component; the tests below follow the source
//! branches.

/// Events the list re-emits from its items, each with
/// `(videoId, playlistItemId)`.
pub const EMITS: [&str; 5] = [
    "move-video-down",
    "move-video-up",
    "move-video-to-the-top",
    "move-video-to-the-bottom",
    "remove-from-playlist",
];

/// `displayValue`: an empty `display` prop falls back to the list type
/// from the composable (`grid`, `fullWidth`, or `list`).
pub fn display_value<'a>(display: &'a str, list_type: &'a str) -> &'a str {
    if display.is_empty() {
        list_type
    } else {
        display
    }
}

/// `effectiveDisplayValue`: full width is a single-column grid, so its
/// items render as grid cards; YouTube-style Shorts always grid.
pub fn effective_display_value(youtube_style_shorts: bool, display_value: &str) -> &'static str {
    if youtube_style_shorts || display_value != "list" {
        "grid"
    } else {
        "list"
    }
}

/// Whether `FtAutoGrid` lays the items out as a grid.
pub fn is_grid(effective_display_value: &str) -> bool {
    effective_display_value != "list"
}

/// The lazy wrapper's appearance for an item.
pub fn item_appearance(youtube_style_shorts: bool) -> &'static str {
    if youtube_style_shorts {
        "youtubeShort"
    } else {
        "result"
    }
}

/// An item's `data-type`: the `dataType` prop wins over the item's own
/// type. An empty string is falsy in the original, so it falls through
/// like a missing value.
pub fn item_data_type<'a>(
    data_type: Option<&'a str>,
    result_type: Option<&'a str>,
) -> Option<&'a str> {
    match data_type {
        Some(value) if !value.is_empty() => Some(value),
        _ => result_type,
    }
}

/// The identity fields `getResultKey` reads from an item. `None`
/// mirrors a missing JS property; empty strings are falsy and fall
/// through the chain like missing values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultIdentity<'a> {
    pub result_type: Option<&'a str>,
    pub video_id: Option<&'a str>,
    pub playlist_id: Option<&'a str>,
    pub post_id: Option<&'a str>,
    pub id: Option<&'a str>,
    pub underscore_id: Option<&'a str>,
    pub author_id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub playlist_item_id: Option<&'a str>,
    pub last_updated_at: Option<i64>,
}

fn first_truthy<'a>(values: &[Option<&'a str>]) -> Option<&'a str> {
    values
        .iter()
        .copied()
        .find(|value| matches!(value, Some(text) if !text.is_empty()))
        .flatten()
}

/// `getResultKey`: `` `${type}-${id}-${occurrence}-${lastUpdatedAt || 0}` ``.
/// The occurrence distinguishes repeated items (playlist item ID, else
/// the index) unless stable keys are requested. A missing type or ID
/// stringifies as `undefined`, as in the JS template literal.
pub fn result_key(
    data_type: Option<&str>,
    result: &ResultIdentity,
    stable_item_keys: bool,
    index: usize,
) -> String {
    let result_type = item_data_type(data_type, result.result_type).unwrap_or("undefined");
    let id = first_truthy(&[
        result.video_id,
        result.playlist_id,
        result.post_id,
        result.id,
        result.underscore_id,
        result.author_id,
        result.title,
    ])
    .unwrap_or("undefined");
    let occurrence = if stable_item_keys {
        String::new()
    } else {
        match result.playlist_item_id {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => index.to_string(),
        }
    };
    let last_updated_at = result.last_updated_at.unwrap_or(0);
    format!("{result_type}-{id}-{occurrence}-{last_updated_at}")
}

/// How many leading items mount right away: none when every item
/// renders lazily, otherwise the caller's computed first-screen count.
pub fn first_screen_item_count(render_all_items_lazily: bool, computed_count: usize) -> usize {
    if render_all_items_lazily {
        0
    } else {
        computed_count
    }
}

/// Whether an item is on the first screen and mounts immediately.
pub fn is_first_screen(index: usize, first_screen_item_count: usize) -> bool {
    index < first_screen_item_count
}

/// Per-item move affordances: the prop enables the action, the item's
/// position decides whether it can actually move.
pub fn can_move_video_up(enabled: bool, index: usize) -> bool {
    enabled && index > 0
}

pub fn can_move_video_down(enabled: bool, index: usize, playlist_items_length: usize) -> bool {
    // The original compares against `playlistItemsLength - 1`, which is
    // -1 for an empty playlist and never true for a real index.
    enabled && (index as i64) < (playlist_items_length as i64) - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_falls_back_to_list_type() {
        assert_eq!(display_value("", "grid"), "grid");
        assert_eq!(display_value("list", "grid"), "list");
    }

    #[test]
    fn effective_display_collapses_to_grid_or_list() {
        assert_eq!(effective_display_value(false, "list"), "list");
        assert_eq!(effective_display_value(false, "grid"), "grid");
        assert_eq!(effective_display_value(false, "fullWidth"), "grid");
        assert_eq!(effective_display_value(true, "list"), "grid");
        assert!(is_grid("grid"));
        assert!(!is_grid("list"));
    }

    #[test]
    fn item_appearance_and_data_type() {
        assert_eq!(item_appearance(true), "youtubeShort");
        assert_eq!(item_appearance(false), "result");
        assert_eq!(
            item_data_type(Some("video"), Some("channel")),
            Some("video")
        );
        assert_eq!(item_data_type(None, Some("channel")), Some("channel"));
        assert_eq!(item_data_type(Some(""), Some("channel")), Some("channel"));
        assert_eq!(item_data_type(None, None), None);
    }

    #[test]
    fn result_key_uses_first_truthy_id() {
        let result = ResultIdentity {
            result_type: Some("video"),
            video_id: Some("abc"),
            playlist_id: Some("pl"),
            playlist_item_id: Some("item1"),
            last_updated_at: Some(42),
            ..Default::default()
        };
        assert_eq!(result_key(None, &result, false, 3), "video-abc-item1-42");
        // Stable keys drop the occurrence.
        assert_eq!(result_key(None, &result, true, 3), "video-abc--42");
        // The dataType prop overrides the item type.
        assert_eq!(
            result_key(Some("playlist"), &result, false, 3),
            "playlist-abc-item1-42"
        );
    }

    #[test]
    fn result_key_falls_through_empty_and_missing_fields() {
        let result = ResultIdentity {
            video_id: Some(""),
            author_id: Some("chan"),
            ..Default::default()
        };
        // No type, occurrence from the index, lastUpdatedAt defaults to 0.
        assert_eq!(result_key(None, &result, false, 7), "undefined-chan-7-0");

        let empty = ResultIdentity::default();
        assert_eq!(
            result_key(None, &empty, false, 0),
            "undefined-undefined-0-0"
        );

        let titled = ResultIdentity {
            result_type: Some("post"),
            title: Some("Hello"),
            ..Default::default()
        };
        assert_eq!(result_key(None, &titled, false, 1), "post-Hello-1-0");
    }

    #[test]
    fn first_screen_count_respects_lazy_rendering() {
        assert_eq!(first_screen_item_count(true, 12), 0);
        assert_eq!(first_screen_item_count(false, 12), 12);
        assert!(is_first_screen(0, 12));
        assert!(!is_first_screen(12, 12));
        assert!(!is_first_screen(0, 0));
    }

    #[test]
    fn move_affordances_depend_on_position() {
        assert!(!can_move_video_up(true, 0));
        assert!(can_move_video_up(true, 1));
        assert!(!can_move_video_up(false, 1));
        assert!(can_move_video_down(true, 0, 3));
        assert!(!can_move_video_down(true, 2, 3));
        assert!(!can_move_video_down(false, 0, 3));
        assert!(!can_move_video_down(true, 0, 0));
        assert!(!can_move_video_down(true, 0, 1));
    }
}
