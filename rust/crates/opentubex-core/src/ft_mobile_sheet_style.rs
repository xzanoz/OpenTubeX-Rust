//! The stylesheet geometry of `FtMobileSheet.css`
//! (`src/renderer/components/FtMobileSheet/FtMobileSheet.css`),
//! the mobile sheet dialog in its full-screen, compact, docked,
//! bottom-sheet-host, and handoff forms.
//!
//! Caller boundary: Vue rendering, `FtBottomSheet` drawing the
//! sheet, backdrop, and handle, drag and Back-gesture transforms,
//! and the theme custom properties (`--primary-text-color`,
//! `--card-bg-color`, `--divider-color`, `--side-nav-hover-color`,
//! `--secondary-text-color`, `--shape-corner-extra-large`,
//! `--shape-corner-medium`, `--shape-corner-full`,
//! `--modal-backdrop-blur`, `--phone-viewport-height`,
//! `--phone-viewport-top`, `--phone-touch-target`, the
//! `--safe-area-inset-*` set, and the `--motion-*` tokens) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: a sheet that is neither open nor enabled renders as
//! `display: contents` (its children stay in the page), while an
//! enabled closed sheet is `display: none`; the compact sheet
//! caps its width twice, once against 40px of viewport margin
//! and once against the safe areas plus 32px; and the handoff
//! sheet stays opaque while only its content fades out.

/// Compact sheet: `inline-size: min(calc(100% - 40px), 400px)`,
/// with a second cap of the viewport minus both inline safe
/// areas minus 32px, and a block cap of the viewport height
/// minus both block safe areas minus 32px.
pub const COMPACT_INLINE_MARGIN_PX: f64 = 40.0;
pub const COMPACT_MAX_INLINE_PX: f64 = 400.0;
pub const COMPACT_SAFE_CAP_MARGIN_PX: f64 = 32.0;
/// Compact sheet shadow: `0 12px 32px rgb(0 0 0 / 28%)`, and its
/// backdrop alpha, `rgb(0 0 0 / 55%)`.
pub const COMPACT_SHADOW_OFFSET_Y_PX: f64 = 12.0;
pub const COMPACT_SHADOW_BLUR_PX: f64 = 32.0;
pub const COMPACT_SHADOW_ALPHA: f64 = 0.28;
pub const COMPACT_BACKDROP_ALPHA: f64 = 0.55;
/// Header: 8px gap, at least 64px tall, 8px block padding,
/// 20px start and 12px end inline padding, a 1px divider under.
/// Compact and bottom-sheet headers drop the minimum height and
/// divider and pad differently (see the constants below).
pub const HEADER_GAP_PX: f64 = 8.0;
pub const HEADER_MIN_BLOCK_PX: f64 = 64.0;
pub const HEADER_PADDING_BLOCK_PX: f64 = 8.0;
pub const HEADER_PADDING_INLINE_START_PX: f64 = 20.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 12.0;
pub const HEADER_BORDER_PX: f64 = 1.0;
pub const COMPACT_HEADER_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const COMPACT_HEADER_PADDING_BLOCK_END_PX: f64 = 4.0;
pub const COMPACT_HEADER_PADDING_INLINE_START_PX: f64 = 24.0;
pub const COMPACT_HEADER_PADDING_INLINE_END_PX: f64 = 8.0;
pub const BOTTOM_HEADER_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const BOTTOM_HEADER_PADDING_INLINE_PX: f64 = 24.0;
/// Header title: 1.1rem/1.3 with a 9px gap, or 1.25rem semibold
/// at -0.01em in compact and bottom sheets.
pub const TITLE_FONT_REM: f64 = 1.1;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;
pub const TITLE_GAP_PX: f64 = 9.0;
pub const COMPACT_TITLE_FONT_REM: f64 = 1.25;
pub const COMPACT_TITLE_FONT_WEIGHT: u32 = 600;
pub const COMPACT_TITLE_LETTER_SPACING_EM: f64 = -0.01;
/// Header button touch target: `var(--phone-touch-target, 48px)`
/// square, round until pressed.
pub const HEADER_BUTTON_DEFAULT_PX: f64 = 48.0;
/// Docked and handoff sheets stack at z-index 8. The docked
/// shadow is `0 -4px 20px rgb(0 0 0 / 18%)`.
pub const DOCKED_Z_INDEX: i32 = 8;
pub const DOCKED_SHADOW_OFFSET_Y_PX: f64 = -4.0;
pub const DOCKED_SHADOW_BLUR_PX: f64 = 20.0;
pub const DOCKED_SHADOW_ALPHA: f64 = 0.18;
/// Docked header top padding, clearing the drag handle: a 32px
/// by 4px pill 5px from the top, centered, at 0.5 opacity.
pub const DOCKED_HEADER_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const HANDLE_INLINE_PX: f64 = 32.0;
pub const HANDLE_BLOCK_PX: f64 = 4.0;
pub const HANDLE_INSET_BLOCK_START_PX: f64 = 5.0;
pub const HANDLE_OPACITY: f64 = 0.5;
/// At viewport heights of 600px or less, a phone panel video
/// caps at 45dvb so the sheet keeps room.
pub const SHORT_VIEWPORT_MAX_HEIGHT_PX: f64 = 600.0;
pub const SHORT_VIDEO_MAX_BLOCK_DVB: f64 = 45.0;

/// How the sheet element itself displays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetDisplay {
    /// Neither open nor enabled: children render in the page.
    Contents,
    /// Enabled but closed.
    None,
    /// Open: a fixed flex column.
    Flex,
}

pub fn sheet_display(open: bool, enabled: bool) -> SheetDisplay {
    if open {
        SheetDisplay::Flex
    } else if enabled {
        SheetDisplay::None
    } else {
        SheetDisplay::Contents
    }
}

/// The compact sheet's inline size in a viewport: the smaller
/// of viewport minus 40px and 400px, further capped by the
/// viewport minus both inline safe areas minus 32px.
pub fn compact_inline_px(viewport_inline_px: f64, safe_start_px: f64, safe_end_px: f64) -> f64 {
    (viewport_inline_px - COMPACT_INLINE_MARGIN_PX)
        .min(COMPACT_MAX_INLINE_PX)
        .min(viewport_inline_px - safe_start_px - safe_end_px - COMPACT_SAFE_CAP_MARGIN_PX)
}

/// The compact sheet's maximum block size: the viewport height
/// minus both block safe areas minus 32px.
pub fn compact_max_block_px(viewport_block_px: f64, safe_top_px: f64, safe_bottom_px: f64) -> f64 {
    viewport_block_px - safe_top_px - safe_bottom_px - COMPACT_SAFE_CAP_MARGIN_PX
}

/// A full-screen sheet's content box: the viewport minus the
/// safe-area padding on every side.
pub fn fullscreen_content_px(viewport_px: f64, safe_start_px: f64, safe_end_px: f64) -> f64 {
    viewport_px - safe_start_px - safe_end_px
}

/// The header title's inline size: the header minus its padding,
/// the button, and the 8px gap, never below zero.
pub fn header_title_inline_px(
    header_inline_px: f64,
    padding_start_px: f64,
    padding_end_px: f64,
    button_px: f64,
) -> f64 {
    (header_inline_px - padding_start_px - padding_end_px - button_px - HEADER_GAP_PX).max(0.0)
}

/// The drag handle's inline start: centered, `calc(50% - 16px)`.
pub fn handle_inline_start_px(header_inline_px: f64) -> f64 {
    header_inline_px / 2.0 - HANDLE_INLINE_PX / 2.0
}

/// Whether the short-viewport video cap applies at a viewport
/// height, and the cap itself in px when it does.
pub fn short_video_max_block_px(viewport_block_px: f64) -> Option<f64> {
    (viewport_block_px <= SHORT_VIEWPORT_MAX_HEIGHT_PX)
        .then_some(viewport_block_px * SHORT_VIDEO_MAX_BLOCK_DVB / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_by_open_and_enabled() {
        assert_eq!(sheet_display(false, false), SheetDisplay::Contents);
        assert_eq!(sheet_display(false, true), SheetDisplay::None);
        assert_eq!(sheet_display(true, false), SheetDisplay::Flex);
        assert_eq!(sheet_display(true, true), SheetDisplay::Flex);
    }

    #[test]
    fn compact_width_takes_the_smallest_cap() {
        // Wide viewport: the 400px cap.
        assert_eq!(compact_inline_px(800.0, 0.0, 0.0), 400.0);
        // Phone: viewport minus 40px.
        assert_eq!(compact_inline_px(360.0, 0.0, 0.0), 320.0);
        // Large safe areas bite harder than the 40px margin.
        assert_eq!(compact_inline_px(360.0, 24.0, 24.0), 280.0);
    }

    #[test]
    fn compact_and_fullscreen_block_sizes() {
        assert_eq!(compact_max_block_px(800.0, 24.0, 16.0), 728.0);
        assert_eq!(fullscreen_content_px(800.0, 24.0, 16.0), 760.0);
    }

    #[test]
    fn header_title_and_handle() {
        // 360px header, 20+12 padding, 48px button, 8px gap.
        assert_eq!(header_title_inline_px(360.0, 20.0, 12.0, 48.0), 272.0);
        assert_eq!(header_title_inline_px(80.0, 20.0, 12.0, 48.0), 0.0);
        assert_eq!(handle_inline_start_px(360.0), 164.0);
    }

    #[test]
    fn short_viewport_video_cap() {
        assert_eq!(short_video_max_block_px(600.0), Some(270.0));
        assert_eq!(short_video_max_block_px(601.0), None);
    }
}
