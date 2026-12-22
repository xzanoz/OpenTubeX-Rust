//! Port of the pure decisions in
//! `src/renderer/components/DownloadFailureHint/DownloadFailureHint.vue`.
//!
//! Caller boundary: reading the proxy setting from the store, deciding
//! whether the error may come from a blocked proxy
//! (`mayBeBlockedProxy`, see `proxy_block_hint`), resolving the
//! translation keys, and rendering stay with the caller. This module
//! holds which hint paragraphs show and the keys and link they use.

/// Class of both hint paragraphs.
pub const ROOT_CLASS: &str = "downloadFailureHint";
/// Default `error` prop when the caller passes none.
pub const DEFAULT_ERROR: &str = "";
/// Key of the extra paragraph shown when the proxy may be blocked.
pub const BLOCKED_PROXY_KEY: &str = "Settings.Proxy Settings.Proxy May Be Blocked";
/// Keypath of the generic hint, rendered as a `p` tag with the issues
/// link in its `issuesLink` slot.
pub const GENERIC_HINT_KEY: &str = "Downloads.Download Failure Hint";
pub const GENERIC_HINT_TAG: &str = "p";
pub const ISSUES_LINK_SLOT: &str = "issuesLink";
/// Key of the issues link text inside the generic hint.
pub const ISSUES_LINK_KEY: &str = "Downloads.yt-dlp YouTube Issues";
/// Target of the issues link: yt-dlp's YouTube issues, newest first.
pub const YT_DLP_YOUTUBE_ISSUES_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/issues?q=is%3Aissue%20sort%3Acreated-desc%20YouTube";

/// Which hint paragraphs render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hints {
    /// The blocked-proxy paragraph, gated on `mayBeBlockedProxy`.
    pub blocked_proxy: bool,
    /// The generic hint. The template has no `v-else` on it, so it
    /// shows whether or not the blocked-proxy paragraph does.
    pub generic: bool,
}

/// The hints for a download failure. `may_be_blocked_proxy` is the
/// caller's `mayBeBlockedProxy(error, useProxy)` result; the generic
/// hint always joins it.
pub fn hints(may_be_blocked_proxy: bool) -> Hints {
    Hints {
        blocked_proxy: may_be_blocked_proxy,
        generic: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_proxy_adds_its_paragraph_to_the_generic_hint() {
        assert_eq!(
            hints(true),
            Hints {
                blocked_proxy: true,
                generic: true
            }
        );
    }

    #[test]
    fn without_a_blocked_proxy_only_the_generic_hint_shows() {
        assert_eq!(
            hints(false),
            Hints {
                blocked_proxy: false,
                generic: true
            }
        );
    }
}
