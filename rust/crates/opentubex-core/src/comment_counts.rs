//! Local comment counts from `CommentSection.vue`
//! (`getCommentCountText` / `setLocalCommentCount`) with
//! `parseLocalSubscriberCount` from `local-feed-parsers.js`.
//! Tests mirror `tests/unit/comment-counts.test.mjs`.

/// Header fields as youtubei.js exposes them: `comments_count` first,
/// then `count`; each may be plain text or a text object.
#[derive(Debug, Clone, Default)]
pub struct CommentsHeader<'a> {
    pub comments_count: Option<&'a str>,
    pub count: Option<&'a str>,
}

/// `parseCompactNumber(text) ?? extractNumberFromString(text)` for the
/// English forms local headers use: `12K`, `1.2M`, `12,345 Comments`.
pub fn parse_local_subscriber_count(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    // Compact suffix directly after the number, e.g. 12K / 1.2M / 3B.
    let mut number_end = 0;
    for (index, c) in trimmed.char_indices() {
        if c.is_ascii_digit() || matches!(c, '.' | ',') {
            number_end = index + c.len_utf8();
        } else {
            break;
        }
    }
    if number_end > 0 {
        if let Some(suffix) = trimmed[number_end..].chars().next() {
            let exponent = match suffix {
                'K' | 'k' => Some(3),
                'M' | 'm' => Some(6),
                'B' | 'b' => Some(9),
                _ => None,
            };
            if let Some(exponent) = exponent {
                let raw = &trimmed[..number_end];
                // A separator followed by 3 digits groups thousands
                // ("1.234K"); otherwise it is the decimal point.
                let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
                let fraction_len = match raw.rfind(['.', ',']) {
                    Some(pos) if raw.len() - pos - 1 != 3 => raw.len() - pos - 1,
                    _ => 0,
                };
                if let Ok(value) = digits.parse::<u64>() {
                    let scale = exponent - fraction_len as i32;
                    return Some(if scale >= 0 {
                        value * 10u64.pow(scale as u32)
                    } else {
                        (value as f64 / 10f64.powi(-scale)).round() as u64
                    });
                }
            }
        }
    }
    // extractNumberFromString: every digit in the text, concatenated.
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// `setLocalCommentCount`: an empty/missing count text leaves the
/// previous total untouched (`None` stays unknown).
pub fn local_comment_count(header: Option<&CommentsHeader>, previous: Option<u64>) -> Option<u64> {
    let header = header?;
    let Some(count_text) = [header.comments_count, header.count]
        .into_iter()
        .flatten()
        .find(|text| !text.is_empty())
    else {
        return previous;
    };
    parse_local_subscriber_count(count_text).or(previous)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(
        count: Option<&str>,
        comments_count: Option<&str>,
        previous: Option<u64>,
    ) -> Option<u64> {
        local_comment_count(
            Some(&CommentsHeader {
                comments_count,
                count,
            }),
            previous,
        )
    }

    #[test]
    fn falls_back_to_count_text_when_comments_count_is_empty() {
        assert_eq!(read(Some("12,345 Comments"), None, None), Some(12345));
        assert_eq!(read(Some("12,345 Comments"), Some(""), None), Some(12345));
        assert_eq!(
            read(Some("12,345 Comments"), Some("12K"), None),
            Some(12000)
        );
    }

    #[test]
    fn missing_count_stays_unknown_or_preserves_previous() {
        assert_eq!(local_comment_count(None, None), None);
        assert_eq!(read(None, None, Some(12345)), Some(12345));
        assert_eq!(read(Some("0 Comments"), None, Some(12345)), Some(0));
    }
}
