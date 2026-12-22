//! Database file naming and the JSON marker scheme from
//! `src/tvos/runtime/indexeddb.js` (`fileName`, `serialize`,
//! `deserialize`).
//!
//! Caller boundary: `JSON.stringify`/`JSON.parse` themselves, walking
//! arbitrary values, and the native file read/write stay with the
//! caller. This module owns the file-name encoding and, for each
//! value the walk visits, whether it wraps in a `$date`/`$buffer`/
//! `$bytes`/`$number`/`$object` marker and how a parsed marker
//! unwraps back.

/// `fileName`: `encodeURIComponent`, then the characters it leaves
/// (`!'()*~_`) are percent-encoded too, then every `%` becomes `_`,
/// so no two database names share a file and only letters, digits,
/// dots, dashes, and underscores remain.
pub fn database_file_name(name: &str) -> String {
    let mut encoded = String::new();
    for &byte in name.as_bytes() {
        let character = byte as char;
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_') {
            // `_` is escaped below like the other leftovers.
            if character == '_' {
                encoded.push_str("_5F");
            } else {
                encoded.push(character);
            }
        } else {
            encoded.push_str(&format!("_{byte:02X}"));
        }
    }
    format!("indexeddb-{encoded}.json")
}

/// The marker keys `serialize` can produce.
pub const MARKERS: [&str; 5] = ["$date", "$buffer", "$bytes", "$number", "$object"];

/// What the caller found at one visited value, before wrapping.
#[derive(Debug, Clone, PartialEq)]
pub enum SerializeInput {
    /// A number; non-finite ones wrap, finite ones pass through.
    Number(f64),
    /// A `Date` as epoch milliseconds.
    Date(f64),
    /// An `ArrayBuffer`'s bytes.
    Buffer(Vec<u8>),
    /// A `Uint8Array`'s bytes.
    Bytes(Vec<u8>),
    /// A plain object's keys, for the marker-collision check.
    ObjectKeys(Vec<String>),
    /// Anything else, passed through unchanged.
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Serialized {
    /// Emit the value as-is.
    PassThrough,
    /// Emit `{ "$number": "..." }` with this string.
    NumberMarker(String),
    DateMarker(f64),
    BufferMarker(Vec<u8>),
    BytesMarker(Vec<u8>),
    /// A user object that looks like a marker keeps its shape as
    /// `{ "$object": [[key, value]] }`; the caller supplies entries.
    ObjectMarker,
}

/// The replacer decision for one value. The marker-collision check
/// looks at the already-replaced item's keys, as the source does.
pub fn serialize_decision(input: &SerializeInput) -> Serialized {
    match input {
        SerializeInput::Number(value) if !value.is_finite() => {
            Serialized::NumberMarker(js_number_string(*value))
        }
        SerializeInput::Date(milliseconds) => Serialized::DateMarker(*milliseconds),
        SerializeInput::Buffer(bytes) => Serialized::BufferMarker(bytes.clone()),
        SerializeInput::Bytes(bytes) => Serialized::BytesMarker(bytes.clone()),
        SerializeInput::ObjectKeys(keys)
            if keys.len() == 1 && MARKERS.contains(&keys[0].as_str()) =>
        {
            Serialized::ObjectMarker
        }
        _ => Serialized::PassThrough,
    }
}

fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value > 0.0 {
        "Infinity".to_string()
    } else {
        "-Infinity".to_string()
    }
}

/// A parsed JSON value, reduced to what the reviver inspects.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<ParsedValue>),
    Object(Vec<(String, ParsedValue)>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Deserialized {
    /// Keep the parsed value as-is.
    PassThrough,
    Date(f64),
    Number(f64),
    Buffer(Vec<u8>),
    Bytes(Vec<u8>),
    /// Entries for `Object.fromEntries`.
    Object(Vec<(String, ParsedValue)>),
}

/// `new Uint8Array(array)`: each entry truncates toward zero and
/// wraps modulo 256; non-numbers and `NaN` become 0.
fn to_bytes(items: &[ParsedValue]) -> Vec<u8> {
    items
        .iter()
        .map(|item| match item {
            ParsedValue::Number(value) if value.is_finite() => {
                value.trunc().rem_euclid(256.0) as u8
            }
            _ => 0,
        })
        .collect()
}

/// JavaScript `Number(string)` for the `$number` payloads the writer
/// produces (`Infinity`, `-Infinity`, `NaN`), plus plain numerals.
fn js_parse_number(text: &str) -> f64 {
    let trimmed = text.trim();
    match trimmed {
        "" => 0.0,
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        "NaN" => f64::NAN,
        _ => trimmed.parse().unwrap_or(f64::NAN),
    }
}

/// The reviver decision for one parsed value: only a single-key
/// object whose payload has the marker's expected type unwraps;
/// anything else (extra keys, wrong payload type, unknown `$` key)
/// passes through untouched.
pub fn deserialize_decision(value: &ParsedValue) -> Deserialized {
    let ParsedValue::Object(entries) = value else {
        return Deserialized::PassThrough;
    };
    if entries.len() != 1 {
        return Deserialized::PassThrough;
    }
    let (key, payload) = &entries[0];
    match (key.as_str(), payload) {
        ("$date", ParsedValue::Number(milliseconds)) => Deserialized::Date(*milliseconds),
        ("$number", ParsedValue::String(text)) => Deserialized::Number(js_parse_number(text)),
        ("$buffer", ParsedValue::Array(items)) => Deserialized::Buffer(to_bytes(items)),
        ("$bytes", ParsedValue::Array(items)) => Deserialized::Bytes(to_bytes(items)),
        ("$object", ParsedValue::Array(items)) => {
            let entries = items
                .iter()
                .filter_map(|item| match item {
                    ParsedValue::Array(pair) if pair.len() >= 2 => {
                        let key = match &pair[0] {
                            ParsedValue::String(text) => text.clone(),
                            ParsedValue::Number(number) => format!("{number}"),
                            _ => return None,
                        };
                        Some((key, pair[1].clone()))
                    }
                    _ => None,
                })
                .collect();
            Deserialized::Object(entries)
        }
        _ => Deserialized::PassThrough,
    }
}

/// `Object.fromEntries` over `$object` entries: a repeated key keeps
/// its first position and its last value.
pub fn object_from_entries(entries: Vec<(String, ParsedValue)>) -> Vec<(String, ParsedValue)> {
    let mut object: Vec<(String, ParsedValue)> = Vec::new();
    for (key, value) in entries {
        if let Some(existing) = object.iter_mut().find(|(stored, _)| *stored == key) {
            existing.1 = value;
        } else {
            object.push((key, value));
        }
    }
    object
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_escape_everything_but_safe_characters() {
        assert_eq!(database_file_name("library"), "indexeddb-library.json");
        assert_eq!(database_file_name("a_b"), "indexeddb-a_5Fb.json");
        assert_eq!(database_file_name("a/b c"), "indexeddb-a_2Fb_20c.json");
        assert_eq!(database_file_name("a.b-c"), "indexeddb-a.b-c.json");
        assert_eq!(
            database_file_name("!'()*~"),
            "indexeddb-_21_27_28_29_2A_7E.json"
        );
        // Non-ASCII encodes as UTF-8 bytes.
        assert_eq!(database_file_name("é"), "indexeddb-_C3_A9.json");
        assert_eq!(database_file_name(""), "indexeddb-.json");
    }

    #[test]
    fn distinct_names_never_share_a_file() {
        // The literal escape-looking name and the escaped name differ.
        assert_ne!(database_file_name("a_b"), database_file_name("a_5Fb"));
        assert_ne!(database_file_name("a/b"), database_file_name("a_2Fb"));
    }

    #[test]
    fn serialize_wraps_only_what_json_loses() {
        assert_eq!(
            serialize_decision(&SerializeInput::Number(1.5)),
            Serialized::PassThrough
        );
        assert_eq!(
            serialize_decision(&SerializeInput::Number(f64::INFINITY)),
            Serialized::NumberMarker("Infinity".into())
        );
        assert_eq!(
            serialize_decision(&SerializeInput::Number(f64::NAN)),
            Serialized::NumberMarker("NaN".into())
        );
        assert_eq!(
            serialize_decision(&SerializeInput::Date(42.0)),
            Serialized::DateMarker(42.0)
        );
        assert_eq!(
            serialize_decision(&SerializeInput::Bytes(vec![1, 2])),
            Serialized::BytesMarker(vec![1, 2])
        );
        assert_eq!(
            serialize_decision(&SerializeInput::Other),
            Serialized::PassThrough
        );
    }

    #[test]
    fn marker_shaped_user_objects_wrap_as_object() {
        for marker in MARKERS {
            assert_eq!(
                serialize_decision(&SerializeInput::ObjectKeys(vec![marker.into()])),
                Serialized::ObjectMarker
            );
        }
        assert_eq!(
            serialize_decision(&SerializeInput::ObjectKeys(vec![
                "$date".into(),
                "x".into()
            ])),
            Serialized::PassThrough
        );
        assert_eq!(
            serialize_decision(&SerializeInput::ObjectKeys(vec!["name".into()])),
            Serialized::PassThrough
        );
    }

    fn object(entries: Vec<(&str, ParsedValue)>) -> ParsedValue {
        ParsedValue::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    #[test]
    fn deserialize_unwraps_typed_markers() {
        assert_eq!(
            deserialize_decision(&object(vec![("$date", ParsedValue::Number(42.0))])),
            Deserialized::Date(42.0)
        );
        assert_eq!(
            deserialize_decision(&object(vec![(
                "$number",
                ParsedValue::String("-Infinity".into())
            )])),
            Deserialized::Number(f64::NEG_INFINITY)
        );
        assert_eq!(
            deserialize_decision(&object(vec![(
                "$bytes",
                ParsedValue::Array(vec![
                    ParsedValue::Number(300.9),
                    ParsedValue::Number(-1.0),
                    ParsedValue::String("x".into()),
                ])
            )])),
            Deserialized::Bytes(vec![44, 255, 0])
        );
    }

    #[test]
    fn deserialize_passes_through_lookalikes() {
        // Wrong payload type, extra keys, unknown marker, non-object.
        assert_eq!(
            deserialize_decision(&object(vec![("$date", ParsedValue::String("42".into()))])),
            Deserialized::PassThrough
        );
        assert_eq!(
            deserialize_decision(&object(vec![
                ("$date", ParsedValue::Number(1.0)),
                ("x", ParsedValue::Null),
            ])),
            Deserialized::PassThrough
        );
        assert_eq!(
            deserialize_decision(&object(vec![("$unknown", ParsedValue::Number(1.0))])),
            Deserialized::PassThrough
        );
        assert_eq!(
            deserialize_decision(&ParsedValue::Array(vec![])),
            Deserialized::PassThrough
        );
    }

    #[test]
    fn object_marker_restores_entries_with_last_value_winning() {
        let parsed = object(vec![(
            "$object",
            ParsedValue::Array(vec![
                ParsedValue::Array(vec![
                    ParsedValue::String("$date".into()),
                    ParsedValue::String("not a date".into()),
                ]),
                ParsedValue::Array(vec![
                    ParsedValue::String("a".into()),
                    ParsedValue::Number(1.0),
                ]),
                ParsedValue::Array(vec![
                    ParsedValue::String("a".into()),
                    ParsedValue::Number(2.0),
                ]),
            ]),
        )]);
        match deserialize_decision(&parsed) {
            Deserialized::Object(entries) => {
                assert_eq!(
                    object_from_entries(entries),
                    vec![
                        (
                            "$date".to_string(),
                            ParsedValue::String("not a date".into())
                        ),
                        ("a".to_string(), ParsedValue::Number(2.0)),
                    ]
                );
            }
            other => panic!("expected object, got {other:?}"),
        }
    }
}
