//! Profile menu wording and switching, ported from
//! `src/renderer/helpers/profileSwitching.js`. No JavaScript parity
//! test exists for this module, so the tests below cover the branches
//! of the source directly.
//!
//! Caller boundary: the caller owns the store, the translator `t`,
//! the gamepad state, and the build flags. It reads
//! `getOpenProfileListFirst`, `getTelevision`, and the active profile
//! from the store, passes them in, translates the returned keys
//! (with the gamepad button placeholders where present), and performs
//! the commit and toast a [`ProfileSwitch`] describes. The main
//! profile id is `MAIN_PROFILE_ID` from `src/constants.js`.

/// Id of the all-channels profile, whose name is translated instead
/// of shown as stored.
pub const MAIN_PROFILE_ID: &str = "allChannels";

/// `translateProfileName`: the main profile shows the translated
/// "All Channels" label the caller passes in; every other profile
/// shows its stored name.
pub fn translate_profile_name<'a>(
    profile_id: &str,
    profile_name: &'a str,
    all_channels_label: &'a str,
) -> &'a str {
    if profile_id == MAIN_PROFILE_ID {
        all_channels_label
    } else {
        profile_name
    }
}

/// A profile menu description: the translation key to show, plus the
/// gamepad button placeholders when the key takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileMenuDescription {
    pub key: &'static str,
    /// The `{profiles}` and `{settings}` button labels, in that
    /// order, for the gamepad description only.
    pub gamepad_buttons: Option<(&'static str, &'static str)>,
}

/// The inputs `profileMenuDescription` reads from the store, the
/// gamepad state, and the build flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileMenuInputs {
    /// `store.getters.getOpenProfileListFirst`.
    pub profiles_first: bool,
    /// `gamepadInputLast.value`.
    pub gamepad_input_last: bool,
    /// `process.env.IS_CAPACITOR`.
    pub is_capacitor: bool,
    /// `store.getters.getTelevision`.
    pub television: bool,
    /// The `compact` option, defaulting to false in the source.
    pub compact: bool,
}

/// `profileMenuDescription`, branch for branch: gamepad wording wins
/// over everything, then the profiles-first wording (touch wording
/// only on Capacitor away from a television), then remote wording on
/// a television, then touch or plain wording.
pub fn profile_menu_description(inputs: ProfileMenuInputs) -> ProfileMenuDescription {
    let plain = |key| ProfileMenuDescription {
        key,
        gamepad_buttons: None,
    };
    if inputs.gamepad_input_last {
        return ProfileMenuDescription {
            key: "Tutorial.Profile Menu.Gamepad Description",
            gamepad_buttons: Some(if inputs.profiles_first {
                ("A / ✕", "Y / △")
            } else {
                ("Y / △", "A / ✕")
            }),
        };
    }
    if inputs.profiles_first {
        if inputs.is_capacitor && !inputs.television {
            return plain(if inputs.compact {
                "Settings.General Settings.Open Profile List First.Touch Description"
            } else {
                "Tutorial.Profile Menu.Profile First Touch Description"
            });
        }
        return plain(if inputs.compact {
            "Settings.General Settings.Open Profile List First.Description"
        } else {
            "Tutorial.Profile Menu.Profile First Description"
        });
    }
    if inputs.television {
        return plain("Tutorial.Profile Menu.Remote Description");
    }
    plain(if inputs.is_capacitor {
        "Tutorial.Profile Menu.Touch Description"
    } else {
        "Tutorial.Profile Menu.Description"
    })
}

/// What `switchActiveProfile` does when the profile actually
/// changes: commit `setActiveProfile` with this id, then show the
/// toast. The caller translates `toast_key` with `toast_profile` as
/// its `{profile}` placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSwitch {
    pub set_active_profile_id: String,
    pub toast_key: &'static str,
    pub toast_profile: String,
    /// The toast icon, `['fas', 'user-check']` in the source.
    pub toast_icon: (&'static str, &'static str),
}

/// `switchActiveProfile`: switching to the already active profile
/// does nothing and returns `None` (the source returns `false`);
/// otherwise the caller performs the returned switch (the source
/// returns `true`).
pub fn switch_active_profile(
    active_profile_id: &str,
    profile_id: &str,
    profile_name: &str,
    all_channels_label: &str,
) -> Option<ProfileSwitch> {
    if profile_id == active_profile_id {
        return None;
    }
    Some(ProfileSwitch {
        set_active_profile_id: profile_id.to_string(),
        toast_key: "Profile.{profile} is now the active profile",
        toast_profile: translate_profile_name(profile_id, profile_name, all_channels_label)
            .to_string(),
        toast_icon: ("fas", "user-check"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> ProfileMenuInputs {
        ProfileMenuInputs {
            profiles_first: false,
            gamepad_input_last: false,
            is_capacitor: false,
            television: false,
            compact: false,
        }
    }

    #[test]
    fn only_the_main_profile_name_is_translated() {
        assert_eq!(
            translate_profile_name(MAIN_PROFILE_ID, "Stored", "All Channels"),
            "All Channels"
        );
        assert_eq!(
            translate_profile_name("some-id", "Stored", "All Channels"),
            "Stored"
        );
    }

    #[test]
    fn gamepad_wording_swaps_buttons_with_the_order() {
        let mut i = inputs();
        i.gamepad_input_last = true;
        // Gamepad wording wins even on a Capacitor television.
        i.is_capacitor = true;
        i.television = true;
        assert_eq!(
            profile_menu_description(i),
            ProfileMenuDescription {
                key: "Tutorial.Profile Menu.Gamepad Description",
                gamepad_buttons: Some(("Y / △", "A / ✕")),
            }
        );
        i.profiles_first = true;
        assert_eq!(
            profile_menu_description(i).gamepad_buttons,
            Some(("A / ✕", "Y / △"))
        );
    }

    #[test]
    fn profiles_first_wording_depends_on_touch_and_compact() {
        let mut i = inputs();
        i.profiles_first = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Profile First Description"
        );
        i.compact = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Settings.General Settings.Open Profile List First.Description"
        );
        i.is_capacitor = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Settings.General Settings.Open Profile List First.Touch Description"
        );
        i.compact = false;
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Profile First Touch Description"
        );
        // A Capacitor television falls back to the plain wording.
        i.television = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Profile First Description"
        );
    }

    #[test]
    fn settings_first_wording_depends_on_television_and_touch() {
        let mut i = inputs();
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Description"
        );
        i.is_capacitor = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Touch Description"
        );
        i.television = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Remote Description"
        );
        // Compact only matters in the profiles-first branches.
        i.television = false;
        i.is_capacitor = false;
        i.compact = true;
        assert_eq!(
            profile_menu_description(i).key,
            "Tutorial.Profile Menu.Description"
        );
    }

    #[test]
    fn switching_to_the_active_profile_does_nothing() {
        assert_eq!(
            switch_active_profile("some-id", "some-id", "Stored", "All Channels"),
            None
        );
        assert_eq!(
            switch_active_profile(MAIN_PROFILE_ID, MAIN_PROFILE_ID, "Stored", "All Channels"),
            None
        );
    }

    #[test]
    fn switching_describes_the_commit_and_toast() {
        assert_eq!(
            switch_active_profile("other-id", "some-id", "Stored", "All Channels"),
            Some(ProfileSwitch {
                set_active_profile_id: "some-id".to_string(),
                toast_key: "Profile.{profile} is now the active profile",
                toast_profile: "Stored".to_string(),
                toast_icon: ("fas", "user-check"),
            })
        );
        // The main profile's toast uses the translated name.
        let switch =
            switch_active_profile("some-id", MAIN_PROFILE_ID, "Stored", "All Channels").unwrap();
        assert_eq!(switch.toast_profile, "All Channels");
    }
}
