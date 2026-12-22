//! Port of the pure stage and guard logic of
//! `src/renderer/components/Settings/Sync/SyncPairing.vue`.
//!
//! Caller boundary: the caller owns Vue, QR rendering, the sync-server
//! client, pairing cryptography, timers, focus, the store, and i18n. It
//! supplies already-normalized server origins and parsed payloads, runs the
//! network and crypto steps in the original order, and applies the stage
//! and cleanup decisions returned here.

/// Invites stay valid longer than the server's two-minute session because
/// the device being added still has to open its settings and scan the code.
pub const INVITE_TTL_MS: u64 = 5 * 60 * 1000;
pub const POLL_INTERVAL_MS: u64 = 2000;
pub const QR_ERROR_CORRECTION_LEVEL: &str = "M";
pub const QR_MARGIN: u32 = 2;
pub const QR_WIDTH: u32 = 320;
pub const PAIRED_EVENT: &str = "paired";
pub const PAIRED_APPROVED: &str = "approved";
pub const PAIRED_COMPLETED: &str = "completed";

pub const RECEIVE_STAGES: [&str; 8] = [
    "name",
    "scanning",
    "manual",
    "creating",
    "waiting",
    "finishing",
    "confirm",
    "error",
];
pub const APPROVE_STAGES: [&str; 9] = [
    "scanning",
    "manual",
    "checking",
    "confirm",
    "inviting",
    "invite",
    "approving",
    "approved",
    "error",
];

/// The mobile apps offer manual entry instead of an error page when the
/// camera is unavailable.
pub fn manual_entry_without_camera(is_capacitor: bool) -> bool {
    is_capacitor
}

/// `submitInvite` only runs from the scanning or manual receive stages.
pub fn receive_stage_accepts_invite(stage: &str) -> bool {
    matches!(stage, "scanning" | "manual")
}

/// `handleScan` only runs from the scanning or manual approve stages.
pub fn approve_stage_accepts_code(stage: &str) -> bool {
    matches!(stage, "scanning" | "manual")
}

/// Both capability flags must be exactly `1`.
pub fn capabilities_support_pairing(key_pairing: i64, encrypted_sync: i64) -> bool {
    key_pairing == 1 && encrypted_sync == 1
}

/// A 409 while creating a session from an invite means another device
/// already used that invite.
pub fn invite_create_conflict(has_invite: bool, status: Option<u16>) -> bool {
    has_invite && status == Some(409)
}

/// A parsed payload belongs to this server only when its origin equals the
/// normalized configured origin.
pub fn origin_matches(payload_origin: &str, normalized_server_origin: &str) -> bool {
    payload_origin == normalized_server_origin
}

/// The system device name replaces the fallback only while the field still
/// shows the fallback.
pub fn device_name_from_system<'a>(
    current: &'a str,
    fallback: &str,
    system_name: Option<&'a str>,
) -> &'a str {
    match system_name.map(str::trim) {
        Some(name) if !name.is_empty() && current == fallback => name,
        _ => current,
    }
}

/// The requested device name, trimmed; `None` is the required-name error.
pub fn requested_device_name(name: &str) -> Option<&str> {
    let trimmed = name.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Manual code entry submits the trimmed code, and only when non-empty.
pub fn manual_code_to_submit(code: &str) -> Option<&str> {
    let trimmed = code.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Stage after the approve scanner reports itself unavailable.
pub fn scanner_unavailable_stage(manual_entry_without_camera: bool) -> &'static str {
    if manual_entry_without_camera {
        "manual"
    } else {
        "error"
    }
}

/// Expiry timestamp stamped on a freshly shown invite.
pub fn invite_expires_at(now_ms: u64) -> u64 {
    now_ms + INVITE_TTL_MS
}

/// What one invite poll should do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvitePoll {
    /// No session yet and the invite has not expired: poll again.
    PollAgain,
    /// No session by the expiry time: the request changed.
    Expired,
    /// A session registered: derive the request and show its code.
    SessionReady,
}

pub fn invite_poll(session_present: bool, now_ms: u64, expires_at_ms: u64) -> InvitePoll {
    if session_present {
        InvitePoll::SessionReady
    } else if now_ms >= expires_at_ms {
        InvitePoll::Expired
    } else {
        InvitePoll::PollAgain
    }
}

/// A 404 while polling an invite only means the other device has not
/// registered its key yet; every other error propagates.
pub fn invite_poll_error_is_pending(status: Option<u16>) -> bool {
    status == Some(404)
}

/// Only the inviting account may claim a session created from its invite.
pub fn invite_account_mismatch(
    invite_account_id: Option<&str>,
    session_account_id: Option<&str>,
) -> bool {
    match (invite_account_id, session_account_id) {
        (Some(invite), Some(session)) => invite != session,
        _ => false,
    }
}

/// The account a polled request binds to: the session's account when it has
/// one, otherwise the request stays unbound.
pub fn bound_account_id(session_account_id: Option<&str>) -> Option<&str> {
    session_account_id
}

/// After approval, a receiver that already showed a comparison code
/// completes only when the transferred verification code matches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverConfirmation {
    Complete,
    ShowVerificationCode,
    RequestChanged,
}

pub fn receiver_confirmation(
    comparison_code: &str,
    transferred_verification_code: &str,
) -> ReceiverConfirmation {
    if comparison_code.is_empty() {
        ReceiverConfirmation::ShowVerificationCode
    } else if comparison_code == transferred_verification_code {
        ReceiverConfirmation::Complete
    } else {
        ReceiverConfirmation::RequestChanged
    }
}

/// `confirmReceiver` only completes from the confirm stage with a transfer.
pub fn can_confirm_receiver(has_transfer: bool, stage: &str) -> bool {
    has_transfer && stage == "confirm"
}

/// Which stored document proves the transferred privacy key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyVerification {
    FirstCollection,
    LegacyDocument,
    Unavailable,
}

pub fn privacy_verification(
    has_first_collection: bool,
    has_legacy_encrypted_data: bool,
    legacy_payload_present: bool,
) -> PrivacyVerification {
    if has_first_collection {
        PrivacyVerification::FirstCollection
    } else if has_legacy_encrypted_data && legacy_payload_present {
        PrivacyVerification::LegacyDocument
    } else {
        PrivacyVerification::Unavailable
    }
}

/// Cleanup when an invite is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteRelease {
    Nothing,
    /// Approved: only cancel the client.
    CancelClient,
    /// Unapproved: delete the registered session so it cannot be approved
    /// later, then cancel the client.
    CancelSessionThenClient,
}

pub fn invite_release(has_invite: bool, approved: bool) -> InviteRelease {
    match (has_invite, approved) {
        (false, _) => InviteRelease::Nothing,
        (true, true) => InviteRelease::CancelClient,
        (true, false) => InviteRelease::CancelSessionThenClient,
    }
}

/// Closing the receiver cancels its session only before it was consumed.
pub fn close_receiver_cancels_session(has_receiver: bool, consumed: bool) -> bool {
    has_receiver && !consumed
}

/// The approving device reuses the comparison code it showed, or a fresh
/// random code supplied by the caller when there was none.
pub fn approval_verification_code<'a>(comparison_code: &'a str, random_code: &'a str) -> &'a str {
    if comparison_code.is_empty() {
        random_code
    } else {
        comparison_code
    }
}

/// An async step may continue only while its sequence is still current and
/// its prompt is still open.
pub fn step_is_current(sequence: u64, current_sequence: u64, prompt_open: bool) -> bool {
    sequence == current_sequence && prompt_open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_gate_code_submission() {
        assert!(receive_stage_accepts_invite("scanning"));
        assert!(receive_stage_accepts_invite("manual"));
        assert!(!receive_stage_accepts_invite("waiting"));
        assert!(approve_stage_accepts_code("manual"));
        assert!(!approve_stage_accepts_code("checking"));
        assert_eq!(RECEIVE_STAGES[0], "name");
        assert_eq!(APPROVE_STAGES[7], "approved");
    }

    #[test]
    fn capability_and_conflict_rules() {
        assert!(capabilities_support_pairing(1, 1));
        assert!(!capabilities_support_pairing(1, 0));
        assert!(!capabilities_support_pairing(2, 1));
        assert!(invite_create_conflict(true, Some(409)));
        assert!(!invite_create_conflict(false, Some(409)));
        assert!(!invite_create_conflict(true, Some(500)));
        assert!(invite_poll_error_is_pending(Some(404)));
        assert!(!invite_poll_error_is_pending(None));
    }

    #[test]
    fn device_name_rules() {
        assert_eq!(
            device_name_from_system("This Device", "This Device", Some(" Pixel ")),
            "Pixel"
        );
        assert_eq!(
            device_name_from_system("Mine", "This Device", Some("Pixel")),
            "Mine"
        );
        assert_eq!(
            device_name_from_system("This Device", "This Device", Some("  ")),
            "This Device"
        );
        assert_eq!(requested_device_name("  Phone "), Some("Phone"));
        assert_eq!(requested_device_name("   "), None);
        assert_eq!(manual_code_to_submit(" code "), Some("code"));
        assert_eq!(manual_code_to_submit(""), None);
    }

    #[test]
    fn invite_polling_and_accounts() {
        assert_eq!(invite_expires_at(1_000), 301_000);
        assert_eq!(invite_poll(false, 10, 20), InvitePoll::PollAgain);
        assert_eq!(invite_poll(false, 20, 20), InvitePoll::Expired);
        assert_eq!(invite_poll(true, 30, 20), InvitePoll::SessionReady);
        assert!(invite_account_mismatch(Some("a"), Some("b")));
        assert!(!invite_account_mismatch(Some("a"), None));
        assert!(!invite_account_mismatch(None, Some("b")));
        assert_eq!(bound_account_id(Some("a")), Some("a"));
        assert_eq!(bound_account_id(None), None);
        assert!(origin_matches("https://x", "https://x"));
        assert!(!origin_matches("https://y", "https://x"));
    }

    #[test]
    fn confirmation_and_verification() {
        assert_eq!(
            receiver_confirmation("", "123"),
            ReceiverConfirmation::ShowVerificationCode
        );
        assert_eq!(
            receiver_confirmation("123", "123"),
            ReceiverConfirmation::Complete
        );
        assert_eq!(
            receiver_confirmation("123", "999"),
            ReceiverConfirmation::RequestChanged
        );
        assert!(can_confirm_receiver(true, "confirm"));
        assert!(!can_confirm_receiver(true, "waiting"));
        assert_eq!(
            privacy_verification(true, true, true),
            PrivacyVerification::FirstCollection
        );
        assert_eq!(
            privacy_verification(false, true, true),
            PrivacyVerification::LegacyDocument
        );
        assert_eq!(
            privacy_verification(false, true, false),
            PrivacyVerification::Unavailable
        );
        assert_eq!(
            privacy_verification(false, false, false),
            PrivacyVerification::Unavailable
        );
    }

    #[test]
    fn cleanup_and_misc() {
        assert_eq!(invite_release(false, false), InviteRelease::Nothing);
        assert_eq!(invite_release(true, true), InviteRelease::CancelClient);
        assert_eq!(
            invite_release(true, false),
            InviteRelease::CancelSessionThenClient
        );
        assert!(close_receiver_cancels_session(true, false));
        assert!(!close_receiver_cancels_session(true, true));
        assert_eq!(approval_verification_code("abc", "xyz"), "abc");
        assert_eq!(approval_verification_code("", "xyz"), "xyz");
        assert_eq!(scanner_unavailable_stage(true), "manual");
        assert_eq!(scanner_unavailable_stage(false), "error");
        assert!(manual_entry_without_camera(true));
        assert!(step_is_current(3, 3, true));
        assert!(!step_is_current(3, 4, true));
        assert!(!step_is_current(3, 3, false));
    }
}
