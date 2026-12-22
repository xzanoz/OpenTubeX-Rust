//! Pure rules from `src/renderer/components/FtShakaVideoPlayer/opentubex/useSponsorBlockSubmission.js`.
//! Caller owns Vue reactivity, the store, submission requests, toasts, and
//! seeking; this module only handles draft timestamps and preview timing.

pub const SPONSORBLOCK_PREVIEW_SECONDS: f64 = 2.0;
pub const SPONSORBLOCK_TIMESTAMP_PRECISION_MS: f64 = 1.0;
pub const SPONSORBLOCK_PREVIEW_END_EPSILON_SECONDS: f64 = 0.01;

/// Format seconds as `M:SS.mmm`, or `HH:MM:SS.mmm` past an hour.
/// Non-finite and negative values clamp to zero.
pub fn format_draft_timestamp(seconds: f64) -> String {
    let safe_ms = if seconds.is_finite() {
        (seconds * 1000.0).round().max(0.0) as u64
    } else {
        0
    };
    let whole = safe_ms / 1000;
    let ms = safe_ms % 1000;
    let hours = whole / 3600;
    let minutes = (whole % 3600) / 60;
    let secs = whole % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}.{ms:03}")
    } else {
        format!("{minutes}:{secs:02}.{ms:03}")
    }
}

/// Parse `SS[.mmm]`, `MM:SS[.mmm]`, or `HH:MM:SS[.mmm]` into seconds.
/// Empty parts, more than three parts, or non-digits are rejected; the
/// fractional part allows one to three digits.
pub fn parse_draft_timestamp(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() > 3 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let (seconds_part, rest) = parts.split_last()?;
    let (whole, fraction) = match seconds_part.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (*seconds_part, ""),
    };
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || fraction.len() > 3
        || !fraction.chars().all(|c| c.is_ascii_digit())
        || (seconds_part.contains('.') && fraction.is_empty())
    {
        return None;
    }
    let mut total_ms: u64 = whole.parse::<u64>().ok()? * 1000;
    if !fraction.is_empty() {
        let padded = format!("{fraction:0<3}");
        total_ms += padded.parse::<u64>().ok()?;
    }
    let mut multiplier: u64 = 60;
    for part in rest.iter().rev() {
        if !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        total_ms += part.parse::<u64>().ok()? * multiplier * 1000;
        multiplier *= 60;
    }
    Some(total_ms as f64 / 1000.0)
}

/// Round to millisecond precision and clamp at zero; non-finite is `None`.
pub fn normalize_draft_time(seconds: f64) -> Option<f64> {
    if !seconds.is_finite() {
        return None;
    }
    let rounded = (seconds * 1000.0 / SPONSORBLOCK_TIMESTAMP_PRECISION_MS).round()
        * SPONSORBLOCK_TIMESTAMP_PRECISION_MS
        / 1000.0;
    Some(rounded.max(0.0))
}

/// Fallback draft id shape when `crypto.randomUUID` is unavailable:
/// `sb-<millis>-<8 base36 chars>`; caller supplies time and randomness.
pub fn fallback_draft_id(now_ms: u64, random_base36: &str) -> String {
    let suffix: String = random_base36.chars().take(8).collect();
    format!("sb-{now_ms}-{suffix}")
}

/// Preview playback runs from a segment start for the preview window,
/// ending a hair before the segment end when that comes first.
pub fn preview_end_time(start: f64, end: Option<f64>) -> f64 {
    let window_end = start + SPONSORBLOCK_PREVIEW_SECONDS;
    match end {
        Some(end) => window_end.min(end - SPONSORBLOCK_PREVIEW_END_EPSILON_SECONDS),
        None => window_end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_timestamps() {
        assert_eq!(format_draft_timestamp(0.0), "0:00.000");
        assert_eq!(format_draft_timestamp(65.25), "1:05.250");
        assert_eq!(format_draft_timestamp(3661.5), "01:01:01.500");
        assert_eq!(format_draft_timestamp(-5.0), "0:00.000");
        assert_eq!(format_draft_timestamp(f64::NAN), "0:00.000");
    }

    #[test]
    fn parses_timestamps() {
        assert_eq!(parse_draft_timestamp("5"), Some(5.0));
        assert_eq!(parse_draft_timestamp("1:05.25"), Some(65.25));
        assert_eq!(parse_draft_timestamp("01:01:01.500"), Some(3661.5));
        assert_eq!(parse_draft_timestamp(" 2:00 "), Some(120.0));
        assert_eq!(parse_draft_timestamp("0:00.001"), Some(0.001));
    }

    #[test]
    fn rejects_bad_timestamps() {
        for bad in [
            "", " ", "1:2:3:4", "1::2", "a:b", "1:2.1234", "1.", ".5", "-5",
        ] {
            assert_eq!(parse_draft_timestamp(bad), None, "{bad}");
        }
    }

    #[test]
    fn format_parse_round_trip() {
        for seconds in [0.0, 9.999, 600.0, 7322.123] {
            let text = format_draft_timestamp(seconds);
            assert_eq!(parse_draft_timestamp(&text), Some(seconds), "{text}");
        }
    }

    #[test]
    fn normalize_and_preview() {
        assert_eq!(normalize_draft_time(1.23456), Some(1.235));
        assert_eq!(normalize_draft_time(-2.0), Some(0.0));
        assert_eq!(normalize_draft_time(f64::INFINITY), None);
        assert_eq!(preview_end_time(10.0, None), 12.0);
        assert!((preview_end_time(10.0, Some(11.0)) - 10.99).abs() < 1e-9);
        assert_eq!(fallback_draft_id(123, "abcdefghij"), "sb-123-abcdefgh");
    }
}
