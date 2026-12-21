//! Port of `src/main/nativeNotifications.js` (with `isPortableBuild` from
//! `src/main/applicationDataPaths.js`).
//! The unit test below mirrors `tests/unit/native-notifications.test.mjs`.

/// Whether this is a portable build: `PORTABLE_EXECUTABLE_DIR` is set to a
/// non-empty string. `None` stands in for the variable being unset or not a
/// string.
pub fn is_portable_build(portable_executable_dir: Option<&str>) -> bool {
    matches!(portable_executable_dir, Some(dir) if !dir.is_empty())
}

/// Whether native notifications may initialize. Electron 43 creates a host
/// Start Menu shortcut when Windows notifications initialize, and portable
/// builds must not write outside their data directory, so on Windows
/// portable builds `is_supported` is not even called.
pub fn supports_native_notifications(
    platform: &str,
    portable_executable_dir: Option<&str>,
    is_supported: impl FnOnce() -> bool,
) -> bool {
    (platform != "win32" || !is_portable_build(portable_executable_dir)) && is_supported()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn does_not_initialize_windows_notifications_in_portable_builds() {
        let initialized = Cell::new(false);
        let supported = supports_native_notifications("win32", Some(r"D:\OpenTubeX"), || {
            initialized.set(true);
            true
        });
        assert!(!supported);
        assert!(!initialized.get());
    }
}
