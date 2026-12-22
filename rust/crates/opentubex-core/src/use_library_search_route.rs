//! Port of `src/renderer/composables/useLibrarySearchRoute.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.
//!
//! Restore the search and pagination together on entry and Back. A
//! route replacement for an earlier keystroke must never undo a
//! newer edit. The caller owns the router and reactivity: it calls
//! [`LibrarySearchRoute::new`] with the entry query and restores
//! what it returns, reports each route query change with the
//! current search state, and runs the replacement
//! [`LibrarySearchRoute::begin_save`] returns, reporting its
//! outcome through [`LibrarySearchRoute::finish_save`] after its
//! next tick, so the snapshot stays pending until the route watcher
//! has processed the navigation. Query and state values are ordered
//! name/value pairs; a query value that repeats or is `null` is not
//! a string and never equals a state value.

/// A route query value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteQueryValue {
    Text(String),
    /// A repeated value; a `null` element is a valueless parameter.
    Repeated(Vec<Option<String>>),
    /// A `null` from a valueless parameter.
    Null,
}

/// One entry of a route query, in address order.
pub type RouteQueryEntry = (String, RouteQueryValue);

/// The search state a page saves in the route, by field name.
pub type SearchState = Vec<(String, String)>;

/// What the caller restores from a route query: the query itself
/// and the pagination limit it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct RestoreSearch {
    pub query: Vec<RouteQueryEntry>,
    pub limit: f64,
}

/// The route replacement a save asks the caller to run, preserving
/// scroll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveSearch {
    pub path: String,
    pub query: SearchState,
    pub preserve_scroll: bool,
}

/// How the caller's route replacement ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Replaced,
    /// A duplicated navigation, which the source ignores.
    Duplicated,
    /// Any other navigation failure, which the source rethrows.
    Failed,
}

/// The result of finishing a save: a failure the caller rethrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveFailed;

/// `Number.parseInt` without a radix: leading whitespace and a
/// sign, then decimal digits, or hexadecimal after `0x`. No digits
/// is `NaN`.
pub fn parse_int(value: &str) -> f64 {
    let text = value.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(rest) => (rest, 16),
        None => (text, 10),
    };
    let mut result = 0.0;
    let mut any = false;
    for ch in digits.chars() {
        let Some(digit) = ch.to_digit(radix) else {
            break;
        };
        result = result * radix as f64 + digit as f64;
        any = true;
    }
    if any {
        sign * result
    } else {
        f64::NAN
    }
}

/// The pagination limit a query carries: its `searchDataLimit` when
/// that parses to a positive number, else 100.
fn search_limit(query: &[RouteQueryEntry]) -> f64 {
    let limit = query
        .iter()
        .find(|(name, _)| name == "searchDataLimit")
        .map_or(f64::NAN, |(_, value)| match value {
            // parseInt stringifies its argument, so a repeated
            // value parses from its comma-joined form and a null
            // from the word "null".
            RouteQueryValue::Text(text) => parse_int(text),
            RouteQueryValue::Repeated(values) => parse_int(
                &values
                    .iter()
                    .map(|value| value.as_deref().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            RouteQueryValue::Null => parse_int("null"),
        });
    if limit > 0.0 {
        limit
    } else {
        100.0
    }
}

/// Whether every field of the query already equals the state, as
/// the source compares them with `===`: a field missing from both
/// matches, and a non-string query value never does.
fn matches(fields: &[String], query: &[RouteQueryEntry], state: &[(String, String)]) -> bool {
    fields.iter().all(|field| {
        let query_value = query
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value);
        let state_value = state
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value.as_str());
        match (query_value, state_value) {
            (None, None) => true,
            (Some(RouteQueryValue::Text(text)), Some(state)) => text == state,
            _ => false,
        }
    })
}

/// Keeps a library page's search state in its route query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySearchRoute {
    path: String,
    fields: Vec<String>,
    pending: Vec<SearchState>,
}

impl LibrarySearchRoute {
    /// Starts on the page at `path`, restoring the entry query.
    pub fn new(
        path: &str,
        fields: &[&str],
        entry_query: Vec<RouteQueryEntry>,
    ) -> (Self, RestoreSearch) {
        let restore = RestoreSearch {
            limit: search_limit(&entry_query),
            query: entry_query,
        };
        (
            Self {
                path: path.to_string(),
                fields: fields.iter().map(|field| field.to_string()).collect(),
                pending: Vec::new(),
            },
            restore,
        )
    }

    /// A route query change. Returns what to restore, or `None`
    /// when the route is another page, the query already matches
    /// the current state, or it matches a save still pending, whose
    /// replacement must not undo a newer edit.
    pub fn on_query_changed(
        &self,
        route_path: &str,
        query: Vec<RouteQueryEntry>,
        state: &[(String, String)],
    ) -> Option<RestoreSearch> {
        if route_path != self.path {
            return None;
        }
        if matches(&self.fields, &query, state)
            || self
                .pending
                .iter()
                .any(|pending| matches(&self.fields, &query, pending))
        {
            return None;
        }
        Some(RestoreSearch {
            limit: search_limit(&query),
            query,
        })
    }

    /// Saves the state in the route: snapshots it as pending and
    /// returns the replacement for the caller to run.
    pub fn begin_save(&mut self, state: SearchState) -> SaveSearch {
        self.pending.push(state.clone());
        SaveSearch {
            path: self.path.clone(),
            query: state,
            preserve_scroll: true,
        }
    }

    /// Finishes a save after the caller's next tick: the snapshot
    /// stops being pending, a duplicated navigation is ignored,
    /// and any other failure is reported for the caller to rethrow.
    pub fn finish_save(
        &mut self,
        state: &[(String, String)],
        outcome: SaveOutcome,
    ) -> Result<(), SaveFailed> {
        if let Some(index) = self.pending.iter().position(|pending| pending == state) {
            self.pending.remove(index);
        }
        match outcome {
            SaveOutcome::Replaced | SaveOutcome::Duplicated => Ok(()),
            SaveOutcome::Failed => Err(SaveFailed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(pairs: &[(&str, &str)]) -> Vec<RouteQueryEntry> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), RouteQueryValue::Text(value.to_string())))
            .collect()
    }

    fn state(pairs: &[(&str, &str)]) -> SearchState {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn entry_restores_the_query_and_its_limit() {
        let (_, restore) = LibrarySearchRoute::new(
            "/history",
            &["search"],
            query(&[("search", "cats"), ("searchDataLimit", "250")]),
        );
        assert_eq!(restore.limit, 250.0);
        assert_eq!(restore.query.len(), 2);

        for limit in ["0", "-5", "many", ""] {
            let (_, restore) = LibrarySearchRoute::new(
                "/history",
                &["search"],
                query(&[("searchDataLimit", limit)]),
            );
            assert_eq!(restore.limit, 100.0, "limit {limit:?}");
        }
        let (_, restore) = LibrarySearchRoute::new("/history", &["search"], Vec::new());
        assert_eq!(restore.limit, 100.0);
    }

    #[test]
    fn parse_int_follows_javascript() {
        assert_eq!(parse_int(" 42items"), 42.0);
        assert_eq!(parse_int("+7"), 7.0);
        assert_eq!(parse_int("-3.9"), -3.0);
        assert_eq!(parse_int("0x1f"), 31.0);
        assert!(parse_int("items").is_nan());
        assert!(parse_int("").is_nan());
        assert!(parse_int("-").is_nan());
    }

    #[test]
    fn back_restores_and_matching_queries_do_not() {
        let (route, _) = LibrarySearchRoute::new("/history", &["search"], Vec::new());
        let current = state(&[("search", "dogs")]);

        let restore = route
            .on_query_changed("/history", query(&[("search", "cats")]), &current)
            .expect("a different search restores");
        assert_eq!(restore.limit, 100.0);

        assert!(route
            .on_query_changed("/history", query(&[("search", "dogs")]), &current)
            .is_none());
        assert!(route
            .on_query_changed("/playlists", query(&[("search", "cats")]), &current)
            .is_none());
    }

    #[test]
    fn a_pending_save_never_undoes_a_newer_edit() {
        let (mut route, _) = LibrarySearchRoute::new("/history", &["search"], Vec::new());
        let saved = state(&[("search", "cat")]);
        let save = route.begin_save(saved.clone());
        assert_eq!(save.path, "/history");
        assert_eq!(save.query, saved);
        assert!(save.preserve_scroll);

        // The replacement lands after a newer keystroke.
        let newer = state(&[("search", "cats")]);
        assert!(route
            .on_query_changed("/history", query(&[("search", "cat")]), &newer)
            .is_none());

        route.finish_save(&saved, SaveOutcome::Duplicated).unwrap();
        // Once settled, the same query is a real Back again.
        assert!(route
            .on_query_changed("/history", query(&[("search", "cat")]), &newer)
            .is_some());
    }

    #[test]
    fn a_failed_save_is_reported_and_settled() {
        let (mut route, _) = LibrarySearchRoute::new("/history", &["search"], Vec::new());
        let saved = state(&[("search", "cat")]);
        route.begin_save(saved.clone());
        assert_eq!(
            route.finish_save(&saved, SaveOutcome::Failed),
            Err(SaveFailed)
        );
        let newer = state(&[("search", "cats")]);
        assert!(route
            .on_query_changed("/history", query(&[("search", "cat")]), &newer)
            .is_some());
    }

    #[test]
    fn non_text_query_values_never_match() {
        let (route, _) = LibrarySearchRoute::new("/history", &["search"], Vec::new());
        let repeated = vec![(
            "search".to_string(),
            RouteQueryValue::Repeated(vec![Some("cats".to_string())]),
        )];
        assert!(route
            .on_query_changed("/history", repeated, &state(&[("search", "cats")]))
            .is_some());
    }
}
