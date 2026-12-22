//! Port of the pure decisions in
//! `src/renderer/components/Settings/Appearance/AppearanceSection.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering and the settings panels themselves
//! stay with the caller, which passes the active tab in.

/// Class on the section's wrapper.
pub const WRAPPER_CLASS: &str = "settingsCategory";
/// Class on the panel joining the category's grid.
pub const PANEL_CLASS: &str = "appearancePanel";
/// The tabs the section accepts.
pub const VALID_TABS: [&str; 4] = ["theme", "layout", "navigation", "video-lists"];
/// The tab shown when none is given.
pub const DEFAULT_TAB: &str = "theme";

/// Whether a tab value passes the prop validator. As in Vue, an
/// invalid value only warns; the panel choice below still falls
/// through to video lists.
pub fn is_valid_tab(tab: &str) -> bool {
    VALID_TABS.contains(&tab)
}

/// The settings panel the section shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearancePanel {
    Theme,
    Layout,
    Navigation,
    VideoList,
}

/// The panel for `active_tab`. Theme, layout, and navigation have
/// their own panels; everything else, including the video-lists tab
/// and any invalid value, shows video list settings.
pub fn appearance_panel(active_tab: &str) -> AppearancePanel {
    match active_tab {
        "theme" => AppearancePanel::Theme,
        "layout" => AppearancePanel::Layout,
        "navigation" => AppearancePanel::Navigation,
        _ => AppearancePanel::VideoList,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_tabs_are_the_four_appearance_tabs() {
        for tab in VALID_TABS {
            assert!(is_valid_tab(tab));
        }
        assert!(!is_valid_tab(""));
        assert!(!is_valid_tab("video-list"));
        assert!(!is_valid_tab("Theme"));
        // The default tab is one of the valid ones and shows theme.
        assert_eq!(appearance_panel(DEFAULT_TAB), AppearancePanel::Theme);
    }

    #[test]
    fn each_named_tab_shows_its_panel() {
        assert_eq!(appearance_panel("theme"), AppearancePanel::Theme);
        assert_eq!(appearance_panel("layout"), AppearancePanel::Layout);
        assert_eq!(appearance_panel("navigation"), AppearancePanel::Navigation);
        assert_eq!(appearance_panel("video-lists"), AppearancePanel::VideoList);
    }

    #[test]
    fn an_invalid_tab_falls_through_to_video_lists() {
        assert_eq!(appearance_panel("bogus"), AppearancePanel::VideoList);
        assert_eq!(appearance_panel(""), AppearancePanel::VideoList);
    }
}
