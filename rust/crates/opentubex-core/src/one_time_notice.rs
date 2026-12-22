//! One-time notices, ported from `src/renderer/helpers/oneTimeNotice.js`:
//! a notice is shown in one window at a time until it is dismissed, and
//! closing or reloading that window leaves an undismissed notice for
//! next time. There is no JavaScript unit test for this module, so the
//! tests below cover the source branches.
//!
//! Caller boundary: the caller owns Web Storage, the Web Locks request
//! (`navigator.locks.request(key, { ifAvailable: true }, ...)`), showing
//! the notice, and logging. This module only decides, in the source's
//! order, what happens next. Keeping the lock until the notice is
//! handled, and releasing it when the renderer goes away, stays with
//! the caller, as in the JavaScript.

use std::collections::HashMap;

/// The stored value that marks a notice as handled on this device.
pub const DISMISSED_VALUE: &str = "done";

/// The slice of Web Storage the notice needs; `Err` is a throwing
/// access, which the JavaScript catches and logs.
#[allow(clippy::result_unit_err)]
pub trait NoticeStorage {
    fn get_item(&mut self, key: &str) -> Result<Option<String>, ()>;
    fn set_item(&mut self, key: &str, value: &str) -> Result<(), ()>;
}

impl NoticeStorage for HashMap<String, String> {
    fn get_item(&mut self, key: &str) -> Result<Option<String>, ()> {
        Ok(self.get(key).cloned())
    }

    fn set_item(&mut self, key: &str, value: &str) -> Result<(), ()> {
        self.insert(key.to_string(), value.to_string());
        Ok(())
    }
}

/// What dismissing a notice did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DismissOutcome {
    /// `storage.setItem(key, 'done')` succeeded.
    Dismissed,
    /// Storage was unavailable or threw; the caller logs this message
    /// with the error, as the JavaScript's `console.error` does.
    Failed { log_message: String },
}

/// Marks a one-time notice as handled on this device. `None` storage
/// stands in for `localStorage` itself being unavailable or throwing on
/// access, which the JavaScript catches the same way.
pub fn dismiss_notice(
    storage_key: &str,
    storage: Option<&mut dyn NoticeStorage>,
) -> DismissOutcome {
    let failed = || DismissOutcome::Failed {
        log_message: format!("Failed to dismiss {storage_key}"),
    };
    let Some(storage) = storage else {
        return failed();
    };
    match storage.set_item(storage_key, DISMISSED_VALUE) {
        Ok(()) => DismissOutcome::Dismissed,
        Err(()) => failed(),
    }
}

/// The first step of showing a notice once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShowNoticeStart {
    /// Web Locks exists: request this lock with `ifAvailable: true`,
    /// then report the result to [`OneTimeNoticeShow::lock_result`].
    /// The stored value is not read unless the lock is granted.
    RequestLock { storage_key: String },
    /// No Web Locks: read the stored value now and report it to
    /// [`OneTimeNoticeShow::stored_result`].
    ReadStored,
}

/// What showing a notice once decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShowNoticeOutcome {
    /// Show the notice, keeping the lock (if any) until it is handled.
    /// The stored value is re-read at this point because another window
    /// may have dismissed it since startup.
    Show,
    /// The stored value is already `done`.
    SkipDismissed,
    /// Reading storage threw; the caller logs this message with the
    /// error, as the JavaScript's `console.error` does.
    Failed { log_message: String },
}

/// What a settled Web Locks request allows next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockResult {
    /// The lock was granted; read the stored value now.
    ReadStored,
    /// Another window holds the lock; do not read storage or show.
    SkipLocked,
}

/// One run of `showNoticeOnce`, driven step by step by the caller.
#[derive(Debug, Clone)]
pub struct OneTimeNoticeShow {
    storage_key: String,
    /// Whether the stored value may be read yet: immediately without
    /// Web Locks, or once the lock is granted.
    may_read_stored: bool,
    finished: bool,
}

impl OneTimeNoticeShow {
    /// Starts a run. `has_locks` is whether `navigator.locks` exists.
    pub fn start(storage_key: &str, has_locks: bool) -> (Self, ShowNoticeStart) {
        let show = Self {
            storage_key: storage_key.to_string(),
            may_read_stored: !has_locks,
            finished: false,
        };
        let start = if has_locks {
            ShowNoticeStart::RequestLock {
                storage_key: storage_key.to_string(),
            }
        } else {
            ShowNoticeStart::ReadStored
        };
        (show, start)
    }

    /// The Web Locks request settled: `Some(ReadStored)` when the lock
    /// was granted and the stored value may now be read,
    /// `Some(SkipLocked)` when another window holds it and the run is
    /// over without reading storage. Calling this when no lock was
    /// requested, or twice, changes nothing and returns `None`.
    pub fn lock_result(&mut self, granted: bool) -> Option<LockResult> {
        if self.finished || self.may_read_stored {
            return None;
        }
        if granted {
            self.may_read_stored = true;
            Some(LockResult::ReadStored)
        } else {
            self.finished = true;
            Some(LockResult::SkipLocked)
        }
    }

    /// Whether the caller may read the stored value now.
    pub fn may_read_stored(&self) -> bool {
        self.may_read_stored && !self.finished
    }

    /// The stored value was read (or reading it threw). Only valid
    /// once [`OneTimeNoticeShow::may_read_stored`] is true; otherwise
    /// it changes nothing and returns `None`.
    pub fn stored_result(&mut self, stored: Result<Option<&str>, ()>) -> Option<ShowNoticeOutcome> {
        if !self.may_read_stored() {
            return None;
        }
        self.finished = true;
        Some(match stored {
            Ok(Some(DISMISSED_VALUE)) => ShowNoticeOutcome::SkipDismissed,
            Ok(_) => ShowNoticeOutcome::Show,
            Err(()) => ShowNoticeOutcome::Failed {
                log_message: format!("Failed to show {}", self.storage_key),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ThrowingStorage;

    impl NoticeStorage for ThrowingStorage {
        fn get_item(&mut self, _key: &str) -> Result<Option<String>, ()> {
            Err(())
        }

        fn set_item(&mut self, _key: &str, _value: &str) -> Result<(), ()> {
            Err(())
        }
    }

    #[test]
    fn dismiss_writes_done_under_the_key() {
        let mut storage = HashMap::new();
        assert_eq!(
            dismiss_notice("notice", Some(&mut storage)),
            DismissOutcome::Dismissed
        );
        assert_eq!(storage.get("notice").map(String::as_str), Some("done"));
    }

    #[test]
    fn dismiss_swallows_throwing_and_missing_storage() {
        let mut throwing = ThrowingStorage;
        assert_eq!(
            dismiss_notice("notice", Some(&mut throwing)),
            DismissOutcome::Failed {
                log_message: "Failed to dismiss notice".to_string()
            }
        );
        assert_eq!(
            dismiss_notice("notice", None),
            DismissOutcome::Failed {
                log_message: "Failed to dismiss notice".to_string()
            }
        );
    }

    #[test]
    fn without_locks_the_stored_value_decides() {
        let (mut show, start) = OneTimeNoticeShow::start("notice", false);
        assert_eq!(start, ShowNoticeStart::ReadStored);
        assert!(show.may_read_stored());
        assert_eq!(show.stored_result(Ok(None)), Some(ShowNoticeOutcome::Show));
        // A finished run decides nothing more.
        assert_eq!(show.stored_result(Ok(None)), None);

        let (mut show, _) = OneTimeNoticeShow::start("notice", false);
        assert_eq!(
            show.stored_result(Ok(Some("done"))),
            Some(ShowNoticeOutcome::SkipDismissed)
        );

        // Any other stored value is not a dismissal.
        let (mut show, _) = OneTimeNoticeShow::start("notice", false);
        assert_eq!(
            show.stored_result(Ok(Some("seen"))),
            Some(ShowNoticeOutcome::Show)
        );
    }

    #[test]
    fn a_held_lock_skips_without_reading_storage() {
        let (mut show, start) = OneTimeNoticeShow::start("notice", true);
        assert_eq!(
            start,
            ShowNoticeStart::RequestLock {
                storage_key: "notice".to_string()
            }
        );
        assert!(!show.may_read_stored());
        // Storage must not be consulted before the lock is granted.
        assert_eq!(show.stored_result(Ok(None)), None);
        assert_eq!(show.lock_result(false), Some(LockResult::SkipLocked));
        assert!(!show.may_read_stored());
        assert_eq!(show.lock_result(true), None);
    }

    #[test]
    fn a_granted_lock_rechecks_the_stored_value() {
        // Another window may have dismissed it since startup.
        let (mut show, _) = OneTimeNoticeShow::start("notice", true);
        assert_eq!(show.lock_result(true), Some(LockResult::ReadStored));
        assert!(show.may_read_stored());
        assert_eq!(
            show.stored_result(Ok(Some("done"))),
            Some(ShowNoticeOutcome::SkipDismissed)
        );

        let (mut show, _) = OneTimeNoticeShow::start("notice", true);
        assert_eq!(show.lock_result(true), Some(LockResult::ReadStored));
        assert_eq!(show.stored_result(Ok(None)), Some(ShowNoticeOutcome::Show));
    }

    #[test]
    fn a_throwing_read_fails_the_show() {
        let (mut show, _) = OneTimeNoticeShow::start("notice", false);
        assert_eq!(
            show.stored_result(Err(())),
            Some(ShowNoticeOutcome::Failed {
                log_message: "Failed to show notice".to_string()
            })
        );
    }
}
