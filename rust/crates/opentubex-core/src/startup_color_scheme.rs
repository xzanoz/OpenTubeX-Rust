//! Port of `src/main/startupColorScheme.js`: asking the XDG settings
//! portal for the desktop's color scheme before the app is ready,
//! so the first window does not paint its splash light on a dark
//! desktop. Chromium on Linux asks only once the app is ready, and
//! until the answer arrives Electron reports light colors.
//!
//! Caller boundary: the D-Bus session bus, `nativeTheme`, and the
//! timers stay with the caller (Electron main). It resolves
//! `process.platform`, `nativeTheme.themeSource`, and
//! `nativeTheme.shouldUseDarkColors` to the values below and runs
//! the race this module decides. No JavaScript test covers this
//! file, so the tests follow the branches of the source.

/// The portal namespace and key that are read.
pub const NAMESPACE: &str = "org.freedesktop.appearance";
pub const KEY: &str = "color-scheme";
/// The portal service, object path, and interface.
pub const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
pub const PORTAL_INTERFACE: &str = "org.freedesktop.portal.Settings";
/// Window creation waits at most this long for a portal that is
/// slow to answer.
pub const WAIT_TIMEOUT_MS: u64 = 1000;
/// The synchronous startup work after the read starts can block the
/// main thread for longer than the wait, with the portal's answer
/// already waiting on the socket. Timers run before Node reads it,
/// so only a portal that does not answer at all may time out the
/// calls themselves.
pub const CALL_TIMEOUT_MS: u64 = 10_000;

/// A portal `color-scheme` value: 1 prefers dark, 2 prefers light,
/// and 0 (no preference) or anything else leaves the choice to
/// Chromium. Version 1 portals lack `ReadOne`, so the caller reads
/// with `Read`, whose nested variant dbus-native unwraps.
pub fn portal_value_prefers_dark(value: Option<i64>) -> Option<bool> {
    match value {
        Some(1) => Some(true),
        Some(2) => Some(false),
        _ => None,
    }
}

/// Where the portal read stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalRead {
    /// `readStartupColorScheme` has not started one.
    NotStarted,
    /// Started, no answer yet.
    Pending,
    /// Answered, or failed: the preference, if it gave one.
    Resolved(Option<bool>),
}

/// What `readStartupColorScheme` decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadPlan {
    /// Not Linux, or a read already started: do nothing.
    Skip,
    /// Listen once for `nativeTheme` `updated`, then ask the portal
    /// with [`CALL_TIMEOUT_MS`]. No session bus, a bus error, or a
    /// failed call resolves to no preference; the caller ends the
    /// bus connection when it finishes.
    Start,
}

/// The module state: the portal read and whether Chromium has
/// heard from the portal (or the scheme changed) since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupColorScheme {
    pub portal: PortalRead,
    pub native_theme_updated: bool,
}

impl Default for StartupColorScheme {
    fn default() -> Self {
        Self {
            portal: PortalRead::NotStarted,
            native_theme_updated: false,
        }
    }
}

impl StartupColorScheme {
    pub fn new() -> Self {
        Self::default()
    }

    /// `readStartupColorScheme`.
    pub fn read_plan(&mut self, is_linux: bool) -> ReadPlan {
        if !is_linux || self.portal != PortalRead::NotStarted {
            return ReadPlan::Skip;
        }
        self.portal = PortalRead::Pending;
        ReadPlan::Start
    }

    /// The read finished with this portal value, or failed (`None`).
    pub fn finish_read(&mut self, value: Option<i64>) {
        self.portal = PortalRead::Resolved(portal_value_prefers_dark(value));
    }

    /// `nativeTheme` emitted `updated`: once Chromium has heard
    /// from the portal, or the scheme changed, it is current.
    pub fn mark_native_theme_updated(&mut self) {
        self.native_theme_updated = true;
    }

    /// Whether `systemPrefersDark` waits for the portal at all: a
    /// read started, Chromium is not current yet, and the theme
    /// source follows the system.
    pub fn should_wait(&self, theme_source_is_system: bool) -> bool {
        self.portal != PortalRead::NotStarted
            && !self.native_theme_updated
            && theme_source_is_system
    }

    /// `systemPrefersDark` once the wait settled. The wait starts
    /// when the window is created rather than with the read, so a
    /// busy startup cannot use it up before the answer has been
    /// read; it races the portal against [`WAIT_TIMEOUT_MS`], and
    /// the caller clears the timer. `waited` is the race result:
    /// the portal's preference, or `None` when it timed out or gave
    /// none. A preference that arrived while Chromium became
    /// current no longer counts.
    pub fn system_prefers_dark(
        &self,
        theme_source_is_system: bool,
        waited: Option<bool>,
        native_should_use_dark_colors: bool,
    ) -> bool {
        if self.should_wait(theme_source_is_system) {
            if let Some(dark) = waited {
                return dark;
            }
        }
        native_should_use_dark_colors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_values_map_to_a_preference() {
        assert_eq!(portal_value_prefers_dark(Some(1)), Some(true));
        assert_eq!(portal_value_prefers_dark(Some(2)), Some(false));
        assert_eq!(portal_value_prefers_dark(Some(0)), None);
        assert_eq!(portal_value_prefers_dark(Some(3)), None);
        assert_eq!(portal_value_prefers_dark(None), None);
    }

    #[test]
    fn read_starts_once_and_only_on_linux() {
        let mut scheme = StartupColorScheme::new();
        assert_eq!(scheme.read_plan(false), ReadPlan::Skip);
        assert_eq!(scheme.read_plan(true), ReadPlan::Start);
        assert_eq!(scheme.read_plan(true), ReadPlan::Skip);
        scheme.finish_read(Some(1));
        assert_eq!(scheme.read_plan(true), ReadPlan::Skip);
    }

    #[test]
    fn portal_answer_wins_while_chromium_is_stale() {
        let mut scheme = StartupColorScheme::new();
        scheme.read_plan(true);
        scheme.finish_read(Some(1));
        assert!(scheme.should_wait(true));
        assert!(scheme.system_prefers_dark(true, Some(true), false));
        assert!(!scheme.system_prefers_dark(true, Some(false), true));
    }

    #[test]
    fn timeout_or_no_preference_falls_back_to_native() {
        let mut scheme = StartupColorScheme::new();
        scheme.read_plan(true);
        assert!(scheme.system_prefers_dark(true, None, true));
        assert!(!scheme.system_prefers_dark(true, None, false));
    }

    #[test]
    fn current_chromium_or_fixed_theme_skips_the_portal() {
        let mut scheme = StartupColorScheme::new();
        scheme.read_plan(true);
        scheme.finish_read(Some(1));
        // A fixed theme source never waits.
        assert!(!scheme.should_wait(false));
        assert!(!scheme.system_prefers_dark(false, Some(true), false));
        // Once Chromium heard from the portal, it is current.
        scheme.mark_native_theme_updated();
        assert!(!scheme.should_wait(true));
        assert!(!scheme.system_prefers_dark(true, Some(true), false));
    }

    #[test]
    fn no_read_means_native_colors() {
        let scheme = StartupColorScheme::new();
        assert!(!scheme.should_wait(true));
        assert!(scheme.system_prefers_dark(true, Some(true), true));
        assert!(!scheme.system_prefers_dark(true, Some(true), false));
    }
}
