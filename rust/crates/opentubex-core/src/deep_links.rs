//! Port of the link-normalizing half of `src/main/deepLinks.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source functions.
//!
//! Caller boundary: `registerProtocolClient` stays with the caller,
//! which owns the Electron `app` object, the portable-build check, and
//! the platform arguments. A non-string argument is `None` here. The
//! source validates with the WHATWG `URL.parse`; this port checks the
//! scheme, authority, host characters, and port itself, but does not
//! do IDNA/punycode conversion or numeric IPv4 canonicalization, so a
//! host that only those steps would reject can pass here.

/// Removes the app's protocol from a link, and repairs Qt-style
/// `https//…` links that lost their colon.
fn base_url(arg: &str) -> String {
    let mut new_arg = arg;
    for prefix in ["opentubex://", "freetube://"] {
        if let Some(rest) = new_arg.strip_prefix(prefix) {
            new_arg = rest;
            break;
        }
    }
    for prefix in ["opentubex:", "freetube:"] {
        if let Some(rest) = new_arg.strip_prefix(prefix) {
            new_arg = rest;
            break;
        }
    }

    let mut new_arg = new_arg.to_string();
    // Fix for Qt URL, like `opentubex://https//www.youtube.com/watch?v=...`
    if new_arg.starts_with("https") && !new_arg[5..].starts_with(':') {
        new_arg = format!("https:{}", &new_arg[5..]);
    }
    new_arg
}

/// Whether `url` parses as an `http:`/`https:` URL, standing in for
/// `URL.parse(url)?.protocol` being one of those two.
fn is_http_url(url: &str) -> bool {
    // The URL parser removes ASCII tab and newline anywhere in the input.
    let cleaned: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let Some((scheme, rest)) = cleaned.split_once(':') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }

    // For special schemes a backslash counts as a slash, and any number
    // of leading slashes (or none) still introduces the authority.
    let rest = rest.replace('\\', "/");
    let authority = rest.trim_start_matches('/');
    let authority = authority.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() {
        return false;
    }

    // Userinfo ends at the last `@`; what follows is host and port.
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = if let Some(bracketed) = host_port.strip_prefix('[') {
        let Some((host, after)) = bracketed.split_once(']') else {
            return false;
        };
        if host.is_empty()
            || !host.contains(':')
            || !host
                .chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'))
        {
            return false;
        }
        match after.strip_prefix(':') {
            Some(port) => (host, Some(port)),
            None if after.is_empty() => (host, None),
            None => return false,
        }
    } else {
        match host_port.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        }
    };

    if host.is_empty() {
        return false;
    }
    // A bracketed host was already checked character by character.
    if !host_port.starts_with('[') && !valid_host(host) {
        return false;
    }
    match port {
        // `https://example.com:` parses; the empty port is dropped.
        None | Some("") => true,
        Some(port) => {
            // `URL.parse` keeps port 0 (`:0000` parses as `:0`), so an
            // all-zeros port is valid, not an empty parse failure.
            let trimmed = port.trim_start_matches('0');
            port.bytes().all(|b| b.is_ascii_digit())
                && (trimmed.is_empty() || trimmed.parse::<u32>().is_ok_and(|port| port <= 65_535))
        }
    }
}

/// Whether every host character survives the URL parser's forbidden
/// host code points, with percent-escapes decoded before the check.
fn valid_host(host: &str) -> bool {
    let bytes = host.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let byte = if bytes[i] == b'%' {
            let Some(hex) = host.get(i + 1..i + 3) else {
                return false;
            };
            let Ok(decoded) = u8::from_str_radix(hex, 16) else {
                return false;
            };
            i += 3;
            decoded
        } else {
            i += 1;
            bytes[i - 1]
        };
        if byte <= b' '
            || matches!(
                byte,
                b'#' | b'/' | b':' | b'<' | b'>' | b'?' | b'@' | b'[' | b'\\' | b']' | b'^' | b'|'
            )
        {
            return false;
        }
    }
    true
}

/// The web link that a command line argument or `opentubex://` link
/// opens, or `None` when the argument is not one.
pub fn get_normalized_link_arg(arg: Option<&str>) -> Option<String> {
    let arg = arg?;
    if arg.trim().is_empty() || arg.starts_with('-') {
        return None;
    }

    let url = base_url(arg.trim());
    if is_http_url(&url) {
        Some(url)
    } else {
        None
    }
}

/// The last web link among the command line arguments, so that only web
/// links may open, not internal app routes. The first argument (the
/// program name) is never considered, as in the source.
pub fn get_link_url(argv: &[Option<&str>]) -> Option<String> {
    argv.iter()
        .skip(1)
        .rev()
        .find_map(|arg| get_normalized_link_arg(*arg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_web_links_pass_through_unchanged() {
        assert_eq!(
            get_normalized_link_arg(Some("https://www.youtube.com/watch?v=abc")),
            Some("https://www.youtube.com/watch?v=abc".to_string())
        );
        assert_eq!(
            get_normalized_link_arg(Some("  http://example.com  ")),
            Some("http://example.com".to_string())
        );
        // The scheme check is case-insensitive, the returned link is not rewritten.
        assert_eq!(
            get_normalized_link_arg(Some("HTTPS://EXAMPLE.COM")),
            Some("HTTPS://EXAMPLE.COM".to_string())
        );
    }

    #[test]
    fn app_protocol_prefixes_are_stripped() {
        for arg in [
            "opentubex://https://www.youtube.com/watch?v=abc",
            "freetube://https://www.youtube.com/watch?v=abc",
            "opentubex:https://www.youtube.com/watch?v=abc",
            "freetube:https://www.youtube.com/watch?v=abc",
        ] {
            assert_eq!(
                get_normalized_link_arg(Some(arg)),
                Some("https://www.youtube.com/watch?v=abc".to_string()),
                "{arg}"
            );
        }
    }

    #[test]
    fn qt_links_without_the_colon_are_repaired() {
        assert_eq!(
            get_normalized_link_arg(Some("opentubex://https//www.youtube.com/watch?v=abc")),
            Some("https://www.youtube.com/watch?v=abc".to_string())
        );
    }

    #[test]
    fn non_links_and_internal_routes_are_rejected() {
        for arg in [
            None,
            Some(""),
            Some("   "),
            Some("-https://example.com"),
            Some("--flag"),
            Some("opentubex://watch?v=abc"),
            Some("opentubex:settings"),
            Some("file:///etc/passwd"),
            Some("javascript:alert(1)"),
            Some("www.youtube.com/watch?v=abc"),
            Some("https://"),
            Some("https://?q=1"),
            Some("https:"),
            Some("https://exa mple.com"),
            Some("https://example.com:99999"),
            Some("https://example.com:00065536"),
            Some("https://example.com:abc"),
            // The prefix strip is case-sensitive, like the source regex.
            Some("OpenTubeX://https://example.com"),
        ] {
            assert_eq!(get_normalized_link_arg(arg), None, "{arg:?}");
        }
    }

    #[test]
    fn unusual_but_valid_authorities_pass() {
        for arg in [
            "https:example.com",
            "https:/example.com",
            "https:///example.com",
            "https://user:pass@example.com",
            "http://[::1]:8080/x",
            "https://example.com:",
            "https://example.com:65535",
            "https://example.com:0",
            "https://example.com:0000",
            "https://example.com:00065535",
        ] {
            assert_eq!(
                get_normalized_link_arg(Some(arg)),
                Some(arg.to_string()),
                "{arg}"
            );
        }
    }

    #[test]
    fn the_last_web_link_wins_and_argv0_is_skipped() {
        assert_eq!(
            get_link_url(&[
                Some("https://argv0.example"),
                Some("--flag"),
                Some("opentubex://https://first.example"),
                Some("not a link"),
                Some("https://last.example"),
            ]),
            Some("https://last.example".to_string())
        );
        assert_eq!(get_link_url(&[Some("https://argv0.example")]), None);
        assert_eq!(get_link_url(&[]), None);
    }
}
