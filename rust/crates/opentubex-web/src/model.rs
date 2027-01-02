//! Plain view models shared by screens, shaped like the renderer
//! objects the Vue components consume.

use serde_json::Value;

/// Past the JS safe-integer range a document number is not a
/// count, duration, or timestamp this build can name.
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// One video as list screens show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoItem {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub length_seconds: i64,
    pub view_count: Option<i64>,
    pub published_ms: Option<i64>,
    /// Relative text (`publishedText`, "3 days ago") when the
    /// document carries no usable timestamp; screens show it
    /// as-is instead of a date derived from a guessed "now".
    pub published_text: String,
    /// Widest `videoThumbnails` entry, or `thumbnailUrl` /
    /// `thumbnail` when the document already flattened it.
    pub thumbnail_url: String,
    /// Widest `authorThumbnails` entry, or `authorThumbnailUrl`.
    pub author_thumbnail_url: String,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub is_short: bool,
    /// Members-only video (`isMembersOnly`); the Home
    /// recommendations filter hides these unless the channel
    /// opted in via `showMembersOnly`.
    pub is_members_only: bool,
}

impl VideoItem {
    /// Reads the fields list screens use from an API/storage document,
    /// tolerating the string/number mixes the JavaScript produces.
    pub fn from_value(doc: &Value) -> Self {
        // First usable alias wins; numbers rendered as text and
        // numeric/boolean strings read back, as JS would coerce.
        // Display text is cleaned and capped like the external
        // screens' fields, so a hostile document cannot mount a
        // huge text node or disguise a title/author with control
        // or bidi-override characters; an alias that cleans to
        // nothing falls through to the next one.
        let display = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| {
                    match doc.get(key) {
                        Some(Value::String(value)) => Some(clean_display(value, 500)),
                        Some(Value::Number(value)) => Some(clean_display(&value.to_string(), 500)),
                        _ => None,
                    }
                    .filter(|value| !value.is_empty())
                })
                .unwrap_or_default()
        };
        // An id over the external screens' 512-char cap, or
        // carrying control/bidi characters, is no id: dropped
        // whole rather than truncated into a different record's
        // id, so no giant id reaches a hash route, a dedupe key,
        // or a group key. The next alias still gets its chance.
        let id = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| match doc.get(key) {
                    Some(Value::String(value)) => {
                        let value = value.trim();
                        (!value.is_empty()
                            && value.chars().take(513).count() <= 512
                            && !value.chars().any(|c| c.is_control() || is_hidden_format(c)))
                        .then(|| value.to_owned())
                    }
                    Some(Value::Number(value)) => Some(value.to_string()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        // Count/duration text ("1.2M views", "1:02:03") is short;
        // a longer string is not one, and cloning/scanning it
        // only amplifies a hostile document.
        let text = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| match doc.get(key) {
                    Some(Value::String(value)) if !value.is_empty() && value.len() <= 128 => {
                        Some(value.clone())
                    }
                    Some(Value::Number(value)) => Some(value.to_string()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        // Casting a value past the safe-integer range would
        // saturate to `i64::MAX` and render as a real count,
        // duration, or date, as `count` in `external` already
        // refuses; a numeric string far longer than any real
        // number is refused the same way instead of being
        // cleaned and parsed whole. `keep` runs per alias, so
        // an unusable first alias (absurd, negative sentinel)
        // does not shadow a usable later one.
        let number = |keys: &[&str], keep: fn(i64) -> bool| {
            keys.iter().find_map(|key| {
                doc.get(key)
                    .and_then(|value| match value {
                        Value::Number(_) => value.as_i64().or_else(|| {
                            value
                                .as_f64()
                                .filter(|n| n.is_finite() && n.abs() <= MAX_SAFE_INTEGER as f64)
                                .map(|n| n as i64)
                        }),
                        Value::String(raw) if raw.trim().len() <= 64 => {
                            let cleaned: String = raw
                                .trim()
                                .chars()
                                .filter(|c| !matches!(c, ',' | '_' | ' '))
                                .collect();
                            cleaned.parse::<i64>().ok().or_else(|| {
                                cleaned
                                    .parse::<f64>()
                                    .ok()
                                    .filter(|n| n.is_finite() && n.abs() <= MAX_SAFE_INTEGER as f64)
                                    .map(|n| n as i64)
                            })
                        }
                        _ => None,
                    })
                    .filter(|n| n.abs() <= MAX_SAFE_INTEGER && keep(*n))
            })
        };
        let flag = |keys: &[&str]| {
            keys.iter().any(|key| match doc.get(key) {
                Some(Value::Bool(value)) => *value,
                Some(Value::String(value)) => value.eq_ignore_ascii_case("true"),
                Some(Value::Number(value)) => value.as_i64() == Some(1),
                _ => false,
            })
        };
        // Raw Invidious `published`/`premiereTimestamp` are epoch
        // seconds; the JS feed parser multiplies them by 1000
        // (`setPublishedTimestamp`), while stored/local documents
        // already carry milliseconds. Magnitude tells them apart:
        // seconds stay below 1e10 until 2286, milliseconds passed
        // it in 1970.
        let epoch_ms = |keys: &[&str]| {
            number(keys, |n| n > 0).map(|n| if n < 10_000_000_000 { n * 1000 } else { n })
        };
        let is_upcoming = flag(&["isUpcoming", "premiere", "isPremiere"]);
        // An upcoming premiere's date is its scheduled start, not
        // the announcement time Invidious reports as `published`.
        let published_ms = if is_upcoming {
            epoch_ms(&["premiereTimestamp", "premiereDate"])
                .or_else(|| epoch_ms(&["published", "publishedMs"]))
        } else {
            epoch_ms(&["published", "publishedMs"])
        };
        // Text-only counts/durations (Innertube rows, Shorts
        // lockups) parse like the JS `parseViewCountText`:
        // compact suffixes scale, "No views" is zero.
        let view_count = number(&["viewCount", "views"], |n| n >= 0).or_else(|| {
            let raw = text(&["viewCountText", "viewsText"]);
            if raw.trim().eq_ignore_ascii_case("no views") {
                Some(0)
            } else {
                // The compact parser saturates absurd digit runs
                // to `i64::MAX`; that is not a view count.
                opentubex_core::local_lockup_video::parse_compact_count(&raw)
                    .filter(|n| (0..=MAX_SAFE_INTEGER).contains(n))
            }
        });
        let length_seconds = number(&["lengthSeconds", "duration"], |n| n > 0)
            .or_else(|| duration_text(&text(&["lengthText", "durationText", "duration"])))
            .unwrap_or(0)
            .max(0);
        // Thumbnails are gated at parse time like the card's
        // `image_src`, so an unusable URL falls through to the
        // next alias instead of being stored and only rejected
        // at render, where no fallback alias remains.
        let image = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| match doc.get(key) {
                    Some(Value::String(value)) => gated_image_url(value),
                    Some(Value::Number(value)) => gated_image_url(&value.to_string()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        Self {
            video_id: id(&["videoId", "id"]),
            title: display(&["title"]),
            author: display(&["author", "authorName", "channelName"]),
            author_id: id(&["authorId", "channelId"]),
            length_seconds,
            view_count,
            published_ms,
            published_text: display(&["publishedText", "publishedTimeText"]),
            thumbnail_url: widest_image(doc, "videoThumbnails")
                .unwrap_or_else(|| image(&["thumbnailUrl", "thumbnail"])),
            author_thumbnail_url: widest_image(doc, "authorThumbnails")
                .unwrap_or_else(|| image(&["authorThumbnailUrl"])),
            is_live: flag(&["liveNow", "isLive"]),
            is_upcoming,
            is_short: flag(&["isShort"])
                || doc.get("type").and_then(Value::as_str) == Some("shortVideo"),
            is_members_only: flag(&["isMembersOnly", "membersOnly"])
                || doc
                    .get("badgeStyles")
                    .and_then(Value::as_array)
                    .is_some_and(|styles| {
                        let styles: Vec<Option<String>> = styles
                            .iter()
                            .take(16)
                            .map(|style| style.as_str().map(str::to_owned))
                            .collect();
                        opentubex_core::members_only_visibility::is_members_only_badge(&styles)
                    }),
        }
    }
}

/// Bidi and invisible format characters that can disguise the
/// text around them, as `is_hidden_format` in the screens.
fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// Untrusted display text, bounded, as `clean_display` in
/// `external`/`library`: control and bidi-override characters
/// drop, the length caps at `max` chars.
fn clean_display(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format(*c))
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `"3:33"` / `"1:02:03"` to seconds; anything else is not a
/// duration (a plain number already went through `number`).
/// Parts are plain digits: a signed part (`"1:-30"`) is not a
/// clock reading, and the total stays in the safe range.
fn duration_text(raw: &str) -> Option<i64> {
    if !raw.contains(':') {
        return None;
    }
    let mut seconds = 0i64;
    for part in raw.trim().split(':') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    (seconds <= MAX_SAFE_INTEGER).then_some(seconds)
}

/// The widest usable entry's URL from a `[{url, width, height}]`
/// array: an unusable widest entry does not shadow a smaller
/// usable one. The scan caps at 100 entries, like the post
/// card's image scan in `extra`: renderers send a handful of
/// variants, the rest is hostile bulk.
fn widest_image(doc: &Value, key: &str) -> Option<String> {
    doc.get(key)?
        .as_array()?
        .iter()
        .take(100)
        .filter_map(|image| {
            let url = gated_image_url(image.get("url")?.as_str()?)?;
            let width = image.get("width").and_then(Value::as_f64).unwrap_or(0.0);
            Some((width, url))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, url)| url)
}

/// An image URL from a document, safe to put in `src`, or `None`:
/// the card's `image_src` gate, applied where documents are
/// parsed. http(s), protocol-relative and relative URLs, plus
/// inline `data:image/`; other schemes (`javascript:`, `file:`,
/// `blob:`), credentialed authorities, and raw
/// whitespace/control/bidi/backslash are rejected, surrounding
/// whitespace trimmed. Over 8192 bytes (the library screens'
/// image cap) the URL is unusable, so a document cannot mount
/// a megabyte `data:` URL as a thumbnail.
pub(crate) fn gated_image_url(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty()
        || url.len() > 8192
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || is_hidden_format(c) || c == '\\')
    {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("data:image/") {
        return Some(url.to_owned());
    }
    let authority = ["https://", "http://", "//"]
        .iter()
        .find_map(|prefix| lower.strip_prefix(prefix).map(|_| &url[prefix.len()..]))
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default());
    match authority {
        // Absolute or protocol-relative: needs a real,
        // credential-free authority, like `external_media_href`.
        Some(authority) => {
            (!authority.is_empty() && !authority.contains('@')).then(|| url.to_owned())
        }
        // Relative unless it carries some other scheme: a colon
        // before any `/`, `?` or `#` is a scheme, not a path.
        None => {
            let scheme_end = url.find(':');
            let path_end = url.find(['/', '?', '#']);
            match (scheme_end, path_end) {
                (Some(colon), Some(end)) if colon > end => Some(url.to_owned()),
                (None, _) => Some(url.to_owned()),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tolerates_js_type_mixes_and_aliases() {
        let item = VideoItem::from_value(&json!({
            "id": "v1", "title": 42, "channelName": "Chan", "channelId": "UC1",
            "lengthSeconds": "600.0", "viewCount": "1,234", "published": "1700000000000",
            "liveNow": "true", "isUpcoming": 1, "isShort": false
        }));
        assert_eq!(item.video_id, "v1");
        assert_eq!(item.title, "42");
        assert_eq!(item.author, "Chan");
        assert_eq!(item.author_id, "UC1");
        assert_eq!(item.length_seconds, 600);
        assert_eq!(item.view_count, Some(1234));
        assert_eq!(item.published_ms, Some(1_700_000_000_000));
        assert!(item.is_live && item.is_upcoming && !item.is_short);
        assert!(!item.is_members_only);
        assert!(VideoItem::from_value(&json!({"isMembersOnly": true})).is_members_only);
        assert!(
            VideoItem::from_value(&json!({
                "badgeStyles": ["BADGE_STYLE_TYPE_MEMBERS_ONLY"]
            }))
            .is_members_only
        );
    }

    #[test]
    fn invidious_seconds_and_text_fields_match_js_parsers() {
        // Raw Invidious: `published` is epoch seconds, the JS
        // parser scales it to milliseconds before screens read it.
        let item = VideoItem::from_value(&json!({
            "videoId": "v3", "published": 1_700_000_000,
            "publishedText": "3 years ago",
            "videoThumbnails": [
                {"url": "small.jpg", "width": 120},
                {"url": "big.jpg", "width": 1280}
            ],
            "authorThumbnails": [{"url": "avatar.jpg", "width": 48}]
        }));
        assert_eq!(item.published_ms, Some(1_700_000_000_000));
        assert_eq!(item.published_text, "3 years ago");
        assert_eq!(item.thumbnail_url, "big.jpg");
        assert_eq!(item.author_thumbnail_url, "avatar.jpg");

        // Upcoming: the premiere start wins over `published`.
        let item = VideoItem::from_value(&json!({
            "videoId": "v4", "published": 1_700_000_000,
            "isUpcoming": true, "premiereTimestamp": 1_800_000_000
        }));
        assert!(item.is_upcoming);
        assert_eq!(item.published_ms, Some(1_800_000_000_000));

        // Text-only rows: compact views and clock durations.
        let item = VideoItem::from_value(&json!({
            "videoId": "v5", "type": "shortVideo",
            "viewCountText": "1.2M views", "lengthText": "1:02:03"
        }));
        assert_eq!(item.view_count, Some(1_200_000));
        assert_eq!(item.length_seconds, 3723);
        assert!(item.is_short);
        let item = VideoItem::from_value(&json!({
            "videoId": "v6", "viewCountText": "No views"
        }));
        assert_eq!(item.view_count, Some(0));
    }

    #[test]
    fn thumbnail_urls_are_gated_with_alias_fallback() {
        // The widest entry is unusable, so the smaller usable
        // one wins; padded URLs are stored trimmed.
        let item = VideoItem::from_value(&json!({
            "videoId": "v7",
            "videoThumbnails": [
                {"url": "javascript:alert(1)", "width": 1280},
                {"url": " https://example.test/small.jpg ", "width": 120}
            ],
            "authorThumbnails": [
                {"url": "https://user:pw@example.test/avatar.jpg", "width": 96},
                {"url": "//example.test/avatar.jpg", "width": 48}
            ]
        }));
        assert_eq!(item.thumbnail_url, "https://example.test/small.jpg");
        assert_eq!(item.author_thumbnail_url, "//example.test/avatar.jpg");

        // Flattened aliases fall through the same way, and a
        // document with only unusable URLs stores none.
        let item = VideoItem::from_value(&json!({
            "videoId": "v8",
            "thumbnailUrl": "file:///etc/passwd",
            "thumbnail": "https://example.test/thumb.jpg",
            "authorThumbnailUrl": "  "
        }));
        assert_eq!(item.thumbnail_url, "https://example.test/thumb.jpg");
        assert_eq!(item.author_thumbnail_url, "");
        let item = VideoItem::from_value(&json!({
            "videoId": "v9",
            "videoThumbnails": [{"url": "https:///thumb.jpg", "width": 1280}],
            "thumbnailUrl": "data:text/html,<script>1</script>"
        }));
        assert_eq!(item.thumbnail_url, "");
    }

    #[test]
    fn hostile_fields_are_cleaned_capped_and_fall_through() {
        // Display text drops control/bidi characters and caps;
        // an author that cleans to nothing yields to its alias.
        let item = VideoItem::from_value(&json!({
            "videoId": " v10 ",
            "title": format!("a\u{202e}b\n{}", "x".repeat(600)),
            "author": "\u{202e}\u{1}",
            "authorName": "Chan",
            "authorId": "UC\u{202e}1",
            "channelId": "UC2",
            "publishedText": "3\u{2066} days ago"
        }));
        assert_eq!(item.video_id, "v10");
        assert_eq!(item.title.chars().count(), 500);
        assert!(item.title.starts_with("ab"));
        assert_eq!(item.author, "Chan");
        assert_eq!(item.author_id, "UC2");
        assert_eq!(item.published_text, "3 days ago");

        // An over-cap id drops whole and yields to its alias;
        // absurd numbers do the same instead of saturating.
        let item = VideoItem::from_value(&json!({
            "videoId": "v".repeat(513),
            "id": "v11",
            "viewCount": 1e30,
            "views": 5,
            "lengthSeconds": "9".repeat(65),
            "duration": 60,
            "published": i64::MAX,
            "publishedMs": 1_700_000_000_000i64
        }));
        assert_eq!(item.video_id, "v11");
        assert_eq!(item.view_count, Some(5));
        assert_eq!(item.length_seconds, 60);
        assert_eq!(item.published_ms, Some(1_700_000_000_000));

        // Absurd text counts/durations are absent, not saturated
        // or sign-folded.
        let item = VideoItem::from_value(&json!({
            "videoId": "v12",
            "viewCountText": format!("{}B views", "9".repeat(40)),
            "lengthText": "1:-30"
        }));
        assert_eq!(item.view_count, None);
        assert_eq!(item.length_seconds, 0);

        // A megabyte data: thumbnail and a bidi URL are unusable
        // and fall through; the thumbnail scan stops at 100
        // entries, so bulk past it cannot shadow the flat alias.
        let mut thumbs: Vec<Value> = (0..100)
            .map(|_| json!({"url": "javascript:alert(1)", "width": 1280}))
            .collect();
        thumbs.push(json!({"url": "https://example.test/late.jpg", "width": 1280}));
        let item = VideoItem::from_value(&json!({
            "videoId": "v13",
            "videoThumbnails": thumbs,
            "thumbnailUrl": format!("data:image/png;base64,{}", "A".repeat(9000)),
            "thumbnail": "https://example.test/thumb.jpg",
            "authorThumbnailUrl": "https://example.test/\u{202e}avatar.jpg"
        }));
        assert_eq!(item.thumbnail_url, "https://example.test/thumb.jpg");
        assert_eq!(item.author_thumbnail_url, "");
    }

    #[test]
    fn nonsense_values_become_absent_not_negative() {
        let item = VideoItem::from_value(&json!({
            "videoId": "v2", "lengthSeconds": -5, "viewCount": -1,
            "published": 0, "liveNow": "yes"
        }));
        assert_eq!(item.length_seconds, 0);
        assert_eq!(item.view_count, None);
        assert_eq!(item.published_ms, None);
        assert!(!item.is_live);
        assert_eq!(VideoItem::from_value(&Value::Null), VideoItem::default());
    }
}
