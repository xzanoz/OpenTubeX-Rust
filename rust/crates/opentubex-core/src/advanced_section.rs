//! Port of the pure decisions in
//! `src/renderer/components/Settings/Advanced/AdvancedSection.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering, the build-time `IS_ELECTRON` and
//! `IS_ANDROID` flags, and `supportsYtDlp` stay with the caller, which
//! passes their verdicts in.

/// Class on the section's wrapper.
pub const WRAPPER_CLASS: &str = "settingsCategory";
/// Class on the panel joining the category's grid.
pub const PANEL_CLASS: &str = "advancedPanel";
/// The tabs the section accepts.
pub const VALID_TABS: [&str; 3] = ["providers", "external", "troubleshooting"];
/// The tab shown when none is given.
pub const DEFAULT_TAB: &str = "providers";

/// Whether a tab value passes the prop validator. As in Vue, an
/// invalid value only warns; the section choice below still falls
/// through to troubleshooting.
pub fn is_valid_tab(tab: &str) -> bool {
    VALID_TABS.contains(&tab)
}

/// One settings block of the advanced section, in render order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvancedSettings {
    AlternativeProviders,
    Proxy,
    YtDlpStreaming,
    ExternalPlayer,
    ExternalSoftware,
    Experimental,
    Diagnostics,
}

/// The settings blocks shown for `active_tab`, in order. Proxy needs
/// Electron or Android, yt-dlp streaming needs yt-dlp support, the
/// external player is Electron-only, external software needs Electron
/// or Android with yt-dlp, and experimental settings are
/// Electron-only while diagnostics always show.
pub fn advanced_sections(
    active_tab: &str,
    using_electron: bool,
    is_android: bool,
    supports_yt_dlp: bool,
) -> Vec<AdvancedSettings> {
    let mut sections = Vec::new();
    match active_tab {
        "providers" => {
            sections.push(AdvancedSettings::AlternativeProviders);
            if using_electron || is_android {
                sections.push(AdvancedSettings::Proxy);
            }
            if supports_yt_dlp {
                sections.push(AdvancedSettings::YtDlpStreaming);
            }
        }
        "external" => {
            if using_electron {
                sections.push(AdvancedSettings::ExternalPlayer);
            }
            if using_electron || (is_android && supports_yt_dlp) {
                sections.push(AdvancedSettings::ExternalSoftware);
            }
        }
        _ => {
            if using_electron {
                sections.push(AdvancedSettings::Experimental);
            }
            sections.push(AdvancedSettings::Diagnostics);
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use AdvancedSettings::*;

    #[test]
    fn valid_tabs_are_the_three_advanced_tabs() {
        for tab in VALID_TABS {
            assert!(is_valid_tab(tab));
        }
        assert!(!is_valid_tab(""));
        assert!(!is_valid_tab("sync"));
        assert_eq!(DEFAULT_TAB, "providers");
    }

    #[test]
    fn providers_tab_gates_proxy_and_streaming() {
        assert_eq!(
            advanced_sections("providers", true, false, true),
            [AlternativeProviders, Proxy, YtDlpStreaming]
        );
        assert_eq!(
            advanced_sections("providers", false, true, false),
            [AlternativeProviders, Proxy]
        );
        assert_eq!(
            advanced_sections("providers", false, false, true),
            [AlternativeProviders, YtDlpStreaming]
        );
        assert_eq!(
            advanced_sections("providers", false, false, false),
            [AlternativeProviders]
        );
    }

    #[test]
    fn external_tab_gates_player_and_software() {
        assert_eq!(
            advanced_sections("external", true, false, false),
            [ExternalPlayer, ExternalSoftware]
        );
        assert_eq!(
            advanced_sections("external", false, true, true),
            [ExternalSoftware]
        );
        // Android without yt-dlp, and the plain web build, show none.
        assert!(advanced_sections("external", false, true, false).is_empty());
        assert!(advanced_sections("external", false, false, true).is_empty());
    }

    #[test]
    fn troubleshooting_always_shows_diagnostics() {
        assert_eq!(
            advanced_sections("troubleshooting", true, false, false),
            [Experimental, Diagnostics]
        );
        assert_eq!(
            advanced_sections("troubleshooting", false, true, true),
            [Diagnostics]
        );
        // An invalid tab falls through to troubleshooting, as in the
        // source.
        assert_eq!(
            advanced_sections("bogus", false, false, false),
            [Diagnostics]
        );
    }
}
