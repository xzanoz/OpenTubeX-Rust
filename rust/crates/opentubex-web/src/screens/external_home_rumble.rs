//! Anonymous Rumble home and search lists, as plan plus parser.
//!
//! The source platform module (`src/platforms/rumble.js`) has search
//! and channel pages but no home or trending list, and Rumble has no
//! public API for one, so none is invented here. Trending is the
//! public front page itself (`https://rumble.com/`, the page an
//! anonymous visitor gets), read with the two shapes the source
//! already reads on Rumble pages: the `rum-videos-grid` JSON items
//! of channel pages (`parseChannelVideos`/`parseListedVideo`) and
//! the plain HTML `video-item` result blocks of search
//! (`parseVideoResults`), merged and deduplicated by ID. Which of
//! the two the front page serves is not live-verified: an anonymous
//! GET on 2026-12-24 answered HTTP 403 with a Cloudflare challenge
//! (`cf-mitigated: challenge`), so the shape behind the challenge
//! stays unproven and both readings are kept. The web crate does
//! not depend on `opentubex-net`, so this file carries that reading
//! against the card types the screens already render
//! ([`ExternalItem`], [`ExternalChannel`]), reusing the pure
//! helpers in `opentubex_core::rumble_parse_helpers` and
//! `opentubex_core::platform_normalize` instead of copying them.
//!
//! Caller boundary: this file never fetches. The caller hands
//! [`RumbleListPlan::url`] to the existing shell path
//! (`fetch_external_shell_get` in `screens::external`, which routes
//! Rumble pages through the shell's `rumble_fetch`, opens the
//! challenge window once, and retries) and folds the answer with
//! [`rumble_list_page_from_document`], or hands a raw `rumble_fetch`
//! answer to [`rumble_list_page_from_shell_answer`]. A challenge that
//! survives the retry, a challenge page body, and any other failure
//! status stay errors; only a real 404 folds to an empty page, as
//! `request` in rumble.js returns null for one. No account, cookie,
//! or credential is read or sent by anything here: the anonymous
//! session stays inside the shell.
//!
//! Wiring is the coordinator's: register this module in
//! `screens/mod.rs`, plan with [`rumble_home_plan`] or
//! [`rumble_search_plan`], fetch `plan.url`, fold the document, and
//! render `page.cards`; `page.continuation` feeds the next plan.
//!
//! Plain web, verified live 2026-12-27 with
//! `Origin: https://yt-uji.nazuaf.com`: home, `/videos`, search,
//! channel, watch, and channel `/rss` pages all answer HTTP 403
//! with a Cloudflare challenge (`cf-mitigated: challenge`) and no
//! `Access-Control-Allow-Origin`, so a browser fetch cannot even
//! read the status; `/rss` and `/api/...` are plain HTML pages,
//! not a feed or an API, also without CORS; `player.rumble.com`
//! answers 421. There is no anonymous home/search/channel path
//! on the plain web without the shell session (or a same-origin
//! relay that itself passes the challenge, which a datacenter
//! relay will not). Playback is the one partial exception: the
//! public oEmbed document ([`rumble_oembed_url`]) answers 200
//! JSON without a challenge but also without CORS, so only the
//! shell or a relay can fetch it; its `html` names the embed
//! player ([`rumble_embed_url_from_oembed`]), whose ID is not
//! the watch slug's ID (the slug ID under `/embed/` answers
//! 410), and that embed page answers 200 with the request origin
//! echoed in `Access-Control-Allow-Origin` and no
//! `X-Frame-Options`, so the iframe itself may load cross-origin
//! once its address is known.

use serde_json::Value;

use opentubex_core::browser_check;
use opentubex_core::platform_normalize as normalize;
use opentubex_core::rumble_parse_helpers as rum;

use super::external::{rumble_shell_document, ExternalChannel, ExternalItem};

/// Largest page body read, the net crate's `MAX_HTML_BYTES`. The
/// shell fetch caps lower, but the plain-web fetch hands over
/// whatever the page sent, so the parser refuses the rest.
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;

/// Which anonymous Rumble list a plan loads. Search serves videos
/// and channels (`searchTypes` in rumble.js); home is videos only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RumbleListKind {
    Home,
    Videos,
    Channels,
}

impl RumbleListKind {
    /// Page path of the list, the source's `SEARCH_PATHS` plus `/`.
    pub fn path(self) -> &'static str {
        match self {
            Self::Home => "/",
            Self::Videos => "/search/video",
            Self::Channels => "/search/channel",
        }
    }
}

/// One planned Rumble page load: hand `url` to the shell fetch, then
/// fold its answer with this same plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RumbleListPlan {
    pub kind: RumbleListKind,
    pub url: String,
    /// 1-based page the URL loads.
    pub page: u32,
}

/// The anonymous front page. `continuation` is the previous page's
/// [`RumbleListPage::continuation`]; `None` is page 1, and a foreign
/// continuation plans nothing.
pub fn rumble_home_plan(continuation: Option<&str>) -> Option<RumbleListPlan> {
    let page = rum::page_number(continuation)?;
    let url = if page > 1 {
        format!("{}/?page={page}", rum::ORIGIN)
    } else {
        format!("{}/", rum::ORIGIN)
    };
    Some(RumbleListPlan {
        kind: RumbleListKind::Home,
        url,
        page,
    })
}

/// One anonymous search page, mirroring `search` in rumble.js: the
/// query is trimmed, an empty query or a foreign continuation plans
/// nothing, and only the video and channel lists exist. The query
/// rides in the URL, so errors built from a plan must not echo it.
pub fn rumble_search_plan(
    query: &str,
    kind: RumbleListKind,
    continuation: Option<&str>,
) -> Option<RumbleListPlan> {
    if kind == RumbleListKind::Home {
        return None;
    }
    let terms = query.trim();
    // The search box caps at 200 characters; a longer query only
    // bloats the planned URL, so it plans nothing here too.
    if terms.is_empty() || terms.chars().count() > 200 {
        return None;
    }
    let page = rum::page_number(continuation)?;
    let mut url = format!("{}{}?q={}", rum::ORIGIN, kind.path(), encode_query(terms));
    if page > 1 {
        url.push_str(&format!("&page={page}"));
    }
    Some(RumbleListPlan { kind, url, page })
}

/// `URLSearchParams` encoding, as the source builds its search URL:
/// space as `+`, everything outside `[A-Za-z0-9*-._]` percent-encoded.
fn encode_query(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The public oEmbed address for one Rumble watch page, or `None`
/// for anything that is not one. The document answers without a
/// challenge but without CORS (see the module note), so the
/// caller fetches it through the shell or a same-origin relay,
/// never a plain browser fetch, and folds it with
/// [`rumble_embed_url_from_oembed`].
pub fn rumble_oembed_url(watch_url: &str) -> Option<String> {
    let (_, url) = rum::parse_video_link(Some(watch_url))?;
    Some(format!(
        "{}/api/Media/oembed.json?url={}",
        rum::ORIGIN,
        encode_query(&url)
    ))
}

/// The embed player address an oEmbed document names in its
/// `html` iframe, or `None` when it names none on a Rumble host.
/// The embed ID differs from the watch slug's ID, so it is read,
/// never derived from the watch address.
pub fn rumble_embed_url_from_oembed(document: &Value) -> Option<String> {
    let html = document.get("html")?.as_str()?;
    let src_at = html.find("src=\"")? + "src=\"".len();
    let src = html[src_at..].split('"').next()?;
    let rest = src.strip_prefix("https://rumble.com/embed/")?;
    let id = rest.strip_suffix('/').unwrap_or(rest);
    let token = id.strip_prefix('v')?;
    (!token.is_empty() && token.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .then(|| format!("https://rumble.com/embed/{id}/"))
}

/// One result card, in the shapes the external screens render.
#[derive(Clone, Debug, PartialEq)]
pub enum RumbleCard {
    Item(ExternalItem),
    Channel(ExternalChannel),
}

/// One parsed list page: cards in page order, deduplicated by ID,
/// and the continuation for the next page when the page links to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RumbleListPage {
    pub cards: Vec<RumbleCard>,
    pub continuation: Option<String>,
}

/// Fold the document `fetch_external_shell_get` answers with: page
/// text parses, `null` is the 404 the source reads as an empty
/// search page, anything else is a malformed answer, never an empty
/// list. A 404 front page is not an empty trending list, so home
/// stays an error there.
pub fn rumble_list_page_from_document(
    plan: &RumbleListPlan,
    document: &Value,
) -> Result<RumbleListPage, String> {
    match document {
        Value::Null if plan.kind == RumbleListKind::Home => {
            Err("Rumble returned HTTP 404".to_owned())
        }
        Value::Null => Ok(RumbleListPage::default()),
        Value::String(html) => parse_rumble_list_page(plan, html),
        _ => Err("Rumble document was not page text".to_owned()),
    }
}

/// Fold a raw shell `rumble_fetch` answer (`{status, text,
/// challenge}`) through the existing [`rumble_shell_document`]: a
/// challenge the session has not passed and other failure statuses
/// are errors, a search 404 is an empty page, page text parses.
pub fn rumble_list_page_from_shell_answer(
    plan: &RumbleListPlan,
    answer: &Value,
) -> Result<RumbleListPage, String> {
    let document = rumble_shell_document(answer)?;
    rumble_list_page_from_document(plan, &document)
}

/// Parse one home or search page body into cards. A body that is a
/// Cloudflare challenge page instead of a list is an error, so a
/// challenged fetch never reads as "no results"; a readable search
/// page with no result blocks is an empty list, while a front page
/// with no readable videos is an error, as a channel page without
/// a readable grid is in the source, so a changed or challenged
/// page never reads as an empty trending list.
pub fn parse_rumble_list_page(plan: &RumbleListPlan, html: &str) -> Result<RumbleListPage, String> {
    if html.len() > MAX_PAGE_BYTES {
        return Err("Rumble page is too large".to_owned());
    }
    let cards = match plan.kind {
        RumbleListKind::Home => parse_home_results(html),
        RumbleListKind::Videos => parse_video_results(html),
        RumbleListKind::Channels => parse_channel_results(html),
    };
    if cards.is_empty() && is_challenge_page(html) {
        return Err("Rumble presented a challenge the shell session has not passed yet".to_owned());
    }
    if cards.is_empty() && plan.kind == RumbleListKind::Home {
        return Err("The Rumble front page has no videos it can read".to_owned());
    }
    // A next page past the planner's cap is no continuation: the
    // planner would refuse it, so naming it only dead-ends the list.
    let next = plan
        .page
        .checked_add(1)
        .filter(|next| *next <= rum::MAX_PAGE);
    Ok(RumbleListPage {
        cards,
        continuation: next
            .filter(|next| links_to_page(html, plan.kind.path(), *next))
            .map(|next| next.to_string()),
    })
}

/// Cloudflare challenge markers in a page head, the core
/// browser-check reading `rumble_text` also applies to a failed
/// response. Only the start of the body is read, where the
/// markers live.
fn is_challenge_page(html: &str) -> bool {
    let mut end = browser_check::CHALLENGE_PREFIX_BYTES.min(html.len());
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    browser_check::is_browser_check_body(&html[..end])
}

/// Whether the page links to `page` of `path`, the source's
/// `linksToPage`: an anchor or link element whose href, resolved
/// against the origin as `new URL(href, ORIGIN)` resolves it, lands
/// on a Rumble host at that path with that page number. Relative,
/// protocol-relative, and dot-segment hrefs resolve the same way;
/// another host, scheme, or path never counts.
fn links_to_page(html: &str, path: &str, page: u32) -> bool {
    ["a", "link"].into_iter().any(|tag_name| {
        opening_tags(html, tag_name)
            .into_iter()
            .filter_map(|(_, tag)| attribute(tag, "href"))
            .any(|href| href_links_to_page(&href, path, page))
    })
}

/// One href against `path` and `page`, as above.
fn href_links_to_page(href: &str, path: &str, page: u32) -> bool {
    // The URL parser drops tabs and newlines anywhere and trims
    // leading and trailing spaces and controls.
    let cleaned: String = href
        .chars()
        .filter(|ch| !matches!(ch, '\t' | '\r' | '\n'))
        .collect();
    let href = cleaned.trim_matches(|ch: char| ch <= ' ');
    let href = href.split('#').next().unwrap_or_default();
    let Some((base, query)) = href.split_once('?') else {
        return false;
    };
    // Backslashes read as slashes before the query on a special
    // scheme, which http and https are.
    let base = base.replace('\\', "/");
    let Some(linked_path) = resolve_href_path(&base) else {
        return false;
    };
    if !linked_path.eq_ignore_ascii_case(path) {
        return false;
    }
    // `searchParams.get` decodes the first pair of that name.
    let linked_page = query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode_query_part(name).as_slice() == b"page").then(|| decode_query_part(value))
    });
    linked_page.as_deref() == Some(page.to_string().as_bytes())
}

/// The path an href base (no query or fragment) resolves to on a
/// Rumble host, or `None` for another host or scheme. A relative
/// base resolves against the origin root, the base the source
/// passes, so `?page=2` is the front page and `search/video` the
/// search path.
fn resolve_href_path(base: &str) -> Option<String> {
    let rest = if let Some(rest) = base.strip_prefix("//") {
        Some(rest)
    } else if let Some(colon) = base.find(':') {
        let scheme = &base[..colon];
        let scheme_like = !scheme.is_empty()
            && scheme
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        if scheme_like {
            if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
                return None;
            }
            let after = &base[colon + 1..];
            match after.strip_prefix("//") {
                Some(rest) => Some(rest),
                // `https:/search/video` and `https:search/video`
                // stay on the origin, as the URL parser reads them.
                None => return Some(normalize_href_path(after)),
            }
        } else {
            None
        }
    } else {
        None
    };
    let Some(authority_and_path) = rest else {
        return Some(normalize_href_path(base));
    };
    let (authority, path) = match authority_and_path.find('/') {
        Some(at) => (&authority_and_path[..at], &authority_and_path[at..]),
        None => (authority_and_path, "/"),
    };
    // Userinfo ends at the last `@`, so a Rumble-looking userinfo
    // on another host is that host, and a port must be a port.
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = match host_port.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (host_port, None),
    };
    if let Some(port) = port {
        let valid = port.is_empty()
            || (port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u32>().is_ok_and(|port| port <= 65_535));
        if !valid {
            return None;
        }
    }
    // A percent-encoded host decodes before it is read, as the
    // URL parser reads `rumble%2ecom` as `rumble.com`.
    let host = String::from_utf8_lossy(&decode_query_part(host)).into_owned();
    rum::HOSTS
        .contains(&host.to_ascii_lowercase().as_str())
        .then(|| normalize_href_path(path))
}

/// A path with dot segments folded, as URL resolution folds them;
/// percent-encoded dots count, as they do there. An empty or
/// relative path hangs off the origin root.
fn normalize_href_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let mut trailing_slash = path.is_empty();
    for (at, segment) in path.split('/').enumerate() {
        let dotted = segment.to_ascii_lowercase().replace("%2e", ".");
        match dotted.as_str() {
            // The leading slash, or the trailing one; an empty
            // segment between slashes stays, as it does in a URL.
            "" if at == 0 || path.ends_with('/') && at == path.matches('/').count() => {
                trailing_slash = true
            }
            "" => {
                segments.push(segment);
                trailing_slash = false;
            }
            "." => trailing_slash = true,
            ".." => {
                segments.pop();
                trailing_slash = true;
            }
            _ => {
                segments.push(segment);
                trailing_slash = false;
            }
        }
    }
    let mut normalized = format!("/{}", segments.join("/"));
    if trailing_slash && !segments.is_empty() {
        normalized.push('/');
    }
    normalized
}

/// One query name or value as `searchParams` decodes it: `+` is a
/// space and a valid `%XX` is its byte; anything else is literal.
fn decode_query_part(part: &str) -> Vec<u8> {
    let bytes = part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => decoded.push(b' '),
            b'%' if at + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[at + 1]), hex(bytes[at + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        at += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        at += 1;
    }
    decoded
}

// ------------------------------------------------------------ HTML reading

/// Opening tags of one element kind with their byte offsets, in
/// order. Rumble mixes quoted and unquoted attributes, and a tag
/// name must end at a word boundary, as in the source's patterns:
/// `<article_x>` is a longer name, not an article.
fn opening_tags<'a>(html: &'a str, tag_name: &str) -> Vec<(usize, &'a str)> {
    let lower = html.to_ascii_lowercase();
    let needle = format!("<{tag_name}");
    let mut tags = Vec::new();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find(&needle) {
        let at = search_from + found;
        let after = at + needle.len();
        search_from = after;
        if html[after..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            continue;
        }
        // A `>` inside a quoted attribute value does not end
        // the tag; ending there would lose every attribute
        // after it (href, src, class).
        let mut quote: Option<u8> = None;
        let end = html[at..].bytes().position(|byte| match quote {
            Some(open) => {
                if byte == open {
                    quote = None;
                }
                false
            }
            None if byte == b'"' || byte == b'\'' => {
                quote = Some(byte);
                false
            }
            None => byte == b'>',
        });
        if let Some(end) = end {
            tags.push((at, &html[at..at + end + 1]));
            search_from = at + end + 1;
        }
    }
    tags
}

/// One attribute of an opening tag, entity-decoded, quoted or bare.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find(name) {
        let at = search_from + found;
        search_from = at + name.len();
        if at == 0 || !tag.as_bytes()[at - 1].is_ascii_whitespace() {
            continue;
        }
        let rest = tag[at + name.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let value = if let Some(stripped) = rest.strip_prefix('"') {
            stripped.split('"').next().unwrap_or_default()
        } else if let Some(stripped) = rest.strip_prefix('\'') {
            stripped.split('\'').next().unwrap_or_default()
        } else {
            rest.split(|ch: char| ch.is_whitespace() || "\"'=<>`".contains(ch))
                .next()
                .unwrap_or_default()
        };
        return Some(normalize::decode_entities(value));
    }
    None
}

/// The first element with the class: its opening tag and its content
/// up to the first closing tag of its kind, the source's `element`.
fn element<'a>(html: &'a str, tag_name: &str, class: &str) -> Option<(&'a str, &'a str)> {
    let (start, tag) = opening_tags(html, tag_name)
        .into_iter()
        .find(|(_, tag)| rum::has_class(attribute(tag, "class").as_deref(), class))?;
    let content_start = start + tag.len();
    let content_end = html[content_start..]
        .to_ascii_lowercase()
        .find(&format!("</{tag_name}"))
        .map_or(html.len(), |found| content_start + found);
    Some((tag, &html[content_start..content_end]))
}

/// The text of an HTML fragment: icons, scripts and styles go first,
/// since their titles are not part of names (`text` in rumble.js).
fn text_content(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut kept = String::new();
    let mut rest = html;
    let mut rest_lower = lower.as_str();
    loop {
        let skip = ["<svg", "<script", "<style"]
            .iter()
            .filter_map(|open| rest_lower.find(open).map(|at| (at, &open[1..])))
            .min_by_key(|(at, _)| *at);
        let Some((at, name)) = skip else {
            kept.push_str(rest);
            break;
        };
        kept.push_str(&rest[..at]);
        let close = format!("</{name}");
        match rest_lower[at..].find(&close) {
            Some(end) => {
                let after = at + end + close.len();
                let after = rest[after..]
                    .find('>')
                    .map_or(rest.len(), |gt| after + gt + 1);
                rest = &rest[after..];
                rest_lower = &rest_lower[after..];
            }
            None => break,
        }
    }
    let mut text = String::new();
    let mut in_tag = false;
    for ch in kept.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    normalize::decode_entities(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rumble's own image hosts only; an image elsewhere is not contacted.
fn image_url(value: Option<&str>) -> String {
    let url = normalize::https_url(value);
    let authority = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .unwrap_or_default();
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_none_or(|port| port.is_empty() || port == "443") && rum::is_image_host(host) {
        url
    } else {
        String::new()
    }
}

/// Article blocks of a page, opening tag plus content, in order.
fn articles(html: &str) -> Vec<(&str, &str)> {
    // Lowercase once: per-article copies made parsing quadratic
    // on large pages.
    let lower = html.to_ascii_lowercase();
    let mut blocks = Vec::new();
    for (start, tag) in opening_tags(html, "article").into_iter().take(1000) {
        let content_start = start + tag.len();
        let close = lower[content_start..].find("</article");
        let content_end = close.map_or(html.len(), |found| content_start + found);
        blocks.push((tag, &html[content_start..content_end]));
        // An unclosed article swallows the rest of the page;
        // rescanning it for every later article is quadratic
        // on a crafted page, and those articles sit inside
        // this one's content either way.
        if close.is_none() {
            break;
        }
    }
    blocks
}

/// Video result blocks, the source's `parseVideoResults`, shared by
/// search and the front page. Results that do not parse and repeats
/// of an ID already shown are skipped. An upcoming stream keeps no
/// duration, as in the source; `ExternalItem` has no upcoming flag,
/// so it reads as a plain not-live card with its scheduled date.
fn parse_video_results(html: &str) -> Vec<RumbleCard> {
    let mut cards: Vec<RumbleCard> = Vec::new();
    for (tag, block) in articles(html) {
        if !rum::has_class(attribute(tag, "class").as_deref(), "video-item") {
            continue;
        }
        let Some(item) = parse_video_result(tag, block) else {
            continue;
        };
        let seen = cards
            .iter()
            .any(|card| matches!(card, RumbleCard::Item(seen) if seen.id == item.id));
        if !seen {
            cards.push(RumbleCard::Item(item));
            if cards.len() >= 500 {
                break;
            }
        }
    }
    cards
}

/// Front page videos: the `rum-videos-grid` JSON items channel
/// pages carry, then any `video-item` blocks search reads, in page
/// order within each shape and deduplicated by ID, so a page that
/// serves both shapes shows each video once.
fn parse_home_results(html: &str) -> Vec<RumbleCard> {
    let mut cards = parse_grid_results(html);
    if cards.len() >= 500 {
        return cards;
    }
    for card in parse_video_results(html) {
        let seen = cards.iter().any(|seen| match (seen, &card) {
            (RumbleCard::Item(seen), RumbleCard::Item(item)) => seen.id == item.id,
            _ => false,
        });
        if !seen && cards.len() < 500 {
            cards.push(card);
        }
    }
    cards
}

/// Video grid items of a page, the source's `parseChannelVideos`
/// reading without its channel: each grid's script JSON `items`.
/// A grid whose JSON does not parse is skipped, as in the source.
fn parse_grid_results(html: &str) -> Vec<RumbleCard> {
    let mut cards: Vec<RumbleCard> = Vec::new();
    for (start, tag) in opening_tags(html, "rum-videos-grid") {
        if cards.len() >= 500 {
            break;
        }
        let after = html[start + tag.len()..].trim_start();
        let Some((script_at, script_tag)) = opening_tags(after, "script").into_iter().next() else {
            continue;
        };
        if script_at != 0 {
            continue;
        }
        let json_start = script_tag.len();
        let Some(json_end) = after[json_start..].to_ascii_lowercase().find("</script") else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&after[json_start..json_start + json_end])
        else {
            continue;
        };
        let Some(videos) = parsed.get("items").and_then(Value::as_array) else {
            continue;
        };
        for video in videos {
            if cards.len() >= 500 {
                break;
            }
            let Some(item) = parse_listed_video(video) else {
                continue;
            };
            let seen = cards
                .iter()
                .any(|card| matches!(card, RumbleCard::Item(seen) if seen.id == item.id));
            if !seen && cards.len() < 500 {
                cards.push(RumbleCard::Item(item));
            }
        }
    }
    cards
}

/// One grid item, the source's `parseListedVideo` without a channel
/// of its own: the author is the item's `by` name and link. An
/// upcoming stream keeps no duration, as in the source;
/// `ExternalItem` has no upcoming flag, so it reads as a plain
/// not-live card with its scheduled date.
fn parse_listed_video(video: &Value) -> Option<ExternalItem> {
    if !video.is_object() {
        return None;
    }
    if let Some(object_type) = video.get("object_type") {
        if object_type.as_str() != Some("video") {
            return None;
        }
    }
    let (id, url) = rum::parse_video_link(video.get("url").and_then(Value::as_str))
        .or_else(|| rum::parse_video_link(video.get("relative_url").and_then(Value::as_str)))?;
    let by = video.get("by");
    let by_link =
        rum::non_empty(by.and_then(|by| by.get("url")).and_then(Value::as_str)).or_else(|| {
            rum::non_empty(
                by.and_then(|by| by.get("relative_url"))
                    .and_then(Value::as_str),
            )
        });
    let status = video.get("livestream_status").and_then(Value::as_f64);
    let is_live = status == Some(rum::LIVE_STATUS_LIVE as f64);
    let scheduled = normalize::date_timestamp(video.get("live_datetime").and_then(Value::as_str))
        .or_else(|| normalize::date_timestamp(video.get("upload_date").and_then(Value::as_str)));
    // The source also requires the scheduled time to be in the
    // future; this parser is handed no clock, so a premiere whose
    // time has passed still reads as upcoming here. One with no
    // readable date at all is not upcoming, as in the source.
    let is_upcoming =
        !is_live && status == Some(rum::LIVE_STATUS_UPCOMING as f64) && scheduled.is_some();
    let count = |name: &str| {
        normalize::count(video.get(name).and_then(Value::as_f64)).map(|count| count as i64)
    };
    Some(ExternalItem {
        platform: rum::PLATFORM.to_owned(),
        title: rum::non_empty(video.get("title").and_then(Value::as_str))
            .map(str::to_owned)
            .unwrap_or_else(|| id.clone()),
        author: rum::non_empty(by.and_then(|by| by.get("name")).and_then(Value::as_str))
            .unwrap_or_default()
            .to_owned(),
        channel_id: rum::channel_id_from_link(by_link).unwrap_or_default(),
        thumbnail: image_url(video.get("thumb").and_then(Value::as_str)),
        published: if is_upcoming {
            scheduled
        } else {
            normalize::date_timestamp(video.get("upload_date").and_then(Value::as_str))
        },
        duration: if is_live || is_upcoming {
            None
        } else {
            count("duration").filter(|duration| *duration > 0)
        },
        view_count: count(if is_live { "watching_now" } else { "views" }),
        is_live,
        id,
        url,
        category: String::new(),
        category_id: String::new(),
    })
}

/// One video result block, the source's `parseVideoResult`.
fn parse_video_result(article_tag: &str, block: &str) -> Option<ExternalItem> {
    let (id, url) = opening_tags(block, "a")
        .into_iter()
        .find_map(|(_, tag)| rum::parse_video_link(attribute(tag, "href").as_deref()))?;
    // Live/upcoming markers sit on the article tag itself as
    // well as on inner wrappers, so both are read.
    let mut classes = rum::class_names(block);
    if let Some(class) = attribute(article_tag, "class") {
        classes.extend(class.split_whitespace().map(str::to_owned));
    }
    let has = |class: &str| classes.iter().any(|name| name == class);
    let is_live = has("video-item--live") || has("video-item--img-wrapper--live");
    let is_upcoming =
        !is_live && (has("video-item--upcoming") || has("video-item--img-wrapper--upcoming"));
    let image = element(block, "img", "video-item--img").map(|(tag, _)| tag);
    let heading = element(block, "h3", "video-item--title");
    let by_link = element(block, "a", "video-item--by-a");
    let views = element(block, "div", "video-item--views");
    let watching = element(block, "span", "video-item--watching");
    let counted = if is_live && watching.is_some() {
        watching
    } else {
        views
    };
    Some(ExternalItem {
        platform: rum::PLATFORM.to_owned(),
        title: heading
            .map(|(_, content)| text_content(content))
            .filter(|title| !title.is_empty())
            .or_else(|| {
                image
                    .and_then(|tag| attribute(tag, "alt"))
                    .filter(|alt| !alt.trim().is_empty())
                    .map(|alt| alt.trim().to_owned())
            })
            .unwrap_or_else(|| id.clone()),
        author: by_link.map_or_else(String::new, |(_, content)| text_content(content)),
        channel_id: rum::channel_id_from_link(
            by_link
                .and_then(|(tag, _)| attribute(tag, "href"))
                .as_deref(),
        )
        .unwrap_or_default(),
        thumbnail: image_url(image.and_then(|tag| attribute(tag, "src")).as_deref()),
        published: normalize::date_timestamp(
            opening_tags(block, "time")
                .first()
                .and_then(|(_, tag)| attribute(tag, "datetime"))
                .as_deref(),
        ),
        duration: if is_live || is_upcoming {
            None
        } else {
            element(block, "span", "video-item--duration")
                .and_then(|(tag, _)| attribute(tag, "data-value"))
                .and_then(|value| rum::parse_duration(Some(&value)))
                .filter(|duration| *duration > 0)
                .map(|duration| duration as i64)
        },
        view_count: rum::parse_count(Some(&text_content(
            counted.map_or("", |(_, content)| content),
        ))),
        is_live,
        id,
        url,
        category: String::new(),
        category_id: String::new(),
    })
}

/// Channel result blocks, the source's `parseChannelResults`.
/// Avatars are background images of classes like
/// `user-image--img--id-0`, defined in the page's styles.
fn parse_channel_results(html: &str) -> Vec<RumbleCard> {
    let mut avatars: std::collections::HashMap<String, String> = Default::default();
    let mut from = 0;
    while let Some(found) = html[from..].find(".user-image--img--id-") {
        let key_start = from + found + ".user-image--img--id-".len();
        let key_end = html[key_start..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .map_or(html.len(), |end| key_start + end);
        let key = &html[key_start..key_end];
        let rest = html[key_end..].trim_start();
        let url = rest
            .strip_prefix('{')
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix("background-image:"))
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix("url("))
            .map(str::trim_start)
            .map(|rest| rest.trim_start_matches(['"', '\'']))
            .and_then(|rest| {
                let end = rest
                    .find(['"', '\'', ')'])
                    .or_else(|| rest.find(char::is_whitespace))?;
                Some(&rest[..end])
            });
        if let Some(url) = url {
            // A later rule for the same class replaces the
            // earlier one, as the source's map and the CSS
            // cascade both read it. New classes past the cap
            // (twice the card cap) drop: a crafted page can
            // name a rule per byte, and only shown cards read it.
            if avatars.len() < 1000 || avatars.contains_key(key) {
                let url = image_url(Some(url));
                avatars.insert(key.to_owned(), url);
            }
        }
        from = key_end.max(from + found + 1);
    }

    let mut cards: Vec<RumbleCard> = Vec::new();
    for (_, block) in articles(html) {
        let Some(id) = opening_tags(block, "a")
            .into_iter()
            .find_map(|(_, tag)| rum::channel_id_from_link(attribute(tag, "href").as_deref()))
        else {
            continue;
        };
        let seen = cards
            .iter()
            .any(|card| matches!(card, RumbleCard::Channel(seen) if seen.id == id));
        if seen {
            continue;
        }
        let heading = first_element_text(block, "h3");
        let paragraph = first_element_text(block, "p");
        let avatar = block
            .find("user-image--img--id-")
            .map(|at| &block[at + "user-image--img--id-".len()..])
            .and_then(|rest| {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                    .unwrap_or(rest.len());
                avatars.get(&rest[..end]).cloned()
            })
            .unwrap_or_default();
        cards.push(RumbleCard::Channel(ExternalChannel {
            platform: rum::PLATFORM.to_owned(),
            name: heading
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| id.split('/').nth(1).unwrap_or_default().to_owned()),
            url: format!("{}/{id}", rum::ORIGIN),
            avatar,
            description: paragraph.unwrap_or_default(),
            follower_count: follower_count(&text_content(block)),
            id,
        }));
        if cards.len() >= 500 {
            break;
        }
    }
    cards
}

/// Text of the first element of a kind in a fragment, if it has one.
fn first_element_text(html: &str, tag_name: &str) -> Option<String> {
    let (start, tag) = opening_tags(html, tag_name).into_iter().next()?;
    let content_start = start + tag.len();
    let content_end = html[content_start..]
        .to_ascii_lowercase()
        .find(&format!("</{tag_name}"))
        .map_or(html.len(), |found| content_start + found);
    Some(text_content(&html[content_start..content_end]))
}

/// The count before "Follower(s)" in a channel block's text.
fn follower_count(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let at = lower.find("follower")?;
    text[..at]
        .split_whitespace()
        .next_back()
        .and_then(|count| rum::parse_count(Some(count)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Fixture pages mirror `tests/unit/platform-rumble.test.mjs`
    // through the `rumble_text` port: same blocks, same values.
    const VIDEO_SEARCH_PAGE: &str = r#"<html><head><link rel=next href="https://rumble.com/search/video?page=2&q=example"></head><body><ol>
<li><article class="video-item "><a class="video-item--a" href="/v1srch1-example-video.html?e9s=src"><div><img class="video-item--img" src="https://cdn.rumble.cloud/search.jpg" alt="Example &amp; video"></div><span class="video-item--duration" data-value="1:09:51"></span></a><div><time datetime=2026-11-10T22:34:42-04:00>1 day ago</time><h3 class=video-item--title>Example &amp; video &#39;one&#39; &#x2014; part &#8470;2 & more</h3><address><a rel=author class="video-item--by-a" href="/user/ExampleUser?e9s=src"><div>Example User<svg><title>Verified</title></svg></div></a></address><footer><div class="video-counters--item video-item--views"><svg></svg>1.32K</div></footer></div></article></li>
<li><article class="video-item "><a href="/v1srch2-example-live.html"><div class="video-item--img-wrapper video-item--img-wrapper--live"><img class="video-item--img" src="https://cdn.rumble.cloud/live.jpg" alt="Example live"><span class="video-item--watching">21 watching</span></div></a><div><time datetime=2026-11-11T22:40:50-04:00>9 hours ago</time><h3 class=video-item--title>Example live</h3><address><a class="video-item--by-a" href="/c/ExampleChannel"><div>Example Channel</div></a></address><footer><div class="video-item--views">267</div></footer></div></article></li>
<li><article class="video-item "><div><h3 class=video-item--title>Removed video</h3></div></article></li>
</ol></body></html>"#;

    const CHANNEL_SEARCH_PAGE: &str = r#"<html><head><style>.user-image--img--id-0 {
	background-image: url(https://cdn.rumble.cloud/channel-avatar.jpeg);
}
.user-image--img--id-1 {
	background-image: url(https://social.example.test/picture?type=small);
}</style></head><body>
<article><a href="/c/ExampleChannel?e9s=src"><i class='user-image user-image--img user-image--img--id-0'></i></a>
<a href="/c/ExampleChannel"><h3><span>Example O&#39;Channel</span><svg><title>Verified</title></svg></h3>
<span>1,308,083&nbsp; Follower</span><p>Example description.

Second line</p></a></article>
<article><a href="/user/example_user.2"><i class='user-image--img--id-1'></i></a>
<a href="/user/example_user.2"><h3>example_user.2</h3><span>15&nbsp; Follower </span></a></article>
<article><a href="/category/example-news"><h3>Example News</h3><span>20,330&nbsp; Follower</span></a></article>
<a href="/search/channel?page=2&q=example">2</a>
</body></html>"#;

    fn item(card: &RumbleCard) -> &ExternalItem {
        match card {
            RumbleCard::Item(item) => item,
            RumbleCard::Channel(_) => panic!("channel card in a video list"),
        }
    }

    #[test]
    fn plans_home_and_search_pages() {
        let home = rumble_home_plan(None).unwrap();
        assert_eq!(home.url, "https://rumble.com/");
        assert_eq!(home.page, 1);
        assert_eq!(
            rumble_home_plan(Some("2")).unwrap().url,
            "https://rumble.com/?page=2"
        );
        assert_eq!(rumble_home_plan(Some("1")), None);
        assert_eq!(rumble_home_plan(Some("x")), None);

        let search = rumble_search_plan(" example query ", RumbleListKind::Videos, None).unwrap();
        assert_eq!(
            search.url,
            "https://rumble.com/search/video?q=example+query"
        );
        assert_eq!(
            rumble_search_plan("a&b~c", RumbleListKind::Channels, Some("3"))
                .unwrap()
                .url,
            "https://rumble.com/search/channel?q=a%26b%7Ec&page=3"
        );
        assert_eq!(rumble_search_plan("  ", RumbleListKind::Videos, None), None);
        assert_eq!(
            rumble_search_plan(&"x".repeat(201), RumbleListKind::Videos, None),
            None
        );
        assert_eq!(
            rumble_search_plan("example", RumbleListKind::Home, None),
            None
        );
        assert_eq!(
            rumble_search_plan("example", RumbleListKind::Videos, Some("10001")),
            None
        );
    }

    #[test]
    fn oembed_names_the_embed_player() {
        // Shape verified live 2026-12-27: the embed ID in `html`
        // is not the watch slug's ID.
        assert_eq!(
            rumble_oembed_url("https://rumble.com/v1srch1-example-video.html").as_deref(),
            Some(
                "https://rumble.com/api/Media/oembed.json?url=\
                 https%3A%2F%2Frumble.com%2Fv1srch1-example-video.html"
            )
        );
        assert_eq!(rumble_oembed_url("https://rumble.com/c/Example"), None);
        assert_eq!(
            rumble_oembed_url("https://example.test/v1srch1-x.html"),
            None
        );

        let document = json!({
            "type": "video",
            "html": "<iframe src=\"https://rumble.com/embed/v9emb3d/\" \
                     width=\"1228\" height=\"652\" allowfullscreen></iframe>",
        });
        assert_eq!(
            rumble_embed_url_from_oembed(&document).as_deref(),
            Some("https://rumble.com/embed/v9emb3d/")
        );
        for html in [
            "<iframe src=\"https://example.test/embed/v9emb3d/\"></iframe>",
            "<iframe src=\"https://rumble.com/embed/v9-emb/\"></iframe>",
            "<iframe src=\"https://rumble.com/embed/\"></iframe>",
            "no iframe here",
        ] {
            assert_eq!(
                rumble_embed_url_from_oembed(&json!({ "html": html })),
                None,
                "{html}"
            );
        }
        assert_eq!(rumble_embed_url_from_oembed(&json!({})), None);
    }

    #[test]
    fn parses_video_search_results() {
        let plan = rumble_search_plan("example", RumbleListKind::Videos, None).unwrap();
        let page = parse_rumble_list_page(&plan, VIDEO_SEARCH_PAGE).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        assert_eq!(page.cards.len(), 2);

        let first = item(&page.cards[0]);
        assert_eq!(first.platform, "rumble");
        assert_eq!(first.id, "v1srch1");
        assert_eq!(first.url, "https://rumble.com/v1srch1-example-video.html");
        assert_eq!(first.title, "Example & video 'one' — part №2 & more");
        assert_eq!(first.author, "Example User");
        assert_eq!(first.channel_id, "user/ExampleUser");
        assert_eq!(first.thumbnail, "https://cdn.rumble.cloud/search.jpg");
        assert_eq!(first.duration, Some(4191));
        assert_eq!(first.view_count, Some(1320));
        assert_eq!(
            first.published,
            normalize::date_timestamp(Some("2026-11-10T22:34:42-04:00"))
        );
        assert!(!first.is_live);

        let live = item(&page.cards[1]);
        assert!(live.is_live);
        assert_eq!(live.view_count, Some(21));
        assert_eq!(live.duration, None);

        // A `>` inside a quoted attribute does not end the tag,
        // and the image host's default port still counts as it.
        let quoted = r#"<article class="video-item" data-note="a > b"><a href="/v1quot1-quoted.html"><img class="video-item--img" src="https://cdn.rumble.cloud:443/q.jpg"><h3 class="video-item--title">Quoted</h3></a></article>"#;
        let page = parse_rumble_list_page(&plan, quoted).unwrap();
        assert_eq!(page.cards.len(), 1);
        assert_eq!(
            item(&page.cards[0]).thumbnail,
            "https://cdn.rumble.cloud/q.jpg"
        );
    }

    #[test]
    fn parses_channel_search_results() {
        let plan = rumble_search_plan("example", RumbleListKind::Channels, None).unwrap();
        let page = parse_rumble_list_page(&plan, CHANNEL_SEARCH_PAGE).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        assert_eq!(page.cards.len(), 2);

        let RumbleCard::Channel(first) = &page.cards[0] else {
            panic!("first card is not a channel")
        };
        assert_eq!(first.platform, "rumble");
        assert_eq!(first.id, "c/ExampleChannel");
        assert_eq!(first.name, "Example O'Channel");
        assert_eq!(first.url, "https://rumble.com/c/ExampleChannel");
        assert_eq!(first.avatar, "https://cdn.rumble.cloud/channel-avatar.jpeg");
        assert_eq!(first.description, "Example description. Second line");
        assert_eq!(first.follower_count, Some(1_308_083));

        let RumbleCard::Channel(second) = &page.cards[1] else {
            panic!("second card is not a channel")
        };
        // An avatar on another site is not contacted.
        assert_eq!(second.avatar, "");
        assert_eq!(second.follower_count, Some(15));
    }

    #[test]
    fn parses_the_front_page_and_deduplicates() {
        let html = format!(
            "{VIDEO_SEARCH_PAGE}<article class=\"video-item\"><a href=\"/v1srch1-again.html\">\
             <h3 class=video-item--title>Again</h3></a></article>\
             <article class=\"video-item video-item--upcoming\">\
             <a href=\"/v1next1-example-premiere.html\">\
             <span class=\"video-item--duration\" data-value=\"4:05\"></span></a>\
             <h3 class=video-item--title>Example premiere</h3></article>\
             <a href=\"/?page=2\">2</a>"
        );
        let plan = rumble_home_plan(None).unwrap();
        let page = parse_rumble_list_page(&plan, &html).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let ids: Vec<&str> = page
            .cards
            .iter()
            .map(|card| item(card).id.as_str())
            .collect();
        assert_eq!(ids, ["v1srch1", "v1srch2", "v1next1"]);
        let upcoming = item(&page.cards[2]);
        assert!(!upcoming.is_live);
        assert_eq!(upcoming.duration, None);
    }

    #[test]
    fn parses_the_front_page_grid_and_deduplicates_across_shapes() {
        // The grid shape channel pages carry, plus one article block
        // repeating a grid video and one only the article shape has.
        let html = r#"<html><body>
<rum-videos-grid><script type="application/json">{"items":[
{"object_type":"video","url":"https://rumble.com/v1grid1-example.html","by":{"url":"https://rumble.com/c/ExampleChannel","name":"Example Channel"},"title":"Grid video","duration":486,"thumb":"https://cdn.rumble.cloud/grid.jpg","upload_date":"2026-11-12T00:30:00+00:00","livestream_status":null,"views":2997},
{"object_type":"ad","url":"https://ads.example.test/"},
{"object_type":"video","relative_url":"/v1grid2-example-live.html","by":{"relative_url":"/user/ExampleUser","name":"Example User"},"title":"Grid live","thumb":"https://social.example.test/live.jpg","upload_date":"2026-11-12T01:00:00+00:00","livestream_status":2,"watching_now":40,"views":12345}
]}</script></rum-videos-grid>
<article class="video-item"><a href="/v1grid1-again.html"><h3 class=video-item--title>Again</h3></a></article>
<article class="video-item"><a href="/v1arti1-article-only.html"><h3 class=video-item--title>Article only</h3></a></article>
</body></html>"#;
        let plan = rumble_home_plan(None).unwrap();
        let page = parse_rumble_list_page(&plan, html).unwrap();
        let ids: Vec<&str> = page
            .cards
            .iter()
            .map(|card| item(card).id.as_str())
            .collect();
        assert_eq!(ids, ["v1grid1", "v1grid2", "v1arti1"]);
        assert_eq!(page.continuation, None);

        let first = item(&page.cards[0]);
        assert_eq!(first.title, "Grid video");
        assert_eq!(first.author, "Example Channel");
        assert_eq!(first.channel_id, "c/ExampleChannel");
        assert_eq!(first.thumbnail, "https://cdn.rumble.cloud/grid.jpg");
        assert_eq!(first.duration, Some(486));
        assert_eq!(first.view_count, Some(2997));
        assert!(!first.is_live);

        let live = item(&page.cards[1]);
        assert!(live.is_live);
        assert_eq!(live.view_count, Some(40));
        assert_eq!(live.duration, None);
        // A thumbnail on another site is not contacted.
        assert_eq!(live.thumbnail, "");
    }

    #[test]
    fn an_unreadable_front_page_is_an_error_not_an_empty_list() {
        let plan = rumble_home_plan(None).unwrap();
        assert_eq!(
            parse_rumble_list_page(&plan, "<html><body>Nothing here</body></html>"),
            Err("The Rumble front page has no videos it can read".to_owned())
        );
        assert_eq!(
            rumble_list_page_from_document(&plan, &Value::Null),
            Err("Rumble returned HTTP 404".to_owned())
        );
        assert_eq!(
            rumble_list_page_from_shell_answer(&plan, &json!({ "status": 404, "text": "" })),
            Err("Rumble returned HTTP 404".to_owned())
        );
        let challenge = "<html><head><title>Just a moment...</title></head>\
                         <body>challenges.cloudflare.com</body></html>";
        assert_eq!(
            parse_rumble_list_page(&plan, challenge),
            Err("Rumble presented a challenge the shell session has not passed yet".to_owned())
        );
    }

    #[test]
    fn challenge_and_failure_answers_stay_errors() {
        let plan = rumble_search_plan("example", RumbleListKind::Videos, None).unwrap();

        let challenged = json!({ "status": 403, "text": "", "challenge": true });
        assert_eq!(
            rumble_list_page_from_shell_answer(&plan, &challenged),
            Err("Rumble presented a challenge the shell session has not passed yet".to_owned())
        );
        assert_eq!(
            rumble_list_page_from_shell_answer(&plan, &json!({ "status": 503, "text": "" })),
            Err("Rumble returned HTTP 503".to_owned())
        );
        // A 404 is the one answer that reads as an empty page.
        assert_eq!(
            rumble_list_page_from_shell_answer(&plan, &json!({ "status": 404, "text": "" })),
            Ok(RumbleListPage::default())
        );
        assert_eq!(
            rumble_list_page_from_document(&plan, &Value::Null),
            Ok(RumbleListPage::default())
        );
        assert!(rumble_list_page_from_document(&plan, &json!({ "items": [] })).is_err());

        // A challenge body that reached the parser is an error, not
        // an empty result list; a readable empty page stays empty.
        let challenge = "<html><head><title>Just a moment...</title></head>\
                         <body>challenges.cloudflare.com</body></html>";
        assert_eq!(
            parse_rumble_list_page(&plan, challenge),
            Err("Rumble presented a challenge the shell session has not passed yet".to_owned())
        );
        assert_eq!(
            parse_rumble_list_page(&plan, "<html><body>No results</body></html>"),
            Ok(RumbleListPage::default())
        );

        // A malformed shell answer is an error naming itself,
        // never an empty page or an invented HTTP status.
        for answer in [
            json!({ "text": "", "challenge": false }),
            json!({ "status": "200", "text": "", "challenge": false }),
            json!({ "status": 200, "text": "page", "challenge": "true" }),
            json!("<html>page</html>"),
        ] {
            assert!(rumble_list_page_from_shell_answer(&plan, &answer).is_err());
        }
    }

    #[test]
    fn page_links_resolve_against_the_origin() {
        // The href shapes `new URL(href, ORIGIN)` in the source
        // lands on the same listing: relative, protocol-relative,
        // dot segments, case, port, userinfo, encoded query parts.
        for href in [
            "/search/video?page=2",
            "search/video?page=2",
            "./search/video?pag%65=%32",
            "//www.rumble.com/search/video?page=2",
            "HTTPS://WWW.RUMBLE.COM:443/search/video?q=x&page=2",
            "https://user@rumble.com/search/../search/video?page=2",
            " /search/video?page=2 ",
            "/search\\video?page=2",
            "https:search/video?page=2",
            "https://rumble%2ecom/search/video?page=2",
        ] {
            let html = format!("<a href=\"{href}\">2</a>");
            assert!(links_to_page(&html, "/search/video", 2), "{href}");
        }
        // A query-only href is the front page's next page.
        assert!(links_to_page("<a href=\"?page=2\">2</a>", "/", 2));
        // The first page pair wins, as `searchParams.get` reads it.
        let html = "<a href=\"/search/video?page=2&page=3\">2</a>";
        assert!(links_to_page(html, "/search/video", 2));
        assert!(!links_to_page(html, "/search/video", 3));

        for href in [
            "//evil.example/search/video?page=2",
            "https://rumble.com@evil.example/search/video?page=2",
            "https://sub.rumble.com/search/video?page=2",
            "https://rumble.com:99999/search/video?page=2",
            "https://rumble.com:abc/search/video?page=2",
            "javascript:/search/video?page=2",
            "/search/video/?page=2",
            "/search//video?page=2",
            "/search/video?page=02",
            "/search/video?page=+2",
            "/search/video#?page=2",
            "/search/channel?page=2",
        ] {
            let html = format!("<a href=\"{href}\">2</a>");
            assert!(!links_to_page(&html, "/search/video", 2), "{href}");
        }
    }

    #[test]
    fn a_continuation_never_passes_the_planner_cap() {
        let plan_at = |page| RumbleListPlan {
            kind: RumbleListKind::Videos,
            url: String::new(),
            page,
        };
        let html = "<a href=\"/search/video?page=10000\">last</a>";
        assert_eq!(
            parse_rumble_list_page(&plan_at(9_999), html)
                .unwrap()
                .continuation
                .as_deref(),
            Some("10000")
        );
        // Page 10001 is one the planner refuses, so the list ends
        // at the cap instead of naming a dead continuation.
        let html = "<a href=\"/search/video?page=10001\">past</a>";
        assert_eq!(
            parse_rumble_list_page(&plan_at(10_000), html)
                .unwrap()
                .continuation,
            None
        );
    }

    #[test]
    fn oversized_and_lookalike_pages_do_not_parse() {
        let plan = rumble_home_plan(None).unwrap();
        assert_eq!(
            parse_rumble_list_page(&plan, &"x".repeat(MAX_PAGE_BYTES + 1)),
            Err("Rumble page is too large".to_owned())
        );
        // A longer tag name is not the element it starts with.
        let lookalike = "<article_x class=\"video-item\">\
                         <a href=\"/v1fake1-example.html\">\
                         <h3 class=video-item--title>Fake</h3></a></article_x>";
        assert_eq!(
            parse_rumble_list_page(&plan, lookalike),
            Err("The Rumble front page has no videos it can read".to_owned())
        );
        assert!(!links_to_page(
            "<a_b href=\"/search/video?page=2\">2</a_b>",
            "/search/video",
            2
        ));
        // Challenge markers past the head prefix are not a
        // challenge page, as in the source's prefix read.
        let search = rumble_search_plan("example", RumbleListKind::Videos, None).unwrap();
        let late_marker = format!(
            "<html><body>{}challenges.cloudflare.com</body></html>",
            "x".repeat(browser_check::CHALLENGE_PREFIX_BYTES)
        );
        assert_eq!(
            parse_rumble_list_page(&search, &late_marker),
            Ok(RumbleListPage::default())
        );
    }

    #[test]
    fn grid_upcoming_without_a_date_keeps_its_duration() {
        // The source reads a premiere as upcoming only with a
        // scheduled time; without one it is a plain video.
        let html = r#"<rum-videos-grid><script type="application/json">{"items":[
{"object_type":"video","url":"https://rumble.com/v1prem1-example.html","title":"Premiere","duration":486.9,"livestream_status":1,"views":12},
{"object_type":"video","url":"https://rumble.com/v1prem2-example.html","title":"Dated premiere","duration":486,"live_datetime":"2099-01-01T00:00:00+00:00","livestream_status":1,"views":3}
]}</script></rum-videos-grid>"#;
        let plan = rumble_home_plan(None).unwrap();
        let page = parse_rumble_list_page(&plan, html).unwrap();
        assert_eq!(item(&page.cards[0]).duration, Some(486));
        assert_eq!(item(&page.cards[0]).published, None);
        assert_eq!(item(&page.cards[1]).duration, None);
        assert!(item(&page.cards[1]).published.is_some());
    }

    #[test]
    fn a_later_avatar_rule_replaces_the_earlier_one() {
        let html = "<style>.user-image--img--id-0 {\
                    background-image: url(https://cdn.rumble.cloud/old.jpg); }\
                    .user-image--img--id-0 {\
                    background-image: url(https://cdn.rumble.cloud/new.jpg); }</style>\
                    <article><a href=\"/c/ExampleChannel\">\
                    <i class='user-image--img--id-0'></i><h3>Example</h3></a></article>";
        let plan = rumble_search_plan("example", RumbleListKind::Channels, None).unwrap();
        let page = parse_rumble_list_page(&plan, html).unwrap();
        let RumbleCard::Channel(channel) = &page.cards[0] else {
            panic!("first card is not a channel")
        };
        assert_eq!(channel.avatar, "https://cdn.rumble.cloud/new.jpg");
    }

    #[test]
    fn folds_shell_and_document_answers() {
        let plan = rumble_search_plan("example", RumbleListKind::Videos, None).unwrap();
        let answer = json!({ "status": 200, "text": VIDEO_SEARCH_PAGE, "challenge": false });
        let from_shell = rumble_list_page_from_shell_answer(&plan, &answer).unwrap();
        let from_document =
            rumble_list_page_from_document(&plan, &Value::String(VIDEO_SEARCH_PAGE.to_owned()))
                .unwrap();
        assert_eq!(from_shell, from_document);
        assert_eq!(from_shell.cards.len(), 2);
    }
}
