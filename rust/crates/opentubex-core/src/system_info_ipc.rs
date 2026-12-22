//! Port of `src/main/systemInfoIpc.js`.
//!
//! Caller boundary: Electron's `systemPreferences`, the hostname, the
//! font list, the Linux distribution probe and the package-manager probe
//! stay with the caller. This module decides the fallbacks applied to
//! their results and which requests are cached or subscribed to.

/// The questions windows can ask about the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemInfoRequest {
    DeviceName,
    PackageManagerUpdate,
    DeviceInfo,
    SystemFonts,
    SystemAccentColor,
}

/// The system accent color, or `None` when reading or normalizing it
/// threw; `normalized` is the caller's `normalizeSystemAccentColor`
/// result, itself `None` for an unusable color.
pub fn system_accent_color(normalized: Option<&str>, threw: bool) -> Option<&str> {
    if threw {
        None
    } else {
        normalized
    }
}

/// Device info for sync device names, diagnostics and update prompts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceInfo<'a> {
    pub platform: &'a str,
    pub architecture: &'a str,
    pub release: &'a str,
}

/// On Linux the distribution's platform and release win when non-empty
/// (JS `||`, so an empty string falls back too), each independently;
/// elsewhere `linux` is `None` and the process values are used.
pub fn device_info<'a>(
    process_platform: &'a str,
    architecture: &'a str,
    process_release: &'a str,
    linux: Option<(&'a str, &'a str)>,
) -> DeviceInfo<'a> {
    let (linux_platform, linux_release) = linux.unwrap_or(("", ""));
    DeviceInfo {
        platform: if linux_platform.is_empty() {
            process_platform
        } else {
            linux_platform
        },
        architecture,
        release: if linux_release.is_empty() {
            process_release
        } else {
            linux_release
        },
    }
}

/// The installed font names: strings only, trimmed, empties dropped,
/// duplicates removed keeping the first occurrence.
pub fn normalize_system_fonts<'a>(fonts: &[Option<&'a str>]) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    for font in fonts.iter().flatten() {
        let name = font.trim();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The package-manager probe runs once and its promise is reused, even
/// while still pending or resolved to no update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManagerProbe {
    Start,
    ReuseCached,
}

pub fn package_manager_probe(has_cached_probe: bool) -> PackageManagerProbe {
    if has_cached_probe {
        PackageManagerProbe::ReuseCached
    } else {
        PackageManagerProbe::Start
    }
}

/// Accent-color changes are republished on every platform, but only
/// macOS needs the extra `AppleColorPreferencesChangedNotification`
/// subscription, removed when the app quits.
pub fn needs_macos_accent_subscription(platform: &str) -> bool {
    platform == "darwin"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_color_is_none_on_error() {
        assert_eq!(system_accent_color(Some("#ff0000"), false), Some("#ff0000"));
        assert_eq!(system_accent_color(Some("#ff0000"), true), None);
        assert_eq!(system_accent_color(None, false), None);
    }

    #[test]
    fn linux_distribution_wins_per_field() {
        assert_eq!(
            device_info("linux", "x64", "6.8", Some(("ubuntu", "24.04"))),
            DeviceInfo {
                platform: "ubuntu",
                architecture: "x64",
                release: "24.04",
            }
        );
        assert_eq!(
            device_info("linux", "arm64", "6.8", Some(("", "24.04"))).platform,
            "linux"
        );
        assert_eq!(
            device_info("linux", "arm64", "6.8", Some(("debian", ""))).release,
            "6.8"
        );
        assert_eq!(
            device_info("darwin", "arm64", "23.0", None),
            DeviceInfo {
                platform: "darwin",
                architecture: "arm64",
                release: "23.0",
            }
        );
    }

    #[test]
    fn fonts_are_trimmed_deduped_and_filtered() {
        assert_eq!(
            normalize_system_fonts(&[
                Some("  Inter "),
                None,
                Some(""),
                Some("   "),
                Some("Inter"),
                Some("Noto Sans"),
                Some(" Noto Sans\t"),
            ]),
            vec!["Inter", "Noto Sans"]
        );
        assert!(normalize_system_fonts(&[]).is_empty());
    }

    #[test]
    fn package_manager_probe_is_cached() {
        assert_eq!(package_manager_probe(false), PackageManagerProbe::Start);
        assert_eq!(
            package_manager_probe(true),
            PackageManagerProbe::ReuseCached
        );
    }

    #[test]
    fn only_macos_gets_the_extra_subscription() {
        assert!(needs_macos_accent_subscription("darwin"));
        assert!(!needs_macos_accent_subscription("linux"));
        assert!(!needs_macos_accent_subscription("win32"));
    }
}
