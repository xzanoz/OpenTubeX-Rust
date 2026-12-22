//! The platforms besides YouTube that the user uses, ported from
//! `src/renderer/helpers/enabledPlatforms.js` (and the
//! `isPlatformEnabled` it re-exports from
//! `src/renderer/helpers/platformEnabled.js`).
//!
//! The store, the platform registry and URL parsing stay with the caller:
//! it supplies the platform ids in their usual order, the disabled ids it
//! saved, whether this build supports yt-dlp (their media plays through
//! it, so builds without it have none), and the channel a URL named. This
//! module only decides which ids are enabled and what to save.

/// The enabled platform ids, in the usual order: every platform the user
/// did not disable, or none when the build has no yt-dlp.
pub fn enabled_platform_ids<'a>(
    supports_yt_dlp: bool,
    platform_ids: &[&'a str],
    disabled_ids: &[&str],
) -> Vec<&'a str> {
    if !supports_yt_dlp {
        return Vec::new();
    }
    platform_ids
        .iter()
        .copied()
        .filter(|id| !disabled_ids.contains(id))
        .collect()
}

/// What to save for a chosen set of enabled ids: the platforms left out,
/// so platforms added later start out used.
pub fn disabled_platform_ids<'a>(platform_ids: &[&'a str], enabled_ids: &[&str]) -> Vec<&'a str> {
    platform_ids
        .iter()
        .copied()
        .filter(|id| !enabled_ids.contains(id))
        .collect()
}

/// Whether one platform is enabled: only known platforms, only with
/// yt-dlp, and only while the user has not disabled it.
pub fn is_platform_enabled(
    supports_yt_dlp: bool,
    is_known_platform: bool,
    disabled_ids: &[&str],
    id: &str,
) -> bool {
    supports_yt_dlp && is_known_platform && !disabled_ids.contains(&id)
}

/// Like the caller's channel lookup, but only for the platforms the user
/// uses, so links to channels on the others don't open their in-app page.
pub fn find_enabled_platform_channel<C>(
    channel: Option<C>,
    platform_is_enabled: impl Fn(&C) -> bool,
) -> Option<C> {
    channel.filter(|channel| platform_is_enabled(channel))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLATFORMS: [&str; 3] = ["twitch", "bilibili", "peertube"];

    #[test]
    fn enabled_are_the_platforms_not_disabled_in_order() {
        assert_eq!(
            enabled_platform_ids(true, &PLATFORMS, &["bilibili"]),
            ["twitch", "peertube"]
        );
        assert_eq!(enabled_platform_ids(true, &PLATFORMS, &[]), PLATFORMS);
        assert_eq!(
            enabled_platform_ids(true, &PLATFORMS, &PLATFORMS),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn without_yt_dlp_no_platform_is_enabled() {
        assert_eq!(
            enabled_platform_ids(false, &PLATFORMS, &[]),
            Vec::<&str>::new()
        );
        assert!(!is_platform_enabled(false, true, &[], "twitch"));
    }

    #[test]
    fn saving_enabled_ids_stores_the_ones_left_out() {
        assert_eq!(
            disabled_platform_ids(&PLATFORMS, &["peertube", "twitch"]),
            ["bilibili"]
        );
        // Ids that name no platform are ignored, as `includes` never
        // matches them against the registry.
        assert_eq!(disabled_platform_ids(&PLATFORMS, &["unknown"]), PLATFORMS);
    }

    #[test]
    fn a_platform_is_enabled_only_when_known_and_not_disabled() {
        assert!(is_platform_enabled(true, true, &["bilibili"], "twitch"));
        assert!(!is_platform_enabled(true, true, &["bilibili"], "bilibili"));
        assert!(!is_platform_enabled(true, false, &[], "unknown"));
    }

    #[test]
    fn channel_links_open_only_for_enabled_platforms() {
        let channel = Some(("twitch", "someone"));
        assert_eq!(
            find_enabled_platform_channel(channel, |(platform, _)| *platform == "twitch"),
            channel
        );
        assert_eq!(
            find_enabled_platform_channel(channel, |(platform, _)| *platform == "bilibili"),
            None
        );
        assert_eq!(
            find_enabled_platform_channel(None::<(&str, &str)>, |_| true),
            None
        );
    }
}
