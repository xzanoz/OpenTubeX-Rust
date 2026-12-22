//! Port of
//! `src/renderer/components/FtQuickSettingsMenu/FtQuickSettingsMenu.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the trigger and the async panel, preloading
//! the panel after the startup splash, the store getters, profile text
//! color, name translation and first-character extraction, and focusing
//! the trigger stay with the caller, which passes their values in. There
//! is no JS unit test for this component; the tests below follow the
//! source branches.

pub const DEFAULT_COMPACT_HEADER: bool = false;
pub const DEFAULT_HEADER_ACTIONS_OVERFLOW: bool = false;
pub const DEFAULT_PREVIEW: bool = false;
/// The tab id music mode falls back to when no tab is active.
pub const FALLBACK_TAB_ID: &str = "web";
pub const PROFILE_SELECT_KEY: &str = "Profile.Profile Select";
pub const QUICK_SETTINGS_KEY: &str = "Settings.Quick Settings.Quick Settings";
pub const MUSIC_MODE_KEY: &str = "Video.Player.Music Mode";

/// Whether the caller preloads the panel once the startup splash hides:
/// everywhere except the interface customizer preview.
pub fn preload_panel(preview: bool) -> bool {
    !preview
}

/// What renders as the trigger: the inert preview span, or the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Preview,
    Button,
}

pub fn trigger_kind(preview: bool) -> TriggerKind {
    if preview {
        TriggerKind::Preview
    } else {
        TriggerKind::Button
    }
}

/// Whether the panel component renders: once it has been opened, or always
/// in preview.
pub fn panel_rendered(menu_rendered: bool, preview: bool) -> bool {
    menu_rendered || preview
}

/// `musicModeTabId`: the active tab, or the web fallback.
pub fn music_mode_tab_id(active_tab_id: Option<&str>) -> &str {
    active_tab_id.unwrap_or(FALLBACK_TAB_ID)
}

/// `triggerLabel`: profile select or quick settings, with the music mode
/// suffix while music mode is on. The caller passes the translated labels.
pub fn trigger_label(
    open_profile_list_first: bool,
    music_mode: bool,
    profile_select_label: &str,
    quick_settings_label: &str,
    music_mode_label: &str,
) -> String {
    let label = if open_profile_list_first {
        profile_select_label
    } else {
        quick_settings_label
    };
    if music_mode {
        format!("{label} — {music_mode_label}")
    } else {
        label.to_owned()
    }
}

/// `activeProfileInitial`: the first character of the translated profile
/// name (the caller extracts it), or empty when there is no named profile.
pub fn active_profile_initial<'a>(profile_name: Option<&str>, initial: &'a str) -> &'a str {
    match profile_name {
        Some(name) if !name.is_empty() => initial,
        _ => "",
    }
}

/// The menu's own state, mirroring the component's refs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuickSettingsMenu {
    pub menu_open: bool,
    pub menu_rendered: bool,
    pub profile_panel_open: bool,
    pub focus_request: u64,
    mouse_down_on_trigger: bool,
}

impl QuickSettingsMenu {
    /// `toggleMenu`: opening shows the profile list or the settings panel
    /// first, per the setting, and renders the panel from then on.
    pub fn toggle_menu(&mut self, open_profile_list_first: bool) {
        self.menu_open = !self.menu_open;
        if self.menu_open {
            self.profile_panel_open = open_profile_list_first;
            self.menu_rendered = true;
        }
    }

    /// `openAlternateMenu` (the trigger's context menu): opens the other
    /// panel than the one a plain click would, asking the panel for focus.
    pub fn open_alternate_menu(&mut self, open_profile_list_first: bool) {
        self.profile_panel_open = !open_profile_list_first;
        self.menu_open = true;
        self.menu_rendered = true;
        self.focus_request += 1;
    }

    /// `handleTriggerMouseDown`: a primary-button press on the trigger
    /// while the menu is open is remembered, so the panel does not treat
    /// the following click as an outside click.
    pub fn handle_trigger_mouse_down(&mut self, button: i32) {
        if button == 0 && self.menu_open {
            self.mouse_down_on_trigger = true;
        }
    }

    /// `consumeMouseDownOnTrigger`: reports and clears the remembered press.
    pub fn consume_mouse_down_on_trigger(&mut self) -> bool {
        if !self.mouse_down_on_trigger {
            return false;
        }
        self.mouse_down_on_trigger = false;
        true
    }

    /// `closeMenu`: closes and returns focus to the trigger; the caller
    /// performs the focus.
    pub fn close_menu(&mut self) {
        self.menu_open = false;
    }

    /// `closeMenuForAction`: closes without returning focus, because the
    /// action it ran takes focus itself.
    pub fn close_menu_for_action(&mut self) {
        self.menu_open = false;
    }

    /// `handlePanelClosed`: once the panel finishes closing it unrenders
    /// and resets to the settings side.
    pub fn handle_panel_closed(&mut self) {
        self.menu_open = false;
        self.menu_rendered = false;
        self.profile_panel_open = false;
    }

    /// The panel's `update:profile-panel-open` event.
    pub fn set_profile_panel_open(&mut self, open: bool) {
        self.profile_panel_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_gates_preload_trigger_and_panel() {
        assert!(preload_panel(false));
        assert!(!preload_panel(true));
        assert_eq!(trigger_kind(true), TriggerKind::Preview);
        assert_eq!(trigger_kind(false), TriggerKind::Button);
        assert!(panel_rendered(false, true));
        assert!(panel_rendered(true, false));
        assert!(!panel_rendered(false, false));
    }

    #[test]
    fn label_and_initial() {
        assert_eq!(music_mode_tab_id(Some("tab-1")), "tab-1");
        assert_eq!(music_mode_tab_id(None), "web");
        assert_eq!(
            trigger_label(
                true,
                false,
                "Select profile",
                "Quick Settings",
                "Music Mode"
            ),
            "Select profile"
        );
        assert_eq!(
            trigger_label(
                false,
                true,
                "Select profile",
                "Quick Settings",
                "Music Mode"
            ),
            "Quick Settings — Music Mode"
        );
        assert_eq!(active_profile_initial(Some("Main"), "M"), "M");
        assert_eq!(active_profile_initial(Some(""), "M"), "");
        assert_eq!(active_profile_initial(None, "M"), "");
    }

    #[test]
    fn toggle_opens_the_configured_side_first() {
        let mut menu = QuickSettingsMenu::default();
        menu.toggle_menu(true);
        assert!(menu.menu_open && menu.menu_rendered && menu.profile_panel_open);
        menu.toggle_menu(true);
        assert!(!menu.menu_open);
        // Closing keeps the panel rendered and the side as it was.
        assert!(menu.menu_rendered && menu.profile_panel_open);
        menu.toggle_menu(false);
        assert!(menu.menu_open && !menu.profile_panel_open);
    }

    #[test]
    fn alternate_menu_opens_the_other_side_and_requests_focus() {
        let mut menu = QuickSettingsMenu::default();
        menu.open_alternate_menu(true);
        assert!(menu.menu_open && menu.menu_rendered && !menu.profile_panel_open);
        assert_eq!(menu.focus_request, 1);
        menu.open_alternate_menu(false);
        assert!(menu.profile_panel_open);
        assert_eq!(menu.focus_request, 2);
    }

    #[test]
    fn mouse_down_on_trigger_is_consumed_once() {
        let mut menu = QuickSettingsMenu::default();
        menu.handle_trigger_mouse_down(0);
        assert!(!menu.consume_mouse_down_on_trigger());
        menu.toggle_menu(false);
        menu.handle_trigger_mouse_down(2);
        assert!(!menu.consume_mouse_down_on_trigger());
        menu.handle_trigger_mouse_down(0);
        assert!(menu.consume_mouse_down_on_trigger());
        assert!(!menu.consume_mouse_down_on_trigger());
    }

    #[test]
    fn closing_paths() {
        let mut menu = QuickSettingsMenu::default();
        menu.toggle_menu(true);
        menu.close_menu();
        assert!(!menu.menu_open && menu.menu_rendered && menu.profile_panel_open);
        menu.toggle_menu(true);
        menu.close_menu_for_action();
        assert!(!menu.menu_open && menu.menu_rendered);
        menu.handle_panel_closed();
        assert!(!menu.menu_open && !menu.menu_rendered && !menu.profile_panel_open);
        menu.set_profile_panel_open(true);
        assert!(menu.profile_panel_open);
    }
}
