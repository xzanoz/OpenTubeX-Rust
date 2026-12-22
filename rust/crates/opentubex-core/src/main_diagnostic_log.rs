//! Port of the pure decisions in `src/main/diagnosticLog.js`.
//!
//! Caller boundary: the shared log itself, capturing the console, the
//! IPC registration, and the clock stay with the caller; the entry
//! creation, redaction, and storage live in `diagnostic_log`. This
//! module holds the main-process side: when toggling logging does
//! what, and which renderer entries the add channel accepts. One log
//! serves the main process and every tab, so a report from any tab
//! includes the yt-dlp and PO token failures only the main process
//! sees.

/// IPC channel a renderer sends a diagnostic entry on.
pub const ADD_CHANNEL: &str = "diagnostic-log-add";
/// IPC channel that reads the recorded entries, with an empty list as
/// the trusted-handler fallback.
pub const GET_CHANNEL: &str = "diagnostic-log-get";
/// IPC channel that clears the recorded entries.
pub const CLEAR_CHANNEL: &str = "diagnostic-log-clear";
/// Levels an entry may carry, as in `diagnostic_log`.
pub const DIAGNOSTIC_LOG_LEVELS: [&str; 5] = ["debug", "log", "info", "warn", "error"];
/// Longest message kept from a renderer entry, as in `diagnostic_log`.
pub const DIAGNOSTIC_ENTRY_MAX_LENGTH: usize = 4000;
/// Source recorded for the main process's own console output.
pub const MAIN_SOURCE: &str = "main";

/// What toggling diagnostic logging does. Nothing is recorded until
/// logging is turned on, and turning it off discards what was
/// recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoggingAction {
    /// Already in the requested state; the source returns early.
    None,
    /// Start capturing the console into the log.
    StartCapture,
    /// Restore the console and clear the log.
    StopAndClear,
}

/// The action for `setDiagnosticLogging(enabled)`, where `capturing`
/// is whether a console restore function is currently held.
pub fn logging_action(enabled: bool, capturing: bool) -> LoggingAction {
    if enabled == capturing {
        LoggingAction::None
    } else if enabled {
        LoggingAction::StartCapture
    } else {
        LoggingAction::StopAndClear
    }
}

/// A renderer entry as it arrives over IPC. `None` mirrors a missing
/// or non-string field; a missing or non-number `time` arrives as
/// `NaN`.
#[derive(Clone, Copy, Debug)]
pub struct RendererEntry<'a> {
    pub level: Option<&'a str>,
    pub message: Option<&'a str>,
    pub time: f64,
}

/// An accepted entry, ready for the shared log.
#[derive(Clone, Debug, PartialEq)]
pub struct NormalizedEntry {
    pub time: f64,
    pub level: String,
    pub source: String,
    pub message: String,
}

/// Whether a renderer entry is recorded, and in what shape. Entries
/// are dropped while logging is off, when the level is not a known
/// one, and when the message is not a string. A finite `time` is kept
/// as sent and anything else becomes `now_ms`, the caller's
/// `Date.now()`; the source names the sending tab, and the message is
/// cut to [`DIAGNOSTIC_ENTRY_MAX_LENGTH`]. The cut counts Unicode
/// scalar values here where JavaScript counts UTF-16 code units; they
/// agree outside the astral plane.
pub fn normalize_renderer_entry(
    capturing: bool,
    entry: &RendererEntry,
    sender_id: i64,
    now_ms: f64,
) -> Option<NormalizedEntry> {
    if !capturing {
        return None;
    }
    let level = entry
        .level
        .filter(|level| DIAGNOSTIC_LOG_LEVELS.contains(level))?;
    let message = entry.message?;
    Some(NormalizedEntry {
        time: if entry.time.is_finite() {
            entry.time
        } else {
            now_ms
        },
        level: level.to_string(),
        source: format!("renderer {sender_id}"),
        message: message.chars().take(DIAGNOSTIC_ENTRY_MAX_LENGTH).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'a>(level: Option<&'a str>, message: Option<&'a str>, time: f64) -> RendererEntry<'a> {
        RendererEntry {
            level,
            message,
            time,
        }
    }

    #[test]
    fn toggling_to_the_current_state_does_nothing() {
        assert_eq!(logging_action(true, true), LoggingAction::None);
        assert_eq!(logging_action(false, false), LoggingAction::None);
        assert_eq!(logging_action(true, false), LoggingAction::StartCapture);
        assert_eq!(logging_action(false, true), LoggingAction::StopAndClear);
    }

    #[test]
    fn entries_are_dropped_while_logging_is_off_or_malformed() {
        let good = entry(Some("error"), Some("boom"), 1_000.0);
        assert_eq!(normalize_renderer_entry(false, &good, 7, 2_000.0), None);
        for malformed in [
            entry(None, Some("boom"), 1_000.0),
            entry(Some("trace"), Some("boom"), 1_000.0),
            entry(Some("Error"), Some("boom"), 1_000.0),
            entry(Some("error"), None, 1_000.0),
        ] {
            assert_eq!(normalize_renderer_entry(true, &malformed, 7, 2_000.0), None);
        }
    }

    #[test]
    fn accepted_entries_keep_a_finite_time_and_name_the_tab() {
        let normalized = normalize_renderer_entry(
            true,
            &entry(Some("warn"), Some("slow"), 1_500.0),
            7,
            2_000.0,
        )
        .unwrap();
        assert_eq!(
            normalized,
            NormalizedEntry {
                time: 1_500.0,
                level: "warn".to_string(),
                source: "renderer 7".to_string(),
                message: "slow".to_string(),
            }
        );
        for time in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let normalized =
                normalize_renderer_entry(true, &entry(Some("log"), Some("hi"), time), 3, 2_000.0)
                    .unwrap();
            assert_eq!(normalized.time, 2_000.0);
        }
    }

    #[test]
    fn long_messages_are_cut_to_the_entry_limit() {
        let long = "x".repeat(DIAGNOSTIC_ENTRY_MAX_LENGTH + 10);
        let normalized =
            normalize_renderer_entry(true, &entry(Some("log"), Some(&long), 0.0), 1, 0.0).unwrap();
        assert_eq!(normalized.message.len(), DIAGNOSTIC_ENTRY_MAX_LENGTH);
        let exact = "y".repeat(DIAGNOSTIC_ENTRY_MAX_LENGTH);
        let normalized =
            normalize_renderer_entry(true, &entry(Some("log"), Some(&exact), 0.0), 1, 0.0).unwrap();
        assert_eq!(normalized.message, exact);
    }
}
