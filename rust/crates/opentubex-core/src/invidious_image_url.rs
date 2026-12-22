//! Port of `src/renderer/helpers/api/invidious-image-url.js`.
//!
//! The JavaScript wires the store into the feed parsers: the current API
//! server URL, and image proxying on unless the backend preference is
//! Yattee. Reading the store stays with the caller, which supplies both
//! values; the `youtubeImageUrlToInvidious` rewrite it re-exports from
//! `invidious-feed-parsers.js` is inlined here so this module stands
//! alone. There is no JS unit test for this module; the tests below come
//! from the source branches.

/// The store values the JavaScript reads on each call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvidiousImageUrl {
    /// The current API server URL (`getApiServerUrl`).
    pub api_server_url: String,
    /// The backend preference (`getBackendPreference`), such as
    /// `invidious` or `yattee`.
    pub backend_preference: String,
}

impl InvidiousImageUrl {
    /// Whether images are proxied through the instance: every backend
    /// except Yattee.
    pub fn proxy_images(&self) -> bool {
        self.backend_preference != "yattee"
    }

    /// Rewrite a YouTube image URL to the instance's image proxy.
    ///
    /// A protocol-relative URL gains `https:` first. With no explicit
    /// `current_instance`, a non-proxying backend returns the URL as is
    /// and a proxying one rewrites against the API server URL; an
    /// explicit instance always rewrites, whatever the backend. Only
    /// `yt3`/`yt4.ggpht.com`, `yt3.googleusercontent.com`, and
    /// `i<digits>.ytimg.com` hosts rewrite, and only at a `/`, `?`, `#`,
    /// or end-of-string boundary after the host.
    pub fn youtube_image_url_to_invidious(
        &self,
        url: Option<&str>,
        current_instance: Option<&str>,
    ) -> Option<String> {
        let url = url?;
        // Can be prefixed with `https://` or `//` (protocol relative).
        let url = match url.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => url.to_owned(),
        };
        let current_instance = match current_instance {
            Some(instance) => instance,
            None => {
                if !self.proxy_images() {
                    return Some(url);
                }
                &self.api_server_url
            }
        };
        for host in [
            "yt3.ggpht.com",
            "yt4.ggpht.com",
            "yt3.googleusercontent.com",
        ] {
            if let Some(rest) = url
                .strip_prefix("https://")
                .and_then(|rest| rest.strip_prefix(host))
            {
                if rest.is_empty() || rest.starts_with(['/', '?', '#']) {
                    return Some(format!("{current_instance}/ggpht{rest}"));
                }
            }
        }
        // i.ytimg.com, i1.ytimg.com, ... (`i\d*\.ytimg\.com`)
        if let Some(rest) = url.strip_prefix("https://i") {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if let Some(rest) = rest[digits..].strip_prefix(".ytimg.com") {
                if rest.is_empty() || rest.starts_with(['/', '?', '#']) {
                    return Some(format!("{current_instance}/ggpht{rest}"));
                }
            }
        }
        Some(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invidious() -> InvidiousImageUrl {
        InvidiousImageUrl {
            api_server_url: "https://inv.example.test".to_string(),
            backend_preference: "invidious".to_string(),
        }
    }

    #[test]
    fn null_stays_null() {
        assert_eq!(invidious().youtube_image_url_to_invidious(None, None), None);
    }

    #[test]
    fn youtube_hosts_rewrite_through_the_api_server() {
        let images = invidious();
        for (url, expected) in [
            (
                "https://yt3.ggpht.com/avatar",
                "https://inv.example.test/ggpht/avatar",
            ),
            (
                "https://yt4.ggpht.com/avatar?size=88",
                "https://inv.example.test/ggpht/avatar?size=88",
            ),
            (
                "https://yt3.googleusercontent.com/avatar#frag",
                "https://inv.example.test/ggpht/avatar#frag",
            ),
            (
                "https://i.ytimg.com/vi/abc/hq.jpg",
                "https://inv.example.test/ggpht/vi/abc/hq.jpg",
            ),
            (
                "https://i9.ytimg.com/vi/abc/hq.jpg",
                "https://inv.example.test/ggpht/vi/abc/hq.jpg",
            ),
            ("https://yt3.ggpht.com", "https://inv.example.test/ggpht"),
        ] {
            assert_eq!(
                images.youtube_image_url_to_invidious(Some(url), None),
                Some(expected.to_string()),
                "{url}"
            );
        }
    }

    #[test]
    fn protocol_relative_urls_gain_https_before_rewriting() {
        assert_eq!(
            invidious().youtube_image_url_to_invidious(Some("//i.ytimg.com/vi/abc/hq.jpg"), None),
            Some("https://inv.example.test/ggpht/vi/abc/hq.jpg".to_string())
        );
    }

    #[test]
    fn yattee_does_not_proxy_without_an_explicit_instance() {
        let yattee = InvidiousImageUrl {
            backend_preference: "yattee".to_string(),
            ..invidious()
        };
        assert!(!yattee.proxy_images());
        assert_eq!(
            yattee.youtube_image_url_to_invidious(Some("//i.ytimg.com/vi/abc/hq.jpg"), None),
            Some("https://i.ytimg.com/vi/abc/hq.jpg".to_string())
        );
        // An explicit instance rewrites whatever the backend.
        assert_eq!(
            yattee.youtube_image_url_to_invidious(
                Some("https://i.ytimg.com/vi/abc/hq.jpg"),
                Some("https://other.example.test")
            ),
            Some("https://other.example.test/ggpht/vi/abc/hq.jpg".to_string())
        );
    }

    #[test]
    fn other_hosts_and_lookalikes_pass_through() {
        let images = invidious();
        for url in [
            "https://example.test/avatar",
            "https://yt3.ggpht.com.evil.test/avatar",
            "https://i.ytimg.com.evil.test/avatar",
            "http://i.ytimg.com/vi/abc/hq.jpg",
        ] {
            assert_eq!(
                images.youtube_image_url_to_invidious(Some(url), None),
                Some(url.to_string()),
                "{url}"
            );
        }
    }
}
