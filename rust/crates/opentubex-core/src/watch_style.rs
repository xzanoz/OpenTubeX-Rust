//! Pure tokens from `src/renderer/views/Watch/Watch.scss`.
//! Caller owns CSS cascade, DOM layout and custom-property resolution.
pub const PHONE_MAX_WIDTH_PX: u32 = 600;
pub const NARROW_MAX_WIDTH_PX: u32 = 680;
pub const COMPACT_MAX_WIDTH_PX: u32 = 760;
pub const TINY_MAX_WIDTH_EXCLUSIVE_PX: u32 = 480;
pub const SHORT_MAX_HEIGHT_PX: u32 = 850;
pub const LANDSCAPE_SHORT_MAX_HEIGHT_PX: u32 = 600;
pub const VIDEO_ASPECT_W: u32 = 16;
pub const VIDEO_ASPECT_H: u32 = 9;
pub const THUMBNAIL_BRIGHTNESS: f64 = 0.55;
pub const PLACEHOLDER_OVERLAY_GAP_PX: u32 = 10;
pub const PLACEHOLDER_OVERLAY_PAD_BLOCK_PX: u32 = 10;
pub const PLACEHOLDER_OVERLAY_PAD_INLINE_PX: u32 = 20;
pub const PLACEHOLDER_OVERLAY_INSET_PX: u32 = 40;
pub const TOUCH_TARGET_PX: u32 = 48;
pub fn is_phone_width(w: u32) -> bool {
    w <= PHONE_MAX_WIDTH_PX
}
pub fn is_narrow_width(w: u32) -> bool {
    w <= NARROW_MAX_WIDTH_PX
}
pub fn is_compact_width(w: u32) -> bool {
    w <= COMPACT_MAX_WIDTH_PX
}
pub fn is_tiny_width(w: u32) -> bool {
    w < TINY_MAX_WIDTH_EXCLUSIVE_PX
}
pub fn is_short_height(h: u32) -> bool {
    h <= SHORT_MAX_HEIGHT_PX
}
pub fn is_landscape_short(w: u32, h: u32) -> bool {
    w > h && h <= LANDSCAPE_SHORT_MAX_HEIGHT_PX
}
/// `max-inline-size: calc(100% - 40px)` on the placeholder overlay.
pub fn placeholder_overlay_max_inline(container_px: f64) -> f64 {
    (container_px - PLACEHOLDER_OVERLAY_INSET_PX as f64).max(0.0)
}
/// Height for a 16/9 box at `width_px`.
pub fn video_height(width_px: f64) -> f64 {
    width_px * VIDEO_ASPECT_H as f64 / VIDEO_ASPECT_W as f64
}
/// Coarse pointers or narrow widths get the touch layout (media query in source).
pub fn uses_touch_layout(any_pointer_coarse: bool, w: u32) -> bool {
    any_pointer_coarse || is_narrow_width(w)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn breakpoints() {
        assert!(is_phone_width(600));
        assert!(!is_phone_width(601));
        assert!(is_tiny_width(479));
        assert!(!is_tiny_width(480));
        assert!(is_compact_width(760));
    }
    #[test]
    fn geometry() {
        assert_eq!(video_height(1600.0), 900.0);
        assert_eq!(placeholder_overlay_max_inline(200.0), 160.0);
        assert_eq!(placeholder_overlay_max_inline(10.0), 0.0);
    }
    #[test]
    fn touch() {
        assert!(uses_touch_layout(true, 1200));
        assert!(uses_touch_layout(false, 680));
        assert!(!uses_touch_layout(false, 681));
        assert!(is_landscape_short(900, 600));
        assert!(!is_landscape_short(500, 600));
    }
}
