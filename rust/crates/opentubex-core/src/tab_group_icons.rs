//! Port of `src/tabGroupIcons.js`. There is no JavaScript unit test for
//! this module; the tests below cover the branches of the source
//! function.
//!
//! The caller owns rendering the icon and passes the stored value as
//! `Some(name)` for a string, or `None` for a missing or non-string
//! value, which the source's `includes` check also rejects.

/// The icon names a tab group may use, in source order.
pub const TAB_GROUP_ICONS: &[&str] = &[
    "layer-group",
    "folder-open",
    "bookmark",
    "heart",
    "film",
    "gamepad",
    "flask",
    "palette",
    "globe",
    "podcast",
    "clock",
    "puzzle-piece",
    "users",
    "chart-line",
    "calendar-days",
    "images",
    "headphones",
    "newspaper",
    "graduation-cap",
    "book-open",
    "lightbulb",
    "code",
    "smartphone",
    "rocket",
    "landmark",
    "language",
    "futbol",
    "person-running",
    "heart-pulse",
    "utensils",
    "leaf",
    "car",
    "house",
    "wrench",
    "camera",
    "tv",
    "face-smile",
    "skull",
    "fire",
    "shirt",
    "cart-shopping",
    "money-check-dollar",
];

/// The icon to show for a stored value: the value itself when it is a
/// known icon, otherwise the default first icon.
pub fn normalize_tab_group_icon(value: Option<&str>) -> &str {
    match value {
        Some(icon) if TAB_GROUP_ICONS.contains(&icon) => icon,
        _ => "layer-group",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_icons_pass_through() {
        assert_eq!(normalize_tab_group_icon(Some("heart")), "heart");
        assert_eq!(
            normalize_tab_group_icon(Some("money-check-dollar")),
            "money-check-dollar"
        );
        assert_eq!(normalize_tab_group_icon(Some("layer-group")), "layer-group");
    }

    #[test]
    fn unknown_missing_and_empty_values_fall_back() {
        assert_eq!(normalize_tab_group_icon(Some("star")), "layer-group");
        assert_eq!(normalize_tab_group_icon(Some("Heart")), "layer-group");
        assert_eq!(normalize_tab_group_icon(Some("")), "layer-group");
        assert_eq!(normalize_tab_group_icon(None), "layer-group");
    }
}
