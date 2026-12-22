//! Port of the pure decisions in
//! `src/renderer/components/Settings/General/GeneralSection.vue`.
//!
//! Caller boundary: Vue rendering and the build-time `IS_ELECTRON`,
//! `IS_ANDROID`, and `IS_CAPACITOR` flags stay with the caller, which
//! passes their verdicts in. There is no JavaScript unit test for
//! this component; the tests below follow the source branches.

/// Class on the section's wrapper.
pub const WRAPPER_CLASS: &str = "settingsCategory";
/// Class on the panel joining the category's grid.
pub const PANEL_CLASS: &str = "generalPanel";
/// The tabs the section accepts.
pub const VALID_TABS: [&str; 4] = ["behavior", "tabs", "notifications", "language"];
/// The tab shown when none is given.
pub const DEFAULT_TAB: &str = "behavior";

/// Whether a tab value passes the prop validator. As in Vue, an
/// invalid value only warns; the section choice below still falls
/// through to the general settings branch.
pub fn is_valid_tab(tab: &str) -> bool {
    VALID_TABS.contains(&tab)
}

/// One settings block of the general section, in render order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralSettings {
    /// Tab settings, on the tabs tab.
    Tab,
    /// Tab unloading, on the tabs tab under Electron or Android.
    TabUnloading,
    /// Notification settings, on the notifications tab.
    Notification,
    /// The general settings themselves, on every other tab; the
    /// caller passes the active tab through to them.
    General,
    /// Translation settings, under general on the language tab.
    Translation,
    /// Context-menu search settings, under general on the behavior
    /// tab outside Capacitor.
    ContextMenuSearch,
}

/// The settings blocks shown for `active_tab`, in order. The tabs tab
/// adds tab unloading under Electron or Android; notifications stands
/// alone; every other tab (behavior, language, and any invalid value)
/// shows the general settings, with translation added on the
/// language tab and context-menu search on the behavior tab unless
/// running under Capacitor.
pub fn general_sections(
    active_tab: &str,
    using_electron: bool,
    is_android: bool,
    is_capacitor: bool,
) -> Vec<GeneralSettings> {
    use GeneralSettings::*;

    match active_tab {
        "tabs" => {
            let mut sections = vec![Tab];
            if using_electron || is_android {
                sections.push(TabUnloading);
            }
            sections
        }
        "notifications" => vec![Notification],
        _ => {
            let mut sections = vec![General];
            if active_tab == "language" {
                sections.push(Translation);
            }
            if active_tab == "behavior" && !is_capacitor {
                sections.push(ContextMenuSearch);
            }
            sections
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GeneralSettings::*;

    #[test]
    fn valid_tabs_are_the_four_general_tabs() {
        for tab in VALID_TABS {
            assert!(is_valid_tab(tab));
        }
        assert!(!is_valid_tab(""));
        assert!(!is_valid_tab("sync"));
        assert_eq!(DEFAULT_TAB, "behavior");
        assert!(is_valid_tab(DEFAULT_TAB));
    }

    #[test]
    fn tabs_tab_gates_tab_unloading() {
        assert_eq!(
            general_sections("tabs", true, false, false),
            [Tab, TabUnloading]
        );
        assert_eq!(
            general_sections("tabs", false, true, false),
            [Tab, TabUnloading]
        );
        assert_eq!(general_sections("tabs", false, false, false), [Tab]);
        // Capacitor alone does not unlock tab unloading.
        assert_eq!(general_sections("tabs", false, false, true), [Tab]);
    }

    #[test]
    fn notifications_tab_stands_alone() {
        assert_eq!(
            general_sections("notifications", true, true, true),
            [Notification]
        );
        assert_eq!(
            general_sections("notifications", false, false, false),
            [Notification]
        );
    }

    #[test]
    fn behavior_tab_gates_context_menu_search_on_capacitor() {
        assert_eq!(
            general_sections("behavior", false, false, false),
            [General, ContextMenuSearch]
        );
        assert_eq!(general_sections("behavior", false, false, true), [General]);
        assert_eq!(
            general_sections(DEFAULT_TAB, true, true, false),
            [General, ContextMenuSearch]
        );
    }

    #[test]
    fn language_tab_adds_translation_only() {
        assert_eq!(
            general_sections("language", false, false, false),
            [General, Translation]
        );
        assert_eq!(
            general_sections("language", true, true, true),
            [General, Translation]
        );
    }

    #[test]
    fn invalid_tab_falls_through_to_general_alone() {
        assert_eq!(general_sections("sync", true, true, false), [General]);
        assert_eq!(general_sections("", false, false, false), [General]);
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(WRAPPER_CLASS, "settingsCategory");
        assert_eq!(PANEL_CLASS, "generalPanel");
    }
}
