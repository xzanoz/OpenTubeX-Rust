//! Port of the pure logic in
//! `src/renderer/components/FtListPlatformPlaylist/FtListPlatformPlaylist.vue`.
//!
//! Caller boundary: rendering, routing (`getPlatformPlaylistRoute`,
//! `getPlatformChannelRoute`), platform metadata and icons, the store
//! getters, channel-avatar loading, clipboard/external/share actions,
//! translation, and the card context-menu composable stay with the
//! caller. This module holds the layout and visibility rules and the
//! context-menu item list. There is no JS unit test for this component;
//! the tests below follow the source branches.

/// Default of the `layout` prop.
pub const DEFAULT_LAYOUT: &str = "grid";
/// Fallback icon for the thumbnail and the open-website menu item.
pub const FALLBACK_ICON: [&str; 2] = ["fas", "list"];
/// Icon of the open-website item when the platform has none.
pub const OPEN_WEBSITE_FALLBACK_ICON: [&str; 2] = ["fas", "up-right-from-square"];
/// The options button's icon, size, and theme.
pub const OPTIONS_ICON: [&str; 2] = ["fas", "ellipsis-vertical"];
pub const OPTIONS_SIZE: u32 = 16;
pub const OPTIONS_THEME: &str = "base-no-default";

/// The root class: `list` only for the exact `list` layout, `grid` for
/// anything else, including unknown values.
pub fn layout_class(layout: &str) -> &'static str {
    if layout == "list" {
        "list"
    } else {
        "grid"
    }
}

/// The thumbnail classes: `blur` while thumbnails are blurred.
pub fn thumbnail_classes(blur_thumbnails: bool) -> Vec<&'static str> {
    let mut classes = vec!["thumbnailImage"];
    if blur_thumbnails {
        classes.push("blur");
    }
    classes
}

/// Whether the item-count badge shows: `itemCount != null`, so a count
/// of zero still shows.
pub fn item_count_shown(item_count: Option<i64>) -> bool {
    item_count.is_some()
}

/// The title link's `title` attribute: the full title only while titles
/// are cut to a line limit, otherwise no attribute.
pub fn title_attribute(title_line_limit: i64, title: &str) -> Option<&str> {
    if title_line_limit > 0 {
        Some(title)
    } else {
        None
    }
}

/// The author name handed to the verified badge: `author || anonymous`,
/// so a missing or empty author reads as anonymous.
pub fn author_label<'a>(author: Option<&'a str>, anonymous: &'a str) -> &'a str {
    match author {
        Some(name) if !name.is_empty() => name,
        _ => anonymous,
    }
}

/// `enableChannelLinks`: the negation of the disable-channel-links
/// setting. Like on YouTube playlists, the setting turns the channel's
/// link into text.
pub fn enable_channel_links(disable_channel_links: bool) -> bool {
    !disable_channel_links
}

/// Whether a channel route is built at all: only with a channel id,
/// where an empty string counts as none.
pub fn channel_route_built(channel_id: Option<&str>) -> bool {
    matches!(channel_id, Some(id) if !id.is_empty())
}

/// The channel name element: a router link only with a route and
/// channel links enabled, plain `bdi` text otherwise.
pub fn channel_name_element(has_channel_route: bool, channel_links_enabled: bool) -> &'static str {
    if has_channel_route && channel_links_enabled {
        "router-link"
    } else {
        "bdi"
    }
}

/// Whether the channel name element carries the route: the same
/// condition as the link element, otherwise the attribute is absent.
pub fn channel_route_carried(has_channel_route: bool, channel_links_enabled: bool) -> bool {
    has_channel_route && channel_links_enabled
}

/// Whether the channel avatar lookup runs: only while avatars are not
/// hidden.
pub fn channel_avatar_enabled(hide_channel_avatars: bool) -> bool {
    !hide_channel_avatars
}

/// Whether the channel avatar shows: avatars not hidden and either an
/// avatar URL or a channel route to fall back on. An empty avatar URL
/// is falsy in the source.
pub fn show_channel_avatar(
    hide_channel_avatars: bool,
    avatar: Option<&str>,
    has_channel_route: bool,
) -> bool {
    !hide_channel_avatars && (matches!(avatar, Some(url) if !url.is_empty()) || has_channel_route)
}

/// What a menu item does when run. The caller performs the action with
/// the playlist route, title, and URL it already holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Separator,
    /// Open in a new tab; `make_active` is the negation of the
    /// open-new-tabs-in-background setting.
    OpenInNewTab {
        make_active: bool,
    },
    OpenInNewWindow,
    OpenInIncognitoTab,
    CopyLink,
    OpenWebsite,
    ShareLink,
}

/// One context-menu item. `label_key` is the translation key the caller
/// resolves; the open-website label also takes the platform name.
/// `enabled` is `None` for the separator, which the source leaves
/// without the `enabled: true` it adds to every other item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub action: MenuAction,
    pub label_key: Option<&'static str>,
    pub short_label_key: Option<&'static str>,
    pub platform_name: Option<String>,
    pub icon: Option<[String; 2]>,
    pub quick_action: bool,
    pub enabled: Option<bool>,
}

fn item(action: MenuAction, label_key: &'static str, icon: [&str; 2]) -> MenuItem {
    MenuItem {
        action,
        label_key: Some(label_key),
        short_label_key: None,
        platform_name: None,
        icon: Some([icon[0].to_string(), icon[1].to_string()]),
        quick_action: false,
        enabled: Some(true),
    }
}

/// The flags and platform facts `menuItems` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuInputs {
    pub tabs_enabled: bool,
    pub is_electron: bool,
    pub incognito_tabs_enabled: bool,
    pub is_capacitor: bool,
    pub open_new_tabs_in_background: bool,
    /// The playlist's platform id, used when no metadata name exists.
    pub platform_id: String,
    pub platform_name: Option<String>,
    pub platform_icon: Option<[String; 2]>,
}

/// `menuItems`: the open-in items for the enabled surfaces, a separator
/// after them when any exist, then copy link and open website, and the
/// share item on Capacitor.
pub fn menu_items(inputs: &MenuInputs) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if inputs.tabs_enabled {
        let mut entry = item(
            MenuAction::OpenInNewTab {
                make_active: !inputs.open_new_tabs_in_background,
            },
            "Context Menu.Open in a New Tab",
            ["fas", "arrow-up-right-from-square"],
        );
        entry.short_label_key = Some("New Tab");
        entry.quick_action = true;
        items.push(entry);
    }
    if inputs.is_electron {
        let mut entry = item(
            MenuAction::OpenInNewWindow,
            "Context Menu.Open in a New Window",
            ["fas", "up-right-from-square"],
        );
        entry.short_label_key = Some("New Window");
        entry.quick_action = true;
        items.push(entry);
    }
    if inputs.incognito_tabs_enabled {
        items.push(item(
            MenuAction::OpenInIncognitoTab,
            "Context Menu.Open in an Incognito Tab",
            ["fas", "user-secret"],
        ));
    }
    if !items.is_empty() {
        items.push(MenuItem {
            action: MenuAction::Separator,
            label_key: None,
            short_label_key: None,
            platform_name: None,
            icon: None,
            quick_action: false,
            enabled: None,
        });
    }
    items.push(item(
        MenuAction::CopyLink,
        "Share.Copy Link",
        ["fas", "link"],
    ));
    let mut website = item(
        MenuAction::OpenWebsite,
        "Platforms.Open Website",
        OPEN_WEBSITE_FALLBACK_ICON,
    );
    website.platform_name = Some(
        inputs
            .platform_name
            .clone()
            .unwrap_or_else(|| inputs.platform_id.clone()),
    );
    if let Some(icon) = &inputs.platform_icon {
        website.icon = Some(icon.clone());
    }
    items.push(website);
    if inputs.is_capacitor {
        items.push(item(
            MenuAction::ShareLink,
            "Share.Share Link",
            ["fas", "share-nodes"],
        ));
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> MenuInputs {
        MenuInputs {
            tabs_enabled: false,
            is_electron: false,
            incognito_tabs_enabled: false,
            is_capacitor: false,
            open_new_tabs_in_background: false,
            platform_id: "peertube".to_string(),
            platform_name: None,
            platform_icon: None,
        }
    }

    fn actions(items: &[MenuItem]) -> Vec<MenuAction> {
        items.iter().map(|entry| entry.action).collect()
    }

    #[test]
    fn layout_is_list_only_for_the_exact_value() {
        assert_eq!(DEFAULT_LAYOUT, "grid");
        assert_eq!(layout_class("list"), "list");
        assert_eq!(layout_class("grid"), "grid");
        assert_eq!(layout_class(""), "grid");
        assert_eq!(layout_class("List"), "grid");
    }

    #[test]
    fn thumbnail_blur_class() {
        assert_eq!(thumbnail_classes(false), vec!["thumbnailImage"]);
        assert_eq!(thumbnail_classes(true), vec!["thumbnailImage", "blur"]);
    }

    #[test]
    fn zero_item_count_still_shows() {
        assert!(!item_count_shown(None));
        assert!(item_count_shown(Some(0)));
        assert!(item_count_shown(Some(12)));
    }

    #[test]
    fn title_attribute_needs_a_line_limit() {
        assert_eq!(title_attribute(2, "Title"), Some("Title"));
        assert_eq!(title_attribute(0, "Title"), None);
        assert_eq!(title_attribute(-1, "Title"), None);
    }

    #[test]
    fn empty_author_reads_as_anonymous() {
        assert_eq!(author_label(Some("Channel"), "Anonymous"), "Channel");
        assert_eq!(author_label(Some(""), "Anonymous"), "Anonymous");
        assert_eq!(author_label(None, "Anonymous"), "Anonymous");
    }

    #[test]
    fn channel_link_rules() {
        assert!(enable_channel_links(false));
        assert!(!enable_channel_links(true));
        assert!(channel_route_built(Some("abc")));
        assert!(!channel_route_built(Some("")));
        assert!(!channel_route_built(None));
        assert_eq!(channel_name_element(true, true), "router-link");
        assert_eq!(channel_name_element(true, false), "bdi");
        assert_eq!(channel_name_element(false, true), "bdi");
        assert!(channel_route_carried(true, true));
        assert!(!channel_route_carried(false, false));
    }

    #[test]
    fn channel_avatar_visibility() {
        assert!(channel_avatar_enabled(false));
        assert!(!channel_avatar_enabled(true));
        assert!(show_channel_avatar(false, Some("https://img"), false));
        assert!(show_channel_avatar(false, None, true));
        assert!(show_channel_avatar(false, Some(""), true));
        assert!(!show_channel_avatar(false, Some(""), false));
        assert!(!show_channel_avatar(false, None, false));
        assert!(!show_channel_avatar(true, Some("https://img"), true));
    }

    #[test]
    fn bare_menu_is_copy_and_website_without_separator() {
        let items = menu_items(&inputs());
        assert_eq!(
            actions(&items),
            vec![MenuAction::CopyLink, MenuAction::OpenWebsite]
        );
        assert_eq!(items[0].label_key, Some("Share.Copy Link"));
        assert_eq!(items[0].enabled, Some(true));
        assert!(!items[0].quick_action);
        // No metadata: the platform id fills the label and the fallback
        // icon is used.
        assert_eq!(items[1].platform_name.as_deref(), Some("peertube"));
        assert_eq!(
            items[1].icon,
            Some(["fas".to_string(), "up-right-from-square".to_string()])
        );
    }

    #[test]
    fn open_in_items_come_first_with_a_separator() {
        let mut menu = inputs();
        menu.tabs_enabled = true;
        menu.is_electron = true;
        menu.incognito_tabs_enabled = true;
        menu.is_capacitor = true;
        let items = menu_items(&menu);
        assert_eq!(
            actions(&items),
            vec![
                MenuAction::OpenInNewTab { make_active: true },
                MenuAction::OpenInNewWindow,
                MenuAction::OpenInIncognitoTab,
                MenuAction::Separator,
                MenuAction::CopyLink,
                MenuAction::OpenWebsite,
                MenuAction::ShareLink,
            ]
        );
        assert_eq!(items[0].short_label_key, Some("New Tab"));
        assert!(items[0].quick_action);
        assert_eq!(items[1].short_label_key, Some("New Window"));
        assert!(items[1].quick_action);
        assert_eq!(items[2].short_label_key, None);
        assert!(!items[2].quick_action);
        let separator = &items[3];
        assert_eq!(separator.label_key, None);
        assert_eq!(separator.icon, None);
        assert_eq!(separator.enabled, None);
    }

    #[test]
    fn background_tabs_do_not_become_active() {
        let mut menu = inputs();
        menu.tabs_enabled = true;
        menu.open_new_tabs_in_background = true;
        let items = menu_items(&menu);
        assert_eq!(
            items[0].action,
            MenuAction::OpenInNewTab { make_active: false }
        );
    }

    #[test]
    fn platform_name_and_icon_win_over_fallbacks() {
        let mut menu = inputs();
        menu.platform_name = Some("PeerTube".to_string());
        menu.platform_icon = Some(["fas".to_string(), "peertube".to_string()]);
        let items = menu_items(&menu);
        assert_eq!(items[1].platform_name.as_deref(), Some("PeerTube"));
        assert_eq!(
            items[1].icon,
            Some(["fas".to_string(), "peertube".to_string()])
        );
    }

    #[test]
    fn capacitor_alone_adds_share_without_separator() {
        let mut menu = inputs();
        menu.is_capacitor = true;
        let items = menu_items(&menu);
        assert_eq!(
            actions(&items),
            vec![
                MenuAction::CopyLink,
                MenuAction::OpenWebsite,
                MenuAction::ShareLink
            ]
        );
        assert_eq!(items[2].label_key, Some("Share.Share Link"));
    }
}
