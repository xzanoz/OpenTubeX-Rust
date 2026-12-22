//! Port of `src/renderer/views/Home/HomeYouTubeRecommendationOptions.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the icon-button dropdown and toggle
//! switches, translating the label keys, reading the store getters
//! and dispatching the store actions stay with the caller; this
//! module only names them. There is no JS unit test for this
//! component; the tests below follow the source branches.

pub const TITLE_LABEL_KEY: &str = "YouTube Account.Recommendations";
pub const TITLE_VALUE_KEY: &str = "Video.More Options";
pub const DROPDOWN_POSITION_X: &str = "left";
pub const DROPDOWN_CLASS: &str = "recommendationOptionsPopover";
pub const THEME: &str = "base-no-default";

/// The only emit; the other two toggles write straight to the store.
pub const EMITS: [&str; 1] = ["update:full"];

pub const HIDE_MUSIC_GETTER: &str = "getHideMusicInYouTubeRecommendations";
pub const HIDE_SUBSCRIBED_GETTER: &str = "getHideSubscribedInYouTubeRecommendations";
pub const HIDE_MUSIC_ACTION: &str = "updateHideMusicInYouTubeRecommendations";
pub const HIDE_SUBSCRIBED_ACTION: &str = "updateHideSubscribedInYouTubeRecommendations";

/// What changing a toggle does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleAction {
    /// Emits `update:full` for the parent to apply.
    EmitFull,
    /// Dispatches the named store action with the new value.
    Dispatch(&'static str),
}

/// One toggle switch in the options list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toggle {
    pub label_key: &'static str,
    pub description_key: &'static str,
    pub icon_name: &'static str,
    pub action: ToggleAction,
    /// Only the locked "show in full" toggle can be disabled.
    pub disabled: bool,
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

/// The three toggles in source order. Unlike the local
/// recommendations options, hide-music and hide-subscribed here are
/// store-backed, and the hide-music description is the plain one.
pub fn toggles(full_locked: bool) -> [Toggle; 3] {
    [
        Toggle {
            label_key: "Home Page.Show in full on the overview",
            description_key: full_description_key(full_locked),
            icon_name: "border-all",
            action: ToggleAction::EmitFull,
            disabled: full_locked,
        },
        Toggle {
            label_key: "Home Page.Hide music",
            description_key: "Home Page.Hide music description",
            icon_name: "music",
            action: ToggleAction::Dispatch(HIDE_MUSIC_ACTION),
            disabled: false,
        },
        Toggle {
            label_key: "Home Page.Hide subscribed channels",
            description_key: "Home Page.Hide subscribed channels description",
            icon_name: "subscriptions",
            action: ToggleAction::Dispatch(HIDE_SUBSCRIBED_ACTION),
            disabled: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_description_switches_when_locked() {
        assert_eq!(
            full_description_key(false),
            "Home Page.Show in full on the overview description"
        );
        assert_eq!(
            full_description_key(true),
            "Home Page.Show in full on the overview only section description"
        );
    }

    #[test]
    fn toggles_in_source_order_with_actions() {
        let toggles = toggles(false);
        assert_eq!(toggles[0].action, ToggleAction::EmitFull);
        assert_eq!(
            toggles[1].action,
            ToggleAction::Dispatch("updateHideMusicInYouTubeRecommendations")
        );
        assert_eq!(
            toggles[2].action,
            ToggleAction::Dispatch("updateHideSubscribedInYouTubeRecommendations")
        );
        assert_eq!(toggles[0].icon_name, "border-all");
        assert_eq!(toggles[1].icon_name, "music");
        assert_eq!(toggles[2].icon_name, "subscriptions");
        assert_eq!(
            toggles[1].description_key,
            "Home Page.Hide music description"
        );
    }

    #[test]
    fn locking_disables_only_the_full_toggle() {
        let unlocked = toggles(false);
        assert!(unlocked.iter().all(|toggle| !toggle.disabled));
        let locked = toggles(true);
        assert!(locked[0].disabled);
        assert!(!locked[1].disabled);
        assert!(!locked[2].disabled);
        // Locking changes nothing else about the store toggles.
        assert_eq!(locked[1], unlocked[1]);
        assert_eq!(locked[2], unlocked[2]);
        assert_ne!(locked[0].description_key, unlocked[0].description_key);
    }

    #[test]
    fn store_names_pair_getters_with_actions() {
        assert_eq!(HIDE_MUSIC_GETTER, "getHideMusicInYouTubeRecommendations");
        assert_eq!(
            HIDE_SUBSCRIBED_GETTER,
            "getHideSubscribedInYouTubeRecommendations"
        );
        assert_eq!(EMITS, ["update:full"]);
    }
}
