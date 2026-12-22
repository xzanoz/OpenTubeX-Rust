//! Port of `src/renderer/components/FtQuickSettingControl/FtQuickSettingControl.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtToggleSwitch`/`FtSelect`/`FtSlider`,
//! reading the store, translating `labelKey`/`optionLabelKeys`, calling
//! the definition's `effectiveValue`/`disabledWhen`/`optionLabels`
//! callbacks, resolving option icons, and emitting `update` stay with
//! the caller; it feeds the callback results in. `None` mirrors a JS
//! `null`/`undefined` result or a missing callback, which the source
//! treats the same through `?.` and `??`. There is no JavaScript unit
//! test for this component; the tests below follow the source branches.

/// Which control a catalog definition renders. An unknown `control`
/// string renders nothing, as none of the template branches match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Toggle,
    Select,
    Slider,
}

pub fn control_kind(control: &str) -> Option<ControlKind> {
    match control {
        "toggle" => Some(ControlKind::Toggle),
        "select" => Some(ControlKind::Select),
        "slider" => Some(ControlKind::Slider),
        _ => None,
    }
}

/// The toggle and the select receive `:disabled`; the slider branch
/// does not pass it, so a disabled definition still leaves its slider
/// usable in the source.
pub fn passes_disabled(kind: ControlKind) -> bool {
    kind != ControlKind::Slider
}

/// Only the select carries the `quickSelect` class; the toggle is
/// `compact` instead.
pub fn root_class(kind: ControlKind) -> Option<&'static str> {
    match kind {
        ControlKind::Select => Some("quickSelect"),
        ControlKind::Toggle | ControlKind::Slider => None,
    }
}

pub fn is_compact(kind: ControlKind) -> bool {
    kind == ControlKind::Toggle
}

/// `value`: `definition.effectiveValue?.(settings) ?? settings[id]`.
/// An effective value of `false` or `0` is kept; only a missing
/// callback or a `null`/`undefined` result falls back to the stored
/// setting.
pub fn effective_value<T>(effective: Option<T>, stored: T) -> T {
    effective.unwrap_or(stored)
}

/// `disabled`: `definition.disabledWhen?.(settings) ?? false`.
pub fn disabled(disabled_when: Option<bool>) -> bool {
    disabled_when.unwrap_or(false)
}

/// `selectNames`: `optionLabels?.(t) ?? optionLabelKeys?.map(t) ?? []`.
/// The caller translates; an empty list from either callback is kept
/// rather than falling through, matching `??`.
pub fn select_names(
    option_labels: Option<Vec<String>>,
    translated_label_keys: Option<Vec<String>>,
) -> Vec<String> {
    option_labels.or(translated_label_keys).unwrap_or_default()
}

/// `optionIcons`: resolved only when the definition declares them,
/// otherwise the select gets an empty list.
pub fn option_icons<T>(declared: bool, resolved: Vec<T>) -> Vec<T> {
    if declared {
        resolved
    } else {
        Vec::new()
    }
}

/// The `toggleValues` index for a switch change: `value ? 1 : 0`, on
/// JavaScript truthiness, which the caller evaluates for its value.
pub fn toggle_index(value_truthy: bool) -> usize {
    usize::from(value_truthy)
}

/// `emitUpdate`: `toggleValues?.[value ? 1 : 0] ?? value`. A missing
/// list, a missing entry, or a `null` entry all emit the raw value;
/// switches for non-boolean settings map through the list instead.
pub fn emit_value<T: Clone>(
    toggle_values: Option<&[Option<T>]>,
    value: T,
    value_truthy: bool,
) -> T {
    toggle_values
        .and_then(|values| values.get(toggle_index(value_truthy)))
        .cloned()
        .flatten()
        .unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_controls_render_and_unknown_ones_do_not() {
        assert_eq!(control_kind("toggle"), Some(ControlKind::Toggle));
        assert_eq!(control_kind("select"), Some(ControlKind::Select));
        assert_eq!(control_kind("slider"), Some(ControlKind::Slider));
        assert_eq!(control_kind(""), None);
        assert_eq!(control_kind("Toggle"), None);
        assert_eq!(control_kind("checkbox"), None);
    }

    #[test]
    fn only_toggle_and_select_are_disabled_and_only_select_has_a_class() {
        assert!(passes_disabled(ControlKind::Toggle));
        assert!(passes_disabled(ControlKind::Select));
        assert!(!passes_disabled(ControlKind::Slider));
        assert_eq!(root_class(ControlKind::Select), Some("quickSelect"));
        assert_eq!(root_class(ControlKind::Toggle), None);
        assert_eq!(root_class(ControlKind::Slider), None);
        assert!(is_compact(ControlKind::Toggle));
        assert!(!is_compact(ControlKind::Select));
        assert!(!is_compact(ControlKind::Slider));
    }

    #[test]
    fn effective_value_falls_back_only_when_missing() {
        assert!(!effective_value(Some(false), true));
        assert_eq!(effective_value(Some(0), 3), 0);
        assert!(effective_value(None, true));
        assert_eq!(effective_value(Some("a"), "b"), "a");
    }

    #[test]
    fn disabled_defaults_to_false() {
        assert!(disabled(Some(true)));
        assert!(!disabled(Some(false)));
        assert!(!disabled(None));
    }

    #[test]
    fn select_names_prefer_option_labels_then_label_keys() {
        assert_eq!(
            select_names(Some(vec!["1x".to_string()]), Some(vec!["One".to_string()])),
            ["1x"]
        );
        // An empty optionLabels result is kept, like `??` keeps `[]`.
        assert!(select_names(Some(Vec::new()), Some(vec!["One".to_string()])).is_empty());
        assert_eq!(
            select_names(None, Some(vec!["One".to_string(), "Two".to_string()])),
            ["One", "Two"]
        );
        assert!(select_names(None, None).is_empty());
    }

    #[test]
    fn option_icons_only_when_declared() {
        assert_eq!(option_icons(true, vec!["a", "b"]), ["a", "b"]);
        assert!(option_icons(false, vec!["a"]).is_empty());
        assert!(option_icons::<&str>(true, Vec::new()).is_empty());
    }

    #[test]
    fn emit_value_maps_through_toggle_values() {
        let values = [Some("off"), Some("on")];
        assert_eq!(emit_value(Some(&values), "raw", true), "on");
        assert_eq!(emit_value(Some(&values), "raw", false), "off");
        assert_eq!(toggle_index(true), 1);
        assert_eq!(toggle_index(false), 0);
    }

    #[test]
    fn emit_value_falls_back_to_the_raw_value() {
        assert!(emit_value(None::<&[Option<bool>]>, true, true));
        // A short list has no entry for the truthy index.
        let short = [Some("off")];
        assert_eq!(emit_value(Some(&short), "raw", true), "raw");
        assert_eq!(emit_value(Some(&short), "raw", false), "off");
        // A null entry falls back too, like `??`.
        let null_entry = [None, Some("on")];
        assert_eq!(emit_value(Some(&null_entry), "raw", false), "raw");
        assert_eq!(emit_value(Some(&null_entry), "raw", true), "on");
        assert_eq!(emit_value(Some(&[] as &[Option<i32>]), 7, false), 7);
    }
}
