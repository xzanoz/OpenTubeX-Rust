//! Port of the pure decisions in `src/tvos/sync.js`, the sync part
//! of the Apple TV app's core API. Typing on a TV is slow, so the
//! app joins an account by pairing: it shows a code that a
//! connected device scans.
//!
//! Caller boundary: the store, the sync client, pairing crypto,
//! timers, emitting `pairingChanged`, and translation stay with the
//! caller. This module holds the status shape, the pairing stage
//! guards, and when a stale or cancelled pairing must stop.

/// How long between pairing polls.
pub const POLL_INTERVAL_MS: u64 = 2000;

/// The status the TV app reads. Empty strings and a missing last
/// sync become absent fields; the state defaults to `idle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status<'a> {
    pub configured: bool,
    pub server_url: Option<&'a str>,
    pub username: Option<&'a str>,
    pub state: &'a str,
    pub last_sync: Option<&'a str>,
    pub error: Option<&'a str>,
}

fn present(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.is_empty())
}

pub fn status<'a>(
    enabled: bool,
    token: Option<&str>,
    server_url: Option<&'a str>,
    username: Option<&'a str>,
    state: Option<&'a str>,
    last_sync: Option<&'a str>,
    error: Option<&'a str>,
) -> Status<'a> {
    Status {
        configured: enabled && present(token).is_some(),
        server_url: present(server_url),
        username: present(username),
        state: state.unwrap_or("idle"),
        last_sync: present(last_sync),
        error: present(error),
    }
}

/// The pairing stages the TV app shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingStage {
    Idle,
    Waiting,
    Finishing,
    Confirm,
    Done,
    Error,
}

pub fn stage_name(stage: PairingStage) -> &'static str {
    match stage {
        PairingStage::Idle => "idle",
        PairingStage::Waiting => "waiting",
        PairingStage::Finishing => "finishing",
        PairingStage::Confirm => "confirm",
        PairingStage::Done => "done",
        PairingStage::Error => "error",
    }
}

/// Whether pairing may start against this origin: pairing transfers
/// the privacy key, which needs an encrypted connection.
pub fn pairing_origin_allowed(origin: &str) -> bool {
    origin.starts_with("https://")
}

/// Whether the server can pair at all: both capabilities must be
/// exactly version 1.
pub fn pairing_supported(key_pairing: Option<i64>, encrypted_sync: Option<i64>) -> bool {
    key_pairing == Some(1) && encrypted_sync == Some(1)
}

/// Whether a pairing that was still starting when it was cancelled
/// must give up instead of showing its code: the attempt counter
/// moved on.
pub fn attempt_stale(started_attempt: u64, current_attempt: u64) -> bool {
    started_attempt != current_attempt
}

/// What one pairing poll does with the session it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollStep {
    /// The receiver was replaced or cancelled meanwhile; stop.
    Stop,
    /// The session no longer matches the request; fail.
    RequestChanged,
    /// Not approved yet; poll again after the interval.
    WaitAgain,
    /// Approved; consume the session and verify the key.
    Finish,
}

pub fn poll_step(
    receiver_still_active: bool,
    session_matches_request: bool,
    approved: bool,
) -> PollStep {
    if !receiver_still_active {
        PollStep::Stop
    } else if !session_matches_request {
        PollStep::RequestChanged
    } else if approved {
        PollStep::Finish
    } else {
        PollStep::WaitAgain
    }
}

/// Whether the poll binds the request to the session's account
/// before matching: only once the session names an account.
pub fn bind_to_account(session_account_id: Option<&str>) -> bool {
    session_account_id.is_some()
}

/// How the transferred privacy key is verified against the server:
/// decrypt the first collection, else the legacy document, else
/// verification is unavailable and pairing fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyPath {
    FirstCollection,
    LegacyDocument,
    Unavailable,
}

pub fn verify_path(
    first_collection: Option<&str>,
    first_collection_has_payload: bool,
    legacy_present: bool,
    legacy_has_payload: bool,
) -> VerifyPath {
    if first_collection.is_some() {
        // A first collection without a payload is unavailable, not
        // a reason to fall through to the legacy document.
        if first_collection_has_payload {
            VerifyPath::FirstCollection
        } else {
            VerifyPath::Unavailable
        }
    } else if legacy_present && legacy_has_payload {
        VerifyPath::LegacyDocument
    } else {
        VerifyPath::Unavailable
    }
}

/// Whether confirming may proceed: a receiver holding the verified
/// transfer, in the confirm stage where the user compared codes.
pub fn confirm_allowed(has_receiver: bool, has_transfer: bool, stage: PairingStage) -> bool {
    has_receiver && has_transfer && stage == PairingStage::Confirm
}

/// What cancelling a pairing does to the server session: a session
/// the connected device has not used yet ends at once; once the
/// transfer arrived there is nothing left to cancel there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelStep {
    CancelSession,
    LocalOnly,
    NothingActive,
}

pub fn cancel_step(has_receiver: bool, has_transfer: bool) -> CancelStep {
    if !has_receiver {
        CancelStep::NothingActive
    } else if has_transfer {
        CancelStep::LocalOnly
    } else {
        CancelStep::CancelSession
    }
}

/// Whether cancelling announces the idle stage: only when the stage
/// was not already idle.
pub fn cancel_announces_idle(stage: PairingStage) -> bool {
    stage != PairingStage::Idle
}

/// Whether a pairing error still owns the shown state: a pairing
/// cancelled in the meantime keeps the state of the next one.
pub fn error_owns_state(receiver_still_active: bool) -> bool {
    receiver_still_active
}

/// Whether finishing announces `done` and kicks off a sync: only
/// when this receiver is still the active one.
pub fn finish_announces_done(receiver_still_active: bool) -> bool {
    receiver_still_active
}

/// Whether the device identity needs a fresh id, and whether the
/// resolved device name needs saving back.
pub fn device_id_regenerated(stored_id_valid: bool) -> bool {
    !stored_id_valid
}

pub fn device_name_saved(resolved_name: &str, stored_name: &str) -> bool {
    resolved_name != stored_name
}

/// Whether starting pairing first saves the origin and enables
/// sync: the origin only when it changed, enabling only when off.
pub fn origin_saved(origin: &str, stored_url: &str) -> bool {
    origin != stored_url
}

pub fn sync_enabled_on_start(already_enabled: bool) -> bool {
    !already_enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_drops_empty_fields() {
        let shown = status(
            true,
            Some("tok"),
            Some("https://sync.example.com"),
            Some(""),
            None,
            Some("2026-12-22"),
            None,
        );
        assert!(shown.configured);
        assert_eq!(shown.server_url, Some("https://sync.example.com"));
        assert_eq!(shown.username, None);
        assert_eq!(shown.state, "idle");
        assert_eq!(shown.last_sync, Some("2026-12-22"));
        assert_eq!(shown.error, None);
        assert!(
            !status(
                false,
                Some("tok"),
                None,
                None,
                Some("syncing"),
                None,
                Some("x")
            )
            .configured
        );
        assert_eq!(POLL_INTERVAL_MS, 2000);
    }

    #[test]
    fn pairing_start_guards() {
        assert!(pairing_origin_allowed("https://sync.example.com"));
        assert!(!pairing_origin_allowed("http://sync.example.com"));
        assert!(pairing_supported(Some(1), Some(1)));
        assert!(!pairing_supported(Some(1), Some(2)));
        assert!(!pairing_supported(None, Some(1)));
        assert!(attempt_stale(1, 2));
        assert!(!attempt_stale(2, 2));
        assert_eq!(stage_name(PairingStage::Confirm), "confirm");
        assert!(origin_saved(
            "https://a.example.com",
            "https://b.example.com"
        ));
        assert!(!origin_saved(
            "https://a.example.com",
            "https://a.example.com"
        ));
        assert!(sync_enabled_on_start(false));
        assert!(!sync_enabled_on_start(true));
    }

    #[test]
    fn poll_steps() {
        assert_eq!(poll_step(false, true, true), PollStep::Stop);
        assert_eq!(poll_step(true, false, true), PollStep::RequestChanged);
        assert_eq!(poll_step(true, true, false), PollStep::WaitAgain);
        assert_eq!(poll_step(true, true, true), PollStep::Finish);
        assert!(bind_to_account(Some("acct")));
        assert!(!bind_to_account(None));
    }

    #[test]
    fn verify_paths() {
        assert_eq!(
            verify_path(Some("history"), true, true, true),
            VerifyPath::FirstCollection
        );
        assert_eq!(
            verify_path(Some("history"), false, true, true),
            VerifyPath::Unavailable
        );
        assert_eq!(
            verify_path(None, false, true, true),
            VerifyPath::LegacyDocument
        );
        assert_eq!(
            verify_path(None, false, true, false),
            VerifyPath::Unavailable
        );
        assert_eq!(
            verify_path(None, false, false, false),
            VerifyPath::Unavailable
        );
    }

    #[test]
    fn confirm_and_cancel_guards() {
        assert!(confirm_allowed(true, true, PairingStage::Confirm));
        assert!(!confirm_allowed(true, false, PairingStage::Confirm));
        assert!(!confirm_allowed(true, true, PairingStage::Waiting));
        assert_eq!(cancel_step(true, false), CancelStep::CancelSession);
        assert_eq!(cancel_step(true, true), CancelStep::LocalOnly);
        assert_eq!(cancel_step(false, false), CancelStep::NothingActive);
        assert!(cancel_announces_idle(PairingStage::Waiting));
        assert!(!cancel_announces_idle(PairingStage::Idle));
        assert!(error_owns_state(true));
        assert!(!error_owns_state(false));
        assert!(finish_announces_done(true));
        assert!(!finish_announces_done(false));
        assert!(device_id_regenerated(false));
        assert!(!device_id_regenerated(true));
        assert!(device_name_saved("TV", "Old"));
        assert!(!device_name_saved("TV", "TV"));
    }
}
