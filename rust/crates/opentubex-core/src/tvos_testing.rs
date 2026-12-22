//! Port of `src/tvos/testing.js`.
//!
//! Caller boundary: the store dispatches, the sync server client, the
//! pairing and privacy crypto, and the random ids and codes stay with the
//! caller, which only builds this test-only API with `TVOS_CORE_TESTING=1`.
//! This module builds the payloads those calls carry, picks the profile a
//! creation added, and holds the scoped action state.

/// The privacy passphrase registration derives from the password.
pub fn privacy_passphrase(password: &str) -> String {
    format!("{password} passphrase")
}

/// The device name registration reports: the device's own, or `Harness`
/// when it has none, which an empty name also counts as.
pub fn device_name(name: Option<&str>) -> &str {
    match name {
        Some(name) if !name.is_empty() => name,
        _ => "Harness",
    }
}

/// The `authenticateSyncServer` payload for registering a core. The caller
/// adds the rest of the device system info beside the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterRequest {
    pub mode: &'static str,
    pub server_url: String,
    pub username: String,
    pub password: String,
    pub privacy_passphrase: String,
    pub device_id: String,
    pub device_name: String,
}

pub fn register_request(
    server_url: &str,
    username: &str,
    password: &str,
    device_id: &str,
    name: Option<&str>,
) -> RegisterRequest {
    RegisterRequest {
        mode: "register",
        server_url: server_url.to_string(),
        username: username.to_string(),
        password: password.to_string(),
        privacy_passphrase: privacy_passphrase(password),
        device_id: device_id.to_string(),
        device_name: device_name(name).to_string(),
    }
}

/// The device info the approving side encrypts for the pairing recipient:
/// its name, and empty platform fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientDeviceInfo {
    pub name: String,
    pub platform: &'static str,
    pub architecture: &'static str,
    pub release: &'static str,
}

pub fn recipient_device_info(recipient_device_name: &str) -> RecipientDeviceInfo {
    RecipientDeviceInfo {
        name: recipient_device_name.to_string(),
        platform: "",
        architecture: "",
        release: "",
    }
}

/// The error when the claimed pairing session no longer matches the
/// request that was bound to the account.
pub const PAIRING_CHANGED_ERROR: &str = "The pairing request changed";

/// Whether pairing approval may proceed, or fails with
/// [`PAIRING_CHANGED_ERROR`].
pub fn pairing_may_proceed(session_matches_request: bool) -> bool {
    session_matches_request
}

/// The fields of the encrypted pairing payload. The caller supplies the
/// token, privacy key, and salt from the store and the privacy key format
/// version from its helper; nothing here reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingPayload {
    pub username: String,
    pub token: String,
    pub key: String,
    pub salt: String,
    pub version: String,
    pub verification_code: String,
}

pub fn pairing_payload(
    username: &str,
    token: &str,
    key: &str,
    salt: &str,
    version: &str,
    verification_code: &str,
) -> PairingPayload {
    PairingPayload {
        username: username.to_string(),
        token: token.to_string(),
        key: key.to_string(),
        salt: salt.to_string(),
        version: version.to_string(),
        verification_code: verification_code.to_string(),
    }
}

/// The `createProfile` payload: black on white, no subscriptions, and the
/// `separate` flag only present when the profile keeps its own history
/// and playlists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateProfile {
    pub name: String,
    pub bg_color: &'static str,
    pub text_color: &'static str,
    pub separate: Option<bool>,
}

pub fn create_profile(name: &str, separate: bool) -> CreateProfile {
    CreateProfile {
        name: name.to_string(),
        bg_color: "#000000",
        text_color: "#FFFFFF",
        separate: if separate { Some(true) } else { None },
    }
}

/// The profile a creation added: the first whose id was not known before.
/// The source reads its `_id` unguarded, so finding none is an error
/// there; here it is `None`.
pub fn new_profile_id<'a>(known_ids: &[&str], current_ids: &[&'a str]) -> Option<&'a str> {
    current_ids
        .iter()
        .find(|id| !known_ids.contains(id))
        .copied()
}

/// A held data scope action, such as a slow write, that runs until it is
/// released. Holding again replaces the release handle, so the earlier
/// action is never released, as in the source.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HeldAction {
    held: bool,
    overwritten: usize,
}

impl HeldAction {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts holding an action.
    pub fn hold(&mut self) {
        if self.held {
            self.overwritten += 1;
        }
        self.held = true;
    }

    /// Releases the held action, if any. Releasing with nothing held, or
    /// twice, does nothing. Returns whether an action was released.
    pub fn release(&mut self) -> bool {
        let was_held = self.held;
        self.held = false;
        was_held
    }

    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Actions a later hold left unreleasable.
    pub fn overwritten(&self) -> usize {
        self.overwritten
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_derives_passphrase_and_device_name() {
        assert_eq!(privacy_passphrase("hunter2"), "hunter2 passphrase");
        assert_eq!(privacy_passphrase(""), " passphrase");
        assert_eq!(device_name(Some("Living Room")), "Living Room");
        assert_eq!(device_name(Some("")), "Harness");
        assert_eq!(device_name(None), "Harness");
    }

    #[test]
    fn register_request_carries_the_source_fields() {
        let request = register_request("https://sync.example", "zan", "pw", "dev1", None);
        assert_eq!(request.mode, "register");
        assert_eq!(request.server_url, "https://sync.example");
        assert_eq!(request.privacy_passphrase, "pw passphrase");
        assert_eq!(request.device_id, "dev1");
        assert_eq!(request.device_name, "Harness");
    }

    #[test]
    fn recipient_info_has_empty_platform_fields() {
        let info = recipient_device_info("Phone");
        assert_eq!(info.name, "Phone");
        assert_eq!(info.platform, "");
        assert_eq!(info.architecture, "");
        assert_eq!(info.release, "");
        assert!(pairing_may_proceed(true));
        assert!(!pairing_may_proceed(false));
        assert_eq!(PAIRING_CHANGED_ERROR, "The pairing request changed");
    }

    #[test]
    fn pairing_payload_keeps_every_field() {
        let payload = pairing_payload("zan", "tok", "key", "salt", "v1", "123456");
        assert_eq!(payload.username, "zan");
        assert_eq!(payload.token, "tok");
        assert_eq!(payload.verification_code, "123456");
    }

    #[test]
    fn separate_is_only_present_when_asked() {
        let shared = create_profile("Shared", false);
        assert_eq!(shared.bg_color, "#000000");
        assert_eq!(shared.text_color, "#FFFFFF");
        assert_eq!(shared.separate, None);
        assert_eq!(create_profile("Own", true).separate, Some(true));
    }

    #[test]
    fn new_profile_is_the_first_unknown_id() {
        assert_eq!(new_profile_id(&["a", "b"], &["a", "c", "b"]), Some("c"));
        assert_eq!(new_profile_id(&[], &["a"]), Some("a"));
        assert_eq!(new_profile_id(&["a"], &["a"]), None);
        assert_eq!(new_profile_id(&["a"], &[]), None);
    }

    #[test]
    fn held_action_releases_once() {
        let mut held = HeldAction::new();
        assert!(!held.is_held());
        assert!(!held.release());
        held.hold();
        assert!(held.is_held());
        assert!(held.release());
        assert!(!held.is_held());
        assert!(!held.release());
        assert_eq!(held.overwritten(), 0);
    }

    #[test]
    fn holding_again_overwrites_the_release_handle() {
        let mut held = HeldAction::new();
        held.hold();
        held.hold();
        assert_eq!(held.overwritten(), 1);
        assert!(held.release());
        assert!(!held.release());
    }
}
