//! Port of `src/renderer/components/FtDataScopeNotice/FtDataScopeNotice.vue`.
//!
//! The `ft_` prefix distinguishes this component from `data_scope.rs`,
//! which ports `src/datastores/handlers/dataScope.js`.
//!
//! Caller boundary: the store stays with the caller. It reads the
//! profile-settings target, the active data scope and the active
//! profile, and passes whether the first two are set plus the profile's
//! name in here; i18n interpolation of the profile name and rendering
//! stay with the caller too. This module keeps the pure decision of
//! whether the notice shows at all, and with which icon and message
//! key. There is no JavaScript unit test for this component, so the
//! tests below follow the branches of the source.

/// The component's props, both defaulting to `false` in the source.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FtDataScopeNoticeProps {
    /// Whether it explains storage usage and deletion instead of
    /// imports and exports.
    pub storage: bool,
    /// Whether it explains that settings changes only apply to the
    /// active profile, which has its own settings.
    pub settings: bool,
}

/// A notice that shows: the icon name from the source's `['fas', name]`,
/// the i18n message key, and the profile name interpolated into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataScopeNotice<'a> {
    pub icon: &'static str,
    pub message_key: &'static str,
    pub profile_name: &'a str,
}

/// Decide the notice. The active profile counts only while it keeps its
/// data, or its settings, separate: in settings mode a set
/// profile-settings target is required, otherwise a set active data
/// scope. `active_profile_name` is `None` when there is no active
/// profile and `Some("")` when it has no name, matching the source's
/// `profile?.name ?? ''`. Settings mode wins over storage mode for the
/// icon and the message, as in the source.
pub fn data_scope_notice(
    props: FtDataScopeNoticeProps,
    has_profile_settings_target: bool,
    has_active_data_scope: bool,
    active_profile_name: Option<&str>,
) -> Option<DataScopeNotice<'_>> {
    let separate = if props.settings {
        has_profile_settings_target
    } else {
        has_active_data_scope
    };
    if !separate {
        return None;
    }
    let profile_name = active_profile_name?;
    let (icon, message_key) = if props.settings {
        ("circle-user", "Profile.Own Settings Notice")
    } else if props.storage {
        ("user-lock", "Profile.Separate Data Storage Notice")
    } else {
        ("user-lock", "Profile.Separate Data Notice")
    };
    Some(DataScopeNotice {
        icon,
        message_key,
        profile_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_default_to_the_data_notice() {
        assert_eq!(
            FtDataScopeNoticeProps::default(),
            FtDataScopeNoticeProps {
                storage: false,
                settings: false
            }
        );
    }

    #[test]
    fn data_notice_shows_only_with_a_separate_scope_and_a_profile() {
        let props = FtDataScopeNoticeProps::default();
        assert_eq!(
            data_scope_notice(props, false, true, Some("Work")),
            Some(DataScopeNotice {
                icon: "user-lock",
                message_key: "Profile.Separate Data Notice",
                profile_name: "Work",
            })
        );
        assert_eq!(data_scope_notice(props, true, false, Some("Work")), None);
        assert_eq!(data_scope_notice(props, false, true, None), None);
    }

    #[test]
    fn storage_notice_explains_storage_instead() {
        let props = FtDataScopeNoticeProps {
            storage: true,
            settings: false,
        };
        let notice = data_scope_notice(props, false, true, Some("")).unwrap();
        assert_eq!(notice.icon, "user-lock");
        assert_eq!(notice.message_key, "Profile.Separate Data Storage Notice");
        assert_eq!(notice.profile_name, "");
    }

    #[test]
    fn settings_notice_needs_a_settings_target_and_wins_over_storage() {
        let props = FtDataScopeNoticeProps {
            storage: true,
            settings: true,
        };
        assert_eq!(
            data_scope_notice(props, true, false, Some("Work")),
            Some(DataScopeNotice {
                icon: "circle-user",
                message_key: "Profile.Own Settings Notice",
                profile_name: "Work",
            })
        );
        // A data scope alone does not show the settings notice.
        assert_eq!(data_scope_notice(props, false, true, Some("Work")), None);
        assert_eq!(data_scope_notice(props, true, true, None), None);
    }
}
