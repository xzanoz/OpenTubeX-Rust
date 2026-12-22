//! The `ReelItem` and `ShortsLockupView` branches of
//! `parseLocalPlaylistVideo` in
//! `src/renderer/helpers/api/local-feed-parsers.js`: a Short
//! inside a playlist. `local_grid_video` ported that
//! function's `PlaylistVideo` branch and `local_shorts_parser`
//! the channel-tab `parseShort`; these two were left with the
//! caller, including the view count read out of a lockup's
//! accessibility text when its secondary text is missing.
//!
//! Caller boundary: the youtubei.js nodes stay with the
//! caller, which hands in the fields these branches read.
//! Counts use the English compact abbreviations of
//! `parseCompactNumber`, as in `local_hashtag_header`.
//! No JavaScript unit test covers these branches directly, so
//! the tests follow the source, regex included.

/// A playlist Short, reduced to the fields its branch reads.
/// For a lockup, `thumbnails` is its `thumbnail` URL list and
/// `view_model_thumbnails` its `thumbnail_view_model.image`
/// one, which `getShortsLockupThumbnailUrl` falls back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaylistShort {
    ReelItem {
        id: String,
        title: Option<String>,
        views_text: String,
        thumbnails: Vec<String>,
    },
    ShortsLockupView {
        video_id: String,
        title: Option<String>,
        secondary_text: Option<String>,
        accessibility_text: Option<String>,
        thumbnails: Vec<String>,
        view_model_thumbnails: Vec<String>,
    },
}

/// The video object both branches return. `view_count` is
/// `None` for the source's `null` (and its `NaN`, which the
/// lockup branch already turns into `null`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedPlaylistShort {
    pub video_id: String,
    pub title: Option<String>,
    pub view_count: Option<i64>,
    pub thumbnail_url: Option<String>,
    pub low_resolution_thumbnail_url: Option<String>,
    pub is_short: bool,
    pub length_seconds: String,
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

/// One capture candidate of the accessibility regex at `start`:
/// `\d+(?:[,.]\d+)?\s?(?:[BKMbkm]|thousand|[bm]illion)?` or
/// `no`, longest first as the regex's backtracking tries them.
/// Each candidate is the captured text; the caller checks what
/// follows it.
fn capture_candidates(text: &str, start: usize) -> Vec<&str> {
    let rest = &text[start..];
    let mut candidates = Vec::new();
    if rest.starts_with("no") {
        candidates.push(&rest[..2]);
        return candidates;
    }
    let bytes = rest.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_digit) {
        return candidates;
    }
    let mut ends = Vec::new();
    let mut end = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    ends.push(end);
    if end < bytes.len()
        && matches!(bytes[end], b'.' | b',')
        && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
    {
        let mut fraction_end = end + 1;
        while fraction_end < bytes.len() && bytes[fraction_end].is_ascii_digit() {
            fraction_end += 1;
        }
        ends.insert(0, fraction_end);
    }
    for number_end in ends {
        // The optional single whitespace before the unit, then
        // the unit itself; longest unit first.
        let after = &rest[number_end..];
        let spaced = after
            .chars()
            .next()
            .filter(|c| c.is_whitespace())
            .map(|c| c.len_utf8());
        for gap in [spaced, Some(0)].into_iter().flatten() {
            let unit_text = &after[gap..];
            for unit in ["thousand", "billion", "million"] {
                if unit_text.starts_with(unit) {
                    candidates.push(&rest[..number_end + gap + unit.len()]);
                }
            }
            if unit_text
                .chars()
                .next()
                .is_some_and(|c| "BKMbkm".contains(c))
            {
                candidates.push(&rest[..number_end + gap + 1]);
            }
        }
        candidates.push(&rest[..number_end]);
    }
    candidates
}

/// The capture of
/// `/.*\s+(\d+(?:[,.]\d+)?\s?(?:[BKMbkm]|thousand|[bm]illion)?|no)\s+views?/`
/// on `text`. The greedy `.*` makes it the last match, the
/// capture must follow whitespace, and there is no `i` flag,
/// so `Views` and `Thousand` do not match.
fn accessibility_count_capture(text: &str) -> Option<&str> {
    let mut starts: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
    starts.reverse();
    for start in starts {
        // `.*\s+` before the capture: whitespace right before
        // it, on the same line (`.` does not cross a newline,
        // but the match may start after one).
        let before = &text[..start];
        if !before.chars().next_back().is_some_and(char::is_whitespace) {
            continue;
        }
        for capture in capture_candidates(text, start) {
            let after = &text[start + capture.len()..];
            let trimmed = after.trim_start_matches(char::is_whitespace);
            if trimmed.len() < after.len()
                && (trimmed.starts_with("views") || trimmed.starts_with("view"))
            {
                return Some(capture);
            }
        }
    }
    None
}

/// A lockup's view count: its secondary text when it has one,
/// else the count in its accessibility text, which follows
/// the title. Other languages translate "views", so a count
/// after the title is read even without that word.
fn lockup_view_count(
    title: Option<&str>,
    secondary_text: Option<&str>,
    accessibility_text: Option<&str>,
) -> Option<i64> {
    if let Some(secondary) = secondary_text.filter(|text| !text.is_empty()) {
        return parse_local_subscriber_count(secondary);
    }
    let text = accessibility_text.filter(|text| !text.is_empty())?;
    let title = title.unwrap_or_default();
    let count_text = if !title.is_empty() && text.starts_with(title) {
        &text[title.len()..]
    } else {
        text
    };
    if let Some(count) = accessibility_count_capture(count_text) {
        if count == "no" {
            return Some(0);
        }
        return parse_local_subscriber_count(count);
    }
    if count_text != text && count_text.chars().any(char::is_numeric) {
        return parse_local_subscriber_count(count_text);
    }
    None
}

/// `getShortsLockupThumbnailUrl` at index 0 or -1: the
/// `thumbnail` list when it has entries, else the view
/// model's image list.
fn lockup_thumbnail<'a>(
    thumbnails: &'a [String],
    view_model_thumbnails: &'a [String],
    last: bool,
) -> Option<String> {
    let list = if thumbnails.is_empty() {
        view_model_thumbnails
    } else {
        thumbnails
    };
    if last {
        list.last().cloned()
    } else {
        list.first().cloned()
    }
}

/// The two branches of `parseLocalPlaylistVideo` for Shorts.
pub fn parse_playlist_short(short: &PlaylistShort) -> ParsedPlaylistShort {
    match short {
        PlaylistShort::ReelItem {
            id,
            title,
            views_text,
            thumbnails,
        } => ParsedPlaylistShort {
            video_id: id.clone(),
            title: title.as_deref().map(|text| text.trim().to_string()),
            view_count: parse_local_subscriber_count(views_text),
            thumbnail_url: thumbnails.first().cloned(),
            low_resolution_thumbnail_url: thumbnails.last().cloned(),
            is_short: true,
            length_seconds: String::new(),
        },
        PlaylistShort::ShortsLockupView {
            video_id,
            title,
            secondary_text,
            accessibility_text,
            thumbnails,
            view_model_thumbnails,
        } => ParsedPlaylistShort {
            video_id: video_id.clone(),
            title: title.as_deref().map(|text| text.trim().to_string()),
            view_count: lockup_view_count(
                title.as_deref(),
                secondary_text.as_deref(),
                accessibility_text.as_deref(),
            ),
            thumbnail_url: lockup_thumbnail(thumbnails, view_model_thumbnails, false),
            low_resolution_thumbnail_url: lockup_thumbnail(thumbnails, view_model_thumbnails, true),
            is_short: true,
            length_seconds: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reel() -> PlaylistShort {
        PlaylistShort::ReelItem {
            id: "reel1".to_string(),
            title: Some("  Reel title  ".to_string()),
            views_text: "1.2M views".to_string(),
            thumbnails: vec!["big".to_string(), "small".to_string()],
        }
    }

    fn lockup() -> PlaylistShort {
        PlaylistShort::ShortsLockupView {
            video_id: "lock1".to_string(),
            title: Some("Lockup title".to_string()),
            secondary_text: Some("3.4K views".to_string()),
            accessibility_text: None,
            thumbnails: vec!["big".to_string(), "small".to_string()],
            view_model_thumbnails: vec!["model".to_string()],
        }
    }

    fn lockup_views(
        title: Option<&str>,
        secondary: Option<&str>,
        accessibility: Option<&str>,
    ) -> Option<i64> {
        parse_playlist_short(&PlaylistShort::ShortsLockupView {
            video_id: "x".to_string(),
            title: title.map(str::to_string),
            secondary_text: secondary.map(str::to_string),
            accessibility_text: accessibility.map(str::to_string),
            thumbnails: vec![],
            view_model_thumbnails: vec![],
        })
        .view_count
    }

    #[test]
    fn reel_item_reads_its_views_and_outer_thumbnails() {
        let parsed = parse_playlist_short(&reel());
        assert_eq!(parsed.video_id, "reel1");
        assert_eq!(parsed.title.as_deref(), Some("Reel title"));
        assert_eq!(parsed.view_count, Some(1_200_000));
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("big"));
        assert_eq!(
            parsed.low_resolution_thumbnail_url.as_deref(),
            Some("small")
        );
        assert!(parsed.is_short);
        assert_eq!(parsed.length_seconds, "");
    }

    #[test]
    fn reel_item_with_one_thumbnail_uses_it_twice() {
        let parsed = parse_playlist_short(&PlaylistShort::ReelItem {
            id: "r".to_string(),
            title: None,
            views_text: "No views".to_string(),
            thumbnails: vec!["only".to_string()],
        });
        assert_eq!(parsed.title, None);
        assert_eq!(parsed.view_count, None);
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("only"));
        assert_eq!(parsed.low_resolution_thumbnail_url.as_deref(), Some("only"));
    }

    #[test]
    fn lockup_prefers_its_secondary_text() {
        let parsed = parse_playlist_short(&lockup());
        assert_eq!(parsed.view_count, Some(3400));
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("big"));
        assert_eq!(
            parsed.low_resolution_thumbnail_url.as_deref(),
            Some("small")
        );
        // An unreadable secondary text is null, not a fallback
        // to the accessibility text.
        assert_eq!(
            lockup_views(Some("T"), Some("views"), Some("T, 5 views")),
            None
        );
        // An empty secondary text does fall through.
        assert_eq!(
            lockup_views(Some("T"), Some(""), Some("T, 5 views")),
            Some(5)
        );
    }

    #[test]
    fn lockup_reads_the_count_after_its_title() {
        assert_eq!(
            lockup_views(
                Some("My Short"),
                None,
                Some("My Short, 1.2 thousand views - play Short")
            ),
            Some(1200)
        );
        assert_eq!(
            lockup_views(Some("My Short"), None, Some("My Short, no views")),
            Some(0)
        );
        assert_eq!(
            lockup_views(Some("My Short"), None, Some("My Short, 1 view")),
            Some(1)
        );
        assert_eq!(
            lockup_views(Some("My Short"), None, Some("My Short, 2,5 million views")),
            Some(2_500_000)
        );
    }

    #[test]
    fn the_last_count_in_the_text_wins() {
        // The title itself contains the pattern; the greedy
        // `.*` of the regex takes the later one.
        assert_eq!(
            lockup_views(None, None, Some("Top 10 views, 3.4K views - play Short")),
            Some(3400)
        );
    }

    #[test]
    fn the_regex_is_case_sensitive() {
        // No `i` flag: "Views" does not match, and without the
        // title prefix there is no other-language fallback.
        assert_eq!(lockup_views(None, None, Some("Title, 5 Views")), None);
        assert_eq!(
            lockup_views(None, None, Some("Title, 5 Thousand views")),
            None
        );
    }

    #[test]
    fn other_languages_read_the_count_after_the_title() {
        assert_eq!(
            lockup_views(Some("Mein Short"), None, Some("Mein Short, 1.234 Aufrufe")),
            Some(1234)
        );
        // Without the title prefix, a translated word is not
        // enough on its own.
        assert_eq!(lockup_views(None, None, Some("1.234 Aufrufe")), None);
        // No digits after the title either.
        assert_eq!(
            lockup_views(Some("Mein Short"), None, Some("Mein Short, keine Aufrufe")),
            None
        );
    }

    #[test]
    fn lockup_thumbnails_fall_back_to_the_view_model() {
        let parsed = parse_playlist_short(&PlaylistShort::ShortsLockupView {
            video_id: "x".to_string(),
            title: None,
            secondary_text: None,
            accessibility_text: None,
            thumbnails: vec![],
            view_model_thumbnails: vec!["model-big".to_string(), "model-small".to_string()],
        });
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("model-big"));
        assert_eq!(
            parsed.low_resolution_thumbnail_url.as_deref(),
            Some("model-small")
        );
        assert_eq!(parsed.view_count, None);
    }
}
