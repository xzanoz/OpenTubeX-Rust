//! Port of `src/renderer/constants/scrollbar.js`.
//! Tests mirror `tests/unit/scrollbar-width.test.mjs`.

pub const DEFAULT_SCROLLBAR_THUMB_WIDTH: f64 = 6.0;
pub const MIN_SCROLLBAR_THUMB_WIDTH: f64 = 4.0;
pub const MAX_SCROLLBAR_THUMB_WIDTH: f64 = 20.0;
pub const SCROLLBAR_THUMB_WIDTH_STEP: f64 = 1.0;

/// Imported and synced settings can carry anything, and this one ends up
/// in a CSS length: an out of range number hides the scrollbars or makes
/// them huge, and a non-numeric one invalidates the whole sizing
/// expression. `None` stands for a missing or non-numeric stored value.
pub fn normalize_scrollbar_thumb_width(value: Option<f64>) -> f64 {
    match value {
        Some(width) if width.is_finite() => {
            width.clamp(MIN_SCROLLBAR_THUMB_WIDTH, MAX_SCROLLBAR_THUMB_WIDTH)
        }
        _ => DEFAULT_SCROLLBAR_THUMB_WIDTH,
    }
}

/// The stored value as text, parsed like JavaScript's `Number.parseFloat`
/// rather than coerced, so an empty or missing value falls back to the
/// default instead of becoming the narrowest scrollbar.
pub fn normalize_scrollbar_thumb_width_str(value: &str) -> f64 {
    normalize_scrollbar_thumb_width(parse_float_prefix(value))
}

/// `Number.parseFloat`: leading whitespace, an optional sign, then the
/// longest numeric prefix (or `Infinity`); `None` when there is none.
fn parse_float_prefix(value: &str) -> Option<f64> {
    let text = value.trim_start();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest.starts_with("Infinity") {
        return Some(sign * f64::INFINITY);
    }
    let bytes = rest.as_bytes();
    let mut end = 0;
    let mut digits = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits = true;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        let mut fraction = end + 1;
        while fraction < bytes.len() && bytes[fraction].is_ascii_digit() {
            fraction += 1;
            digits = true;
        }
        end = fraction;
    }
    if !digits {
        return None;
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exponent = end + 1;
        if exponent < bytes.len() && (bytes[exponent] == b'+' || bytes[exponent] == b'-') {
            exponent += 1;
        }
        let digits_start = exponent;
        while exponent < bytes.len() && bytes[exponent].is_ascii_digit() {
            exponent += 1;
        }
        if exponent > digits_start {
            end = exponent;
        }
    }
    rest[..end].parse::<f64>().ok().map(|width| sign * width)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The value ends up in a CSS length, where 0 hides every scrollbar
    // and a huge number covers the content. Imports and syncs can carry
    // either.
    #[test]
    fn clamps_a_scrollbar_width_from_outside_the_slider_bounds() {
        assert_eq!(
            normalize_scrollbar_thumb_width(Some(0.0)),
            MIN_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(
            normalize_scrollbar_thumb_width(Some(-20.0)),
            MIN_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(
            normalize_scrollbar_thumb_width(Some(100.0)),
            MAX_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(
            normalize_scrollbar_thumb_width(None),
            DEFAULT_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(
            normalize_scrollbar_thumb_width_str(""),
            DEFAULT_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(normalize_scrollbar_thumb_width_str("12px"), 12.0);
    }
}
