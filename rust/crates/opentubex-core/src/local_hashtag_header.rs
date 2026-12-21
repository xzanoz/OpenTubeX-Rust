//! Port of the pure `parseLocalHashtagHeader` from
//! `src/renderer/helpers/api/local-feed-parsers.js`, with the English
//! compact-number abbreviations of `parseCompactNumber`
//! (`src/renderer/helpers/youtube-text.js`, whose full form derives its
//! patterns from `Intl.NumberFormat` per locale) and
//! `extractNumberFromString` (`src/renderer/helpers/feed-metadata.js`).
//! The unit tests below mirror `tests/unit/local-hashtag-header.test.mjs`.

/// The header shapes the parser reads, reduced to their texts: a page
/// header's metadata rows of part texts, or a legacy hashtag header's info
/// text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HashtagHeader {
    PageHeader(Vec<Vec<Option<String>>>),
    Legacy(Option<String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HashtagCounts {
    pub video_count: Option<i64>,
    pub channel_count: Option<i64>,
}

/// English compact abbreviations, longest first so `million` wins over `m`.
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

/// `parseCompactNumber` for English texts such as `47M` or `5.6M`.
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
            // Alphabets need a word end, so that "m" doesn't match "more".
            if rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            // A separator that isn't the decimal one groups digits, as in
            // "1,234K", which leaves three digits after it.
            let is_fraction =
                !fraction.is_empty() && (separator == Some(b'.') || fraction.len() != 3);
            let digits: String = if is_fraction {
                format!("{integer}{fraction}")
            } else {
                format!("{integer}{fraction}")
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect()
            };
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

/// Extracts the video and channel counts from a hashtag page header, e.g.
/// "47M videos • 5.6M channels".
pub fn parse_local_hashtag_header(header: Option<&HashtagHeader>) -> HashtagCounts {
    let mut counts = HashtagCounts::default();

    let texts: Vec<Option<String>> = match header {
        Some(HashtagHeader::PageHeader(rows)) => rows.iter().flatten().cloned().collect(),
        Some(HashtagHeader::Legacy(info_text)) => vec![info_text.clone()],
        None => Vec::new(),
    };

    let segments: Vec<String> = texts
        .iter()
        .flat_map(|text| {
            text.as_deref()
                .map(|text| text.split('•').map(str::to_string).collect::<Vec<_>>())
                .unwrap_or_default()
        })
        .collect();
    for (index, segment) in segments.iter().enumerate() {
        // Other languages translate "videos" and "channels", but keep their order
        let lower = segment.to_lowercase();
        let is_video = if lower.contains("video") {
            Some(true)
        } else if lower.contains("channel") {
            Some(false)
        } else {
            match index {
                0 => Some(true),
                1 => Some(false),
                _ => None,
            }
        };
        if let Some(is_video) = is_video {
            if let Some(count) = parse_local_subscriber_count(segment) {
                if is_video {
                    counts.video_count = Some(count);
                } else {
                    counts.channel_count = Some(count);
                }
            }
        }
    }

    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_header(parts: &[&str]) -> HashtagHeader {
        HashtagHeader::PageHeader(vec![parts
            .iter()
            .map(|part| Some(part.to_string()))
            .collect()])
    }

    #[test]
    fn parses_the_counts_of_a_page_header() {
        assert_eq!(
            parse_local_hashtag_header(Some(&page_header(&["47M videos • 5.6M channels"]))),
            HashtagCounts {
                video_count: Some(47_000_000),
                channel_count: Some(5_600_000),
            }
        );
    }

    #[test]
    fn parses_counts_split_across_page_header_metadata_parts() {
        assert_eq!(
            parse_local_hashtag_header(Some(&page_header(&["1.8K videos", "229 channels"]))),
            HashtagCounts {
                video_count: Some(1800),
                channel_count: Some(229),
            }
        );
    }

    #[test]
    fn parses_the_counts_of_a_legacy_hashtag_header() {
        let header = HashtagHeader::Legacy(Some("1 video • 1 channel".to_string()));
        assert_eq!(
            parse_local_hashtag_header(Some(&header)),
            HashtagCounts {
                video_count: Some(1),
                channel_count: Some(1),
            }
        );
        assert_eq!(parse_local_hashtag_header(None), HashtagCounts::default());
    }
}
