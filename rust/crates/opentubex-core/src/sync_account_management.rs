//! Pure account-management rules of
//! `src/renderer/components/Settings/Sync/SyncAccountManagement.vue`:
//! device labels, session validation, rename checks, and the
//! revoke-session sequence.
//!
//! Caller boundary: Vue rendering and reactivity, the sync-server
//! client, encrypting/decrypting device info, the store, toasts,
//! and date/relative-time formatting stay with the caller. This
//! module decides labels and step order from values the caller
//! read.

pub const UNKNOWN_DEVICE_KEY: &str = "Settings.Sync Settings.Unknown Device";
pub const ACCOUNT_MANAGEMENT_FAILED_KEY: &str = "Settings.Sync Settings.Account Management Failed";
pub const DEVICE_NAME_REQUIRED_KEY: &str = "Settings.Sync Settings.Device Name Required";
pub const DEVICE_NAME_INVALID_KEY: &str = "Settings.Sync Settings.Device Name Invalid";
pub const DEVICE_RENAMED_KEY: &str = "Settings.Sync Settings.Device Renamed";
pub const DEVICE_RENAMED_ICON: [&str; 2] = ["fas", "pen-to-square"];
pub const SESSION_REVOKED_KEY: &str = "Settings.Sync Settings.Session Revoked";
pub const SESSION_REVOKED_ICON: [&str; 2] = ["fas", "trash"];
pub const REVOKE_PARTIAL_FAILURE_KEY: &str =
    "Settings.Sync Settings.Revoke Session Partial Failure";
/// Session dates render medium date and medium time.
pub const DATE_STYLE: &str = "medium";
pub const TIME_STYLE: &str = "medium";

/// The display name of a known platform, or the raw value.
pub fn platform_name(platform: &str) -> &str {
    match platform {
        "aix" => "AIX",
        "android" => "Android",
        "darwin" => "macOS",
        "freebsd" => "FreeBSD",
        "linux" => "Linux",
        "openbsd" => "OpenBSD",
        "sunos" => "SunOS",
        "web" => "Web",
        "win32" => "Windows",
        other => other,
    }
}

/// The system line under a device: platform with its release, then
/// architecture, joined by a middle dot. Empty parts drop out, and
/// an empty platform drops its release with it.
pub fn system_label(platform: &str, release: &str, architecture: &str) -> String {
    let platform = platform_name(platform);
    let mut parts: Vec<String> = Vec::new();
    if !platform.is_empty() {
        if release.is_empty() {
            parts.push(platform.to_string());
        } else {
            parts.push(format!("{platform} {release}"));
        }
    }
    if !architecture.is_empty() {
        parts.push(architecture.to_string());
    }
    parts.join(" · ")
}

/// A session timestamp is a positive safe integer.
pub fn is_valid_session_timestamp(value: i64) -> bool {
    value > 0 && value < (1i64 << 53)
}

/// The shape checks a loaded session must pass before its device
/// info is read: valid device id (checked by the caller), a boolean
/// current flag, and valid created/last-active/expires timestamps.
pub fn session_shape_is_valid(
    device_id_valid: bool,
    current_is_boolean: bool,
    created_at: i64,
    last_active_at: i64,
    expires_at: i64,
) -> bool {
    device_id_valid
        && current_is_boolean
        && [created_at, last_active_at, expires_at]
            .iter()
            .all(|&value| is_valid_session_timestamp(value))
}

/// The current session naming a different device id updates the
/// stored one.
pub fn should_update_device_id(
    session_current: bool,
    session_device_id: &str,
    device_id: &str,
) -> bool {
    session_current && session_device_id != device_id
}

#[derive(Debug, Clone, Copy)]
pub struct SystemInfo<'a> {
    pub platform: &'a str,
    pub architecture: &'a str,
    pub release: &'a str,
}

/// The current device's stored info needs rewriting when it could
/// not be decrypted or its system details moved on. Only for the
/// current session, and only with a device name to store.
pub fn current_system_info_changed(
    session_current: bool,
    device_name: &str,
    device_info_decrypted: bool,
    stored: &SystemInfo<'_>,
    current: &SystemInfo<'_>,
) -> bool {
    session_current
        && !device_name.is_empty()
        && (!device_info_decrypted
            || stored.platform != current.platform
            || stored.architecture != current.architecture
            || stored.release != current.release)
}

/// The name kept when rewriting the current device's info: the
/// decrypted one while it is still valid, else the configured
/// device name.
pub fn rewritten_device_name<'a>(
    device_info_decrypted: bool,
    decrypted_name_valid: bool,
    decrypted_name: &'a str,
    device_name: &'a str,
) -> &'a str {
    if device_info_decrypted && decrypted_name_valid {
        decrypted_name
    } else {
        device_name
    }
}

/// A device joins the remembered devices when its info was read or
/// rewritten.
pub fn should_remember_device(device_info_decrypted: bool, system_info_changed: bool) -> bool {
    device_info_decrypted || system_info_changed
}

/// Loaded sessions replace the remembered devices only when the
/// request still carries the account's current token.
pub fn should_commit_devices(request_token: &str, current_token: Option<&str>) -> bool {
    current_token == Some(request_token)
}

/// Password login is on only when the server says exactly true.
pub fn password_login_enabled(response_value_is_true: bool) -> bool {
    response_value_is_true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestErrorAction<'a> {
    /// The session expired under the current token: expire it
    /// locally and tell the parent.
    ExpireCurrentSession,
    /// The session expired, but a newer token replaced it; the
    /// failure belongs to the old login and is dropped.
    IgnoreStaleExpiry,
    /// Show this message, or the generic failure key when empty.
    Show(&'a str),
}

pub fn request_error_action<'a>(
    session_expired: bool,
    request_token: &str,
    current_token: Option<&str>,
    error_message: &'a str,
) -> RequestErrorAction<'a> {
    if session_expired {
        if current_token == Some(request_token) {
            RequestErrorAction::ExpireCurrentSession
        } else {
            RequestErrorAction::IgnoreStaleExpiry
        }
    } else if error_message.is_empty() {
        RequestErrorAction::Show(ACCOUNT_MANAGEMENT_FAILED_KEY)
    } else {
        RequestErrorAction::Show(error_message)
    }
}

/// A rename/revoke prompt cannot close with a value while its
/// action runs; closing with no value always works.
pub fn prompt_close_blocked(action_busy: bool, has_value: bool) -> bool {
    action_busy && has_value
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameCheck<'a> {
    /// No session chosen, or another action is running.
    Blocked,
    Required,
    Invalid,
    /// The trimmed name to save.
    Save(&'a str),
}

/// Renaming trims the name, requires one, and validates it with
/// the caller's device-name check.
pub fn rename_check(
    session_chosen: bool,
    action_busy: bool,
    entered_name: &str,
    trimmed_name_valid: bool,
) -> RenameCheck<'_> {
    if !session_chosen || action_busy {
        return RenameCheck::Blocked;
    }
    let name = entered_name.trim();
    if name.is_empty() {
        RenameCheck::Required
    } else if !trimmed_name_valid {
        RenameCheck::Invalid
    } else {
        RenameCheck::Save(name)
    }
}

/// Another login of the same device exists besides this session,
/// so its synced tabs survive revoking this one.
pub fn has_other_device_logins(
    session_id: &str,
    device_id: &str,
    sessions: &[(&str, &str)],
) -> bool {
    sessions
        .iter()
        .any(|&(id, other_device_id)| id != session_id && other_device_id == device_id)
}

/// Revoking deletes the device's synced tabs when no other login
/// of the device remains.
pub fn revoke_deletes_tabs(has_other_device_logins: bool) -> bool {
    !has_other_device_logins
}

#[derive(Debug, Clone, Copy)]
pub struct RevokeState {
    /// This revoke removes the device's synced tabs.
    pub deletes_tabs: bool,
    /// The prompt already warned that tabs will be deleted.
    pub warned_deletes_tabs: bool,
    /// The session is still in the account's session list.
    pub session_active: bool,
    /// The session is this device's own login.
    pub session_current: bool,
    /// Access was already revoked in an earlier attempt.
    pub access_revoked: bool,
    /// The tabs were already deleted in an earlier attempt.
    pub tabs_deleted: bool,
}

/// The revoke sequence, one decision at a time, in source order.
/// The caller runs each step and re-asks; a failed cleanup stops
/// the sequence so it can be retried while this login still can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeStep {
    /// Tabs will be deleted but the prompt has not warned yet:
    /// warn and stop for confirmation.
    WarnTabsWillBeDeleted,
    /// Delete the device's synced tabs while this login can still
    /// retry, including when revoking the current device.
    DeleteTabsBeforeRevoke,
    RevokeAccess,
    /// With another login's credentials, remove anything the
    /// released device uploaded before its access ended. Also
    /// finishes cleanup when revocation succeeded but its response
    /// was lost.
    DeleteTabsAfterRevoke,
    /// Tell the parent this login is gone.
    EmitCurrentRevoked,
    ReloadSessions,
}

pub fn revoke_steps(state: &RevokeState) -> Vec<RevokeStep> {
    if state.deletes_tabs && !state.warned_deletes_tabs {
        return vec![RevokeStep::WarnTabsWillBeDeleted];
    }
    let mut steps = Vec::new();
    if state.deletes_tabs
        && (state.session_active || state.session_current)
        && !state.access_revoked
    {
        steps.push(RevokeStep::DeleteTabsBeforeRevoke);
    }
    if state.session_active && !state.access_revoked {
        steps.push(RevokeStep::RevokeAccess);
    }
    if state.deletes_tabs && !state.session_current {
        steps.push(RevokeStep::DeleteTabsAfterRevoke);
    }
    steps.push(if state.session_current {
        RevokeStep::EmitCurrentRevoked
    } else {
        RevokeStep::ReloadSessions
    });
    steps
}

/// How a revoke failure is worded once part of it already landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeErrorWording {
    /// Access is gone; prefix the error with the revoked notice.
    RevokedPrefix,
    /// Only the tabs are gone; the generic partial-failure key.
    PartialFailure,
    Plain,
}

pub fn revoke_error_wording(
    access_revoked: bool,
    tabs_deleted: bool,
    has_error: bool,
) -> RevokeErrorWording {
    if access_revoked && has_error {
        RevokeErrorWording::RevokedPrefix
    } else if tabs_deleted && has_error {
        RevokeErrorWording::PartialFailure
    } else {
        RevokeErrorWording::Plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_labels() {
        assert_eq!(platform_name("darwin"), "macOS");
        assert_eq!(platform_name("win32"), "Windows");
        assert_eq!(platform_name("plan9"), "plan9");
        assert_eq!(system_label("linux", "6.8", "x64"), "Linux 6.8 · x64");
        assert_eq!(system_label("web", "", ""), "Web");
        assert_eq!(system_label("", "6.8", "arm64"), "arm64");
        assert_eq!(system_label("", "", ""), "");
    }

    #[test]
    fn session_shape_checks() {
        assert!(session_shape_is_valid(true, true, 1, 2, 3));
        assert!(!session_shape_is_valid(false, true, 1, 2, 3));
        assert!(!session_shape_is_valid(true, false, 1, 2, 3));
        assert!(!session_shape_is_valid(true, true, 0, 2, 3));
        assert!(!session_shape_is_valid(true, true, 1, -2, 3));
        assert!(is_valid_session_timestamp((1i64 << 53) - 1));
        assert!(!is_valid_session_timestamp(1i64 << 53));
        assert!(should_update_device_id(true, "new", "old"));
        assert!(!should_update_device_id(false, "new", "old"));
        assert!(!should_update_device_id(true, "same", "same"));
    }

    #[test]
    fn current_system_info_rewrite() {
        let stored = SystemInfo {
            platform: "linux",
            architecture: "x64",
            release: "6.7",
        };
        let current = SystemInfo {
            release: "6.8",
            ..stored
        };
        assert!(current_system_info_changed(
            true, "Phone", true, &stored, &current
        ));
        assert!(!current_system_info_changed(
            true, "Phone", true, &stored, &stored
        ));
        assert!(current_system_info_changed(
            true, "Phone", false, &stored, &stored
        ));
        assert!(!current_system_info_changed(
            false, "Phone", false, &stored, &current
        ));
        assert!(!current_system_info_changed(
            true, "", false, &stored, &current
        ));
        assert_eq!(
            rewritten_device_name(true, true, "Stored", "Configured"),
            "Stored"
        );
        assert_eq!(
            rewritten_device_name(true, false, "Stored", "Configured"),
            "Configured"
        );
        assert_eq!(
            rewritten_device_name(false, true, "Stored", "Configured"),
            "Configured"
        );
        assert!(should_remember_device(true, false));
        assert!(should_remember_device(false, true));
        assert!(!should_remember_device(false, false));
    }

    #[test]
    fn token_and_error_rules() {
        assert!(should_commit_devices("tok", Some("tok")));
        assert!(!should_commit_devices("tok", Some("newer")));
        assert!(!should_commit_devices("tok", None));
        assert!(password_login_enabled(true));
        assert!(!password_login_enabled(false));
        assert_eq!(
            request_error_action(true, "tok", Some("tok"), "boom"),
            RequestErrorAction::ExpireCurrentSession
        );
        assert_eq!(
            request_error_action(true, "tok", Some("newer"), "boom"),
            RequestErrorAction::IgnoreStaleExpiry
        );
        assert_eq!(
            request_error_action(false, "tok", Some("tok"), "boom"),
            RequestErrorAction::Show("boom")
        );
        assert_eq!(
            request_error_action(false, "tok", Some("tok"), ""),
            RequestErrorAction::Show(ACCOUNT_MANAGEMENT_FAILED_KEY)
        );
    }

    #[test]
    fn rename_checks() {
        assert_eq!(
            rename_check(false, false, "Phone", true),
            RenameCheck::Blocked
        );
        assert_eq!(
            rename_check(true, true, "Phone", true),
            RenameCheck::Blocked
        );
        assert_eq!(
            rename_check(true, false, "   ", true),
            RenameCheck::Required
        );
        assert_eq!(
            rename_check(true, false, " Phone ", false),
            RenameCheck::Invalid
        );
        assert_eq!(
            rename_check(true, false, " Phone ", true),
            RenameCheck::Save("Phone")
        );
        assert!(prompt_close_blocked(true, true));
        assert!(!prompt_close_blocked(true, false));
        assert!(!prompt_close_blocked(false, true));
    }

    #[test]
    fn other_device_logins() {
        let sessions = [("s1", "dev1"), ("s2", "dev1"), ("s3", "dev2")];
        assert!(has_other_device_logins("s1", "dev1", &sessions));
        assert!(!has_other_device_logins("s3", "dev2", &sessions));
        assert!(revoke_deletes_tabs(false));
        assert!(!revoke_deletes_tabs(true));
    }

    fn revoke_state() -> RevokeState {
        RevokeState {
            deletes_tabs: true,
            warned_deletes_tabs: true,
            session_active: true,
            session_current: false,
            access_revoked: false,
            tabs_deleted: false,
        }
    }

    #[test]
    fn revoke_sequence() {
        let mut state = revoke_state();
        state.warned_deletes_tabs = false;
        assert_eq!(
            revoke_steps(&state),
            vec![RevokeStep::WarnTabsWillBeDeleted]
        );
        state.warned_deletes_tabs = true;
        assert_eq!(
            revoke_steps(&state),
            vec![
                RevokeStep::DeleteTabsBeforeRevoke,
                RevokeStep::RevokeAccess,
                RevokeStep::DeleteTabsAfterRevoke,
                RevokeStep::ReloadSessions,
            ]
        );
        // Another login keeps the tabs: only access goes.
        state.deletes_tabs = false;
        assert_eq!(
            revoke_steps(&state),
            vec![RevokeStep::RevokeAccess, RevokeStep::ReloadSessions]
        );
        // The current device: no after-cleanup, the parent is told.
        state.deletes_tabs = true;
        state.session_current = true;
        assert_eq!(
            revoke_steps(&state),
            vec![
                RevokeStep::DeleteTabsBeforeRevoke,
                RevokeStep::RevokeAccess,
                RevokeStep::EmitCurrentRevoked,
            ]
        );
        // A retry after access already went: finish the cleanup.
        state.session_current = false;
        state.access_revoked = true;
        state.session_active = false;
        assert_eq!(
            revoke_steps(&state),
            vec![
                RevokeStep::DeleteTabsAfterRevoke,
                RevokeStep::ReloadSessions
            ]
        );
    }

    #[test]
    fn revoke_error_wording_rules() {
        assert_eq!(
            revoke_error_wording(true, true, true),
            RevokeErrorWording::RevokedPrefix
        );
        assert_eq!(
            revoke_error_wording(false, true, true),
            RevokeErrorWording::PartialFailure
        );
        assert_eq!(
            revoke_error_wording(true, true, false),
            RevokeErrorWording::Plain
        );
        assert_eq!(
            revoke_error_wording(false, false, true),
            RevokeErrorWording::Plain
        );
    }
}
