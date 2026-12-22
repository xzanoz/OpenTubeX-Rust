//! AI slop channel lists, ported from `src/renderer/helpers/aiSlopList.js`.
//! The unit tests below mirror `tests/unit/ai-slop-list.test.mjs`.
//!
//! Community lists of AI slop channels: https://github.com/Override92/AiSList
//! They are licensed CC BY-NC 4.0, so they are downloaded at runtime
//! instead of being bundled. The caller owns fetch and local storage: it
//! removes [`LEGACY_CACHE_KEY`], reads [`CACHE_KEY`] and hands the raw
//! value to [`decode_cached_ai_slop_list`], and writes
//! [`encode_cached_ai_slop_list`]'s output back.

use std::collections::HashSet;

pub const AI_SLOP_LIST_BLOCKED_URL: &str =
    "https://raw.githubusercontent.com/Override92/AiSList/main/AiSList/aislist_blocklist_channelids.txt";
pub const AI_SLOP_LIST_WARNED_URL: &str =
    "https://raw.githubusercontent.com/Override92/AiSList/main/AiSList/aislist_warnlist_channelids.txt";
pub const AI_SLOP_LIST_MAX_AGE_MS: u64 = 24 * 60 * 60 * 1000;
pub const CACHE_KEY: &str = "aiSlopChannelIds";
/// Earlier versions cached the lists of channel handles.
pub const LEGACY_CACHE_KEY: &str = "aiSlopList";

fn is_channel_id(line: &str) -> bool {
    // /^UC[\w-]{22}$/
    line.len() == 24
        && line.starts_with("UC")
        && line[2..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Channel IDs from a downloaded list; comments, handles and invalid
/// lines are skipped.
pub fn parse_ai_slop_list(text: &str) -> Vec<String> {
    text.split('\n')
        .map(str::trim)
        .filter(|line| is_channel_id(line))
        .map(str::to_string)
        .collect()
}

/// Collaboration videos match when any of their channels is on the list.
pub fn is_on_ai_slop_list(
    entries: &HashSet<String>,
    author_id: Option<&str>,
    collaborator_ids: &[&str],
) -> bool {
    if entries.is_empty() {
        return false;
    }
    author_id.is_some_and(|id| entries.contains(id))
        || collaborator_ids.iter().any(|id| entries.contains(*id))
}

#[derive(Debug, Clone, PartialEq)]
pub struct CachedAiSlopList {
    pub fetched_at: f64,
    pub blocked: Vec<String>,
    pub warned: Vec<String>,
}

fn split_cached(value: &str) -> Vec<String> {
    if value.is_empty() {
        Vec::new()
    } else {
        value.split('\n').map(str::to_string).collect()
    }
}

/// The cached lists, or `None` for a missing or malformed cache. Only
/// the shape `saveCachedAiSlopList` writes is accepted:
/// `{"fetchedAt":number,"blocked":string,"warned":string}`.
pub fn decode_cached_ai_slop_list(cached: Option<&str>) -> Option<CachedAiSlopList> {
    let mut parser = JsonParser {
        bytes: cached?.as_bytes(),
        pos: 0,
    };
    let mut fetched_at = None;
    let mut blocked = None;
    let mut warned = None;
    parser.expect(b'{')?;
    loop {
        parser.skip_ws();
        if parser.expect(b'}').is_some() {
            break;
        }
        let key = parser.string()?;
        parser.expect(b':')?;
        match key.as_str() {
            "fetchedAt" => fetched_at = Some(parser.number()?),
            "blocked" => blocked = Some(parser.string()?),
            "warned" => warned = Some(parser.string()?),
            _ => parser.skip_value()?,
        }
        parser.skip_ws();
        if parser.expect(b',').is_none() {
            parser.expect(b'}')?;
            break;
        }
    }
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return None;
    }
    Some(CachedAiSlopList {
        fetched_at: fetched_at?,
        blocked: split_cached(&blocked?),
        warned: split_cached(&warned?),
    })
}

fn escape_json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The JSON the caller stores under [`CACHE_KEY`].
pub fn encode_cached_ai_slop_list(lists: &CachedAiSlopList) -> String {
    let mut out = format!("{{\"fetchedAt\":{},\"blocked\":", lists.fetched_at);
    escape_json_string(&lists.blocked.join("\n"), &mut out);
    out.push_str(",\"warned\":");
    escape_json_string(&lists.warned.join("\n"), &mut out);
    out.push('}');
    out
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl JsonParser<'_> {
    fn skip_ws(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&byte) {
            self.pos += 1;
            Some(())
        } else {
            None
        }
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let byte = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match byte {
                b'"' => return Some(out),
                b'\\' => {
                    let esc = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?)
                                .ok()?;
                            let code = u32::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            // Channel IDs are ASCII; a lone surrogate half
                            // makes the cache malformed, as JSON.parse
                            // would keep it but no ID can contain it.
                            out.push(char::from_u32(code)?);
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // Copy the whole UTF-8 sequence.
                    let start = self.pos - 1;
                    let len = if byte < 0x80 {
                        1
                    } else if byte >= 0xF0 {
                        4
                    } else if byte >= 0xE0 {
                        3
                    } else {
                        2
                    };
                    out.push_str(std::str::from_utf8(self.bytes.get(start..start + len)?).ok()?);
                    self.pos = start + len;
                }
            }
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_ws();
        let start = self.pos;
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|b| matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
        {
            self.pos += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse()
            .ok()
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match *self.bytes.get(self.pos)? {
            b'"' => self.string().map(|_| ()),
            b'{' | b'[' => {
                let (open, close) = if self.bytes[self.pos] == b'{' {
                    (b'{', b'}')
                } else {
                    (b'[', b']')
                };
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.expect(close).is_some() {
                        return Some(());
                    }
                    if open == b'{' {
                        self.string()?;
                        self.expect(b':')?;
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if self.expect(b',').is_none() {
                        return self.expect(close);
                    }
                }
            }
            _ => {
                // true, false, null or a number.
                let start = self.pos;
                while self
                    .bytes
                    .get(self.pos)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
                {
                    self.pos += 1;
                }
                (self.pos > start).then_some(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL_ID: &str = "UCabcdefghijklmnopqrstuv";

    #[test]
    fn parses_channel_ids_and_skips_comments_handles_and_invalid_lines() {
        let text = [
            "! Title: AISList - Blocklist (Channel IDs)",
            "! Total Channels: 2",
            "",
            CHANNEL_ID,
            "  UC---VSS6clgbT9mXRPqzzZA  ",
            "@SlopChannel",
            "UCtooShort",
            "not a channel",
        ]
        .join("\r\n");
        assert_eq!(
            parse_ai_slop_list(&text),
            [CHANNEL_ID, "UC---VSS6clgbT9mXRPqzzZA"]
        );
    }

    #[test]
    fn matches_videos_by_exact_channel_id() {
        let entries: HashSet<String> = [CHANNEL_ID.to_string()].into();
        assert!(is_on_ai_slop_list(&entries, Some(CHANNEL_ID), &[]));
        assert!(!is_on_ai_slop_list(
            &entries,
            Some(&CHANNEL_ID.to_lowercase()),
            &[]
        ));
        assert!(!is_on_ai_slop_list(&entries, Some("UCother"), &[]));
        assert!(!is_on_ai_slop_list(&entries, None, &[]));
        assert!(!is_on_ai_slop_list(&HashSet::new(), Some(CHANNEL_ID), &[]));
    }

    #[test]
    fn collaboration_videos_match_when_any_collaborator_is_listed() {
        let entries: HashSet<String> = [CHANNEL_ID.to_string()].into();
        assert!(is_on_ai_slop_list(&entries, None, &["UCmain", CHANNEL_ID]));
        assert!(!is_on_ai_slop_list(&entries, None, &["UCmain", "UCguest"]));
    }

    #[test]
    fn restores_cached_lists_and_ignores_malformed_caches() {
        let lists = CachedAiSlopList {
            fetched_at: 123.0,
            blocked: vec![CHANNEL_ID.into()],
            warned: Vec::new(),
        };
        assert_eq!(
            decode_cached_ai_slop_list(Some(&encode_cached_ai_slop_list(&lists))),
            Some(lists)
        );
        assert_eq!(decode_cached_ai_slop_list(Some("{broken")), None);
        assert_eq!(
            decode_cached_ai_slop_list(Some(
                "{\"fetchedAt\":\"yesterday\",\"blocked\":\"\",\"warned\":\"\"}"
            )),
            None
        );
        assert_eq!(decode_cached_ai_slop_list(None), None);
        // Lists of handles from earlier versions live under the legacy
        // key, which the caller removes; nothing is read from it here.
        assert_eq!(
            decode_cached_ai_slop_list(Some(
                "{\"fetchedAt\":1,\"blocked\":\"@a\\n@b\",\"warned\":\"\"}"
            ))
            .unwrap()
            .blocked,
            ["@a", "@b"]
        );
    }
}
