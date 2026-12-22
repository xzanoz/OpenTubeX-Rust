//! The stylesheet decisions of `metadataRepair.css`
//! (`src/renderer/components/metadataRepair.css`), shared scoped by
//! the History and UserPlaylists views: the repair prompt's width and
//! checkbox geometry, the details and status boxes, and the progress
//! bar.
//!
//! Caller boundary: Vue rendering, i18n, the repair state machine
//! (`historyRepair.js`), and the theme custom properties the colors
//! and corner shapes resolve through stay with the caller, which
//! supplies the container width and root font size. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the checkbox label is padded
//! so its 40px state circle stays inside the focus outline, and the
//! progress bar is restyled for the WebKit and Mozilla pseudo
//! elements as well as the standard element.

/// Gap between a repair title's icon and text, in CSS pixels.
pub const TITLE_GAP_PX: f64 = 12.0;
/// The prompt content is at most this wide: `min(480px, 100%)`.
pub const PROMPT_MAX_INLINE_PX: f64 = 480.0;
/// Prompt line height, as a multiple of the font size.
pub const PROMPT_LINE_HEIGHT: f64 = 1.6;
/// Long words in the prompt, counts, and error wrap anywhere.
pub const OVERFLOW_WRAP: &str = "anywhere";

/// Checkbox label minimum block size, keeping the 40px state circle
/// inside the label's focus outline.
pub const CHECKBOX_LABEL_MIN_BLOCK_PX: f64 = 48.0;
/// Checkbox label block padding, in CSS pixels.
pub const CHECKBOX_LABEL_PADDING_BLOCK_PX: f64 = 12.0;
/// Checkbox label inline padding as (start, end): room for the box.
pub const CHECKBOX_LABEL_PADDING_INLINE_PX: (f64, f64) = (48.0, 16.0);
/// The checkbox box (`label::before`) inline-start inset.
pub const CHECKBOX_BOX_INSET_INLINE_START_PX: f64 = 16.0;
/// The check mark and state layer (`label::after`,
/// `.checkboxStateLayer`) inline-start inset.
pub const CHECKBOX_STATE_INSET_INLINE_START_PX: f64 = 25.0;

/// Space below the repair description, in CSS pixels.
pub const DESCRIPTION_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Details box padding on every side, in CSS pixels.
pub const DETAILS_PADDING_PX: f64 = 16.0;
/// Details box inline-start border width; its color is the primary
/// color custom property.
pub const DETAILS_BORDER_INLINE_START_PX: f64 = 3.0;
/// Notice and counts font size, in `rem`.
pub const SMALL_FONT_REM: f64 = 0.9;
/// Status title font size, in `rem`, and its line height.
pub const STATUS_TITLE_FONT_REM: f64 = 1.0;
pub const STATUS_TITLE_LINE_HEIGHT: f64 = 1.5;
/// Error line height.
pub const ERROR_LINE_HEIGHT: f64 = 1.5;

/// Gap between the prompt action buttons, and the padding above them.
pub const ACTIONS_GAP_PX: f64 = 8.0;
pub const ACTIONS_PADDING_BLOCK_START_PX: f64 = 8.0;
/// Minimum block size of the prompt and status header buttons.
pub const BUTTON_MIN_BLOCK_PX: f64 = 44.0;

/// Status box padding, and its block margin, in CSS pixels.
pub const STATUS_PADDING_PX: f64 = 16.0;
pub const STATUS_MARGIN_BLOCK_PX: f64 = 16.0;
/// Counts block margin, in CSS pixels; the counts use tabular
/// numbers at weight 500.
pub const COUNTS_MARGIN_BLOCK_PX: f64 = 12.0;
pub const COUNTS_FONT_WEIGHT: u32 = 500;
pub const COUNTS_FONT_VARIANT_NUMERIC: &str = "tabular-nums";

/// Progress bar block size, in CSS pixels; it spans the full inline
/// size with the native appearance removed.
pub const PROGRESS_BLOCK_PX: f64 = 6.0;
/// The pseudo elements the progress fill and track are styled
/// through, beside the element itself.
pub const PROGRESS_PSEUDO_ELEMENTS: [&str; 3] = [
    "::-webkit-progress-bar",
    "::-webkit-progress-value",
    "::-moz-progress-bar",
];

/// The prompt content's inline size: `min(480px, 100%)` of its
/// container.
pub fn prompt_inline_size_px(container_inline_px: f64) -> f64 {
    PROMPT_MAX_INLINE_PX.min(container_inline_px)
}

/// How far the check mark sits inside the checkbox box: the state
/// inset minus the box inset.
pub fn checkbox_state_offset_px() -> f64 {
    CHECKBOX_STATE_INSET_INLINE_START_PX - CHECKBOX_BOX_INSET_INLINE_START_PX
}

/// A `rem` font size in CSS pixels at the caller's root font size.
pub fn rem_px(rem: f64, root_font_px: f64) -> f64 {
    rem * root_font_px
}

/// The details box's outer inline size for a content inline size:
/// the stylesheet sets no `box-sizing`, so the 16px padding on both
/// sides and the 3px inline-start border add to the content.
pub fn details_outer_inline_size_px(content_inline_px: f64) -> f64 {
    content_inline_px + 2.0 * DETAILS_PADDING_PX + DETAILS_BORDER_INLINE_START_PX
}

/// The total gap between `count` prompt action buttons in a row:
/// 8px between neighbors, nothing for zero or one button. Wrapped
/// rows gap the same way, per row.
pub fn actions_gap_total_px(count: usize) -> f64 {
    count.saturating_sub(1) as f64 * ACTIONS_GAP_PX
}

/// Whether a progress fraction fills that share of the bar: the
/// stylesheet only colors the fill, so the caller clamps the value
/// the element reports; this is the filled inline size for a
/// fraction already in `0.0..=1.0`.
pub fn progress_fill_inline_size_px(bar_inline_px: f64, fraction: f64) -> f64 {
    bar_inline_px * fraction
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_caps_at_480_but_shrinks_with_the_container() {
        assert_eq!(prompt_inline_size_px(800.0), 480.0);
        assert_eq!(prompt_inline_size_px(480.0), 480.0);
        assert_eq!(prompt_inline_size_px(360.0), 360.0);
    }

    #[test]
    fn checkbox_state_sits_inside_the_box() {
        assert_eq!(checkbox_state_offset_px(), 9.0);
        // The label's inline-start padding leaves room for the box,
        // its inset, and the state layer.
        assert!(CHECKBOX_LABEL_PADDING_INLINE_PX.0 > CHECKBOX_STATE_INSET_INLINE_START_PX);
        assert_eq!(CHECKBOX_LABEL_MIN_BLOCK_PX, BUTTON_MIN_BLOCK_PX + 4.0);
    }

    #[test]
    fn rem_sizes_scale_with_the_root_font() {
        assert_eq!(rem_px(SMALL_FONT_REM, 16.0), 14.4);
        assert_eq!(rem_px(STATUS_TITLE_FONT_REM, 16.0), 16.0);
        assert_eq!(rem_px(SMALL_FONT_REM, 20.0), 18.0);
    }

    #[test]
    fn details_box_adds_padding_and_border() {
        assert_eq!(details_outer_inline_size_px(400.0), 435.0);
        assert_eq!(details_outer_inline_size_px(0.0), 35.0);
    }

    #[test]
    fn action_gaps_count_neighbors_only() {
        assert_eq!(actions_gap_total_px(0), 0.0);
        assert_eq!(actions_gap_total_px(1), 0.0);
        assert_eq!(actions_gap_total_px(2), 8.0);
        assert_eq!(actions_gap_total_px(4), 24.0);
    }

    #[test]
    fn progress_fill_is_the_fraction_of_the_bar() {
        assert_eq!(progress_fill_inline_size_px(400.0, 0.0), 0.0);
        assert_eq!(progress_fill_inline_size_px(400.0, 0.25), 100.0);
        assert_eq!(progress_fill_inline_size_px(400.0, 1.0), 400.0);
        assert_eq!(PROGRESS_PSEUDO_ELEMENTS.len(), 3);
    }
}
