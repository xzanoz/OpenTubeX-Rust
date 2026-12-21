//! Port of `src/renderer/helpers/line-delimited-json.js`.
//! The unit tests below mirror `tests/unit/line-delimited-json.test.mjs`.
//! Without a JSON dependency, records are the small [`JsonValue`] below and
//! a hand-written parser stands in for `JSON.parse`.

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineError {
    pub row_number: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub records: Vec<JsonValue>,
    pub errors: Vec<LineError>,
}

/// Parses line-delimited JSON without record validation or deduplication.
pub fn parse_line_delimited_json(source: &str) -> Parsed {
    let mut records = Vec::new();
    let mut errors = Vec::new();
    // JS: source.split(/\r?\n/)
    for (index, row) in source.split('\n').enumerate() {
        let row = row.strip_suffix('\r').unwrap_or(row);
        let trimmed = row.trim();
        if trimmed.is_empty() {
            continue;
        }
        match parse_json(trimmed) {
            Ok(value) => records.push(value),
            Err(message) => errors.push(LineError {
                row_number: index + 1,
                message,
            }),
        }
    }
    Parsed { records, errors }
}

fn parse_json(source: &str) -> Result<JsonValue, String> {
    let bytes = source.as_bytes();
    let mut pos = 0;
    let value = value(bytes, &mut pos)?;
    skip_ws(bytes, &mut pos);
    if pos != bytes.len() {
        return Err(format!("Unexpected token at position {pos}"));
    }
    Ok(value)
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while bytes.get(*pos).is_some_and(|b| b.is_ascii_whitespace()) {
        *pos += 1;
    }
}

fn value(bytes: &[u8], pos: &mut usize) -> Result<JsonValue, String> {
    skip_ws(bytes, pos);
    match bytes.get(*pos) {
        Some(b'{') => {
            *pos += 1;
            let mut object = Vec::new();
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b'}') {
                *pos += 1;
                return Ok(JsonValue::Object(object));
            }
            loop {
                skip_ws(bytes, pos);
                let key = match value(bytes, pos)? {
                    JsonValue::String(key) => key,
                    _ => return Err("Object key must be a string".into()),
                };
                skip_ws(bytes, pos);
                expect(bytes, pos, b':')?;
                let member = value(bytes, pos)?;
                object.push((key, member));
                skip_ws(bytes, pos);
                match bytes.get(*pos) {
                    Some(b',') => *pos += 1,
                    Some(b'}') => {
                        *pos += 1;
                        return Ok(JsonValue::Object(object));
                    }
                    _ => return Err("Expected ',' or '}' in object".into()),
                }
            }
        }
        Some(b'[') => {
            *pos += 1;
            let mut array = Vec::new();
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b']') {
                *pos += 1;
                return Ok(JsonValue::Array(array));
            }
            loop {
                array.push(value(bytes, pos)?);
                skip_ws(bytes, pos);
                match bytes.get(*pos) {
                    Some(b',') => *pos += 1,
                    Some(b']') => {
                        *pos += 1;
                        return Ok(JsonValue::Array(array));
                    }
                    _ => return Err("Expected ',' or ']' in array".into()),
                }
            }
        }
        Some(b'"') => Ok(JsonValue::String(string(bytes, pos)?)),
        Some(_) => {
            let rest = &std::str::from_utf8(&bytes[*pos..]).unwrap_or("");
            for (literal, parsed) in [
                ("true", JsonValue::Bool(true)),
                ("false", JsonValue::Bool(false)),
                ("null", JsonValue::Null),
            ] {
                if rest.starts_with(literal) {
                    *pos += literal.len();
                    return Ok(parsed);
                }
            }
            number(bytes, pos)
        }
        None => Err("Unexpected end of JSON input".into()),
    }
}

fn expect(bytes: &[u8], pos: &mut usize, byte: u8) -> Result<(), String> {
    if bytes.get(*pos) == Some(&byte) {
        *pos += 1;
        Ok(())
    } else {
        Err(format!("Expected '{}'", byte as char))
    }
}

fn string(bytes: &[u8], pos: &mut usize) -> Result<String, String> {
    expect(bytes, pos, b'"')?;
    let mut out = String::new();
    loop {
        let byte = *bytes.get(*pos).ok_or("Unterminated string")?;
        *pos += 1;
        match byte {
            b'"' => return Ok(out),
            b'\\' => {
                let escape = *bytes.get(*pos).ok_or("Unterminated escape")?;
                *pos += 1;
                match escape {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let unit = hex4(bytes, pos)?;
                        if (0xD800..0xDC00).contains(&unit)
                            && bytes.get(*pos) == Some(&b'\\')
                            && bytes.get(*pos + 1) == Some(&b'u')
                        {
                            *pos += 2;
                            let low = hex4(bytes, pos)?;
                            let scalar = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                            out.push(char::from_u32(scalar).ok_or("Invalid unicode escape")?);
                        } else {
                            out.push(char::from_u32(unit).ok_or("Invalid unicode escape")?);
                        }
                    }
                    _ => return Err("Invalid escape".into()),
                }
            }
            _ if byte < 0x20 => return Err("Control character in string".into()),
            _ => {
                // Reassemble one UTF-8 scalar from its first byte.
                let start = *pos - 1;
                let width = if byte < 0x80 {
                    1
                } else if byte >> 5 == 0b110 {
                    2
                } else if byte >> 4 == 0b1110 {
                    3
                } else {
                    4
                };
                let end = start + width;
                let text = std::str::from_utf8(bytes.get(start..end).ok_or("Invalid UTF-8")?)
                    .map_err(|_| "Invalid UTF-8")?;
                out.push_str(text);
                *pos = end;
            }
        }
    }
}

fn hex4(bytes: &[u8], pos: &mut usize) -> Result<u32, String> {
    let text = std::str::from_utf8(bytes.get(*pos..*pos + 4).ok_or("Invalid unicode escape")?)
        .map_err(|_| "Invalid unicode escape")?;
    *pos += 4;
    u32::from_str_radix(text, 16).map_err(|_| "Invalid unicode escape".into())
}

fn number(bytes: &[u8], pos: &mut usize) -> Result<JsonValue, String> {
    let start = *pos;
    if bytes.get(*pos) == Some(&b'-') {
        *pos += 1;
    }
    match bytes.get(*pos) {
        Some(b'0') => *pos += 1,
        Some(b'1'..=b'9') => {
            while bytes.get(*pos).is_some_and(|b| b.is_ascii_digit()) {
                *pos += 1;
            }
        }
        _ => return Err("Unexpected token".into()),
    }
    if bytes.get(*pos) == Some(&b'.') {
        *pos += 1;
        if !bytes.get(*pos).is_some_and(|b| b.is_ascii_digit()) {
            return Err("Invalid number".into());
        }
        while bytes.get(*pos).is_some_and(|b| b.is_ascii_digit()) {
            *pos += 1;
        }
    }
    if matches!(bytes.get(*pos), Some(b'e' | b'E')) {
        *pos += 1;
        if matches!(bytes.get(*pos), Some(b'+' | b'-')) {
            *pos += 1;
        }
        if !bytes.get(*pos).is_some_and(|b| b.is_ascii_digit()) {
            return Err("Invalid number".into());
        }
        while bytes.get(*pos).is_some_and(|b| b.is_ascii_digit()) {
            *pos += 1;
        }
    }
    std::str::from_utf8(&bytes[start..*pos])
        .unwrap()
        .parse::<f64>()
        .map(JsonValue::Number)
        .map_err(|_| "Invalid number".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: f64) -> JsonValue {
        JsonValue::Object(vec![("id".into(), JsonValue::Number(value))])
    }

    #[test]
    fn parses_lf_records_with_or_without_a_terminal_newline() {
        let expected = Parsed {
            records: vec![id(1.0), id(2.0)],
            errors: vec![],
        };
        assert_eq!(
            parse_line_delimited_json("{\"id\":1}\n{\"id\":2}"),
            expected
        );
        assert_eq!(
            parse_line_delimited_json("{\"id\":1}\n{\"id\":2}\n"),
            expected
        );
    }

    #[test]
    fn parses_crlf_records_and_ignores_whitespace_only_rows() {
        assert_eq!(
            parse_line_delimited_json("{\"id\":1}\r\n \t \r\n\r\n{\"id\":2}\r\n"),
            Parsed {
                records: vec![id(1.0), id(2.0)],
                errors: vec![]
            }
        );
    }

    #[test]
    fn returns_valid_records_and_a_structured_one_based_error_for_malformed_rows() {
        let result =
            parse_line_delimited_json("{\"id\":1}\r\n \t \r\n\r\n{\"broken\":\r\n{\"id\":2}");
        assert_eq!(result.records, [id(1.0), id(2.0)]);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].row_number, 4);
        assert!(!result.errors[0].message.is_empty());
    }
}
