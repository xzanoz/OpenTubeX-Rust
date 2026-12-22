//! Port of
//! `src/renderer/components/FtContextMenu/FtContextMenuItemIcon.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the image, icon, or swatch, resolving the
//! group accent color (`getTabAccentColor`), and tracking the failed image
//! URL across renders stay with the caller, which passes their values in.
//! There is no JS unit test for this component; the tests below follow the
//! source branches.

pub const IMAGE_SIZES: &str = "16px";
pub const IMAGE_REFERRER_POLICY: &str = "no-referrer";
pub const GROUP_COLOR_PROPERTY: &str = "--group-color";
pub const GROUP_COLOR_FALLBACK: &str = "var(--secondary-text-color)";
pub const CHECKED_ICON: [&str; 2] = ["fas", "check"];

/// `hasImageIcon`: the item icon is a non-empty string that has not failed
/// to load. `item_icon` is `None` when the JS value is not a string (an
/// icon array or object, or missing); `failed_image_icon` is the URL that
/// last errored, if any.
pub fn has_image_icon(item_icon: Option<&str>, failed_image_icon: Option<&str>) -> bool {
    match item_icon {
        Some(icon) => !icon.is_empty() && Some(icon) != failed_image_icon,
        None => false,
    }
}

/// Which of the three template branches renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemIconKind {
    /// The item's image URL, with the icon as its fallback.
    Image,
    /// The plain icon.
    Icon,
    /// The group color swatch, when the item carries a group color
    /// (`groupColor != null`, so `Some` here even for an empty string).
    GroupColorSwatch,
}

pub fn item_icon_kind(has_image_icon: bool, group_color: Option<&str>) -> ItemIconKind {
    if has_image_icon {
        ItemIconKind::Image
    } else if group_color.is_none() {
        ItemIconKind::Icon
    } else {
        ItemIconKind::GroupColorSwatch
    }
}

/// The image's `roundImageIcon` class, from the item's `roundIcon` flag.
pub fn round_image_icon(round_icon: bool) -> bool {
    round_icon
}

/// The fallback icon's `itemImageIcon` class: applied while a failed image
/// URL is remembered, so the icon keeps the image's box. An empty string
/// is falsy in the JS and does not count.
pub fn icon_keeps_image_box(failed_image_icon: Option<&str>) -> bool {
    failed_image_icon.is_some_and(|icon| !icon.is_empty())
}

/// The swatch's `--group-color` value: the caller's resolved accent color,
/// or the secondary text color when the group color resolves to nothing.
pub fn group_color_value(accent_color: Option<&str>) -> &str {
    accent_color.unwrap_or(GROUP_COLOR_FALLBACK)
}

/// The checked mark overlaid on the icon.
pub fn show_checked_mark(checked: bool) -> bool {
    checked
}

/// The image error handler: remember the failed URL so the icon branch
/// renders instead until the item icon changes.
pub fn on_image_error(item_icon: &str) -> &str {
    item_icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_icon_needs_a_fresh_nonempty_string() {
        assert!(has_image_icon(Some("https://example.com/i.png"), None));
        assert!(!has_image_icon(Some(""), None));
        assert!(!has_image_icon(None, None));
        assert!(!has_image_icon(Some("a.png"), Some("a.png")));
        assert!(has_image_icon(Some("b.png"), Some("a.png")));
    }

    #[test]
    fn branch_selection() {
        assert_eq!(item_icon_kind(true, None), ItemIconKind::Image);
        assert_eq!(item_icon_kind(true, Some("red")), ItemIconKind::Image);
        assert_eq!(item_icon_kind(false, None), ItemIconKind::Icon);
        assert_eq!(
            item_icon_kind(false, Some("red")),
            ItemIconKind::GroupColorSwatch
        );
        // An empty group color is still not null in the JS.
        assert_eq!(
            item_icon_kind(false, Some("")),
            ItemIconKind::GroupColorSwatch
        );
    }

    #[test]
    fn classes_and_color_fallback() {
        assert!(round_image_icon(true));
        assert!(!round_image_icon(false));
        assert!(icon_keeps_image_box(Some("a.png")));
        assert!(!icon_keeps_image_box(Some("")));
        assert!(!icon_keeps_image_box(None));
        assert_eq!(group_color_value(Some("#f00")), "#f00");
        assert_eq!(group_color_value(None), "var(--secondary-text-color)");
        assert!(show_checked_mark(true));
        assert!(!show_checked_mark(false));
        assert_eq!(on_image_error("a.png"), "a.png");
    }
}
