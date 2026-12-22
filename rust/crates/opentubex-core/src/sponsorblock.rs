//! SponsorBlock and DeArrow requests, ported from
//! `src/renderer/helpers/sponsorblock.js`.
//!
//! Caller boundary: the caller owns `fetch`, the store (base URLs,
//! saved user IDs, the DeArrow cache), `crypto` (random values and
//! SHA-256 digests) and the promise caches. It passes digests,
//! random values and parsed responses; this module owns the ID
//! charset and length, hash prefixes, cache eviction, request URLs,
//! error-message choice, DeArrow branding selection and the
//! contribution-stats cleanup. A 404 from skip-segments, video
//! labels or branding means "none", not an error; a failed branding
//! lookup must not be cached, so the next lookup retries.

pub const ID_CHARSET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
pub const USER_ID_LENGTH: usize = 30;
/// Each label entry covers every video sharing a hash prefix.
pub const VIDEO_LABEL_CACHE_SIZE: usize = 256;
pub const VIDEO_HASH_CACHE_SIZE: usize = 1024;
pub const USER_HASH_CACHE_LIMIT: usize = 8;
pub const DE_ARROW_PREFIX_CACHE_SIZE: usize = 256;
/// Rounds of SHA-256 over the hex text for the public user hash.
pub const USER_HASH_ROUNDS: usize = 5000;

/// `generateSponsorBlockUserId`: the caller supplies the random
/// values (`crypto.getRandomValues`); each picks a charset character.
#[must_use]
pub fn user_id_from_random(random_values: &[u32]) -> String {
    let charset: Vec<char> = ID_CHARSET.chars().collect();
    random_values
        .iter()
        .take(USER_ID_LENGTH)
        .map(|value| charset[(*value as usize) % charset.len()])
        .collect()
}

/// The hash prefix SponsorBlock and DeArrow look videos up by: the
/// first two digest bytes as hex.
#[must_use]
pub fn hash_prefix(digest: &[u8]) -> String {
    use std::fmt::Write as _;
    digest.iter().take(2).fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Lowercase hex of a digest, the text the next user-hash round reads.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Whether inserting `key` evicts the oldest entry: the caches drop
/// their first key once they reach their size, before inserting.
/// The caller only asks for a key that is not already cached.
#[must_use]
pub fn cache_evicts_oldest(size: usize, capacity: usize) -> bool {
    size >= capacity
}

/// `validateSponsorBlockUserId`.
#[must_use]
pub fn validate_user_id(raw: &str) -> &str {
    raw.trim()
}

/// The user ID requests use: the imported one, else the generated one.
#[must_use]
pub fn existing_user_id<'a>(imported: &'a str, generated: &'a str) -> &'a str {
    let imported = validate_user_id(imported);
    if imported.is_empty() {
        generated
    } else {
        imported
    }
}

/// `encodeURIComponent`, for the JSON arrays in request URLs.
#[must_use]
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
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
            | b')' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn json_string_array(values: &[&str]) -> String {
    let items: Vec<String> = values
        .iter()
        .map(|value| {
            let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\"")
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[must_use]
pub fn skip_segments_url(
    base: &str,
    hash_prefix: &str,
    categories: &[&str],
    action_types: &[&str],
) -> String {
    format!(
        "{base}/api/skipSegments/{hash_prefix}?categories={}&actionTypes={}",
        encode_uri_component(&json_string_array(categories)),
        encode_uri_component(&json_string_array(action_types))
    )
}

#[must_use]
pub fn video_labels_url(base: &str, hash_prefix: &str) -> String {
    format!("{base}/api/videoLabels/{hash_prefix}")
}

#[must_use]
pub fn branding_url(base: &str, hash_prefix: &str) -> String {
    format!("{base}/api/branding/{hash_prefix}")
}

/// The cache key shared by the label and branding prefix caches.
#[must_use]
pub fn prefix_cache_key(base: &str, hash_prefix: &str) -> String {
    format!("{base}:{hash_prefix}")
}

/// The DeArrow thumbnail request. The video ID goes in unencoded,
/// as in the JavaScript; a 204 answer means no thumbnail.
#[must_use]
pub fn thumbnail_url(base: &str, video_id: &str, timestamp: Option<f64>) -> String {
    let mut url = format!("{base}/api/v1/getThumbnail?videoID={video_id}");
    if let Some(timestamp) = timestamp {
        url.push_str(&format!("&time={}", format_js_number(timestamp)));
    }
    url
}

/// JavaScript number-to-string for the values these URLs carry:
/// integers without a decimal point, others as Rust prints them.
#[must_use]
pub fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `URLSearchParams` encoding: alphanumerics and `*-._` stay, space
/// becomes `+`, the rest is percent-encoded.
#[must_use]
pub fn encode_search_param(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[must_use]
pub fn user_info_url(base: &str, public_user_id: &str) -> String {
    format!(
        "{base}/api/userInfo?publicUserID={}&values={}",
        encode_search_param(public_user_id),
        encode_search_param(&json_string_array(&[
            "segmentCount",
            "viewCount",
            "minutesSaved"
        ]))
    )
}

/// A vote is either a type (0, 1, 20) or a category name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vote<'a> {
    Type(i32),
    Category(&'a str),
}

#[must_use]
pub fn vote_url(base: &str, uuid: &str, video_id: &str, user_id: &str, vote: Vote<'_>) -> String {
    let vote_param = match vote {
        Vote::Type(kind) => format!("type={kind}"),
        Vote::Category(category) => format!("category={}", encode_search_param(category)),
    };
    format!(
        "{base}/api/voteOnSponsorTime?UUID={}&videoID={}&userID={}&{vote_param}",
        encode_search_param(uuid),
        encode_search_param(video_id),
        encode_search_param(user_id)
    )
}

/// `readSponsorBlockErrorMessage`'s choice. The caller parses the
/// body as HTML (no scripts run) and passes its title and whether
/// the body is a page (doctype, head or body elements, or html,
/// head, body or comment markup written in it). SponsorBlock's own
/// plain-text reasons stay as they are; a proxy's HTML page reduces
/// to its title or the status line. An empty body yields no
/// message, so callers can fall back to their own.
#[must_use]
pub fn error_message(
    body: &str,
    title: &str,
    is_page: bool,
    status: u16,
    status_text: &str,
) -> String {
    let body = body.trim();
    if body.is_empty() {
        return String::new();
    }
    if !title.is_empty() {
        return title.to_string();
    }
    if !is_page {
        return body.to_string();
    }
    format!("HTTP {status} {status_text}").trim().to_string()
}

/// Whether a response body carries page markup: html, head or body
/// tags, or a comment. Character references and a stray `<` alone
/// leave plain text as it is.
#[must_use]
pub fn body_has_page_markup(body: &str) -> bool {
    let lower = body.to_lowercase();
    if lower.contains("<!--") {
        return true;
    }
    ["html", "head", "body"].iter().any(|tag| {
        lower.match_indices(tag).any(|(index, _)| {
            let before = &lower[..index];
            let after = &lower[index + tag.len()..];
            (before.ends_with('<') || before.ends_with("</"))
                && after
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-')
        })
    })
}

/// One DeArrow title or thumbnail candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct BrandingCandidate {
    pub locked: bool,
    pub votes: f64,
}

/// A candidate is used when locked or not downvoted overall.
#[must_use]
pub fn branding_candidate_accepted(candidate: &BrandingCandidate) -> bool {
    candidate.locked || candidate.votes >= 0.0
}

/// Removes DeArrow formatting markers: a `>` before a non-space at
/// the start or after whitespace, then trims.
#[must_use]
pub fn clean_dearrow_title(title: &str) -> String {
    let chars: Vec<char> = title.chars().collect();
    let mut out = String::new();
    for (index, ch) in chars.iter().enumerate() {
        let marker = *ch == '>'
            && (index == 0 || chars[index - 1].is_whitespace())
            && chars
                .get(index + 1)
                .is_some_and(|next| !next.is_whitespace());
        if !marker {
            out.push(*ch);
        }
    }
    out.trim().to_string()
}

/// The DeArrow cache entry `loadDeArrowBranding` stores, also when
/// the video has no branding, so cards don't ask again.
#[derive(Debug, Clone, PartialEq)]
pub struct DeArrowCacheData {
    pub title: Option<String>,
    pub video_duration: Option<i64>,
    pub thumbnail_timestamp: Option<f64>,
}

/// Selects the branding to cache. `title` and `thumbnail` are the
/// first candidates with their text or timestamp; without an
/// accepted thumbnail, a known duration picks the random time.
#[must_use]
pub fn dearrow_cache_data(
    title: Option<(&str, &BrandingCandidate)>,
    thumbnail: Option<(f64, &BrandingCandidate)>,
    video_duration: Option<f64>,
    random_time: f64,
) -> DeArrowCacheData {
    let title = title
        .filter(|(_, candidate)| branding_candidate_accepted(candidate))
        .map(|(text, _)| clean_dearrow_title(text));
    let thumbnail_timestamp = match thumbnail {
        Some((timestamp, candidate)) if branding_candidate_accepted(candidate) => Some(timestamp),
        _ => video_duration.map(|duration| duration * random_time),
    };
    DeArrowCacheData {
        title,
        video_duration: video_duration
            .filter(|duration| *duration != 0.0)
            .map(|duration| duration.floor() as i64),
        thumbnail_timestamp,
    }
}

/// Contribution stats cleanup: each value reads as a finite,
/// non-negative number or 0.
#[must_use]
pub fn sanitize_stat(value: Option<f64>) -> f64 {
    match value {
        Some(value) if value.is_finite() && value >= 0.0 => value,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_hashes() {
        let random: Vec<u32> = (0..30).collect();
        assert_eq!(
            user_id_from_random(&random),
            "abcdefghijklmnopqrstuvwxyzABCD"
        );
        assert_eq!(user_id_from_random(&[62, 63]).len(), 2);
        assert_eq!(user_id_from_random(&[62]), "a");
        assert_eq!(hash_prefix(&[0xab, 0x0c, 0xff]), "ab0c");
        assert_eq!(hex_encode(&[0, 15, 255]), "000fff");
        assert_eq!(validate_user_id("  abc "), "abc");
        assert_eq!(existing_user_id("  ", "generated"), "generated");
        assert_eq!(existing_user_id(" imported ", "generated"), "imported");
        assert!(cache_evicts_oldest(256, VIDEO_LABEL_CACHE_SIZE));
        assert!(!cache_evicts_oldest(255, VIDEO_LABEL_CACHE_SIZE));
    }

    #[test]
    fn urls() {
        assert_eq!(
            skip_segments_url("https://sb.example", "ab12", &["sponsor", "intro"], &["skip"]),
            "https://sb.example/api/skipSegments/ab12?categories=%5B%22sponsor%22%2C%22intro%22%5D&actionTypes=%5B%22skip%22%5D"
        );
        assert_eq!(
            video_labels_url("https://sb.example", "ab12"),
            "https://sb.example/api/videoLabels/ab12"
        );
        assert_eq!(
            branding_url("https://sb.example", "ab12"),
            "https://sb.example/api/branding/ab12"
        );
        assert_eq!(
            prefix_cache_key("https://sb.example", "ab12"),
            "https://sb.example:ab12"
        );
        assert_eq!(
            thumbnail_url("https://thumb.example", "abc", Some(12.5)),
            "https://thumb.example/api/v1/getThumbnail?videoID=abc&time=12.5"
        );
        assert_eq!(
            thumbnail_url("https://thumb.example", "abc", None),
            "https://thumb.example/api/v1/getThumbnail?videoID=abc"
        );
        assert_eq!(
            vote_url("https://sb.example", "u u", "v", "user", Vote::Type(1)),
            "https://sb.example/api/voteOnSponsorTime?UUID=u+u&videoID=v&userID=user&type=1"
        );
        assert_eq!(
            vote_url("https://sb.example", "u", "v", "user", Vote::Category("sponsor")),
            "https://sb.example/api/voteOnSponsorTime?UUID=u&videoID=v&userID=user&category=sponsor"
        );
        assert!(
            user_info_url("https://sb.example", "hash").contains("values=%5B%22segmentCount%22")
        );
    }

    #[test]
    fn error_messages() {
        assert_eq!(error_message("  ", "", false, 500, "Error"), "");
        assert_eq!(
            error_message("Bad segment", "", false, 400, "Bad Request"),
            "Bad segment"
        );
        assert_eq!(
            error_message("<html>..", "Bad Gateway", true, 502, "Bad Gateway"),
            "Bad Gateway"
        );
        assert_eq!(
            error_message("<html>..", "", true, 502, "Bad Gateway"),
            "HTTP 502 Bad Gateway"
        );
        assert!(body_has_page_markup("<body>down</body>"));
        assert!(body_has_page_markup("<!-- note -->"));
        assert!(!body_has_page_markup("a < b &amp; c"));
        assert!(!body_has_page_markup("<header>not a page tag</header>"));
    }

    #[test]
    fn dearrow_branding() {
        assert_eq!(
            clean_dearrow_title(">Hello > world  >again"),
            "Hello > world  again"
        );
        let locked = BrandingCandidate {
            locked: true,
            votes: -5.0,
        };
        let downvoted = BrandingCandidate {
            locked: false,
            votes: -1.0,
        };
        let data = dearrow_cache_data(Some((">Title", &locked)), None, Some(95.7), 0.5);
        assert_eq!(data.title.as_deref(), Some("Title"));
        assert_eq!(data.video_duration, Some(95));
        assert!((data.thumbnail_timestamp.unwrap() - 47.85).abs() < 1e-9);

        let data = dearrow_cache_data(
            Some(("Title", &downvoted)),
            Some((3.0, &downvoted)),
            None,
            0.5,
        );
        assert_eq!(data.title, None);
        assert_eq!(data.thumbnail_timestamp, None);
        assert_eq!(data.video_duration, None);

        assert!((sanitize_stat(Some(3.0)) - 3.0).abs() < f64::EPSILON);
        assert!((sanitize_stat(Some(-1.0))).abs() < f64::EPSILON);
        assert!((sanitize_stat(None)).abs() < f64::EPSILON);
        assert!((sanitize_stat(Some(f64::NAN))).abs() < f64::EPSILON);
    }
}
