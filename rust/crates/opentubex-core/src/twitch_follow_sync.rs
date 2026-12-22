//! Port of the pure decisions in
//! `src/renderer/helpers/twitchFollowSync.js`, which keeps the
//! followed Twitch channels in step with the signed-in Twitch
//! account. Changes on Twitch come in at startup, on feed refresh,
//! and when sync is turned on; changes made here go out as they
//! happen.
//!
//! Caller boundary: the store, the account sync lock and state,
//! fetching and sending follows, toasts, and notifications stay
//! with the caller. This module holds when a sync runs, skips, or
//! resets, what a pending change does, and how the comparison base
//! moves after a sent change.

/// The cross-window lock name sync work runs under, so a sync never
/// reads Twitch while a follow from here is on its way.
pub const LOCK_NAME: &str = "opentubex-twitch-sync";

/// The setting the sync state is stored under.
pub const STATE_SETTING: &str = "twitchAccountSyncState";

/// The followed Twitch channels are hidden while the user doesn't
/// use Twitch, so the sync waits until they do again.
pub fn twitch_unused(twitch_enabled: bool) -> bool {
    !twitch_enabled
}

/// Whether the sign-in changed under a running sync, which aborts
/// it.
pub fn account_changed(current_sign_in_id: Option<&str>, sync_sign_in_id: &str) -> bool {
    current_sign_in_id != Some(sync_sign_in_id)
}

/// The initial sync state for one sign-in: no comparison base yet,
/// nothing pending, never synced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialState<'a> {
    pub key: &'a str,
    pub follows: Option<Vec<String>>,
    pub pending_follows: Vec<(String, bool)>,
    pub synced_at: i64,
}

pub fn initial_state(key: &str) -> InitialState<'_> {
    InitialState {
        key,
        follows: None,
        pending_follows: Vec::new(),
        synced_at: 0,
    }
}

/// What one sync run does before reading Twitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStep {
    /// No signed-in account; the run fails.
    NoAccount,
    /// Follow sync is off: reset any leftover state, so turning it
    /// on again starts over without the changes from meanwhile.
    ResetAndSkip,
    /// Follow sync is off and the state is already clean.
    Skip,
    /// Twitch is unused, or the last sync is too recent.
    Wait,
    /// Read Twitch and apply the difference.
    Run,
}

pub fn sync_step(
    has_account: bool,
    follow_sync_on: bool,
    synced_at: i64,
    pending_count: usize,
    twitch_unused: bool,
    now_ms: i64,
    if_older_than_ms: i64,
) -> SyncStep {
    if !has_account {
        SyncStep::NoAccount
    } else if !follow_sync_on {
        if synced_at != 0 || pending_count > 0 {
            SyncStep::ResetAndSkip
        } else {
            SyncStep::Skip
        }
    } else if twitch_unused || now_ms - synced_at < if_older_than_ms {
        SyncStep::Wait
    } else {
        SyncStep::Run
    }
}

/// Whether the feed refresh must wait for a follow sync first:
/// `None` without follow sync, an unused Twitch, or no account, so
/// the refresh need not wait; otherwise the sync runs without
/// waiting for other sync work and without refreshing the feed
/// itself.
pub fn sync_before_refresh(
    follow_sync_on: bool,
    twitch_unused: bool,
    has_account: bool,
) -> Option<()> {
    if follow_sync_on && !twitch_unused && has_account {
        Some(())
    } else {
        None
    }
}

/// Whether a follow or unfollow made here is mirrored to Twitch:
/// only signed in with follow sync on. Mirrored changes go out in
/// the order they were made.
pub fn mirror_allowed(has_account: bool, follow_sync_on: bool) -> bool {
    has_account && follow_sync_on
}

/// What sending one pending change does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingStep {
    /// Sync was turned off or the sign-in changed; the rest is no
    /// longer wanted on Twitch.
    Stop,
    /// Undone here while an earlier change was on its way; nothing
    /// needs sending, the entry just clears.
    ClearUndone,
    /// Send it.
    Send,
}

pub fn pending_step(
    follow_sync_on: bool,
    account_changed: bool,
    locally_followed: bool,
    pending_follow: bool,
) -> PendingStep {
    if !follow_sync_on || account_changed {
        PendingStep::Stop
    } else if locally_followed != pending_follow {
        PendingStep::ClearUndone
    } else {
        PendingStep::Send
    }
}

/// Whether the pruned pending list is saved back before sending:
/// changes undone here since need nothing sent.
pub fn pending_prune_saved(due_count: usize, pending_count: usize) -> bool {
    due_count != pending_count
}

/// The comparison base after one sent change: a sent follow joins
/// the base once, a sent unfollow leaves it. With no base yet the
/// base stays absent. The next sync then compares with Twitch as
/// it is after this change.
pub fn next_base(
    previous: Option<&[String]>,
    channel_id: &str,
    follow: bool,
) -> Option<Vec<String>> {
    previous.map(|previous| {
        if follow {
            let mut next: Vec<String> = Vec::new();
            for id in previous.iter().map(String::as_str).chain([channel_id]) {
                if !next.iter().any(|kept| kept == id) {
                    next.push(id.to_owned());
                }
            }
            next
        } else {
            previous
                .iter()
                .filter(|id| id.as_str() != channel_id)
                .cloned()
                .collect()
        }
    })
}

/// Whether applying the remote difference writes the followed
/// channels at all, and whether it then announces the sync.
pub fn difference_applies(added_count: usize, removed_count: usize) -> bool {
    added_count > 0 || removed_count > 0
}

/// Whether the feed refreshes after a sync: only when channels
/// were added and the caller asked for it.
pub fn feed_refreshed(added_channels: bool, refresh_feed: bool) -> bool {
    added_channels && refresh_feed
}

/// Whether a sync that applied additions still reports failure: the
/// additions are saved even when a pending change failed, and that
/// error is what the run reports.
pub fn run_reports_pending_error(pending_error: bool) -> bool {
    pending_error
}

/// The watch key that retriggers a sync: sign-in, follow-sync
/// setting, and whether Twitch is unused, one per line.
pub fn watch_key(sign_in_id: Option<&str>, follow_sync_on: bool, twitch_unused: bool) -> String {
    format!(
        "{}\n{}\n{}",
        sign_in_id.unwrap_or(""),
        follow_sync_on,
        twitch_unused
    )
}

/// Whether following a Twitch channel here also asks for the
/// notification permission: on Capacitor, with live notifications
/// on, because the streams of followed channels are announced.
pub fn notification_permission_requested(is_capacitor: bool, live_notifications_on: bool) -> bool {
    is_capacitor && live_notifications_on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_initial_state() {
        assert_eq!(LOCK_NAME, "opentubex-twitch-sync");
        assert_eq!(STATE_SETTING, "twitchAccountSyncState");
        let state = initial_state("sign-in-1");
        assert_eq!(state.key, "sign-in-1");
        assert_eq!(state.follows, None);
        assert!(state.pending_follows.is_empty());
        assert_eq!(state.synced_at, 0);
        assert!(twitch_unused(false));
        assert!(!twitch_unused(true));
        assert!(account_changed(None, "a"));
        assert!(account_changed(Some("b"), "a"));
        assert!(!account_changed(Some("a"), "a"));
    }

    #[test]
    fn sync_steps() {
        assert_eq!(
            sync_step(false, true, 0, 0, false, 100, 0),
            SyncStep::NoAccount
        );
        assert_eq!(
            sync_step(true, false, 50, 0, false, 100, 0),
            SyncStep::ResetAndSkip
        );
        assert_eq!(
            sync_step(true, false, 0, 2, false, 100, 0),
            SyncStep::ResetAndSkip
        );
        assert_eq!(sync_step(true, false, 0, 0, false, 100, 0), SyncStep::Skip);
        assert_eq!(sync_step(true, true, 0, 0, true, 100, 0), SyncStep::Wait);
        assert_eq!(sync_step(true, true, 90, 0, false, 100, 20), SyncStep::Wait);
        assert_eq!(sync_step(true, true, 90, 0, false, 100, 10), SyncStep::Run);
    }

    #[test]
    fn refresh_and_mirror_guards() {
        assert_eq!(sync_before_refresh(true, false, true), Some(()));
        assert_eq!(sync_before_refresh(false, false, true), None);
        assert_eq!(sync_before_refresh(true, true, true), None);
        assert_eq!(sync_before_refresh(true, false, false), None);
        assert!(mirror_allowed(true, true));
        assert!(!mirror_allowed(true, false));
        assert!(!mirror_allowed(false, true));
    }

    #[test]
    fn pending_steps_and_base() {
        assert_eq!(pending_step(false, false, true, true), PendingStep::Stop);
        assert_eq!(pending_step(true, true, true, true), PendingStep::Stop);
        assert_eq!(
            pending_step(true, false, false, true),
            PendingStep::ClearUndone
        );
        assert_eq!(pending_step(true, false, true, true), PendingStep::Send);
        assert!(pending_prune_saved(1, 2));
        assert!(!pending_prune_saved(2, 2));
        let base = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(
            next_base(Some(&base), "c", true),
            Some(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
        assert_eq!(next_base(Some(&base), "a", true), Some(base.clone()));
        assert_eq!(
            next_base(Some(&base), "a", false),
            Some(vec!["b".to_owned()])
        );
        assert_eq!(next_base(None, "a", true), None);
    }

    #[test]
    fn announcements_and_watch_key() {
        assert!(difference_applies(1, 0));
        assert!(difference_applies(0, 1));
        assert!(!difference_applies(0, 0));
        assert!(feed_refreshed(true, true));
        assert!(!feed_refreshed(true, false));
        assert!(!feed_refreshed(false, true));
        assert!(run_reports_pending_error(true));
        assert!(!run_reports_pending_error(false));
        assert_eq!(watch_key(Some("a"), true, false), "a\ntrue\nfalse");
        assert_eq!(watch_key(None, false, true), "\nfalse\ntrue");
        assert!(notification_permission_requested(true, true));
        assert!(!notification_permission_requested(false, true));
        assert!(!notification_permission_requested(true, false));
    }
}
