//! Port of `src/renderer/constants/scrollbar.js`.

pub const DEFAULT_SCROLLBAR_THUMB_WIDTH: f64 = 6.0;
pub const MIN_SCROLLBAR_THUMB_WIDTH: f64 = 4.0;
pub const MAX_SCROLLBAR_THUMB_WIDTH: f64 = 20.0;
pub const SCROLLBAR_THUMB_WIDTH_STEP: f64 = 1.0;

/// A scrollbar width as it may arrive from an import or a sync. The
/// original takes `unknown`: a number is used as-is, anything else goes
/// through `Number.parseFloat`, which first converts it to a string, so
/// `Text` carries that string form (`"null"`, `"true"`, `"9"` for `[9]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollbarThumbWidthValue<'a> {
    Number(f64),
    Text(&'a str),
}

/// Imported and synced settings can carry anything, and this one ends up in a
/// CSS length: an out of range number hides the scrollbars or makes them huge,
/// and a non-numeric one invalidates the whole sizing expression.
pub fn normalize_scrollbar_thumb_width(value: ScrollbarThumbWidthValue<'_>) -> f64 {
    // Parsed rather than coerced, so an empty or missing value falls back to the
    // default instead of becoming the narrowest scrollbar.
    let width = match value {
        ScrollbarThumbWidthValue::Number(width) => width,
        ScrollbarThumbWidthValue::Text(text) => parse_float(text),
    };

    if width.is_finite() {
        width.clamp(MIN_SCROLLBAR_THUMB_WIDTH, MAX_SCROLLBAR_THUMB_WIDTH)
    } else {
        DEFAULT_SCROLLBAR_THUMB_WIDTH
    }
}

/// JavaScript's `Number.parseFloat`: the longest numeric prefix, or NaN
/// when the text does not start with one. Leading whitespace and a sign
/// are allowed, trailing junk is ignored, and `Infinity` is spelled out.
fn parse_float(text: &str) -> f64 {
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let bytes = text.as_bytes();
    let index = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));

    if text[index..].starts_with("Infinity") {
        return if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }

    let digits = |mut index: usize| {
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        index
    };
    let integer_end = digits(index);
    let mut end = integer_end;
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    // At least one digit on either side of the decimal point.
    if end == index || (end == index + 1 && bytes[index] == b'.') {
        return f64::NAN;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let exponent_digits_end = digits(exponent_end);
        // An exponent without digits is trailing junk, not part of the number.
        if exponent_digits_end > exponent_end {
            end = exponent_digits_end;
        }
    }

    text[..end].parse().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::ScrollbarThumbWidthValue::{Number, Text};
    use super::*;

    // Mirrors tests/unit/scrollbar-width.test.mjs.
    #[test]
    fn clamps_a_scrollbar_width_from_outside_the_slider_bounds() {
        // The value ends up in a CSS length, where 0 hides every scrollbar and a huge
        // number covers the content. Imports and syncs can carry either.
        assert_eq!(
            normalize_scrollbar_thumb_width(Number(0.0)),
            MIN_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(
            normalize_scrollbar_thumb_width(Number(-20.0)),
            MIN_SCROLLBAR_THUMB_WIDTH
        );
        assert_eq!(
            normalize_scrollbar_thumb_width(Number(100.0)),
            MAX_SCROLLBAR_THUMB_WIDTH
        );
    }

    #[test]
    fn keeps_widths_inside_the_bounds_unchanged() {
        assert_eq!(normalize_scrollbar_thumb_width(Number(6.5)), 6.5);
        assert_eq!(normalize_scrollbar_thumb_width(Text(" 8.5 ")), 8.5);
        assert_eq!(normalize_scrollbar_thumb_width(Text("12px")), 12.0);
        assert_eq!(normalize_scrollbar_thumb_width(Text("+7")), 7.0);
        assert_eq!(normalize_scrollbar_thumb_width(Text("5.")), 5.0);
        // The string form of `[9]`, which parseFloat reads as 9.
        assert_eq!(normalize_scrollbar_thumb_width(Text("9")), 9.0);
    }

    #[test]
    fn clamps_parsed_widths_and_defaults_the_rest() {
        assert_eq!(normalize_scrollbar_thumb_width(Text("1e2")), 20.0);
        assert_eq!(normalize_scrollbar_thumb_width(Text(".5")), 4.0);
        assert_eq!(normalize_scrollbar_thumb_width(Text("-.5e1x")), 4.0);
        // parseFloat stops at the `x`, so this is 0, not 16.
        assert_eq!(normalize_scrollbar_thumb_width(Text("0x10")), 4.0);
        for value in [
            Number(f64::NAN),
            Number(f64::INFINITY),
            Text(""),
            Text("abc"),
            Text("null"),
            Text("true"),
            Text("Infinity"),
            Text("-Infinity"),
            Text("infinity"),
            Text("NaN"),
        ] {
            assert_eq!(
                normalize_scrollbar_thumb_width(value),
                DEFAULT_SCROLLBAR_THUMB_WIDTH,
                "{value:?}"
            );
        }
    }
}
