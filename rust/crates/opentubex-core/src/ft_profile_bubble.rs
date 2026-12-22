//! Port of `src/renderer/components/FtProfileBubble/FtProfileBubble.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtProfileIcon`/`FtIcon`, `useId`, the
//! i18n lookup and `getFirstCharacter` (already ported in `strings`)
//! stay with the caller; it passes the translated "All Channels" label
//! and the first character of the displayed name in. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

pub const SEPARATE_PROFILE_ICON: [&str; 2] = ["fas", "user-lock"];
pub const OWN_SETTINGS_ICON: [&str; 2] = ["fas", "circle-user"];

/// `translatedProfileName`: the main profile is labelled with the
/// translated "All Channels" instead of its own name.
pub fn displayed_name<'a>(
    profile_name: &'a str,
    is_main_profile: bool,
    all_channels_label: &'a str,
) -> &'a str {
    if is_main_profile {
        all_channels_label
    } else {
        profile_name
    }
}

/// `profileInitial`: the first character of the displayed name, but only
/// when the profile has a name at all; an empty name means no fallback
/// initial even for the main profile, whose displayed name is non-empty.
/// `first_character` is `getFirstCharacter(displayed_name, locale)` from
/// the caller.
pub fn profile_initial<'a>(profile_name: &str, first_character: &'a str) -> &'a str {
    if profile_name.is_empty() {
        ""
    } else {
        first_character
    }
}

/// The `profile` object handed to `FtProfileIcon`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileIconProps<'a, T> {
    pub bg_color: &'a str,
    pub text_color: &'a str,
    pub icon: Option<T>,
}

pub fn profile_icon_props<'a, T>(
    background_color: &'a str,
    text_color: &'a str,
    icon: Option<T>,
) -> ProfileIconProps<'a, T> {
    ProfileIconProps {
        bg_color: background_color,
        text_color,
        icon,
    }
}

/// The badges next to the name, in template order: separate-profile
/// first, then own-settings; each only when its flag is set.
pub fn badges(is_separate: bool, has_own_settings: bool) -> Vec<[&'static str; 2]> {
    let mut badges = Vec::new();
    if is_separate {
        badges.push(SEPARATE_PROFILE_ICON);
    }
    if has_own_settings {
        badges.push(OWN_SETTINGS_ICON);
    }
    badges
}

/// `@keydown.space.enter.prevent="click"`: Space and Enter activate the
/// bubble like a click (with `preventDefault`); other keys do nothing.
pub fn key_activates(key: &str) -> bool {
    key == " " || key == "Enter"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_profile_shows_all_channels_label() {
        assert_eq!(displayed_name("Main", true, "All Channels"), "All Channels");
        assert_eq!(displayed_name("Kids", false, "All Channels"), "Kids");
        assert_eq!(displayed_name("", false, "All Channels"), "");
    }

    #[test]
    fn initial_needs_a_profile_name() {
        assert_eq!(profile_initial("Kids", "K"), "K");
        // Main profile: initial comes from "All Channels", not "Main".
        assert_eq!(profile_initial("Main", "A"), "A");
        assert_eq!(profile_initial("", "A"), "");
    }

    #[test]
    fn icon_props_pass_through() {
        let props = profile_icon_props("#fff", "#000", Some("icon"));
        assert_eq!(props.bg_color, "#fff");
        assert_eq!(props.text_color, "#000");
        assert_eq!(props.icon, Some("icon"));
        assert_eq!(profile_icon_props::<&str>("#fff", "#000", None).icon, None);
    }

    #[test]
    fn badges_follow_flags_in_order() {
        assert!(badges(false, false).is_empty());
        assert_eq!(badges(true, false), [SEPARATE_PROFILE_ICON]);
        assert_eq!(badges(false, true), [OWN_SETTINGS_ICON]);
        assert_eq!(
            badges(true, true),
            [SEPARATE_PROFILE_ICON, OWN_SETTINGS_ICON]
        );
    }

    #[test]
    fn space_and_enter_activate() {
        assert!(key_activates(" "));
        assert!(key_activates("Enter"));
        assert!(!key_activates("a"));
        assert!(!key_activates("Tab"));
    }
}
