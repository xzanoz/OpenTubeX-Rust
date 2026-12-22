//! Platform channel preference key, ported from
//! `src/renderer/helpers/platformChannelPreferenceKey.js`.
//!
//! Caller boundary: the platform registry stays with the caller.
//! `parse_channel_url` stands in for
//! `getPlatform(platform)?.parseChannelUrl(url)` (returning `None` when
//! the platform is unknown or its parser finds no channel ID), and
//! `platform_channel_key` stands in for `getPlatformChannelKey` from
//! `src/platforms/index.js`. This module only decides which ID the key
//! is built from. No JavaScript unit test covers this function, so the
//! tests below cover the branches of the source directly.

/// A channel on another platform, as the JavaScript object holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformChannel<'a> {
    pub platform: &'a str,
    pub id: &'a str,
    pub url: Option<&'a str>,
}

/// The key that remembers the settings of a channel on another platform.
/// Its ID comes from the channel's address, which is all that media
/// pages know about their creator without another request.
///
/// The JavaScript `(channel.url && parse(url)) || channel.id` falls back
/// to `channel.id` for a missing or empty URL and for a parse result
/// that is missing or empty; both are mirrored here.
pub fn get_platform_channel_preference_key(
    channel: &PlatformChannel<'_>,
    parse_channel_url: impl Fn(&str, &str) -> Option<String>,
    platform_channel_key: impl Fn(&str, &str) -> String,
) -> String {
    let parsed = channel
        .url
        .filter(|url| !url.is_empty())
        .and_then(|url| parse_channel_url(channel.platform, url))
        .filter(|id| !id.is_empty());
    let id = parsed.as_deref().unwrap_or(channel.id);
    platform_channel_key(channel.platform, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(platform: &str, id: &str) -> String {
        format!("{platform}:{id}")
    }

    #[test]
    fn id_from_url_wins_over_channel_id() {
        let channel = PlatformChannel {
            platform: "peertube",
            id: "fallback",
            url: Some("https://example.test/c/chan"),
        };
        let result = get_platform_channel_preference_key(
            &channel,
            |platform, url| {
                assert_eq!(platform, "peertube");
                assert_eq!(url, "https://example.test/c/chan");
                Some("chan".to_string())
            },
            key,
        );
        assert_eq!(result, "peertube:chan");
    }

    #[test]
    fn missing_or_empty_url_uses_channel_id_without_parsing() {
        for url in [None, Some("")] {
            let channel = PlatformChannel {
                platform: "odysee",
                id: "abc",
                url,
            };
            let result = get_platform_channel_preference_key(
                &channel,
                |_, _| panic!("parser must not run without a URL"),
                key,
            );
            assert_eq!(result, "odysee:abc");
        }
    }

    #[test]
    fn unparsed_or_empty_parse_result_falls_back_to_channel_id() {
        let channel = PlatformChannel {
            platform: "unknown",
            id: "abc",
            url: Some("https://example.test/chan"),
        };
        for parsed in [None, Some(String::new())] {
            let result = get_platform_channel_preference_key(&channel, |_, _| parsed.clone(), key);
            assert_eq!(result, "unknown:abc");
        }
    }
}
