//! Port of the pure decisions in
//! `src/renderer/components/Settings/AddOns/AiSlopListSettings.vue`.
//!
//! Caller boundary: rendering the section and switch row, the store
//! getters, resolving translation keys, and formatting the counts and
//! date (`formatNumber`, `formatShortDateTime`) stay with the caller.
//! This module holds the keys and which status line shows.

/// Section title key, also the switch row's section.
pub const TITLE_KEY: &str = "Settings.AiSList Settings.AiSList Settings";
/// Icon of the section and of the switch row.
pub const ICON: [&str; 2] = ["fac", "robot-slash"];
/// The setting the switch row toggles.
pub const SETTING: &str = "useAiSlopList";
/// Switch row tooltip key.
pub const TOOLTIP_KEY: &str = "Settings.AiSList Settings.Hide AI Slop Channels Tooltip";
/// Switch row title key.
pub const SWITCH_TITLE_KEY: &str = "Settings.AiSList Settings.Hide AI Slop Channels";
/// Class of the status paragraph, announced with `aria-live="polite"`.
pub const STATUS_CLASS: &str = "aiSlopListStatus";

/// Which status the list is in, with the key the caller resolves. The
/// loaded variant carries the blocked and warned set sizes and the
/// already formatted fetch date, the three interpolation values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    FailedToDownload,
    Downloading,
    Loaded {
        blocked: usize,
        warned: usize,
        date: String,
    },
}

impl Status {
    /// The translation key for this status.
    pub fn key(&self) -> &'static str {
        match self {
            Status::FailedToDownload => "Settings.AiSList Settings.Failed to Download",
            Status::Downloading => "Settings.AiSList Settings.Downloading",
            Status::Loaded { .. } => "Settings.AiSList Settings.Loaded Status",
        }
    }
}

/// The status decision. A failed load wins even when nothing was ever
/// fetched; a `null` fetch time (never loaded, no failure yet) is still
/// downloading; otherwise the loaded counts and date show.
pub fn status(
    load_failed: bool,
    fetched_at: Option<f64>,
    blocked: usize,
    warned: usize,
    formatted_date: &str,
) -> Status {
    if load_failed {
        return Status::FailedToDownload;
    }
    if fetched_at.is_none() {
        return Status::Downloading;
    }
    Status::Loaded {
        blocked,
        warned,
        date: formatted_date.to_string(),
    }
}

/// Whether the status paragraph renders: `v-if="useAiSlopList && status"`,
/// so the setting must be on and the resolved status text non-empty.
pub fn shows_status(use_ai_slop_list: bool, status_text: &str) -> bool {
    use_ai_slop_list && !status_text.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_wins_over_never_fetched() {
        assert_eq!(status(true, None, 3, 1, "today"), Status::FailedToDownload);
        assert_eq!(
            status(true, Some(1_700_000_000_000.0), 3, 1, "today"),
            Status::FailedToDownload
        );
    }

    #[test]
    fn null_fetch_time_is_downloading() {
        assert_eq!(status(false, None, 0, 0, ""), Status::Downloading);
        assert_eq!(
            status(false, None, 0, 0, "").key(),
            "Settings.AiSList Settings.Downloading"
        );
    }

    #[test]
    fn loaded_carries_counts_and_date() {
        // A fetch time of 0 is not null, so it counts as loaded.
        let loaded = status(false, Some(0.0), 12, 4, "Jan 1, 1970");
        assert_eq!(
            loaded,
            Status::Loaded {
                blocked: 12,
                warned: 4,
                date: "Jan 1, 1970".to_string(),
            }
        );
        assert_eq!(loaded.key(), "Settings.AiSList Settings.Loaded Status");
    }

    #[test]
    fn status_shows_only_when_on_and_non_empty() {
        assert!(shows_status(true, "Loaded"));
        assert!(!shows_status(true, ""));
        assert!(!shows_status(false, "Loaded"));
        assert!(!shows_status(false, ""));
    }
}
