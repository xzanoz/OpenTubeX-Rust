//! The `CHANNEL` branch of `parseLockupView` in
//! `src/renderer/helpers/api/local-feed-parsers.js`: the TV
//! search's channel lockups, a row with the handle and a row
//! with the subscriber count. The video, playlist, and movie
//! branches are ported in `local_lockup_video` and
//! `local_playlist_types`; this one was left with the caller.
//!
//! Caller boundary: the youtubei.js lockup stays with the
//! caller, which hands in its content ID, title text, the
//! metadata rows' part texts, and the content images. Counts
//! use the English compact abbreviations of
//! `parseCompactNumber`, as in `local_hashtag_header`.
//! No JavaScript unit test covers this branch directly, so
//! the tests follow the source.

/// A channel lockup, reduced to the fields the branch reads.
/// `rows` are the metadata rows' part texts; `images` are the
/// content image's `(width, url)` pairs in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockupChannel {
    pub content_id: Option<String>,
    pub title: Option<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub images: Vec<(i64, String)>,
}

/// The channel object the branch returns. `videos` is always
/// `None` and `description_short` always empty, as in the
/// source; `subscribers` and `handle` are `None` for its
/// `null`s.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedLockupChannel {
    pub thumbnail: String,
    pub name: String,
    pub id: String,
    pub subscribers: Option<i64>,
    pub videos: Option<i64>,
    pub handle: Option<String>,
    pub description_short: String,
}

/// English compact abbreviations, longest first so `million`
/// wins over `m`, as in `local_hashtag_header`.
const ABBREVIATIONS: [(&str, u32); 8] = [
    ("thousand", 3),
    ("million", 6),
    ("billion", 9),
    ("trillion", 12),
    ("k", 3),
    ("m", 6),
    ("b", 9),
    ("t", 12),
];

/// `parseCompactNumber` for English texts such as `1.2M`.
fn parse_compact_number(text: &str) -> Option<i64> {
    let normalized = text.trim().to_lowercase();
    let bytes = normalized.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let integer = &normalized[start..end];
        let mut fraction = "";
        let mut separator = None;
        if end < bytes.len()
            && matches!(bytes[end], b'.' | b',')
            && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
        {
            separator = Some(bytes[end]);
            let fraction_start = end + 1;
            end = fraction_start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            fraction = &normalized[fraction_start..end];
        }
        let after_number = normalized[end..].trim_start();
        for (abbreviation, exponent) in ABBREVIATIONS {
            let Some(rest) = after_number.strip_prefix(abbreviation) else {
                continue;
            };
            if rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            let is_fraction =
                !fraction.is_empty() && (separator == Some(b'.') || fraction.len() != 3);
            let digits = format!("{integer}{fraction}");
            let scale = exponent as i64
                - if is_fraction {
                    fraction.len() as i64
                } else {
                    0
                };
            let value: i64 = digits.parse().ok()?;
            return Some(if scale >= 0 {
                value * 10_i64.pow(scale as u32)
            } else {
                (value as f64 / 10_f64.powi(-scale as i32)).round() as i64
            });
        }
    }
    None
}

/// `parseLocalSubscriberCount`: the compact number, else
/// `extractNumberFromString`'s digits only; `None` is `NaN`.
pub fn parse_local_subscriber_count(text: &str) -> Option<i64> {
    parse_compact_number(text).or_else(|| {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// The `CHANNEL` branch. `None` when the lockup has no
/// content ID, as the source returns null.
pub fn parse_lockup_channel(lockup: &LockupChannel) -> Option<ParsedLockupChannel> {
    let id = lockup
        .content_id
        .as_deref()
        .filter(|id| !id.is_empty())?
        .to_string();
    // Part texts, trimmed, with the empty ones dropped.
    let parts: Vec<&str> = lockup
        .rows
        .iter()
        .flatten()
        .filter_map(|part| part.as_deref())
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let handle = parts
        .iter()
        .find(|part| part.starts_with('@'))
        .map(|part| part.to_string());
    let subscribers = parts
        .iter()
        .filter(|part| !part.starts_with('@'))
        .find_map(|part| parse_local_subscriber_count(part));
    // The widest image; the source's reduce keeps the earlier
    // one on a tie and starts from the first.
    let thumbnail = lockup
        .images
        .iter()
        .reduce(|best, image| if image.0 > best.0 { image } else { best })
        .map(|image| match image.1.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => image.1.clone(),
        })
        .unwrap_or_default();
    Some(ParsedLockupChannel {
        thumbnail,
        name: lockup
            .title
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_string(),
        id,
        subscribers,
        videos: None,
        handle,
        description_short: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lockup() -> LockupChannel {
        LockupChannel {
            content_id: Some("UCchannel".to_string()),
            title: Some("  A Channel  ".to_string()),
            rows: vec![
                vec![Some("@achannel".to_string())],
                vec![Some("1.2M subscribers".to_string())],
            ],
            images: vec![
                (88, "//yt3.example/small.jpg".to_string()),
                (176, "//yt3.example/large.jpg".to_string()),
            ],
        }
    }

    #[test]
    fn reads_handle_subscribers_and_the_widest_thumbnail() {
        let parsed = parse_lockup_channel(&lockup()).unwrap();
        assert_eq!(parsed.id, "UCchannel");
        assert_eq!(parsed.name, "A Channel");
        assert_eq!(parsed.handle.as_deref(), Some("@achannel"));
        assert_eq!(parsed.subscribers, Some(1_200_000));
        assert_eq!(parsed.videos, None);
        assert_eq!(parsed.thumbnail, "https://yt3.example/large.jpg");
        assert_eq!(parsed.description_short, "");
    }

    #[test]
    fn without_a_content_id_it_is_null() {
        let mut input = lockup();
        input.content_id = None;
        assert_eq!(parse_lockup_channel(&input), None);
        input.content_id = Some(String::new());
        assert_eq!(parse_lockup_channel(&input), None);
    }

    #[test]
    fn parts_are_trimmed_and_empty_ones_dropped() {
        let mut input = lockup();
        input.rows = vec![vec![
            None,
            Some("   ".to_string()),
            Some("  @handle  ".to_string()),
            Some(" 42 subscribers ".to_string()),
        ]];
        let parsed = parse_lockup_channel(&input).unwrap();
        assert_eq!(parsed.handle.as_deref(), Some("@handle"));
        assert_eq!(parsed.subscribers, Some(42));
    }

    #[test]
    fn the_first_handle_and_first_readable_count_win() {
        let mut input = lockup();
        input.rows = vec![vec![
            Some("@first".to_string()),
            Some("@second".to_string()),
            Some("No subscribers".to_string()),
            Some("3.4K subscribers".to_string()),
            Some("9K subscribers".to_string()),
        ]];
        let parsed = parse_lockup_channel(&input).unwrap();
        assert_eq!(parsed.handle.as_deref(), Some("@first"));
        assert_eq!(parsed.subscribers, Some(3400));
    }

    #[test]
    fn a_handle_with_digits_is_not_the_subscriber_count() {
        let mut input = lockup();
        input.rows = vec![vec![Some("@studio71".to_string())]];
        let parsed = parse_lockup_channel(&input).unwrap();
        assert_eq!(parsed.handle.as_deref(), Some("@studio71"));
        assert_eq!(parsed.subscribers, None);
    }

    #[test]
    fn thumbnail_ties_keep_the_earlier_image() {
        let mut input = lockup();
        input.images = vec![
            (176, "https://example/first.jpg".to_string()),
            (176, "https://example/second.jpg".to_string()),
            (88, "https://example/small.jpg".to_string()),
        ];
        assert_eq!(
            parse_lockup_channel(&input).unwrap().thumbnail,
            "https://example/first.jpg"
        );
    }

    #[test]
    fn only_a_leading_double_slash_becomes_https() {
        let mut input = lockup();
        input.images = vec![(88, "https://example/a//b.jpg".to_string())];
        assert_eq!(
            parse_lockup_channel(&input).unwrap().thumbnail,
            "https://example/a//b.jpg"
        );
        input.images = vec![];
        assert_eq!(parse_lockup_channel(&input).unwrap().thumbnail, "");
    }

    #[test]
    fn missing_title_and_rows_default_empty() {
        let input = LockupChannel {
            content_id: Some("UCx".to_string()),
            ..Default::default()
        };
        let parsed = parse_lockup_channel(&input).unwrap();
        assert_eq!(parsed.name, "");
        assert_eq!(parsed.handle, None);
        assert_eq!(parsed.subscribers, None);
    }
}
