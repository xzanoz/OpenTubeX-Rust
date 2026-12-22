//! Browser-check detection, ported from `src/platforms/browserCheck.js`.
//!
//! The caller owns the response: it passes the header values and, only
//! when [`browser_check_decision`] asks for it, the start of the body it
//! read (at most [`CHALLENGE_PREFIX_BYTES`], cancelling the rest, as the
//! JavaScript `readTextPrefix` does). Header names are looked up
//! case-insensitively by the caller, as `Headers.get` does; the values
//! are compared exactly as the JavaScript compares them. The unit tests
//! mirror the browser-check cases in `tests/unit/platform-rumble.test.mjs`;
//! how much of a body gets read is the caller's side and not mirrored.

use std::fmt;

/// How much of a failed page shows whether it is a challenge, whose
/// markers are in its head.
pub const CHALLENGE_PREFIX_BYTES: usize = 64_000;

/// The site only shows the page to browsers that passed a check, such as
/// a Cloudflare challenge. Platforms with `browserCheck` let the user
/// pass it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformBrowserCheckError {
    /// The platform's ID, or `rss` for feeds.
    pub platform: String,
    /// The page that asked for the check.
    pub url: String,
}

impl PlatformBrowserCheckError {
    pub fn new(platform: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            platform: platform.into(),
            url: url.into(),
        }
    }

    /// JavaScript's `error.name`.
    pub fn name(&self) -> &'static str {
        "PlatformBrowserCheckError"
    }
}

impl fmt::Display for PlatformBrowserCheckError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} asked for a browser check", self.platform)
    }
}

impl std::error::Error for PlatformBrowserCheckError {}

/// What the response headers alone settle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserCheckDecision {
    /// A browser check, by the `cf-mitigated` header.
    Yes,
    /// No browser check; the body need not be read.
    No,
    /// Read the start of the body and ask [`is_browser_check_body`].
    ReadBodyPrefix,
}

/// Whether a response asks for a browser check, as far as its headers
/// tell: Cloudflare marks its challenges with a header, and its
/// challenge pages name it in their head.
pub fn browser_check_decision(
    cf_mitigated: Option<&str>,
    ok: bool,
    content_type: Option<&str>,
) -> BrowserCheckDecision {
    if cf_mitigated == Some("challenge") {
        return BrowserCheckDecision::Yes;
    }
    if ok || !content_type.is_some_and(|content_type| content_type.contains("text/html")) {
        return BrowserCheckDecision::No;
    }
    BrowserCheckDecision::ReadBodyPrefix
}

/// Whether the start of a failed page carries a Cloudflare challenge
/// marker, matched case-insensitively like the JavaScript regex.
pub fn is_browser_check_body(body_prefix: &str) -> bool {
    let body = body_prefix.to_ascii_lowercase();
    body.contains("challenges.cloudflare.com")
        || body.contains("_cf_chl_opt")
        || body.contains("<title>just a moment...</title>")
}

/// The whole check for a caller that already holds the body prefix;
/// `body_prefix` is only consulted when the headers leave it open.
pub fn is_browser_check_response(
    cf_mitigated: Option<&str>,
    ok: bool,
    content_type: Option<&str>,
    body_prefix: &str,
) -> bool {
    match browser_check_decision(cf_mitigated, ok, content_type) {
        BrowserCheckDecision::Yes => true,
        BrowserCheckDecision::No => false,
        BrowserCheckDecision::ReadBodyPrefix => is_browser_check_body(body_prefix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_when_cloudflare_wants_a_browser_to_pass_its_check() {
        // Mirrors the platform-rumble test: a 403 with the challenge
        // header, whatever the body says.
        assert!(is_browser_check_response(
            Some("challenge"),
            false,
            Some("text/html"),
            "Just a moment..."
        ));
        let error =
            PlatformBrowserCheckError::new("rumble", "https://rumble.com/search/video?q=example");
        assert_eq!(error.platform, "rumble");
        assert_eq!(error.url, "https://rumble.com/search/video?q=example");
        assert_eq!(error.name(), "PlatformBrowserCheckError");
        assert_eq!(error.to_string(), "rumble asked for a browser check");
    }

    #[test]
    fn finds_challenge_pages_without_their_header_by_the_start_of_the_page() {
        let challenge = "<!DOCTYPE html><html><head><title>Just a moment...</title>\
            <script>window._cf_chl_opt = {}</script></head><body>";
        assert_eq!(
            browser_check_decision(None, false, Some("text/html")),
            BrowserCheckDecision::ReadBodyPrefix
        );
        assert!(is_browser_check_response(
            None,
            false,
            Some("text/html; charset=utf-8"),
            challenge
        ));
        // Other errors are not challenges.
        assert!(!is_browser_check_response(
            None,
            false,
            Some("text/html"),
            "<p>Server error</p>"
        ));
    }

    #[test]
    fn each_marker_matches_on_its_own_case_insensitively() {
        for body in [
            "<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\">",
            "window._CF_CHL_OPT = {}",
            "<TITLE>JUST A MOMENT...</TITLE>",
        ] {
            assert!(is_browser_check_body(body), "{body}");
        }
        // The dots are literal, as in the escaped JavaScript regex.
        assert!(!is_browser_check_body("challengesxcloudflarexcom"));
        assert!(!is_browser_check_body("<title>Just a moment</title>"));
    }

    #[test]
    fn ok_and_non_html_responses_need_no_body_read() {
        // A challenge header wins even on an ok response, as in the
        // JavaScript order of checks.
        assert_eq!(
            browser_check_decision(Some("challenge"), true, Some("text/html")),
            BrowserCheckDecision::Yes
        );
        assert_eq!(
            browser_check_decision(None, true, Some("text/html")),
            BrowserCheckDecision::No
        );
        assert_eq!(
            browser_check_decision(None, false, Some("application/json")),
            BrowserCheckDecision::No
        );
        assert_eq!(
            browser_check_decision(None, false, None),
            BrowserCheckDecision::No
        );
        // The content type match is case-sensitive, like `includes`.
        assert_eq!(
            browser_check_decision(None, false, Some("Text/HTML")),
            BrowserCheckDecision::No
        );
    }
}
