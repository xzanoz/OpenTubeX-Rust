//! What a lockup metadata part's text is, ported from `isViewCountText`,
//! `isStrictViewCountText`, `isPremieresTimeText`, and `isPublishTimeText`
//! (and their regular expressions) in
//! `src/renderer/helpers/api/local-feed-parsers.js`.
//!
//! Caller boundary: the localized checks the English patterns fall back to
//! (`isLocalizedCountText` / `isLocalizedRelativeTime` from
//! `youtube-text.js`, which derive their patterns from the content
//! language) and `parseCompactNumber` stay with the caller, which passes
//! their verdicts in. They are only consulted where the source consults
//! them: a missing text is never a count or a time, whatever the flags say.

/// JavaScript `\s` whitespace, including the byte-order mark.
fn is_js_whitespace(character: char) -> bool {
    character.is_whitespace() || character == '\u{feff}'
}

/// Case-insensitive ASCII-letter match, as the patterns' `i` flag does for
/// the letters they name (the Kelvin sign folds to `k` under it too).
fn letter_eq(character: char, expected: char) -> bool {
    character.eq_ignore_ascii_case(&expected) || (expected == 'k' && character == '\u{212a}')
}

fn starts_with_letters(chars: &[char], word: &str) -> bool {
    chars.len() >= word.len()
        && chars
            .iter()
            .zip(word.chars())
            .all(|(character, expected)| letter_eq(*character, expected))
}

/// `VIEWS_OR_WATCHING_REGEX`:
/// `/\d+(?:\.\d+)?\s?(?:[bkm]|thousand|[bm]illion)?\s(?:views?|watching|waiting)/i`,
/// searched anywhere in the text.
fn is_views_or_watching(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|start| views_or_watching_at(&chars, start))
}

fn views_or_watching_at(chars: &[char], start: usize) -> bool {
    let mut index = start;
    if !chars[index].is_ascii_digit() {
        return false;
    }
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    // The optional fraction, only when digits follow the dot.
    if index + 1 < chars.len() && chars[index] == '.' && chars[index + 1].is_ascii_digit() {
        index += 1;
        while index < chars.len() && chars[index].is_ascii_digit() {
            index += 1;
        }
    }
    // `\s?`, then the optional unit, then the required `\s`. The regex
    // backtracks between them, so try the unit at each position the
    // optional space allows, and with no unit at all.
    let after_number = index;
    for unit_start in [after_number, after_number + 1] {
        if unit_start == after_number + 1
            && !(after_number < chars.len() && is_js_whitespace(chars[after_number]))
        {
            continue;
        }
        for unit_len in unit_lengths(&chars[unit_start.min(chars.len())..]) {
            let space = unit_start + unit_len;
            if space < chars.len()
                && is_js_whitespace(chars[space])
                && ["view", "watching", "waiting"]
                    .iter()
                    .any(|word| starts_with_letters(&chars[space + 1..], word))
            {
                return true;
            }
        }
    }
    false
}

/// The lengths the optional unit `(?:[bkm]|thousand|[bm]illion)?` can take
/// at the start of `chars`, longest first as the regex tries them, always
/// including taking no unit.
fn unit_lengths(chars: &[char]) -> Vec<usize> {
    let mut lengths = Vec::new();
    if starts_with_letters(chars, "thousand") {
        lengths.push("thousand".len());
    }
    if starts_with_letters(chars, "billion") || starts_with_letters(chars, "million") {
        lengths.push("billion".len());
    }
    if chars
        .first()
        .is_some_and(|c| letter_eq(*c, 'b') || letter_eq(*c, 'k') || letter_eq(*c, 'm'))
    {
        lengths.push(1);
    }
    lengths.push(0);
    lengths
}

/// `VIEWS_IN_NUMBER_ONLY`: `/^\d+(\.\d)?[bkm]?$/i` — a bare count, with at
/// most one decimal digit.
fn is_views_in_number_only(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return false;
    }
    if index + 1 < chars.len() && chars[index] == '.' && chars[index + 1].is_ascii_digit() {
        index += 2;
    }
    if index < chars.len()
        && (letter_eq(chars[index], 'b')
            || letter_eq(chars[index], 'k')
            || letter_eq(chars[index], 'm'))
    {
        index += 1;
    }
    index == chars.len()
}

/// Whether a metadata part reads as a view count. `localized_count` is
/// `isLocalizedCountText(text)` for the content language.
pub fn is_view_count_text(text: Option<&str>, localized_count: bool) -> bool {
    let Some(text) = text else {
        return false;
    };
    is_views_or_watching(text) || is_views_in_number_only(text) || localized_count
}

/// Unlike [`is_view_count_text`], doesn't take a channel name with a
/// number, such as "Studio 71", for views: the fallback is whether
/// `parseCompactNumber(text)` parsed (`compact_number_parsed`).
pub fn is_strict_view_count_text(text: &str, compact_number_parsed: bool) -> bool {
    is_views_or_watching(text) || is_views_in_number_only(text) || compact_number_parsed
}

/// `UPCOMING_TIME_REGEX`: `/^(premieres?|scheduled for) /i`.
pub fn is_premieres_time_text(text: Option<&str>) -> bool {
    let Some(text) = text else {
        return false;
    };
    let chars: Vec<char> = text.chars().collect();
    (starts_with_letters(&chars, "premiere")
        && (chars.get(8).is_some_and(|c| *c == ' ')
            || (chars.get(8).is_some_and(|c| letter_eq(*c, 's'))
                && chars.get(9).is_some_and(|c| *c == ' '))))
        || (starts_with_letters(&chars, "scheduled for") && chars.get(13) == Some(&' '))
}

/// `PUBLISH_TIME_REGEX`: `/^(streamed\s+)?\d+\s?\w+\s+ago/i`, with
/// `localized_relative_time` as the `isLocalizedRelativeTime(text)`
/// fallback. `\w` is ASCII letters, digits, and underscore.
pub fn is_publish_time_text(text: Option<&str>, localized_relative_time: bool) -> bool {
    let Some(text) = text else {
        return false;
    };
    is_english_publish_time(text) || localized_relative_time
}

fn is_english_publish_time(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    // The optional `streamed\s+` prefix, or none.
    let starts = if starts_with_letters(&chars, "streamed") {
        let mut index = "streamed".len();
        let spaces_start = index;
        while index < chars.len() && is_js_whitespace(chars[index]) {
            index += 1;
        }
        if index > spaces_start {
            vec![index, 0]
        } else {
            vec![0]
        }
    } else {
        vec![0]
    };
    starts.into_iter().any(|start| {
        let mut index = start;
        if index >= chars.len() || !chars[index].is_ascii_digit() {
            return false;
        }
        while index < chars.len() && chars[index].is_ascii_digit() {
            index += 1;
        }
        // `\s?` then `\w+`: the word may start right after the number, and
        // the regex backtracks its length, so any word end followed by
        // `\s+ago` counts.
        let word_starts = if index < chars.len() && is_js_whitespace(chars[index]) {
            vec![index + 1, index]
        } else {
            vec![index]
        };
        word_starts.into_iter().any(|word_start| {
            let mut end = word_start;
            while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            (word_start + 1..=end).any(|word_end| {
                let mut space = word_end;
                while space < chars.len() && is_js_whitespace(chars[space]) {
                    space += 1;
                }
                space > word_end && starts_with_letters(&chars[space..], "ago")
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_view_counts() {
        for text in [
            "1 view",
            "123 views",
            "1.2K views",
            "3.4 million views",
            "1 thousand views",
            "2B views",
            "57 watching",
            "1.5 waiting",
            "No views • 1.2K views",
        ] {
            assert!(is_view_count_text(Some(text), false), "{text}");
        }
    }

    #[test]
    fn bare_numbers_are_view_counts() {
        for text in ["0", "71", "1.2K", "3M", "4b"] {
            assert!(is_view_count_text(Some(text), false), "{text}");
        }
        // Two decimal digits are not the bare-number shape.
        assert!(!is_view_count_text(Some("1.25K"), false));
        assert!(!is_view_count_text(Some("1."), false));
        assert!(!is_view_count_text(Some("K"), false));
    }

    #[test]
    fn non_counts_are_not_view_counts() {
        for text in ["Studio 71", "1view", "views", "1.2K subscribers", ""] {
            assert!(!is_view_count_text(Some(text), false), "{text}");
        }
        // The localized verdict is the only fallback, and never for no text.
        assert!(is_view_count_text(Some("1,2 Tsd. Aufrufe"), true));
        assert!(!is_view_count_text(None, true));
    }

    #[test]
    fn strict_counts_need_a_compact_number_fallback() {
        assert!(is_strict_view_count_text("1.2K views", false));
        assert!(is_strict_view_count_text("71", false));
        assert!(!is_strict_view_count_text("Studio 71", false));
        assert!(is_strict_view_count_text("1,2 Tsd.", true));
    }

    #[test]
    fn premieres_times() {
        assert!(is_premieres_time_text(Some("Premiere Jan 1, 2027")));
        assert!(is_premieres_time_text(Some("premieres in 2 hours")));
        assert!(is_premieres_time_text(Some("Scheduled for tomorrow")));
        assert!(!is_premieres_time_text(Some("Premiered yesterday")));
        assert!(!is_premieres_time_text(Some("Premiere")));
        assert!(!is_premieres_time_text(Some("Scheduled tomorrow")));
        assert!(!is_premieres_time_text(None));
    }

    #[test]
    fn publish_times() {
        for text in [
            "3 days ago",
            "1 hour ago",
            "Streamed 2 weeks ago",
            "streamed  5 minutes ago",
            "3days ago",
        ] {
            assert!(is_publish_time_text(Some(text), false), "{text}");
        }
        for text in ["3 days", "days ago", "3 ago", "Streamed yesterday", ""] {
            assert!(!is_publish_time_text(Some(text), false), "{text}");
        }
        assert!(is_publish_time_text(Some("vor 3 Tagen"), true));
        assert!(!is_publish_time_text(None, true));
    }
}
