//! Port of `src/renderer/composables/useSortMenu.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The caller owns reactivity and selection: it passes the current
//! values, their labels, and the current value whenever they change,
//! and runs its own select callback with the chosen option's value
//! where the source's mobile action carries a `run` closure. Values
//! are strings, as the source's type parameter requires.

/// One option of a sort menu behind an icon button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortMenuOption<'a> {
    /// The label for this value, or `None` when the caller gave fewer
    /// labels than values, as the source's `names[index]` is then
    /// `undefined`.
    pub label: Option<&'a str>,
    pub value: &'a str,
    pub active: bool,
}

/// One phone action-sheet entry for a sort menu option. The caller
/// selects `value` when the entry runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortMenuMobileAction<'a> {
    pub label: Option<&'a str>,
    pub value: &'a str,
    /// The check icon of the active entry, as a Font Awesome
    /// `[style, name]` pair; `None` for the others.
    pub icon: Option<(&'a str, &'a str)>,
    /// Always `"radio"`, as in the source.
    pub action_type: &'a str,
    pub checked: bool,
    /// Always `true`, as in the source.
    pub enabled: bool,
}

/// The options of a sort menu, which phones show beside a search
/// instead of a sort select on its own row. `names` labels each value
/// by index; extra labels are ignored.
pub fn sort_menu_options<'a>(
    values: &[&'a str],
    names: &[&'a str],
    current: &str,
) -> Vec<SortMenuOption<'a>> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| SortMenuOption {
            label: names.get(index).copied(),
            value,
            active: *value == current,
        })
        .collect()
}

/// The phone action-sheet entries for the given options.
pub fn sort_menu_mobile_actions<'a>(
    options: &[SortMenuOption<'a>],
) -> Vec<SortMenuMobileAction<'a>> {
    options
        .iter()
        .map(|option| SortMenuMobileAction {
            label: option.label,
            value: option.value,
            icon: if option.active {
                Some(("fas", "check"))
            } else {
                None
            },
            action_type: "radio",
            checked: option.active,
            enabled: true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_label_each_value_and_mark_the_current_one() {
        let options = sort_menu_options(
            &["newest", "oldest", "popular"],
            &["Newest", "Oldest", "Popular"],
            "oldest",
        );
        assert_eq!(
            options,
            vec![
                SortMenuOption {
                    label: Some("Newest"),
                    value: "newest",
                    active: false
                },
                SortMenuOption {
                    label: Some("Oldest"),
                    value: "oldest",
                    active: true
                },
                SortMenuOption {
                    label: Some("Popular"),
                    value: "popular",
                    active: false
                },
            ]
        );
    }

    #[test]
    fn missing_labels_are_none_and_extra_labels_are_ignored() {
        let options = sort_menu_options(&["a", "b"], &["A"], "a");
        assert_eq!(options[1].label, None);
        let options = sort_menu_options(&["a"], &["A", "extra"], "a");
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].label, Some("A"));
    }

    #[test]
    fn no_values_and_no_current_match() {
        assert!(sort_menu_options(&[], &[], "a").is_empty());
        let options = sort_menu_options(&["a", "b"], &["A", "B"], "missing");
        assert!(options.iter().all(|option| !option.active));
        // Duplicate values both match the current one, as in the source.
        let options = sort_menu_options(&["a", "a"], &["A", "A again"], "a");
        assert!(options.iter().all(|option| option.active));
    }

    #[test]
    fn mobile_actions_check_only_the_active_option() {
        let options = sort_menu_options(&["newest", "oldest"], &["Newest", "Oldest"], "newest");
        let actions = sort_menu_mobile_actions(&options);
        assert_eq!(
            actions,
            vec![
                SortMenuMobileAction {
                    label: Some("Newest"),
                    value: "newest",
                    icon: Some(("fas", "check")),
                    action_type: "radio",
                    checked: true,
                    enabled: true
                },
                SortMenuMobileAction {
                    label: Some("Oldest"),
                    value: "oldest",
                    icon: None,
                    action_type: "radio",
                    checked: false,
                    enabled: true
                },
            ]
        );
        assert!(sort_menu_mobile_actions(&[]).is_empty());
    }
}
