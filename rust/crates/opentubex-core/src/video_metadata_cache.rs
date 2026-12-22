//! Port of `src/main/videoMetadataCache.js`.
//!
//! Pure cache rules only: text and thumbnail normalization, revision
//! comparison, feed-title bookkeeping decisions, and thumbnail download
//! limits. Electron, the datastore, network fetches, IPC, settings, and the
//! serial queue stay with the caller.

pub const MAX_TITLE_LENGTH: usize = 10_000;
pub const MAX_DESCRIPTION_LENGTH: usize = 1_000_000;
pub const MAX_THUMBNAIL_DATA_URL_LENGTH: usize = 8_000_000;
pub const ORIGINAL_TITLE_LOOKUP_CONCURRENCY: usize = 4;
pub const CARD_TITLE_LIMIT: usize = 2000;
pub const MAX_THUMBNAIL_URL_LENGTH: usize = 20_000;
pub const FEED_TITLES_TYPE: &str = "feed-titles";
pub const VIDEO_FEED_FIELDS: [&str; 3] = ["videos", "liveStreams", "shorts"];
pub const MAX_VIDEO_METADATA_THUMBNAIL_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_VIDEO_METADATA_THUMBNAIL_REDIRECTS: usize = 3;
pub const VIDEO_METADATA_THUMBNAIL_MIME_TYPES: [&str; 5] = [
    "image/avif",
    "image/gif",
    "image/jpeg",
    "image/png",
    "image/webp",
];
pub const THUMBNAIL_FETCH_TIMEOUT_MS: u64 = 15_000;

/// A non-string value (here `None`) normalizes to the empty string; strings
/// are truncated to the maximum length.
pub fn normalize_text(value: Option<&str>, maximum_length: usize) -> String {
    value
        .map(|text| text.chars().take(maximum_length).collect())
        .unwrap_or_default()
}

/// Only inline image data URLs in the listed formats are kept.
pub fn normalize_thumbnail_data_url(value: Option<&str>) -> Option<&str> {
    let value = value?;
    if value.len() > MAX_THUMBNAIL_DATA_URL_LENGTH {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    let rest = ["avif", "gif", "jpeg", "png", "webp"]
        .iter()
        .find_map(|kind| lower.strip_prefix(&format!("data:image/{kind};base64,")))?;
    // The payload is base64 characters followed by optional padding, and the
    // source pattern requires at least one payload character.
    let payload_len = value.len() - rest.len();
    let payload = &value[payload_len..];
    let unpadded = payload.trim_end_matches('=');
    if unpadded.is_empty()
        || !unpadded
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
    {
        return None;
    }
    Some(value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub thumbnail_url: &'a str,
    pub thumbnail: Option<&'a str>,
    pub has_thumbnail_change: bool,
}

/// With bytes on both sides the bytes decide, so a replacement behind the
/// same URL still counts; otherwise the URLs are compared.
pub fn thumbnail_changed(previous: &Revision, current: &Revision) -> bool {
    match (previous.thumbnail, current.thumbnail) {
        (Some(before), Some(after)) => before != after,
        _ => previous.thumbnail_url != current.thumbnail_url,
    }
}

/// The changed fields, in the source's title, thumbnail, description order.
pub fn compare_revisions(previous: &Revision, current: &Revision) -> Vec<&'static str> {
    let mut changed = Vec::new();
    if previous.title != current.title {
        changed.push("title");
    }
    if thumbnail_changed(previous, current) {
        changed.push("thumbnail");
    }
    if previous.description != current.description {
        changed.push("description");
    }
    changed
}

/// The nearest revision at or before `index` that stored thumbnail bytes.
pub fn find_thumbnail_revision_index(has_thumbnail_change: &[bool], index: usize) -> Option<usize> {
    (0..=index)
        .rev()
        .find(|&i| has_thumbnail_change.get(i).copied().unwrap_or(false))
}

/// The thumbnail a revision shows: its own or the nearest earlier change's.
pub fn materialized_thumbnail<'a>(revisions: &[Revision<'a>], index: usize) -> Option<&'a str> {
    let flags: Vec<bool> = revisions.iter().map(|r| r.has_thumbnail_change).collect();
    find_thumbnail_revision_index(&flags, index).and_then(|i| revisions[i].thumbnail)
}

/// Link titles change with the linked pages, not the description, so a link
/// anchor with a link icon collapses to its URL.
pub fn without_link_titles(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<a href=\"") {
        let after = &rest[start + "<a href=\"".len()..];
        let Some(url_end) = after.find('"') else {
            break;
        };
        let url = &after[..url_end];
        let tail = &after[url_end..];
        let Some(icon) = tail.strip_prefix("\" data-link-icon=\"") else {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
            continue;
        };
        let icon_len = icon
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            .map(char::len_utf8)
            .sum::<usize>();
        let Some(close) = icon[icon_len..].strip_prefix("\">") else {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
            continue;
        };
        let Some(end) = close.find("</a>") else { break };
        if icon_len == 0 || close[..end].contains('<') {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
            continue;
        }
        out.push_str(&rest[..start]);
        out.push_str(url);
        rest = &close[end + "</a>".len()..];
    }
    out.push_str(rest);
    out
}

pub fn feed_titles_id(video_id: &str) -> String {
    format!("feed-titles:{video_id}")
}

/// A positive safe-integer observation time, never in the future; anything
/// else falls back to now.
pub fn observed_at(input: Option<i64>, now: i64) -> i64 {
    match input {
        Some(value) if value > 0 => value.min(now),
        _ => now,
    }
}

/// A temporary thumbnail failure must not look like a thumbnail edit: keep
/// the previous bytes when the URL is missing or unchanged.
pub fn thumbnail_with_fallback<'a>(
    thumbnail: Option<&'a str>,
    previous: Option<&Revision<'a>>,
    thumbnail_url: &str,
) -> Option<&'a str> {
    if thumbnail.is_none() {
        if let Some(previous) = previous {
            if thumbnail_url.is_empty() || thumbnail_url == previous.thumbnail_url {
                return previous.thumbnail;
            }
        }
    }
    thumbnail
}

/// Whether an older observation must not replace the latest revision.
pub fn observation_is_stale(cached_at: i64, last_observed_at: Option<i64>, current: i64) -> bool {
    cached_at.max(last_observed_at.unwrap_or(0)) > current
}

/// Feed titles other than the current ones are previous titles. The latest
/// feed title is what the feed shows now, not a previous title.
pub fn previous_feed_titles<'a>(
    feed_titles: &[&'a str],
    current_revision_title: &str,
) -> Vec<&'a str> {
    let latest = feed_titles.last().copied();
    feed_titles
        .iter()
        .copied()
        .filter(|title| *title != current_revision_title && Some(*title) != latest)
        .collect()
}

/// History exists only when a revision changed or a previous feed title is
/// left after dropping the current ones.
pub fn has_metadata_history(has_revision_change: bool, previous_feed_titles: &[&str]) -> bool {
    has_revision_change || !previous_feed_titles.is_empty()
}

/// A lookup in the same millisecond as a new original may have started
/// before it, so it counts as earlier.
pub fn is_lookup_current(original_changed_at: Option<i64>, looked_up_at: i64) -> bool {
    looked_up_at > original_changed_at.unwrap_or(0)
}

/// The feed a channel observation belongs to; unknown fields read as videos.
pub fn normalize_feed_field(field: &str) -> &str {
    if VIDEO_FEED_FIELDS.contains(&field) {
        field
    } else {
        "videos"
    }
}

/// Whether recording another card title evicts the oldest one.
pub fn card_titles_over_limit(size_after_insert: usize) -> bool {
    size_after_insert > CARD_TITLE_LIMIT
}

/// Only http(s) thumbnail URLs within the length limit are fetched.
pub fn thumbnail_url_fetchable(url: &str) -> bool {
    url.len() <= MAX_THUMBNAIL_URL_LENGTH
        && (url.starts_with("http://") || url.starts_with("https://"))
}

/// The bare MIME type of a content-type header, lowercased.
pub fn thumbnail_mime_type(content_type: Option<&str>) -> Option<String> {
    content_type.map(|value| {
        value
            .split(';')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    })
}

/// A thumbnail response is usable only when it succeeded, has an allowed
/// image type and a body, and does not declare more than the byte limit.
pub fn thumbnail_response_usable(
    ok: bool,
    mime_type: Option<&str>,
    content_length: Option<f64>,
    has_body: bool,
) -> bool {
    ok && has_body
        && mime_type.is_some_and(|mime| VIDEO_METADATA_THUMBNAIL_MIME_TYPES.contains(&mime))
        && content_length.is_none_or(|length| {
            !length.is_finite() || length <= MAX_VIDEO_METADATA_THUMBNAIL_BYTES as f64
        })
}

/// Redirect hops: follow while under the limit, refuse the hop past it, and
/// stop on a non-redirect status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectDecision {
    Follow,
    Refuse,
    Done,
}

pub fn redirect_decision(status: u16, redirect_count: usize) -> RedirectDecision {
    if !(300..400).contains(&status) {
        RedirectDecision::Done
    } else if redirect_count == MAX_VIDEO_METADATA_THUMBNAIL_REDIRECTS {
        RedirectDecision::Refuse
    } else {
        RedirectDecision::Follow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn revision<'a>(title: &'a str, thumb: Option<&'a str>, url: &'a str) -> Revision<'a> {
        Revision {
            title,
            description: "d",
            thumbnail_url: url,
            thumbnail: thumb,
            has_thumbnail_change: thumb.is_some(),
        }
    }

    #[test]
    fn text_and_thumbnail_normalization() {
        assert_eq!(normalize_text(None, 5), "");
        assert_eq!(normalize_text(Some("abcdef"), 3), "abc");
        assert_eq!(
            normalize_thumbnail_data_url(Some("data:image/png;base64,QUJD")),
            Some("data:image/png;base64,QUJD")
        );
        assert_eq!(
            normalize_thumbnail_data_url(Some("data:image/svg+xml;base64,QUJD")),
            None
        );
        assert_eq!(
            normalize_thumbnail_data_url(Some("data:image/png;base64,")),
            None
        );
        assert_eq!(
            normalize_thumbnail_data_url(Some("DATA:IMAGE/WEBP;BASE64,QUJD==")),
            Some("DATA:IMAGE/WEBP;BASE64,QUJD==")
        );
    }

    #[test]
    fn revision_changes_use_bytes_before_urls() {
        let before = revision("a", Some("x"), "u");
        let same_url_new_bytes = revision("a", Some("y"), "u");
        assert_eq!(
            compare_revisions(&before, &same_url_new_bytes),
            ["thumbnail"]
        );
        let no_bytes = revision("b", None, "u");
        assert_eq!(compare_revisions(&before, &no_bytes), ["title"]);
        let other_url = revision("a", None, "v");
        assert_eq!(compare_revisions(&before, &other_url), ["thumbnail"]);
    }

    #[test]
    fn thumbnail_inheritance_and_link_titles() {
        let revisions = vec![
            revision("a", Some("img"), "u"),
            Revision {
                has_thumbnail_change: false,
                ..revision("b", None, "u")
            },
        ];
        assert_eq!(materialized_thumbnail(&revisions, 1), Some("img"));
        assert_eq!(find_thumbnail_revision_index(&[false, false], 1), None);
        assert_eq!(
            without_link_titles("see <a href=\"https://x.test\" data-link-icon=\"a1\">Title</a>!"),
            "see https://x.test!"
        );
        assert_eq!(
            without_link_titles("<a href=\"https://x.test\">Title</a>"),
            "<a href=\"https://x.test\">Title</a>"
        );
    }

    #[test]
    fn times_fallbacks_and_feed_titles() {
        assert_eq!(observed_at(Some(50), 100), 50);
        assert_eq!(observed_at(Some(150), 100), 100);
        assert_eq!(observed_at(Some(0), 100), 100);
        assert_eq!(feed_titles_id("abc"), "feed-titles:abc");
        let previous = revision("a", Some("img"), "u");
        assert_eq!(
            thumbnail_with_fallback(None, Some(&previous), "u"),
            Some("img")
        );
        assert_eq!(thumbnail_with_fallback(None, Some(&previous), "v"), None);
        assert!(observation_is_stale(10, Some(20), 15));
        assert!(!observation_is_stale(10, None, 10));
        assert_eq!(previous_feed_titles(&["old", "now"], "now"), ["old"]);
        assert!(has_metadata_history(false, &["old"]));
        assert!(!has_metadata_history(false, &[]));
    }

    #[test]
    fn lookup_feed_and_download_limits() {
        assert!(is_lookup_current(Some(10), 11));
        assert!(!is_lookup_current(Some(10), 10));
        assert_eq!(normalize_feed_field("shorts"), "shorts");
        assert_eq!(normalize_feed_field("bogus"), "videos");
        assert!(card_titles_over_limit(CARD_TITLE_LIMIT + 1));
        assert!(thumbnail_url_fetchable("https://x.test/a.jpg"));
        assert!(!thumbnail_url_fetchable("file:///etc/passwd"));
        assert_eq!(
            thumbnail_mime_type(Some("Image/PNG; charset=binary")).as_deref(),
            Some("image/png")
        );
        assert!(thumbnail_response_usable(
            true,
            Some("image/png"),
            Some(10.0),
            true
        ));
        assert!(!thumbnail_response_usable(
            true,
            Some("text/html"),
            None,
            true
        ));
        assert!(!thumbnail_response_usable(
            true,
            Some("image/png"),
            Some((MAX_VIDEO_METADATA_THUMBNAIL_BYTES + 1) as f64),
            true
        ));
        assert_eq!(redirect_decision(302, 0), RedirectDecision::Follow);
        assert_eq!(
            redirect_decision(302, MAX_VIDEO_METADATA_THUMBNAIL_REDIRECTS),
            RedirectDecision::Refuse
        );
        assert_eq!(redirect_decision(200, 0), RedirectDecision::Done);
    }
}
