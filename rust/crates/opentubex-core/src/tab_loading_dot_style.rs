//! The stylesheet geometry of `TabLoadingDot.css`
//! (`src/renderer/components/TabBar/TabLoadingDot.css`), the pulsing
//! dot a tab shows while its page loads.
//!
//! Caller boundary: rendering the dot, the theme custom properties
//! (`--accent-color`, `--primary-text-color`), and the root's
//! `data-reduced-motion` attribute stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirk: the pulse eases in and out
//! within each half of the cycle, so it lingers at both the dim and
//! the bright end instead of moving at a steady rate.

/// Dot box size, square: `inline-size` and `block-size` are both 6px,
/// and `flex: 0 0 6px` keeps it from growing or shrinking.
pub const DOT_PX: f64 = 6.0;
/// Flex basis, the same 6px as the box.
pub const DOT_FLEX_BASIS_PX: f64 = 6.0;

/// Pulse duration in seconds: `tab-loading-pulse 0.9s ease-in-out
/// infinite`.
pub const PULSE_DURATION_S: f64 = 0.9;
/// Scale and opacity at the cycle's ends (0% and 100%).
pub const PULSE_MIN_SCALE: f64 = 0.7;
pub const PULSE_MIN_OPACITY: f64 = 0.5;
/// Scale and opacity at the cycle's middle (50%).
pub const PULSE_MAX_SCALE: f64 = 1.0;
pub const PULSE_MAX_OPACITY: f64 = 1.0;

/// The dot's corner radius: `border-radius: 50%` of its box.
pub fn dot_radius_px() -> f64 {
    DOT_PX / 2.0
}

/// The dot's color token: `--accent-color` when the theme sets it,
/// `--primary-text-color` otherwise.
pub fn dot_color_token(accent_color_set: bool) -> &'static str {
    if accent_color_set {
        "--accent-color"
    } else {
        "--primary-text-color"
    }
}

/// Whether the pulse runs: `animation: none` under
/// `:root[data-reduced-motion='reduce']`.
pub fn pulse_runs(reduced_motion: bool) -> bool {
    !reduced_motion
}

/// The `ease-in-out` timing function, `cubic-bezier(0.42, 0, 0.58, 1)`,
/// evaluated at progress `x` in `0.0..=1.0`.
fn ease_in_out(x: f64) -> f64 {
    // Solve the bezier's x(t) for t by bisection, then read y(t).
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..32 {
        let t = (lo + hi) / 2.0;
        let u = 1.0 - t;
        let bezier_x = 3.0 * u * u * t * 0.42 + 3.0 * u * t * t * 0.58 + t * t * t;
        if bezier_x < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) / 2.0;
    let u = 1.0 - t;
    3.0 * u * t * t + t * t * t
}

/// The pulse's scale and opacity at a point in the cycle, where
/// `phase` 0.0 is a keyframe at the dim end and 1.0 completes one
/// 0.9s cycle. The animation repeats infinitely, so phases outside
/// `0.0..1.0` wrap. Under reduced motion the caller applies no
/// animation at all; see [`pulse_runs`].
pub fn pulse_at(phase: f64) -> (f64, f64) {
    let phase = phase.rem_euclid(1.0);
    // Each half eases between the end and middle keyframes.
    let (from, to, progress) = if phase < 0.5 {
        (
            (PULSE_MIN_SCALE, PULSE_MIN_OPACITY),
            (PULSE_MAX_SCALE, PULSE_MAX_OPACITY),
            phase * 2.0,
        )
    } else {
        (
            (PULSE_MAX_SCALE, PULSE_MAX_OPACITY),
            (PULSE_MIN_SCALE, PULSE_MIN_OPACITY),
            (phase - 0.5) * 2.0,
        )
    };
    let eased = ease_in_out(progress);
    (
        from.0 + (to.0 - from.0) * eased,
        from.1 + (to.1 - from.1) * eased,
    )
}

/// The pulse's scale and opacity `elapsed_s` seconds after it starts.
pub fn pulse_at_time(elapsed_s: f64) -> (f64, f64) {
    pulse_at(elapsed_s / PULSE_DURATION_S)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: (f64, f64), expected: (f64, f64)) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-9,
            "{actual:?} vs {expected:?}"
        );
        assert!(
            (actual.1 - expected.1).abs() < 1e-9,
            "{actual:?} vs {expected:?}"
        );
    }

    #[test]
    fn dot_is_a_six_pixel_circle() {
        assert_eq!(DOT_PX, 6.0);
        assert_eq!(DOT_FLEX_BASIS_PX, DOT_PX);
        assert_eq!(dot_radius_px(), 3.0);
    }

    #[test]
    fn color_falls_back_to_the_primary_text_color() {
        assert_eq!(dot_color_token(true), "--accent-color");
        assert_eq!(dot_color_token(false), "--primary-text-color");
    }

    #[test]
    fn reduced_motion_stops_the_pulse() {
        assert!(pulse_runs(false));
        assert!(!pulse_runs(true));
    }

    #[test]
    fn pulse_hits_its_keyframes() {
        close(pulse_at(0.0), (0.7, 0.5));
        close(pulse_at(0.5), (1.0, 1.0));
        close(pulse_at(1.0), (0.7, 0.5));
        close(pulse_at_time(0.45), (1.0, 1.0));
        close(pulse_at_time(0.9), (0.7, 0.5));
    }

    #[test]
    fn pulse_eases_through_each_half_symmetrically() {
        // Halfway through a half, ease-in-out is at its midpoint.
        close(pulse_at(0.25), (0.85, 0.75));
        close(pulse_at(0.75), (0.85, 0.75));
        // Early in a half it lags the linear midpoint (ease-in).
        let (scale, _) = pulse_at(0.125);
        assert!(scale < 0.775, "scale {scale} should lag linear 0.775");
        // The rising and falling halves mirror each other.
        close(pulse_at(0.125), pulse_at(0.875));
    }

    #[test]
    fn pulse_wraps_forever() {
        close(pulse_at(2.5), (1.0, 1.0));
        close(pulse_at(-0.5), (1.0, 1.0));
        close(pulse_at_time(9.45), (1.0, 1.0));
    }
}
