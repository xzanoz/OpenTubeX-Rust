//! Port of `src/datastores/legacyLines.js`.
//!
//! No imports in JavaScript either: Capacitor's NeDB storage adapter
//! uses this, and NeDB loads that adapter. `raw` is the datafile text,
//! `None` for a JavaScript `null` or `undefined`. A line counts as a
//! document of one of `ids` only when it parses as JSON whose top-level
//! `_id` is that string, as `JSON.parse(line)._id` decides in
//! JavaScript; lines that do not parse stay, for NeDB to decide what
//! to make of them. There is no direct JavaScript unit test for this
//! module; the tests below are written from the branches of the source.

/// The lines of a NeDB datafile without the given documents, including
/// their earlier versions and deletions, or `None` when it has none of
/// them.
pub fn legacy_lines_without(raw: Option<&str>, ids: &[&str]) -> Option<Vec<String>> {
    let lines: Vec<&str> = raw
        .unwrap_or("")
        .split('\n')
        .filter(|line| !line.is_empty())
        .collect();
    let kept: Vec<String> = lines
        .iter()
        .filter(|line| match document_id(line) {
            Some(id) => !ids.contains(&id.as_str()),
            None => true,
        })
        .map(|line| (*line).to_owned())
        .collect();
    if kept.len() == lines.len() {
        None
    } else {
        Some(kept)
    }
}

/// The top-level `_id` string of a JSON line, or `None` when the line
/// does not parse, is not an object, or its `_id` is not a string that
/// a Rust `&str` ID could equal (a lone surrogate escape, for one).
fn document_id(line: &str) -> Option<String> {
    let mut parser = Parser {
        bytes: line.as_bytes(),
        pos: 0,
    };
    parser.skip_whitespace();
    let id = if parser.peek() == Some(b'{') {
        parser.parse_object(true, 0).ok()?
    } else {
        parser.parse_value(0).ok()?;
        None
    };
    parser.skip_whitespace();
    if parser.pos == parser.bytes.len() {
        id
    } else {
        None
    }
}

/// How deep nested JSON may go before a line counts as unparseable and
/// stays. JavaScript engines also give up on deeply nested input, at a
/// depth that varies by engine.
const MAX_DEPTH: usize = 512;

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), ()> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(())
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<(), ()> {
        if depth > MAX_DEPTH {
            return Err(());
        }
        self.skip_whitespace();
        match self.peek().ok_or(())? {
            b'{' => self.parse_object(false, depth).map(|_| ()),
            b'[' => self.parse_array(depth),
            b'"' => self.parse_string().map(|_| ()),
            b't' => self.parse_literal("true"),
            b'f' => self.parse_literal("false"),
            b'n' => self.parse_literal("null"),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(()),
        }
    }

    fn parse_literal(&mut self, literal: &str) -> Result<(), ()> {
        if self.bytes[self.pos..].starts_with(literal.as_bytes()) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(())
        }
    }

    fn parse_number(&mut self) -> Result<(), ()> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek().ok_or(())? {
            b'0' => self.pos += 1,
            b'1'..=b'9' => self.skip_digits(),
            _ => return Err(()),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(());
            }
            self.skip_digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(());
            }
            self.skip_digits();
        }
        Ok(())
    }

    fn skip_digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<(), ()> {
        self.expect(b'[')?;
        self.skip_whitespace();
        if self.expect(b']').is_ok() {
            return Ok(());
        }
        loop {
            self.parse_value(depth + 1)?;
            self.skip_whitespace();
            if self.expect(b',').is_ok() {
                continue;
            }
            return self.expect(b']');
        }
    }

    /// Parses an object. With `capture`, returns its last `_id` value
    /// when that value is an exact string, as `JSON.parse` keeps the
    /// last of duplicate keys.
    fn parse_object(&mut self, capture: bool, depth: usize) -> Result<Option<String>, ()> {
        self.expect(b'{')?;
        let mut id = None;
        self.skip_whitespace();
        if self.expect(b'}').is_ok() {
            return Ok(id);
        }
        loop {
            self.skip_whitespace();
            let (key, key_exact) = self.parse_string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            self.skip_whitespace();
            if capture && key_exact && key == "_id" {
                id = if self.peek() == Some(b'"') {
                    let (value, exact) = self.parse_string()?;
                    exact.then_some(value)
                } else {
                    self.parse_value(depth + 1)?;
                    None
                };
            } else {
                self.parse_value(depth + 1)?;
            }
            self.skip_whitespace();
            if self.expect(b',').is_ok() {
                continue;
            }
            self.expect(b'}')?;
            return Ok(id);
        }
    }

    /// Parses a string, returning its text and whether the text is
    /// exact. A lone surrogate escape has no Rust `char`, so it becomes
    /// the replacement character and marks the text inexact: it can
    /// never equal an ID or the `_id` key.
    fn parse_string(&mut self) -> Result<(String, bool), ()> {
        self.expect(b'"')?;
        let mut text = String::new();
        let mut exact = true;
        loop {
            let byte = self.peek().ok_or(())?;
            self.pos += 1;
            match byte {
                b'"' => return Ok((text, exact)),
                b'\\' => {
                    let escape = self.peek().ok_or(())?;
                    self.pos += 1;
                    match escape {
                        b'"' => text.push('"'),
                        b'\\' => text.push('\\'),
                        b'/' => text.push('/'),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => {
                            let unit = self.parse_hex4()?;
                            match unit {
                                0xd800..=0xdbff => {
                                    // A high surrogate pairs with a
                                    // following low surrogate escape.
                                    let saved = self.pos;
                                    let low = if self.bytes[self.pos..].starts_with(b"\\u") {
                                        self.pos += 2;
                                        self.parse_hex4().ok()
                                    } else {
                                        None
                                    };
                                    match low {
                                        Some(low @ 0xdc00..=0xdfff) => {
                                            let code =
                                                0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00);
                                            text.push(char::from_u32(code).ok_or(())?);
                                        }
                                        _ => {
                                            self.pos = saved;
                                            exact = false;
                                            text.push('\u{fffd}');
                                        }
                                    }
                                }
                                0xdc00..=0xdfff => {
                                    exact = false;
                                    text.push('\u{fffd}');
                                }
                                _ => text.push(char::from_u32(unit).ok_or(())?),
                            }
                        }
                        _ => return Err(()),
                    }
                }
                0x00..=0x1f => return Err(()),
                _ => {
                    // Copy the whole UTF-8 character; the input is a
                    // `&str`, so its bytes are already valid.
                    let start = self.pos - 1;
                    let width = utf8_width(byte);
                    let end = start + width;
                    let slice = self.bytes.get(start..end).ok_or(())?;
                    text.push_str(std::str::from_utf8(slice).map_err(|_| ())?);
                    self.pos = end;
                }
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u32, ()> {
        let mut value = 0u32;
        for _ in 0..4 {
            let digit = (self.peek().ok_or(())? as char).to_digit(16).ok_or(())?;
            value = value * 16 + digit;
            self.pos += 1;
        }
        Ok(value)
    }
}

fn utf8_width(first: u8) -> usize {
    match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_documents_means_no_rewrite() {
        assert_eq!(legacy_lines_without(None, &["a"]), None);
        assert_eq!(legacy_lines_without(Some(""), &["a"]), None);
        assert_eq!(legacy_lines_without(Some("\n\n"), &["a"]), None);
        let raw = "{\"_id\":\"b\",\"value\":1}\n{\"_id\":\"c\"}\n";
        assert_eq!(legacy_lines_without(Some(raw), &["a"]), None);
        assert_eq!(legacy_lines_without(Some(raw), &[]), None);
    }

    #[test]
    fn every_version_and_deletion_of_a_document_goes() {
        let raw = concat!(
            "{\"_id\":\"a\",\"value\":1}\n",
            "{\"_id\":\"b\",\"value\":2}\n",
            "\n",
            "{\"_id\":\"a\",\"value\":3}\n",
            "{\"_id\":\"a\",\"$$deleted\":true}\n",
        );
        assert_eq!(
            legacy_lines_without(Some(raw), &["a"]),
            Some(vec!["{\"_id\":\"b\",\"value\":2}".to_owned()])
        );
        assert_eq!(legacy_lines_without(Some(raw), &["a", "b"]), Some(vec![]));
    }

    #[test]
    fn lines_that_do_not_parse_stay_for_nedb() {
        let raw = concat!(
            "not json {\"_id\":\"a\"}\n",
            "{\"_id\":\"a\",}\n",
            "{\"_id\":\"a\"} trailing\n",
            "{\"_id\":\"a\"}\n",
        );
        assert_eq!(
            legacy_lines_without(Some(raw), &["a"]),
            Some(vec![
                "not json {\"_id\":\"a\"}".to_owned(),
                "{\"_id\":\"a\",}".to_owned(),
                "{\"_id\":\"a\"} trailing".to_owned(),
            ])
        );
    }

    #[test]
    fn only_a_top_level_string_id_counts() {
        let raw = concat!(
            "{\"nested\":{\"_id\":\"a\"}}\n",
            "{\"_id\":42}\n",
            "{\"_id\":null}\n",
            "[{\"_id\":\"a\"}]\n",
            "\"a\"\n",
            "{\"_id\":\"a\"}\n",
        );
        let kept = legacy_lines_without(Some(raw), &["a"]).unwrap();
        assert_eq!(kept.len(), 5);
        assert!(!kept.iter().any(|line| line == "{\"_id\":\"a\"}"));
    }

    #[test]
    fn escaped_keys_and_values_and_duplicate_keys_follow_json_parse() {
        // The escaped key below is `_id`, and the last duplicate key wins.
        let raw = concat!(
            "{\"\\u005fid\":\"a\"}\n",
            "{\"_id\":\"\\u0061\"}\n",
            "{\"_id\":\"b\",\"_id\":\"a\"}\n",
            "{\"_id\":\"a\",\"_id\":\"b\"}\n",
        );
        assert_eq!(
            legacy_lines_without(Some(raw), &["a"]),
            Some(vec!["{\"_id\":\"a\",\"_id\":\"b\"}".to_owned()])
        );
    }

    #[test]
    fn whitespace_and_crlf_lines_keep_their_text() {
        let raw = " { \"_id\" : \"b\" } \r\n{\"_id\":\"a\"}\r\n";
        assert_eq!(
            legacy_lines_without(Some(raw), &["a"]),
            Some(vec![" { \"_id\" : \"b\" } \r".to_owned()])
        );
    }
}
