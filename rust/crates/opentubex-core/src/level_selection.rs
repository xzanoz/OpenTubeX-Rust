//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/LevelSelection.js`.
//!
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: the Shaka `SettingsMenu` base class, the DOM slider
//! menu (`addSliderMenu`, `fillSlider`, `choosePreset`), Vue `watch`, the
//! icon pack rendering, and localization stay with the caller, around the
//! thin JS player bridge; quality-style level logic around the bridge is
//! Rust. The caller owns the current value, `updateValue`, `formatLevel`,
//! and `getLabel`, and applies the plans this module returns. A settings
//! submenu picks a level, such as zoom or volume boost, with a slider or
//! one of a few presets, like Shaka's playback speed menu; its entry is
//! highlighted while a level other than the default is selected.

/// Class the entry button carries next to its `<className>-button` class.
pub const LEVEL_SELECTION_TOOLTIP_CLASS: &str = "shaka-tooltip-status";
/// Class toggled on the entry button while a non-default level is selected.
pub const LEVEL_SELECTION_ACTIVE_CLASS: &str = "ft-active";
/// Attribute the formatted status is written to on the entry button.
pub const LEVEL_SELECTION_STATUS_ATTRIBUTE: &str = "shaka-status";
/// Localization key resolved for the back button's label.
pub const LEVEL_SELECTION_BACK_KEY: &str = "BACK";
/// A mapped icon is re-rendered at this size whenever the icon pack
/// changes, with this `viewBox` forced on the SVG element.
pub const LEVEL_SELECTION_ICON_SIZE: u32 = 24;
pub const LEVEL_SELECTION_ICON_VIEW_BOX: &str = "0 0 24 24";

/// The level range and step of one selection menu. `min` is the first
/// level and `max` the last, as in the source, so the caller passes the
/// levels in ascending order. An empty level list leaves both `NaN`,
/// mirroring `levels[0]` and `levels.at(-1)` being `undefined`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelSelection {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default_level: f64,
}

impl LevelSelection {
    pub fn new(levels: &[f64], step: f64, default_level: f64) -> Self {
        Self {
            min: levels.first().copied().unwrap_or(f64::NAN),
            max: levels.last().copied().unwrap_or(f64::NAN),
            step,
            default_level,
        }
    }

    /// Keeps a value within the range of the slider and snaps it to its
    /// step, removing floating-point noise such as 1.3 becoming
    /// 1.3000000000000003: `Math.round` to the step, two decimal places,
    /// then clamp to `min`/`max`. `NaN` propagates, as in JavaScript.
    pub fn normalize(&self, value: f64) -> f64 {
        let stepped = to_fixed_2(js_round(value / self.step) * self.step);
        js_min(self.max, js_max(self.min, stepped))
    }

    /// The slider menu's step buttons and wheel: `onStep` adds the delta
    /// to the current level and normalizes the result. The wheel can
    /// leave a level past the largest one as it is, which would clamp
    /// it, so stepping is the path that pulls it back into range.
    pub fn stepped_value(&self, current: f64, delta: f64) -> f64 {
        self.normalize(current + delta)
    }

    /// A preset button passes its level to `updateValue` unchanged; only
    /// stepping and the slider normalize.
    pub fn preset_value(&self, preset: f64) -> f64 {
        preset
    }

    /// The slider's `onChange` and `onChangeEnd`: levels are only kept
    /// for the session, so they apply while the slider moves, and
    /// releasing the mouse can move the slider once more and only ends
    /// the change. Both report the normalized slider value, but only
    /// when it differs from the current level.
    pub fn slider_change(&self, slider_value: f64, current: f64) -> Option<f64> {
        (slider_value != current).then(|| self.normalize(slider_value))
    }

    /// The state `updateState_` writes for the current level. A pinch can
    /// zoom past the largest level, which the slider then reaches to
    /// show it, so the slider range stretches to include the current
    /// level instead of clamping it.
    pub fn state(&self, current: f64) -> LevelSelectionState {
        LevelSelectionState {
            slider_min: js_min(self.min, current),
            slider_max: js_max(self.max, current),
            slider_value: current,
            decrease_disabled: current <= self.min,
            increase_disabled: current >= self.max,
            is_active: current != self.default_level,
        }
    }
}

/// What `updateState_` applies besides the formatted status text, which
/// the caller writes to the value label, the current selection, and the
/// button's `shaka-status` attribute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelSelectionState {
    pub slider_min: f64,
    pub slider_max: f64,
    pub slider_value: f64,
    pub decrease_disabled: bool,
    pub increase_disabled: bool,
    /// The entry is highlighted (`ft-active`) while a level other than
    /// the default is selected.
    pub is_active: bool,
}

/// The slider menu configuration handed to `addSliderMenu`: the step,
/// the levels as presets, and wheel stepping enabled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelSliderMenu<'a> {
    pub step: f64,
    pub presets: &'a [f64],
    pub enable_wheel: bool,
}

pub fn level_slider_menu(levels: &[f64], step: f64) -> LevelSliderMenu<'_> {
    LevelSliderMenu {
        step,
        presets: levels,
        enable_wheel: true,
    }
}

/// The classes added to the entry button and the menu for a `className`.
pub fn level_button_classes(class_name: &str) -> [String; 2] {
    [
        format!("{class_name}-button"),
        LEVEL_SELECTION_TOOLTIP_CLASS.to_owned(),
    ]
}

pub fn level_menu_class(class_name: &str) -> String {
    format!("{class_name}-menu")
}

/// What `release()` tears down, in order. The icon watch exists only
/// when a `mappedIcon` was given; releasing also clears the rendered
/// icon then. The value watch and the slider always release, and the
/// Shaka base class releases last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelSelectionRelease {
    pub stop_value_watch: bool,
    pub stop_icon_watch: bool,
    pub clear_icon_render: bool,
    pub release_slider: bool,
    pub release_super: bool,
}

pub fn level_selection_release(has_mapped_icon: bool) -> LevelSelectionRelease {
    LevelSelectionRelease {
        stop_value_watch: true,
        stop_icon_watch: has_mapped_icon,
        clear_icon_render: has_mapped_icon,
        release_slider: true,
        release_super: true,
    }
}

/// JavaScript `Math.round`: halves round toward positive infinity, and
/// `NaN` and infinities pass through.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// `Number(value.toFixed(2))`: two decimal places, halves away from zero
/// on the magnitude, as `toFixed` rounds.
fn to_fixed_2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// JavaScript `Math.min`/`Math.max`, which propagate `NaN` instead of
/// ignoring it like Rust's `f64::min`/`f64::max`.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The video zoom menu's shape: levels 1 to 3, step 0.05, default 1.
    fn zoom() -> LevelSelection {
        LevelSelection::new(&[1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0], 0.05, 1.0)
    }

    #[test]
    fn range_comes_from_first_and_last_level() {
        let selection = zoom();
        assert_eq!(selection.min, 1.0);
        assert_eq!(selection.max, 3.0);
        assert_eq!(selection.step, 0.05);
        assert_eq!(selection.default_level, 1.0);
    }

    #[test]
    fn empty_levels_leave_range_nan() {
        let selection = LevelSelection::new(&[], 0.05, 1.0);
        assert!(selection.min.is_nan());
        assert!(selection.max.is_nan());
        assert!(selection.normalize(1.5).is_nan());
    }

    #[test]
    fn normalize_snaps_to_step_without_float_noise() {
        assert_eq!(zoom().normalize(1.32), 1.3);
        assert_eq!(zoom().normalize(1.33), 1.35);
        assert_eq!(zoom().normalize(1.3), 1.3);
        assert_eq!(zoom().normalize(2.0), 2.0);
    }

    #[test]
    fn normalize_clamps_to_range() {
        assert_eq!(zoom().normalize(0.5), 1.0);
        assert_eq!(zoom().normalize(9.0), 3.0);
        assert_eq!(zoom().normalize(f64::INFINITY), 3.0);
        assert_eq!(zoom().normalize(f64::NEG_INFINITY), 1.0);
    }

    #[test]
    fn normalize_propagates_nan() {
        assert!(zoom().normalize(f64::NAN).is_nan());
    }

    #[test]
    fn stepping_normalizes_and_presets_pass_through() {
        assert_eq!(zoom().stepped_value(1.3, 0.05), 1.35);
        assert_eq!(zoom().stepped_value(3.0, 0.05), 3.0);
        assert_eq!(zoom().stepped_value(1.0, -0.05), 1.0);
        // A preset is not normalized, even off-step or out of range.
        assert_eq!(zoom().preset_value(1.33), 1.33);
        assert_eq!(zoom().preset_value(9.0), 9.0);
    }

    #[test]
    fn slider_change_only_when_value_differs() {
        assert_eq!(zoom().slider_change(1.32, 1.3), Some(1.3));
        assert_eq!(zoom().slider_change(1.3, 1.3), None);
        // NaN differs from everything, including itself.
        assert!(zoom().slider_change(f64::NAN, f64::NAN).unwrap().is_nan());
    }

    #[test]
    fn state_at_default_is_inactive_and_cannot_decrease() {
        let state = zoom().state(1.0);
        assert_eq!(state.slider_min, 1.0);
        assert_eq!(state.slider_max, 3.0);
        assert_eq!(state.slider_value, 1.0);
        assert!(state.decrease_disabled);
        assert!(!state.increase_disabled);
        assert!(!state.is_active);
    }

    #[test]
    fn state_past_largest_level_stretches_slider() {
        // A pinch zoomed past the largest level; the slider reaches it.
        let state = zoom().state(4.0);
        assert_eq!(state.slider_min, 1.0);
        assert_eq!(state.slider_max, 4.0);
        assert_eq!(state.slider_value, 4.0);
        assert!(!state.decrease_disabled);
        assert!(state.increase_disabled);
        assert!(state.is_active);
    }

    #[test]
    fn state_below_smallest_level_stretches_slider_down() {
        let state = zoom().state(0.5);
        assert_eq!(state.slider_min, 0.5);
        assert_eq!(state.slider_max, 3.0);
        assert!(state.decrease_disabled);
        assert!(!state.increase_disabled);
        assert!(state.is_active);
    }

    #[test]
    fn slider_menu_config_enables_wheel_with_levels_as_presets() {
        let levels = [1.0, 1.25, 1.5];
        let menu = level_slider_menu(&levels, 0.05);
        assert_eq!(menu.step, 0.05);
        assert_eq!(menu.presets, &levels);
        assert!(menu.enable_wheel);
    }

    #[test]
    fn classes_and_constants_match_source() {
        assert_eq!(
            level_button_classes("video-zoom"),
            [
                "video-zoom-button".to_owned(),
                "shaka-tooltip-status".to_owned()
            ]
        );
        assert_eq!(level_menu_class("volume-boost"), "volume-boost-menu");
        assert_eq!(LEVEL_SELECTION_ACTIVE_CLASS, "ft-active");
        assert_eq!(LEVEL_SELECTION_STATUS_ATTRIBUTE, "shaka-status");
        assert_eq!(LEVEL_SELECTION_BACK_KEY, "BACK");
        assert_eq!(LEVEL_SELECTION_ICON_SIZE, 24);
        assert_eq!(LEVEL_SELECTION_ICON_VIEW_BOX, "0 0 24 24");
    }

    #[test]
    fn release_with_and_without_mapped_icon() {
        let with_icon = level_selection_release(true);
        assert!(with_icon.stop_value_watch);
        assert!(with_icon.stop_icon_watch);
        assert!(with_icon.clear_icon_render);
        assert!(with_icon.release_slider);
        assert!(with_icon.release_super);

        let without_icon = level_selection_release(false);
        assert!(without_icon.stop_value_watch);
        assert!(!without_icon.stop_icon_watch);
        assert!(!without_icon.clear_icon_render);
        assert!(without_icon.release_slider);
        assert!(without_icon.release_super);
    }
}
