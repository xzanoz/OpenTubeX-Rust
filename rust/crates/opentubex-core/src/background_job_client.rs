//! Port of the pure decisions in
//! `src/renderer/helpers/background-job-client.js`.
//!
//! Caller boundary: creating and terminating the worker, timers,
//! posting messages, structured cloning, chunked value transfer
//! (`background_job_transfer`), and settling the promises stay with
//! the caller. This module holds the request bookkeeping: id
//! assignment, which worker messages count, how each settles its
//! request, when the idle disposal is armed, and what a failure
//! rejects. There is no JavaScript unit test for this file; the
//! tests below follow the source branches.

/// A request that runs longer than this fails the whole worker.
pub const REQUEST_TIMEOUT_MS: u64 = 120_000;
/// After the last request settles, the worker is disposed this
/// much later unless a new request clears the timer first.
pub const IDLE_DISPOSE_MS: u64 = 15_000;
/// Rejection for requests still pending when the client is
/// disposed, and for a post attempted after the worker changed.
pub const STOPPED_ERROR: &str = "Background processing stopped";
/// Rejection when one request exceeds [`REQUEST_TIMEOUT_MS`]; it
/// fails the worker, so every pending request gets it.
pub const TIMEOUT_ERROR: &str = "Background processing timed out";
/// Rejection when the worker itself errors.
pub const WORKER_FAILED_ERROR: &str = "Background processing worker failed";
/// Rejection for an unknown response type and for `messageerror`.
pub const INVALID_RESPONSE_ERROR: &str = "Invalid background processing response";
/// The one error name rebuilt as its own class, with its details,
/// instead of a plain `Error` carrying only the message.
pub const DATA_LOSS_ERROR_NAME: &str = "SyncServerDataLossError";

/// How `unwrapJobValue` treats a value whose Vue proxy, if any, has
/// already been stripped by `toRaw`: only arrays and plain or
/// null-prototype objects are deep-copied; primitives, `null`, and
/// class instances (a `Date`, a `Blob`) pass through as they are.
/// Copies keep only own enumerable string keys, each defined
/// enumerable, configurable, and writable, and a value seen twice
/// maps to the same copy, cycles included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    PrimitiveOrNull,
    Array,
    PlainObject,
    NullPrototypeObject,
    ClassInstance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnwrapAction {
    ReturnAsIs,
    DeepCopy,
}

pub fn unwrap_action(kind: ValueKind) -> UnwrapAction {
    match kind {
        ValueKind::Array | ValueKind::PlainObject | ValueKind::NullPrototypeObject => {
            UnwrapAction::DeepCopy
        }
        ValueKind::PrimitiveOrNull | ValueKind::ClassInstance => UnwrapAction::ReturnAsIs,
    }
}

/// What posting one message does. A changed worker throws before
/// the post is attempted, so that failure is never mistaken for a
/// clone failure; only a `DataCloneError` retries, with the
/// unwrapped message, and any other error is rethrown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostAction {
    Post,
    RetryUnwrapped,
    ThrowStopped,
    Rethrow,
}

pub fn post_action(worker_is_current: bool, error_name: Option<&str>) -> PostAction {
    if !worker_is_current {
        return PostAction::ThrowStopped;
    }
    match error_name {
        None => PostAction::Post,
        Some("DataCloneError") => PostAction::RetryUnwrapped,
        Some(_) => PostAction::Rethrow,
    }
}

/// Starting one request: the idle timer is always cleared first, a
/// worker is created only when none is running, and the id is the
/// pre-incremented counter, so the first request is 1 and ids are
/// never reused, even across disposals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunStart {
    pub id: u64,
    pub start_worker: bool,
    pub timeout_ms: u64,
}

/// How a settled request ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settlement {
    /// `done`: resolve with the reassembled value, which is
    /// `undefined` when no value pieces arrived.
    Resolve,
    /// `error` with the data-loss name: rebuild that error from
    /// its details.
    RejectDataLoss,
    /// `error` with any other name: a plain error with the
    /// message, its `name` then overwritten with the sent name.
    RejectWithMessage,
    /// Any other type: reject as an invalid response.
    RejectInvalidResponse,
}

/// What one worker message does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageAction {
    /// From a replaced worker, or for an unknown id (a missing
    /// message reads as an undefined id): dropped silently.
    Ignore,
    /// A `value` or `chunk` piece: reassemble it; the request
    /// stays pending and no idle timer is armed. A reassembly
    /// failure fails the whole worker.
    ReceivePiece,
    /// A terminal message: the request is removed and its timeout
    /// canceled before settling, and the idle disposal is armed
    /// only when no requests remain.
    Settle {
        settlement: Settlement,
        arm_idle: bool,
    },
}

/// Disposing the client: clear the idle timer, terminate the
/// worker if one is running, and reject every pending request, in
/// insertion order, with the same error. Disposing again rejects
/// nothing and terminates nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisposePlan {
    pub terminate_worker: bool,
    pub reject_ids: Vec<u64>,
}

/// Request bookkeeping for one client. The caller owns the worker
/// identity and reports whether a message or failure came from
/// the worker that is still current.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackgroundJobClientState {
    has_worker: bool,
    next_id: u64,
    pending: Vec<u64>,
    idle_armed: bool,
}

impl BackgroundJobClientState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pending_ids(&self) -> &[u64] {
        &self.pending
    }

    pub fn idle_armed(&self) -> bool {
        self.idle_armed
    }

    /// Registers a request. The caller then sends the input value
    /// and only afterwards posts the `run` message; a send failure
    /// fails the worker through [`Self::fail`].
    pub fn run(&mut self) -> RunStart {
        self.idle_armed = false;
        let start_worker = !self.has_worker;
        self.has_worker = true;
        self.next_id += 1;
        self.pending.push(self.next_id);
        RunStart {
            id: self.next_id,
            start_worker,
            timeout_ms: REQUEST_TIMEOUT_MS,
        }
    }

    /// Classifies a message from the worker. `message_type` is
    /// `None` for a missing type, `error_name` the name sent with
    /// an `error` message.
    pub fn on_message(
        &mut self,
        worker_is_current: bool,
        id: Option<u64>,
        message_type: Option<&str>,
        error_name: Option<&str>,
    ) -> MessageAction {
        let known = match id {
            Some(id) => self.pending.contains(&id),
            None => false,
        };
        if !worker_is_current || !known {
            return MessageAction::Ignore;
        }
        match message_type {
            Some("value" | "chunk") => MessageAction::ReceivePiece,
            _ => {
                let id = id.unwrap_or_default();
                self.pending.retain(|pending| *pending != id);
                let settlement = match message_type {
                    Some("done") => Settlement::Resolve,
                    Some("error") if error_name == Some(DATA_LOSS_ERROR_NAME) => {
                        Settlement::RejectDataLoss
                    }
                    Some("error") => Settlement::RejectWithMessage,
                    _ => Settlement::RejectInvalidResponse,
                };
                let arm_idle = self.pending.is_empty();
                if arm_idle {
                    self.idle_armed = true;
                }
                MessageAction::Settle {
                    settlement,
                    arm_idle,
                }
            }
        }
    }

    /// A worker failure, a request timeout, or a send failure:
    /// ignored when it names a replaced worker, otherwise it
    /// disposes the client, rejecting every pending request with
    /// that one error.
    pub fn fail(&mut self, worker_is_current: bool) -> Option<DisposePlan> {
        if worker_is_current {
            Some(self.dispose())
        } else {
            None
        }
    }

    pub fn dispose(&mut self) -> DisposePlan {
        self.idle_armed = false;
        let terminate_worker = self.has_worker;
        self.has_worker = false;
        DisposePlan {
            terminate_worker,
            reject_ids: std::mem::take(&mut self.pending),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_containers_are_unwrapped() {
        assert_eq!(unwrap_action(ValueKind::Array), UnwrapAction::DeepCopy);
        assert_eq!(
            unwrap_action(ValueKind::PlainObject),
            UnwrapAction::DeepCopy
        );
        assert_eq!(
            unwrap_action(ValueKind::NullPrototypeObject),
            UnwrapAction::DeepCopy
        );
        assert_eq!(
            unwrap_action(ValueKind::PrimitiveOrNull),
            UnwrapAction::ReturnAsIs
        );
        assert_eq!(
            unwrap_action(ValueKind::ClassInstance),
            UnwrapAction::ReturnAsIs
        );
    }

    #[test]
    fn posting_retries_only_clone_failures_on_the_same_worker() {
        assert_eq!(post_action(true, None), PostAction::Post);
        assert_eq!(
            post_action(true, Some("DataCloneError")),
            PostAction::RetryUnwrapped
        );
        assert_eq!(post_action(true, Some("TypeError")), PostAction::Rethrow);
        assert_eq!(post_action(false, None), PostAction::ThrowStopped);
        assert_eq!(
            post_action(false, Some("DataCloneError")),
            PostAction::ThrowStopped
        );
    }

    #[test]
    fn ids_start_at_one_and_are_never_reused() {
        let mut client = BackgroundJobClientState::new();
        let first = client.run();
        assert_eq!(first.id, 1);
        assert!(first.start_worker);
        let second = client.run();
        assert_eq!(second.id, 2);
        assert!(!second.start_worker);
        client.dispose();
        let third = client.run();
        assert_eq!(third.id, 3);
        assert!(third.start_worker);
    }

    #[test]
    fn pieces_keep_the_request_pending_and_stale_messages_drop() {
        let mut client = BackgroundJobClientState::new();
        client.run();
        assert_eq!(
            client.on_message(true, Some(1), Some("chunk"), None),
            MessageAction::ReceivePiece
        );
        assert_eq!(client.pending_ids(), [1]);
        assert!(!client.idle_armed());
        assert_eq!(
            client.on_message(false, Some(1), Some("done"), None),
            MessageAction::Ignore
        );
        assert_eq!(
            client.on_message(true, None, Some("done"), None),
            MessageAction::Ignore
        );
        assert_eq!(
            client.on_message(true, Some(99), Some("done"), None),
            MessageAction::Ignore
        );
        assert_eq!(client.pending_ids(), [1]);
    }

    #[test]
    fn terminal_messages_settle_and_arm_idle_only_when_empty() {
        let mut client = BackgroundJobClientState::new();
        client.run();
        client.run();
        assert_eq!(
            client.on_message(true, Some(1), Some("error"), Some(DATA_LOSS_ERROR_NAME)),
            MessageAction::Settle {
                settlement: Settlement::RejectDataLoss,
                arm_idle: false,
            }
        );
        assert!(!client.idle_armed());
        assert_eq!(
            client.on_message(true, Some(2), Some("mystery"), None),
            MessageAction::Settle {
                settlement: Settlement::RejectInvalidResponse,
                arm_idle: true,
            }
        );
        assert!(client.idle_armed());
        // A new request clears the idle disposal.
        client.run();
        assert!(!client.idle_armed());
        assert_eq!(
            client.on_message(true, Some(3), Some("error"), Some("TypeError")),
            MessageAction::Settle {
                settlement: Settlement::RejectWithMessage,
                arm_idle: true,
            }
        );
    }

    #[test]
    fn failure_rejects_every_pending_request_once() {
        let mut client = BackgroundJobClientState::new();
        client.run();
        client.run();
        assert_eq!(client.fail(false), None);
        assert_eq!(client.pending_ids(), [1, 2]);
        assert_eq!(
            client.fail(true),
            Some(DisposePlan {
                terminate_worker: true,
                reject_ids: vec![1, 2],
            })
        );
        assert_eq!(
            client.dispose(),
            DisposePlan {
                terminate_worker: false,
                reject_ids: vec![],
            }
        );
    }
}
