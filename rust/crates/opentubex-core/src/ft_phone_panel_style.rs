//! The stylesheet geometry of `FtPhonePanel.css`
//! (`src/renderer/components/FtPhonePanel/FtPhonePanel.css`),
//! the phone watch-page panel host, scroller, and header.
//!
//! Caller boundary: Vue rendering, which panel is shown, the
//! overlay scrollbars, the software keyboard, and the theme
//! custom properties (`--phone-touch-target`,
//! `--primary-text-color`, `--panel-field-height`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! host and its closed dialog are `display: contents` so the
//! panel lays out in the page, the panel resets `--ui-density`
//! to 1 because a docked sheet moves out of the page, and the
//! fill card's background keeps the height it had without the
//! keyboard so its gradients do not shift.

/// Header row gaps: 4px between rows, 8px between items.
pub const HEADER_ROW_GAP_PX: f64 = 4.0;
pub const HEADER_COLUMN_GAP_PX: f64 = 8.0;
/// Header title size, weight, letter spacing, and line height.
pub const TITLE_FONT_REM: f64 = 1.1;
pub const TITLE_FONT_WEIGHT: u32 = 600;
pub const TITLE_LETTER_SPACING_EM: f64 = -0.01;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;
/// Inline-end margin spacing an inline heading's icon like the
/// flex headings do.
pub const TITLE_ICON_MARGIN_END_PX: f64 = 9.0;
/// Header action minimum size: the phone touch target, 48px
/// when unset, with 8px padding inside it.
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
pub const HEADER_ACTION_PADDING_PX: f64 = 8.0;
/// UI density inside the panel, reset whatever the page uses.
pub const PANEL_UI_DENSITY: f64 = 1.0;

/// The host display: `contents` normally so children lay out in
/// the page, `none` while the panel is hidden.
pub fn host_display(hidden: bool) -> &'static str {
    if hidden {
        "none"
    } else {
        "contents"
    }
}

/// A fill card's background block size, as a percentage of the
/// card: at least the full card, or the field height kept from
/// before the keyboard shortened the sheet.
pub fn fill_background_block_percent(panel_field_height_percent: Option<f64>) -> f64 {
    100.0_f64.max(panel_field_height_percent.unwrap_or(100.0))
}

/// Header title font size at a root font size: `1.1rem`.
pub fn title_font_px(rem_px: f64) -> f64 {
    TITLE_FONT_REM * rem_px
}

/// A header action's minimum size: the touch target token when
/// the caller sets it, else 48px.
pub fn header_action_min_px(touch_target_px: Option<f64>) -> f64 {
    touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX)
}

/// A header action's inline size: border-box, so the larger of
/// the touch target and its content plus both paddings.
pub fn header_action_inline_px(content_inline_px: f64, touch_target_px: Option<f64>) -> f64 {
    header_action_min_px(touch_target_px).max(content_inline_px + 2.0 * HEADER_ACTION_PADDING_PX)
}

/// The header row wrap: the transcript header moves actions into
/// a More menu instead of wrapping, the others wrap.
pub fn header_flex_wrap(is_transcript: bool) -> &'static str {
    if is_transcript {
        "nowrap"
    } else {
        "wrap"
    }
}

/// The header action gap: transcript actions sit flush, the
/// other headers use the 8px column gap.
pub fn header_action_gap_px(is_transcript: bool) -> f64 {
    if is_transcript {
        0.0
    } else {
        HEADER_COLUMN_GAP_PX
    }
}

/// A panel card's inline size and margin: full width, no margin,
/// whatever the card brings of its own.
pub fn panel_card_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px
}

/// Whether a nested panel header shows inside the panel: the
/// chapters header is hidden because the panel header replaces
/// it.
pub fn nested_header_visible(is_chapters_header: bool) -> bool {
    !is_chapters_header
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_is_contents_until_hidden() {
        assert_eq!(host_display(false), "contents");
        assert_eq!(host_display(true), "none");
        assert!(!nested_header_visible(true));
        assert!(nested_header_visible(false));
    }

    #[test]
    fn fill_background_keeps_the_pre_keyboard_height() {
        assert_eq!(fill_background_block_percent(None), 100.0);
        assert_eq!(fill_background_block_percent(Some(80.0)), 100.0);
        assert_eq!(fill_background_block_percent(Some(140.0)), 140.0);
    }

    #[test]
    fn header_title_and_actions_size_from_tokens() {
        assert_eq!(title_font_px(16.0), 17.6);
        assert_eq!(header_action_min_px(None), 48.0);
        assert_eq!(header_action_min_px(Some(56.0)), 56.0);
        assert_eq!(header_action_inline_px(24.0, None), 48.0);
        assert_eq!(header_action_inline_px(40.0, None), 56.0);
        assert_eq!(panel_card_inline_px(360.0), 360.0);
    }

    #[test]
    fn transcript_header_does_not_wrap() {
        assert_eq!(header_flex_wrap(true), "nowrap");
        assert_eq!(header_flex_wrap(false), "wrap");
        assert_eq!(header_action_gap_px(true), 0.0);
        assert_eq!(header_action_gap_px(false), 8.0);
    }
}
