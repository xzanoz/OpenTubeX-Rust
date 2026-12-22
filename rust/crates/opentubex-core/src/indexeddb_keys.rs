//! IndexedDB key identity and ordering from
//! `src/tvos/runtime/indexeddb.js` (`keyString`, `keyType`,
//! `compareKeys`, exposed as `indexedDB.cmp`).
//!
//! Caller boundary: recognizing JavaScript key values and throwing
//! the `DataError` `DOMException` stay with the caller; invalid keys
//! surface here as `None`. Dates arrive as epoch milliseconds.

use std::cmp::Ordering;

/// A valid IndexedDB key. Anything else (objects, `null`, `undefined`,
/// booleans, `NaN` nested anywhere) is invalid in the source.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Number(f64),
    /// Epoch milliseconds, as `Date.getTime()`.
    Date(f64),
    String(String),
    Array(Vec<Key>),
}

/// JavaScript `String(number)` for the values a key can hold.
fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let magnitude = value.abs();
    if (1e-6..1e21).contains(&magnitude) {
        // Plain decimal notation; Rust's shortest form matches.
        let text = format!("{value}");
        return text;
    }
    // Exponential notation: `1e+21`, `1.5e-7` (no leading zero, an
    // explicit sign, and no trailing `.0`).
    let text = format!("{value:e}");
    match text.split_once('e') {
        Some((mantissa, exponent)) => {
            let exponent: i32 = exponent.parse().unwrap_or(0);
            let sign = if exponent >= 0 { "+" } else { "-" };
            format!("{mantissa}e{sign}{}", exponent.abs())
        }
        None => text,
    }
}

/// `keyString`: the map identity of a key, prefixed by its type so
/// `1`, `"1"`, and a date at 1 never collide. `None` where the source
/// throws `DataError` (a `NaN` number, at any nesting depth).
pub fn key_string(key: &Key) -> Option<String> {
    Some(match key {
        Key::String(value) => format!("s{value}"),
        Key::Number(value) => {
            if value.is_nan() {
                return None;
            }
            format!("n{}", js_number_string(*value))
        }
        Key::Date(milliseconds) => format!("d{}", js_number_string(*milliseconds)),
        Key::Array(items) => {
            let parts: Option<Vec<String>> = items
                .iter()
                .map(|item| key_string(item).map(|part| json_string(&part)))
                .collect();
            format!("a[{}]", parts?.join(","))
        }
    })
}

/// Minimal JSON string escaping, as `JSON.stringify` of one string.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", control as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// `keyType`: numbers, then dates, strings, and arrays.
pub fn key_type(key: &Key) -> u8 {
    match key {
        Key::Number(_) => 0,
        Key::Date(_) => 1,
        Key::String(_) => 2,
        Key::Array(_) => 3,
    }
}

fn scalar(key: &Key) -> f64 {
    match key {
        Key::Number(value) | Key::Date(value) => *value,
        _ => 0.0,
    }
}

/// `compareKeys`: type order first, arrays element by element with
/// the shorter prefix first, strings by code unit (Rust `str` order
/// agrees for valid UTF-8), numbers and dates numerically. As in the
/// source, comparing against `NaN` yields `Equal` (both `<` and `>`
/// are false), even though `NaN` is not a storable key.
pub fn compare_keys(left: &Key, right: &Key) -> Ordering {
    let by_type = key_type(left).cmp(&key_type(right));
    if by_type != Ordering::Equal {
        return by_type;
    }
    match (left, right) {
        (Key::Array(left_items), Key::Array(right_items)) => {
            for (left_item, right_item) in left_items.iter().zip(right_items) {
                let order = compare_keys(left_item, right_item);
                if order != Ordering::Equal {
                    return order;
                }
            }
            left_items.len().cmp(&right_items.len())
        }
        (Key::String(left_value), Key::String(right_value)) => left_value.cmp(right_value),
        _ => {
            let (left_value, right_value) = (scalar(left), scalar(right));
            if left_value < right_value {
                Ordering::Less
            } else if left_value > right_value {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }
    }
}

/// `indexedDB.cmp` as the `-1`/`0`/`1` the source returns.
pub fn cmp(left: &Key, right: &Key) -> i8 {
    match compare_keys(left, right) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: f64) -> Key {
        Key::Number(value)
    }

    #[test]
    fn key_strings_prefix_by_type() {
        assert_eq!(key_string(&number(1.0)).as_deref(), Some("n1"));
        assert_eq!(key_string(&Key::String("1".into())).as_deref(), Some("s1"));
        assert_eq!(key_string(&Key::Date(1.0)).as_deref(), Some("d1"));
        assert_eq!(
            key_string(&Key::Array(vec![number(1.0), Key::String("a".into())])).as_deref(),
            Some("a[\"n1\",\"sa\"]")
        );
        assert_eq!(key_string(&Key::Array(vec![])).as_deref(), Some("a[]"));
    }

    #[test]
    fn key_string_number_formatting_matches_javascript() {
        let cases = [
            (0.0, "n0"),
            (-0.0, "n0"),
            (1.5, "n1.5"),
            (-2.25, "n-2.25"),
            (f64::INFINITY, "nInfinity"),
            (f64::NEG_INFINITY, "n-Infinity"),
            (1e21, "n1e+21"),
            (1.5e-7, "n1.5e-7"),
            (0.000001, "n0.000001"),
        ];
        for (value, expected) in cases {
            assert_eq!(key_string(&number(value)).as_deref(), Some(expected));
        }
    }

    #[test]
    fn nan_is_not_a_storable_key_at_any_depth() {
        assert_eq!(key_string(&number(f64::NAN)), None);
        assert_eq!(
            key_string(&Key::Array(vec![Key::Array(vec![number(f64::NAN)])])),
            None
        );
        // An invalid date still stringifies, as `dNaN` in the source.
        assert_eq!(key_string(&Key::Date(f64::NAN)).as_deref(), Some("dNaN"));
    }

    #[test]
    fn array_key_strings_escape_json() {
        let key = Key::Array(vec![Key::String("a\"b\\c\nd".into())]);
        assert_eq!(key_string(&key).as_deref(), Some("a[\"sa\\\"b\\\\c\\nd\"]"));
    }

    #[test]
    fn type_order_is_number_date_string_array() {
        let keys = [
            Key::Array(vec![]),
            Key::String(String::new()),
            Key::Date(-1e15),
            number(f64::INFINITY),
        ];
        let mut sorted = keys.to_vec();
        sorted.sort_by(compare_keys);
        assert_eq!(
            sorted.iter().map(key_type).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        assert_eq!(cmp(&number(1.0), &Key::Date(0.0)), -1);
        assert_eq!(cmp(&Key::String("a".into()), &number(1.0)), 1);
    }

    #[test]
    fn arrays_compare_elementwise_then_by_length() {
        let a = Key::Array(vec![number(1.0), Key::String("x".into())]);
        let b = Key::Array(vec![number(1.0), Key::String("y".into())]);
        let prefix = Key::Array(vec![number(1.0)]);
        assert_eq!(compare_keys(&a, &b), Ordering::Less);
        assert_eq!(compare_keys(&prefix, &a), Ordering::Less);
        assert_eq!(compare_keys(&a, &a.clone()), Ordering::Equal);
        // Nested type order applies inside arrays too.
        let nested = Key::Array(vec![Key::Array(vec![])]);
        let flat = Key::Array(vec![Key::String("z".into())]);
        assert_eq!(compare_keys(&nested, &flat), Ordering::Greater);
    }

    #[test]
    fn scalars_compare_numerically_and_nan_is_equal() {
        assert_eq!(compare_keys(&number(-0.0), &number(0.0)), Ordering::Equal);
        assert_eq!(
            compare_keys(&Key::Date(10.0), &Key::Date(2.0)),
            Ordering::Greater
        );
        assert_eq!(
            compare_keys(&number(f64::NAN), &number(1.0)),
            Ordering::Equal
        );
        assert_eq!(
            compare_keys(&Key::String("b".into()), &Key::String("aa".into())),
            Ordering::Greater
        );
    }
}
