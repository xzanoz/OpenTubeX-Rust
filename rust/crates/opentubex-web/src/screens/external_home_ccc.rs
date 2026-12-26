//! media.ccc.de home and search, anonymous: no account, no fetch
//! here. The shell requests the URLs this module plans and hands
//! the parsed JSON back; every answer becomes the
//! [`ExternalCard`] rows the generic external list screens
//! already render (`crate::data`).
//!
//! Home is the conference list (`GET
//! https://api.media.ccc.de/public/conferences`), newest release
//! first, the same order `searchConferences` in
//! `src/platforms/mediaccc.js` sorts by; a conference is a
//! channel card and opens the existing external-channel route,
//! where its talks already play. Search keeps the platform's
//! own split: talks go to the API's `events/search` endpoint,
//! conferences are filtered locally over the full list because
//! the API only searches talks. A third, purely local filter
//! searches a talk list the shell already holds (one
//! conference's talks, a loaded search page) without another
//! request.
//!
//! All validation, ordering, and continuation rules are the
//! ported ones in `opentubex_core::mediaccc`; this file only
//! adapts JSON documents to that module's inputs and its
//! results to cards, so the two cannot drift. Wiring (module
//! registration, route, fetching, rendering) is the
//! coordinator's, not this file's.

use serde_json::Value;

use opentubex_core::mediaccc::{
    self, Channel, ConferenceInput, EventInput, Item, Page, SearchPlan, SearchResult,
};

use crate::data::{ExternalCard, ExternalChannel, ExternalItem, ExternalResult};

/// Which half of media.ccc.de a search asks about, the
/// platform's `searchTypes` (`videos` talks, `channels`
/// conferences).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CccSearchKind {
    Talks,
    Conferences,
}

impl CccSearchKind {
    fn as_platform_type(self) -> &'static str {
        match self {
            Self::Talks => "videos",
            Self::Conferences => "channels",
        }
    }
}

/// What a home or search screen should request next; the shell
/// fetches `url` anonymously and feeds the document (and, for
/// talk search, the `total`/`per-page` response headers) back
/// to the matching parser below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CccRequest {
    /// No request: an empty or over-long query, a continuation
    /// the platform does not mint, or a second conference page
    /// (the local filter answers in one page). Render no cards.
    None,
    /// The conference list, for the home screen's recent
    /// conferences or a local conference search.
    Conferences { url: String },
    /// One page of talk search results.
    Talks { url: String, page: i64 },
}

/// The home screen's one request: every conference, which
/// [`ccc_recent_conference_cards`] then orders newest first.
pub fn ccc_home_request() -> CccRequest {
    CccRequest::Conferences {
        url: mediaccc::conferences_api_url(),
    }
}

/// Plans a search the way `search` in mediaccc.js does: talks
/// page through `events/search`, conferences fetch the full
/// list once and filter it with
/// [`ccc_conference_search_cards`].
pub fn ccc_search_request(
    query: &str,
    kind: CccSearchKind,
    continuation: Option<&str>,
) -> CccRequest {
    match mediaccc::plan_search(Some(query), kind.as_platform_type(), continuation) {
        SearchPlan::Empty => CccRequest::None,
        SearchPlan::Conferences { .. } => ccc_home_request(),
        SearchPlan::Talks { url, page } => CccRequest::Talks { url, page },
    }
}

/// Recent conferences for the home screen: the
/// `{conferences: [...]}` document as channel cards, newest
/// `event_last_released_at` first, at most `limit` of them.
/// Rows the platform parser rejects (an acronym that is not
/// one) drop out; a document without a conference list is an
/// empty home, not an error.
pub fn ccc_recent_conference_cards(doc: &Value, limit: usize) -> Vec<ExternalCard> {
    let mut cards = cards_from_page(mediaccc::search_conferences(&conference_inputs(doc), "")).0;
    cards.truncate(limit);
    cards
}

/// Conference search over the same document: every word of the
/// query must appear in the title, acronym, or slug (so
/// `congress/2024` finds a series), newest first.
pub fn ccc_conference_search_cards(doc: &Value, query: &str) -> Vec<ExternalCard> {
    cards_from_page(mediaccc::search_conferences(&conference_inputs(doc), query)).0
}

/// One page of talk search: the `{events: [...]}` document
/// plus the response's `total` and `per-page` headers, as item
/// cards in the API's order, with the next page's continuation
/// (`None` at the end). Talks without a GUID or a talk page on
/// media.ccc.de drop out. `page` is the page
/// [`ccc_search_request`] planned (1 to six digits); anything
/// else still parses its cards but mints no continuation,
/// rather than a restart or a token the planner rejects.
pub fn ccc_talk_search_cards(
    doc: &Value,
    total_header: Option<&str>,
    per_page_header: Option<&str>,
    page: i64,
) -> (Vec<ExternalCard>, Option<String>) {
    let planned = (1..=999_999).contains(&page);
    // One planned page asks for SEARCH_PAGE_SIZE talks; more in
    // one answer belong to the next page (see PeerTube's page),
    // and cloning every row's fields to drop them is waste.
    let (cards, continuation) = cards_from_page(mediaccc::talk_search_page(
        &event_inputs(doc, Some(mediaccc::SEARCH_PAGE_SIZE as usize)),
        total_header,
        per_page_header,
        if planned { page } else { 1 },
    ));
    // Page 999999 would mint a seven-digit token, which the
    // planner does not take back; that ends load-more honestly.
    let continuation = continuation.filter(|token| planned && token.len() <= 6);
    (cards, continuation)
}

/// The newest talks of an `{events: [...]}` document (one
/// conference's list, as its page returns), at most `limit`:
/// the home screen's recent talks when the shell already holds
/// a conference, and `getLatestItems`' order. Undated talks
/// sort last, as the channel page sorts them.
pub fn ccc_recent_talk_cards(doc: &Value, limit: usize) -> Vec<ExternalCard> {
    let mut items: Vec<Item> = event_inputs(doc, None)
        .iter()
        .filter_map(|event| mediaccc::parse_event(event.as_ref(), None))
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.published));
    items.truncate(limit);
    items
        .iter()
        .map(|item| card_from_result(SearchResult::Item(item.clone())))
        .collect()
}

/// Local search over cards the shell already holds: every word
/// of the query must appear in the title or the channel name,
/// case-insensitively, order preserved. An empty query keeps
/// the whole list, so clearing the search box restores it
/// without a request.
pub fn ccc_local_search_cards(cards: &[ExternalCard], query: &str) -> Vec<ExternalCard> {
    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    cards
        .iter()
        .filter(|card| {
            let haystack = format!("{} {}", card.title, card.channel_name).to_lowercase();
            words.iter().all(|word| haystack.contains(word.as_str()))
        })
        .cloned()
        .collect()
}

// ---------------------------------------------------------------- adapters

fn text_field(doc: &Value, key: &str) -> Option<String> {
    doc.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn number_field(doc: &Value, key: &str) -> Option<f64> {
    doc.get(key).and_then(Value::as_f64)
}

/// The `conferences` list as core inputs; a row that is not an
/// object stays `None`, which the core parsers drop, as the
/// JavaScript drops it.
fn conference_inputs(doc: &Value) -> Vec<Option<ConferenceInput>> {
    doc.get("conferences")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    row.is_object().then(|| ConferenceInput {
                        acronym: text_field(row, "acronym"),
                        title: text_field(row, "title"),
                        slug: text_field(row, "slug"),
                        description: text_field(row, "description"),
                        logo_url: text_field(row, "logo_url"),
                        event_last_released_at: text_field(row, "event_last_released_at"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The `events` list as core inputs, same row rule as above.
fn event_inputs(doc: &Value, limit: Option<usize>) -> Vec<Option<EventInput>> {
    doc.get("events")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(limit.unwrap_or(usize::MAX))
                .map(|row| {
                    row.is_object().then(|| EventInput {
                        guid: text_field(row, "guid"),
                        title: text_field(row, "title"),
                        frontend_link: text_field(row, "frontend_link"),
                        thumb_url: text_field(row, "thumb_url"),
                        poster_url: text_field(row, "poster_url"),
                        date: text_field(row, "date"),
                        release_date: text_field(row, "release_date"),
                        length: number_field(row, "length"),
                        duration: number_field(row, "duration"),
                        view_count: number_field(row, "view_count"),
                        conference_title: text_field(row, "conference_title"),
                        conference_url: text_field(row, "conference_url"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn cards_from_page(page: Page) -> (Vec<ExternalCard>, Option<String>) {
    (
        page.results.into_iter().map(card_from_result).collect(),
        page.continuation,
    )
}

/// One core result as the card the list screens render, through
/// the data layer's own shapes so hrefs, keys, and counts are
/// built exactly once, there.
fn card_from_result(result: SearchResult) -> ExternalCard {
    let result = match result {
        SearchResult::Channel(channel) => ExternalResult::Channel(channel_from_core(channel)),
        SearchResult::Item(item) => ExternalResult::Item(item_from_core(item)),
    };
    ExternalCard::from_result(&result)
}

fn channel_from_core(channel: Channel) -> ExternalChannel {
    ExternalChannel {
        platform: channel.platform.to_owned(),
        id: channel.id,
        name: channel.name,
        url: channel.url,
        avatar: channel.avatar.unwrap_or_default(),
        banner: String::new(),
        description: channel.description.unwrap_or_default(),
        follower_count: None,
    }
}

fn item_from_core(item: Item) -> ExternalItem {
    ExternalItem {
        platform: item.platform.to_owned(),
        id: item.id,
        url: item.url,
        title: item.title,
        author: item.author,
        channel_id: item.channel_id,
        author_avatar: String::new(),
        thumbnail: item.thumbnail,
        published_ms: item.published,
        duration_seconds: item.duration,
        view_count: item.view_count,
        is_live: false,
        is_upcoming: false,
        is_audio: false,
        is_new: false,
        category: String::new(),
        category_id: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ExternalCardKind;
    use serde_json::json;

    fn conferences_doc() -> Value {
        json!({
            "conferences": [
                {
                    "acronym": "38c3",
                    "title": "38th Chaos Communication Congress",
                    "slug": "congress/2024",
                    "description": "Illegal Instructions",
                    "logo_url": "https://static.media.ccc.de/media/congress/2024/logo.png",
                    "event_last_released_at": "2025-01-02T10:00:00.000+01:00"
                },
                {
                    "acronym": "eh22",
                    "title": "Easterhegg 2022",
                    "slug": "eh/2022",
                    "logo_url": "http://static.media.ccc.de/logo.png",
                    "event_last_released_at": "2022-04-18T10:00:00.000+02:00"
                },
                {
                    "acronym": "froscon2024",
                    "slug": "froscon/2024",
                    "event_last_released_at": "2024-08-04T10:00:00.000+02:00"
                },
                { "acronym": "..", "title": "Not a conference" },
                "not an object"
            ]
        })
    }

    fn events_doc() -> Value {
        json!({
            "events": [
                {
                    "guid": "guid-old",
                    "title": "Opening Keynote",
                    "frontend_link": "https://media.ccc.de/v/38c3-1-opening",
                    "thumb_url": "https://static.media.ccc.de/media/congress/2024/1.jpg",
                    "release_date": "2024-12-27T12:00:00.000+01:00",
                    "length": 3600,
                    "view_count": 1200,
                    "conference_title": "38C3",
                    "conference_url": "https://api.media.ccc.de/public/conferences/38c3"
                },
                {
                    "guid": "guid-new",
                    "title": "Closing Talk",
                    "frontend_link": "https://media.ccc.de/v/38c3-2-closing",
                    "poster_url": "https://static.media.ccc.de/media/congress/2024/2.jpg",
                    "date": "2024-12-30",
                    "duration": 1800,
                    "conference_title": "38C3",
                    "conference_url": "https://api.media.ccc.de/public/conferences/38c3"
                },
                {
                    "guid": "guid-foreign",
                    "title": "Elsewhere",
                    "frontend_link": "https://example.test/v/talk"
                },
                { "title": "No GUID", "frontend_link": "https://media.ccc.de/v/38c3-3-x" }
            ]
        })
    }

    #[test]
    fn home_asks_for_the_conference_list() {
        assert_eq!(
            ccc_home_request(),
            CccRequest::Conferences {
                url: "https://api.media.ccc.de/public/conferences".to_owned()
            }
        );
    }

    #[test]
    fn recent_conferences_are_channel_cards_newest_first() {
        let cards = ccc_recent_conference_cards(&conferences_doc(), 10);
        let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(ids, ["38c3", "froscon2024", "eh22"]);

        let congress = &cards[0];
        assert_eq!(congress.kind, ExternalCardKind::Channel);
        assert_eq!(congress.platform, "mediaccc");
        assert_eq!(congress.title, "38th Chaos Communication Congress");
        assert_eq!(
            congress.href,
            "#/external-channel?platform=mediaccc&id=38c3"
        );
        assert_eq!(congress.url, "https://media.ccc.de/c/38c3");
        assert_eq!(
            congress.thumbnail,
            "https://static.media.ccc.de/media/congress/2024/logo.png"
        );
        // A missing title falls back to the acronym, and a
        // plain-http logo never reaches the card.
        assert_eq!(cards[1].title, "froscon2024");
        assert_eq!(cards[2].thumbnail, "");

        assert_eq!(ccc_recent_conference_cards(&conferences_doc(), 2).len(), 2);
        assert!(ccc_recent_conference_cards(&json!({}), 10).is_empty());
        assert!(ccc_recent_conference_cards(&json!({"conferences": "no"}), 10).is_empty());
    }

    #[test]
    fn conference_search_matches_every_word_including_the_slug() {
        let doc = conferences_doc();
        let by_slug = ccc_conference_search_cards(&doc, "congress/2024");
        assert_eq!(by_slug.len(), 1);
        assert_eq!(by_slug[0].id, "38c3");

        let by_words = ccc_conference_search_cards(&doc, "chaos congress");
        assert_eq!(by_words.len(), 1);
        assert!(ccc_conference_search_cards(&doc, "chaos easterhegg").is_empty());
    }

    #[test]
    fn search_plans_follow_the_platform_split() {
        assert_eq!(
            ccc_search_request("  keynote ", CccSearchKind::Talks, None),
            CccRequest::Talks {
                url: "https://api.media.ccc.de/public/events/search?q=keynote&page=1".to_owned(),
                page: 1
            }
        );
        assert_eq!(
            ccc_search_request("keynote", CccSearchKind::Talks, Some("3")),
            CccRequest::Talks {
                url: "https://api.media.ccc.de/public/events/search?q=keynote&page=3".to_owned(),
                page: 3
            }
        );
        assert_eq!(
            ccc_search_request("congress", CccSearchKind::Conferences, None),
            ccc_home_request()
        );
        // Nothing to request: blank, over-long, a continuation
        // the platform never mints, a second conference page.
        assert_eq!(
            ccc_search_request("  ", CccSearchKind::Talks, None),
            CccRequest::None
        );
        assert_eq!(
            ccc_search_request(&"x".repeat(201), CccSearchKind::Talks, None),
            CccRequest::None
        );
        assert_eq!(
            ccc_search_request("keynote", CccSearchKind::Talks, Some("0")),
            CccRequest::None
        );
        assert_eq!(
            ccc_search_request("congress", CccSearchKind::Conferences, Some("2")),
            CccRequest::None
        );
    }

    #[test]
    fn talk_search_page_is_item_cards_with_continuation() {
        let (cards, continuation) = ccc_talk_search_cards(&events_doc(), Some("60"), Some("25"), 1);
        let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
        // API order stands; foreign and GUID-less rows drop.
        assert_eq!(ids, ["guid-old", "guid-new"]);
        assert_eq!(continuation.as_deref(), Some("2"));

        let keynote = &cards[0];
        assert_eq!(keynote.kind, ExternalCardKind::Item);
        assert_eq!(keynote.platform, "mediaccc");
        assert_eq!(keynote.title, "Opening Keynote");
        assert_eq!(keynote.channel_name, "38C3");
        assert_eq!(keynote.channel_id, "38c3");
        assert_eq!(
            keynote.channel_href.as_deref(),
            Some("#/external-channel?platform=mediaccc&id=38c3")
        );
        assert_eq!(
            keynote.href,
            "#/external-media?url=https%3A%2F%2Fmedia.ccc.de%2Fv%2F38c3-1-opening"
        );
        assert_eq!(keynote.duration_seconds, Some(3600));
        assert_eq!(keynote.view_count, Some(1200));
        assert!(!keynote.is_live);
        // The poster stands in when there is no thumbnail.
        assert_eq!(
            cards[1].thumbnail,
            "https://static.media.ccc.de/media/congress/2024/2.jpg"
        );

        // The last page has no continuation.
        let (_, last) = ccc_talk_search_cards(&events_doc(), Some("60"), Some("25"), 3);
        assert_eq!(last, None);
    }

    #[test]
    fn recent_talks_sort_newest_first_and_limit() {
        let cards = ccc_recent_talk_cards(&events_doc(), 10);
        let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(ids, ["guid-new", "guid-old"]);
        assert_eq!(ccc_recent_talk_cards(&events_doc(), 1)[0].id, "guid-new");
        assert!(ccc_recent_talk_cards(&json!({}), 10).is_empty());
    }

    #[test]
    fn local_search_filters_loaded_cards_without_a_request() {
        let cards = ccc_recent_talk_cards(&events_doc(), 10);
        let hits = ccc_local_search_cards(&cards, "CLOSING 38c3");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "guid-new");
        assert_eq!(ccc_local_search_cards(&cards, "").len(), cards.len());
        assert!(ccc_local_search_cards(&cards, "keynote closing").is_empty());
    }

    #[test]
    fn talk_search_continuation_edges() {
        let doc = events_doc();
        // The exact last page ends; the page before it continues.
        assert_eq!(
            ccc_talk_search_cards(&doc, Some("50"), Some("25"), 2).1,
            None
        );
        assert_eq!(
            ccc_talk_search_cards(&doc, Some("50"), Some("25"), 1)
                .1
                .as_deref(),
            Some("2")
        );
        assert_eq!(
            ccc_talk_search_cards(&doc, Some("51"), Some("25"), 2)
                .1
                .as_deref(),
            Some("3")
        );
        // An empty page never continues, whatever the total says,
        // and a short page without headers is the last one.
        let (cards, continuation) =
            ccc_talk_search_cards(&json!({ "events": [] }), Some("100"), Some("25"), 1);
        assert!(cards.is_empty());
        assert_eq!(continuation, None);
        assert_eq!(ccc_talk_search_cards(&doc, None, None, 1).1, None);
        assert_eq!(
            ccc_talk_search_cards(&json!({}), Some("100"), None, 1).1,
            None
        );
        // A page the planner never made parses its cards but
        // mints no restart or rejected token, and cannot overflow.
        for page in [0, -1, 1_000_000, i64::MAX] {
            let (cards, continuation) = ccc_talk_search_cards(&doc, Some("60"), Some("25"), page);
            assert_eq!(cards.len(), 2, "page {page}");
            assert_eq!(continuation, None, "page {page}");
        }
        // The largest planned page would mint a seven-digit
        // token the planner rejects, so load-more ends there.
        assert_eq!(
            ccc_talk_search_cards(&doc, Some("999999999"), Some("25"), 999_999).1,
            None
        );
        // Broken tokens plan nothing, for talks or conferences;
        // the conference home has no second page at all.
        for broken in ["", "01", "-1", " 2", "2.0", "1234567"] {
            assert_eq!(
                ccc_search_request("keynote", CccSearchKind::Talks, Some(broken)),
                CccRequest::None,
                "talk token {broken:?}"
            );
            assert_eq!(
                ccc_search_request("congress", CccSearchKind::Conferences, Some(broken)),
                CccRequest::None,
                "conference token {broken:?}"
            );
        }
    }
}
