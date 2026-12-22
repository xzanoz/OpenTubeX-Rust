//! Port of `src/main/tabs/tabPreferences.js`: the main process's
//! cached tab preferences and the stored-setting interpretations
//! behind tab creation, closing, and the landing route.
//!
//! Caller boundary: reading the settings store and profiles,
//! migrating saved settings, building the navigation item list, and
//! resolving a landing page against the available pages stay with
//! the caller. This module normalizes stored values, holds the
//! synchronous caches, and decides the inputs to that resolution.
//! There is no JavaScript unit test for this file, so the tests
//! below follow its branches. Preserved quirks: closing the window
//! with the last tab defaults on unless explicitly stored `false`
//! (and stays on when the read fails), while switching to new tabs
//! and remembering navigation history default off unless stored
//! exactly `true`.

/// Where a new tab opens relative to the current one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewTabPosition {
    End,
    AfterCurrent,
    AfterCurrentInOrder,
}

pub const DEFAULT_NEW_TAB_POSITION: NewTabPosition = NewTabPosition::AfterCurrentInOrder;

impl NewTabPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::End => "end",
            Self::AfterCurrent => "afterCurrent",
            Self::AfterCurrentInOrder => "afterCurrentInOrder",
        }
    }
}

/// Any stored value other than the three known strings normalizes
/// to the default.
pub fn normalize_new_tab_position(value: Option<&str>) -> NewTabPosition {
    match value {
        Some("end") => NewTabPosition::End,
        Some("afterCurrent") => NewTabPosition::AfterCurrent,
        Some("afterCurrentInOrder") => NewTabPosition::AfterCurrentInOrder,
        _ => DEFAULT_NEW_TAB_POSITION,
    }
}

/// Which tab takes focus when the active tab closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabCloseFocus {
    LastActiveTab,
    PreviousTab,
    NextTab,
}

pub const DEFAULT_TAB_CLOSE_FOCUS: TabCloseFocus = TabCloseFocus::LastActiveTab;

impl TabCloseFocus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LastActiveTab => "lastActiveTab",
            Self::PreviousTab => "previousTab",
            Self::NextTab => "nextTab",
        }
    }
}

pub fn normalize_tab_close_focus(value: Option<&str>) -> TabCloseFocus {
    match value {
        Some("lastActiveTab") => TabCloseFocus::LastActiveTab,
        Some("previousTab") => TabCloseFocus::PreviousTab,
        Some("nextTab") => TabCloseFocus::NextTab,
        _ => DEFAULT_TAB_CLOSE_FOCUS,
    }
}

/// The preferences cached for synchronous tab creation and closing.
/// A failed refresh leaves the previous cache untouched, which the
/// caller models by simply not calling the setter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CachedTabPreferences {
    pub close_focus: TabCloseFocus,
    enable_skip_silence_by_default: bool,
    show_skip_silence_button: bool,
}

impl Default for CachedTabPreferences {
    fn default() -> Self {
        Self {
            close_focus: DEFAULT_TAB_CLOSE_FOCUS,
            enable_skip_silence_by_default: false,
            show_skip_silence_button: false,
        }
    }
}

impl CachedTabPreferences {
    pub fn set_close_focus(&mut self, value: Option<&str>) {
        self.close_focus = normalize_tab_close_focus(value);
    }

    /// Only an exact stored `true` enables either skip-silence flag.
    pub fn set_enable_skip_silence_by_default(&mut self, value: Option<bool>) {
        self.enable_skip_silence_by_default = value == Some(true);
    }

    pub fn set_show_skip_silence_button(&mut self, value: Option<bool>) {
        self.show_skip_silence_button = value == Some(true);
    }

    /// New tabs start with silence skipping only when the button is
    /// shown and the default is on.
    pub fn new_tab_skip_silence(&self) -> bool {
        self.show_skip_silence_button && self.enable_skip_silence_by_default
    }
}

/// The stored new-tab position, or the default when the read failed
/// (`None` outer) or the value is unknown.
pub fn stored_new_tab_position(read: Option<Option<&str>>) -> NewTabPosition {
    normalize_new_tab_position(read.flatten())
}

/// Whether closing every tab also closes the window: on unless the
/// stored value is exactly `false`; a failed read also means on.
pub fn stored_close_window_with_last_tab(read: Option<Option<bool>>) -> bool {
    read.flatten() != Some(false)
}

/// Whether "Open in a New Tab" switches to the new tab: only an
/// exact stored `true`; a failed read means off.
pub fn stored_switch_to_new_tabs(read: Option<Option<bool>>) -> bool {
    read.flatten() == Some(true)
}

/// Whether tab navigation history is remembered: same exact-`true`
/// rule.
pub fn stored_remember_tab_navigation_history(read: Option<Option<bool>>) -> bool {
    read.flatten() == Some(true)
}

/// Landing pages from `src/constants.js`, inlined: a fresh install
/// lands on `home`, an existing one without a saved landing page on
/// the legacy `subscriptions`.
pub const DEFAULT_LANDING_PAGE: &str = "home";
pub const LEGACY_DEFAULT_LANDING_PAGE: &str = "subscriptions";

/// The landing page before availability resolution: a non-empty
/// saved string wins; otherwise the legacy page when any settings
/// or profiles already exist, else the fresh-install default.
pub fn landing_page_before_resolution(
    saved: Option<&str>,
    has_settings: bool,
    has_profiles: bool,
) -> &str {
    match saved {
        Some(page) if !page.is_empty() => page,
        _ if has_settings || has_profiles => LEGACY_DEFAULT_LANDING_PAGE,
        _ => DEFAULT_LANDING_PAGE,
    }
}

/// The route used when loading the landing preference fails.
pub fn landing_route_on_error() -> String {
    format!("/{LEGACY_DEFAULT_LANDING_PAGE}")
}

/// Whether the watch-stats navigation item is available: history
/// must be remembered and watch stats enabled (both already
/// resolved through the caller's setting defaults).
pub fn show_watch_stats(remember_history: bool, enable_watch_stats: bool) -> bool {
    remember_history && enable_watch_stats
}

/// Timestamp notes are available only when stored exactly `true`.
pub fn enable_timestamp_notes(stored: Option<bool>) -> bool {
    stored == Some(true)
}

/// The backend-fallback availability flag is likewise exact-`true`.
pub fn backend_fallback_enabled(resolved: Option<bool>) -> bool {
    resolved == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_falls_back_to_defaults() {
        assert_eq!(normalize_new_tab_position(Some("end")), NewTabPosition::End);
        assert_eq!(
            normalize_new_tab_position(Some("afterCurrent")),
            NewTabPosition::AfterCurrent
        );
        assert_eq!(
            normalize_new_tab_position(Some("bogus")),
            DEFAULT_NEW_TAB_POSITION
        );
        assert_eq!(normalize_new_tab_position(None), DEFAULT_NEW_TAB_POSITION);
        assert_eq!(DEFAULT_NEW_TAB_POSITION.as_str(), "afterCurrentInOrder");
        assert_eq!(
            normalize_tab_close_focus(Some("nextTab")),
            TabCloseFocus::NextTab
        );
        assert_eq!(normalize_tab_close_focus(Some("")), DEFAULT_TAB_CLOSE_FOCUS);
        assert_eq!(normalize_tab_close_focus(None).as_str(), "lastActiveTab");
    }

    #[test]
    fn cache_defaults_and_skip_silence_gate() {
        let mut cache = CachedTabPreferences::default();
        assert_eq!(cache.close_focus, TabCloseFocus::LastActiveTab);
        assert!(!cache.new_tab_skip_silence());
        cache.set_enable_skip_silence_by_default(Some(true));
        assert!(!cache.new_tab_skip_silence());
        cache.set_show_skip_silence_button(Some(true));
        assert!(cache.new_tab_skip_silence());
        cache.set_show_skip_silence_button(None);
        assert!(!cache.new_tab_skip_silence());
        cache.set_close_focus(Some("previousTab"));
        assert_eq!(cache.close_focus, TabCloseFocus::PreviousTab);
        cache.set_close_focus(Some("bogus"));
        assert_eq!(cache.close_focus, TabCloseFocus::LastActiveTab);
    }

    #[test]
    fn stored_boolean_defaults_differ_by_setting() {
        assert!(stored_close_window_with_last_tab(None));
        assert!(stored_close_window_with_last_tab(Some(None)));
        assert!(stored_close_window_with_last_tab(Some(Some(true))));
        assert!(!stored_close_window_with_last_tab(Some(Some(false))));
        assert!(!stored_switch_to_new_tabs(None));
        assert!(!stored_switch_to_new_tabs(Some(Some(false))));
        assert!(stored_switch_to_new_tabs(Some(Some(true))));
        assert!(!stored_remember_tab_navigation_history(Some(None)));
        assert!(stored_remember_tab_navigation_history(Some(Some(true))));
        assert_eq!(stored_new_tab_position(None), DEFAULT_NEW_TAB_POSITION);
        assert_eq!(
            stored_new_tab_position(Some(Some("end"))),
            NewTabPosition::End
        );
    }

    #[test]
    fn landing_page_choice_and_error_route() {
        assert_eq!(
            landing_page_before_resolution(Some("trending"), true, true),
            "trending"
        );
        assert_eq!(
            landing_page_before_resolution(Some(""), true, false),
            "subscriptions"
        );
        assert_eq!(
            landing_page_before_resolution(None, false, true),
            "subscriptions"
        );
        assert_eq!(landing_page_before_resolution(None, false, false), "home");
        assert_eq!(landing_route_on_error(), "/subscriptions");
        assert!(show_watch_stats(true, true));
        assert!(!show_watch_stats(true, false));
        assert!(!enable_timestamp_notes(None));
        assert!(enable_timestamp_notes(Some(true)));
        assert!(!backend_fallback_enabled(Some(false)));
    }
}
