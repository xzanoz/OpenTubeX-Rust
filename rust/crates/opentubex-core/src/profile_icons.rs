//! Profile icon choices, ported from `src/renderer/helpers/profileIcons.js`.
//!
//! Caller boundary: rendering the icon (or the profile's initial letter)
//! stays with the caller; this module only carries the shared constants.
//! The JavaScript objects `{ type: 'icon', value }` and `{ type: 'initial' }`
//! become the [`ProfileIcon`] variants. No JS parity test exists for this
//! module, so the tests below cover the constants of the source directly.

/// Icon names a profile can pick, in picker order.
pub const PROFILE_ICONS: [&str; 12] = [
    "circle-user",
    "users",
    "headphones",
    "gamepad",
    "film",
    "palette",
    "flask",
    "globe",
    "heart",
    "sun",
    "moon",
    "trophy",
];

/// A profile's icon setting: a named icon, or the profile's initial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileIcon {
    Icon(&'static str),
    Initial,
}

/// Icon a new profile starts with.
pub const DEFAULT_PROFILE_ICON: ProfileIcon = ProfileIcon::Icon("circle-user");

/// The initial-letter alternative to a named icon.
pub const INITIAL_PROFILE_ICON: ProfileIcon = ProfileIcon::Initial;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_match_the_source_list() {
        assert_eq!(
            PROFILE_ICONS,
            [
                "circle-user",
                "users",
                "headphones",
                "gamepad",
                "film",
                "palette",
                "flask",
                "globe",
                "heart",
                "sun",
                "moon",
                "trophy",
            ]
        );
    }

    #[test]
    fn default_icon_is_the_first_choice() {
        assert_eq!(DEFAULT_PROFILE_ICON, ProfileIcon::Icon(PROFILE_ICONS[0]));
        assert_eq!(INITIAL_PROFILE_ICON, ProfileIcon::Initial);
    }
}
