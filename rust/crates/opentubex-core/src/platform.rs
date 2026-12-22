//! Port of `src/renderer/helpers/platform.js`.
//!
//! Caller boundary: the Vue refs and the Electron queries
//! (`isWaylandPlatform`, `supportsAutoPictureInPictureMinimize`,
//! `updatesDesktopEntryIcon`) stay with the caller, which runs the
//! initialization these decisions plan and publishes the resulting
//! values to every settings view. No JavaScript unit test covers this
//! module directly, so the tests follow the source branches.

/// The renderer platform details shared across every settings view,
/// with the values they hold before initialization answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformInfo {
    pub is_linux_wayland: bool,
    pub supports_auto_picture_in_picture_minimize: bool,
    pub updates_desktop_entry_icon: bool,
}

impl Default for PlatformInfo {
    fn default() -> Self {
        Self {
            is_linux_wayland: false,
            // Assumed supported until Electron says otherwise.
            supports_auto_picture_in_picture_minimize: true,
            updates_desktop_entry_icon: false,
        }
    }
}

/// What `initializePlatformInfo` does on a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitializePlan {
    /// Initialization already started; its promise is shared, so the
    /// details are resolved once however many views ask.
    AlreadyStarted,
    /// Not Electron on Linux: nothing to ask, and the defaults stand.
    ResolveImmediately,
    /// Ask Electron for the three details together.
    QueryElectron,
}

/// Plans one `initializePlatformInfo` call. `platform` is
/// `process.platform`.
pub fn initialize_plan(already_started: bool, is_electron: bool, platform: &str) -> InitializePlan {
    if already_started {
        InitializePlan::AlreadyStarted
    } else if !is_electron || platform != "linux" {
        InitializePlan::ResolveImmediately
    } else {
        InitializePlan::QueryElectron
    }
}

impl PlatformInfo {
    /// Applies Electron's answers, in the order they are asked.
    pub fn apply_answers(
        &mut self,
        is_wayland: bool,
        auto_picture_in_picture_minimize_supported: bool,
        desktop_entry_icon_updated: bool,
    ) {
        self.is_linux_wayland = is_wayland;
        self.supports_auto_picture_in_picture_minimize = auto_picture_in_picture_minimize_supported;
        self.updates_desktop_entry_icon = desktop_entry_icon_updated;
    }

    /// A failed query is only logged; the defaults stand, including
    /// the assumed minimize support.
    pub fn apply_failure(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_assume_minimize_support() {
        let info = PlatformInfo::default();
        assert!(!info.is_linux_wayland);
        assert!(info.supports_auto_picture_in_picture_minimize);
        assert!(!info.updates_desktop_entry_icon);
    }

    #[test]
    fn only_electron_on_linux_is_asked_and_only_once() {
        assert_eq!(
            initialize_plan(false, true, "linux"),
            InitializePlan::QueryElectron
        );
        assert_eq!(
            initialize_plan(false, true, "darwin"),
            InitializePlan::ResolveImmediately
        );
        assert_eq!(
            initialize_plan(false, true, "win32"),
            InitializePlan::ResolveImmediately
        );
        // The browser build never asks, even on Linux.
        assert_eq!(
            initialize_plan(false, false, "linux"),
            InitializePlan::ResolveImmediately
        );
        // Later calls share the first call's promise, whatever the
        // platform would say now.
        assert_eq!(
            initialize_plan(true, true, "linux"),
            InitializePlan::AlreadyStarted
        );
        assert_eq!(
            initialize_plan(true, false, "darwin"),
            InitializePlan::AlreadyStarted
        );
    }

    #[test]
    fn answers_replace_the_defaults_and_failure_keeps_them() {
        let mut info = PlatformInfo::default();
        info.apply_answers(true, false, true);
        assert!(info.is_linux_wayland);
        assert!(!info.supports_auto_picture_in_picture_minimize);
        assert!(info.updates_desktop_entry_icon);

        let mut failed = PlatformInfo::default();
        failed.apply_failure();
        assert_eq!(failed, PlatformInfo::default());
    }
}
