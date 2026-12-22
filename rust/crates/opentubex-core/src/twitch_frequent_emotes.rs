//! Port of `src/renderer/views/ExternalMedia/twitchFrequentEmotes.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source functions.
//!
//! The emotes the user sends most, by name, which the picker and
//! suggestions show first. The caller owns `localStorage` under
//! [`STORAGE_KEY`] and the `storage` event: it reads the stored value
//! into [`FrequentTwitchEmotes::from_stored`], writes back what
//! [`FrequentTwitchEmotes::record_uses`] returns, and drops its copy
//! when another window writes (the source re-reads before recording
//! for the same reason). The current time arrives as `now_ms`, the
//! source's `Date.now()`.

use std::cmp::Ordering;

/// The `localStorage` key the uses are stored under.
pub const STORAGE_KEY: &str = "opentubex-twitch-frequent-emotes";

const MAX_REMEMBERED: usize = 60;
/// `Number.MAX_SAFE_INTEGER`, the largest count the source accepts back.
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// How often and how recently one emote was sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwitchEmoteUse {
    pub count: i64,
    pub last: f64,
}

/// The remembered emote uses, in the source map's insertion order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrequentTwitchEmotes {
    uses: Vec<(String, TwitchEmoteUse)>,
}

/// Most used first, then most recently used; a tie keeps the order the
/// entries already have, as the source's stable sort does.
fn by_use(a: &TwitchEmoteUse, b: &TwitchEmoteUse) -> Ordering {
    b.count
        .cmp(&a.count)
        .then_with(|| b.last.partial_cmp(&a.last).unwrap_or(Ordering::Equal))
}

impl FrequentTwitchEmotes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the stored value: a JSON array of `[name, count, last]`
    /// entries. Unreadable or malformed entries are skipped, and an
    /// unreadable value starts over, as in the source.
    pub fn from_stored(stored: Option<&str>) -> Self {
        let mut emotes = Self::new();
        let Some(Json::Array(entries)) = stored.and_then(parse_json) else {
            return emotes;
        };
        for entry in entries {
            let Json::Array(fields) = entry else {
                continue;
            };
            let (Some(Json::String(name)), Some(Json::Number(count)), Some(Json::Number(last))) =
                (fields.first(), fields.get(1), fields.get(2))
            else {
                continue;
            };
            if count.fract() != 0.0 || count.abs() > MAX_SAFE_INTEGER || !last.is_finite() {
                continue;
            }
            emotes.set(
                name.clone(),
                TwitchEmoteUse {
                    count: *count as i64,
                    last: *last,
                },
            );
        }
        emotes
    }

    fn set(&mut self, name: String, emote_use: TwitchEmoteUse) {
        match self.uses.iter_mut().find(|(existing, _)| *existing == name) {
            Some((_, existing)) => *existing = emote_use,
            None => self.uses.push((name, emote_use)),
        }
    }

    /// Records the emotes of a message the user sent, each name once,
    /// and returns the value to store, or `None` when there is nothing
    /// to record. The least used are forgotten past
    /// [`MAX_REMEMBERED`], but not the ones just sent, which could
    /// otherwise never count up.
    pub fn record_uses(&mut self, names: &[&str], now_ms: f64) -> Option<String> {
        if names.is_empty() {
            return None;
        }
        let mut sent: Vec<&str> = Vec::new();
        for name in names {
            if !sent.contains(name) {
                sent.push(name);
            }
        }
        for name in &sent {
            let count = self
                .uses
                .iter()
                .find(|(existing, _)| existing == name)
                .map_or(0, |(_, emote_use)| emote_use.count);
            self.set(
                name.to_string(),
                TwitchEmoteUse {
                    count: count + 1,
                    last: now_ms,
                },
            );
        }
        let mut others: Vec<(String, TwitchEmoteUse)> = self
            .uses
            .iter()
            .filter(|(name, _)| !sent.contains(&name.as_str()))
            .cloned()
            .collect();
        others.sort_by(|(_, a), (_, b)| by_use(a, b));
        let mut kept: Vec<(String, TwitchEmoteUse)> = self
            .uses
            .iter()
            .filter(|(name, _)| sent.contains(&name.as_str()))
            .cloned()
            .chain(others)
            .take(MAX_REMEMBERED)
            .collect();
        kept.sort_by(|(_, a), (_, b)| by_use(a, b));
        self.uses = kept;
        Some(self.to_stored())
    }

    /// The names of the emotes the user sends most, most used first.
    pub fn frequent_emotes(&self) -> Vec<&str> {
        let mut sorted: Vec<&(String, TwitchEmoteUse)> = self.uses.iter().collect();
        sorted.sort_by(|(_, a), (_, b)| by_use(a, b));
        sorted.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// The stored form, `[[name, count, last], ...]`, as the source's
    /// `JSON.stringify` writes it.
    fn to_stored(&self) -> String {
        let mut stored = String::from("[");
        for (index, (name, emote_use)) in self.uses.iter().enumerate() {
            if index > 0 {
                stored.push(',');
            }
            stored.push('[');
            write_json_string(&mut stored, name);
            stored.push_str(&format!(
                ",{},{}]",
                emote_use.count,
                format_number(emote_use.last)
            ));
        }
        stored.push(']');
        stored
    }
}

/// A JSON number as `JSON.stringify` writes it, for the finite values
/// stored here. Very large magnitudes keep Rust's plain form where
/// JavaScript would switch to exponent notation.
fn format_number(value: f64) -> String {
    if value == 0.0 {
        // JSON.stringify(-0) is "0".
        "0".to_string()
    } else {
        format!("{value}")
    }
}

fn write_json_string(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The JSON values the stored form can hold. Objects are validated but
/// their contents are not kept, as the source only reads arrays.
#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool,
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object,
}

fn parse_json(text: &str) -> Option<Json> {
    let mut parser = JsonParser {
        bytes: text.as_bytes(),
        index: 0,
    };
    let value = parser.value()?;
    parser.whitespace();
    (parser.index == parser.bytes.len()).then_some(value)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl JsonParser<'_> {
    fn whitespace(&mut self) {
        while matches!(
            self.bytes.get(self.index),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.index += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.whitespace();
        self.bytes.get(self.index).copied()
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        if self.peek() == Some(byte) {
            self.index += 1;
            Some(())
        } else {
            None
        }
    }

    fn literal(&mut self, literal: &str) -> Option<()> {
        if self.bytes[self.index..].starts_with(literal.as_bytes()) {
            self.index += literal.len();
            Some(())
        } else {
            None
        }
    }

    fn value(&mut self) -> Option<Json> {
        match self.peek()? {
            b'n' => self.literal("null").map(|()| Json::Null),
            b't' => self.literal("true").map(|()| Json::Bool),
            b'f' => self.literal("false").map(|()| Json::Bool),
            b'"' => self.string().map(Json::String),
            b'[' => {
                self.index += 1;
                let mut items = Vec::new();
                if self.expect(b']').is_some() {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    if self.expect(b']').is_some() {
                        return Some(Json::Array(items));
                    }
                    self.expect(b',')?;
                }
            }
            b'{' => {
                self.index += 1;
                if self.expect(b'}').is_some() {
                    return Some(Json::Object);
                }
                loop {
                    self.string()?;
                    self.expect(b':')?;
                    self.value()?;
                    if self.expect(b'}').is_some() {
                        return Some(Json::Object);
                    }
                    self.expect(b',')?;
                }
            }
            _ => self.number().map(Json::Number),
        }
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.index;
        if self.bytes.get(self.index) == Some(&b'-') {
            self.index += 1;
        }
        match self.bytes.get(self.index) {
            Some(b'0') => self.index += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.bytes.get(self.index), Some(b'0'..=b'9')) {
                    self.index += 1;
                }
            }
            _ => return None,
        }
        if self.bytes.get(self.index) == Some(&b'.') {
            self.index += 1;
            if !matches!(self.bytes.get(self.index), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.bytes.get(self.index), Some(b'0'..=b'9')) {
                self.index += 1;
            }
        }
        if matches!(self.bytes.get(self.index), Some(b'e' | b'E')) {
            self.index += 1;
            if matches!(self.bytes.get(self.index), Some(b'+' | b'-')) {
                self.index += 1;
            }
            if !matches!(self.bytes.get(self.index), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.bytes.get(self.index), Some(b'0'..=b'9')) {
                self.index += 1;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.index])
            .ok()?
            .parse()
            .ok()
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut value = String::new();
        loop {
            let byte = *self.bytes.get(self.index)?;
            self.index += 1;
            match byte {
                b'"' => return Some(value),
                b'\\' => {
                    let escape = *self.bytes.get(self.index)?;
                    self.index += 1;
                    match escape {
                        b'"' => value.push('"'),
                        b'\\' => value.push('\\'),
                        b'/' => value.push('/'),
                        b'b' => value.push('\u{8}'),
                        b'f' => value.push('\u{c}'),
                        b'n' => value.push('\n'),
                        b'r' => value.push('\r'),
                        b't' => value.push('\t'),
                        b'u' => value.push(self.unicode_escape()?),
                        _ => return None,
                    }
                }
                0x00..=0x1f => return None,
                _ => {
                    // Copy the whole UTF-8 sequence; the input is a
                    // &str, so its sequences are valid.
                    let rest = std::str::from_utf8(&self.bytes[self.index - 1..]).ok()?;
                    let c = rest.chars().next()?;
                    value.push(c);
                    self.index += c.len_utf8() - 1;
                }
            }
        }
    }

    fn unicode_escape(&mut self) -> Option<char> {
        let hex = |parser: &mut Self| -> Option<u32> {
            let digits = parser.bytes.get(parser.index..parser.index + 4)?;
            let text = std::str::from_utf8(digits).ok()?;
            parser.index += 4;
            u32::from_str_radix(text, 16).ok()
        };
        let first = hex(self)?;
        if (0xd800..0xdc00).contains(&first) {
            // A high surrogate pairs with a following \uXXXX low one;
            // unpaired, JSON.parse keeps it, Rust cannot, so it
            // becomes the replacement character.
            let saved = self.index;
            if self.bytes[self.index..].starts_with(b"\\u") {
                self.index += 2;
                if let Some(second) = hex(self) {
                    if (0xdc00..0xe000).contains(&second) {
                        return char::from_u32(
                            0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00),
                        );
                    }
                }
            }
            self.index = saved;
            return Some('\u{fffd}');
        }
        Some(char::from_u32(first).unwrap_or('\u{fffd}'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_entries_are_read_back_most_used_first() {
        let emotes =
            FrequentTwitchEmotes::from_stored(Some(r#"[["Kappa",2,100],["PogChamp",5,50]]"#));
        assert_eq!(emotes.frequent_emotes(), ["PogChamp", "Kappa"]);
    }

    #[test]
    fn equal_counts_order_by_most_recent() {
        let emotes = FrequentTwitchEmotes::from_stored(Some(r#"[["old",3,100],["new",3,200]]"#));
        assert_eq!(emotes.frequent_emotes(), ["new", "old"]);
    }

    #[test]
    fn unreadable_stored_values_start_over() {
        for stored in [None, Some(""), Some("not json"), Some("{}"), Some("42")] {
            assert!(FrequentTwitchEmotes::from_stored(stored)
                .frequent_emotes()
                .is_empty());
        }
    }

    #[test]
    fn malformed_entries_are_skipped() {
        let emotes = FrequentTwitchEmotes::from_stored(Some(
            r#"[["ok",1,10],[42,1,10],["frac",1.5,10],["huge",9007199254740993,10],["short",1],"nope",null]"#,
        ));
        assert_eq!(emotes.frequent_emotes(), ["ok"]);
    }

    #[test]
    fn a_repeated_stored_name_keeps_the_last_entry() {
        let emotes = FrequentTwitchEmotes::from_stored(Some(r#"[["Kappa",1,10],["Kappa",4,20]]"#));
        assert_eq!(emotes.frequent_emotes(), ["Kappa"]);
        let mut emotes = emotes;
        assert_eq!(
            emotes.record_uses(&["Kappa"], 30.0).as_deref(),
            Some(r#"[["Kappa",5,30]]"#)
        );
    }

    #[test]
    fn recording_counts_each_name_once_per_message() {
        let mut emotes = FrequentTwitchEmotes::new();
        let stored = emotes.record_uses(&["Kappa", "Kappa", "PogChamp"], 100.0);
        assert_eq!(
            stored.as_deref(),
            Some(r#"[["Kappa",1,100],["PogChamp",1,100]]"#)
        );
        let stored = emotes.record_uses(&["PogChamp"], 200.0);
        assert_eq!(
            stored.as_deref(),
            Some(r#"[["PogChamp",2,200],["Kappa",1,100]]"#)
        );
        assert_eq!(emotes.frequent_emotes(), ["PogChamp", "Kappa"]);
    }

    #[test]
    fn recording_nothing_stores_nothing() {
        let mut emotes = FrequentTwitchEmotes::new();
        assert_eq!(emotes.record_uses(&[], 100.0), None);
    }

    #[test]
    fn the_least_used_are_forgotten_but_not_the_just_sent() {
        let stored = (0..60)
            .map(|index| format!(r#"["e{index}",{},{}]"#, 60 - index, index))
            .collect::<Vec<_>>()
            .join(",");
        let mut emotes = FrequentTwitchEmotes::from_stored(Some(&format!("[{stored}]")));
        emotes.record_uses(&["new"], 1000.0);
        let frequent = emotes.frequent_emotes();
        assert_eq!(frequent.len(), 60);
        assert!(frequent.contains(&"new"));
        assert!(!frequent.contains(&"e59"));
    }

    #[test]
    fn names_round_trip_through_the_stored_form() {
        let mut emotes = FrequentTwitchEmotes::new();
        let stored = emotes
            .record_uses(&["a\"b\\c\nd"], 1.5)
            .expect("stored value");
        assert_eq!(stored, r#"[["a\"b\\c\nd",1,1.5]]"#);
        let read_back = FrequentTwitchEmotes::from_stored(Some(&stored));
        assert_eq!(read_back.frequent_emotes(), ["a\"b\\c\nd"]);
    }
}
