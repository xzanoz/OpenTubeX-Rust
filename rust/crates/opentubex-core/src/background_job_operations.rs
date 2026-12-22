//! Port of `src/renderer/helpers/background-job-operations.js`.
//!
//! Caller boundary: executing each operation stays with the caller,
//! which owns the youtubei.js player extraction, the sync-history
//! merge, the sync-server privacy crypto, the backup readers, and
//! the subscription feed processing (all ported or bridged
//! separately). This module is the dispatch table: which operation
//! names exist, which handler each goes to, which input fields the
//! source reads off the input object, and how the one operation
//! with its own branching (`processSubscriptionFeed`) proceeds.
//! `executeBackgroundJob` is exercised indirectly by
//! `tests/unit/renderer-processing.test.mjs`; no test asserts the
//! dispatch table itself, so the tests below follow the branches of
//! the source.

/// The error the source throws for an operation it does not know.
pub const UNKNOWN_OPERATION_ERROR: &str = "Unknown background operation";

/// One operation `executeBackgroundJob` accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundJobOperation {
    ExtractPlayer,
    MergeHistory,
    UpdateHistorySnapshot,
    ApplyRemoteHistoryChanges,
    EncryptSyncDocument,
    DecryptSyncDocument,
    DecryptLegacySyncDocument,
    CreateUnifiedBackup,
    ReadUnifiedBackup,
    ReadNewPipeBackup,
    Stringify,
    Clone,
    ProcessSubscriptionFeed,
}

/// Every operation, in the source switch's order.
pub const BACKGROUND_JOB_OPERATIONS: [BackgroundJobOperation; 13] = [
    BackgroundJobOperation::ExtractPlayer,
    BackgroundJobOperation::MergeHistory,
    BackgroundJobOperation::UpdateHistorySnapshot,
    BackgroundJobOperation::ApplyRemoteHistoryChanges,
    BackgroundJobOperation::EncryptSyncDocument,
    BackgroundJobOperation::DecryptSyncDocument,
    BackgroundJobOperation::DecryptLegacySyncDocument,
    BackgroundJobOperation::CreateUnifiedBackup,
    BackgroundJobOperation::ReadUnifiedBackup,
    BackgroundJobOperation::ReadNewPipeBackup,
    BackgroundJobOperation::Stringify,
    BackgroundJobOperation::Clone,
    BackgroundJobOperation::ProcessSubscriptionFeed,
];

impl BackgroundJobOperation {
    /// The operation name as it arrives in a job message.
    pub fn as_str(self) -> &'static str {
        match self {
            BackgroundJobOperation::ExtractPlayer => "extractPlayer",
            BackgroundJobOperation::MergeHistory => "mergeHistory",
            BackgroundJobOperation::UpdateHistorySnapshot => "updateHistorySnapshot",
            BackgroundJobOperation::ApplyRemoteHistoryChanges => "applyRemoteHistoryChanges",
            BackgroundJobOperation::EncryptSyncDocument => "encryptSyncDocument",
            BackgroundJobOperation::DecryptSyncDocument => "decryptSyncDocument",
            BackgroundJobOperation::DecryptLegacySyncDocument => "decryptLegacySyncDocument",
            BackgroundJobOperation::CreateUnifiedBackup => "createUnifiedBackup",
            BackgroundJobOperation::ReadUnifiedBackup => "readUnifiedBackup",
            BackgroundJobOperation::ReadNewPipeBackup => "readNewPipeBackup",
            BackgroundJobOperation::Stringify => "stringify",
            BackgroundJobOperation::Clone => "clone",
            BackgroundJobOperation::ProcessSubscriptionFeed => "processSubscriptionFeed",
        }
    }

    /// The operation a name selects, or the source's error for a
    /// name the switch does not know.
    pub fn from_name(name: &str) -> Result<Self, &'static str> {
        BACKGROUND_JOB_OPERATIONS
            .into_iter()
            .find(|operation| operation.as_str() == name)
            .ok_or(UNKNOWN_OPERATION_ERROR)
    }

    /// Which handler the source calls for this operation.
    pub fn handler(self) -> BackgroundJobHandler {
        match self {
            BackgroundJobOperation::ExtractPlayer => BackgroundJobHandler::YoutubeiPlayer,
            BackgroundJobOperation::MergeHistory
            | BackgroundJobOperation::UpdateHistorySnapshot
            | BackgroundJobOperation::ApplyRemoteHistoryChanges => {
                BackgroundJobHandler::SyncHistoryMerge
            }
            BackgroundJobOperation::EncryptSyncDocument
            | BackgroundJobOperation::DecryptSyncDocument
            | BackgroundJobOperation::DecryptLegacySyncDocument => {
                BackgroundJobHandler::SyncServerPrivacyCrypto
            }
            BackgroundJobOperation::CreateUnifiedBackup
            | BackgroundJobOperation::ReadUnifiedBackup => BackgroundJobHandler::UnifiedBackup,
            BackgroundJobOperation::ReadNewPipeBackup => BackgroundJobHandler::NewPipeImport,
            BackgroundJobOperation::Stringify => BackgroundJobHandler::JsonStringify,
            BackgroundJobOperation::Clone => BackgroundJobHandler::StructuredClone,
            BackgroundJobOperation::ProcessSubscriptionFeed => {
                BackgroundJobHandler::SubscriptionFeedProcessing
            }
        }
    }

    /// The input fields the source reads off the input object, in
    /// call order. An empty list means the whole input is passed to
    /// the handler unchanged.
    pub fn input_fields(self) -> &'static [&'static str] {
        match self {
            BackgroundJobOperation::ExtractPlayer => &["source", "playerId"],
            BackgroundJobOperation::EncryptSyncDocument => {
                &["data", "exportedKey", "salt", "context", "options"]
            }
            BackgroundJobOperation::DecryptSyncDocument => &["payload", "exportedKey", "context"],
            BackgroundJobOperation::DecryptLegacySyncDocument => &["payload", "exportedKey"],
            BackgroundJobOperation::Stringify | BackgroundJobOperation::Clone => &["value"],
            _ => &[],
        }
    }
}

/// The module or builtin an operation is handed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundJobHandler {
    /// youtubei.js `Player.create`, from the shared bundle when the
    /// worker loaded one, else a dynamic import. Only the player's
    /// `signature_timestamp` and `data` come back.
    YoutubeiPlayer,
    /// `sync-history-merge.js`.
    SyncHistoryMerge,
    /// `sync-server-privacy-crypto.js`.
    SyncServerPrivacyCrypto,
    /// `unifiedBackup.js`.
    UnifiedBackup,
    /// `import/newpipe.js`.
    NewPipeImport,
    /// `JSON.stringify(input.value)`.
    JsonStringify,
    /// `structuredClone(input.value)`.
    StructuredClone,
    /// `subscriptionFeedProcessing.js`, dynamically imported. Only
    /// Capacitor runs this in a worker; Electron parses feeds in its
    /// utility process, whose worker cannot load the shared
    /// youtubei.js bundle.
    SubscriptionFeedProcessing,
}

/// How a `processSubscriptionFeed` job proceeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessSubscriptionFeedPlan {
    /// No file: process the input as given.
    ProcessInput,
    /// A closed-app result on Android whose payload file this
    /// worker alone reads came back `null`: report `{ replaced: true }`.
    Replaced,
    /// The payload already holds entries: return them with their
    /// `backgroundFormat`, unprocessed.
    ReturnEntries,
    /// Process the remaining options with the read payload, and
    /// attach its `backgroundFormat` to the result.
    ProcessPayload,
}

/// The branch `processSubscriptionFeed` takes. `file_present` is
/// `input.file !== undefined`; `payload_is_null` and
/// `background_format` describe the payload read from that file and
/// are ignored when there is no file.
pub fn process_subscription_feed_plan(
    file_present: bool,
    payload_is_null: bool,
    background_format: Option<&str>,
) -> ProcessSubscriptionFeedPlan {
    if !file_present {
        ProcessSubscriptionFeedPlan::ProcessInput
    } else if payload_is_null {
        ProcessSubscriptionFeedPlan::Replaced
    } else if background_format == Some("entries") {
        ProcessSubscriptionFeedPlan::ReturnEntries
    } else {
        ProcessSubscriptionFeedPlan::ProcessPayload
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_round_trips_by_name() {
        assert_eq!(BACKGROUND_JOB_OPERATIONS.len(), 13);
        for operation in BACKGROUND_JOB_OPERATIONS {
            assert_eq!(
                BackgroundJobOperation::from_name(operation.as_str()),
                Ok(operation)
            );
        }
    }

    #[test]
    fn unknown_operations_throw_the_source_error() {
        assert_eq!(
            BackgroundJobOperation::from_name("deleteEverything"),
            Err("Unknown background operation")
        );
        assert_eq!(
            BackgroundJobOperation::from_name(""),
            Err(UNKNOWN_OPERATION_ERROR)
        );
    }

    #[test]
    fn handlers_group_like_the_source_imports() {
        use BackgroundJobHandler as Handler;
        use BackgroundJobOperation as Operation;
        assert_eq!(Operation::ExtractPlayer.handler(), Handler::YoutubeiPlayer);
        assert_eq!(Operation::MergeHistory.handler(), Handler::SyncHistoryMerge);
        assert_eq!(
            Operation::ApplyRemoteHistoryChanges.handler(),
            Handler::SyncHistoryMerge
        );
        assert_eq!(
            Operation::DecryptLegacySyncDocument.handler(),
            Handler::SyncServerPrivacyCrypto
        );
        assert_eq!(
            Operation::CreateUnifiedBackup.handler(),
            Handler::UnifiedBackup
        );
        assert_eq!(
            Operation::ReadNewPipeBackup.handler(),
            Handler::NewPipeImport
        );
        assert_eq!(Operation::Stringify.handler(), Handler::JsonStringify);
        assert_eq!(Operation::Clone.handler(), Handler::StructuredClone);
        assert_eq!(
            Operation::ProcessSubscriptionFeed.handler(),
            Handler::SubscriptionFeedProcessing
        );
    }

    #[test]
    fn input_fields_match_the_destructured_calls() {
        use BackgroundJobOperation as Operation;
        assert_eq!(
            Operation::EncryptSyncDocument.input_fields(),
            ["data", "exportedKey", "salt", "context", "options"]
        );
        assert_eq!(
            Operation::DecryptSyncDocument.input_fields(),
            ["payload", "exportedKey", "context"]
        );
        assert_eq!(
            Operation::ExtractPlayer.input_fields(),
            ["source", "playerId"]
        );
        assert_eq!(Operation::Stringify.input_fields(), ["value"]);
        // Whole-input operations read no fields off the object.
        assert!(Operation::MergeHistory.input_fields().is_empty());
        assert!(Operation::ReadUnifiedBackup.input_fields().is_empty());
    }

    #[test]
    fn subscription_feed_branches_on_the_file_and_payload() {
        use ProcessSubscriptionFeedPlan as Plan;
        assert_eq!(
            process_subscription_feed_plan(false, false, None),
            Plan::ProcessInput
        );
        assert_eq!(
            process_subscription_feed_plan(true, true, None),
            Plan::Replaced
        );
        assert_eq!(
            process_subscription_feed_plan(true, false, Some("entries")),
            Plan::ReturnEntries
        );
        assert_eq!(
            process_subscription_feed_plan(true, false, Some("rss")),
            Plan::ProcessPayload
        );
        assert_eq!(
            process_subscription_feed_plan(true, false, None),
            Plan::ProcessPayload
        );
    }
}
