//! Port of the pure decisions in `src/datastores/secretCipher.js`.
//!
//! Caller boundary: Electron's `safeStorage`, the Android
//! Keystore / iOS Keychain plugin, base64, and the platform
//! itself stay with the caller, which passes what they answered
//! in and carries out the plan these decisions name. No
//! JavaScript unit test covers this module directly, so the tests
//! follow the source branches.

/// Which cipher a build uses for secret settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CipherKind {
    /// Electron's `safeStorage`, keyed by the system keyring.
    SafeStorage,
    /// The Android Keystore or iOS Keychain plugin.
    Native,
    /// Secrets are stored unencrypted.
    None,
}

/// `getSecretCipher`'s platform choice: each branch only bundles
/// for its platform.
pub fn cipher_kind(is_electron_main: bool, is_capacitor: bool) -> CipherKind {
    if is_electron_main {
        CipherKind::SafeStorage
    } else if is_capacitor {
        CipherKind::Native
    } else {
        CipherKind::None
    }
}

/// The cipher is chosen once and the same promise handed back
/// every time, so the first platform answer wins.
#[derive(Default)]
pub struct CipherChoice {
    chosen: Option<CipherKind>,
}

impl CipherChoice {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, is_electron_main: bool, is_capacitor: bool) -> CipherKind {
        *self
            .chosen
            .get_or_insert_with(|| cipher_kind(is_electron_main, is_capacitor))
    }
}

/// Whether `safeStorage` may encrypt: async encryption must be
/// available, and on Linux the probe must not come back with
/// Chromium's fallback key, whose values start with `v10` and are
/// the same everywhere. Without a keyring, secrets stay
/// unencrypted and the caller warns.
pub fn safe_storage_available(
    async_encryption_available: bool,
    is_linux: bool,
    probe_starts_with_v10: bool,
) -> bool {
    async_encryption_available && !(is_linux && probe_starts_with_v10)
}

/// Whether an encrypted probe used the fallback key: its bytes,
/// read as latin1, start with `v10`.
pub fn probe_used_fallback_key(probe: &[u8]) -> bool {
    probe.starts_with(b"v10")
}

/// The warning logged when no system keyring is available.
pub const UNENCRYPTED_WARNING: &str =
    "Saving credentials unencrypted, as no system keyring is available";

/// A decrypted secret, and whether it should be encrypted again
/// with the current key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decrypted {
    pub text: String,
    pub stale: bool,
}

/// What a failed async decrypt does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptFailure {
    /// Another error, such as a keyring that is temporarily
    /// unavailable: reject, which keeps the secrets until it is
    /// available again.
    Rethrow,
    /// Read the value with the sync API while Electron still has
    /// it: with KWallet, the async API cannot read values the
    /// sync API encrypted.
    SyncFallback,
    /// Without the sync API on Linux, the value is kept
    /// (`undefined`), in case a later Electron can read it.
    Keep,
    /// Without the sync API elsewhere, the value is deleted
    /// (`null`).
    Delete,
}

/// Judges an async decrypt failure. Only an `Error` whose message
/// starts with `Error while decrypting` is a value this key
/// cannot read; `is_error` is the caller's `instanceof Error`.
pub fn decrypt_failure(
    is_error: bool,
    message: &str,
    has_sync_decrypt: bool,
    is_linux: bool,
) -> DecryptFailure {
    if !is_error || !message.starts_with("Error while decrypting") {
        return DecryptFailure::Rethrow;
    }
    if has_sync_decrypt {
        DecryptFailure::SyncFallback
    } else if is_linux {
        DecryptFailure::Keep
    } else {
        DecryptFailure::Delete
    }
}

/// What the sync fallback came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncDecrypt {
    /// Read with the old API, so it is encrypted again.
    Decrypted(Decrypted),
    /// Only a value this keyring's key cannot decrypt is
    /// deleted (`null`).
    Delete,
    /// The keyring is unavailable: the error to throw, keeping
    /// the secrets.
    KeyringUnavailable,
}

/// The error thrown when the sync fallback finds no keyring.
pub const KEYRING_UNAVAILABLE_MESSAGE: &str = "The system keyring is unavailable";

/// Judges the sync fallback: without encryption available it
/// throws rather than deleting, a value it reads is stale, and
/// one it cannot read is deleted.
pub fn sync_decrypt(encryption_available: bool, decrypted: Option<String>) -> SyncDecrypt {
    if !encryption_available {
        return SyncDecrypt::KeyringUnavailable;
    }
    match decrypted {
        Some(text) => SyncDecrypt::Decrypted(Decrypted { text, stale: true }),
        None => SyncDecrypt::Delete,
    }
}

/// The native cipher's decrypt mapping: a `null` from the plugin
/// stays deleted, and a read value carries no staleness.
pub fn native_decrypted(values: Vec<Option<String>>) -> Vec<Option<Decrypted>> {
    values
        .into_iter()
        .map(|text| text.map(|text| Decrypted { text, stale: false }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_platform_gets_its_cipher_once() {
        assert_eq!(cipher_kind(true, true), CipherKind::SafeStorage);
        assert_eq!(cipher_kind(false, true), CipherKind::Native);
        assert_eq!(cipher_kind(false, false), CipherKind::None);

        let mut choice = CipherChoice::new();
        assert_eq!(choice.get(false, true), CipherKind::Native);
        // The first choice is handed back every time.
        assert_eq!(choice.get(true, false), CipherKind::Native);
    }

    #[test]
    fn linux_fallback_keys_do_not_encrypt() {
        assert!(safe_storage_available(true, true, false));
        assert!(!safe_storage_available(true, true, true));
        // The probe only runs on Linux.
        assert!(safe_storage_available(true, false, true));
        assert!(!safe_storage_available(false, false, false));
        assert!(probe_used_fallback_key(b"v10\x01\x02"));
        assert!(!probe_used_fallback_key(b"v11\x01"));
        assert!(!probe_used_fallback_key(b"v1"));
        assert!(!probe_used_fallback_key(b""));
    }

    #[test]
    fn only_undecryptable_values_fall_back_or_go() {
        let message = "Error while decrypting the ciphertext";
        assert_eq!(
            decrypt_failure(true, message, true, true),
            DecryptFailure::SyncFallback
        );
        assert_eq!(
            decrypt_failure(true, message, false, true),
            DecryptFailure::Keep
        );
        assert_eq!(
            decrypt_failure(true, message, false, false),
            DecryptFailure::Delete
        );
        // A temporarily unavailable keyring keeps the secrets.
        assert_eq!(
            decrypt_failure(true, "Keyring is locked", true, true),
            DecryptFailure::Rethrow
        );
        assert_eq!(
            decrypt_failure(false, message, true, true),
            DecryptFailure::Rethrow
        );
    }

    #[test]
    fn the_sync_fallback_reencrypts_what_it_reads() {
        assert_eq!(
            sync_decrypt(true, Some("secret".to_string())),
            SyncDecrypt::Decrypted(Decrypted {
                text: "secret".to_string(),
                stale: true,
            })
        );
        assert_eq!(sync_decrypt(true, None), SyncDecrypt::Delete);
        assert_eq!(
            sync_decrypt(false, Some("secret".to_string())),
            SyncDecrypt::KeyringUnavailable
        );
    }

    #[test]
    fn native_values_map_nulls_to_deletions() {
        assert_eq!(
            native_decrypted(vec![Some("a".to_string()), None]),
            vec![
                Some(Decrypted {
                    text: "a".to_string(),
                    stale: false,
                }),
                None,
            ]
        );
        assert!(native_decrypted(Vec::new()).is_empty());
    }
}
