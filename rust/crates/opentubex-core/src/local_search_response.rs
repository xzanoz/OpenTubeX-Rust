//! Port of `handleSearchResponse` from
//! `src/renderer/helpers/api/local.js`.
//! The unit tests below mirror `tests/unit/local-search-response.test.mjs`.
//!
//! youtubei.js nodes become [`SearchItem`]s carrying the fields the handler
//! reads, plus the item `parseListItem` would produce for them.

/// A parsed list item, as `parseListItem` returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedItem {
    pub item_type: String,
    pub video_id: Option<String>,
    /// `None` when the parser did not set `isShort`.
    pub is_short: Option<bool>,
}

/// One raw search result node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItem {
    /// The youtubei.js node type, such as `Video` or `BackgroundPromo`.
    pub item_type: String,
    /// Notice title text (`BackgroundPromo` only).
    pub title: String,
    /// Notice body text (`BackgroundPromo` only).
    pub body_text: String,
    /// Name of the notice call-to-action endpoint, if any.
    pub cta_endpoint_name: Option<String>,
    /// What `parseListItem` makes of this item, if anything.
    pub parsed: Option<ParsedItem>,
}

impl SearchItem {
    pub fn new(item_type: &str, parsed: Option<ParsedItem>) -> Self {
        Self {
            item_type: item_type.to_string(),
            title: String::new(),
            body_text: String::new(),
            cta_endpoint_name: None,
            parsed,
        }
    }
}

/// A YouTube search notice, such as the age-confirmation prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchNotice {
    pub title: String,
    pub body: String,
    pub requires_authentication: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResponse {
    pub results: Vec<ParsedItem>,
    pub search_notice: Option<SearchNotice>,
    /// Whether the response itself is kept as continuation data.
    pub has_continuation_data: bool,
}

const RESULT_TYPES: [&str; 6] = [
    "Video",
    "Channel",
    "Playlist",
    "HashtagTile",
    "Movie",
    "LockupView",
];

/// Normalizes a search response: keeps the listable results, surfaces a
/// `BackgroundPromo` notice, and only offers a continuation when results
/// survived filtering (continuations for filtered-out items are unwanted).
///
/// `results` is `None` when the response carries no results at all.
pub fn handle_search_response(
    results: Option<&[SearchItem]>,
    has_continuation: bool,
) -> SearchResponse {
    let search_notice = results
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.item_type == "BackgroundPromo")
        })
        .map(|notice| SearchNotice {
            title: notice.title.clone(),
            body: notice.body_text.clone(),
            // Identified by the sign-in endpoint, not the English text, so
            // localized notices match too.
            requires_authentication: notice.cta_endpoint_name.as_deref() == Some("signInEndpoint"),
        });
    let Some(items) = results else {
        return SearchResponse {
            results: Vec::new(),
            search_notice,
            has_continuation_data: false,
        };
    };
    let results: Vec<ParsedItem> = items
        .iter()
        .filter(|item| RESULT_TYPES.contains(&item.item_type.as_str()))
        .filter_map(|item| item.parsed.clone())
        .map(|mut parsed| {
            if parsed.item_type == "video" && parsed.is_short.is_none() {
                parsed.is_short = Some(false);
            }
            parsed
        })
        .collect();
    SearchResponse {
        has_continuation_data: has_continuation && !results.is_empty(),
        results,
        search_notice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(title: &str, body: &str, endpoint: Option<&str>) -> SearchItem {
        SearchItem {
            title: title.to_string(),
            body_text: body.to_string(),
            cta_endpoint_name: endpoint.map(str::to_string),
            ..SearchItem::new("BackgroundPromo", None)
        }
    }

    #[test]
    fn preserves_youtube_age_confirmation_search_notices() {
        let items = [notice(
            "Confirm your age",
            "These results may be inappropriate for some users.",
            Some("signInEndpoint"),
        )];
        let result = handle_search_response(Some(&items), false);
        assert_eq!(result.results.len(), 0);
        assert!(!result.has_continuation_data);
        let notice = result.search_notice.unwrap();
        assert_eq!(notice.title, "Confirm your age");
        assert_eq!(
            notice.body,
            "These results may be inappropriate for some users."
        );
        assert!(notice.requires_authentication);
    }

    #[test]
    fn identifies_a_localized_sign_in_notice_without_matching_english_text() {
        let items = [notice(
            "Bestätige dein Alter",
            "Diese Ergebnisse sind möglicherweise unangemessen.",
            Some("signInEndpoint"),
        )];
        let result = handle_search_response(Some(&items), false);
        let notice = result.search_notice.unwrap();
        assert_eq!(notice.title, "Bestätige dein Alter");
        assert!(notice.requires_authentication);
    }

    #[test]
    fn keeps_genuine_empty_searches_separate_from_authentication_notices() {
        let result = handle_search_response(Some(&[]), false);
        assert_eq!(result.results.len(), 0);
        assert_eq!(result.search_notice, None);
    }

    #[test]
    fn does_not_offer_authentication_for_unrelated_youtube_search_notices() {
        let items = [notice("No results found", "Try a different search.", None)];
        let result = handle_search_response(Some(&items), false);
        assert!(!result.search_notice.unwrap().requires_authentication);
    }

    #[test]
    fn parses_a_search_continuation_that_has_no_header() {
        // As YouTube sends to mobile browsers: results arrive through an
        // append-continuation command instead of the usual header.
        let items = [SearchItem::new(
            "Video",
            Some(ParsedItem {
                item_type: "video".to_string(),
                video_id: Some("AAAAAAAAAAA".to_string()),
                is_short: None,
            }),
        )];
        let result = handle_search_response(Some(&items), true);
        assert_eq!(result.results.len(), 1);
        assert_eq!(result.results[0].video_id.as_deref(), Some("AAAAAAAAAAA"));
        assert_eq!(result.results[0].is_short, Some(false));
        assert!(result.has_continuation_data);
    }
}
