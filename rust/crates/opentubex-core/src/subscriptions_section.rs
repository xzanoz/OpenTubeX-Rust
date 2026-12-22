//! Port of the pure decisions in
//! `src/renderer/components/Settings/Subscriptions/SubscriptionsSection.vue`.
//!
//! Caller boundary: rendering the channel and feed settings, and
//! reading which platforms are enabled and whether yt-dlp is
//! supported, stay with the caller. This module holds the
//! `activeTab` prop contract, which panel the template picks, and
//! which sections each panel shows. The Vue validator only warns on
//! a value outside the list; the prop still arrives, and the
//! template's `v-else` sends every value other than `channels` to
//! the feeds panel.

/// Class of the outer element.
pub const ROOT_CLASS: &str = "settingsCategory";
/// Class of the panel wrapper, whose `display: contents` lets the
/// tab's sections join the category grid.
pub const PANEL_CLASS: &str = "subscriptionsPanel";
/// The panel wrapper's `display` value.
pub const PANEL_DISPLAY: &str = "contents";
/// Class of the feeds-per-channel description paragraph.
pub const DESCRIPTION_CLASS: &str = "sectionDescription";

/// Default `activeTab` when the caller passes none.
pub const DEFAULT_ACTIVE_TAB: &str = "feeds";
/// Values the prop validator accepts, in source order.
pub const VALID_ACTIVE_TABS: [&str; 2] = ["feeds", "channels"];

/// Translation key of the feeds-per-channel section title.
pub const FEEDS_PER_CHANNEL_TITLE_KEY: &str =
    "Settings.Channel Settings.Sections.Feeds Per Channel";
/// Translation key of its description.
pub const FEEDS_PER_CHANNEL_DESCRIPTION_KEY: &str =
    "Settings.Channel Settings.Sections.Feeds Per Channel Description";
/// Icon of the feeds-per-channel section, as a Font Awesome pair.
pub const FEEDS_PER_CHANNEL_ICON: [&str; 2] = ["fas", "subscriptions"];

/// The panel the template renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Feeds,
    Channels,
}

/// Whether the prop validator accepts `active_tab`. Comparison is
/// exact, so case and surrounding whitespace matter.
pub fn is_valid_active_tab(active_tab: &str) -> bool {
    VALID_ACTIVE_TABS.contains(&active_tab)
}

/// Which panel shows: the channels panel only for exactly
/// `channels`, and the feeds panel for `feeds` and for any invalid
/// value alike.
pub fn panel_for(active_tab: &str) -> Panel {
    if active_tab == "channels" {
        Panel::Channels
    } else {
        Panel::Feeds
    }
}

/// The components a panel renders, in template order. On the feeds
/// panel, the platform settings appear only when some platform is
/// enabled (the platforms in use are chosen in General settings),
/// and the RSS feed settings only where yt-dlp is supported, since
/// feed items from other platforms open through it. The channels
/// panel ignores both.
pub fn panel_components(
    panel: Panel,
    enabled_platform_count: usize,
    supports_yt_dlp: bool,
) -> Vec<&'static str> {
    match panel {
        Panel::Channels => vec!["SubscriptionChannelSettings", "ChannelSettings"],
        Panel::Feeds => {
            let mut components = vec!["SubscriptionSettings"];
            if enabled_platform_count > 0 {
                components.push("PlatformSettings");
            }
            if supports_yt_dlp {
                components.push("RssFeedSettings");
            }
            components.push("SubscriptionAdvancedSettings");
            components
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_named_tabs_validate() {
        assert!(is_valid_active_tab("feeds"));
        assert!(is_valid_active_tab("channels"));
        for invalid in ["", "Feeds", "CHANNELS", " feeds", "channels "] {
            assert!(!is_valid_active_tab(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn invalid_tabs_fall_through_to_feeds() {
        assert_eq!(panel_for(DEFAULT_ACTIVE_TAB), Panel::Feeds);
        assert_eq!(panel_for("channels"), Panel::Channels);
        for invalid in ["", "Channels", " channels", "other"] {
            assert_eq!(panel_for(invalid), Panel::Feeds, "{invalid:?}");
        }
    }

    #[test]
    fn channels_panel_ignores_platform_and_ytdlp() {
        for (platforms, yt_dlp) in [(0, false), (2, true)] {
            assert_eq!(
                panel_components(Panel::Channels, platforms, yt_dlp),
                ["SubscriptionChannelSettings", "ChannelSettings"]
            );
        }
    }

    #[test]
    fn feeds_panel_sections_are_conditional_in_order() {
        assert_eq!(
            panel_components(Panel::Feeds, 0, false),
            ["SubscriptionSettings", "SubscriptionAdvancedSettings"]
        );
        assert_eq!(
            panel_components(Panel::Feeds, 1, false),
            [
                "SubscriptionSettings",
                "PlatformSettings",
                "SubscriptionAdvancedSettings"
            ]
        );
        assert_eq!(
            panel_components(Panel::Feeds, 0, true),
            [
                "SubscriptionSettings",
                "RssFeedSettings",
                "SubscriptionAdvancedSettings"
            ]
        );
        assert_eq!(
            panel_components(Panel::Feeds, 3, true),
            [
                "SubscriptionSettings",
                "PlatformSettings",
                "RssFeedSettings",
                "SubscriptionAdvancedSettings"
            ]
        );
    }
}
