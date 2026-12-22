//! Port of the pure decisions in
//! `src/renderer/components/ChannelDetails/ChannelDetails.vue`: the
//! channel tab definitions and which of them show, the overflow (More
//! tab) layout math, pinning a channel to navigation, which header
//! actions render, and the tab keyboard walk.
//!
//! Caller boundary: Vue rendering, the store, `ResizeObserver` and
//! DOM measurement, the button menu, subscriber-count formatting, the
//! labeled subscribe button's measured width, focus calls, and i18n
//! stay with the caller. Measurements arrive as numbers in the
//! source's order; label keys are returned untranslated.

/// The default current tab.
pub const DEFAULT_CURRENT_TAB: &str = "videos";
/// The channel search field's maximum length.
pub const SEARCH_MAX_LENGTH: usize = 255;
/// Translation key shown when the channel has no name.
pub const NAME_UNAVAILABLE_KEY: &str = "Channel.Channel Name Unavailable";
/// Translation key of the subscriber count line.
pub const SUBSCRIBER_COUNT_KEY: &str = "Global.Counts.Subscriber Count";
/// Translation key of the tab list's label.
pub const CHANNEL_TABS_KEY: &str = "Channel.Channel Tabs";
/// Translation key of the More tab.
pub const MORE_KEY: &str = "More";
/// Translation key of the channel search toggle and field.
pub const SEARCH_CHANNEL_KEY: &str = "Channel.Search Channel";
/// Translation key of the pin button while unpinned.
pub const PIN_KEY: &str = "User Playlists.Pin to Navigation";
/// Translation key of the pin button while pinned.
pub const UNPIN_KEY: &str = "User Playlists.Unpin from Navigation";
/// Host pinned thumbnails are rewritten to, so pins survive backend
/// changes.
pub const PIN_THUMBNAIL_HOST: &str = "https://yt3.googleusercontent.com";

/// One channel tab: its ID, panel, icon name, and label key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelTab {
    pub id: &'static str,
    pub panel: &'static str,
    pub icon: &'static str,
    pub label_key: &'static str,
}

const fn tab(
    id: &'static str,
    panel: &'static str,
    icon: &'static str,
    label_key: &'static str,
) -> ChannelTab {
    ChannelTab {
        id,
        panel,
        icon,
        label_key,
    }
}

/// Every channel tab, in render order.
pub const TAB_DEFINITIONS: [ChannelTab; 11] = [
    tab("home", "homePanel", "house", "Channel.Home.Home"),
    tab("videos", "videoPanel", "video", "Channel.Videos.Videos"),
    tab("shorts", "shortPanel", "play", "Global.Shorts"),
    tab("live", "livePanel", "tower-broadcast", "Channel.Live.Live"),
    tab(
        "releases",
        "releasePanel",
        "headphones",
        "Channel.Releases.Releases",
    ),
    tab("shows", "showsPanel", "tv", "Channel.Shows.Shows"),
    tab(
        "podcasts",
        "podcastPanel",
        "podcast",
        "Channel.Podcasts.Podcasts",
    ),
    tab(
        "courses",
        "coursesPanel",
        "book-open",
        "Channel.Courses.Courses",
    ),
    tab(
        "playlists",
        "playlistPanel",
        "list",
        "Channel.Playlists.Playlists",
    ),
    tab("community", "communityPanel", "rss", "Global.Posts"),
    tab("about", "aboutPanel", "circle-info", "Channel.About.About"),
];

/// The tabs that render: the visible ones in definition order, with
/// About always shown. Unknown or repeated visible IDs change
/// nothing.
pub fn shown_tabs(visible_tabs: &[String]) -> Vec<&'static ChannelTab> {
    TAB_DEFINITIONS
        .iter()
        .filter(|tab| tab.id == "about" || visible_tabs.iter().any(|id| id == tab.id))
        .collect()
}

/// A tab element's ID, `${tab}Tab`.
pub fn tab_element_id(tab_id: &str) -> String {
    format!("{tab_id}Tab")
}

/// The overflow tab standing in for the current one, when the current
/// tab does not fit in the row. `None` mirrors the source's `null`
/// (and its `undefined` when the overflow names a tab that is not
/// shown).
pub fn selected_overflow_tab<'a>(
    overflow_tabs: &[String],
    current_tab: &str,
    shown: &[&'a ChannelTab],
) -> Option<&'a ChannelTab> {
    if overflow_tabs.iter().any(|id| id == current_tab) {
        shown.iter().copied().find(|tab| tab.id == current_tab)
    } else {
        None
    }
}

/// A tab's `tabindex`. When the More tab stands in for the selected
/// tab it takes the tab stop and every row tab leaves it; search
/// results belong to Home and Videos, so both stay reachable then.
pub fn tab_index(current_tab: &str, tab_id: &str, has_selected_overflow: bool) -> i32 {
    if has_selected_overflow {
        -1
    } else if current_tab == tab_id
        || (current_tab == "search" && matches!(tab_id, "home" | "videos"))
    {
        0
    } else {
        -1
    }
}

/// The More tab's rendering: it reads as selected while it stands in
/// for the current tab, and as overflowed (hidden by CSS) when
/// nothing overflows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoreTab {
    pub selected: bool,
    pub overflowed: bool,
    pub tabindex: i32,
    /// The selected tab's label replaces "More" in the tab.
    pub show_selected_label: bool,
}

pub fn more_tab(overflow_count: usize, has_selected_overflow: bool) -> MoreTab {
    MoreTab {
        selected: has_selected_overflow,
        overflowed: overflow_count == 0,
        tabindex: if has_selected_overflow { 0 } else { -1 },
        show_selected_label: has_selected_overflow,
    }
}

/// One More-menu entry: a checked radio for the current tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoreTabItem {
    pub tab_id: &'static str,
    pub label_key: &'static str,
    pub icon: &'static str,
    pub checked: bool,
    pub enabled: bool,
}

/// The More menu's entries, in overflow order. Overflow IDs with no
/// shown tab are skipped; the source would fail reading their label,
/// which cannot happen for overflow built from the shown tabs.
pub fn more_tab_items(
    overflow_tabs: &[String],
    current_tab: &str,
    shown: &[&ChannelTab],
) -> Vec<MoreTabItem> {
    overflow_tabs
        .iter()
        .filter_map(|id| shown.iter().find(|tab| tab.id == id.as_str()))
        .map(|tab| MoreTabItem {
            tab_id: tab.id,
            label_key: tab.label_key,
            icon: tab.icon,
            checked: current_tab == tab.id,
            enabled: true,
        })
        .collect()
}

/// The More menu opens only when something actually overflows.
pub fn open_more_tabs(overflow_count: usize) -> bool {
    overflow_count > 0
}

/// A pinned channel as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedChannel {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
}

pub fn is_pinned_to_navigation(pinned: &[PinnedChannel], channel_id: &str) -> bool {
    pinned.iter().any(|channel| channel.id == channel_id)
}

/// The thumbnail stored with a pin: any `http(s)://<host>/ggpht`
/// prefix becomes the upstream host, so the pin can change backends.
/// The source's pattern needs no boundary after `ggpht`, and an
/// uppercase scheme does not match.
pub fn pin_thumbnail(thumbnail_url: Option<&str>) -> Option<String> {
    let url = thumbnail_url?;
    for scheme in ["https://", "http://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            if let Some(slash) = rest.find('/') {
                if slash > 0 && rest[slash..].starts_with("/ggpht") {
                    return Some(format!("{PIN_THUMBNAIL_HOST}{}", &rest[slash + 6..]));
                }
            }
            return Some(url.to_string());
        }
    }
    Some(url.to_string())
}

/// Toggling the pin: the new pinned list to save, then the metadata
/// refresh that runs only when saving succeeded. Unpinning an
/// unpinnable channel still works; pinning one does nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinToggle {
    pub pinned_channels: Vec<PinnedChannel>,
    /// The refresh's name: the prop as given, empty or missing
    /// included, unlike the pin's own name.
    pub refresh_name: Option<String>,
    pub refresh_thumbnail: Option<String>,
}

pub fn toggle_pinned_to_navigation(
    pinned: &[PinnedChannel],
    channel_id: &str,
    name: Option<&str>,
    thumbnail_url: Option<&str>,
    can_pin: bool,
) -> Option<PinToggle> {
    let is_pinned = is_pinned_to_navigation(pinned, channel_id);
    if !is_pinned && !can_pin {
        return None;
    }
    let mut next: Vec<PinnedChannel> = pinned
        .iter()
        .filter(|channel| channel.id != channel_id)
        .cloned()
        .collect();
    if !is_pinned {
        next.push(PinnedChannel {
            id: channel_id.to_string(),
            // An empty or missing name falls back to the ID.
            name: name
                .filter(|name| !name.is_empty())
                .unwrap_or(channel_id)
                .to_string(),
            thumbnail: pin_thumbnail(thumbnail_url),
        });
    }
    Some(PinToggle {
        pinned_channels: next,
        refresh_name: name.map(str::to_string),
        refresh_thumbnail: pin_thumbnail(thumbnail_url),
    })
}

/// The banner area: the image renders only with a URL that has not
/// failed, and the container takes its default styling otherwise. An
/// empty URL counts as none, as the template's truthiness does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BannerState {
    pub show_image: bool,
    pub default_style: bool,
}

pub fn banner_state(banner_url: Option<&str>, load_failed: bool) -> BannerState {
    let has_url = banner_url.is_some_and(|url| !url.is_empty());
    BannerState {
        show_image: has_url && !load_failed,
        default_style: !has_url || load_failed,
    }
}

/// Whether the thumbnail image renders, or the fallback icon does.
pub fn show_thumbnail_image(thumbnail_url: Option<&str>, load_failed: bool) -> bool {
    thumbnail_url.is_some_and(|url| !url.is_empty()) && !load_failed
}

/// The name the verified badge reads: the channel name, or the
/// unavailable key when it is missing or empty.
pub fn badge_name(name: Option<&str>) -> &str {
    name.filter(|name| !name.is_empty())
        .unwrap_or(NAME_UNAVAILABLE_KEY)
}

/// Whether the subscriber count shows: a count of zero still counts,
/// only a missing count or the hide setting removes it.
pub fn show_sub_count(sub_count: Option<i64>, hide_channel_subscriptions: bool) -> bool {
    sub_count.is_some() && !hide_channel_subscriptions
}

/// The formatted count, or `None` while subscriptions are hidden;
/// the caller formats the number itself.
pub fn formatted_sub_count(
    formatted: Option<String>,
    hide_channel_subscriptions: bool,
) -> Option<String> {
    if hide_channel_subscriptions {
        None
    } else {
        formatted
    }
}

/// Whether the handle/count metadata line renders.
pub fn show_metadata(handle: Option<&str>, show_sub_count: bool) -> bool {
    handle.is_some_and(|handle| !handle.is_empty()) || show_sub_count
}

/// The header facts the template branches on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderVisibility {
    pub has_error_message: bool,
    pub show_search_bar: bool,
    pub show_share_menu: bool,
    pub hide_sharing_actions: bool,
    pub hide_unsubscribe_button: bool,
    pub is_subscribed: bool,
    pub can_pin: bool,
    pub is_pinned: bool,
}

/// Which header actions and rows render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderActions {
    pub search_toggle: bool,
    pub share_button: bool,
    pub pin_button: bool,
    /// A subscribed channel keeps its button through an error, so it
    /// can still unsubscribe.
    pub subscribe_button: bool,
    pub tabs_row: bool,
    /// The search field sits inside the tabs row, so an error hides
    /// it too.
    pub search_field: bool,
}

pub fn header_actions(visibility: HeaderVisibility) -> HeaderActions {
    HeaderActions {
        search_toggle: visibility.show_search_bar && !visibility.has_error_message,
        share_button: !visibility.hide_sharing_actions && visibility.show_share_menu,
        pin_button: visibility.can_pin || visibility.is_pinned,
        subscribe_button: !visibility.hide_unsubscribe_button
            && (!visibility.has_error_message || visibility.is_subscribed),
        tabs_row: !visibility.has_error_message,
        search_field: visibility.show_search_bar && !visibility.has_error_message,
    }
}

/// The search toggle's pressed state and theme while expanded.
pub fn search_toggle_theme(search_expanded: bool) -> &'static str {
    if search_expanded {
        "secondary"
    } else {
        "base-no-default"
    }
}

/// The pin button's title key, icon, and theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinButton {
    pub title_key: &'static str,
    pub icon: &'static str,
    pub theme: &'static str,
    pub pressed: bool,
}

pub fn pin_button(is_pinned: bool) -> PinButton {
    PinButton {
        title_key: if is_pinned { UNPIN_KEY } else { PIN_KEY },
        icon: if is_pinned {
            "thumbtack-slash"
        } else {
            "thumbtack"
        },
        theme: if is_pinned {
            "secondary"
        } else {
            "base-no-default"
        },
        pressed: is_pinned,
    }
}

/// JavaScript `Number.parseFloat(value) || 0` for a CSS length: the
/// leading number, or zero when there is none.
pub fn px(value: &str) -> f64 {
    let text = value.trim_start();
    let bytes = text.as_bytes();
    let mut end = 0;
    if end < bytes.len() && matches!(bytes[end], b'+' | b'-') {
        end += 1;
    }
    if text[end..].starts_with("Infinity") {
        return if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits = true;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits = true;
        }
    }
    if !digits {
        return 0.0;
    }
    if end < bytes.len() && matches!(bytes[end], b'e' | b'E') {
        let mut exp = end + 1;
        if exp < bytes.len() && matches!(bytes[exp], b'+' | b'-') {
            exp += 1;
        }
        let exp_start = exp;
        while exp < bytes.len() && bytes[exp].is_ascii_digit() {
            exp += 1;
        }
        if exp > exp_start {
            end = exp;
        }
    }
    text[..end].parse::<f64>().unwrap_or(0.0)
}

/// One measured tab: its label width, its width without an icon
/// (label plus inline padding), and with one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabMeasure<'a> {
    pub id: &'a str,
    pub label: f64,
    pub width: f64,
    pub with_icon: f64,
}

/// A tab's measured widths from its parts. Icons are 1.25em wide,
/// measured from their font size because hidden icons have no box.
pub fn measure_tab(
    id: &str,
    label_width: f64,
    padding_inline_start: f64,
    padding_inline_end: f64,
    icon_font_size: f64,
    column_gap: f64,
) -> TabMeasure<'_> {
    let width = label_width + padding_inline_start + padding_inline_end;
    TabMeasure {
        id,
        label: label_width,
        width,
        with_icon: width + icon_font_size * 1.25 + column_gap,
    }
}

/// The tabs layout: whether icons hide, and which tabs overflow into
/// the More menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabsLayout {
    pub hide_tab_icons: bool,
    pub overflow_tabs: Vec<String>,
}

fn row_width(tabs: &[TabMeasure], gap: f64, with_icon: bool) -> f64 {
    let sum: f64 = tabs
        .iter()
        .map(|tab| if with_icon { tab.with_icon } else { tab.width })
        .sum();
    sum + (tabs.len().saturating_sub(1) as f64) * gap
}

/// Shows every tab in one row: with icons if they fit, otherwise
/// without, and otherwise as many as fit before a More tab listing
/// the rest. `container_width` gains the source's half-pixel slack;
/// a row with no usable width, or an unrendered one, keeps its
/// previous layout, which `None` reports. The More tab widens to the
/// selected tab's label when that tab would overflow.
pub fn update_tabs_layout(
    rendered: bool,
    container_width: f64,
    gap: f64,
    tabs: &[TabMeasure],
    more_chrome: f64,
    more_text_width: f64,
    current_tab: &str,
) -> Option<TabsLayout> {
    if !rendered {
        return None;
    }
    let available = container_width + 0.5;
    if available <= 0.5 {
        return None;
    }
    let hide_icons = row_width(tabs, gap, true) > available;
    let mut overflow = Vec::new();
    if hide_icons && row_width(tabs, gap, false) > available {
        let fitting = |label: f64| {
            let more_width = more_chrome + more_text_width.max(label);
            let mut count = 0;
            while count < tabs.len()
                && row_width(&tabs[..count + 1], gap, false) + gap + more_width <= available
            {
                count += 1;
            }
            count
        };
        let mut count = fitting(0.0);
        if let Some(selected) = tabs.iter().position(|tab| tab.id == current_tab) {
            if selected >= count {
                count = fitting(tabs[selected].label);
            }
        }
        overflow = tabs[count..].iter().map(|tab| tab.id.to_string()).collect();
    }
    Some(TabsLayout {
        hide_tab_icons: hide_icons,
        overflow_tabs: overflow,
    })
}

/// Whether the subscribe button drops its label: the actions row,
/// with the button at its labeled width, must fit the info row.
/// `child_widths` are the row's children; zero-width ones do not
/// count. `None` keeps the previous state for an unrendered or
/// widthless row.
pub fn update_compact_subscribe(
    rendered: bool,
    info_width: f64,
    child_widths: &[f64],
    column_gap: f64,
    subscribe_adjustment: f64,
) -> Option<bool> {
    if !rendered {
        return None;
    }
    let available = info_width + 0.5;
    if available <= 0.5 {
        return None;
    }
    let children: Vec<f64> = child_widths
        .iter()
        .copied()
        .filter(|width| *width > 0.0)
        .collect();
    let mut width: f64 = children.iter().sum();
    width += (children.len().saturating_sub(1) as f64) * column_gap;
    width += subscribe_adjustment;
    Some(width > available)
}

/// Changing tabs from the keyboard or a menu: the emitted tab and
/// whether focus moves with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeTab {
    pub tab_id: String,
    pub move_focus: bool,
}

pub fn change_tab(tab_id: &str, move_focus: bool) -> ChangeTab {
    ChangeTab {
        tab_id: tab_id.to_string(),
        move_focus,
    }
}

/// A pointer change never moves focus, and blurs the focused element
/// for a real click (`detail` above zero), not a keyboard press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerChangeTab {
    pub change: ChangeTab,
    pub blur_active_element: bool,
}

pub fn change_tab_from_pointer(
    tab_id: &str,
    detail: i64,
    active_is_element: bool,
) -> PointerChangeTab {
    PointerChangeTab {
        change: change_tab(tab_id, false),
        blur_active_element: detail > 0 && active_is_element,
    }
}

/// Where keyboard focus lands after a tab change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabFocusTarget {
    /// The tab's own element.
    Element(String),
    /// The More tab, standing in for an overflowed tab.
    MoreTab,
}

/// An arrow-key press on a tab. Alt leaves the press alone entirely;
/// otherwise the default is prevented and outlines show, even when
/// the walk lands on no tab (an empty visible list emits `undefined`
/// in the source, kept here as `change: None`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusTabPlan {
    pub prevent_default: bool,
    pub change: Option<ChangeTab>,
    pub focus: Option<TabFocusTarget>,
    pub show_outlines: bool,
}

/// Walks the visible tabs with wrap-around. The walk uses the
/// visible list as given, not the shown tabs: a current tab outside
/// it steps to the last tab going left and the first going right.
pub fn focus_tab(
    current_tab: &str,
    key: &str,
    alt_key: bool,
    visible_tabs: &[String],
    overflow_tabs: &[String],
) -> FocusTabPlan {
    if alt_key {
        return FocusTabPlan {
            prevent_default: false,
            change: None,
            focus: None,
            show_outlines: false,
        };
    }
    let index = visible_tabs.iter().position(|id| id == current_tab);
    let target = if visible_tabs.is_empty() {
        None
    } else if key == "ArrowLeft" {
        let at = match index {
            Some(at) if at > 0 => at - 1,
            _ => visible_tabs.len() - 1,
        };
        Some(visible_tabs[at].clone())
    } else {
        let at = (index.map_or(0, |at| at + 1)) % visible_tabs.len();
        Some(visible_tabs[at].clone())
    };
    let focus = target.as_ref().map(|tab| {
        if overflow_tabs.contains(tab) {
            TabFocusTarget::MoreTab
        } else {
            TabFocusTarget::Element(tab_element_id(tab))
        }
    });
    FocusTabPlan {
        prevent_default: true,
        change: target.map(|tab| change_tab(&tab, true)),
        focus,
        show_outlines: true,
    }
}

/// Typing in the channel search: emptying it clears the search,
/// anything else waits for the search action.
pub fn handle_search_input(query: &str) -> Option<String> {
    if query.is_empty() {
        Some(String::new())
    } else {
        None
    }
}

/// Toggling the search field: expanding focuses it on the next tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchToggle {
    pub expanded: bool,
    pub focus_search: bool,
}

pub fn toggle_search(search_expanded: bool) -> SearchToggle {
    SearchToggle {
        expanded: !search_expanded,
        focus_search: !search_expanded,
    }
}

/// Which load-failure flags a prop change resets: the banner's on a
/// new channel or banner, the thumbnail's on a new thumbnail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailureResets {
    pub banner: bool,
    pub thumbnail: bool,
}

pub fn failure_resets(
    id_changed: bool,
    banner_changed: bool,
    thumbnail_changed: bool,
) -> FailureResets {
    FailureResets {
        banner: id_changed || banner_changed,
        thumbnail: thumbnail_changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn shown_tabs_keep_definition_order_and_always_about() {
        let shown = shown_tabs(&ids(&["playlists", "videos", "videos", "gone"]));
        let shown_ids: Vec<&str> = shown.iter().map(|tab| tab.id).collect();
        assert_eq!(shown_ids, ["videos", "playlists", "about"]);
        assert_eq!(shown_tabs(&[]).len(), 1);
        assert_eq!(shown_tabs(&ids(&["about"])).len(), 1);
        assert_eq!(TAB_DEFINITIONS.len(), 11);
        assert_eq!(tab_element_id("videos"), "videosTab");
    }

    #[test]
    fn selected_overflow_tab_needs_overflow_and_shown() {
        let shown = shown_tabs(&ids(&["videos", "live"]));
        let selected = selected_overflow_tab(&ids(&["live"]), "live", &shown).expect("selected");
        assert_eq!(selected.id, "live");
        assert_eq!(
            selected_overflow_tab(&ids(&["live"]), "videos", &shown),
            None
        );
        assert_eq!(selected_overflow_tab(&[], "live", &shown), None);
        // Overflow naming an unshown tab finds nothing.
        assert_eq!(
            selected_overflow_tab(&ids(&["shorts"]), "shorts", &shown),
            None
        );
    }

    #[test]
    fn tab_index_and_more_tab() {
        assert_eq!(tab_index("videos", "videos", false), 0);
        assert_eq!(tab_index("videos", "live", false), -1);
        assert_eq!(tab_index("videos", "videos", true), -1);
        assert_eq!(tab_index("search", "home", false), 0);
        assert_eq!(tab_index("search", "videos", false), 0);
        assert_eq!(tab_index("search", "live", false), -1);
        assert_eq!(
            more_tab(0, false),
            MoreTab {
                selected: false,
                overflowed: true,
                tabindex: -1,
                show_selected_label: false,
            }
        );
        assert_eq!(more_tab(2, true).tabindex, 0);
        assert!(more_tab(2, true).selected);
        assert!(!more_tab(2, false).overflowed);
    }

    #[test]
    fn more_tab_items_check_the_current_tab() {
        let shown = shown_tabs(&ids(&["videos", "live", "shorts"]));
        let items = more_tab_items(&ids(&["live", "gone", "shorts"]), "shorts", &shown);
        assert_eq!(items.len(), 2);
        assert!(!items[0].checked);
        assert!(items[1].checked);
        assert!(items.iter().all(|item| item.enabled));
        assert!(open_more_tabs(1));
        assert!(!open_more_tabs(0));
    }

    #[test]
    fn pin_thumbnail_rewrites_only_ggpht_prefixes() {
        assert_eq!(
            pin_thumbnail(Some("https://yt3.ggpht.com/ggpht/abc")).as_deref(),
            Some("https://yt3.googleusercontent.com/abc")
        );
        assert_eq!(
            pin_thumbnail(Some("http://invidious.example/ggpht")).as_deref(),
            Some("https://yt3.googleusercontent.com")
        );
        // No boundary is needed after `ggpht`.
        assert_eq!(
            pin_thumbnail(Some("https://h.example/ggphtXYZ")).as_deref(),
            Some("https://yt3.googleusercontent.comXYZ")
        );
        assert_eq!(
            pin_thumbnail(Some("https://yt3.googleusercontent.com/abc")).as_deref(),
            Some("https://yt3.googleusercontent.com/abc")
        );
        assert_eq!(
            pin_thumbnail(Some("HTTPS://h.example/ggpht/abc")).as_deref(),
            Some("HTTPS://h.example/ggpht/abc")
        );
        assert_eq!(pin_thumbnail(None), None);
        assert_eq!(pin_thumbnail(Some("")).as_deref(), Some(""));
    }

    #[test]
    fn pin_toggle_appends_and_unpin_removes() {
        let pinned = vec![PinnedChannel {
            id: "a".to_string(),
            name: "A".to_string(),
            thumbnail: None,
        }];
        let plan = toggle_pinned_to_navigation(
            &pinned,
            "b",
            Some(""),
            Some("https://h.example/ggpht/x"),
            true,
        )
        .expect("pin");
        assert_eq!(plan.pinned_channels.len(), 2);
        // The pin's name falls back to the ID; the refresh keeps "".
        assert_eq!(plan.pinned_channels[1].name, "b");
        assert_eq!(plan.refresh_name.as_deref(), Some(""));
        assert_eq!(
            plan.refresh_thumbnail.as_deref(),
            Some("https://yt3.googleusercontent.com/x")
        );

        let unpin = toggle_pinned_to_navigation(&pinned, "a", Some("A"), None, false)
            .expect("unpin works without canPin");
        assert!(unpin.pinned_channels.is_empty());
        assert_eq!(
            toggle_pinned_to_navigation(&pinned, "b", Some("B"), None, false),
            None
        );
    }

    #[test]
    fn banner_thumbnail_and_name_states() {
        assert_eq!(
            banner_state(Some("https://x/banner"), false),
            BannerState {
                show_image: true,
                default_style: false
            }
        );
        assert!(banner_state(Some("https://x/banner"), true).default_style);
        assert!(!banner_state(Some(""), false).show_image);
        assert!(banner_state(None, false).default_style);
        assert!(show_thumbnail_image(Some("https://x/t"), false));
        assert!(!show_thumbnail_image(Some("https://x/t"), true));
        assert!(!show_thumbnail_image(Some(""), false));
        assert_eq!(badge_name(Some("Channel")), "Channel");
        assert_eq!(badge_name(Some("")), NAME_UNAVAILABLE_KEY);
        assert_eq!(badge_name(None), NAME_UNAVAILABLE_KEY);
    }

    #[test]
    fn sub_count_zero_still_shows() {
        assert!(show_sub_count(Some(0), false));
        assert!(!show_sub_count(None, false));
        assert!(!show_sub_count(Some(10), true));
        assert_eq!(
            formatted_sub_count(Some("1K".to_string()), false).as_deref(),
            Some("1K")
        );
        assert_eq!(formatted_sub_count(Some("1K".to_string()), true), None);
        assert!(show_metadata(Some("@handle"), false));
        assert!(!show_metadata(Some(""), false));
        assert!(show_metadata(None, true));
    }

    #[test]
    fn header_actions_follow_error_and_settings() {
        let normal = header_actions(HeaderVisibility {
            has_error_message: false,
            show_search_bar: true,
            show_share_menu: true,
            hide_sharing_actions: false,
            hide_unsubscribe_button: false,
            is_subscribed: false,
            can_pin: true,
            is_pinned: false,
        });
        assert!(normal.search_toggle);
        assert!(normal.share_button);
        assert!(normal.pin_button);
        assert!(normal.subscribe_button);
        assert!(normal.tabs_row);
        assert!(normal.search_field);

        let error = header_actions(HeaderVisibility {
            has_error_message: true,
            show_search_bar: true,
            show_share_menu: true,
            hide_sharing_actions: true,
            hide_unsubscribe_button: false,
            is_subscribed: true,
            can_pin: false,
            is_pinned: true,
        });
        assert!(!error.search_toggle);
        assert!(!error.share_button);
        assert!(error.pin_button);
        // Subscribed channels keep the button through an error.
        assert!(error.subscribe_button);
        assert!(!error.tabs_row);
        assert!(!error.search_field);

        let error_unsubscribed = header_actions(HeaderVisibility {
            has_error_message: true,
            show_search_bar: false,
            show_share_menu: false,
            hide_sharing_actions: false,
            hide_unsubscribe_button: true,
            is_subscribed: false,
            can_pin: false,
            is_pinned: false,
        });
        assert!(!error_unsubscribed.subscribe_button);
        assert!(!error_unsubscribed.pin_button);
    }

    #[test]
    fn toggle_and_pin_button_chrome() {
        assert_eq!(search_toggle_theme(true), "secondary");
        assert_eq!(search_toggle_theme(false), "base-no-default");
        assert_eq!(pin_button(false).icon, "thumbtack");
        assert_eq!(pin_button(true).icon, "thumbtack-slash");
        assert_eq!(pin_button(true).title_key, UNPIN_KEY);
        assert!(pin_button(true).pressed);
    }

    #[test]
    fn px_parses_like_parse_float() {
        assert_eq!(px("12px"), 12.0);
        assert_eq!(px(" 1.5em"), 1.5);
        assert_eq!(px(""), 0.0);
        assert_eq!(px("auto"), 0.0);
        assert_eq!(px("-3px"), -3.0);
        assert_eq!(px(".5px"), 0.5);
        assert_eq!(px("1e2px"), 100.0);
        assert_eq!(px("1e"), 1.0);
        assert_eq!(px("Infinity"), f64::INFINITY);
        assert_eq!(px("NaN"), 0.0);
    }

    fn measures() -> Vec<TabMeasure<'static>> {
        vec![
            measure_tab("home", 40.0, 10.0, 10.0, 16.0, 5.0),
            measure_tab("videos", 50.0, 10.0, 10.0, 16.0, 5.0),
            measure_tab("live", 30.0, 10.0, 10.0, 16.0, 5.0),
        ]
    }

    #[test]
    fn measure_tab_adds_padding_and_icon() {
        let tab = measures()[0];
        assert_eq!(tab.width, 60.0);
        assert_eq!(tab.with_icon, 60.0 + 20.0 + 5.0);
    }

    #[test]
    fn tabs_layout_keeps_icons_when_they_fit() {
        let tabs = measures();
        // With icons: 85 + 95 + 75 + 2 gaps of 4 = 263.
        let layout =
            update_tabs_layout(true, 300.0, 4.0, &tabs, 20.0, 30.0, "videos").expect("layout");
        assert!(!layout.hide_tab_icons);
        assert!(layout.overflow_tabs.is_empty());
        // Without icons the row is 60 + 70 + 50 + 8 = 188.
        let layout =
            update_tabs_layout(true, 200.0, 4.0, &tabs, 20.0, 30.0, "videos").expect("layout");
        assert!(layout.hide_tab_icons);
        assert!(layout.overflow_tabs.is_empty());
    }

    #[test]
    fn tabs_layout_overflows_into_more() {
        let tabs = measures();
        // More tab: chrome 20 + text 30 = 50. Home (60) + gap + More
        // fits in 120.5, adding Videos (70) does not.
        let layout =
            update_tabs_layout(true, 120.0, 4.0, &tabs, 20.0, 30.0, "home").expect("layout");
        assert!(layout.hide_tab_icons);
        assert_eq!(layout.overflow_tabs, ids(&["videos", "live"]));
        // The selected overflow tab widens More to its label (50), so
        // More is 70 wide: at 120 Home no longer fits before it, and
        // every tab overflows.
        let layout =
            update_tabs_layout(true, 120.0, 4.0, &tabs, 20.0, 30.0, "videos").expect("layout");
        assert_eq!(layout.overflow_tabs, ids(&["home", "videos", "live"]));
        // Wider, Home fits before the widened More tab again.
        let layout =
            update_tabs_layout(true, 140.0, 4.0, &tabs, 20.0, 30.0, "videos").expect("layout");
        assert_eq!(layout.overflow_tabs, ids(&["videos", "live"]));
        // Nothing fits before More: every tab overflows.
        let layout =
            update_tabs_layout(true, 60.0, 4.0, &tabs, 20.0, 30.0, "home").expect("layout");
        assert_eq!(layout.overflow_tabs, ids(&["home", "videos", "live"]));
    }

    #[test]
    fn tabs_layout_keeps_previous_when_unrendered_or_widthless() {
        let tabs = measures();
        assert_eq!(
            update_tabs_layout(false, 300.0, 4.0, &tabs, 20.0, 30.0, "home"),
            None
        );
        assert_eq!(
            update_tabs_layout(true, 0.0, 4.0, &tabs, 20.0, 30.0, "home"),
            None
        );
        assert_eq!(
            update_tabs_layout(true, -10.0, 4.0, &tabs, 20.0, 30.0, "home"),
            None
        );
    }

    #[test]
    fn compact_subscribe_when_actions_do_not_fit() {
        // 40 + 0 (skipped) + 30 + one gap of 8 + 50 adjustment = 128.
        assert_eq!(
            update_compact_subscribe(true, 120.0, &[40.0, 0.0, 30.0], 8.0, 50.0),
            Some(true)
        );
        assert_eq!(
            update_compact_subscribe(true, 200.0, &[40.0, 0.0, 30.0], 8.0, 50.0),
            Some(false)
        );
        assert_eq!(
            update_compact_subscribe(false, 200.0, &[40.0], 8.0, 0.0),
            None
        );
        assert_eq!(update_compact_subscribe(true, 0.0, &[40.0], 8.0, 0.0), None);
        assert_eq!(
            update_compact_subscribe(true, 100.0, &[], 8.0, 0.0),
            Some(false)
        );
    }

    #[test]
    fn pointer_change_blurs_only_real_clicks() {
        let click = change_tab_from_pointer("live", 1, true);
        assert_eq!(click.change.tab_id, "live");
        assert!(!click.change.move_focus);
        assert!(click.blur_active_element);
        assert!(!change_tab_from_pointer("live", 0, true).blur_active_element);
        assert!(!change_tab_from_pointer("live", 1, false).blur_active_element);
        assert!(change_tab("live", true).move_focus);
    }

    #[test]
    fn focus_tab_wraps_and_targets_overflow() {
        let visible = ids(&["home", "videos", "live"]);
        let plan = focus_tab("live", "ArrowRight", false, &visible, &[]);
        assert_eq!(plan.change.expect("change").tab_id, "home");
        assert_eq!(
            plan.focus,
            Some(TabFocusTarget::Element("homeTab".to_string()))
        );
        assert!(plan.prevent_default);
        assert!(plan.show_outlines);

        let plan = focus_tab("home", "ArrowLeft", false, &visible, &ids(&["live"]));
        assert_eq!(plan.change.expect("change").tab_id, "live");
        assert_eq!(plan.focus, Some(TabFocusTarget::MoreTab));
    }

    #[test]
    fn focus_tab_edges() {
        let visible = ids(&["home", "videos"]);
        // Alt leaves the press alone.
        let plan = focus_tab("home", "ArrowRight", true, &visible, &[]);
        assert!(!plan.prevent_default);
        assert_eq!(plan.change, None);
        assert!(!plan.show_outlines);
        // A current tab outside the visible list steps to an end.
        assert_eq!(
            focus_tab("search", "ArrowLeft", false, &visible, &[])
                .change
                .expect("change")
                .tab_id,
            "videos"
        );
        assert_eq!(
            focus_tab("search", "ArrowRight", false, &visible, &[])
                .change
                .expect("change")
                .tab_id,
            "home"
        );
        // An empty list still prevents the default and shows outlines.
        let plan = focus_tab("home", "ArrowRight", false, &[], &[]);
        assert!(plan.prevent_default);
        assert_eq!(plan.change, None);
        assert_eq!(plan.focus, None);
        assert!(plan.show_outlines);
    }

    #[test]
    fn search_input_toggle_and_failure_resets() {
        assert_eq!(handle_search_input(""), Some(String::new()));
        assert_eq!(handle_search_input("query"), None);
        assert_eq!(
            toggle_search(false),
            SearchToggle {
                expanded: true,
                focus_search: true
            }
        );
        assert_eq!(
            toggle_search(true),
            SearchToggle {
                expanded: false,
                focus_search: false
            }
        );
        assert!(failure_resets(true, false, false).banner);
        assert!(failure_resets(false, true, false).banner);
        assert!(!failure_resets(false, false, true).banner);
        assert!(failure_resets(false, false, true).thumbnail);
    }
}
