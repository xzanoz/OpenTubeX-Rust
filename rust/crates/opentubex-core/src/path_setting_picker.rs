//! Port of `src/main/pathSettingPicker.js`: the decisions behind showing
//! a native path picker and saving the chosen path to a setting the
//! renderer cannot write itself (see `settingWriteGuard.js`).
//!
//! Caller boundary: reading the current setting (`readSetting`), showing
//! the Electron dialog with its options, and writing the setting
//! (`updateSettingFromMain`) stay with the caller. The caller maps a
//! non-string saved value to `None` for [`dialog_default_path`], the way
//! the JavaScript `typeof currentPath === 'string'` check does. There
//! is no JavaScript unit test for this module; the tests below come from
//! the source branches.

/// The dialog's `defaultPath`: the saved path when it is a non-empty
/// string, otherwise the fallback. The rest of the dialog options pass
/// through unchanged in the JavaScript (`{ ...dialogOptions, defaultPath }`).
pub fn dialog_default_path<'a>(current_path: Option<&'a str>, fallback_path: &'a str) -> &'a str {
    match current_path {
        Some(path) if !path.is_empty() => path,
        _ => fallback_path,
    }
}

/// Which `dialog.showOpenDialog` overload the JavaScript calls: with the
/// window resolved from the sender's web contents when there is one,
/// without it otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogTarget {
    Window,
    NoWindow,
}

/// The dialog target for whether `BrowserWindow.fromWebContents`
/// resolved a window.
pub fn dialog_target(has_window: bool) -> DialogTarget {
    if has_window {
        DialogTarget::Window
    } else {
        DialogTarget::NoWindow
    }
}

/// The setting write a finished picker asks the caller to make:
/// `updateSettingFromMain(settingId, filePaths[0])`, whose chosen path
/// is also the JavaScript function's return value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePathSetting {
    pub setting_id: String,
    pub path: String,
}

/// What a finished dialog means: `None` (the JavaScript `undefined`,
/// no write) when it was canceled or chose no file, otherwise the
/// first chosen path saved under the setting. Extra chosen paths are
/// ignored, as in the JavaScript.
pub fn path_setting_outcome(
    setting_id: &str,
    canceled: bool,
    file_paths: &[String],
) -> Option<SavePathSetting> {
    if canceled {
        return None;
    }
    file_paths.first().map(|path| SavePathSetting {
        setting_id: setting_id.to_string(),
        path: path.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_path_prefers_a_saved_non_empty_path() {
        assert_eq!(dialog_default_path(Some("/saved"), "/fallback"), "/saved");
        assert_eq!(dialog_default_path(Some(""), "/fallback"), "/fallback");
        assert_eq!(dialog_default_path(None, "/fallback"), "/fallback");
    }

    #[test]
    fn dialog_is_parented_only_when_a_window_resolved() {
        assert_eq!(dialog_target(true), DialogTarget::Window);
        assert_eq!(dialog_target(false), DialogTarget::NoWindow);
    }

    #[test]
    fn canceled_or_empty_dialog_saves_nothing() {
        let paths = ["/chosen".to_string()];
        assert_eq!(path_setting_outcome("setting", true, &paths), None);
        assert_eq!(path_setting_outcome("setting", false, &[]), None);
    }

    #[test]
    fn first_chosen_path_is_saved_under_the_setting() {
        let paths = ["/first".to_string(), "/second".to_string()];
        assert_eq!(
            path_setting_outcome("setting", false, &paths),
            Some(SavePathSetting {
                setting_id: "setting".to_string(),
                path: "/first".to_string(),
            })
        );
    }
}
