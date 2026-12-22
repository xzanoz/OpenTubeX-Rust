//! Port of the pure decisions in
//! `src/renderer/components/Settings/Appearance/AppIconSettings.vue`.
//!
//! Caller boundary: the Capacitor `AppIcon` plugin calls, restarting
//! the app, rendering, the scroll clamp, and resolving translation keys
//! stay with the caller, as does the preset list itself (see
//! `app_icon_presets`). This module holds the component state and the
//! decisions its open watcher, select, and applied-prompt handlers make;
//! each handler reports what the caller must do next.

/// Button and subpage title key.
pub const TITLE_KEY: &str = "App Icon.Title";
/// Button and subpage icon.
pub const ICON: [&str; 2] = ["fas", "icons"];
/// Radio group name of the preset inputs.
pub const RADIO_NAME: &str = "appIconPreset";
/// Preset preview size in pixels, width and height.
pub const PREVIEW_SIZE: u32 = 64;
/// Label key for a preset without a translation key.
pub const DEFAULT_LABEL_KEY: &str = "Settings.General Settings.Thumbnail Preference.Default";
/// Error paragraph key, shown with `role="alert"` after a failure.
pub const ERROR_KEY: &str = "App Icon.Error";
/// Applied-prompt extra label keys, in order.
pub const PROMPT_LABEL_KEYS: [&str; 2] = [
    "App Icon.Saved Message",
    "Settings['The app needs to restart for changes to take effect. Restart and apply change?']",
];
/// Applied-prompt option label keys, values, and icons, in order.
pub const PROMPT_OPTION_LABEL_KEYS: [&str; 2] = ["App Icon.Restart", "Dismiss"];
pub const PROMPT_OPTION_VALUES: [&str; 2] = ["restart", "dismiss"];
pub const PROMPT_OPTION_ICONS: [[&str; 2]; 2] = [["fas", "arrows-rotate"], ["fas", "xmark"]];

/// The preview image path for a preset under the current variant.
pub fn icon_src(variant: &str, preset_id: &str) -> String {
    format!("static/app-icons/{variant}/{preset_id}.svg")
}

/// How a preset's label resolves: a base-theme name by translation key,
/// or the default label. An empty key is falsy in JavaScript and falls
/// back like a missing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetLabel<'a> {
    ThemeName(&'a str),
    Default,
}

pub fn preset_label(translation_key: Option<&str>) -> PresetLabel<'_> {
    match translation_key {
        Some(key) if !key.is_empty() => PresetLabel::ThemeName(key),
        _ => PresetLabel::Default,
    }
}

/// The component state, mirroring its refs and the plain `confirmed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIconSettings {
    /// The checked preset; `None` until the first refresh lands.
    pub selected: Option<String>,
    /// The last preset the native side confirmed, restored on failure.
    pub confirmed: Option<String>,
    /// Icon variant folder, `main` until a refresh says otherwise.
    pub variant: String,
    pub busy: bool,
    pub failed: bool,
    pub open: bool,
    pub show_applied_prompt: bool,
}

impl Default for AppIconSettings {
    fn default() -> Self {
        AppIconSettings {
            selected: None,
            confirmed: None,
            variant: "main".to_string(),
            busy: false,
            failed: false,
            open: false,
            show_applied_prompt: false,
        }
    }
}

/// What the applied-prompt handler asks the caller to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptAction {
    /// Dismiss: the prompt is already hidden.
    Dismissed,
    /// Restart the app, then report through `restart_finished`.
    Restart,
}

impl AppIconSettings {
    /// The fieldset is disabled while busy or before the first refresh
    /// lands a selection; `aria-busy` mirrors `busy` alone.
    pub fn fieldset_disabled(&self) -> bool {
        self.busy || self.selected.is_none()
    }

    /// The open watcher. Closing does nothing. Opening clears the
    /// failure flag, then refreshes only when the subpage scroller
    /// exists (the caller restores its scroll top first); without one
    /// the watcher returns before refreshing. Returns whether the
    /// caller must refresh from the native side.
    pub fn open_changed(&mut self, is_open: bool, has_scroller: bool) -> bool {
        self.open = is_open;
        if !is_open {
            return false;
        }
        self.failed = false;
        has_scroller
    }

    /// A refresh landed: selection, confirmed, and variant all take the
    /// native values. The failure flag is left as it is, so the
    /// recovery refresh after a failed select keeps the error showing.
    pub fn apply_refresh(&mut self, value: &str, variant: &str) {
        self.selected = Some(value.to_string());
        self.confirmed = Some(value.to_string());
        self.variant = variant.to_string();
    }

    /// The open watcher's refresh failed.
    pub fn refresh_failed(&mut self) {
        self.failed = true;
    }

    /// A preset was picked. While busy the pick is ignored; otherwise
    /// the caller changes the native icon. Returns whether to proceed.
    pub fn begin_select(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.failed = false;
        true
    }

    /// The change and the refresh after it both landed (the caller
    /// passes the refreshed values): the applied prompt shows.
    pub fn select_succeeded(&mut self, value: &str, variant: &str) {
        self.apply_refresh(value, variant);
        self.show_applied_prompt = true;
        self.busy = false;
    }

    /// The change or its refresh failed: the selection reverts to the
    /// confirmed preset and the error shows. The caller still re-reads
    /// the native state afterwards, ignoring its errors, in case the
    /// switch partially applied.
    pub fn select_failed(&mut self) {
        self.selected = self.confirmed.clone();
        self.failed = true;
        self.busy = false;
    }

    /// The applied prompt was answered. Anything but `restart`
    /// dismisses it; `restart` marks busy while the caller restarts.
    pub fn handle_prompt(&mut self, option: &str) -> PromptAction {
        if option != "restart" {
            self.show_applied_prompt = false;
            return PromptAction::Dismissed;
        }
        self.busy = true;
        PromptAction::Restart
    }

    /// The restart attempt finished. Success hides the prompt; failure
    /// leaves it up. Either way busy clears.
    pub fn restart_finished(&mut self, succeeded: bool) {
        if succeeded {
            self.show_applied_prompt = false;
        }
        self.busy = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded() -> AppIconSettings {
        let mut state = AppIconSettings::default();
        state.apply_refresh("dark", "main");
        state
    }

    #[test]
    fn starts_unselected_on_the_main_variant() {
        let state = AppIconSettings::default();
        assert_eq!(state.selected, None);
        assert_eq!(state.variant, "main");
        assert!(state.fieldset_disabled());
        assert!(!loaded().fieldset_disabled());
    }

    #[test]
    fn icon_src_and_label_decisions() {
        assert_eq!(icon_src("main", "dark"), "static/app-icons/main/dark.svg");
        assert_eq!(preset_label(Some("Dark")), PresetLabel::ThemeName("Dark"));
        assert_eq!(preset_label(Some("")), PresetLabel::Default);
        assert_eq!(preset_label(None), PresetLabel::Default);
    }

    #[test]
    fn opening_clears_failure_and_needs_a_scroller_to_refresh() {
        let mut state = loaded();
        state.failed = true;
        assert!(!state.open_changed(false, true));
        assert!(state.failed, "closing leaves the flag alone");
        assert!(!state.open_changed(true, false));
        assert!(!state.failed);
        assert!(state.open_changed(true, true));
    }

    #[test]
    fn select_is_ignored_while_busy() {
        let mut state = loaded();
        state.failed = true;
        assert!(state.begin_select());
        assert!(state.busy);
        assert!(!state.failed);
        assert!(state.fieldset_disabled());
        assert!(!state.begin_select());
    }

    #[test]
    fn successful_select_prompts_and_failed_select_reverts() {
        let mut state = loaded();
        assert!(state.begin_select());
        state.select_succeeded("light", "beta");
        assert_eq!(state.selected.as_deref(), Some("light"));
        assert_eq!(state.confirmed.as_deref(), Some("light"));
        assert_eq!(state.variant, "beta");
        assert!(state.show_applied_prompt);
        assert!(!state.busy);

        assert!(state.begin_select());
        state.selected = Some("nordic".to_string());
        state.select_failed();
        assert_eq!(state.selected.as_deref(), Some("light"));
        assert!(state.failed);
        assert!(!state.busy);
        // The recovery refresh updates the values but keeps the error.
        state.apply_refresh("nordic", "beta");
        assert_eq!(state.selected.as_deref(), Some("nordic"));
        assert!(state.failed);
    }

    #[test]
    fn prompt_dismiss_and_restart_paths() {
        let mut state = loaded();
        state.show_applied_prompt = true;
        assert_eq!(state.handle_prompt("dismiss"), PromptAction::Dismissed);
        assert!(!state.show_applied_prompt);
        assert!(!state.busy);

        state.show_applied_prompt = true;
        // Any value other than restart dismisses, known or not.
        assert_eq!(state.handle_prompt("later"), PromptAction::Dismissed);

        state.show_applied_prompt = true;
        assert_eq!(state.handle_prompt("restart"), PromptAction::Restart);
        assert!(state.busy);
        state.restart_finished(false);
        assert!(state.show_applied_prompt, "failed restart keeps the prompt");
        assert!(!state.busy);

        assert_eq!(state.handle_prompt("restart"), PromptAction::Restart);
        state.restart_finished(true);
        assert!(!state.show_applied_prompt);
        assert!(!state.busy);
    }
}
