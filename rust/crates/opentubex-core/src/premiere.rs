//! Port of `src/renderer/helpers/premiere.js`.
//! Callers pass the already-read `isLive` / `isLiveContent` fields; reading
//! them off a YouTube.js video-details object stays with the caller, which
//! is the point of the original: it reads them before YouTube.js coerces a
//! missing `isLiveContent` to `false`.
//! Tests mirror the `getLocalPremiereState` cases in
//! `tests/unit/watch-comments.test.mjs`; `isRssUpcomingPremiereCandidate`
//! has no direct unit test, so its tests follow the source branches.

/// The two fields of a local video-details object this module reads.
/// `is_live` is the JavaScript `isLive === true` check, so a missing or
/// non-boolean `isLive` is `false`; `is_live_content` is `None` where the
/// JavaScript value is missing or not a boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalVideoDetails {
    pub is_live: bool,
    pub is_live_content: Option<bool>,
}

/// Whether a local livestream is an upcoming premiere: `Some(true)` for a
/// premiere, `Some(false)` for anything that is not one, and `None` where
/// the JavaScript returns `undefined` (live, but no explicit marker).
pub fn get_local_premiere_state(video_details: Option<&LocalVideoDetails>) -> Option<bool> {
    match video_details {
        Some(details) if details.is_live => details.is_live_content.map(|live| !live),
        _ => Some(false),
    }
}

/// An RSS entry's view count as the JavaScript receives it: text from the
/// feed, a number, or `None` for `null` / `undefined`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RssViewCount<'a> {
    Text(&'a str),
    Number(f64),
}

/// Whether an RSS feed entry can be an upcoming premiere, which RSS shows
/// with at most one view. Kept here rather than with the RSS parser, so the
/// subscription filters load without it.
pub fn is_rss_upcoming_premiere_candidate(view_count: Option<RssViewCount<'_>>) -> bool {
    let count = match view_count {
        Some(RssViewCount::Text(text)) => parse_int(text),
        Some(RssViewCount::Number(number)) => number,
        None => return false,
    };
    count.is_finite() && count <= 1.0
}

/// JavaScript `Number.parseInt(text, 10)`: leading whitespace and a sign,
/// then decimal digits; anything else (including no digits) is `NaN`, and
/// trailing characters are ignored.
fn parse_int(text: &str) -> f64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let digit_count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if digit_count == 0 {
        return f64::NAN;
    }
    sign * digits[..digit_count].parse::<f64>().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(is_live: bool, is_live_content: Option<bool>) -> LocalVideoDetails {
        LocalVideoDetails {
            is_live,
            is_live_content,
        }
    }

    #[test]
    fn only_identifies_a_premiere_from_an_explicit_marker() {
        assert_eq!(
            get_local_premiere_state(Some(&details(true, Some(false)))),
            Some(true)
        );
        assert_eq!(
            get_local_premiere_state(Some(&details(true, Some(true)))),
            Some(false)
        );
        assert_eq!(get_local_premiere_state(Some(&details(true, None))), None);
        assert_eq!(
            get_local_premiere_state(Some(&details(false, None))),
            Some(false)
        );
        assert_eq!(get_local_premiere_state(None), Some(false));
    }

    #[test]
    fn rss_candidate_has_at_most_one_view() {
        assert!(is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Number(0.0)
        )));
        assert!(is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Number(1.0)
        )));
        assert!(!is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Number(2.0)
        )));
        assert!(is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Text("1")
        )));
        assert!(!is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Text("2")
        )));
        assert!(!is_rss_upcoming_premiere_candidate(None));
        assert!(!is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Number(f64::NAN)
        )));
        assert!(!is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Number(f64::INFINITY)
        )));
    }

    #[test]
    fn rss_text_counts_parse_like_parse_int() {
        // parseInt stops at the first non-digit and needs at least one digit.
        assert!(is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Text(" 1 view")
        )));
        assert!(is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Text("-3")
        )));
        assert!(!is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Text("no views")
        )));
        assert!(!is_rss_upcoming_premiere_candidate(Some(
            RssViewCount::Text("")
        )));
    }
}
