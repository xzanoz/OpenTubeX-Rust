//! Pure rules from `src/renderer/components/FtShakaVideoPlayer/opentubex/usePlaybackRate.js`.
//! Caller owns Vue refs, Shaka trickPlay, timers, toasts and the media element.
pub const NORMAL_PLAYBACK_RATE: f64 = 1.0;
pub const TEMPORARY_HOLD_DELAY_MS: u64 = 625;
pub const RATE_EPSILON: f64 = 0.01;
pub const MIN_APPLICABLE_RATE_EXCLUSIVE: f64 = 0.07;
pub const PLAYBACK_RATE_SLIDER_MIN: f64 = 0.1;
pub fn normalize_playback_rate(rate: Option<f64>) -> Option<f64> {
    rate.filter(|r| r.is_finite() && *r > 0.0)
}
pub fn is_music_detected(video_is_music: bool, sponsor_music_segment: bool) -> bool {
    video_is_music || sponsor_music_segment
}
pub fn should_use_normal_by_default(music_mode: bool, is_live: bool, music_detected: bool) -> bool {
    music_mode || is_live || music_detected
}
pub fn default_rate_for_video(should_normal: bool, fallback: f64) -> f64 {
    if should_normal {
        NORMAL_PLAYBACK_RATE
    } else {
        fallback
    }
}
/// Initial rate precedence: queued user restore, music mode, handoff,
/// normal-by-default, current prop, then 1.
pub fn initial_rate(
    user_set: bool,
    pending: Option<f64>,
    music_mode: bool,
    handoff: Option<f64>,
    should_normal: bool,
    current: Option<f64>,
) -> f64 {
    if user_set {
        if let Some(p) = pending {
            return p;
        }
    }
    if music_mode {
        return NORMAL_PLAYBACK_RATE;
    }
    if let Some(h) = normalize_playback_rate(handoff) {
        return h;
    }
    if !user_set && should_normal {
        return NORMAL_PLAYBACK_RATE;
    }
    normalize_playback_rate(current).unwrap_or(NORMAL_PLAYBACK_RATE)
}
/// Unforced rate: saved channel rate, else a non-normal current rate, else default.
pub fn unforced_rate(saved_channel: Option<f64>, current: Option<f64>, default_rate: f64) -> f64 {
    if let Some(s) = saved_channel {
        return s;
    }
    if let Some(c) = normalize_playback_rate(current) {
        if (c - NORMAL_PLAYBACK_RATE).abs() >= RATE_EPSILON {
            return c;
        }
    }
    default_rate
}
pub fn is_normal_rate(rate: f64) -> bool {
    (rate - NORMAL_PLAYBACK_RATE).abs() < RATE_EPSILON
}
/// `applyPlaybackRate`: round to 2 decimals, apply only in (0.07, max].
pub fn applicable_rate(rate: f64, max_rate: f64) -> Option<f64> {
    let rounded = (rate * 100.0).round() / 100.0;
    if rounded > MIN_APPLICABLE_RATE_EXCLUSIVE && rounded <= max_rate {
        Some(rounded)
    } else {
        None
    }
}
/// Stepped rate along interval steps, clamped to [slider min, max].
pub fn stepped_rate(current: f64, delta: f64, step: f64, max_rate: f64) -> f64 {
    let position = current / step;
    let start = if delta < 0.0 {
        (position - 1e-6).ceil()
    } else {
        (position + 1e-6).floor()
    };
    let next = (start + (delta / step).round()) * step;
    let next = (next * 1e10).round() / 1e10;
    next.clamp(PLAYBACK_RATE_SLIDER_MIN, max_rate)
}
pub fn restore_queued(has_loaded: bool, pending: Option<f64>) -> bool {
    !has_loaded || pending.is_some()
}
/// Music toast only once, not after a user choice, for detected music whose
/// unforced rate differs from normal.
pub fn should_queue_music_toast(
    shown: bool,
    user_set: bool,
    music_detected: bool,
    unforced: Option<f64>,
) -> bool {
    !shown
        && !user_set
        && music_detected
        && unforced.is_some_and(|r| (r - NORMAL_PLAYBACK_RATE).abs() >= RATE_EPSILON)
}
pub fn temporary_rate(rate: f64, multiplier: f64) -> f64 {
    rate * multiplier
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalize() {
        assert_eq!(normalize_playback_rate(Some(1.5)), Some(1.5));
        assert_eq!(normalize_playback_rate(Some(0.0)), None);
        assert_eq!(normalize_playback_rate(Some(f64::NAN)), None);
    }
    #[test]
    fn initial() {
        assert_eq!(initial_rate(true, Some(2.0), true, None, false, None), 2.0);
        assert_eq!(initial_rate(false, None, true, Some(2.0), false, None), 1.0);
        assert_eq!(initial_rate(false, None, false, None, true, Some(2.0)), 1.0);
        assert_eq!(
            initial_rate(false, None, false, None, false, Some(2.0)),
            2.0
        );
    }
    #[test]
    fn apply_and_step() {
        assert_eq!(applicable_rate(1.234, 4.0), Some(1.23));
        assert_eq!(applicable_rate(0.05, 4.0), None);
        assert_eq!(stepped_rate(1.0, 0.1, 0.1, 4.0), 1.1);
        assert_eq!(stepped_rate(0.15, -0.1, 0.1, 4.0), 0.1);
    }
    #[test]
    fn misc() {
        assert!(is_normal_rate(1.005));
        assert_eq!(unforced_rate(None, Some(1.0), 1.25), 1.25);
        assert!(should_queue_music_toast(false, false, true, Some(1.5)));
    }
}
