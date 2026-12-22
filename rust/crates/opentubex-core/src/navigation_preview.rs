//! The layout decisions of
//! `src/renderer/components/Settings/Appearance/InterfaceCustomizer/NavigationPreview.vue`.
//!
//! Caller boundary: Vue/DOM rendering, the store getters, i18n, the
//! availability filter (`filterAvailableNavigationItems`, whose logic
//! lives in `navigation_availability`), the item definitions
//! (`navigation_items`), profile name/initial resolution, and the
//! Invidious thumbnail rewrite stay with the caller, which passes the
//! resolved items and settings in. There is no direct JavaScript unit
//! test for this component, so the tests below follow the branches of
//! the source instead.

/// Class on the preview root, beside the layout and state classes.
pub const PREVIEW_CLASS: &str = "navigationPreview";
/// Placeholder cards behind the preview navigation.
pub const PREVIEW_CARD_COUNT: usize = 6;
/// Subscribed channels shown in the desktop rail, padded with
/// placeholders so the option remains visible without subscriptions.
pub const PREVIEW_CHANNEL_COUNT: usize = 4;
/// Destinations the mobile bar shows before the rest move into More:
/// like the side navigation, pins move the fifth destination into More.
pub const MOBILE_PRIMARY_LIMIT: usize = 4;

/// Which navigation the preview imitates; the prop validator only
/// accepts these two, defaulting to desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewLayout {
    Desktop,
    Mobile,
}

impl PreviewLayout {
    pub fn from_prop(value: &str) -> Option<Self> {
        match value {
            "desktop" => Some(PreviewLayout::Desktop),
            "mobile" => Some(PreviewLayout::Mobile),
            _ => None,
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            PreviewLayout::Desktop => "desktop",
            PreviewLayout::Mobile => "mobile",
        }
    }
}

/// The settings the preview root's classes and header read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewSettings<'a> {
    pub layout: PreviewLayout,
    /// `getNavigationBarLabels`: `"none"`, `"active"`, or anything else.
    pub navigation_bar_labels: &'a str,
    pub floating_navigation_bar: bool,
    pub hide_labels_side_bar: bool,
    /// `getPhoneHistoryButtons`: `"both"`, `"forward"`, `"none"`, ...
    pub phone_history_buttons: &'a str,
}

/// The classes on the preview root after the layout class, in template
/// order.
pub fn root_classes(settings: &PreviewSettings) -> Vec<&'static str> {
    let mut classes = vec![settings.layout.class()];
    if settings.navigation_bar_labels == "none" {
        classes.push("compactLabels");
    }
    if settings.navigation_bar_labels == "active" {
        classes.push("activeLabelOnly");
    }
    if settings.floating_navigation_bar {
        classes.push("floatingBar");
    }
    if settings.layout == PreviewLayout::Desktop && settings.hide_labels_side_bar {
        classes.push("hiddenLabels");
    }
    classes
}

/// Whether the header shows the phone history arrows (and the icon-only
/// logo) instead of the full logo: mobile layout with history buttons
/// not turned off.
pub fn mobile_history_buttons(settings: &PreviewSettings) -> bool {
    settings.layout == PreviewLayout::Mobile && settings.phone_history_buttons != "none"
}

/// Whether the back arrow joins the forward arrow: only with `"both"`.
pub fn shows_back_arrow(settings: &PreviewSettings) -> bool {
    mobile_history_buttons(settings) && settings.phone_history_buttons == "both"
}

/// Whether any pinned channel or playlist exists. A pinned channel
/// counts when yt-dlp is supported or the channel has no platform;
/// a pinned playlist counts when it still exists.
pub fn has_pins(
    pinned_channel_platforms: &[Option<&str>],
    supports_yt_dlp: bool,
    pinned_playlist_ids: &[&str],
    playlist_ids: &[&str],
) -> bool {
    if pinned_channel_platforms
        .iter()
        .any(|platform| supports_yt_dlp || platform.is_none())
    {
        return true;
    }
    !pinned_playlist_ids.is_empty()
        && playlist_ids
            .iter()
            .any(|id| pinned_playlist_ids.contains(id))
}

/// Whether the mobile bar gets a More destination: more items than fit
/// beside it, or any pins.
pub fn show_mobile_more(item_count: usize, has_pins: bool) -> bool {
    item_count > MOBILE_PRIMARY_LIMIT + 1 || has_pins
}

/// The destinations the mobile bar shows directly: the first four when
/// More exists, otherwise all of them.
pub fn mobile_primary_items<T>(items: &[T], show_mobile_more: bool) -> &[T] {
    if show_mobile_more {
        &items[..items.len().min(MOBILE_PRIMARY_LIMIT)]
    } else {
        items
    }
}

/// One subscribed channel as the rail shows it; a placeholder has no
/// thumbnail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewChannel {
    pub key: String,
    pub thumbnail: Option<String>,
}

/// A subscription the caller read from the active profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subscription<'a> {
    pub id: &'a str,
    pub thumbnail: Option<&'a str>,
}

/// Resizes a channel thumbnail URL to the rail's 35px: the first
/// `=s<digits>` becomes `=s35`, as the original's unanchored replace.
pub fn resize_thumbnail(thumbnail: &str) -> String {
    let bytes = thumbnail.as_bytes();
    let mut index = 0;
    while index + 2 < bytes.len() {
        if bytes[index] == b'=' && bytes[index + 1] == b's' && bytes[index + 2].is_ascii_digit() {
            let mut end = index + 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            return format!("{}=s35{}", &thumbnail[..index], &thumbnail[end..]);
        }
        index += 1;
    }
    thumbnail.to_string()
}

/// The rail's channels: the first four subscriptions with resized
/// thumbnails (rewritten through the Invidious instance by the caller
/// when one is in use), padded with placeholders up to four.
pub fn preview_channels(
    subscriptions: &[Subscription],
    invidious_instance_url: Option<&str>,
    mut to_invidious: impl FnMut(&str, &str) -> String,
) -> Vec<PreviewChannel> {
    let mut channels: Vec<PreviewChannel> = subscriptions
        .iter()
        .take(PREVIEW_CHANNEL_COUNT)
        .map(|channel| {
            let thumbnail = channel.thumbnail.map(resize_thumbnail);
            PreviewChannel {
                key: channel.id.to_string(),
                thumbnail: match (&thumbnail, invidious_instance_url) {
                    (Some(url), Some(instance)) => Some(to_invidious(url, instance)),
                    _ => thumbnail,
                },
            }
        })
        .collect();
    while channels.len() < PREVIEW_CHANNEL_COUNT {
        channels.push(PreviewChannel {
            key: format!("placeholder-{}", channels.len()),
            thumbnail: None,
        });
    }
    channels
}

/// Whether the item at `index` renders active: the first destination.
pub fn is_active_item(index: usize) -> bool {
    index == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PreviewSettings<'static> {
        PreviewSettings {
            layout: PreviewLayout::Desktop,
            navigation_bar_labels: "all",
            floating_navigation_bar: false,
            hide_labels_side_bar: false,
            phone_history_buttons: "none",
        }
    }

    #[test]
    fn the_layout_prop_only_accepts_desktop_and_mobile() {
        assert_eq!(
            PreviewLayout::from_prop("desktop"),
            Some(PreviewLayout::Desktop)
        );
        assert_eq!(
            PreviewLayout::from_prop("mobile"),
            Some(PreviewLayout::Mobile)
        );
        assert_eq!(PreviewLayout::from_prop("tablet"), None);
    }

    #[test]
    fn root_classes_follow_the_settings() {
        assert_eq!(root_classes(&settings()), ["desktop"]);
        let mut compact = settings();
        compact.navigation_bar_labels = "none";
        compact.floating_navigation_bar = true;
        compact.hide_labels_side_bar = true;
        assert_eq!(
            root_classes(&compact),
            ["desktop", "compactLabels", "floatingBar", "hiddenLabels"]
        );
        let mut active = settings();
        active.layout = PreviewLayout::Mobile;
        active.navigation_bar_labels = "active";
        active.hide_labels_side_bar = true;
        // Hidden side-bar labels are a desktop-only class.
        assert_eq!(root_classes(&active), ["mobile", "activeLabelOnly"]);
    }

    #[test]
    fn history_arrows_need_mobile_and_a_setting() {
        let mut mobile = settings();
        mobile.layout = PreviewLayout::Mobile;
        assert!(!mobile_history_buttons(&mobile));
        mobile.phone_history_buttons = "forward";
        assert!(mobile_history_buttons(&mobile));
        assert!(!shows_back_arrow(&mobile));
        mobile.phone_history_buttons = "both";
        assert!(shows_back_arrow(&mobile));
        let mut desktop = settings();
        desktop.phone_history_buttons = "both";
        assert!(!mobile_history_buttons(&desktop));
    }

    #[test]
    fn pins_come_from_channels_or_existing_playlists() {
        assert!(has_pins(&[None], false, &[], &[]));
        assert!(!has_pins(&[Some("twitch")], false, &[], &[]));
        assert!(has_pins(&[Some("twitch")], true, &[], &[]));
        assert!(has_pins(&[], false, &["pl1"], &["pl1", "pl2"]));
        assert!(!has_pins(&[], false, &["gone"], &["pl1"]));
        assert!(!has_pins(&[], false, &[], &["pl1"]));
    }

    #[test]
    fn more_appears_past_five_items_or_with_pins() {
        assert!(!show_mobile_more(5, false));
        assert!(show_mobile_more(6, false));
        assert!(show_mobile_more(2, true));
        let items = [1, 2, 3, 4, 5, 6];
        assert_eq!(mobile_primary_items(&items, true), [1, 2, 3, 4]);
        assert_eq!(mobile_primary_items(&items, false), items);
        assert_eq!(mobile_primary_items(&items[..2], true), [1, 2]);
    }

    #[test]
    fn channels_resize_pad_and_rewrite() {
        assert_eq!(
            resize_thumbnail("https://yt3.example/avatar=s176-c-k"),
            "https://yt3.example/avatar=s35-c-k"
        );
        assert_eq!(
            resize_thumbnail("https://example/plain"),
            "https://example/plain"
        );
        let subscriptions = [
            Subscription {
                id: "UC1",
                thumbnail: Some("https://yt3.example/a=s88"),
            },
            Subscription {
                id: "UC2",
                thumbnail: None,
            },
        ];
        let channels = preview_channels(
            &subscriptions,
            Some("https://inv.example"),
            |url, instance| format!("{instance}/proxy/{url}"),
        );
        assert_eq!(channels.len(), 4);
        assert_eq!(
            channels[0].thumbnail.as_deref(),
            Some("https://inv.example/proxy/https://yt3.example/a=s35")
        );
        assert_eq!(channels[1].thumbnail, None);
        assert_eq!(channels[2].key, "placeholder-2");
        assert_eq!(channels[3].key, "placeholder-3");
        // Without an instance the resized thumbnail is used as-is, and
        // extra subscriptions are cut at four.
        let many: Vec<Subscription> = (0..6)
            .map(|_| Subscription {
                id: "UCx",
                thumbnail: Some("https://yt3.example/a=s88"),
            })
            .collect();
        let channels = preview_channels(&many, None, |url, _| url.to_string());
        assert_eq!(channels.len(), 4);
        assert_eq!(
            channels[0].thumbnail.as_deref(),
            Some("https://yt3.example/a=s35")
        );
        assert!(is_active_item(0));
        assert!(!is_active_item(1));
    }
}
