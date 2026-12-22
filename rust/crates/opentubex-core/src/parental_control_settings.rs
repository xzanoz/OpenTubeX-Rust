//! Port of the pure structure of
//! `src/renderer/components/Settings/Focus/ParentalControlSettings.vue`:
//! the parental-control switch rows in display order.
//!
//! Caller boundary: the caller owns Vue, the store and i18n. It renders
//! one switch row per entry, localizes the title keys, and binds each row
//! to the named boolean setting.

/// i18n key of the section title. The title is hidden (`hide-title`); the
/// surrounding settings page already names the section.
pub const SECTION_TITLE_KEY: &str = "Settings.Parental Control Settings.Parental Control Settings";

/// Whether the section title is hidden.
pub const SECTION_HIDE_TITLE: bool = true;

/// Class of the rows container.
pub const ROWS_CLASS: &str = "settingsRows";

/// One switch row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchRow {
    /// Boolean setting the switch binds to.
    pub setting: &'static str,
    /// i18n key of the row title.
    pub title_key: &'static str,
    pub icon: [&'static str; 2],
}

/// The switch rows, in display order.
pub const SWITCH_ROWS: [SwitchRow; 5] = [
    SwitchRow {
        setting: "hideUnsubscribeButton",
        title_key: "Settings.Parental Control Settings.Hide Unsubscribe Button",
        icon: ["fas", "user-minus"],
    },
    SwitchRow {
        setting: "showFamilyFriendlyOnly",
        title_key: "Settings.Parental Control Settings.Show Family Friendly Only",
        icon: ["fas", "shield-halved"],
    },
    SwitchRow {
        setting: "hideSearchBar",
        title_key: "Settings.Parental Control Settings.Hide Search Bar",
        icon: ["fas", "magnifying-glass"],
    },
    SwitchRow {
        setting: "disableChannelLinks",
        title_key: "Settings.Parental Control Settings.Disable Channel Links",
        icon: ["fas", "link-slash"],
    },
    SwitchRow {
        setting: "hideUploader",
        title_key: "Settings.Parental Control Settings.Hide Uploader on Watch page",
        icon: ["fas", "circle-user"],
    },
];

/// The row bound to a setting, if this section has one. Setting names are
/// case-sensitive, as in the original template.
pub fn row_for_setting(setting: &str) -> Option<SwitchRow> {
    SWITCH_ROWS
        .iter()
        .find(|row| row.setting == setting)
        .copied()
}

/// The setting names in display order.
pub fn setting_names() -> [&'static str; 5] {
    SWITCH_ROWS.map(|row| row.setting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_in_display_order() {
        assert_eq!(
            setting_names(),
            [
                "hideUnsubscribeButton",
                "showFamilyFriendlyOnly",
                "hideSearchBar",
                "disableChannelLinks",
                "hideUploader",
            ]
        );
    }

    #[test]
    fn row_lookup_by_setting() {
        let row = row_for_setting("hideSearchBar").unwrap();
        assert_eq!(row.icon, ["fas", "magnifying-glass"]);
        assert_eq!(
            row.title_key,
            "Settings.Parental Control Settings.Hide Search Bar"
        );
    }

    #[test]
    fn unknown_or_mis_cased_setting_has_no_row() {
        assert_eq!(row_for_setting("hideSearchbar"), None);
        assert_eq!(row_for_setting(""), None);
        assert_eq!(row_for_setting("generalAutoplay"), None);
    }

    #[test]
    fn settings_and_title_keys_are_unique() {
        for (index, row) in SWITCH_ROWS.iter().enumerate() {
            for other in &SWITCH_ROWS[index + 1..] {
                assert_ne!(row.setting, other.setting);
                assert_ne!(row.title_key, other.title_key);
            }
        }
    }
}
