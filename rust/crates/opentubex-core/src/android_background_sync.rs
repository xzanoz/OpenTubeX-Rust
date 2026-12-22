//! Port of the pure state and decisions in
//! `src/renderer/helpers/androidBackgroundSync.js`.
//!
//! Caller boundary: the native BackgroundSync plugin, promises and timers,
//! app visibility, and delivering or suppressing notifications stay with
//! the caller. This module holds the renderer reason, the periodic-task
//! enablement, the sync-before-notifications reuse window, and the
//! delivery payload decisions.

/// Checks that run together share one sync for this long.
pub const NOTIFICATION_SYNC_REUSE_MS: f64 = 60_000.0;
/// A sync taking longer than this stops blocking the notifications, which
/// show anyway; the sync is reported as not having synced.
pub const NOTIFICATION_SYNC_TIMEOUT_MS: f64 = 120_000.0;
/// Native plugin name registered for background work.
pub const PLUGIN_NAME: &str = "BackgroundSync";
/// Window event for the app window losing focus.
pub const WINDOW_BLUR_EVENT: &str = "opentubex:android-window-blur";

/// Whether this page is the hidden renderer the periodic job loads, rather
/// than the app: the plugin exists and the native side marked the page.
pub fn is_background_renderer(plugin_present: bool, marker_present: bool) -> bool {
    plugin_present && marker_present
}

/// Why the hidden renderer was loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererReason {
    Periodic,
    Share,
    Notifications,
}

impl RendererReason {
    /// Unknown reasons are the periodic job, as in the original.
    pub fn from_name(name: &str) -> RendererReason {
        match name {
            "share" => RendererReason::Share,
            "notifications" => RendererReason::Notifications,
            _ => RendererReason::Periodic,
        }
    }
}

/// Payload telling the periodic job the hidden renderer's tasks ended.
/// `synced` is false only when loaded to sync before notifications and the
/// sync did not happen.
pub fn finish_payload(synced: Option<bool>) -> bool {
    synced.unwrap_or(true)
}

/// Tasks of the periodic job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodicTask {
    Sync,
    CommentReplies,
    TwitchLive,
}

impl PeriodicTask {
    pub fn as_str(self) -> &'static str {
        match self {
            PeriodicTask::Sync => "sync",
            PeriodicTask::CommentReplies => "commentReplies",
            PeriodicTask::TwitchLive => "twitchLive",
        }
    }

    fn index(self) -> usize {
        match self {
            PeriodicTask::Sync => 0,
            PeriodicTask::CommentReplies => 1,
            PeriodicTask::TwitchLive => 2,
        }
    }
}

/// Which periodic tasks the native side was last told about. A task never
/// sent is unknown, which differs from both on and off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnabledTasks {
    sent: [Option<bool>; 3],
}

impl EnabledTasks {
    pub fn new() -> EnabledTasks {
        EnabledTasks { sent: [None; 3] }
    }

    /// Turns a task on or off. Returns the state to send to the plugin, or
    /// `None` when there is no plugin or it was already told this state.
    pub fn set(
        &mut self,
        plugin_present: bool,
        task: PeriodicTask,
        enabled: bool,
    ) -> Option<(PeriodicTask, bool)> {
        if !plugin_present || self.sent[task.index()] == Some(enabled) {
            return None;
        }
        self.sent[task.index()] = Some(enabled);
        Some((task, enabled))
    }

    /// A failed send is forgotten, so the next call sends it again, unless
    /// a newer state replaced it meanwhile.
    pub fn send_failed(&mut self, task: PeriodicTask, enabled: bool) {
        if self.sent[task.index()] == Some(enabled) {
            self.sent[task.index()] = None;
        }
    }
}

/// Registered periodic tasks and whether the native listener exists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeriodicTasks {
    count: usize,
}

impl PeriodicTasks {
    pub fn new() -> PeriodicTasks {
        PeriodicTasks { count: 0 }
    }

    /// Registers a task. Returns whether the caller must add the native
    /// `sync` listener, which happens once, for the first task. Without
    /// the plugin nothing is registered.
    pub fn add(&mut self, plugin_present: bool) -> bool {
        if !plugin_present {
            return false;
        }
        let first = self.count == 0;
        self.count += 1;
        first
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

/// What a wake of the hidden app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// Android found notifications and waits for this sync alone.
    SyncBeforeNotifications,
    /// Run every periodic task, then end the wake.
    RunPeriodicTasks,
}

pub fn wake(before_notifications: bool) -> Wake {
    if before_notifications {
        Wake::SyncBeforeNotifications
    } else {
        Wake::RunPeriodicTasks
    }
}

/// What asking for a sync before notifications does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncRequest {
    /// No sync was set: resolves false at once.
    NoSync,
    /// A sync is already running: share its result.
    JoinRunning,
    /// A sync finished within the reuse window: resolves true at once.
    ReuseRecent,
    /// Start the sync, giving up after the timeout.
    Start,
}

/// Sync-before-notifications state: the set sync, the running one, and when
/// one last succeeded.
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationSync {
    has_sync: bool,
    running: bool,
    synced_at: f64,
}

impl Default for NotificationSync {
    fn default() -> NotificationSync {
        NotificationSync::new()
    }
}

impl NotificationSync {
    pub fn new() -> NotificationSync {
        NotificationSync {
            has_sync: false,
            running: false,
            synced_at: f64::NEG_INFINITY,
        }
    }

    pub fn set_sync(&mut self) {
        self.has_sync = true;
    }

    /// Records a sync that ran without this helper, which notifications
    /// found soon after can rely on. Ignored while a sync is running.
    pub fn mark_synced(&mut self, now: f64) {
        if !self.running {
            self.synced_at = now;
        }
    }

    pub fn request(&mut self, now: f64) -> SyncRequest {
        if !self.has_sync {
            return SyncRequest::NoSync;
        }
        if self.running {
            return SyncRequest::JoinRunning;
        }
        if now - self.synced_at < NOTIFICATION_SYNC_REUSE_MS {
            return SyncRequest::ReuseRecent;
        }
        self.running = true;
        SyncRequest::Start
    }

    /// The running sync ended. Only a sync that actually synced starts the
    /// reuse window; a failed, skipped, or timed-out one leaves the next
    /// check to try again. Returns the result to resolve with.
    pub fn finish(&mut self, synced: bool, now: f64) -> bool {
        self.running = false;
        if synced {
            self.synced_at = now;
        }
        synced
    }
}

/// Only a literal `true` from the sync counts as synced; anything else,
/// including a timeout fallback, does not.
pub fn sync_result(synced: Option<bool>) -> bool {
    synced == Some(true)
}

/// Whether delivering a notification first syncs: the hidden renderer and
/// a hidden app are no longer kept current by the live sync.
pub fn syncs_before_delivery(is_background_renderer: bool, app_hidden: bool) -> bool {
    is_background_renderer || app_hidden
}

/// Delivery flags from the notification mode at show time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub silent: bool,
    pub history: bool,
    pub system: bool,
}

pub fn delivery(silent: Option<bool>, mode: &str) -> Delivery {
    Delivery {
        silent: silent == Some(true),
        history: mode == "both" || mode == "inApp",
        system: mode == "both" || mode == "system",
    }
}

/// What releasing a background-work hold does with the begin result: end
/// the hold it returned, or nothing when beginning failed or there is no
/// plugin (the release is then a no-op from the start).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldRelease<T> {
    End(T),
    Nothing,
}

pub fn hold_release<T>(plugin_present: bool, begin_result: Option<T>) -> HoldRelease<T> {
    if !plugin_present {
        return HoldRelease::Nothing;
    }
    match begin_result {
        Some(hold) => HoldRelease::End(hold),
        None => HoldRelease::Nothing,
    }
}

/// Whether suppressing notifications reaches the plugin. Without it the
/// call is a silent no-op; failures are logged and swallowed either way.
pub fn suppress_reaches_plugin(plugin_present: bool) -> bool {
    plugin_present
}

/// Whether the window-blur listener is registered.
pub fn listens_for_window_blur(plugin_present: bool) -> bool {
    plugin_present
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_and_reason_decisions() {
        assert!(is_background_renderer(true, true));
        assert!(!is_background_renderer(false, true));
        assert!(!is_background_renderer(true, false));
        assert_eq!(RendererReason::from_name("share"), RendererReason::Share);
        assert_eq!(
            RendererReason::from_name("notifications"),
            RendererReason::Notifications
        );
        assert_eq!(
            RendererReason::from_name("periodic"),
            RendererReason::Periodic
        );
        assert_eq!(RendererReason::from_name(""), RendererReason::Periodic);
        assert!(finish_payload(None));
        assert!(!finish_payload(Some(false)));
    }

    #[test]
    fn enabled_tasks_send_once_and_retry_after_failure() {
        let mut tasks = EnabledTasks::new();
        assert_eq!(tasks.set(false, PeriodicTask::Sync, true), None);
        assert_eq!(
            tasks.set(true, PeriodicTask::Sync, true),
            Some((PeriodicTask::Sync, true))
        );
        assert_eq!(tasks.set(true, PeriodicTask::Sync, true), None);
        assert_eq!(
            tasks.set(true, PeriodicTask::Sync, false),
            Some((PeriodicTask::Sync, false))
        );
        // The failed "on" send must not forget the newer "off".
        tasks.send_failed(PeriodicTask::Sync, true);
        assert_eq!(tasks.set(true, PeriodicTask::Sync, false), None);
        tasks.send_failed(PeriodicTask::Sync, false);
        assert_eq!(
            tasks.set(true, PeriodicTask::Sync, false),
            Some((PeriodicTask::Sync, false))
        );
        // Tasks are independent.
        assert_eq!(
            tasks.set(true, PeriodicTask::TwitchLive, true),
            Some((PeriodicTask::TwitchLive, true))
        );
    }

    #[test]
    fn periodic_listener_registers_once() {
        let mut tasks = PeriodicTasks::new();
        assert!(!tasks.add(false));
        assert_eq!(tasks.count(), 0);
        assert!(tasks.add(true));
        assert!(!tasks.add(true));
        assert_eq!(tasks.count(), 2);
        assert_eq!(wake(true), Wake::SyncBeforeNotifications);
        assert_eq!(wake(false), Wake::RunPeriodicTasks);
    }

    #[test]
    fn sync_reuse_window_and_retry_after_failure() {
        let mut sync = NotificationSync::new();
        assert_eq!(sync.request(0.0), SyncRequest::NoSync);
        sync.set_sync();
        assert_eq!(sync.request(1_000.0), SyncRequest::Start);
        assert_eq!(sync.request(2_000.0), SyncRequest::JoinRunning);
        assert!(!sync.finish(false, 3_000.0));
        // A failed sync leaves the next check to try again at once.
        assert_eq!(sync.request(3_001.0), SyncRequest::Start);
        assert!(sync.finish(true, 10_000.0));
        assert_eq!(sync.request(69_999.0), SyncRequest::ReuseRecent);
        // The window is strict: exactly a minute later syncs again.
        assert_eq!(sync.request(70_000.0), SyncRequest::Start);
    }

    #[test]
    fn mark_synced_is_ignored_while_running() {
        let mut sync = NotificationSync::new();
        sync.set_sync();
        sync.mark_synced(5_000.0);
        assert_eq!(sync.request(6_000.0), SyncRequest::ReuseRecent);
        assert_eq!(sync.request(100_000.0), SyncRequest::Start);
        sync.mark_synced(100_001.0);
        assert!(!sync.finish(false, 100_002.0));
        // The mark during the run did not start a reuse window.
        assert_eq!(sync.request(100_003.0), SyncRequest::Start);
    }

    #[test]
    fn delivery_flags_follow_the_mode() {
        assert_eq!(
            delivery(Some(true), "both"),
            Delivery {
                silent: true,
                history: true,
                system: true
            }
        );
        assert_eq!(
            delivery(None, "inApp"),
            Delivery {
                silent: false,
                history: true,
                system: false
            }
        );
        assert_eq!(
            delivery(Some(false), "system"),
            Delivery {
                silent: false,
                history: false,
                system: true
            }
        );
        assert_eq!(
            delivery(None, "off"),
            Delivery {
                silent: false,
                history: false,
                system: false
            }
        );
        assert!(syncs_before_delivery(true, false));
        assert!(syncs_before_delivery(false, true));
        assert!(!syncs_before_delivery(false, false));
        assert!(sync_result(Some(true)));
        assert!(!sync_result(Some(false)));
        assert!(!sync_result(None));
    }

    #[test]
    fn hold_release_ends_only_a_begun_hold() {
        assert_eq!(hold_release(true, Some(7)), HoldRelease::End(7));
        assert_eq!(hold_release::<u32>(true, None), HoldRelease::Nothing);
        assert_eq!(hold_release(false, Some(7)), HoldRelease::Nothing);
        assert!(suppress_reaches_plugin(true));
        assert!(!suppress_reaches_plugin(false));
        assert!(listens_for_window_blur(true));
        assert!(!listens_for_window_blur(false));
    }
}
