//! Port of `src/renderer/composables/useListType.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source functions.
//!
//! The caller owns reactivity, the store, and localization: it
//! resolves the page's own view type with `resolvePageListType` of
//! `src/pageListTypes.js` (ported in `page_list_types.rs`, whose
//! `VIEW_TYPE_VALUES` is duplicated here so this module stays
//! standalone), passes the settings it reads, and translates the
//! option names. The view type setting that pairs with each
//! thumbnail size setting is `VIEW_TYPE_SETTINGS` of
//! `useThumbnailSizeSlider.js`, duplicated in miniature for the
//! same reason.

/// The video view types, in the order their selects list them.
pub const VIEW_TYPE_VALUES: [&str; 3] = ["grid", "fullWidth", "list"];

/// A Font Awesome `[style, name]` icon pair.
pub type Icon = (&'static str, &'static str);

/// The icon of each view type, by value.
pub fn view_type_icon(value: &str) -> Option<Icon> {
    match value {
        "grid" => Some(("fas", "border-all")),
        "fullWidth" => Some(("fas", "grip-lines")),
        "list" => Some(("fas", "list")),
        _ => None,
    }
}

/// The option icons of the view type selects, for the values in
/// [`VIEW_TYPE_VALUES`].
pub const VIEW_TYPE_OPTION_ICONS: [Icon; 3] = [
    ("fas", "border-all"),
    ("fas", "grip-lines"),
    ("fas", "list"),
];

/// The option icons of a page's own view type select, which first
/// offers to follow the global one.
pub const PAGE_VIEW_TYPE_OPTION_ICONS: [Icon; 4] = [
    ("fas", "link"),
    ("fas", "border-all"),
    ("fas", "grip-lines"),
    ("fas", "list"),
];

/// The translation keys of the view type option names, in
/// [`VIEW_TYPE_VALUES`] order.
pub const VIEW_TYPE_NAME_KEYS: [&str; 3] = [
    "Settings.General Settings.Video View Type.Grid",
    "Settings.General Settings.Video View Type.Full Width",
    "Settings.General Settings.Video View Type.List",
];

/// The translation key of a page's follow-the-global option, which
/// takes the global view type's name as its `viewType` value.
pub const GLOBAL_SETTING_NAME_KEY: &str =
    "Settings.General Settings.Video View Type.Global Setting";

/// The video view type of the page shown: the TV layout's remote
/// moves between whole items, which the grid shows side by side, so
/// it always shows the grid; otherwise the page's resolved type.
pub fn list_type(tv_layout: bool, resolved_page_list_type: &str) -> &str {
    if tv_layout {
        "grid"
    } else {
        resolved_page_list_type
    }
}

/// The view type setting that pairs with a thumbnail size setting,
/// or `None` for a setting key the source's map does not hold.
pub fn view_type_setting(setting_key: &str) -> Option<&'static str> {
    match setting_key {
        "thumbnailSize" => Some("listType"),
        "playlistThumbnailSize" => Some("playlistViewType"),
        _ => None,
    }
}

/// The view type of the lists that a thumbnail size setting sizes:
/// the page's own when the paired setting is the global list type,
/// otherwise that setting's value. `setting` reads a setting by
/// name; an unknown thumbnail size setting reads the setting named
/// `undefined` in the source, which is absent here.
pub fn view_type<'a>(
    setting_key: &str,
    page_list_type: &'a str,
    setting: impl Fn(&str) -> Option<&'a str>,
) -> Option<&'a str> {
    match view_type_setting(setting_key) {
        Some("listType") => Some(page_list_type),
        Some(name) => setting(name),
        None => setting("undefined"),
    }
}

/// The option names of the view type selects, translated by the
/// caller from [`VIEW_TYPE_NAME_KEYS`].
pub fn view_type_names(translate: impl Fn(&str) -> String) -> [String; 3] {
    VIEW_TYPE_NAME_KEYS.map(translate)
}

/// The option names of a page's own view type select, which first
/// offers to follow the global one, named with the global view
/// type's name. A global value outside [`VIEW_TYPE_VALUES`] names
/// the first option, as the source's fallback does. `translate`
/// renders [`GLOBAL_SETTING_NAME_KEY`] with the given name as its
/// `viewType` value.
pub fn page_view_type_names(
    names: &[String; 3],
    global_list_type: &str,
    translate: impl FnOnce(&str) -> String,
) -> Vec<String> {
    let global = VIEW_TYPE_VALUES
        .iter()
        .position(|value| *value == global_list_type)
        .map_or(&names[0], |index| &names[index]);
    let mut options = vec![translate(global)];
    options.extend(names.iter().cloned());
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_the_values() {
        for (value, icon) in VIEW_TYPE_VALUES.iter().zip(VIEW_TYPE_OPTION_ICONS) {
            assert_eq!(view_type_icon(value), Some(icon));
        }
        assert_eq!(view_type_icon("mosaic"), None);
        assert_eq!(PAGE_VIEW_TYPE_OPTION_ICONS[0], ("fas", "link"));
        assert_eq!(PAGE_VIEW_TYPE_OPTION_ICONS[1..], VIEW_TYPE_OPTION_ICONS);
    }

    #[test]
    fn tv_layout_always_shows_the_grid() {
        assert_eq!(list_type(true, "list"), "grid");
        assert_eq!(list_type(false, "list"), "list");
        assert_eq!(list_type(false, "fullWidth"), "fullWidth");
    }

    #[test]
    fn view_type_reads_the_paired_setting() {
        let setting = |name: &str| match name {
            "playlistViewType" => Some("fullWidth"),
            _ => None,
        };
        assert_eq!(view_type("thumbnailSize", "list", setting), Some("list"));
        assert_eq!(
            view_type("playlistThumbnailSize", "list", setting),
            Some("fullWidth")
        );
        assert_eq!(view_type("otherSize", "list", setting), None);
        assert_eq!(view_type_setting("thumbnailSize"), Some("listType"));
        assert_eq!(view_type_setting("otherSize"), None);
    }

    #[test]
    fn names_translate_in_value_order() {
        let names = view_type_names(|key| key.rsplit('.').next().unwrap().to_string());
        assert_eq!(names, ["Grid", "Full Width", "List"]);

        let page = page_view_type_names(&names, "list", |global| format!("Global ({global})"));
        assert_eq!(page, ["Global (List)", "Grid", "Full Width", "List"]);

        // An unknown global value names the first option.
        let page = page_view_type_names(&names, "mosaic", |global| format!("Global ({global})"));
        assert_eq!(page[0], "Global (Grid)");
    }
}
