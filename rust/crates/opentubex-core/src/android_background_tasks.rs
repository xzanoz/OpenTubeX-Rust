//! Port of the pure orchestration decisions in
//! `src/renderer/startup/androidBackgroundTasks.js`: which tasks run for
//! each reason the hidden Android renderer loads, when a failed load must
//! stop the sync, and what the finished flag reports back to Android.
//!
//! Caller boundary: the Vuex store, datastores, i18n, notifications, and
//! every task itself (share actions, sync, comment-reply and Twitch
//! checks) stay with the caller. It runs them in the order
//! [`task_plan`] names, catches and logs where the source does, and
//! reports outcomes back through these decisions. No JavaScript unit
//! test covers this file directly, so the tests below follow the
//! branches of the source.

/// Why the hidden renderer loaded: the periodic job, the system share
/// menu, or Android syncing before it shows new notifications. An
/// unrecognized reason behaves like the periodic one in every comparison
/// the source makes (`!== 'notifications'`, `!== 'share'`), which
/// `Other` preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackgroundReason {
    Periodic,
    Share,
    Notifications,
    Other(String),
}

impl BackgroundReason {
    pub fn parse(reason: &str) -> Self {
        match reason {
            "periodic" => BackgroundReason::Periodic,
            "share" => BackgroundReason::Share,
            "notifications" => BackgroundReason::Notifications,
            other => BackgroundReason::Other(other.to_string()),
        }
    }

    fn is_notifications(&self) -> bool {
        matches!(self, BackgroundReason::Notifications)
    }

    fn is_share(&self) -> bool {
        matches!(self, BackgroundReason::Share)
    }
}

/// The tasks one run performs, in order. Loading settings, handling
/// restored app data, and loading the proxy settings always come first;
/// finishing (reporting back to Android) always comes last, even on
/// failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskPlan {
    /// Run the queued share actions. Skipped for the notifications
    /// reason, whose renderer must only sync; its failures are caught
    /// and logged, never fatal.
    pub run_share_actions: bool,
    /// Return right after the share actions: the share menu loads the
    /// renderer only for those.
    pub share_only: bool,
    /// Sync with the sync server. Runs for every reason but `share`.
    pub sync: bool,
    /// Check for comment replies and Twitch streams going live, in
    /// parallel with the sync. Skipped for `notifications`, which only
    /// syncs, and for `share`.
    pub background_checks: bool,
}

/// Which tasks a reason runs.
pub fn task_plan(reason: &BackgroundReason) -> TaskPlan {
    TaskPlan {
        run_share_actions: !reason.is_notifications(),
        share_only: reason.is_share(),
        sync: !reason.is_share(),
        background_checks: !reason.is_notifications() && !reason.is_share(),
    }
}

/// The `finishedSync` flag before anything runs: only the notifications
/// reason waits for its sync to decide it, because Android waits for
/// that renderer. Every other reason reports finished even if its sync
/// later fails, since the failures are caught per task.
pub fn initial_finished_sync(reason: &BackgroundReason) -> bool {
    !reason.is_notifications()
}

/// How a run's `finishedSync` settles once the sync task ends.
/// `sync_outcome` is `Some(true)` when it synced, `Some(false)` when it
/// skipped, and `None` when it failed (the `.catch(() => false)`).
/// Only the notifications reason takes the sync's word for it.
pub fn settled_finished_sync(reason: &BackgroundReason, sync_outcome: Option<bool>) -> bool {
    if reason.is_notifications() {
        sync_outcome.unwrap_or(false)
    } else {
        initial_finished_sync(reason)
    }
}

/// The error a settings load failure throws. The loaders report failures
/// instead of throwing, and syncing default data would look like
/// deleting the library, which pauses automatic sync.
pub const SETTINGS_LOAD_ERROR: &str = "Unable to load the settings";

/// Whether the run may continue after `grabUserSettings`:
/// `hasExistingSettings === null` means the settings failed to load.
/// Both `true` (existing settings) and `false` (a fresh install)
/// continue.
pub fn settings_loaded(has_existing_settings: Option<bool>) -> bool {
    has_existing_settings.is_some()
}

/// The sync settings the gate reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncSettings {
    pub sync_server_enabled: bool,
    /// `syncServerToken`: `None` or empty is falsy and blocks the sync.
    pub has_sync_server_token: bool,
    pub sync_server_auto_sync: bool,
    /// `isSyncReasonEnabled(settings, 'automatic')`, resolved by the
    /// caller.
    pub automatic_reason_enabled: bool,
}

/// What the sync task does before loading anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncGate {
    /// Automatic sync was turned off without cancelling the task: the
    /// caller cancels the periodic sync task
    /// (`setPeriodicBackgroundTask('sync', false)`) and the sync reports
    /// that it did not sync.
    CancelPeriodicTask,
    /// Load the library and sync.
    Proceed,
}

/// The sync task's gate: every condition must hold.
pub fn sync_gate(settings: &SyncSettings) -> SyncGate {
    if !settings.sync_server_enabled
        || !settings.has_sync_server_token
        || !settings.sync_server_auto_sync
        || !settings.automatic_reason_enabled
    {
        SyncGate::CancelPeriodicTask
    } else {
        SyncGate::Proceed
    }
}

/// The error a library load failure throws. A library that failed to
/// load must not sync, as its data would look deleted.
pub const LIBRARY_LOAD_ERROR: &str = "Unable to load the library";

/// Whether the library loaded well enough to sync:
/// `profilesLoaded === null || !historyLoaded || !playlistsReady` fails.
/// The playlists dispatch's own result is not read; readiness comes from
/// the store state.
pub fn library_loaded(
    profiles_loaded: Option<bool>,
    history_loaded: bool,
    playlists_ready: bool,
) -> bool {
    profiles_loaded.is_some() && history_loaded && playlists_ready
}

/// Whether the sync actually synced, rather than skipping or failing
/// quietly as while offline: the last-sync timestamp moved forward.
/// Pairing or disconnecting resets it instead, and an unchanged or
/// backwards (or `NaN`) timestamp reports no sync.
pub fn sync_happened(last_sync_at_before: f64, last_sync_at_after: f64) -> bool {
    last_sync_at_after > last_sync_at_before
}

/// What the notification-sync callback does when a check wants fresh
/// read/watched state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationSyncAction {
    /// The initial sync is still running, or the library never loaded:
    /// reuse the initial sync's promise.
    ReuseInitialSync,
    /// Run another background sync (`syncSyncServerInBackground(true)`),
    /// then suppress watched notifications in a `finally`.
    SyncAgain,
}

/// `setAndroidNotificationSync`'s callback decision. The checks show what
/// they find once a sync brought what other devices read, removed, or
/// watched, also when a long check finds something later, or after the
/// first sync failed, for example while offline.
pub fn notification_sync_action(
    initial_sync_ended: bool,
    library_loaded: bool,
) -> NotificationSyncAction {
    if !initial_sync_ended || !library_loaded {
        NotificationSyncAction::ReuseInitialSync
    } else {
        NotificationSyncAction::SyncAgain
    }
}

/// What a re-run background sync dispatch resolved to, for the
/// `!= null` test: `null` or nothing (`undefined`) means it skipped the
/// sync, as while offline. Any other value, including `false`, counts
/// as synced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncDispatchResult {
    Null,
    Undefined,
    Value(bool),
}

/// Whether the re-run sync counts as having synced.
pub fn resync_happened(result: SyncDispatchResult) -> bool {
    !matches!(
        result,
        SyncDispatchResult::Null | SyncDispatchResult::Undefined
    )
}

/// One queued share action, reduced to the fields the runner branches
/// on. `runs_hidden` is the entry's `runsHidden`: `None` when absent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareActionEntry {
    pub runs_hidden: Option<bool>,
    /// The entry's scope, already normalized by the caller's
    /// `shareActionScope`.
    pub scope: String,
}

/// Whether an entry runs in the hidden renderer: only an explicit
/// `runsHidden === false` keeps it for the app, which runs the ones
/// hidden renderers failed at too often.
pub fn runs_here(entry: &ShareActionEntry) -> bool {
    entry.runs_hidden != Some(false)
}

/// The error a profile load failure throws while running share actions.
pub const PROFILES_LOAD_ERROR: &str = "Unable to load the profiles";

/// The error a playlist load failure throws while running share actions
/// in one scope.
pub const PLAYLISTS_LOAD_ERROR: &str = "Unable to load the playlists";

/// The scopes the share actions run in, in first-seen order: the
/// `new Set(actions.map(...))` of the entries that run here. Actions run
/// in the data of the profile the app showed when they were queued, one
/// scope at a time, returning to the shared data afterwards.
pub fn share_action_scopes(entries: &[ShareActionEntry]) -> Vec<String> {
    let mut scopes: Vec<String> = Vec::new();
    for entry in entries.iter().filter(|entry| runs_here(entry)) {
        if !scopes.contains(&entry.scope) {
            scopes.push(entry.scope.clone());
        }
    }
    scopes
}

/// The drain predicate for one scope: the entry runs here and belongs to
/// this scope. Entries for other scopes wait for their turn, and
/// entries the app must run are left queued.
pub fn drains_in_scope(entry: &ShareActionEntry, scope: &str) -> bool {
    runs_here(entry) && entry.scope == scope
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(runs_hidden: Option<bool>, scope: &str) -> ShareActionEntry {
        ShareActionEntry {
            runs_hidden,
            scope: scope.to_string(),
        }
    }

    #[test]
    fn reasons_parse_and_unknown_acts_like_periodic() {
        assert_eq!(
            BackgroundReason::parse("periodic"),
            BackgroundReason::Periodic
        );
        assert_eq!(BackgroundReason::parse("share"), BackgroundReason::Share);
        assert_eq!(
            BackgroundReason::parse("notifications"),
            BackgroundReason::Notifications
        );
        let other = BackgroundReason::parse("manual");
        assert_eq!(other, BackgroundReason::Other("manual".to_string()));
        assert_eq!(task_plan(&other), task_plan(&BackgroundReason::Periodic));
    }

    #[test]
    fn task_plans_per_reason() {
        assert_eq!(
            task_plan(&BackgroundReason::Periodic),
            TaskPlan {
                run_share_actions: true,
                share_only: false,
                sync: true,
                background_checks: true,
            }
        );
        assert_eq!(
            task_plan(&BackgroundReason::Share),
            TaskPlan {
                run_share_actions: true,
                share_only: true,
                sync: false,
                background_checks: false,
            }
        );
        assert_eq!(
            task_plan(&BackgroundReason::Notifications),
            TaskPlan {
                run_share_actions: false,
                share_only: false,
                sync: true,
                background_checks: false,
            }
        );
    }

    #[test]
    fn finished_sync_only_waits_for_the_notifications_sync() {
        assert!(initial_finished_sync(&BackgroundReason::Periodic));
        assert!(initial_finished_sync(&BackgroundReason::Share));
        assert!(!initial_finished_sync(&BackgroundReason::Notifications));

        // Notifications reports the sync's outcome, failure included.
        assert!(settled_finished_sync(
            &BackgroundReason::Notifications,
            Some(true)
        ));
        assert!(!settled_finished_sync(
            &BackgroundReason::Notifications,
            Some(false)
        ));
        assert!(!settled_finished_sync(
            &BackgroundReason::Notifications,
            None
        ));
        // Other reasons report finished whatever the sync did.
        assert!(settled_finished_sync(&BackgroundReason::Periodic, None));
        assert!(settled_finished_sync(
            &BackgroundReason::Periodic,
            Some(false)
        ));
    }

    #[test]
    fn settings_must_load_before_anything_syncs() {
        assert!(settings_loaded(Some(true)));
        assert!(settings_loaded(Some(false)));
        assert!(!settings_loaded(None));
        assert_eq!(SETTINGS_LOAD_ERROR, "Unable to load the settings");
    }

    #[test]
    fn sync_gate_needs_every_condition() {
        let all = SyncSettings {
            sync_server_enabled: true,
            has_sync_server_token: true,
            sync_server_auto_sync: true,
            automatic_reason_enabled: true,
        };
        assert_eq!(sync_gate(&all), SyncGate::Proceed);
        for settings in [
            SyncSettings {
                sync_server_enabled: false,
                ..all
            },
            SyncSettings {
                has_sync_server_token: false,
                ..all
            },
            SyncSettings {
                sync_server_auto_sync: false,
                ..all
            },
            SyncSettings {
                automatic_reason_enabled: false,
                ..all
            },
        ] {
            assert_eq!(sync_gate(&settings), SyncGate::CancelPeriodicTask);
        }
        assert_eq!(
            sync_gate(&SyncSettings::default()),
            SyncGate::CancelPeriodicTask
        );
    }

    #[test]
    fn library_must_load_before_it_syncs() {
        assert!(library_loaded(Some(true), true, true));
        assert!(!library_loaded(None, true, true));
        assert!(!library_loaded(Some(true), false, true));
        assert!(!library_loaded(Some(true), true, false));
        assert_eq!(LIBRARY_LOAD_ERROR, "Unable to load the library");
    }

    #[test]
    fn sync_happened_only_when_the_timestamp_moves_forward() {
        assert!(sync_happened(100.0, 200.0));
        assert!(!sync_happened(100.0, 100.0));
        assert!(!sync_happened(200.0, 100.0));
        assert!(!sync_happened(f64::NAN, 200.0));
        assert!(!sync_happened(100.0, f64::NAN));
    }

    #[test]
    fn notification_sync_reuses_the_initial_sync_until_it_ends() {
        assert_eq!(
            notification_sync_action(false, true),
            NotificationSyncAction::ReuseInitialSync
        );
        assert_eq!(
            notification_sync_action(true, false),
            NotificationSyncAction::ReuseInitialSync
        );
        assert_eq!(
            notification_sync_action(false, false),
            NotificationSyncAction::ReuseInitialSync
        );
        assert_eq!(
            notification_sync_action(true, true),
            NotificationSyncAction::SyncAgain
        );
    }

    #[test]
    fn resync_counts_anything_but_null_or_undefined() {
        assert!(!resync_happened(SyncDispatchResult::Null));
        assert!(!resync_happened(SyncDispatchResult::Undefined));
        assert!(resync_happened(SyncDispatchResult::Value(true)));
        // false != null in JavaScript, so even a false result counts.
        assert!(resync_happened(SyncDispatchResult::Value(false)));
    }

    #[test]
    fn share_actions_run_here_unless_explicitly_not() {
        assert!(runs_here(&entry(None, "main")));
        assert!(runs_here(&entry(Some(true), "main")));
        assert!(!runs_here(&entry(Some(false), "main")));
    }

    #[test]
    fn share_scopes_are_deduped_in_first_seen_order() {
        let entries = vec![
            entry(None, "profile-a"),
            entry(Some(true), "profile-b"),
            entry(None, "profile-a"),
            // Left for the app: its scope does not appear.
            entry(Some(false), "profile-c"),
            entry(None, "profile-b"),
        ];
        assert_eq!(
            share_action_scopes(&entries),
            vec!["profile-a".to_string(), "profile-b".to_string()]
        );
        assert!(share_action_scopes(&[]).is_empty());
        assert!(share_action_scopes(&[entry(Some(false), "x")]).is_empty());
    }

    #[test]
    fn drain_predicate_matches_scope_and_hidden_flag() {
        assert!(drains_in_scope(&entry(None, "a"), "a"));
        assert!(!drains_in_scope(&entry(None, "b"), "a"));
        assert!(!drains_in_scope(&entry(Some(false), "a"), "a"));
        assert_eq!(PROFILES_LOAD_ERROR, "Unable to load the profiles");
        assert_eq!(PLAYLISTS_LOAD_ERROR, "Unable to load the playlists");
    }
}
