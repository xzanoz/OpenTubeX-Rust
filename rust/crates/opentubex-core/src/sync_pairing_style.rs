//! The stylesheet geometry of `SyncPairing.css`
//! (`src/renderer/components/Settings/Sync/SyncPairing.css`), the
//! device sync pairing screen: a centered column with a QR code, a
//! large verification code, a camera scanner frame, and a details
//! list.
//!
//! Caller boundary: Vue rendering, the pairing flow and camera,
//! the QR image, and the theme custom properties stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the QR
//! code sits on plain white in every theme so scanners can read
//! it, and its size is capped by the viewport block size too, so
//! it never pushes the rest of the flow off a short screen.

/// Content column maximum inline size, in rem, centered with auto
/// inline margins and centered text.
pub const CONTENT_MAX_INLINE_REM: f64 = 38.0;
/// Content padding below the column, in rem.
pub const CONTENT_PADDING_BLOCK_END_REM: f64 = 1.0;
/// Input maximum inline size, in rem (`min(100%, 32rem)`), centered.
pub const INPUT_MAX_INLINE_REM: f64 = 32.0;
/// Waiting paragraph block margin, in rem.
pub const WAITING_MARGIN_BLOCK_REM: f64 = 0.5;
/// Mode action button block margin, in rem.
pub const MODE_BUTTON_MARGIN_BLOCK_REM: f64 = 0.25;
/// Footer top border width and padding above it, in rem.
pub const FOOTER_BORDER_PX: f64 = 1.0;
pub const FOOTER_PADDING_BLOCK_START_REM: f64 = 0.75;

/// QR code maximum inline size, in rem, also capped at this share
/// of the viewport block size (`min(100%, 18rem, 36vb)`).
pub const QR_MAX_INLINE_REM: f64 = 18.0;
pub const QR_MAX_VIEWPORT_BLOCK_SHARE: f64 = 0.36;
/// Warning text weight.
pub const WARNING_FONT_WEIGHT: u32 = 600;

/// Verification code font size clamp, in rem:
/// `clamp(2rem, 10vi, 3rem)`, monospace with tabular numbers.
pub const CODE_FONT_MIN_REM: f64 = 2.0;
pub const CODE_FONT_VIEWPORT_INLINE_SHARE: f64 = 0.10;
pub const CODE_FONT_MAX_REM: f64 = 3.0;
/// Verification code weight and letter spacing in em.
pub const CODE_FONT_WEIGHT: u32 = 700;
pub const CODE_LETTER_SPACING_EM: f64 = 0.15;

/// Error color fallback when `--error-color` is unset.
pub const ERROR_COLOR_FALLBACK: &str = "#c62828";
/// Poll status gap and top margin, in rem.
pub const POLL_GAP_REM: f64 = 0.75;
pub const POLL_MARGIN_BLOCK_START_REM: f64 = 0.5;

/// Scanner frame maximum inline size, in rem (`min(100%, 24rem)`);
/// it is square (`aspect-ratio: 1`) and clips its video.
pub const SCANNER_MAX_INLINE_REM: f64 = 24.0;
/// Scanner corner radius before the roundness factor:
/// `calc(28px * var(--ui-roundness))`.
pub const SCANNER_RADIUS_BASE_PX: f64 = 28.0;
/// Scanner background primary-text share over transparent.
pub const SCANNER_BG_PRIMARY_TEXT_SHARE: f64 = 0.08;
/// Scanner placeholder icon font size, in rem.
pub const SCANNER_ICON_FONT_REM: f64 = 3.0;

/// Details list maximum inline size and gaps, in rem; each entry
/// stacks term over value with the smaller gap.
pub const DETAILS_MAX_INLINE_REM: f64 = 32.0;
pub const DETAILS_GAP_REM: f64 = 0.75;
pub const DETAILS_ENTRY_GAP_REM: f64 = 0.2;
/// Details term font size, in rem, in the secondary text color;
/// values wrap anywhere with no margin.
pub const DETAILS_TERM_FONT_REM: f64 = 0.9;

/// A rem length in px at the given root font size.
pub fn rem_px(rem: f64, root_font_px: f64) -> f64 {
    rem * root_font_px
}

/// The content column's inline size: the container up to its cap.
pub fn content_inline_px(container_inline_px: f64, root_font_px: f64) -> f64 {
    container_inline_px.min(rem_px(CONTENT_MAX_INLINE_REM, root_font_px))
}

/// The QR code's inline size: the container, its rem cap, and the
/// viewport-block share, whichever is smallest. Its block size is
/// auto, following the image's own ratio.
pub fn qr_inline_px(container_inline_px: f64, root_font_px: f64, viewport_block_px: f64) -> f64 {
    container_inline_px
        .min(rem_px(QR_MAX_INLINE_REM, root_font_px))
        .min(QR_MAX_VIEWPORT_BLOCK_SHARE * viewport_block_px)
}

/// The verification code's font size: a tenth of the viewport
/// inline size, clamped between its rem bounds.
pub fn code_font_px(viewport_inline_px: f64, root_font_px: f64) -> f64 {
    (CODE_FONT_VIEWPORT_INLINE_SHARE * viewport_inline_px).clamp(
        rem_px(CODE_FONT_MIN_REM, root_font_px),
        rem_px(CODE_FONT_MAX_REM, root_font_px),
    )
}

/// The verification code's letter spacing at a given font size.
pub fn code_letter_spacing_px(font_px: f64) -> f64 {
    CODE_LETTER_SPACING_EM * font_px
}

/// The scanner frame's inline size, and its block size with it:
/// the container up to its cap, square.
pub fn scanner_inline_px(container_inline_px: f64, root_font_px: f64) -> f64 {
    container_inline_px.min(rem_px(SCANNER_MAX_INLINE_REM, root_font_px))
}

/// The scanner frame's corner radius at the theme's roundness.
pub fn scanner_radius_px(ui_roundness: f64) -> f64 {
    SCANNER_RADIUS_BASE_PX * ui_roundness
}

/// The error color: `--error-color` when the theme sets it, the
/// fallback red otherwise.
pub fn error_color(theme_error_color: Option<&str>) -> &str {
    theme_error_color.unwrap_or(ERROR_COLOR_FALLBACK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_column_caps_at_its_rem_width() {
        assert_eq!(content_inline_px(900.0, 16.0), 608.0);
        assert_eq!(content_inline_px(360.0, 16.0), 360.0);
    }

    #[test]
    fn qr_is_capped_by_container_rem_and_viewport_block() {
        assert_eq!(qr_inline_px(900.0, 16.0, 2000.0), 288.0);
        assert_eq!(qr_inline_px(200.0, 16.0, 2000.0), 200.0);
        assert_eq!(qr_inline_px(900.0, 16.0, 500.0), 180.0);
    }

    #[test]
    fn code_font_clamps_between_its_bounds() {
        assert_eq!(code_font_px(200.0, 16.0), 32.0);
        assert_eq!(code_font_px(400.0, 16.0), 40.0);
        assert_eq!(code_font_px(900.0, 16.0), 48.0);
    }

    #[test]
    fn code_letter_spacing_scales_with_the_font() {
        assert_eq!(code_letter_spacing_px(40.0), 6.0);
    }

    #[test]
    fn scanner_caps_and_radius_scales_with_roundness() {
        assert_eq!(scanner_inline_px(900.0, 16.0), 384.0);
        assert_eq!(scanner_inline_px(320.0, 16.0), 320.0);
        assert_eq!(scanner_radius_px(1.0), 28.0);
        assert_eq!(scanner_radius_px(0.5), 14.0);
    }

    #[test]
    fn error_color_falls_back_without_the_theme_token() {
        assert_eq!(error_color(None), "#c62828");
        assert_eq!(error_color(Some("#ff0000")), "#ff0000");
    }
}
