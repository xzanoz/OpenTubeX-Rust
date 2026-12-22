//! Port of `src/renderer/views/Home/HomeRecommendationOptions.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the icon-button dropdown, radios and
//! toggle switches, translating the label keys, generating the
//! component ID (`useId`), hiding the dropdown and refocusing its
//! button on reset, and applying the emitted updates stay with the
//! caller. There is no JS unit test for this component; the tests
//! below follow the source branches.

pub const TITLE_LABEL_KEY: &str = "Home Page.Recommended for you";
pub const TITLE_VALUE_KEY: &str = "Video.More Options";
pub const DROPDOWN_POSITION_X: &str = "left";
pub const DROPDOWN_CLASS: &str = "recommendationOptionsPopover";
pub const THEME: &str = "base-no-default";

pub const EMITS: [&str; 7] = [
    "update:full",
    "update:exploration",
    "update:hideSaved",
    "update:hideMusic",
    "update:hideSubscribed",
    "reset",
    "disable",
];

/// One discovery radio choice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplorationChoice {
    pub label_key: &'static str,
    pub description_key: &'static str,
    pub icon_name: &'static str,
    pub value: f64,
}

/// The `choices` computed, in source order.
pub const EXPLORATION_CHOICES: [ExplorationChoice; 3] = [
    ExplorationChoice {
        label_key: "Home Page.Familiar",
        description_key: "Home Page.Familiar description",
        icon_name: "house",
        value: 0.0,
    },
    ExplorationChoice {
        label_key: "Home Page.Balanced",
        description_key: "Home Page.Balanced description",
        icon_name: "right-left",
        value: 0.2,
    },
    ExplorationChoice {
        label_key: "Home Page.Explore",
        description_key: "Home Page.Explore description",
        icon_name: "globe",
        value: 0.5,
    },
];

/// One hide-saved radio choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedChoice {
    pub label_key: &'static str,
    pub icon_name: &'static str,
    pub value: &'static str,
}

/// The `savedChoices` computed, in source order.
pub const SAVED_CHOICES: [SavedChoice; 3] = [
    SavedChoice {
        label_key: "Home Page.Hide saved off",
        icon_name: "eye",
        value: "off",
    },
    SavedChoice {
        label_key: "Home Page.Hide saved favorites and Watch Later",
        icon_name: "heart",
        value: "favoritesAndWatchLater",
    },
    SavedChoice {
        label_key: "Home Page.Hide saved all playlists",
        icon_name: "bookmark",
        value: "allPlaylists",
    },
];

/// A discovery radio is checked (and its description paragraph
/// `active`) only on exact equality, as in the source `===`.
/// A `NaN` exploration checks nothing; `-0` matches the `0` choice.
pub fn exploration_checked(exploration: f64, choice_value: f64) -> bool {
    exploration == choice_value
}

/// The choice an exploration value selects, if any.
pub fn exploration_choice(exploration: f64) -> Option<ExplorationChoice> {
    EXPLORATION_CHOICES
        .iter()
        .copied()
        .find(|choice| exploration_checked(exploration, choice.value))
}

/// A hide-saved radio is checked on exact string equality.
pub fn saved_checked(hide_saved: &str, choice_value: &str) -> bool {
    hide_saved == choice_value
}

/// The hide-saved choice a value selects, if any.
pub fn saved_choice(hide_saved: &str) -> Option<SavedChoice> {
    SAVED_CHOICES
        .iter()
        .copied()
        .find(|choice| saved_checked(hide_saved, choice.value))
}

/// JavaScript number-to-string, as the template literal formats a
/// choice value into an element ID.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value == 0.0 {
        "0".to_string()
    } else if value.abs() >= 1e21 || value.abs() < 1e-6 {
        let text = format!("{value:e}");
        match text.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => text,
        }
    } else {
        format!("{value}")
    }
}

/// The discovery heading ID, also the radiogroup's `aria-labelledby`.
pub fn discovery_heading_id(id: &str) -> String {
    format!("{id}-discovery")
}

/// A discovery description paragraph ID, referenced by the radio's
/// `aria-describedby`.
pub fn description_id(id: &str, choice_value: f64) -> String {
    format!("{id}-description-{}", js_number(choice_value))
}

/// The hide-saved heading ID, also its radiogroup's
/// `aria-labelledby`; the radio group name is the same string.
pub fn saved_heading_id(id: &str) -> String {
    format!("{id}-saved")
}

/// The hide-saved description ID, the radiogroup's
/// `aria-describedby`.
pub fn saved_description_id(id: &str) -> String {
    format!("{id}-saved-description")
}

/// The "show in full" toggle description: the locked wording
/// explains the section is the only one on the overview.
pub fn full_description_key(full_locked: bool) -> &'static str {
    if full_locked {
        "Home Page.Show in full on the overview only section description"
    } else {
        "Home Page.Show in full on the overview description"
    }
}

/// The "show in full" toggle is disabled while locked, since the
/// only section always shows in full.
pub fn full_disabled(full_locked: bool) -> bool {
    full_locked
}

/// One toggle switch in the options list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toggle {
    pub label_key: &'static str,
    pub description_key: &'static str,
    pub icon_name: &'static str,
    pub emit: &'static str,
}

/// The three toggles in source order; only the first description
/// depends on `full_locked`.
pub fn toggles(full_locked: bool) -> [Toggle; 3] {
    [
        Toggle {
            label_key: "Home Page.Show in full on the overview",
            description_key: full_description_key(full_locked),
            icon_name: "border-all",
            emit: "update:full",
        },
        Toggle {
            label_key: "Home Page.Hide music",
            description_key: "Home Page.Hide music in recommendations description",
            icon_name: "music",
            emit: "update:hideMusic",
        },
        Toggle {
            label_key: "Home Page.Hide subscribed channels",
            description_key: "Home Page.Hide subscribed channels description",
            icon_name: "subscriptions",
            emit: "update:hideSubscribed",
        },
    ]
}

/// The reset button's steps in source order: hide the dropdown,
/// refocus its button, then emit `reset` for the caller to apply.
pub const RESET_STEPS: [&str; 3] = ["hideDropdown", "focusButton", "emit:reset"];

pub const RESET_LABEL_KEY: &str = "Home Page.Reset recommendations";
pub const RESET_ICON_NAME: &str = "arrow-rotate-left";
pub const DISABLE_LABEL_KEY: &str = "Home Page.Turn off recommendations";
pub const DISABLE_ICON_NAME: &str = "power-off";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exploration_choices_in_order() {
        let values: Vec<f64> = EXPLORATION_CHOICES.iter().map(|c| c.value).collect();
        assert_eq!(values, [0.0, 0.2, 0.5]);
        assert_eq!(EXPLORATION_CHOICES[0].icon_name, "house");
        assert_eq!(EXPLORATION_CHOICES[1].label_key, "Home Page.Balanced");
        assert_eq!(EXPLORATION_CHOICES[2].icon_name, "globe");
    }

    #[test]
    fn exploration_checking_is_exact() {
        assert!(exploration_checked(0.2, 0.2));
        assert!(!exploration_checked(0.2000001, 0.2));
        assert!(!exploration_checked(f64::NAN, 0.0));
        // JS -0 === 0.
        assert!(exploration_checked(-0.0, 0.0));
        assert_eq!(
            exploration_choice(0.5).map(|c| c.label_key),
            Some("Home Page.Explore")
        );
        // An in-between stored value selects no radio.
        assert_eq!(exploration_choice(0.35), None);
        assert_eq!(exploration_choice(f64::NAN), None);
    }

    #[test]
    fn saved_choices_and_checking() {
        assert_eq!(
            saved_choice("favoritesAndWatchLater").map(|c| c.icon_name),
            Some("heart")
        );
        assert_eq!(
            saved_choice("allPlaylists").map(|c| c.icon_name),
            Some("bookmark")
        );
        assert!(saved_checked("off", "off"));
        assert!(!saved_checked("Off", "off"));
        assert_eq!(saved_choice(""), None);
        assert_eq!(saved_choice("favorites"), None);
    }

    #[test]
    fn element_ids_follow_the_component_id() {
        assert_eq!(discovery_heading_id("v1"), "v1-discovery");
        assert_eq!(description_id("v1", 0.0), "v1-description-0");
        assert_eq!(description_id("v1", 0.2), "v1-description-0.2");
        assert_eq!(description_id("v1", 0.5), "v1-description-0.5");
        // JS prints -0 as "0" in a template literal.
        assert_eq!(description_id("v1", -0.0), "v1-description-0");
        assert_eq!(saved_heading_id("v1"), "v1-saved");
        assert_eq!(saved_description_id("v1"), "v1-saved-description");
    }

    #[test]
    fn full_toggle_locking() {
        assert_eq!(
            full_description_key(false),
            "Home Page.Show in full on the overview description"
        );
        assert_eq!(
            full_description_key(true),
            "Home Page.Show in full on the overview only section description"
        );
        assert!(!full_disabled(false));
        assert!(full_disabled(true));
    }

    #[test]
    fn toggles_carry_their_emits() {
        let unlocked = toggles(false);
        assert_eq!(unlocked[0].emit, "update:full");
        assert_eq!(unlocked[1].emit, "update:hideMusic");
        assert_eq!(unlocked[2].emit, "update:hideSubscribed");
        assert_eq!(unlocked[1].icon_name, "music");
        // Locking changes only the first description.
        let locked = toggles(true);
        assert_ne!(locked[0].description_key, unlocked[0].description_key);
        assert_eq!(locked[1], unlocked[1]);
        assert_eq!(locked[2], unlocked[2]);
        for toggle in unlocked {
            assert!(EMITS.contains(&toggle.emit));
        }
    }
}
