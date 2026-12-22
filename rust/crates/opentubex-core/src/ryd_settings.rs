//! Port of the pure decisions in
//! `src/renderer/components/Settings/AddOns/RydSettings.vue`.
//!
//! The caller owns rendering, the store getters/dispatch and
//! `getRYDInstances()`; this module decides when the advanced URL field
//! shows and how an entered URL is cleaned before dispatch.

/// Setting key of the enable switch.
pub const ENABLE_SETTING: &str = "useReturnYouTubeDislikes";

/// Setting key of the instance URL input.
pub const URL_SETTING_KEY: &str = "returnYouTubeDislikesUrl";

/// Placeholder and default value shown under the URL input.
pub const DEFAULT_URL: &str = "https://ryd-proxy.kavin.rocks";

/// Store action dispatched with the cleaned URL.
pub const UPDATE_URL_ACTION: &str = "updateReturnYouTubeDislikesUrl";

/// The advanced settings (URL input) only render while RYD is enabled:
/// `v-if="useReturnYoutubeDislikes"`.
pub fn show_advanced(use_return_youtube_dislikes: bool) -> bool {
    use_return_youtube_dislikes
}

/// `handleUpdateReturnYouTubeDislikesUrl` cleaning, in JS order:
/// `value.replace(/\/$/, '').replace(/\/votes$/i, '')`. Each replace
/// removes at most one suffix, and the trailing slash goes first, so
/// `.../votes/` also loses its `/votes`. Nothing else is trimmed:
/// whitespace, doubled slashes and a bare `votes` survive.
pub fn clean_url(value: &str) -> String {
    let without_slash = value.strip_suffix('/').unwrap_or(value);
    match strip_votes_suffix(without_slash) {
        Some(stripped) => stripped.to_owned(),
        None => without_slash.to_owned(),
    }
}

/// Removes a trailing `/votes` matched case-insensitively, as the JS
/// `/\/votes$/i` does for the ASCII letters involved.
fn strip_votes_suffix(value: &str) -> Option<&str> {
    let suffix = value.get(value.len().checked_sub(6)?..)?;
    if suffix.eq_ignore_ascii_case("/votes") {
        value.get(..value.len() - 6)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advanced_shows_only_when_enabled() {
        assert!(show_advanced(true));
        assert!(!show_advanced(false));
    }

    #[test]
    fn plain_url_unchanged() {
        assert_eq!(clean_url(DEFAULT_URL), DEFAULT_URL);
        assert_eq!(clean_url(""), "");
        assert_eq!(
            clean_url("https://example.com/api"),
            "https://example.com/api"
        );
    }

    #[test]
    fn one_trailing_slash_removed() {
        assert_eq!(clean_url("https://example.com/"), "https://example.com");
        // JS regex removes a single slash, not all of them.
        assert_eq!(clean_url("https://example.com//"), "https://example.com/");
        assert_eq!(clean_url("/"), "");
    }

    #[test]
    fn votes_suffix_removed_case_insensitively() {
        assert_eq!(
            clean_url("https://example.com/votes"),
            "https://example.com"
        );
        assert_eq!(
            clean_url("https://example.com/VOTES"),
            "https://example.com"
        );
        assert_eq!(
            clean_url("https://example.com/VoTeS"),
            "https://example.com"
        );
        assert_eq!(clean_url("/votes"), "");
    }

    #[test]
    fn slash_then_votes_both_removed() {
        // Order matters: the slash replace runs first.
        assert_eq!(
            clean_url("https://example.com/votes/"),
            "https://example.com"
        );
        // Only one slash goes, so `/votes` is no longer at the end.
        assert_eq!(
            clean_url("https://example.com/votes//"),
            "https://example.com/votes/"
        );
    }

    #[test]
    fn votes_without_slash_or_not_at_end_kept() {
        assert_eq!(clean_url("votes"), "votes");
        assert_eq!(
            clean_url("https://example.com/votesx"),
            "https://example.com/votesx"
        );
        assert_eq!(
            clean_url("https://example.com/votes?x=1"),
            "https://example.com/votes?x=1"
        );
        assert_eq!(clean_url(" https://example.com "), " https://example.com ");
    }

    #[test]
    fn only_one_votes_suffix_removed() {
        assert_eq!(
            clean_url("https://example.com/votes/votes"),
            "https://example.com/votes"
        );
    }

    #[test]
    fn multibyte_input_does_not_panic() {
        assert_eq!(
            clean_url("https://example.com/投票"),
            "https://example.com/投票"
        );
        assert_eq!(clean_url("投票/votes"), "投票");
        assert_eq!(clean_url("é"), "é");
    }
}
