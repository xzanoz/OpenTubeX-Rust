//! Port of `src/renderer/components/FtCheckboxList/FtCheckboxList.vue`.
//!
//! Caller boundary: rendering the inputs and labels, `useId`, the tooltip
//! and synced-setting-indicator components, and emitting `reset` stay with
//! the caller; it passes its `useId` value in for the input ids. This
//! module keeps the pure logic: prop defaults, which title and tooltips
//! show, each option's checked/disabled/indeterminate state, and toggling
//! the model value. There is no JavaScript unit test for this component,
//! so the tests below follow the branches of the source.

/// The component's props, with the source defaults as `Default`: empty
/// title, tooltip and setting key, no disabled, locked or indeterminate
/// values, no per-value tooltips, no synced setting keys, and
/// `is_changed` unset (`null` in the source). `labels` and `values` are
/// the parallel arrays the source indexes together.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FtCheckboxListProps {
    pub title: String,
    pub labels: Vec<String>,
    pub values: Vec<String>,
    pub disabled: bool,
    pub disabled_values: Vec<String>,
    /// Options that keep their state but can't be changed, such as the
    /// last one a list needs.
    pub locked_values: Vec<String>,
    pub indeterminate_values: Vec<String>,
    /// Explains the whole list, shown beside its title.
    pub tooltip: String,
    /// Per-value tooltips, keyed by option value.
    pub tooltips: Vec<(String, String)>,
    pub setting_key: String,
    /// Synced setting keys for a list whose options are separate
    /// settings, which has no `setting_key`.
    pub sync_setting_keys: Vec<String>,
    pub is_changed: Option<bool>,
}

/// One rendered option: its label and value plus the state its input
/// carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckboxOption<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub checked: bool,
    pub disabled: bool,
    pub indeterminate: bool,
    pub tooltip: Option<&'a str>,
}

impl FtCheckboxListProps {
    /// The title heading renders only for a non-empty title.
    pub fn show_title(&self) -> bool {
        !self.title.is_empty()
    }

    /// The title tooltip sits inside the heading, so it needs both a
    /// title and a non-empty tooltip.
    pub fn show_title_tooltip(&self) -> bool {
        self.show_title() && !self.tooltip.is_empty()
    }

    /// Whether the whole list or this value is disabled. Locked values
    /// are not disabled by this test; they only disable their input.
    pub fn is_disabled(&self, value: &str) -> bool {
        self.disabled || self.disabled_values.iter().any(|v| v == value)
    }

    /// A disabled option always renders unchecked, even if it is still
    /// stored in the model. A locked option keeps its checked state.
    pub fn is_checked(&self, value: &str, model: &[String]) -> bool {
        !self.is_disabled(value) && model.iter().any(|v| v == value)
    }

    /// The input's `disabled` attribute: disabled, or locked.
    pub fn input_disabled(&self, value: &str) -> bool {
        self.is_disabled(value) || self.locked_values.iter().any(|v| v == value)
    }

    /// The input's `indeterminate` attribute: indeterminate values show
    /// it unless disabled; being locked does not suppress it.
    pub fn is_indeterminate(&self, value: &str) -> bool {
        !self.is_disabled(value) && self.indeterminate_values.iter().any(|v| v == value)
    }

    /// The tooltip beside an option's label, when one is set and
    /// non-empty (the source tests it for truthiness).
    pub fn tooltip_for(&self, value: &str) -> Option<&str> {
        self.tooltips
            .iter()
            .find(|(key, _)| key == value)
            .map(|(_, tooltip)| tooltip.as_str())
            .filter(|tooltip| !tooltip.is_empty())
    }

    /// The options in label order, pairing each label with the value at
    /// the same index, as the source's `v-for` does.
    pub fn options<'a>(&'a self, model: &[String]) -> Vec<CheckboxOption<'a>> {
        self.labels
            .iter()
            .zip(&self.values)
            .map(|(label, value)| CheckboxOption {
                label,
                value,
                checked: self.is_checked(value, model),
                disabled: self.input_disabled(value),
                indeterminate: self.is_indeterminate(value),
                tooltip: self.tooltip_for(value),
            })
            .collect()
    }
}

/// The input id for an option: the caller's `useId` value with the
/// option value appended, which is also the label's `for`.
pub fn input_id(id: &str, value: &str) -> String {
    format!("{id}{value}")
}

/// Toggling an option: the source rebuilds the model through a `Set`, so
/// duplicates already in the model collapse to their first occurrence,
/// checking appends a value that is not there yet, and unchecking
/// removes it.
pub fn toggle(model: &[String], value: &str, checked: bool) -> Vec<String> {
    let mut next: Vec<String> = Vec::new();
    for existing in model {
        if !next.contains(existing) {
            next.push(existing.clone());
        }
    }
    if checked {
        if !next.iter().any(|v| v == value) {
            next.push(value.to_string());
        }
    } else {
        next.retain(|v| v != value);
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    fn props() -> FtCheckboxListProps {
        FtCheckboxListProps {
            title: "Filters".to_string(),
            labels: strings(&["Videos", "Channels", "Playlists"]),
            values: strings(&["videos", "channels", "playlists"]),
            ..Default::default()
        }
    }

    #[test]
    fn defaults_are_empty_and_unset() {
        let props = FtCheckboxListProps::default();
        assert_eq!(props.title, "");
        assert!(!props.disabled);
        assert!(props.disabled_values.is_empty());
        assert!(props.locked_values.is_empty());
        assert!(props.indeterminate_values.is_empty());
        assert_eq!(props.tooltip, "");
        assert!(props.tooltips.is_empty());
        assert_eq!(props.setting_key, "");
        assert!(props.sync_setting_keys.is_empty());
        assert_eq!(props.is_changed, None);
    }

    #[test]
    fn title_and_its_tooltip_need_non_empty_text() {
        let mut props = props();
        assert!(props.show_title());
        assert!(!props.show_title_tooltip());
        props.tooltip = "Explains".to_string();
        assert!(props.show_title_tooltip());
        props.title = String::new();
        assert!(!props.show_title());
        assert!(!props.show_title_tooltip());
    }

    #[test]
    fn checked_needs_the_model_and_an_enabled_option() {
        let mut props = props();
        let model = strings(&["videos", "channels"]);
        assert!(props.is_checked("videos", &model));
        assert!(!props.is_checked("playlists", &model));
        props.disabled_values = strings(&["channels"]);
        assert!(!props.is_checked("channels", &model));
        props.disabled = true;
        assert!(!props.is_checked("videos", &model));
    }

    #[test]
    fn locked_options_keep_their_state_but_disable_the_input() {
        let mut props = props();
        props.locked_values = strings(&["videos"]);
        props.indeterminate_values = strings(&["videos", "channels"]);
        let model = strings(&["videos"]);
        assert!(!props.is_disabled("videos"));
        assert!(props.is_checked("videos", &model));
        assert!(props.input_disabled("videos"));
        assert!(props.is_indeterminate("videos"));
        assert!(props.is_indeterminate("channels"));
        props.disabled_values = strings(&["channels"]);
        assert!(!props.is_indeterminate("channels"));
        assert!(props.input_disabled("channels"));
        assert!(!props.input_disabled("playlists"));
    }

    #[test]
    fn options_pair_labels_with_values_and_carry_tooltips() {
        let mut props = props();
        props.tooltips = vec![
            ("videos".to_string(), "Only videos".to_string()),
            ("channels".to_string(), String::new()),
        ];
        let options = props.options(&strings(&["channels"]));
        assert_eq!(options.len(), 3);
        assert_eq!(options[0].label, "Videos");
        assert_eq!(options[0].value, "videos");
        assert!(!options[0].checked);
        assert_eq!(options[0].tooltip, Some("Only videos"));
        assert!(options[1].checked);
        assert_eq!(options[1].tooltip, None);
        assert_eq!(options[2].tooltip, None);
        assert_eq!(input_id(":r0:", "videos"), ":r0:videos");
    }

    #[test]
    fn toggle_adds_removes_and_deduplicates_like_a_set() {
        let model = strings(&["videos", "videos", "channels"]);
        assert_eq!(
            toggle(&model, "playlists", true),
            strings(&["videos", "channels", "playlists"])
        );
        assert_eq!(
            toggle(&model, "videos", true),
            strings(&["videos", "channels"])
        );
        assert_eq!(toggle(&model, "videos", false), strings(&["channels"]));
        assert_eq!(
            toggle(&model, "playlists", false),
            strings(&["videos", "channels"])
        );
    }
}
