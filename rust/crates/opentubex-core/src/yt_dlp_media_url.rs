//! Port of `src/ytDlpMediaUrl.js`. There is no JavaScript unit test
//! for this module on its own; the tests below cover the branches of
//! the source function.
//!
//! The caller passes `Some(value)` for a string and `None` for any
//! other value, which the source rejects. The source parses with the
//! WHATWG `URL` parser; with no dependencies, this port implements
//! the `http:`/`https:` authority rules the source's checks rely on
//! (scheme, host, port, and empty username and password). It is
//! stricter than `URL` in two places, rejecting rather than
//! normalizing: a non-ASCII or percent-encoded host, which `URL`
//! punycodes or decodes, and control characters anywhere in the
//! value, which `URL` strips or percent-encodes. A caller holding
//! such a URL normalizes it before asking.

use std::net::Ipv6Addr;

/// The source's length limit, in UTF-16 code units as JavaScript
/// counts string length.
const MAX_LENGTH: usize = 8192;

/// Whether a value is an `http:` or `https:` URL without credentials,
/// short enough and without whitespace, as a yt-dlp media URL must
/// be.
pub fn is_yt_dlp_media_url(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    if value.encode_utf16().count() > MAX_LENGTH
        || value.chars().any(is_javascript_whitespace)
        || value.chars().any(|character| character.is_control())
    {
        return false;
    }
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    // For these special schemes the parser treats slashes and
    // backslashes before the authority alike, and needs none of them:
    // `http:example.com`, `http:/example.com`, and
    // `http://example.com` all name the same host.
    let rest = rest.trim_start_matches(['/', '\\']);
    let authority_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return false;
    }
    // Credentials end at the last `@`. The source requires an empty
    // username and password, so the userinfo may only be empty or a
    // lone colon.
    let host_port = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => {
            if !userinfo.is_empty() && userinfo != ":" {
                return false;
            }
            host_port
        }
        None => authority,
    };
    is_valid_host_port(host_port)
}

/// The characters JavaScript's `\s` matches.
fn is_javascript_whitespace(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn is_valid_host_port(host_port: &str) -> bool {
    if let Some(rest) = host_port.strip_prefix('[') {
        // An IPv6 literal, with an optional port after the bracket.
        let Some((address, after)) = rest.split_once(']') else {
            return false;
        };
        if address.parse::<Ipv6Addr>().is_err() {
            return false;
        }
        return match after.strip_prefix(':') {
            Some(port) => is_valid_port(port),
            None => after.is_empty(),
        };
    }
    let (host, port) = match host_port.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (host_port, None),
    };
    if let Some(port) = port {
        if !is_valid_port(port) {
            return false;
        }
    }
    is_valid_host(host)
}

/// An empty port is allowed, as `URL` drops it; otherwise decimal
/// digits naming a port in range.
fn is_valid_port(port: &str) -> bool {
    port.is_empty()
        || (!port.is_empty()
            && port.bytes().all(|byte| byte.is_ascii_digit())
            && port.parse::<u32>().is_ok_and(|port| port <= 65535))
}

fn is_valid_host(host: &str) -> bool {
    if host.is_empty()
        || !host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
    {
        return false;
    }
    // A host whose last label is a number is parsed as an IPv4
    // address by `URL`, and rejected when it is not one.
    let labels: Vec<&str> = host.split('.').collect();
    let last = if labels.last() == Some(&"") && labels.len() > 1 {
        &labels[..labels.len() - 1]
    } else {
        &labels[..]
    };
    match last.last() {
        Some(label) if parse_ipv4_number(label).is_some() => is_valid_ipv4(last),
        _ => true,
    }
}

/// One IPv4 part as `URL` reads it: decimal, octal with a leading
/// zero, or hexadecimal with a `0x` prefix. An empty part is zero.
fn parse_ipv4_number(part: &str) -> Option<u64> {
    if part.is_empty() {
        return Some(0);
    }
    let (radix, digits) =
        if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            (16, hex)
        } else if part.len() > 1 && part.starts_with('0') {
            (8, &part[1..])
        } else {
            (10, part)
        };
    if digits.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(digits, radix).ok()
}

fn is_valid_ipv4(parts: &[&str]) -> bool {
    if parts.len() > 4 {
        return false;
    }
    let mut numbers = Vec::with_capacity(parts.len());
    for part in parts {
        match parse_ipv4_number(part) {
            Some(number) => numbers.push(number),
            None => return false,
        }
    }
    let Some((last, leading)) = numbers.split_last() else {
        return false;
    };
    // Leading parts are single bytes; the last part fills the rest.
    leading.iter().all(|number| *number <= 255) && *last < 256u64.pow((5 - numbers.len()) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_and_https_urls_are_media_urls() {
        assert!(is_yt_dlp_media_url(Some(
            "https://cdn.example.test/video.mp4?token=abc"
        )));
        assert!(is_yt_dlp_media_url(Some("http://example.test/a")));
        assert!(is_yt_dlp_media_url(Some("HTTPS://EXAMPLE.TEST/A")));
        assert!(is_yt_dlp_media_url(Some("https://example.test:8443/a")));
        assert!(is_yt_dlp_media_url(Some("https://example.test:/a")));
        assert!(is_yt_dlp_media_url(Some("https://127.0.0.1/a")));
        assert!(is_yt_dlp_media_url(Some("https://[::1]:8080/a")));
        // The special-scheme forms `URL` accepts without slashes.
        assert!(is_yt_dlp_media_url(Some("http:example.test/a")));
        assert!(is_yt_dlp_media_url(Some("http:/example.test/a")));
    }

    #[test]
    fn credentials_are_rejected_but_empty_ones_are_not() {
        assert!(!is_yt_dlp_media_url(Some("https://user@example.test/a")));
        assert!(!is_yt_dlp_media_url(Some(
            "https://user:pass@example.test/a"
        )));
        assert!(!is_yt_dlp_media_url(Some("https://:pass@example.test/a")));
        assert!(is_yt_dlp_media_url(Some("https://@example.test/a")));
        assert!(is_yt_dlp_media_url(Some("https://:@example.test/a")));
    }

    #[test]
    fn other_schemes_and_relative_values_are_rejected() {
        assert!(!is_yt_dlp_media_url(Some("ftp://example.test/a")));
        assert!(!is_yt_dlp_media_url(Some("file:///a")));
        assert!(!is_yt_dlp_media_url(Some("//example.test/a")));
        assert!(!is_yt_dlp_media_url(Some("/a")));
        assert!(!is_yt_dlp_media_url(Some("example.test/a")));
        assert!(!is_yt_dlp_media_url(Some("")));
        assert!(!is_yt_dlp_media_url(None));
    }

    #[test]
    fn whitespace_and_overlong_values_are_rejected() {
        assert!(!is_yt_dlp_media_url(Some("https://example.test/a b")));
        assert!(!is_yt_dlp_media_url(Some("https://example.test/a\tb")));
        assert!(!is_yt_dlp_media_url(Some(
            "https://example.test/a\u{00A0}b"
        )));
        let at_limit = format!("https://example.test/{}", "a".repeat(8192 - 21));
        assert_eq!(at_limit.len(), 8192);
        assert!(is_yt_dlp_media_url(Some(&at_limit)));
        let over_limit = format!("{at_limit}a");
        assert!(!is_yt_dlp_media_url(Some(&over_limit)));
    }

    #[test]
    fn invalid_hosts_and_ports_are_rejected() {
        // Extra slashes are ignored for special schemes, so this
        // names the host `a`, as `URL` parses it.
        assert!(is_yt_dlp_media_url(Some("https:///a")));
        assert!(!is_yt_dlp_media_url(Some("https://")));
        assert!(!is_yt_dlp_media_url(Some("https://?a")));
        assert!(!is_yt_dlp_media_url(Some("https://example.test:65536/a")));
        assert!(!is_yt_dlp_media_url(Some("https://example.test:port/a")));
        assert!(!is_yt_dlp_media_url(Some("https://example.test:80:90/a")));
        assert!(!is_yt_dlp_media_url(Some("https://999.999.999.999/a")));
        assert!(!is_yt_dlp_media_url(Some("https://1.2.3.4.5/a")));
        assert!(!is_yt_dlp_media_url(Some("https://[::1/a")));
        assert!(!is_yt_dlp_media_url(Some("https://[not-an-ip]/a")));
        assert!(is_yt_dlp_media_url(Some("https://0x7f.1/a")));
        assert!(is_yt_dlp_media_url(Some("https://example.test./a")));
    }
}
