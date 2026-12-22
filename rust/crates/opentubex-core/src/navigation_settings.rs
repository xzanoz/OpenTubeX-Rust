//! Pure logic of `NavigationSettings.vue`
//! (`src/renderer/components/Settings/Appearance/NavigationSettings.vue`):
//! which rows the side bar and header section shows on each platform, the
//! two interface-customizer entries, and what expanding the side bar by
//! default does to the open side nav.
//!
//! The component has no direct JavaScript unit test, so the tests below
//! follow the branches of the source. Caller boundary: Vue rendering, i18n
//! translation of the title keys, the store getters/dispatch/commit, and
//! the switch and slider components stay with the caller. The bottom
//! navigation bar's own options live in the navigation customizer, not
//! here.

/// An entry that opens an interface customizer subpage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomizerEntry {
    pub subpage: &'static str,
    pub title_key: &'static str,
    pub icon: [&'static str; 2],
    pub tab_ids: &'static [&'static str],
}

/// The two customizer entries at the top of the section, in template order.
pub const CUSTOMIZER_ENTRIES: [CustomizerEntry; 2] = [
    CustomizerEntry {
        subpage: "customize-navigation",
        title_key: "Settings.General Settings.Navigation.Customize Navigation",
        icon: ["fas", "compass"],
        tab_ids: &["navigation"],
    },
    CustomizerEntry {
        subpage: "customize-quick-settings",
        title_key: "Settings.Quick Settings.Customize Quick Settings",
        icon: ["fas", "sliders"],
        tab_ids: &["quickSettings"],
    },
];

/// The visible-search-suggestions slider's bounds, from the template.
pub const VISIBLE_SEARCH_SUGGESTIONS_MIN: u32 = 5;
pub const VISIBLE_SEARCH_SUGGESTIONS_MAX: u32 = 50;
pub const VISIBLE_SEARCH_SUGGESTIONS_STEP: u32 = 1;

/// The rows of the section, by setting key or subpage, in template order.
/// The downloads/settings header switches need a native shell (Electron or
/// Capacitor); the mobile search bar switch is Capacitor-only.
pub fn visible_rows(using_electron: bool, is_capacitor: bool) -> Vec<&'static str> {
    let mut rows = vec![
        "customize-navigation",
        "customize-quick-settings",
        "expandSideBar",
        "hideLabelsSideBar",
        "hideSideBarOnWatchPages",
        "hideHeaderLogo",
    ];
    if using_electron || is_capacitor {
        rows.push("moveDownloadsToAppHeader");
        rows.push("moveSettingsToAppHeader");
    }
    if is_capacitor {
        rows.push("alwaysShowMobileSearchBar");
    }
    rows.push("visibleSearchSuggestions");
    rows
}

/// What handling the expand-side-bar switch does: whether the side nav is
/// toggled first so it matches the new default, and the value dispatched to
/// `updateExpandSideBar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpandSideBarChange {
    pub toggle_side_nav: bool,
    pub dispatch_value: bool,
}

pub fn handle_expand_side_bar(is_side_nav_open: bool, value: bool) -> ExpandSideBarChange {
    ExpandSideBarChange {
        toggle_side_nav: is_side_nav_open != value,
        dispatch_value: value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_shows_only_the_platform_neutral_rows() {
        assert_eq!(
            visible_rows(false, false),
            vec![
                "customize-navigation",
                "customize-quick-settings",
                "expandSideBar",
                "hideLabelsSideBar",
                "hideSideBarOnWatchPages",
                "hideHeaderLogo",
                "visibleSearchSuggestions",
            ]
        );
    }

    #[test]
    fn electron_adds_the_header_switches() {
        let rows = visible_rows(true, false);
        assert!(rows.contains(&"moveDownloadsToAppHeader"));
        assert!(rows.contains(&"moveSettingsToAppHeader"));
        assert!(!rows.contains(&"alwaysShowMobileSearchBar"));
        // The header switches sit before the suggestions slider.
        assert_eq!(rows.last(), Some(&"visibleSearchSuggestions"));
    }

    #[test]
    fn capacitor_adds_header_and_mobile_search_rows() {
        let rows = visible_rows(false, true);
        assert_eq!(
            &rows[rows.len() - 4..],
            [
                "moveDownloadsToAppHeader",
                "moveSettingsToAppHeader",
                "alwaysShowMobileSearchBar",
                "visibleSearchSuggestions",
            ]
        );
    }

    #[test]
    fn customizer_entries_name_their_subpages_and_tabs() {
        assert_eq!(CUSTOMIZER_ENTRIES[0].subpage, "customize-navigation");
        assert_eq!(CUSTOMIZER_ENTRIES[0].tab_ids, ["navigation"]);
        assert_eq!(CUSTOMIZER_ENTRIES[1].subpage, "customize-quick-settings");
        assert_eq!(CUSTOMIZER_ENTRIES[1].tab_ids, ["quickSettings"]);
    }

    #[test]
    fn expanding_toggles_the_nav_only_when_it_disagrees() {
        assert_eq!(
            handle_expand_side_bar(false, true),
            ExpandSideBarChange {
                toggle_side_nav: true,
                dispatch_value: true
            }
        );
        assert_eq!(
            handle_expand_side_bar(true, true),
            ExpandSideBarChange {
                toggle_side_nav: false,
                dispatch_value: true
            }
        );
        assert_eq!(
            handle_expand_side_bar(true, false),
            ExpandSideBarChange {
                toggle_side_nav: true,
                dispatch_value: false
            }
        );
        assert_eq!(
            handle_expand_side_bar(false, false),
            ExpandSideBarChange {
                toggle_side_nav: false,
                dispatch_value: false
            }
        );
    }

    #[test]
    fn suggestions_slider_bounds() {
        assert_eq!(
            (
                VISIBLE_SEARCH_SUGGESTIONS_MIN,
                VISIBLE_SEARCH_SUGGESTIONS_MAX,
                VISIBLE_SEARCH_SUGGESTIONS_STEP
            ),
            (5, 50, 1)
        );
    }
}
