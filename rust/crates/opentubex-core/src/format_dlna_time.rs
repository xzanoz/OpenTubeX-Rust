//! DLNA position times, ported from `formatDlnaTime` and its inverse
//! `parseDlnaTime` in `src/dlnaProtocol.js`.
//!
//! Caller boundary: the SOAP/XML around the times (the `sax` parsing
//! in `parseDlnaPositionInfo`, the AVTransport bodies) stays with the
//! caller, which passes the `RelTime`/`TrackDuration` text it read
//! here and embeds the formatted time in its request. The unit tests
//! below mirror the time cases in
//! `tests/unit/mobile-dlna-cast.test.mjs`, which seeks to 65.8
//! seconds and reads positions back through the XML wrapper.

/// Formats a position in seconds as `HH:MM:SS`, the way DLNA
/// renderers expect it: negative values clamp to zero, fractions are
/// dropped, and each part is padded to two digits (hours may grow
/// past two). A non-finite input formats as the JavaScript would
/// print it: `NaN` stays `NaN` in every part, and infinity does too
/// once the divisions reach it.
pub fn format_dlna_time(seconds: f64) -> String {
    // Math.max(0, NaN) is NaN; f64::max would swallow it.
    let value = if seconds.is_nan() {
        f64::NAN
    } else {
        seconds.max(0.0).floor()
    };
    let parts = [
        (value / 3600.0).floor(),
        (value / 60.0).floor() % 60.0,
        value % 60.0,
    ];
    parts
        .iter()
        .map(|part| {
            if part.is_nan() {
                // String(NaN).padStart(2, '0') is "NaN" already.
                "NaN".to_string()
            } else if part.is_infinite() {
                "Infinity".to_string()
            } else {
                format!("{part:02.0}")
            }
        })
        .collect::<Vec<_>>()
        .join(":")
}

/// Parses an `H:MM:SS` time, with an optional fraction on the
/// seconds, back into seconds. Minutes and seconds must be two
/// digits under 60, as the source pattern requires; anything else,
/// including the `NOT_IMPLEMENTED` renderers answer with, is `None`.
/// A value too large to be finite is also `None`.
pub fn parse_dlna_time(time: &str) -> Option<f64> {
    let mut fields = time.split(':');
    let hours = fields.next()?;
    let minutes = fields.next()?;
    let seconds = fields.next()?;
    if fields.next().is_some() {
        return None;
    }
    if hours.is_empty() || !hours.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let two_digits_under_sixty = |field: &str| {
        field.len() == 2
            && field.bytes().all(|byte| byte.is_ascii_digit())
            && field.parse::<u32>().is_ok_and(|value| value < 60)
    };
    if !two_digits_under_sixty(minutes) {
        return None;
    }
    let (whole_seconds, fraction) = match seconds.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (seconds, None),
    };
    if !two_digits_under_sixty(whole_seconds) {
        return None;
    }
    if let Some(fraction) = fraction {
        if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
    }
    let total = hours.parse::<f64>().ok()? * 3600.0
        + minutes.parse::<f64>().ok()? * 60.0
        + seconds.parse::<f64>().ok()?;
    total.is_finite().then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/mobile-dlna-cast.test.mjs: the Seek target
    // for a 65.8 second start position, and the positions read back
    // through parseDlnaPosition's XML wrapper.
    #[test]
    fn formats_and_parses_the_test_positions() {
        assert_eq!(format_dlna_time(65.8), "00:01:05");
        assert_eq!(parse_dlna_time("01:02:03.5"), Some(3723.5));
        assert_eq!(parse_dlna_time("00:00:12"), Some(12.0));
        assert_eq!(parse_dlna_time("NOT_IMPLEMENTED"), None);
        assert_eq!(parse_dlna_time("00:64:00"), None);
        assert_eq!(parse_dlna_time("12"), None);
    }

    #[test]
    fn formatting_clamps_floors_and_pads() {
        assert_eq!(format_dlna_time(0.0), "00:00:00");
        assert_eq!(format_dlna_time(-30.0), "00:00:00");
        assert_eq!(format_dlna_time(59.999), "00:00:59");
        assert_eq!(format_dlna_time(3600.0), "01:00:00");
        assert_eq!(format_dlna_time(360_000.0), "100:00:00");
        assert_eq!(format_dlna_time(f64::NAN), "NaN:NaN:NaN");
    }

    #[test]
    fn parsing_follows_the_source_pattern() {
        assert_eq!(parse_dlna_time("0:00:00"), Some(0.0));
        assert_eq!(parse_dlna_time("10:59:59.25"), Some(39_599.25));
        // Minutes and seconds are exactly two digits under 60.
        assert_eq!(parse_dlna_time("00:0:00"), None);
        assert_eq!(parse_dlna_time("00:00:60"), None);
        assert_eq!(parse_dlna_time("00:00:5"), None);
        // The fraction needs digits, and no extra fields are allowed.
        assert_eq!(parse_dlna_time("00:00:05."), None);
        assert_eq!(parse_dlna_time("00:00:05.5.5"), None);
        assert_eq!(parse_dlna_time("00:00:05:00"), None);
        assert_eq!(parse_dlna_time(""), None);
        assert_eq!(parse_dlna_time("-01:00:00"), None);
    }

    #[test]
    fn formatted_times_parse_back() {
        for seconds in [0.0, 65.0, 3723.0, 360_000.0] {
            assert_eq!(parse_dlna_time(&format_dlna_time(seconds)), Some(seconds));
        }
    }
}
