//! Port of `src/renderer/components/FtAdvancedSettings/FtAdvancedSettings.vue`.
//!
//! Caller boundary: rendering the `<details>` disclosure, translating the
//! summary label, and opening it from settings search stay with the
//! caller. This module keeps the template identity and the open-state
//! icon rotation. There is no JS unit test for this component; tests come
//! from the source branches.

/// Class on the `<details>` element.
pub const ROOT_CLASS: &str = "advancedSettings";
/// Attribute settings search uses to find and open this section.
pub const SEARCH_ATTRIBUTE: &str = "data-settings-advanced";
/// Class on the `<summary>` element.
pub const SUMMARY_CLASS: &str = "advancedSettingsSummary";
/// Class on the slotted content wrapper.
pub const CONTENT_CLASS: &str = "advancedSettingsContent";
/// i18n key of the summary label.
pub const SUMMARY_LABEL_KEY: &str = "Settings.Advanced Options";
/// FontAwesome icon in the summary: `['fas', 'angle-down']`.
pub const SUMMARY_ICON: (&str, &str) = ("fas", "angle-down");
/// The summary icon is decorative (`aria-hidden="true"`).
pub const SUMMARY_ICON_ARIA_HIDDEN: bool = true;

/// Rotation of the summary icon in degrees: the scoped style rotates it
/// 180deg only while the `<details>` element is `[open]`.
pub fn summary_icon_rotation_deg(open: bool) -> u16 {
    if open {
        180
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_section_points_the_icon_down() {
        assert_eq!(summary_icon_rotation_deg(false), 0);
    }

    #[test]
    fn open_section_flips_the_icon() {
        assert_eq!(summary_icon_rotation_deg(true), 180);
    }

    #[test]
    fn template_identity() {
        assert_eq!(ROOT_CLASS, "advancedSettings");
        assert_eq!(SEARCH_ATTRIBUTE, "data-settings-advanced");
        assert_eq!(SUMMARY_LABEL_KEY, "Settings.Advanced Options");
        assert_eq!(SUMMARY_ICON, ("fas", "angle-down"));
    }
}
