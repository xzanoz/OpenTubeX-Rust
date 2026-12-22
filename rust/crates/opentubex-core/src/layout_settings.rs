//! Pure logic of `LayoutSettings.vue`
//! (`src/renderer/components/Settings/Appearance/LayoutSettings.vue`):
//! which interface and scrolling rows each platform shows, the select
//! values and slider bounds, whether reduced motion is in effect, and the
//! restart prompt flow for the settings that only apply after a restart.
//!
//! The component has no direct JavaScript unit test, so the tests below
//! follow the branches of the source. Caller boundary: Vue rendering, i18n
//! translation, the store getters/dispatch/commit, the `matchMedia`
//! listener, the Electron restart confirmation and relaunch, and applying
//! previews (`setAnimationSpeed`, the roundness and scrollbar commits) stay
//! with the caller, which supplies already-normalized slider values. The
//! bounds are inlined from the template and its imports (`UI_SCALE` in
//! `src/constants.js`, the Capacitor scale, scroll speed, and scrollbar
//! constants in their helpers).

/// A select's values with their label keys, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectOptions {
    pub values: &'static [&'static str],
    pub name_keys: &'static [&'static str],
}

pub const CAPACITOR_LAYOUT_MODE_OPTIONS: SelectOptions = SelectOptions {
    values: &["auto", "phone", "tablet"],
    name_keys: &[
        "Settings.General Settings.Mobile Layout.Automatic",
        "Settings.General Settings.Mobile Layout.Phone",
        "Settings.General Settings.Mobile Layout.Tablet",
    ],
};

pub const MODAL_BACKDROP_OPTIONS: SelectOptions = SelectOptions {
    values: &["blur", "dim"],
    name_keys: &[
        "Settings.Theme Settings.Modal Backdrop.Dim and Blur",
        "Settings.Theme Settings.Modal Backdrop.Dim Only",
    ],
};

pub const REDUCED_MOTION_OPTIONS: SelectOptions = SelectOptions {
    values: &["system", "on", "off"],
    name_keys: &[
        "Settings.General Settings.Reduced Motion.System",
        "Settings.General Settings.Reduced Motion.Force On",
        "Settings.General Settings.Reduced Motion.Force Off",
    ],
};

pub const UI_DENSITY_OPTIONS: SelectOptions = SelectOptions {
    values: &["compact", "default", "comfortable"],
    name_keys: &[
        "Settings.Theme Settings.UI Density.Compact",
        "Settings.Theme Settings.UI Density.Default",
        "Settings.Theme Settings.UI Density.Comfortable",
    ],
};

pub const LINK_UNDERLINE_OPTIONS: SelectOptions = SelectOptions {
    values: &["hover", "never", "always"],
    name_keys: &[
        "Settings.General Settings.Link Underlines.On Hover",
        "Settings.General Settings.Link Underlines.Never",
        "Settings.General Settings.Link Underlines.Always",
    ],
};

pub const RESTART_PROMPT_OPTIONS: SelectOptions = SelectOptions {
    values: &["restart", "cancel"],
    name_keys: &["Yes, Restart", "Cancel"],
};

/// A slider's bounds and step, as the template passes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderSpec {
    pub min: u32,
    pub max: u32,
    pub step: u32,
}

/// The UI scale slider: Capacitor narrows the desktop range.
pub fn ui_scale_slider(is_capacitor: bool) -> SliderSpec {
    if is_capacitor {
        SliderSpec {
            min: 75,
            max: 150,
            step: 5,
        }
    } else {
        SliderSpec {
            min: 50,
            max: 300,
            step: 5,
        }
    }
}

pub const UI_ROUNDNESS_SLIDER: SliderSpec = SliderSpec {
    min: 0,
    max: 200,
    step: 5,
};
pub const ANIMATION_SPEED_SLIDER: SliderSpec = SliderSpec {
    min: 25,
    max: 200,
    step: 5,
};
pub const SCROLL_SPEED_SLIDER: SliderSpec = SliderSpec {
    min: 25,
    max: 300,
    step: 5,
};
pub const SCROLLBAR_THUMB_WIDTH_SLIDER: SliderSpec = SliderSpec {
    min: 4,
    max: 20,
    step: 1,
};

/// The rows of both sections, by setting key, in template order. Mobile
/// apps never blur behind dialogs, so the modal backdrop row is
/// non-Capacitor only, as is the scrollbar track click row.
pub fn visible_rows(using_electron: bool, is_capacitor: bool) -> Vec<&'static str> {
    let mut rows = Vec::new();
    if is_capacitor {
        rows.push("capacitorLayoutMode");
    }
    rows.push("tvLayout");
    if using_electron {
        rows.push("customTitleBar");
    }
    if using_electron || is_capacitor {
        rows.push("uiScale");
    }
    rows.push("uiDensity");
    rows.push("uiRoundness");
    if !is_capacitor {
        rows.push("modalBackdrop");
    }
    rows.push("linkUnderline");
    rows.push("reducedMotion");
    rows.push("animationSpeed");
    if using_electron {
        rows.push("disableSmoothScrolling");
    }
    rows.push("scrollSpeed");
    rows.push("alwaysShowScrollbars");
    if !is_capacitor {
        rows.push("scrollbarTrackClicks");
    }
    rows.push("scrollbarThumbWidth");
    rows
}

/// Whether reduced motion is in effect, which also disables the animation
/// speed slider: forced on, or following a system that asks for it.
pub fn reduced_motion_enabled(setting: &str, system_reduced_motion: bool) -> bool {
    setting == "on" || (setting == "system" && system_reduced_motion)
}

/// A setting that only takes effect after the app restarts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartSetting {
    DisableSmoothScrolling,
    CustomTitleBar,
}

impl RestartSetting {
    pub fn key(self) -> &'static str {
        match self {
            Self::DisableSmoothScrolling => "disableSmoothScrolling",
            Self::CustomTitleBar => "customTitleBar",
        }
    }

    /// The store action that saves it, built as `update` plus the
    /// capitalized key in the source.
    pub fn update_action(self) -> &'static str {
        match self {
            Self::DisableSmoothScrolling => "updateDisableSmoothScrolling",
            Self::CustomTitleBar => "updateCustomTitleBar",
        }
    }
}

/// The restart prompt's state: the switch values as shown (which may run
/// ahead of the saved settings) and the setting awaiting an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartPrompt {
    pub disable_smooth_scrolling: bool,
    pub custom_title_bar: bool,
    pub pending: Option<RestartSetting>,
}

impl RestartPrompt {
    pub fn new(disable_smooth_scrolling: bool, custom_title_bar: bool) -> Self {
        Self {
            disable_smooth_scrolling,
            custom_title_bar,
            pending: None,
        }
    }

    fn value(&self, setting: RestartSetting) -> bool {
        match setting {
            RestartSetting::DisableSmoothScrolling => self.disable_smooth_scrolling,
            RestartSetting::CustomTitleBar => self.custom_title_bar,
        }
    }

    fn set(&mut self, setting: RestartSetting, value: bool) {
        match setting {
            RestartSetting::DisableSmoothScrolling => self.disable_smooth_scrolling = value,
            RestartSetting::CustomTitleBar => self.custom_title_bar = value,
        }
    }

    /// A restart-only switch changed: show the new value and ask.
    pub fn request_restart(&mut self, setting: RestartSetting, value: bool) {
        self.set(setting, value);
        self.pending = Some(setting);
    }

    /// The prompt was answered. `choice` is the prompt value (`None` when
    /// it was dismissed), and `confirm_restart` is the Electron
    /// running-downloads confirmation, consulted only on Electron after a
    /// restart choice. The caller performs the returned effect: reverting
    /// needs no dispatch, and dispatching is followed by a relaunch.
    pub fn handle_prompt(
        &mut self,
        choice: Option<&str>,
        using_electron: bool,
        confirm_restart: bool,
    ) -> RestartEffect {
        let Some(setting) = self.pending.take() else {
            return RestartEffect::None;
        };
        // Asked before saving, so cancelling the running downloads prompt
        // keeps the setting.
        if choice.is_none() || choice == Some("cancel") || (using_electron && !confirm_restart) {
            let reverted = !self.value(setting);
            self.set(setting, reverted);
            return RestartEffect::Reverted {
                setting,
                value: reverted,
            };
        }
        if using_electron {
            RestartEffect::DispatchAndRelaunch {
                action: setting.update_action(),
                value: self.value(setting),
            }
        } else {
            // Without Electron there is nothing to save through or relaunch;
            // the shown value simply stays.
            RestartEffect::None
        }
    }
}

/// What the caller does after the restart prompt is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartEffect {
    None,
    Reverted {
        setting: RestartSetting,
        value: bool,
    },
    DispatchAndRelaunch {
        action: &'static str,
        value: bool,
    },
}

/// What previewing a slider while it moves does, before the change saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewEffect {
    /// Commit `setUiRoundness`.
    CommitUiRoundness,
    /// Commit `setScrollbarThumbWidth`.
    CommitScrollbarThumbWidth,
    /// Call `setAnimationSpeed` directly.
    SetAnimationSpeed,
}

pub fn preview_effect(setting: &str) -> Option<PreviewEffect> {
    match setting {
        "uiRoundness" => Some(PreviewEffect::CommitUiRoundness),
        "scrollbarThumbWidth" => Some(PreviewEffect::CommitScrollbarThumbWidth),
        "animationSpeed" => Some(PreviewEffect::SetAnimationSpeed),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_rows_skip_native_and_capacitor_only_settings() {
        assert_eq!(
            visible_rows(false, false),
            vec![
                "tvLayout",
                "uiDensity",
                "uiRoundness",
                "modalBackdrop",
                "linkUnderline",
                "reducedMotion",
                "animationSpeed",
                "scrollSpeed",
                "alwaysShowScrollbars",
                "scrollbarTrackClicks",
                "scrollbarThumbWidth",
            ]
        );
    }

    #[test]
    fn electron_rows_add_title_bar_scale_and_smooth_scrolling() {
        let rows = visible_rows(true, false);
        assert!(rows.contains(&"customTitleBar"));
        assert!(rows.contains(&"uiScale"));
        assert!(rows.contains(&"disableSmoothScrolling"));
        assert!(!rows.contains(&"capacitorLayoutMode"));
    }

    #[test]
    fn capacitor_rows_add_mobile_layout_and_drop_blur_rows() {
        let rows = visible_rows(false, true);
        assert_eq!(rows.first(), Some(&"capacitorLayoutMode"));
        assert!(rows.contains(&"uiScale"));
        assert!(!rows.contains(&"modalBackdrop"));
        assert!(!rows.contains(&"scrollbarTrackClicks"));
        assert!(!rows.contains(&"customTitleBar"));
    }

    #[test]
    fn ui_scale_range_narrows_on_capacitor() {
        assert_eq!(
            ui_scale_slider(false),
            SliderSpec {
                min: 50,
                max: 300,
                step: 5
            }
        );
        assert_eq!(
            ui_scale_slider(true),
            SliderSpec {
                min: 75,
                max: 150,
                step: 5
            }
        );
    }

    #[test]
    fn reduced_motion_follows_the_setting_and_system() {
        assert!(reduced_motion_enabled("on", false));
        assert!(reduced_motion_enabled("system", true));
        assert!(!reduced_motion_enabled("system", false));
        assert!(!reduced_motion_enabled("off", true));
    }

    #[test]
    fn cancelling_the_restart_prompt_reverts_the_switch() {
        let mut prompt = RestartPrompt::new(false, false);
        prompt.request_restart(RestartSetting::CustomTitleBar, true);
        assert_eq!(prompt.pending, Some(RestartSetting::CustomTitleBar));
        assert_eq!(
            prompt.handle_prompt(Some("cancel"), true, true),
            RestartEffect::Reverted {
                setting: RestartSetting::CustomTitleBar,
                value: false
            }
        );
        assert!(!prompt.custom_title_bar);
        assert_eq!(prompt.pending, None);
    }

    #[test]
    fn dismissing_or_refusing_the_downloads_prompt_also_reverts() {
        let mut prompt = RestartPrompt::new(true, false);
        prompt.request_restart(RestartSetting::DisableSmoothScrolling, false);
        assert_eq!(
            prompt.handle_prompt(None, true, true),
            RestartEffect::Reverted {
                setting: RestartSetting::DisableSmoothScrolling,
                value: true
            }
        );

        prompt.request_restart(RestartSetting::DisableSmoothScrolling, false);
        // Restart chosen, but the running-downloads confirmation refused.
        assert_eq!(
            prompt.handle_prompt(Some("restart"), true, false),
            RestartEffect::Reverted {
                setting: RestartSetting::DisableSmoothScrolling,
                value: true
            }
        );
    }

    #[test]
    fn confirming_dispatches_the_update_then_relaunches() {
        let mut prompt = RestartPrompt::new(false, true);
        prompt.request_restart(RestartSetting::DisableSmoothScrolling, true);
        assert_eq!(
            prompt.handle_prompt(Some("restart"), true, true),
            RestartEffect::DispatchAndRelaunch {
                action: "updateDisableSmoothScrolling",
                value: true
            }
        );
        assert!(prompt.disable_smooth_scrolling);
    }

    #[test]
    fn without_electron_a_restart_choice_saves_nothing() {
        let mut prompt = RestartPrompt::new(false, false);
        prompt.request_restart(RestartSetting::CustomTitleBar, true);
        assert_eq!(
            prompt.handle_prompt(Some("restart"), false, false),
            RestartEffect::None
        );
        assert!(prompt.custom_title_bar);
    }

    #[test]
    fn answering_without_a_pending_prompt_does_nothing() {
        let mut prompt = RestartPrompt::new(false, false);
        assert_eq!(
            prompt.handle_prompt(Some("restart"), true, true),
            RestartEffect::None
        );
    }

    #[test]
    fn previews_commit_or_apply_directly() {
        assert_eq!(
            preview_effect("uiRoundness"),
            Some(PreviewEffect::CommitUiRoundness)
        );
        assert_eq!(
            preview_effect("scrollbarThumbWidth"),
            Some(PreviewEffect::CommitScrollbarThumbWidth)
        );
        assert_eq!(
            preview_effect("animationSpeed"),
            Some(PreviewEffect::SetAnimationSpeed)
        );
        assert_eq!(preview_effect("uiScale"), None);
    }

    #[test]
    fn select_values_and_keys_line_up() {
        for options in [
            CAPACITOR_LAYOUT_MODE_OPTIONS,
            MODAL_BACKDROP_OPTIONS,
            REDUCED_MOTION_OPTIONS,
            UI_DENSITY_OPTIONS,
            LINK_UNDERLINE_OPTIONS,
            RESTART_PROMPT_OPTIONS,
        ] {
            assert_eq!(options.values.len(), options.name_keys.len());
        }
    }
}
