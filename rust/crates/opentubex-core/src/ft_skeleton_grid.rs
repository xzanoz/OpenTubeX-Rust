//! Port of the pure logic in
//! `src/renderer/components/FtSkeletonGrid/FtSkeletonGrid.vue`.
//!
//! Caller boundary: rendering `FtAutoGrid` and the shimmer cards, and
//! reading the list type (`useListType`), stay with the caller, which
//! passes the display value in. There is no JavaScript unit test for
//! this component; the tests below follow the source branches.

/// Default of the `count` prop.
pub const DEFAULT_COUNT: i64 = 12;
/// Default of the `youtubeStyleShorts` prop.
pub const DEFAULT_YOUTUBE_STYLE_SHORTS: bool = false;
/// The skeleton is hidden from assistive technology.
pub const ARIA_HIDDEN: bool = true;
/// Attribute marking the grid as a tab loading indicator.
pub const TAB_LOADING_ATTRIBUTE: &str = "data-tab-loading-indicator";
/// Class on each skeleton card.
pub const CARD_CLASS: &str = "skeletonCard";
/// Extra card class in list display.
pub const LIST_CARD_CLASS: &str = "listCard";
/// Extra card class for YouTube-style shorts.
pub const SHORTS_CARD_CLASS: &str = "youtubeStyleShorts";
/// Classes on the thumbnail placeholder.
pub const THUMBNAIL_CLASSES: [&str; 2] = ["skeletonThumbnail", "ft-shimmer"];
/// Class wrapping the text-line placeholders.
pub const DETAILS_CLASS: &str = "skeletonDetails";
/// Classes on a full text-line placeholder.
pub const LINE_CLASSES: [&str; 2] = ["skeletonLine", "ft-shimmer"];
/// Classes on the short text-line placeholder.
pub const SHORT_LINE_CLASSES: [&str; 3] = ["skeletonLine", "short", "ft-shimmer"];
/// Display value that lays cards out as a list.
pub const LIST_DISPLAY: &str = "list";

/// The `grid` prop handed to `FtAutoGrid`:
/// `youtubeStyleShorts || displayValue !== 'list'`. Shorts force the
/// grid even in list display.
pub fn grid(youtube_style_shorts: bool, display_value: &str) -> bool {
    youtube_style_shorts || display_value != LIST_DISPLAY
}

/// The classes on each skeleton card, in template order: the base
/// class, `listCard` only for a plain list, and `youtubeStyleShorts`
/// whenever shorts are on (including in list display, where it
/// replaces `listCard`).
pub fn card_classes(display_value: &str, youtube_style_shorts: bool) -> Vec<&'static str> {
    let mut classes = vec![CARD_CLASS];
    if display_value == LIST_DISPLAY && !youtube_style_shorts {
        classes.push(LIST_CARD_CLASS);
    }
    if youtube_style_shorts {
        classes.push(SHORTS_CARD_CLASS);
    }
    classes
}

/// The card keys from `v-for="n in count"`: `1..=count`. A zero or
/// negative count renders no cards.
pub fn card_keys(count: i64) -> Vec<i64> {
    (1..=count).collect()
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants, clippy::bool_assert_comparison)]
mod tests {
    use super::*;

    #[test]
    fn grid_unless_plain_list() {
        assert!(grid(false, "grid"));
        assert!(!grid(false, "list"));
        assert!(grid(true, "list"));
        assert!(grid(true, "grid"));
        // Any other display value counts as not-a-list.
        assert!(grid(false, ""));
        assert!(grid(false, "List"));
        assert!(!grid(DEFAULT_YOUTUBE_STYLE_SHORTS, "list"));
    }

    #[test]
    fn card_classes_follow_display_and_shorts() {
        assert_eq!(card_classes("grid", false), ["skeletonCard"]);
        assert_eq!(card_classes("list", false), ["skeletonCard", "listCard"]);
        assert_eq!(
            card_classes("grid", true),
            ["skeletonCard", "youtubeStyleShorts"]
        );
        // Shorts in list display drop listCard but keep the shorts class.
        assert_eq!(
            card_classes("list", true),
            ["skeletonCard", "youtubeStyleShorts"]
        );
        assert_eq!(card_classes("", false), ["skeletonCard"]);
    }

    #[test]
    fn card_keys_run_from_one_to_count() {
        assert_eq!(card_keys(DEFAULT_COUNT), (1..=12).collect::<Vec<_>>());
        assert_eq!(card_keys(1), [1]);
        assert_eq!(card_keys(3), [1, 2, 3]);
        assert!(card_keys(0).is_empty());
        assert!(card_keys(-4).is_empty());
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(ARIA_HIDDEN, true);
        assert_eq!(TAB_LOADING_ATTRIBUTE, "data-tab-loading-indicator");
        assert_eq!(THUMBNAIL_CLASSES, ["skeletonThumbnail", "ft-shimmer"]);
        assert_eq!(DETAILS_CLASS, "skeletonDetails");
        assert_eq!(LINE_CLASSES, ["skeletonLine", "ft-shimmer"]);
        assert_eq!(SHORT_LINE_CLASSES, ["skeletonLine", "short", "ft-shimmer"]);
    }
}
