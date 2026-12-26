//! Odysee generic home and search, anonymous: the trending
//! `claim_search` the Odysee home feed answers signed out, and
//! the lighthouse search of `search` in `src/platforms/odysee.js`
//! (hits first, then the claims behind them by ID). No account
//! token anywhere; the public proxy and the search index need
//! none.
//!
//! Caller boundary, same as the other screens: nothing here
//! fetches. The shell sends each planned [`ExternalRequest`]
//! (a GET as-is, a POST with its headers and JSON body) and
//! hands the answer back to the matching parser, which returns
//! the [`ExternalPage`] list screens already render through
//! `ExternalPage::cards`. Eligibility, page URLs, search
//! parameters, and continuations are core `odysee` decisions,
//! called not copied; this file adds the two request plans and
//! the claim-to-card parsing `data.rs` keeps private for its
//! channel/playlist documents. Wiring (module registration,
//! route, fetch loop) is the coordinator's, not this file's.

use serde_json::Value;

use opentubex_core::odysee as od;
use opentubex_core::platform_normalize;

use crate::data::{
    ExternalChannel, ExternalItem, ExternalPage, ExternalRequest, ExternalResult, InnertubeRequest,
};

/// Home ordering: the trending groups Odysee's own home feed
/// sorts by, most relevant first.
const HOME_ORDER_BY: [&str; 2] = ["trending_group", "trending_mixed"];

/// One Odysee JSON-RPC POST (`call` in odysee.js): the public
/// proxy needs no account token.
fn rpc_request(method: &str, params: Value) -> ExternalRequest {
    ExternalRequest::Post(InnertubeRequest {
        url: format!("{}?m={method}", od::API_URL),
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body: serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }),
    })
}

/// The generic home page: trending playable streams, one
/// `claim_search` page. `continuation` is the page token
/// [`odysee_home_page`] answered with (`None` starts at page
/// 1); a token this module did not make plans nothing.
pub fn odysee_home_request(continuation: Option<&str>) -> Option<ExternalRequest> {
    let page = od::parse_continuation(continuation)?.max(1);
    Some(rpc_request(
        "claim_search",
        serde_json::json!({
            "claim_type": ["stream"],
            "stream_types": od::STREAM_TYPES,
            "has_source": true,
            "not_tags": od::HIDDEN_TAGS,
            "order_by": HOME_ORDER_BY,
            "page": page,
            "page_size": od::PAGE_SIZE,
        }),
    ))
}

/// The first search step (`search` in odysee.js): one
/// lighthouse GET for `videos` or `channels`. `None` for an
/// empty query, a bad continuation, or another search type,
/// where the JS answers an empty page without fetching.
pub fn odysee_search_request(
    query: &str,
    search_type: &str,
    continuation: Option<&str>,
) -> Option<ExternalRequest> {
    let params = od::search_params(query, search_type, continuation)?;
    // `URLSearchParams` encoding: percent-escaped, spaces `+`.
    let query_string = params
        .iter()
        .map(|(key, value)| {
            format!(
                "{key}={}",
                od::encode_uri_component(value).replace("%20", "+")
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    Some(ExternalRequest::Get(format!(
        "{}?{query_string}",
        od::SEARCH_URL
    )))
}

/// The claim IDs a lighthouse answer names, deduplicated in
/// hit order (`search` in odysee.js). A non-array answer is
/// the JS `Odysee returned no search results` error.
pub fn odysee_search_ids(hits: &Value) -> Result<Vec<String>, String> {
    let hits = hits
        .as_array()
        .ok_or_else(|| "Odysee returned no search results".to_owned())?;
    let mut ids: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for id in hits
        .iter()
        .filter_map(|hit| hit.get("claimId").and_then(Value::as_str))
        .filter(|id| od::is_claim_id(id))
    {
        // One lighthouse page names at most PAGE_SIZE hits; more
        // would only bloat the follow-up claim_search body.
        if ids.len() >= od::PAGE_SIZE as usize {
            break;
        }
        if seen.insert(id) {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

/// The second search step (`claimsById` in odysee.js): the
/// claims behind the hits, in one `claim_search`. `None` when
/// there is nothing to load, where the JS skips the call and
/// answers an empty page.
pub fn odysee_search_followup_request(
    ids: &[String],
    search_type: &str,
) -> Option<ExternalRequest> {
    if ids.is_empty() || !od::SEARCH_TYPES.contains(&search_type) {
        return None;
    }
    // The follow-up body carries the IDs: keep it to one valid,
    // deduplicated lighthouse page whoever handed them over.
    let mut seen = std::collections::HashSet::new();
    let ids: Vec<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|id| od::is_claim_id(id) && seen.insert(*id))
        .take(od::PAGE_SIZE as usize)
        .collect();
    if ids.is_empty() {
        return None;
    }
    Some(rpc_request(
        "claim_search",
        serde_json::json!({
            "claim_ids": ids,
            "claim_type": [if search_type == "videos" { "stream" } else { "channel" }],
            "page_size": ids.len(),
            "no_totals": true,
        }),
    ))
}

/// The `result` of an Odysee answer; an RPC error or a missing
/// result is an error, like `call` in odysee.js.
fn result(doc: &Value) -> Result<&Value, String> {
    if let Some(error) = doc.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .map(|message| platform_normalize::text(Some(message)))
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        return Err(format!("Odysee returned an error: {message}"));
    }
    doc.get("result")
        .filter(|result| result.is_object())
        .ok_or_else(|| "Odysee returned no result".to_owned())
}

fn claims(doc: &Value) -> Result<Vec<&Value>, String> {
    Ok(result(doc)?
        .get("items")
        .and_then(Value::as_array)
        .map(|items| items.iter().collect())
        .unwrap_or_default())
}

fn text(doc: &Value, key: &str) -> String {
    platform_normalize::text(doc.get(key).and_then(Value::as_str))
}

fn nested_https(claim: &Value, keys: &[&str]) -> String {
    let mut current = claim;
    for key in keys {
        match current.get(key) {
            Some(next) => current = next,
            None => return String::new(),
        }
    }
    platform_normalize::https_url(current.as_str())
}

fn tags(claim: &Value) -> Vec<&str> {
    // Borrowed, not cloned: a claim can carry a page-sized tag
    // list, and only membership is ever read.
    claim
        .get("value")
        .and_then(|value| value.get("tags"))
        .and_then(Value::as_array)
        .map(|tags| tags.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// The signing channel of a claim (`author` in odysee.js): an
/// unnamed channel when it has no valid claim ID.
fn author(claim: &Value) -> (String, String, String) {
    let Some(channel) = claim.get("signing_channel") else {
        return (String::new(), String::new(), String::new());
    };
    let channel_id = text(channel, "claim_id");
    if !od::is_claim_id(&channel_id) {
        return (String::new(), String::new(), String::new());
    }
    let title = channel
        .get("value")
        .map(|value| text(value, "title"))
        .unwrap_or_default();
    (
        od::author_name(&title, channel.get("name").and_then(Value::as_str)),
        channel_id,
        nested_https(channel, &["value", "thumbnail", "url"]),
    )
}

/// Release seconds from a claim field (`seconds` in odysee.js):
/// a digit string or a positive number.
fn seconds(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::String(text)) => od::seconds_from_string(text),
        Some(Value::Number(number)) => number.as_f64().and_then(od::seconds_from_number),
        _ => None,
    }
}

/// One playable claim as a card item (`parseItem` in
/// odysee.js): reposts resolve to the reposted claim, paid,
/// members-only, and hidden claims drop out, and a claim whose
/// page URL does not build drops out with them.
fn item(claim: &Value, now_ms: i64) -> Option<ExternalItem> {
    let content = if claim.get("value_type").and_then(Value::as_str) == Some("repost") {
        claim.get("reposted_claim")?
    } else {
        claim
    };
    let value = content.get("value")?;
    let tag_refs = tags(content);
    let released = seconds(value.get("release_time")).or_else(|| seconds(content.get("timestamp")));
    // `Number(value.fee?.amount) > 0`: a missing amount is NaN.
    let fee_amount = value
        .get("fee")
        .and_then(|fee| fee.get("amount"))
        .and_then(|amount| match amount {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        })
        .unwrap_or(f64::NAN);
    let upcoming = od::item_upcoming(
        od::ItemClaim {
            value_type: content.get("value_type").and_then(Value::as_str),
            claim_id: content.get("claim_id").and_then(Value::as_str),
            has_source: value.get("source").is_some_and(|source| !source.is_null()),
            stream_type: value.get("stream_type").and_then(Value::as_str),
            fee_amount,
            tags: &tag_refs,
            released_seconds: released,
        },
        now_ms as f64 / 1000.0,
    )?;
    let url = od::web_url(
        content.get("canonical_url").and_then(Value::as_str),
        content.get("name").and_then(Value::as_str),
        content.get("claim_id").and_then(Value::as_str),
    );
    if url.is_empty() {
        return None;
    }
    let (author, channel_id, author_avatar) = author(content);
    let duration = ["video", "audio"].iter().find_map(|kind| {
        value.get(kind).and_then(|media| {
            platform_normalize::count(media.get("duration").and_then(Value::as_f64))
        })
    });
    let title = text(value, "title");
    Some(ExternalItem {
        platform: od::PLATFORM.to_owned(),
        id: text(content, "claim_id"),
        url,
        title: if title.is_empty() {
            content
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        } else {
            title
        },
        author,
        channel_id,
        author_avatar,
        thumbnail: nested_https(content, &["value", "thumbnail", "url"]),
        published_ms: released.map(|seconds| (seconds * 1000.0) as i64),
        duration_seconds: duration,
        view_count: None,
        is_live: false,
        is_upcoming: upcoming,
        is_audio: value.get("stream_type").and_then(Value::as_str) == Some("audio"),
        is_new: false,
        category: String::new(),
        category_id: String::new(),
    })
}

/// One channel claim as a card channel (`parseChannel` in
/// odysee.js).
fn channel(claim: &Value) -> Option<ExternalChannel> {
    let name = claim.get("name").and_then(Value::as_str)?;
    if !od::is_channel_claim(
        claim.get("value_type").and_then(Value::as_str),
        claim.get("claim_id").and_then(Value::as_str),
        Some(name),
    ) {
        return None;
    }
    let url = od::web_url(
        claim.get("canonical_url").and_then(Value::as_str),
        Some(name),
        claim.get("claim_id").and_then(Value::as_str),
    );
    if url.is_empty() {
        return None;
    }
    let value = claim.get("value").cloned().unwrap_or(Value::Null);
    let title = text(&value, "title");
    Some(ExternalChannel {
        platform: od::PLATFORM.to_owned(),
        id: text(claim, "claim_id"),
        name: if title.is_empty() {
            name[1..].to_owned()
        } else {
            title
        },
        url,
        avatar: nested_https(claim, &["value", "thumbnail", "url"]),
        banner: nested_https(claim, &["value", "cover", "url"]),
        description: text(&value, "description"),
        follower_count: None,
    })
}

/// Results in claim order, repeats keeping the first (a
/// repost and its original can share a page).
fn page(results: Vec<ExternalResult>, continuation: Option<String>) -> ExternalPage {
    let mut kept: Vec<ExternalResult> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for result in results {
        if seen.insert(result.key()) {
            kept.push(result);
        }
    }
    ExternalPage {
        results: kept,
        continuation,
    }
}

/// A minted token the request planners would take back: the
/// core counters can run past the six digits
/// [`od::parse_continuation`] accepts, and such a token would
/// dead-end load-more instead of ending it.
fn usable_continuation(next: Option<String>) -> Option<String> {
    next.filter(|token| od::parse_continuation(Some(token)).is_some())
}

/// A home answer as a page of item cards. `continuation` is
/// the token the request was planned with, so the next token
/// counts from the page just loaded while `total_pages`
/// remain (`getChannelClaims` paging in odysee.js). A token
/// the planner would have rejected mints no next token,
/// rather than restarting at page 1.
pub fn odysee_home_page(
    doc: &Value,
    continuation: Option<&str>,
    now_ms: i64,
) -> Result<ExternalPage, String> {
    // `pageNumber < totalPages` in the JS, so a fractional
    // total still has its last partial page.
    let total_pages = result(doc)?
        .get("total_pages")
        .and_then(Value::as_f64)
        .and_then(|pages| platform_normalize::count(Some(pages)))
        .unwrap_or(0.0)
        .ceil() as u32;
    // One planned page asks for PAGE_SIZE claims; more in one
    // answer belong to the next page (see PeerTube's page).
    let results = claims(doc)?
        .into_iter()
        .take(od::PAGE_SIZE as usize)
        .filter_map(|claim| item(claim, now_ms))
        .map(ExternalResult::Item)
        .collect();
    let next = od::parse_continuation(continuation).and_then(|page_number| {
        usable_continuation(od::next_page_continuation(page_number.max(1), total_pages))
    });
    Ok(page(results, next))
}

/// A search answer as a page of cards: the follow-up claims
/// reordered to the hit order `ids` names (`claimsById` in
/// odysee.js, since `claim_search` does not keep it), parsed
/// as items for `videos` and channels for `channels`.
/// `hits_len` is how many hits the lighthouse step answered
/// with (before ID deduplication, as `hits.length` in the JS)
/// and `continuation` the token it was planned with; a full
/// hit page continues at the next offset. No IDs means the
/// follow-up was never planned, so no claims document is
/// required; an unknown search type is the JS empty page.
pub fn odysee_search_page(
    ids: &[String],
    claims_doc: &Value,
    search_type: &str,
    hits_len: usize,
    continuation: Option<&str>,
    now_ms: i64,
) -> Result<ExternalPage, String> {
    if !od::SEARCH_TYPES.contains(&search_type) {
        return Ok(page(Vec::new(), None));
    }
    let claims = if ids.is_empty() {
        Vec::new()
    } else {
        claims(claims_doc)?
    };
    // First claim of each ID wins, indexed once: finding each
    // ID by scanning the answer is quadratic in its size.
    let mut by_id: std::collections::HashMap<&str, &Value> = std::collections::HashMap::new();
    for claim in &claims {
        if let Some(id) = claim.get("claim_id").and_then(Value::as_str) {
            by_id.entry(id).or_insert(claim);
        }
    }
    let ordered = ids.iter().filter_map(|id| by_id.get(id.as_str()).copied());
    let results: Vec<ExternalResult> = if search_type == "channels" {
        ordered
            .filter_map(channel)
            .map(ExternalResult::Channel)
            .collect()
    } else {
        ordered
            .filter_map(|claim| item(claim, now_ms))
            .map(ExternalResult::Item)
            .collect()
    };
    // A token the planner would have rejected mints no next
    // token, rather than restarting at offset 0.
    let next = od::parse_continuation(continuation)
        .and_then(|from| usable_continuation(od::search_continuation(hits_len, from)));
    Ok(page(results, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ExternalCardKind;
    use serde_json::json;

    const NOW_MS: i64 = 1_700_000_000_000;
    const VIDEO_ID: &str = "0123456789abcdef0123456789abcdef01234567";
    const AUDIO_ID: &str = "1123456789abcdef0123456789abcdef01234567";
    const CHANNEL_ID: &str = "2123456789abcdef0123456789abcdef01234567";

    fn video_claim() -> Value {
        json!({
            "claim_id": VIDEO_ID,
            "name": "some-video",
            "canonical_url": "lbry://@Creator#ab12/some-video#cd34",
            "value_type": "stream",
            "timestamp": 1_699_000_000,
            "signing_channel": {
                "claim_id": CHANNEL_ID,
                "name": "@Creator",
                "value": {
                    "title": "Creator",
                    "thumbnail": { "url": "https://thumbnails.odysee.com/creator.jpg" }
                }
            },
            "value": {
                "title": "Some video",
                "stream_type": "video",
                "source": { "sd_hash": "abc" },
                "release_time": "1699000000",
                "thumbnail": { "url": "https://thumbnails.odysee.com/video.jpg" },
                "video": { "duration": 125 },
                "tags": ["music"]
            }
        })
    }

    fn claim_with(id: &str, patch: Value) -> Value {
        let mut claim = video_claim();
        claim["claim_id"] = json!(id);
        claim["canonical_url"] = json!(format!(
            "lbry://@Creator#ab12/video-{}#{}",
            &id[..4],
            &id[4..8]
        ));
        for (key, value) in patch.as_object().unwrap() {
            claim["value"][key] = value.clone();
        }
        claim
    }

    fn home_doc(items: Vec<Value>, total_pages: u32) -> Value {
        json!({ "result": { "items": items, "total_pages": total_pages } })
    }

    #[test]
    fn home_request_is_anonymous_trending_claim_search() {
        let ExternalRequest::Post(request) = odysee_home_request(None).unwrap() else {
            panic!("home plans a POST");
        };
        assert_eq!(
            request.url,
            "https://api.na-backend.odysee.com/api/v1/proxy?m=claim_search"
        );
        assert_eq!(request.body["method"], "claim_search");
        let params = &request.body["params"];
        assert_eq!(params["claim_type"], json!(["stream"]));
        assert_eq!(params["stream_types"], json!(["video", "audio"]));
        assert_eq!(params["has_source"], true);
        assert_eq!(
            params["not_tags"],
            json!(["c:unlisted", "c:private", "c:members-only"])
        );
        assert_eq!(
            params["order_by"],
            json!(["trending_group", "trending_mixed"])
        );
        assert_eq!(params["page"], 1);
        assert_eq!(params["page_size"], 20);
        // No account material in the plan.
        assert!(request
            .headers
            .iter()
            .all(|(name, _)| name.eq_ignore_ascii_case("content-type")));

        let ExternalRequest::Post(next) = odysee_home_request(Some("3")).unwrap() else {
            panic!("home plans a POST");
        };
        assert_eq!(next.body["params"]["page"], 3);
        assert_eq!(odysee_home_request(Some("x")), None);
        assert_eq!(odysee_home_request(Some("1234567")), None);
    }

    #[test]
    fn home_page_parses_cards_and_drops_unplayable_claims() {
        let audio = claim_with(
            AUDIO_ID,
            json!({ "stream_type": "audio", "video": null, "audio": { "duration": 60 } }),
        );
        let paid = claim_with(
            "3123456789abcdef0123456789abcdef01234567",
            json!({ "fee": { "amount": "1.5" } }),
        );
        let hidden = claim_with(
            "4123456789abcdef0123456789abcdef01234567",
            json!({ "tags": ["c:members-only"] }),
        );
        let document = claim_with(
            "5123456789abcdef0123456789abcdef01234567",
            json!({ "stream_type": "document" }),
        );
        let scheduled = claim_with(
            "6123456789abcdef0123456789abcdef01234567",
            json!({ "release_time": "1700003600", "tags": ["c:scheduled:hide"] }),
        );
        let repost = json!({
            "claim_id": "7123456789abcdef0123456789abcdef01234567",
            "name": "repost",
            "value_type": "repost",
            "reposted_claim": video_claim()
        });
        let doc = home_doc(
            vec![
                video_claim(),
                audio,
                paid,
                hidden,
                document,
                scheduled,
                repost,
            ],
            4,
        );
        let page = odysee_home_page(&doc, None, NOW_MS).unwrap();
        // Video, audio; paid/hidden/document/scheduled drop, the
        // repost repeats the video and dedupes away.
        assert_eq!(page.results.len(), 2);
        assert_eq!(page.continuation.as_deref(), Some("2"));

        let cards = page.cards();
        assert_eq!(cards[0].kind, ExternalCardKind::Item);
        assert_eq!(cards[0].platform, "odysee");
        assert_eq!(cards[0].id, VIDEO_ID);
        assert_eq!(cards[0].title, "Some video");
        assert_eq!(cards[0].channel_name, "Creator");
        assert_eq!(cards[0].channel_id, CHANNEL_ID);
        assert_eq!(cards[0].duration_seconds, Some(125));
        assert_eq!(
            cards[0].url,
            "https://odysee.com/@Creator:ab12/some-video:cd34"
        );
        assert!(cards[0].href.starts_with("#/external-media?url="));
        assert_eq!(cards[1].id, AUDIO_ID);
        assert_eq!(cards[1].duration_seconds, Some(60));

        let last = odysee_home_page(&home_doc(vec![], 4), Some("4"), NOW_MS).unwrap();
        assert!(last.results.is_empty());
        assert_eq!(last.continuation, None);
    }

    #[test]
    fn home_page_surfaces_rpc_errors() {
        let doc = json!({ "error": { "message": "bad params" } });
        assert_eq!(
            odysee_home_page(&doc, None, NOW_MS),
            Err("Odysee returned an error: bad params".to_owned())
        );
        assert_eq!(
            odysee_home_page(&json!({}), None, NOW_MS),
            Err("Odysee returned no result".to_owned())
        );
    }

    #[test]
    fn search_request_matches_lighthouse_params() {
        let ExternalRequest::Get(url) =
            odysee_search_request("lofi beats", "videos", None).unwrap()
        else {
            panic!("search plans a GET");
        };
        assert_eq!(
            url,
            "https://lighthouse.odysee.tv/search?s=lofi+beats&size=20&from=0\
             &claimType=file&nsfw=false&free_only=true&mediaType=video%2Caudio"
        );
        let ExternalRequest::Get(url) =
            odysee_search_request("creator", "channels", Some("20")).unwrap()
        else {
            panic!("search plans a GET");
        };
        assert_eq!(
            url,
            "https://lighthouse.odysee.tv/search?s=creator&size=20&from=20\
             &claimType=channel&nsfw=false"
        );
        assert_eq!(odysee_search_request("  ", "videos", None), None);
        assert_eq!(odysee_search_request("cats", "playlists", None), None);
        assert_eq!(odysee_search_request("cats", "videos", Some("x")), None);
    }

    #[test]
    fn search_ids_dedupe_and_filter() {
        let hits = json!([
            { "claimId": VIDEO_ID },
            { "claimId": "not-a-claim" },
            { "claimId": VIDEO_ID },
            { "claimId": AUDIO_ID },
            { "name": "no id" }
        ]);
        assert_eq!(
            odysee_search_ids(&hits).unwrap(),
            vec![VIDEO_ID.to_owned(), AUDIO_ID.to_owned()]
        );
        assert_eq!(
            odysee_search_ids(&json!({ "hits": [] })),
            Err("Odysee returned no search results".to_owned())
        );
        // More hits than one lighthouse page cap at PAGE_SIZE.
        let many: Vec<Value> = (0..30)
            .map(|n| json!({ "claimId": format!("{n:040x}") }))
            .collect();
        assert_eq!(odysee_search_ids(&Value::Array(many)).unwrap().len(), 20);
    }

    #[test]
    fn search_followup_and_page_keep_hit_order() {
        let ids = vec![AUDIO_ID.to_owned(), VIDEO_ID.to_owned()];
        let ExternalRequest::Post(request) =
            odysee_search_followup_request(&ids, "videos").unwrap()
        else {
            panic!("follow-up plans a POST");
        };
        assert_eq!(request.body["params"]["claim_ids"], json!(ids));
        assert_eq!(request.body["params"]["claim_type"], json!(["stream"]));
        assert_eq!(request.body["params"]["page_size"], 2);
        assert_eq!(request.body["params"]["no_totals"], true);
        assert_eq!(odysee_search_followup_request(&[], "videos"), None);
        // Invalid and repeated IDs never reach the follow-up body.
        let messy = vec![
            "not-a-claim".to_owned(),
            VIDEO_ID.to_owned(),
            VIDEO_ID.to_owned(),
        ];
        let ExternalRequest::Post(request) =
            odysee_search_followup_request(&messy, "videos").unwrap()
        else {
            panic!("follow-up plans a POST");
        };
        assert_eq!(request.body["params"]["claim_ids"], json!([VIDEO_ID]));
        assert_eq!(
            odysee_search_followup_request(&["not-a-claim".to_owned()], "videos"),
            None
        );
        assert_eq!(odysee_search_followup_request(&ids, "playlists"), None);

        // claim_search answers out of hit order; the page does not.
        let audio = claim_with(AUDIO_ID, json!({ "stream_type": "audio" }));
        let doc = home_doc(vec![video_claim(), audio], 0);
        let page = odysee_search_page(&ids, &doc, "videos", 20, None, NOW_MS).unwrap();
        let cards = page.cards();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].id, AUDIO_ID);
        assert_eq!(cards[1].id, VIDEO_ID);
        assert_eq!(page.continuation.as_deref(), Some("20"));

        let short = odysee_search_page(&ids, &doc, "videos", 2, Some("20"), NOW_MS).unwrap();
        assert_eq!(short.continuation, None);
    }

    #[test]
    fn channel_search_parses_channel_cards() {
        let claim = json!({
            "claim_id": CHANNEL_ID,
            "name": "@Creator",
            "canonical_url": "lbry://@Creator#ab12",
            "value_type": "channel",
            "value": {
                "title": "Creator",
                "description": "Videos",
                "thumbnail": { "url": "https://thumbnails.odysee.com/creator.jpg" },
                "cover": { "url": "https://thumbnails.odysee.com/cover.jpg" }
            }
        });
        let ids = vec![CHANNEL_ID.to_owned()];
        let ExternalRequest::Post(request) =
            odysee_search_followup_request(&ids, "channels").unwrap()
        else {
            panic!("follow-up plans a POST");
        };
        assert_eq!(request.body["params"]["claim_type"], json!(["channel"]));

        let page = odysee_search_page(&ids, &home_doc(vec![claim], 0), "channels", 1, None, NOW_MS)
            .unwrap();
        let cards = page.cards();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].kind, ExternalCardKind::Channel);
        assert_eq!(cards[0].title, "Creator");
        assert_eq!(cards[0].url, "https://odysee.com/@Creator:ab12");
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn continuation_edges_mint_no_unusable_token() {
        // Past the last page, and an empty page that still has
        // pages behind it (load-more advances, never sticks).
        let past = odysee_home_page(&home_doc(vec![video_claim()], 4), Some("5"), NOW_MS).unwrap();
        assert_eq!(past.continuation, None);
        let empty = odysee_home_page(&home_doc(vec![], 4), None, NOW_MS).unwrap();
        assert!(empty.results.is_empty());
        assert_eq!(empty.continuation.as_deref(), Some("2"));
        // A fractional total keeps its last partial page.
        let partial = json!({ "result": { "items": [], "total_pages": 1.9 } });
        assert_eq!(
            odysee_home_page(&partial, None, NOW_MS)
                .unwrap()
                .continuation
                .as_deref(),
            Some("2")
        );
        // A broken token mints nothing instead of restarting,
        // and the largest usable page mints no seven-digit token
        // the planner would reject.
        for broken in ["", "x", "1234567", "-1"] {
            let page =
                odysee_home_page(&home_doc(vec![video_claim()], 4), Some(broken), NOW_MS).unwrap();
            assert_eq!(page.results.len(), 1);
            assert_eq!(page.continuation, None, "home token {broken:?}");
        }
        let ceiling =
            odysee_home_page(&home_doc(vec![], 1_000_000), Some("999999"), NOW_MS).unwrap();
        assert_eq!(ceiling.continuation, None);

        // Search: a short hit page ends, a full one advances by
        // the raw hit count even when every hit was unusable.
        let ids = vec![VIDEO_ID.to_owned()];
        let doc = home_doc(vec![video_claim()], 0);
        let short = odysee_search_page(&ids, &doc, "videos", 19, Some("40"), NOW_MS).unwrap();
        assert_eq!(short.continuation, None);
        let junk = odysee_search_page(&[], &Value::Null, "videos", 20, None, NOW_MS).unwrap();
        assert!(junk.results.is_empty());
        assert_eq!(junk.continuation.as_deref(), Some("20"));
        for broken in ["", "x", "1234567"] {
            let page = odysee_search_page(&ids, &doc, "videos", 20, Some(broken), NOW_MS).unwrap();
            assert_eq!(page.continuation, None, "search token {broken:?}");
        }
        let ceiling = odysee_search_page(&ids, &doc, "videos", 20, Some("999999"), NOW_MS).unwrap();
        assert_eq!(ceiling.continuation, None);
    }

    #[test]
    fn empty_search_needs_no_claims_document() {
        // No hits: the follow-up is never planned, so the page
        // is empty rather than a missing-result error.
        let page = odysee_search_page(&[], &Value::Null, "videos", 0, None, NOW_MS).unwrap();
        assert!(page.results.is_empty());
        assert_eq!(page.continuation, None);
        assert_eq!(odysee_search_ids(&json!([])).unwrap(), Vec::<String>::new());
        // An unknown type is an empty page, not a video page.
        let ids = vec![VIDEO_ID.to_owned()];
        let page = odysee_search_page(
            &ids,
            &home_doc(vec![video_claim()], 0),
            "playlists",
            20,
            None,
            NOW_MS,
        )
        .unwrap();
        assert!(page.results.is_empty());
        assert_eq!(page.continuation, None);
    }
}
