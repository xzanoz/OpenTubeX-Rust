//! General tab settings, ported from
//! `tests/unit/general-tab-settings.test.mjs`'s sources:
//! `src/renderer/helpers/settingsCategories.js`, the General and Privacy
//! settings sections, and the startup ordering in `src/renderer/App.vue`.
//!
//! Builds without app tabs, like the web build, do not have the tab
//! settings: the settings window shows them on General's Tabs tab, which
//! only Electron and Capacitor builds support. On mobile, startup waits
//! for the saved settings before restoring tabs.

/// Whether the build has app tabs, unlike the web build, which uses the
/// browser's.
pub fn supports_tabs(using_electron: bool, is_capacitor: bool) -> bool {
    using_electron || is_capacitor
}

/// The tab ids of the General settings category: the Tabs tab exists only
/// with a tab system.
pub fn general_settings_tab_ids(using_electron: bool, is_capacitor: bool) -> Vec<&'static str> {
    let mut tabs = vec!["behavior"];
    if supports_tabs(using_electron, is_capacitor) {
        tabs.push("tabs");
    }
    tabs.extend(["notifications", "language"]);
    tabs
}

/// The setting keys the General settings render, in order. `landingPage`
/// is a startup setting and always shows; the tab settings show only with
/// a tab system.
pub fn visible_general_tab_settings(using_electron: bool, is_capacitor: bool) -> Vec<&'static str> {
    let mut keys = vec!["landingPage"];
    if supports_tabs(using_electron, is_capacitor) {
        keys.extend(["newTabPosition", "tabCloseFocus", "startupBehavior"]);
    }
    keys
}

/// Navigation history persistence is exposed only with logical tabs.
pub fn remember_tab_navigation_history_visible(using_electron: bool, is_capacitor: bool) -> bool {
    supports_tabs(using_electron, is_capacitor)
}

/// Mobile startup ordering: tabs restore only after the saved settings
/// load, and the connectivity choice from those settings applies then.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MobileStartup {
    settings_ready: bool,
    pub tabs_restored: bool,
    pub connectivity_choices: Vec<bool>,
}

impl MobileStartup {
    pub fn new() -> Self {
        Self::default()
    }

    /// Restoring tabs before the settings arrive does nothing; the
    /// restore runs once they are ready. Returns whether it ran.
    pub fn restore_tabs(&mut self) -> bool {
        if self.settings_ready && !self.tabs_restored {
            self.tabs_restored = true;
            return true;
        }
        false
    }

    /// The saved settings finished loading: their connectivity choice
    /// applies and the waiting tab restore proceeds.
    pub fn settings_loaded(&mut self, internet_connectivity_checks: bool) {
        self.settings_ready = true;
        self.connectivity_choices.push(internet_connectivity_checks);
        self.restore_tabs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_platform_renders_the_general_tab_settings_its_tab_system_supports() {
        for (using_electron, is_capacitor) in [(true, false), (false, true), (false, false)] {
            let visible = visible_general_tab_settings(using_electron, is_capacitor);
            for key in [
                "landingPage",
                "newTabPosition",
                "tabCloseFocus",
                "startupBehavior",
            ] {
                assert_eq!(
                    visible.contains(&key),
                    key == "landingPage" || using_electron || is_capacitor,
                    "{key}"
                );
            }
            assert_eq!(
                general_settings_tab_ids(using_electron, is_capacitor).contains(&"tabs"),
                using_electron || is_capacitor
            );
            assert_eq!(
                remember_tab_navigation_history_visible(using_electron, is_capacitor),
                using_electron || is_capacitor
            );
        }
    }

    #[test]
    fn mobile_startup_waits_for_saved_settings_before_restoring_tabs() {
        let mut startup = MobileStartup::new();
        assert!(!startup.restore_tabs());
        assert!(!startup.tabs_restored);
        assert!(startup.connectivity_choices.is_empty());

        startup.settings_loaded(false);
        assert!(startup.tabs_restored);
        assert_eq!(startup.connectivity_choices, [false]);
    }
}
