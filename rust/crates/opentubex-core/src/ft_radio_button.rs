//! Port of the pure logic in
//! `src/renderer/components/FtRadioButton/FtRadioButton.vue`.
//!
//! Caller boundary: generating the unique id (`useId`), rendering the
//! inputs and labels, and owning the `modelValue` binding stay with
//! the caller. There is no JavaScript unit test for this component;
//! the tests below follow the source branches.

/// Classes on the wrapper element.
pub const WRAPPER_CLASSES: [&str; 2] = ["pure-radiobutton", "filter"];
/// Class on the title heading.
pub const TITLE_CLASS: &str = "radioTitle";
/// Class on each radio input.
pub const INPUT_CLASS: &str = "radio";
/// Type of each input.
pub const INPUT_TYPE: &str = "radio";
/// Default of the `disabled` prop.
pub const DEFAULT_DISABLED: bool = false;

/// One rendered radio option: a label paired with the value at the
/// same index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadioOption<'a> {
    /// Visible label text.
    pub label: &'a str,
    /// The input's value, also its list key. `None` when `values` has
    /// no entry at this label's index, where JavaScript reads
    /// `undefined`.
    pub value: Option<&'a str>,
    /// The input's id, `id + values[index]`, which the label's `for`
    /// repeats. A missing value stringifies to `"undefined"`, exactly
    /// as the JavaScript concatenation does.
    pub input_id: String,
    /// Whether this option is the model's current value, so the radio
    /// renders checked. A missing value never matches the string
    /// model.
    pub checked: bool,
    /// Whether the input is disabled; the prop applies to every input.
    pub disabled: bool,
}

/// The options in render order: one per label, paired with the value
/// at the same index. Values beyond the last label render nothing.
/// All inputs share `id` as their group name.
pub fn radio_options<'a>(
    id: &str,
    labels: &[&'a str],
    values: &[&'a str],
    model_value: &str,
    disabled: bool,
) -> Vec<RadioOption<'a>> {
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let value = values.get(index).copied();
            RadioOption {
                label,
                value,
                input_id: format!("{id}{}", value.unwrap_or("undefined")),
                checked: value == Some(model_value),
                disabled,
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants, clippy::bool_assert_comparison)]
mod tests {
    use super::*;

    #[test]
    fn labels_pair_with_values_by_index() {
        let options = radio_options(
            "r1",
            &["All", "Members"],
            &["all", "members"],
            "members",
            false,
        );
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].label, "All");
        assert_eq!(options[0].value, Some("all"));
        assert_eq!(options[0].input_id, "r1all");
        assert!(!options[0].checked);
        assert_eq!(options[1].input_id, "r1members");
        assert!(options[1].checked);
        assert!(!options[0].disabled);
    }

    #[test]
    fn missing_value_stringifies_like_javascript() {
        let options = radio_options("r1", &["All", "Members"], &["all"], "undefined", false);
        assert_eq!(options[1].value, None);
        assert_eq!(options[1].input_id, "r1undefined");
        // The model is a string, so it never equals undefined.
        assert!(!options[1].checked);
    }

    #[test]
    fn extra_values_and_empty_labels_render_nothing_extra() {
        let options = radio_options("r1", &["All"], &["all", "members"], "all", false);
        assert_eq!(options.len(), 1);
        assert!(radio_options("r1", &[], &["all"], "all", false).is_empty());
        assert!(radio_options("r1", &[], &[], "", false).is_empty());
    }

    #[test]
    fn disabled_applies_to_every_input() {
        let options = radio_options("r1", &["All", "Members"], &["all", "members"], "", true);
        assert!(options.iter().all(|option| option.disabled));
        assert_eq!(!DEFAULT_DISABLED, true);
    }

    #[test]
    fn no_match_and_empty_value_edge_cases() {
        let options = radio_options("", &["Blank", "All"], &["", "all"], "", false);
        assert_eq!(options[0].input_id, "");
        assert!(options[0].checked);
        assert!(!options[1].checked);
        let unmatched = radio_options("r1", &["All"], &["all"], "other", false);
        assert!(!unmatched[0].checked);
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(WRAPPER_CLASSES, ["pure-radiobutton", "filter"]);
        assert_eq!(TITLE_CLASS, "radioTitle");
        assert_eq!(INPUT_CLASS, "radio");
        assert_eq!(INPUT_TYPE, "radio");
    }
}
