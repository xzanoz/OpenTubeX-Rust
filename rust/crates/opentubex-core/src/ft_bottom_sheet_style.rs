//! The stylesheet geometry of `FtBottomSheet.css`
//! (`src/renderer/components/FtBottomSheet/FtBottomSheet.css`), the
//! phone bottom sheet: its full-viewport layer, dimmed backdrop,
//! sheet, and drag handle.
//!
//! Caller boundary: Vue rendering, drag gestures, the visual
//! viewport and safe-area values, the theme custom properties
//! (`--primary-text-color`, `--card-bg-color`, `--accent-color`,
//! `--secondary-text-color`, `--shape-corner-extra-large`,
//! `--shape-corner-full`, `--modal-backdrop-blur`), and the
//! overlayscrollbars viewport stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the backdrop is a sibling
//! behind the sheet (`z-index: -1`), not its parent, so its blur
//! pass does not redraw the sheet while dragging; the handle's
//! focus ring surrounds the visible bar, not the full-width strip;
//! and the sheet keeps `will-change: transform` only under
//! Capacitor tabs.

/// Stacking order of the fixed layer.
pub const LAYER_Z_INDEX: i32 = 1200;
/// Backdrop dim: `rgb(0 0 0 / 48%)`, behind the sheet.
pub const BACKDROP_ALPHA: f64 = 0.48;
pub const BACKDROP_Z_INDEX: i32 = -1;
/// Clearance kept above the sheet: viewport height minus the top
/// safe area minus this gap caps the sheet height.
pub const TOP_CLEARANCE_PX: f64 = 24.0;
/// Minimum bottom padding; a larger bottom safe area wins.
pub const MIN_PADDING_BLOCK_END_PX: f64 = 16.0;
/// Sheet shadow: `0 -4px 20px rgb(0 0 0 / 18%)`.
pub const SHADOW_OFFSET_Y_PX: f64 = -4.0;
pub const SHADOW_BLUR_PX: f64 = 20.0;
pub const SHADOW_ALPHA: f64 = 0.18;
/// Drag handle strip height (`flex: 0 0 40px`) and its bar size.
pub const HANDLE_BLOCK_PX: f64 = 40.0;
pub const HANDLE_BAR_INLINE_PX: f64 = 32.0;
pub const HANDLE_BAR_BLOCK_PX: f64 = 4.0;
/// Focus ring around the handle bar.
pub const HANDLE_OUTLINE_PX: f64 = 2.0;
pub const HANDLE_OUTLINE_OFFSET_PX: f64 = 6.0;

/// Layer height: the phone viewport height when set, else `100dvb`,
/// so the sheet stays above the software keyboard.
pub fn layer_block_px(phone_viewport_height_px: Option<f64>, dvb_px: f64) -> f64 {
    phone_viewport_height_px.unwrap_or(dvb_px)
}

/// Sheet maximum height: `min(100%, viewport - safe-area-top - 24px)`.
pub fn sheet_max_block_px(
    container_block_px: f64,
    viewport_block_px: f64,
    safe_area_top_px: f64,
) -> f64 {
    container_block_px.min(viewport_block_px - safe_area_top_px - TOP_CLEARANCE_PX)
}

/// Bottom padding: `max(16px, safe-area-bottom)`.
pub fn padding_block_end_px(safe_area_bottom_px: f64) -> f64 {
    MIN_PADDING_BLOCK_END_PX.max(safe_area_bottom_px)
}

/// The sheet stays on its own layer only under Capacitor tabs, so
/// the backdrop layer does not re-raster and flicker on Android.
pub fn sheet_will_change_transform(capacitor_tabs: bool) -> bool {
    capacitor_tabs
}

/// Scroll viewport touch action: the caller's override, else
/// `pan-down`.
pub fn scroll_touch_action(override_action: Option<&str>) -> &str {
    override_action.unwrap_or("pan-down")
}

/// Whether the handle bar shows its focus ring: focus-visible and
/// outlines not hidden. The strip itself never shows an outline.
pub fn handle_bar_outline_visible(focus_visible: bool, hide_outlines: bool) -> bool {
    focus_visible && !hide_outlines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_fills_phone_viewport_or_dvb() {
        assert_eq!(layer_block_px(Some(700.0), 800.0), 700.0);
        assert_eq!(layer_block_px(None, 800.0), 800.0);
    }

    #[test]
    fn sheet_height_capped_by_container_and_top_clearance() {
        assert_eq!(sheet_max_block_px(800.0, 800.0, 0.0), 776.0);
        assert_eq!(sheet_max_block_px(800.0, 800.0, 47.0), 729.0);
        assert_eq!(sheet_max_block_px(500.0, 800.0, 0.0), 500.0);
    }

    #[test]
    fn bottom_padding_is_at_least_sixteen() {
        assert_eq!(padding_block_end_px(0.0), 16.0);
        assert_eq!(padding_block_end_px(34.0), 34.0);
    }

    #[test]
    fn backdrop_sits_behind_and_dims() {
        assert_eq!(LAYER_Z_INDEX, 1200);
        assert_eq!(BACKDROP_Z_INDEX, -1);
        assert_eq!(BACKDROP_ALPHA, 0.48);
        assert_eq!(SHADOW_ALPHA, 0.18);
    }

    #[test]
    fn will_change_only_under_capacitor_tabs() {
        assert!(sheet_will_change_transform(true));
        assert!(!sheet_will_change_transform(false));
    }

    #[test]
    fn scroll_action_defaults_to_pan_down() {
        assert_eq!(scroll_touch_action(None), "pan-down");
        assert_eq!(scroll_touch_action(Some("pan-y")), "pan-y");
    }

    #[test]
    fn handle_ring_needs_focus_and_visible_outlines() {
        assert!(handle_bar_outline_visible(true, false));
        assert!(!handle_bar_outline_visible(true, true));
        assert!(!handle_bar_outline_visible(false, false));
        assert_eq!(HANDLE_BAR_INLINE_PX, 32.0);
        assert_eq!(HANDLE_OUTLINE_OFFSET_PX, 6.0);
    }
}
