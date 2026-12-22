//! The remembered player volume, ported from
//! `src/renderer/helpers/player/volume-storage.js`. There is no JavaScript
//! unit test; the tests cover the source branches.
//!
//! The caller reads and writes `localStorage` under [`VOLUME_KEY`] and
//! [`MUTED_KEY`]; this module parses, clamps and formats the stored values.

pub const VOLUME_KEY: &str = "playerVolume";
pub const MUTED_KEY: &str = "playerMuted";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RememberedPlayerVolume {
    pub volume: f64,
    pub muted: bool,
}

fn clamp_volume(volume: f64) -> f64 {
    // `Math.min(1, Math.max(0, volume))`, which keeps NaN as NaN.
    if volume.is_nan() {
        f64::NAN
    } else if volume < 0.0 {
        0.0
    } else if volume > 1.0 {
        1.0
    } else {
        volume + 0.0
    }
}

/// JavaScript `parseFloat`: leading whitespace and a numeric prefix, with
/// the rest ignored; NaN when there is no numeric prefix.
fn parse_float(value: &str) -> f64 {
    let text = value.trim_start();
    let bytes = text.as_bytes();
    let mut index = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        index = 1;
    }
    if text[index..].starts_with("Infinity") {
        return if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        digits = true;
        index += 1;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            digits = true;
            index += 1;
        }
    }
    if !digits {
        return f64::NAN;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        let mut exponent = index + 1;
        if exponent < bytes.len() && matches!(bytes[exponent], b'+' | b'-') {
            exponent += 1;
        }
        let exponent_digits = exponent;
        while exponent < bytes.len() && bytes[exponent].is_ascii_digit() {
            exponent += 1;
        }
        if exponent > exponent_digits {
            index = exponent;
        }
    }
    text[..index].parse().unwrap_or(f64::NAN)
}

pub fn get_remembered_player_volume(
    stored_volume: Option<&str>,
    stored_muted: Option<&str>,
) -> Option<RememberedPlayerVolume> {
    let parsed = parse_float(stored_volume?);
    if parsed.is_nan() {
        return None;
    }
    Some(RememberedPlayerVolume {
        volume: clamp_volume(parsed),
        muted: stored_muted == Some("true"),
    })
}

/// The values to store under [`VOLUME_KEY`] and [`MUTED_KEY`], formatted as
/// the JS `toString()` and `String(muted)` format them.
pub fn remembered_player_volume_values(volume: f64, muted: bool) -> (String, String) {
    let clamped = clamp_volume(volume);
    let volume = if clamped.is_nan() {
        "NaN".to_string()
    } else {
        format!("{clamped}")
    };
    (volume, muted.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_unparsable_volume_remembers_nothing() {
        assert_eq!(get_remembered_player_volume(None, Some("true")), None);
        assert_eq!(get_remembered_player_volume(Some(""), None), None);
        assert_eq!(get_remembered_player_volume(Some("loud"), None), None);
        assert_eq!(get_remembered_player_volume(Some("NaN"), None), None);
    }

    #[test]
    fn stored_volume_is_clamped_and_muted_is_exactly_true() {
        assert_eq!(
            get_remembered_player_volume(Some("0.5"), Some("true")),
            Some(RememberedPlayerVolume {
                volume: 0.5,
                muted: true
            })
        );
        assert_eq!(
            get_remembered_player_volume(Some("1.5"), Some("false")),
            Some(RememberedPlayerVolume {
                volume: 1.0,
                muted: false
            })
        );
        assert_eq!(
            get_remembered_player_volume(Some("-0.25"), None),
            Some(RememberedPlayerVolume {
                volume: 0.0,
                muted: false
            })
        );
        assert_eq!(
            get_remembered_player_volume(Some("0.5"), Some("TRUE"))
                .map(|remembered| remembered.muted),
            Some(false)
        );
    }

    #[test]
    fn parse_float_reads_a_numeric_prefix() {
        for (stored, volume) in [
            ("  .25 rest", 0.25),
            ("5e-1", 0.5),
            ("0x10", 0.0),
            ("Infinity", 1.0),
            ("-Infinity", 0.0),
            ("0.75e", 0.75),
        ] {
            assert_eq!(
                get_remembered_player_volume(Some(stored), None)
                    .map(|remembered| remembered.volume),
                Some(volume),
                "{stored}"
            );
        }
    }

    #[test]
    fn stored_values_are_clamped_and_formatted() {
        assert_eq!(
            remembered_player_volume_values(0.5, true),
            ("0.5".to_string(), "true".to_string())
        );
        assert_eq!(
            remembered_player_volume_values(2.0, false),
            ("1".to_string(), "false".to_string())
        );
        assert_eq!(
            remembered_player_volume_values(-1.0, false),
            ("0".to_string(), "false".to_string())
        );
        assert_eq!(
            remembered_player_volume_values(f64::NAN, false).0,
            "NaN".to_string()
        );
    }
}
