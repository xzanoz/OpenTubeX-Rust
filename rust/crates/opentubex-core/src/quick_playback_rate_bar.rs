//! Quick playback rate bar rules, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/QuickPlaybackRateBar.js`.
//!
//! Caller boundary: DOM buttons, Shaka element registration, Vue
//! rendering, i18n labels, and event dispatch stay with the caller.
//! This module owns the wheel-scroll math and the save/current
//! button state decisions. Preserved quirks: wheel input is kept
//! inside the bar even at its ends, ticks accumulate against the
//! scroll destination while animating, and rates within 0.01 count
//! as the same rate.

/// Pixels per wheel line (`WheelEvent.DOM_DELTA_LINE`).
pub const LINE_DELTA_PX: f64 = 16.0;
/// Rates closer than this are the same rate.
pub const SAME_RATE_EPSILON: f64 = 0.01;

/// Wheel delta mode, mirroring `WheelEvent.deltaMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaMode {
    Pixel,
    Line,
    Page,
}

/// The dominant wheel axis: horizontal only when strictly larger.
pub fn wheel_delta(delta_x: f64, delta_y: f64) -> f64 {
    if delta_x.abs() > delta_y.abs() {
        delta_x
    } else {
        delta_y
    }
}

/// Pixels one wheel unit means in each mode; a page is the bar's
/// visible width.
pub fn wheel_unit(mode: DeltaMode, client_width: f64) -> f64 {
    match mode {
        DeltaMode::Line => LINE_DELTA_PX,
        DeltaMode::Page => client_width,
        DeltaMode::Pixel => 1.0,
    }
}

/// Whether a wheel event is handled by the bar at all: already
/// prevented, ctrl, and meta (zoom) events pass through.
pub fn wheel_handled(default_prevented: bool, ctrl: bool, meta: bool) -> bool {
    !default_prevented && !ctrl && !meta
}

/// New scroll target for a wheel tick, or `None` when it would not
/// move (the caller then skips scrolling but still swallows the
/// event). `scroll_target` is the in-flight destination, if any.
pub fn wheel_scroll_target(
    scroll_target: Option<f64>,
    scroll_left: f64,
    scroll_width: f64,
    client_width: f64,
    delta: f64,
    unit: f64,
) -> Option<f64> {
    let maximum = (scroll_width - client_width).max(0.0);
    let target = scroll_target.unwrap_or(scroll_left).clamp(0.0, maximum);
    let next = (target + delta * unit).clamp(0.0, maximum);
    (next != target).then_some(next)
}

/// Scroll behavior name: instant under reduced motion.
pub fn scroll_behavior(reduced_motion: bool) -> &'static str {
    if reduced_motion {
        "instant"
    } else {
        "smooth"
    }
}

/// Whether two rates are the same; missing or non-finite rates
/// never match.
pub fn is_same_rate(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.is_finite() && b.is_finite() && (a - b).abs() < SAME_RATE_EPSILON,
        _ => false,
    }
}

/// Whether the save button removes instead of saves: a saved rate
/// exists and equals the current rate.
pub fn save_removes(current_rate: f64, saved_rate: Option<f64>) -> bool {
    saved_rate.is_some_and(|saved| is_same_rate(Some(current_rate), Some(saved)))
}

/// Event the save button dispatches.
pub fn save_event(remove: bool) -> &'static str {
    if remove {
        "removeChannelPlaybackSpeed"
    } else {
        "saveChannelPlaybackSpeed"
    }
}

/// Save button label and title i18n keys: `(label, title)`.
pub fn save_keys(remove: bool) -> (&'static str, &'static str) {
    if remove {
        ("Delete", "Settings.Channel Settings.Forget Value")
    } else {
        (
            "Video.Player.Set Default",
            "Video.Save Channel Playback Speed",
        )
    }
}

/// Save button icon name.
pub fn save_icon(remove: bool) -> &'static str {
    if remove {
        "trash"
    } else {
        "floppy-disk"
    }
}

/// One rate button's state classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateButtonState {
    pub is_current: bool,
    pub is_channel_default: bool,
}

/// State of the button for `speed` given the current and saved rates.
pub fn rate_button_state(
    speed: f64,
    current_rate: f64,
    saved_rate: Option<f64>,
) -> RateButtonState {
    RateButtonState {
        is_current: is_same_rate(Some(current_rate), Some(speed)),
        is_channel_default: saved_rate.is_some_and(|saved| is_same_rate(Some(saved), Some(speed))),
    }
}

/// Current rate fallback chain: displayed rate, then the player's,
/// then the video element's.
pub fn current_rate(displayed: Option<f64>, player: Option<f64>, video: f64) -> f64 {
    displayed.or(player).unwrap_or(video)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_axis_and_unit() {
        assert_eq!(wheel_delta(30.0, 10.0), 30.0);
        assert_eq!(wheel_delta(10.0, 10.0), 10.0);
        assert_eq!(wheel_delta(-5.0, 20.0), 20.0);
        assert_eq!(wheel_unit(DeltaMode::Line, 300.0), 16.0);
        assert_eq!(wheel_unit(DeltaMode::Page, 300.0), 300.0);
        assert_eq!(wheel_unit(DeltaMode::Pixel, 300.0), 1.0);
        assert!(wheel_handled(false, false, false));
        assert!(!wheel_handled(true, false, false));
        assert!(!wheel_handled(false, true, false));
        assert!(!wheel_handled(false, false, true));
    }

    #[test]
    fn wheel_target_accumulates_and_clamps() {
        assert_eq!(
            wheel_scroll_target(None, 0.0, 500.0, 200.0, 3.0, 16.0),
            Some(48.0)
        );
        assert_eq!(
            wheel_scroll_target(Some(48.0), 10.0, 500.0, 200.0, 3.0, 16.0),
            Some(96.0)
        );
        assert_eq!(
            wheel_scroll_target(Some(999.0), 0.0, 500.0, 200.0, -1.0, 16.0),
            Some(284.0)
        );
        assert_eq!(
            wheel_scroll_target(None, 300.0, 500.0, 200.0, 5.0, 16.0),
            None
        );
        assert_eq!(
            wheel_scroll_target(None, 0.0, 100.0, 200.0, 5.0, 16.0),
            None
        );
        assert_eq!(scroll_behavior(true), "instant");
        assert_eq!(scroll_behavior(false), "smooth");
    }

    #[test]
    fn same_rate_tolerance() {
        assert!(is_same_rate(Some(1.5), Some(1.505)));
        assert!(!is_same_rate(Some(1.5), Some(1.51)));
        assert!(!is_same_rate(None, Some(1.5)));
        assert!(!is_same_rate(Some(f64::NAN), Some(1.5)));
    }

    #[test]
    fn save_button_state() {
        assert!(save_removes(1.5, Some(1.5)));
        assert!(!save_removes(1.25, Some(1.5)));
        assert!(!save_removes(1.5, None));
        assert_eq!(save_event(true), "removeChannelPlaybackSpeed");
        assert_eq!(save_event(false), "saveChannelPlaybackSpeed");
        assert_eq!(save_keys(true).0, "Delete");
        assert_eq!(save_keys(false).1, "Video.Save Channel Playback Speed");
        assert_eq!(save_icon(true), "trash");
        assert_eq!(save_icon(false), "floppy-disk");
    }

    #[test]
    fn rate_buttons_and_fallback() {
        assert_eq!(
            rate_button_state(1.5, 1.5, Some(1.5)),
            RateButtonState {
                is_current: true,
                is_channel_default: true
            }
        );
        assert_eq!(
            rate_button_state(2.0, 1.5, None),
            RateButtonState {
                is_current: false,
                is_channel_default: false
            }
        );
        assert_eq!(current_rate(Some(1.25), Some(1.5), 1.0), 1.25);
        assert_eq!(current_rate(None, Some(1.5), 1.0), 1.5);
        assert_eq!(current_rate(None, None, 1.0), 1.0);
    }
}
