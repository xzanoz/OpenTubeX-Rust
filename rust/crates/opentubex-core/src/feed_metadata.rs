//! Feed metadata text, ported from `src/renderer/helpers/feed-metadata.js`.
//!
//! The localized parsing of `youtube-text.js` stays with the caller: the
//! relative-time span and the compact number it found arrive as arguments,
//! and `now` stands in for `Date.now()`. The unit tests mirror the
//! feed-metadata cases in `tests/unit/youtube-text.test.mjs`,
//! `tests/unit/search-dropdown-hrefs.test.mjs` and
//! `tests/unit/local-watch-metadata.test.mjs`.

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    ranges
        .iter()
        .any(|&(lo, hi)| (lo..=hi).contains(&(c as u32)))
}

fn is_han(c: char) -> bool {
    in_ranges(
        c,
        &[
            (0x3400, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0x20000, 0x2FA1F),
        ],
    )
}

fn is_hangul(c: char) -> bool {
    in_ranges(
        c,
        &[
            (0x1100, 0x11FF),
            (0x3130, 0x318F),
            (0xA960, 0xA97F),
            (0xAC00, 0xD7AF),
            (0xD7B0, 0xD7FF),
        ],
    )
}

fn is_hiragana_katakana_or_ethiopic(c: char) -> bool {
    in_ranges(
        c,
        &[
            (0x1200, 0x137F),
            (0x1380, 0x139F),
            (0x2D80, 0x2DDF),
            (0x3040, 0x309F),
            (0x30A0, 0x30FF),
            (0x31F0, 0x31FF),
            (0xAB00, 0xAB2F),
            (0xFF66, 0xFF9D),
            (0x1B001, 0x1B11F),
        ],
    )
}

/// A letter, mark or number of any script, as the handle pattern's
/// `[\p{L}\p{M}\p{N}_.·-]` class. Marks are the common combining ranges.
fn is_handle_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '_' | '.' | '·' | '-')
        || in_ranges(
            c,
            &[
                (0x0300, 0x036F),
                (0x0483, 0x0489),
                (0x0591, 0x05BD),
                (0x0610, 0x061A),
                (0x064B, 0x065F),
                (0x0670, 0x0670),
                (0x06D6, 0x06DC),
                (0x0E31, 0x0E3A),
                (0x0E47, 0x0E4E),
                (0x1AB0, 0x1AFF),
                (0x1DC0, 0x1DFF),
                (0x20D0, 0x20FF),
                (0x3099, 0x309A),
                (0xFE00, 0xFE0F),
                (0xFE20, 0xFE2F),
            ],
        )
}

/// A handle as typed: 3 to 30 letters and digits from any script, `_`, `-`,
/// `.`, and `·`. Han and Hangul handles can be 1 character long, and
/// Hiragana, Katakana, and Ethiopic ones 2. The `CHANNEL_HANDLE_REGEX`
/// test, leading `@` included.
pub fn is_channel_handle(value: &str) -> bool {
    let Some(handle) = value.strip_prefix('@') else {
        return false;
    };
    let chars: Vec<char> = handle.chars().collect();
    (3..=30).contains(&chars.len()) && chars.iter().all(|&c| is_handle_char(c))
        || (1..=2).contains(&chars.len()) && chars.iter().all(|&c| is_han(c) || is_hangul(c))
        || chars.len() == 2 && chars.iter().all(|&c| is_hiragana_katakana_or_ethiopic(c))
}

/// Servers can send any text in their handle fields, so only handles are
/// kept: the handle including its leading `@`, or `None`.
pub fn normalize_channel_handle(value: Option<&str>) -> Option<String> {
    let handle = value?.trim();
    let rest = handle.strip_prefix('@')?;
    if rest.is_empty()
        || rest
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '@'))
    {
        return None;
    }
    Some(handle.to_string())
}

fn percent_decode(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = segment.get(i + 1..i + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// The handle of a channel URL such as `http://www.youtube.com/@name`,
/// including its leading `@`. Relative URLs resolve against
/// `https://www.youtube.com`, as in the JavaScript.
pub fn channel_handle_from_url(url: Option<&str>) -> Option<String> {
    let url = url?;
    if url.is_empty() {
        return None;
    }
    // The path of the URL, without query or fragment.
    let path = if let Some((_, rest)) = url.split_once("://") {
        match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        }
    } else if let Some(rest) = url.strip_prefix("//") {
        match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        }
    } else {
        url
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    // A relative path resolves under the base's root.
    let segment = if let Some(rest) = path.strip_prefix('/') {
        rest.split('/').next().unwrap_or("")
    } else {
        path.split('/').next().unwrap_or("")
    };
    normalize_channel_handle(Some(&percent_decode(segment)?))
}

/// The publication time of a video from its relative text such as
/// "3 days ago". `localized_time_span` is what the caller's localized
/// parser made of the text, in milliseconds, when it could; the English
/// wording is parsed here either way. `premiere_date` is the scheduled
/// start of an upcoming premiere. All times are epoch milliseconds.
pub fn calculate_published_date(
    published_text: Option<&str>,
    is_live: bool,
    is_upcoming: bool,
    premiere_date: Option<f64>,
    now: f64,
    localized_time_span: Option<f64>,
) -> Option<f64> {
    if is_live {
        return Some(now);
    }
    if is_upcoming {
        // Should never happen without a date, but always return a number.
        return Some(premiere_date.unwrap_or(now));
    }
    let published_text = published_text.filter(|text| !text.is_empty())?;
    if let Some(span) = localized_time_span {
        return Some(now - span);
    }
    let (amount, time_frame) = published_text_match(published_text)?;
    let time_frame = time_frame.to_lowercase();
    // A 30 day month being used, and the year of 365.2425 days.
    let unit_ms = if time_frame.starts_with("second") || time_frame == "s" {
        1_000.0
    } else if time_frame.starts_with("minute") || time_frame == "min" || time_frame == "m" {
        60_000.0
    } else if time_frame.starts_with("hour") || time_frame == "h" {
        3_600_000.0
    } else if time_frame.starts_with("day") || time_frame == "d" {
        86_400_000.0
    } else if time_frame.starts_with("week") || time_frame == "w" {
        604_800_000.0
    } else if time_frame.starts_with("month") || time_frame == "mo" {
        2_592_000_000.0
    } else if time_frame.starts_with("year") || time_frame == "y" {
        31_556_952_000.0
    } else {
        return None;
    };
    Some(now - amount * unit_ms)
}

/// The first `/(\d+)\s?([a-z]+)/i` match: a number, at most one whitespace,
/// and the letters after it.
fn published_text_match(text: &str) -> Option<(f64, &str)> {
    let bytes = text.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let mut unit_start = end;
        if unit_start < bytes.len() && (bytes[unit_start] as char).is_whitespace() {
            unit_start += 1;
        }
        let mut unit_end = unit_start;
        while unit_end < bytes.len() && bytes[unit_end].is_ascii_alphabetic() {
            unit_end += 1;
        }
        if unit_end > unit_start {
            let amount: f64 = text[start..end].parse().ok()?;
            return Some((amount, &text[unit_start..unit_end]));
        }
    }
    None
}

/// The value of a decimal digit of any script, as the text normalization
/// maps native digits to ASCII before the number is read.
fn native_digit(c: char) -> Option<u32> {
    const BLOCKS: &[u32] = &[
        0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66,
        0x0CE6, 0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946,
        0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0,
        0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    let code = c as u32;
    BLOCKS
        .iter()
        .find(|&&base| (base..base + 10).contains(&code))
        .map(|base| code - base)
}

/// The number in a string, all its digits read as one: `NaN` for a
/// non-string or a string without digits.
pub fn extract_number_from_string(value: Option<&str>) -> f64 {
    let Some(value) = value else {
        return f64::NAN;
    };
    let mut number: Option<f64> = None;
    for c in value.chars() {
        if let Some(digit) = native_digit(c) {
            number = Some(number.unwrap_or(0.0) * 10.0 + digit as f64);
        }
    }
    number.unwrap_or(f64::NAN)
}

/// Parses view counts such as "1,234 views", "1.2M views" or
/// "1,2 Mio. Aufrufe". `compact_number` is what the caller's localized
/// parser made of the text, when it could; `NaN` when the text has no
/// number, such as for "Views unavailable".
pub fn parse_view_count_text(text: &str, compact_number: Option<f64>) -> f64 {
    if text.trim().to_lowercase() == "no views" {
        return 0.0;
    }
    compact_number.unwrap_or_else(|| extract_number_from_string(Some(text)))
}

/// Escapes HTML tags to avoid XSS.
pub fn escape_html(untrusted: &str) -> String {
    untrusted
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: f64 = 86_400_000.0;
    const NOW: f64 = 1_700_000_000_000.0;

    #[test]
    fn handles_as_typed_follow_the_pattern() {
        assert!(is_channel_handle("@some.channel-1_x"));
        assert!(is_channel_handle("@abc"));
        assert!(!is_channel_handle("@ab"));
        assert!(!is_channel_handle(&format!("@{}", "a".repeat(31))));
        assert!(!is_channel_handle("somechannel"));
        assert!(!is_channel_handle("@has space"));
        assert!(!is_channel_handle("@has/slash"));
        // Han and Hangul handles can be one character, kana and Ethiopic two.
        assert!(is_channel_handle("@漢"));
        assert!(is_channel_handle("@한글"));
        assert!(!is_channel_handle("@あ"));
        assert!(is_channel_handle("@あい"));
        assert!(is_channel_handle("@ሰላ"));
        assert!(!is_channel_handle("@ሰ"));
    }

    #[test]
    fn only_handles_are_kept_from_server_text_and_urls() {
        assert_eq!(
            normalize_channel_handle(Some("  @name  ")),
            Some("@name".to_string())
        );
        for value in [
            None,
            Some(""),
            Some("name"),
            Some("@"),
            Some("@a b"),
            Some("@a/b"),
            Some("@@a"),
        ] {
            assert_eq!(normalize_channel_handle(value), None, "{value:?}");
        }
        assert_eq!(
            channel_handle_from_url(Some("http://www.youtube.com/@name")),
            Some("@name".to_string())
        );
        assert_eq!(
            channel_handle_from_url(Some("https://www.youtube.com/@name/videos?x=1")),
            Some("@name".to_string())
        );
        assert_eq!(
            channel_handle_from_url(Some("/@name")),
            Some("@name".to_string())
        );
        assert_eq!(
            channel_handle_from_url(Some("https://www.youtube.com/channel/UC123")),
            None
        );
        assert_eq!(channel_handle_from_url(Some("")), None);
        assert_eq!(channel_handle_from_url(None), None);
        assert_eq!(
            channel_handle_from_url(Some("https://www.youtube.com/%40caf%C3%A9")),
            Some("@café".to_string())
        );
        assert_eq!(
            channel_handle_from_url(Some("https://www.youtube.com/@%zz")),
            None
        );
    }

    #[test]
    fn relative_publication_times_parse_in_english_and_localized() {
        let published = |text, span| calculate_published_date(text, false, false, None, NOW, span);
        assert_eq!(published(Some("3 days ago"), None), Some(NOW - 3.0 * DAY));
        assert_eq!(
            published(Some("Streamed 2 weeks ago"), None),
            Some(NOW - 14.0 * DAY)
        );
        assert_eq!(
            published(Some("11 hours ago"), None),
            Some(NOW - 11.0 * 3_600_000.0)
        );
        assert_eq!(published(Some("1 second ago"), None), Some(NOW - 1_000.0));
        assert_eq!(
            published(Some("5 min ago"), None),
            Some(NOW - 5.0 * 60_000.0)
        );
        assert_eq!(
            published(Some("6 months ago"), None),
            Some(NOW - 6.0 * 30.0 * DAY)
        );
        assert_eq!(
            published(Some("2 years ago"), None),
            Some(NOW - 2.0 * 31_556_952_000.0)
        );
        // The localized span wins where the caller found one.
        assert_eq!(
            published(Some("vor 3 Tagen"), Some(3.0 * DAY)),
            Some(NOW - 3.0 * DAY)
        );
        // A view count is not a publication time.
        assert_eq!(published(Some("35.538 Aufrufe"), None), None);
        assert_eq!(published(Some(""), None), None);
        assert_eq!(published(None, None), None);
    }

    #[test]
    fn live_and_upcoming_videos_publish_now_or_at_the_premiere() {
        assert_eq!(
            calculate_published_date(None, true, false, None, NOW, None),
            Some(NOW)
        );
        assert_eq!(
            calculate_published_date(None, false, true, Some(NOW + DAY), NOW, None),
            Some(NOW + DAY)
        );
        assert_eq!(
            calculate_published_date(None, false, true, None, NOW, None),
            Some(NOW)
        );
    }

    #[test]
    fn view_counts_fall_back_to_the_digits_in_the_text() {
        assert_eq!(parse_view_count_text("No views", None), 0.0);
        assert_eq!(parse_view_count_text("  no views ", None), 0.0);
        assert_eq!(parse_view_count_text("35.538 Aufrufe", None), 35538.0);
        assert_eq!(parse_view_count_text("1,234 views", None), 1234.0);
        // Native digits read as their values.
        assert_eq!(parse_view_count_text("١٢٣ مشاهدة", None), 123.0);
        // The localized compact number wins where the caller found one.
        assert_eq!(
            parse_view_count_text("1,2 Mio. Aufrufe", Some(1_200_000.0)),
            1_200_000.0
        );
        assert!(parse_view_count_text("Views unavailable", None).is_nan());
        assert!(extract_number_from_string(None).is_nan());
        assert_eq!(extract_number_from_string(Some("a1b2")), 12.0);
    }

    #[test]
    fn html_is_escaped() {
        assert_eq!(
            escape_html("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&apos;&amp;&apos;&lt;/a&gt;"
        );
        assert_eq!(escape_html("plain"), "plain");
    }
}
