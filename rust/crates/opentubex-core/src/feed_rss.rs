//! Subscription RSS parsing, ported from
//! `src/renderer/helpers/api/feed-rss.js`.
//!
//! Caller boundary: no `sax` dependency, so a small strict-enough XML
//! tokenizer below replaces it; malformed input is an error, but the
//! exact `sax` error text is not reproduced. `extractAssignedJsonObject`
//! and `getLocalPremiereState` stay with the caller, which supplies the
//! premiere state through a closure that runs only for upcoming videos,
//! as in the original. Dates are epoch milliseconds instead of `Date`.
//! The tests mirror the feed fixtures in
//! `tests/unit/subscription-upload-check.test.mjs` and
//! `tests/unit/subscription-rss-parse-failure.test.mjs`, plus source
//! branches for the upcoming-info parsing.

/// One parsed feed entry, with the fields the original adds to every
/// video (`authorId`, `author`, `type`, `lengthSeconds`, `isRSS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssVideo {
    pub video_id: String,
    pub title: String,
    pub published_ms: i64,
    pub view_count: Option<i64>,
    pub is_short: bool,
    pub author_id: String,
    pub author: String,
    pub type_: &'static str,
    pub length_seconds: &'static str,
    pub is_rss: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssFeed {
    pub name: String,
    pub videos: Vec<RssVideo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RssError {
    /// `Invalid subscription RSS root`
    InvalidRoot,
    /// `Invalid subscription RSS entry`
    InvalidEntry,
    /// `Invalid subscription RSS feed`
    InvalidFeed,
    /// Malformed XML, which `sax` in strict mode throws on.
    Malformed,
}

impl RssError {
    pub fn message(self) -> &'static str {
        match self {
            RssError::InvalidRoot => "Invalid subscription RSS root",
            RssError::InvalidEntry => "Invalid subscription RSS entry",
            RssError::InvalidFeed => "Invalid subscription RSS feed",
            RssError::Malformed => "Malformed subscription RSS",
        }
    }
}

#[derive(Default)]
struct Entry {
    video_id: Option<String>,
    title: Option<String>,
    published_ms: Option<i64>,
    date_texts: [Option<String>; 5],
    view_count: Option<i64>,
    is_short: bool,
}

struct Node {
    local: String,
    text: String,
}

/// Bounds for untrusted feed XML: a real channel feed nests
/// about six elements and carries 15 entries, so these only
/// stop abuse.
const MAX_RSS_DEPTH: usize = 32;
const MAX_RSS_ENTRIES: usize = 1000;
const MAX_RSS_TAG_LENGTH: usize = 64 * 1024;
const MAX_RSS_TEXT_LENGTH: usize = 16 * 1024;

/// The only elements whose text is read; other text
/// (descriptions and the like) is dropped instead of
/// accumulated.
fn keeps_text(local: &str) -> bool {
    matches!(
        local,
        "videoId" | "title" | "published" | "pubDate" | "issued" | "date" | "updated" | "name"
    )
}

/// Parse feed entries without DOM access or network enrichment.
pub fn parse_subscription_rss(rss: &str, channel_id: &str) -> Result<RssFeed, RssError> {
    let mut stack: Vec<Node> = Vec::new();
    let mut videos: Vec<Entry> = Vec::new();
    let mut entry: Option<Entry> = None;
    let mut name: Option<String> = None;
    let mut feed = false;
    let mut rest = rss;

    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('<') {
            if let Some(end) = after.strip_prefix("!--").and_then(|s| s.find("-->")) {
                rest = &after[3 + end + 3..];
                continue;
            }
            if let Some(cdata) = after.strip_prefix("![CDATA[") {
                let end = cdata.find("]]>").ok_or(RssError::Malformed)?;
                if let Some(top) = stack.last_mut() {
                    if keeps_text(&top.local) {
                        if top.text.len() + end > MAX_RSS_TEXT_LENGTH {
                            return Err(RssError::Malformed);
                        }
                        top.text.push_str(&cdata[..end]);
                    }
                }
                rest = &cdata[end + 3..];
                continue;
            }
            if after.starts_with('?') || after.starts_with('!') {
                // Processing instruction or doctype: skip to its close.
                let end = after.find('>').ok_or(RssError::Malformed)?;
                rest = &after[end + 1..];
                continue;
            }
            let end = find_tag_end(after).ok_or(RssError::Malformed)?;
            if end > MAX_RSS_TAG_LENGTH {
                return Err(RssError::Malformed);
            }
            let tag = &after[..end];
            rest = &after[end + 1..];
            if let Some(close) = tag.strip_prefix('/') {
                let local = local_name(close.trim());
                let node = stack.pop().ok_or(RssError::Malformed)?;
                if node.local != local {
                    return Err(RssError::Malformed);
                }
                if let Some(current) = entry.as_mut() {
                    match node.local.as_str() {
                        "videoId" => current.video_id = Some(node.text.trim().to_string()),
                        "title" if stack.last().is_some_and(|p| p.local == "entry") => {
                            current.title = Some(node.text.clone());
                        }
                        "published" | "pubDate" | "issued" | "date" | "updated" => {
                            let index = match node.local.as_str() {
                                "published" => 0,
                                "pubDate" => 1,
                                "issued" => 2,
                                "date" => 3,
                                _ => 4,
                            };
                            current.date_texts[index] = Some(node.text.trim().to_string());
                        }
                        _ => {}
                    }
                    if node.local == "entry" && stack.len() == 1 {
                        let mut done = entry.take().unwrap_or_default();
                        // Upstream order, named zones included; the
                        // local ISO parser stays as fallback for
                        // fractional seconds parse_feed_date rejects.
                        done.published_ms = crate::rss_feed_parser::item_published(
                            done.date_texts[0].as_deref(),
                            done.date_texts[1].as_deref(),
                            done.date_texts[2].as_deref(),
                            done.date_texts[3].as_deref(),
                            done.date_texts[4].as_deref(),
                        )
                        .or_else(|| {
                            done.date_texts
                                .iter()
                                .flatten()
                                .find_map(|text| parse_date_ms(text))
                        });
                        match (done.video_id, done.title, done.published_ms) {
                            (Some(video_id), Some(title), Some(published_ms))
                                if !video_id.is_empty() =>
                            {
                                videos.push(Entry {
                                    video_id: Some(video_id),
                                    title: Some(title),
                                    published_ms: Some(published_ms),
                                    date_texts: Default::default(),
                                    view_count: done.view_count,
                                    is_short: done.is_short,
                                });
                            }
                            _ => return Err(RssError::InvalidEntry),
                        }
                    }
                } else if node.local == "name" && stack.last().is_some_and(|p| p.local == "author")
                {
                    name = Some(node.text.clone());
                }
                continue;
            }
            let self_closing = tag.ends_with('/');
            let tag = tag.strip_suffix('/').unwrap_or(tag);
            let (raw_name, attributes) = split_tag(tag);
            let local = local_name(raw_name);
            if stack.len() >= MAX_RSS_DEPTH {
                return Err(RssError::Malformed);
            }
            stack.push(Node {
                local: local.clone(),
                text: String::new(),
            });
            if stack.len() == 1 {
                if local != "feed" {
                    return Err(RssError::InvalidRoot);
                }
                feed = true;
            }
            if local == "entry" && stack.len() == 2 {
                if videos.len() >= MAX_RSS_ENTRIES {
                    return Err(RssError::Malformed);
                }
                entry = Some(Entry::default());
            }
            if let Some(current) = entry.as_mut() {
                if local == "statistics" {
                    if let Some(views) = attribute(attributes, "views") {
                        if let Some(parsed) = parse_js_int(&views) {
                            current.view_count = Some(parsed);
                        }
                    }
                }
                // Channel upload feeds link Shorts to /shorts/ instead of the watch page.
                if local == "link" && stack.len() == 3 {
                    if let Some(href) = attribute(attributes, "href") {
                        if href.starts_with("https://www.youtube.com/shorts/") {
                            current.is_short = true;
                        }
                    }
                }
            }
            if self_closing {
                // Re-run the close path by treating it as an empty element:
                // pop and apply the same entry/name rules with empty text.
                let node = stack.pop().ok_or(RssError::Malformed)?;
                if node.local == "entry" && stack.len() == 1 && entry.is_some() {
                    return Err(RssError::InvalidEntry);
                }
                if entry.is_none()
                    && node.local == "name"
                    && stack.last().is_some_and(|p| p.local == "author")
                {
                    name = Some(String::new());
                }
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            if let Some(top) = stack.last_mut() {
                if keeps_text(&top.local) {
                    let chunk = decode_entities(&rest[..end]);
                    if top.text.len() + chunk.len() > MAX_RSS_TEXT_LENGTH {
                        return Err(RssError::Malformed);
                    }
                    top.text.push_str(&chunk);
                }
            }
            rest = &rest[end..];
        }
    }
    if !stack.is_empty() {
        return Err(RssError::Malformed);
    }
    if !feed || name.is_none() {
        return Err(RssError::InvalidFeed);
    }
    let name = name.unwrap_or_default();
    Ok(RssFeed {
        videos: videos
            .into_iter()
            .map(|video| RssVideo {
                video_id: video.video_id.unwrap_or_default(),
                title: video.title.unwrap_or_default(),
                published_ms: video.published_ms.unwrap_or_default(),
                view_count: video.view_count,
                is_short: video.is_short,
                author_id: channel_id.to_string(),
                author: name.clone(),
                type_: "video",
                length_seconds: "0:00",
                is_rss: true,
            })
            .collect(),
        name,
    })
}

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_string()
}

/// The index of the `>` ending a tag, ignoring `>` inside quoted
/// attribute values.
fn find_tag_end(tag: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (index, ch) in tag.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '>' => return Some(index),
            None => {}
        }
    }
    None
}

fn split_tag(tag: &str) -> (&str, &str) {
    let tag = tag.trim();
    match tag.find(char::is_whitespace) {
        Some(index) => (&tag[..index], &tag[index..]),
        None => (tag, ""),
    }
}

/// An attribute's decoded value, by local name as `sax` with `xmlns`
/// reports it.
fn attribute(attributes: &str, wanted: &str) -> Option<String> {
    let mut rest = attributes.trim_start();
    while !rest.is_empty() {
        let eq = rest.find('=')?;
        let name = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let quote = after.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let value_end = after[1..].find(quote)? + 1;
        let value = &after[1..value_end];
        if local_name(name) == wanted {
            return Some(decode_entities(value));
        }
        rest = after[value_end + 1..].trim_start();
    }
    None
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index + 1..];
        // Only an alphanumeric/`#` run can be an entity body.
        // Scanning for ';' past anything else rescans the same
        // tail for every '&' in it, which is quadratic on a
        // run of ampersands; stopping at the first character
        // no entity contains keeps the scan linear and leaves
        // the same text literal.
        let body_len = after
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'#')
            .count();
        if after.as_bytes().get(body_len) != Some(&b';') {
            out.push('&');
            rest = after;
            continue;
        }
        let semi = body_len;
        let entity = &after[..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#')?.parse::<u32>().ok())
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `Number.parseInt(value, 10)`: leading whitespace, sign, then digits.
fn parse_js_int(value: &str) -> Option<i64> {
    let value = value.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().map(|n| sign * n)
}

/// `Date.parse` for the ISO timestamps feeds carry, as epoch
/// milliseconds. Other formats `Date.parse` accepts are not reproduced.
fn parse_date_ms(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: i64 = text.get(5..7)?.parse().ok()?;
    let day: i64 = text.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let mut ms = days_from_civil(year, month, 1) * 86_400_000 + (day - 1) * 86_400_000;
    let rest = &text[10..];
    if rest.is_empty() {
        return Some(ms);
    }
    let time = rest.strip_prefix(['T', ' '])?;
    let hour: i64 = time.get(0..2)?.parse().ok()?;
    if time.as_bytes().get(2) != Some(&b':') {
        return None;
    }
    let minute: i64 = time.get(3..5)?.parse().ok()?;
    let mut tail = &time[5..];
    let mut second = 0i64;
    let mut millis = 0i64;
    if let Some(after) = tail.strip_prefix(':') {
        second = after.get(0..2)?.parse().ok()?;
        tail = &after[2..];
        if let Some(fraction) = tail.strip_prefix('.') {
            let digits: String = fraction.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() {
                return None;
            }
            let padded = format!("{digits:0<3}");
            millis = padded[..3].parse().ok()?;
            tail = &fraction[digits.len()..];
        }
    }
    ms += ((hour * 60 + minute) * 60 + second) * 1000 + millis;
    if tail.is_empty() || tail == "Z" || tail == "z" {
        return Some(ms);
    }
    let (sign, offset) = match tail.strip_prefix('-') {
        Some(rest) => (1i64, rest),
        None => (-1, tail.strip_prefix('+')?),
    };
    let offset = offset.replace(':', "");
    if offset.len() != 4 || !offset.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let offset_ms =
        (offset[0..2].parse::<i64>().ok()? * 60 + offset[2..4].parse::<i64>().ok()?) * 60_000;
    Some(ms + sign * offset_ms)
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// What `parseRssUpcomingInfo` returns. `is_live` is set only when not
/// upcoming; `is_premiere` and `premiere_date_ms` only when upcoming,
/// each `None` for the original's `undefined`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RssUpcomingInfo {
    pub is_upcoming: bool,
    pub is_live: Option<bool>,
    pub is_premiere: Option<bool>,
    pub premiere_date_ms: Option<i64>,
}

/// RSS does not identify upcoming videos; inspect the same watch-page
/// fields in either process. `premiere_state` supplies
/// `getLocalPremiereState` over the embedded player response, and runs
/// only when the video is upcoming; `None` covers a missing or
/// malformed player response, as in the original's catch.
pub fn parse_rss_upcoming_info(
    html: &str,
    premiere_state: impl FnOnce() -> Option<bool>,
) -> RssUpcomingInfo {
    if !json_flag_is_true(html, "isUpcoming") {
        return RssUpcomingInfo {
            is_upcoming: false,
            is_live: Some(json_flag_is_true(html, "isLiveNow")),
            ..Default::default()
        };
    }
    RssUpcomingInfo {
        is_upcoming: true,
        is_live: None,
        is_premiere: premiere_state(),
        premiere_date_ms: scheduled_start_seconds(html).map(|seconds| seconds * 1000),
    }
}

/// The original's `/"key"\s*:\s*true/` test.
fn json_flag_is_true(html: &str, key: &str) -> bool {
    let needle = format!("\"{key}\"");
    let mut rest = html;
    while let Some(index) = rest.find(&needle) {
        let after = rest[index + needle.len()..].trim_start();
        if let Some(after) = after.strip_prefix(':') {
            if after.trim_start().starts_with("true") {
                return true;
            }
        }
        rest = &rest[index + needle.len()..];
    }
    false
}

/// The original's `/"scheduledStartTime"\s*:\s*"(\d+)"/` capture.
fn scheduled_start_seconds(html: &str) -> Option<i64> {
    let needle = "\"scheduledStartTime\"";
    let mut rest = html;
    while let Some(index) = rest.find(needle) {
        let after = rest[index + needle.len()..].trim_start();
        if let Some(after) = after.strip_prefix(':') {
            if let Some(quoted) = after.trim_start().strip_prefix('"') {
                let digits: String = quoted.chars().take_while(char::is_ascii_digit).collect();
                if !digits.is_empty() && quoted[digits.len()..].starts_with('"') {
                    return digits.parse().ok();
                }
            }
        }
        rest = &rest[index + needle.len()..];
    }
    None
}

/// A view count as `isRssUpcomingPremiereCandidate` (premiere.js,
/// re-exported here) receives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewCount<'a> {
    Text(&'a str),
    Number(f64),
    Missing,
}

/// Whether an RSS entry with this view count might be an upcoming
/// premiere: at most one view, with strings parsed as integers.
pub fn is_rss_upcoming_premiere_candidate(view_count: ViewCount) -> bool {
    let count = match view_count {
        ViewCount::Text(text) => parse_js_int(text).map(|n| n as f64),
        ViewCount::Number(number) => Some(number),
        ViewCount::Missing => None,
    };
    count.is_some_and(|count| count.is_finite() && count <= 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_dates_follow_upstream_order_with_named_zones() {
        // pubDate in CET beats a later updated; an unparseable
        // published falls through to pubDate.
        let feed = "<feed><author><name>C</name></author>\
            <entry><yt:videoId>a</yt:videoId><title>A</title>\
            <updated>2027-01-02T00:00:00Z</updated>\
            <pubDate>Wed, 30 Dec 2026 10:00:00 CET</pubDate></entry>\
            <entry><yt:videoId>b</yt:videoId><title>B</title>\
            <published>not a date</published>\
            <issued>2026-12-30T10:00:00+01:00</issued></entry></feed>";
        let parsed = parse_subscription_rss(feed, "UC").unwrap();
        assert_eq!(parsed.videos[0].published_ms, 1_798_621_200_000);
        assert_eq!(parsed.videos[1].published_ms, 1_798_621_200_000);
    }

    #[test]
    fn oversized_feeds_are_rejected_but_long_descriptions_are_not() {
        let deep = format!("<feed>{}</feed>", "<x>".repeat(64));
        assert_eq!(
            parse_subscription_rss(&deep, "UC"),
            Err(RssError::Malformed)
        );
        let entry = "<entry><yt:videoId>v</yt:videoId><title>T</title>\
                     <published>2026-01-01T00:00:00Z</published></entry>";
        let many = format!(
            "<feed><author><name>C</name></author>{}</feed>",
            entry.repeat(MAX_RSS_ENTRIES + 1)
        );
        assert_eq!(
            parse_subscription_rss(&many, "UC"),
            Err(RssError::Malformed)
        );
        let long_description = format!(
            "<feed><author><name>C</name></author><entry><yt:videoId>v</yt:videoId>\
             <title>T</title><published>2026-01-01T00:00:00Z</published>\
             <media:description>{}</media:description></entry></feed>",
            "x".repeat(1024 * 1024)
        );
        assert_eq!(
            parse_subscription_rss(&long_description, "UC")
                .unwrap()
                .videos
                .len(),
            1
        );
    }

    #[test]
    fn entity_decoding_stays_literal_where_it_should() {
        // Unknown and doubled entities stay literal, a known one
        // after them still decodes, and leading zeros in a
        // numeric reference keep working.
        let feed = "<feed><author><name>C</name></author><entry>\
            <yt:videoId>v</yt:videoId>\
            <title>&bogus; &amp; &#0000065; &&amp;</title>\
            <published>2026-01-01T00:00:00Z</published></entry></feed>";
        assert_eq!(
            parse_subscription_rss(feed, "UC").unwrap().videos[0].title,
            "&bogus; & A &&"
        );
        // A long ampersand run is rejected by the text cap, not
        // by rescanning for ';' once per '&'.
        let run = format!(
            "<feed><author><name>C</name></author><entry>\
             <yt:videoId>v</yt:videoId><title>{}</title>\
             <published>2026-01-01T00:00:00Z</published></entry></feed>",
            "&".repeat(100_000)
        );
        assert_eq!(parse_subscription_rss(&run, "UC"), Err(RssError::Malformed));
    }

    fn channel_feed(entries: &[(&str, &str, &str)]) -> String {
        let mut feed = String::from(
            "<feed xmlns=\"http://www.w3.org/2005/Atom\" \
             xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\">\
             <author><name>Channel</name></author>",
        );
        for (video_id, path, published) in entries {
            feed.push_str(&format!(
                "<entry><yt:videoId>{video_id}</yt:videoId><title>Upload</title>\
                 <link rel=\"alternate\" href=\"https://www.youtube.com/{path}{video_id}\"/>\
                 <published>{published}</published></entry>"
            ));
        }
        feed.push_str("</feed>");
        feed
    }

    #[test]
    fn parses_entries_and_marks_shorts_by_link() {
        // Fixture shape from subscription-upload-check.test.mjs.
        let feed = parse_subscription_rss(
            &channel_feed(&[
                ("newShort", "shorts/", "2026-01-11T00:00:00Z"),
                ("knownVideo", "watch?v=", "2026-01-09T23:30:00Z"),
            ]),
            "UC0",
        )
        .unwrap();
        assert_eq!(feed.name, "Channel");
        assert_eq!(feed.videos.len(), 2);
        assert!(feed.videos[0].is_short);
        assert!(!feed.videos[1].is_short);
        assert_eq!(feed.videos[0].author_id, "UC0");
        assert_eq!(feed.videos[0].author, "Channel");
        assert_eq!(feed.videos[0].type_, "video");
        assert_eq!(feed.videos[0].length_seconds, "0:00");
        assert!(feed.videos[0].is_rss);
        assert_eq!(feed.videos[0].view_count, None);
        // 2026-01-11T00:00:00Z and 2026-01-09T23:30:00Z.
        assert_eq!(feed.videos[0].published_ms, 1_768_089_600_000);
        assert_eq!(feed.videos[1].published_ms, 1_768_001_400_000);
    }

    #[test]
    fn non_feed_bodies_are_failures() {
        // From subscription-rss-parse-failure.test.mjs.
        let feed = "<feed xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\">\
            <author><name>Channel</name></author><entry><yt:videoId>video</yt:videoId>\
            <title>Video</title><published>2026-10-09T10:00:00Z</published></entry></feed>";
        assert_eq!(
            parse_subscription_rss(feed, "UCtest").unwrap().videos.len(),
            1
        );
        assert_eq!(
            parse_subscription_rss(
                "<!DOCTYPE html><html><body>Please verify</body></html>",
                "UCtest"
            ),
            Err(RssError::InvalidRoot)
        );
        assert_eq!(
            parse_subscription_rss("", "UCtest"),
            Err(RssError::InvalidFeed)
        );
    }

    #[test]
    fn entry_needs_video_id_title_and_published() {
        let wrap = |entry: &str| {
            format!("<feed><author><name>C</name></author><entry>{entry}</entry></feed>")
        };
        for entry in [
            "<title>T</title><published>2026-01-01T00:00:00Z</published>",
            "<yt:videoId>v</yt:videoId><published>2026-01-01T00:00:00Z</published>",
            "<yt:videoId>v</yt:videoId><title>T</title>",
            "<yt:videoId>v</yt:videoId><title>T</title><published>soon</published>",
            "<yt:videoId> </yt:videoId><title>T</title><published>2026-01-01T00:00:00Z</published>",
        ] {
            assert_eq!(
                parse_subscription_rss(&wrap(entry), "UC"),
                Err(RssError::InvalidEntry),
                "{entry}"
            );
        }
        // An empty title is still a string in the original.
        let ok = wrap(
            "<yt:videoId>v</yt:videoId><title></title>\
             <published>2026-01-01T00:00:00+01:00</published>",
        );
        let feed = parse_subscription_rss(&ok, "UC").unwrap();
        assert_eq!(feed.videos[0].title, "");
        assert_eq!(feed.videos[0].published_ms, 1_767_222_000_000);
    }

    #[test]
    fn statistics_views_and_entities_and_cdata() {
        let feed = parse_subscription_rss(
            "<feed><author><name>A &amp; B</name></author><entry>\
             <yt:videoId>v</yt:videoId><title><![CDATA[x < y]]></title>\
             <published>2026-01-01T00:00:00.500Z</published>\
             <media:community><media:statistics views=\"1234\"/></media:community>\
             </entry></feed>",
            "UC",
        )
        .unwrap();
        assert_eq!(feed.name, "A & B");
        assert_eq!(feed.videos[0].title, "x < y");
        assert_eq!(feed.videos[0].view_count, Some(1234));
        assert_eq!(feed.videos[0].published_ms % 1000, 500);
    }

    #[test]
    fn feed_without_author_name_is_invalid() {
        assert_eq!(
            parse_subscription_rss("<feed></feed>", "UC"),
            Err(RssError::InvalidFeed)
        );
        assert_eq!(
            parse_subscription_rss("<feed><author><name>C</name></author>", "UC"),
            Err(RssError::Malformed)
        );
    }

    #[test]
    fn upcoming_info_reads_watch_page_fields() {
        // Shape from subscription-rss-premiere-backend.test.mjs.
        let info = parse_rss_upcoming_info(
            "\"isUpcoming\":true,\"scheduledStartTime\":\"1800000000\"",
            || Some(true),
        );
        assert!(info.is_upcoming);
        assert_eq!(info.is_premiere, Some(true));
        assert_eq!(info.premiere_date_ms, Some(1_800_000_000_000));
        assert_eq!(info.is_live, None);

        let live = parse_rss_upcoming_info("\"isUpcoming\" : false, \"isLiveNow\" : true", || {
            panic!("premiere state must not run")
        });
        assert!(!live.is_upcoming);
        assert_eq!(live.is_live, Some(true));

        let plain = parse_rss_upcoming_info("{}", || None);
        assert_eq!(plain.is_live, Some(false));

        let no_date = parse_rss_upcoming_info("\"isUpcoming\":true", || None);
        assert_eq!(no_date.premiere_date_ms, None);
        assert_eq!(no_date.is_premiere, None);
    }

    #[test]
    fn premiere_candidate_view_counts() {
        assert!(is_rss_upcoming_premiere_candidate(ViewCount::Number(0.0)));
        assert!(is_rss_upcoming_premiere_candidate(ViewCount::Number(1.0)));
        assert!(!is_rss_upcoming_premiere_candidate(ViewCount::Number(2.0)));
        assert!(is_rss_upcoming_premiere_candidate(ViewCount::Text("1")));
        assert!(!is_rss_upcoming_premiere_candidate(ViewCount::Text("10")));
        assert!(!is_rss_upcoming_premiere_candidate(ViewCount::Text("")));
        assert!(!is_rss_upcoming_premiere_candidate(ViewCount::Missing));
        assert!(!is_rss_upcoming_premiere_candidate(ViewCount::Number(
            f64::NAN
        )));
    }
}
