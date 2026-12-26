//! Dailymotion home and search, anonymous: no account, no fetch
//! here. The shell requests the URLs this module plans and hands
//! the parsed JSON back; every answer becomes the
//! [`ExternalCard`] rows the generic external list screens
//! already render (`crate::data`).
//!
//! Both lists are the public API's video list
//! (`GET https://api.dailymotion.com/videos`), which answers
//! signed-out: home asks for `sort=trending`, search for the
//! validated `search` terms, and both name the same
//! `fields` the channel pages already request
//! (`opentubex_core::dailymotion::VIDEO_FIELDS`), so one parser
//! reads either answer. Continuations are the next page
//! number, minted only while the answer says `has_more`.
//!
//! Validation and row rules are the ported ones in
//! `opentubex_core::dailymotion` (query length, page shape,
//! private/unpublished/live rows); this file only adapts JSON
//! documents to that module's inputs and its results to cards,
//! so the two cannot drift. Wiring (module registration, route,
//! fetching, rendering) is the coordinator's, not this file's.

use serde_json::Value;

use opentubex_core::dailymotion as dm;

use crate::data::{ExternalCard, ExternalItem, ExternalResult};

/// The home screen's trending page: the public video list
/// sorted by `trending`, one page per continuation. `None`
/// for a continuation this platform does not mint (anything
/// but the next page number), which answers no cards and
/// makes no request, as `listPage` in `dailymotion.js` does.
pub fn dailymotion_home_request(continuation: Option<&str>) -> Option<String> {
    let page = dm::list_page_number(continuation)?;
    Some(
        dm::ApiRequest {
            path: "/videos".to_owned(),
            params: vec![
                ("fields".to_owned(), dm::VIDEO_FIELDS.to_owned()),
                ("sort".to_owned(), "trending".to_owned()),
                ("limit".to_owned(), dm::PAGE_SIZE.to_string()),
                ("page".to_owned(), page.to_string()),
            ],
        }
        .url(),
    )
}

/// One search page over the same video list. The query is
/// trimmed and rejected when empty or longer than 150 UTF-16
/// code units, and the continuation follows the home rule;
/// either rejection is `None`, no request. Channel search
/// stays with the platform search the shell already plans
/// (`search_request` in core, type `channels`); the generic
/// home search box asks about videos.
pub fn dailymotion_search_request(query: &str, continuation: Option<&str>) -> Option<String> {
    dm::search_request(Some(query), "videos", continuation).map(|request| request.url())
}

/// One home or search answer (`{list: [...], has_more}`) as
/// item cards in the API's order, with the next page's
/// continuation (`None` at the end). Rows the platform parser
/// rejects (a non-xid ID, a private or unpublished video)
/// drop out, repeats of a video already on the page keep the
/// first, and a document without a list is an empty page, not
/// an error. An invalid continuation is likewise an empty
/// page: its request was never made. `now_ms` dates live and
/// upcoming rows, as the channel page passes it.
pub fn dailymotion_video_cards(
    doc: &Value,
    continuation: Option<&str>,
    now_ms: i64,
) -> (Vec<ExternalCard>, Option<String>) {
    let Some(page) = dm::list_page_number(continuation) else {
        return (Vec::new(), None);
    };
    let entries = doc
        .get("list")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut cards: Vec<ExternalCard> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // One planned page asks for PAGE_SIZE entries; more in one
    // answer belong to the next page (see PeerTube's page).
    for entry in entries.iter().take(dm::PAGE_SIZE as usize) {
        let Some(item) = video_item(entry, now_ms) else {
            continue;
        };
        let card = ExternalCard::from_result(&ExternalResult::Item(item));
        // Dedupe by video, not the card key: a repeat row may
        // carry thinner owner fields than the first copy.
        if seen.insert((card.platform.clone(), card.id.clone())) {
            cards.push(card);
        }
    }
    let has_more = doc.get("has_more").and_then(Value::as_bool) == Some(true);
    // A minted token must plan the next request: the last
    // accepted page mints none, since its successor's token
    // would be rejected as a continuation.
    let continuation =
        dm::next_continuation(entries.len(), has_more, page).filter(|next| dm::is_page(next));
    (cards, continuation)
}

/// One API video row as the data layer's item, through the
/// core parser so title/author fallbacks, live and upcoming
/// dating, and https-only thumbnails match the channel page.
fn video_item(doc: &Value, now_ms: i64) -> Option<ExternalItem> {
    let item = dm::parse_video(
        Some(&dm::VideoData {
            id: doc.get("id").and_then(Value::as_str),
            title: doc.get("title").and_then(Value::as_str),
            owner: dm::OwnerData {
                owner: doc.get("owner").and_then(Value::as_str),
                screenname: doc.get("owner.screenname").and_then(Value::as_str),
                username: doc.get("owner.username").and_then(Value::as_str),
                avatar_80_url: doc.get("owner.avatar_80_url").and_then(Value::as_str),
            },
            thumbnail_360_url: doc.get("thumbnail_360_url").and_then(Value::as_str),
            created_time: doc.get("created_time").and_then(Value::as_f64),
            start_time: doc.get("start_time").and_then(Value::as_f64),
            duration: doc.get("duration").and_then(Value::as_f64),
            views_total: doc.get("views_total").and_then(Value::as_f64),
            mode: doc.get("mode").and_then(Value::as_str),
            onair: doc.get("onair").and_then(Value::as_bool),
            private: doc.get("private").and_then(Value::as_bool),
            published: doc.get("published").and_then(Value::as_bool),
        }),
        now_ms as f64,
    )?;
    Some(ExternalItem {
        platform: item.platform.to_owned(),
        id: item.id,
        url: item.url,
        title: item.title,
        author: item.author,
        channel_id: item.channel_id,
        author_avatar: item.author_avatar.unwrap_or_default(),
        thumbnail: item.thumbnail,
        published_ms: item.published.map(|ms| ms as i64),
        duration_seconds: item.duration,
        view_count: item.view_count,
        is_live: item.is_live,
        is_upcoming: item.is_upcoming,
        is_audio: false,
        is_new: false,
        category: String::new(),
        category_id: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ExternalCardKind;
    use serde_json::json;

    const NOW_MS: i64 = 1_700_000_000_000;

    fn videos_doc() -> Value {
        json!({
            "page": 1,
            "limit": 20,
            "explicit": false,
            "has_more": true,
            "list": [
                {
                    "id": "x7abc12",
                    "title": "  Morning Ride  ",
                    "owner": "xowner1",
                    "owner.screenname": "Trail Crew",
                    "owner.username": "trailcrew",
                    "owner.avatar_80_url": "https://s1.dmcdn.net/avatar.jpg",
                    "thumbnail_360_url": "https://s1.dmcdn.net/thumb.jpg",
                    "created_time": 1_699_990_000,
                    "duration": 754,
                    "views_total": 12_345,
                    "mode": "vod",
                    "onair": false,
                    "private": false,
                    "published": true
                },
                // A repeat of the first row keeps the first.
                { "id": "x7abc12", "title": "Morning Ride Again" },
                { "id": "xprivate1", "title": "Hidden", "private": true },
                { "id": "xunpub12", "title": "Draft", "published": false },
                { "id": "not-an-xid", "title": "Foreign" },
                {
                    "id": "xlive123",
                    "title": "Live Now",
                    "owner": "xowner2",
                    "owner.username": "livenow",
                    "thumbnail_360_url": "http://s1.dmcdn.net/live.jpg",
                    "duration": 3600,
                    "views_total": 42,
                    "mode": "live",
                    "onair": true
                },
                {
                    "id": "xsoon123",
                    "title": "Starting Soon",
                    "mode": "live",
                    "onair": false,
                    "start_time": 1_700_003_600
                },
                "not an object"
            ]
        })
    }

    #[test]
    fn home_asks_for_trending_videos_with_the_shared_fields() {
        let url = dailymotion_home_request(None).expect("first page");
        assert!(url.starts_with("https://api.dailymotion.com/videos?fields="));
        assert!(url.contains(&dm::VIDEO_FIELDS.replace(',', "%2C")));
        assert!(url.ends_with("&sort=trending&limit=20&page=1"));

        let next = dailymotion_home_request(Some("2")).expect("second page");
        assert!(next.ends_with("&sort=trending&limit=20&page=2"));

        // Continuations the platform does not mint ask nothing.
        for bad in ["0", "01", "-1", "next", "100000", ""] {
            assert_eq!(dailymotion_home_request(Some(bad)), None, "{bad}");
        }
    }

    #[test]
    fn search_validates_the_query_before_asking() {
        let url = dailymotion_search_request("  lofi beats & more ", None).expect("search");
        assert!(url.starts_with("https://api.dailymotion.com/videos?search="));
        assert!(url.contains("search=lofi+beats+%26+more"));
        assert!(url.contains(&dm::VIDEO_FIELDS.replace(',', "%2C")));
        assert!(url.ends_with("&limit=20&page=1"));
        assert!(dailymotion_search_request("lofi", Some("3"))
            .expect("third page")
            .ends_with("&page=3"));

        // Blank, over-long, and badly continued searches ask
        // nothing; 150 UTF-16 units is the platform's limit.
        assert_eq!(dailymotion_search_request("   ", None), None);
        assert_eq!(dailymotion_search_request(&"x".repeat(151), None), None);
        assert!(dailymotion_search_request(&"x".repeat(150), None).is_some());
        assert_eq!(dailymotion_search_request("lofi", Some("0")), None);
    }

    #[test]
    fn video_page_is_item_cards_with_continuation() {
        let (cards, continuation) = dailymotion_video_cards(&videos_doc(), None, NOW_MS);
        let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
        // API order stands; private, unpublished, foreign, and
        // repeated rows drop.
        assert_eq!(ids, ["x7abc12", "xlive123", "xsoon123"]);
        assert_eq!(continuation.as_deref(), Some("2"));

        let ride = &cards[0];
        assert_eq!(ride.kind, ExternalCardKind::Item);
        assert_eq!(ride.platform, "dailymotion");
        assert_eq!(ride.title, "Morning Ride");
        assert_eq!(ride.channel_name, "Trail Crew");
        assert_eq!(ride.channel_id, "xowner1");
        assert_eq!(
            ride.channel_href.as_deref(),
            Some("#/external-channel?platform=dailymotion&id=xowner1")
        );
        assert_eq!(
            ride.href,
            "#/external-media?url=https%3A%2F%2Fwww.dailymotion.com%2Fvideo%2Fx7abc12"
        );
        assert_eq!(ride.url, "https://www.dailymotion.com/video/x7abc12");
        assert_eq!(ride.thumbnail, "https://s1.dmcdn.net/thumb.jpg");
        assert_eq!(ride.duration_seconds, Some(754));
        assert_eq!(ride.view_count, Some(12_345));
        assert!(!ride.is_live);

        // A live row keeps no duration and no plain-http
        // thumbnail; its author falls back to the username.
        let live = &cards[1];
        assert!(live.is_live);
        assert_eq!(live.duration_seconds, None);
        assert_eq!(live.thumbnail, "");
        assert_eq!(live.channel_name, "livenow");
    }

    #[test]
    fn continuation_ends_with_the_list() {
        // The last page has no continuation, and an empty list
        // mints none even when the answer claims more.
        let mut doc = videos_doc();
        doc["has_more"] = json!(false);
        let (_, last) = dailymotion_video_cards(&doc, Some("4"), NOW_MS);
        assert_eq!(last, None);

        let (cards, none) =
            dailymotion_video_cards(&json!({"list": [], "has_more": true}), None, NOW_MS);
        assert!(cards.is_empty());
        assert_eq!(none, None);

        // No list, or a continuation that was never requested,
        // is an empty page rather than an error.
        let (cards, none) = dailymotion_video_cards(&json!({}), None, NOW_MS);
        assert!(cards.is_empty());
        assert_eq!(none, None);
        let (cards, none) = dailymotion_video_cards(&videos_doc(), Some("0"), NOW_MS);
        assert!(cards.is_empty());
        assert_eq!(none, None);
    }

    #[test]
    fn continuation_ends_at_the_last_accepted_page() {
        // The page before the largest accepted one mints
        // exactly that token, and both planners accept it.
        let (cards, next) = dailymotion_video_cards(&videos_doc(), Some("99998"), NOW_MS);
        assert!(!cards.is_empty());
        assert_eq!(next.as_deref(), Some("99999"));
        assert!(dailymotion_home_request(next.as_deref()).is_some());
        assert!(dailymotion_search_request("lofi", next.as_deref()).is_some());

        // The last accepted page keeps its cards but mints no
        // successor token the planners would reject.
        let (cards, none) = dailymotion_video_cards(&videos_doc(), Some("99999"), NOW_MS);
        assert!(!cards.is_empty());
        assert_eq!(none, None);
    }

    #[test]
    fn malformed_answers_and_tokens_end_the_list() {
        // Only a boolean `has_more` continues the list.
        for has_more in [json!(1), json!("true"), json!(null)] {
            let mut doc = videos_doc();
            doc["has_more"] = has_more;
            let (cards, none) = dailymotion_video_cards(&doc, None, NOW_MS);
            assert!(!cards.is_empty());
            assert_eq!(none, None);
        }
        let mut doc = videos_doc();
        doc.as_object_mut().unwrap().remove("has_more");
        let (_, none) = dailymotion_video_cards(&doc, None, NOW_MS);
        assert_eq!(none, None);

        // A page whose rows all drop still advances while the
        // API says more, so filtering cannot stall load-more.
        let doc = json!({
            "has_more": true,
            "list": [{ "id": "xprivate1", "title": "Hidden", "private": true }]
        });
        let (cards, next) = dailymotion_video_cards(&doc, Some("2"), NOW_MS);
        assert!(cards.is_empty());
        assert_eq!(next.as_deref(), Some("3"));

        // Tokens of any other shape plan nothing and parse as
        // an empty page, home and search alike.
        for bad in ["+2", " 2", "2 ", "2.0"] {
            assert_eq!(dailymotion_home_request(Some(bad)), None, "{bad}");
            assert_eq!(dailymotion_search_request("lofi", Some(bad)), None, "{bad}");
            let (cards, none) = dailymotion_video_cards(&videos_doc(), Some(bad), NOW_MS);
            assert!(cards.is_empty(), "{bad}");
            assert_eq!(none, None, "{bad}");
        }
    }
}
