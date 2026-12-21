//! Closed window history, ported from `src/main/tabs/ClosedWindowHistory.js`.
//! The unit tests below mirror `tests/unit/closed-window-history.test.mjs`.
//!
//! The most recently closed windows, newest last. Closing one of several
//! windows forgets its tab session, so they are kept in a file to reopen
//! windows closed before the app quit after it starts again. The caller
//! owns that file: it reports the read through
//! [`ClosedWindowHistory::finish_load`] and writes
//! [`ClosedWindowHistory::save_snapshot`] whenever it is `Some` after a
//! change, so saving cannot replace a file that failed to read. Restores
//! are serialized through [`ClosedWindowHistory::begin_restore`] /
//! [`ClosedWindowHistory::finish_restore`], like the JS serial queue.

const MAX_CLOSED_WINDOWS: usize = 10;

/// One tab of a closed window session. The preview/avatar file fields
/// are stripped when the session is remembered, because closing a
/// window removes its cached images from disk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClosedTab {
    pub id: Option<String>,
    pub url: Option<String>,
    pub preview_file_name: Option<String>,
    pub preview_captured_at: Option<f64>,
    pub preview_filter: Option<String>,
    pub avatar_file_name: Option<String>,
}

/// A closed window's tab session.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClosedWindowSession {
    pub tabs: Vec<ClosedTab>,
    pub active_tab_id: Option<String>,
    pub session_id: Option<String>,
}

/// Whether a saved value is a session worth reopening: at least one
/// tab, every tab with a URL.
pub fn is_closed_window_session(session: &ClosedWindowSession) -> bool {
    !session.tabs.is_empty() && session.tabs.iter().all(|tab| tab.url.is_some())
}

/// A restore in flight, handed back to
/// [`ClosedWindowHistory::finish_restore`]. Carries the entry's
/// identity, so a successful restore consumes only its own entry even
/// if another window closes while it runs.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingRestore {
    entry: u64,
    pub session: ClosedWindowSession,
}

/// What a restore request should do.
#[derive(Debug, Clone, PartialEq)]
pub enum RestoreStart {
    /// Create the window from this session, then finish the restore.
    Started(PendingRestore),
    /// Another restore is running; retry once it finishes.
    Queued,
    /// The saved history has not been read yet; retry after the load.
    WaitingForLoad,
    /// Nothing to reopen.
    Empty,
}

#[derive(Debug, Clone)]
pub struct ClosedWindowHistory {
    sessions: Vec<(u64, ClosedWindowSession)>,
    next_entry: u64,
    has_file: bool,
    /// `None` while the saved history is being read.
    loaded: Option<bool>,
    restoring: bool,
}

impl Default for ClosedWindowHistory {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl ClosedWindowHistory {
    /// Keeps the history in memory only.
    pub fn in_memory() -> Self {
        Self {
            sessions: Vec::new(),
            next_entry: 0,
            has_file: false,
            loaded: Some(false),
            restoring: false,
        }
    }

    /// Keeps the history in a file the caller reads and writes.
    pub fn with_file() -> Self {
        Self {
            has_file: true,
            loaded: None,
            ..Self::in_memory()
        }
    }

    /// The saved history was read (`None` when reading failed). Windows
    /// closed while the file loaded are newer than the saved ones.
    pub fn finish_load(&mut self, saved: Option<Vec<ClosedWindowSession>>) {
        match saved {
            Some(saved) => {
                let mut sessions: Vec<(u64, ClosedWindowSession)> = saved
                    .into_iter()
                    .filter(is_closed_window_session)
                    .map(|session| (self.fresh_entry(), session))
                    .collect();
                sessions.append(&mut self.sessions);
                let excess = sessions.len().saturating_sub(MAX_CLOSED_WINDOWS);
                self.sessions = sessions.split_off(excess);
                self.loaded = Some(true);
            }
            None => self.loaded = Some(false),
        }
    }

    pub fn remember(&mut self, session: &ClosedWindowSession) {
        if session.tabs.is_empty() {
            return;
        }
        let mut snapshot = session.clone();
        for tab in &mut snapshot.tabs {
            tab.preview_file_name = None;
            tab.preview_captured_at = None;
            tab.preview_filter = None;
            tab.avatar_file_name = None;
        }
        let entry = self.fresh_entry();
        self.sessions.push((entry, snapshot));
        if self.sessions.len() > MAX_CLOSED_WINDOWS {
            self.sessions.remove(0);
        }
    }

    pub fn begin_restore(&mut self) -> RestoreStart {
        if self.restoring {
            return RestoreStart::Queued;
        }
        if self.has_file && self.loaded.is_none() {
            return RestoreStart::WaitingForLoad;
        }
        let Some((entry, session)) = self.sessions.last() else {
            return RestoreStart::Empty;
        };
        self.restoring = true;
        RestoreStart::Started(PendingRestore {
            entry: *entry,
            session: session.clone(),
        })
    }

    /// The window creation finished. A failed restore keeps its entry
    /// in place; a successful one consumes only its own entry.
    pub fn finish_restore(&mut self, pending: PendingRestore, created: bool) {
        self.restoring = false;
        if created {
            if let Some(index) = self
                .sessions
                .iter()
                .position(|(entry, _)| *entry == pending.entry)
            {
                self.sessions.remove(index);
            }
        }
    }

    /// Whether every change so far can be saved, including the removal
    /// of a window that is reopening, so quitting meanwhile cannot
    /// leave it in the history to reopen a second time.
    pub fn is_settled(&self) -> bool {
        !self.restoring
    }

    /// The sessions to write to the file, or `None` when there is no
    /// file or its read has not succeeded.
    pub fn save_snapshot(&self) -> Option<Vec<ClosedWindowSession>> {
        if !self.has_file || self.loaded != Some(true) {
            return None;
        }
        Some(
            self.sessions
                .iter()
                .map(|(_, session)| session.clone())
                .collect(),
        )
    }

    fn fresh_entry(&mut self) -> u64 {
        self.next_entry += 1;
        self.next_entry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str) -> ClosedWindowSession {
        ClosedWindowSession {
            tabs: vec![ClosedTab {
                id: Some(id.to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn restore(history: &mut ClosedWindowHistory) -> Option<ClosedWindowSession> {
        match history.begin_restore() {
            RestoreStart::Started(pending) => {
                let session = pending.session.clone();
                history.finish_restore(pending, true);
                Some(session)
            }
            RestoreStart::Empty => None,
            other => panic!("unexpected restore state: {other:?}"),
        }
    }

    // Mirrors 'closed windows restore once each, newest first, with
    // independent snapshots'.
    #[test]
    fn restores_once_each_newest_first() {
        let mut history = ClosedWindowHistory::in_memory();
        let mut session = ClosedWindowSession {
            tabs: vec![ClosedTab {
                id: Some("first".to_string()),
                preview_file_name: Some("deleted.webp".to_string()),
                ..Default::default()
            }],
            active_tab_id: Some("first".to_string()),
            ..Default::default()
        };
        history.remember(&session);
        session.tabs[0].id = Some("second".to_string());
        history.remember(&session);

        let mut restored = Vec::new();
        while let Some(session) = restore(&mut history) {
            restored.push(session);
        }
        let ids: Vec<_> = restored
            .iter()
            .map(|session| session.tabs[0].id.as_deref())
            .collect();
        assert_eq!(ids, [Some("second"), Some("first")]);
        assert_eq!(restored[1].active_tab_id.as_deref(), Some("first"));
        assert_eq!(restored[1].tabs[0].preview_file_name, None);
    }

    // Mirrors 'serializes overlapping restores and preserves
    // newest-first order after failure'.
    #[test]
    fn serializes_restores_and_preserves_order_after_failure() {
        let mut history = ClosedWindowHistory::in_memory();
        history.remember(&session("older"));
        history.remember(&session("newer"));

        let RestoreStart::Started(first) = history.begin_restore() else {
            panic!("first restore should start");
        };
        let mut started = vec![first.session.tabs[0].id.clone().unwrap()];
        assert_eq!(history.begin_restore(), RestoreStart::Queued);
        history.remember(&session("newest"));
        history.finish_restore(first, false);

        for _ in 0..3 {
            let restored = restore(&mut history).unwrap();
            started.push(restored.tabs[0].id.clone().unwrap());
        }
        assert_eq!(started, ["newer", "newest", "newer", "older"]);
    }

    // Mirrors 'windows closed before a restart can still be reopened
    // after it, once each', with the file as the saved snapshot.
    #[test]
    fn survives_restart() {
        let window = |id: &str| ClosedWindowSession {
            session_id: Some(id.to_string()),
            tabs: vec![ClosedTab {
                id: Some(id.to_string()),
                url: Some(format!("app://bundle/index.html#/watch/{id}")),
                ..Default::default()
            }],
            ..Default::default()
        };
        let reopen = |history: &mut ClosedWindowHistory| {
            restore(history).and_then(|session| session.session_id)
        };

        let mut before_restart = ClosedWindowHistory::with_file();
        before_restart.finish_load(Some(Vec::new()));
        before_restart.remember(&window("older"));
        before_restart.remember(&window("newer"));
        assert!(before_restart.is_settled());
        let saved = before_restart.save_snapshot().unwrap();

        let mut after_restart = ClosedWindowHistory::with_file();
        // A window closed while the saved ones load is newer than all
        // of them.
        after_restart.remember(&window("newest"));
        assert_eq!(after_restart.begin_restore(), RestoreStart::WaitingForLoad);
        after_restart.finish_load(Some(saved));
        assert_eq!(reopen(&mut after_restart).as_deref(), Some("newest"));
        assert_eq!(reopen(&mut after_restart).as_deref(), Some("newer"));
        let saved = after_restart.save_snapshot().unwrap();

        let mut after_second_restart = ClosedWindowHistory::with_file();
        after_second_restart.finish_load(Some(saved));
        assert_eq!(reopen(&mut after_second_restart).as_deref(), Some("older"));
        assert_eq!(reopen(&mut after_second_restart), None);
    }

    // Mirrors 'quitting while a window reopens waits until it leaves
    // the saved history'.
    #[test]
    fn quit_waits_for_reopening_window() {
        let mut history = ClosedWindowHistory::with_file();
        history.finish_load(Some(Vec::new()));
        history.remember(&ClosedWindowSession {
            tabs: vec![ClosedTab {
                id: Some("tab".to_string()),
                url: Some("app://bundle/index.html#/history".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        });
        let RestoreStart::Started(pending) = history.begin_restore() else {
            panic!("restore should start");
        };
        assert!(!history.is_settled());
        history.finish_restore(pending, true);
        assert!(history.is_settled());

        let mut reopened = ClosedWindowHistory::with_file();
        reopened.finish_load(history.save_snapshot());
        assert_eq!(restore(&mut reopened), None);
    }

    #[test]
    fn caps_history_and_never_saves_over_a_failed_read() {
        let mut history = ClosedWindowHistory::with_file();
        history.finish_load(None);
        for index in 0..12 {
            history.remember(&session(&index.to_string()));
        }
        assert_eq!(history.save_snapshot(), None);
        let newest = restore(&mut history).unwrap();
        assert_eq!(newest.tabs[0].id.as_deref(), Some("11"));
        let mut count = 1;
        while restore(&mut history).is_some() {
            count += 1;
        }
        assert_eq!(count, MAX_CLOSED_WINDOWS);
    }
}
