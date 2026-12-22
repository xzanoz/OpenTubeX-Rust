//! Stylesheet geometry of `FtRefreshWidget.scss`
//! (`src/renderer/components/FtRefreshWidget/FtRefreshWidget.scss`):
//! the floating or embedded refresh bar, its countdown ring and
//! hourglass, and the subscriptions-header grid.
//!
//! Caller boundary: timestamps, refresh state, the fixed-top-bar
//! mixin, `--countdown-offset`, and theme colors stay with the
//! caller. No JavaScript unit test covers this stylesheet; tests
//! follow its rules. Preserved quirks: the embedded widget drops
//! every floating decoration, and the hourglass spin pauses while
//! the app is hidden only in its final-minute loop.

pub const BAR_PADDING_BLOCK_PX: f64 = 5.0;
pub const BAR_PADDING_INLINE_PX: f64 = 10.0;
pub const BAR_GAP_PX: f64 = 5.0;
pub const BAR_BORDER_INLINE_START_PX: f64 = 2.0;
pub const TIMESTAMP_FONT_PX: f64 = 16.0;
pub const EMBEDDED_TIMESTAMP_FONT_PX: f64 = 14.0;
pub const ACTIONS_GAP_PX: f64 = 10.0;
pub const EMBEDDED_ACTIONS_GAP_PX: f64 = 8.0;
pub const EMBEDDED_GAP_PX: f64 = 12.0;
pub const COUNTDOWN_SIZE_PX: f64 = 20.0;
pub const COUNTDOWN_STROKE_PX: f64 = 2.0;
pub const COUNTDOWN_TRACK_OPACITY: f64 = 0.25;
/// Ring circumference in the SVG: `stroke-dasharray: 43.9823`.
pub const COUNTDOWN_DASHARRAY: f64 = 43.9823;
pub const HOURGLASS_STROKE_PX: f64 = 1.25;
pub const HOURGLASS_ORIGIN_PX: f64 = 9.0;
pub const SPIN_MS: u32 = 1000;
pub const STACK_BREAKPOINT_PX: f64 = 680.0;
pub const MOBILE_ACTIONS_FLEX_BASIS_PX: f64 = 150.0;

/// Bar padding and gap: embedded drops padding, widens the gap.
pub fn bar_spacing_px(embedded: bool) -> (f64, f64, f64) {
    if embedded {
        (0.0, 0.0, EMBEDDED_GAP_PX)
    } else {
        (BAR_PADDING_BLOCK_PX, BAR_PADDING_INLINE_PX, BAR_GAP_PX)
    }
}

/// Timestamp font size, smaller when embedded.
pub fn timestamp_font_px(embedded: bool) -> f64 {
    if embedded {
        EMBEDDED_TIMESTAMP_FONT_PX
    } else {
        TIMESTAMP_FONT_PX
    }
}

/// Gap inside the refresh actions row.
pub fn actions_gap_px(embedded: bool) -> f64 {
    if embedded {
        EMBEDDED_ACTIONS_GAP_PX
    } else {
        ACTIONS_GAP_PX
    }
}

/// The floating bar spreads out only when a timestamp precedes the
/// actions; otherwise everything packs to the end. Embedded bars
/// always pack to the end on wide screens.
pub fn justify_space_between(embedded: bool, has_timestamp_before_actions: bool) -> bool {
    !embedded && has_timestamp_before_actions
}

/// Countdown ring dash offset for a remaining fraction: the caller
/// supplies `--countdown-offset`; a full ring is offset by the
/// whole dasharray, an empty one by nothing. Fraction is clamped.
pub fn countdown_dashoffset(remaining_fraction: f64) -> f64 {
    COUNTDOWN_DASHARRAY * remaining_fraction.clamp(0.0, 1.0)
}

/// Hourglass animation: looping in the final minute, one ease spin
/// when triggered earlier, none otherwise. The final-minute loop
/// pauses while the app is hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HourglassAnimation {
    None,
    SpinOnce,
    SpinLooping,
    SpinLoopingPaused,
}

pub fn hourglass_animation(
    final_minute: bool,
    spin_requested: bool,
    app_hidden: bool,
) -> HourglassAnimation {
    match (final_minute, spin_requested, app_hidden) {
        (true, _, true) => HourglassAnimation::SpinLoopingPaused,
        (true, _, false) => HourglassAnimation::SpinLooping,
        (false, true, _) => HourglassAnimation::SpinOnce,
        (false, false, _) => HourglassAnimation::None,
    }
}

/// Above 680px the embedded subscriptions widget stacks its two
/// timestamps beside the countdown; at or below, it goes full
/// width and spreads out.
pub fn stacked_header(width_px: f64) -> bool {
    width_px > STACK_BREAKPOINT_PX
}

/// Mobile embedded bar justification: spread out, unlike desktop.
pub fn mobile_embedded_space_between(width_px: f64, embedded: bool) -> bool {
    embedded && !stacked_header(width_px)
}

/// Mobile subscriptions actions flex basis: 150px when a next
/// auto-refresh time shares the row, auto-sized without one.
pub fn mobile_actions_flex_basis_px(has_next_auto_refresh: bool) -> Option<f64> {
    has_next_auto_refresh.then_some(MOBILE_ACTIONS_FLEX_BASIS_PX)
}

/// Grid placement (column, row, row span) in the stacked header:
/// countdown and refresh button span both timestamp rows.
pub fn stacked_placement(part: &str) -> Option<(u32, u32, u32)> {
    match part {
        "countdown" => Some((1, 1, 2)),
        "lastRefresh" => Some((2, 1, 1)),
        "nextAutoRefresh" => Some((2, 2, 1)),
        "refreshButton" => Some((3, 1, 2)),
        _ => None,
    }
}

/// Mobile grid row span of the refresh button: `--refresh-button-
/// row-span`, defaulting to 2, only when a next-refresh line exists.
pub fn mobile_button_row_span(has_next_auto_refresh: bool, span: Option<u32>) -> u32 {
    if has_next_auto_refresh {
        span.unwrap_or(2)
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_bar_drops_decoration() {
        assert_eq!(bar_spacing_px(false), (5.0, 10.0, 5.0));
        assert_eq!(bar_spacing_px(true), (0.0, 0.0, 12.0));
        assert_eq!(timestamp_font_px(true), 14.0);
        assert_eq!(actions_gap_px(false), 10.0);
        assert!(justify_space_between(false, true));
        assert!(!justify_space_between(true, true));
        assert!(!justify_space_between(false, false));
    }

    #[test]
    fn countdown_ring_offset_clamps() {
        assert_eq!(countdown_dashoffset(1.0), COUNTDOWN_DASHARRAY);
        assert_eq!(countdown_dashoffset(0.5), COUNTDOWN_DASHARRAY / 2.0);
        assert_eq!(countdown_dashoffset(2.0), COUNTDOWN_DASHARRAY);
        assert_eq!(countdown_dashoffset(-1.0), 0.0);
    }

    #[test]
    fn hourglass_spins_by_state() {
        assert_eq!(
            hourglass_animation(true, false, false),
            HourglassAnimation::SpinLooping
        );
        assert_eq!(
            hourglass_animation(true, true, true),
            HourglassAnimation::SpinLoopingPaused
        );
        assert_eq!(
            hourglass_animation(false, true, true),
            HourglassAnimation::SpinOnce
        );
        assert_eq!(
            hourglass_animation(false, false, false),
            HourglassAnimation::None
        );
    }

    #[test]
    fn header_stacks_above_the_breakpoint() {
        assert!(stacked_header(681.0));
        assert!(!stacked_header(680.0));
        assert!(mobile_embedded_space_between(680.0, true));
        assert!(!mobile_embedded_space_between(681.0, true));
        assert_eq!(mobile_actions_flex_basis_px(true), Some(150.0));
        assert_eq!(mobile_actions_flex_basis_px(false), None);
        assert_eq!(stacked_placement("countdown"), Some((1, 1, 2)));
        assert_eq!(stacked_placement("refreshButton"), Some((3, 1, 2)));
        assert_eq!(stacked_placement("other"), None);
        assert_eq!(mobile_button_row_span(true, None), 2);
        assert_eq!(mobile_button_row_span(false, Some(3)), 1);
    }
}
