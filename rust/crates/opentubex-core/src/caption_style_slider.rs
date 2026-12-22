//! Port of the pure logic in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/CaptionStyleSlider.js`:
//! the caption font-size and background-opacity slider options, value
//! normalization, percent formatting, and when a value is applied to
//! Shaka's text displayer configuration.
//!
//! Caller boundary: Shaka's UI classes, the DOM slider, localization, and
//! `player.configure` stay with the caller. It builds the menu from
//! [`SliderOptions`], reports the configured value and drag/wheel/step
//! events in, and applies the [`ApplyDecision`]s this module returns. The
//! range, step, and preset constants are inlined from
//! `src/renderer/helpers/player/caption-settings.js` so this file stands
//! alone; the Shaka icon enum values are the caller's to supply. A `NaN`
//! value is Shaka's default, which leaves the value to the captions. No
//! JavaScript unit test covers this file directly, so the tests below
//! follow the branches of the source.

/// Which `textDisplayer` configuration key a slider controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionConfigName {
    FontScaleFactor,
    BackgroundOpacity,
}

impl CaptionConfigName {
    /// The configuration key, as in `textDisplayer.fontScaleFactor`.
    pub fn as_str(self) -> &'static str {
        match self {
            CaptionConfigName::FontScaleFactor => "fontScaleFactor",
            CaptionConfigName::BackgroundOpacity => "backgroundOpacity",
        }
    }
}

/// The options one caption style slider is built with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderOptions {
    pub config_name: CaptionConfigName,
    pub button_class: &'static str,
    pub menu_class: &'static str,
    /// Localization ID inside a menu group, where the group already names
    /// the context.
    pub name_id: &'static str,
    /// Localization ID outside a menu group.
    pub long_name_id: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// `NaN` in the presets is Shaka's default.
    pub presets: &'static [f64],
}

/// Common font sizes, offered as presets beside the slider
/// (`CAPTION_FONT_SCALE_FACTORS`).
pub const CAPTION_FONT_SCALE_FACTORS: [f64; 11] =
    [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5, 4.0];

/// Common background opacities beside the slider
/// (`CAPTION_BACKGROUND_OPACITIES`, with `null` mapped to `NaN`).
pub const CAPTION_BACKGROUND_OPACITY_PRESETS: [f64; 6] = [f64::NAN, 0.0, 0.25, 0.5, 0.75, 1.0];

/// `CAPTION_FONT_SIZE_SLIDER`: font scale factor from 0.5 to 4 in 0.05
/// steps. It has no default-value getter; its value is never `NaN`.
pub const CAPTION_FONT_SIZE_SLIDER: SliderOptions = SliderOptions {
    config_name: CaptionConfigName::FontScaleFactor,
    button_class: "shaka-caption-size-button",
    menu_class: "ft-caption-font-sizes",
    name_id: "FONT_SIZE",
    long_name_id: "SUBTITLE_SIZE",
    min: 0.5,
    max: 4.0,
    step: 0.05,
    presets: &CAPTION_FONT_SCALE_FACTORS,
};

/// `CAPTION_BACKGROUND_OPACITY_SLIDER`: background opacity from 0 to 1 in
/// 0.05 steps, with `NaN` (the captions' own opacity) as a preset. The
/// slider shows [`default_background_opacity`] for the `NaN` default.
pub const CAPTION_BACKGROUND_OPACITY_SLIDER: SliderOptions = SliderOptions {
    config_name: CaptionConfigName::BackgroundOpacity,
    button_class: "shaka-caption-background-opacity-button",
    menu_class: "ft-caption-background-opacities",
    name_id: "BACKGROUND_OPACITY",
    long_name_id: "SUBTITLE_BACKGROUND_OPACITY",
    min: 0.0,
    max: 1.0,
    step: 0.05,
    presets: &CAPTION_BACKGROUND_OPACITY_PRESETS,
};

/// `getDefaultBackgroundOpacity` from `caption-settings.js`: where the
/// opacity slider sits for Shaka's default, given the configured
/// background color (empty keeps the captions' color).
pub fn default_background_opacity(background_color: &str) -> f64 {
    if background_color.is_empty() {
        0.8
    } else {
        1.0
    }
}

/// The localization ID naming the slider: the short name inside a menu
/// group, the long name outside one.
pub fn label_id(options: &SliderOptions, in_menu_group: bool) -> &'static str {
    if in_menu_group {
        options.name_id
    } else {
        options.long_name_id
    }
}

/// JavaScript `Math.round`: halves round toward positive infinity, and
/// `-0` stays `-0`.
fn js_round(value: f64) -> f64 {
    let rounded = (value + 0.5).floor();
    if rounded == 0.0 && value < 0.0 {
        -0.0
    } else {
        rounded
    }
}

/// `Number(value.toFixed(2))`: rounds to two decimal places as the
/// floating-point value dictates, which removes step noise such as
/// `1.3000000000000003` becoming `1.3`.
fn to_fixed_2(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let magnitude = (value.abs() * 100.0 + 0.5).floor() / 100.0;
    if value < 0.0 {
        -magnitude
    } else {
        magnitude
    }
}

/// `normalize_`: keeps a value within the slider's range and snaps it to
/// its step. `NaN` stays `NaN` (`Math.min`/`Math.max` propagate it), and
/// an infinite value clamps to the nearer end.
pub fn normalize(options: &SliderOptions, value: f64) -> f64 {
    if value.is_nan() {
        return f64::NAN;
    }
    let stepped = to_fixed_2(js_round(value / options.step) * options.step);
    options.max.min(options.min.max(stepped))
}

/// `format_`: a percent label, or the localized "Default" for `NaN`. The
/// caller supplies that translation.
pub fn format_value(value: f64, default_label: &str) -> String {
    if value.is_nan() {
        return default_label.to_string();
    }
    let percent = js_round(value * 100.0);
    // String(-0) is "0" in JavaScript.
    let percent = if percent == 0.0 { 0.0 } else { percent };
    format!("{percent}%")
}

/// Where the slider shows the current value, which can be Shaka's
/// default: `getSliderValue_`. `default_value` is the options'
/// `getDefaultValue` result for the current configuration (for the
/// opacity slider, [`default_background_opacity`] of the configured
/// background color); the font-size slider never needs it.
pub fn slider_value(value: f64, default_value: f64) -> f64 {
    if value.is_nan() {
        default_value
    } else {
        value
    }
}

/// JavaScript `Object.is` for numbers: `NaN` equals `NaN`, and `0` does
/// not equal `-0`.
fn object_is(a: f64, b: f64) -> bool {
    if a.is_nan() && b.is_nan() {
        return true;
    }
    a.to_bits() == b.to_bits()
}

/// What applying a value does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ApplyDecision {
    /// The normalized value differs from the configured one: the caller
    /// runs `player.configure("textDisplayer.<name>", value)`, then
    /// refreshes the selection either way.
    Configure(f64),
    /// Already the configured value: only the selection refresh runs.
    Unchanged,
}

/// `applyValue_`: `NaN` (Shaka's default) is applied as-is, anything else
/// is normalized first, and the player is only configured when the
/// result is not `Object.is`-equal to the current value.
pub fn apply_value(options: &SliderOptions, value: f64, current: f64) -> ApplyDecision {
    let normalized = if value.is_nan() {
        value
    } else {
        normalize(options, value)
    };
    if object_is(normalized, current) {
        ApplyDecision::Unchanged
    } else {
        ApplyDecision::Configure(normalized)
    }
}

/// The step buttons: `applyValue_(normalize_(getSliderValue_() + delta))`,
/// with `delta` of `-step` or `+step`. Stepping from Shaka's default
/// starts from where the slider shows it.
pub fn step_value(
    options: &SliderOptions,
    current: f64,
    default_value: f64,
    delta: f64,
) -> ApplyDecision {
    let target = normalize(options, slider_value(current, default_value) + delta);
    apply_value(options, target, current)
}

/// What a wheel event over the slider does. Shaka's wheel handling has no
/// end, so the component routes it through `changeTo`, which ends (and
/// applies) on its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelDecision {
    /// Ctrl or Meta is held (a zoom gesture): leave the event alone.
    Ignore,
    /// `preventDefault`, then `slider.changeTo(value)`.
    ChangeTo(f64),
}

/// The wheel handler: one step per notch, down (`deltaY > 0`) decreases
/// and anything else, including `deltaY` of `0`, increases.
pub fn wheel_value(
    options: &SliderOptions,
    slider_current: f64,
    delta_y: f64,
    ctrl_key: bool,
    meta_key: bool,
) -> WheelDecision {
    if ctrl_key || meta_key {
        return WheelDecision::Ignore;
    }
    let step = if delta_y > 0.0 {
        -options.step
    } else {
        options.step
    };
    WheelDecision::ChangeTo(normalize(options, slider_current + step))
}

/// The rendered selection state `updateSelection_` produces.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionState {
    /// Where the slider thumb sits.
    pub slider_value: f64,
    /// The value label above the slider and the current-selection text;
    /// both are `format_` of the configured value.
    pub value_label: String,
    pub decrease_disabled: bool,
    pub increase_disabled: bool,
    /// Which preset buttons are chosen (`aria-checked` and the chosen
    /// class), one per preset in order. `choosePreset` compares with
    /// `Object.is`, so the `NaN` preset is chosen exactly when the value
    /// is Shaka's default.
    pub chosen_presets: Vec<bool>,
}

/// `updateSelection_` for a configured value.
pub fn selection_state(
    options: &SliderOptions,
    value: f64,
    default_value: f64,
    default_label: &str,
) -> SelectionState {
    let shown = slider_value(value, default_value);
    SelectionState {
        slider_value: shown,
        value_label: format_value(value, default_label),
        decrease_disabled: shown <= options.min,
        increase_disabled: shown >= options.max,
        chosen_presets: options
            .presets
            .iter()
            .map(|preset| object_is(*preset, value))
            .collect(),
    }
}

/// The player events that refresh the selection, after Shaka's own
/// listeners clear the current value.
pub const SELECTION_REFRESH_EVENTS: [&str; 4] = [
    "loading",
    "unloading",
    "configurationchanged",
    "trackschanged",
];

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &SliderOptions = &CAPTION_FONT_SIZE_SLIDER;
    const OPACITY: &SliderOptions = &CAPTION_BACKGROUND_OPACITY_SLIDER;

    #[test]
    fn slider_options_match_the_source() {
        assert_eq!(FONT.config_name.as_str(), "fontScaleFactor");
        assert_eq!(FONT.button_class, "shaka-caption-size-button");
        assert_eq!(FONT.menu_class, "ft-caption-font-sizes");
        assert_eq!((FONT.min, FONT.max, FONT.step), (0.5, 4.0, 0.05));
        assert_eq!(FONT.presets.len(), 11);
        assert_eq!(OPACITY.config_name.as_str(), "backgroundOpacity");
        assert_eq!((OPACITY.min, OPACITY.max, OPACITY.step), (0.0, 1.0, 0.05));
        assert!(OPACITY.presets[0].is_nan());
        assert_eq!(&OPACITY.presets[1..], [0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(label_id(FONT, true), "FONT_SIZE");
        assert_eq!(label_id(FONT, false), "SUBTITLE_SIZE");
        assert_eq!(label_id(OPACITY, true), "BACKGROUND_OPACITY");
        assert_eq!(label_id(OPACITY, false), "SUBTITLE_BACKGROUND_OPACITY");
    }

    #[test]
    fn normalize_snaps_to_the_step_and_clamps() {
        assert_eq!(normalize(FONT, 1.0), 1.0);
        assert_eq!(normalize(FONT, 1.3), 1.3);
        assert_eq!(normalize(FONT, 1.32), 1.3);
        assert_eq!(normalize(FONT, 1.33), 1.35);
        assert_eq!(normalize(FONT, 0.1), 0.5);
        assert_eq!(normalize(FONT, 99.0), 4.0);
        assert_eq!(normalize(OPACITY, -1.0), 0.0);
        assert_eq!(normalize(OPACITY, 0.83), 0.85);
        // Floating-point step noise is removed.
        assert_eq!(normalize(FONT, 0.65), 0.65);
        // 2.675 / 0.05 is 53.4999... in floating point, so it snaps down.
        assert_eq!(normalize(FONT, 2.675), 2.65);
    }

    #[test]
    fn normalize_keeps_nan_and_clamps_infinities() {
        assert!(normalize(OPACITY, f64::NAN).is_nan());
        assert_eq!(normalize(FONT, f64::INFINITY), 4.0);
        assert_eq!(normalize(FONT, f64::NEG_INFINITY), 0.5);
    }

    #[test]
    fn format_value_is_a_percent_or_the_default_label() {
        assert_eq!(format_value(1.0, "Default"), "100%");
        assert_eq!(format_value(0.5, "Default"), "50%");
        assert_eq!(format_value(0.85, "Default"), "85%");
        assert_eq!(format_value(0.0, "Default"), "0%");
        assert_eq!(format_value(f64::NAN, "Default"), "Default");
        assert_eq!(format_value(f64::NAN, "Standar"), "Standar");
        // Math.round halves go up, and -0 prints as 0.
        assert_eq!(format_value(0.005, "Default"), "1%");
        assert_eq!(format_value(-0.001, "Default"), "0%");
    }

    #[test]
    fn slider_value_shows_the_default_for_nan() {
        assert_eq!(slider_value(0.5, 0.8), 0.5);
        assert_eq!(slider_value(f64::NAN, 0.8), 0.8);
        assert_eq!(default_background_opacity(""), 0.8);
        assert_eq!(default_background_opacity("#000"), 1.0);
    }

    #[test]
    fn apply_value_configures_only_on_change() {
        assert_eq!(apply_value(FONT, 1.5, 1.0), ApplyDecision::Configure(1.5));
        assert_eq!(apply_value(FONT, 1.0, 1.0), ApplyDecision::Unchanged);
        // A drag ending between steps applies the snapped value.
        assert_eq!(apply_value(FONT, 1.32, 1.0), ApplyDecision::Configure(1.3));
        assert_eq!(apply_value(FONT, 1.32, 1.3), ApplyDecision::Unchanged);
        // Shaka's default applies as NaN, and re-applying it is no change.
        match apply_value(OPACITY, f64::NAN, 0.8) {
            ApplyDecision::Configure(value) => assert!(value.is_nan()),
            other => panic!("expected Configure, got {other:?}"),
        }
        assert_eq!(
            apply_value(OPACITY, f64::NAN, f64::NAN),
            ApplyDecision::Unchanged
        );
        // Normalizing -0 goes through toFixed, which drops the sign, so
        // it lands on the configured 0.
        assert_eq!(apply_value(OPACITY, -0.0, 0.0), ApplyDecision::Unchanged);
    }

    #[test]
    fn step_buttons_step_from_the_shown_value() {
        assert_eq!(
            step_value(FONT, 1.0, 1.0, FONT.step),
            ApplyDecision::Configure(1.05)
        );
        assert_eq!(
            step_value(FONT, 1.0, 1.0, -FONT.step),
            ApplyDecision::Configure(0.95)
        );
        // At the ends, stepping outward changes nothing.
        assert_eq!(
            step_value(FONT, 4.0, 1.0, FONT.step),
            ApplyDecision::Unchanged
        );
        assert_eq!(
            step_value(FONT, 0.5, 1.0, -FONT.step),
            ApplyDecision::Unchanged
        );
        // From Shaka's default, the step starts where the slider sits.
        assert_eq!(
            step_value(OPACITY, f64::NAN, 0.8, OPACITY.step),
            ApplyDecision::Configure(0.85)
        );
        assert_eq!(
            step_value(OPACITY, f64::NAN, 0.8, -OPACITY.step),
            ApplyDecision::Configure(0.75)
        );
    }

    #[test]
    fn wheel_steps_one_notch_and_ignores_zoom() {
        assert_eq!(
            wheel_value(FONT, 1.0, 120.0, false, false),
            WheelDecision::ChangeTo(0.95)
        );
        assert_eq!(
            wheel_value(FONT, 1.0, -120.0, false, false),
            WheelDecision::ChangeTo(1.05)
        );
        // deltaY of 0 is not > 0, so it increases.
        assert_eq!(
            wheel_value(FONT, 1.0, 0.0, false, false),
            WheelDecision::ChangeTo(1.05)
        );
        assert_eq!(
            wheel_value(FONT, 1.0, 120.0, true, false),
            WheelDecision::Ignore
        );
        assert_eq!(
            wheel_value(FONT, 1.0, 120.0, false, true),
            WheelDecision::Ignore
        );
        // The wheel clamps at the ends too.
        assert_eq!(
            wheel_value(FONT, 4.0, -120.0, false, false),
            WheelDecision::ChangeTo(4.0)
        );
    }

    #[test]
    fn selection_state_marks_the_chosen_preset() {
        let state = selection_state(FONT, 1.5, 1.0, "Default");
        assert_eq!(state.slider_value, 1.5);
        assert_eq!(state.value_label, "150%");
        assert!(!state.decrease_disabled);
        assert!(!state.increase_disabled);
        assert_eq!(
            state.chosen_presets,
            vec![false, false, false, false, true, false, false, false, false, false, false]
        );

        // A non-preset value chooses nothing.
        let state = selection_state(FONT, 1.3, 1.0, "Default");
        assert!(state.chosen_presets.iter().all(|chosen| !chosen));
    }

    #[test]
    fn selection_state_for_shakas_default_and_the_ends() {
        let state = selection_state(OPACITY, f64::NAN, 0.8, "Default");
        assert_eq!(state.slider_value, 0.8);
        assert_eq!(state.value_label, "Default");
        assert_eq!(
            state.chosen_presets,
            vec![true, false, false, false, false, false]
        );
        assert!(!state.decrease_disabled);
        assert!(!state.increase_disabled);

        let state = selection_state(FONT, 0.5, 1.0, "Default");
        assert!(state.decrease_disabled);
        assert!(!state.increase_disabled);
        let state = selection_state(FONT, 4.0, 1.0, "Default");
        assert!(!state.decrease_disabled);
        assert!(state.increase_disabled);
    }
}
