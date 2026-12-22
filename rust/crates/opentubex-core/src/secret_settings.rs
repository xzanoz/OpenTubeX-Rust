//! Secret setting storage decisions, ported from
//! `src/datastores/secretSettings.js`.
//!
//! Caller boundary: the cipher (a key the system keeps, such as the
//! OS keychain), the datastore, JSON encoding, and logging stay with
//! the caller. It reports whether a setting is secret (the
//! `SECRET_SETTINGS` set from `src/settingTraits.js`), whether a
//! value is present, and how cipher calls turned out. This module
//! owns when a value is stored encrypted or plain, what happens to
//! each saved secret on read, and the migration plan, including the
//! SQL condition that finds secrets in older copies.

/// Whether a saved document is encrypted: its `encryptedValue` is a
/// string, even an empty one. The caller passes `Some` only then.
pub fn is_encrypted(encrypted_value: Option<&str>) -> bool {
    encrypted_value.is_some()
}

/// How asking for or using the cipher turned out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CipherState {
    /// A cipher is available.
    Available,
    /// No system keyring is available.
    Unavailable,
    /// The system could not be asked, or the call failed.
    Failed,
}

/// How one setting is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeAction {
    /// Store `{ _id, value }` as it is.
    StorePlain,
    /// Store `{ _id, encryptedValue }`, encrypting the JSON text.
    EncryptThenStore,
    /// Encryption was wanted but unavailable or failed; store plain
    /// and log that it is saved unencrypted.
    StorePlainFallback,
}

/// `encodeSetting`: a secret is encrypted when a cipher is
/// available, and otherwise stored as it is. A non-secret setting,
/// or an absent value, never reaches the cipher.
pub fn encode_action(is_secret: bool, value_present: bool, cipher: CipherState) -> EncodeAction {
    if !is_secret || !value_present {
        return EncodeAction::StorePlain;
    }
    match cipher {
        CipherState::Available => EncodeAction::EncryptThenStore,
        CipherState::Unavailable | CipherState::Failed => EncodeAction::StorePlainFallback,
    }
}

/// What reading the saved settings does overall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodePlan {
    /// Nothing encrypted; the documents come back unchanged and the
    /// cipher is never asked for.
    ReturnUnchanged,
    /// No keyring, or it could not be asked: encrypted documents are
    /// left out, so they come back once it is available.
    OmitEncrypted,
    /// Decrypt each encrypted document and classify the results.
    DecryptEach,
}

/// The overall shape of `decodeSettings`.
pub fn decode_plan(encrypted_count: usize, cipher: CipherState) -> DecodePlan {
    if encrypted_count == 0 {
        return DecodePlan::ReturnUnchanged;
    }
    match cipher {
        CipherState::Available => DecodePlan::DecryptEach,
        CipherState::Unavailable | CipherState::Failed => DecodePlan::OmitEncrypted,
    }
}

/// One cipher decryption result, as the source distinguishes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptResult<'a> {
    /// `undefined`: cannot be decrypted for now.
    TemporarilyUnavailable,
    /// `null`: this key cannot decrypt it.
    Undecryptable,
    /// Decrypted text. `parsed_value_present` is whether parsing it
    /// as JSON gives a value other than `undefined`; JSON `null`
    /// counts as a value. A `stale` value decrypts but should be
    /// encrypted again, such as after the key changed.
    Text {
        text: &'a str,
        stale: bool,
        parsed_value_present: bool,
    },
}

/// What happens to one encrypted document on read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeOutcome {
    /// Keep it, decoded to `{ _id, value }`; re-encrypt it first
    /// when stale, guarded on the stored ciphertext being unchanged.
    Keep { stale: bool },
    /// Leave it out this time, but keep the stored document.
    OmitForNow,
    /// Delete the stored document, guarded on its ciphertext being
    /// unchanged, so the user signs in again. A secret copied from
    /// another computer, or one whose text is not valid JSON, lands
    /// here.
    Delete,
}

/// Classifies one decryption result.
pub fn decode_outcome(result: DecryptResult<'_>) -> DecodeOutcome {
    match result {
        DecryptResult::TemporarilyUnavailable => DecodeOutcome::OmitForNow,
        DecryptResult::Undecryptable => DecodeOutcome::Delete,
        DecryptResult::Text {
            stale,
            parsed_value_present,
            ..
        } => {
            if parsed_value_present {
                DecodeOutcome::Keep { stale }
            } else {
                DecodeOutcome::Delete
            }
        }
    }
}

/// Whether a document appears in the decoded result: plain documents
/// always do, encrypted ones only when a value was recovered.
pub fn included_in_decoded(encrypted: bool, value_recovered: bool) -> bool {
    !encrypted || value_recovered
}

/// How encrypting the plaintext secrets during migration turned out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationEncrypt {
    /// No plaintext secrets, or no cipher to encrypt them with.
    NotAttempted,
    Succeeded,
    Failed,
}

/// The finishing steps of `migrateSecretSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MigrationPlan {
    /// Whether any secret document was modified or removed, which
    /// is also the migration's return value.
    pub changed: bool,
    /// Remove secrets from the copies kept for older versions and
    /// recovery, which would still hold them unencrypted. An older
    /// version then asks to sign in again.
    pub remove_older_copies: bool,
    /// Rebuild the database file, dropping deleted rows SQLite
    /// otherwise keeps in free pages until they are reused.
    pub vacuum: bool,
}

/// The migration outcome. Without a keyring, secrets are only left
/// out on read, so nothing was deleted and the older copies are not
/// touched; a failed re-encryption also leaves them, since the
/// current copies are still plain. Each finishing step is
/// best-effort: its failure is logged, not propagated.
pub fn migration_plan(
    cipher_available: bool,
    secret_documents: usize,
    decoded_documents: usize,
    plaintext_encrypt: MigrationEncrypt,
) -> MigrationPlan {
    let mut changed = cipher_available && decoded_documents < secret_documents;
    let mut encrypted_all = cipher_available;
    match plaintext_encrypt {
        MigrationEncrypt::Succeeded => changed = true,
        MigrationEncrypt::Failed => encrypted_all = false,
        MigrationEncrypt::NotAttempted => {}
    }
    MigrationPlan {
        changed,
        remove_older_copies: encrypted_all,
        vacuum: changed,
    }
}

/// Whether a prefetched document is one migration looks at: only
/// secret settings. Without prefetched documents the caller queries
/// for exactly those IDs.
pub fn migration_includes(is_secret: bool) -> bool {
    is_secret
}

/// Whether a document is a plaintext secret to encrypt during
/// migration: not encrypted, with a value present.
pub fn is_plaintext_secret(encrypted: bool, value_present: bool) -> bool {
    !encrypted && value_present
}

// The secrets in the copies of the settings kept for older versions,
// which also saved Invidious credentials in the instance URL, as
// `user:password@`. What follows the scheme and its slashes, with a
// slash added so it always ends with one, and the other characters
// that end the host turned into slashes. URLs ignore tabs and line
// breaks, so they are removed first.

/// The stored value with tabs and line breaks removed.
pub const OLDER_COPY_VALUE_SQL: &str =
    "replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), '')";

/// The value after the scheme, host terminators turned into slashes.
pub const OLDER_COPY_AFTER_SCHEME_SQL: &str = "replace(replace(replace(ltrim(substr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), instr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), ':') + 1), '/\\') || '/', '\\', '/'), '?', '/'), '#', '/')";

/// The condition matching older copies that hold secrets: a secret
/// setting ID (the parameter is the JSON list of them), or the
/// default Invidious instance with credentials before the host ends.
pub const OLDER_COPY_SECRETS_SQL: &str = "json_extract(data, '$._id') IN (SELECT value FROM json_each(?)) OR\n  (json_extract(data, '$._id') = 'defaultInvidiousInstance' AND instr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), ':') > 0 AND\n    instr(replace(replace(replace(ltrim(substr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), instr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), ':') + 1), '/\\') || '/', '\\', '/'), '?', '/'), '#', '/'), '@') BETWEEN 1 AND instr(replace(replace(replace(ltrim(substr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), instr(replace(replace(replace(json_extract(data, '$.value'), char(9), ''), char(10), ''), char(13), ''), ':') + 1), '/\\') || '/', '\\', '/'), '?', '/'), '#', '/'), '/'))";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_means_a_string_ciphertext() {
        assert!(is_encrypted(Some("ciphertext")));
        assert!(is_encrypted(Some("")));
        assert!(!is_encrypted(None));
    }

    #[test]
    fn encode_encrypts_only_present_secrets_with_a_cipher() {
        assert_eq!(
            encode_action(true, true, CipherState::Available),
            EncodeAction::EncryptThenStore
        );
        assert_eq!(
            encode_action(true, true, CipherState::Unavailable),
            EncodeAction::StorePlainFallback
        );
        assert_eq!(
            encode_action(true, true, CipherState::Failed),
            EncodeAction::StorePlainFallback
        );
        assert_eq!(
            encode_action(false, true, CipherState::Available),
            EncodeAction::StorePlain
        );
        assert_eq!(
            encode_action(true, false, CipherState::Available),
            EncodeAction::StorePlain
        );
    }

    #[test]
    fn decode_omits_secrets_without_a_keyring() {
        assert_eq!(
            decode_plan(0, CipherState::Failed),
            DecodePlan::ReturnUnchanged
        );
        assert_eq!(
            decode_plan(2, CipherState::Available),
            DecodePlan::DecryptEach
        );
        assert_eq!(
            decode_plan(2, CipherState::Unavailable),
            DecodePlan::OmitEncrypted
        );
        assert_eq!(
            decode_plan(2, CipherState::Failed),
            DecodePlan::OmitEncrypted
        );
    }

    #[test]
    fn decode_outcomes_split_omit_delete_and_keep() {
        assert_eq!(
            decode_outcome(DecryptResult::TemporarilyUnavailable),
            DecodeOutcome::OmitForNow
        );
        assert_eq!(
            decode_outcome(DecryptResult::Undecryptable),
            DecodeOutcome::Delete
        );
        assert_eq!(
            decode_outcome(DecryptResult::Text {
                text: "\"token\"",
                stale: false,
                parsed_value_present: true,
            }),
            DecodeOutcome::Keep { stale: false }
        );
        assert_eq!(
            decode_outcome(DecryptResult::Text {
                text: "null",
                stale: true,
                parsed_value_present: true,
            }),
            DecodeOutcome::Keep { stale: true }
        );
        // Text that is not valid JSON is deleted like an
        // undecryptable secret.
        assert_eq!(
            decode_outcome(DecryptResult::Text {
                text: "not json",
                stale: true,
                parsed_value_present: false,
            }),
            DecodeOutcome::Delete
        );
        assert!(included_in_decoded(false, false));
        assert!(included_in_decoded(true, true));
        assert!(!included_in_decoded(true, false));
    }

    #[test]
    fn migration_without_a_keyring_changes_nothing() {
        assert_eq!(
            migration_plan(false, 3, 0, MigrationEncrypt::NotAttempted),
            MigrationPlan {
                changed: false,
                remove_older_copies: false,
                vacuum: false,
            }
        );
    }

    #[test]
    fn migration_deletes_encrypts_and_cleans_up() {
        // One secret deleted on read, nothing plaintext.
        assert_eq!(
            migration_plan(true, 3, 2, MigrationEncrypt::NotAttempted),
            MigrationPlan {
                changed: true,
                remove_older_copies: true,
                vacuum: true,
            }
        );
        // All already encrypted: older copies still cleaned.
        assert_eq!(
            migration_plan(true, 3, 3, MigrationEncrypt::NotAttempted),
            MigrationPlan {
                changed: false,
                remove_older_copies: true,
                vacuum: false,
            }
        );
        // Plaintext encrypted now.
        assert_eq!(
            migration_plan(true, 3, 3, MigrationEncrypt::Succeeded),
            MigrationPlan {
                changed: true,
                remove_older_copies: true,
                vacuum: true,
            }
        );
        // Encryption failed: older copies keep their secrets, since
        // the current copies are still plain.
        assert_eq!(
            migration_plan(true, 3, 3, MigrationEncrypt::Failed),
            MigrationPlan {
                changed: false,
                remove_older_copies: false,
                vacuum: false,
            }
        );
        assert!(migration_includes(true));
        assert!(!migration_includes(false));
        assert!(is_plaintext_secret(false, true));
        assert!(!is_plaintext_secret(true, true));
        assert!(!is_plaintext_secret(false, false));
    }

    #[test]
    fn older_copy_sql_matches_the_source_shape() {
        assert!(OLDER_COPY_SECRETS_SQL
            .starts_with("json_extract(data, '$._id') IN (SELECT value FROM json_each(?)) OR"));
        assert!(OLDER_COPY_SECRETS_SQL.contains("'defaultInvidiousInstance'"));
        assert!(OLDER_COPY_SECRETS_SQL.contains("BETWEEN 1 AND instr("));
        assert!(OLDER_COPY_AFTER_SCHEME_SQL.contains(OLDER_COPY_VALUE_SQL));
        assert!(OLDER_COPY_SECRETS_SQL.contains(OLDER_COPY_AFTER_SCHEME_SQL));
    }
}
