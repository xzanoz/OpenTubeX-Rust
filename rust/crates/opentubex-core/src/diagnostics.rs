//! Port of the pure decisions in `src/renderer/helpers/diagnostics.js`.
//! There is no direct JavaScript unit test for this module (the log
//! itself is `diagnostic_log`), so the tests below follow the branches of
//! the source instead.
//!
//! Caller boundary: console capture, window error listeners, the local
//! log, the Electron bridge (device info, runtime versions, the shared
//! main-process log), the clock, the package version, and the nightly
//! commit lookup stay with the caller, which passes the resolved values
//! in. Entry formatting is `diagnostic_log`'s `formatDiagnosticEntry`.

/// Settings that change which code paths playback and data loading take.
/// Only values that cannot identify the user belong here.
pub const REPORTED_SETTINGS: [&str; 16] = [
    "backendPreference",
    "backendFallback",
    "videoPlaybackEngine",
    "playbackEngineFallback",
    "builtInStreams",
    "defaultVideoFormat",
    "defaultQuality",
    "preferredVideoCodec",
    "proxyVideos",
    "alwaysUseBackupMediaServer",
    "useProxy",
    "proxyProtocol",
    "ytDlpSource",
    "ytDlpChannel",
    "ytDlpPlaybackAuthMode",
    "ytDlpCookieUses",
];

/// Where a recorded entry goes: Electron keeps one log in the main
/// process for all tabs; other platforms keep a local one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogTarget {
    MainProcess,
    Local,
}

pub fn log_target(is_electron: bool) -> LogTarget {
    if is_electron {
        LogTarget::MainProcess
    } else {
        LogTarget::Local
    }
}

/// Whether an uncaught-error event is recorded. Chromium reports the
/// ResizeObserver loop notice as an error with no error object; that
/// harmless layout notice is skipped. `has_error` is `event.error` being
/// neither `null` nor `undefined`.
pub fn should_record_error(has_error: bool, message: Option<&str>) -> bool {
    has_error || !message.is_some_and(|message| message.starts_with("ResizeObserver loop"))
}

/// What changing the diagnostic-logging setting does. Nothing is recorded
/// until logging is turned on, and turning it off discards what was
/// recorded; Electron's main process clears the shared log when it sees
/// the setting change, so only the local log is cleared here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoggingChange {
    /// Already in the requested state.
    Noop,
    /// Start capturing the console and window errors.
    Start,
    /// Stop capturing; `clear_local_log` outside Electron.
    Stop { clear_local_log: bool },
}

pub fn logging_change(enabled: bool, capturing: bool, is_electron: bool) -> LoggingChange {
    if enabled == capturing {
        LoggingChange::Noop
    } else if enabled {
        LoggingChange::Start
    } else {
        LoggingChange::Stop {
            clear_local_log: !is_electron,
        }
    }
}

/// The platform lines of the report on Electron. `device` is
/// `(platform, release, architecture)` when the bridge returned one.
pub fn electron_platform_lines(
    device: Option<(&str, &str, &str)>,
    electron: &str,
    chromium: &str,
    node: &str,
) -> [String; 2] {
    let platform = match device {
        Some((platform, release, architecture)) => {
            format!("{platform} {release} ({architecture})")
        }
        None => "unknown".to_string(),
    };
    [
        format!("Platform: {platform}"),
        format!("Runtime: Electron {electron}, Chromium {chromium}, Node.js {node}"),
    ]
}

/// The platform lines of the report outside Electron.
pub fn local_platform_lines(is_ios: bool, is_capacitor: bool, user_agent: &str) -> [String; 2] {
    let app = if is_ios {
        "iOS"
    } else if is_capacitor {
        "Android"
    } else {
        "Web"
    };
    [
        format!("Platform: {app}"),
        format!("User agent: {user_agent}"),
    ]
}

/// Assembles the diagnostic report. `setting_values` holds the
/// JSON-stringified value of each [`REPORTED_SETTINGS`] entry, in order;
/// `entries` are the formatted log entries, oldest first; `generated` is
/// the ISO timestamp and `commit` the nightly commit, when there is one.
pub fn build_diagnostic_report(
    generated: &str,
    version: &str,
    commit: Option<&str>,
    platform_lines: &[String],
    locale: &str,
    setting_values: &[String],
    entries: &[String],
) -> String {
    let mut lines: Vec<String> = vec![
        "OpenTubeX diagnostic report".to_string(),
        format!("Generated: {generated}"),
        format!(
            "Version: v{version}{}",
            commit.map_or(String::new(), |commit| format!(" ({commit})"))
        ),
    ];
    lines.extend(platform_lines.iter().cloned());
    lines.push(format!("Locale: {locale}"));
    lines.push(String::new());
    lines.push("Settings:".to_string());
    for (setting, value) in REPORTED_SETTINGS.iter().zip(setting_values) {
        lines.push(format!("  {setting}: {value}"));
    }
    lines.push(String::new());
    lines.push(format!("Log ({} entries, oldest first):", entries.len()));
    lines.extend(entries.iter().cloned());
    lines.push(String::new());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_observer_notice_is_not_recorded() {
        assert!(!should_record_error(
            false,
            Some("ResizeObserver loop limit exceeded")
        ));
        // A real error object, or another message, is recorded.
        assert!(should_record_error(
            true,
            Some("ResizeObserver loop limit exceeded")
        ));
        assert!(should_record_error(false, Some("boom")));
        assert!(should_record_error(false, None));
    }

    #[test]
    fn logging_change_transitions() {
        assert_eq!(logging_change(true, true, false), LoggingChange::Noop);
        assert_eq!(logging_change(false, false, true), LoggingChange::Noop);
        assert_eq!(logging_change(true, false, false), LoggingChange::Start);
        assert_eq!(
            logging_change(false, true, false),
            LoggingChange::Stop {
                clear_local_log: true
            }
        );
        // Electron's main process clears the shared log itself.
        assert_eq!(
            logging_change(false, true, true),
            LoggingChange::Stop {
                clear_local_log: false
            }
        );
        assert_eq!(log_target(true), LogTarget::MainProcess);
        assert_eq!(log_target(false), LogTarget::Local);
    }

    #[test]
    fn platform_lines() {
        assert_eq!(
            electron_platform_lines(Some(("linux", "6.1", "x64")), "31", "126", "20"),
            [
                "Platform: linux 6.1 (x64)".to_string(),
                "Runtime: Electron 31, Chromium 126, Node.js 20".to_string()
            ]
        );
        assert_eq!(
            electron_platform_lines(None, "31", "126", "20")[0],
            "Platform: unknown"
        );
        assert_eq!(local_platform_lines(true, true, "UA")[0], "Platform: iOS");
        assert_eq!(
            local_platform_lines(false, true, "UA")[0],
            "Platform: Android"
        );
        assert_eq!(
            local_platform_lines(false, false, "UA"),
            ["Platform: Web".to_string(), "User agent: UA".to_string()]
        );
    }

    #[test]
    fn report_layout() {
        let values: Vec<String> = REPORTED_SETTINGS.iter().map(|_| "null".into()).collect();
        let report = build_diagnostic_report(
            "2026-12-22T00:00:00.000Z",
            "1.2.3",
            Some("abc1234"),
            &local_platform_lines(false, false, "UA"),
            "en-US",
            &values,
            &["[log] hello".to_string()],
        );
        let lines: Vec<&str> = report.lines().collect();
        assert_eq!(lines[0], "OpenTubeX diagnostic report");
        assert_eq!(lines[1], "Generated: 2026-12-22T00:00:00.000Z");
        assert_eq!(lines[2], "Version: v1.2.3 (abc1234)");
        assert_eq!(lines[5], "Locale: en-US");
        assert_eq!(lines[7], "Settings:");
        assert_eq!(lines[8], "  backendPreference: null");
        assert_eq!(lines[8 + REPORTED_SETTINGS.len()], "");
        assert_eq!(
            lines[9 + REPORTED_SETTINGS.len()],
            "Log (1 entries, oldest first):"
        );
        assert_eq!(lines[10 + REPORTED_SETTINGS.len()], "[log] hello");
        assert!(report.ends_with('\n'));

        let no_commit = build_diagnostic_report("now", "1.2.3", None, &[], "en", &values, &[]);
        assert!(no_commit.contains("Version: v1.2.3\n"));
        assert!(no_commit.contains("Log (0 entries, oldest first):"));
    }
}
