//! The stylesheet geometry of `FtNotificationCenterDropdown.css`
//! (`src/renderer/components/FtNotificationCenter/FtNotificationCenterDropdown.css`):
//! the notification center's icon dropdown and its scrolling
//! content area.
//!
//! Caller boundary: Vue rendering, the notification list, the
//! dropdown's open/close behavior, and the theme custom property
//! (`--card-bg-image`) stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: the dropdown opts back into
//! `user-select: text` (icon dropdowns otherwise suppress
//! selection), and its background image does not repeat.

/// Widest the dropdown gets: the `380px` arm of
/// `inline-size: min(380px, calc(100vi - 16px))`.
pub const DROPDOWN_MAX_INLINE_PX: f64 = 380.0;
/// Inline space the dropdown leaves around itself in the viewport:
/// the `16px` subtracted from `100vi`.
pub const DROPDOWN_VIEWPORT_INLINE_GUTTER_PX: f64 = 16.0;
/// Tallest the content area gets: the `480px` arm of
/// `max-block-size: min(480px, calc(100dvb - 120px))`.
pub const CONTENT_MAX_BLOCK_PX: f64 = 480.0;
/// Block space the content area leaves in the viewport: the `120px`
/// subtracted from `100dvb`, room for the top bar and dropdown
/// chrome above and below it.
pub const CONTENT_VIEWPORT_BLOCK_RESERVE_PX: f64 = 120.0;
/// The theme token the dropdown's background image comes from.
pub const DROPDOWN_BACKGROUND_IMAGE_VAR: &str = "--card-bg-image";
/// `background-repeat` of the dropdown.
pub const DROPDOWN_BACKGROUND_REPEAT: &str = "no-repeat";
/// `user-select` of the dropdown.
pub const DROPDOWN_USER_SELECT: &str = "text";

/// The dropdown's inline size for a viewport inline size (`100vi`):
/// `min(380px, calc(100vi - 16px))`. A viewport narrower than the
/// gutter would make the calc negative; a used inline size clamps
/// at zero.
pub fn dropdown_inline_px(viewport_inline_px: f64) -> f64 {
    DROPDOWN_MAX_INLINE_PX
        .min(viewport_inline_px - DROPDOWN_VIEWPORT_INLINE_GUTTER_PX)
        .max(0.0)
}

/// Whether the dropdown reaches its full 380px inline size in this
/// viewport, i.e. the cap rather than the gutter decides.
pub fn dropdown_at_max_inline(viewport_inline_px: f64) -> bool {
    viewport_inline_px - DROPDOWN_VIEWPORT_INLINE_GUTTER_PX >= DROPDOWN_MAX_INLINE_PX
}

/// The content area's maximum block size for a viewport block size
/// (`100dvb`): `min(480px, calc(100dvb - 120px))`, clamped at zero
/// for viewports shorter than the reserve.
pub fn content_max_block_px(viewport_block_px: f64) -> f64 {
    CONTENT_MAX_BLOCK_PX
        .min(viewport_block_px - CONTENT_VIEWPORT_BLOCK_RESERVE_PX)
        .max(0.0)
}

/// The content area's used block size: its content height up to
/// the maximum, past which it scrolls.
pub fn content_block_px(content_height_px: f64, viewport_block_px: f64) -> f64 {
    content_height_px
        .max(0.0)
        .min(content_max_block_px(viewport_block_px))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropdown_caps_at_380px_with_a_16px_gutter() {
        assert_eq!(dropdown_inline_px(1280.0), 380.0);
        assert_eq!(dropdown_inline_px(396.0), 380.0);
        assert_eq!(dropdown_inline_px(360.0), 344.0);
        assert!(dropdown_at_max_inline(396.0));
        assert!(!dropdown_at_max_inline(395.0));
    }

    #[test]
    fn dropdown_clamps_to_zero_in_a_tiny_viewport() {
        assert_eq!(dropdown_inline_px(16.0), 0.0);
        assert_eq!(dropdown_inline_px(10.0), 0.0);
        assert_eq!(dropdown_inline_px(0.0), 0.0);
    }

    #[test]
    fn content_caps_at_480px_with_a_120px_reserve() {
        assert_eq!(content_max_block_px(900.0), 480.0);
        assert_eq!(content_max_block_px(600.0), 480.0);
        assert_eq!(content_max_block_px(500.0), 380.0);
        assert_eq!(content_max_block_px(120.0), 0.0);
        assert_eq!(content_max_block_px(80.0), 0.0);
    }

    #[test]
    fn content_scrolls_past_its_maximum() {
        assert_eq!(content_block_px(300.0, 900.0), 300.0);
        assert_eq!(content_block_px(900.0, 900.0), 480.0);
        assert_eq!(content_block_px(900.0, 500.0), 380.0);
        assert_eq!(content_block_px(-5.0, 900.0), 0.0);
    }

    #[test]
    fn dropdown_surface_tokens_match_the_stylesheet() {
        assert_eq!(DROPDOWN_BACKGROUND_IMAGE_VAR, "--card-bg-image");
        assert_eq!(DROPDOWN_BACKGROUND_REPEAT, "no-repeat");
        assert_eq!(DROPDOWN_USER_SELECT, "text");
    }
}
