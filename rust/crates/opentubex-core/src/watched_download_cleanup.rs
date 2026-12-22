//! Port of the pure decisions in `src/renderer/startup/watchedDownloadCleanup.js`.
//!
//! Caller boundary: local storage, the store, Web Locks, yt-dlp, toasts
//! and window focus stay with the caller. It lists storage keys, performs
//! removals and reports their outcomes; the watched-download rules
//! themselves live in `watchedDownloads.js` (ported separately) and their
//! verdicts arrive here as values. No JavaScript unit test covers this
//! file, so the tests below follow the source branches.

/// Downloads waiting to be removed keep a storage key of their own, so
/// windows that add and remove different downloads at once keep each
/// other's.
pub const PENDING_STORAGE_PREFIX: &str = "listenedEpisodeCleanupPending:";

/// The storage key marking a download as waiting to be removed.
pub fn pending_key(id: i64) -> String {
    format!("{PENDING_STORAGE_PREFIX}{id}")
}

/// What writing a pending mark does: set the key to `"1"`, or remove it.
pub fn pending_write(id: i64, pending: bool) -> (String, Option<&'static str>) {
    (pending_key(id), pending.then_some("1"))
}

/// The pending download IDs among storage keys, as `readPending` reads
/// them: keys with the prefix, the rest parsed with `Number(...)` and
/// kept when it is an integer. That keeps `Number("")` as 0, trims
/// whitespace, and accepts hex, exponents and trailing `.0`.
pub fn parse_pending_ids<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<i64> {
    keys.into_iter()
        .filter_map(|key| key.strip_prefix(PENDING_STORAGE_PREFIX))
        .filter_map(parse_js_number_integer)
        .collect()
}

fn parse_js_number_integer(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).ok()? as f64
    } else {
        text.parse::<f64>().ok()?
    };
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 {
        Some(value as i64)
    } else {
        None
    }
}

/// Whether a history write is captured for cleanup comparison: a single
/// non-bulk subscription-history update while cleanup is enabled.
/// Marking the whole history as watched can write a single entry too, so
/// bulk writes are excluded by their flag, not their size.
pub fn captures_history_write(
    action_type: &str,
    record_count: Option<usize>,
    bulk: bool,
    cleanup_enabled: bool,
) -> bool {
    action_type == "updateSubscriptionHistory"
        && record_count == Some(1)
        && !bulk
        && cleanup_enabled
}

/// The lock a removal runs under: the media's exclusive Web Lock when
/// locks exist and the download has a history ID, else no lock. The
/// caller supplies the prefix from `watchedDownloads.js`.
pub fn removal_lock_name(
    locks_available: bool,
    media_lock_prefix: &str,
    history_id: Option<&str>,
) -> Option<String> {
    match (locks_available, history_id) {
        (true, Some(history_id)) => Some(format!("{media_lock_prefix}{history_id}")),
        _ => None,
    }
}

/// What a removal attempt's verdict means, folding in the removal result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovalOutcome {
    /// The download still downloads; wait for it to complete, keeping the
    /// pending mark.
    WaitForDownload,
    /// Keep the download; clear the pending mark.
    Keep,
    /// Removed; clear the pending mark, drop the record, toast.
    Removed,
    /// Removal failed and its files are already gone; clear the mark.
    FailedFilesGone,
    /// Removal failed; keep the mark for a later start.
    FailedRetryLater,
}

/// The verdict of `watchedDownloadAction`, as the source spells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchedAction {
    Wait,
    Keep,
    Remove,
}

pub fn removal_outcome(
    action: WatchedAction,
    removed: bool,
    availability_missing: bool,
) -> RemovalOutcome {
    match action {
        WatchedAction::Wait => RemovalOutcome::WaitForDownload,
        WatchedAction::Keep => RemovalOutcome::Keep,
        WatchedAction::Remove if removed => RemovalOutcome::Removed,
        WatchedAction::Remove if availability_missing => RemovalOutcome::FailedFilesGone,
        WatchedAction::Remove => RemovalOutcome::FailedRetryLater,
    }
}

impl RemovalOutcome {
    /// Whether the pending mark is cleared.
    pub fn clears_pending(self) -> bool {
        matches!(
            self,
            RemovalOutcome::Keep | RemovalOutcome::Removed | RemovalOutcome::FailedFilesGone
        )
    }
}

/// Which removed-download toast shows, and with what title: the history
/// names the episode like its feed, so its title wins over the
/// download's; an empty history title falls back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemovalToast {
    ListenedEpisode { title: String },
    WatchedVideo { title: String },
}

pub fn removal_toast(
    is_rss_episode: bool,
    history_title: Option<&str>,
    download_title: &str,
) -> RemovalToast {
    let title = history_title
        .filter(|title| !title.is_empty())
        .unwrap_or(download_title)
        .to_string();
    if is_rss_episode {
        RemovalToast::ListenedEpisode { title }
    } else {
        RemovalToast::WatchedVideo { title }
    }
}

/// Whether pending removals run on a trigger: when cleanup becomes
/// enabled (including at startup), and on window focus on desktop, where
/// only a focused window removes downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupTrigger {
    CleanupEnabled,
    WindowFocus { is_electron: bool },
}

pub fn runs_pending(trigger: CleanupTrigger, cleanup_enabled: bool) -> bool {
    match trigger {
        CleanupTrigger::CleanupEnabled => cleanup_enabled,
        CleanupTrigger::WindowFocus { is_electron } => is_electron && cleanup_enabled,
    }
}

/// The cleanup service's bookkeeping: started once, and the downloads
/// this window waits on, waits to finish downloading, or retries.
#[derive(Clone, Debug, Default)]
pub struct WatchedDownloadCleanup {
    started: bool,
    waiting: Vec<i64>,
    downloading: Vec<i64>,
    retries: Vec<i64>,
}

/// What asking to remove a download does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginRemoval {
    /// Run the removal.
    Proceed,
    /// A removal is already running; retry once it finishes.
    RetryAfter,
}

/// What follows a finished removal attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterRemoval {
    /// It completed while this window read its history entry.
    RemoveAgainCompleted,
    /// The window was focused again while its removal failed, and the
    /// download is still pending.
    RemoveAgainRetry,
    Nothing,
}

impl WatchedDownloadCleanup {
    pub fn new() -> Self {
        WatchedDownloadCleanup::default()
    }

    /// Starts the service; only the first call does.
    pub fn start(&mut self) -> bool {
        if self.started {
            return false;
        }
        self.started = true;
        true
    }

    /// Marks downloads pending and returns the ones to remove; an empty
    /// list marks and removes nothing.
    pub fn remove_watched(&mut self, ids: &[i64]) -> Vec<(String, Option<&'static str>)> {
        ids.iter().map(|id| pending_write(*id, true)).collect()
    }

    pub fn begin_removal(&mut self, id: i64) -> BeginRemoval {
        if self.waiting.contains(&id) {
            if !self.retries.contains(&id) {
                self.retries.push(id);
            }
            return BeginRemoval::RetryAfter;
        }
        self.waiting.push(id);
        BeginRemoval::Proceed
    }

    /// Records that a download waits for its own completion.
    pub fn wait_for_download(&mut self, id: i64) {
        if !self.downloading.contains(&id) {
            self.downloading.push(id);
        }
    }

    /// A download completed: remove it now when this window was waiting
    /// for exactly that.
    pub fn download_completed(&mut self, id: i64) -> bool {
        take(&mut self.downloading, id)
    }

    /// Whether a store mutation is the completion this window waits for:
    /// an upserted download record with status `completed`.
    pub fn mutation_completes(&mut self, mutation_type: &str, status: &str, id: i64) -> bool {
        mutation_type == "upsertYtDlpDownload"
            && status == "completed"
            && self.download_completed(id)
    }

    /// Ends a removal attempt and decides the follow-up, in source order:
    /// completion during the attempt first, then a queued retry that is
    /// still pending.
    pub fn finish_removal(
        &mut self,
        id: i64,
        record_completed: bool,
        still_pending: bool,
    ) -> AfterRemoval {
        take(&mut self.waiting, id);
        if record_completed && take(&mut self.downloading, id) {
            AfterRemoval::RemoveAgainCompleted
        } else if take(&mut self.retries, id) && still_pending {
            AfterRemoval::RemoveAgainRetry
        } else {
            AfterRemoval::Nothing
        }
    }
}

fn take(ids: &mut Vec<i64>, id: i64) -> bool {
    match ids.iter().position(|held| *held == id) {
        Some(index) => {
            ids.remove(index);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_keys_round_trip() {
        assert_eq!(pending_key(42), "listenedEpisodeCleanupPending:42");
        assert_eq!(
            pending_write(42, true),
            ("listenedEpisodeCleanupPending:42".to_string(), Some("1"))
        );
        assert_eq!(pending_write(42, false).1, None);
        let keys = [
            "listenedEpisodeCleanupPending:42",
            "other:7",
            "listenedEpisodeCleanupPending:-3",
            "listenedEpisodeCleanupPending:abc",
            "listenedEpisodeCleanupPending:1.5",
            "listenedEpisodeCleanupPending:",
            "listenedEpisodeCleanupPending: 12 ",
            "listenedEpisodeCleanupPending:0x10",
            "listenedEpisodeCleanupPending:1e3",
            "listenedEpisodeCleanupPending:12.0",
            "listenedEpisodeCleanupPending:Infinity",
        ];
        assert_eq!(parse_pending_ids(keys), [42, -3, 0, 12, 16, 1000, 12]);
    }

    #[test]
    fn history_capture_gate() {
        assert!(captures_history_write(
            "updateSubscriptionHistory",
            Some(1),
            false,
            true
        ));
        assert!(!captures_history_write(
            "updateSubscriptionHistory",
            Some(2),
            false,
            true
        ));
        assert!(!captures_history_write(
            "updateSubscriptionHistory",
            Some(1),
            true,
            true
        ));
        assert!(!captures_history_write(
            "updateSubscriptionHistory",
            None,
            false,
            true
        ));
        assert!(!captures_history_write("other", Some(1), false, true));
        assert!(!captures_history_write(
            "updateSubscriptionHistory",
            Some(1),
            false,
            false
        ));
    }

    #[test]
    fn lock_name_needs_locks_and_history() {
        assert_eq!(
            removal_lock_name(true, "media:", Some("abc")),
            Some("media:abc".to_string())
        );
        assert_eq!(removal_lock_name(false, "media:", Some("abc")), None);
        assert_eq!(removal_lock_name(true, "media:", None), None);
    }

    #[test]
    fn removal_outcomes() {
        assert_eq!(
            removal_outcome(WatchedAction::Wait, false, false),
            RemovalOutcome::WaitForDownload
        );
        assert_eq!(
            removal_outcome(WatchedAction::Keep, false, false),
            RemovalOutcome::Keep
        );
        assert_eq!(
            removal_outcome(WatchedAction::Remove, true, true),
            RemovalOutcome::Removed
        );
        assert_eq!(
            removal_outcome(WatchedAction::Remove, false, true),
            RemovalOutcome::FailedFilesGone
        );
        assert_eq!(
            removal_outcome(WatchedAction::Remove, false, false),
            RemovalOutcome::FailedRetryLater
        );
        assert!(!RemovalOutcome::WaitForDownload.clears_pending());
        assert!(!RemovalOutcome::FailedRetryLater.clears_pending());
        assert!(RemovalOutcome::Keep.clears_pending());
        assert!(RemovalOutcome::Removed.clears_pending());
        assert!(RemovalOutcome::FailedFilesGone.clears_pending());
    }

    #[test]
    fn toast_title_prefers_history() {
        assert_eq!(
            removal_toast(true, Some("Feed episode"), "file.mp3"),
            RemovalToast::ListenedEpisode {
                title: "Feed episode".to_string()
            }
        );
        assert_eq!(
            removal_toast(false, Some(""), "Video"),
            RemovalToast::WatchedVideo {
                title: "Video".to_string()
            }
        );
        assert_eq!(
            removal_toast(false, None, "Video"),
            RemovalToast::WatchedVideo {
                title: "Video".to_string()
            }
        );
    }

    #[test]
    fn triggers() {
        assert!(runs_pending(CleanupTrigger::CleanupEnabled, true));
        assert!(!runs_pending(CleanupTrigger::CleanupEnabled, false));
        assert!(runs_pending(
            CleanupTrigger::WindowFocus { is_electron: true },
            true
        ));
        assert!(!runs_pending(
            CleanupTrigger::WindowFocus { is_electron: false },
            true
        ));
        assert!(!runs_pending(
            CleanupTrigger::WindowFocus { is_electron: true },
            false
        ));
    }

    #[test]
    fn service_starts_once_and_marks_pending() {
        let mut cleanup = WatchedDownloadCleanup::new();
        assert!(cleanup.start());
        assert!(!cleanup.start());
        assert_eq!(cleanup.remove_watched(&[]), Vec::new());
        assert_eq!(cleanup.remove_watched(&[1, 2]).len(), 2);
    }

    #[test]
    fn concurrent_removal_retries_after() {
        let mut cleanup = WatchedDownloadCleanup::new();
        assert_eq!(cleanup.begin_removal(1), BeginRemoval::Proceed);
        assert_eq!(cleanup.begin_removal(1), BeginRemoval::RetryAfter);
        assert_eq!(
            cleanup.finish_removal(1, false, true),
            AfterRemoval::RemoveAgainRetry
        );
        // The retry was consumed; a plain finish does nothing.
        assert_eq!(cleanup.begin_removal(1), BeginRemoval::Proceed);
        assert_eq!(
            cleanup.finish_removal(1, false, true),
            AfterRemoval::Nothing
        );
    }

    #[test]
    fn retry_without_pending_mark_does_nothing() {
        let mut cleanup = WatchedDownloadCleanup::new();
        cleanup.begin_removal(1);
        cleanup.begin_removal(1);
        assert_eq!(
            cleanup.finish_removal(1, false, false),
            AfterRemoval::Nothing
        );
    }

    #[test]
    fn completion_during_removal_wins_over_retry() {
        let mut cleanup = WatchedDownloadCleanup::new();
        cleanup.begin_removal(1);
        cleanup.begin_removal(1);
        cleanup.wait_for_download(1);
        assert_eq!(
            cleanup.finish_removal(1, true, true),
            AfterRemoval::RemoveAgainCompleted
        );
    }

    #[test]
    fn completed_mutation_removes_waited_download_once() {
        let mut cleanup = WatchedDownloadCleanup::new();
        cleanup.wait_for_download(1);
        assert!(!cleanup.mutation_completes("upsertYtDlpDownload", "downloading", 1));
        assert!(!cleanup.mutation_completes("other", "completed", 1));
        assert!(cleanup.mutation_completes("upsertYtDlpDownload", "completed", 1));
        assert!(!cleanup.mutation_completes("upsertYtDlpDownload", "completed", 1));
    }
}
