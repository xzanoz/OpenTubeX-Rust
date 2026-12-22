//! Port of `src/renderer/helpers/background-job-worker.js`.
//!
//! Caller boundary: the worker global (`self.addEventListener`,
//! `postMessage`, `importScripts`), reassembling chunked inputs
//! (`background-job-transfer`, already ported), and executing the job
//! (`background-job-operations`) stay with the caller. This module only
//! classifies each incoming message, decides whether the shared
//! youtubei.js bundle must be loaded first, and shapes the replies. No
//! JavaScript unit test covers this file, so the tests below follow the
//! branches of the source.

/// What an incoming worker message asks for. Messages without a safe
/// integer id, and unknown types, are ignored, as in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerMessage {
    /// A `value` or `chunk` piece of a job input, to be reassembled.
    InputPiece,
    /// A `run` request: take the reassembled input and execute it.
    Run,
    Ignore,
}

/// Classifies a message by its id and type. `id` is `None` when the
/// message is missing or its id is not a safe integer.
pub fn classify_worker_message(id: Option<i64>, message_type: Option<&str>) -> WorkerMessage {
    if id.is_none() {
        return WorkerMessage::Ignore;
    }
    match message_type {
        Some("value" | "chunk") => WorkerMessage::InputPiece,
        Some("run") => WorkerMessage::Run,
        _ => WorkerMessage::Ignore,
    }
}

/// Whether the shared youtubei.js bundle must be imported before running:
/// only production Electron builds ship it, and only a cold player parse
/// needs it. Development and web builds bundle youtubei.js themselves.
pub fn should_import_youtubei_bundle(
    is_electron: bool,
    is_development: bool,
    operation: &str,
    bundle_already_loaded: bool,
) -> bool {
    is_electron && !is_development && operation == "extractPlayer" && !bundle_already_loaded
}

/// The reply posted after a job's result value has been sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoneMessage {
    pub message_type: &'static str,
    pub id: i64,
}

pub fn done_message(id: i64) -> DoneMessage {
    DoneMessage {
        message_type: "done",
        id,
    }
}

/// The error reply: name and message always cross, but `details` only
/// for a sync-server data-loss error, as in the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorMessage<D> {
    pub message_type: &'static str,
    pub id: i64,
    pub name: String,
    pub message: String,
    pub details: Option<D>,
}

pub fn error_message<D>(
    id: i64,
    name: impl Into<String>,
    message: impl Into<String>,
    details: Option<D>,
) -> ErrorMessage<D> {
    let name = name.into();
    let details = if name == "SyncServerDataLossError" {
        details
    } else {
        None
    };
    ErrorMessage {
        message_type: "error",
        id,
        name,
        message: message.into(),
        details,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_without_a_safe_integer_id_are_ignored() {
        assert_eq!(
            classify_worker_message(None, Some("run")),
            WorkerMessage::Ignore
        );
        assert_eq!(
            classify_worker_message(None, Some("value")),
            WorkerMessage::Ignore
        );
    }

    #[test]
    fn value_and_chunk_pieces_are_input_and_run_executes() {
        assert_eq!(
            classify_worker_message(Some(1), Some("value")),
            WorkerMessage::InputPiece
        );
        assert_eq!(
            classify_worker_message(Some(1), Some("chunk")),
            WorkerMessage::InputPiece
        );
        assert_eq!(
            classify_worker_message(Some(1), Some("run")),
            WorkerMessage::Run
        );
        assert_eq!(
            classify_worker_message(Some(1), Some("other")),
            WorkerMessage::Ignore
        );
        assert_eq!(
            classify_worker_message(Some(1), None),
            WorkerMessage::Ignore
        );
    }

    #[test]
    fn bundle_imports_only_for_cold_player_parse_in_production_electron() {
        assert!(should_import_youtubei_bundle(
            true,
            false,
            "extractPlayer",
            false
        ));
        assert!(!should_import_youtubei_bundle(
            false,
            false,
            "extractPlayer",
            false
        ));
        assert!(!should_import_youtubei_bundle(
            true,
            true,
            "extractPlayer",
            false
        ));
        assert!(!should_import_youtubei_bundle(
            true,
            false,
            "parseFeed",
            false
        ));
        assert!(!should_import_youtubei_bundle(
            true,
            false,
            "extractPlayer",
            true
        ));
    }

    #[test]
    fn done_and_error_replies_keep_the_original_shape() {
        assert_eq!(
            done_message(7),
            DoneMessage {
                message_type: "done",
                id: 7
            }
        );
        let plain = error_message(7, "TypeError", "boom", Some("secret"));
        assert_eq!(plain.message_type, "error");
        assert_eq!(plain.details, None);
        let loss = error_message(7, "SyncServerDataLossError", "lost", Some("details"));
        assert_eq!(loss.details, Some("details"));
    }
}
