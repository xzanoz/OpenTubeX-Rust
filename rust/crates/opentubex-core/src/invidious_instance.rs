//! The current Invidious instance state, ported from
//! `src/renderer/store/modules/invidious.js` (the mutation and the
//! authorization getter), with the `apiBackends.js` helpers they use
//! and `youtubeImageUrlToInvidious` from
//! `src/renderer/helpers/api/invidious-feed-parsers.js`.
//! The unit tests below mirror `tests/unit/invidious-instance.test.mjs`.
//!
//! Fetching the instance list stays with the caller.

/// The store state this module keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvidiousInstanceState {
    pub current_invidious_instance: String,
    pub current_invidious_instance_url: String,
    pub invidious_instances_list: Option<Vec<String>>,
}

impl InvidiousInstanceState {
    /// `setCurrentInvidiousInstance`: the credentials are a separate
    /// setting, so the address never shows them.
    pub fn set_current_invidious_instance(&mut self, value: &str) {
        let (instance, _) = split_invidious_instance_credentials(value);
        self.current_invidious_instance_url = normalize_invidious_instance_url(&instance);
        self.current_invidious_instance = instance;
    }

    /// `getCurrentInvidiousInstanceAuthorization`: only the instance
    /// the saved credentials belong to receives them.
    pub fn current_invidious_instance_authorization(
        &self,
        saved: Option<&InvidiousInstanceCredentials>,
    ) -> Option<String> {
        let credentials =
            get_invidious_instance_credentials(saved, &self.current_invidious_instance_url)?;
        Some(format!(
            "Basic {}",
            base64_encode_utf8(&format!(
                "{}:{}",
                credentials.username, credentials.password
            ))
        ))
    }
}

/// Rewrite a YouTube image URL to the instance's image proxy, so
/// thumbnails and avatars are not requested from Google directly.
/// `current_instance` overrides the configured one; without it, a
/// server that does not proxy images (Yattee) leaves the URL alone.
pub fn youtube_image_url_to_invidious(
    url: Option<&str>,
    current_instance: Option<&str>,
    proxy_images: bool,
    configured_instance_url: &str,
) -> Option<String> {
    let url = url?;
    // Can be prefixed with `https://` or `//` (protocol relative).
    let url = match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    };
    let current_instance = match current_instance {
        Some(instance) => instance,
        None => {
            if !proxy_images {
                return Some(url);
            }
            configured_instance_url
        }
    };
    for host in [
        "yt3.ggpht.com",
        "yt4.ggpht.com",
        "yt3.googleusercontent.com",
    ] {
        if let Some(rest) = url
            .strip_prefix("https://")
            .and_then(|rest| rest.strip_prefix(host))
        {
            if rest.is_empty() || rest.starts_with(['/', '?', '#']) {
                return Some(format!("{current_instance}/ggpht{rest}"));
            }
        }
    }
    // i.ytimg.com, i1.ytimg.com, ... (`i\d*\.ytimg\.com`)
    if let Some(rest) = url.strip_prefix("https://i") {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if let Some(rest) = rest[digits..].strip_prefix(".ytimg.com") {
            if rest.is_empty() || rest.starts_with(['/', '?', '#']) {
                return Some(format!("{current_instance}/ggpht{rest}"));
            }
        }
    }
    Some(url)
}

/// `base64EncodeUtf8`: standard base64 of the UTF-8 bytes.
pub fn base64_encode_utf8(value: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = value.as_bytes();
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let indexes = [
            triple[0] >> 2,
            ((triple[0] & 0x03) << 4) | (triple[1] >> 4),
            ((triple[1] & 0x0f) << 2) | (triple[2] >> 6),
            triple[2] & 0x3f,
        ];
        for (position, index) in indexes.iter().enumerate() {
            if position <= chunk.len() {
                encoded.push(ALPHABET[*index as usize] as char);
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

/// The username and password of an Invidious instance behind HTTP
/// Basic authentication. They belong to the instance's address, so
/// other instances never receive them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvidiousInstanceCredentials {
    pub instance: String,
    pub username: String,
    pub password: String,
}

/// `decodeURIComponent`, falling back to the value as written when it
/// is not valid percent-encoded UTF-8.
fn decode_credential(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3);
            match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                Some(byte) => {
                    decoded.push(byte);
                    index += 3;
                }
                None => return value.to_string(),
            }
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| value.to_string())
}

/// The address that requests to an Invidious instance go to: the URL
/// without credentials or a trailing slash, or the value as it is if
/// it is no URL.
pub fn normalize_invidious_instance_url(value: &str) -> String {
    match parse_url(value) {
        Some(url) => strip_trailing_slashes(&url.serialize_without_credentials()),
        None => value.to_string(),
    }
}

/// Splits the credentials off an instance URL such as
/// `https://user:password@invidious.example`, which older versions
/// saved. Returns the URL without credentials, or the value as it is
/// if it has none.
pub fn split_invidious_instance_credentials(
    value: &str,
) -> (String, Option<InvidiousInstanceCredentials>) {
    let Some(url) = parse_url(value.trim()) else {
        return (value.to_string(), None);
    };
    if url.username.is_empty() && url.password.is_empty() {
        return (value.to_string(), None);
    }
    // URL percent-encodes credentials, but servers compare the raw values
    let username = decode_credential(&url.username);
    let password = decode_credential(&url.password);
    let instance = strip_trailing_slashes(&url.serialize_without_credentials());
    let credentials = InvidiousInstanceCredentials {
        instance: instance.clone(),
        username,
        password,
    };
    (instance, Some(credentials))
}

/// The saved credentials if they belong to `instance_url`, a
/// normalized instance URL. Saved values that are not credentials at
/// all are `None` here; the original checks the shape of an unknown
/// setting value, which the caller building the struct has done.
pub fn get_invidious_instance_credentials(
    credentials: Option<&InvidiousInstanceCredentials>,
    instance_url: &str,
) -> Option<InvidiousInstanceCredentials> {
    let credentials = credentials?;
    if credentials.instance != instance_url
        || instance_url.is_empty()
        || (credentials.username.is_empty() && credentials.password.is_empty())
    {
        return None;
    }
    Some(credentials.clone())
}

/// The original's `.replace(/\/+$/, '')` on the serialized URL.
fn strip_trailing_slashes(url: &str) -> String {
    url.trim_end_matches('/').to_string()
}

struct Url {
    scheme: String,
    username: String,
    password: String,
    /// `None` for opaque-path URLs such as `foo:bar`.
    host: Option<String>,
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl Url {
    fn serialize_without_credentials(&self) -> String {
        let mut serialized = format!("{}:", self.scheme);
        if let Some(host) = &self.host {
            serialized.push_str("//");
            serialized.push_str(host);
            if let Some(port) = self.port {
                serialized.push_str(&format!(":{port}"));
            }
        }
        serialized.push_str(&self.path);
        if let Some(query) = &self.query {
            serialized.push('?');
            serialized.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            serialized.push('#');
            serialized.push_str(fragment);
        }
        serialized
    }
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        "ftp" => Some(21),
        _ => None,
    }
}

fn is_special(scheme: &str) -> bool {
    matches!(scheme, "http" | "https" | "ws" | "wss" | "ftp" | "file")
}

/// Percent-encodes the characters the URL parser encodes in a path,
/// query or fragment: controls, spaces, non-ASCII, and `extra`.
fn percent_encode(value: &str, extra: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_graphic() && !extra.contains(character) {
            encoded.push(character);
        } else {
            let mut buffer = [0u8; 4];
            for byte in character.encode_utf8(&mut buffer).bytes() {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    encoded
}

/// Resolves `.` and `..` segments (including their `%2e` spellings)
/// in an authority URL's path, keeping a trailing slash where the
/// last segment was one of them or empty.
fn normalize_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let mut trailing_slash = false;
    for segment in path.split('/') {
        match segment.to_ascii_lowercase().as_str() {
            "" => trailing_slash = true,
            "." | "%2e" => trailing_slash = true,
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                segments.pop();
                trailing_slash = true;
            }
            _ => {
                segments.push(segment);
                trailing_slash = false;
            }
        }
    }
    let mut normalized = String::from("/");
    normalized.push_str(&segments.join("/"));
    if trailing_slash && !segments.is_empty() {
        normalized.push('/');
    }
    normalized
}

fn parse_url(input: &str) -> Option<Url> {
    // The URL parser removes tabs and newlines and trims leading and
    // trailing C0 controls and spaces.
    let input: String = input
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
        .collect();
    let input = input.trim_matches(|character: char| character <= ' ');

    let colon = input.find(':')?;
    let scheme = &input[..colon];
    let mut scheme_characters = scheme.chars();
    if !scheme_characters
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme_characters.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let rest = &input[colon + 1..];
    let special = is_special(&scheme);

    // Split off the fragment and query; they come last either way.
    let (rest, fragment) = match rest.split_once('#') {
        Some((rest, fragment)) => (rest, Some(percent_encode(fragment, "\"<>`"))),
        None => (rest, None),
    };
    let (rest, query) = match rest.split_once('?') {
        Some((rest, query)) => (rest, Some(percent_encode(query, "\"#<>"))),
        None => (rest, None),
    };

    if !special && !rest.starts_with("//") {
        // Opaque path, e.g. foo:bar. No authority, no credentials.
        if rest.is_empty() {
            return None;
        }
        return Some(Url {
            scheme,
            username: String::new(),
            password: String::new(),
            host: None,
            port: None,
            path: percent_encode(rest, "\"<>`^{}|"),
            query,
            fragment,
        });
    }

    // Special schemes accept missing slashes and backslashes where
    // the slashes belong: https:host, https:\\host.
    let rest = if special {
        rest.trim_start_matches(['/', '\\'])
    } else {
        &rest[2..]
    };
    let authority_end = rest
        .find(|character| character == '/' || (special && character == '\\'))
        .unwrap_or(rest.len());
    let (authority, path) = rest.split_at(authority_end);
    let path = if special {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };

    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (userinfo, host_port),
        None => ("", authority),
    };
    let (username, password) = match userinfo.split_once(':') {
        Some((username, password)) => (username, password),
        None => (userinfo, ""),
    };

    let (host, port) = if let Some(bracketed) = host_port.strip_prefix('[') {
        let (host, after) = bracketed.split_once(']')?;
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (format!("[{}]", host.to_ascii_lowercase()), port)
    } else {
        match host_port.split_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (host_port.to_string(), None),
        }
    };
    let port = match port {
        None | Some("") => None,
        Some(port) => {
            if !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let port: u32 = port.parse().ok()?;
            if port > u32::from(u16::MAX) {
                return None;
            }
            let port = port as u16;
            (Some(port) != default_port(&scheme)).then_some(port)
        }
    };

    let host = if special {
        if host.is_empty() && scheme != "file" {
            return None;
        }
        // Forbidden host code points; a space in the host is invalid,
        // not encoded. Percent-encoded hosts are decoded first.
        let decoded = decode_credential(&host);
        if decoded.chars().any(|c| {
            c <= ' '
                || matches!(
                    c,
                    '#' | '/' | ':' | '<' | '>' | '?' | '@' | '[' | '\\' | ']' | '^' | '|'
                )
        }) {
            return None;
        }
        decoded.to_ascii_lowercase()
    } else {
        percent_encode(&host, "\"#/:<>?@[\\]^|")
    };

    Some(Url {
        scheme,
        username: username.to_string(),
        password: password.to_string(),
        host: Some(host),
        port,
        path: percent_encode(&normalize_path(&path), "\"<>`^{}|"),
        query,
        fragment,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/invidious-instance.test.mjs.
    #[test]
    fn normalizes_selected_invidious_urls_before_constructing_image_proxies() {
        for (input, current, expected) in [
            (
                "https://invidious.test/",
                "https://invidious.test/",
                "https://invidious.test",
            ),
            (
                "https://INVIDIOUS.test:443/proxy/",
                "https://INVIDIOUS.test:443/proxy/",
                "https://invidious.test/proxy",
            ),
            // Credentials are their own setting, so the address never shows them.
            (
                "https://user:password@invidious.test/proxy/",
                "https://invidious.test/proxy",
                "https://invidious.test/proxy",
            ),
        ] {
            let mut state = InvidiousInstanceState::default();
            state.set_current_invidious_instance(input);
            assert_eq!(state.current_invidious_instance, current);
            assert_eq!(state.current_invidious_instance_url, expected);
            assert_eq!(
                youtube_image_url_to_invidious(
                    Some("https://yt3.ggpht.com/banner"),
                    None,
                    true,
                    &state.current_invidious_instance_url,
                )
                .as_deref(),
                Some(format!("{expected}/ggpht/banner").as_str())
            );
            // Comment authors can have avatars on yt4, which must not be
            // requested from Google directly.
            assert_eq!(
                youtube_image_url_to_invidious(
                    Some("https://yt4.ggpht.com/avatar"),
                    None,
                    true,
                    &state.current_invidious_instance_url,
                )
                .as_deref(),
                Some(format!("{expected}/ggpht/avatar").as_str())
            );
        }
    }

    #[test]
    fn splits_decoded_credentials_off_instance_urls_however_they_are_written() {
        for (input, instance, username, password) in [
            (
                "https://us er:p@ss w0rd@invidious.test/",
                "https://invidious.test",
                "us er",
                "p@ss w0rd",
            ),
            (
                "https://user:%E2%82%AC100%25@invidious.test/",
                "https://invidious.test",
                "user",
                "\u{20ac}100%",
            ),
            (
                "https://user:50%zz@invidious.test/",
                "https://invidious.test",
                "user",
                "50%zz",
            ),
            (
                "https:user:pass@invidious.test",
                "https://invidious.test",
                "user",
                "pass",
            ),
            (
                "https:\\\\user@invidious.test/proxy/",
                "https://invidious.test/proxy",
                "user",
                "",
            ),
        ] {
            let (split_instance, credentials) = split_invidious_instance_credentials(input);
            assert_eq!(split_instance, instance, "{input}");
            assert_eq!(
                credentials,
                Some(InvidiousInstanceCredentials {
                    instance: instance.to_owned(),
                    username: username.to_owned(),
                    password: password.to_owned(),
                }),
                "{input}"
            );
        }
        for input in ["https://invidious.test/watch@later", "invidious", ""] {
            assert_eq!(
                split_invidious_instance_credentials(input),
                (input.to_owned(), None)
            );
        }
    }

    #[test]
    fn sends_the_saved_credentials_only_to_the_instance_they_belong_to() {
        // As the settings migration splits and saves an address with credentials.
        let (instance, credentials) = split_invidious_instance_credentials(
            "https://user:%E2%82%AC100%25@INVIDIOUS.test/proxy//",
        );
        let credentials = credentials.expect("credentials");
        let mut state = InvidiousInstanceState::default();
        state.set_current_invidious_instance(&instance);
        assert_eq!(
            state.current_invidious_instance_authorization(Some(&credentials)),
            Some(format!("Basic {}", base64_encode_utf8("user:\u{20ac}100%")))
        );

        state.set_current_invidious_instance("https://other.test/proxy");
        assert_eq!(
            state.current_invidious_instance_authorization(Some(&credentials)),
            None
        );
        state.set_current_invidious_instance(&instance);
        // Saved values that are not credentials (null, '', a numeric
        // password in the original) reach here as `None`.
        assert_eq!(state.current_invidious_instance_authorization(None), None);
        let empty = InvidiousInstanceCredentials {
            username: String::new(),
            password: String::new(),
            ..credentials
        };
        assert_eq!(
            state.current_invidious_instance_authorization(Some(&empty)),
            None
        );
    }
}
