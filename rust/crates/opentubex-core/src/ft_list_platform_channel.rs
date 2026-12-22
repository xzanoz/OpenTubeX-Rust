//! Port of `src/renderer/components/FtListPlatformChannel/FtListPlatformChannel.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the item, the store getters, the
//! platform route and name (`getPlatformChannelRoute`,
//! `getPlatformName`), the platform icon table, formatting the
//! follower count, and translating its label stay with the caller; it
//! feeds the settings and the looked-up icon in. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

/// The layout when the caller doesn't choose one.
pub fn default_layout() -> &'static str {
    "grid"
}

/// The root classes: the channel item in list layout only for exactly
/// `list`, grid for anything else.
pub fn root_classes(layout: &str) -> [&'static str; 3] {
    let layout_class = if layout == "list" { "list" } else { "grid" };
    ["ft-list-channel", "ft-list-item", layout_class]
}

/// The settings the item reads, as the store getters' values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlatformChannelSettings {
    pub hide_channel_subscriptions: bool,
    pub hide_unsubscribe_button: bool,
    pub disable_channel_links: bool,
}

/// What the settings mean for the item. Like on YouTube channels, the
/// settings hide the follow button and turn the links into text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformChannelVisibility {
    pub hide_channel_subscriptions: bool,
    pub hide_follow_button: bool,
    pub enable_channel_links: bool,
}

pub fn visibility(settings: PlatformChannelSettings) -> PlatformChannelVisibility {
    PlatformChannelVisibility {
        hide_channel_subscriptions: settings.hide_channel_subscriptions,
        hide_follow_button: settings.hide_unsubscribe_button,
        enable_channel_links: !settings.disable_channel_links,
    }
}

/// The thumbnail's wrapper: a router link to the channel, or a plain
/// div when channel links are disabled.
pub fn thumbnail_component(enable_channel_links: bool) -> &'static str {
    if enable_channel_links {
        "router-link"
    } else {
        "div"
    }
}

/// The title's wrapper: a router link, or a plain span.
pub fn title_component(enable_channel_links: bool) -> &'static str {
    if enable_channel_links {
        "router-link"
    } else {
        "span"
    }
}

/// The thumbnail link is decorative beside the title link: out of the
/// tab order and hidden from assistive technology.
pub fn thumbnail_tab_index() -> i32 {
    -1
}

pub fn thumbnail_aria_hidden() -> bool {
    true
}

/// The avatar image source: the channel's avatar, or empty when it has
/// none (the original's `channel.avatar ?? ''` keeps an empty avatar
/// empty).
pub fn avatar_src(avatar: Option<&str>) -> &str {
    avatar.unwrap_or("")
}

/// The fallback icon while the avatar is missing or fails to load.
pub fn avatar_fallback_icon() -> (&'static str, &'static str) {
    ("fas", "circle-user")
}

/// The platform's icon, or a globe for a platform without one.
pub fn platform_icon<'a>(icon: Option<(&'a str, &'a str)>) -> (&'a str, &'a str) {
    icon.unwrap_or(("fas", "globe"))
}

/// The follower count shows when the platform reports one, zero
/// included (the original's `!= null`), unless subscriptions are
/// hidden.
pub fn shows_follower_count(follower_count: Option<f64>, hide_channel_subscriptions: bool) -> bool {
    follower_count.is_some() && !hide_channel_subscriptions
}

/// The follow button shows unless the unsubscribe button is hidden.
pub fn shows_follow_button(hide_follow_button: bool) -> bool {
    !hide_follow_button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_list_only_for_exactly_list() {
        assert_eq!(default_layout(), "grid");
        assert_eq!(
            root_classes(default_layout()),
            ["ft-list-channel", "ft-list-item", "grid"]
        );
        assert_eq!(
            root_classes("list"),
            ["ft-list-channel", "ft-list-item", "list"]
        );
        assert_eq!(root_classes("List")[2], "grid");
        assert_eq!(root_classes("")[2], "grid");
    }

    #[test]
    fn settings_resolve_to_visibility() {
        let shown = visibility(PlatformChannelSettings::default());
        assert!(!shown.hide_channel_subscriptions);
        assert!(!shown.hide_follow_button);
        assert!(shown.enable_channel_links);

        let hidden = visibility(PlatformChannelSettings {
            hide_channel_subscriptions: true,
            hide_unsubscribe_button: true,
            disable_channel_links: true,
        });
        assert!(hidden.hide_channel_subscriptions);
        assert!(hidden.hide_follow_button);
        assert!(!hidden.enable_channel_links);
    }

    #[test]
    fn disabled_links_become_text() {
        assert_eq!(thumbnail_component(true), "router-link");
        assert_eq!(thumbnail_component(false), "div");
        assert_eq!(title_component(true), "router-link");
        assert_eq!(title_component(false), "span");
        assert_eq!(thumbnail_tab_index(), -1);
        assert!(thumbnail_aria_hidden());
    }

    #[test]
    fn avatar_and_platform_icon_fall_back() {
        assert_eq!(
            avatar_src(Some("https://example.com/a.png")),
            "https://example.com/a.png"
        );
        assert_eq!(avatar_src(Some("")), "");
        assert_eq!(avatar_src(None), "");
        assert_eq!(avatar_fallback_icon(), ("fas", "circle-user"));
        assert_eq!(platform_icon(Some(("fab", "twitch"))), ("fab", "twitch"));
        assert_eq!(platform_icon(None), ("fas", "globe"));
    }

    #[test]
    fn follower_count_and_follow_button_visibility() {
        assert!(shows_follower_count(Some(12_000.0), false));
        // Zero is reported, not missing.
        assert!(shows_follower_count(Some(0.0), false));
        assert!(!shows_follower_count(None, false));
        assert!(!shows_follower_count(Some(12_000.0), true));
        assert!(shows_follow_button(false));
        assert!(!shows_follow_button(true));
    }
}
