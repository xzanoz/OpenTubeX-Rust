//! Port of `src/renderer/helpers/sync-notification-dismissals.js`.
//!
//! Caller boundary: fetching, merging into the local history and uploading
//! are async in the original and stay with the caller, as does
//! `normalizeNotificationDismissals` from `src/notificationHistory.js`:
//! the closures below receive and return already-normalized dismissals, in
//! the original's order. Equality is the original's
//! `areNotificationDismissalsEqual` (a JSON comparison), which for
//! normalized values is field-by-field equality. There is no unit test
//! file for this module (it is exercised through
//! `tests/unit/sync-server-downgrade.test.mjs`), so the tests below follow
//! the source's branches.

/// One dismissed notification. `removed_at: None` mirrors the absent
/// `removedAt` key.
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationDismissal {
    pub key: String,
    pub at: f64,
    pub removed_at: Option<f64>,
}

/// The normalized dismissals a device shares: how far notifications were
/// read and cleared, and the individual dismissals.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotificationDismissals {
    pub read_through: f64,
    pub cleared_through: f64,
    pub dismissals: Vec<NotificationDismissal>,
}

/// What one sync of the dismissals asks the caller to do.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncNotificationDismissalsPlan {
    /// The merged dismissals to upload, when they differ from the remote
    /// ones the sync started from.
    pub put: Option<NotificationDismissals>,
    /// How many notifications were dismissed.
    pub dismissed_count: usize,
}

/// Combines the notifications read or removed on each device. Dismissals
/// only accumulate, so the merge needs no baseline from the previous sync.
///
/// `remote` is the normalized value fetched from the server and `merged`
/// the normalized result of merging it into the local history.
pub fn plan_sync_notification_dismissals(
    remote: &NotificationDismissals,
    merged: NotificationDismissals,
) -> SyncNotificationDismissalsPlan {
    let dismissed_count = merged.dismissals.len();
    SyncNotificationDismissalsPlan {
        put: (merged != *remote).then_some(merged),
        dismissed_count,
    }
}

/// The whole sync, with the caller's async steps as closures run in the
/// original's order: fetch and normalize the remote dismissals, merge them
/// into the local history and normalize the result, upload the merged
/// dismissals only when they differ from the remote ones. Returns how many
/// notifications were dismissed.
pub fn sync_notification_dismissals(
    get_remote: impl FnOnce() -> NotificationDismissals,
    merge_dismissals: impl FnOnce(&NotificationDismissals) -> NotificationDismissals,
    put_dismissals: impl FnOnce(&NotificationDismissals),
) -> usize {
    let remote = get_remote();
    let merged = merge_dismissals(&remote);
    let plan = plan_sync_notification_dismissals(&remote, merged);
    if let Some(merged) = &plan.put {
        put_dismissals(merged);
    }
    plan.dismissed_count
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn dismissals(keys: &[&str]) -> NotificationDismissals {
        NotificationDismissals {
            read_through: 100.0,
            cleared_through: 0.0,
            dismissals: keys
                .iter()
                .map(|key| NotificationDismissal {
                    key: key.to_string(),
                    at: 100.0,
                    removed_at: None,
                })
                .collect(),
        }
    }

    #[test]
    fn uploads_the_merge_when_it_adds_dismissals() {
        let uploaded = RefCell::new(None);
        let count = sync_notification_dismissals(
            || dismissals(&["remote"]),
            |remote| {
                assert_eq!(remote, &dismissals(&["remote"]));
                dismissals(&["remote", "local"])
            },
            |merged| *uploaded.borrow_mut() = Some(merged.clone()),
        );
        assert_eq!(count, 2);
        assert_eq!(
            uploaded.borrow().as_ref(),
            Some(&dismissals(&["remote", "local"]))
        );
    }

    #[test]
    fn skips_the_upload_when_the_merge_matches_the_remote() {
        let uploaded = RefCell::new(false);
        let count = sync_notification_dismissals(
            || dismissals(&["remote"]),
            |remote| remote.clone(),
            |_| *uploaded.borrow_mut() = true,
        );
        assert_eq!(count, 1);
        assert!(!*uploaded.borrow());
    }

    #[test]
    fn a_changed_watermark_alone_still_uploads() {
        let remote = dismissals(&[]);
        let mut merged = remote.clone();
        merged.read_through = 200.0;
        let plan = plan_sync_notification_dismissals(&remote, merged.clone());
        assert_eq!(plan.put, Some(merged));
        assert_eq!(plan.dismissed_count, 0);
    }
}
