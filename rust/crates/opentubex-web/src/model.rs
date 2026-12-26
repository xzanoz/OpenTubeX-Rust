//! Plain view models shared by screens, shaped like the renderer
//! objects the Vue components consume.

use serde_json::Value;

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
}

impl VideoItem {
    /// Reads the fields list screens use from an API/storage document,
    /// tolerating the string/number mixes the JavaScript produces.
    pub fn from_value(doc: &Value) -> Self {
        // First present alias wins; numbers/booleans rendered as text
        // and numeric/boolean strings read back, as JS would coerce.
        let text = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| match doc.get(key) {
                    Some(Value::String(value)) if !value.is_empty() => Some(value.clone()),
                    Some(Value::Number(value)) => Some(value.to_string()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let number = |keys: &[&str]| {
            keys.iter().find_map(|key| {
                doc.get(key).and_then(|value| match value {
                    Value::Number(_) => value
                        .as_i64()
                        .or_else(|| value.as_f64().filter(|n| n.is_finite()).map(|n| n as i64)),
                    Value::String(raw) => {
                        let cleaned: String = raw
                            .trim()
                            .chars()
                            .filter(|c| !matches!(c, ',' | '_' | ' '))
                            .collect();
                        cleaned.parse::<i64>().ok().or_else(|| {
                            cleaned
                                .parse::<f64>()
                                .ok()
                                .filter(|n| n.is_finite())
                                .map(|n| n as i64)
                        })
                    }
                    _ => None,
                })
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
            number(keys)
                .filter(|n| *n > 0)
                .map(|n| if n < 10_000_000_000 { n * 1000 } else { n })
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
        let view_count = number(&["viewCount", "views"])
            .filter(|n| *n >= 0)
            .or_else(|| {
                let raw = text(&["viewCountText", "viewsText"]);
                if raw.trim().eq_ignore_ascii_case("no views") {
                    Some(0)
                } else {
                    opentubex_core::local_lockup_video::parse_compact_count(&raw)
                        .filter(|n| *n >= 0)
                }
            });
        let length_seconds = number(&["lengthSeconds", "duration"])
            .filter(|n| *n > 0)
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
            video_id: text(&["videoId", "id"]),
            title: text(&["title"]),
            author: text(&["author", "authorName", "channelName"]),
            author_id: text(&["authorId", "channelId"]),
            length_seconds,
            view_count,
            published_ms,
            published_text: text(&["publishedText", "publishedTimeText"]),
            thumbnail_url: widest_image(doc, "videoThumbnails")
                .unwrap_or_else(|| image(&["thumbnailUrl", "thumbnail"])),
            author_thumbnail_url: widest_image(doc, "authorThumbnails")
                .unwrap_or_else(|| image(&["authorThumbnailUrl"])),
            is_live: flag(&["liveNow", "isLive"]),
            is_upcoming,
            is_short: flag(&["isShort"])
                || doc.get("type").and_then(Value::as_str) == Some("shortVideo"),
        }
    }
}

/// `"3:33"` / `"1:02:03"` to seconds; anything else is not a
/// duration (a plain number already went through `number`).
fn duration_text(raw: &str) -> Option<i64> {
    let mut parts = raw.trim().split(':').peekable();
    if parts.peek().is_none() || !raw.contains(':') {
        return None;
    }
    let mut seconds = 0i64;
    for part in parts {
        seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    Some(seconds)
}

/// The widest usable entry's URL from a `[{url, width, height}]`
/// array: an unusable widest entry does not shadow a smaller
/// usable one.
fn widest_image(doc: &Value, key: &str) -> Option<String> {
    doc.get(key)?
        .as_array()?
        .iter()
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
/// whitespace/control/backslash are rejected, surrounding
/// whitespace trimmed.
pub(crate) fn gated_image_url(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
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
