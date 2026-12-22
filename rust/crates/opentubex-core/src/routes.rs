//! Route snapshots for tab state, ported from `src/renderer/tabs/routes.js`.
//!
//! Caller boundary: the caller hands over the route fields it read from a
//! Vue Router route (or a saved snapshot). A field that is missing or not a
//! string in JavaScript is `None` here; query and param values are already
//! stringified by the caller the way JavaScript `String(value)` would, with
//! `null`/`undefined` kept as [`RouteValue::Null`] (or `None` inside a
//! list). A query or params value that is not an object is `None`. No JS
//! unit test covers this file directly (the tab tests only pass it into
//! the store), so the tests below follow the branches of the source.

/// One query or param value as the original sees it, before normalization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteValue {
    /// `null` or `undefined`: dropped by normalization.
    Null,
    /// A scalar, already stringified.
    Text(String),
    /// An array; `None` items are `null`/`undefined` and are dropped.
    List(Vec<Option<String>>),
}

/// One normalized query or param value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NormalizedValue {
    Text(String),
    List(Vec<String>),
}

/// The route fields the caller read, before normalization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RouteInput {
    pub name: Option<String>,
    pub path: Option<String>,
    pub params: Option<Vec<(String, RouteValue)>>,
    pub query: Option<Vec<(String, RouteValue)>>,
    pub hash: Option<String>,
    pub full_path: Option<String>,
}

/// A normalized route snapshot. Entry order is the caller's, like the
/// insertion order of a JavaScript object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub name: Option<String>,
    pub path: String,
    pub params: Vec<(String, NormalizedValue)>,
    pub query: Vec<(String, NormalizedValue)>,
    pub hash: String,
    pub full_path: String,
}

fn normalize_query(query: Option<Vec<(String, RouteValue)>>) -> Vec<(String, NormalizedValue)> {
    let Some(query) = query else {
        return Vec::new();
    };
    query
        .into_iter()
        .filter_map(|(key, value)| match value {
            RouteValue::Null => None,
            RouteValue::Text(text) => Some((key, NormalizedValue::Text(text))),
            RouteValue::List(items) => Some((
                key,
                NormalizedValue::List(items.into_iter().flatten().collect()),
            )),
        })
        .collect()
}

/// `URLSearchParams` serialization of one key or value: alphanumerics and
/// `*`, `-`, `.`, `_` stay, a space becomes `+`, everything else is
/// percent-encoded UTF-8.
fn encode_search_component(text: &str, out: &mut String) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
}

fn build_full_path(path: &str, query: &[(String, NormalizedValue)], hash: &str) -> String {
    let mut search = String::new();
    for (key, value) in query {
        let items: &[String] = match value {
            NormalizedValue::Text(text) => std::slice::from_ref(text),
            NormalizedValue::List(items) => items,
        };
        for item in items {
            if !search.is_empty() {
                search.push('&');
            }
            encode_search_component(key, &mut search);
            search.push('=');
            encode_search_component(item, &mut search);
        }
    }
    let mut full_path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    if !search.is_empty() {
        full_path.push('?');
        full_path.push_str(&search);
    }
    full_path.push_str(hash);
    full_path
}

/// Fills in the defaults of a route snapshot: `/` for a missing or empty
/// path, a leading slash, empty params/query/hash, and a `fullPath` built
/// from path, query, and hash when none was saved. A saved `fullPath` is
/// kept as it is, even when it no longer matches the other fields.
pub fn normalize_route(route: RouteInput) -> Route {
    let path = match route.path {
        Some(path) if !path.is_empty() => path,
        _ => "/".to_string(),
    };
    let query = normalize_query(route.query);
    let hash = route.hash.unwrap_or_default();
    let full_path = match route.full_path {
        Some(full_path) if !full_path.is_empty() => full_path,
        _ => build_full_path(&path, &query, &hash),
    };
    Route {
        name: route.name,
        path: if path.starts_with('/') {
            path
        } else {
            format!("/{path}")
        },
        params: normalize_query(route.params),
        query,
        hash,
        full_path,
    }
}

/// A normalized route the caller owns outright. The original shallow-copies
/// params and copies query arrays; here every value is owned, so nothing
/// is shared with the input.
pub fn clone_route(route: RouteInput) -> Route {
    normalize_route(route)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> RouteValue {
        RouteValue::Text(value.to_string())
    }

    #[test]
    fn missing_route_becomes_root() {
        let route = normalize_route(RouteInput::default());
        assert_eq!(route.name, None);
        assert_eq!(route.path, "/");
        assert!(route.params.is_empty());
        assert!(route.query.is_empty());
        assert_eq!(route.hash, "");
        assert_eq!(route.full_path, "/");
    }

    #[test]
    fn empty_path_and_full_path_are_rebuilt_but_empty_name_is_kept() {
        let route = normalize_route(RouteInput {
            name: Some(String::new()),
            path: Some(String::new()),
            full_path: Some(String::new()),
            ..RouteInput::default()
        });
        assert_eq!(route.name.as_deref(), Some(""));
        assert_eq!(route.path, "/");
        assert_eq!(route.full_path, "/");
    }

    #[test]
    fn path_without_leading_slash_gains_one_everywhere() {
        let route = normalize_route(RouteInput {
            path: Some("watch/abc".to_string()),
            ..RouteInput::default()
        });
        assert_eq!(route.path, "/watch/abc");
        assert_eq!(route.full_path, "/watch/abc");
    }

    #[test]
    fn saved_full_path_wins_over_the_other_fields() {
        let route = normalize_route(RouteInput {
            path: Some("/channel/x".to_string()),
            query: Some(vec![("tab".to_string(), text("clips"))]),
            hash: Some("#top".to_string()),
            full_path: Some("/saved?old=1".to_string()),
            ..RouteInput::default()
        });
        assert_eq!(route.full_path, "/saved?old=1");
        assert_eq!(route.hash, "#top");
    }

    #[test]
    fn full_path_is_built_with_url_search_params_encoding() {
        let route = normalize_route(RouteInput {
            path: Some("/search".to_string()),
            query: Some(vec![
                ("q".to_string(), text("a b+c~d")),
                (
                    "tag".to_string(),
                    RouteValue::List(vec![Some("x/y".to_string()), None, Some("".to_string())]),
                ),
                ("gone".to_string(), RouteValue::Null),
            ]),
            hash: Some("#results".to_string()),
            ..RouteInput::default()
        });
        assert_eq!(
            route.full_path,
            "/search?q=a+b%2Bc%7Ed&tag=x%2Fy&tag=#results"
        );
        assert_eq!(route.query.len(), 2);
    }

    #[test]
    fn params_drop_nulls_like_query_and_non_objects_become_empty() {
        let route = clone_route(RouteInput {
            path: Some("/channel/x".to_string()),
            params: Some(vec![
                ("id".to_string(), text("x")),
                ("missing".to_string(), RouteValue::Null),
                (
                    "ids".to_string(),
                    RouteValue::List(vec![None, Some("y".to_string())]),
                ),
            ]),
            query: None,
            ..RouteInput::default()
        });
        assert_eq!(
            route.params,
            vec![
                ("id".to_string(), NormalizedValue::Text("x".to_string())),
                (
                    "ids".to_string(),
                    NormalizedValue::List(vec!["y".to_string()]),
                ),
            ]
        );
        assert!(route.query.is_empty());
        assert_eq!(route.full_path, "/channel/x");
    }

    #[test]
    fn empty_query_list_adds_no_question_mark() {
        let route = normalize_route(RouteInput {
            path: Some("/subscriptions".to_string()),
            query: Some(vec![("tab".to_string(), RouteValue::List(vec![None]))]),
            ..RouteInput::default()
        });
        // The key survives normalization with an empty list, but contributes
        // nothing to the built full path.
        assert_eq!(
            route.query,
            vec![("tab".to_string(), NormalizedValue::List(Vec::new()))]
        );
        assert_eq!(route.full_path, "/subscriptions");
    }
}
