//! Navigation item definitions and normalization, ported from
//! `src/navigationItems.js`.
//! The unit tests below mirror `tests/unit/navigation-items.test.mjs`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationItemDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub requires_local_api: bool,
    pub requires_yt_dlp: bool,
}

const fn definition(
    id: &'static str,
    label_key: &'static str,
    icon: [&'static str; 2],
) -> NavigationItemDefinition {
    NavigationItemDefinition {
        id,
        label_key,
        icon,
        requires_local_api: false,
        requires_yt_dlp: false,
    }
}

pub const NAVIGATION_ITEM_DEFINITIONS: [NavigationItemDefinition; 10] = [
    definition("home", "Home Page.Home", ["fas", "house"]),
    definition(
        "subscriptions",
        "Subscriptions.Subscriptions",
        ["fas", "subscriptions"],
    ),
    definition("userplaylists", "Playlists", ["far", "bookmark"]),
    definition("history", "History.History", ["fas", "clock-rotate-left"]),
    definition(
        "subscribedchannels",
        "Channels.Channels",
        ["fas", "user-check"],
    ),
    NavigationItemDefinition {
        requires_local_api: true,
        ..definition("trending", "Trending.Trending", ["fas", "fire"])
    },
    definition("popular", "Most Popular", ["fas", "users"]),
    definition("stats", "Stats.Stats", ["fas", "chart-line"]),
    NavigationItemDefinition {
        requires_yt_dlp: true,
        ..definition("twitch", "Twitch Page.Twitch", ["fab", "twitch"])
    },
    definition("notes", "Timestamp Notes.Notes", ["fas", "note-sticky"]),
];

pub const DEFAULT_NAVIGATION_ITEMS: [&str; 10] = [
    "home",
    "subscriptions",
    "userplaylists",
    "history",
    "subscribedchannels",
    "trending",
    "popular",
    "stats",
    "twitch",
    "notes",
];

/// Removes unknown and duplicate entries while preserving the user's order.
///
/// `None` stands for a stored value that is not an array, which falls back
/// to the defaults; an empty slice stays empty, as in the JavaScript
/// original.
pub fn normalize_navigation_items<'a>(value: Option<&[&'a str]>) -> Vec<&'a str> {
    let Some(value) = value else {
        return DEFAULT_NAVIGATION_ITEMS.to_vec();
    };
    let mut result: Vec<&str> = Vec::new();
    for id in value {
        if DEFAULT_NAVIGATION_ITEMS.contains(id) && !result.contains(id) {
            result.push(id);
        }
    }
    result
}

/// The former navigation visibility switches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LegacyNavigationSettings {
    pub hide_home: bool,
    pub hide_playlists: bool,
    pub hide_popular_videos: bool,
    pub hide_trending_videos: bool,
}

/// Converts the former navigation visibility switches to the ordered list.
pub fn navigation_items_from_legacy_settings(
    settings: LegacyNavigationSettings,
) -> Vec<&'static str> {
    DEFAULT_NAVIGATION_ITEMS
        .iter()
        .copied()
        .filter(|id| match *id {
            "home" => !settings.hide_home,
            "userplaylists" => !settings.hide_playlists,
            "popular" => !settings.hide_popular_videos,
            "trending" => !settings.hide_trending_videos,
            _ => true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_valid_navigation_items_in_the_selected_order() {
        assert_eq!(
            normalize_navigation_items(Some(&["history", "home", "history", "removed", "twitch"])),
            ["history", "home", "twitch"]
        );
    }

    #[test]
    fn falls_back_to_defaults_only_for_an_invalid_stored_value() {
        assert_eq!(normalize_navigation_items(None), DEFAULT_NAVIGATION_ITEMS);
        assert_eq!(normalize_navigation_items(Some(&[])), Vec::<&str>::new());
    }

    #[test]
    fn converts_the_former_hide_switches_to_navigation_items() {
        assert_eq!(
            navigation_items_from_legacy_settings(LegacyNavigationSettings {
                hide_home: true,
                hide_playlists: true,
                hide_popular_videos: false,
                hide_trending_videos: true,
            }),
            [
                "subscriptions",
                "history",
                "subscribedchannels",
                "popular",
                "stats",
                "twitch",
                "notes"
            ]
        );
    }
}
