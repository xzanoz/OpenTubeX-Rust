//! The row metadata of `NavigationSettings.vue`
//! (`src/renderer/components/Settings/Appearance/NavigationSettings.vue`)
//! that `navigation_settings` left in the template: the section's
//! title and icon, each row's title key, tooltip, icon, control
//! kind, and setting key, and the slider row's dispatch. Which rows
//! render on each platform, the customizer entries, and the slider
//! bounds are decided in `navigation_settings`.
//!
//! Caller boundary: Vue rendering, i18n translation of the keys,
//! the store getters, dispatch, and commit, and the switch and
//! slider components stay with the caller. `None` is an attribute
//! the template does not set on that row. There is no direct
//! JavaScript unit test for this component, so the tests follow the
//! template branches.

/// Title key of the section.
pub const SECTION_TITLE_KEY: &str = "Settings.Theme Settings.Sections.Side Bar and Header";
/// Icon of the section.
pub const SECTION_ICON: [&str; 2] = ["fas", "bars"];
/// Class on the rows container inside the section.
pub const ROWS_CLASS: &str = "settingsRows";

/// What control a row carries. A switch row is the shared
/// `FtSettingSwitchRow`, which needs only its setting; the expand
/// row spells its switch out because its change also toggles the
/// side nav, and the last row is a slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowControl {
    Switch,
    SwitchRow,
    Slider,
}

/// One settings row, in template order after the two customizer
/// entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub title_key: &'static str,
    pub tooltip_key: Option<&'static str>,
    pub icon: [&'static str; 2],
    pub control: RowControl,
    pub setting_key: &'static str,
    /// The store action a change dispatches, when the template
    /// names one directly rather than through the setting key.
    pub dispatch: Option<&'static str>,
    /// Whether the control's label is hidden, the row title already
    /// naming it. Switch rows hide theirs inside the shared
    /// component, so only the spelled-out controls set this.
    pub hide_label: bool,
}

const fn switch_row(
    title_key: &'static str,
    icon: [&'static str; 2],
    setting_key: &'static str,
) -> Row {
    Row {
        title_key,
        tooltip_key: None,
        icon,
        control: RowControl::SwitchRow,
        setting_key,
        dispatch: None,
        hide_label: false,
    }
}

/// The expand-side-bar switch. Its change runs the component's
/// handler, which toggles the open side nav to match before
/// dispatching, so the template names no dispatch here.
pub const EXPAND_SIDE_BAR_ROW: Row = Row {
    control: RowControl::Switch,
    hide_label: true,
    ..switch_row(
        "Settings.Theme Settings.Expand Side Bar by Default",
        ["fas", "bars"],
        "expandSideBar",
    )
};

/// The hide-side-bar-labels switch row.
pub const HIDE_LABELS_ROW: Row = switch_row(
    "Settings.Theme Settings.Hide Side Bar Labels",
    ["fas", "font"],
    "hideLabelsSideBar",
);

/// The hide-side-bar-on-watch-pages switch row.
pub const HIDE_ON_WATCH_ROW: Row = switch_row(
    "Settings.Theme Settings.Hide Side Bar on Watch Pages",
    ["fas", "eye-slash"],
    "hideSideBarOnWatchPages",
);

/// The hide-header-logo switch row.
pub const HIDE_LOGO_ROW: Row = switch_row(
    "Settings.Theme Settings.Hide OpenTubeX Header Logo",
    ["fas", "house"],
    "hideHeaderLogo",
);

/// The move-downloads-to-header switch row, native shells only.
pub const MOVE_DOWNLOADS_ROW: Row = switch_row(
    "Settings.Theme Settings.Move Downloads to App Header",
    ["fas", "download"],
    "moveDownloadsToAppHeader",
);

/// The move-settings-to-header switch row, native shells only.
pub const MOVE_SETTINGS_ROW: Row = switch_row(
    "Settings.Theme Settings.Move Settings to App Header",
    ["fas", "gear"],
    "moveSettingsToAppHeader",
);

/// The always-show-mobile-search-bar switch row, Capacitor only.
pub const MOBILE_SEARCH_BAR_ROW: Row = switch_row(
    "Settings.Theme Settings.Always Show Mobile Search Bar",
    ["fas", "magnifying-glass"],
    "alwaysShowMobileSearchBar",
);

/// The visible-search-suggestions slider row, the section's last
/// row and its only tooltip.
pub const SEARCH_SUGGESTIONS_ROW: Row = Row {
    tooltip_key: Some("Tooltips.Theme Settings.Visible Search Suggestions"),
    control: RowControl::Slider,
    dispatch: Some("updateVisibleSearchSuggestions"),
    hide_label: true,
    ..switch_row(
        "Settings.Theme Settings.Visible Search Suggestions",
        ["fas", "search-suggestions"],
        "visibleSearchSuggestions",
    )
};

/// The rows that render after the customizer entries, in template
/// order. The header switches need a native shell (Electron or
/// Capacitor); the mobile search bar switch is Capacitor-only.
/// This mirrors the row keys of `navigation_settings::visible_rows`
/// with their metadata attached.
pub fn visible_rows(using_electron: bool, is_capacitor: bool) -> Vec<Row> {
    let mut rows = vec![
        EXPAND_SIDE_BAR_ROW,
        HIDE_LABELS_ROW,
        HIDE_ON_WATCH_ROW,
        HIDE_LOGO_ROW,
    ];
    if using_electron || is_capacitor {
        rows.push(MOVE_DOWNLOADS_ROW);
        rows.push(MOVE_SETTINGS_ROW);
    }
    if is_capacitor {
        rows.push(MOBILE_SEARCH_BAR_ROW);
    }
    rows.push(SEARCH_SUGGESTIONS_ROW);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting_keys(rows: &[Row]) -> Vec<&'static str> {
        rows.iter().map(|row| row.setting_key).collect()
    }

    #[test]
    fn web_rows_skip_the_native_switches() {
        assert_eq!(
            setting_keys(&visible_rows(false, false)),
            [
                "expandSideBar",
                "hideLabelsSideBar",
                "hideSideBarOnWatchPages",
                "hideHeaderLogo",
                "visibleSearchSuggestions",
            ]
        );
    }

    #[test]
    fn electron_adds_the_header_switches_only() {
        let keys = setting_keys(&visible_rows(true, false));
        assert!(keys.contains(&"moveDownloadsToAppHeader"));
        assert!(keys.contains(&"moveSettingsToAppHeader"));
        assert!(!keys.contains(&"alwaysShowMobileSearchBar"));
        assert_eq!(keys.last(), Some(&"visibleSearchSuggestions"));
    }

    #[test]
    fn capacitor_adds_header_and_search_bar_switches() {
        assert_eq!(
            setting_keys(&visible_rows(false, true)),
            [
                "expandSideBar",
                "hideLabelsSideBar",
                "hideSideBarOnWatchPages",
                "hideHeaderLogo",
                "moveDownloadsToAppHeader",
                "moveSettingsToAppHeader",
                "alwaysShowMobileSearchBar",
                "visibleSearchSuggestions",
            ]
        );
    }

    #[test]
    fn expand_row_spells_out_its_switch() {
        assert_eq!(EXPAND_SIDE_BAR_ROW.control, RowControl::Switch);
        assert_eq!([EXPAND_SIDE_BAR_ROW.hide_label], [true]);
        assert_eq!(EXPAND_SIDE_BAR_ROW.dispatch, None);
        assert_eq!(HIDE_LABELS_ROW.control, RowControl::SwitchRow);
        assert_eq!([HIDE_LABELS_ROW.hide_label], [false]);
    }

    #[test]
    fn slider_row_is_last_with_the_only_tooltip() {
        let rows = visible_rows(true, true);
        let last = rows[rows.len() - 1];
        assert_eq!(last.control, RowControl::Slider);
        assert_eq!(last.dispatch, Some("updateVisibleSearchSuggestions"));
        assert!(last.hide_label);
        assert_eq!(
            rows.iter().filter(|row| row.tooltip_key.is_some()).count(),
            1
        );
    }

    #[test]
    fn row_icons_match_the_template() {
        assert_eq!(HIDE_ON_WATCH_ROW.icon, ["fas", "eye-slash"]);
        assert_eq!(HIDE_LOGO_ROW.icon, ["fas", "house"]);
        assert_eq!(MOVE_SETTINGS_ROW.icon, ["fas", "gear"]);
        assert_eq!(SEARCH_SUGGESTIONS_ROW.icon, ["fas", "search-suggestions"]);
        assert_eq!(SECTION_ICON, ["fas", "bars"]);
        assert_eq!(ROWS_CLASS, "settingsRows");
    }
}
