//! The stylesheet geometry of `FtGroupEditor.css`
//! (`src/renderer/components/FtGroupEditor/FtGroupEditor.css`),
//! the group editor: name field, selection row, and the icon
//! picker disclosure with its custom emoji field.
//!
//! Caller boundary: Vue rendering, group and selection state,
//! and the theme custom properties (`--divider-color`,
//! `--secondary-text-color`, `--primary-text-color`,
//! `--primary-color`, `--side-nav-hover-color`,
//! `--selected-container-color`, `--on-selected-container-color`,
//! `--ui-roundness`, `--phone-touch-target`,
//! `--input-bottom-spacing`, `--button-padding-inline`, and the
//! motion token) stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: hover styling only applies where
//! hover exists so touch screens do not keep it on the last
//! tapped icon, and short landscape windows fold the controls
//! into one row to leave the list most of the height.

/// Selection row gaps (block, inline) and block-end margin.
pub const SELECTION_GAP_BLOCK_PX: f64 = 4.0;
pub const SELECTION_GAP_INLINE_PX: f64 = 12.0;
pub const SELECTION_MARGIN_BLOCK_END_PX: f64 = 8.0;
/// Phone options row block-end margin.
pub const PHONE_OPTIONS_MARGIN_BLOCK_END_PX: f64 = 4.0;
/// Icon picker disclosure margins: pulled into the scroller's
/// top padding, divider below.
pub const DISCLOSURE_MARGIN_BLOCK_START_PX: f64 = -12.0;
pub const DISCLOSURE_MARGIN_BLOCK_END_PX: f64 = 12.0;
pub const DISCLOSURE_DIVIDER_PX: f64 = 1.0;
/// Summary row gap, minimum block size, text size in rem, and
/// weight; closed summaries pad toward the divider.
pub const SUMMARY_GAP_PX: f64 = 8.0;
pub const SUMMARY_MIN_BLOCK_PX: f64 = 40.0;
pub const SUMMARY_FONT_REM: f64 = 0.9;
pub const SUMMARY_WEIGHT: u32 = 500;
pub const SUMMARY_CLOSED_PADDING_END_PX: f64 = 11.0;
/// Icon picker gap and block-end padding.
pub const PICKER_GAP_PX: f64 = 4.0;
pub const PICKER_PADDING_BLOCK_END_PX: f64 = 12.0;
/// Icon option square size, border width, glyph size, and the
/// corner radius base scaled by UI roundness.
pub const ICON_OPTION_PX: f64 = 36.0;
pub const ICON_OPTION_BORDER_PX: f64 = 2.0;
pub const ICON_OPTION_FONT_PX: f64 = 20.0;
pub const ICON_OPTION_RADIUS_BASE_PX: f64 = 8.0;
/// Coarse-pointer icon option size fallback (touch target).
pub const COARSE_ICON_OPTION_PX: f64 = 48.0;
/// Custom emoji label gap, block-end padding, text size; the
/// input inline size, its inner padding and glyph size.
pub const EMOJI_LABEL_GAP_PX: f64 = 8.0;
pub const EMOJI_LABEL_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const EMOJI_LABEL_FONT_PX: f64 = 14.0;
pub const EMOJI_INPUT_INLINE_PX: f64 = 64.0;
pub const EMOJI_INPUT_PADDING_INLINE_PX: f64 = 6.0;
pub const EMOJI_FONT_PX: f64 = 24.0;
/// Gray emoji placeholder opacity.
pub const EMOJI_PLACEHOLDER_OPACITY: f64 = 0.4;
/// Phone layout: viewport width cap, and the short-landscape
/// height cap that also triggers it.
pub const PHONE_MAX_WIDTH_PX: f64 = 680.0;
pub const SHORT_LANDSCAPE_MAX_HEIGHT_PX: f64 = 600.0;
/// Phone heading size in rem and block-end margin.
pub const PHONE_HEADING_FONT_REM: f64 = 1.25;
pub const PHONE_HEADING_MARGIN_BLOCK_END_PX: f64 = 8.0;
/// Short-landscape controls row gaps and the fields' flex basis.
pub const CONTROLS_GAP_BLOCK_PX: f64 = 8.0;
pub const CONTROLS_GAP_INLINE_PX: f64 = 12.0;
pub const FIELD_FLEX_BASIS_PX: f64 = 160.0;

/// Whether the phone layout applies: narrow width, or landscape
/// with a short height (phones turned sideways).
pub fn is_phone(width_px: f64, height_px: f64, landscape: bool) -> bool {
    width_px <= PHONE_MAX_WIDTH_PX || (landscape && height_px <= SHORT_LANDSCAPE_MAX_HEIGHT_PX)
}

/// Whether the short-landscape one-row controls layout applies.
pub fn is_short_landscape(height_px: f64, landscape: bool) -> bool {
    landscape && height_px <= SHORT_LANDSCAPE_MAX_HEIGHT_PX
}

/// Selection row inline gap and block-end margin: tighter on
/// phones.
pub fn selection_gap_inline_px(phone: bool) -> f64 {
    if phone {
        8.0
    } else {
        SELECTION_GAP_INLINE_PX
    }
}

pub fn selection_margin_block_end_px(phone: bool) -> f64 {
    if phone {
        4.0
    } else {
        SELECTION_MARGIN_BLOCK_END_PX
    }
}

/// Disclosure block margins (start, end): on phones the toggle
/// above already sits in the scroller, so no negative pull.
pub fn disclosure_margins_px(phone: bool) -> (f64, f64) {
    if phone {
        (0.0, 8.0)
    } else {
        (
            DISCLOSURE_MARGIN_BLOCK_START_PX,
            DISCLOSURE_MARGIN_BLOCK_END_PX,
        )
    }
}

/// Closed summary block-end padding, spacing it from the
/// divider like the controls above the fields.
pub fn summary_closed_padding_end_px(phone: bool) -> f64 {
    if phone {
        2.0
    } else {
        SUMMARY_CLOSED_PADDING_END_PX
    }
}

/// Chevron rotation in degrees: flipped while the disclosure is
/// open.
pub fn chevron_deg(open: bool) -> f64 {
    if open {
        180.0
    } else {
        0.0
    }
}

/// Icon option square size: the touch target on coarse pointers.
pub fn icon_option_px(coarse_pointer: bool, touch_target_px: f64) -> f64 {
    if coarse_pointer {
        touch_target_px
    } else {
        ICON_OPTION_PX
    }
}

/// Icon option corner radius, scaled by UI roundness.
pub fn icon_option_radius_px(ui_roundness: f64) -> f64 {
    ICON_OPTION_RADIUS_BASE_PX * ui_roundness
}

/// Icon option background token: pressed wins, then focus, then
/// hover where hover exists (touch keeps no stale hover).
pub fn icon_option_background(
    pressed: bool,
    focus_visible: bool,
    hover: bool,
    hover_capable: bool,
) -> Option<&'static str> {
    if pressed {
        Some("--selected-container-color")
    } else if focus_visible || (hover && hover_capable) {
        Some("--side-nav-hover-color")
    } else {
        None
    }
}

/// Whether the icon option border shows: pressed, or
/// focus-visible so an indicator remains when outlines hide.
pub fn icon_option_border_visible(pressed: bool, focus_visible: bool) -> bool {
    pressed || focus_visible
}

/// Input bottom spacing tokens by field and layout, in pixels:
/// the custom emoji input never adds any.
pub fn group_name_bottom_spacing_px(phone: bool, short_landscape: bool) -> f64 {
    if short_landscape {
        0.0
    } else if phone {
        12.0
    } else {
        // Unset outside the phone layout; the input's own default
        // applies, reported here as no override.
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_layout_covers_narrow_and_short_landscape() {
        assert!(is_phone(680.0, 900.0, false));
        assert!(!is_phone(681.0, 900.0, false));
        assert!(is_phone(900.0, 600.0, true));
        assert!(!is_phone(900.0, 601.0, true));
        assert!(!is_phone(900.0, 600.0, false));
        assert!(is_short_landscape(600.0, true));
        assert!(!is_short_landscape(600.0, false));
    }

    #[test]
    fn phone_spacing_tightens() {
        assert_eq!(selection_gap_inline_px(false), 12.0);
        assert_eq!(selection_gap_inline_px(true), 8.0);
        assert_eq!(selection_margin_block_end_px(false), 8.0);
        assert_eq!(selection_margin_block_end_px(true), 4.0);
        assert_eq!(disclosure_margins_px(false), (-12.0, 12.0));
        assert_eq!(disclosure_margins_px(true), (0.0, 8.0));
        assert_eq!(summary_closed_padding_end_px(false), 11.0);
        assert_eq!(summary_closed_padding_end_px(true), 2.0);
    }

    #[test]
    fn chevron_flips_when_open() {
        assert_eq!(chevron_deg(false), 0.0);
        assert_eq!(chevron_deg(true), 180.0);
    }

    #[test]
    fn icon_options_grow_for_coarse_pointers() {
        assert_eq!(icon_option_px(false, 48.0), 36.0);
        assert_eq!(icon_option_px(true, 48.0), 48.0);
        assert_eq!(icon_option_radius_px(1.0), 8.0);
        assert_eq!(icon_option_radius_px(0.5), 4.0);
    }

    #[test]
    fn hover_never_sticks_on_touch() {
        assert_eq!(
            icon_option_background(false, false, true, true),
            Some("--side-nav-hover-color")
        );
        assert_eq!(icon_option_background(false, false, true, false), None);
        assert_eq!(
            icon_option_background(false, true, false, false),
            Some("--side-nav-hover-color")
        );
        assert_eq!(
            icon_option_background(true, true, true, true),
            Some("--selected-container-color")
        );
        assert!(icon_option_border_visible(true, false));
        assert!(icon_option_border_visible(false, true));
        assert!(!icon_option_border_visible(false, false));
    }

    #[test]
    fn group_name_spacing_by_layout() {
        assert_eq!(group_name_bottom_spacing_px(true, false), 12.0);
        assert_eq!(group_name_bottom_spacing_px(true, true), 0.0);
        assert_eq!(group_name_bottom_spacing_px(false, false), 0.0);
    }
}
