//! The electron-builder configuration, ported from
//! `_scripts/build/ebuilder.config.mjs`.
//!
//! The package details, the changelog directory from the environment and
//! the Linux package scripts arrive from the caller, as do the `afterPack`
//! hooks it runs in order. The unit tests mirror the packaging case in
//! `tests/unit/chromecast.test.mjs`, which checks that macOS declares every
//! Bonjour service the Cast helper browses.

/// What the caller supplies: `package.json` fields, the
/// `PACKAGE_CHANGELOG_DIR` environment variable, and the Linux package
/// scripts `build.mjs` writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EbuilderInput {
    pub package_name: String,
    pub product_name: String,
    pub description: String,
    pub package_changelog_dir: Option<String>,
    pub rpm_after_install: String,
    pub deb_after_install: String,
    pub deb_after_remove: String,
}

/// One DMG window content entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmgContent {
    pub path: Option<&'static str>,
    pub content_type: &'static str,
    pub x: u32,
    pub y: u32,
}

/// The electron-builder configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EbuilderConfig {
    pub app_id: String,
    pub copyright: &'static str,
    pub asar_unpack: Vec<&'static str>,
    pub product_name: String,
    pub output_directory: &'static str,
    pub protocol_name: &'static str,
    pub protocol_schemes: Vec<&'static str>,
    pub files: Vec<&'static str>,
    /// `beforeBuild` resolves to this: as Rspack bundles every dependency,
    /// returning `false` skips electron-builder's dependency scan.
    pub before_build: bool,
    /// The `afterPack` hooks, in order, for the caller to run.
    pub after_pack: Vec<&'static str>,
    pub dmg_contents: Vec<DmgContent>,
    pub dmg_window_height: u32,
    pub dmg_window_width: u32,
    pub linux_category: &'static str,
    pub linux_synopsis: String,
    pub linux_icon: &'static str,
    pub linux_targets: Vec<&'static str>,
    pub rpm_after_install: String,
    pub rpm_depends: Vec<&'static str>,
    pub rpm_fpm: Vec<String>,
    pub deb_package_category: &'static str,
    pub deb_after_install: String,
    pub deb_after_remove: String,
    pub deb_depends: Vec<&'static str>,
    pub deb_fpm: Option<Vec<String>>,
    pub appimage_toolset: &'static str,
    pub mac_category: &'static str,
    pub mac_icon: &'static str,
    pub mac_targets: Vec<&'static str>,
    pub mac_type: &'static str,
    pub mac_local_network_usage_description: &'static str,
    pub mac_bonjour_services: Vec<&'static str>,
    pub mac_url_types: Vec<&'static str>,
    pub mac_url_schemes: Vec<&'static str>,
    /// The default usage descriptions Electron sets in the Info.plist that
    /// are cleared by setting them to `undefined`.
    pub mac_cleared_usage_descriptions: Vec<&'static str>,
    /// Ad-hoc signing: without signing macOS says the application is
    /// damaged, with it the launch is only refused by default.
    pub mac_identity: &'static str,
    pub win_icon: &'static str,
    pub win_targets: Vec<&'static str>,
    pub nsis_allow_to_change_installation_directory: bool,
    pub nsis_one_click: bool,
    pub nsis_create_desktop_shortcut: bool,
    pub nsis_include: &'static str,
}

pub fn ebuilder_config(input: &EbuilderInput) -> EbuilderConfig {
    // Release builds write the deb and rpm changelogs here with
    // storeReleaseNotes.mjs.
    let changelogs = input
        .package_changelog_dir
        .as_deref()
        .filter(|dir| !dir.is_empty());
    let mut rpm_fpm = vec!["--rpm-rpmbuild-define=_build_id_links none".to_string()];
    // rpm 6 writes v6 packages by default, which EL9 and EL10 cannot unpack.
    rpm_fpm.push("--rpm-rpmbuild-define=_rpmformat 4".to_string());
    if let Some(dir) = changelogs {
        rpm_fpm.push("--rpm-changelog".to_string());
        rpm_fpm.push(format!("{dir}/rpm"));
    }
    EbuilderConfig {
        app_id: format!("io.opentubex.{}", input.package_name),
        copyright: "Copyleft © 2020-2026",
        asar_unpack: vec![
            "dist/windows_share.node",
            "dist/macos_native.node",
            "dist/opentubex-cast",
            "dist/opentubex-cast.exe",
        ],
        product_name: input.product_name.clone(),
        output_directory: "./build/",
        protocol_name: "OpenTubeX",
        protocol_schemes: vec!["opentubex"],
        files: vec![
            "_icons/iconColor.*",
            "icon.svg",
            "dist/**/*",
            "!dist/web/*",
            "!node_modules/**/*",
        ],
        before_build: false,
        after_pack: vec![
            "removeLinuxGroupOtherWrite",
            "patchLinuxMprisName",
            "prepareWindowsInstallerTranslations",
        ],
        dmg_contents: vec![
            DmgContent {
                path: Some("/Applications"),
                content_type: "link",
                x: 410,
                y: 230,
            },
            DmgContent {
                path: None,
                content_type: "file",
                x: 130,
                y: 230,
            },
        ],
        dmg_window_height: 380,
        dmg_window_width: 540,
        linux_category: "AudioVideo;Video;Player;Feed;Network",
        linux_synopsis: input.description.clone(),
        linux_icon: "_icons/icon.svg",
        linux_targets: vec!["deb", "zip", "7z", "rpm", "AppImage", "pacman"],
        rpm_after_install: input.rpm_after_install.clone(),
        rpm_depends: vec![
            "gtk3",
            "libnotify",
            "nss",
            "(libXtst or libXtst6)",
            "xdg-utils",
            "at-spi2-core",
            "(libuuid or libuuid1)",
        ],
        rpm_fpm,
        deb_package_category: "video",
        deb_after_install: input.deb_after_install.clone(),
        deb_after_remove: input.deb_after_remove.clone(),
        deb_depends: vec![
            "libgtk-3-0",
            "libnotify4",
            "libnss3",
            "libxss1",
            "libxtst6",
            "xdg-utils",
            "libatspi2.0-0",
            "libuuid1",
            "libsecret-1-0",
            // Electron links these directly, and minimal installs and
            // containers lack them.
            "libgbm1",
            "libasound2",
        ],
        deb_fpm: changelogs.map(|dir| vec!["--deb-changelog".to_string(), format!("{dir}/debian")]),
        appimage_toolset: "1.0.3",
        mac_category: "public.app-category.utilities",
        mac_icon: "_icons/iconMac.icns",
        mac_targets: vec!["dmg", "zip", "7z"],
        mac_type: "distribution",
        mac_local_network_usage_description:
            "OpenTubeX discovers and controls Cast devices on your local network.",
        mac_bonjour_services: vec!["_googlecast._tcp", "_fcast._tcp"],
        mac_url_types: vec!["opentubex"],
        mac_url_schemes: vec!["opentubex"],
        mac_cleared_usage_descriptions: vec![
            "NSAudioCaptureUsageDescription",
            "NSBluetoothAlwaysUsageDescription",
            "NSBluetoothPeripheralUsageDescription",
            "NSCameraUsageDescription",
            "NSMicrophoneUsageDescription",
        ],
        mac_identity: "-",
        win_icon: "_icons/icon.ico",
        win_targets: vec!["nsis", "zip", "7z", "portable"],
        nsis_allow_to_change_installation_directory: true,
        nsis_one_click: false,
        nsis_create_desktop_shortcut: false,
        nsis_include: "_scripts/windows/installer.nsh",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(changelogs: Option<&str>) -> EbuilderInput {
        EbuilderInput {
            package_name: "opentubex".to_string(),
            product_name: "OpenTubeX".to_string(),
            description: "A private YouTube client".to_string(),
            package_changelog_dir: changelogs.map(str::to_string),
            rpm_after_install: "rpm-install".to_string(),
            deb_after_install: "deb-install".to_string(),
            deb_after_remove: "deb-remove".to_string(),
        }
    }

    #[test]
    fn macos_packaging_declares_every_bonjour_service_the_cast_helper_browses() {
        let config = ebuilder_config(&input(None));
        assert!(!config.mac_local_network_usage_description.is_empty());
        for service in ["_googlecast._tcp", "_fcast._tcp"] {
            assert!(
                config.mac_bonjour_services.contains(&service),
                "Missing macOS Bonjour declaration for {service}"
            );
        }
        assert_eq!(config.app_id, "io.opentubex.opentubex");
        assert!(config.asar_unpack.contains(&"dist/opentubex-cast"));
        assert!(!config.before_build);
        assert_eq!(
            config.after_pack,
            vec![
                "removeLinuxGroupOtherWrite",
                "patchLinuxMprisName",
                "prepareWindowsInstallerTranslations"
            ]
        );
    }

    #[test]
    fn changelogs_only_reach_the_package_arguments_when_set() {
        let without = ebuilder_config(&input(None));
        assert_eq!(without.rpm_fpm.len(), 2);
        assert_eq!(without.deb_fpm, None);
        let with = ebuilder_config(&input(Some("changelogs")));
        assert_eq!(
            with.rpm_fpm[2..],
            ["--rpm-changelog".to_string(), "changelogs/rpm".to_string()]
        );
        assert_eq!(
            with.deb_fpm,
            Some(vec![
                "--deb-changelog".to_string(),
                "changelogs/debian".to_string()
            ])
        );
    }

    #[test]
    fn platform_targets_and_installer_options() {
        let config = ebuilder_config(&input(None));
        assert_eq!(
            config.linux_targets,
            vec!["deb", "zip", "7z", "rpm", "AppImage", "pacman"]
        );
        assert_eq!(config.mac_targets, vec!["dmg", "zip", "7z"]);
        assert_eq!(config.win_targets, vec!["nsis", "zip", "7z", "portable"]);
        assert!(config.nsis_allow_to_change_installation_directory);
        assert!(!config.nsis_one_click);
        assert!(!config.nsis_create_desktop_shortcut);
        assert_eq!(config.mac_identity, "-");
        assert_eq!(config.dmg_contents[0].path, Some("/Applications"));
    }
}
