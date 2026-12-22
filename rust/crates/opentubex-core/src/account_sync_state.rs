//! Account sync state, ported from `src/renderer/helpers/accountSync.js`.
//! The unit tests below mirror `tests/unit/account-sync-state.test.mjs`.
//!
//! The caller owns the store, the datastore, the cross-window lock, logging
//! and toasts: it reads the saved state inside the lock and hands it to
//! [`AccountSyncState::begin_lock`], persists what
//! [`AccountSyncState::prepare_update`] returns and reports the outcome to
//! [`AccountSyncState::commit_update`], and shows the toast
//! [`run_account_sync_part`] asks for. This module only decides which copy
//! of the state work builds on.

pub const STARTUP_SYNC_INTERVAL_MS: u64 = 5 * 60_000;
pub const MIN_SYNC_INTERVAL_MS: u64 = 60_000;

/// A sync state belongs to one sign-in, named by its key.
pub trait SyncState: Clone {
    fn key(&self) -> &str;
}

/// Stops sync work for an account signed out or replaced meanwhile,
/// which is no failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountChangedError(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncPartError {
    AccountChanged(AccountChangedError),
    Other(String),
}

/// What running one part of a sync decided: log the failure, and show
/// `toast_message` when the user started the sync.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPartOutcome {
    pub succeeded: bool,
    pub log_error: Option<String>,
    pub toast_message: Option<String>,
}

pub fn run_account_sync_part(
    result: Result<(), SyncPartError>,
    manual: bool,
    failed_message: impl FnOnce(&str) -> String,
) -> SyncPartOutcome {
    match result {
        Ok(()) => SyncPartOutcome {
            succeeded: true,
            log_error: None,
            toast_message: None,
        },
        Err(SyncPartError::AccountChanged(_)) => SyncPartOutcome {
            succeeded: false,
            log_error: None,
            toast_message: None,
        },
        Err(SyncPartError::Other(message)) => SyncPartOutcome {
            succeeded: false,
            toast_message: manual.then(|| failed_message(&message)),
            log_error: Some(message),
        },
    }
}

/// The state an account sync saves, and which copy of it work in the lock
/// builds on. Only work in the lock saves the state. The next window can
/// take the lock before the broadcast of the previous one's last save
/// reached its store, so work in the lock reads the saved state instead
/// of the store's copy.
#[derive(Debug, Clone)]
pub struct AccountSyncState<S> {
    service: String,
    shown: Option<S>,
    /// `Some` while this window holds the lock and read the saved state;
    /// the inner `None` is a setting that was never saved.
    locked: Option<Option<S>>,
}

impl<S: SyncState> AccountSyncState<S> {
    pub fn new(service: impl Into<String>, shown: Option<S>) -> Self {
        Self {
            service: service.into(),
            shown,
            locked: None,
        }
    }

    /// The store's copy changed, e.g. another window's save arrived.
    pub fn set_shown(&mut self, shown: Option<S>) {
        self.shown = shown;
    }

    /// The state for `key`, or `initial(key)` for a sign-in that has not
    /// synced (or whose saved state belongs to another sign-in).
    pub fn get(&self, key: &str, initial: impl FnOnce(&str) -> S) -> S {
        let state = match &self.locked {
            Some(saved) => saved.as_ref(),
            None => self.shown.as_ref(),
        };
        match state {
            Some(state) if state.key() == key => state.clone(),
            _ => initial(key),
        }
    }

    /// The lock was taken and the saved state read. On a read failure the
    /// store's copy is still better than skipping the work, such as a
    /// sign-out, so the lock keeps using it; the returned message is for
    /// the caller to log.
    pub fn begin_lock(&mut self, saved: Result<Option<S>, String>) -> Option<String> {
        match saved {
            Ok(saved) => {
                self.locked = Some(saved);
                None
            }
            Err(error) => Some(format!(
                "Could not read the saved {} sync state: {error}",
                self.service
            )),
        }
    }

    pub fn end_lock(&mut self) {
        self.locked = None;
    }

    /// The state to save: `changes` applied over the current state.
    pub fn prepare_update(
        &self,
        key: &str,
        initial: impl FnOnce(&str) -> S,
        changes: impl FnOnce(S) -> S,
    ) -> S {
        changes(self.get(key, initial))
    }

    /// The caller saved (or failed to save) a prepared update. A failed
    /// save leaves the locked copy untouched.
    pub fn commit_update(&mut self, state: S, saved: bool) -> Result<(), String> {
        if !saved {
            return Err(format!("Could not save the {} sync state", self.service));
        }
        if let Some(locked) = &mut self.locked {
            *locked = Some(state);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct State {
        key: String,
        pending: Vec<String>,
        synced_at: u64,
    }

    impl SyncState for State {
        fn key(&self) -> &str {
            &self.key
        }
    }

    fn state(pending: &[&str], synced_at: u64) -> State {
        State {
            key: "account".into(),
            pending: pending.iter().map(|p| p.to_string()).collect(),
            synced_at,
        }
    }

    fn initial(key: &str) -> State {
        State {
            key: key.into(),
            pending: Vec::new(),
            synced_at: 0,
        }
    }

    #[test]
    fn work_in_the_lock_builds_on_the_saved_state_not_the_store_copy() {
        // Another window sent the change, but its save has not reached
        // this window's store.
        let mut sync = AccountSyncState::new("Test", Some(state(&["channel"], 1)));
        assert_eq!(sync.get("account", initial).pending, ["channel"]);

        assert_eq!(sync.begin_lock(Ok(Some(state(&[], 2)))), None);
        assert!(sync.get("account", initial).pending.is_empty());
        let updated = sync.prepare_update("account", initial, |mut s| {
            s.synced_at = 3;
            s
        });
        sync.commit_update(updated.clone(), true).unwrap();
        assert_eq!(sync.get("account", initial).synced_at, 3);
        sync.end_lock();

        assert_eq!(updated, state(&[], 3));
    }

    #[test]
    fn work_still_runs_on_the_store_copy_when_the_saved_state_cannot_be_read() {
        let mut sync = AccountSyncState::new("Test", Some(state(&["channel"], 1)));
        let log = sync.begin_lock(Err("Datastore unavailable".into()));
        assert!(log.unwrap().contains("Test"));
        assert_eq!(sync.get("account", initial).pending, ["channel"]);
    }

    #[test]
    fn another_sign_in_starts_from_initial_and_a_failed_save_changes_nothing() {
        let mut sync = AccountSyncState::new("Test", Some(state(&["channel"], 1)));
        assert_eq!(sync.get("other", initial).key, "other");
        sync.begin_lock(Ok(None));
        assert_eq!(sync.get("account", initial), initial("account"));
        let updated = sync.prepare_update("account", initial, |mut s| {
            s.synced_at = 9;
            s
        });
        assert!(sync.commit_update(updated, false).is_err());
        assert_eq!(sync.get("account", initial).synced_at, 0);
    }

    #[test]
    fn a_failed_part_is_logged_and_shown_only_when_manual() {
        let changed = run_account_sync_part(
            Err(SyncPartError::AccountChanged(AccountChangedError(
                "replaced".into(),
            ))),
            true,
            |e| format!("failed: {e}"),
        );
        assert_eq!(
            changed,
            SyncPartOutcome {
                succeeded: false,
                log_error: None,
                toast_message: None
            }
        );
        let manual = run_account_sync_part(Err(SyncPartError::Other("boom".into())), true, |e| {
            format!("failed: {e}")
        });
        assert_eq!(manual.toast_message.as_deref(), Some("failed: boom"));
        let quiet = run_account_sync_part(Err(SyncPartError::Other("boom".into())), false, |e| {
            e.to_string()
        });
        assert_eq!(quiet.log_error.as_deref(), Some("boom"));
        assert_eq!(quiet.toast_message, None);
        assert!(run_account_sync_part(Ok(()), true, |e| e.to_string()).succeeded);
    }
}
