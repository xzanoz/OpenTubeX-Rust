//! Subscription seen-mark settings, ported from
//! `src/subscriptionSeenMarkSettings.js`: the seen marks of subscription
//! feeds that each separate profile keeps for itself. RSS feeds are the
//! same in every profile, so their marks are shared. There is no
//! JavaScript unit test for this module alone (it is exercised through
//! the separate-profile tests), so the tests below cover the source
//! branches.
//!
//! The caller owns the profile and its datastore prefix
//! (`profileDatastorePrefix` in `src/datastores/profileDatastoreNames.js`,
//! which throws on an invalid profile ID): it passes `None` for the
//! shared marks or the prefix of the separate profile whose marks a
//! window shows. The settings themselves and their stored marks stay
//! with the caller.

/// The settings whose seen marks each separate profile keeps for itself.
pub const SCOPED_SEEN_MARK_SETTINGS: [&str; 2] =
    ["subscriptionSeenVideos", "subscriptionSeenPosts"];

/// Which seen marks a setting holds, for a window that shows a data
/// scope: JavaScript's setting name, `null`, or `undefined`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownSeenMarksSetting {
    /// The setting the marks of this scope use.
    Setting(&'static str),
    /// The marks of another scope.
    OtherScope,
    /// Not a seen-marks setting at all.
    NotSeenMarks,
}

/// The ID of the setting that holds a data scope's seen marks: the
/// setting itself for the shared marks (`scope_prefix` is `None`), or
/// the setting scoped to a separate profile by its datastore prefix.
/// The JavaScript does not check that `setting` is a scoped one.
pub fn seen_marks_setting_id(setting: &str, scope_prefix: Option<&str>) -> String {
    match scope_prefix {
        None => setting.to_string(),
        Some(prefix) => format!("{setting}.{prefix}"),
    }
}

/// Which seen marks a setting holds, for a window that shows the scope
/// named by `scope_prefix` (`None` for the shared marks). A non-string
/// setting ID in JavaScript is `NotSeenMarks`; here the caller passes
/// `None` for one.
pub fn shown_seen_marks_setting(
    setting_id: Option<&str>,
    scope_prefix: Option<&str>,
) -> ShownSeenMarksSetting {
    let Some(setting_id) = setting_id else {
        return ShownSeenMarksSetting::NotSeenMarks;
    };
    let Some(setting) = SCOPED_SEEN_MARK_SETTINGS.iter().copied().find(|setting| {
        setting_id == *setting
            || setting_id
                .strip_prefix(setting)
                .is_some_and(|rest| rest.starts_with('.'))
    }) else {
        return ShownSeenMarksSetting::NotSeenMarks;
    };
    if setting_id == seen_marks_setting_id(setting, scope_prefix) {
        ShownSeenMarksSetting::Setting(setting)
    } else {
        ShownSeenMarksSetting::OtherScope
    }
}

/// Whether a setting holds a separate profile's seen marks. A
/// non-string setting ID in JavaScript is `false`; here the caller
/// passes `None` for one.
pub fn is_separate_profile_seen_marks_setting(setting_id: Option<&str>) -> bool {
    shown_seen_marks_setting(setting_id, None) == ShownSeenMarksSetting::OtherScope
}

#[cfg(test)]
mod tests {
    use super::*;

    // The datastore prefix of the profile "separate", as
    // profileDatastorePrefix builds it from the ID's UTF-8 hex.
    const SEPARATE: Option<&str> = Some("profile-7365706172617465");

    #[test]
    fn shared_marks_use_the_setting_itself() {
        assert_eq!(
            seen_marks_setting_id("subscriptionSeenVideos", None),
            "subscriptionSeenVideos"
        );
        assert_eq!(
            seen_marks_setting_id("subscriptionSeenPosts", None),
            "subscriptionSeenPosts"
        );
    }

    #[test]
    fn separate_profile_marks_are_scoped_by_the_prefix() {
        assert_eq!(
            seen_marks_setting_id("subscriptionSeenVideos", SEPARATE),
            "subscriptionSeenVideos.profile-7365706172617465"
        );
    }

    #[test]
    fn shown_setting_of_the_same_scope() {
        assert_eq!(
            shown_seen_marks_setting(Some("subscriptionSeenVideos"), None),
            ShownSeenMarksSetting::Setting("subscriptionSeenVideos")
        );
        assert_eq!(
            shown_seen_marks_setting(
                Some("subscriptionSeenPosts.profile-7365706172617465"),
                SEPARATE
            ),
            ShownSeenMarksSetting::Setting("subscriptionSeenPosts")
        );
    }

    #[test]
    fn shown_setting_of_another_scope() {
        assert_eq!(
            shown_seen_marks_setting(
                Some("subscriptionSeenVideos.profile-7365706172617465"),
                None
            ),
            ShownSeenMarksSetting::OtherScope
        );
        assert_eq!(
            shown_seen_marks_setting(Some("subscriptionSeenVideos"), SEPARATE),
            ShownSeenMarksSetting::OtherScope
        );
        assert_eq!(
            shown_seen_marks_setting(Some("subscriptionSeenVideos."), None),
            ShownSeenMarksSetting::OtherScope
        );
    }

    #[test]
    fn other_settings_are_not_seen_marks() {
        assert_eq!(
            shown_seen_marks_setting(None, None),
            ShownSeenMarksSetting::NotSeenMarks
        );
        assert_eq!(
            shown_seen_marks_setting(Some("subscriptionSeenVideosX"), None),
            ShownSeenMarksSetting::NotSeenMarks
        );
        assert_eq!(
            shown_seen_marks_setting(Some("volume"), None),
            ShownSeenMarksSetting::NotSeenMarks
        );
    }

    #[test]
    fn separate_profile_setting_check() {
        assert!(is_separate_profile_seen_marks_setting(Some(
            "subscriptionSeenPosts.profile-7365706172617465"
        )));
        assert!(!is_separate_profile_seen_marks_setting(Some(
            "subscriptionSeenPosts"
        )));
        assert!(!is_separate_profile_seen_marks_setting(Some("volume")));
        assert!(!is_separate_profile_seen_marks_setting(None));
    }
}
