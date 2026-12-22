//! Port of the pure logic in `src/main/trayColorScheme.js`.
//!
//! Caller boundary: running `reg`, the polling and retry timers, and the
//! D-Bus session to the XDG settings portal stay with the caller. This
//! module decides which watcher a platform gets, reads the values those
//! sources produce, and keeps the retry and signal-versus-read state. There
//! are no JavaScript unit tests for this file (the tray tests mock it); the
//! tests below follow the branches of the source.

/// The portal namespace and key that carry the desktop color scheme.
pub const PORTAL_NAMESPACE: &str = "org.freedesktop.appearance";
pub const PORTAL_KEY: &str = "color-scheme";

/// The portal can still be starting when the app opens into the tray at
/// login, so a failed connection retries after these delays.
pub const RETRY_DELAYS_MS: [u64; 3] = [3_000, 10_000, 30_000];

/// Windows announces no taskbar-only theme change that Electron exposes, so
/// the registry value is polled at this interval.
pub const WINDOWS_POLL_INTERVAL_MS: u64 = 10_000;

/// Which watcher a platform gets. macOS needs none because it recolors
/// template images; every platform still reports the initial dark value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayColorSchemeWatcher {
    /// Poll the Windows registry for the taskbar theme.
    WindowsRegistry,
    /// Ask the XDG settings portal; Linux exposes no panel color, so the
    /// desktop color scheme stands in for it.
    LinuxPortal,
    /// No watcher; only the initial value is reported.
    None,
}

pub fn tray_color_scheme_watcher(platform: &str) -> TrayColorSchemeWatcher {
    match platform {
        "win32" => TrayColorSchemeWatcher::WindowsRegistry,
        "linux" => TrayColorSchemeWatcher::LinuxPortal,
        _ => TrayColorSchemeWatcher::None,
    }
}

/// The dark value reported before any source answers: without a light
/// preference the panel counts as dark, like GNOME's top bar.
pub const INITIAL_TRAY_DARK: bool = true;

/// The arguments of the `reg query` the caller runs on Windows.
pub fn windows_registry_query_args() -> [&'static str; 4] {
    [
        "query",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "/v",
        "SystemUsesLightTheme",
    ]
}

/// Whether the Windows taskbar is dark, from a registry query. A failed
/// query counts as dark: Windows versions without light taskbars lack the
/// value. Only a `SystemUsesLightTheme` DWORD of exactly `0x1` is light,
/// matching the source's regular expression, word boundary included, so
/// `0x10` is dark.
pub fn windows_taskbar_dark(query_failed: bool, stdout: &str) -> bool {
    if query_failed {
        return true;
    }
    !registry_light_theme_matches(stdout)
}

fn registry_light_theme_matches(stdout: &str) -> bool {
    let mut rest = stdout;
    while let Some(at) = rest.find("SystemUsesLightTheme") {
        let after = &rest[at + "SystemUsesLightTheme".len()..];
        if let Some(after) = skip_whitespace(after) {
            if let Some(after) = after.strip_prefix("REG_DWORD") {
                if let Some(after) = skip_whitespace(after) {
                    if let Some(after) = after.strip_prefix("0x1") {
                        // The regex ends in \b: a word character right
                        // after the 1, as in 0x10, breaks the match.
                        if !after.chars().next().is_some_and(is_word_char) {
                            return true;
                        }
                    }
                }
            }
        }
        rest = &rest[at + 1..];
    }
    false
}

/// One or more whitespace characters, the regex `\s+`; `None` when there is
/// not at least one.
fn skip_whitespace(text: &str) -> Option<&str> {
    let trimmed = text.trim_start_matches(|c: char| c.is_whitespace());
    (trimmed.len() < text.len()).then_some(trimmed)
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether a portal `SettingChanged` signal is the color scheme.
pub fn portal_signal_applies(namespace: &str, key: &str) -> bool {
    namespace == PORTAL_NAMESPACE && key == PORTAL_KEY
}

/// Whether the panel counts as dark for a portal color-scheme value. Only
/// the value 2, prefer light, is light; everything else, a missing or
/// non-numeric value included (the caller passes `None`), is dark.
pub fn portal_panel_dark(value: Option<i64>) -> bool {
    value != Some(2)
}

/// The retry and stop state of the Linux portal watcher. The caller owns
/// the bus and the timer; this says whether a failed connection retries,
/// after how long, and whether a portal read may still publish.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortalWatcher {
    stopped: bool,
    failed_reads: usize,
    signalled: bool,
}

impl PortalWatcher {
    pub fn new() -> Self {
        PortalWatcher::default()
    }

    /// Stops watching; the caller clears the retry timer and ends the bus.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// The delay before reconnecting after a failed connection, consuming
    /// one retry, or `None` when stopped or out of retries. The source
    /// increments its counter as it schedules, so each delay is used once.
    pub fn next_retry_delay_ms(&mut self) -> Option<u64> {
        if self.stopped || self.failed_reads >= RETRY_DELAYS_MS.len() {
            return None;
        }
        let delay = RETRY_DELAYS_MS[self.failed_reads];
        self.failed_reads += 1;
        Some(delay)
    }

    /// A `SettingChanged` signal for the color scheme: the dark value to
    /// publish. The source publishes signals even after stopping is not
    /// checked there, but the bus is ended on stop, so none arrive; this
    /// only records that a signal beat the initial read.
    pub fn on_signal(&mut self, value: Option<i64>) -> bool {
        self.signalled = true;
        portal_panel_dark(value)
    }

    /// The initial portal read answering: the dark value to publish, or
    /// `None` when a signal already published a newer value or watching
    /// stopped meanwhile. The portal can signal a change before it answers
    /// the read, so the signal is newer.
    pub fn on_read(&self, value: Option<i64>) -> Option<bool> {
        if self.signalled || self.stopped {
            None
        } else {
            Some(portal_panel_dark(value))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platforms_pick_their_watcher() {
        assert_eq!(
            tray_color_scheme_watcher("win32"),
            TrayColorSchemeWatcher::WindowsRegistry
        );
        assert_eq!(
            tray_color_scheme_watcher("linux"),
            TrayColorSchemeWatcher::LinuxPortal
        );
        assert_eq!(
            tray_color_scheme_watcher("darwin"),
            TrayColorSchemeWatcher::None
        );
        assert!(std::hint::black_box(INITIAL_TRAY_DARK));
    }

    #[test]
    fn registry_query_args_match_the_source() {
        assert_eq!(
            windows_registry_query_args(),
            [
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "SystemUsesLightTheme",
            ]
        );
    }

    #[test]
    fn windows_light_taskbar_needs_the_exact_dword() {
        let light = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\r\n    SystemUsesLightTheme    REG_DWORD    0x1\r\n";
        assert!(!windows_taskbar_dark(false, light));
        // Tabs and a value at the very end also match the regex.
        assert!(!windows_taskbar_dark(
            false,
            "SystemUsesLightTheme\tREG_DWORD\t0x1"
        ));
        // 0x0 is a dark taskbar, and 0x10 fails the word boundary.
        assert!(windows_taskbar_dark(
            false,
            "    SystemUsesLightTheme    REG_DWORD    0x0"
        ));
        assert!(windows_taskbar_dark(
            false,
            "    SystemUsesLightTheme    REG_DWORD    0x10"
        ));
        // A later line can still match after an earlier one does not.
        assert!(!windows_taskbar_dark(
            false,
            "SystemUsesLightTheme REG_SZ 0x1\nSystemUsesLightTheme REG_DWORD 0x1"
        ));
        // No value at all, and a failed query, both count as dark.
        assert!(windows_taskbar_dark(false, ""));
        assert!(windows_taskbar_dark(true, light));
    }

    #[test]
    fn portal_values_other_than_prefer_light_are_dark() {
        assert!(portal_signal_applies(
            "org.freedesktop.appearance",
            "color-scheme"
        ));
        assert!(!portal_signal_applies(
            "org.freedesktop.appearance",
            "other"
        ));
        assert!(!portal_signal_applies("other", "color-scheme"));
        assert!(!portal_panel_dark(Some(2)));
        assert!(portal_panel_dark(Some(1)));
        assert!(portal_panel_dark(Some(0)));
        assert!(portal_panel_dark(None));
    }

    #[test]
    fn portal_retries_run_out_and_stop() {
        let mut watcher = PortalWatcher::new();
        assert_eq!(watcher.next_retry_delay_ms(), Some(3_000));
        assert_eq!(watcher.next_retry_delay_ms(), Some(10_000));
        assert_eq!(watcher.next_retry_delay_ms(), Some(30_000));
        assert_eq!(watcher.next_retry_delay_ms(), None);

        let mut watcher = PortalWatcher::new();
        watcher.stop();
        assert!(watcher.is_stopped());
        assert_eq!(watcher.next_retry_delay_ms(), None);
    }

    #[test]
    fn a_signal_beats_the_initial_read() {
        let watcher = PortalWatcher::new();
        assert_eq!(watcher.on_read(Some(2)), Some(false));

        let mut watcher = PortalWatcher::new();
        assert!(!watcher.on_signal(Some(2)));
        assert_eq!(watcher.on_read(Some(1)), None);

        let mut watcher = PortalWatcher::new();
        watcher.stop();
        assert_eq!(watcher.on_read(Some(2)), None);
    }
}
