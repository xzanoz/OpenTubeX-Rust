//! Port of the pure logic in
//! `src/renderer/components/Settings/Advanced/DiagnosticsSettings.vue`:
//! the three report buttons, their busy state, and the saved file's
//! name and toasts.
//!
//! Caller boundary: the Vue template, the store, building the report,
//! clipboard and file-picker writes, and translation stay with the
//! caller. This module decides when the buttons are disabled, how
//! `busy` moves through each action, and what each outcome shows.

/// One button in the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticsButton {
    pub label_key: &'static str,
    pub icon: &'static str,
}

/// Copy, save, and clear, in display order.
pub const BUTTONS: [DiagnosticsButton; 3] = [
    DiagnosticsButton {
        label_key: "Settings.Diagnostics.Copy Report",
        icon: "copy",
    },
    DiagnosticsButton {
        label_key: "Settings.Diagnostics.Save Report",
        icon: "file-arrow-down",
    },
    DiagnosticsButton {
        label_key: "Settings.Diagnostics.Clear Log",
        icon: "trash",
    },
];

/// All three buttons share one disabled rule: busy, or diagnostic
/// logging off. The logging switch itself is never disabled here.
pub fn buttons_disabled(busy: bool, diagnostic_logging: bool) -> bool {
    busy || !diagnostic_logging
}

/// The busy flag as copy and save move it. Both set it before the
/// await and clear it in a `finally`, so it resets on success and on
/// failure alike. Neither guards against re-entry itself; the
/// disabled buttons are the only guard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BusyState {
    pub busy: bool,
}

impl BusyState {
    pub fn begin_copy(&mut self) {
        self.busy = true;
    }

    pub fn finish_copy(&mut self) {
        self.busy = false;
    }

    pub fn begin_save(&mut self) {
        self.busy = true;
    }

    pub fn finish_save(&mut self) {
        self.busy = false;
    }

    /// Clearing the log never touches `busy`, so its button stays
    /// enabled while it runs and the other two do too.
    pub fn begin_clear(&mut self) {}

    pub fn finish_clear(&mut self) {}
}

/// What copying shows: the success message key, and nothing on
/// failure, where the rejection propagates with `busy` still reset.
pub const COPY_SUCCESS_KEY: &str = "Settings.Diagnostics.Report Copied";

/// The saved report's file name: the ISO timestamp with every colon
/// and dot turned into a dash, so `2026-12-22T10:01:02.345Z` becomes
/// `opentubex-diagnostics-2026-12-22T10-01-02-345Z.txt`. Other
/// characters, including existing dashes, pass through.
pub fn report_file_name(iso_timestamp: &str) -> String {
    let stamped: String = iso_timestamp
        .chars()
        .map(|c| if c == ':' || c == '.' { '-' } else { c })
        .collect();
    format!("opentubex-diagnostics-{stamped}.txt")
}

/// Arguments the save passes to the file picker besides the name and
/// the report builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavePickerArgs {
    pub description_key: &'static str,
    pub mime_type: &'static str,
    pub extension: &'static str,
    pub id: &'static str,
    pub start_in: &'static str,
}

pub const SAVE_PICKER: SavePickerArgs = SavePickerArgs {
    description_key: "Settings.Diagnostics.Report File",
    mime_type: "text/plain",
    extension: ".txt",
    id: "diagnostic-report",
    start_in: "downloads",
};

/// A toast the component asks for: message key or built text, icon,
/// and display time when it overrides the default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub message: String,
    pub icon: &'static str,
    pub time_ms: Option<u32>,
}

/// Saving: a written file toasts success, a cancelled picker
/// (`saved` false) stays silent.
pub fn save_outcome_toast(saved: bool) -> Option<Toast> {
    saved.then(|| Toast {
        message: "Settings.Diagnostics.Report Saved".to_string(),
        icon: "check",
        time_ms: None,
    })
}

/// A failed save toasts the failure key, a colon, and the error as
/// JavaScript stringifies it (the caller supplies that text, e.g.
/// `Error: denied`), for five seconds with the error icon. The
/// component also logs the failure to the console.
pub fn save_failure_toast(failure_label: &str, error_text: &str) -> Toast {
    Toast {
        message: format!("{failure_label}: {error_text}"),
        icon: "circle-exclamation",
        time_ms: Some(5000),
    }
}

/// The failure label's translation key.
pub const SAVE_FAILED_KEY: &str = "Settings.Diagnostics.Save Failed";

/// Clearing toasts once the log is cleared. There is no error path:
/// a rejected clear shows nothing and propagates.
pub fn clear_toast() -> Toast {
    Toast {
        message: "Settings.Diagnostics.Log Cleared Message".to_string(),
        icon: "trash",
        time_ms: None,
    }
}

/// The section's own strings: title, description, and the switch.
pub const SECTION_TITLE_KEY: &str = "Settings.Diagnostics.Diagnostics";
pub const SECTION_ICON: &str = "wrench";
pub const DESCRIPTION_KEY: &str = "Settings.Diagnostics.Description";
pub const SWITCH_SETTING: &str = "diagnosticLogging";
pub const SWITCH_TITLE_KEY: &str = "Settings.Diagnostics.Enable Logging";
pub const SWITCH_ICON: &str = "file-lines";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_disable_together() {
        assert!(!buttons_disabled(false, true));
        assert!(buttons_disabled(true, true));
        assert!(buttons_disabled(false, false));
        assert!(buttons_disabled(true, false));
        assert_eq!(BUTTONS.len(), 3);
        assert_eq!(BUTTONS[2].icon, "trash");
    }

    #[test]
    fn copy_and_save_move_busy_clear_does_not() {
        let mut state = BusyState::default();
        state.begin_copy();
        assert!(state.busy);
        state.finish_copy();
        assert!(!state.busy);
        state.begin_save();
        assert!(state.busy);
        state.finish_save();
        assert!(!state.busy);
        // Clear leaves the flag exactly as it found it, both ways.
        state.begin_clear();
        assert!(!state.busy);
        state.finish_clear();
        assert!(!state.busy);
        state.busy = true;
        state.begin_clear();
        state.finish_clear();
        assert!(state.busy);
    }

    #[test]
    fn file_name_dashes_colons_and_dots() {
        assert_eq!(
            report_file_name("2026-12-22T10:01:02.345Z"),
            "opentubex-diagnostics-2026-12-22T10-01-02-345Z.txt"
        );
        // No colons or dots: unchanged apart from the wrapper.
        assert_eq!(
            report_file_name("20261222"),
            "opentubex-diagnostics-20261222.txt"
        );
        assert_eq!(report_file_name(""), "opentubex-diagnostics-.txt");
        assert_eq!(report_file_name("a.b:c"), "opentubex-diagnostics-a-b-c.txt");
    }

    #[test]
    fn save_toasts_only_when_written_or_failed() {
        let toast = save_outcome_toast(true).expect("saved toasts");
        assert_eq!(toast.icon, "check");
        assert_eq!(toast.time_ms, None);
        // A cancelled picker is silent.
        assert_eq!(save_outcome_toast(false), None);
        let failure = save_failure_toast("Save failed", "Error: denied");
        assert_eq!(failure.message, "Save failed: Error: denied");
        assert_eq!(failure.time_ms, Some(5000));
    }

    #[test]
    fn clear_and_picker_constants() {
        assert_eq!(clear_toast().icon, "trash");
        assert_eq!(SAVE_PICKER.mime_type, "text/plain");
        assert_eq!(SAVE_PICKER.extension, ".txt");
        assert_eq!(SWITCH_SETTING, "diagnosticLogging");
    }
}
