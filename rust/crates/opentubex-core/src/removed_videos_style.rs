//! The stylesheet geometry of
//! `src/renderer/views/RemovedVideos/RemovedVideos.css`, the
//! removed-videos page: tracking banner, filters, and video rows.
//!
//! Caller boundary: Vue rendering, removed-video data and status,
//! actions, and theme properties (`--primary-color`, text colors,
//! `--secondary-card-bg-color`, `--destructive-color`,
//! `--page-title-offset`, `--ui-roundness`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the page caps
//! at 92dvi (not px), container queries are strict (`< 760px`,
//! `< 520px`, unlike inclusive media queries elsewhere), the
//! thumbnail box fits 4:3 placeholders inside a 16:9 frame, and
//! only `deleted`/`unavailable` statuses turn destructive.

pub const PAGE_MAX_DVI: f64 = 92.0;
pub const PAGE_MARGIN_BLOCK_END_PX: f64 = 60.0;
pub const DESCRIPTION_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const BANNER_GAP_BLOCK_PX: f64 = 8.0;
pub const BANNER_GAP_INLINE_PX: f64 = 16.0;
pub const BANNER_PADDING_BLOCK_PX: f64 = 12.0;
pub const BANNER_PADDING_INLINE_PX: f64 = 16.0;
pub const FILTER_GAP_PX: f64 = 12.0;
pub const LIST_GAP_PX: f64 = 4.0;

pub const ROW_THUMBNAIL_PX: f64 = 160.0;
pub const ROW_THUMBNAIL_NARROW_PX: f64 = 112.0;
pub const ROW_GAP_PX: f64 = 16.0;
pub const ROW_GAP_BLOCK_NARROW_PX: f64 = 8.0;
pub const ROW_GAP_INLINE_NARROW_PX: f64 = 12.0;
pub const ROW_PADDING_PX: f64 = 8.0;
pub const ROW_RADIUS_BASE_PX: f64 = 12.0;
pub const THUMBNAIL_RADIUS_BASE_PX: f64 = 8.0;
pub const THUMBNAIL_ASPECT_W: f64 = 16.0;
pub const THUMBNAIL_ASPECT_H: f64 = 9.0;
pub const BLUR_PX: f64 = 20.0;
pub const TITLE_LINE_CLAMP: u32 = 2;
pub const CHANNEL_AVATAR_PX: f64 = 20.0;

pub const DURATION_INSET_PX: f64 = 4.0;
pub const DURATION_PADDING_BLOCK_PX: f64 = 1.0;
pub const DURATION_PADDING_INLINE_PX: f64 = 4.0;
pub const DURATION_RADIUS_BASE_PX: f64 = 4.0;
pub const DURATION_BG_ALPHA: f64 = 0.75;
pub const ACTION_LABEL_CONTAINER_PX: f64 = 760.0;
pub const NARROW_CONTAINER_PX: f64 = 520.0;
pub const HIDDEN_LABEL_PX: f64 = 1.0;

/// Page inline size: 100% capped at 92% of the dynamic viewport
/// inline size.
pub fn page_inline_px(container_px: f64, viewport_inline_px: f64) -> f64 {
    container_px.min(PAGE_MAX_DVI / 100.0 * viewport_inline_px)
}

/// Action labels are visually hidden below 760px container
/// (strict: exactly 760px still shows them).
pub fn action_label_shown(container_px: f64) -> bool {
    container_px >= ACTION_LABEL_CONTAINER_PX
}

/// Narrow row layout below 520px container (strict).
pub fn narrow_row(container_px: f64) -> bool {
    container_px < NARROW_CONTAINER_PX
}

/// Thumbnail column width for the row grid.
pub fn thumbnail_column_px(container_px: f64) -> f64 {
    if narrow_row(container_px) {
        ROW_THUMBNAIL_NARROW_PX
    } else {
        ROW_THUMBNAIL_PX
    }
}

/// Thumbnail height from the 16:9 aspect ratio.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * THUMBNAIL_ASPECT_H / THUMBNAIL_ASPECT_W
}

/// Details column width: row minus padding, thumbnail, gaps, and
/// the actions column (which wraps to its own row when narrow,
/// so it takes no inline space there).
pub fn details_inline_px(row_px: f64, container_px: f64, actions_px: f64) -> f64 {
    if narrow_row(container_px) {
        row_px - 2.0 * ROW_PADDING_PX - ROW_THUMBNAIL_NARROW_PX - ROW_GAP_INLINE_NARROW_PX
    } else {
        row_px - 2.0 * ROW_PADDING_PX - ROW_THUMBNAIL_PX - 2.0 * ROW_GAP_PX - actions_px
    }
}

/// Status color token: destructive only for deleted/unavailable.
pub fn status_color(status: &str) -> Option<&'static str> {
    match status {
        "deleted" | "unavailable" => Some("--destructive-color"),
        _ => None,
    }
}

/// Row background token: secondary card only when highlighted.
pub fn row_background(highlighted: bool) -> Option<&'static str> {
    if highlighted {
        Some("--secondary-card-bg-color")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_caps_at_92dvi() {
        assert_eq!(page_inline_px(1000.0, 1000.0), 920.0);
        assert_eq!(page_inline_px(800.0, 1000.0), 800.0);
    }

    #[test]
    fn container_queries_are_strict() {
        assert!(action_label_shown(760.0));
        assert!(!action_label_shown(759.0));
        assert!(!narrow_row(520.0));
        assert!(narrow_row(519.0));
        assert_eq!(thumbnail_column_px(520.0), 160.0);
        assert_eq!(thumbnail_column_px(519.0), 112.0);
    }

    #[test]
    fn thumbnail_and_details_geometry() {
        assert_eq!(thumbnail_block_px(160.0), 90.0);
        assert_eq!(thumbnail_block_px(112.0), 63.0);
        assert_eq!(details_inline_px(800.0, 800.0, 100.0), 492.0);
        assert_eq!(details_inline_px(400.0, 400.0, 100.0), 260.0);
    }

    #[test]
    fn status_and_highlight_colors() {
        assert_eq!(status_color("deleted"), Some("--destructive-color"));
        assert_eq!(status_color("unavailable"), Some("--destructive-color"));
        assert_eq!(status_color("private"), None);
        assert_eq!(row_background(true), Some("--secondary-card-bg-color"));
        assert_eq!(row_background(false), None);
        assert_eq!(TITLE_LINE_CLAMP, 2);
    }
}
