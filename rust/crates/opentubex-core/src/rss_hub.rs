//! Port of the pure parts of `src/renderer/helpers/rssHub.js`.
//! Tests mirror `tests/unit/rss-hub.test.mjs`.
//! The caller owns fetch (the instance list and `/api/namespace`, with
//! their per-session caches) and JSON parsing: it hands the documentation
//! component source and the parsed namespaces in as structs, in the
//! order the JSON object listed them.

use std::collections::HashMap;

/// One public RSSHub instance from the documentation component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssHubInstance {
    pub url: String,
    pub location: String,
}

/// Reads the public instances from the documentation component source.
/// There is no machine-readable list, so its entries are read from the
/// source: flat `{ ... url: '...' ... }` objects, deduplicated by URL.
pub fn parse_rsshub_instance_list(source: &str) -> Vec<RssHubInstance> {
    let mut instances: Vec<RssHubInstance> = Vec::new();
    let mut start = 0;
    while let Some(open) = source[start..].find('{') {
        let open = start + open;
        // The JavaScript pattern only matches entries without nested braces.
        let Some(close) = source[open..].find('}') else {
            break;
        };
        let close = open + close;
        let entry = &source[open..=close];
        start = close + 1;
        if entry[1..].contains('{') {
            // A nested entry may still start inside; rescan from its brace.
            start = open + 1;
            continue;
        }
        let Some(url) = quoted_field(entry, "url") else {
            continue;
        };
        let Some(url) = normalize_rsshub_instance(url) else {
            continue;
        };
        if !instances.iter().any(|instance| instance.url == url) {
            instances.push(RssHubInstance {
                url,
                location: quoted_field(entry, "location").unwrap_or("").to_string(),
            });
        }
    }
    instances
}

/// The value of a `name: '...'` field, at a word boundary.
fn quoted_field<'a>(entry: &'a str, name: &str) -> Option<&'a str> {
    let mut search = entry;
    loop {
        let at = search.find(name)?;
        let before_ok = at == 0
            || !search[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let rest = search[at + name.len()..].trim_start();
        if before_ok {
            if let Some(rest) = rest.strip_prefix(':') {
                let rest = rest.trim_start();
                if let Some(rest) = rest.strip_prefix('\'') {
                    if let Some(end) = rest.find('\'') {
                        if name != "url" || end > 0 {
                            return Some(&rest[..end]);
                        }
                    }
                }
            }
        }
        search = &search[at + name.len()..];
    }
}

/// Accepts a bare host as well as a full address. Instances can live
/// below a path, so only a trailing slash, query and fragment are
/// dropped. Credentials and non-http(s) schemes are refused.
pub fn normalize_rsshub_instance(value: &str) -> Option<String> {
    let text = value.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest))
            if !scheme.is_empty()
                && scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) =>
        {
            (scheme.to_ascii_lowercase(), rest)
        }
        _ => ("https".to_string(), text),
    };
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    // Validate an explicit port the way `new URL` does.
    let host = if let Some(bracket) = authority.strip_prefix('[') {
        let (host, after) = bracket.split_once(']')?;
        if !after.is_empty() {
            let port = after.strip_prefix(':')?;
            if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
        }
        format!("[{}]", host.to_ascii_lowercase())
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => {
                if host.is_empty() || port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let port: u32 = port.parse().ok()?;
                if port > 65535 {
                    return None;
                }
                // The origin drops a scheme's default port.
                if (scheme == "https" && port == 443) || (scheme == "http" && port == 80) {
                    host.to_ascii_lowercase()
                } else {
                    format!("{}:{}", host.to_ascii_lowercase(), port)
                }
            }
            None => authority.to_ascii_lowercase(),
        }
    };
    if host.is_empty() {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    Some(format!("{scheme}://{host}{}", path.trim_end_matches('/')))
}

/// A route parameter's documentation as the API reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RssHubParameterInfo {
    Text(String),
    Details {
        description: Option<String>,
        options: Vec<RssHubParameterOption>,
        default: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssHubParameterOption {
    pub value: String,
    pub label: String,
}

/// Whether a route needs instance configuration: `Bool` is the API's
/// boolean form, `List` the per-key `optional` flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RssHubRequireConfig {
    Absent,
    Bool(bool),
    List(Vec<bool>),
}

/// One route of a namespace as the API reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRssHubRoute {
    pub name: Option<String>,
    pub example: Option<String>,
    pub parameters: Vec<(String, RssHubParameterInfo)>,
    pub require_config: RssHubRequireConfig,
}

/// One namespace as the API reports it; routes keep their listed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRssHubNamespace {
    pub name: Option<String>,
    pub url: Option<String>,
    pub routes: Vec<(String, RawRssHubRoute)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssHubParameter {
    pub name: String,
    pub description: String,
    pub options: Vec<RssHubParameterOption>,
    pub default: String,
    pub optional: bool,
    pub allows_slashes: bool,
    pub example: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssHubRoute {
    pub path: String,
    pub name: String,
    pub parameters: Vec<RssHubParameter>,
    pub requires_config: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssHubService {
    pub id: String,
    pub name: String,
    pub url: String,
    pub routes: Vec<RssHubRoute>,
}

fn route_parameters(path: &str, route: &RawRssHubRoute, namespace: &str) -> Vec<RssHubParameter> {
    let segments: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    // The example shows a value for each parameter that it reaches.
    let example = route.example.as_deref().unwrap_or("");
    let example_segments: Vec<&str> = example
        .split('?')
        .next()
        .unwrap_or("")
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let example_aligns = example_segments.first() == Some(&namespace)
        && !segments
            .iter()
            .any(|segment| segment.contains('{') && segment.contains('}'));

    let mut parameters = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let Some(rest) = segment.strip_prefix(':') else {
            continue;
        };
        let name_end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            continue;
        }
        let (name, tail) = rest.split_at(name_end);
        let (pattern, optional) = match tail.strip_suffix('?') {
            Some(pattern) => (pattern, true),
            None => (tail, false),
        };
        if !(pattern.is_empty() || pattern.starts_with('{') && pattern.ends_with('}')) {
            continue;
        }
        let (description, options, default) =
            match route.parameters.iter().find(|(key, _)| key == name) {
                Some((_, RssHubParameterInfo::Text(text))) => {
                    (text.trim().to_string(), vec![], String::new())
                }
                Some((
                    _,
                    RssHubParameterInfo::Details {
                        description,
                        options,
                        default,
                    },
                )) => (
                    description.as_deref().unwrap_or("").trim().to_string(),
                    options.clone(),
                    default.clone().unwrap_or_default(),
                ),
                None => (String::new(), vec![], String::new()),
            };
        let example = if example_aligns {
            decode_uri_component(example_segments.get(index + 1).copied().unwrap_or(""))
        } else {
            String::new()
        };
        parameters.push(RssHubParameter {
            name: name.to_string(),
            description,
            options,
            default,
            optional,
            allows_slashes: pattern.contains('.'),
            example,
        });
    }
    parameters
}

fn route_requires_config(route: &RawRssHubRoute) -> bool {
    match &route.require_config {
        RssHubRequireConfig::List(optional) => optional.iter().any(|optional| !optional),
        RssHubRequireConfig::Bool(required) => *required,
        RssHubRequireConfig::Absent => false,
    }
}

/// Turns the response of an instance's /api/namespace endpoint into a
/// sorted service list. Routes with several paths are listed once for
/// each path, and same-named routes gain their path. Sorting is by name
/// ignoring case, matching `localeCompare` with base sensitivity for
/// the names instances report; locale-specific ordering stays the
/// caller's concern if it ever matters.
pub fn parse_rsshub_namespaces(namespaces: &[(String, RawRssHubNamespace)]) -> Vec<RssHubService> {
    let mut services: Vec<RssHubService> = namespaces
        .iter()
        .map(|(id, namespace)| {
            let mut name_counts: HashMap<&str, usize> = HashMap::new();
            for (path, route) in &namespace.routes {
                let name = route
                    .name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .unwrap_or(path);
                *name_counts.entry(name).or_default() += 1;
            }
            RssHubService {
                id: id.clone(),
                name: namespace
                    .name
                    .clone()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| id.clone()),
                url: namespace.url.clone().unwrap_or_default(),
                routes: namespace
                    .routes
                    .iter()
                    .map(|(path, route)| {
                        let name = route
                            .name
                            .as_deref()
                            .filter(|name| !name.is_empty())
                            .unwrap_or(path);
                        RssHubRoute {
                            path: path.clone(),
                            name: if name_counts.get(name).copied().unwrap_or(0) > 1 {
                                format!("{name} ({path})")
                            } else {
                                name.to_string()
                            },
                            parameters: route_parameters(path, route, id),
                            requires_config: route_requires_config(route),
                        }
                    })
                    .collect(),
            }
        })
        .filter(|service| !service.routes.is_empty())
        .collect();
    services.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    services
}

/// The built feed address, or the parameters still missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssHubFeedUrl {
    pub url: Option<String>,
    pub missing: Vec<String>,
}

/// Builds the feed address for a route. Optional parameters can only be
/// left out at the end of the path, so an empty one before a filled one
/// takes its default value. Trailing defaults are left out, matching
/// the shortest address of the feed.
pub fn build_rsshub_feed_url(
    instance: &str,
    namespace: &str,
    route: &RssHubRoute,
    values: &HashMap<String, String>,
) -> RssHubFeedUrl {
    let value = |name: &str| values.get(name).map(|value| value.trim()).unwrap_or("");
    let parameters: HashMap<&str, &RssHubParameter> = route
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), parameter))
        .collect();
    let parameter_of = |segment: &str| -> Option<&RssHubParameter> {
        let rest = segment.strip_prefix(':')?;
        let name_end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        parameters.get(&rest[..name_end]).copied()
    };
    let segments: Vec<&str> = route
        .path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let last_filled = segments
        .iter()
        .rposition(|segment| match parameter_of(segment) {
            None => true,
            Some(parameter) => {
                !parameter.optional
                    || (value(&parameter.name) != parameter.default
                        && !value(&parameter.name).is_empty())
            }
        });

    let mut missing = Vec::new();
    let mut path = Vec::new();
    let kept = match last_filled {
        Some(last) => &segments[..=last],
        None => &[][..],
    };
    for segment in kept {
        let Some(parameter) = parameter_of(segment) else {
            path.push(segment.to_string());
            continue;
        };
        let text = if value(&parameter.name).is_empty() && parameter.optional {
            parameter.default.as_str()
        } else {
            value(&parameter.name)
        };
        if text.is_empty() {
            missing.push(parameter.name.clone());
        }
        path.push(if parameter.allows_slashes {
            text.split('/')
                .map(encode_uri_component)
                .collect::<Vec<_>>()
                .join("/")
        } else {
            encode_uri_component(text)
        });
    }
    RssHubFeedUrl {
        url: if missing.is_empty() {
            Some(format!("{instance}/{namespace}/{}", path.join("/")))
        } else {
            None
        },
        missing,
    }
}

/// JavaScript `encodeURIComponent`.
fn encode_uri_component(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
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

/// JavaScript `decodeURIComponent`; malformed input is kept as written,
/// as the original's empty catch leaves it.
fn decode_uri_component(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3);
            match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                Some(byte) => {
                    decoded.push(byte);
                    index += 3;
                }
                None => return text.to_string(),
            }
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_public_instances_from_the_documentation_component() {
        let source = r#"<script setup lang="ts">
const instances = [
  {
    url: 'https://rsshub.one.example',
    location: '🇩🇪',
    maintainer: 'One',
    maintainerUrl: 'https://one.example',
  },
  {
    url: 'https://two.example/rsshub/',
    location: '🇺🇸',
  },
  { url: 'https://rsshub.one.example', location: '🇩🇪' },
  { url: 'ftp://invalid.example', location: '' },
];
const getHost = (url: string) => new URL(url).host;
</script>"#;
        assert_eq!(
            parse_rsshub_instance_list(source),
            [
                RssHubInstance {
                    url: "https://rsshub.one.example".into(),
                    location: "🇩🇪".into(),
                },
                RssHubInstance {
                    url: "https://two.example/rsshub".into(),
                    location: "🇺🇸".into(),
                },
            ]
        );
    }

    #[test]
    fn accepts_instance_hosts_without_a_scheme_and_keeps_their_path() {
        assert_eq!(
            normalize_rsshub_instance(" rsshub.example.com/ ").as_deref(),
            Some("https://rsshub.example.com")
        );
        assert_eq!(
            normalize_rsshub_instance("http://192.168.1.2:1200/").as_deref(),
            Some("http://192.168.1.2:1200")
        );
        assert_eq!(
            normalize_rsshub_instance("https://example.com/rsshub/?a=1").as_deref(),
            Some("https://example.com/rsshub")
        );
        assert_eq!(normalize_rsshub_instance("ftp://example.com"), None);
        assert_eq!(
            normalize_rsshub_instance("https://user:pass@example.com"),
            None
        );
        assert_eq!(normalize_rsshub_instance(""), None);
    }

    fn namespaces() -> Vec<(String, RawRssHubNamespace)> {
        let text = |description: &str| RssHubParameterInfo::Text(description.into());
        vec![
            (
                "twitch".into(),
                RawRssHubNamespace {
                    name: Some("Twitch".into()),
                    url: Some("www.twitch.tv".into()),
                    routes: vec![
                        (
                            "/live/:login".into(),
                            RawRssHubRoute {
                                name: Some("Live".into()),
                                example: Some("/twitch/live/riotgames".into()),
                                parameters: vec![("login".into(), text("Twitch username"))],
                                require_config: RssHubRequireConfig::Bool(false),
                            },
                        ),
                        (
                            "/video/:login/:filter?".into(),
                            RawRssHubRoute {
                                name: Some("Channel Video".into()),
                                example: Some("/twitch/video/riotgames/highlights".into()),
                                parameters: vec![
                                    ("login".into(), text("Twitch username")),
                                    (
                                        "filter".into(),
                                        RssHubParameterInfo::Details {
                                            description: Some("Video type".into()),
                                            options: vec![
                                                RssHubParameterOption {
                                                    value: "archive".into(),
                                                    label: "Archive".into(),
                                                },
                                                RssHubParameterOption {
                                                    value: "all".into(),
                                                    label: "All".into(),
                                                },
                                            ],
                                            default: Some("all".into()),
                                        },
                                    ),
                                ],
                                require_config: RssHubRequireConfig::Absent,
                            },
                        ),
                    ],
                },
            ),
            (
                "aaa".into(),
                RawRssHubNamespace {
                    name: Some("Alpha".into()),
                    url: None,
                    routes: vec![
                        (
                            "/a/:id/:sort?/:page?".into(),
                            RawRssHubRoute {
                                name: Some("List".into()),
                                example: None,
                                parameters: vec![
                                    ("id".into(), text("ID")),
                                    ("sort".into(), text("Sort order")),
                                    ("page".into(), text("Page")),
                                ],
                                require_config: RssHubRequireConfig::List(vec![true]),
                            },
                        ),
                        (
                            "/b/:path{.+}".into(),
                            RawRssHubRoute {
                                name: Some("List".into()),
                                example: None,
                                parameters: vec![("path".into(), text("Path"))],
                                require_config: RssHubRequireConfig::List(vec![false]),
                            },
                        ),
                    ],
                },
            ),
            (
                "empty".into(),
                RawRssHubNamespace {
                    name: Some("Empty".into()),
                    url: None,
                    routes: vec![],
                },
            ),
        ]
    }

    #[test]
    fn lists_the_services_of_an_instance_by_name() {
        let services = parse_rsshub_namespaces(&namespaces());
        let ids: Vec<&str> = services.iter().map(|service| service.id.as_str()).collect();
        assert_eq!(ids, ["aaa", "twitch"]);

        let (alpha, twitch) = (&services[0], &services[1]);
        let routes: Vec<(&str, bool)> = alpha
            .routes
            .iter()
            .map(|route| (route.name.as_str(), route.requires_config))
            .collect();
        assert_eq!(
            routes,
            [
                ("List (/a/:id/:sort?/:page?)", false),
                ("List (/b/:path{.+})", true)
            ]
        );
        assert_eq!(
            twitch.routes[1].parameters,
            [
                RssHubParameter {
                    name: "login".into(),
                    description: "Twitch username".into(),
                    options: vec![],
                    default: String::new(),
                    optional: false,
                    allows_slashes: false,
                    example: "riotgames".into(),
                },
                RssHubParameter {
                    name: "filter".into(),
                    description: "Video type".into(),
                    options: vec![
                        RssHubParameterOption {
                            value: "archive".into(),
                            label: "Archive".into(),
                        },
                        RssHubParameterOption {
                            value: "all".into(),
                            label: "All".into(),
                        },
                    ],
                    default: "all".into(),
                    optional: true,
                    allows_slashes: false,
                    example: "highlights".into(),
                },
            ]
        );
    }

    #[test]
    fn builds_feed_addresses_from_the_route_parameters() {
        let services = parse_rsshub_namespaces(&namespaces());
        let (alpha, twitch) = (&services[0], &services[1]);
        let instance = "https://rsshub.example/sub";
        let values = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect::<HashMap<_, _>>()
        };
        let built = |namespace: &str, route: &RssHubRoute, pairs: &[(&str, &str)]| {
            build_rsshub_feed_url(instance, namespace, route, &values(pairs))
        };

        assert_eq!(
            built("twitch", &twitch.routes[1], &[("login", " Some One ")]),
            RssHubFeedUrl {
                url: Some("https://rsshub.example/sub/twitch/video/Some%20One".into()),
                missing: vec![],
            }
        );
        assert_eq!(
            built(
                "twitch",
                &twitch.routes[1],
                &[("login", "Some One"), ("filter", "all")]
            ),
            RssHubFeedUrl {
                url: Some("https://rsshub.example/sub/twitch/video/Some%20One".into()),
                missing: vec![],
            }
        );
        assert_eq!(
            built(
                "twitch",
                &twitch.routes[1],
                &[("login", "a/b"), ("filter", "archive")]
            ),
            RssHubFeedUrl {
                url: Some("https://rsshub.example/sub/twitch/video/a%2Fb/archive".into()),
                missing: vec![],
            }
        );
        assert_eq!(
            built("twitch", &twitch.routes[1], &[("filter", "archive")]),
            RssHubFeedUrl {
                url: None,
                missing: vec!["login".into()],
            }
        );

        // An optional parameter before a filled one can't be left out.
        assert_eq!(
            built("aaa", &alpha.routes[0], &[("id", "1"), ("page", "2")]),
            RssHubFeedUrl {
                url: None,
                missing: vec!["sort".into()],
            }
        );
        assert_eq!(
            built(
                "aaa",
                &alpha.routes[0],
                &[("id", "1"), ("sort", "new"), ("page", "2")]
            ),
            RssHubFeedUrl {
                url: Some("https://rsshub.example/sub/aaa/a/1/new/2".into()),
                missing: vec![],
            }
        );
        assert_eq!(
            built("aaa", &alpha.routes[1], &[("path", "x/y z")]),
            RssHubFeedUrl {
                url: Some("https://rsshub.example/sub/aaa/b/x/y%20z".into()),
                missing: vec![],
            }
        );
    }
}
