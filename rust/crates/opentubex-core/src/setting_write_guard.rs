//! Port of `src/main/settingWriteGuard.js`.

/// The external player arguments the user approved in a native dialog.
pub const EXTERNAL_PLAYER_APPROVED_ARGS_SETTING: &str = "externalPlayerApprovedArgs";

// Written only by native pickers, native dialogs or main-process services.
const MAIN_PROCESS_SETTINGS: [&str; 4] = [
    EXTERNAL_PLAYER_APPROVED_ARGS_SETTING,
    "screenshotFolderPath",
    "scheduledBackupFolderPath",
    "scheduledBackupStatus",
];

// Programs and scripts that main runs, the download destination, and the
// cookie file that yt-dlp writes back. Native pickers set them, so a
// compromised renderer cannot point them anywhere. The renderer may still
// reset them to their default.
pub const PICKER_PATH_SETTINGS: [&str; 7] = [
    "externalPlayerExecutable",
    "thumbnailFolderPath",
    "videoIpBlockScriptPath",
    "ytDlpDownloadFolderPath",
    "ytDlpFfmpegPath",
    "ytDlpPath",
    "ytDlpPlaybackCookiesPath",
];
pub const EXECUTABLE_PATH_SETTINGS: [&str; 3] =
    ["externalPlayerExecutable", "ytDlpFfmpegPath", "ytDlpPath"];

/// A setting value as it may arrive from the renderer: only whether it
/// is a string, and which one, matters to the guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue<'a> {
    Text(&'a str),
    /// Anything else: a number, an array, `null`, an object.
    Other,
}

/// Whether a browser profile is a name rather than a path. yt-dlp reads a
/// profile that contains a path separator after expanding `~` and
/// environment variables, and `:` would start a container name, so only
/// the folder picker may set those.
pub fn is_browser_profile_name(value: SettingValue<'_>) -> bool {
    match value {
        SettingValue::Text(value) => !value.contains(['/', '\\', ':', '~', '$', '%']),
        SettingValue::Other => false,
    }
}

/// Whether a `DB_SETTINGS` upsert from the renderer may write this value.
/// A `None` setting ID is a non-string one.
pub fn can_renderer_write_setting(setting_id: Option<&str>, value: SettingValue<'_>) -> bool {
    let Some(setting_id) = setting_id else {
        return false;
    };
    if MAIN_PROCESS_SETTINGS.contains(&setting_id) {
        return false;
    }
    if setting_id == "ytDlpPlaybackCookiesBrowserProfile" {
        return is_browser_profile_name(value);
    }
    !PICKER_PATH_SETTINGS.contains(&setting_id) || value == SettingValue::Text("")
}

#[cfg(test)]
mod tests {
    use super::SettingValue::{Other, Text};
    use super::*;

    // Mirrors tests/unit/setting-write-guard.test.mjs.
    #[test]
    fn the_renderer_can_reset_but_not_set_paths_that_only_native_pickers_choose() {
        for setting_id in [
            "ytDlpPath",
            "ytDlpFfmpegPath",
            "externalPlayerExecutable",
            "ytDlpDownloadFolderPath",
            "videoIpBlockScriptPath",
            "ytDlpPlaybackCookiesPath",
        ] {
            assert!(
                !can_renderer_write_setting(Some(setting_id), Text("/bin/sh")),
                "{setting_id}"
            );
            // An array holding the path is not the empty reset either.
            assert!(
                !can_renderer_write_setting(Some(setting_id), Other),
                "{setting_id}"
            );
            assert!(
                can_renderer_write_setting(Some(setting_id), Text("")),
                "{setting_id}"
            );
        }
        for setting_id in [
            "externalPlayerApprovedArgs",
            "screenshotFolderPath",
            "scheduledBackupFolderPath",
            "scheduledBackupStatus",
        ] {
            assert!(
                !can_renderer_write_setting(Some(setting_id), Text("")),
                "{setting_id}"
            );
        }
        assert!(can_renderer_write_setting(
            Some("ytDlpSource"),
            Text("system")
        ));
        assert!(!can_renderer_write_setting(None, Text("")));
    }

    #[test]
    fn the_renderer_can_name_a_browser_profile_but_only_the_picker_can_choose_its_folder() {
        for name in ["", "default-release", "Profile 1"] {
            assert!(
                can_renderer_write_setting(Some("ytDlpPlaybackCookiesBrowserProfile"), Text(name)),
                "{name}"
            );
        }
        // yt-dlp reads profiles with a separator as paths after expanding ~
        // and variables, and `::` starts a container name.
        for value in [
            Text("/home/user/.mozilla/firefox/x"),
            Text("C:\\Users\\x"),
            Text("~"),
            Text("$HOME"),
            Text("%APPDATA%"),
            Text("default::Work"),
            Other, // null in the original test
        ] {
            assert!(
                !can_renderer_write_setting(Some("ytDlpPlaybackCookiesBrowserProfile"), value),
                "{value:?}"
            );
        }
    }

    #[test]
    fn every_picker_path_setting_is_guarded() {
        // Including thumbnailFolderPath, which the original test omits.
        for setting_id in PICKER_PATH_SETTINGS {
            assert!(
                !can_renderer_write_setting(Some(setting_id), Text("/tmp/x")),
                "{setting_id}"
            );
            assert!(
                can_renderer_write_setting(Some(setting_id), Text("")),
                "{setting_id}"
            );
        }
        for setting_id in EXECUTABLE_PATH_SETTINGS {
            assert!(PICKER_PATH_SETTINGS.contains(&setting_id), "{setting_id}");
        }
    }
}
