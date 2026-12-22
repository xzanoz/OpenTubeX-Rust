//! Loading the `/next` data when YouTube refuses it, ported from
//! `retryRefusedWatchNext`, `loadWatchNext`, and
//! `getWatchPageNextResponse` in `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the `/next` request, the watch page fetch, and
//! `sessionStorage` stay with the caller, which reports each
//! attempt's outcome and the stored timestamps, and writes the
//! timestamps these decisions name. Whether a failure classifies as
//! an HTTP refusal is the caller's `classifyRequestFailure`.
//! `now_ms` is `Date.now()`. No JavaScript unit test covers this
//! loading directly, so the tests follow the source branches.

/// When YouTube refused `/next`, later videos read its data from the
/// watch page for this long instead of waiting for another refusal,
/// which takes it several seconds.
pub const WATCH_NEXT_REFUSAL_MEMORY_MS: i64 = 10 * 60_000;
/// The `sessionStorage` key the last refusal time is kept under.
pub const WATCH_NEXT_REFUSED_KEY: &str = "watchNextRefused";
/// The `sessionStorage` key the last captcha fallback is kept
/// under: the watch page only redirects to the captcha for a while
/// once it did.
pub const PLAYER_HTML_HOMEPAGE_FALLBACK_KEY: &str = "playerHtmlHomepageFallback";
/// How long the watch page is left alone after a captcha fallback.
pub const WATCH_PAGE_RETRY_DELAY_MS: i64 = 10 * 60_000;

/// `Number(sessionStorage.getItem(key))` for a stored timestamp: a
/// missing value is `null`, which numbers to zero, and a malformed
/// one is NaN, which no comparison calls recent.
fn stored_timestamp_ms(stored: Option<&str>) -> f64 {
    match stored {
        None => 0.0,
        Some(value) if value.trim().is_empty() => 0.0,
        Some(value) => value.trim().parse().unwrap_or(f64::NAN),
    }
}

/// Whether `/next` is requested first: yes when the last refusal is
/// at least [`WATCH_NEXT_REFUSAL_MEMORY_MS`] old, or never happened.
/// A refusal exactly at the limit no longer holds later videos back,
/// while a malformed memory is NaN and holds them back for good,
/// exactly as the source's comparison reads.
pub fn watch_next_requested_first(last_refused: Option<&str>, now_ms: i64) -> bool {
    now_ms as f64 - stored_timestamp_ms(last_refused) >= WATCH_NEXT_REFUSAL_MEMORY_MS as f64
}

/// Whether a `/next` attempt's failure is remembered as a refusal:
/// only an HTTP refusal, and every one restarts the time that later
/// videos skip `/next` for. The caller then stores `now` under
/// [`WATCH_NEXT_REFUSED_KEY`].
pub fn refusal_is_remembered(classified_http: bool) -> bool {
    classified_http
}

/// `retryRefusedWatchNext`: whether a failed attempt is retried,
/// given the retries left. Only HTTP refusals retry, as YouTube
/// often answers a later attempt from a throttled address; any
/// other failure, and a refusal with no retries left, is thrown.
pub fn retry_refused_watch_next(retries_left: i64, classified_http: bool) -> bool {
    retries_left != 0 && classified_http
}

/// What `loadWatchNext` does after its first phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchNextPlan {
    /// The first `/next` request answered; its data stands.
    UseFirstResponse,
    /// Read the data from the watch page next, then fall back to
    /// retrying `/next` this many more times when the page has
    /// none: without the watch page, `/next` gets three attempts in
    /// all, counting the first when there was one.
    WatchPageThenRetry { retries: i64 },
    /// The failure is not an HTTP refusal, so it is thrown at once
    /// and the watch page is never read.
    Throw,
}

/// `loadWatchNext`'s ordering. When `/next` was requested first and
/// answered, that stands. When it refused over HTTP, or was skipped
/// because a refusal is still remembered, the watch page is read;
/// its data, when it has the video's metadata, stands, and without
/// it `/next` is retried through [`retry_refused_watch_next`].
pub fn watch_next_plan(
    requested_first: bool,
    first_outcome: Option<WatchNextAttempt>,
) -> WatchNextPlan {
    match (requested_first, first_outcome) {
        (true, Some(WatchNextAttempt::Answered)) => WatchNextPlan::UseFirstResponse,
        (true, Some(WatchNextAttempt::Failed { classified_http })) => {
            if classified_http {
                WatchNextPlan::WatchPageThenRetry { retries: 1 }
            } else {
                WatchNextPlan::Throw
            }
        }
        // Skipped outright, or (which the source cannot produce) no
        // outcome to judge: the watch page goes first and `/next`
        // keeps both of its retries.
        _ => WatchNextPlan::WatchPageThenRetry { retries: 2 },
    }
}

/// How one `/next` attempt ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchNextAttempt {
    Answered,
    Failed { classified_http: bool },
}

/// Whether the watch page may be read for its `/next` data: not
/// within [`WATCH_PAGE_RETRY_DELAY_MS`] of the last captcha
/// fallback. Exactly at the delay it may.
pub fn watch_page_next_allowed(last_fallback: Option<&str>, now_ms: i64) -> bool {
    now_ms as f64 - stored_timestamp_ms(last_fallback) >= WATCH_PAGE_RETRY_DELAY_MS as f64
}

/// The watch page URL whose embedded `/next` data is read, in the
/// session's language.
pub fn watch_page_next_url(video_id: &str, language: &str) -> String {
    format!(
        "https://www.youtube.com/watch?v={video_id}&bpctr=9999999999&has_verified=1&hl={language}"
    )
}

/// The `ytInitialData` JSON text embedded in a watch page, as the
/// source's regular expression finds it: `window["ytInitialData"]`,
/// `window['ytInitialData']`, or the bare name, assigned an object
/// on one line. The match is not greedy, so it ends at the first
/// `};` after the opening brace, exactly as in the source; a page
/// without the assignment, or with it spread over lines, has none.
/// Parsing the JSON stays with the caller.
pub fn extract_yt_initial_data(html: &str) -> Option<&str> {
    for line in html.split('\n') {
        if let Some(data) = extract_from_line(line) {
            return Some(data);
        }
    }
    None
}

fn extract_from_line(line: &str) -> Option<&str> {
    // (?:window\s*\[\s*["']ytInitialData["']\s*\]|ytInitialData)\s*=\s*(\{.+?\});
    let mut search_from = 0;
    while let Some(found) = line[search_from..].find("ytInitialData") {
        let name_start = search_from + found;
        let after_name = name_start + "ytInitialData".len();
        // The window[...] form closes the bracket after the name;
        // the bare form assigns right away. Both allow whitespace.
        let rest = line[after_name..].trim_start();
        let rest = if let Some(after_quote) = rest.strip_prefix(['"', '\'']) {
            match after_quote.trim_start().strip_prefix(']') {
                Some(after_bracket) => after_bracket.trim_start(),
                None => {
                    search_from = after_name;
                    continue;
                }
            }
        } else {
            rest
        };
        let Some(assigned) = rest.strip_prefix('=') else {
            search_from = after_name;
            continue;
        };
        let assigned = assigned.trim_start();
        if !assigned.starts_with('{') {
            search_from = after_name;
            continue;
        }
        // \{.+?\}); : at least one character, up to the first "};".
        let inner = &assigned[1..];
        if let Some(end) = inner.find("};") {
            if end > 0 {
                return Some(&assigned[..end + 2]);
            }
        }
        search_from = after_name;
    }
    None
}

/// Whether the watch page's data carries the video's metadata: its
/// `contents.twoColumnWatchNextResults.results.results.contents`
/// is a non-empty list. The caller walks that path and passes the
/// list's length, or `None` when any step is missing or not a list.
pub fn watch_page_next_usable(contents_len: Option<usize>) -> bool {
    matches!(contents_len, Some(len) if len > 0)
}

/// Whether a failed watch page read is remembered as a captcha
/// fallback, under [`PLAYER_HTML_HOMEPAGE_FALLBACK_KEY`]: only an IP
/// block, and not when the page merely redirected to the video's
/// post, which is not a captcha. `post_id_found` is whether the
/// caller resolved the video to a post after a redirect.
pub fn captcha_fallback_is_remembered(
    is_ip_block: bool,
    is_redirect: bool,
    post_id_found: bool,
) -> bool {
    is_ip_block && !(is_redirect && post_id_found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remembered_refusal_holds_next_back_for_ten_minutes() {
        // Never refused requests first; a malformed memory is NaN
        // and never lets /next go first again.
        assert!(watch_next_requested_first(None, 1_000_000));
        assert!(!watch_next_requested_first(Some("soon"), 1_000_000));
        assert!(!watch_next_requested_first(Some("1000000"), 1_000_000));
        assert!(!watch_next_requested_first(
            Some("1000000"),
            1_000_000 + WATCH_NEXT_REFUSAL_MEMORY_MS - 1
        ));
        // Exactly at the limit, /next is tried first again.
        assert!(watch_next_requested_first(
            Some("1000000"),
            1_000_000 + WATCH_NEXT_REFUSAL_MEMORY_MS
        ));
        assert!(refusal_is_remembered(true));
        assert!(!refusal_is_remembered(false));
    }

    #[test]
    fn only_http_refusals_retry_and_only_while_retries_last() {
        assert!(retry_refused_watch_next(2, true));
        assert!(retry_refused_watch_next(1, true));
        assert!(!retry_refused_watch_next(0, true));
        assert!(!retry_refused_watch_next(2, false));
        assert!(!retry_refused_watch_next(0, false));
    }

    #[test]
    fn the_watch_page_follows_a_refusal_and_precedes_the_retries() {
        assert_eq!(
            watch_next_plan(true, Some(WatchNextAttempt::Answered)),
            WatchNextPlan::UseFirstResponse
        );
        // Refused first: the page, then one retry, three attempts
        // in all.
        assert_eq!(
            watch_next_plan(
                true,
                Some(WatchNextAttempt::Failed {
                    classified_http: true
                })
            ),
            WatchNextPlan::WatchPageThenRetry { retries: 1 }
        );
        // A failure that is not a refusal throws at once.
        assert_eq!(
            watch_next_plan(
                true,
                Some(WatchNextAttempt::Failed {
                    classified_http: false
                })
            ),
            WatchNextPlan::Throw
        );
        // Skipped for a remembered refusal: the page first, then
        // both retries.
        assert_eq!(
            watch_next_plan(false, None),
            WatchNextPlan::WatchPageThenRetry { retries: 2 }
        );
    }

    #[test]
    fn the_watch_page_rests_after_a_captcha_fallback() {
        assert!(watch_page_next_allowed(None, 1_000_000));
        assert!(!watch_page_next_allowed(Some("1000000"), 1_000_000));
        assert!(!watch_page_next_allowed(
            Some("1000000"),
            1_000_000 + WATCH_PAGE_RETRY_DELAY_MS - 1
        ));
        assert!(watch_page_next_allowed(
            Some("1000000"),
            1_000_000 + WATCH_PAGE_RETRY_DELAY_MS
        ));
        assert_eq!(
            watch_page_next_url("video1", "en"),
            "https://www.youtube.com/watch?v=video1&bpctr=9999999999&has_verified=1&hl=en"
        );
    }

    #[test]
    fn yt_initial_data_is_extracted_in_its_three_forms() {
        assert_eq!(
            extract_yt_initial_data("<script>var ytInitialData = {\"contents\":{}};</script>"),
            Some("{\"contents\":{}}")
        );
        assert_eq!(
            extract_yt_initial_data("window[\"ytInitialData\"] = {\"a\":1};"),
            Some("{\"a\":1}")
        );
        assert_eq!(
            extract_yt_initial_data("window [ 'ytInitialData' ]={\"a\":1};"),
            Some("{\"a\":1}")
        );
        // The match ends at the first "};", not the last.
        assert_eq!(
            extract_yt_initial_data("ytInitialData = {\"a\":{\"b\":1}}; var x = {};"),
            Some("{\"a\":{\"b\":1}}")
        );
        // No assignment, an empty object, or a line break inside it
        // finds nothing, as the source's expression requires.
        assert_eq!(extract_yt_initial_data("ytInitialData"), None);
        assert_eq!(extract_yt_initial_data("ytInitialData = {};"), None);
        assert_eq!(
            extract_yt_initial_data("ytInitialData = {\n\"a\":1};"),
            None
        );
        assert_eq!(extract_yt_initial_data("<html></html>"), None);
        // A later line can still carry it.
        assert_eq!(
            extract_yt_initial_data("var a = 1;\nytInitialData = {\"a\":1};"),
            Some("{\"a\":1}")
        );
    }

    #[test]
    fn watch_page_data_needs_contents_and_post_redirects_are_no_captcha() {
        assert!(watch_page_next_usable(Some(1)));
        assert!(!watch_page_next_usable(Some(0)));
        assert!(!watch_page_next_usable(None));

        assert!(captcha_fallback_is_remembered(true, false, false));
        assert!(captcha_fallback_is_remembered(true, true, false));
        // A post's watch page redirects to the post, not a captcha.
        assert!(!captcha_fallback_is_remembered(true, true, true));
        assert!(!captcha_fallback_is_remembered(false, false, false));
        assert!(!captcha_fallback_is_remembered(false, true, true));
    }
}
