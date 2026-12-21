//! Port of `src/apiBackends.js`: which API backend serves requests,
//! and how Invidious and Yattee server addresses are normalized.
//!
//! Without a URL dependency this carries a small parser for the
//! WHATWG URL behavior these functions rely on: scheme and host
//! lowercasing, default-port removal, credentials in the authority,
//! backslashes and missing slashes after special schemes (`http:`,
//! `https:` and friends), dot segments, and percent-encoding of
//! spaces and non-ASCII in paths. It does not do IDNA/punycode,
//! IPv4 shorthand forms, or `file:` URLs beyond parsing them as
//! authority URLs; instance and server addresses are ordinary
//! `http(s)` URLs, where it matches the original.

/// Invidious and Yattee servers share the Invidious-compatible API.
pub fn uses_invidious_api(backend: &str) -> bool {
    backend == "invidious" || backend == "yattee"
}

/// The local API, or the Invidious-compatible API of an Invidious
/// instance or Yattee server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Local,
    Invidious,
}

/// The APIs to request data from, in order: the preferred one and, if
/// the user allows falling back, the other one. Builds without the
/// local API use only the Invidious-compatible API.
pub fn get_api_order(backend: &str, fallback: bool, supports_local_api: bool) -> Vec<Api> {
    if !supports_local_api {
        return vec![Api::Invidious];
    }
    let order = if uses_invidious_api(backend) {
        [Api::Invidious, Api::Local]
    } else {
        [Api::Local, Api::Invidious]
    };
    order[..if fallback { 2 } else { 1 }].to_vec()
}

/// The original's default for `supportsLocalApi`,
/// `!!process.env.SUPPORTS_LOCAL_API`, read from the environment at
/// runtime instead of build time.
pub fn supports_local_api_from_env() -> bool {
    std::env::var_os("SUPPORTS_LOCAL_API").is_some_and(|value| !value.is_empty())
}

/// [`get_api_order`] with [`supports_local_api_from_env`], like the
/// original's default parameter.
pub fn get_api_order_from_env(backend: &str, fallback: bool) -> Vec<Api> {
    get_api_order(backend, fallback, supports_local_api_from_env())
}

/// Whether an Invidious instance serves requests as the preferred or
/// fallback backend.
pub fn uses_invidious_instance(backend: &str, fallback: bool) -> bool {
    backend == "invidious" || (fallback && backend == "local")
}

/// The server URL without credentials or a trailing slash, or an
/// empty string if it is invalid. Only `http:` and `https:` servers
/// count, and any query or fragment is dropped.
pub fn normalize_yattee_server_url(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    match parse_url(value) {
        Some(mut url) if url.scheme == "http" || url.scheme == "https" => {
            url.query = None;
            url.fragment = None;
            strip_trailing_slashes(&url.serialize_without_credentials())
        }
        _ => String::new(),
    }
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

    // Mirrors the apiBackends cases of tests/unit/api-fallback.test.mjs,
    // tests/unit/yattee.test.mjs and tests/unit/invidious-instance.test.mjs.
    #[test]
    fn orders_the_apis_by_preference_fallback_setting_and_build_support() {
        assert_eq!(
            get_api_order("local", true, true),
            [Api::Local, Api::Invidious]
        );
        assert_eq!(get_api_order("local", false, true), [Api::Local]);
        assert_eq!(
            get_api_order("invidious", true, true),
            [Api::Invidious, Api::Local]
        );
        assert_eq!(
            get_api_order("yattee", true, true),
            [Api::Invidious, Api::Local]
        );
        assert_eq!(get_api_order("yattee", false, true), [Api::Invidious]);
        for backend in ["local", "invidious", "yattee"] {
            assert_eq!(get_api_order(backend, true, false), [Api::Invidious]);
        }
        assert!(uses_invidious_api("invidious") && uses_invidious_api("yattee"));
        assert!(!uses_invidious_api("local"));
        assert!(uses_invidious_instance("invidious", false));
        assert!(uses_invidious_instance("local", true));
        assert!(!uses_invidious_instance("local", false));
        assert!(!uses_invidious_instance("yattee", true));
    }

    #[test]
    fn server_urls_are_normalized_without_credentials_queries_or_trailing_slashes() {
        assert_eq!(
            normalize_yattee_server_url(" https://user:secret@yattee.example/path/?a=1#x "),
            "https://yattee.example/path"
        );
        assert_eq!(
            normalize_yattee_server_url("http://192.168.1.5:8085///"),
            "http://192.168.1.5:8085"
        );
        for invalid in ["", "yattee.example", "ftp://yattee.example", "not a url"] {
            assert_eq!(normalize_yattee_server_url(invalid), "", "{invalid}");
        }
    }

    #[test]
    fn normalizes_invidious_urls_before_constructing_image_proxies() {
        for (input, expected) in [
            ("https://invidious.test/", "https://invidious.test"),
            (
                "https://INVIDIOUS.test:443/proxy/",
                "https://invidious.test/proxy",
            ),
            // Credentials are their own setting, so the address never shows them
            (
                "https://user:password@invidious.test/proxy/",
                "https://invidious.test/proxy",
            ),
            // No URL at all: the value as it is
            ("invidious", "invidious"),
        ] {
            assert_eq!(normalize_invidious_instance_url(input), expected, "{input}");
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
                "€100%",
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
                    instance: instance.to_string(),
                    username: username.to_string(),
                    password: password.to_string(),
                }),
                "{input}"
            );
        }
        // The null case of the original has no Rust counterpart.
        for input in ["https://invidious.test/watch@later", "invidious", ""] {
            assert_eq!(
                split_invidious_instance_credentials(input),
                (input.to_string(), None),
                "{input}"
            );
        }
    }

    #[test]
    fn sends_the_saved_credentials_only_to_the_instance_they_belong_to() {
        // As the settings migration splits and saves an address with credentials
        let (instance, credentials) = split_invidious_instance_credentials(
            "https://user:%E2%82%AC100%25@INVIDIOUS.test/proxy//",
        );
        assert_eq!(instance, "https://invidious.test/proxy");
        let credentials = credentials.unwrap();
        assert_eq!(
            get_invidious_instance_credentials(Some(&credentials), &instance),
            Some(credentials.clone())
        );
        assert_eq!(
            get_invidious_instance_credentials(Some(&credentials), "https://other.test/proxy"),
            None
        );
        assert_eq!(get_invidious_instance_credentials(None, &instance), None);
        let empty = InvidiousInstanceCredentials {
            username: String::new(),
            password: String::new(),
            ..credentials
        };
        assert_eq!(
            get_invidious_instance_credentials(Some(&empty), &instance),
            None
        );
        // A saved password that is not a string cannot be represented
        // here; rejecting it is the caller's shape check.
    }
}
