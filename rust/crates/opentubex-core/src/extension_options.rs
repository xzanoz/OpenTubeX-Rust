//! Port of the pure logic in `browser-extension/options.js`.
//!
//! Caller boundary: DOM rendering, permission prompts, content-script
//! registration, and rule updates stay with the extension page. Hostnames
//! here are ASCII (or bracketed IPv6); the caller hands IDN input to the
//! browser's URL parser, which punycodes it.

pub const SCRIPT_ID: &str = "custom-origins";
pub const MARKER_SCRIPT: &str = "marker.js";

/// The origins behind registered match patterns: each pattern with its last
/// two UTF-16 code units removed, as `pattern.slice(0, -'/*'.length)` does
/// even when the pattern does not end in `/*`.
pub fn origins_from_match_patterns(patterns: &[&str]) -> Vec<String> {
    patterns
        .iter()
        .map(|pattern| {
            let units: Vec<u16> = pattern.encode_utf16().collect();
            let kept = units.len().saturating_sub(2);
            String::from_utf16_lossy(&units[..kept])
        })
        .collect()
}

/// The match (and permission) pattern for an origin.
pub fn match_pattern(origin: &str) -> String {
    format!("{origin}/*")
}

pub fn match_patterns(origins: &[&str]) -> Vec<String> {
    origins.iter().map(|origin| match_pattern(origin)).collect()
}

/// The `id` of an origin's label element, which its Remove button
/// references through `aria-describedby`.
pub fn origin_label_id(index: usize) -> String {
    format!("origin-{index}")
}

/// Adding an origin the list already has returns `None`, mirroring the
/// original returning the same array so no update runs.
pub fn add_origin(origins: &[&str], origin: &str) -> Option<Vec<String>> {
    if origins.contains(&origin) {
        return None;
    }
    let mut changed: Vec<String> = origins.iter().map(|other| other.to_string()).collect();
    changed.push(origin.to_string());
    Some(changed)
}

/// Removing an origin drops every equal entry and always yields a new list,
/// even when the origin was absent, as the original's `filter` does.
pub fn remove_origin(origins: &[&str], origin: &str) -> Vec<String> {
    origins
        .iter()
        .filter(|other| **other != origin)
        .map(|other| other.to_string())
        .collect()
}

/// Splits an absolute http(s) URL into its scheme and hostname the way
/// `new URL(...)` reports them: lowercased, port and userinfo dropped,
/// IPv6 hostnames keep their brackets.
fn parse_scheme_and_hostname(input: &str) -> Option<(String, String)> {
    // The URL parser removes tab and newline characters anywhere.
    let cleaned: String = input
        .chars()
        .filter(|ch| !matches!(ch, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    // For these special schemes, slashes and backslashes before the
    // authority are optional and interchangeable.
    let authority = rest.trim_start_matches(['/', '\\']);
    let authority = authority.split(['/', '\\', '?', '#']).next().unwrap_or("");
    let host_port = match authority.rsplit_once('@') {
        Some((_, after)) => after,
        None => authority,
    };
    let (hostname, port) = if let Some(rest) = host_port.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        if inside.is_empty() {
            return None;
        }
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (format!("[{}]", inside.to_ascii_lowercase()), port)
    } else {
        match host_port.split_once(':') {
            Some((host, port)) => (host.to_ascii_lowercase(), Some(port)),
            None => (host_port.to_ascii_lowercase(), None),
        }
    };
    if let Some(port) = port {
        // An empty port is allowed; a present one must fit in u16.
        let significant = port.trim_start_matches('0');
        if !port.is_empty()
            && (!port.bytes().all(|byte| byte.is_ascii_digit())
                || significant.len() > 5
                || significant.parse::<u32>().is_ok_and(|value| value > 65535))
        {
            return None;
        }
    }
    if hostname.is_empty()
        || !hostname.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'[' | b']' | b':')
        })
    {
        return None;
    }
    Some((scheme, hostname))
}

/// The hostname of a stored origin, for the rules' `initiatorDomains`.
/// `None` mirrors `new URL(origin)` throwing.
pub fn hostname_of(origin: &str) -> Option<String> {
    parse_scheme_and_hostname(origin).map(|(_, hostname)| hostname)
}

pub fn initiator_domains(origins: &[&str]) -> Option<Vec<String>> {
    origins.iter().map(|origin| hostname_of(origin)).collect()
}

/// Validates the address a user typed and returns the origin to store:
/// HTTPS anywhere, or HTTP on `localhost` / `127.0.0.1`, with the port,
/// path, and query dropped. `None` is the original's invalid-address error.
pub fn parse_origin(input: &str) -> Option<String> {
    let trimmed = input.trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
    let (scheme, hostname) = parse_scheme_and_hostname(trimmed)?;
    let local = scheme == "http" && (hostname == "localhost" || hostname == "127.0.0.1");
    if scheme != "https" && !local {
        return None;
    }
    Some(format!("{scheme}://{hostname}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_come_from_match_patterns() {
        assert_eq!(
            origins_from_match_patterns(&["https://tube.example.com/*", "http://localhost/*"]),
            ["https://tube.example.com", "http://localhost"]
        );
        // The last two code units go regardless of what they are.
        assert_eq!(
            origins_from_match_patterns(&["abc", "ab", "a", ""]),
            ["a", "", "", ""]
        );
        assert!(origins_from_match_patterns(&[]).is_empty());
    }

    #[test]
    fn match_patterns_and_label_ids() {
        assert_eq!(
            match_pattern("https://tube.example.com"),
            "https://tube.example.com/*"
        );
        assert_eq!(
            match_patterns(&["https://a.example", "http://localhost"]),
            ["https://a.example/*", "http://localhost/*"]
        );
        assert_eq!(origin_label_id(0), "origin-0");
        assert_eq!(origin_label_id(12), "origin-12");
    }

    #[test]
    fn add_and_remove_origins() {
        let origins = ["https://a.example", "https://b.example"];
        assert_eq!(
            add_origin(&origins, "https://c.example"),
            Some(vec![
                "https://a.example".to_string(),
                "https://b.example".to_string(),
                "https://c.example".to_string(),
            ])
        );
        assert_eq!(add_origin(&origins, "https://a.example"), None);
        assert_eq!(
            remove_origin(&origins, "https://a.example"),
            ["https://b.example"]
        );
        assert_eq!(
            remove_origin(&origins, "https://missing.example"),
            ["https://a.example", "https://b.example"]
        );
        // Every duplicate goes.
        assert!(remove_origin(
            &["https://a.example", "https://a.example"],
            "https://a.example"
        )
        .is_empty());
    }

    #[test]
    fn parse_origin_accepts_https_and_local_http() {
        assert_eq!(
            parse_origin("https://tube.example.com/watch?v=1"),
            Some("https://tube.example.com".to_string())
        );
        assert_eq!(
            parse_origin("  https://Tube.Example.COM:8443/path  "),
            Some("https://tube.example.com".to_string())
        );
        assert_eq!(
            parse_origin("http://localhost:3000"),
            Some("http://localhost".to_string())
        );
        assert_eq!(
            parse_origin("http://127.0.0.1:8080/x"),
            Some("http://127.0.0.1".to_string())
        );
        assert_eq!(
            parse_origin("https://user:pass@tube.example.com/"),
            Some("https://tube.example.com".to_string())
        );
        assert_eq!(
            parse_origin("https://[::1]:8443"),
            Some("https://[::1]".to_string())
        );
    }

    #[test]
    fn parse_origin_rejects_the_rest() {
        for input in [
            "http://tube.example.com",
            "http://[::1]",
            "http://localhost.evil.example",
            "ftp://tube.example.com",
            "tube.example.com",
            "https://",
            "https://tube.example.com:99999",
            "https://tube.example.com:abc",
            "https://exa mple.com",
            "",
            "   ",
        ] {
            assert_eq!(parse_origin(input), None, "{input}");
        }
    }

    #[test]
    fn hostnames_for_initiator_domains() {
        assert_eq!(
            hostname_of("https://tube.example.com"),
            Some("tube.example.com".to_string())
        );
        assert_eq!(
            hostname_of("http://localhost"),
            Some("localhost".to_string())
        );
        assert_eq!(hostname_of("not a url"), None);
        assert_eq!(
            initiator_domains(&["https://a.example", "http://localhost"]),
            Some(vec!["a.example".to_string(), "localhost".to_string()])
        );
        assert_eq!(initiator_domains(&["https://a.example", "junk"]), None);
        assert_eq!(initiator_domains(&[]), Some(Vec::new()));
    }
}
