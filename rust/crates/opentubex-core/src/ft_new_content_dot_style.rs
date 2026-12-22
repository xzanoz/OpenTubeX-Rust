//! Geometry of `FtNewContentDot.css`
//! (`src/renderer/components/FtNewContentDot/FtNewContentDot.css`),
//! the dot marking new content next to a label.
//!
//! Caller boundary: placing the dot, deciding when content is new,
//! and the theme value behind `--primary-color` stay with the
//! caller. Preserved quirk: the size and spacing rules sit inside
//! `:where(.newContentDot)`, so they carry no specificity and any
//! layout that places the dot overrides them, even a copy of these
//! styles loaded later from a lazy chunk. Only the background and
//! the round shape use the plain class. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules.

/// Dot block and inline size, in em: `0.4em` square.
pub const SIZE_EM: f64 = 0.4;
/// Space after the dot, in em: `margin-inline-end: 0.35em`.
pub const MARGIN_INLINE_END_EM: f64 = 0.35;
/// Baseline shift, in em: `vertical-align: 0.12em`.
pub const VERTICAL_ALIGN_EM: f64 = 0.12;
/// Corner radius as a share of the dot size: `border-radius: 50%`.
pub const BORDER_RADIUS_FRACTION: f64 = 0.5;
/// The dot's background custom property.
pub const BACKGROUND_VARIABLE: &str = "--primary-color";
/// Specificity of the size and spacing rules: `:where(...)` adds
/// none, so placing layouts always win.
pub const SIZE_RULE_SPECIFICITY: (u32, u32, u32) = (0, 0, 0);

/// Dot size in px at a given font size.
pub fn size_px(font_size_px: f64) -> f64 {
    SIZE_EM * font_size_px
}

/// Space after the dot in px at a given font size.
pub fn margin_inline_end_px(font_size_px: f64) -> f64 {
    MARGIN_INLINE_END_EM * font_size_px
}

/// Baseline shift in px at a given font size.
pub fn vertical_align_px(font_size_px: f64) -> f64 {
    VERTICAL_ALIGN_EM * font_size_px
}

/// Corner radius in px: half the dot, so it renders as a circle.
pub fn border_radius_px(font_size_px: f64) -> f64 {
    BORDER_RADIUS_FRACTION * size_px(font_size_px)
}

/// Inline space the dot and its trailing margin take together.
pub fn inline_advance_px(font_size_px: f64) -> f64 {
    size_px(font_size_px) + margin_inline_end_px(font_size_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_is_square_and_round() {
        assert_eq!(size_px(10.0), 4.0);
        assert_eq!(border_radius_px(10.0), 2.0);
        assert_eq!(BORDER_RADIUS_FRACTION, 0.5);
    }

    #[test]
    fn spacing_scales_with_font_size() {
        assert_eq!(margin_inline_end_px(20.0), 7.0);
        assert!((vertical_align_px(25.0) - 3.0).abs() < 1e-9);
        assert_eq!(inline_advance_px(20.0), 15.0);
    }

    #[test]
    fn size_rules_carry_no_specificity() {
        assert_eq!(SIZE_RULE_SPECIFICITY, (0, 0, 0));
        assert_eq!(BACKGROUND_VARIABLE, "--primary-color");
    }

    #[test]
    fn zero_font_size_collapses_the_dot() {
        assert_eq!(size_px(0.0), 0.0);
        assert_eq!(inline_advance_px(0.0), 0.0);
    }
}
