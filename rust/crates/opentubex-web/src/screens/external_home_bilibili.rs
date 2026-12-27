//! Bilibili home and search, without an account, for the
//! "Platform lain" menu (YouTube stays in front; every other
//! platform sits behind that one menu, and watching needs no
//! sign-in).
//!
//! This file only plans requests and parses answers; it never
//! fetches. The caller sends each planned URL through the shell
//! path that already exists, `fetch_external_shell_get` in
//! [`super::external`], which routes the three Bilibili API hosts
//! to the shell's `bilibili_fetch` command in the Tauri shell and
//! to the nazuaf.com hosting proxy on the plain web (Bilibili
//! bans Cloudflare Worker egress, so the same-origin relay
//! cannot carry it; no cookies, no origin, no account token either
//! way; a browser fetch straight to Bilibili is rejected, as a
//! foreign `Origin` answers 403 without CORS headers). Home is
//! the public web API's popular list
//! or all-site ranking; search is the app API search
//! `searchPage` in `src/platforms/bilibili.js` already uses,
//! signed with the Android app's public key and secret, so no
//! account is involved either way.
//!
//! Risk control defines a retry budget here: an HTTP 412 answer,
//! or a body code of -352/-412, may be repeated up to
//! `RISK_CONTROL_ATTEMPTS` (three) attempts total, exactly as
//! `request` in bilibili.js and
//! `opentubex_core::bilibili::request_outcome` define it, and
//! [`BilibiliRequestPlan::should_retry`] is that decision. No
//! caller runs the retry yet (verified 27 Dec 2026: the fetch
//! dispatch sends each planned URL once), so a risk-control
//! answer reaches a parser here and is its error, never an
//! empty page. That matters on the plain web: the deployed
//! relay's egress was answered 412 `request was banned` on
//! every Bilibili host that day while the same GETs without an
//! origin answered code 0 elsewhere, so until the relay's
//! egress passes risk control, plain-web Bilibili fails with
//! that error instead of loading.
//!
//! Parsed pages are [`ExternalPage`]s of the card types
//! `crate::data` already defines, so a screen renders
//! `page.cards()` like every other external list. Wiring
//! (module registration, menu entry, fetch loop, loading state)
//! is the coordinator's, not this file's.

use serde_json::Value;

use crate::data::{ExternalChannel, ExternalItem, ExternalPage, ExternalResult};
use opentubex_core::bilibili as bili;

/// Which anonymous home list to load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BilibiliHomeFeed {
    /// `GET /x/web-interface/popular`, paged by `pn`/`ps`.
    Popular,
    /// `GET /x/web-interface/ranking/v2`, the all-site ranking
    /// (`rid=0`, `type=all`); one list, no next page.
    Ranking,
}

/// Which search `searchPage` in bilibili.js runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BilibiliSearchKind {
    Videos,
    Channels,
}

/// One planned GET for the shell's `bilibili_fetch` path, plus
/// the page it loads and the risk-control attempt budget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BilibiliRequestPlan {
    pub url: String,
    pub page: u32,
    /// Total attempts allowed, first try included
    /// (`RISK_CONTROL_ATTEMPTS` in bilibili.js).
    pub max_attempts: u32,
}

impl BilibiliRequestPlan {
    /// Whether this attempt's answer is a risk-control rejection
    /// that may be repeated: HTTP 412, or body code -352/-412,
    /// while attempts remain. `attempt` counts from 1. `doc` is
    /// the parsed body when there is one; a 412 HTML page has
    /// none, so pass `Value::Null` there.
    pub fn should_retry(&self, status: u16, doc: &Value, attempt: u32) -> bool {
        let code = doc.get("code").and_then(Value::as_i64);
        bili::request_outcome(status, code, attempt) == bili::RequestOutcome::Retry
    }
}

fn plan(url: String, page: u32) -> BilibiliRequestPlan {
    BilibiliRequestPlan {
        url,
        page,
        max_attempts: bili::RISK_CONTROL_ATTEMPTS,
    }
}

/// The page a continuation names, as `searchPage` reads it:
/// `None` is page 1, a page-shaped token is that page, and
/// anything else plans no request at all (the JS answers an
/// empty page without fetching).
fn continuation_page(continuation: Option<&str>) -> Option<u32> {
    match continuation {
        None => Some(1),
        Some(token) if bili::is_page(token) => token.parse().ok(),
        Some(_) => None,
    }
}

/// Whether a page may mint the next page's continuation: both
/// pages must be ones the planners above accept, so a minted
/// token always plans a request. The last accepted page mints
/// none (its successor's token would be rejected), and a page
/// no planner could have requested (0, past the last) mints
/// none either instead of looping back or overflowing.
fn can_continue(page_number: u32) -> bool {
    bili::is_page(&page_number.to_string())
        && page_number
            .checked_add(1)
            .is_some_and(|next| bili::is_page(&next.to_string()))
}

/// Plans one home page. Popular pages by continuation; the
/// ranking is a single list, so a continuation plans nothing.
pub fn bilibili_home_request(
    feed: BilibiliHomeFeed,
    continuation: Option<&str>,
) -> Option<BilibiliRequestPlan> {
    match feed {
        BilibiliHomeFeed::Popular => {
            let page = continuation_page(continuation)?;
            let page_text = page.to_string();
            let size_text = bili::PAGE_SIZE.to_string();
            Some(plan(
                bili::api_url(
                    bili::WEB_API_URL,
                    "/x/web-interface/popular",
                    &[("pn", &page_text), ("ps", &size_text)],
                ),
                page,
            ))
        }
        BilibiliHomeFeed::Ranking => continuation.is_none().then(|| {
            plan(
                bili::api_url(
                    bili::WEB_API_URL,
                    "/x/web-interface/ranking/v2",
                    &[("rid", "0"), ("type", "all")],
                ),
                1,
            )
        }),
    }
}

/// Plans one search page, mirroring `search`/`searchPage` in
/// bilibili.js: a blank query plans nothing, videos come from
/// `/x/v2/search`, channels from `/x/v2/search/type` with
/// `type=2`, both on the signed app API.
pub fn bilibili_search_request(
    query: &str,
    kind: BilibiliSearchKind,
    continuation: Option<&str>,
) -> Option<BilibiliRequestPlan> {
    let query = query.trim();
    // The search box caps at 200 characters; a longer query only
    // bloats the signed URL, so it plans nothing here too.
    if query.is_empty() || query.chars().count() > 200 {
        return None;
    }
    let page = continuation_page(continuation)?;
    let page_text = page.to_string();
    let size_text = bili::PAGE_SIZE.to_string();
    let mut params: Vec<(&str, &str)> = vec![
        ("build", "7000000"),
        ("keyword", query),
        ("mobi_app", "android"),
        ("platform", "android"),
        ("pn", &page_text),
        ("ps", &size_text),
    ];
    let path = match kind {
        BilibiliSearchKind::Videos => "/x/v2/search",
        BilibiliSearchKind::Channels => {
            params.push(("type", "2"));
            "/x/v2/search/type"
        }
    };
    Some(plan(app_url(path, &params), page))
}

/// `appUrl` in bilibili.js: parameters sorted by name, the app
/// key and a timestamp added, the whole query signed with the
/// app's public secret. The plan has no clock, so `ts` is fixed
/// the way `bilibili_space_url` in `crate::data` already fixes
/// it; the app API accepts old timestamps, and a rejection would
/// surface as its error code instead of an empty page.
fn app_url(path: &str, params: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(&str, &str)> = params.to_vec();
    pairs.push(("appkey", "1d8b6e7d45233436"));
    pairs.push(("ts", "1700000000"));
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    let query = pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode_component(key), encode_component(value)))
        .collect::<Vec<_>>()
        .join("&");
    let sign = md5_hex(format!("{query}560c52ccd288fed045859ed18bffd973").as_bytes());
    format!("{}{path}?{query}&sign={sign}", bili::APP_API_URL)
}

/// `encodeURIComponent`, the encoding `appUrl` signs over.
fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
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
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// MD5 hex digest for the app-API signing above. This is the
/// same small implementation `crate::data` keeps private for
/// its space request; it is copied here because that one is not
/// reachable, and the coordinator can fold both into one when
/// wiring this module in.
fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut message = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in message.chunks_exact(64) {
        let word = |index: usize| {
            u32::from_le_bytes([
                chunk[index * 4],
                chunk[index * 4 + 1],
                chunk[index * 4 + 2],
                chunk[index * 4 + 3],
            ])
        };
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(word(g));
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(sum.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .fold(String::new(), |mut hex, byte| {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The `data` of one answer, as `request` in bilibili.js leaves
/// it after its retries: not-found codes are `None`, risk
/// control and other codes are errors, and a body without an
/// integer `code` is no data at all, never a not-found.
fn answer_data(doc: &Value) -> Result<Option<&Value>, String> {
    let code = doc
        .get("code")
        .and_then(Value::as_i64)
        .ok_or_else(|| "Bilibili returned no data".to_owned())?;
    match code {
        0 => Ok(doc.get("data").filter(|data| !data.is_null())),
        -404 | 147002 => Ok(None),
        -352 | -412 => Err("Bilibili's risk control rejected the request".to_owned()),
        other => Err(format!("Bilibili returned code {other}")),
    }
}

fn text<'a>(doc: &'a Value, key: &str) -> &'a str {
    bili::text(doc.get(key).and_then(Value::as_str))
}

/// A mid from a number or string field (`mid` in bilibili.js).
fn mid(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number(number)) => bili::mid_from_number(number.as_f64()),
        Some(Value::String(id)) => bili::mid_from_str(Some(id)).to_owned(),
        _ => String::new(),
    }
}

/// One core video item as the card type `crate::data` renders.
fn external_item(item: bili::VideoItem, category: &str, category_id: &str) -> ExternalItem {
    ExternalItem {
        platform: bili::PLATFORM.to_owned(),
        id: item.id,
        url: item.url,
        title: item.title,
        author: item.author,
        channel_id: item.channel_id,
        author_avatar: item.author_avatar.unwrap_or_default(),
        thumbnail: item.thumbnail,
        published_ms: item.published_ms.map(|ms| ms as i64),
        duration_seconds: item.duration_seconds,
        view_count: item.view_count,
        is_live: false,
        is_upcoming: false,
        is_audio: false,
        is_new: false,
        category: category.to_owned(),
        category_id: category_id.to_owned(),
    }
}

/// A page of results with repeats dropped, first kept, the way
/// `ExternalPage::from_value` folds a fetched page.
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

/// One entry of a popular/ranking `data.list`: `bvid`, `title`,
/// `pic`, `pubdate`, `duration` in seconds, `owner` (`mid`,
/// `name`, `face`), `stat.view`, and the partition `tname`/`tid`
/// as the card's category. Entries without a valid BV ID drop
/// out, as `videoItem` in bilibili.js drops them.
fn home_item(entry: &Value) -> Option<ExternalResult> {
    let owner = entry.get("owner").cloned().unwrap_or(Value::Null);
    let author = text(&owner, "name").to_owned();
    let avatar = bili::image_url(owner.get("face").and_then(Value::as_str), bili::AVATAR_SIZE);
    let item = bili::video_item(&bili::VideoFields {
        bvid: entry.get("bvid").and_then(Value::as_str),
        title: entry.get("title").and_then(Value::as_str),
        cover: entry.get("pic").and_then(Value::as_str),
        published: entry.get("pubdate").and_then(Value::as_f64),
        duration_text: entry.get("duration").and_then(Value::as_str),
        duration_number: entry.get("duration").and_then(Value::as_f64),
        views: entry
            .get("stat")
            .and_then(|stat| stat.get("view"))
            .and_then(Value::as_f64),
        author: &author,
        channel_id: &mid(owner.get("mid")),
        author_avatar: Some(&avatar),
    })?;
    let category_id = entry
        .get("tid")
        .and_then(Value::as_f64)
        .filter(|tid| tid.is_finite() && *tid > 0.0 && tid.fract() == 0.0 && *tid <= 1e9)
        .map(|tid| (tid as i64).to_string())
        .unwrap_or_default();
    Some(ExternalResult::Item(external_item(
        item,
        text(entry, "tname"),
        &category_id,
    )))
}

/// Parses one home answer for the page the plan loaded.
/// Popular continues while entries came back and the answer
/// does not say `no_more`; the ranking ends with its one list.
/// A not-found answer is an empty page, like a null `request`
/// result in bilibili.js.
pub fn parse_bilibili_home(
    doc: &Value,
    feed: BilibiliHomeFeed,
    page_number: u32,
) -> Result<ExternalPage, String> {
    let Some(data) = answer_data(doc)? else {
        return Ok(ExternalPage::default());
    };
    let entries = data
        .get("list")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    // Popular asks for PAGE_SIZE entries and pages past them;
    // the ranking is one list, capped like Rumble's cards.
    let limit = match feed {
        BilibiliHomeFeed::Popular => bili::PAGE_SIZE as usize,
        BilibiliHomeFeed::Ranking => 500,
    };
    let results = entries.iter().take(limit).filter_map(home_item).collect();
    let continuation = match feed {
        BilibiliHomeFeed::Popular
            if !entries.is_empty()
                && can_continue(page_number)
                && data.get("no_more").and_then(Value::as_bool) != Some(true) =>
        {
            Some((page_number + 1).to_string())
        }
        _ => None,
    };
    Ok(page(results, continuation))
}

/// One video entry of the app search (`searchPage` videos):
/// only `goto == "av"` entries, the BV ID under `share.video`,
/// the title with its search markup, a `1:02:03` duration.
fn search_video(entry: &Value) -> Option<ExternalResult> {
    if entry.get("goto").and_then(Value::as_str) != Some("av") {
        return None;
    }
    let author = text(entry, "author").to_owned();
    let avatar = bili::image_url(entry.get("face").and_then(Value::as_str), bili::AVATAR_SIZE);
    let item = bili::video_item(&bili::VideoFields {
        bvid: entry
            .get("share")
            .and_then(|share| share.get("video"))
            .and_then(|video| video.get("bvid"))
            .and_then(Value::as_str),
        title: entry.get("title").and_then(Value::as_str),
        cover: entry.get("cover").and_then(Value::as_str),
        published: entry.get("ptime").and_then(Value::as_f64),
        duration_text: entry.get("duration").and_then(Value::as_str),
        duration_number: entry.get("duration").and_then(Value::as_f64),
        views: entry.get("play").and_then(Value::as_f64),
        author: &author,
        channel_id: &mid(entry.get("mid")),
        author_avatar: Some(&avatar),
    })?;
    Some(ExternalResult::Item(external_item(item, "", "")))
}

/// One channel entry of the app search (`searchPage` channels):
/// only `goto == "author"` entries with a valid mid in `param`.
fn search_channel(entry: &Value) -> Option<ExternalResult> {
    let id = mid(entry.get("param"));
    if entry.get("goto").and_then(Value::as_str) != Some("author") || id.is_empty() {
        return None;
    }
    let name = bili::plain_text(entry.get("title").and_then(Value::as_str));
    Some(ExternalResult::Channel(ExternalChannel {
        platform: bili::PLATFORM.to_owned(),
        url: bili::channel_url(&id),
        name: if name.is_empty() { id.clone() } else { name },
        id,
        avatar: bili::image_url(
            entry.get("cover").and_then(Value::as_str),
            bili::AVATAR_SIZE,
        ),
        banner: String::new(),
        description: text(entry, "sign").to_owned(),
        follower_count: bili::count(entry.get("fans").and_then(Value::as_f64)),
    }))
}

/// Parses one search answer for the page the plan loaded, with
/// `searchPage`'s continuations: video pages always offer the
/// next page while entries came back, channel pages while the
/// page is before the answer's page count. A not-found answer
/// is an empty page.
pub fn parse_bilibili_search(
    doc: &Value,
    kind: BilibiliSearchKind,
    page_number: u32,
) -> Result<ExternalPage, String> {
    let Some(data) = answer_data(doc)? else {
        return Ok(ExternalPage::default());
    };
    match kind {
        BilibiliSearchKind::Videos => {
            let entries = data
                .get("item")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let results = entries
                .iter()
                .take(bili::PAGE_SIZE as usize)
                .filter_map(search_video)
                .collect();
            Ok(page(
                results,
                can_continue(page_number)
                    .then(|| bili::video_search_continuation(entries.len(), page_number))
                    .flatten(),
            ))
        }
        BilibiliSearchKind::Channels => {
            let entries = data
                .get("items")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let results = entries
                .iter()
                .take(bili::PAGE_SIZE as usize)
                .filter_map(search_channel)
                .collect();
            Ok(page(
                results,
                can_continue(page_number)
                    .then(|| {
                        bili::channel_search_continuation(
                            entries.len(),
                            page_number,
                            data.get("pages").and_then(Value::as_f64),
                        )
                    })
                    .flatten(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ExternalCardKind;
    use crate::screens::external::{shell_fetch_platform, ShellFetchPlatform};
    use serde_json::json;

    #[test]
    fn home_plans_route_through_bilibili_fetch() {
        let popular = bilibili_home_request(BilibiliHomeFeed::Popular, None).unwrap();
        assert_eq!(
            popular.url,
            "https://api.bilibili.com/x/web-interface/popular?pn=1&ps=20"
        );
        assert_eq!(popular.page, 1);
        assert_eq!(popular.max_attempts, 3);
        assert_eq!(
            shell_fetch_platform(&popular.url),
            Some(ShellFetchPlatform::Bilibili)
        );

        let next = bilibili_home_request(BilibiliHomeFeed::Popular, Some("2")).unwrap();
        assert!(next.url.contains("pn=2"));
        assert_eq!(next.page, 2);
        // A continuation of the wrong shape plans no request.
        assert_eq!(
            bilibili_home_request(BilibiliHomeFeed::Popular, Some("0")),
            None
        );
        assert_eq!(
            bilibili_home_request(BilibiliHomeFeed::Popular, Some("x")),
            None
        );

        let ranking = bilibili_home_request(BilibiliHomeFeed::Ranking, None).unwrap();
        assert_eq!(
            ranking.url,
            "https://api.bilibili.com/x/web-interface/ranking/v2?rid=0&type=all"
        );
        assert_eq!(
            shell_fetch_platform(&ranking.url),
            Some(ShellFetchPlatform::Bilibili)
        );
        // The ranking is one list; there is no second page.
        assert_eq!(
            bilibili_home_request(BilibiliHomeFeed::Ranking, Some("2")),
            None
        );
    }

    #[test]
    fn search_plans_are_signed_and_account_free() {
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");

        let videos = bilibili_search_request("a b&c", BilibiliSearchKind::Videos, None).unwrap();
        assert!(videos
            .url
            .starts_with("https://app.bilibili.com/x/v2/search?"));
        assert!(videos.url.contains("keyword=a%20b%26c"));
        assert!(videos.url.contains("pn=1"));
        assert!(videos.url.contains("&sign="));
        assert_eq!(
            shell_fetch_platform(&videos.url),
            Some(ShellFetchPlatform::Bilibili)
        );

        let channels =
            bilibili_search_request("test", BilibiliSearchKind::Channels, Some("3")).unwrap();
        assert!(channels
            .url
            .starts_with("https://app.bilibili.com/x/v2/search/type?"));
        assert!(channels.url.contains("type=2"));
        assert!(channels.url.contains("pn=3"));
        assert_eq!(channels.page, 3);

        // Blank queries and bad continuations plan nothing,
        // like `search` answering an empty page unfetched.
        assert_eq!(
            bilibili_search_request("  ", BilibiliSearchKind::Videos, None),
            None
        );
        assert_eq!(
            bilibili_search_request("test", BilibiliSearchKind::Videos, Some("01")),
            None
        );
    }

    #[test]
    fn risk_control_retry_budget() {
        let plan = bilibili_home_request(BilibiliHomeFeed::Popular, None).unwrap();
        // HTTP 412 with an HTML body, and the risk codes in a
        // JSON body, repeat while attempts remain.
        assert!(plan.should_retry(412, &Value::Null, 1));
        assert!(plan.should_retry(412, &Value::Null, 2));
        assert!(!plan.should_retry(412, &Value::Null, 3));
        assert!(plan.should_retry(200, &json!({ "code": -352 }), 1));
        assert!(plan.should_retry(200, &json!({ "code": -412 }), 2));
        assert!(!plan.should_retry(200, &json!({ "code": -412 }), 3));
        // Success, not-found, and other codes never repeat.
        assert!(!plan.should_retry(200, &json!({ "code": 0 }), 1));
        assert!(!plan.should_retry(200, &json!({ "code": -404 }), 1));
        assert!(!plan.should_retry(200, &json!({ "code": -101 }), 1));
    }

    fn home_fixture() -> Value {
        json!({
            "code": 0,
            "data": {
                "no_more": false,
                "list": [
                    {
                        "bvid": "BV1xx411c7mD",
                        "title": "First &amp; foremost",
                        "pic": "http://i0.hdslb.com/bfs/archive/x.jpg",
                        "pubdate": 1_700_000_000,
                        "duration": 90,
                        "tid": 17,
                        "tname": "Games",
                        "owner": { "mid": 42, "name": "Ann", "face": "//i0.hdslb.com/bfs/face/f.jpg" },
                        "stat": { "view": 1234 }
                    },
                    {
                        // A repeat of the first entry drops out.
                        "bvid": "BV1xx411c7mD",
                        "title": "First again",
                        "pic": "",
                        "owner": { "mid": 42, "name": "Ann" }
                    },
                    {
                        // No valid BV ID: not a playable card.
                        "bvid": "nope",
                        "title": "Broken",
                        "owner": { "mid": 7, "name": "Bob" }
                    }
                ]
            }
        })
    }

    #[test]
    fn popular_fixture_parses_to_cards() {
        let page = parse_bilibili_home(&home_fixture(), BilibiliHomeFeed::Popular, 1).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let cards = page.cards();
        assert_eq!(cards.len(), 1);
        let card = &cards[0];
        assert_eq!(card.kind, ExternalCardKind::Item);
        assert_eq!(card.platform, "bilibili");
        assert_eq!(card.id, "BV1xx411c7mD");
        assert_eq!(card.title, "First & foremost");
        assert_eq!(
            card.thumbnail,
            "https://i0.hdslb.com/bfs/archive/x.jpg@480w_270h_1c.webp"
        );
        assert_eq!(card.duration_seconds, Some(90));
        assert_eq!(card.channel_name, "Ann");
        assert_eq!(card.channel_id, "42");
        assert_eq!(
            card.channel_href.as_deref(),
            Some("#/external-channel?platform=bilibili&id=42")
        );
        assert_eq!(card.category, "Games");
        // A fractional tid names no category, and an over-long
        // query plans no signed request.
        let mut fractional = home_fixture();
        fractional["data"]["list"][0]["tid"] = json!(17.5);
        let cards = parse_bilibili_home(&fractional, BilibiliHomeFeed::Popular, 1)
            .unwrap()
            .cards();
        assert_eq!(cards[0].category_href, None);
        assert_eq!(
            bilibili_search_request(&"x".repeat(201), BilibiliSearchKind::Videos, None),
            None
        );
        assert_eq!(card.view_count, Some(1234));
        assert_eq!(card.url, "https://www.bilibili.com/video/BV1xx411c7mD");
        assert!(card.href.starts_with("#/external-media?url="));

        // `no_more` ends the popular list.
        let mut last = home_fixture();
        last["data"]["no_more"] = json!(true);
        let page = parse_bilibili_home(&last, BilibiliHomeFeed::Popular, 4).unwrap();
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn ranking_fixture_has_no_continuation() {
        let page = parse_bilibili_home(&home_fixture(), BilibiliHomeFeed::Ranking, 1).unwrap();
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn search_videos_fixture_matches_search_page() {
        let doc = json!({
            "code": 0,
            "data": {
                "item": [
                    {
                        "goto": "av",
                        "share": { "video": { "bvid": "BV1xx411c7mD" } },
                        "title": "a <em class=\"keyword\">test</em> video",
                        "cover": "//i0.hdslb.com/bfs/archive/x.jpg",
                        "ptime": 1_700_000_000,
                        "duration": "1:30",
                        "play": 55,
                        "author": "Ann",
                        "mid": 42,
                        "face": "//i0.hdslb.com/bfs/face/f.jpg"
                    },
                    {
                        // Live rooms and other results are not videos.
                        "goto": "live",
                        "title": "Streaming now",
                        "author": "Ann",
                        "mid": 42
                    }
                ]
            }
        });
        let page = parse_bilibili_search(&doc, BilibiliSearchKind::Videos, 1).unwrap();
        // Entries came back, so the next page is always offered.
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let cards = page.cards();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].title, "a test video");
        assert_eq!(cards[0].duration_seconds, Some(90));
        assert_eq!(cards[0].view_count, Some(55));
        assert_eq!(cards[0].channel_name, "Ann");

        let empty = json!({ "code": 0, "data": { "item": [] } });
        let page = parse_bilibili_search(&empty, BilibiliSearchKind::Videos, 2).unwrap();
        assert!(page.results.is_empty());
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn search_channels_fixture_matches_search_page() {
        let doc = json!({
            "code": 0,
            "data": {
                "pages": 2,
                "items": [
                    {
                        "goto": "author",
                        "param": "42",
                        "title": "<em>Ann</em>",
                        "cover": "//i0.hdslb.com/bfs/face/f.jpg",
                        "sign": "hello",
                        "fans": 99
                    },
                    {
                        "goto": "author",
                        "param": "0",
                        "title": "Nobody"
                    },
                    {
                        "goto": "av",
                        "param": "43",
                        "title": "Not a channel"
                    }
                ]
            }
        });
        let page = parse_bilibili_search(&doc, BilibiliSearchKind::Channels, 1).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let cards = page.cards();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].kind, ExternalCardKind::Channel);
        assert_eq!(cards[0].title, "Ann");
        assert_eq!(
            cards[0].thumbnail,
            "https://i0.hdslb.com/bfs/face/f.jpg@176w_176h_1c.webp"
        );
        assert_eq!(cards[0].href, "#/external-channel?platform=bilibili&id=42");
        assert_eq!(cards[0].url, "https://space.bilibili.com/42");

        // The last page offers no continuation.
        let page = parse_bilibili_search(&doc, BilibiliSearchKind::Channels, 2).unwrap();
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn continuation_ends_at_the_last_accepted_page() {
        // The largest page a continuation may name still plans,
        // and the page before it mints exactly that token.
        let plan = bilibili_home_request(BilibiliHomeFeed::Popular, Some("99999")).unwrap();
        assert_eq!(plan.page, 99999);
        let page = parse_bilibili_home(&home_fixture(), BilibiliHomeFeed::Popular, 99998).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("99999"));
        assert!(
            bilibili_home_request(BilibiliHomeFeed::Popular, page.continuation.as_deref())
                .is_some()
        );

        // The last accepted page mints no successor token the
        // planners would reject, in home or either search kind.
        let page = parse_bilibili_home(&home_fixture(), BilibiliHomeFeed::Popular, 99999).unwrap();
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.continuation, None);
        let videos = json!({
            "code": 0,
            "data": { "item": [{ "goto": "live", "title": "Streaming" }] }
        });
        let page = parse_bilibili_search(&videos, BilibiliSearchKind::Videos, 99999).unwrap();
        assert_eq!(page.continuation, None);
        let channels = json!({
            "code": 0,
            "data": {
                "pages": 100000,
                "items": [{ "goto": "author", "param": "42", "title": "Ann" }]
            }
        });
        let page = parse_bilibili_search(&channels, BilibiliSearchKind::Channels, 99999).unwrap();
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.continuation, None);

        // A page no planner could have requested mints nothing
        // instead of looping to page 1 or overflowing.
        for page_number in [0, 100000, u32::MAX] {
            let page = parse_bilibili_home(&home_fixture(), BilibiliHomeFeed::Popular, page_number)
                .unwrap();
            assert_eq!(page.continuation, None, "{page_number}");
            let page =
                parse_bilibili_search(&videos, BilibiliSearchKind::Videos, page_number).unwrap();
            assert_eq!(page.continuation, None, "{page_number}");
        }
    }

    #[test]
    fn empty_and_malformed_pages_end_the_list() {
        // An empty popular list ends even without `no_more`,
        // and a missing or non-array list is an empty page.
        for data in [
            json!({ "list": [], "no_more": false }),
            json!({ "no_more": false }),
            json!({ "list": "nope", "no_more": false }),
        ] {
            let doc = json!({ "code": 0, "data": data });
            let page = parse_bilibili_home(&doc, BilibiliHomeFeed::Popular, 1).unwrap();
            assert!(page.results.is_empty());
            assert_eq!(page.continuation, None);
        }

        // Channel search ends without a usable page count, and
        // an empty item list ends even when pages remain.
        for data in [
            json!({ "items": [{ "goto": "author", "param": "42", "title": "Ann" }] }),
            json!({ "pages": 0, "items": [{ "goto": "author", "param": "42", "title": "Ann" }] }),
            json!({ "pages": 5, "items": [] }),
        ] {
            let doc = json!({ "code": 0, "data": data });
            let page = parse_bilibili_search(&doc, BilibiliSearchKind::Channels, 1).unwrap();
            assert_eq!(page.continuation, None);
        }

        // Tokens of any other shape plan nothing, home or
        // search; the ranking takes no token at all, not even
        // the first page's.
        for bad in ["+2", " 2", "2 ", "2.0", "999999", ""] {
            assert_eq!(
                bilibili_home_request(BilibiliHomeFeed::Popular, Some(bad)),
                None,
                "{bad}"
            );
            assert_eq!(
                bilibili_search_request("test", BilibiliSearchKind::Videos, Some(bad)),
                None,
                "{bad}"
            );
        }
        for token in ["1", ""] {
            assert_eq!(
                bilibili_home_request(BilibiliHomeFeed::Ranking, Some(token)),
                None,
                "{token}"
            );
        }
    }

    #[test]
    fn answer_codes_follow_request() {
        // Not-found codes are an empty page, not an error.
        for code in [-404, 147002] {
            let doc = json!({ "code": code, "data": null });
            let page = parse_bilibili_home(&doc, BilibiliHomeFeed::Popular, 1).unwrap();
            assert!(page.results.is_empty());
            assert_eq!(page.continuation, None);
        }
        // Risk control that reaches the parser is its error.
        for code in [-352, -412] {
            let doc = json!({ "code": code });
            assert_eq!(
                parse_bilibili_search(&doc, BilibiliSearchKind::Videos, 1),
                Err("Bilibili's risk control rejected the request".to_owned())
            );
        }
        // Other codes name themselves; no code is no data.
        assert_eq!(
            parse_bilibili_home(&json!({ "code": -101 }), BilibiliHomeFeed::Popular, 1),
            Err("Bilibili returned code -101".to_owned())
        );
        assert_eq!(
            parse_bilibili_home(&json!({ "data": {} }), BilibiliHomeFeed::Popular, 1),
            Err("Bilibili returned no data".to_owned())
        );
        // Code 0 without data is an empty page.
        let page = parse_bilibili_home(
            &json!({ "code": 0, "data": null }),
            BilibiliHomeFeed::Popular,
            1,
        )
        .unwrap();
        assert!(page.results.is_empty());
    }
}
