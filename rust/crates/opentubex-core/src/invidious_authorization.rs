//! Invidious instance URL matching, ported from
//! `src/main/invidiousAuthorization.js`.
//! The unit tests below mirror `tests/unit/invidious-authorization.test.mjs`.
//!
//! Without a URL crate this parses just what the JavaScript compares: the
//! origin (scheme and host lowercased, default port dropped, userinfo
//! ignored, opaque origins all equal) and the pathname with dot segments
//! resolved. It does not percent-encode or IDNA-encode, so a host or path
//! spelled differently from its URL serialization will not match.

/// Whether `url` points within the configured Invidious instance: same
/// origin, and a path equal to or under the instance's path. Invalid URLs
/// never match.
pub fn is_invidious_instance_url(url: &str, instance_url: &str) -> bool {
    let (Some(request), Some(instance)) = (parse_url(url), parse_url(instance_url)) else {
        return false;
    };
    if request.origin != instance.origin {
        return false;
    }
    let instance_path = instance.path.trim_end_matches('/');
    instance_path.is_empty()
        || request.path == instance_path
        || request
            .path
            .strip_prefix(instance_path)
            .is_some_and(|rest| rest.starts_with('/'))
}

struct Url {
    origin: String,
    path: String,
}

fn parse_url(input: &str) -> Option<Url> {
    // The URL parser trims leading/trailing C0 controls and spaces and
    // removes tab and newline characters anywhere.
    let cleaned: String = input
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once(':')?;
    if scheme.is_empty()
        || !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        "ftp" => Some(21),
        _ => None,
    };
    let Some(default_port) = default_port else {
        // Opaque origin ("null" in JavaScript); the pathname is the rest.
        let path = rest.split(['?', '#']).next().unwrap_or_default();
        return Some(Url {
            origin: "null".to_owned(),
            path: path.to_owned(),
        });
    };

    // Special schemes require an authority; backslashes count as slashes.
    let rest = rest.replace('\\', "/");
    let after_authority = rest.strip_prefix("//")?;
    let authority_end = after_authority
        .find(['/', '?', '#'])
        .unwrap_or(after_authority.len());
    let (authority, tail) = after_authority.split_at(authority_end);
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = split_host_port(host_port)?;
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    let origin = match port {
        Some(port) if port != default_port => {
            format!("{scheme}://{}:{port}", host.to_ascii_lowercase())
        }
        _ => format!("{scheme}://{}", host.to_ascii_lowercase()),
    };
    let raw_path = tail.split(['?', '#']).next().unwrap_or_default();
    let path = if raw_path.is_empty() {
        "/".to_owned()
    } else {
        resolve_dot_segments(raw_path)
    };
    Some(Url { origin, path })
}

fn split_host_port(host_port: &str) -> Option<(&str, Option<u16>)> {
    if let Some(rest) = host_port.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = match tail.strip_prefix(':') {
            Some(port) => Some(parse_port(port)?),
            None if tail.is_empty() => None,
            None => return None,
        };
        // Keep the brackets so the origin serializes like JavaScript's.
        return Some((&host_port[..host.len() + 2], port));
    }
    match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() => Some((host, Some(parse_port(port)?))),
        Some((host, _)) => Some((host, None)),
        None => Some((host_port, None)),
    }
}

fn parse_port(port: &str) -> Option<u16> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    port.parse().ok()
}

/// Resolve `.` and `..` path segments (including `%2e` spellings), as the
/// URL parser does, keeping a trailing slash where it keeps one.
fn resolve_dot_segments(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let mut trailing_slash = false;
    for segment in path.split('/').skip(1) {
        let lower = segment.to_ascii_lowercase();
        match lower.as_str() {
            // Empty segments survive: `/base//api` keeps its double slash.
            "" => {
                segments.push(segment);
                trailing_slash = false;
            }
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
    let mut resolved = format!("/{}", segments.join("/"));
    if trailing_slash && !resolved.ends_with('/') {
        resolved.push('/');
    }
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_requests_within_the_configured_invidious_instance() {
        assert!(is_invidious_instance_url(
            "https://invidious.example/api/v1/search?q=test",
            "https://invidious.example"
        ));
        assert!(is_invidious_instance_url(
            "https://example.test/invidious/api/v1/search?q=test",
            "https://example.test/invidious"
        ));
    }

    #[test]
    fn rejects_look_alike_invidious_hosts_and_paths() {
        let instance_url = "https://invidious.example/base";
        for url in [
            "https://invidious.example.attacker.test/base/api/v1/search",
            "https://invidious.example/base-attacker/api/v1/search",
            "http://invidious.example/base/api/v1/search",
        ] {
            assert!(!is_invidious_instance_url(url, instance_url), "{url}");
        }
    }

    #[test]
    fn rejects_invalid_invidious_urls() {
        assert!(!is_invidious_instance_url(
            "not a URL",
            "https://invidious.example"
        ));
        assert!(!is_invidious_instance_url(
            "https://invidious.example",
            "not a URL"
        ));
    }

    #[test]
    fn normalizes_the_origin_like_the_url_parser() {
        // Case, the default port, and userinfo do not change the origin.
        assert!(is_invidious_instance_url(
            "https://user:pw@INVIDIOUS.example:443/base/api",
            "https://invidious.example/base"
        ));
        assert!(!is_invidious_instance_url(
            "https://invidious.example:8443/base/api",
            "https://invidious.example/base"
        ));
    }

    #[test]
    fn dot_segments_cannot_escape_the_instance_path() {
        assert!(!is_invidious_instance_url(
            "https://invidious.example/base/../api",
            "https://invidious.example/base"
        ));
        assert!(!is_invidious_instance_url(
            "https://invidious.example/base/%2e%2e/api",
            "https://invidious.example/base"
        ));
        assert!(is_invidious_instance_url(
            "https://invidious.example/base/./api",
            "https://invidious.example/base/"
        ));
    }
}
