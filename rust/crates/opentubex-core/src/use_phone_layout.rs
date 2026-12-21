//! Shared phone-layout media queries, ported from
//! `src/renderer/composables/usePhoneLayout.js`. The unit tests mirror
//! `tests/unit/use-phone-layout.test.mjs`.
//!
//! Every list card and icon button asks for the same few queries, so each
//! query string shares one media query list, one value and one change
//! listener. The caller owns the real `MediaQueryList`s: it creates one the
//! first time [`PhoneLayoutQueries::mount`] reports a new query, feeds its
//! `matches` back through `set_list_matches` / `list_changed`, and attaches
//! or detaches the change listener as mount and unmount report.

use std::collections::HashMap;

// Use compact controls when either dimension leaves little room for popups.
pub const PHONE_LAYOUT_QUERY: &str = "(max-width: 600px), (max-height: 600px)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SharedQuery {
    /// The list's own current value, which can go stale while unlistened.
    list_matches: bool,
    /// The shared value consumers read, refreshed on change and on the
    /// first mount after nobody was listening.
    matches: bool,
    consumers: usize,
    listening: bool,
}

/// The shared queries, keyed by query string.
#[derive(Debug, Default)]
pub struct PhoneLayoutQueries {
    queries: HashMap<String, SharedQuery>,
}

impl PhoneLayoutQueries {
    pub fn new() -> Self {
        Self::default()
    }

    /// A consumer mounts for `media_query`, whose list currently matches
    /// `list_matches` (only read when the query is new). Returns whether
    /// the caller must attach the change listener: the first consumer does,
    /// and mounting it first refreshes a possibly stale shared value.
    pub fn mount(&mut self, media_query: &str, list_matches: bool) -> bool {
        let shared = self
            .queries
            .entry(media_query.to_string())
            .or_insert(SharedQuery {
                list_matches,
                matches: list_matches,
                consumers: 0,
                listening: false,
            });
        let first = shared.consumers == 0;
        shared.consumers += 1;
        if first {
            // Nothing listened while no consumer was mounted, so refresh a
            // stale value.
            shared.matches = shared.list_matches;
            shared.listening = true;
        }
        first
    }

    /// A consumer unmounts; returns whether the caller must detach the
    /// change listener because the last consumer went away.
    pub fn unmount(&mut self, media_query: &str) -> bool {
        let Some(shared) = self.queries.get_mut(media_query) else {
            return false;
        };
        shared.consumers = shared.consumers.saturating_sub(1);
        if shared.consumers == 0 {
            shared.listening = false;
            true
        } else {
            false
        }
    }

    /// The shared value every consumer of this query reads.
    pub fn matches(&self, media_query: &str) -> bool {
        self.queries
            .get(media_query)
            .is_some_and(|shared| shared.matches)
    }

    /// How many queries have been created, i.e. how many lists exist.
    pub fn query_count(&self) -> usize {
        self.queries.len()
    }

    /// Whether this query currently has its one change listener attached.
    pub fn is_listening(&self, media_query: &str) -> bool {
        self.queries
            .get(media_query)
            .is_some_and(|shared| shared.listening)
    }

    /// The list's value changed with nobody listening, so the shared value
    /// stays stale until the next mount refreshes it.
    pub fn set_list_matches(&mut self, media_query: &str, matches: bool) {
        if let Some(shared) = self.queries.get_mut(media_query) {
            shared.list_matches = matches;
        }
    }

    /// The list fired `change`: the shared value follows it, but only
    /// while a listener is attached.
    pub fn list_changed(&mut self, media_query: &str, matches: bool) {
        if let Some(shared) = self.queries.get_mut(media_query) {
            shared.list_matches = matches;
            if shared.listening {
                shared.matches = matches;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_with_two_buttons_each_share_one_list_and_listener_per_query() {
        let mut queries = PhoneLayoutQueries::new();
        let modal_query = "(max-width: 900px), (max-height: 600px)";
        let mut consumers: Vec<&str> = Vec::new();
        for _ in 0..200 {
            for query in [PHONE_LAYOUT_QUERY, PHONE_LAYOUT_QUERY, modal_query] {
                queries.mount(query, false);
                consumers.push(query);
            }
        }

        assert_eq!(queries.query_count(), 2);
        assert!(queries.is_listening(PHONE_LAYOUT_QUERY));
        assert!(queries.is_listening(modal_query));
        assert!(consumers.iter().all(|query| !queries.matches(query)));

        queries.list_changed(PHONE_LAYOUT_QUERY, true);
        assert_eq!(
            consumers
                .iter()
                .filter(|query| queries.matches(query))
                .count(),
            400
        );

        for query in &consumers {
            queries.unmount(query);
        }
        assert!(!queries.is_listening(PHONE_LAYOUT_QUERY));
        assert!(!queries.is_listening(modal_query));

        // Nothing listened while unmounted, so a new consumer must not see
        // the stale value.
        queries.set_list_matches(PHONE_LAYOUT_QUERY, false);
        queries.mount(PHONE_LAYOUT_QUERY, false);
        assert_eq!(queries.query_count(), 2);
        assert!(!queries.matches(PHONE_LAYOUT_QUERY));
        assert!(queries.is_listening(PHONE_LAYOUT_QUERY));
        queries.unmount(PHONE_LAYOUT_QUERY);
        assert!(!queries.is_listening(PHONE_LAYOUT_QUERY));
    }
}
