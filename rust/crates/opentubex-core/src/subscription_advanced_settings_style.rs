//! The stylesheet geometry of `SubscriptionAdvancedSettings.css`
//! (`src/renderer/components/Settings/Subscriptions/SubscriptionAdvancedSettings.css`):
//! the "show removed videos" control and the subscription index
//! progress line under it.
//!
//! Caller boundary: Vue rendering, the settings state, and the theme
//! custom property (`--secondary-text-color`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the control is
//! `inline-size: fit-content` with an 8px block-start margin and no
//! other margin, and the progress line zeroes its margin (a `<p>`
//! would otherwise bring the browser's default block margins) and
//! sets `tabular-nums` so the counts do not jitter as they change.

/// Block-start margin of `.showRemovedVideos` (`margin-block: 8px 0`).
pub const SHOW_REMOVED_VIDEOS_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Block-end margin of `.showRemovedVideos`.
pub const SHOW_REMOVED_VIDEOS_MARGIN_BLOCK_END_PX: f64 = 0.0;
/// Inline margin of `.showRemovedVideos` on each side
/// (`margin-inline: 0`).
pub const SHOW_REMOVED_VIDEOS_MARGIN_INLINE_PX: f64 = 0.0;

/// Margin of `.indexProgress` on every side (`margin: 0`).
pub const INDEX_PROGRESS_MARGIN_PX: f64 = 0.0;
/// Font size of `.indexProgress`, in rem.
pub const INDEX_PROGRESS_FONT_SIZE_REM: f64 = 0.875;
/// Line height of `.indexProgress`, in rem.
pub const INDEX_PROGRESS_LINE_HEIGHT_REM: f64 = 1.25;
/// The theme token `.indexProgress` takes its color from.
pub const INDEX_PROGRESS_COLOR_VAR: &str = "--secondary-text-color";
/// `font-variant-numeric` of `.indexProgress`.
pub const INDEX_PROGRESS_FONT_VARIANT_NUMERIC: &str = "tabular-nums";

/// The inline size of `.showRemovedVideos`: `fit-content`, i.e. the
/// content's max-content size clamped into the available inline
/// size, but never below its min-content size. The caller measures
/// the content sizes; negative inputs clamp to zero, as a used
/// inline size cannot be negative.
pub fn show_removed_videos_inline_px(
    min_content_px: f64,
    max_content_px: f64,
    available_inline_px: f64,
) -> f64 {
    let min_content = min_content_px.max(0.0);
    let fitted = max_content_px.max(0.0).min(available_inline_px.max(0.0));
    fitted.max(min_content)
}

/// The block size `.showRemovedVideos` occupies including its
/// margins: only the 8px block-start margin adds to the control.
pub fn show_removed_videos_outer_block_px(control_block_px: f64) -> f64 {
    SHOW_REMOVED_VIDEOS_MARGIN_BLOCK_START_PX
        + control_block_px.max(0.0)
        + SHOW_REMOVED_VIDEOS_MARGIN_BLOCK_END_PX
}

/// The font size of `.indexProgress` in px for a root font size.
pub fn index_progress_font_size_px(root_font_px: f64) -> f64 {
    INDEX_PROGRESS_FONT_SIZE_REM * root_font_px.max(0.0)
}

/// The line height of `.indexProgress` in px for a root font size.
pub fn index_progress_line_height_px(root_font_px: f64) -> f64 {
    INDEX_PROGRESS_LINE_HEIGHT_REM * root_font_px.max(0.0)
}

/// The unitless line-height ratio of `.indexProgress`:
/// `1.25rem / 0.875rem`, independent of the root font size.
pub fn index_progress_line_height_ratio() -> f64 {
    INDEX_PROGRESS_LINE_HEIGHT_REM / INDEX_PROGRESS_FONT_SIZE_REM
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_content_takes_max_content_when_it_fits() {
        assert_eq!(show_removed_videos_inline_px(60.0, 180.0, 400.0), 180.0);
    }

    #[test]
    fn fit_content_shrinks_to_available_but_not_below_min_content() {
        assert_eq!(show_removed_videos_inline_px(60.0, 180.0, 120.0), 120.0);
        // Available below min-content: the control overflows at
        // min-content rather than shrinking further.
        assert_eq!(show_removed_videos_inline_px(60.0, 180.0, 40.0), 60.0);
        assert_eq!(show_removed_videos_inline_px(0.0, 180.0, 0.0), 0.0);
        assert_eq!(show_removed_videos_inline_px(-5.0, -1.0, -10.0), 0.0);
    }

    #[test]
    fn only_the_block_start_margin_adds_block_size() {
        assert_eq!(show_removed_videos_outer_block_px(36.0), 44.0);
        assert_eq!(show_removed_videos_outer_block_px(0.0), 8.0);
        assert_eq!(SHOW_REMOVED_VIDEOS_MARGIN_INLINE_PX, 0.0);
        assert_eq!(INDEX_PROGRESS_MARGIN_PX, 0.0);
    }

    #[test]
    fn progress_text_scales_with_the_root_font_size() {
        assert_eq!(index_progress_font_size_px(16.0), 14.0);
        assert_eq!(index_progress_line_height_px(16.0), 20.0);
        assert_eq!(index_progress_font_size_px(20.0), 17.5);
        assert_eq!(index_progress_line_height_px(0.0), 0.0);
    }

    #[test]
    fn progress_line_height_ratio_is_ten_sevenths() {
        assert!((index_progress_line_height_ratio() - 10.0 / 7.0).abs() < 1e-12);
        assert_eq!(INDEX_PROGRESS_COLOR_VAR, "--secondary-text-color");
        assert_eq!(INDEX_PROGRESS_FONT_VARIANT_NUMERIC, "tabular-nums");
    }
}
