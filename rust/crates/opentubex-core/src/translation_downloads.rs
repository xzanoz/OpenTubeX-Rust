//! Port of `src/translationDownloads.js`, which only holds two constants.
//! The JS test that imports them (`tests/unit/youtube-timezone.test.mjs`)
//! exercises the request hooks that consume them rather than the values,
//! so the tests below pin the values themselves.
//!
//! Caller boundary: the caller compares request hosts against
//! [`TRANSLATION_ATTACHMENTS_HOST`] and sends
//! [`TRANSLATION_DOWNLOAD_USER_AGENT`] on those requests.

/// The host of Mozilla's translation engine and models.
pub const TRANSLATION_ATTACHMENTS_HOST: &str = "firefox-settings-attachments.cdn.mozilla.net";

// Mozilla's server refuses to send them to Chromium's user agent, which
// Electron and Android's WebView use, and sends them to Firefox's.
pub const TRANSLATION_DOWNLOAD_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachments_host_is_the_bare_mozilla_cdn_host() {
        assert_eq!(
            TRANSLATION_ATTACHMENTS_HOST,
            "firefox-settings-attachments.cdn.mozilla.net"
        );
        assert!(!TRANSLATION_ATTACHMENTS_HOST.contains("://"));
        assert!(!TRANSLATION_ATTACHMENTS_HOST.contains('/'));
    }

    #[test]
    fn download_user_agent_presents_as_firefox() {
        assert_eq!(
            TRANSLATION_DOWNLOAD_USER_AGENT,
            "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"
        );
        assert!(TRANSLATION_DOWNLOAD_USER_AGENT.contains("Firefox/140.0"));
        assert!(!TRANSLATION_DOWNLOAD_USER_AGENT.contains("Chrome"));
    }
}
