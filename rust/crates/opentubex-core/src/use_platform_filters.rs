//! Port of `src/renderer/composables/usePlatformFilters.js`. There is
//! no JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The filters stay in the address, so back and reload return to
//! them, and only the values the list takes count. The caller owns
//! the router: it passes the route query and the platform's filter
//! options whenever they change, and replaces the route query with
//! [`update_query`]'s result, preserving scroll. A query value that
//! repeats arrives as [`QueryValue::Many`]; a value that is not a
//! string (a `null` from a valueless parameter) is `None` inside.

/// A route query value: absent, single, or repeated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueryValue<'a> {
    #[default]
    Absent,
    One(Option<&'a str>),
    Many(&'a [Option<&'a str>]),
}

/// The query values the filters read, by parameter name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilterQuery<'a> {
    pub sort: QueryValue<'a>,
    pub kind: QueryValue<'a>,
    pub language: QueryValue<'a>,
    pub tag: QueryValue<'a>,
}

/// The filter values a platform's list takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformFilterOptions<'a> {
    pub sorts: &'a [&'a str],
    pub default_sort: &'a str,
    /// The types the list takes, when it filters by type at all.
    pub types: Option<&'a [&'a str]>,
    /// Whether the list filters by tag.
    pub tags: bool,
}

/// The filters of a platform's list. Without options the source
/// returns an empty object, which is `sort: None` with empty lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformFilters {
    pub sort: Option<String>,
    pub kind: Option<String>,
    pub languages: Vec<String>,
    pub tags: Vec<String>,
}

/// The distinct non-empty strings of a query value, in order.
fn query_list(value: QueryValue) -> Vec<String> {
    let mut values: Vec<String> = Vec::new();
    let mut push = |item: Option<&str>| {
        if let Some(item) = item {
            if !item.is_empty() && !values.iter().any(|seen| seen == item) {
                values.push(item.to_string());
            }
        }
    };
    match value {
        QueryValue::Absent => push(None),
        QueryValue::One(item) => push(item),
        QueryValue::Many(items) => {
            for item in items {
                push(*item);
            }
        }
    }
    values
}

/// The single string of a query value, when it is one; a repeated or
/// absent value never matches an offered sort or type, as the
/// source's `includes` check on the raw value fails for it.
fn single(value: QueryValue<'_>) -> Option<&str> {
    match value {
        QueryValue::One(item) => item,
        _ => None,
    }
}

/// The filters the query selects. `filter_languages` is the
/// platform's own language list; without a platform or a list, no
/// language counts. Without options, the filters are empty.
pub fn platform_filters(
    query: &FilterQuery,
    options: Option<&PlatformFilterOptions>,
    filter_languages: Option<&[&str]>,
) -> PlatformFilters {
    let Some(options) = options else {
        return PlatformFilters::default();
    };
    let sort = match single(query.sort) {
        Some(sort) if options.sorts.contains(&sort) => sort,
        _ => options.default_sort,
    };
    let kind = match (options.types, single(query.kind)) {
        (Some(types), Some(kind)) if types.contains(&kind) => Some(kind.to_string()),
        _ => None,
    };
    PlatformFilters {
        sort: Some(sort.to_string()),
        kind,
        languages: query_list(query.language)
            .into_iter()
            .filter(|language| {
                filter_languages.is_some_and(|languages| languages.contains(&language.as_str()))
            })
            .collect(),
        tags: if options.tags {
            query_list(query.tag)
        } else {
            Vec::new()
        },
    }
}

/// A string as `JSON.stringify` writes it.
fn json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

fn json_list(values: &[String], out: &mut String) {
    out.push('[');
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        json_string(value, out);
    }
    out.push(']');
}

impl PlatformFilters {
    /// The filters as the source's `JSON.stringify(filters)`, in the
    /// source's key order, for use as a change key.
    pub fn key(&self) -> String {
        let mut out = String::from("{");
        let mut first = true;
        let mut field = |name: &str, out: &mut String| {
            if !first {
                out.push(',');
            }
            first = false;
            json_string(name, out);
            out.push(':');
        };
        if let Some(sort) = &self.sort {
            field("sort", &mut out);
            json_string(sort, &mut out);
        }
        if let Some(kind) = &self.kind {
            field("type", &mut out);
            json_string(kind, &mut out);
        }
        if self.sort.is_some() {
            field("languages", &mut out);
            json_list(&self.languages, &mut out);
            field("tags", &mut out);
            json_list(&self.tags, &mut out);
        }
        out.push('}');
        out
    }
}

/// A value a query update sets: one string, or several. `None` as a
/// change value, an empty string, and an empty list are the source's
/// falsy values, which the update leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryChangeValue {
    One(String),
    Many(Vec<String>),
}

/// One entry of a route query, in address order.
pub type QueryEntry = (String, QueryChangeValue);

/// Replaces the given query values, leaving out empty ones, as the
/// source spreads the changes over the current query and deletes
/// the falsy ones. A replaced key keeps its place; a new key goes
/// last, in change order. The caller replaces the route query with
/// the result and preserves scroll.
pub fn update_query(
    current: &[QueryEntry],
    changes: &[(String, Option<QueryChangeValue>)],
) -> Vec<QueryEntry> {
    // A changes object holds each key once, last value winning.
    let mut unique: Vec<&(String, Option<QueryChangeValue>)> = Vec::new();
    for change in changes {
        match unique.iter_mut().find(|(key, _)| *key == change.0) {
            Some(existing) => *existing = change,
            None => unique.push(change),
        }
    }
    let mut next: Vec<QueryEntry> = current.to_vec();
    for (key, value) in unique {
        let kept = match value {
            Some(QueryChangeValue::One(value)) if !value.is_empty() => {
                Some(QueryChangeValue::One(value.clone()))
            }
            Some(QueryChangeValue::Many(values)) if !values.is_empty() => {
                Some(QueryChangeValue::Many(values.clone()))
            }
            _ => None,
        };
        match (next.iter_mut().find(|(existing, _)| existing == key), kept) {
            (Some(entry), Some(value)) => entry.1 = value,
            (Some(_), None) => next.retain(|(existing, _)| existing != key),
            (None, Some(value)) => next.push((key.clone(), value)),
            (None, None) => {}
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: PlatformFilterOptions = PlatformFilterOptions {
        sorts: &["newest", "oldest"],
        default_sort: "newest",
        types: Some(&["video", "playlist"]),
        tags: true,
    };

    fn query<'a>(
        sort: QueryValue<'a>,
        kind: QueryValue<'a>,
        language: QueryValue<'a>,
        tag: QueryValue<'a>,
    ) -> FilterQuery<'a> {
        FilterQuery {
            sort,
            kind,
            language,
            tag,
        }
    }

    #[test]
    fn offered_values_count_and_others_fall_back() {
        let filters = platform_filters(
            &query(
                QueryValue::One(Some("oldest")),
                QueryValue::One(Some("playlist")),
                QueryValue::Many(&[Some("en"), Some("fr"), Some("en"), Some(""), None]),
                QueryValue::One(Some("music")),
            ),
            Some(&OPTIONS),
            Some(&["en", "de"]),
        );
        assert_eq!(filters.sort.as_deref(), Some("oldest"));
        assert_eq!(filters.kind.as_deref(), Some("playlist"));
        assert_eq!(filters.languages, ["en"]);
        assert_eq!(filters.tags, ["music"]);
        assert_eq!(
            filters.key(),
            r#"{"sort":"oldest","type":"playlist","languages":["en"],"tags":["music"]}"#
        );
    }

    #[test]
    fn unoffered_and_repeated_values_do_not_count() {
        let filters = platform_filters(
            &query(
                QueryValue::Many(&[Some("oldest")]),
                QueryValue::One(Some("channel")),
                QueryValue::One(Some("en")),
                QueryValue::Absent,
            ),
            Some(&OPTIONS),
            None,
        );
        assert_eq!(filters.sort.as_deref(), Some("newest"));
        assert_eq!(filters.kind, None);
        assert!(filters.languages.is_empty());
        assert!(filters.tags.is_empty());
        assert_eq!(
            filters.key(),
            r#"{"sort":"newest","languages":[],"tags":[]}"#
        );
    }

    #[test]
    fn without_options_or_tag_filtering() {
        let empty = platform_filters(&FilterQuery::default(), None, Some(&["en"]));
        assert_eq!(empty, PlatformFilters::default());
        assert_eq!(empty.key(), "{}");

        let options = PlatformFilterOptions {
            types: None,
            tags: false,
            ..OPTIONS
        };
        let filters = platform_filters(
            &query(
                QueryValue::Absent,
                QueryValue::One(Some("video")),
                QueryValue::Absent,
                QueryValue::One(Some("music")),
            ),
            Some(&options),
            Some(&["en"]),
        );
        assert_eq!(filters.kind, None);
        assert!(filters.tags.is_empty());
    }

    #[test]
    fn key_escapes_like_json_stringify() {
        let filters = PlatformFilters {
            sort: Some("a\"b\\c\nd".to_string()),
            kind: None,
            languages: vec!["é".to_string()],
            tags: Vec::new(),
        };
        assert_eq!(
            filters.key(),
            "{\"sort\":\"a\\\"b\\\\c\\nd\",\"languages\":[\"é\"],\"tags\":[]}"
        );
    }

    #[test]
    fn update_replaces_in_place_and_drops_empty_values() {
        let current = vec![
            (
                "sort".to_string(),
                QueryChangeValue::One("oldest".to_string()),
            ),
            (
                "tag".to_string(),
                QueryChangeValue::Many(vec!["music".to_string()]),
            ),
            ("q".to_string(), QueryChangeValue::One("cats".to_string())),
        ];
        let next = update_query(
            &current,
            &[
                (
                    "sort".to_string(),
                    Some(QueryChangeValue::One("newest".to_string())),
                ),
                ("tag".to_string(), Some(QueryChangeValue::Many(Vec::new()))),
                (
                    "language".to_string(),
                    Some(QueryChangeValue::Many(vec!["en".to_string()])),
                ),
                ("q".to_string(), None),
                (
                    "type".to_string(),
                    Some(QueryChangeValue::One(String::new())),
                ),
            ],
        );
        assert_eq!(
            next,
            vec![
                (
                    "sort".to_string(),
                    QueryChangeValue::One("newest".to_string())
                ),
                (
                    "language".to_string(),
                    QueryChangeValue::Many(vec!["en".to_string()])
                ),
            ]
        );
    }
}
