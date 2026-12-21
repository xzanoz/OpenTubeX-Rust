//! Search engine settings, ported from `src/searchEngines.js`.
//! The unit tests below mirror `tests/unit/search-engines.test.mjs`.
//!
//! Without dependencies there is no WHATWG URL or JSON parser to lean
//! on, so this carries small ones for what these functions rely on.
//! The URL parser covers special schemes (`http:`, `https:`, `ftp:`,
//! `ws:`, `wss:`): scheme and host lowercasing, missing or extra
//! slashes and backslashes after the scheme, credentials, default
//! port removal, and percent-encoded ASCII in the host. It does not
//! do IDNA/punycode or IPv4 shorthand forms, so a template whose host
//! needs those validates here but its favicon origin keeps the host
//! as written. The JSON parser reads the stored setting; a lone
//! surrogate in a string becomes U+FFFD, as a Rust `String` cannot
//! hold one, and nesting deeper than 128 levels is treated as
//! invalid JSON. Both fall back to the built-ins, like a parse error
//! in the original.
//!
//! The JavaScript `parseSearchEngines` also accepts an already parsed
//! value of any type. Here that is [`parse_search_engines`] over
//! [`RawSearchEngine`]s, whose `Option` fields stand for values that
//! are absent or of the wrong type; anything that is not an array of
//! entries is an empty slice.

/// A built-in search engine, as in the JavaScript
/// `DEFAULT_SEARCH_ENGINES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchEngineDefinition {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub enabled: bool,
}

pub const DEFAULT_SEARCH_ENGINES: [SearchEngineDefinition; 4] = [
    SearchEngineDefinition {
        id: "duckduckgo",
        name: "DuckDuckGo",
        url: "https://duckduckgo.com/?q=%s",
        enabled: false,
    },
    SearchEngineDefinition {
        id: "startpage",
        name: "Startpage",
        url: "https://www.startpage.com/sp/search?query=%s",
        enabled: false,
    },
    SearchEngineDefinition {
        id: "qwant",
        name: "Qwant",
        url: "https://www.qwant.com/?q=%s",
        enabled: false,
    },
    SearchEngineDefinition {
        id: "brave",
        name: "Brave Search",
        url: "https://search.brave.com/search?q=%s",
        enabled: false,
    },
];

/// The JavaScript `DEFAULT_SEARCH_ENGINES_SETTING`:
/// `JSON.stringify(DEFAULT_SEARCH_ENGINES)`.
pub const DEFAULT_SEARCH_ENGINES_SETTING: &str = "[{\"id\":\"duckduckgo\",\"name\":\"DuckDuckGo\",\"url\":\"https://duckduckgo.com/?q=%s\",\"enabled\":false},{\"id\":\"startpage\",\"name\":\"Startpage\",\"url\":\"https://www.startpage.com/sp/search?query=%s\",\"enabled\":false},{\"id\":\"qwant\",\"name\":\"Qwant\",\"url\":\"https://www.qwant.com/?q=%s\",\"enabled\":false},{\"id\":\"brave\",\"name\":\"Brave Search\",\"url\":\"https://search.brave.com/search?q=%s\",\"enabled\":false}]";

pub const MAX_CUSTOM_SEARCH_ENGINES: usize = 20;

/// A search engine after parsing: built-ins with their canonical
/// details, or a valid custom engine. `icon` is always empty here;
/// the renderer resolves it from the URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEngine {
    pub id: String,
    pub name: String,
    pub url: String,
    pub icon: String,
    pub enabled: bool,
}

/// A stored entry as it may arrive: any field can be absent or of
/// the wrong type, which the `Option`s stand for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawSearchEngine {
    pub id: Option<String>,
    pub name: Option<String>,
    pub url: Option<String>,
    pub enabled: Option<bool>,
}

/// Whether `value` is an `http:` or `https:` URL template with a
/// `%s` placeholder for the query.
pub fn is_valid_search_url_template(value: &str) -> bool {
    if !value.contains("%s") {
        return false;
    }
    // The original replaces only the first placeholder before parsing.
    match parse_special_url(&value.replacen("%s", "query", 1)) {
        Some((scheme, _)) => scheme == "https" || scheme == "http",
        None => false,
    }
}

fn is_valid_custom_engine(engine: &RawSearchEngine) -> bool {
    let (Some(id), Some(name), Some(url), Some(_)) =
        (&engine.id, &engine.name, &engine.url, &engine.enabled)
    else {
        return false;
    };
    id.starts_with("custom-")
        && !js_trim(name).is_empty()
        // JavaScript string length counts UTF-16 code units.
        && name.encode_utf16().count() <= 50
        && is_valid_search_url_template(url)
}

/// Keep built-in engine details canonical while preserving enabled
/// states and accepting valid custom engines.
pub fn parse_search_engines(entries: &[RawSearchEngine]) -> Vec<SearchEngine> {
    let mut engines: Vec<SearchEngine> = DEFAULT_SEARCH_ENGINES
        .iter()
        .map(|engine| SearchEngine {
            id: engine.id.to_string(),
            name: engine.name.to_string(),
            url: engine.url.to_string(),
            icon: String::new(),
            // The last stored entry with an ID wins, as in the
            // original's `Map`; a non-boolean `enabled` is absent here.
            enabled: entries
                .iter()
                .rev()
                .find(|entry| entry.id.as_deref() == Some(engine.id))
                .and_then(|entry| entry.enabled)
                .unwrap_or(engine.enabled),
        })
        .collect();

    engines.extend(
        entries
            .iter()
            .filter(|entry| is_valid_custom_engine(entry))
            .take(MAX_CUSTOM_SEARCH_ENGINES)
            .map(|entry| SearchEngine {
                id: entry.id.clone().unwrap(),
                name: js_trim(entry.name.as_deref().unwrap()).to_string(),
                url: entry.url.clone().unwrap(),
                icon: String::new(),
                enabled: entry.enabled.unwrap(),
            }),
    );
    engines
}

/// [`parse_search_engines`] for the stored setting: a JSON string.
/// Invalid JSON, or JSON that is not an array, leaves the built-ins,
/// as in the original.
pub fn parse_search_engines_setting(setting: &str) -> Vec<SearchEngine> {
    parse_search_engines(&parse_setting_entries(setting).unwrap_or_default())
}

/// Resolve favicons directly from the search provider instead of
/// sharing the custom engine's hostname with a third-party favicon
/// service. Empty when the template has no usable origin.
pub fn get_favicon_url(search_url: &str) -> String {
    match parse_special_url(&search_url.replace("%s", "query")) {
        Some((_, origin)) => format!("{origin}/favicon.ico"),
        None => String::new(),
    }
}

/// The template with every `%s` replaced by the query, encoded as
/// JavaScript's `encodeURIComponent` encodes it.
pub fn build_search_url(template: &str, query: &str) -> String {
    template.replace("%s", &encode_uri_component(query))
}

/// JavaScript `encodeURIComponent`: leaves `A-Z a-z 0-9 - _ . ! ~ * '
/// ( )` unescaped and percent-encodes every other UTF-8 byte with
/// uppercase hex.
fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// JavaScript `String.prototype.trim`, whose whitespace set differs
/// slightly from Rust's (it includes U+FEFF, for one).
fn js_trim(value: &str) -> &str {
    value.trim_matches(|ch: char| {
        matches!(
            ch,
            '\t' | '\n'
                | '\u{000b}'
                | '\u{000c}'
                | '\r'
                | ' '
                | '\u{00a0}'
                | '\u{1680}'
                | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// Parses a special-scheme URL far enough to validate it and report
/// its origin (`scheme://host[:port]`, credentials dropped, default
/// port removed), or `None` where `new URL` would throw or the
/// origin would be opaque.
fn parse_special_url(value: &str) -> Option<(String, String)> {
    // The URL parser removes tabs and newlines anywhere, then trims
    // leading and trailing C0 controls and spaces.
    let cleaned: String = value
        .chars()
        .filter(|ch| !matches!(ch, '\t' | '\n' | '\r'))
        .collect();
    let cleaned = cleaned.trim_matches(|ch: char| ch <= ' ');
    let (scheme, rest) = cleaned.split_once(':')?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next()?.is_ascii_alphabetic()
        || !scheme_chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        "ftp" => 21,
        // Other schemes have an opaque origin, which the favicon
        // lookup cannot use, and are not valid search templates.
        _ => return None,
    };

    // For special schemes a backslash counts as a slash outside the
    // query and fragment, and any number of slashes (or none) may
    // precede the host.
    let authority_end = rest.find(['?', '#']).unwrap_or(rest.len());
    let rest: String = rest[..authority_end].replace('\\', "/") + &rest[authority_end..];
    let rest = rest.trim_start_matches('/');
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    // Credentials end at the last `@`; what precedes it is dropped.
    let host_port = authority.rsplit('@').next().unwrap();

    let (host, port) = if let Some(ipv6) = host_port.strip_prefix('[') {
        let (host, after) = ipv6.split_once(']')?;
        if host.is_empty()
            || !host
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() || matches!(ch, ':' | '.'))
        {
            return None;
        }
        let port = match after.strip_prefix(':') {
            Some(port) => Some(port),
            None if after.is_empty() => None,
            None => return None,
        };
        (format!("[{}]", host.to_ascii_lowercase()), port)
    } else {
        let (host, port) = match host_port.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        };
        (parse_host(host)?, port)
    };
    let port = match port {
        None | Some("") => None,
        Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => {
            let port: u32 = port.parse().ok()?;
            if port > 65535 {
                return None;
            }
            (port != default_port).then_some(port)
        }
        Some(_) => return None,
    };

    let origin = match port {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    };
    Some((scheme, origin))
}

/// Lowercases a host and decodes percent-encoded ASCII, rejecting
/// the code points the URL parser forbids in a host.
fn parse_host(host: &str) -> Option<String> {
    if host.is_empty() {
        return None;
    }
    let mut decoded = Vec::with_capacity(host.len());
    let bytes = host.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = host.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let host = String::from_utf8(decoded).ok()?;
    if host.chars().any(|ch| {
        ch <= ' '
            || matches!(
                ch,
                '#' | '/' | ':' | '<' | '>' | '?' | '@' | '[' | '\\' | ']' | '^' | '|'
            )
    }) {
        return None;
    }
    Some(host.to_lowercase())
}

/// The entries of a stored setting, or `None` where `JSON.parse`
/// would throw or the result is not an array. Non-object entries
/// become empty [`RawSearchEngine`]s, which the caller then ignores
/// exactly as the original ignores them.
fn parse_setting_entries(setting: &str) -> Option<Vec<RawSearchEngine>> {
    let mut parser = JsonParser {
        chars: setting.chars().peekable(),
    };
    parser.skip_whitespace();
    if parser.next() != Some('[') {
        return None;
    }
    let mut entries = Vec::new();
    parser.skip_whitespace();
    if parser.peek() == Some(']') {
        parser.next();
    } else {
        loop {
            entries.push(parser.parse_entry()?);
            parser.skip_whitespace();
            match parser.next() {
                Some(',') => parser.skip_whitespace(),
                Some(']') => break,
                _ => return None,
            }
        }
    }
    parser.skip_whitespace();
    parser.chars.next().is_none().then_some(entries)
}

struct JsonParser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl JsonParser<'_> {
    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }

    fn next(&mut self) -> Option<char> {
        self.chars.next()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.next();
        }
    }

    fn expect(&mut self, expected: &str) -> Option<()> {
        for ch in expected.chars() {
            if self.next() != Some(ch) {
                return None;
            }
        }
        Some(())
    }

    /// One array entry: an object's known fields, or an empty entry
    /// for any other JSON value.
    fn parse_entry(&mut self) -> Option<RawSearchEngine> {
        if self.peek() != Some('{') {
            self.skip_value(0)?;
            return Some(RawSearchEngine::default());
        }
        self.next();
        let mut entry = RawSearchEngine::default();
        self.skip_whitespace();
        if self.peek() == Some('}') {
            self.next();
            return Some(entry);
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.next() != Some(':') {
                return None;
            }
            self.skip_whitespace();
            // A repeated key overwrites, as in `JSON.parse`, even
            // when the later value has the wrong type.
            match key.as_str() {
                "id" => entry.id = self.parse_string_value()?,
                "name" => entry.name = self.parse_string_value()?,
                "url" => entry.url = self.parse_string_value()?,
                "enabled" => {
                    entry.enabled = match self.peek() {
                        Some('t') => {
                            self.expect("true")?;
                            Some(true)
                        }
                        Some('f') => {
                            self.expect("false")?;
                            Some(false)
                        }
                        _ => {
                            self.skip_value(0)?;
                            None
                        }
                    }
                }
                _ => self.skip_value(0)?,
            }
            self.skip_whitespace();
            match self.next() {
                Some(',') => {}
                Some('}') => return Some(entry),
                _ => return None,
            }
        }
    }

    /// A string value, or `None` for any other JSON value.
    fn parse_string_value(&mut self) -> Option<Option<String>> {
        if self.peek() == Some('"') {
            self.parse_string().map(Some)
        } else {
            self.skip_value(0)?;
            Some(None)
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.next() != Some('"') {
            return None;
        }
        let mut value = String::new();
        loop {
            match self.next()? {
                '"' => return Some(value),
                '\\' => match self.next()? {
                    '"' => value.push('"'),
                    '\\' => value.push('\\'),
                    '/' => value.push('/'),
                    'b' => value.push('\u{0008}'),
                    'f' => value.push('\u{000c}'),
                    'n' => value.push('\n'),
                    'r' => value.push('\r'),
                    't' => value.push('\t'),
                    'u' => {
                        let first = self.parse_hex4()?;
                        if (0xd800..0xdc00).contains(&first) {
                            // A high surrogate pairs with a following
                            // `\uDC00`–`\uDFFF`; alone it is U+FFFD.
                            let paired = if self.peek() == Some('\\') {
                                let mut lookahead = self.chars.clone();
                                lookahead.next();
                                if lookahead.next() == Some('u') {
                                    self.next();
                                    self.next();
                                    match self.parse_hex4() {
                                        Some(second) if (0xdc00..0xe000).contains(&second) => {
                                            char::from_u32(
                                                0x10000
                                                    + ((first - 0xd800) << 10)
                                                    + (second - 0xdc00),
                                            )
                                        }
                                        _ => None,
                                    }
                                } else {
                                    None
                                }
                            } else {
                                None
                            };
                            value.push(paired.unwrap_or('\u{fffd}'));
                        } else {
                            value.push(char::from_u32(first).unwrap_or('\u{fffd}'));
                        }
                    }
                    _ => return None,
                },
                ch if ch < ' ' => return None,
                ch => value.push(ch),
            }
        }
    }

    fn parse_hex4(&mut self) -> Option<u32> {
        let mut value = 0;
        for _ in 0..4 {
            value = value * 16 + self.next()?.to_digit(16)?;
        }
        Some(value)
    }

    /// Skips any JSON value, validating its syntax.
    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth > 128 {
            return None;
        }
        self.skip_whitespace();
        match self.peek()? {
            '"' => self.parse_string().map(|_| ()),
            '{' => {
                self.next();
                self.skip_whitespace();
                if self.peek() == Some('}') {
                    self.next();
                    return Some(());
                }
                loop {
                    self.skip_whitespace();
                    self.parse_string()?;
                    self.skip_whitespace();
                    if self.next() != Some(':') {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    self.skip_whitespace();
                    match self.next() {
                        Some(',') => {}
                        Some('}') => return Some(()),
                        _ => return None,
                    }
                }
            }
            '[' => {
                self.next();
                self.skip_whitespace();
                if self.peek() == Some(']') {
                    self.next();
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    self.skip_whitespace();
                    match self.next() {
                        Some(',') => {}
                        Some(']') => return Some(()),
                        _ => return None,
                    }
                }
            }
            't' => self.expect("true"),
            'f' => self.expect("false"),
            'n' => self.expect("null"),
            '-' | '0'..='9' => self.skip_number(),
            _ => None,
        }
    }

    fn skip_number(&mut self) -> Option<()> {
        if self.peek() == Some('-') {
            self.next();
        }
        match self.next()? {
            '0' => {}
            '1'..='9' => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.next();
                }
            }
            _ => return None,
        }
        if self.peek() == Some('.') {
            self.next();
            if !matches!(self.peek(), Some('0'..='9')) {
                return None;
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.next();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.next();
            if matches!(self.peek(), Some('+' | '-')) {
                self.next();
            }
            if !matches!(self.peek(), Some('0'..='9')) {
                return None;
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.next();
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(
        id: Option<&str>,
        name: Option<&str>,
        url: Option<&str>,
        enabled: Option<bool>,
    ) -> RawSearchEngine {
        RawSearchEngine {
            id: id.map(str::to_string),
            name: name.map(str::to_string),
            url: url.map(str::to_string),
            enabled,
        }
    }

    // Mirrors tests/unit/search-engines.test.mjs.
    #[test]
    fn uses_canonical_built_ins_and_preserves_their_enabled_states() {
        let engines = parse_search_engines_setting(
            r#"[{"id":"duckduckgo","name":"Changed","url":"https://example.com/?q=%s","enabled":false}]"#,
        );

        assert_eq!(engines.len(), DEFAULT_SEARCH_ENGINES.len());
        assert_eq!(
            engines[0],
            SearchEngine {
                id: "duckduckgo".to_string(),
                name: "DuckDuckGo".to_string(),
                url: "https://duckduckgo.com/?q=%s".to_string(),
                icon: String::new(),
                enabled: false,
            }
        );
    }

    #[test]
    fn accepts_valid_custom_engines_and_rejects_unsafe_templates() {
        let engines = parse_search_engines(&[
            raw(
                Some("custom-valid"),
                Some("Example"),
                Some("https://example.com/search?q=%s"),
                Some(true),
            ),
            raw(
                Some("custom-unsafe"),
                Some("Unsafe"),
                Some("javascript:alert(%s)"),
                Some(true),
            ),
        ]);

        assert_eq!(
            engines.last().unwrap(),
            &SearchEngine {
                id: "custom-valid".to_string(),
                name: "Example".to_string(),
                url: "https://example.com/search?q=%s".to_string(),
                icon: String::new(),
                enabled: true,
            }
        );
        assert!(!engines.iter().any(|engine| engine.id == "custom-unsafe"));
    }

    #[test]
    fn validates_reusable_http_search_url_templates() {
        assert!(is_valid_search_url_template(
            "https://example.com/search?q=%s"
        ));
        assert!(!is_valid_search_url_template("https://example.com/search"));
        assert!(!is_valid_search_url_template("javascript:alert(%s)"));
    }

    #[test]
    fn encodes_selected_text_when_building_the_search_url() {
        assert_eq!(
            build_search_url("https://example.com/?q=%s", "privacy & cats"),
            "https://example.com/?q=privacy%20%26%20cats"
        );
    }

    #[test]
    fn invalid_or_non_array_settings_leave_the_built_ins() {
        for setting in ["not json", "{}", "null", "42", "[{\"id\":}]", "[] trailing"] {
            let engines = parse_search_engines_setting(setting);
            assert_eq!(engines.len(), DEFAULT_SEARCH_ENGINES.len(), "{setting}");
            assert!(engines.iter().all(|engine| !engine.enabled), "{setting}");
        }
        // The default setting round-trips to the built-ins.
        assert_eq!(
            parse_search_engines_setting(DEFAULT_SEARCH_ENGINES_SETTING).len(),
            DEFAULT_SEARCH_ENGINES.len()
        );
    }

    #[test]
    fn custom_engines_are_trimmed_capped_and_checked() {
        let mut entries: Vec<RawSearchEngine> = (0..25)
            .map(|index| {
                raw(
                    Some(&format!("custom-{index}")),
                    Some("  Example  "),
                    Some("https://example.com/?q=%s"),
                    Some(true),
                )
            })
            .collect();
        entries.push(raw(
            Some("custom-blank"),
            Some("   "),
            Some("https://example.com/?q=%s"),
            Some(true),
        ));
        entries.push(raw(
            Some("custom-long"),
            Some(&"x".repeat(51)),
            Some("https://example.com/?q=%s"),
            Some(true),
        ));
        entries.push(raw(
            Some("other"),
            Some("Other"),
            Some("https://example.com/?q=%s"),
            Some(true),
        ));

        let engines = parse_search_engines(&entries);
        assert_eq!(
            engines.len(),
            DEFAULT_SEARCH_ENGINES.len() + MAX_CUSTOM_SEARCH_ENGINES
        );
        assert_eq!(engines[DEFAULT_SEARCH_ENGINES.len()].name, "Example");
    }

    #[test]
    fn stored_enabled_state_needs_a_boolean_and_the_last_entry_wins() {
        let engines = parse_search_engines_setting(
            r#"[{"id":"brave","enabled":true},{"id":"brave","enabled":"yes"},{"id":"qwant","enabled":true},42,null]"#,
        );
        let enabled = |id: &str| {
            engines
                .iter()
                .find(|engine| engine.id == id)
                .unwrap()
                .enabled
        };
        // The later non-boolean overwrites the earlier `true`, so the
        // default applies again.
        assert!(!enabled("brave"));
        assert!(enabled("qwant"));
    }

    #[test]
    fn favicon_comes_from_the_providers_own_origin() {
        assert_eq!(
            get_favicon_url("https://search.example.com/find?q=%s"),
            "https://search.example.com/favicon.ico"
        );
        assert_eq!(
            get_favicon_url("https://user:pass@EXAMPLE.com:8443/find?q=%s"),
            "https://example.com:8443/favicon.ico"
        );
        assert_eq!(
            get_favicon_url("https://example.com:443/find?q=%s"),
            "https://example.com/favicon.ico"
        );
        assert_eq!(get_favicon_url("javascript:alert(%s)"), "");
        assert_eq!(get_favicon_url("not a url"), "");
    }

    #[test]
    fn url_templates_follow_the_url_parser() {
        assert!(is_valid_search_url_template("HTTPS://EXAMPLE.COM/?q=%s"));
        assert!(is_valid_search_url_template("https:example.com/?q=%s"));
        assert!(is_valid_search_url_template(
            "http://example.com:8080/?q=%s"
        ));
        assert!(!is_valid_search_url_template(
            "https://example.com:99999/?q=%s"
        ));
        assert!(!is_valid_search_url_template("https://exa mple.com/?q=%s"));
        assert!(!is_valid_search_url_template("https://?q=%s"));
        assert!(!is_valid_search_url_template("ftp://example.com/?q=%s"));
    }
}
