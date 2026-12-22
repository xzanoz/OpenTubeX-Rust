//! Port of the pure parsing/decision logic in `src/platforms/odysee.js`:
//! Odysee/LBRY claim IDs, channel references, page URLs, and which
//! claims are playable, listable, or hidden.
//!
//! Caller boundary: fetch/JSON-RPC, search requests, and reading
//! claim JSON stay with the caller; this module only validates and
//! builds the strings and eligibility decisions from fields the
//! caller extracted.

pub const PLATFORM: &str = "odysee";
pub const API_URL: &str = "https://api.na-backend.odysee.com/api/v1/proxy";
pub const SEARCH_URL: &str = "https://lighthouse.odysee.tv/search";
pub const WEB_URL: &str = "https://odysee.com";
pub const WEB_HOSTS: [&str; 2] = ["odysee.com", "www.odysee.com"];
pub const PAGE_SIZE: u32 = 20;
/// Pages of a channel the feed looks through for playable uploads.
pub const MAX_LATEST_PAGES: u32 = 3;
pub const SEARCH_TYPES: [&str; 2] = ["videos", "channels"];
/// yt-dlp plays these stream types, not documents or images.
pub const STREAM_TYPES: [&str; 2] = ["video", "audio"];
/// Tags of claims Odysee hides or that need a membership.
pub const HIDDEN_TAGS: [&str; 3] = ["c:unlisted", "c:private", "c:members-only"];
/// Tag of a channel's featured-channels list, kept as a collection.
pub const FEATURED_CHANNELS_TAG: &str = "__section__featured__";
pub const SCHEDULED_HIDDEN_TAG: &str = "c:scheduled:hide";

/// A claim ID is 40 lowercase hex characters.
pub fn is_claim_id(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_hex_prefix(value: &str) -> bool {
    !value.is_empty() && value.len() <= 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Claim names as the LBRY URL spec allows them: 1-254 characters,
/// none of the URL delimiters or control characters. (Channel names
/// additionally start with `@`, checked by the callers below.)
pub fn is_valid_name(name: &str) -> bool {
    let count = name.chars().count();
    (1..=254).contains(&count)
        && name.chars().all(|c| {
            !matches!(
                c,
                '=' | '&'
                    | '#'
                    | ':'
                    | '$'
                    | '@'
                    | '%'
                    | '?'
                    | ';'
                    | '"'
                    | '/'
                    | '\\'
                    | '<'
                    | '>'
                    | '{'
                    | '}'
                    | '|'
                    | '^'
                    | '~'
                    | '`'
                    | '['
                    | ']'
                    | ' '
                    | '\u{fffe}'
                    | '\u{ffff}'
            ) && !c.is_control()
        })
}

/// Release times are digit strings in claims, timestamps numbers;
/// either way only positive finite seconds count.
pub fn seconds_from_string(value: &str) -> Option<f64> {
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        seconds_from_number(value.parse().ok()?)
    } else {
        None
    }
}

pub fn seconds_from_number(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then_some(value)
}

/// A continuation this module made: `None` starts at page 0, a 1-6
/// digit string is that page, anything else is rejected.
pub fn parse_continuation(continuation: Option<&str>) -> Option<u32> {
    match continuation {
        None => Some(0),
        Some(value)
            if !value.is_empty()
                && value.len() <= 6
                && value.bytes().all(|b| b.is_ascii_digit()) =>
        {
            value.parse().ok()
        }
        Some(_) => None,
    }
}

/// `@Name`, `@Name:prefix`, or `@Name#prefix` normalized to the form
/// channel lookup takes (`@Name` or `@Name:prefix`, prefix lowered).
pub fn parse_channel_reference(reference: &str) -> Option<String> {
    let rest = reference.strip_prefix('@')?;
    let (name, prefix) = match rest.find([':', '#']) {
        Some(index) => (&rest[..index], Some(&rest[index + 1..])),
        None => (rest, None),
    };
    if !is_valid_name(name) {
        return None;
    }
    match prefix {
        None => Some(format!("@{name}")),
        Some(prefix) if is_hex_prefix(prefix) => {
            Some(format!("@{name}:{}", prefix.to_ascii_lowercase()))
        }
        Some(_) => None,
    }
}

/// Percent-encodes like JavaScript `encodeURI`: reserved URL
/// characters stay, everything else outside the unreserved set is
/// UTF-8 percent-encoded.
pub fn encode_uri(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_'
                    | b'.'
                    | b'!'
                    | b'~'
                    | b'*'
                    | b'\''
                    | b'('
                    | b')'
                    | b';'
                    | b'/'
                    | b'?'
                    | b':'
                    | b'@'
                    | b'&'
                    | b'='
                    | b'+'
                    | b'$'
                    | b','
                    | b'#'
            );
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Percent-encodes like JavaScript `encodeURIComponent` (for search
/// query values built with `URLSearchParams`, spaces become `+` in
/// the caller; here they are `%20`).
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A `name#prefix` part of an `lbry://` URL as a segment of an
/// Odysee page path (`@name:prefix` or `name:prefix`).
pub fn web_path_segment(part: &str) -> Option<String> {
    let (name_part, prefix) = part.rsplit_once('#')?;
    let (at, name) = match name_part.strip_prefix('@') {
        Some(name) => ("@", name),
        None => ("", name_part),
    };
    if name.is_empty() || !is_valid_name(name) || !is_hex_prefix(prefix) {
        return None;
    }
    // Names can't contain the URL delimiters that encodeURI keeps.
    Some(format!("{at}{}:{prefix}", encode_uri(name)))
}

/// The Odysee page of a claim, from its canonical `lbry://` URL
/// (shortest unique ID prefixes) or else its full claim ID. Empty
/// when neither builds a valid path.
pub fn web_url(canonical_url: Option<&str>, name: Option<&str>, claim_id: Option<&str>) -> String {
    let canonical: Vec<&str> = canonical_url
        .and_then(|url| url.strip_prefix("lbry://"))
        .map(|rest| rest.split('/').collect())
        .unwrap_or_default();
    let segments: Vec<Option<String>> = if canonical.len() == 1 || canonical.len() == 2 {
        canonical
            .iter()
            .map(|part| web_path_segment(part))
            .collect()
    } else {
        vec![match (name, claim_id) {
            (Some(name), Some(id)) => web_path_segment(&format!("{name}#{id}")),
            _ => None,
        }]
    };
    if segments.iter().any(Option::is_none) {
        return String::new();
    }
    let joined: Vec<String> = segments.into_iter().flatten().collect();
    format!("{WEB_URL}/{}", joined.join("/"))
}

/// Whether a tag marks a paid claim (`purchase:`/`rental:`, with or
/// without the `c:` prefix).
pub fn is_paid_tag(tag: &str) -> bool {
    let tag = tag.strip_prefix("c:").unwrap_or(tag);
    tag.starts_with("purchase:") || tag.starts_with("rental:")
}

/// Whether any tag hides a claim from playable results.
pub fn has_blocking_tag(tags: &[&str]) -> bool {
    tags.iter()
        .any(|tag| HIDDEN_TAGS.contains(tag) || is_paid_tag(tag))
}

/// Fields of a claim the item decision needs; the caller resolves
/// reposts to the reposted claim first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemClaim<'a> {
    pub value_type: Option<&'a str>,
    pub claim_id: Option<&'a str>,
    pub has_source: bool,
    pub stream_type: Option<&'a str>,
    pub fee_amount: f64,
    pub tags: &'a [&'a str],
    pub released_seconds: Option<f64>,
}

/// Whether a claim is a playable item, and whether it is upcoming.
/// Paid, members-only, and hidden claims are left out since yt-dlp
/// can't play them; scheduled uploads stay hidden until release
/// when the creator asks. `None` means not an item (the caller also
/// drops items whose page URL does not build).
pub fn item_upcoming(claim: ItemClaim, now_seconds: f64) -> Option<bool> {
    if claim.value_type != Some("stream")
        || !claim.claim_id.is_some_and(is_claim_id)
        || !claim.has_source
        || !claim.stream_type.is_some_and(|t| STREAM_TYPES.contains(&t))
    {
        return None;
    }
    if claim.fee_amount > 0.0 || has_blocking_tag(claim.tags) {
        return None;
    }
    let upcoming = claim.released_seconds.is_some_and(|r| r > now_seconds);
    if upcoming && claim.tags.contains(&SCHEDULED_HIDDEN_TAG) {
        return None;
    }
    Some(upcoming)
}

/// Whether a claim is a listable channel (the caller also requires
/// a buildable page URL).
pub fn is_channel_claim(
    value_type: Option<&str>,
    claim_id: Option<&str>,
    name: Option<&str>,
) -> bool {
    value_type == Some("channel")
        && claim_id.is_some_and(is_claim_id)
        && name.is_some_and(|name| name.starts_with('@'))
}

/// Whether a claim is a listable playlist: a collection that is not
/// a channel's featured-channels list.
pub fn is_playlist_claim(value_type: Option<&str>, claim_id: Option<&str>, tags: &[&str]) -> bool {
    value_type == Some("collection")
        && claim_id.is_some_and(is_claim_id)
        && !tags.contains(&FEATURED_CHANNELS_TAG)
}

/// The playlist page URL (collection pages look like video pages).
pub fn playlist_url(claim_id: &str) -> String {
    format!("{WEB_URL}/$/playlist/{claim_id}")
}

/// Author display name: the channel title, else its name without
/// the leading `@`. Empty author/channel ID when the signing
/// channel has no valid claim ID (handled by the caller).
pub fn author_name(title: &str, channel_name: Option<&str>) -> String {
    if !title.is_empty() {
        title.to_string()
    } else {
        channel_name
            .map(|name| name.strip_prefix('@').unwrap_or(name).to_string())
            .unwrap_or_default()
    }
}

/// Which claim type a channel tab loads; `None` for other tabs.
pub fn channel_tab_claim_type(tab: &str) -> Option<&'static str> {
    match tab {
        "videos" => Some("stream"),
        "playlists" => Some("collection"),
        _ => None,
    }
}

/// Tags excluded from a channel-claims search, by claim type.
pub fn excluded_tags(claim_type: &str) -> &'static [&'static str] {
    if claim_type == "stream" {
        &HIDDEN_TAGS
    } else {
        &[FEATURED_CHANNELS_TAG]
    }
}

/// Next continuation for a channel page, while pages remain.
pub fn next_page_continuation(page_number: u32, total_pages: u32) -> Option<String> {
    (page_number < total_pages).then(|| (page_number + 1).to_string())
}

/// Whether the latest-items scan keeps paging: no playable items
/// yet, more pages exist, and the page budget is not spent.
pub fn latest_keeps_paging(
    items_found: usize,
    has_continuation: bool,
    request_number: u32,
) -> bool {
    items_found == 0 && has_continuation && request_number < MAX_LATEST_PAGES
}

/// Search request parameters for the lighthouse index, in order.
/// `None` for an empty query, a bad continuation, or a search type
/// other than videos/channels.
pub fn search_params(
    query: &str,
    search_type: &str,
    continuation: Option<&str>,
) -> Option<Vec<(&'static str, String)>> {
    let terms = query.trim();
    let from = parse_continuation(continuation)?;
    if terms.is_empty() || !SEARCH_TYPES.contains(&search_type) {
        return None;
    }
    let mut params = vec![
        ("s", terms.to_string()),
        ("size", PAGE_SIZE.to_string()),
        ("from", from.to_string()),
        (
            "claimType",
            if search_type == "videos" {
                "file"
            } else {
                "channel"
            }
            .to_string(),
        ),
        ("nsfw", "false".to_string()),
    ];
    if search_type == "videos" {
        params.push(("free_only", "true".to_string()));
        params.push(("mediaType", STREAM_TYPES.join(",")));
    }
    Some(params)
}

/// Next search continuation while a full page of hits came back.
pub fn search_continuation(hits: usize, from: u32) -> Option<String> {
    (hits >= PAGE_SIZE as usize).then(|| (from + PAGE_SIZE).to_string())
}

/// The slice of playlist claim IDs one page loads: `(start, end)`,
/// and the next continuation while IDs remain.
pub fn playlist_page_range(offset: u32, total_ids: usize) -> ((usize, usize), Option<String>) {
    let start = offset as usize;
    let end = (start + PAGE_SIZE as usize).min(total_ids);
    let next = ((start + PAGE_SIZE as usize) < total_ids).then(|| (offset + PAGE_SIZE).to_string());
    ((start.min(total_ids), end), next)
}

/// Parses a channel reference input: trims, strips an optional
/// `lbry://`, and drops any query and trailing slash. `None` when
/// the input is not a bare `@reference` (page URLs are the caller's
/// URL parsing, then [`parse_channel_reference`] on the segment).
pub fn parse_reference_input(input: &str) -> Option<String> {
    let value = input.trim();
    let rest = value
        .strip_prefix("lbry://")
        .or_else(|| value.strip_prefix("LBRY://"))
        .unwrap_or(value);
    if !rest.starts_with('@') {
        return None;
    }
    // References with a claim after the channel aren't channels: a
    // `/` beyond the trailing one fails the name check below.
    let rest = rest.split('?').next().unwrap_or(rest);
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    parse_channel_reference(rest)
}

/// Joins a decoded page segment with its `#prefix` fragment when
/// the segment has no `:` prefix of its own.
pub fn segment_with_fragment(segment: &str, hash: &str) -> String {
    let prefix = if !segment.contains(':') && hash.strip_prefix('#').is_some_and(is_hex_prefix) {
        hash
    } else {
        ""
    };
    format!("{segment}{prefix}")
}

/// The `lbry://` URL a channel reference resolves through.
pub fn reference_resolve_url(reference: &str) -> String {
    format!("lbry://{}", reference.replacen(':', "#", 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn claim_ids_and_names() {
        assert!(is_claim_id(ID));
        assert!(!is_claim_id("0123456789ABCDEF0123456789abcdef01234567"));
        assert!(!is_claim_id("abc"));
        assert!(is_valid_name("SomeChannel-1"));
        assert!(!is_valid_name("Some Channel"));
        assert!(!is_valid_name("a/b"));
        assert!(!is_valid_name("a@b"));
        assert!(!is_valid_name(""));
        assert!(!is_valid_name(&"x".repeat(255)));
        assert!(is_valid_name(&"x".repeat(254)));
    }

    #[test]
    fn seconds_and_continuations() {
        assert_eq!(seconds_from_string("1700000000"), Some(1_700_000_000.0));
        assert_eq!(seconds_from_string("0"), None);
        assert_eq!(seconds_from_string("-5"), None);
        assert_eq!(seconds_from_number(1.5), Some(1.5));
        assert_eq!(seconds_from_number(f64::NAN), None);
        assert_eq!(parse_continuation(None), Some(0));
        assert_eq!(parse_continuation(Some("42")), Some(42));
        assert_eq!(parse_continuation(Some("1234567")), None);
        assert_eq!(parse_continuation(Some("x")), None);
    }

    #[test]
    fn channel_references() {
        assert_eq!(parse_channel_reference("@Name"), Some("@Name".into()));
        assert_eq!(
            parse_channel_reference("@Name:AB12"),
            Some("@Name:ab12".into())
        );
        assert_eq!(
            parse_channel_reference("@Name#ab12"),
            Some("@Name:ab12".into())
        );
        assert_eq!(parse_channel_reference("Name"), None);
        assert_eq!(parse_channel_reference("@Name:xyz"), None);
        assert_eq!(
            parse_reference_input(" lbry://@Name:ab?x=1 "),
            Some("@Name:ab".into())
        );
        assert_eq!(parse_reference_input("@Name/"), Some("@Name".into()));
        assert_eq!(parse_reference_input("@Name/video#ab"), None);
        assert_eq!(segment_with_fragment("@Name", "#ab12"), "@Name#ab12");
        assert_eq!(segment_with_fragment("@Name:ab", "#cd"), "@Name:ab");
        assert_eq!(reference_resolve_url("@Name:ab"), "lbry://@Name#ab");
    }

    #[test]
    fn web_urls() {
        assert_eq!(
            web_url(Some("lbry://@Chan#ab12/Video#cd34"), None, None),
            "https://odysee.com/@Chan:ab12/Video:cd34"
        );
        assert_eq!(
            web_url(None, Some("Video"), Some(ID)),
            format!("https://odysee.com/Video:{ID}")
        );
        assert_eq!(
            web_url(Some("lbry://a/b/c"), Some("Video"), Some(ID)),
            format!("https://odysee.com/Video:{ID}")
        );
        assert_eq!(web_url(None, None, None), "");
        assert_eq!(web_path_segment("café#ab"), Some("caf%C3%A9:ab".into()));
        assert_eq!(encode_uri_component("a b&c"), "a%20b%26c");
        assert_eq!(
            playlist_url(ID),
            format!("https://odysee.com/$/playlist/{ID}")
        );
    }

    #[test]
    fn item_eligibility() {
        let base = ItemClaim {
            value_type: Some("stream"),
            claim_id: Some(ID),
            has_source: true,
            stream_type: Some("video"),
            fee_amount: 0.0,
            tags: &[],
            released_seconds: Some(100.0),
        };
        assert_eq!(item_upcoming(base, 200.0), Some(false));
        assert_eq!(
            item_upcoming(
                ItemClaim {
                    released_seconds: Some(300.0),
                    ..base
                },
                200.0
            ),
            Some(true)
        );
        assert_eq!(
            item_upcoming(
                ItemClaim {
                    fee_amount: 1.0,
                    ..base
                },
                200.0
            ),
            None
        );
        assert_eq!(
            item_upcoming(
                ItemClaim {
                    tags: &["c:private"],
                    ..base
                },
                200.0
            ),
            None
        );
        assert_eq!(
            item_upcoming(
                ItemClaim {
                    tags: &["purchase:5"],
                    ..base
                },
                200.0
            ),
            None
        );
        assert_eq!(
            item_upcoming(
                ItemClaim {
                    stream_type: Some("document"),
                    ..base
                },
                200.0
            ),
            None
        );
        assert_eq!(
            item_upcoming(
                ItemClaim {
                    released_seconds: Some(300.0),
                    tags: &[SCHEDULED_HIDDEN_TAG],
                    ..base
                },
                200.0
            ),
            None
        );
        assert!(is_paid_tag("c:rental:1"));
        assert!(!is_paid_tag("c:unlisted"));
    }

    #[test]
    fn channel_playlist_and_paging() {
        assert!(is_channel_claim(Some("channel"), Some(ID), Some("@Chan")));
        assert!(!is_channel_claim(Some("channel"), Some(ID), Some("Chan")));
        assert!(is_playlist_claim(Some("collection"), Some(ID), &[]));
        assert!(!is_playlist_claim(
            Some("collection"),
            Some(ID),
            &[FEATURED_CHANNELS_TAG]
        ));
        assert_eq!(author_name("Title", Some("@chan")), "Title");
        assert_eq!(author_name("", Some("@chan")), "chan");
        assert_eq!(channel_tab_claim_type("videos"), Some("stream"));
        assert_eq!(channel_tab_claim_type("about"), None);
        assert_eq!(excluded_tags("stream"), &HIDDEN_TAGS);
        assert_eq!(next_page_continuation(1, 3), Some("2".into()));
        assert_eq!(next_page_continuation(3, 3), None);
        assert!(latest_keeps_paging(0, true, 2));
        assert!(!latest_keeps_paging(0, true, 3));
        assert!(!latest_keeps_paging(1, true, 1));
    }

    #[test]
    fn search_and_playlist_pages() {
        let params = search_params(" cats ", "videos", None).unwrap();
        assert_eq!(params[0], ("s", "cats".to_string()));
        assert!(params.contains(&("mediaType", "video,audio".to_string())));
        assert!(search_params("cats", "channels", Some("20")).is_some());
        assert_eq!(search_params(" ", "videos", None), None);
        assert_eq!(search_params("cats", "playlists", None), None);
        assert_eq!(search_continuation(20, 0), Some("20".into()));
        assert_eq!(search_continuation(19, 0), None);
        assert_eq!(playlist_page_range(0, 45), ((0, 20), Some("20".into())));
        assert_eq!(playlist_page_range(40, 45), ((40, 45), None));
    }
}
