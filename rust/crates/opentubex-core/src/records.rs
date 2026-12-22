//! What the converters of other apps' exports share, ported from
//! `src/renderer/helpers/import/records.js`. Each converter returns an
//! [`ImportResult`], which the Data settings warn about and save. There
//! is no direct JavaScript unit test for this module; its URL shapes
//! are exercised through the converter tests
//! (`tests/unit/libretube-import.test.mjs`,
//! `tests/unit/newpipe-import.test.mjs`), and the tests below cover
//! the source branches.
//!
//! Caller boundary: the caller owns reading the export file, the
//! current time (`Date.now()` is the `now` parameter), and saving the
//! records. URL parsing is the small hand-written slice of the
//! JavaScript `URL` behavior this module relies on; see
//! [`parse_youtube_video_id`] for what it does not reproduce.

/// What a converter made of an export: the records it kept, how many
/// entries it skipped for lacking data, and the keys of the file that
/// the import ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportResult<T> {
    pub records: Vec<T>,
    pub skipped: usize,
    pub unknown_keys: Vec<String>,
}

/// An import result with the JavaScript defaults: nothing skipped and
/// no unknown keys.
pub fn import_result<T>(records: Vec<T>) -> ImportResult<T> {
    import_result_with(records, 0, Vec::new())
}

/// An import result with the skipped count and the ignored keys. The
/// JavaScript copies `unknownKeys` into a fresh array; taking ownership
/// of the vector is that copy.
pub fn import_result_with<T>(
    records: Vec<T>,
    skipped: usize,
    unknown_keys: Vec<String>,
) -> ImportResult<T> {
    ImportResult {
        records,
        skipped,
        unknown_keys,
    }
}

/// Made-up times one millisecond apart that end at `now`, for exports
/// that keep their order but no times. Sorting by them keeps that
/// order, newest last. The returned function is the JavaScript closure:
/// the time of the entry at `index`. Counts and times are the
/// JavaScript numbers, so the arithmetic is `f64` throughout.
pub fn spaced_times(count: f64, now: f64) -> impl Fn(f64) -> f64 {
    move |index| now - (count - 1.0 - index)
}

/// A YouTube video ID, without anything around it: the original's
/// `VIDEO_ID_REGEX` (`/^[\w-]{11}$/`) from `src/sharedUtils.js`, as a
/// check instead of a regex.
fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The ID of a YouTube video URL, or of a bare video ID, as other apps
/// save them. `None` is a non-string value, which the JavaScript
/// answers with `null` before trimming.
///
/// The host check is the JavaScript's: one leading `www.`, `m.` or
/// `music.` is stripped, then the host must be exactly `youtu.be`
/// (whose whole path after the first slash is the candidate ID) or
/// `youtube.com` (whose `v` query parameter wins, with a
/// `/shorts/`, `/live/` or `/embed/` path segment as the fallback
/// only when `v` is absent). A present but invalid `v`, including an
/// empty one, does not fall back to the path, as the JavaScript's
/// `??` only falls through on absence.
///
/// Adaptations from the JavaScript `URL` parser: tabs and newlines are
/// removed and the host is lowercased, as `URL` does, and the `v`
/// value is percent-decoded with `+` as a space, as `URLSearchParams`
/// does. Dot segments in the path are not resolved and the path is
/// not percent-encoded, so a path the JavaScript would normalize
/// before matching can differ here; the candidate still has to be an
/// exact video ID either way.
pub fn parse_youtube_video_id(url: Option<&str>) -> Option<String> {
    let trimmed = url?.trim();
    if is_video_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let parsed = parse_url(trimmed)?;
    let host = strip_host_prefix(&parsed.host);
    let candidate = if host == "youtu.be" {
        // `pathname.slice(1)`: everything after the first slash,
        // further slashes included, so an extra path segment fails
        // the ID check below.
        parsed.path.strip_prefix('/').unwrap_or(&parsed.path)
    } else if host == "youtube.com" {
        match query_parameter(&parsed.query, "v") {
            Some(value) => return is_video_id(&value).then_some(value),
            None => path_video_id(&parsed.path)?,
        }
    } else {
        return None;
    };
    is_video_id(candidate).then(|| candidate.to_string())
}

/// One leading `www.`, `m.` or `music.`, the JavaScript's
/// `/^(?:www|m|music)\./`.
fn strip_host_prefix(host: &str) -> &str {
    for prefix in ["www.", "m.", "music."] {
        if let Some(rest) = host.strip_prefix(prefix) {
            return rest;
        }
    }
    host
}

/// The JavaScript's `/^\/(?:shorts|live|embed)\/([^/]+)/`: the first
/// segment after one of those names, up to the next slash.
fn path_video_id(path: &str) -> Option<&str> {
    for name in ["shorts", "live", "embed"] {
        let prefix = format!("/{name}/");
        if let Some(rest) = path.strip_prefix(&prefix) {
            let segment = rest.split('/').next().unwrap_or(rest);
            if !segment.is_empty() {
                return Some(segment);
            }
        }
    }
    None
}

/// The parts of a URL this module reads.
struct ParsedUrl {
    host: String,
    path: String,
    query: String,
}

/// The slice of `new URL(...)` this module needs. `None` is where the
/// JavaScript constructor throws: no scheme, or no `//` authority, so
/// no host to check. The fragment is dropped, userinfo and port are
/// not part of the host, and the host is lowercased.
fn parse_url(url: &str) -> Option<ParsedUrl> {
    // The URL parser removes ASCII tab and newline everywhere.
    let cleaned: String = url
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once(':')?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    // Userinfo ends at the last `@`; the port starts at the first `:`
    // after it. A bracketed IPv6 host keeps its brackets and can never
    // equal a YouTube host, which is all this module asks of it.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(bracket_end) = host_port.find(']') {
        &host_port[..=bracket_end]
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() {
        return None;
    }
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, query.split('#').next().unwrap_or(query)),
        None => (tail.split('#').next().unwrap_or(tail), ""),
    };
    Some(ParsedUrl {
        host: host.to_ascii_lowercase(),
        // `URL` gives an authority URL at least `/` as its pathname.
        path: if path.is_empty() {
            "/".to_string()
        } else {
            path.to_string()
        },
        query: query.to_string(),
    })
}

/// `searchParams.get(name)`: the first parameter of that name,
/// percent-decoded with `+` as a space, or `None` when absent. A
/// parameter without `=` has the empty value.
fn query_parameter(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

/// `URLSearchParams` decoding: `+` is a space, `%XX` is a byte, and a
/// `%` that starts no valid escape stays literal. Invalid UTF-8 in
/// the decoded bytes becomes replacement characters, as it does there.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// A value of a history record field this module does not name, kept
/// as the JavaScript spread keeps it. Nested arrays and objects are
/// the caller's to carry; no current converter passes any.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordValue {
    Null,
    Boolean(bool),
    Number(f64),
    Text(String),
}

/// The fields a converter may set on a history record, over the
/// defaults. `None` is a field the converter did not pass; an explicit
/// JavaScript `null` or `undefined` override is not distinguished from
/// absence, except where the default is itself `null`
/// (`length_seconds`), where the result is the same.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryRecordFields {
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    /// Milliseconds since the epoch.
    pub published: Option<f64>,
    pub description: Option<String>,
    pub length_seconds: Option<f64>,
    pub watch_progress: Option<f64>,
    pub is_watched: Option<bool>,
    pub is_live: Option<bool>,
    /// JavaScript's `type`, e.g. `"video"`.
    pub type_: Option<String>,
    /// Further fields, in the order the converter passed them.
    pub extra: Vec<(String, RecordValue)>,
}

/// A watch history record. Other apps save less than OpenTubeX, so the
/// fields they lack get defaults: a watched video, titled with its ID,
/// which the History page's repair action replaces. `video_id` is
/// `None` where a converter could not parse one, as the JavaScript
/// record then carries `null` for both the ID and the default title.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRecord {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: String,
    pub author_id: String,
    /// Milliseconds since the epoch.
    pub published: f64,
    /// Milliseconds since the epoch.
    pub time_watched: f64,
    pub description: String,
    pub length_seconds: Option<f64>,
    pub watch_progress: f64,
    pub is_watched: bool,
    pub is_live: bool,
    /// JavaScript's `type`.
    pub type_: String,
    pub extra: Vec<(String, RecordValue)>,
}

/// Builds a history record from its ID, watch time and whichever
/// fields the converter saved, over the defaults.
pub fn history_record(
    video_id: Option<String>,
    time_watched: f64,
    fields: HistoryRecordFields,
) -> HistoryRecord {
    HistoryRecord {
        title: fields.title.or_else(|| video_id.clone()),
        video_id,
        author: fields.author.unwrap_or_default(),
        author_id: fields.author_id.unwrap_or_default(),
        published: fields.published.unwrap_or(0.0),
        time_watched,
        description: fields.description.unwrap_or_default(),
        length_seconds: fields.length_seconds,
        watch_progress: fields.watch_progress.unwrap_or(0.0),
        is_watched: fields.is_watched.unwrap_or(true),
        is_live: fields.is_live.unwrap_or(false),
        type_: fields.type_.unwrap_or_else(|| "video".to_string()),
        extra: fields.extra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_result_defaults_and_copies_unknown_keys() {
        let result = import_result(vec![1, 2]);
        assert_eq!(result.records, vec![1, 2]);
        assert_eq!(result.skipped, 0);
        assert!(result.unknown_keys.is_empty());

        let result = import_result_with(vec!["a"], 3, vec!["extra".to_string()]);
        assert_eq!(result.skipped, 3);
        assert_eq!(result.unknown_keys, vec!["extra".to_string()]);
    }

    #[test]
    fn spaced_times_end_at_now_one_millisecond_apart() {
        let time_at = spaced_times(3.0, 1_000.0);
        assert_eq!(time_at(0.0), 998.0);
        assert_eq!(time_at(1.0), 999.0);
        assert_eq!(time_at(2.0), 1_000.0);

        // One entry is stamped exactly `now`; the formula is kept as
        // written for the counts no converter passes.
        assert_eq!(spaced_times(1.0, 1_000.0)(0.0), 1_000.0);
        assert_eq!(spaced_times(0.0, 1_000.0)(0.0), 1_001.0);
    }

    #[test]
    fn bare_video_ids_and_watch_urls_parse() {
        // The URL shapes of the converter tests.
        for (input, expected) in [
            ("aaaaaaaaaaa", "aaaaaaaaaaa"),
            ("  aaa_DEF-123  ", "aaa_DEF-123"),
            ("https://www.youtube.com/watch?v=aaaaaaaaaaa", "aaaaaaaaaaa"),
            ("https://youtube.com/watch?v=ccccccccccc", "ccccccccccc"),
            ("https://youtu.be/eeeeeeeeeee", "eeeeeeeeeee"),
            (
                "https://music.youtube.com/watch?v=fffffffffff&list=PLx",
                "fffffffffff",
            ),
            ("https://m.youtube.com/watch?v=ggggggggggg", "ggggggggggg"),
            ("https://www.youtu.be/hhhhhhhhhhh?t=3", "hhhhhhhhhhh"),
        ] {
            assert_eq!(
                parse_youtube_video_id(Some(input)).as_deref(),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn shorts_live_and_embed_paths_parse_without_a_v_parameter() {
        for path in ["shorts", "live", "embed"] {
            let url = format!("https://www.youtube.com/{path}/aaaaaaaaaaa?feature=share");
            assert_eq!(
                parse_youtube_video_id(Some(&url)).as_deref(),
                Some("aaaaaaaaaaa"),
                "{url}"
            );
        }
        // A further segment after the ID is fine on these paths, and
        // the `v` parameter wins over the path when both are present.
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com/shorts/aaaaaaaaaaa/extra")).as_deref(),
            Some("aaaaaaaaaaa")
        );
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com/shorts/aaaaaaaaaaa?v=bbbbbbbbbbb"))
                .as_deref(),
            Some("bbbbbbbbbbb")
        );
    }

    #[test]
    fn other_hosts_and_shapes_do_not_parse() {
        for input in [
            "https://example.com/watch?v=ddddddddddd",
            "https://youtube.com.evil.example/watch?v=aaaaaaaaaaa",
            "https://www.www.youtube.com/watch?v=aaaaaaaaaaa",
            "https://youtube.com./watch?v=aaaaaaaaaaa",
            "https://youtube.com/watch",
            "https://youtube.com/watch?v=short",
            "https://youtube.com/watch?v=aaaaaaaaaaaa",
            "https://youtube.com/feed/subscriptions",
            "https://youtu.be/aaaaaaaaaaa/extra",
            "https://youtu.be/",
            "not a url",
            "youtube.com/watch?v=aaaaaaaaaaa",
            "",
            "aaaaaaaaaa",
            "aaaaaaaaaa!",
        ] {
            assert_eq!(parse_youtube_video_id(Some(input)), None, "{input}");
        }
        assert_eq!(parse_youtube_video_id(None), None);
    }

    #[test]
    fn a_present_but_invalid_v_does_not_fall_back_to_the_path() {
        // `??` falls through only when `v` is absent.
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com/shorts/aaaaaaaaaaa?v=")),
            None
        );
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com/shorts/aaaaaaaaaaa?v")),
            None
        );
        // The first `v` wins, as `searchParams.get` returns it.
        assert_eq!(
            parse_youtube_video_id(Some(
                "https://youtube.com/watch?v=aaaaaaaaaaa&v=bbbbbbbbbbb"
            ))
            .as_deref(),
            Some("aaaaaaaaaaa")
        );
    }

    #[test]
    fn url_details_follow_the_javascript_parser() {
        // Host case, port and userinfo are not part of the host check.
        assert_eq!(
            parse_youtube_video_id(Some(
                "https://user@WWW.YouTube.COM:443/watch?v=aaaaaaaaaaa#t=1"
            ))
            .as_deref(),
            Some("aaaaaaaaaaa")
        );
        // Userinfo cannot smuggle a YouTube host past the check.
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com@evil.example/watch?v=aaaaaaaaaaa")),
            None
        );
        // The `v` value is percent-decoded before the ID check.
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com/watch?v=%61aaaaaaaaaa")).as_deref(),
            Some("aaaaaaaaaaa")
        );
        assert_eq!(
            parse_youtube_video_id(Some("https://youtube.com/watch?v=aaaaaaaaaa+")),
            None
        );
    }

    #[test]
    fn history_record_defaults_fill_what_the_export_lacks() {
        let record = history_record(
            Some("aaaaaaaaaaa".to_string()),
            1_600_000_000_000.0,
            HistoryRecordFields::default(),
        );
        assert_eq!(record.video_id.as_deref(), Some("aaaaaaaaaaa"));
        assert_eq!(record.title.as_deref(), Some("aaaaaaaaaaa"));
        assert_eq!(record.author, "");
        assert_eq!(record.author_id, "");
        assert_eq!(record.published, 0.0);
        assert_eq!(record.time_watched, 1_600_000_000_000.0);
        assert_eq!(record.description, "");
        assert_eq!(record.length_seconds, None);
        assert_eq!(record.watch_progress, 0.0);
        assert!(record.is_watched);
        assert!(!record.is_live);
        assert_eq!(record.type_, "video");
        assert!(record.extra.is_empty());
    }

    #[test]
    fn history_record_fields_override_the_defaults() {
        let record = history_record(
            Some("aaaaaaaaaaa".to_string()),
            2_000.0,
            HistoryRecordFields {
                title: Some("A title".to_string()),
                author: Some("An author".to_string()),
                author_id: Some("UCaaaaaaaaaaa".to_string()),
                published: Some(1_000.0),
                length_seconds: Some(600.0),
                watch_progress: Some(300.0),
                is_watched: Some(false),
                is_live: Some(true),
                extra: vec![(
                    "thumbnail".to_string(),
                    RecordValue::Text("https://example.com/t.jpg".to_string()),
                )],
                ..HistoryRecordFields::default()
            },
        );
        assert_eq!(record.title.as_deref(), Some("A title"));
        assert_eq!(record.author, "An author");
        assert_eq!(record.author_id, "UCaaaaaaaaaaa");
        assert_eq!(record.published, 1_000.0);
        assert_eq!(record.length_seconds, Some(600.0));
        assert_eq!(record.watch_progress, 300.0);
        assert!(!record.is_watched);
        assert!(record.is_live);
        assert_eq!(record.extra.len(), 1);
    }

    #[test]
    fn an_unparsed_video_id_stays_null_with_its_title() {
        let record = history_record(None, 2_000.0, HistoryRecordFields::default());
        assert_eq!(record.video_id, None);
        assert_eq!(record.title, None);
    }
}
