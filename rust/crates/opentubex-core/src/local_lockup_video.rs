//! Port of the video branch of `parseLockupView`
//! (`src/renderer/helpers/api/local-feed-parsers.js`), with the English
//! relative-time math of `calculatePublishedDate`
//! (`src/renderer/helpers/feed-metadata.js`).
//! The unit tests below mirror `tests/unit/local-lockup-video.test.mjs`.
//!
//! Caller boundary: youtubei.js nodes are reduced to content type/id,
//! title, metadata-row texts and the duration badge; localized relative
//! times and compact counts beyond the English shapes here stay with the
//! caller, as does the current time.

/// A lockup card reduced to the fields the video branch reads.
#[derive(Clone, Debug, Default)]
pub struct LockupVideo<'a> {
    pub content_type: &'a str,
    pub content_id: Option<&'a str>,
    pub title: Option<&'a str>,
    /// Metadata rows of part texts; badge-only rows are already dropped.
    pub metadata_rows: Vec<Vec<&'a str>>,
    /// Duration badge text, e.g. "4:05".
    pub duration_badge: Option<&'a str>,
    /// Channel the avatar image links to, if any.
    pub image_author_id: Option<&'a str>,
    /// Movie avatar accessibility label, e.g. "Go to channel Sample Studio".
    pub avatar_a11y_label: Option<&'a str>,
    pub channel_id: Option<&'a str>,
    pub channel_name: Option<&'a str>,
    pub now_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLockupVideo {
    pub video_id: String,
    pub title: String,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub view_count: Option<i64>,
    pub published_ms: Option<i64>,
    pub length_seconds: Option<i64>,
    pub is_short: bool,
}

/// `parseLockupView` for MUSIC/SHORT/STATION/VIDEO and MOVIE cards; other
/// content types and cards without an id are dropped.
pub fn parse_lockup_video(card: &LockupVideo) -> Option<ParsedLockupVideo> {
    let video_id = card.content_id.filter(|id| !id.is_empty())?.to_string();
    let title = card
        .title
        .map(|title| title.trim().to_string())
        .unwrap_or_default();
    let length_seconds = card.duration_badge.and_then(duration_seconds);
    if card.content_type == "MOVIE" {
        // The channel comes from the avatar's "Go to channel <name>" label;
        // if the prefix is not there, YouTube changed the format and the
        // text is not trusted.
        let author = card.avatar_a11y_label.and_then(|label| {
            let stripped = strip_go_to_channel(label);
            (stripped != label && !stripped.is_empty()).then(|| stripped.to_string())
        });
        return Some(ParsedLockupVideo {
            video_id,
            title,
            author_id: author
                .as_ref()
                .and(card.image_author_id)
                .or(card.channel_id)
                .map(str::to_string),
            author: author.or_else(|| card.channel_name.map(str::to_string)),
            view_count: None,
            published_ms: None,
            length_seconds,
            is_short: false,
        });
    }
    if !matches!(card.content_type, "MUSIC" | "SHORT" | "STATION" | "VIDEO") {
        return None;
    }

    let rows = &card.metadata_rows;
    let all_parts: Vec<&str> = rows.iter().flatten().copied().collect();
    // The first of several rows is the byline, whose "and 2 more" or
    // "2 Minute Papers" isn't a stat
    let stats_parts: Vec<&str> = if rows.len() >= 2 {
        rows[1..].iter().flatten().copied().collect()
    } else {
        all_parts.clone()
    };
    let view_count = stats_parts
        .iter()
        .find(|part| is_view_count_text(part))
        .and_then(|part| parse_count(part));
    let published_ms = all_parts
        .iter()
        .find(|part| is_publish_time_text(part))
        .and_then(|part| relative_age_ms(part))
        .map(|age| card.now_ms - age);

    // With 2+ rows and no channel endpoint, the uploader is the first part
    // of the first row if it's not views/date text. Channel names such as
    // "Studio 40K" look like abbreviated counts, so those only count as
    // views when the later rows lack the views.
    let mut author = None;
    if rows.len() >= 2 {
        if let Some(first) = rows[0].first() {
            let stats_have_views = stats_parts.iter().any(|part| is_view_count_text(part));
            let first_is_views = is_views_or_watching(first)
                || is_number_only_count(first)
                || (!stats_have_views && parse_compact_count(first).is_some());
            if !first_is_views
                && !is_publish_time_text(first)
                && !first.ends_with("ago")
                && !is_premieres_time_text(first)
            {
                author = Some(first.to_string());
            }
        }
    }
    Some(ParsedLockupVideo {
        video_id,
        title,
        author: author.or_else(|| card.channel_name.map(str::to_string)),
        author_id: card.image_author_id.or(card.channel_id).map(str::to_string),
        view_count,
        published_ms,
        length_seconds,
        is_short: card.content_type == "SHORT",
    })
}

fn strip_go_to_channel(label: &str) -> &str {
    // /go to channel/i, first occurrence, then trim
    let lower = label.to_lowercase();
    match lower.find("go to channel") {
        // The label shape is "Go to channel <name>"; a match elsewhere is
        // left alone, which the caller then rejects as untrusted.
        Some(0) => label["go to channel".len()..].trim(),
        _ => label.trim(),
    }
}

/// `Utils.timeToSeconds` for a duration badge ("4:05", "1:02:03").
pub fn duration_seconds(text: &str) -> Option<i64> {
    if text.is_empty()
        || !text
            .chars()
            .all(|c| c.is_ascii_digit() || c == ':' || c == ',')
    {
        return None;
    }
    let mut seconds = 0i64;
    for part in text.split(':') {
        seconds = seconds * 60 + part.replace(',', "").parse::<i64>().ok()?;
    }
    Some(seconds)
}

/// /^(premieres?|scheduled for) /i
pub fn is_premieres_time_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.starts_with("premiere ")
        || lower.starts_with("premieres ")
        || lower.starts_with("scheduled for ")
}

/// /^(streamed\s+)?\d+\s?\w+\s+ago/i, with a non-breaking space counting
/// as whitespace.
pub fn is_publish_time_text(text: &str) -> bool {
    relative_age_ms(text).is_some() && text.to_lowercase().trim_end().ends_with("ago")
}

/// Age in milliseconds of an English relative time ("57 min ago", "57m
/// ago", "2mo ago", "Streamed 57 min ago"), per `calculatePublishedDate`.
pub fn relative_age_ms(text: &str) -> Option<i64> {
    let normalized: String = text
        .chars()
        .map(|c| if c == '\u{a0}' { ' ' } else { c })
        .collect();
    // /(\d+)\s?([a-z]+)/i
    let bytes = normalized.as_bytes();
    let start = bytes.iter().position(u8::is_ascii_digit)?;
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let amount: i64 = normalized[start..end].parse().ok()?;
    if bytes.get(end) == Some(&b' ') {
        end += 1;
    }
    let unit_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
        end += 1;
    }
    let unit = normalized[unit_start..end].to_lowercase();
    let span = if unit.starts_with("second") || unit == "s" {
        1_000
    } else if unit.starts_with("minute") || unit == "min" || unit == "m" {
        60_000
    } else if unit.starts_with("hour") || unit == "h" {
        3_600_000
    } else if unit.starts_with("day") || unit == "d" {
        86_400_000
    } else if unit.starts_with("week") || unit == "w" {
        604_800_000
    } else if unit.starts_with("month") || unit == "mo" {
        2_592_000_000 // 30 day month
    } else if unit.starts_with("year") || unit == "y" {
        31_556_952_000
    } else {
        return None;
    };
    Some(amount * span)
}

/// /\d+(?:\.\d+)?\s?(?:[bkm]|thousand|[bm]illion)?\s(?:views?|watching|waiting)/i
pub fn is_views_or_watching(text: &str) -> bool {
    let lower = text.to_lowercase();
    [" view", " views", " watching", " waiting"]
        .iter()
        .any(|suffix| {
            lower.find(suffix).is_some_and(|index| {
                lower[..index]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_digit() || "bkmnd".contains(c))
                    && lower[..index].chars().any(|c| c.is_ascii_digit())
            })
        })
}

/// /^\d+(\.\d)?[bkm]?$/i
pub fn is_number_only_count(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    if !chars.next().is_some_and(|c| c.is_ascii_digit()) {
        return false;
    }
    let rest: String = chars.collect();
    let rest = rest.strip_suffix(|c| "bkmBKM".contains(c)).unwrap_or(&rest);
    rest.chars().all(|c| c.is_ascii_digit())
        || rest.split_once('.').is_some_and(|(int, frac)| {
            !int.is_empty()
                && int.chars().all(|c| c.is_ascii_digit())
                && frac.len() == 1
                && frac.chars().all(|c| c.is_ascii_digit())
        })
}

pub fn is_view_count_text(text: &str) -> bool {
    is_views_or_watching(text) || is_number_only_count(text)
}

/// Compact count at the start of the text ("12K", "1.2M views", "123
/// watching"); `None` when the text does not start with a number.
pub fn parse_compact_count(text: &str) -> Option<i64> {
    let trimmed = text.trim_start();
    let mut end = 0;
    for c in trimmed.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    let value: f64 = trimmed[..end].replace(',', "").parse().ok()?;
    let scale = match trimmed[end..].chars().next() {
        Some('k' | 'K') => 1_000.0,
        Some('m' | 'M') => 1_000_000.0,
        Some('b' | 'B') => 1_000_000_000.0,
        _ => 1.0,
    };
    Some((value * scale).round() as i64)
}

fn parse_count(text: &str) -> Option<i64> {
    parse_compact_count(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> LockupVideo<'static> {
        LockupVideo {
            content_type: "VIDEO",
            content_id: Some("sample-video"),
            title: Some("Sample video"),
            metadata_rows: vec![vec!["Sample Channel"], vec!["12K views", "3 days ago"]],
            duration_badge: Some("4:05"),
            image_author_id: Some("UC-sample-channel"),
            now_ms: 1_800_000_000_000,
            ..Default::default()
        }
    }

    #[test]
    fn preserves_a_video_when_its_title_or_metadata_is_missing() {
        for missing_title in [true, false] {
            let mut card = card();
            if missing_title {
                card.title = None;
            } else {
                card.metadata_rows = Vec::new();
                card.title = None;
            }
            card.channel_id = Some("UCfallback");
            card.channel_name = Some("Fallback channel");
            let video = parse_lockup_video(&card).unwrap();
            assert_eq!(video.video_id, "sample-video");
            assert_eq!(video.title, "");
        }
    }

    #[test]
    fn drops_a_card_without_a_video_id() {
        for content_type in ["VIDEO", "SHORT"] {
            let mut card = card();
            card.content_type = content_type;
            card.content_id = None;
            assert_eq!(parse_lockup_video(&card), None);
        }
    }

    #[test]
    fn preserves_the_recommendation_upload_time() {
        // Date.UTC(2026, 9, 11, 12)
        let now = 1_791_720_000_000i64;
        for (label, age) in [
            ("57\u{a0}min ago", 57 * 60_000),
            ("57m ago", 57 * 60_000),
            ("2mo ago", 2 * 2_592_000_000),
            ("Streamed 57\u{a0}min ago", 57 * 60_000),
        ] {
            let mut card = card();
            card.now_ms = now;
            card.metadata_rows = vec![vec!["Sample Channel"], vec!["12K views", label]];
            let video = parse_lockup_video(&card).unwrap();
            assert_eq!(video.published_ms, Some(now - age), "{label}");
        }
    }

    #[test]
    fn preserves_the_recommendation_channel_and_its_view_count() {
        // Including a name that looks like an abbreviated count
        for name in ["Preview Channel", "WatchingToday", "Studio 40K"] {
            let mut card = card();
            card.metadata_rows = vec![vec![name], vec!["12K views", "3 days ago"]];
            let video = parse_lockup_video(&card).unwrap();
            assert_eq!(video.author.as_deref(), Some(name));
            assert_eq!(video.author_id.as_deref(), Some("UC-sample-channel"));
            assert_eq!(video.view_count, Some(12_000));
            assert_eq!(video.length_seconds, Some(245));
        }
    }

    #[test]
    fn keeps_views_as_view_metadata_when_the_uploader_row_is_omitted() {
        for (text, expected) in [("12K", 12_000), ("123 watching", 123)] {
            let mut card = card();
            card.metadata_rows = vec![vec![text]];
            card.image_author_id = None;
            card.channel_id = Some("UCfallback");
            card.channel_name = Some("Fallback Channel");
            let video = parse_lockup_video(&card).unwrap();
            assert_eq!(video.author.as_deref(), Some("Fallback Channel"));
            assert_eq!(video.view_count, Some(expected));
        }
    }

    #[test]
    fn parses_a_movie_recommendation_with_its_channel_from_the_avatar() {
        let mut card = card();
        card.content_type = "MOVIE";
        card.avatar_a11y_label = Some("Go to channel Sample Studio");
        let video = parse_lockup_video(&card).unwrap();
        assert_eq!(video.video_id, "sample-video");
        assert_eq!(video.author.as_deref(), Some("Sample Studio"));
        assert_eq!(video.author_id.as_deref(), Some("UC-sample-channel"));
        assert_eq!(video.length_seconds, Some(245));
    }
}
