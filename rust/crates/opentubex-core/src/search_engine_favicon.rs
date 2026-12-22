//! Search engine favicon candidates, ported from
//! `src/renderer/helpers/searchEngineFavicon.js`.
//!
//! Caller boundary: Electron's declared-icon lookup, loading
//! candidate images, and the per-origin promise cache stay with the
//! caller; this decides where an icon can come from and which URLs
//! to try, in order. No JavaScript test covers this module
//! directly, so the tests below follow the source branches.

const ICON_PATHS: [&str; 4] = [
    "/favicon.ico",
    "/favicon.svg",
    "/favicon.png",
    "/apple-touch-icon.png",
];

/// Where a search engine's favicon comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEngineFavicon {
    /// Electron finds the icon the search engine's page declares,
    /// as a data URL.
    Electron,
    /// No usable icon: the caller has no fallback URL.
    None,
    /// The web version tries the icon candidates of this origin,
    /// one at a time.
    WebCandidates(String),
}

/// Splits an absolute URL into protocol (with its colon), hostname,
/// and port, lowercasing the scheme and host as the URL parser
/// does. `None` for a value that is not an absolute URL with a host.
fn parse_origin(url: &str) -> Option<(String, String, Option<String>)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        || !scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
        let (host, after) = stripped.split_once(']')?;
        let port = after.strip_prefix(':').map(str::to_string);
        if !after.is_empty() && port.is_none() {
            return None;
        }
        (format!("[{host}]"), port)
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), Some(port.to_string())),
            None => (host_port.to_string(), None),
        }
    };
    if host.is_empty() {
        return None;
    }
    Some((
        format!("{}:", scheme.to_ascii_lowercase()),
        host.to_ascii_lowercase(),
        port.filter(|port| !port.is_empty()),
    ))
}

/// Icon URLs a site commonly serves, ending with its parent
/// domain's favicon.ico, as for search.brave.com, which declares
/// only hashed icon URLs. The parent is skipped for second-level
/// registries such as co.uk. `None` when `origin` is not an
/// absolute URL, where the original throws.
pub fn get_icon_candidates(origin: &str) -> Option<Vec<String>> {
    let (protocol, hostname, port) = parse_origin(origin)?;
    let authority = match &port {
        Some(port) => format!("{hostname}:{port}"),
        None => hostname.clone(),
    };
    let mut candidates: Vec<String> = ICON_PATHS
        .iter()
        .map(|path| format!("{protocol}//{authority}{path}"))
        .collect();
    let parent: Vec<&str> = hostname.split('.').skip(1).collect();
    let is_registry = parent.len() == 2 && parent[1].len() == 2 && parent[0].len() <= 3;
    if parent.len() >= 2
        && !is_registry
        && !parent
            .last()
            .is_some_and(|last| !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()))
    {
        candidates.push(format!("{protocol}//{}/favicon.ico", parent.join(".")));
    }
    Some(candidates)
}

/// Electron finds the icon a search engine's page declares. The
/// web version cannot read other sites' pages, so it tries the
/// paths sites usually serve icons at, one at a time, starting
/// from the origin of the caller's `fallback` icon URL. An empty
/// fallback means no usable icon; an unparseable one gives `None`,
/// where the original throws.
pub fn resolve_search_engine_favicon(
    is_electron: bool,
    fallback: &str,
) -> Option<SearchEngineFavicon> {
    if is_electron {
        return Some(SearchEngineFavicon::Electron);
    }
    if fallback.is_empty() {
        return Some(SearchEngineFavicon::None);
    }
    let (protocol, hostname, port) = parse_origin(fallback)?;
    let origin = match port {
        Some(port) => format!("{protocol}//{hostname}:{port}"),
        None => format!("{protocol}//{hostname}"),
    };
    Some(SearchEngineFavicon::WebCandidates(origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_end_with_the_parent_domain() {
        assert_eq!(
            get_icon_candidates("https://search.brave.com"),
            Some(vec![
                "https://search.brave.com/favicon.ico".to_string(),
                "https://search.brave.com/favicon.svg".to_string(),
                "https://search.brave.com/favicon.png".to_string(),
                "https://search.brave.com/apple-touch-icon.png".to_string(),
                "https://brave.com/favicon.ico".to_string(),
            ])
        );
    }

    #[test]
    fn parent_is_skipped_for_registries_and_addresses() {
        // co.uk is a second-level registry, not a parent domain.
        let candidates = get_icon_candidates("https://search.example.co.uk").unwrap();
        assert_eq!(candidates.len(), 5);
        assert_eq!(candidates[4], "https://example.co.uk/favicon.ico");
        assert_eq!(
            get_icon_candidates("https://example.co.uk").unwrap().len(),
            4
        );
        // A bare domain has no parent, and neither does an address.
        assert_eq!(get_icon_candidates("https://example.com").unwrap().len(), 4);
        assert_eq!(
            get_icon_candidates("http://127.0.0.1:8080").unwrap(),
            vec![
                "http://127.0.0.1:8080/favicon.ico".to_string(),
                "http://127.0.0.1:8080/favicon.svg".to_string(),
                "http://127.0.0.1:8080/favicon.png".to_string(),
                "http://127.0.0.1:8080/apple-touch-icon.png".to_string(),
            ]
        );
        assert_eq!(get_icon_candidates("not a url"), None);
    }

    #[test]
    fn resolution_branches() {
        assert_eq!(
            resolve_search_engine_favicon(true, ""),
            Some(SearchEngineFavicon::Electron)
        );
        assert_eq!(
            resolve_search_engine_favicon(false, ""),
            Some(SearchEngineFavicon::None)
        );
        assert_eq!(
            resolve_search_engine_favicon(false, "https://search.example.com/favicon.ico"),
            Some(SearchEngineFavicon::WebCandidates(
                "https://search.example.com".to_string()
            ))
        );
        assert_eq!(resolve_search_engine_favicon(false, "not a url"), None);
    }
}
