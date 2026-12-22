//! Port of the pure logic in
//! `src/renderer/components/DownloadLogPrompt/DownloadLogPrompt.vue`:
//! the log view states and the refresh cycle that keeps it current.
//!
//! Caller boundary: the Vue template, timers, the yt-dlp log read,
//! clipboard, scrolling, and translation stay with the caller. This
//! module owns the refresh bookkeeping (in-flight, pending, closed)
//! and decides what each read result changes.

/// How often a running download's log is re-read.
pub const REFRESH_INTERVAL_MS: u32 = 1000;
/// How close to the end, in pixels, still counts as following.
pub const FOLLOW_THRESHOLD_PX: f64 = 8.0;

/// Statuses during which the log keeps refreshing. Anything else,
/// including unknown statuses, is finished as far as the prompt is
/// concerned.
pub fn is_running(status: &str) -> bool {
    matches!(
        status,
        "preparing" | "downloading" | "processing" | "pausing"
    )
}

/// What the prompt body shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogView {
    /// No lines yet and the first read has not landed.
    Loading,
    /// No lines and a read already finished: the log is unavailable.
    Unavailable,
    /// The log exists but is empty.
    Empty,
    /// One block per line.
    Lines,
}

impl LogView {
    /// The message key for the placeholder states; lines have none.
    pub fn message_key(&self) -> Option<&'static str> {
        match self {
            LogView::Loading => Some("Downloads.Log.Loading"),
            LogView::Unavailable => Some("Downloads.Log.Unavailable"),
            LogView::Empty => Some("Downloads.Log.Empty"),
            LogView::Lines => None,
        }
    }
}

/// The view for the current lines and loaded flag.
pub fn log_view(lines: Option<&[String]>, loaded: bool) -> LogView {
    match lines {
        None if loaded => LogView::Unavailable,
        None => LogView::Loading,
        Some([]) => LogView::Empty,
        Some(_) => LogView::Lines,
    }
}

/// The copyable text: lines joined with newlines, empty when there
/// are none.
pub fn log_text(lines: Option<&[String]>) -> String {
    lines.map(|lines| lines.join("\n")).unwrap_or_default()
}

/// Copy is disabled exactly when the text is empty, so a log holding
/// one empty line cannot be copied, but two can (the text is `"\n"`).
pub fn copy_disabled(lines: Option<&[String]>) -> bool {
    log_text(lines).is_empty()
}

/// Whether the reader is following the end: no scroller counts as
/// following, and so does being within the threshold of the bottom,
/// including overscroll past it.
pub fn is_following(scroller: Option<(f64, f64, f64)>) -> bool {
    match scroller {
        None => true,
        Some((scroll_height, scroll_top, client_height)) => {
            scroll_height - scroll_top - client_height <= FOLLOW_THRESHOLD_PX
        }
    }
}

/// Whether a fresh read changes nothing worth re-rendering: both
/// sides are arrays of the same length with the same first and last
/// line. Middle lines are not compared, and two empty arrays match
/// (both ends are `undefined`); a non-array result never matches.
pub fn is_unchanged(result: Option<&[String]>, current: Option<&[String]>) -> bool {
    match (result, current) {
        (Some(result), Some(current)) => {
            result.len() == current.len()
                && result.last() == current.last()
                && result.first() == current.first()
        }
        _ => false,
    }
}

/// The prompt's refresh bookkeeping.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DownloadLog {
    pub lines: Option<Vec<String>>,
    pub loaded: bool,
    refreshing: bool,
    refresh_pending: bool,
    closed: bool,
}

/// What starting a refresh does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshStart {
    /// Read the log now.
    Read,
    /// A read is already in flight; remember to read again after it,
    /// because it may predate the last lines.
    Queued,
}

/// What finishing a refresh leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshFinish {
    /// Nothing queued, or the prompt closed meanwhile.
    Idle,
    /// A queued read starts immediately.
    ReadAgain,
}

/// What applying a read result changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// The prompt closed while reading; the result is dropped and
    /// `loaded` is left as it was.
    DroppedClosed,
    /// Same first and last line: keep the current lines, no scroll.
    Unchanged,
    /// New lines stored; scroll to the end if the reader was
    /// following and there is a log element to scroll.
    Updated { scroll_to_end: bool },
}

impl DownloadLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_refresh(&mut self) -> RefreshStart {
        if self.refreshing {
            self.refresh_pending = true;
            RefreshStart::Queued
        } else {
            self.refreshing = true;
            RefreshStart::Read
        }
    }

    /// The `finally` of a refresh: the in-flight flag clears, and a
    /// queued read runs at once unless the prompt closed. A pending
    /// flag left behind by closing is not cleared, as in the source.
    pub fn finish_refresh(&mut self) -> RefreshFinish {
        self.refreshing = false;
        if self.refresh_pending && !self.closed {
            self.refresh_pending = false;
            self.begin_refresh();
            RefreshFinish::ReadAgain
        } else {
            RefreshFinish::Idle
        }
    }

    /// Apply a successful read. `result` is `None` when the read
    /// returned a non-array. `following` is measured before the read.
    pub fn apply_result(&mut self, result: Option<Vec<String>>, following: bool) -> ApplyOutcome {
        if self.closed {
            return ApplyOutcome::DroppedClosed;
        }
        let unchanged = is_unchanged(result.as_deref(), self.lines.as_deref());
        self.loaded = true;
        if unchanged {
            return ApplyOutcome::Unchanged;
        }
        let has_lines = result.is_some();
        self.lines = result;
        ApplyOutcome::Updated {
            // Scrolling needs the rendered log element, which only
            // exists when lines are present.
            scroll_to_end: following && has_lines,
        }
    }

    /// A failed read marks the log loaded, so the placeholder turns
    /// from loading to unavailable. It does this even after closing,
    /// unlike a successful result.
    pub fn apply_error(&mut self) {
        self.loaded = true;
    }

    /// Unmounting: later results drop, timers are the caller's to
    /// clear.
    pub fn close(&mut self) {
        self.closed = true;
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Whether the next timed refresh should be scheduled: only
    /// while open and the download is still running.
    pub fn should_schedule(&self, status: &str) -> bool {
        !self.closed && is_running(status)
    }

    pub fn view(&self) -> LogView {
        log_view(self.lines.as_deref(), self.loaded)
    }
}

/// One timer firing: a hidden app skips the read and tries again next
/// interval; either way the caller reschedules afterwards.
pub fn timer_reads(app_hidden: bool) -> bool {
    !app_hidden
}

/// The running watcher: when the download stops, one last read picks
/// up the final lines, then scheduling re-evaluates. While it keeps
/// running there is no immediate read, only rescheduling.
pub fn on_running_change(is_running_now: bool) -> bool {
    !is_running_now
}

/// Footer buttons: copy, then close.
pub const COPY_LABEL_KEY: &str = "Copy";
pub const COPY_ICON: &str = "copy";
pub const COPY_SUCCESS_KEY: &str = "Downloads.Log.Copied";
pub const CLOSE_LABEL_KEY: &str = "Close";
pub const CLOSE_ICON: &str = "xmark";
pub const TITLE_KEY: &str = "Downloads.Log.Title";

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn running_statuses_are_the_active_four() {
        for status in ["preparing", "downloading", "processing", "pausing"] {
            assert!(is_running(status), "{status}");
        }
        for status in ["completed", "failed", "paused", "", "Downloading"] {
            assert!(!is_running(status), "{status}");
        }
    }

    #[test]
    fn view_states_follow_lines_and_loaded() {
        assert_eq!(log_view(None, false), LogView::Loading);
        assert_eq!(log_view(None, true), LogView::Unavailable);
        assert_eq!(log_view(Some(&[]), false), LogView::Empty);
        assert_eq!(log_view(Some(&lines(&["a"])), true), LogView::Lines);
        assert_eq!(LogView::Lines.message_key(), None);
        assert_eq!(
            LogView::Unavailable.message_key(),
            Some("Downloads.Log.Unavailable")
        );
    }

    #[test]
    fn copy_needs_non_empty_text() {
        assert!(copy_disabled(None));
        assert!(copy_disabled(Some(&[])));
        // One empty line joins to empty text.
        assert!(copy_disabled(Some(&lines(&[""]))));
        // Two empty lines join to a newline, which copies.
        assert!(!copy_disabled(Some(&lines(&["", ""]))));
        assert_eq!(log_text(Some(&lines(&["a", "b"]))), "a\nb");
    }

    #[test]
    fn following_threshold_includes_overscroll() {
        assert!(is_following(None));
        assert!(is_following(Some((1000.0, 600.0, 392.0))));
        assert!(!is_following(Some((1000.0, 600.0, 391.0))));
        assert!(is_following(Some((1000.0, 700.0, 400.0))));
        assert!(is_following(Some((100.0, 0.0, 400.0))));
    }

    #[test]
    fn unchanged_compares_only_the_ends() {
        let current = lines(&["a", "b", "c"]);
        assert!(is_unchanged(Some(&current), Some(&current)));
        // A different middle line still counts as unchanged.
        assert!(is_unchanged(Some(&lines(&["a", "x", "c"])), Some(&current)));
        assert!(!is_unchanged(Some(&lines(&["a", "b"])), Some(&current)));
        assert!(!is_unchanged(
            Some(&lines(&["z", "b", "c"])),
            Some(&current)
        ));
        assert!(is_unchanged(Some(&[]), Some(&[])));
        assert!(!is_unchanged(None, Some(&current)));
        assert!(!is_unchanged(Some(&current), None));
        assert!(!is_unchanged(None, None));
    }

    #[test]
    fn refresh_cycle_queues_one_reread() {
        let mut log = DownloadLog::new();
        assert_eq!(log.begin_refresh(), RefreshStart::Read);
        assert_eq!(log.begin_refresh(), RefreshStart::Queued);
        assert_eq!(log.begin_refresh(), RefreshStart::Queued);
        assert_eq!(log.finish_refresh(), RefreshFinish::ReadAgain);
        assert_eq!(log.finish_refresh(), RefreshFinish::Idle);
    }

    #[test]
    fn applying_results_and_errors() {
        let mut log = DownloadLog::new();
        assert_eq!(log.view(), LogView::Loading);
        assert_eq!(
            log.apply_result(Some(lines(&["a"])), true),
            ApplyOutcome::Updated {
                scroll_to_end: true
            }
        );
        assert_eq!(log.view(), LogView::Lines);
        // Same ends: unchanged, no scroll.
        assert_eq!(
            log.apply_result(Some(lines(&["a"])), true),
            ApplyOutcome::Unchanged
        );
        // A non-array result clears to unavailable and never scrolls.
        assert_eq!(
            log.apply_result(None, true),
            ApplyOutcome::Updated {
                scroll_to_end: false
            }
        );
        assert_eq!(log.view(), LogView::Unavailable);
        // Not following: no scroll even with new lines.
        assert_eq!(
            log.apply_result(Some(lines(&["b"])), false),
            ApplyOutcome::Updated {
                scroll_to_end: false
            }
        );
    }

    #[test]
    fn closing_drops_results_but_not_errors() {
        let mut log = DownloadLog::new();
        log.begin_refresh();
        log.begin_refresh();
        log.close();
        assert!(log.is_closed());
        assert_eq!(
            log.apply_result(Some(lines(&["a"])), true),
            ApplyOutcome::DroppedClosed
        );
        assert!(!log.loaded);
        // The queued read does not run after closing.
        assert_eq!(log.finish_refresh(), RefreshFinish::Idle);
        assert!(!log.should_schedule("downloading"));
        log.apply_error();
        assert!(log.loaded);
    }

    #[test]
    fn scheduling_and_watcher_rules() {
        let log = DownloadLog::new();
        assert!(log.should_schedule("pausing"));
        assert!(!log.should_schedule("completed"));
        assert!(timer_reads(false));
        assert!(!timer_reads(true));
        assert!(on_running_change(false));
        assert!(!on_running_change(true));
    }
}
