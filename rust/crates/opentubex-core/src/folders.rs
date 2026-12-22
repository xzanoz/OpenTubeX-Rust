//! Port of `src/renderer/platform/folders.js`.
//!
//! The caller owns the platform bridges: it runs the named Electron
//! picker, the Android directory chooser, and the store dispatch, all
//! asynchronously as in the JavaScript. This module only keeps the
//! platform choice, which picker a setting uses, and what a chosen or
//! canceled folder means. The folder cases in
//! `tests/unit/capacitor-file-save.test.mjs` (a chosen Android folder is
//! saved through `updateScreenshotFolderPath`, a canceled one saves
//! nothing) are mirrored below, plus the source's other branches.

/// A folder setting the app saves files into without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderSetting {
    ScreenshotFolderPath,
    ThumbnailFolderPath,
    YtDlpDownloadFolderPath,
    ScheduledBackupFolderPath,
}

impl FolderSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScreenshotFolderPath => "screenshotFolderPath",
            Self::ThumbnailFolderPath => "thumbnailFolderPath",
            Self::YtDlpDownloadFolderPath => "ytDlpDownloadFolderPath",
            Self::ScheduledBackupFolderPath => "scheduledBackupFolderPath",
        }
    }

    /// The `window.ftElectron` picker the main process asks with.
    pub fn electron_picker(self) -> &'static str {
        match self {
            Self::ScreenshotFolderPath => "chooseDefaultFolder",
            Self::ThumbnailFolderPath => "chooseThumbnailFolder",
            Self::YtDlpDownloadFolderPath => "ytDlpChooseDownloadFolder",
            Self::ScheduledBackupFolderPath => "chooseScheduledBackupFolder",
        }
    }

    /// The store action that saves the setting (`defaultUpdaterId`).
    pub fn updater_id(self) -> &'static str {
        match self {
            Self::ScreenshotFolderPath => "updateScreenshotFolderPath",
            Self::ThumbnailFolderPath => "updateThumbnailFolderPath",
            Self::YtDlpDownloadFolderPath => "updateYtDlpDownloadFolderPath",
            Self::ScheduledBackupFolderPath => "updateScheduledBackupFolderPath",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldersPlatform {
    Electron,
    Capacitor,
    Browser,
}

/// `process.env.IS_ELECTRON ? electron : IS_CAPACITOR ? capacitor : browser`.
pub fn folders_platform(is_electron: bool, is_capacitor: bool) -> FoldersPlatform {
    if is_electron {
        FoldersPlatform::Electron
    } else if is_capacitor {
        FoldersPlatform::Capacitor
    } else {
        FoldersPlatform::Browser
    }
}

/// Asks for a folder and saves it in the setting, resolving to the
/// folder, or `None` when the picker was canceled. Browsers cannot hand
/// out folders the app could save into later, so they never ask.
///
/// `electron_pick` runs the named picker and `capacitor_pick` the
/// Android directory chooser; an empty result is a cancel, as the
/// falsy check in the JavaScript treats it. Only Capacitor saves here:
/// the Electron main process saves its own pick, so `save_setting`
/// (the store dispatch) runs only on that platform.
pub fn choose_folder(
    platform: FoldersPlatform,
    setting: FolderSetting,
    electron_pick: impl FnOnce(&'static str) -> Option<String>,
    capacitor_pick: impl FnOnce() -> Option<String>,
    mut save_setting: impl FnMut(&'static str, &str),
) -> Option<String> {
    match platform {
        FoldersPlatform::Electron => {
            electron_pick(setting.electron_picker()).filter(|p| !p.is_empty())
        }
        FoldersPlatform::Capacitor => {
            let path = capacitor_pick().filter(|p| !p.is_empty())?;
            save_setting(setting.updater_id(), &path);
            Some(path)
        }
        FoldersPlatform::Browser => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn platform_prefers_electron_then_capacitor() {
        assert_eq!(folders_platform(true, true), FoldersPlatform::Electron);
        assert_eq!(folders_platform(true, false), FoldersPlatform::Electron);
        assert_eq!(folders_platform(false, true), FoldersPlatform::Capacitor);
        assert_eq!(folders_platform(false, false), FoldersPlatform::Browser);
    }

    #[test]
    fn every_setting_names_its_picker_and_updater() {
        let cases = [
            (
                FolderSetting::ScreenshotFolderPath,
                "screenshotFolderPath",
                "chooseDefaultFolder",
                "updateScreenshotFolderPath",
            ),
            (
                FolderSetting::ThumbnailFolderPath,
                "thumbnailFolderPath",
                "chooseThumbnailFolder",
                "updateThumbnailFolderPath",
            ),
            (
                FolderSetting::YtDlpDownloadFolderPath,
                "ytDlpDownloadFolderPath",
                "ytDlpChooseDownloadFolder",
                "updateYtDlpDownloadFolderPath",
            ),
            (
                FolderSetting::ScheduledBackupFolderPath,
                "scheduledBackupFolderPath",
                "chooseScheduledBackupFolder",
                "updateScheduledBackupFolderPath",
            ),
        ];
        for (setting, name, picker, updater) in cases {
            assert_eq!(setting.as_str(), name);
            assert_eq!(setting.electron_picker(), picker);
            assert_eq!(setting.updater_id(), updater);
        }
    }

    #[test]
    fn electron_asks_its_picker_and_does_not_save_here() {
        let asked = RefCell::new(None);
        let chosen = choose_folder(
            FoldersPlatform::Electron,
            FolderSetting::ThumbnailFolderPath,
            |picker| {
                *asked.borrow_mut() = Some(picker);
                Some("/pictures".to_string())
            },
            || panic!("capacitor chooser must not run"),
            |_, _| panic!("electron saves in the main process"),
        );
        assert_eq!(*asked.borrow(), Some("chooseThumbnailFolder"));
        assert_eq!(chosen.as_deref(), Some("/pictures"));
    }

    #[test]
    fn electron_cancel_is_none() {
        for result in [None, Some(String::new())] {
            let chosen = choose_folder(
                FoldersPlatform::Electron,
                FolderSetting::ScreenshotFolderPath,
                |_| result,
                || panic!("capacitor chooser must not run"),
                |_, _| panic!("nothing to save"),
            );
            assert_eq!(chosen, None);
        }
    }

    #[test]
    fn capacitor_saves_the_chosen_folder() {
        // Mirrors the capacitor-file-save cases: the first automatic
        // screenshot asks for a folder and remembers the selection.
        let saved = RefCell::new(Vec::new());
        let chosen = choose_folder(
            FoldersPlatform::Capacitor,
            FolderSetting::ScreenshotFolderPath,
            |_| panic!("electron picker must not run"),
            || Some("content://documents/tree/new".to_string()),
            |action, path| saved.borrow_mut().push((action, path.to_string())),
        );
        assert_eq!(chosen.as_deref(), Some("content://documents/tree/new"));
        assert_eq!(
            *saved.borrow(),
            [(
                "updateScreenshotFolderPath",
                "content://documents/tree/new".to_string()
            )]
        );
    }

    #[test]
    fn capacitor_cancel_saves_nothing() {
        for result in [None, Some(String::new())] {
            let chosen = choose_folder(
                FoldersPlatform::Capacitor,
                FolderSetting::ScreenshotFolderPath,
                |_| panic!("electron picker must not run"),
                || result,
                |_, _| panic!("a canceled folder is not saved"),
            );
            assert_eq!(chosen, None);
        }
    }

    #[test]
    fn browser_never_asks() {
        let chosen = choose_folder(
            FoldersPlatform::Browser,
            FolderSetting::ScheduledBackupFolderPath,
            |_| panic!("electron picker must not run"),
            || panic!("capacitor chooser must not run"),
            |_, _| panic!("nothing to save"),
        );
        assert_eq!(chosen, None);
    }
}
