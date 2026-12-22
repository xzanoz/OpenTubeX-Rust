//! Port of `src/renderer/components/Settings/General/TabSettings.vue`
//! (pure logic only).
//!
//! Caller boundary: Vue rendering, the store, `useSetting`, i18n labels,
//! imported tab width/height/position constants, and loading missing tab
//! avatars stay with the caller. It supplies platform/store flags and the
//! auto-width slider value, and shows the toast kind returned here.

/// `NEW_TAB_POSITION_VALUES`, in select order.
pub const NEW_TAB_POSITION_VALUES: [&str; 3] = ["end", "afterCurrent", "afterCurrentInOrder"];
/// i18n keys for the new-tab-position labels, same order.
pub const NEW_TAB_POSITION_LABEL_KEYS: [&str; 3] = [
    "Settings.General Settings.New Tab Position.At the end",
    "Settings.General Settings.New Tab Position.After current tab",
    "Settings.General Settings.New Tab Position.After current tab in opened order",
];
/// `TAB_CLOSE_FOCUS_VALUES`, in select order.
pub const TAB_CLOSE_FOCUS_VALUES: [&str; 3] = ["lastActiveTab", "nextTab", "previousTab"];
/// i18n keys for the tab-close-focus labels, same order.
pub const TAB_CLOSE_FOCUS_LABEL_KEYS: [&str; 3] = [
    "Settings.General Settings.Tab Close Focus.Last active tab",
    "Settings.General Settings.Tab Close Focus.Next tab in tab order",
    "Settings.General Settings.Tab Close Focus.Previous tab in tab order",
];
/// i18n keys for the tab-bar-position labels (top, bottom, left, right).
pub const TAB_BAR_POSITION_LABEL_KEYS: [&str; 4] = [
    "Settings.Theme Settings.Tab Layout.Horizontal Top",
    "Settings.Theme Settings.Tab Layout.Horizontal Bottom",
    "Settings.Theme Settings.Tab Layout.Vertical Left",
    "Settings.Theme Settings.Tab Layout.Vertical Right",
];
/// Font Awesome icon names for the tab-bar-position options, same order.
pub const TAB_BAR_POSITION_ICONS: [&str; 4] =
    ["panel-top", "panel-bottom", "panel-left", "panel-right"];
/// Tab loading indicator select values and their icons.
pub const TAB_LOADING_INDICATOR_VALUES: [&str; 2] = ["bar", "dot"];
pub const TAB_LOADING_INDICATOR_ICONS: [&str; 2] = ["minus", "circle"];

/// Which `tabsOffHint` text applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsOffHint {
    /// Tabs are enabled: empty hint.
    None,
    /// TV layout turned tabs off in Appearance.
    TurnOffElsewhereTvLayout,
    /// Mobile switch above turns them on.
    TurnOnAbove,
}

pub fn tabs_off_hint(tabs_enabled: bool, tv_layout: bool) -> TabsOffHint {
    if tabs_enabled {
        TabsOffHint::None
    } else if tv_layout {
        TabsOffHint::TurnOffElsewhereTvLayout
    } else {
        TabsOffHint::TurnOnAbove
    }
}

/// The close-focus description only shows for the last-active-tab choice.
pub fn tab_close_focus_shows_description(tab_close_focus: &str) -> bool {
    tab_close_focus == "lastActiveTab"
}

/// Toast shown after loading missing tab icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadTabIconsToast {
    NoMissing,
    LoadedWithFailures,
    Loaded,
}

pub fn load_tab_icons_toast(loaded: usize, failed: usize) -> LoadTabIconsToast {
    if loaded == 0 && failed == 0 {
        LoadTabIconsToast::NoMissing
    } else if failed > 0 {
        LoadTabIconsToast::LoadedWithFailures
    } else {
        LoadTabIconsToast::Loaded
    }
}

/// `loadTabIcons` re-entry guard plus the button's disabled state.
pub fn load_tab_icons_button_disabled(
    loading_tab_icons: bool,
    has_missing_tab_icons: bool,
) -> bool {
    loading_tab_icons || !has_missing_tab_icons
}

/// Button label key while loading vs idle.
pub fn load_tab_icons_label_key(loading_tab_icons: bool) -> &'static str {
    if loading_tab_icons {
        "Settings.Theme Settings.Loading Missing Tab Icons"
    } else {
        "Settings.Theme Settings.Load Missing Tab Icons"
    }
}

/// Slider position for a normalized fixed tab width: 0 (Auto) maps to the
/// caller's `AUTO_TAB_WIDTH_SLIDER_VALUE` (`normalizeFixedTabWidth(...) || …`).
pub fn fixed_tab_width_slider_value(normalized_width: i64, auto_slider_value: i64) -> i64 {
    if normalized_width == 0 {
        auto_slider_value
    } else {
        normalized_width
    }
}

/// `tabWidthFromSlider`: the saved width for a slider position, 0 for Auto.
pub fn tab_width_from_slider(value: i64, auto_slider_value: i64) -> i64 {
    if value == auto_slider_value {
        0
    } else {
        value
    }
}

/// Which conditional rows the template renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabSettingsRows {
    pub mobile_tabs_switch: bool,
    pub behavior_rows: bool,
    pub switch_to_new_tabs: bool,
    pub electron_window_rows: bool,
    pub tab_layout_row: bool,
    pub load_tab_icons_button: bool,
    pub electron_appearance_rows: bool,
    pub vertical_tab_height_row: bool,
}

/// Row visibility from the template's `v-if`s. `vertical_tab_bar` is the
/// caller's `isVerticalTabBarPosition(tabBarPosition)`.
pub fn tab_settings_rows(
    is_capacitor: bool,
    using_electron: bool,
    tabs_enabled: bool,
    show_tab_icons: bool,
    vertical_tab_bar: bool,
) -> TabSettingsRows {
    TabSettingsRows {
        mobile_tabs_switch: is_capacitor,
        behavior_rows: tabs_enabled,
        switch_to_new_tabs: using_electron && tabs_enabled,
        electron_window_rows: using_electron,
        tab_layout_row: using_electron,
        load_tab_icons_button: using_electron && show_tab_icons,
        electron_appearance_rows: using_electron,
        vertical_tab_height_row: using_electron && vertical_tab_bar,
    }
}

/// Appearance rows are disabled (with the hint) while tabs are off.
pub fn appearance_row_disabled(tabs_enabled: bool) -> bool {
    !tabs_enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_options_stay_aligned() {
        assert_eq!(
            NEW_TAB_POSITION_VALUES.len(),
            NEW_TAB_POSITION_LABEL_KEYS.len()
        );
        assert_eq!(
            TAB_CLOSE_FOCUS_VALUES.len(),
            TAB_CLOSE_FOCUS_LABEL_KEYS.len()
        );
        assert_eq!(
            TAB_BAR_POSITION_LABEL_KEYS.len(),
            TAB_BAR_POSITION_ICONS.len()
        );
        assert_eq!(
            TAB_LOADING_INDICATOR_VALUES.len(),
            TAB_LOADING_INDICATOR_ICONS.len()
        );
    }

    #[test]
    fn hint_and_description() {
        assert_eq!(tabs_off_hint(true, true), TabsOffHint::None);
        assert_eq!(
            tabs_off_hint(false, true),
            TabsOffHint::TurnOffElsewhereTvLayout
        );
        assert_eq!(tabs_off_hint(false, false), TabsOffHint::TurnOnAbove);
        assert!(tab_close_focus_shows_description("lastActiveTab"));
        assert!(!tab_close_focus_shows_description("nextTab"));
    }

    #[test]
    fn load_icons_outcomes() {
        assert_eq!(load_tab_icons_toast(0, 0), LoadTabIconsToast::NoMissing);
        assert_eq!(
            load_tab_icons_toast(3, 1),
            LoadTabIconsToast::LoadedWithFailures
        );
        assert_eq!(
            load_tab_icons_toast(0, 2),
            LoadTabIconsToast::LoadedWithFailures
        );
        assert_eq!(load_tab_icons_toast(3, 0), LoadTabIconsToast::Loaded);
        assert!(load_tab_icons_button_disabled(true, true));
        assert!(load_tab_icons_button_disabled(false, false));
        assert!(!load_tab_icons_button_disabled(false, true));
        assert!(load_tab_icons_label_key(true).contains("Loading"));
        assert!(!load_tab_icons_label_key(false).contains("Loading Missing"));
    }

    #[test]
    fn slider_auto_round_trip() {
        // AUTO_TAB_WIDTH_SLIDER_VALUE is 70 in constants/tabWidth.js.
        assert_eq!(fixed_tab_width_slider_value(0, 70), 70);
        assert_eq!(fixed_tab_width_slider_value(180, 70), 180);
        assert_eq!(tab_width_from_slider(70, 70), 0);
        assert_eq!(tab_width_from_slider(180, 70), 180);
    }

    #[test]
    fn row_visibility() {
        let desktop = tab_settings_rows(false, true, true, true, true);
        assert!(!desktop.mobile_tabs_switch);
        assert!(desktop.switch_to_new_tabs);
        assert!(desktop.load_tab_icons_button);
        assert!(desktop.vertical_tab_height_row);
        let mobile = tab_settings_rows(true, false, false, true, true);
        assert!(mobile.mobile_tabs_switch);
        assert!(!mobile.behavior_rows);
        assert!(!mobile.electron_window_rows);
        assert!(!mobile.vertical_tab_height_row);
        assert!(appearance_row_disabled(false));
        assert!(!appearance_row_disabled(true));
    }
}
