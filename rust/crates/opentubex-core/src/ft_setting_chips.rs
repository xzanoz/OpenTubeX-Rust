//! Port of `src/renderer/components/FtSettingChips/FtSettingChips.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the chips, `FtTooltip`,
//! `FtSyncedSettingIndicator`, the DOM checkbox and the `change` emit
//! stay with the caller. `accessible_name` lowercases with Unicode
//! default casing where the source uses `toLocaleLowerCase`, so a
//! locale-specific fold (such as Turkish dotted I) is the caller's to
//! redo if it ever matters. There is no JavaScript unit test for this
//! component; the tests below follow the source branches.

pub const DEFAULT_CHECKED_ICON: &str = "eye-slash";
pub const DEFAULT_UNCHECKED_ICON: &str = "eye";
pub const DEFAULT_LABELLEDBY: &str = "";

/// One chip: a checkbox named after the setting's full label, showing
/// the shorter name of what it hides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingChip<'a> {
    pub setting_key: &'a str,
    /// The setting's full label, read as the chip's name.
    pub label: &'a str,
    /// Shown on the chip.
    pub short_label: &'a str,
    pub value: bool,
    pub disabled: bool,
    pub tooltip: Option<&'a str>,
}

/// The group's `aria-labelledby`: omitted for the empty default.
pub fn aria_labelledby(labelledby: &str) -> Option<&str> {
    if labelledby.is_empty() {
        None
    } else {
        Some(labelledby)
    }
}

/// The chip classes: `settingChip`, plus `checked`/`disabled`.
pub fn chip_classes(item: &SettingChip) -> Vec<&'static str> {
    let mut classes = vec!["settingChip"];
    if item.value {
        classes.push("checked");
    }
    if item.disabled {
        classes.push("disabled");
    }
    classes
}

/// The icon name for the chip's state.
pub fn icon<'a>(item: &SettingChip, checked_icon: &'a str, unchecked_icon: &'a str) -> &'a str {
    if item.value {
        checked_icon
    } else {
        unchecked_icon
    }
}

/// The setting's full label, which Settings search and screen reader
/// users know it by. A chip whose visible text the label doesn't
/// contain, such as Up Next for Hide Recommended Videos, adds that
/// text, so speech input users can name the chip by what they see. The
/// containment check is case-insensitive.
pub fn accessible_name(item: &SettingChip) -> String {
    if item
        .label
        .to_lowercase()
        .contains(&item.short_label.to_lowercase())
    {
        item.label.to_string()
    } else {
        format!("{}: {}", item.label, item.short_label)
    }
}

/// A checkbox change: the store decides the state, so the input is
/// reverted to the chip's current value and the requested value is
/// emitted instead of flipping the chip directly. Returns
/// `(input_checked_after, emitted_value)`.
pub fn change(item: &SettingChip, input_checked: bool) -> (bool, bool) {
    (item.value, input_checked)
}

/// The tooltip renders only when the chip carries one; it stays usable
/// while the chip is disabled, so it can explain why.
pub fn shows_tooltip(item: &SettingChip) -> bool {
    item.tooltip.is_some_and(|tooltip| !tooltip.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip<'a>(label: &'a str, short_label: &'a str) -> SettingChip<'a> {
        SettingChip {
            setting_key: "hideVideoViews",
            label,
            short_label,
            value: false,
            disabled: false,
            tooltip: None,
        }
    }

    #[test]
    fn accessible_name_is_the_full_label_when_it_contains_the_short_one() {
        assert_eq!(
            accessible_name(&chip("Hide Video Views", "Views")),
            "Hide Video Views"
        );
        // Case does not matter for the containment check.
        assert_eq!(
            accessible_name(&chip("Hide Video Views", "views")),
            "Hide Video Views"
        );
        assert_eq!(
            accessible_name(&chip("Hide Video Views", "Hide Video Views")),
            "Hide Video Views"
        );
    }

    #[test]
    fn accessible_name_appends_uncontained_short_label() {
        assert_eq!(
            accessible_name(&chip("Hide Recommended Videos", "Up Next")),
            "Hide Recommended Videos: Up Next"
        );
    }

    #[test]
    fn classes_and_icon_follow_state() {
        let mut item = chip("Hide Video Views", "Views");
        assert_eq!(chip_classes(&item), ["settingChip"]);
        assert_eq!(
            icon(&item, DEFAULT_CHECKED_ICON, DEFAULT_UNCHECKED_ICON),
            "eye"
        );
        item.value = true;
        item.disabled = true;
        assert_eq!(chip_classes(&item), ["settingChip", "checked", "disabled"]);
        assert_eq!(
            icon(&item, DEFAULT_CHECKED_ICON, DEFAULT_UNCHECKED_ICON),
            "eye-slash"
        );
        assert_eq!(icon(&item, "lock", "unlock"), "lock");
    }

    #[test]
    fn change_reverts_the_input_and_emits_the_request() {
        let mut item = chip("Hide Video Views", "Views");
        // Checking an unchecked chip: input snaps back, true is emitted.
        assert_eq!(change(&item, true), (false, true));
        item.value = true;
        assert_eq!(change(&item, false), (true, false));
    }

    #[test]
    fn labelledby_and_tooltip_omit_empties() {
        assert_eq!(aria_labelledby(DEFAULT_LABELLEDBY), None);
        assert_eq!(aria_labelledby("hideHeading"), Some("hideHeading"));
        let mut item = chip("Hide Video Views", "Views");
        assert!(!shows_tooltip(&item));
        item.tooltip = Some("");
        assert!(!shows_tooltip(&item));
        item.tooltip = Some("Locked by the profile");
        assert!(shows_tooltip(&item));
    }
}
