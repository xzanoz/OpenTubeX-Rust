//! Pure parts of `src/platforms/bilibili.js`.
//!
//! Caller boundary: fetching, request signing, and JSON decoding stay with
//! the caller, which passes already-extracted fields (`None` for a missing
//! or non-string/non-number JS value, as noted per function). The small
//! `text`/`count`/`unixTimestamp`/`httpsUrl`/`decodeEntities` helpers from
//! `src/platforms/normalize.js` are inlined so this file stands alone.

pub const PLATFORM: &str = "bilibili";
pub const APP_API_URL: &str = "https://app.bilibili.com";
pub const WEB_API_URL: &str = "https://api.bilibili.com";
pub const LIVE_API_URL: &str = "https://api.live.bilibili.com";
pub const WEB_URL: &str = "https://www.bilibili.com";
pub const SPACE_URL: &str = "https://space.bilibili.com";
pub const LIVE_URL: &str = "https://live.bilibili.com";
pub const PAGE_SIZE: u32 = 20;
pub const SEASON_PAGE_SIZE: u32 = 50;
pub const SEASON_CACHE_SIZE: usize = 4;
pub const SEASON_CACHE_MS: f64 = 10.0 * 60_000.0;
pub const LIVE_STATUS_BATCH: usize = 50;
pub const FEED_CONCURRENCY: usize = 4;
pub const RISK_CONTROL_ATTEMPTS: u32 = 3;
pub const THUMBNAIL_SIZE: &str = "@480w_270h_1c.webp";
pub const AVATAR_SIZE: &str = "@176w_176h_1c.webp";

/// `text` from normalize.js: the trimmed string, or empty.
pub fn text(value: Option<&str>) -> &str {
    value.map_or("", str::trim)
}

/// `count` from normalize.js: a finite, non-negative number.
pub fn count(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

/// `unixTimestamp` from normalize.js: positive seconds to milliseconds.
pub fn unix_timestamp_ms(value: Option<f64>) -> Option<f64> {
    value
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v * 1000.0)
}

fn is_digit_id(value: &str, max_digits: usize) -> bool {
    // /^[1-9]\d{0,N-1}$/
    !value.is_empty()
        && value.len() <= max_digits
        && value.as_bytes()[0].is_ascii_digit()
        && value.as_bytes()[0] != b'0'
        && value.bytes().all(|b| b.is_ascii_digit())
}

/// `isMid`: /^[1-9]\d{0,19}$/
pub fn is_mid(value: &str) -> bool {
    is_digit_id(value, 20)
}

/// `mid` for a string field.
pub fn mid_from_str(value: Option<&str>) -> &str {
    match value {
        Some(id) if is_mid(id) => id,
        _ => "",
    }
}

/// `mid` for a numeric field: only safe integers stringify.
pub fn mid_from_number(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() && v.fract() == 0.0 && v.abs() <= 9_007_199_254_740_991.0 => {
            let id = format!("{}", v as i64);
            if is_mid(&id) {
                id
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

/// /^BV1[1-9A-HJ-NP-Za-km-z]{9}$/
pub fn is_bvid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 12
        && &bytes[..3] == b"BV1"
        && bytes[3..].iter().all(|&b| {
            b.is_ascii_digit() && b != b'0'
                || (b'A'..=b'H').contains(&b)
                || (b'J'..=b'N').contains(&b)
                || (b'P'..=b'Z').contains(&b)
                || (b'a'..=b'k').contains(&b)
                || (b'm'..=b'z').contains(&b)
        })
}

/// AID_PATTERN, same shape as a mid.
pub fn is_aid(value: &str) -> bool {
    is_digit_id(value, 20)
}

/// PAGE_PATTERN: /^[1-9]\d{0,4}$/
pub fn is_page(value: &str) -> bool {
    is_digit_id(value, 5)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistKind {
    Season,
    Series,
}

impl PlaylistKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PlaylistKind::Season => "season",
            PlaylistKind::Series => "series",
        }
    }
}

/// PLAYLIST_ID_PATTERN: /^(season|series):([1-9]\d{0,19})$/
pub fn parse_playlist_id(value: &str) -> Option<(PlaylistKind, &str)> {
    let (kind, id) = value.split_once(':')?;
    let kind = match kind {
        "season" => PlaylistKind::Season,
        "series" => PlaylistKind::Series,
        _ => return None,
    };
    is_mid(id).then_some((kind, id))
}

fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[..=end];
        let body = &tail[1..end];
        let decoded = decode_entity_body(body);
        match decoded {
            Some(ch) => out.push(ch),
            None => {
                // Not a reference the JS regex matches, or an unknown name:
                // it stays as it is, and scanning continues after the '&'
                // only when the regex would not have consumed it. The regex
                // consumes a well-formed but unknown name, so mirror that.
                if is_entity_shape(body) {
                    out.push_str(entity);
                    rest = &tail[end + 1..];
                    continue;
                }
                out.push('&');
                rest = &tail[1..];
                continue;
            }
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn is_entity_shape(body: &str) -> bool {
    // (?:#(\d{1,7})|#x([\da-f]{1,6})|([a-z]{2,6})) with the i flag.
    if let Some(digits) = body.strip_prefix('#') {
        if let Some(hex) = digits.strip_prefix(['x', 'X']) {
            return !hex.is_empty() && hex.len() <= 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
        }
        return !digits.is_empty()
            && digits.len() <= 7
            && digits.bytes().all(|b| b.is_ascii_digit());
    }
    (2..=6).contains(&body.len()) && body.bytes().all(|b| b.is_ascii_alphabetic())
}

fn decode_entity_body(body: &str) -> Option<char> {
    if !is_entity_shape(body) {
        return None;
    }
    if let Some(digits) = body.strip_prefix('#') {
        let code = if let Some(hex) = digits.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            digits.parse::<u32>().ok()?
        };
        // code > 0 && code <= 0x10ffff && not a surrogate
        return char::from_u32(code).filter(|_| code > 0);
    }
    // Named entities are case-sensitive in the JS table lookup.
    match body {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => None,
    }
}

fn strip_tags(value: &str) -> String {
    // removeAll with /<[^>]*>/g, repeated until stable.
    let mut content = value.to_string();
    loop {
        let mut out = String::with_capacity(content.len());
        let mut rest = content.as_str();
        let mut removed = false;
        while let Some(start) = rest.find('<') {
            match rest[start..].find('>') {
                Some(end) => {
                    out.push_str(&rest[..start]);
                    rest = &rest[start + end + 1..];
                    removed = true;
                }
                None => break,
            }
        }
        out.push_str(rest);
        if !removed || out == content {
            return out;
        }
        content = out;
    }
}

/// `plainText`: search markup stripped, entities decoded, trimmed.
pub fn plain_text(value: Option<&str>) -> String {
    decode_entities(&strip_tags(text(value))).trim().to_string()
}

/// Minimal `httpsUrl`: an https address without credentials, normalized the
/// way `URL.href` does for scheme/host case and a missing path. Addresses
/// with whitespace or control characters are rejected, as `new URL` throws
/// or encodes them; the caller passes response fields, which are clean.
fn https_url(value: &str) -> String {
    if value.is_empty()
        || value.bytes().any(|b| b <= b' ' || b == 0x7f)
        || !value.to_ascii_lowercase().starts_with("https://")
    {
        return String::new();
    }
    let after = &value["https://".len()..];
    let authority_end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let authority = &after[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return String::new();
    }
    let rest = &after[authority_end..];
    let rest = if rest.is_empty() || rest.starts_with(['?', '#']) {
        format!("/{rest}")
    } else {
        rest.to_string()
    };
    format!("https://{}{}", authority.to_ascii_lowercase(), rest)
}

/// `image`: protocol-relative or plain-http addresses become https, and
/// scalable Bilibili image hosts get the size suffix on the path.
pub fn image_url(value: Option<&str>, size: &str) -> String {
    let raw = text(value);
    let upgraded = if let Some(rest) = raw.strip_prefix("http://") {
        format!("https://{rest}")
    } else if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    };
    let url = https_url(&upgraded);
    if url.is_empty() || size.is_empty() {
        return url;
    }
    let after = &url["https://".len()..];
    let authority_end = after.find('/').unwrap_or(after.len());
    let hostname = after[..authority_end]
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    let path_and_rest = &after[authority_end..];
    let path_end = path_and_rest
        .find(['?', '#'])
        .unwrap_or(path_and_rest.len());
    let pathname = &path_and_rest[..path_end];
    let scalable = (hostname.ends_with(".hdslb.com") || hostname.ends_with(".biliimg.com"))
        && pathname.starts_with("/bfs/")
        && !pathname.contains('@');
    if !scalable {
        return url;
    }
    format!(
        "https://{}{}{}{}",
        &after[..authority_end],
        pathname,
        size,
        &path_and_rest[path_end..]
    )
}

/// `clockSeconds` for a numeric duration.
pub fn clock_seconds_number(value: Option<f64>) -> Option<f64> {
    count(value)
}

/// `clockSeconds` for a `1:02:03` style length.
pub fn clock_seconds_text(value: Option<&str>) -> Option<f64> {
    let parts: Vec<&str> = text(value).split(':').collect();
    if parts.len() > 3
        || !parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 3 && part.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return None;
    }
    Some(parts.iter().fold(0.0, |total, part| {
        total * 60.0 + part.parse::<f64>().unwrap_or(0.0)
    }))
}

pub fn channel_url(id: &str) -> String {
    format!("{SPACE_URL}/{id}")
}

/// `apiUrl`: base + path + `URLSearchParams` query (form encoding).
pub fn api_url(base: &str, path: &str, params: &[(&str, &str)]) -> String {
    let query: Vec<String> = params
        .iter()
        .map(|(key, value)| format!("{}={}", form_encode(key), form_encode(value)))
        .collect();
    format!("{base}{path}?{}", query.join("&"))
}

fn form_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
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

/// What `request` does with one API answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestOutcome {
    /// Risk control rejected it and attempts remain.
    Retry,
    /// Risk control rejected the last attempt.
    RiskControlError,
    /// No answer, or a not-found code: the data is null.
    NotFound,
    /// Any other non-zero code.
    CodeError(i64),
    /// Code 0: return the data (possibly null).
    Data,
}

pub fn request_outcome(status: u16, code: Option<i64>, attempt: u32) -> RequestOutcome {
    // A 412 answer is read as no answer at all, then treated as risk control.
    let rejected = status == 412;
    let code = if rejected { None } else { code };
    if rejected || matches!(code, Some(-352) | Some(-412)) {
        return if attempt < RISK_CONTROL_ATTEMPTS {
            RequestOutcome::Retry
        } else {
            RequestOutcome::RiskControlError
        };
    }
    match code {
        None => RequestOutcome::NotFound,
        Some(-404) | Some(147002) => RequestOutcome::NotFound,
        Some(0) => RequestOutcome::Data,
        Some(other) => RequestOutcome::CodeError(other),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoItem {
    pub platform: &'static str,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    pub published_ms: Option<f64>,
    pub author_avatar: Option<String>,
    pub duration_seconds: Option<f64>,
    pub view_count: Option<f64>,
}

pub struct VideoFields<'a> {
    pub bvid: Option<&'a str>,
    pub title: Option<&'a str>,
    pub cover: Option<&'a str>,
    pub published: Option<f64>,
    pub duration_text: Option<&'a str>,
    pub duration_number: Option<f64>,
    pub views: Option<f64>,
    pub author: &'a str,
    pub channel_id: &'a str,
    pub author_avatar: Option<&'a str>,
}

/// `videoItem`. The caller passes whichever of the duration fields the
/// response carried; a numeric duration wins, as in `clockSeconds`.
pub fn video_item(fields: &VideoFields<'_>) -> Option<VideoItem> {
    let bvid = fields.bvid.filter(|id| is_bvid(id))?;
    let title = plain_text(fields.title);
    let seconds = match fields.duration_number {
        Some(_) => clock_seconds_number(fields.duration_number),
        None => clock_seconds_text(fields.duration_text),
    };
    Some(VideoItem {
        platform: PLATFORM,
        id: bvid.to_string(),
        url: format!("{WEB_URL}/video/{bvid}"),
        title: if title.is_empty() {
            fields.author.to_string()
        } else {
            title
        },
        author: fields.author.to_string(),
        channel_id: fields.channel_id.to_string(),
        thumbnail: image_url(fields.cover, THUMBNAIL_SIZE),
        published_ms: unix_timestamp_ms(fields.published),
        author_avatar: fields
            .author_avatar
            .filter(|avatar| !avatar.is_empty())
            .map(str::to_string),
        duration_seconds: seconds.filter(|s| *s > 0.0),
        view_count: count(fields.views),
    })
}

/// Whether an upload entry is a playable video (`uploadItem`'s gate).
pub fn is_upload_entry(goto: Option<&str>, is_ugcpay: bool, ugc_pay: Option<f64>) -> bool {
    goto == Some("av") && !is_ugcpay && ugc_pay != Some(1.0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    pub published_ms: Option<f64>,
    pub author_avatar: Option<String>,
    pub category: Option<String>,
}

pub struct LiveFields<'a> {
    pub live_status: Option<f64>,
    pub room_id: Option<f64>,
    pub uid_text: Option<&'a str>,
    pub uid_number: Option<f64>,
    pub uname: Option<&'a str>,
    pub title: Option<&'a str>,
    pub live_time: Option<f64>,
    pub cover_from_user: Option<&'a str>,
    pub keyframe: Option<&'a str>,
    pub face: Option<&'a str>,
    pub area_name: Option<&'a str>,
}

/// `liveItem`: only a room that is live right now.
pub fn live_item(fields: &LiveFields<'_>) -> Option<LiveItem> {
    let room_id = match fields.room_id {
        Some(v) if v.is_finite() && v.fract() == 0.0 && v > 0.0 && v <= 9_007_199_254_740_991.0 => {
            v as i64
        }
        _ => 0,
    };
    let channel_id = if fields.uid_number.is_some() {
        mid_from_number(fields.uid_number)
    } else {
        mid_from_str(fields.uid_text).to_string()
    };
    if fields.live_status != Some(1.0) || room_id == 0 || channel_id.is_empty() {
        return None;
    }
    let author = text(fields.uname).to_string();
    let started = unix_timestamp_ms(fields.live_time);
    let title = text(fields.title);
    let cover = image_url(fields.cover_from_user, THUMBNAIL_SIZE);
    let thumbnail = if cover.is_empty() {
        image_url(fields.keyframe, THUMBNAIL_SIZE)
    } else {
        cover
    };
    let avatar = image_url(fields.face, AVATAR_SIZE);
    let category = text(fields.area_name);
    Some(LiveItem {
        id: format!("live{room_id}_{}", started.unwrap_or(0.0) as i64),
        url: format!("{LIVE_URL}/{room_id}"),
        title: if title.is_empty() {
            author.clone()
        } else {
            title.to_string()
        },
        author,
        channel_id,
        thumbnail,
        published_ms: started,
        author_avatar: (!avatar.is_empty()).then_some(avatar),
        category: (!category.is_empty()).then(|| category.to_string()),
    })
}

/// Continuation of an uploads page: the last entry's AID while more remain.
pub fn uploads_continuation(
    has_next: Option<bool>,
    total_count: Option<f64>,
    entries_len: usize,
    last_param: Option<&str>,
) -> Option<String> {
    let has_next =
        has_next.unwrap_or_else(|| count(total_count).unwrap_or(0.0) > entries_len as f64);
    let last = text(last_param);
    (has_next && is_aid(last)).then(|| last.to_string())
}

/// Continuation shared by playlist, channel-search, and series pages.
pub fn numbered_continuation(
    entries_len: usize,
    page: u32,
    page_size: u32,
    total: Option<f64>,
) -> Option<String> {
    let total = count(total).unwrap_or(0.0);
    (entries_len > 0 && f64::from(page * page_size) < total).then(|| (page + 1).to_string())
}

/// Video-search pages always offer the next page while entries came back.
pub fn video_search_continuation(entries_len: usize, page: u32) -> Option<String> {
    (entries_len > 0).then(|| (page + 1).to_string())
}

/// Channel-search continuation: while the page is before the page count.
pub fn channel_search_continuation(
    entries_len: usize,
    page: u32,
    pages: Option<f64>,
) -> Option<String> {
    let pages = count(pages).unwrap_or(0.0);
    (entries_len > 0 && f64::from(page) < pages).then(|| (page + 1).to_string())
}

/// The slice and continuation of one season page, which lists all at once.
pub fn season_page(items_len: usize, page: u32) -> (usize, usize, Option<String>) {
    let start = ((page - 1) * SEASON_PAGE_SIZE) as usize;
    let end = (page * SEASON_PAGE_SIZE) as usize;
    let continuation = (end < items_len).then(|| (page + 1).to_string());
    (start.min(items_len), end.min(items_len), continuation)
}

/// Whether a cached season may serve a later page (`seasonForPage`).
pub fn season_cache_hit(page: u32, loaded_at_ms: Option<f64>, now_ms: f64) -> bool {
    page > 1 && loaded_at_ms.is_some_and(|loaded| now_ms - loaded < SEASON_CACHE_MS)
}

const SPACE_SUBPAGES: &[&str] = &[
    "article", "audio", "dynamic", "favlist", "lists", "upload", "video",
];

/// `parseChannelUrl`: space pages, with or without a scheme.
pub fn parse_channel_url(url: &str) -> Option<String> {
    let value = url.trim();
    let with_scheme = if has_scheme(value) {
        value.to_string()
    } else {
        format!("https://{value}")
    };
    let (scheme, rest) = with_scheme.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // No port and no credentials on a platform page.
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    let hostname = authority.to_ascii_lowercase();
    if hostname != "space.bilibili.com" && hostname != "m.bilibili.com" {
        return None;
    }
    let path = &rest[authority_end..];
    let path = path.split(['?', '#']).next().unwrap_or("");
    let mut segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if hostname == "m.bilibili.com" {
        if segments.first() != Some(&"space") {
            return None;
        }
        segments.remove(0);
    }
    let (id, tail) = segments.split_first()?;
    if !is_mid(id) {
        return None;
    }
    match tail.split_first() {
        None => Some(id.to_string()),
        Some((subpage, rest)) => {
            let allowed = if *subpage == "upload" { 1 } else { 0 };
            (SPACE_SUBPAGES.contains(subpage) && rest.len() <= allowed).then(|| id.to_string())
        }
    }
}

fn has_scheme(value: &str) -> bool {
    // /^[a-z][a-z\d+.-]*:\/\//i
    let Some(end) = value.find("://") else {
        return false;
    };
    let scheme = &value[..end];
    !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mid_shapes() {
        assert!(is_mid("1"));
        assert!(is_mid("12345678901234567890"));
        assert!(!is_mid("123456789012345678901"));
        assert!(!is_mid("0"));
        assert!(!is_mid("01"));
        assert!(!is_mid(""));
        assert!(!is_mid("12a"));
        assert_eq!(mid_from_str(Some("42")), "42");
        assert_eq!(mid_from_str(Some(" 42")), "");
        assert_eq!(mid_from_str(None), "");
        assert_eq!(mid_from_number(Some(42.0)), "42");
        assert_eq!(mid_from_number(Some(0.0)), "");
        assert_eq!(mid_from_number(Some(-1.0)), "");
        assert_eq!(mid_from_number(Some(1.5)), "");
        assert_eq!(mid_from_number(Some(f64::NAN)), "");
        assert_eq!(mid_from_number(Some(9_007_199_254_740_992.0)), "");
    }

    #[test]
    fn bvid_and_page_shapes() {
        assert!(is_bvid("BV1xx411c7mD"));
        // The whole P-Z range is in the alphabet; popular-list
        // IDs use it, and dropping it kept only a couple of
        // cards per page (verified 27 Dec 2026).
        assert!(is_bvid("BV13RSjz5EmB"));
        assert!(is_bvid("BV1ZZZZZZZZZ"));
        assert!(!is_bvid("BV10x411c7mD"));
        assert!(!is_bvid("BV1Ix411c7mD"));
        assert!(!is_bvid("BV1xx411c7m"));
        assert!(!is_bvid("bv1xx411c7mD"));
        assert!(is_page("99999"));
        assert!(!is_page("100000"));
        assert!(!is_page("0"));
        assert_eq!(
            parse_playlist_id("season:123"),
            Some((PlaylistKind::Season, "123"))
        );
        assert_eq!(
            parse_playlist_id("series:123"),
            Some((PlaylistKind::Series, "123"))
        );
        assert_eq!(parse_playlist_id("season:0"), None);
        assert_eq!(parse_playlist_id("Season:123"), None);
        assert_eq!(parse_playlist_id("season:123:4"), None);
    }

    #[test]
    fn plain_text_strips_and_decodes() {
        assert_eq!(plain_text(Some(" <em>hi</em> &amp; bye ")), "hi & bye");
        assert_eq!(plain_text(Some("<scr<script>ipt>alert")), "ipt>alert");
        assert_eq!(
            plain_text(Some("&#65;&#x42;&unknown;&AMP;")),
            "AB&unknown;&AMP;"
        );
        assert_eq!(plain_text(Some("a & b; c")), "a & b; c");
        assert_eq!(
            plain_text(Some("&#0;&#xD800;&#1114112;")),
            "&#0;&#xD800;&#1114112;"
        );
        assert_eq!(plain_text(Some("x&nbsp;y")), "x\u{a0}y");
        assert_eq!(plain_text(None), "");
        assert_eq!(plain_text(Some("unclosed <tag")), "unclosed <tag");
    }

    #[test]
    fn image_scaling() {
        assert_eq!(
            image_url(Some("//i0.hdslb.com/bfs/archive/x.jpg"), THUMBNAIL_SIZE),
            "https://i0.hdslb.com/bfs/archive/x.jpg@480w_270h_1c.webp"
        );
        assert_eq!(
            image_url(
                Some("http://i1.biliimg.com/bfs/face/y.png?v=1"),
                AVATAR_SIZE
            ),
            "https://i1.biliimg.com/bfs/face/y.png@176w_176h_1c.webp?v=1"
        );
        // Already scaled, other host, or outside /bfs/: untouched.
        assert_eq!(
            image_url(
                Some("https://i0.hdslb.com/bfs/x.jpg@100w.webp"),
                THUMBNAIL_SIZE
            ),
            "https://i0.hdslb.com/bfs/x.jpg@100w.webp"
        );
        assert_eq!(
            image_url(Some("https://example.com/bfs/x.jpg"), THUMBNAIL_SIZE),
            "https://example.com/bfs/x.jpg"
        );
        assert_eq!(
            image_url(Some("https://i0.hdslb.com/other/x.jpg"), THUMBNAIL_SIZE),
            "https://i0.hdslb.com/other/x.jpg"
        );
        assert_eq!(
            image_url(
                Some("https://user:pw@i0.hdslb.com/bfs/x.jpg"),
                THUMBNAIL_SIZE
            ),
            ""
        );
        assert_eq!(image_url(Some("javascript:alert(1)"), THUMBNAIL_SIZE), "");
        assert_eq!(image_url(None, THUMBNAIL_SIZE), "");
        assert_eq!(
            image_url(Some("https://I0.HDSLB.COM/bfs/x.jpg"), ""),
            "https://i0.hdslb.com/bfs/x.jpg"
        );
    }

    #[test]
    fn clock_seconds() {
        assert_eq!(clock_seconds_text(Some("1:02:03")), Some(3723.0));
        assert_eq!(clock_seconds_text(Some("02:03")), Some(123.0));
        assert_eq!(clock_seconds_text(Some("90")), Some(90.0));
        assert_eq!(clock_seconds_text(Some("0:00")), Some(0.0));
        assert_eq!(clock_seconds_text(Some("1:2:3:4")), None);
        assert_eq!(clock_seconds_text(Some("1234")), None);
        assert_eq!(clock_seconds_text(Some("")), None);
        assert_eq!(clock_seconds_text(Some("1::2")), None);
        assert_eq!(clock_seconds_text(None), None);
        assert_eq!(clock_seconds_number(Some(12.5)), Some(12.5));
        assert_eq!(clock_seconds_number(Some(-1.0)), None);
        assert_eq!(clock_seconds_number(Some(f64::INFINITY)), None);
    }

    #[test]
    fn api_url_form_encoding() {
        assert_eq!(
            api_url(WEB_API_URL, "/x", &[("mid", "1"), ("q", "a b&c")]),
            "https://api.bilibili.com/x?mid=1&q=a+b%26c"
        );
        assert_eq!(channel_url("42"), "https://space.bilibili.com/42");
    }

    #[test]
    fn request_outcomes() {
        assert_eq!(request_outcome(412, None, 1), RequestOutcome::Retry);
        assert_eq!(
            request_outcome(412, None, 3),
            RequestOutcome::RiskControlError
        );
        assert_eq!(request_outcome(200, Some(-352), 2), RequestOutcome::Retry);
        assert_eq!(
            request_outcome(200, Some(-412), 3),
            RequestOutcome::RiskControlError
        );
        assert_eq!(request_outcome(200, None, 1), RequestOutcome::NotFound);
        assert_eq!(
            request_outcome(200, Some(-404), 1),
            RequestOutcome::NotFound
        );
        assert_eq!(
            request_outcome(200, Some(147002), 1),
            RequestOutcome::NotFound
        );
        assert_eq!(request_outcome(200, Some(0), 1), RequestOutcome::Data);
        assert_eq!(
            request_outcome(200, Some(-101), 1),
            RequestOutcome::CodeError(-101)
        );
    }

    fn fields<'a>() -> VideoFields<'a> {
        VideoFields {
            bvid: Some("BV1xx411c7mD"),
            title: Some("<em>Hi</em>"),
            cover: Some("//i0.hdslb.com/bfs/x.jpg"),
            published: Some(1_700_000_000.0),
            duration_text: Some("1:30"),
            duration_number: None,
            views: Some(10.0),
            author: "Ann",
            channel_id: "42",
            author_avatar: Some("https://i0.hdslb.com/bfs/f.jpg"),
        }
    }

    #[test]
    fn video_item_fields() {
        let item = video_item(&fields()).unwrap();
        assert_eq!(item.title, "Hi");
        assert_eq!(item.url, "https://www.bilibili.com/video/BV1xx411c7mD");
        assert_eq!(item.published_ms, Some(1_700_000_000_000.0));
        assert_eq!(item.duration_seconds, Some(90.0));
        assert_eq!(item.view_count, Some(10.0));

        let mut blank = fields();
        blank.title = Some("  ");
        blank.duration_text = Some("0:00");
        blank.views = Some(-1.0);
        blank.author_avatar = Some("");
        let item = video_item(&blank).unwrap();
        assert_eq!(item.title, "Ann");
        assert_eq!(item.duration_seconds, None);
        assert_eq!(item.view_count, None);
        assert_eq!(item.author_avatar, None);

        let mut bad = fields();
        bad.bvid = Some("nope");
        assert!(video_item(&bad).is_none());
    }

    #[test]
    fn upload_gate_and_live_item() {
        assert!(is_upload_entry(Some("av"), false, Some(0.0)));
        assert!(!is_upload_entry(Some("av"), true, None));
        assert!(!is_upload_entry(Some("av"), false, Some(1.0)));
        assert!(!is_upload_entry(Some("article"), false, None));

        let live = LiveFields {
            live_status: Some(1.0),
            room_id: Some(123.0),
            uid_text: None,
            uid_number: Some(42.0),
            uname: Some(" Ann "),
            title: Some(""),
            live_time: Some(1_700_000_000.0),
            cover_from_user: Some(""),
            keyframe: Some("//i0.hdslb.com/bfs/k.jpg"),
            face: Some("//i0.hdslb.com/bfs/f.jpg"),
            area_name: Some(" Games "),
        };
        let item = live_item(&live).unwrap();
        assert_eq!(item.id, "live123_1700000000000");
        assert_eq!(item.title, "Ann");
        assert!(item.thumbnail.ends_with("k.jpg@480w_270h_1c.webp"));
        assert_eq!(item.category.as_deref(), Some("Games"));

        let offline = LiveFields {
            live_status: Some(0.0),
            ..live
        };
        assert!(live_item(&offline).is_none());
    }

    #[test]
    fn continuations() {
        assert_eq!(
            uploads_continuation(Some(true), None, 20, Some(" 123 ")).as_deref(),
            Some("123")
        );
        assert_eq!(
            uploads_continuation(Some(false), Some(99.0), 1, Some("123")),
            None
        );
        assert_eq!(
            uploads_continuation(None, Some(21.0), 20, Some("123")).as_deref(),
            Some("123")
        );
        assert_eq!(
            uploads_continuation(None, Some(20.0), 20, Some("123")),
            None
        );
        assert_eq!(uploads_continuation(Some(true), None, 1, Some("x")), None);

        assert_eq!(
            numbered_continuation(20, 1, 20, Some(41.0)).as_deref(),
            Some("2")
        );
        assert_eq!(numbered_continuation(20, 2, 20, Some(40.0)), None);
        assert_eq!(numbered_continuation(0, 1, 20, Some(40.0)), None);
        assert_eq!(video_search_continuation(1, 3).as_deref(), Some("4"));
        assert_eq!(video_search_continuation(0, 3), None);
        assert_eq!(
            channel_search_continuation(1, 2, Some(3.0)).as_deref(),
            Some("3")
        );
        assert_eq!(channel_search_continuation(1, 3, Some(3.0)), None);

        assert_eq!(season_page(120, 2), (50, 100, Some("3".to_string())));
        assert_eq!(season_page(120, 3), (100, 120, None));
        assert!(season_cache_hit(2, Some(0.0), SEASON_CACHE_MS - 1.0));
        assert!(!season_cache_hit(2, Some(0.0), SEASON_CACHE_MS));
        assert!(!season_cache_hit(1, Some(0.0), 0.0));
        assert!(!season_cache_hit(2, None, 0.0));
    }

    #[test]
    fn channel_urls() {
        assert_eq!(
            parse_channel_url("space.bilibili.com/42").as_deref(),
            Some("42")
        );
        assert_eq!(
            parse_channel_url("https://space.bilibili.com/42/video").as_deref(),
            Some("42")
        );
        assert_eq!(
            parse_channel_url("https://space.bilibili.com/42/upload/video").as_deref(),
            Some("42")
        );
        assert_eq!(
            parse_channel_url("https://space.bilibili.com/42/upload/a/b"),
            None
        );
        assert_eq!(
            parse_channel_url("https://space.bilibili.com/42/lists/9"),
            None
        );
        assert_eq!(
            parse_channel_url("m.bilibili.com/space/42/dynamic").as_deref(),
            Some("42")
        );
        assert_eq!(parse_channel_url("m.bilibili.com/42"), None);
        assert_eq!(
            parse_channel_url("https://space.bilibili.com:8080/42"),
            None
        );
        assert_eq!(
            parse_channel_url("https://user@space.bilibili.com/42"),
            None
        );
        assert_eq!(parse_channel_url("https://www.bilibili.com/42"), None);
        assert_eq!(parse_channel_url("space.bilibili.com/0"), None);
        assert_eq!(parse_channel_url("ftp://space.bilibili.com/42"), None);
    }
}
