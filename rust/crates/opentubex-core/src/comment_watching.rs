//! Port of the pure decisions in
//! `src/renderer/components/CommentSection/commentWatching.js`.
//! There is no JavaScript unit test for this module, so the tests below
//! follow the branches of the source instead.
//!
//! Caller boundary: Vue reactivity and injection, i18n, finding/watching/
//! unwatching in storage (`commentReplyNotifications`), the notification
//! history support check, and showing the failure toast stay with the
//! caller, which passes the resolved values in.

/// Translation key for the bell button while watching.
pub const STOP_WATCHING_LABEL_KEY: &str = "Comments.Stop Watching for Replies";
/// Translation key for the bell button while not watching.
pub const WATCH_LABEL_KEY: &str = "Comments.Watch for Replies";
/// Translation key of the toast shown when watching fails.
pub const WATCH_FAILED_KEY: &str = "Comments.Watch Failed";

/// Whether the bell button is offered at all.
pub fn can_watch_comments(
    supports_notification_history: bool,
    watchable: bool,
    watching_enabled: bool,
) -> bool {
    supports_notification_history && watchable && watching_enabled
}

/// Whether this comment is watched: there must be a target and a stored
/// watched comment for it (`found_watched`).
pub fn is_comment_watched(has_target: bool, found_watched: bool) -> bool {
    has_target && found_watched
}

/// The bell button's label key.
pub fn watch_label_key(watched: bool) -> &'static str {
    if watched {
        STOP_WATCHING_LABEL_KEY
    } else {
        WATCH_LABEL_KEY
    }
}

/// What starting a toggle does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleStart {
    /// A toggle for this comment is already running; repeated clicks wait
    /// for it.
    AlreadyPending,
    /// There is no comment target to watch against.
    NoTarget,
    /// Unwatch the stored comment.
    Unwatch,
    /// Watch the comment.
    Watch,
}

/// What finishing a toggle reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleFinish {
    /// Nothing to tell the user.
    Silent,
    /// Show the watch-failed toast. Only a failed watch toasts; a failed
    /// unwatch (saved on this device, so it fails only when storage does)
    /// is only logged.
    WatchFailedToast,
}

/// The comments whose watching is changing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingWatches {
    // `(comment id, was watched when the toggle started)`.
    pending: Vec<(String, bool)>,
}

impl PendingWatches {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_pending(&self, comment_id: &str) -> bool {
        self.pending.iter().any(|(id, _)| id == comment_id)
    }

    /// Starts toggling `comment_id`. `watched` is whether a stored
    /// watched comment was found for it. A started toggle must be ended
    /// with [`PendingWatches::finish`], whatever the outcome.
    pub fn begin(&mut self, comment_id: &str, has_target: bool, watched: bool) -> ToggleStart {
        if self.is_pending(comment_id) {
            return ToggleStart::AlreadyPending;
        }
        if !has_target {
            return ToggleStart::NoTarget;
        }
        self.pending.push((comment_id.to_string(), watched));
        if watched {
            ToggleStart::Unwatch
        } else {
            ToggleStart::Watch
        }
    }

    /// Ends the toggle for `comment_id`. `failed` covers both a thrown
    /// error and, for a watch, the comment being gone (the source throws
    /// then). The pending mark is always removed.
    pub fn finish(&mut self, comment_id: &str, failed: bool) -> ToggleFinish {
        let watched = self
            .pending
            .iter()
            .position(|(id, _)| id == comment_id)
            .map(|index| self.pending.remove(index).1);
        match (failed, watched) {
            (true, Some(false)) => ToggleFinish::WatchFailedToast,
            _ => ToggleFinish::Silent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_watch_needs_all_three() {
        assert!(can_watch_comments(true, true, true));
        assert!(!can_watch_comments(false, true, true));
        assert!(!can_watch_comments(true, false, true));
        assert!(!can_watch_comments(true, true, false));
    }

    #[test]
    fn watched_and_label() {
        assert!(is_comment_watched(true, true));
        assert!(!is_comment_watched(false, true));
        assert!(!is_comment_watched(true, false));
        assert_eq!(watch_label_key(true), STOP_WATCHING_LABEL_KEY);
        assert_eq!(watch_label_key(false), WATCH_LABEL_KEY);
    }

    #[test]
    fn toggle_watch_then_unwatch() {
        let mut pending = PendingWatches::new();
        assert_eq!(pending.begin("c1", true, false), ToggleStart::Watch);
        assert!(pending.is_pending("c1"));
        // Repeated clicks wait for the running toggle.
        assert_eq!(
            pending.begin("c1", true, false),
            ToggleStart::AlreadyPending
        );
        assert_eq!(pending.finish("c1", false), ToggleFinish::Silent);
        assert!(!pending.is_pending("c1"));

        assert_eq!(pending.begin("c1", true, true), ToggleStart::Unwatch);
        assert_eq!(pending.finish("c1", false), ToggleFinish::Silent);
    }

    #[test]
    fn toggle_without_target_never_starts() {
        let mut pending = PendingWatches::new();
        assert_eq!(pending.begin("c1", false, false), ToggleStart::NoTarget);
        assert!(!pending.is_pending("c1"));
    }

    #[test]
    fn only_a_failed_watch_toasts_and_pending_always_clears() {
        let mut pending = PendingWatches::new();
        pending.begin("watch", true, false);
        assert_eq!(
            pending.finish("watch", true),
            ToggleFinish::WatchFailedToast
        );
        assert!(!pending.is_pending("watch"));

        pending.begin("unwatch", true, true);
        assert_eq!(pending.finish("unwatch", true), ToggleFinish::Silent);
        assert!(!pending.is_pending("unwatch"));
    }
}
