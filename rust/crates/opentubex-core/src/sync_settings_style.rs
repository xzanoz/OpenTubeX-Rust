//! The stylesheet geometry of `SyncSettings.css`
//! (`src/renderer/components/Settings/Sync/SyncSettings.css`),
//! the sync settings card: status text, progress, auth tabs,
//! recovery phrase, and account warnings.
//!
//! Caller boundary: Vue rendering, sync state and progress
//! values, form fields, theme custom properties, and the
//! recovery words themselves stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: nearly every status line
//! is center-aligned; the progress fill's stripes animate a
//! `translateX(1rem)` loop over 700ms linear infinite with the
//! stripe layer inset `-1rem 0` so it never shows an edge; the
//! auth tabs are `min(100% - 40px, 32rem)` because the card pads
//! its direct children; and the recovery grid is 4 columns for
//! full rows of 12 words, dropping to 2 at widths up to and
//! including 600px, with 4ch start padding for the `12.` marker.

/// Description line height, block margins, inline padding, and
/// max inline size: `calc(88ch + 2.5rem)`.
pub const DESCRIPTION_LINE_HEIGHT: f64 = 1.4;
pub const DESCRIPTION_MARGIN_BLOCK_REM: (f64, f64) = (0.25, 1.0);
pub const DESCRIPTION_PADDING_INLINE_REM: f64 = 1.25;
pub const DESCRIPTION_MAX_CH: f64 = 88.0;
pub const DESCRIPTION_MAX_EXTRA_REM: f64 = 2.5;
/// Connection status block margins in rem.
pub const CONNECTION_MARGIN_BLOCK_REM: (f64, f64) = (0.75, 0.5);
/// Shared 0.5rem block margin of the smaller status lines.
pub const STATUS_MARGIN_BLOCK_REM: f64 = 0.5;
/// Progress block max inline size and block margin in rem.
pub const PROGRESS_MAX_REM: f64 = 32.0;
pub const PROGRESS_MARGIN_BLOCK_REM: f64 = 0.75;
/// Progress label gap and end margin in rem.
pub const PROGRESS_LABEL_GAP_REM: f64 = 0.75;
pub const PROGRESS_LABEL_MARGIN_END_REM: f64 = 0.35;
/// Progress track block size in rem.
pub const PROGRESS_TRACK_REM: f64 = 0.4;
/// Stripe layer: gradient angle, white alpha, tile size,
/// animation duration, and loop travel.
pub const STRIPE_ANGLE_DEG: f64 = -45.0;
pub const STRIPE_ALPHA: f64 = 0.18;
pub const STRIPE_TILE_REM: f64 = 1.0;
pub const STRIPE_ANIMATION_MS: u32 = 700;
pub const STRIPE_TRAVEL_REM: f64 = 1.0;
/// Privacy warning font weight; error color fallback.
pub const PRIVACY_WARNING_WEIGHT: u32 = 600;
pub const ERROR_COLOR_FALLBACK: &str = "#c62828";
/// Auth tabs: columns, the 40px subtracted from full width, and
/// the 32rem cap; block margins in rem.
pub const AUTH_TAB_COLUMNS: u32 = 2;
pub const AUTH_TABS_WIDTH_SUBTRACT_PX: f64 = 40.0;
pub const AUTH_TABS_MAX_REM: f64 = 32.0;
pub const AUTH_TABS_MARGIN_BLOCK_REM: (f64, f64) = (0.25, 0.75);
/// Form field max inline size in rem: `min(100%, 32rem)`.
pub const FIELD_MAX_REM: f64 = 32.0;
/// Recovery words: font size, gaps, columns, breakpoint, and
/// start padding in ch.
pub const RECOVERY_FONT_REM: f64 = 1.1;
pub const RECOVERY_GAP_REM: (f64, f64) = (0.5, 1.5);
pub const RECOVERY_COLUMNS: u32 = 4;
pub const RECOVERY_NARROW_COLUMNS: u32 = 2;
pub const RECOVERY_BREAKPOINT_PX: f64 = 600.0;
pub const RECOVERY_PADDING_START_CH: f64 = 4.0;
/// Recovery confirmation: auto-fit column minimum and gaps.
pub const CONFIRMATION_COLUMN_MIN_REM: f64 = 10.0;
pub const CONFIRMATION_GAP_REM: (f64, f64) = (0.5, 1.0);
/// Auto-sync-paused and delete-account max inline size, gaps.
pub const NOTICE_MAX_REM: f64 = 38.0;
pub const NOTICE_GAP_REM: f64 = 0.5;
/// Password form gap; data-loss list line height and indent.
pub const PASSWORD_FORM_GAP_REM: f64 = 0.75;
pub const DATA_LOSS_LINE_HEIGHT: f64 = 1.5;
pub const DATA_LOSS_PADDING_START_REM: f64 = 1.5;

/// Description max inline size in px from the caller's ch and
/// rem sizes: `88ch + 2.5rem`.
pub fn description_max_px(ch_px: f64, rem_px: f64) -> f64 {
    DESCRIPTION_MAX_CH * ch_px + DESCRIPTION_MAX_EXTRA_REM * rem_px
}

/// Centered, capped inline size shared by the progress block,
/// notices, and fields: the smaller of the container or the cap.
pub fn capped_inline_rem(container_rem: f64, cap_rem: f64) -> f64 {
    container_rem.min(cap_rem)
}

/// Progress fill inline size for a fraction of the track. The
/// stylesheet sets no clamp, so out-of-range fractions pass
/// through exactly as a percentage width would.
pub fn progress_fill_rem(track_rem: f64, fraction: f64) -> f64 {
    track_rem * fraction
}

/// Stripe layer inline insets in rem: `-1rem` start, 0 end, so
/// the 1rem loop travel never exposes an edge.
pub fn stripe_inset_inline_rem() -> (f64, f64) {
    (-STRIPE_TILE_REM, 0.0)
}

/// Stripe offset at a point in the loop: linear from 0 to 1rem
/// over 700ms, repeating. Negative times wrap like CSS would
/// not produce, so they clamp to the loop start.
pub fn stripe_offset_rem(elapsed_ms: f64) -> f64 {
    if elapsed_ms <= 0.0 {
        return 0.0;
    }
    (elapsed_ms % STRIPE_ANIMATION_MS as f64) / STRIPE_ANIMATION_MS as f64 * STRIPE_TRAVEL_REM
}

/// Auth tabs inline size: `min(100% - 40px, 32rem)`.
pub fn auth_tabs_inline_px(container_px: f64, rem_px: f64) -> f64 {
    (container_px - AUTH_TABS_WIDTH_SUBTRACT_PX).min(AUTH_TABS_MAX_REM * rem_px)
}

/// One auth tab's inline size: half the tabs width, no gap.
pub fn auth_tab_inline_px(container_px: f64, rem_px: f64) -> f64 {
    auth_tabs_inline_px(container_px, rem_px) / AUTH_TAB_COLUMNS as f64
}

/// Recovery word columns: 2 at widths up to and including
/// 600px, otherwise 4.
pub fn recovery_columns(viewport_width_px: f64) -> u32 {
    if viewport_width_px <= RECOVERY_BREAKPOINT_PX {
        RECOVERY_NARROW_COLUMNS
    } else {
        RECOVERY_COLUMNS
    }
}

/// Rows the 12 recovery words take at a viewport width.
pub fn recovery_rows(viewport_width_px: f64, word_count: u32) -> u32 {
    let columns = recovery_columns(viewport_width_px);
    word_count.div_ceil(columns)
}

/// Confirmation columns: as many 10rem minimums plus 1rem gaps
/// as fit, at least one (`auto-fit, minmax(10rem, 1fr)`).
pub fn confirmation_columns(container_rem: f64) -> u32 {
    let fit = ((container_rem + CONFIRMATION_GAP_REM.1)
        / (CONFIRMATION_COLUMN_MIN_REM + CONFIRMATION_GAP_REM.1))
        .floor();
    (fit as u32).max(1)
}

/// Whether a status line is center-aligned: every named status
/// class in the stylesheet is, so this lists them.
pub fn centered_classes() -> [&'static str; 11] {
    [
        "description",
        "connectionStatus",
        "lastSync",
        "compatibilityWarning",
        "privacyStatus",
        "privacyWarning",
        "privacyHint",
        "privacyPolicy",
        "serverCheckStatus",
        "sharedTabsWarning",
        "error",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_cap_mixes_ch_and_rem() {
        assert_eq!(description_max_px(8.0, 16.0), 744.0);
        assert_eq!(capped_inline_rem(40.0, PROGRESS_MAX_REM), 32.0);
        assert_eq!(capped_inline_rem(20.0, PROGRESS_MAX_REM), 20.0);
        assert_eq!(capped_inline_rem(50.0, NOTICE_MAX_REM), 38.0);
    }

    #[test]
    fn progress_fill_is_unclamped() {
        assert_eq!(progress_fill_rem(32.0, 0.5), 16.0);
        assert_eq!(progress_fill_rem(32.0, 0.0), 0.0);
        assert_eq!(progress_fill_rem(32.0, 1.25), 40.0);
        assert_eq!(PROGRESS_TRACK_REM, 0.4);
    }

    #[test]
    fn stripes_loop_linearly() {
        assert_eq!(stripe_inset_inline_rem(), (-1.0, 0.0));
        assert_eq!(stripe_offset_rem(0.0), 0.0);
        assert_eq!(stripe_offset_rem(350.0), 0.5);
        assert_eq!(stripe_offset_rem(700.0), 0.0);
        assert_eq!(stripe_offset_rem(1050.0), 0.5);
        assert_eq!(stripe_offset_rem(-100.0), 0.0);
    }

    #[test]
    fn auth_tabs_subtract_card_padding_then_cap() {
        assert_eq!(auth_tabs_inline_px(400.0, 16.0), 360.0);
        assert_eq!(auth_tabs_inline_px(800.0, 16.0), 512.0);
        assert_eq!(auth_tab_inline_px(800.0, 16.0), 256.0);
        assert_eq!(auth_tabs_inline_px(552.0, 16.0), 512.0);
    }

    #[test]
    fn recovery_columns_break_at_600_inclusive() {
        assert_eq!(recovery_columns(601.0), 4);
        assert_eq!(recovery_columns(600.0), 2);
        assert_eq!(recovery_columns(320.0), 2);
        assert_eq!(recovery_rows(800.0, 12), 3);
        assert_eq!(recovery_rows(600.0, 12), 6);
        assert_eq!(RECOVERY_PADDING_START_CH, 4.0);
    }

    #[test]
    fn confirmation_columns_auto_fit() {
        assert_eq!(confirmation_columns(9.0), 1);
        assert_eq!(confirmation_columns(10.0), 1);
        assert_eq!(confirmation_columns(21.0), 2);
        assert_eq!(confirmation_columns(32.0), 3);
        assert_eq!(centered_classes().len(), 11);
        assert_eq!(ERROR_COLOR_FALLBACK, "#c62828");
    }
}
