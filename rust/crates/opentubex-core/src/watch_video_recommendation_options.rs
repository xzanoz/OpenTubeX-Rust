//! Port of the pure presentation logic of
//! `src/renderer/components/WatchVideoRecommendations/WatchVideoRecommendationOptions.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below cover the branches of its template and computed choices.
//!
//! The caller owns Vue, localization, the store, and the dropdown:
//! it renders the choices from here and dispatches the returned
//! action names with the chosen value.

/// Translation key of the dropdown title's outer label.
pub const TITLE_LABEL_KEY: &str = "Display Label";
/// Translation key of the title's `label` placeholder.
pub const TITLE_SECTION_KEY: &str = "Up Next";
/// Translation key of the title's `value` placeholder.
pub const TITLE_VALUE_KEY: &str = "Video.More Options";
/// Translation key of the saved-videos heading.
pub const SAVED_HEADING_KEY: &str = "Home Page.Hide saved videos";
/// Translation key of the subscribed-channels toggle label.
pub const HIDE_SUBSCRIBED_KEY: &str = "Home Page.Hide subscribed channels";
/// Translation key of the subscribed-channels toggle description.
pub const HIDE_SUBSCRIBED_DESCRIPTION_KEY: &str = "Home Page.Hide subscribed channels description";
/// Icon of the subscribed-channels toggle.
pub const HIDE_SUBSCRIBED_ICON: [&str; 2] = ["fas", "subscriptions"];

/// Store action dispatched when a saved-videos choice is picked.
pub const HIDE_SAVED_ACTION: &str = "updateHideSavedInUpNext";
/// Store action dispatched when the subscribed toggle changes.
pub const HIDE_SUBSCRIBED_ACTION: &str = "updateHideSubscribedInUpNext";

/// Class of the dropdown button.
pub const BUTTON_CLASS: &str = "recommendationOptions";
/// Dropdown popover class.
pub const DROPDOWN_CLASS: &str = "recommendationOptionsPopover";
/// Dropdown horizontal position.
pub const DROPDOWN_POSITION_X: &str = "left";
/// Dropdown theme.
pub const DROPDOWN_THEME: &str = "base-no-default";
/// Class of the settings column inside the dropdown.
pub const SETTINGS_CLASS: &str = "recommendationSettings";
/// Class of the saved-videos radiogroup.
pub const SAVED_GROUP_CLASS: &str = "recommendationSavedVideos";
/// Class of the saved-videos heading.
pub const HEADING_CLASS: &str = "recommendationSettingHeading";
/// Class of the choices row.
pub const CHOICES_CLASS: &str = "recommendationChoices";
/// Class of one choice label.
pub const CHOICE_CLASS: &str = "recommendationChoice";
/// Class of the toggles column.
pub const TOGGLES_CLASS: &str = "recommendationToggles";

/// One saved-videos choice: label key, icon, and stored value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedChoice {
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub value: &'static str,
}

/// The `savedChoices` computed, in template order.
pub const SAVED_CHOICES: [SavedChoice; 3] = [
    SavedChoice {
        label_key: "Home Page.Hide saved off",
        icon: ["fas", "eye"],
        value: "off",
    },
    SavedChoice {
        label_key: "Home Page.Hide saved favorites and Watch Later",
        icon: ["fas", "heart"],
        value: "favoritesAndWatchLater",
    },
    SavedChoice {
        label_key: "Home Page.Hide saved all playlists",
        icon: ["fas", "bookmark"],
        value: "allPlaylists",
    },
];

/// The radiogroup's `aria-labelledby` and heading `id`, and the
/// radio inputs' `name`: the component's `useId` value with the
/// `-saved` suffix, verbatim, colons and all.
pub fn saved_group_id(id: &str) -> String {
    format!("{id}-saved")
}

/// Which choice is checked: the template compares the stored value
/// with strict equality, so an unknown or differently cased value
/// checks nothing.
pub fn checked_index(hide_saved: &str) -> Option<usize> {
    SAVED_CHOICES
        .iter()
        .position(|choice| choice.value == hide_saved)
}

/// What the caller renders for the current store values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecommendationOptionsPresentation {
    /// Index into [`SAVED_CHOICES`] of the checked radio, if any.
    pub checked: Option<usize>,
    /// The subscribed toggle's value, passed through as its
    /// controlled default.
    pub hide_subscribed: bool,
}

pub fn presentation(hide_saved: &str, hide_subscribed: bool) -> RecommendationOptionsPresentation {
    RecommendationOptionsPresentation {
        checked: checked_index(hide_saved),
        hide_subscribed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_match_the_computed() {
        let values: Vec<&str> = SAVED_CHOICES.iter().map(|c| c.value).collect();
        assert_eq!(values, ["off", "favoritesAndWatchLater", "allPlaylists"]);
        assert_eq!(SAVED_CHOICES[0].icon, ["fas", "eye"]);
        assert_eq!(SAVED_CHOICES[1].icon, ["fas", "heart"]);
        assert_eq!(SAVED_CHOICES[2].icon, ["fas", "bookmark"]);
        assert_eq!(SAVED_CHOICES[0].label_key, "Home Page.Hide saved off");
    }

    #[test]
    fn each_stored_value_checks_its_choice() {
        assert_eq!(checked_index("off"), Some(0));
        assert_eq!(checked_index("favoritesAndWatchLater"), Some(1));
        assert_eq!(checked_index("allPlaylists"), Some(2));
    }

    #[test]
    fn unknown_values_check_nothing() {
        assert_eq!(checked_index(""), None);
        assert_eq!(checked_index("Off"), None);
        assert_eq!(checked_index("all"), None);
        assert_eq!(checked_index(" off"), None);
    }

    #[test]
    fn group_id_appends_the_saved_suffix_verbatim() {
        assert_eq!(saved_group_id(":r0:"), ":r0:-saved");
        assert_eq!(saved_group_id(""), "-saved");
    }

    #[test]
    fn presentation_passes_the_toggle_through() {
        assert_eq!(
            presentation("allPlaylists", true),
            RecommendationOptionsPresentation {
                checked: Some(2),
                hide_subscribed: true,
            }
        );
        assert_eq!(
            presentation("unknown", false),
            RecommendationOptionsPresentation {
                checked: None,
                hide_subscribed: false,
            }
        );
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(HIDE_SAVED_ACTION, "updateHideSavedInUpNext");
        assert_eq!(HIDE_SUBSCRIBED_ACTION, "updateHideSubscribedInUpNext");
        assert_eq!(HIDE_SUBSCRIBED_ICON, ["fas", "subscriptions"]);
        assert_eq!(DROPDOWN_POSITION_X, "left");
        assert_eq!(DROPDOWN_THEME, "base-no-default");
        assert_eq!(TITLE_SECTION_KEY, "Up Next");
    }
}
