//! Port of the pure section-composition logic in
//! `src/renderer/components/Settings/Privacy/PrivacySection.vue`:
//! which settings sub-sections render, and in what order, inside the
//! `settingsCategory hideFirstSectionTitle` wrapper.
//!
//! Caller boundary: Vue rendering, the sub-section components
//! themselves (`PrivacySettings`, `PasswordSettings`,
//! `AppLockSettings`), and reading `process.env.IS_ANDROID` stay with
//! the caller; this module only decides the section list from the
//! platform flag the caller resolved. There is no JavaScript unit
//! test for this component, so the tests below follow its template.
//! Preserved quirk: `AppLockSettings` is the only conditional
//! section, gated on `v-if="IS_ANDROID"`, and it comes last.

/// The wrapper's classes, in template order:
/// `class="settingsCategory hideFirstSectionTitle"`.
pub const WRAPPER_CLASSES: [&str; 2] = ["settingsCategory", "hideFirstSectionTitle"];

/// One sub-section of the privacy settings category, in render order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacySection {
    PrivacySettings,
    PasswordSettings,
    AppLockSettings,
}

/// The sections that render: privacy and password always, app lock
/// only on Android (`v-if="IS_ANDROID"`).
pub fn sections(is_android: bool) -> Vec<PrivacySection> {
    let mut sections = vec![
        PrivacySection::PrivacySettings,
        PrivacySection::PasswordSettings,
    ];
    if is_android {
        sections.push(PrivacySection::AppLockSettings);
    }
    sections
}

/// How many sections render on the given platform.
pub fn section_count(is_android: bool) -> usize {
    sections(is_android).len()
}

/// Whether a section renders on the given platform.
pub fn is_visible(section: PrivacySection, is_android: bool) -> bool {
    sections(is_android).contains(&section)
}

/// A section's position in the rendered list, or `None` when it does
/// not render on this platform.
pub fn section_index(section: PrivacySection, is_android: bool) -> Option<usize> {
    sections(is_android).iter().position(|s| *s == section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_android_renders_privacy_then_password_only() {
        assert_eq!(
            sections(false),
            vec![
                PrivacySection::PrivacySettings,
                PrivacySection::PasswordSettings
            ]
        );
        assert_eq!(section_count(false), 2);
    }

    #[test]
    fn android_appends_app_lock_last() {
        assert_eq!(
            sections(true),
            vec![
                PrivacySection::PrivacySettings,
                PrivacySection::PasswordSettings,
                PrivacySection::AppLockSettings
            ]
        );
        assert_eq!(section_count(true), 3);
        assert_eq!(
            section_index(PrivacySection::AppLockSettings, true),
            Some(2)
        );
    }

    #[test]
    fn app_lock_is_the_only_conditional_section() {
        assert!(!is_visible(PrivacySection::AppLockSettings, false));
        assert!(is_visible(PrivacySection::AppLockSettings, true));
        for is_android in [false, true] {
            assert!(is_visible(PrivacySection::PrivacySettings, is_android));
            assert!(is_visible(PrivacySection::PasswordSettings, is_android));
            assert_eq!(
                section_index(PrivacySection::PrivacySettings, is_android),
                Some(0)
            );
            assert_eq!(
                section_index(PrivacySection::PasswordSettings, is_android),
                Some(1)
            );
        }
        assert_eq!(section_index(PrivacySection::AppLockSettings, false), None);
    }

    #[test]
    fn wrapper_hides_the_first_section_title() {
        assert_eq!(
            WRAPPER_CLASSES,
            ["settingsCategory", "hideFirstSectionTitle"]
        );
    }
}
