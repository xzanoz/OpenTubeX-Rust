//! Port of `src/renderer/helpers/player/abRepeat.js`.
//!
//! Caller boundary: `None` mirrors a JS `null` start/end/timestamp, and the
//! caller passes `f64::INFINITY` for the original's default duration.

/// Why an A-B repeat range is invalid, as the original's string values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbRepeatValidation {
    EndNotAfterStart,
    OutsideDuration,
}

impl AbRepeatValidation {
    pub fn as_str(self) -> &'static str {
        match self {
            AbRepeatValidation::EndNotAfterStart => "end-not-after-start",
            AbRepeatValidation::OutsideDuration => "outside-duration",
        }
    }
}

pub fn format_ab_repeat_timestamp(seconds: Option<f64>) -> String {
    let Some(seconds) = seconds.filter(|s| s.is_finite() && *s >= 0.0) else {
        return String::new();
    };

    // Non-negative, so Rust's round-half-away-from-zero matches Math.round.
    let rounded_milliseconds = (seconds * 1000.0).round() as i128;
    let hours = rounded_milliseconds / 3_600_000;
    let minutes = (rounded_milliseconds / 60_000) % 60;
    let whole_seconds = (rounded_milliseconds / 1000) % 60;
    let milliseconds = rounded_milliseconds % 1000;
    let fraction = if milliseconds == 0 {
        String::new()
    } else {
        let digits = format!("{milliseconds:03}");
        format!(".{}", digits.trim_end_matches('0'))
    };
    let seconds_label = format!("{whole_seconds:02}{fraction}");

    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds_label}")
    } else {
        format!("{minutes}:{seconds_label}")
    }
}

pub fn validate_ab_repeat_range(
    start: Option<f64>,
    end: Option<f64>,
    duration: f64,
) -> Option<AbRepeatValidation> {
    let invalid_point = |point: Option<f64>| point.is_some_and(|p| !p.is_finite() || p < 0.0);
    if invalid_point(start)
        || invalid_point(end)
        || (duration.is_finite()
            && duration >= 0.0
            && (start.is_some_and(|s| s > duration) || end.is_some_and(|e| e > duration)))
    {
        return Some(AbRepeatValidation::OutsideDuration);
    }

    if let (Some(start), Some(end)) = (start, end) {
        if end <= start {
            return Some(AbRepeatValidation::EndNotAfterStart);
        }
    }

    None
}

pub fn is_complete_ab_repeat_range(start: Option<f64>, end: Option<f64>, duration: f64) -> bool {
    start.is_some() && end.is_some() && validate_ab_repeat_range(start, end, duration).is_none()
}

/// Calculates when the next boundary check should run at the current playback
/// rate. The original's default `leadMs` is 12.
pub fn get_ab_repeat_boundary_delay(
    current_time: f64,
    end: f64,
    playback_rate: f64,
    lead_ms: f64,
) -> f64 {
    if !current_time.is_finite() || !end.is_finite() || playback_rate <= 0.0 {
        return 0.0;
    }

    let delay = ((end - current_time) * 1000.0 / playback_rate) - lead_ms;
    // Math.max(0, NaN) is NaN, unlike f64::max; a NaN rate reaches here.
    if delay.is_nan() {
        f64::NAN
    } else {
        delay.max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No direct unit test imports this module; these follow the branches of
    // the source functions.
    #[test]
    fn formats_timestamps() {
        assert_eq!(format_ab_repeat_timestamp(None), "");
        assert_eq!(format_ab_repeat_timestamp(Some(-1.0)), "");
        assert_eq!(format_ab_repeat_timestamp(Some(f64::NAN)), "");
        assert_eq!(format_ab_repeat_timestamp(Some(f64::INFINITY)), "");
        assert_eq!(format_ab_repeat_timestamp(Some(0.0)), "0:00");
        assert_eq!(format_ab_repeat_timestamp(Some(65.25)), "1:05.25");
        assert_eq!(format_ab_repeat_timestamp(Some(65.2004)), "1:05.2");
        assert_eq!(format_ab_repeat_timestamp(Some(3661.001)), "1:01:01.001");
        // Rounding carries into the next minute.
        assert_eq!(format_ab_repeat_timestamp(Some(59.9996)), "1:00");
    }

    #[test]
    fn validates_ranges() {
        let inf = f64::INFINITY;
        assert_eq!(validate_ab_repeat_range(None, None, inf), None);
        assert_eq!(validate_ab_repeat_range(Some(1.0), Some(2.0), inf), None);
        assert_eq!(
            validate_ab_repeat_range(Some(2.0), Some(2.0), inf),
            Some(AbRepeatValidation::EndNotAfterStart)
        );
        assert_eq!(
            validate_ab_repeat_range(Some(-1.0), None, inf),
            Some(AbRepeatValidation::OutsideDuration)
        );
        assert_eq!(
            validate_ab_repeat_range(None, Some(f64::NAN), inf),
            Some(AbRepeatValidation::OutsideDuration)
        );
        assert_eq!(
            validate_ab_repeat_range(Some(1.0), Some(11.0), 10.0),
            Some(AbRepeatValidation::OutsideDuration)
        );
        // A negative or non-finite duration disables the duration check.
        assert_eq!(validate_ab_repeat_range(Some(1.0), Some(11.0), -1.0), None);
        assert_eq!(
            validate_ab_repeat_range(Some(1.0), Some(11.0), f64::NAN),
            None
        );
        assert_eq!(
            AbRepeatValidation::EndNotAfterStart.as_str(),
            "end-not-after-start"
        );
        assert_eq!(
            AbRepeatValidation::OutsideDuration.as_str(),
            "outside-duration"
        );
    }

    #[test]
    fn completeness_needs_both_ends_valid() {
        assert!(is_complete_ab_repeat_range(
            Some(1.0),
            Some(2.0),
            f64::INFINITY
        ));
        assert!(!is_complete_ab_repeat_range(None, Some(2.0), f64::INFINITY));
        assert!(!is_complete_ab_repeat_range(
            Some(2.0),
            Some(1.0),
            f64::INFINITY
        ));
    }

    #[test]
    fn boundary_delay_scales_with_rate_and_lead() {
        assert_eq!(get_ab_repeat_boundary_delay(0.0, 1.0, 1.0, 12.0), 988.0);
        assert_eq!(get_ab_repeat_boundary_delay(0.0, 1.0, 2.0, 12.0), 488.0);
        // Already past the lead point.
        assert_eq!(get_ab_repeat_boundary_delay(1.0, 1.0, 1.0, 12.0), 0.0);
        assert_eq!(get_ab_repeat_boundary_delay(f64::NAN, 1.0, 1.0, 12.0), 0.0);
        assert_eq!(get_ab_repeat_boundary_delay(0.0, 1.0, 0.0, 12.0), 0.0);
        assert!(get_ab_repeat_boundary_delay(0.0, 1.0, f64::NAN, 12.0).is_nan());
    }
}
