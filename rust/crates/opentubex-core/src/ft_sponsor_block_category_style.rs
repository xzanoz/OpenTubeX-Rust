//! Stylesheet rules of
//! `src/renderer/components/FtSponsorBlockCategory/FtSponsorBlockCategory.css`,
//! the SponsorBlock category row with its color swatches.
//!
//! Caller boundary: Vue rendering, category and color state, the
//! custom color picker, and theme custom properties stay with
//! the caller. No JavaScript unit test covers this stylesheet,
//! so the tests follow its rules. Preserved quirks: the radio
//! input stays in the swatch, invisible, for clicks and the
//! keyboard; the focus color is resolved on the swatch container
//! before each swatch's `main` class replaces the primary color;
//! and long skip options wrap instead of losing their ending.

/// Primary text share in the inset ring around a swatch face.
pub const RING_TEXT_MIX: f64 = 0.20;
/// Inset ring width at rest and under a hover-capable pointer.
pub const RING_PX: f64 = 1.0;
pub const HOVER_RING_PX: f64 = 2.0;
/// Primary text share in the hover ring.
pub const HOVER_RING_TEXT_MIX: f64 = 0.60;
/// Gap between the swatches and the reset control, and the
/// row's block-start margin.
pub const ROW_GAP_PX: f64 = 8.0;
pub const ROW_MARGIN_BLOCK_START_PX: f64 = 10.0;
/// Gap between swatches.
pub const SWATCH_GAP_PX: f64 = 6.0;
/// Swatch size, square; the custom color trigger matches it.
pub const SWATCH_PX: f64 = 28.0;
/// Radio input opacity: present but invisible.
pub const INPUT_OPACITY: f64 = 0.0;
/// Check glyph font size on a preset face and the custom swatch.
pub const FACE_FONT_PX: f64 = 16.0;
pub const CUSTOM_FONT_PX: f64 = 14.0;
/// Custom swatch dashed border width.
pub const CUSTOM_BORDER_PX: f64 = 1.0;
/// Outline width and offset for a checked, selected, or focused
/// swatch.
pub const OUTLINE_PX: f64 = 2.0;
pub const OUTLINE_OFFSET_PX: f64 = 2.0;

/// Swatch face radius: a circle at rest, settling into the small
/// corner token when checked or selected.
pub fn face_radius_token(checked_or_selected: bool) -> Option<&'static str> {
    checked_or_selected.then_some("--shape-corner-small")
}

/// Face radius in pixels at rest: half the swatch, a circle.
pub fn face_radius_rest_px() -> f64 {
    SWATCH_PX / 2.0
}

/// Whether the check glyph shows: only on the checked face.
pub fn check_visible(checked: bool) -> bool {
    checked
}

/// Outline color token for a swatch. The focus-visible rule
/// follows the checked rule, so focus wins when both apply; the
/// focus color is the container-resolved `--swatch-focus-color`.
pub fn outline_color_token(checked_or_selected: bool, focus_visible: bool) -> Option<&'static str> {
    if focus_visible {
        Some("--swatch-focus-color")
    } else if checked_or_selected {
        Some("--primary-text-color")
    } else {
        None
    }
}

/// Custom swatch border style and color: dashed secondary at
/// rest, solid transparent once selected, so the outline alone
/// marks it.
pub fn custom_border_style(selected: bool) -> &'static str {
    if selected {
        "solid"
    } else {
        "dashed"
    }
}

pub fn custom_border_color_token(selected: bool) -> &'static str {
    if selected {
        "transparent"
    } else {
        "--secondary-text-color"
    }
}

/// Inset ring width and text share: stronger under hover, but
/// only where the pointer can hover.
pub fn ring_px(hover_capable: bool, hover: bool) -> f64 {
    if hover_capable && hover {
        HOVER_RING_PX
    } else {
        RING_PX
    }
}

pub fn ring_text_mix(hover_capable: bool, hover: bool) -> f64 {
    if hover_capable && hover {
        HOVER_RING_TEXT_MIX
    } else {
        RING_TEXT_MIX
    }
}

/// How many swatches fit a row before wrapping: as many 28px
/// swatches plus 6px gaps as fit, at least one.
pub fn swatches_per_row(container_inline_px: f64) -> u32 {
    let fit = ((container_inline_px + SWATCH_GAP_PX) / (SWATCH_PX + SWATCH_GAP_PX)).floor();
    (fit as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_face_settles_into_a_rounded_square() {
        assert_eq!(face_radius_token(true), Some("--shape-corner-small"));
        assert_eq!(face_radius_token(false), None);
        assert_eq!(face_radius_rest_px(), 14.0);
        assert!(check_visible(true));
        assert!(!check_visible(false));
    }

    #[test]
    fn focus_outline_wins_over_the_checked_outline() {
        assert_eq!(
            outline_color_token(true, true),
            Some("--swatch-focus-color")
        );
        assert_eq!(
            outline_color_token(false, true),
            Some("--swatch-focus-color")
        );
        assert_eq!(
            outline_color_token(true, false),
            Some("--primary-text-color")
        );
        assert_eq!(outline_color_token(false, false), None);
    }

    #[test]
    fn selected_custom_swatch_drops_its_dashed_border() {
        assert_eq!(custom_border_style(false), "dashed");
        assert_eq!(custom_border_color_token(false), "--secondary-text-color");
        assert_eq!(custom_border_style(true), "solid");
        assert_eq!(custom_border_color_token(true), "transparent");
    }

    #[test]
    fn hover_ring_needs_a_hover_capable_pointer() {
        assert_eq!(ring_px(true, true), 2.0);
        assert_eq!(ring_text_mix(true, true), 0.60);
        assert_eq!(ring_px(false, true), 1.0);
        assert_eq!(ring_text_mix(false, true), 0.20);
        assert_eq!(ring_px(true, false), 1.0);
    }

    #[test]
    fn swatches_wrap_by_size_plus_gap() {
        assert_eq!(swatches_per_row(28.0), 1);
        assert_eq!(swatches_per_row(61.0), 1);
        assert_eq!(swatches_per_row(62.0), 2);
        assert_eq!(swatches_per_row(164.0), 5);
        assert_eq!(swatches_per_row(0.0), 1);
    }
}
