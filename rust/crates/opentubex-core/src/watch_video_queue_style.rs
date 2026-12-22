//! The stylesheet geometry of `WatchVideoQueue.scss`
//! (`src/renderer/components/WatchVideoQueue/WatchVideoQueue.scss`):
//! the watch queue card and its fullscreen dock form, the
//! segmented reorderable rows, and the narrow and coarse-pointer
//! adaptations.
//!
//! Caller boundary: Vue rendering, the queue data, the reorder
//! composable that paints `--reorder-row-color` and the row
//! offsets, the compact level in `data-compact`, and the theme
//! custom properties (`--panel-resize-size`, `--card-bg-color`,
//! `--phone-touch-target`, `--scrollbar-track-width`,
//! `--card-padding-inline`, `--shape-corner-*`, `--motion-*`,
//! `--title-line-limit`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the header is scoped by
//! its own class, not the card, because phone panels teleport it
//! out; compact levels shed the title icon, then the labels, then
//! the count; and a dragged row rounds all four corners while
//! resting rows only round the group's outer ones.

/// Card top padding.
pub const CARD_PADDING_BLOCK_START_PX: f64 = 16.0;
/// Header gap and bottom padding; the fullscreen dock header
/// spaces its actions tighter, and a very narrow dock tighter
/// still.
pub const HEADER_GAP_PX: f64 = 16.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const FULLSCREEN_HEADER_GAP_PX: f64 = 4.0;
/// Header gap outside the fullscreen dock, where the actions
/// are icon buttons.
pub const ICON_HEADER_GAP_PX: f64 = 8.0;
/// Queue title and count type.
pub const TITLE_FONT_PX: f64 = 18.0;
pub const COUNT_FONT_PX: f64 = 13.0;
/// Gap between segmented rows and above the list.
pub const ROW_GAP_PX: f64 = 2.0;
pub const LIST_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Default list cap: `var(--panel-resize-size, 480px)`.
pub const ITEMS_DEFAULT_MAX_BLOCK_PX: f64 = 480.0;
/// Row grid: drag handle track, gap, block padding. The handle
/// track grows to the phone touch target on coarse pointers.
pub const HANDLE_TRACK_PX: f64 = 30.0;
pub const ROW_GAP_INLINE_PX: f64 = 8.0;
pub const ROW_PADDING_BLOCK_PX: f64 = 8.0;
/// Row background mix of the primary text color into the card
/// background, and the icon button hover mix.
pub const ROW_PRIMARY_TEXT_MIX: f64 = 0.06;
pub const ICON_HOVER_PRIMARY_TEXT_MIX: f64 = 0.12;
/// Height a never-mounted windowed row estimates.
pub const WINDOWED_SHELL_BLOCK_PX: f64 = 104.0;
/// Header action size outside the dock, and its minimum inside.
pub const HEADER_ACTION_PX: f64 = 40.0;
pub const FULLSCREEN_ACTION_MIN_PX: f64 = 36.0;
pub const FULLSCREEN_ACTION_PADDING_PX: f64 = 6.0;
pub const FULLSCREEN_ACTION_FONT_PX: f64 = 13.0;
/// Fullscreen header action hover wash: white at 20%.
pub const FULLSCREEN_ACTION_HOVER_ALPHA: f64 = 0.2;
/// Default phone touch target: `var(--phone-touch-target, 48px)`.
pub const PHONE_TOUCH_TARGET_PX: f64 = 48.0;
/// External media row: gap, padding, and the thumbnail track
/// cap of 45% minus the 10px the gap takes.
pub const EXTERNAL_GAP_PX: f64 = 10.0;
pub const EXTERNAL_PADDING_PX: f64 = 6.0;
pub const EXTERNAL_THUMB_TRACK_FRACTION: f64 = 0.45;
/// Queue thumbnail inline size; it scales down in narrow rows
/// instead of cropping. Short landscape docks shrink it to
/// match the child card's rule.
pub const THUMBNAIL_INLINE_PX: f64 = 133.0;
pub const LANDSCAPE_THUMBNAIL_INLINE_PX: f64 = 80.0;
pub const LANDSCAPE_THUMBNAIL_BLOCK_PX: f64 = 45.0;
/// Duration badge inset, padding, and type.
pub const DURATION_INSET_PX: f64 = 4.0;
pub const DURATION_PADDING_BLOCK_PX: f64 = 3.0;
pub const DURATION_PADDING_INLINE_PX: f64 = 4.0;
pub const DURATION_FONT_PX: f64 = 12.0;
pub const DURATION_LINE_HEIGHT: f64 = 1.2;
/// Title and author type in external rows.
pub const VIDEO_TITLE_FONT_PX: f64 = 15.0;
pub const VIDEO_TITLE_LINE_HEIGHT: f64 = 1.3;
pub const AUTHOR_FONT_PX: f64 = 12.0;
/// Fullscreen title clamp, in lines.
pub const FULLSCREEN_TITLE_LINES: u32 = 2;
/// Container widths: at and below 200px the dock header
/// tightens; at and below 320px rows stack.
pub const NARROW_HEADER_MAX_PX: f64 = 200.0;
pub const STACKED_MAX_PX: f64 = 320.0;
/// Viewport width at and below which phone sizing applies even
/// with a fine pointer.
pub const PHONE_MAX_WIDTH_PX: f64 = 600.0;
/// Short landscape height cap, inclusive.
pub const LANDSCAPE_MAX_HEIGHT_PX: f64 = 600.0;

/// Whether the card is positioned, so the resize handle sits in
/// its corner: everywhere except the fullscreen dock.
pub fn card_positioned(fullscreen_queue: bool) -> bool {
    !fullscreen_queue
}

/// The list's block cap: the resize size or its 480px default
/// in the card; uncapped in the fullscreen dock, where the list
/// flexes instead.
pub fn items_max_block_px(fullscreen_queue: bool, panel_resize_px: Option<f64>) -> Option<f64> {
    if fullscreen_queue {
        None
    } else {
        Some(panel_resize_px.unwrap_or(ITEMS_DEFAULT_MAX_BLOCK_PX))
    }
}

/// Whether phone sizing applies: `(width <= 600px)` or a coarse
/// pointer, either one alone.
pub fn phone_sizing(width_px: f64, coarse_pointer: bool) -> bool {
    width_px <= PHONE_MAX_WIDTH_PX || coarse_pointer
}

/// The drag handle track and handle size: the phone touch
/// target under phone sizing, 30px otherwise.
pub fn handle_px(width_px: f64, coarse_pointer: bool, touch_target_px: Option<f64>) -> f64 {
    if phone_sizing(width_px, coarse_pointer) {
        touch_target_px.unwrap_or(PHONE_TOUCH_TARGET_PX)
    } else {
        HANDLE_TRACK_PX
    }
}

/// Row corner radius tokens, start pair then end pair. Resting
/// rows round only the group's outer corners; a dragged row
/// lifts out with all four large. A lone row is both first and
/// last, so all four are large even at rest.
pub fn row_radius_tokens(first: bool, last: bool, dragging: bool) -> (&'static str, &'static str) {
    let large = "--shape-corner-large-increased";
    let tight = "--shape-corner-extra-small";
    (
        if first || dragging { large } else { tight },
        if last || dragging { large } else { tight },
    )
}

/// The drag handle cursor: `grab`, `grabbing` while pressed.
pub fn handle_cursor(active: bool) -> &'static str {
    if active {
        "grabbing"
    } else {
        "grab"
    }
}

/// The drag handle radius token: a circle at rest and on hover,
/// the medium token while pressed.
pub fn handle_radius_token(active: bool) -> Option<&'static str> {
    active.then_some("--shape-corner-medium")
}

/// What a fullscreen compact level hides. Level 1 drops the
/// title icon; level 2 also turns the actions into unlabeled
/// 36px circles; level 3 also drops the count. Levels outside
/// 1..=3 hide nothing, matching the attribute selectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactHiding {
    pub title_icon: bool,
    pub action_labels: bool,
    pub count: bool,
    pub actions_are_circles: bool,
}

pub fn compact_hiding(level: u32) -> CompactHiding {
    match level {
        1 => CompactHiding {
            title_icon: true,
            action_labels: false,
            count: false,
            actions_are_circles: false,
        },
        2 => CompactHiding {
            title_icon: true,
            action_labels: true,
            count: false,
            actions_are_circles: true,
        },
        3 => CompactHiding {
            title_icon: true,
            action_labels: true,
            count: true,
            actions_are_circles: true,
        },
        _ => CompactHiding {
            title_icon: false,
            action_labels: false,
            count: false,
            actions_are_circles: false,
        },
    }
}

/// The clear-queue label outside the fullscreen dock is always
/// hidden, because the actions there are icon buttons; inside
/// the dock only compact levels 2 and 3 hide it.
pub fn clear_label_hidden(fullscreen_dock_header: bool, compact_level: u32) -> bool {
    if fullscreen_dock_header {
        compact_hiding(compact_level).action_labels
    } else {
        true
    }
}

/// Queue thumbnail block size at its 16:9 ratio, capped by the
/// row: inline size is 133px or the full row when narrower.
pub fn thumbnail_inline_px(row_inline_px: f64) -> f64 {
    THUMBNAIL_INLINE_PX.min(row_inline_px)
}

pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * 9.0 / 16.0
}

/// The external row's thumbnail track: `fit-content(calc(45% -
/// 10px))`, never wider than the thumbnail itself.
pub fn external_thumb_track_px(row_inline_px: f64) -> f64 {
    (EXTERNAL_THUMB_TRACK_FRACTION * row_inline_px - EXTERNAL_GAP_PX).min(THUMBNAIL_INLINE_PX)
}

/// Whether the short-landscape thumbnail shrink applies:
/// landscape at most 600px tall, in the fullscreen dock only.
pub fn landscape_thumbnail(fullscreen_queue: bool, landscape: bool, height_px: f64) -> bool {
    fullscreen_queue && landscape && height_px <= LANDSCAPE_MAX_HEIGHT_PX
}

/// Whether narrow-dock rows stack the menu under the handle and
/// the thumbnail above the text: container at most 320px.
pub fn rows_stacked(container_inline_px: f64) -> bool {
    container_inline_px <= STACKED_MAX_PX
}

/// Whether the dock header tightens further: container at most
/// 200px.
pub fn header_tightened(container_inline_px: f64) -> bool {
    container_inline_px <= NARROW_HEADER_MAX_PX
}

/// The list's block overscroll behavior outside the dock:
/// contained, except coarse pointers let edge swipes keep
/// scrolling the watch page.
pub fn items_overscroll_block(fullscreen_queue: bool, coarse_pointer: bool) -> &'static str {
    if !fullscreen_queue && coarse_pointer {
        "auto"
    } else {
        "contain"
    }
}

/// Whether external titles clamp to the title line limit: only
/// when the limit is on and the row is not keyboard-focused.
pub fn external_title_clamped(limit_title_lines: bool, focus_visible: bool) -> bool {
    limit_title_lines && !focus_visible
}

/// The fullscreen list's inline margins and end padding: 16px
/// start, 4px end, plus the scrollbar track and 4px of padding
/// so rows clear the overlay scrollbar.
pub fn fullscreen_items_inline(scrollbar_track_px: f64) -> (f64, f64, f64) {
    (16.0, 4.0, scrollbar_track_px + 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_caps_in_the_card_and_flexes_in_the_dock() {
        assert_eq!(items_max_block_px(false, None), Some(480.0));
        assert_eq!(items_max_block_px(false, Some(300.0)), Some(300.0));
        assert_eq!(items_max_block_px(true, Some(300.0)), None);
        assert!(card_positioned(false));
        assert!(!card_positioned(true));
    }

    #[test]
    fn phone_sizing_needs_narrow_or_coarse_either_alone() {
        assert!(phone_sizing(600.0, false));
        assert!(!phone_sizing(601.0, false));
        assert!(phone_sizing(1200.0, true));
        assert_eq!(handle_px(1200.0, false, None), 30.0);
        assert_eq!(handle_px(600.0, false, None), 48.0);
        assert_eq!(handle_px(1200.0, true, Some(52.0)), 52.0);
    }

    #[test]
    fn only_outer_corners_round_until_a_row_is_dragged() {
        let large = "--shape-corner-large-increased";
        let tight = "--shape-corner-extra-small";
        assert_eq!(row_radius_tokens(true, false, false), (large, tight));
        assert_eq!(row_radius_tokens(false, true, false), (tight, large));
        assert_eq!(row_radius_tokens(false, false, false), (tight, tight));
        assert_eq!(row_radius_tokens(true, true, false), (large, large));
        assert_eq!(row_radius_tokens(false, false, true), (large, large));
        assert_eq!(handle_cursor(false), "grab");
        assert_eq!(handle_cursor(true), "grabbing");
        assert_eq!(handle_radius_token(true), Some("--shape-corner-medium"));
        assert_eq!(handle_radius_token(false), None);
    }

    #[test]
    fn compact_levels_shed_icon_then_labels_then_count() {
        assert!(!compact_hiding(0).title_icon);
        assert!(compact_hiding(1).title_icon);
        assert!(!compact_hiding(1).action_labels);
        assert!(compact_hiding(2).actions_are_circles);
        assert!(!compact_hiding(2).count);
        assert!(compact_hiding(3).count);
        assert!(!compact_hiding(4).title_icon);
        assert!(clear_label_hidden(false, 0));
        assert!(!clear_label_hidden(true, 1));
        assert!(clear_label_hidden(true, 2));
    }

    #[test]
    fn thumbnails_scale_down_instead_of_cropping() {
        assert_eq!(thumbnail_inline_px(400.0), 133.0);
        assert_eq!(thumbnail_inline_px(100.0), 100.0);
        assert_eq!(thumbnail_block_px(80.0), 45.0);
        assert_eq!(external_thumb_track_px(400.0), 133.0);
        assert_eq!(external_thumb_track_px(200.0), 80.0);
        assert!(landscape_thumbnail(true, true, 600.0));
        assert!(!landscape_thumbnail(true, true, 601.0));
        assert!(!landscape_thumbnail(false, true, 500.0));
    }

    #[test]
    fn narrow_containers_stack_and_tighten_at_the_edges() {
        assert!(rows_stacked(320.0));
        assert!(!rows_stacked(321.0));
        assert!(header_tightened(200.0));
        assert!(!header_tightened(201.0));
        assert_eq!(items_overscroll_block(false, true), "auto");
        assert_eq!(items_overscroll_block(false, false), "contain");
        assert_eq!(items_overscroll_block(true, true), "contain");
        assert!(external_title_clamped(true, false));
        assert!(!external_title_clamped(true, true));
        assert!(!external_title_clamped(false, false));
        assert_eq!(fullscreen_items_inline(10.0), (16.0, 4.0, 14.0));
    }
}
