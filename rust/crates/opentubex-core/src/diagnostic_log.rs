//! Port of `src/diagnosticLog.js` (tested by
//! `tests/unit/diagnostic-log.test.mjs`).
//!
//! Recent console output kept in memory for diagnostic reports. Values are
//! redacted when they are recorded, so private data never sits in the
//! buffer. The caller owns the console itself, the clock, and turning JS
//! values into [`Value`] (container `id`s preserve object identity for
//! circular detection; `total` is the full collection size when only the
//! first items were read). Length limits count Unicode scalar values here
//! where JS counts UTF-16 code units; they agree outside the astral plane.

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

pub const DIAGNOSTIC_LOG_LEVELS: [&str; 5] = ["debug", "log", "info", "warn", "error"];
pub const DIAGNOSTIC_LOG_LIMIT: usize = 500;
pub const DIAGNOSTIC_ENTRY_MAX_LENGTH: usize = 4000;
// Redaction runs on the thread that logged, so it only sees what can be kept
// plus room for redactions that shorten the text.
const REDACTION_INPUT_MAX_LENGTH: usize = DIAGNOSTIC_ENTRY_MAX_LENGTH * 2;
const MAX_DEPTH: usize = 4;
const MAX_ITEMS: usize = 25;
const MAX_STRING_LENGTH: usize = 2000;
const REDACTED: &str = "<redacted>";

/// A JS value as the caller observed it. `total: usize::MAX` means the
/// collection had more items than were read (the JS `Infinity` total).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Undefined,
    Str(String),
    Number(f64),
    Bool(bool),
    BigInt(String),
    Symbol(Option<String>),
    Function(Option<String>),
    Array {
        id: u64,
        items: Vec<Value>,
        total: usize,
    },
    Object {
        id: u64,
        constructor_name: Option<String>,
        entries: Vec<(String, Value)>,
        total: usize,
    },
    Map {
        id: u64,
        entries: Vec<(Value, Value)>,
        total: usize,
    },
    Set {
        id: u64,
        items: Vec<Value>,
        total: usize,
    },
    Error {
        id: u64,
        name: String,
        message: String,
        stack: Option<String>,
        entries: Vec<(String, Value)>,
        total: usize,
        cause: Option<Box<Value>>,
    },
    TypedArray {
        name: String,
        length: usize,
    },
    ArrayBuffer {
        byte_length: usize,
    },
    /// ISO string, or `None` for an invalid date.
    Date(Option<String>),
    RegExp(String),
    Element {
        tag_name: String,
    },
    Blob {
        size: usize,
        content_type: String,
    },
    Unserializable,
}

impl Value {
    fn container_id(&self) -> Option<u64> {
        match self {
            Value::Array { id, .. }
            | Value::Object { id, .. }
            | Value::Map { id, .. }
            | Value::Set { id, .. }
            | Value::Error { id, .. } => Some(*id),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Redaction
// ---------------------------------------------------------------------------

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Applies a scanner left to right like `String.replaceAll` with a regex:
/// at each position the scanner may match `(end, replacement)`; unmatched
/// characters pass through. Scanners see the original text for lookbehind.
fn replace_scan(
    text: &str,
    mut scan: impl FnMut(&[char], usize) -> Option<(usize, String)>,
) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        match scan(&chars, i) {
            Some((end, replacement)) if end > i => {
                out.push_str(&replacement);
                i = end;
            }
            _ => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

fn starts_with_ci(chars: &[char], i: usize, needle: &str) -> bool {
    let needle: Vec<char> = needle.chars().collect();
    i + needle.len() <= chars.len()
        && chars[i..i + needle.len()]
            .iter()
            .zip(&needle)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn slice(chars: &[char], start: usize, end: usize) -> String {
    chars[start..end].iter().collect()
}

const MEDIA_ID_PARENT_SEGMENTS: [&str; 16] = [
    "vi",
    "vi_webp",
    "shorts",
    "embed",
    "live",
    "v",
    "channel",
    "c",
    "user",
    "videos",
    "channels",
    "playlists",
    "comments",
    "captions",
    "storyboards",
    "post",
];

fn is_media_id_parent(segment: &str) -> bool {
    MEDIA_ID_PARENT_SEGMENTS
        .iter()
        .any(|parent| segment.eq_ignore_ascii_case(parent))
}

/// `decodeURIComponent`, or the segment unchanged when it is malformed.
fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
            match (bytes.get(i + 1), bytes.get(i + 2)) {
                (Some(&a), Some(&b)) => match (hex(a), hex(b)) {
                    (Some(a), Some(b)) => {
                        decoded.push(a * 16 + b);
                        i += 3;
                    }
                    _ => return segment.to_string(),
                },
                _ => return segment.to_string(),
            }
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| segment.to_string())
}

fn redact_path(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').collect();
    segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            // Handles can be percent-encoded, like `%40name`.
            let decoded = percent_decode(segment);
            // Long opaque path segments are usually tokens, signatures or
            // session IDs.
            let opaque = segment.chars().count() >= 40
                && segment
                    .chars()
                    .all(|c| is_word(c) || matches!(c, '%' | '=' | '.' | '~' | '-'));
            // Video, channel and playlist IDs and channel handles show what
            // the user watched. Words, even long ones like `performance`,
            // have no digits or capitals.
            let media_id = (decoded.starts_with('@') && decoded.len() > 1)
                || (decoded.chars().count() >= 11
                    && decoded.chars().all(|c| is_word(c) || c == '-')
                    && decoded
                        .chars()
                        .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase()));
            // Segments followed by an ID or name, which can be all
            // lowercase, like `/vi/<video ID>/`.
            let after_parent =
                !segment.is_empty() && index > 0 && is_media_id_parent(segments[index - 1]);
            if opaque || media_id || after_parent {
                REDACTED
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Percent-encodes a URL path the way the JS `URL` parser does for the
/// characters that can appear in a matched URL.
fn encode_url_path(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if c.is_ascii() && !matches!(c, '|' | '^' | '`' | '{' | '}' | '"' | '<' | '>') {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for byte in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

fn redact_url(chars: &[char], start: usize) -> Option<(usize, String)> {
    // Brackets are valid URL characters (IPv6 hosts, `filters[]=` queries),
    // so a match only ends at whitespace or quotes and loses unbalanced
    // closers later.
    let scheme = ["https", "http", "wss", "ws", "file", "app", "capacitor"]
        .into_iter()
        .find(|scheme| {
            starts_with_ci(chars, start, scheme)
                && slice(
                    chars,
                    start + scheme.len(),
                    (start + scheme.len() + 3).min(chars.len()),
                ) == "://"
        })?;
    // \b before the scheme
    if start > 0 && is_word(chars[start - 1]) {
        return None;
    }
    let mut end = start;
    while end < chars.len()
        && !chars[end].is_whitespace()
        && !matches!(chars[end], '"' | '\'' | '<' | '>')
    {
        end += 1;
    }
    let matched = &chars[start..end];

    // Keep sentence punctuation and closing brackets that surround the URL.
    let count = |c: char| matched.iter().filter(|&&x| x == c).count();
    let mut trimmed = matched.len();
    loop {
        if trimmed == 0 {
            break;
        }
        let last = matched[trimmed - 1];
        let opener = match last {
            ')' => Some('('),
            ']' => Some('['),
            '}' => Some('{'),
            _ => None,
        };
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') {
            trimmed -= 1;
        } else if let Some(opener) = opener {
            let closers = matched[..trimmed].iter().filter(|&&x| x == last).count();
            if closers > count(opener) {
                trimmed -= 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    let value = slice(matched, 0, trimmed);
    let trailing = slice(matched, trimmed, matched.len());

    let rest = &value[scheme.len() + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let after_authority = &rest[authority_end..];
    // The host drops any userinfo, like `url.host`.
    let host = authority.rsplit('@').next().unwrap_or("");
    let host_valid = if scheme == "file" {
        true
    } else if let Some(bracketed) = host.strip_prefix('[') {
        match bracketed.find(']') {
            Some(close) => {
                let inside = &bracketed[..close];
                let port = &bracketed[close + 1..];
                inside.contains(':')
                    && (port.is_empty()
                        || port
                            .strip_prefix(':')
                            .is_some_and(|p| p.chars().all(|c| c.is_ascii_digit())))
            }
            None => false,
        }
    } else {
        !host.is_empty()
            && !host.contains(['[', ']'])
            && match host.rsplit_once(':') {
                Some((_, port)) => {
                    !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) || port.is_empty()
                }
                None => true,
            }
    };
    if !host_valid {
        return Some((end, format!("<url>{trailing}")));
    }

    let (path_and_query, hash) = match after_authority.split_once('#') {
        Some((before, hash)) => (before, Some(hash)),
        None => (after_authority, None),
    };
    let (raw_path, query) = match path_and_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path_and_query, None),
    };
    // Backslashes are path separators in special-scheme URLs.
    let raw_path = if matches!(scheme, "http" | "https" | "ws" | "wss" | "file") {
        raw_path.replace('\\', "/")
    } else {
        raw_path.to_string()
    };
    let raw_path = if raw_path.is_empty() {
        "/".to_string()
    } else {
        raw_path
    };
    let path = redact_path(&encode_url_path(&raw_path));
    let query = if query.is_some_and(|q| !q.is_empty()) {
        format!("?{REDACTED}")
    } else {
        String::new()
    };
    let mut hash_text = match hash {
        Some(hash) if !hash.is_empty() => format!("#{REDACTED}"),
        _ => String::new(),
    };
    // The app's routes live in the hash, like `#/watch/<id>`. Only their
    // name is kept, since the rest can be a search, a handle or an ID.
    if matches!(scheme, "app" | "capacitor") {
        if let Some(route) = hash.and_then(|hash| hash.strip_prefix('/')) {
            let name_end = route.find(['/', '?']).unwrap_or(route.len());
            let (name, rest) = route.split_at(name_end);
            hash_text = if rest.is_empty() {
                format!("#/{name}")
            } else {
                format!("#/{name}/{REDACTED}")
            };
        }
    }
    let origin = if scheme == "file" {
        "file://".to_string()
    } else {
        format!("{scheme}://{host}")
    };
    Some((end, format!("{origin}{path}{query}{hash_text}{trailing}")))
}

fn redact_header(chars: &[char], start: usize) -> Option<(usize, String)> {
    if start > 0 && is_word(chars[start - 1]) {
        return None;
    }
    let name = ["authorization", "set-cookie", "cookie"]
        .into_iter()
        .find(|name| starts_with_ci(chars, start, name))?;
    let mut i = start + name.len();
    let separator_start = i;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= chars.len() || chars[i] != ':' {
        return None;
    }
    i += 1;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= chars.len() || starts_with_ci(chars, i, REDACTED) {
        return None;
    }
    let mut end = i;
    while end < chars.len() && !matches!(chars[end], '\r' | '\n' | '"') {
        end += 1;
    }
    Some((
        end,
        format!(
            "{}{}{REDACTED}",
            slice(chars, start, start + name.len()),
            slice(chars, separator_start, i)
        ),
    ))
}

fn redact_bearer(chars: &[char], start: usize) -> Option<(usize, String)> {
    if start > 0 && is_word(chars[start - 1]) {
        return None;
    }
    let word = ["bearer", "basic"]
        .into_iter()
        .find(|word| starts_with_ci(chars, start, word))?;
    let mut i = start + word.len();
    if i >= chars.len() || !chars[i].is_whitespace() {
        return None;
    }
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    let value_start = i;
    while i < chars.len()
        && (is_word(chars[i]) || matches!(chars[i], '.' | '~' | '+' | '/' | '=' | '-'))
    {
        i += 1;
    }
    if i == value_start {
        return None;
    }
    Some((
        i,
        format!("{} {REDACTED}", slice(chars, start, start + word.len())),
    ))
}

fn is_sensitive_assignment_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "cookie"
            | "cookies"
            | "set-cookie"
            | "password"
            | "passphrase"
            | "secret"
            | "signature"
            | "sig"
            | "sapisid"
            | "visitor-data"
            | "visitor_data"
            | "visitordata"
            | "visitor-id"
            | "visitor_id"
            | "visitorid"
    ) || [
        "token", "secret", "password", "apikey", "api-key", "api_key",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}

fn redact_assignment(chars: &[char], start: usize) -> Option<(usize, String)> {
    // Quotes may be escaped by up to three levels of JSON nested in logged
    // strings. Names only start where a run of name characters starts.
    let mut i = start;
    let mut backslashes = 0;
    while i < chars.len() && chars[i] == '\\' && backslashes < 3 {
        backslashes += 1;
        i += 1;
    }
    if i < chars.len() && chars[i] == '\\' {
        return None; // a later start position takes at most three
    }
    let quote = if i < chars.len() && matches!(chars[i], '"' | '\'') {
        let quote = chars[i];
        i += 1;
        Some(quote)
    } else {
        None
    };
    if backslashes == 0
        && quote.is_none()
        && start > 0
        && (is_word(chars[start - 1]) || chars[start - 1] == '-')
    {
        return None;
    }
    let name_start = i;
    while i < chars.len() && (is_word(chars[i]) || chars[i] == '-') {
        i += 1;
    }
    if i == name_start || !is_sensitive_assignment_name(&slice(chars, name_start, i)) {
        return None;
    }
    let name_end = i;
    // The closing quote group must repeat the opening one exactly.
    for _ in 0..backslashes {
        if i >= chars.len() || chars[i] != '\\' {
            return None;
        }
        i += 1;
    }
    if let Some(quote) = quote {
        if i >= chars.len() || chars[i] != quote {
            return None;
        }
        i += 1;
    }
    let separator_start = i;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= chars.len() || !matches!(chars[i], ':' | '=') {
        return None;
    }
    i += 1;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    let separator_end = i;
    // Value: an escaped quoted string, a quoted string, or a bare token.
    let value_end = quoted_value_end(chars, i).or_else(|| {
        let mut end = i;
        while end < chars.len()
            && !chars[end].is_whitespace()
            && !matches!(chars[end], ',' | ';' | '&' | '}' | ']')
        {
            end += 1;
        }
        (end > i).then_some(end)
    })?;
    Some((
        value_end,
        format!(
            "{}{}{}{REDACTED}",
            slice(chars, start, name_start),
            slice(chars, name_start, name_end),
            slice(chars, name_end, separator_end),
        ),
    ))
    .filter(|_| separator_start <= separator_end)
}

fn quoted_value_end(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    let mut backslashes = 0;
    while i < chars.len() && chars[i] == '\\' && backslashes < 3 {
        backslashes += 1;
        i += 1;
    }
    if backslashes > 0 {
        if i < chars.len() && chars[i] == '"' {
            let close = (i + 1..chars.len()).find(|&j| chars[j] == '"')?;
            return Some(close + 1);
        }
        return None;
    }
    if i < chars.len() && matches!(chars[i], '"' | '\'') {
        let quote = chars[i];
        let close = (i + 1..chars.len()).find(|&j| chars[j] == quote)?;
        return Some(close + 1);
    }
    None
}

fn redact_googlevideo_node(chars: &[char], start: usize) -> Option<(usize, String)> {
    // googlevideo hosts name the CDN node closest to the user.
    if start > 0 && is_word(chars[start - 1]) {
        return None;
    }
    if !starts_with_ci(chars, start, "rr") {
        return None;
    }
    let mut i = start + 2;
    let digits_start = i;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    if i == digits_start || !starts_with_ci(chars, i, "---sn-") {
        return None;
    }
    i += 6;
    let node_start = i;
    while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '-') {
        i += 1;
    }
    // The node part may give back trailing hyphens to reach the dot.
    let mut node_end = i;
    while node_end > node_start {
        if starts_with_ci(chars, node_end, ".googlevideo.com") {
            let end = node_end + ".googlevideo.com".len();
            if end >= chars.len() || !is_word(chars[end]) {
                return Some((end, "<node>.googlevideo.com".to_string()));
            }
            return None;
        }
        node_end -= 1;
    }
    None
}

fn redact_email(chars: &[char], start: usize) -> Option<(usize, String)> {
    if start > 0 && (is_word(chars[start - 1]) || matches!(chars[start - 1], '.' | '+' | '-')) {
        return None;
    }
    let mut i = start;
    while i < chars.len() && (is_word(chars[i]) || matches!(chars[i], '.' | '+' | '-')) {
        i += 1;
    }
    if i == start || i >= chars.len() || chars[i] != '@' {
        return None;
    }
    i += 1;
    let domain_start = i;
    while i < chars.len() && (is_word(chars[i]) || matches!(chars[i], '.' | '-')) {
        i += 1;
    }
    let mut end = i;
    while end > domain_start && matches!(chars[end - 1], '.' | '-') {
        end -= 1;
    }
    let domain = slice(chars, domain_start, end);
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|label| label.is_empty()) {
        return None;
    }
    Some((end, "<email>".to_string()))
}

fn redact_ipv4(chars: &[char], start: usize) -> Option<(usize, String)> {
    if start > 0 && (chars[start - 1].is_ascii_digit() || chars[start - 1] == '.') {
        return None;
    }
    let mut i = start;
    let mut octets = Vec::new();
    for part in 0..4 {
        let octet_start = i;
        while i < chars.len() && chars[i].is_ascii_digit() && i - octet_start < 3 {
            i += 1;
        }
        if i == octet_start || (i < chars.len() && chars[i].is_ascii_digit()) {
            return None;
        }
        let octet: u32 = slice(chars, octet_start, i).parse().ok()?;
        if octet > 255 {
            return None;
        }
        octets.push(octet);
        if part < 3 {
            if i >= chars.len() || chars[i] != '.' {
                return None;
            }
            i += 1;
        }
    }
    if i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
        return None;
    }
    // Loopback addresses identify nobody.
    if octets[0] == 127 {
        return Some((i, slice(chars, start, i)));
    }
    Some((i, "<ip>".to_string()))
}

fn is_ipv6_form(candidate: &str) -> bool {
    let group =
        |part: &str| (1..=4).contains(&part.len()) && part.chars().all(|c| c.is_ascii_hexdigit());
    if let Some((left, right)) = candidate.split_once("::") {
        if right.contains("::") {
            return false;
        }
        let left_groups: Vec<&str> = if left.is_empty() {
            Vec::new()
        } else {
            left.split(':').collect()
        };
        let right_groups: Vec<&str> = if right.is_empty() {
            Vec::new()
        } else {
            right.split(':').collect()
        };
        if !left_groups.iter().all(|g| group(g)) || !right_groups.iter().all(|g| group(g)) {
            return false;
        }
        if left_groups.is_empty() {
            // ::hex(:hex){0,6}
            (1..=7).contains(&right_groups.len())
        } else {
            // (hex:){1,6}:(hex(:hex)*)?
            (1..=6).contains(&left_groups.len())
        }
    } else {
        // (hex:){3,7}hex
        let groups: Vec<&str> = candidate.split(':').collect();
        (4..=8).contains(&groups.len()) && groups.iter().all(|g| group(g))
    }
}

fn redact_ipv6(chars: &[char], start: usize) -> Option<(usize, String)> {
    if start > 0 && (is_word(chars[start - 1]) || chars[start - 1] == ':') {
        return None;
    }
    if !chars[start].is_ascii_hexdigit() && chars[start] != ':' {
        return None;
    }
    let mut run_end = start;
    while run_end < chars.len() && (chars[run_end].is_ascii_hexdigit() || chars[run_end] == ':') {
        run_end += 1;
    }
    // Longest match whose end is not followed by a word character or colon.
    for end in (start + 1..=run_end).rev() {
        if end < chars.len() && (is_word(chars[end]) || chars[end] == ':') {
            continue;
        }
        let candidate = slice(chars, start, end);
        if is_ipv6_form(&candidate) {
            return Some((
                end,
                if candidate == "::1" {
                    candidate
                } else {
                    "<ip>".to_string()
                },
            ));
        }
    }
    None
}

fn redact_home_directory(chars: &[char], start: usize) -> Option<(usize, String)> {
    // Windows user folders can contain spaces, so a name continues past
    // spaces when the path does.
    let prefix_len = if starts_with_ci(chars, start, "/home/") {
        6
    } else if starts_with_ci(chars, start, "/users/") {
        7
    } else if start + 2 < chars.len()
        && chars[start].is_ascii_alphabetic()
        && chars[start + 1] == ':'
        && matches!(chars[start + 2], '\\')
    {
        let mut i = start + 2;
        let mut slashes = 0;
        while i < chars.len() && chars[i] == '\\' && slashes < 2 {
            slashes += 1;
            i += 1;
        }
        if !starts_with_ci(chars, i, "users") {
            return None;
        }
        i += 5;
        let mut trailing = 0;
        while i < chars.len() && chars[i] == '\\' && trailing < 2 {
            trailing += 1;
            i += 1;
        }
        if trailing == 0 {
            return None;
        }
        i - start
    } else {
        return None;
    };
    let name_start = start + prefix_len;
    // Spaced form: words separated by spaces, ending at a path separator.
    let word_char = |c: char| !matches!(c, '/' | '\\' | '"' | '\'' | ':') && !c.is_whitespace();
    let mut words: Vec<(usize, usize)> = Vec::new();
    let mut i = name_start;
    loop {
        let word_start = i;
        while i < chars.len() && word_char(chars[i]) {
            i += 1;
        }
        if i == word_start {
            break;
        }
        words.push((word_start, i));
        let mut j = i;
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        if j == i || j >= chars.len() || !word_char(chars[j]) {
            break;
        }
        i = j;
    }
    for &(_, word_end) in words.iter().rev() {
        if word_end < chars.len() && matches!(chars[word_end], '/' | '\\') {
            return Some((
                word_end,
                format!("{}<user>", slice(chars, start, name_start)),
            ));
        }
    }
    // Bare form: one token.
    let mut end = name_start;
    while end < chars.len()
        && !matches!(chars[end], '/' | '\\' | '"' | '\'')
        && !chars[end].is_whitespace()
    {
        end += 1;
    }
    if end == name_start {
        return None;
    }
    Some((end, format!("{}<user>", slice(chars, start, name_start))))
}

/// Removes credentials, URL parameters and data that identifies the user or
/// their network from free-form log text.
pub fn redact_diagnostic_text(text: &str) -> String {
    let text = replace_scan(text, redact_url);
    let text = replace_scan(&text, redact_header);
    let text = replace_scan(&text, redact_bearer);
    let text = replace_scan(&text, redact_assignment);
    let text = replace_scan(&text, redact_googlevideo_node);
    let text = replace_scan(&text, redact_email);
    let text = replace_scan(&text, redact_ipv4);
    let text = replace_scan(&text, redact_ipv6);
    replace_scan(&text, redact_home_directory)
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

fn truncate(text: &str, max_length: usize) -> String {
    let length = text.chars().count();
    if length > max_length {
        let kept: String = text.chars().take(max_length).collect();
        format!("{kept}… ({} more characters)", length - max_length)
    } else {
        text.to_string()
    }
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `String(number)` for the values log lines carry.
fn js_number(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_string();
    }
    if number == number.trunc() && number.abs() < 1e21 {
        return format!("{}", number as i64);
    }
    let text = format!("{number}");
    text
}

fn is_sensitive_key(name: &str) -> bool {
    let lower = name.to_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "cookie"
            | "cookies"
            | "set-cookie"
            | "password"
            | "passphrase"
            | "secret"
            | "signature"
            | "sig"
            | "sapisid"
            | "visitor-data"
            | "visitor_data"
            | "visitordata"
            | "visitor-id"
            | "visitor_id"
            | "visitorid"
    ) || [
        "token",
        "tokens",
        "secret",
        "secrets",
        "password",
        "passwords",
        "apikey",
        "apikeys",
        "api-key",
        "api-keys",
        "api_key",
        "api_keys",
        "cookie",
        "cookies",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}

fn more_items(total: usize, shown: usize) -> Vec<String> {
    if total <= shown {
        Vec::new()
    } else if total == usize::MAX {
        vec!["… more".to_string()]
    } else {
        vec![format!("… {} more", total - shown)]
    }
}

fn serialize_list(items: &[Value], depth: usize, seen: &mut Vec<u64>, total: usize) -> String {
    let shown = items.len().min(MAX_ITEMS);
    let mut values: Vec<String> = items[..shown]
        .iter()
        .map(|item| serialize(item, depth + 1, seen))
        .collect();
    let total = if items.len() > MAX_ITEMS {
        usize::MAX
    } else {
        total
    };
    values.extend(more_items(total, shown));
    format!("[{}]", values.join(", "))
}

fn serialize_entries(
    entries: &[(String, Value)],
    depth: usize,
    seen: &mut Vec<u64>,
    total: usize,
) -> String {
    let shown = entries.len().min(MAX_ITEMS);
    let mut values: Vec<String> = entries[..shown]
        .iter()
        .map(|(key, child)| {
            if is_sensitive_key(key) {
                format!("{key}: {REDACTED}")
            } else {
                format!("{key}: {}", serialize(child, depth + 1, seen))
            }
        })
        .collect();
    let total = if entries.len() > MAX_ITEMS {
        usize::MAX
    } else {
        total
    };
    values.extend(more_items(total, shown));
    format!("{{{}}}", values.join(", "))
}

fn serialize(value: &Value, depth: usize, seen: &mut Vec<u64>) -> String {
    match value {
        Value::Null => return "null".to_string(),
        Value::Undefined => return "undefined".to_string(),
        Value::Str(text) => {
            return if depth == 0 {
                text.clone()
            } else {
                json_string(&truncate(text, MAX_STRING_LENGTH))
            }
        }
        Value::Number(number) => return js_number(*number),
        Value::Bool(boolean) => return boolean.to_string(),
        Value::Symbol(description) => {
            return format!("Symbol({})", description.as_deref().unwrap_or(""))
        }
        Value::BigInt(digits) => return format!("{digits}n"),
        Value::Function(name) => {
            return match name {
                Some(name) if !name.is_empty() => format!("[Function {name}]"),
                _ => "[Function]".to_string(),
            }
        }
        Value::TypedArray { name, length } => return format!("{name}({length})"),
        Value::ArrayBuffer { byte_length } => return format!("ArrayBuffer({byte_length})"),
        Value::Date(iso) => return iso.clone().unwrap_or_else(|| "Invalid Date".to_string()),
        Value::RegExp(text) => return text.clone(),
        Value::Element { tag_name } => return format!("<{}>", tag_name.to_lowercase()),
        Value::Blob { size, content_type } => {
            let content_type = if content_type.is_empty() {
                "unknown type"
            } else {
                content_type
            };
            return format!("Blob({size}, {content_type})");
        }
        Value::Unserializable => return "[Unserializable]".to_string(),
        _ => {}
    }

    let id = value.container_id().expect("container");
    if seen.contains(&id) {
        return "[Circular]".to_string();
    }
    seen.push(id);
    let result = match value {
        Value::Error {
            name,
            message,
            stack,
            entries,
            total,
            cause,
            ..
        } => {
            // Stacks are only useful at the top level; nested errors keep
            // their message.
            let header = match stack {
                Some(stack) if depth == 0 && stack.contains(message.as_str()) => stack.clone(),
                _ => format!("{name}: {message}"),
            };
            if depth >= MAX_DEPTH {
                header
            } else {
                let mut entries: Vec<(String, Value)> = entries
                    .iter()
                    .filter(|(key, _)| key != "stack" && key != "message")
                    .cloned()
                    .collect();
                // The cause option of the Error constructor adds a
                // non-enumerable property.
                if let Some(cause) = cause {
                    if !entries.iter().any(|(key, _)| key == "cause") && entries.len() < MAX_ITEMS {
                        entries.push(("cause".to_string(), (**cause).clone()));
                    }
                }
                if entries.is_empty() {
                    header
                } else {
                    let total = (*total).max(entries.len());
                    format!(
                        "{header} {}",
                        serialize_entries(&entries, depth, seen, total)
                    )
                }
            }
        }
        Value::Array { items, total, .. } => {
            if depth >= MAX_DEPTH {
                "[Array]".to_string()
            } else {
                serialize_list(items, depth, seen, *total)
            }
        }
        Value::Map { entries, total, .. } => {
            if depth >= MAX_DEPTH {
                "[Object]".to_string()
            } else {
                let named: Vec<(String, Value)> = entries
                    .iter()
                    .map(|(key, child)| {
                        let name = match key {
                            Value::Str(text) => text.clone(),
                            other => serialize(other, depth + 1, seen),
                        };
                        (name, child.clone())
                    })
                    .collect();
                format!(
                    "Map({}) {}",
                    if *total == usize::MAX {
                        named.len()
                    } else {
                        *total
                    },
                    serialize_entries(&named, depth, seen, *total)
                )
            }
        }
        Value::Set { items, total, .. } => {
            if depth >= MAX_DEPTH {
                "[Object]".to_string()
            } else {
                format!(
                    "Set({}) {}",
                    if *total == usize::MAX {
                        items.len()
                    } else {
                        *total
                    },
                    serialize_list(items, depth, seen, *total)
                )
            }
        }
        Value::Object {
            constructor_name,
            entries,
            total,
            ..
        } => {
            if depth >= MAX_DEPTH {
                "[Object]".to_string()
            } else {
                let prefix = match constructor_name {
                    Some(name) if name != "Object" => format!("{name} "),
                    _ => String::new(),
                };
                format!(
                    "{prefix}{}",
                    serialize_entries(entries, depth, seen, *total)
                )
            }
        }
        _ => unreachable!(),
    };
    seen.retain(|seen_id| *seen_id != id);
    result
}

fn ends_with_sensitive_label(text: &str) -> bool {
    let trimmed = text.trim_end();
    let trimmed = trimmed
        .strip_suffix(':')
        .or_else(|| trimmed.strip_suffix('='))
        .unwrap_or(trimmed)
        .trim_end();
    let label: String = trimmed
        .chars()
        .rev()
        .take_while(|c| is_word(*c) || *c == '-')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    !label.is_empty() && is_sensitive_key(&label)
}

fn parse_int_value(value: &Value) -> String {
    match value {
        Value::Number(number) => js_number(number.trunc()),
        Value::Str(text) => {
            let text = text.trim_start();
            let (sign, digits) = match text.strip_prefix('-') {
                Some(rest) => (-1.0, rest),
                None => (1.0, text.strip_prefix('+').unwrap_or(text)),
            };
            let digits: String = if let Some(hex) = digits
                .strip_prefix("0x")
                .or_else(|| digits.strip_prefix("0X"))
            {
                let hex: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                return i64::from_str_radix(&hex, 16)
                    .map(|n| js_number(sign * n as f64))
                    .unwrap_or_else(|_| "NaN".to_string());
            } else {
                digits.chars().take_while(|c| c.is_ascii_digit()).collect()
            };
            digits
                .parse::<f64>()
                .map(|n| js_number(sign * n))
                .unwrap_or_else(|_| "NaN".to_string())
        }
        Value::Bool(true) => "1".to_string(),
        _ => "NaN".to_string(),
    }
}

fn number_value(value: &Value) -> String {
    match value {
        Value::Number(number) => js_number(*number),
        Value::Str(text) => text
            .trim()
            .parse::<f64>()
            .map(js_number)
            .unwrap_or_else(|_| "NaN".to_string()),
        Value::Bool(true) => "1".to_string(),
        Value::Bool(false) | Value::Null => "0".to_string(),
        _ => "NaN".to_string(),
    }
}

/// Formats console arguments like the console does, including `%s`-style
/// substitutions, and redacts the result.
pub fn format_diagnostic_message(args: &[Value]) -> String {
    let mut values: Vec<&Value> = args.iter().collect();
    let mut parts: Vec<String> = Vec::new();
    if let Some(Value::Str(format)) = values.first() {
        if format.contains('%') {
            let format = format.clone();
            values.remove(0);
            let chars: Vec<char> = format.chars().collect();
            let mut out = String::new();
            let mut i = 0;
            while i < chars.len() {
                if chars[i] == '%'
                    && i + 1 < chars.len()
                    && matches!(chars[i + 1], 's' | 'd' | 'i' | 'f' | 'o' | 'O' | 'c' | '%')
                {
                    let kind = chars[i + 1];
                    if kind == '%' {
                        out.push('%');
                    } else if values.is_empty() {
                        out.push('%');
                        out.push(kind);
                    } else {
                        let value = values.remove(0);
                        if kind != 'c' {
                            // `console.log('Using token %s', token)`
                            let label_start = i.saturating_sub(100);
                            if ends_with_sensitive_label(&slice(&chars, label_start, i)) {
                                out.push_str(REDACTED);
                            } else if kind == 'd' || kind == 'i' {
                                out.push_str(&parse_int_value(value));
                            } else if kind == 'f' {
                                out.push_str(&number_value(value));
                            } else {
                                out.push_str(&serialize(
                                    value,
                                    if kind == 's' { 0 } else { 1 },
                                    &mut Vec::new(),
                                ));
                            }
                        }
                    }
                    i += 2;
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            parts.push(out);
        }
    }
    // `console.log('Cookie', document.cookie)`
    let mut after_label = false;
    for value in values {
        parts.push(if after_label {
            REDACTED.to_string()
        } else {
            serialize(value, 0, &mut Vec::new())
        });
        after_label = match value {
            Value::Str(text) => {
                text.chars().count() <= 100
                    && {
                        let trimmed = text.trim();
                        let label = trimmed
                            .strip_suffix(':')
                            .or_else(|| trimmed.strip_suffix('='))
                            .unwrap_or(trimmed)
                            .trim_end();
                        !label.is_empty() && label.chars().all(|c| is_word(c) || c == '-')
                    }
                    && ends_with_sensitive_label(text)
            }
            _ => false,
        };
    }
    let text = parts.join(" ");
    let redaction_input: String = text.chars().take(REDACTION_INPUT_MAX_LENGTH).collect();
    let redacted = redact_diagnostic_text(&redaction_input);
    let omitted = redacted
        .chars()
        .count()
        .saturating_sub(DIAGNOSTIC_ENTRY_MAX_LENGTH)
        + text
            .chars()
            .count()
            .saturating_sub(REDACTION_INPUT_MAX_LENGTH);
    if omitted > 0 {
        let kept: String = redacted.chars().take(DIAGNOSTIC_ENTRY_MAX_LENGTH).collect();
        format!("{kept}… ({omitted} more characters)")
    } else {
        redacted
    }
}

// ---------------------------------------------------------------------------
// Log buffer and console capture
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticLogEntry {
    /// Milliseconds since the epoch, from the caller's clock.
    pub time: i64,
    pub level: String,
    pub source: String,
    pub message: String,
}

pub fn create_diagnostic_entry(
    level: &str,
    source: &str,
    args: &[Value],
    time: i64,
) -> DiagnosticLogEntry {
    DiagnosticLogEntry {
        time,
        level: level.to_string(),
        source: source.to_string(),
        message: format_diagnostic_message(args),
    }
}

pub struct DiagnosticLog {
    limit: usize,
    entries: Vec<DiagnosticLogEntry>,
}

impl Default for DiagnosticLog {
    fn default() -> Self {
        Self::new(DIAGNOSTIC_LOG_LIMIT)
    }
}

impl DiagnosticLog {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            entries: Vec::new(),
        }
    }

    pub fn add(&mut self, entry: DiagnosticLogEntry) {
        self.entries.push(entry);
        // The JS `entries.slice(-limit)` keeps everything for a limit of 0,
        // since `slice(-0)` is `slice(0)`.
        if self.limit > 0 && self.entries.len() > self.limit {
            let excess = self.entries.len() - self.limit;
            self.entries.drain(..excess);
        }
    }

    pub fn entries(&self) -> Vec<DiagnosticLogEntry> {
        self.entries.clone()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Records every console call through `on_entry` after it reaches the
/// original console. Logging from inside `on_entry` is not recorded again,
/// and a failing recorder never breaks the code that logged. The caller
/// routes each console level through [`ConsoleCapture::dispatch`] until
/// [`ConsoleCapture::restore`].
#[derive(Clone)]
pub struct ConsoleCapture {
    recording: Rc<Cell<bool>>,
    restored: Rc<Cell<bool>>,
}

impl Default for ConsoleCapture {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleCapture {
    pub fn new() -> Self {
        Self {
            recording: Rc::new(Cell::new(false)),
            restored: Rc::new(Cell::new(false)),
        }
    }

    pub fn dispatch(
        &self,
        level: &str,
        args: &[Value],
        original: &mut dyn FnMut(&str, &[Value]),
        on_entry: &mut dyn FnMut(&str, &[Value]),
    ) {
        original(level, args);
        if self.restored.get() || self.recording.get() {
            return;
        }
        self.recording.set(true);
        let _ = catch_unwind(AssertUnwindSafe(|| on_entry(level, args)));
        self.recording.set(false);
    }

    /// Restores the original console methods.
    pub fn restore(&self) {
        self.restored.set(true);
    }
}

/// `new Date(time).toISOString()` for the entry line.
fn iso_string(time_ms: i64) -> String {
    let days = time_ms.div_euclid(86_400_000);
    let day_ms = time_ms.rem_euclid(86_400_000);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        day_ms / 3_600_000,
        (day_ms / 60_000) % 60,
        (day_ms / 1000) % 60,
        day_ms % 1000
    )
}

pub fn format_diagnostic_entry(entry: &DiagnosticLogEntry) -> String {
    format!(
        "{} {:<5} [{}] {}",
        iso_string(entry.time),
        entry.level.to_uppercase(),
        entry.source,
        entry.message
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn text(value: &str) -> Value {
        Value::Str(value.to_string())
    }

    #[test]
    fn urls_keep_their_origin_and_path_but_lose_parameters_and_opaque_segments() {
        assert_eq!(
            redact_diagnostic_text("GET https://rr3---sn-4g5e6nzz.googlevideo.com/videoplayback?expire=1&ip=203.0.113.9&sig=abc#t=4 failed."),
            "GET https://<node>.googlevideo.com/videoplayback?<redacted>#<redacted> failed."
        );
        assert_eq!(
            redact_diagnostic_text("https://www.youtube.com/api/manifest/dash/ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnop/source/youtube"),
            "https://www.youtube.com/api/manifest/dash/<redacted>/source/youtube"
        );
        assert_eq!(
            redact_diagnostic_text("http://localhost:9050/"),
            "http://localhost:9050/"
        );
        assert_eq!(
            redact_diagnostic_text("https://i.ytimg.com/vi/aB3dE_fG-h1/hqdefault.jpg https://www.youtube.com/channel/UCa1B2c3D4e5F6g7H8i9J0kL/videos https://www.youtube.com/@examplechannel/videos"),
            "https://i.ytimg.com/vi/<redacted>/hqdefault.jpg https://www.youtube.com/channel/<redacted>/videos https://www.youtube.com/<redacted>/videos"
        );
        assert_eq!(
            redact_diagnostic_text("https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg https://www.youtube.com/%40examplechannel/videos https://www.youtube.com/%E0%A4/performance"),
            "https://i.ytimg.com/vi/<redacted>/hqdefault.jpg https://www.youtube.com/<redacted>/videos https://www.youtube.com/%E0%A4/performance"
        );
        assert_eq!(
            redact_diagnostic_text("app://bundle/index.html#/watch/aB3dE_fG-h1?playlistId=PLa1B2c3D4e5F6 app://bundle/index.html#/search/private%20search app://bundle/index.html#/history"),
            "app://bundle/index.html#/watch/<redacted> app://bundle/index.html#/search/<redacted> app://bundle/index.html#/history"
        );
        assert_eq!(
            redact_diagnostic_text("see (https://example.com/a?filters[]=private&q=(secret)) and [https://[2001:db8::5]/watch?account=alice]."),
            "see (https://example.com/a?<redacted>) and [https://[<ip>]/watch?<redacted>]."
        );
    }

    #[test]
    fn credentials_and_identifying_values_are_removed_from_text() {
        let redacted = redact_diagnostic_text(
            &[
                "Cookie: SID=abc; HSID=def",
                "Authorization: Bearer <redacted>",
                "{\"poToken\":\"MnQ3abc\",\"visitorData\":\"Cgt4\"} token=secret-value",
                "from 203.0.113.9 and 2001:db8:85a3::8a2e:370:7334 via 127.0.0.1",
                "mail someone@example.com",
                "request failed: sig=secret-sig and signature: secret-signature",
                "yt-dlp at /home/alice/.local/bin/yt-dlp and C:\\Users\\Bob\\yt-dlp.exe",
            ]
            .join("\n"),
        );
        for secret in [
            "SID=abc",
            "secret-sig",
            "secret-signature",
            "secret-value",
            "MnQ3abc",
            "Cgt4",
            "203.0.113.9",
            "2001:db8",
            "someone@",
            "alice",
            "Bob",
        ] {
            assert!(
                !redacted.contains(secret),
                "{secret} is still in:\n{redacted}"
            );
        }
        assert!(redacted.contains("127.0.0.1"));
        assert!(redacted.contains("/home/<user>/.local/bin/yt-dlp"));
    }

    #[test]
    fn windows_user_folders_with_spaces_are_redacted_completely() {
        assert_eq!(
            redact_diagnostic_text(
                &[
                    "ENOENT: open 'C:\\Users\\John Smith\\Documents\\backup.db'",
                    "at tick (C:\\Users\\Anna Maria Lopez\\AppData\\Local\\Programs\\opentubex\\resources\\app.asar\\dist\\main.js:1:2)",
                    "{\"path\":\"C:\\\\Users\\\\John Smith\\\\yt-dlp.exe\"}",
                    "C:\\Users\\Bob and C:\\Users\\Alice\\yt-dlp.exe at /home/carol and more",
                ]
                .join("\n")
            ),
            [
                "ENOENT: open 'C:\\Users\\<user>\\Documents\\backup.db'",
                "at tick (C:\\Users\\<user>\\AppData\\Local\\Programs\\opentubex\\resources\\app.asar\\dist\\main.js:1:2)",
                "{\"path\":\"C:\\\\Users\\\\<user>\\\\yt-dlp.exe\"}",
                "C:\\Users\\<user> and C:\\Users\\<user>\\yt-dlp.exe at /home/<user> and more",
            ]
            .join("\n")
        );
    }

    #[test]
    fn ipv6_addresses_that_start_with_compressed_zero_groups_are_redacted() {
        assert_eq!(
            redact_diagnostic_text("from ::2, ::abcd:1234 and ::ffff:c000:280 via ::1 in Foo::abc"),
            "from <ip>, <ip> and <ip> via ::1 in Foo::abc"
        );
        assert_eq!(
            redact_diagnostic_text("https://[::ffff:c000:280]/a?b=c"),
            "https://[<ip>]/a?<redacted>"
        );
    }

    #[test]
    fn console_arguments_are_serialized_with_errors_nested_data_and_sensitive_keys() {
        let error = Value::Error {
            id: 1,
            name: "Error".to_string(),
            message: "Request failed".to_string(),
            stack: Some("Error: Request failed\n    at somewhere".to_string()),
            entries: vec![
                ("code".to_string(), Value::Number(1001.0)),
                (
                    "data".to_string(),
                    Value::Array {
                        id: 2,
                        items: vec![
                            text("https://example.com/a?key=1"),
                            Value::Number(403.0),
                            Value::Object {
                                id: 3,
                                constructor_name: None,
                                entries: vec![(
                                    "headers".to_string(),
                                    Value::Object {
                                        id: 4,
                                        constructor_name: None,
                                        entries: vec![
                                            ("set-cookie".to_string(), text("a=b")),
                                            ("content-type".to_string(), text("video/mp4")),
                                        ],
                                        total: 2,
                                    },
                                )],
                                total: 1,
                            },
                            Value::TypedArray {
                                name: "Uint8Array".to_string(),
                                length: 512,
                            },
                        ],
                        total: 4,
                    },
                ),
            ],
            total: 2,
            cause: None,
        };
        let message = format_diagnostic_message(&[text("Player error"), error]);
        assert!(
            message.starts_with("Player error Error: Request failed\n    at "),
            "{message}"
        );
        assert!(message.contains("code: 1001"), "{message}");
        assert!(
            message.contains("\"https://example.com/a?<redacted>\", 403"),
            "{message}"
        );
        assert!(
            message.contains("set-cookie: <redacted>, content-type: \"video/mp4\""),
            "{message}"
        );
        assert!(message.contains("Uint8Array(512)"), "{message}");
    }

    #[test]
    fn credentials_inside_nested_json_strings_are_redacted() {
        let nested = format_diagnostic_message(&[
            text("failed"),
            Value::Object {
                id: 1,
                constructor_name: None,
                entries: vec![("body".to_string(), text("{\"token\":\"abc def\",\"id\":7}"))],
                total: 1,
            },
        ]);
        assert!(
            !nested.contains("abc") && !nested.contains("def"),
            "{nested}"
        );
        assert!(nested.contains("\\\"id\\\":7"), "{nested}");

        let doubly_nested = format_diagnostic_message(&[
            text("failed"),
            Value::Object {
                id: 1,
                constructor_name: None,
                entries: vec![(
                    "body".to_string(),
                    text("{\"data\":\"{\\\"poToken\\\":\\\"ghi jkl\\\"}\"}"),
                )],
                total: 1,
            },
        ]);
        assert!(
            !doubly_nested.contains("ghi") && !doubly_nested.contains("jkl"),
            "{doubly_nested}"
        );
    }

    #[test]
    fn values_logged_after_a_credential_label_are_redacted() {
        assert_eq!(
            format_diagnostic_message(&[text("Cookie"), text("SID=abc; HSID=def")]),
            "Cookie <redacted>"
        );
        assert_eq!(
            format_diagnostic_message(&[text("poToken:"), text("MnQ3abc"), text("kept")]),
            "poToken: <redacted> kept"
        );
        assert_eq!(
            format_diagnostic_message(&[
                text("Using token %s for %s"),
                text("abc123"),
                text("web")
            ]),
            "Using token <redacted> for web"
        );
        // Ordinary messages that mention a credential keep their details.
        assert_eq!(
            format_diagnostic_message(&[
                text("Failed to refresh after a token change"),
                text("reason")
            ]),
            "Failed to refresh after a token change reason"
        );
    }

    #[test]
    fn format_substitutions_circular_values_and_long_messages_are_handled() {
        // The caller reports the self-reference with the same container id.
        let value = Value::Object {
            id: 1,
            constructor_name: None,
            entries: vec![
                ("name".to_string(), text("loop")),
                (
                    "self".to_string(),
                    Value::Object {
                        id: 1,
                        constructor_name: None,
                        entries: Vec::new(),
                        total: 0,
                    },
                ),
            ],
            total: 2,
        };
        assert_eq!(
            format_diagnostic_message(&[
                text("Missing key \"%s\" (%d)"),
                text("play"),
                text("4.7"),
                value
            ]),
            "Missing key \"play\" (4) {name: \"loop\", self: [Circular]}"
        );
        assert!(
            format_diagnostic_message(&[text(&"x".repeat(DIAGNOSTIC_ENTRY_MAX_LENGTH + 10))])
                .ends_with("… (10 more characters)")
        );
    }

    #[test]
    fn collections_are_only_read_as_far_as_the_serialized_items() {
        // The caller caps reads at 25 items and reports an unknown total.
        let object = Value::Object {
            id: 1,
            constructor_name: None,
            entries: (0..25)
                .map(|index| (format!("key{index}"), Value::Number(index as f64)))
                .collect(),
            total: usize::MAX,
        };
        let message = format_diagnostic_message(&[object]);
        assert!(message.starts_with("{key0: 0, "), "{message}");
        assert!(message.ends_with("key24: 24, … more}"), "{message}");

        let set = Value::Set {
            id: 1,
            items: (0..25).map(|index| Value::Number(index as f64)).collect(),
            total: 1000,
        };
        let message = format_diagnostic_message(&[set]);
        assert!(message.starts_with("Set(1000) [0, "), "{message}");
        assert!(message.ends_with("24, … 975 more]"), "{message}");

        let map = Value::Map {
            id: 1,
            entries: vec![
                (text("a"), Value::Number(1.0)),
                (text("b"), Value::Number(2.0)),
            ],
            total: 2,
        };
        assert_eq!(format_diagnostic_message(&[map]), "Map(2) {a: 1, b: 2}");
    }

    #[test]
    fn console_capture_forwards_once_ignores_the_recorder_and_can_be_undone() {
        #[allow(clippy::type_complexity)]
        let output: Rc<RefCell<Vec<(String, Vec<Value>)>>> = Rc::new(RefCell::new(Vec::new()));
        #[allow(clippy::type_complexity)]
        let recorded: Rc<RefCell<Vec<(String, Vec<Value>)>>> = Rc::new(RefCell::new(Vec::new()));
        let capture = ConsoleCapture::new();

        let nested_capture = capture.clone();
        let nested_output = Rc::clone(&output);
        let recorded_clone = Rc::clone(&recorded);
        let mut original = {
            let output = Rc::clone(&output);
            move |level: &str, args: &[Value]| {
                output.borrow_mut().push((level.to_string(), args.to_vec()));
            }
        };
        let mut on_entry = move |level: &str, args: &[Value]| {
            recorded_clone
                .borrow_mut()
                .push((level.to_string(), args.to_vec()));
            // Logging from inside the recorder reaches the console but is
            // not recorded again.
            let mut nested_original = |level: &str, args: &[Value]| {
                nested_output
                    .borrow_mut()
                    .push((level.to_string(), args.to_vec()));
            };
            nested_capture.dispatch(
                "error",
                &[text("nested")],
                &mut nested_original,
                &mut |_, _| panic!("must not record nested logging"),
            );
            panic!("recorder failure");
        };
        capture.dispatch(
            "warn",
            &[text("first"), Value::Number(1.0)],
            &mut original,
            &mut on_entry,
        );
        assert_eq!(
            *output.borrow(),
            [
                ("warn".to_string(), vec![text("first"), Value::Number(1.0)]),
                ("error".to_string(), vec![text("nested")]),
            ]
        );
        assert_eq!(
            *recorded.borrow(),
            [("warn".to_string(), vec![text("first"), Value::Number(1.0)])]
        );

        capture.restore();
        capture.dispatch("warn", &[text("after")], &mut original, &mut on_entry);
        assert_eq!(recorded.borrow().len(), 1);
    }

    #[test]
    fn huge_messages_are_bounded_before_redaction_and_keep_secrets_near_the_cut_redacted() {
        let before_secret = "a-".repeat((DIAGNOSTIC_ENTRY_MAX_LENGTH - 200) / 2);
        let huge = format!(
            "{before_secret} token=secret-value {}",
            "b-".repeat(1_500_000)
        );
        let message = format_diagnostic_message(&[text("Response body"), text(&huge)]);
        assert!(message.contains(" token=<redacted> "), "{message:.200}");
        assert!(!message.contains("secret-value"));
        assert!(
            message.chars().count() < DIAGNOSTIC_ENTRY_MAX_LENGTH + 50,
            "{} characters",
            message.chars().count()
        );
        assert!(message.contains("… ("), "{message:.200}");
        assert!(message.ends_with("more characters)"), "{message:.200}");

        assert_eq!(
            redact_diagnostic_text(&format!("https://example.com/a?b=c{}", ")".repeat(8000))),
            format!("https://example.com/a?<redacted>{}", ")".repeat(8000))
        );
    }

    #[test]
    fn log_buffer_keeps_only_the_newest_entries() {
        let mut log = DiagnosticLog::new(2);
        for time in 0..3 {
            log.add(create_diagnostic_entry("log", "test", &[text("hi")], time));
        }
        assert_eq!(log.entries().len(), 2);
        assert_eq!(log.entries()[0].time, 1);
        log.clear();
        assert!(log.entries().is_empty());
    }

    #[test]
    fn entry_lines_carry_an_iso_time_and_padded_level() {
        let entry = DiagnosticLogEntry {
            time: 0,
            level: "warn".to_string(),
            source: "main".to_string(),
            message: "careful".to_string(),
        };
        assert_eq!(
            format_diagnostic_entry(&entry),
            "1970-01-01T00:00:00.000Z WARN  [main] careful"
        );
    }
}
