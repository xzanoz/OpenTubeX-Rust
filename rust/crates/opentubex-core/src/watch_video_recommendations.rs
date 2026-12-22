//! Port of the pure logic in
//! `src/renderer/components/WatchVideoRecommendations/WatchVideoRecommendations.vue`:
//! which recommendations show, the card and header state, and the offline
//! thumbnail choice.
//!
//! Caller boundary: `hidden_by_preferences` holds one flag per video from
//! the caller's block-list check; scrolling, blur and rendering stay with
//! the caller.

/// The indices that show: offline downloads are never filtered, online
/// recommendations drop the ones hidden by preferences.
pub fn visible_indices(offline: bool, hidden_by_preferences: &[bool]) -> Vec<usize> {
    hidden_by_preferences
        .iter()
        .enumerate()
        .filter(|(_, hidden)| offline || !**hidden)
        .map(|(index, _)| index)
        .collect()
}

/// The card stays when anything shows, or when the Up Next filters hid
/// everything so the card can show them.
pub fn card_visible(visible_count: usize, filters_hide_all: bool) -> bool {
    visible_count > 0 || filters_hide_all
}

/// The header title key.
pub fn heading_key(offline: bool) -> &'static str {
    if offline {
        "Downloads.Available Offline"
    } else {
        "Up Next"
    }
}

/// The filter options show only online and outside the fullscreen dock,
/// which shows a close button instead.
pub fn options_visible(offline: bool, fullscreen_overlay: bool) -> bool {
    !offline && !fullscreen_overlay
}

pub fn close_button_visible(fullscreen_overlay: bool) -> bool {
    fullscreen_overlay
}

/// The "filters hide all" message replaces the list only online; offline
/// with nothing visible renders neither list nor message.
pub fn filtered_empty_visible(offline: bool, visible_count: usize) -> bool {
    !offline && visible_count == 0
}

/// The offline thumbnail: the placeholder while thumbnails are hidden or
/// the video has none (empty string is falsy in JS).
pub fn offline_thumbnail<'a>(
    hide_thumbnails: bool,
    thumbnail: Option<&'a str>,
    placeholder: &'a str,
) -> &'a str {
    if hide_thumbnails {
        return placeholder;
    }
    match thumbnail {
        Some(thumbnail) if !thumbnail.is_empty() => thumbnail,
        _ => placeholder,
    }
}

/// Match the five loading rows so the card is populated when the
/// skeleton disappears: the first five start visible.
pub fn initial_visible(index: usize) -> bool {
    index < 5
}

/// The exposed scroll top, 0 before the scroller exists.
pub fn scroll_top(scroller_scroll_top: Option<f64>) -> f64 {
    scroller_scroll_top.unwrap_or(0.0)
}

/// Scroll restoration only applies to the fullscreen dock with a live
/// scroller.
pub fn restore_scroll_allowed(fullscreen_overlay: bool, has_scroller: bool) -> bool {
    fullscreen_overlay && has_scroller
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_shows_everything_online_filters() {
        let hidden = [false, true, false, true];
        assert_eq!(visible_indices(true, &hidden), [0, 1, 2, 3]);
        assert_eq!(visible_indices(false, &hidden), [0, 2]);
        assert!(visible_indices(false, &[true, true]).is_empty());
        assert!(visible_indices(true, &[]).is_empty());
    }

    #[test]
    fn card_visibility() {
        assert!(card_visible(1, false));
        assert!(card_visible(0, true));
        assert!(!card_visible(0, false));
    }

    #[test]
    fn header_state() {
        assert_eq!(heading_key(true), "Downloads.Available Offline");
        assert_eq!(heading_key(false), "Up Next");
        assert!(options_visible(false, false));
        assert!(!options_visible(true, false));
        assert!(!options_visible(false, true));
        assert!(close_button_visible(true));
        assert!(!close_button_visible(false));
    }

    #[test]
    fn filtered_empty_message() {
        assert!(filtered_empty_visible(false, 0));
        assert!(!filtered_empty_visible(true, 0));
        assert!(!filtered_empty_visible(false, 3));
    }

    #[test]
    fn offline_thumbnail_choice() {
        assert_eq!(offline_thumbnail(true, Some("t.jpg"), "ph.svg"), "ph.svg");
        assert_eq!(offline_thumbnail(false, Some("t.jpg"), "ph.svg"), "t.jpg");
        assert_eq!(offline_thumbnail(false, Some(""), "ph.svg"), "ph.svg");
        assert_eq!(offline_thumbnail(false, None, "ph.svg"), "ph.svg");
    }

    #[test]
    fn initial_visibility_and_scroll() {
        assert!(initial_visible(0));
        assert!(initial_visible(4));
        assert!(!initial_visible(5));
        assert_eq!(scroll_top(Some(120.0)), 120.0);
        assert_eq!(scroll_top(None), 0.0);
        assert!(restore_scroll_allowed(true, true));
        assert!(!restore_scroll_allowed(false, true));
        assert!(!restore_scroll_allowed(true, false));
    }
}
