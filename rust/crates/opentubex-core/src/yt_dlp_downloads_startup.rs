//! Port of `src/renderer/startup/ytDlpDownloads.js`: attaching the
//! yt-dlp download listeners once at startup and loading the
//! existing download list.
//!
//! Caller boundary: the store, timers, toasts, notification history,
//! the buffered-event source (`ytDlpDownloadEvents.js`), and starting
//! the watched-download cleanup stay with the caller. This module
//! decides which status reports batch, which toast and notification
//! a finished download raises, and which downloads the initial list
//! commits. There is no JavaScript unit test for this module; the
//! tests below come from the source branches.

/// How long running-download progress waits before it commits, so
/// reports from several downloads update the lists together.
pub const DOWNLOAD_PROGRESS_BATCH_MS: u64 = 200;

/// The download fields the startup wiring reads. `files_len` is
/// `download.files?.length`, `automatic` is `download.automatic`
/// (only exactly `true` counts), and `video_id`/`mode` feed the
/// notification target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub id: i64,
    pub status: String,
    pub files_len: Option<usize>,
    pub automatic: Option<bool>,
    pub title: String,
    pub error_message: Option<String>,
    pub video_id: Option<String>,
    pub mode: Option<String>,
}

impl Download {
    fn is_running(&self) -> bool {
        self.status == "downloading"
    }

    fn finished(&self) -> Option<bool> {
        match self.status.as_str() {
            "completed" => Some(true),
            "failed" => Some(false),
            _ => None,
        }
    }
}

/// Where status and removal events come from: the events buffered
/// before startup, or the live listeners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventSource {
    Buffered,
    Live,
}

pub fn event_source(buffering: bool) -> EventSource {
    if buffering {
        EventSource::Buffered
    } else {
        EventSource::Live
    }
}

/// What to do with one status report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusAction {
    /// Hold it in the pending map until the batch timer fires.
    BatchProgress,
    /// Commit `upsertYtDlpDownload` at once.
    CommitNow,
}

/// The toast for a finished download: a translation key, the title
/// it interpolates (when the key takes one), and its icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedToast {
    pub message_key: &'static str,
    pub title: Option<String>,
    pub icon: [&'static str; 2],
}

/// The bell notification recorded on Capacitor for a finished
/// download. The caller builds the target from `completed`,
/// `video_id`, `download_id`, and `mode` (`getDownloadTarget`),
/// translates `title_key`, uses the toast message as the body, and
/// attaches the thumbnail when `thumbnail_video_id` is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedNotification {
    pub completed: bool,
    pub title_key: &'static str,
    pub video_id: Option<String>,
    pub download_id: i64,
    pub mode: Option<String>,
    pub thumbnail_video_id: Option<String>,
}

/// Everything one status report asks the caller to do. Releasing
/// the automatic-download schedule happens for every report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusOutcome {
    pub action: StatusAction,
    /// Start the batch timer; only the first batched report of a
    /// batch asks, later ones reuse the running timer (`??=`).
    pub schedule_timer: bool,
    pub release_automatic_schedule: bool,
    pub toast: Option<FinishedToast>,
    pub notification: Option<FinishedNotification>,
}

/// The startup wiring's state: started once, the removed download
/// IDs, and the pending progress batch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct YtDlpDownloadsStartup {
    started: bool,
    removed_ids: Vec<i64>,
    pending: Vec<Download>,
    timer_active: bool,
}

impl YtDlpDownloadsStartup {
    pub fn new() -> Self {
        Self::default()
    }

    /// `startYtDlpDownloads`: the first call attaches the listeners
    /// and loads the list; later calls do nothing. The flag is set
    /// before any wiring, so a failure still counts as started.
    pub fn start(&mut self) -> bool {
        if self.started {
            return false;
        }
        self.started = true;
        true
    }

    pub fn is_started(&self) -> bool {
        self.started
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// One `downloadStatus` report. `stored` is the download as the
    /// store currently holds it, used when no progress for it is
    /// already pending. `is_capacitor` gates the bell notification.
    pub fn handle_status(
        &mut self,
        download: Download,
        stored: Option<&Download>,
        is_capacitor: bool,
    ) -> StatusOutcome {
        let previous = self
            .pending
            .iter()
            .find(|pending| pending.id == download.id)
            .or(stored);
        // Only running downloads report progress. Queue moves and
        // other changes keep their status too, but show at once.
        // Two missing `files` lengths compare equal in JavaScript
        // (`undefined === undefined`), and `Option` keeps that.
        let batch = download.is_running()
            && previous.is_some_and(|previous| {
                previous.is_running() && previous.files_len == download.files_len
            });
        let (action, schedule_timer) = if batch {
            match self
                .pending
                .iter_mut()
                .find(|pending| pending.id == download.id)
            {
                Some(pending) => *pending = download.clone(),
                None => self.pending.push(download.clone()),
            }
            let schedule = !self.timer_active;
            self.timer_active = true;
            (StatusAction::BatchProgress, schedule)
        } else {
            self.pending.retain(|pending| pending.id != download.id);
            (StatusAction::CommitNow, false)
        };

        let (toast, notification) = finished_messages(&download, is_capacitor);
        StatusOutcome {
            action,
            schedule_timer,
            release_automatic_schedule: true,
            toast,
            notification,
        }
    }

    /// The batch timer fired: commit each pending download whose
    /// stored status still matches (a refresh may have stored a
    /// newer status meanwhile), then clear the batch and the timer
    /// either way. `stored_status` looks a download up in the store.
    pub fn flush_progress(
        &mut self,
        stored_status: impl Fn(i64) -> Option<String>,
    ) -> Vec<Download> {
        self.timer_active = false;
        let pending = std::mem::take(&mut self.pending);
        pending
            .into_iter()
            .filter(|download| stored_status(download.id).as_deref() == Some(&download.status))
            .collect()
    }

    /// One `downloadsRemoved` report: the IDs whose notifications
    /// the caller removes and whose entries it commits away, in the
    /// order given, duplicates included. Removed IDs are remembered
    /// so the initial list cannot resurrect them, and their pending
    /// progress is dropped.
    pub fn handle_removed(&mut self, ids: &[i64]) -> Vec<i64> {
        for id in ids {
            if !self.removed_ids.contains(id) {
                self.removed_ids.push(*id);
            }
            self.pending.retain(|pending| pending.id != *id);
        }
        ids.to_vec()
    }

    pub fn was_removed(&self, id: i64) -> bool {
        self.removed_ids.contains(&id)
    }

    /// The initial list load resolved: commit every download that
    /// was not removed meanwhile, then mark the list loaded. A
    /// retried download has a new ID, so removed entries lead
    /// nowhere.
    pub fn initial_commits(&self, downloads: Vec<Download>) -> Vec<Download> {
        downloads
            .into_iter()
            .filter(|download| !self.was_removed(download.id))
            .collect()
    }
}

/// The store commit that ends the initial load, either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialLoadCommit {
    Loaded,
    LoadFailed,
}

pub fn initial_load_commit(loaded: bool) -> InitialLoadCommit {
    if loaded {
        InitialLoadCommit::Loaded
    } else {
        InitialLoadCommit::LoadFailed
    }
}

/// The toast and notification for a download that just finished, or
/// neither while it runs or when it was an automatic download.
fn finished_messages(
    download: &Download,
    is_capacitor: bool,
) -> (Option<FinishedToast>, Option<FinishedNotification>) {
    let Some(completed) = download.finished() else {
        return (None, None);
    };
    if download.automatic == Some(true) {
        return (None, None);
    }
    let toast = if completed {
        FinishedToast {
            message_key: "Downloads.Download Complete Template",
            title: Some(download.title.clone()),
            icon: ["fas", "download"],
        }
    } else if download.error_message.as_deref() == Some("ENOENT") {
        FinishedToast {
            message_key: "Downloads.yt-dlp Not Found",
            title: None,
            icon: ["fas", "circle-exclamation"],
        }
    } else {
        FinishedToast {
            message_key: "Downloads.Download Failed Template",
            title: Some(download.title.clone()),
            icon: ["fas", "circle-exclamation"],
        }
    };
    // The desktop app's main process keeps these in the bell, once
    // for every tab; only Capacitor records them here.
    let notification = is_capacitor.then(|| FinishedNotification {
        completed,
        title_key: if completed {
            "Downloads.Download Complete"
        } else {
            "Downloads.Download Failed"
        },
        video_id: download.video_id.clone(),
        download_id: download.id,
        mode: download.mode.clone(),
        thumbnail_video_id: download
            .video_id
            .clone()
            .filter(|video_id| !video_id.is_empty()),
    });
    (Some(toast), notification)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn download(id: i64, status: &str) -> Download {
        Download {
            id,
            status: status.to_string(),
            files_len: Some(1),
            automatic: None,
            title: "A video".to_string(),
            error_message: None,
            video_id: Some("abc".to_string()),
            mode: Some("video".to_string()),
        }
    }

    #[test]
    fn startup_runs_once() {
        let mut startup = YtDlpDownloadsStartup::new();
        assert!(!startup.is_started());
        assert!(startup.start());
        assert!(startup.is_started());
        assert!(!startup.start());
    }

    #[test]
    fn event_source_follows_buffering() {
        assert_eq!(event_source(true), EventSource::Buffered);
        assert_eq!(event_source(false), EventSource::Live);
    }

    #[test]
    fn running_progress_batches_and_schedules_one_timer() {
        let mut startup = YtDlpDownloadsStartup::new();
        let stored = download(1, "downloading");
        let first = startup.handle_status(download(1, "downloading"), Some(&stored), false);
        assert_eq!(first.action, StatusAction::BatchProgress);
        assert!(first.schedule_timer);
        assert!(first.release_automatic_schedule);
        assert_eq!(first.toast, None);

        // The next report finds the pending one and reuses the timer.
        let second = startup.handle_status(download(1, "downloading"), None, false);
        assert_eq!(second.action, StatusAction::BatchProgress);
        assert!(!second.schedule_timer);
        assert_eq!(startup.pending_count(), 1);
    }

    #[test]
    fn first_running_report_without_a_previous_commits_at_once() {
        let mut startup = YtDlpDownloadsStartup::new();
        let outcome = startup.handle_status(download(1, "downloading"), None, false);
        assert_eq!(outcome.action, StatusAction::CommitNow);
        assert!(!outcome.schedule_timer);
        assert_eq!(startup.pending_count(), 0);
    }

    #[test]
    fn a_files_change_shows_at_once() {
        let mut startup = YtDlpDownloadsStartup::new();
        let mut stored = download(1, "downloading");
        stored.files_len = Some(1);
        let mut report = download(1, "downloading");
        report.files_len = Some(2);
        let outcome = startup.handle_status(report, Some(&stored), false);
        assert_eq!(outcome.action, StatusAction::CommitNow);
    }

    #[test]
    fn two_missing_files_lengths_still_batch() {
        // `undefined === undefined` in the original.
        let mut startup = YtDlpDownloadsStartup::new();
        let mut stored = download(1, "downloading");
        stored.files_len = None;
        let mut report = download(1, "downloading");
        report.files_len = None;
        let outcome = startup.handle_status(report, Some(&stored), false);
        assert_eq!(outcome.action, StatusAction::BatchProgress);

        // Missing against present does not.
        let mut startup = YtDlpDownloadsStartup::new();
        let outcome = startup.handle_status(download(1, "downloading"), Some(&stored), false);
        assert_eq!(outcome.action, StatusAction::CommitNow);
    }

    #[test]
    fn non_running_reports_commit_and_drop_pending_progress() {
        let mut startup = YtDlpDownloadsStartup::new();
        let stored = download(1, "downloading");
        startup.handle_status(download(1, "downloading"), Some(&stored), false);
        assert_eq!(startup.pending_count(), 1);
        let outcome = startup.handle_status(download(1, "paused"), Some(&stored), false);
        assert_eq!(outcome.action, StatusAction::CommitNow);
        assert_eq!(startup.pending_count(), 0);
        assert_eq!(outcome.toast, None);
    }

    #[test]
    fn flush_commits_only_still_matching_statuses() {
        let mut startup = YtDlpDownloadsStartup::new();
        for id in [1, 2, 3] {
            let stored = download(id, "downloading");
            startup.handle_status(download(id, "downloading"), Some(&stored), false);
        }
        let commits = startup.flush_progress(|id| match id {
            1 => Some("downloading".to_string()),
            // A refresh stored a newer status for 2; 3 is gone.
            2 => Some("completed".to_string()),
            _ => None,
        });
        let ids: Vec<_> = commits.iter().map(|download| download.id).collect();
        assert_eq!(ids, [1]);
        assert_eq!(startup.pending_count(), 0);

        // The timer cleared, so the next batch schedules again.
        let stored = download(1, "downloading");
        let outcome = startup.handle_status(download(1, "downloading"), Some(&stored), false);
        assert!(outcome.schedule_timer);
    }

    #[test]
    fn completed_download_toasts_with_its_title() {
        let mut startup = YtDlpDownloadsStartup::new();
        let outcome = startup.handle_status(download(1, "completed"), None, false);
        let toast = outcome.toast.expect("completed toast");
        assert_eq!(toast.message_key, "Downloads.Download Complete Template");
        assert_eq!(toast.title.as_deref(), Some("A video"));
        assert_eq!(toast.icon, ["fas", "download"]);
        assert_eq!(outcome.notification, None);
    }

    #[test]
    fn failed_download_toasts_and_enoent_names_the_missing_binary() {
        let mut startup = YtDlpDownloadsStartup::new();
        let outcome = startup.handle_status(download(1, "failed"), None, false);
        let toast = outcome.toast.expect("failed toast");
        assert_eq!(toast.message_key, "Downloads.Download Failed Template");
        assert_eq!(toast.title.as_deref(), Some("A video"));
        assert_eq!(toast.icon, ["fas", "circle-exclamation"]);

        let mut missing = download(2, "failed");
        missing.error_message = Some("ENOENT".to_string());
        let outcome = startup.handle_status(missing, None, false);
        let toast = outcome.toast.expect("enoent toast");
        assert_eq!(toast.message_key, "Downloads.yt-dlp Not Found");
        assert_eq!(toast.title, None);

        // The check is exact, and only on failure.
        let mut lower = download(3, "failed");
        lower.error_message = Some("enoent".to_string());
        let outcome = startup.handle_status(lower, None, false);
        assert_eq!(
            outcome.toast.expect("toast").message_key,
            "Downloads.Download Failed Template"
        );
        let mut completed = download(4, "completed");
        completed.error_message = Some("ENOENT".to_string());
        let outcome = startup.handle_status(completed, None, false);
        assert_eq!(
            outcome.toast.expect("toast").message_key,
            "Downloads.Download Complete Template"
        );
    }

    #[test]
    fn automatic_downloads_finish_quietly() {
        let mut startup = YtDlpDownloadsStartup::new();
        let mut automatic = download(1, "completed");
        automatic.automatic = Some(true);
        let outcome = startup.handle_status(automatic, None, true);
        assert_eq!(outcome.toast, None);
        assert_eq!(outcome.notification, None);

        // Only exactly `true` is automatic.
        let mut manual = download(2, "completed");
        manual.automatic = Some(false);
        let outcome = startup.handle_status(manual, None, false);
        assert!(outcome.toast.is_some());
    }

    #[test]
    fn capacitor_records_a_notification_with_a_thumbnail() {
        let mut startup = YtDlpDownloadsStartup::new();
        let outcome = startup.handle_status(download(7, "failed"), None, true);
        let notification = outcome.notification.expect("notification");
        assert!(!notification.completed);
        assert_eq!(notification.title_key, "Downloads.Download Failed");
        assert_eq!(notification.video_id.as_deref(), Some("abc"));
        assert_eq!(notification.download_id, 7);
        assert_eq!(notification.mode.as_deref(), Some("video"));
        assert_eq!(notification.thumbnail_video_id.as_deref(), Some("abc"));
    }

    #[test]
    fn notification_thumbnail_needs_a_non_empty_video_id() {
        let mut startup = YtDlpDownloadsStartup::new();
        let mut empty = download(1, "completed");
        empty.video_id = Some(String::new());
        let outcome = startup.handle_status(empty, None, true);
        let notification = outcome.notification.expect("notification");
        assert!(notification.completed);
        assert_eq!(notification.title_key, "Downloads.Download Complete");
        assert_eq!(notification.thumbnail_video_id, None);

        let mut missing = download(2, "completed");
        missing.video_id = None;
        missing.mode = None;
        let outcome = startup.handle_status(missing, None, true);
        let notification = outcome.notification.expect("notification");
        assert_eq!(notification.video_id, None);
        assert_eq!(notification.mode, None);
        assert_eq!(notification.thumbnail_video_id, None);
    }

    #[test]
    fn removed_downloads_drop_progress_and_stay_removed() {
        let mut startup = YtDlpDownloadsStartup::new();
        let stored = download(1, "downloading");
        startup.handle_status(download(1, "downloading"), Some(&stored), false);
        // Duplicates pass through to the caller, as in the original.
        assert_eq!(startup.handle_removed(&[1, 1, 2]), [1, 1, 2]);
        assert_eq!(startup.pending_count(), 0);
        assert!(startup.was_removed(1));
        assert!(startup.was_removed(2));
        assert!(!startup.was_removed(3));
    }

    #[test]
    fn initial_list_skips_removed_downloads() {
        let mut startup = YtDlpDownloadsStartup::new();
        startup.handle_removed(&[2]);
        let commits = startup.initial_commits(vec![
            download(1, "completed"),
            download(2, "completed"),
            download(3, "failed"),
        ]);
        let ids: Vec<_> = commits.iter().map(|download| download.id).collect();
        assert_eq!(ids, [1, 3]);
        assert_eq!(initial_load_commit(true), InitialLoadCommit::Loaded);
        assert_eq!(initial_load_commit(false), InitialLoadCommit::LoadFailed);
    }
}
