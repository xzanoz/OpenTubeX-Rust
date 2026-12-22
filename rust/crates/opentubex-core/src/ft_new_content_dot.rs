//! Port of `src/renderer/components/FtNewContentDot/FtNewContentDot.vue`
//! (pure logic), with the sizing from its scoped
//! `FtNewContentDot.css`.
//!
//! Caller boundary: rendering the `span`, translating the label, and
//! the CSS itself stay with the caller. The component declares no
//! props, emits, or slots; what can be decided without a DOM is the
//! dot's identity, its accessible name source, and its size relative
//! to the surrounding text. There is no JavaScript unit test for this
//! component; the tests below follow the source branches.

/// Class on the root element.
pub const ROOT_CLASS: &str = "newContentDot";
/// ARIA role on the root element: the dot is an image to assistive
/// technology, not decoration.
pub const ROOT_ROLE: &str = "img";
/// Translation key for both the `aria-label` and the `title`; the two
/// always carry the same text.
pub const LABEL_KEY: &str = "Subscriptions.New Since Last Refresh";

/// Dot diameter in `em`, for both `block-size` and `inline-size`. The
/// sizing rules sit under `:where(...)` with no specificity, so the
/// layouts that place the dot always override them.
pub const SIZE_EM: f64 = 0.4;
/// Inline-end margin in `em`, separating the dot from what follows.
pub const MARGIN_INLINE_END_EM: f64 = 0.35;
/// `vertical-align` offset in `em`.
pub const VERTICAL_ALIGN_EM: f64 = 0.12;
/// `border-radius` that makes the dot round.
pub const BORDER_RADIUS: &str = "50%";
/// `background-color` custom property the dot fills with.
pub const BACKGROUND_COLOR_VAR: &str = "--primary-color";

/// The dot's diameter in CSS pixels at a given font size: `0.4em`.
/// A non-positive or NaN font size scales through unchanged, as the
/// CSS length would.
pub fn size_px(font_size_px: f64) -> f64 {
    SIZE_EM * font_size_px
}

/// The dot's inline-end margin in CSS pixels: `0.35em`.
pub fn margin_inline_end_px(font_size_px: f64) -> f64 {
    MARGIN_INLINE_END_EM * font_size_px
}

/// The dot's vertical-align offset in CSS pixels: `0.12em`.
pub fn vertical_align_px(font_size_px: f64) -> f64 {
    VERTICAL_ALIGN_EM * font_size_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_identity_and_label() {
        assert_eq!(ROOT_CLASS, "newContentDot");
        assert_eq!(ROOT_ROLE, "img");
        assert_eq!(LABEL_KEY, "Subscriptions.New Since Last Refresh");
        assert_eq!(BORDER_RADIUS, "50%");
        assert_eq!(BACKGROUND_COLOR_VAR, "--primary-color");
    }

    #[test]
    fn sizes_scale_with_the_font_size() {
        assert_eq!(size_px(10.0), 4.0);
        assert_eq!(margin_inline_end_px(10.0), 3.5);
        assert_eq!(vertical_align_px(10.0), 1.2);
        assert_eq!(size_px(16.0), 6.4);
    }

    #[test]
    fn degenerate_font_sizes_scale_through() {
        assert_eq!(size_px(0.0), 0.0);
        assert!(size_px(f64::NAN).is_nan());
        assert_eq!(margin_inline_end_px(-10.0), -3.5);
    }
}
