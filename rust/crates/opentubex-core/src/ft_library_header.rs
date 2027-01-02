//! Port of the pure decisions in
//! `src/renderer/components/FtLibraryHeader.vue`.
//!
//! Caller boundary: rendering, focus movement, the sort menu and
//! swapped-select focus composables, the sort icon lookup, local
//! search registration, and translating labels stay with the caller;
//! it feeds the counts and slot presence in and performs the
//! returned focus and emit decisions. There is no JavaScript unit
//! test for this component; the tests below follow the source
//! branches.

/// Search is offered when there is more than one item to search, or
/// when the page asks for it however few items there are, such as
/// when search also adds them.
pub fn offers_search(count: i64, searchable: bool) -> bool {
    count > 1 || searchable
}

/// A restored, expanded search remains visible and clearable even if
/// the list shrinks below the offering threshold.
pub fn can_search(offers_search: bool, expanded: bool) -> bool {
    offers_search || expanded
}

/// The controls row shows for search, sort, or caller-provided
/// filters such as a season button.
pub fn shows_controls(can_search: bool, offers_sort: bool, has_filters_slot: bool) -> bool {
    can_search || offers_sort || has_filters_slot
}

/// Sort is offered when there is more than one item to order, or
/// when the page asks for it however few items there are, such as a
/// playlist whose remaining pages are still loading. Search being
/// forced on does not by itself offer sort.
pub fn offers_sort(count: i64, sortable: bool) -> bool {
    count > 1 || sortable
}

/// The search toggle button's wiring while collapsed or expanded:
/// expanded it becomes a close button controlling the search region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchButton<'a> {
    /// The `Close` label key when expanded, else the search label.
    pub title: &'a str,
    pub icon: &'static str,
    pub aria_expanded: bool,
    pub aria_controls: Option<&'a str>,
    pub selected: bool,
}

pub fn search_button<'a>(
    expanded: bool,
    search_label: &'a str,
    search_id: &'a str,
) -> SearchButton<'a> {
    if expanded {
        SearchButton {
            title: "Close",
            icon: "xmark",
            aria_expanded: true,
            aria_controls: Some(search_id),
            selected: true,
        }
    } else {
        SearchButton {
            title: search_label,
            icon: "magnifying-glass",
            aria_expanded: false,
            aria_controls: None,
            selected: false,
        }
    }
}

/// A non-empty query expands the search, including on mount with a
/// restored query; an empty query leaves the state as it is, so
/// clearing the text does not collapse the field. Whitespace is a
/// query.
pub fn expanded_for_query(expanded: bool, query: &str) -> bool {
    expanded || !query.is_empty()
}

/// Where focus goes after closing the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseFocus {
    /// The search button, while search is still offered.
    SearchButton,
    /// The title heading, when the button is gone with the search.
    PageTitle,
}

/// Closing the search: it collapses, clears a non-empty query
/// through an `input` emit of the empty string, and moves focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseSearch {
    pub expanded: bool,
    pub emit_input: Option<&'static str>,
    pub focus: CloseFocus,
}

pub fn close_search(query: &str, offers_search: bool) -> CloseSearch {
    CloseSearch {
        expanded: false,
        emit_input: if query.is_empty() { None } else { Some("") },
        focus: if offers_search {
            CloseFocus::SearchButton
        } else {
            CloseFocus::PageTitle
        },
    }
}

/// Escape inside the search closes it, unless an input method is
/// composing, in which case the key belongs to the composition and
/// nothing is prevented or stopped.
pub fn escape_search(is_composing: bool, query: &str, offers_search: bool) -> Option<CloseSearch> {
    if is_composing {
        None
    } else {
        Some(close_search(query, offers_search))
    }
}

/// Find-in-page stays available while the search field is disabled:
/// the local-search target is the search button, or nothing when the
/// caller disabled the input.
pub fn local_search_target(input_disabled: bool) -> Option<&'static str> {
    if input_disabled {
        None
    } else {
        Some("searchButton")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_offering_threshold_and_forcing() {
        assert!(offers_search(2, false));
        assert!(!offers_search(1, false));
        assert!(!offers_search(0, false));
        assert!(!offers_search(-3, false));
        assert!(offers_search(0, true));
        // Expanded keeps a shrunk list's search clearable.
        assert!(can_search(false, true));
        assert!(can_search(true, false));
        assert!(!can_search(false, false));
    }

    #[test]
    fn controls_and_sort_visibility() {
        assert!(shows_controls(true, false, false));
        assert!(shows_controls(false, true, false));
        assert!(shows_controls(false, false, true));
        assert!(!shows_controls(false, false, false));
        assert!(offers_sort(2, false));
        assert!(!offers_sort(1, false));
        assert!(!offers_sort(0, false));
        // A playlist still loading pages offers sort however few
        // rows are in, like search forced on for adding items.
        assert!(offers_sort(0, true));
        assert!(offers_sort(1, true));
    }

    #[test]
    fn search_button_wiring_follows_expansion() {
        assert_eq!(
            search_button(false, "Search playlists", "v1"),
            SearchButton {
                title: "Search playlists",
                icon: "magnifying-glass",
                aria_expanded: false,
                aria_controls: None,
                selected: false,
            }
        );
        assert_eq!(
            search_button(true, "Search playlists", "v1"),
            SearchButton {
                title: "Close",
                icon: "xmark",
                aria_expanded: true,
                aria_controls: Some("v1"),
                selected: true,
            }
        );
    }

    #[test]
    fn a_query_expands_but_clearing_does_not_collapse() {
        assert!(expanded_for_query(false, "lofi"));
        assert!(expanded_for_query(false, " "));
        assert!(expanded_for_query(true, ""));
        assert!(!expanded_for_query(false, ""));
    }

    #[test]
    fn closing_clears_a_query_and_focuses_by_offering() {
        assert_eq!(
            close_search("lofi", true),
            CloseSearch {
                expanded: false,
                emit_input: Some(""),
                focus: CloseFocus::SearchButton,
            }
        );
        assert_eq!(
            close_search("", false),
            CloseSearch {
                expanded: false,
                emit_input: None,
                focus: CloseFocus::PageTitle,
            }
        );
        // A whitespace query still counts as text to clear.
        assert_eq!(close_search(" ", true).emit_input, Some(""));
    }

    #[test]
    fn escape_closes_unless_composing() {
        assert_eq!(escape_search(true, "lofi", true), None);
        assert_eq!(
            escape_search(false, "lofi", true),
            Some(close_search("lofi", true))
        );
    }

    #[test]
    fn local_search_target_drops_when_disabled() {
        assert_eq!(local_search_target(false), Some("searchButton"));
        assert_eq!(local_search_target(true), None);
    }
}
