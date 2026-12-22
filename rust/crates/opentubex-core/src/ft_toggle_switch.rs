//! Port of `src/renderer/components/FtToggleSwitch/FtToggleSwitch.vue`.
//!
//! Caller boundary: rendering the switch, i18n, tooltips, the
//! settings-row injection and registration effect, `useId`, and emitting
//! `change`/`reset` stay with the caller; this module keeps the pure
//! logic: prop defaults, the `aria-describedby` value, the row-switch
//! registration key, the controlled-change decision, and splitting the
//! label so its last word stays with the icons after it. There is no
//! JavaScript unit test for this module; the tests below come from the
//! source branches.

/// The component's props. `None` is a prop the caller did not pass, which
/// Vue fills with the default.
#[derive(Debug, Clone, PartialEq)]
pub struct FtToggleSwitchProps {
    pub label: String,
    pub default_value: Option<bool>,
    pub controlled: Option<bool>,
    pub indeterminate: Option<bool>,
    pub compact: Option<bool>,
    pub hide_label: Option<bool>,
    pub trailing: Option<bool>,
    pub disabled: Option<bool>,
    pub tooltip: Option<String>,
    pub description: Option<String>,
    pub icon: Option<Option<Vec<String>>>,
    pub tooltip_position: Option<String>,
    pub tooltip_allow_newlines: Option<bool>,
    pub experimental: Option<bool>,
    pub setting_key: Option<String>,
    pub sync_setting_keys: Option<Vec<String>>,
    pub performance_impact_key: Option<String>,
    pub is_changed: Option<Option<bool>>,
}

impl FtToggleSwitchProps {
    pub fn default_value(&self) -> bool {
        self.default_value.unwrap_or(false)
    }

    pub fn controlled(&self) -> bool {
        self.controlled.unwrap_or(false)
    }

    pub fn indeterminate(&self) -> bool {
        self.indeterminate.unwrap_or(false)
    }

    pub fn compact(&self) -> bool {
        self.compact.unwrap_or(false)
    }

    /// `hideLabel`: keeps the label for assistive technology only, for a
    /// switch whose name is shown by a control beside it.
    pub fn hide_label(&self) -> bool {
        self.hide_label.unwrap_or(false)
    }

    pub fn trailing(&self) -> bool {
        self.trailing.unwrap_or(false)
    }

    pub fn disabled(&self) -> bool {
        self.disabled.unwrap_or(false)
    }

    pub fn tooltip(&self) -> &str {
        self.tooltip.as_deref().unwrap_or("")
    }

    /// `description`: a short line under the label that explains the
    /// setting.
    pub fn description(&self) -> &str {
        self.description.as_deref().unwrap_or("")
    }

    /// `icon`: icon before the label, default `null`.
    pub fn icon(&self) -> Option<&[String]> {
        self.icon.as_ref().and_then(|v| v.as_deref())
    }

    pub fn tooltip_position(&self) -> &str {
        self.tooltip_position.as_deref().unwrap_or("bottom-left")
    }

    pub fn tooltip_allow_newlines(&self) -> bool {
        self.tooltip_allow_newlines.unwrap_or(false)
    }

    /// `experimental`: marks a setting that works but hasn't been tested
    /// much yet.
    pub fn experimental(&self) -> bool {
        self.experimental.unwrap_or(false)
    }

    pub fn setting_key(&self) -> &str {
        self.setting_key.as_deref().unwrap_or("")
    }

    /// `syncSettingKeys`: synced setting keys for a switch outside the
    /// settings, which has no `settingKey`; default empty.
    pub fn sync_setting_keys(&self) -> &[String] {
        self.sync_setting_keys.as_deref().unwrap_or(&[])
    }

    /// `performanceImpactKey`: for a switch that is not backed by a
    /// setting, which has no `settingKey`.
    pub fn performance_impact_key(&self) -> &str {
        self.performance_impact_key.as_deref().unwrap_or("")
    }

    /// `isChanged`, default `null`: for a switch whose changes need more
    /// than a store update, such as a restart prompt, it shows the reset
    /// button, which emits `reset` instead.
    pub fn is_changed(&self) -> Option<bool> {
        self.is_changed.unwrap_or(None)
    }

    /// The key registered with the settings row, so the performance badge
    /// sits beside the row's title instead of the switch:
    /// `performanceImpactKey || settingKey`. Registering `None` on
    /// unmount stays with the caller.
    pub fn row_switch_key(&self) -> &str {
        if self.performance_impact_key().is_empty() {
            self.setting_key()
        } else {
            self.performance_impact_key()
        }
    }

    /// The `describedBy` computed value: the description element (when a
    /// description is set) and the settings row's description, joined by
    /// a space, or `None` when neither applies. `id` is the caller's
    /// `useId` value; the description id is `{id}-description`.
    /// `row_description_id` is the injected id's value.
    pub fn described_by(&self, id: &str, row_description_id: Option<&str>) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if !self.description().is_empty() {
            parts.push(format!("{id}-description"));
        }
        if let Some(row_id) = row_description_id.filter(|row_id| !row_id.is_empty()) {
            parts.push(row_id.to_string());
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" "))
        }
    }

    /// The `change` handler decision. The checkbox has already flipped
    /// `current_value`; the emitted value is that flipped value, and a
    /// controlled switch immediately resets its shown value to
    /// `defaultValue` until the caller updates the prop. Returns
    /// `(value_to_emit, shown_value_after)`.
    pub fn change(&self, current_value: bool) -> (bool, bool) {
        if self.controlled() {
            (current_value, self.default_value())
        } else {
            (current_value, current_value)
        }
    }
}

/// The `labelParts` computed value: the label split so the last word
/// stays on one line with the icons after it. A label without spaces,
/// such as a Chinese or Japanese one, stays whole and wraps inside that
/// box when it does not fit. This mirrors the source regex
/// `/^(.*\s)(\S+)$/s`: the start is everything up to and including the
/// last whitespace before the final non-whitespace run, so a label
/// ending in whitespace does not split. JavaScript `\s` and Rust
/// `char::is_whitespace` differ only on a few exotic code points (such
/// as U+FEFF), which labels do not contain.
pub fn label_parts(label: &str) -> (&str, &str) {
    let mut split = None;
    for (index, ch) in label.char_indices() {
        if ch.is_whitespace() {
            let rest = &label[index + ch.len_utf8()..];
            if !rest.is_empty() && !rest.chars().any(char::is_whitespace) {
                split = Some(index + ch.len_utf8());
            }
        }
    }
    match split {
        Some(index) => (&label[..index], &label[index..]),
        None => ("", label),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> FtToggleSwitchProps {
        FtToggleSwitchProps {
            label: "Enable thing".to_string(),
            default_value: None,
            controlled: None,
            indeterminate: None,
            compact: None,
            hide_label: None,
            trailing: None,
            disabled: None,
            tooltip: None,
            description: None,
            icon: None,
            tooltip_position: None,
            tooltip_allow_newlines: None,
            experimental: None,
            setting_key: None,
            sync_setting_keys: None,
            performance_impact_key: None,
            is_changed: None,
        }
    }

    #[test]
    fn prop_defaults() {
        let p = props();
        assert!(!p.default_value());
        assert!(!p.controlled());
        assert!(!p.indeterminate());
        assert!(!p.compact());
        assert!(!p.hide_label());
        assert!(!p.trailing());
        assert!(!p.disabled());
        assert_eq!(p.tooltip(), "");
        assert_eq!(p.description(), "");
        assert_eq!(p.icon(), None);
        assert_eq!(p.tooltip_position(), "bottom-left");
        assert!(!p.tooltip_allow_newlines());
        assert!(!p.experimental());
        assert_eq!(p.setting_key(), "");
        assert!(p.sync_setting_keys().is_empty());
        assert_eq!(p.performance_impact_key(), "");
        assert_eq!(p.is_changed(), None);
    }

    #[test]
    fn row_switch_key_prefers_performance_impact_key() {
        let mut p = props();
        p.setting_key = Some("someSetting".to_string());
        assert_eq!(p.row_switch_key(), "someSetting");
        p.performance_impact_key = Some("impact".to_string());
        assert_eq!(p.row_switch_key(), "impact");
        p.performance_impact_key = Some(String::new());
        assert_eq!(p.row_switch_key(), "someSetting");
    }

    #[test]
    fn described_by_combinations() {
        let mut p = props();
        assert_eq!(p.described_by("v1", None), None);
        assert_eq!(p.described_by("v1", Some("")), None);
        assert_eq!(
            p.described_by("v1", Some("row-desc")),
            Some("row-desc".to_string())
        );
        p.description = Some("Explains it".to_string());
        assert_eq!(
            p.described_by("v1", None),
            Some("v1-description".to_string())
        );
        assert_eq!(
            p.described_by("v1", Some("row-desc")),
            Some("v1-description row-desc".to_string())
        );
    }

    #[test]
    fn change_uncontrolled_keeps_flipped_value() {
        let p = props();
        assert_eq!(p.change(true), (true, true));
        assert_eq!(p.change(false), (false, false));
    }

    #[test]
    fn change_controlled_resets_to_default() {
        let mut p = props();
        p.controlled = Some(true);
        p.default_value = Some(false);
        assert_eq!(p.change(true), (true, false));
        p.default_value = Some(true);
        assert_eq!(p.change(false), (false, true));
    }

    #[test]
    fn label_parts_splits_last_word() {
        assert_eq!(label_parts("Enable thing"), ("Enable ", "thing"));
        assert_eq!(label_parts("One two three"), ("One two ", "three"));
        assert_eq!(label_parts("a  b"), ("a  ", "b"));
        assert_eq!(label_parts("line\nbreak"), ("line\n", "break"));
    }

    #[test]
    fn label_parts_without_split() {
        assert_eq!(label_parts("Single"), ("", "Single"));
        assert_eq!(label_parts(""), ("", ""));
        assert_eq!(label_parts("trailing "), ("", "trailing "));
        assert_eq!(label_parts("   "), ("", "   "));
    }
}
