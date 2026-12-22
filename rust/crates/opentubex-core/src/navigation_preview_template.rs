//! The template structure of `NavigationPreview.vue`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/NavigationPreview.vue`)
//! that `navigation_preview` left in the markup: the preview window's
//! top bar, the desktop rail and mobile bottom bar, the placeholder
//! cards, and the channel thumbnails. Which items show, whether the
//! mobile "More" item appears, and the root classes are decided in
//! `navigation_preview`.
//!
//! Caller boundary: Vue rendering, i18n translation, the store,
//! profile name and color resolution, and the Invidious thumbnail
//! rewrite stay with the caller, which supplies the layout and the
//! history-button state. There is no direct JavaScript unit test for
//! this component, so the tests follow the template branches.

/// Class on the preview window inside the root.
pub const WINDOW_CLASS: &str = "previewWindow";
/// Class on the preview top bar.
pub const TOP_BAR_CLASS: &str = "previewTopBar";
/// Class on the top bar's start group.
pub const TOP_BAR_START_CLASS: &str = "previewTopBarStart";
/// Class on each top-bar icon, hidden from assistive tech.
pub const TOP_BAR_ICON_CLASS: &str = "previewTopBarIcon";
/// Class on the preview logo.
pub const LOGO_CLASS: &str = "previewLogo";
/// Extra logo class when the history arrows leave room only for the
/// icon, as in the header on a narrow phone.
pub const LOGO_ICON_CLASS: &str = "previewLogoIcon";
/// Class on the preview search pill.
pub const SEARCH_CLASS: &str = "previewSearch";
/// Class on the preview profile chip.
pub const PROFILE_CLASS: &str = "previewProfile";
/// Class on the profile icon inside the chip.
pub const PROFILE_ICON_CLASS: &str = "previewProfileIcon";
/// Class on the preview body under the top bar.
pub const BODY_CLASS: &str = "previewBody";
/// Class on the desktop navigation rail.
pub const RAIL_CLASS: &str = "previewRail";
/// Class on the mobile bottom bar.
pub const BOTTOM_BAR_CLASS: &str = "previewBottomBar";
/// Class on each navigation item in either bar.
pub const NAV_ITEM_CLASS: &str = "previewNavItem";
/// Extra class on the first, active, navigation item.
pub const ACTIVE_CLASS: &str = "active";
/// Attribute naming a navigation item's id; the mobile overflow
/// item's value is `more`.
pub const NAV_ITEM_ATTRIBUTE: &str = "data-preview-navigation-item";
/// The overflow item's attribute value.
pub const MORE_ITEM_ID: &str = "more";
/// Class on a navigation item's icon wrapper.
pub const NAV_ICON_CLASS: &str = "previewNavIcon";
/// Class on a navigation item's label.
pub const NAV_LABEL_CLASS: &str = "previewNavLabel";
/// Class on each subscription channel placeholder in the rail.
pub const CHANNEL_CLASS: &str = "previewChannel";
/// Class on the placeholder page beside the rail.
pub const PAGE_CLASS: &str = "previewPage";
/// Class on each placeholder card.
pub const CARD_CLASS: &str = "previewCard";
/// Class on a card's thumbnail block.
pub const THUMBNAIL_CLASS: &str = "previewThumbnail";
/// Class on a card's text line.
pub const LINE_CLASS: &str = "previewLine";
/// Extra class on a card's shorter second line.
pub const SHORT_LINE_CLASS: &str = "short";

/// Label key of the mobile overflow item.
pub const MORE_KEY: &str = "More";
/// Icon of the desktop top bar's menu button.
pub const MENU_ICON: [&str; 2] = ["fas", "bars"];
/// Icon of the mobile history back arrow, shown only when both
/// history buttons show.
pub const BACK_ICON: [&str; 2] = ["fas", "arrow-left"];
/// Icon of the mobile history forward arrow.
pub const FORWARD_ICON: [&str; 2] = ["fas", "arrow-right"];
/// Icon inside the search pill.
pub const SEARCH_ICON: [&str; 2] = ["fas", "magnifying-glass"];
/// Icon of the mobile overflow item.
pub const MORE_ICON: [&str; 2] = ["fas", "ellipsis"];
/// Fallback icon of a channel thumbnail that fails to load.
pub const CHANNEL_FALLBACK_ICON: [&str; 2] = ["fas", "circle-user"];
/// Rendered size of a channel thumbnail, in pixels, both ways; the
/// thumbnail URL is resized to match.
pub const CHANNEL_THUMBNAIL_SIZE: u32 = 35;
/// Loading mode of a channel thumbnail.
pub const CHANNEL_THUMBNAIL_LOADING: &str = "lazy";
/// Alt text of a channel thumbnail: empty, as the preview is
/// decorative.
pub const CHANNEL_THUMBNAIL_ALT: &str = "";

/// The layout the template branches on. The prop validator accepts
/// only these two; anything else never reaches the template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Desktop,
    Mobile,
}

/// The prop validator: `['desktop', 'mobile'].includes(value)`, with
/// `desktop` the default when the prop is absent.
pub fn layout(value: Option<&str>) -> Option<Layout> {
    match value {
        None | Some("desktop") => Some(Layout::Desktop),
        Some("mobile") => Some(Layout::Mobile),
        Some(_) => None,
    }
}

/// The top bar's start group, in template order: the menu icon on
/// desktop, or the history arrows and an icon-only logo on mobile
/// when history buttons show, or the full logo otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopBarStart {
    MenuAndLogo,
    HistoryArrows,
    LogoOnly,
}

pub fn top_bar_start(layout: Layout, mobile_history_buttons: bool) -> TopBarStart {
    match layout {
        Layout::Desktop => TopBarStart::MenuAndLogo,
        Layout::Mobile if mobile_history_buttons => TopBarStart::HistoryArrows,
        Layout::Mobile => TopBarStart::LogoOnly,
    }
}

/// The history arrows shown, in order. The back arrow appears only
/// with the `both` setting; the forward arrow whenever the history
/// buttons show at all.
pub fn history_arrows(phone_history_buttons: &str) -> Vec<[&'static str; 2]> {
    match phone_history_buttons {
        "both" => vec![BACK_ICON, FORWARD_ICON],
        "forward" => vec![FORWARD_ICON],
        _ => Vec::new(),
    }
}

/// The logo's classes: icon-only beside the history arrows, the
/// full logo otherwise.
pub fn logo_classes(icon_only: bool) -> Vec<&'static str> {
    let mut classes = vec![LOGO_CLASS];
    if icon_only {
        classes.push(LOGO_ICON_CLASS);
    }
    classes
}

/// Which navigation bar the body carries: the rail on desktop, the
/// bottom bar on mobile. The placeholder page shows in both.
pub fn navigation_bar_class(layout: Layout) -> &'static str {
    match layout {
        Layout::Desktop => RAIL_CLASS,
        Layout::Mobile => BOTTOM_BAR_CLASS,
    }
}

/// The classes of a navigation item: the first item is the active
/// one, in either bar.
pub fn nav_item_classes(index: usize) -> Vec<&'static str> {
    let mut classes = vec![NAV_ITEM_CLASS];
    if index == 0 {
        classes.push(ACTIVE_CLASS);
    }
    classes
}

/// Whether the rail's subscription channels render: desktop only,
/// and not while active subscriptions are hidden. The rail itself
/// is desktop-only, so mobile never reaches them.
pub fn shows_channels(layout: Layout, hide_active_subscriptions: bool) -> bool {
    layout == Layout::Desktop && !hide_active_subscriptions
}

/// The blocks inside one placeholder card, in template order: the
/// thumbnail, a line, and a shorter line.
pub const CARD_BLOCKS: [&str; 3] = [THUMBNAIL_CLASS, LINE_CLASS, "previewLine short"];

/// The label a navigation item shows: the full label in the
/// desktop rail, the short mobile label in the bottom bar. The
/// caller translates both; this picks which one the template binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavLabel {
    Full,
    Short,
}

pub fn nav_label(layout: Layout) -> NavLabel {
    match layout {
        Layout::Desktop => NavLabel::Full,
        Layout::Mobile => NavLabel::Short,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_validator_accepts_only_desktop_and_mobile() {
        assert_eq!(layout(None), Some(Layout::Desktop));
        assert_eq!(layout(Some("desktop")), Some(Layout::Desktop));
        assert_eq!(layout(Some("mobile")), Some(Layout::Mobile));
        assert_eq!(layout(Some("tablet")), None);
        assert_eq!(layout(Some("")), None);
    }

    #[test]
    fn top_bar_start_follows_layout_and_history() {
        assert_eq!(
            top_bar_start(Layout::Desktop, true),
            TopBarStart::MenuAndLogo
        );
        assert_eq!(
            top_bar_start(Layout::Desktop, false),
            TopBarStart::MenuAndLogo
        );
        assert_eq!(
            top_bar_start(Layout::Mobile, true),
            TopBarStart::HistoryArrows
        );
        assert_eq!(top_bar_start(Layout::Mobile, false), TopBarStart::LogoOnly);
    }

    #[test]
    fn history_arrows_show_back_only_with_both() {
        assert_eq!(history_arrows("both"), [BACK_ICON, FORWARD_ICON]);
        assert_eq!(history_arrows("forward"), [FORWARD_ICON]);
        assert!(history_arrows("none").is_empty());
        assert!(history_arrows("").is_empty());
    }

    #[test]
    fn logo_shrinks_to_its_icon_beside_the_arrows() {
        assert_eq!(logo_classes(false), ["previewLogo"]);
        assert_eq!(logo_classes(true), ["previewLogo", "previewLogoIcon"]);
    }

    #[test]
    fn navigation_bar_matches_the_layout() {
        assert_eq!(navigation_bar_class(Layout::Desktop), "previewRail");
        assert_eq!(navigation_bar_class(Layout::Mobile), "previewBottomBar");
    }

    #[test]
    fn only_the_first_nav_item_is_active() {
        assert_eq!(nav_item_classes(0), ["previewNavItem", "active"]);
        assert_eq!(nav_item_classes(1), ["previewNavItem"]);
        assert_eq!(nav_item_classes(4), ["previewNavItem"]);
    }

    #[test]
    fn channels_show_only_in_the_desktop_rail() {
        assert!(shows_channels(Layout::Desktop, false));
        assert!(!shows_channels(Layout::Desktop, true));
        assert!(!shows_channels(Layout::Mobile, false));
    }

    #[test]
    fn card_blocks_are_thumbnail_and_two_lines() {
        assert_eq!(
            CARD_BLOCKS,
            ["previewThumbnail", "previewLine", "previewLine short"]
        );
        assert_eq!(CHANNEL_THUMBNAIL_SIZE, 35);
        assert_eq!(CHANNEL_THUMBNAIL_ALT, "");
    }

    #[test]
    fn mobile_items_use_the_short_label() {
        assert_eq!(nav_label(Layout::Desktop), NavLabel::Full);
        assert_eq!(nav_label(Layout::Mobile), NavLabel::Short);
        assert_eq!(MORE_ITEM_ID, "more");
        assert_eq!(MORE_KEY, "More");
    }
}
