//! Port of `src/main/watchQueueIpc.js`.
//!
//! Caller boundary: Electron IPC (`handleTrusted`, sender checks) and
//! `sendToOtherAppWindows` stay with the caller, as do scope resolution
//! and the queue update itself, passed in as closures. This applies an
//! update, attaches its scope, and broadcasts each new revision to the
//! other windows once per scope; the window that made the change gets
//! the snapshot as its reply either way. Each separate profile has its
//! own queue, with its own revisions.

use std::collections::HashMap;

/// The IPC channel names, from `IpcChannels` in `src/constants.js`.
pub const WATCH_QUEUE_UPDATE_CHANNEL: &str = "watch-queue-update";
pub const WATCH_QUEUE_UPDATED_CHANNEL: &str = "watch-queue-updated";
/// Reply for an untrusted sender, passed to `handleTrusted`.
pub const INVALID_SENDER_ERROR: &str = "Invalid watch queue sender";

/// A queue snapshot with its scope attached, as replied and broadcast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchQueueSnapshot<T> {
    pub queue: T,
    pub revision: i64,
    pub scope: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct WatchQueueIpc {
    broadcast_revisions: HashMap<Option<String>, i64>,
}

impl WatchQueueIpc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handles one `WATCH_QUEUE_UPDATE` message: `requested_scope` is the
    /// message's `scope` field and `request` the rest of it.
    /// `resolve_scope` rejects scopes of profiles that are not separate;
    /// `update` returns the new queue and its revision; `broadcast`
    /// sends the snapshot to the other windows. Any failure becomes the
    /// `{ error: message }` reply, here `Err(message)`.
    pub fn handle<R, T>(
        &mut self,
        requested_scope: Option<&str>,
        request: R,
        resolve_scope: impl FnOnce(Option<&str>) -> Result<Option<String>, String>,
        update: impl FnOnce(R, Option<&str>) -> Result<(T, i64), String>,
        broadcast: impl FnOnce(&WatchQueueSnapshot<T>),
    ) -> Result<WatchQueueSnapshot<T>, String>
    where
        T: Clone,
    {
        let scope = resolve_scope(requested_scope)?;
        let (queue, revision) = update(request, scope.as_deref())?;
        let snapshot = WatchQueueSnapshot {
            queue,
            revision,
            scope,
        };
        // Unseen scopes start at 0, so revision 0 is never broadcast.
        let last = self
            .broadcast_revisions
            .get(&snapshot.scope)
            .copied()
            .unwrap_or(0);
        if snapshot.revision > last {
            self.broadcast_revisions
                .insert(snapshot.scope.clone(), snapshot.revision);
            broadcast(&snapshot);
        }
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_scope(scope: Option<&str>) -> Result<Option<String>, String> {
        Ok(scope.map(str::to_string))
    }

    #[test]
    fn new_revision_broadcasts_and_replies_with_scope_attached() {
        let mut ipc = WatchQueueIpc::new();
        let mut broadcast = Vec::new();
        let reply = ipc
            .handle(
                Some("profile-a"),
                "add",
                ok_scope,
                |request, scope| {
                    assert_eq!(request, "add");
                    assert_eq!(scope, Some("profile-a"));
                    Ok((vec!["video"], 1))
                },
                |snapshot| broadcast.push(snapshot.clone()),
            )
            .unwrap();
        assert_eq!(reply.queue, ["video"]);
        assert_eq!(reply.revision, 1);
        assert_eq!(reply.scope.as_deref(), Some("profile-a"));
        assert_eq!(broadcast, [reply]);
    }

    #[test]
    fn stale_or_repeated_revision_replies_without_broadcasting() {
        let mut ipc = WatchQueueIpc::new();
        for (revision, expected) in [(2, 1), (2, 0), (1, 0), (0, 0)] {
            let mut broadcasts = 0;
            let reply = ipc
                .handle(
                    None,
                    (),
                    ok_scope,
                    |_, _| Ok(((), revision)),
                    |_| broadcasts += 1,
                )
                .unwrap();
            assert_eq!(reply.revision, revision);
            assert_eq!(broadcasts, expected, "revision {revision}");
        }
    }

    #[test]
    fn revisions_are_tracked_per_scope() {
        let mut ipc = WatchQueueIpc::new();
        let mut broadcasts = 0;
        for scope in [None, Some("a"), Some("b"), Some("a")] {
            ipc.handle(scope, (), ok_scope, |_, _| Ok(((), 1)), |_| broadcasts += 1)
                .unwrap();
        }
        // Each scope's first revision 1 broadcasts; the repeat does not.
        assert_eq!(broadcasts, 3);
    }

    #[test]
    fn resolve_and_update_failures_become_error_replies() {
        let mut ipc = WatchQueueIpc::new();
        let mut broadcasts = 0;
        let rejected = ipc.handle(
            Some("not-separate"),
            (),
            |_| Err("scope is not separate".to_string()),
            |_, _| Ok(((), 5)),
            |_| broadcasts += 1,
        );
        assert_eq!(rejected, Err("scope is not separate".to_string()));

        let failed = ipc.handle(
            None,
            (),
            ok_scope,
            |_, _| Err::<((), i64), String>("disk full".to_string()),
            |_| broadcasts += 1,
        );
        assert_eq!(failed, Err("disk full".to_string()));
        assert_eq!(broadcasts, 0);

        // Failures recorded no revision: revision 1 still broadcasts.
        ipc.handle(None, (), ok_scope, |_, _| Ok(((), 1)), |_| broadcasts += 1)
            .unwrap();
        assert_eq!(broadcasts, 1);
    }
}
