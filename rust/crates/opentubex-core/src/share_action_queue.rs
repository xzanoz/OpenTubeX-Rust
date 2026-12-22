//! The native share-action queue, ported from
//! `src/renderer/helpers/shareActionQueue.js`.
//!
//! The caller owns the Capacitor plugin (`registerPluginOnce`, the
//! native `pendingActions`/`completeAction`/`addListener`/
//! `configureActions` calls) and running each action. This module
//! ports the pure parts: which plugin a platform registers, and the
//! drain state machine — one drain at a time, a call while draining
//! checks the queue again afterwards, entries are re-checked against
//! `accepts` before running, an `AbortError` leaves the entry
//! queued, other errors still complete the entry, and a pass that
//! saw accepted entries re-checks the queue. There is no JavaScript
//! test file for this module, so the tests below follow the
//! branches of the source.

/// The plugin to register, or `None` outside Capacitor, where every
/// entry point below is a no-op.
pub fn share_queue_plugin(is_capacitor: bool, is_ios: bool) -> Option<&'static str> {
    if !is_capacitor {
        None
    } else if is_ios {
        Some("IOSShare")
    } else {
        Some("AndroidShare")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedShareAction {
    pub id: String,
    /// A share action name, or `open`, which comes only from iOS.
    pub action: String,
    pub text: String,
    /// The data scope of the profile the app showed when the action
    /// was queued.
    pub scope: Option<String>,
    /// False on Android once hidden renderers used up their attempts
    /// at it, which leaves it to the app.
    pub runs_hidden: Option<bool>,
}

/// What `drainShareActions` does on entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainStart {
    /// No native queue: resolves immediately.
    NoQueue,
    /// A drain is already running: it checks the queue again
    /// afterwards, with the first call's functions, and this call
    /// shares its promise.
    JoinRunning,
    /// Start draining now.
    Start,
}

#[derive(Debug, Default)]
pub struct DrainState {
    draining: bool,
    drain_again: bool,
}

impl DrainState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_drain(&mut self, has_queue: bool) -> DrainStart {
        if !has_queue {
            return DrainStart::NoQueue;
        }
        if self.draining {
            self.drain_again = true;
            return DrainStart::JoinRunning;
        }
        self.draining = true;
        DrainStart::Start
    }

    /// Starts one pass over the queue (`drainAgain = false` at the
    /// top of the loop). The caller fetches the pending actions and
    /// filters them with `accepts`.
    pub fn begin_pass(&mut self) {
        self.drain_again = false;
    }

    /// Ends one pass. `accepted_count` is how many entries the pass
    /// started with after filtering; `interrupted` is an
    /// `AbortError` mid-pass. Returns true when another pass runs:
    /// a joined call asked for one, or the pass saw entries and was
    /// not interrupted (entries queued while it ran get checked).
    pub fn finish_pass(&mut self, accepted_count: usize, interrupted: bool) -> bool {
        if accepted_count > 0 && !interrupted {
            self.drain_again = true;
        }
        self.drain_again
    }

    /// The drain promise settled (`finally`): the next call starts
    /// a fresh drain.
    pub fn finish_drain(&mut self) {
        self.draining = false;
    }
}

/// How running one entry ended, as the caller reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// The message the native side shows, if any.
    Completed(Option<String>),
    /// `AbortError`: the renderer is going away, or the profile
    /// changed; the action stays queued and the pass stops.
    Aborted,
    /// Any other error: logged, and the entry still completes.
    Failed,
}

/// What the drain does with one entry after running it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryCompletion {
    /// `completeAction({ id, ...(message ? { message } : {}) })`:
    /// an empty message is omitted like a missing one.
    Complete { id: String, message: Option<String> },
    /// Leave queued and stop the pass.
    Interrupt,
}

pub fn complete_entry(id: &str, outcome: RunOutcome) -> EntryCompletion {
    match outcome {
        RunOutcome::Aborted => EntryCompletion::Interrupt,
        RunOutcome::Failed => EntryCompletion::Complete {
            id: id.to_string(),
            message: None,
        },
        RunOutcome::Completed(message) => EntryCompletion::Complete {
            id: id.to_string(),
            message: message.filter(|message| !message.is_empty()),
        },
    }
}

/// The entries a pass runs: `pendingShareActions().filter(accepts)`.
/// The caller re-checks `accepts` for each entry right before
/// running it, as the app may have switched profiles while an
/// earlier one ran; entries that no longer pass stay queued and do
/// not interrupt the pass.
pub fn accepted_entries(
    pending: &[QueuedShareAction],
    accepts: impl Fn(&QueuedShareAction) -> bool,
) -> Vec<&QueuedShareAction> {
    pending.iter().filter(|entry| accepts(entry)).collect()
}

/// `pendingShareActions` without a native queue.
pub fn pending_without_queue() -> Vec<QueuedShareAction> {
    Vec::new()
}

/// The configuration `configureShareActions` hands the native side:
/// the playlist entry's label follows the chosen playlist, downloads
/// can be off, and actions queued afterwards run in `scope`, the
/// active profile's data scope. Without a queue it is dropped; the
/// caller logs a rejected native call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareActionsConfiguration {
    pub playlist_name: String,
    pub watch_later: bool,
    pub downloads: bool,
    pub scope: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, scope: Option<&str>) -> QueuedShareAction {
        QueuedShareAction {
            id: id.to_string(),
            action: "open".to_string(),
            text: String::new(),
            scope: scope.map(str::to_string),
            runs_hidden: None,
        }
    }

    #[test]
    fn plugin_by_platform() {
        assert_eq!(share_queue_plugin(false, false), None);
        assert_eq!(share_queue_plugin(false, true), None);
        assert_eq!(share_queue_plugin(true, true), Some("IOSShare"));
        assert_eq!(share_queue_plugin(true, false), Some("AndroidShare"));
    }

    #[test]
    fn drain_without_queue_is_noop() {
        let mut state = DrainState::new();
        assert_eq!(state.begin_drain(false), DrainStart::NoQueue);
        assert_eq!(state.begin_drain(true), DrainStart::Start);
    }

    #[test]
    fn joined_call_rechecks_queue() {
        let mut state = DrainState::new();
        assert_eq!(state.begin_drain(true), DrainStart::Start);
        state.begin_pass();
        assert_eq!(state.begin_drain(true), DrainStart::JoinRunning);
        // Even an empty pass runs again for the joined call.
        assert!(state.finish_pass(0, false));
        state.begin_pass();
        assert!(!state.finish_pass(0, false));
        state.finish_drain();
        assert_eq!(state.begin_drain(true), DrainStart::Start);
    }

    #[test]
    fn pass_with_entries_rechecks_until_empty() {
        let mut state = DrainState::new();
        state.begin_drain(true);
        state.begin_pass();
        assert!(state.finish_pass(2, false));
        state.begin_pass();
        assert!(!state.finish_pass(0, false));
    }

    #[test]
    fn interrupted_pass_does_not_recheck() {
        let mut state = DrainState::new();
        state.begin_drain(true);
        state.begin_pass();
        assert!(!state.finish_pass(2, true));
    }

    #[test]
    fn entry_completion_rules() {
        assert_eq!(
            complete_entry("1", RunOutcome::Completed(Some("Saved".to_string()))),
            EntryCompletion::Complete {
                id: "1".to_string(),
                message: Some("Saved".to_string())
            }
        );
        assert_eq!(
            complete_entry("1", RunOutcome::Completed(Some(String::new()))),
            EntryCompletion::Complete {
                id: "1".to_string(),
                message: None
            }
        );
        assert_eq!(
            complete_entry("1", RunOutcome::Completed(None)),
            EntryCompletion::Complete {
                id: "1".to_string(),
                message: None
            }
        );
        assert_eq!(
            complete_entry("1", RunOutcome::Failed),
            EntryCompletion::Complete {
                id: "1".to_string(),
                message: None
            }
        );
        assert_eq!(
            complete_entry("1", RunOutcome::Aborted),
            EntryCompletion::Interrupt
        );
    }

    #[test]
    fn accepts_filters_entries() {
        let pending = vec![
            entry("1", Some("a")),
            entry("2", Some("b")),
            entry("3", None),
        ];
        let accepted = accepted_entries(&pending, |e| e.scope.as_deref() == Some("a"));
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].id, "1");
        assert!(pending_without_queue().is_empty());
    }
}
