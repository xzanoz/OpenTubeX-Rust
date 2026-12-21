//! Port of the pure `parseShort` (and `getShortsLockupAccessibleTitle`)
//! from `src/renderer/helpers/api/local-feed-parsers.js`, with the English
//! compact-number abbreviations of `parseCompactNumber`
//! (`src/renderer/helpers/youtube-text.js`, whose full form derives its
//! patterns from `Intl.NumberFormat` per locale) and
//! `extractNumberFromString` (`src/renderer/helpers/feed-metadata.js`).
//! Thumbnail URL selection stays with the caller, which passes the chosen
//! URLs in. The unit tests below mirror
//! `tests/unit/local-shorts-parser.test.mjs`.

/// A Short as youtubei.js parses it, reduced to the fields `parseShort`
/// reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortInput {
    ReelItem {
        id: String,
        title: Option<String>,
        /// `None` when the views text is empty.
        views_text: Option<String>,
        thumbnails: Vec<String>,
    },
    ShortsLockupView {
        video_id: String,
        primary_text: Option<String>,
        accessibility_text: Option<String>,
        secondary_text: Option<String>,
        thumbnail_url: Option<String>,
        low_resolution_thumbnail_url: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedShort {
    pub video_id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub view_count: Option<i64>,
    pub thumbnail_url: Option<String>,
    pub low_resolution_thumbnail_url: Option<String>,
    pub is_short: bool,
    pub length_seconds: &'static str,
}

/// English compact abbreviations, longest first so `thousand` wins over `t`.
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

/// `parseCompactNumber` for English texts such as `1.2K views`.
fn parse_compact_number(text: &str) -> Option<i64> {
    let normalized = text.trim().to_lowercase();
    let bytes = normalized.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        // (\d+(?:[.,]\d+)?)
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
            // Alphabets need a word end, so that "k" doesn't match "kommentare".
            if rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            // A separator that isn't the decimal one groups digits, as in
            // "1,234K", which leaves three digits after it.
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

/// `parseInt(text.replaceAll(/\D+/g, ''))`; `None` is JavaScript's `NaN`.
fn extract_number_from_string(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn parse_local_subscriber_count(text: &str) -> Option<i64> {
    parse_compact_number(text).or_else(|| extract_number_from_string(text))
}

/// Slim lockups, such as on hashtag pages, only carry the title in their
/// accessibility text, e.g. "Title, 1.2 thousand views - play Short".
fn get_shorts_lockup_accessible_title(accessibility_text: Option<&str>) -> String {
    let text = accessibility_text.unwrap_or("");
    // The last list separator, which other languages write as "、" or "، "
    let end = [", ", "、", "، ", "，"]
        .iter()
        .filter_map(|separator| text.rfind(separator))
        .max();
    match end {
        Some(end) => text[..end].to_string(),
        None => text.to_string(),
    }
}

pub fn parse_short(
    short: &ShortInput,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> ParsedShort {
    let author = channel_name.map(str::to_string);
    let author_id = channel_id.map(str::to_string);
    match short {
        ShortInput::ReelItem {
            id,
            title,
            views_text,
            thumbnails,
        } => ParsedShort {
            video_id: id.clone(),
            title: title.as_deref().map(|title| title.trim().to_string()),
            author,
            author_id,
            view_count: views_text.as_deref().and_then(parse_local_subscriber_count),
            thumbnail_url: thumbnails.first().cloned(),
            low_resolution_thumbnail_url: thumbnails.last().cloned(),
            is_short: true,
            length_seconds: "",
        },
        ShortInput::ShortsLockupView {
            video_id,
            primary_text,
            accessibility_text,
            secondary_text,
            thumbnail_url,
            low_resolution_thumbnail_url,
        } => ParsedShort {
            video_id: video_id.clone(),
            title: Some(
                primary_text
                    .clone()
                    .unwrap_or_else(|| {
                        get_shorts_lockup_accessible_title(accessibility_text.as_deref())
                    })
                    .trim()
                    .to_string(),
            ),
            author,
            author_id,
            view_count: secondary_text
                .as_deref()
                .and_then(parse_local_subscriber_count),
            thumbnail_url: thumbnail_url.clone(),
            low_resolution_thumbnail_url: low_resolution_thumbnail_url.clone(),
            is_short: true,
            length_seconds: "",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_title_of_slim_shorts_lockups_from_their_accessibility_text() {
        // Shape of the Shorts on YouTube's hashtag pages, which omit the primary text.
        let short = ShortInput::ShortsLockupView {
            video_id: "slimshort1".to_string(),
            primary_text: None,
            accessibility_text: Some(
                "Pasta, quick and easy, 1.2 thousand views - play Short".to_string(),
            ),
            secondary_text: Some("1.2K views".to_string()),
            thumbnail_url: None,
            low_resolution_thumbnail_url: None,
        };

        let parsed = parse_short(&short, None, None);
        assert_eq!(parsed.video_id, "slimshort1");
        assert_eq!(parsed.title.as_deref(), Some("Pasta, quick and easy"));
        assert_eq!(parsed.view_count, Some(1200));
    }
}
