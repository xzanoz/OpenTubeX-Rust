//! The pure format rules of `sync-server-privacy-crypto.js`
//! (`src/renderer/helpers/sync-server-privacy-crypto.js`), the
//! encrypted sync payload envelope: contexts, version handling,
//! envelope validation, padding, and which decrypted documents are
//! accepted.
//!
//! Caller boundary: WebCrypto (PBKDF2 key derivation, AES-GCM
//! encrypt/decrypt, key import/export), gzip compression streams,
//! base64, JSON parsing, random salt/IV generation, and the error
//! message strings from `sync-server-errors.js` stay with the
//! caller; this module decides, from already-parsed fields, what
//! the JavaScript would accept, refuse, or write. Tests follow
//! `tests/unit/sync-server-privacy.test.mjs`: payloads bind to
//! their collection, version 1 payloads still read until their
//! next upload, and the original single-document format decrypts
//! only through the legacy entry point. Preserved quirks: version
//! 1 authenticates the same additional data for every collection,
//! every decryption failure after envelope parsing reports as an
//! incorrect passphrase, and plaintext is space-padded to whole
//! padding blocks so the exact length stays hidden.

/// The payload format this version writes.
pub const PRIVACY_VERSION: i64 = 2;
/// Version 1 payloads authenticate one shared additional data for
/// every collection, so a server could serve one collection's
/// payload as another's; they are still read until re-uploaded.
pub const UNBOUND_PRIVACY_VERSION: i64 = 1;
/// The format of the privacy key itself, which pairing transfers;
/// payload versions do not change it.
pub const PRIVACY_KEY_FORMAT: i64 = 1;

/// PBKDF2 iterations deriving the key from a passphrase.
pub const PBKDF2_ITERATIONS: u32 = 600_000;
/// Derived/imported AES-GCM key length in bits.
pub const KEY_LENGTH_BITS: u32 = 256;
/// Random salt length for a new account, and the AES-GCM IV
/// length written per payload.
pub const NEW_SALT_BYTES: usize = 16;
pub const IV_BYTES: usize = 12;
/// Default padding block size hiding the exact plaintext length.
pub const PADDING_BLOCK_BYTES: usize = 64 * 1024;
/// Bytes of big-endian compressed length prefixed to a compressed
/// payload inside the padded plaintext.
pub const COMPRESSED_LENGTH_BYTES: usize = 4;
/// Plaintext padding byte: a space, so trailing padding is inert
/// after the JSON document.
pub const PADDING_BYTE: u8 = 0x20;

/// Additional data every version 1 payload authenticates.
pub const UNBOUND_ADDITIONAL_DATA: &str = "OpenTubeX encrypted sync v1";
/// Device requests and the activity the server shares as events.
pub const SYNC_EVENT_CONTEXT: &str = "event";
/// The single document of the original format, version 1 only.
pub const SYNC_LEGACY_DOCUMENT_CONTEXT: &str = "legacy";

/// What a collection payload holds, authenticated so a server
/// cannot serve it in place of another collection's.
pub fn sync_collection_context(collection: &str) -> String {
    format!("collection:{collection}")
}

/// What a change payload for a collection holds.
pub fn sync_change_context(collection: &str) -> String {
    format!("change:{collection}")
}

/// The version 2 additional data for a context. A missing or
/// empty context is a `TypeError` in the JavaScript, decided
/// before any envelope is read; here it is `None`.
pub fn additional_data(context: Option<&str>) -> Option<String> {
    let context = context.filter(|context| !context.is_empty())?;
    Some(format!("OpenTubeX encrypted sync v2\n{context}"))
}

/// The additional data a payload of `version` authenticates: the
/// shared unbound string for version 1, the bound context data
/// otherwise. `None` only for a missing context on version 2.
pub fn additional_data_for_version(version: i64, context: Option<&str>) -> Option<String> {
    if version == UNBOUND_PRIVACY_VERSION {
        Some(UNBOUND_ADDITIONAL_DATA.to_string())
    } else {
        additional_data(context)
    }
}

/// Already-parsed envelope fields the validation reads. `version`
/// is the raw JSON value reduced to what the checks need: whether
/// it is a safe integer, and its value when it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvelopeFields<'a> {
    pub version_is_safe_integer: bool,
    pub version: i64,
    pub kdf_name: Option<&'a str>,
    pub kdf_hash: Option<&'a str>,
    pub kdf_iterations: Option<u32>,
    pub cipher_name: Option<&'a str>,
    /// `None` when the envelope has no compression field at all.
    pub compression_name: Option<&'a str>,
    pub has_compression: bool,
}

/// How envelope parsing ends, before any decryption is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvelopeVerdict {
    /// A safe-integer version newer than this app writes: the
    /// newer-version error, even if the rest is malformed.
    NewerVersion,
    /// Anything else unexpected: the unsupported-data error.
    Unsupported,
    /// Accepted for decryption; `unbound` for version 1.
    Accepted {
        version: i64,
        unbound: bool,
        compressed: bool,
    },
}

/// `parseEnvelope` on parsed fields; an unparseable payload is
/// `None` and unsupported, matching the caught JSON error.
pub fn parse_envelope(fields: Option<EnvelopeFields>) -> EnvelopeVerdict {
    let Some(fields) = fields else {
        return EnvelopeVerdict::Unsupported;
    };
    if fields.version_is_safe_integer && fields.version > PRIVACY_VERSION {
        return EnvelopeVerdict::NewerVersion;
    }
    let compressed = fields.has_compression;
    let valid = (fields.version == PRIVACY_VERSION || fields.version == UNBOUND_PRIVACY_VERSION)
        && fields.kdf_name == Some("PBKDF2")
        && fields.kdf_hash == Some("SHA-256")
        && fields.kdf_iterations == Some(PBKDF2_ITERATIONS)
        && fields.cipher_name == Some("AES-GCM")
        && (!compressed || fields.compression_name == Some("gzip"));
    if valid {
        EnvelopeVerdict::Accepted {
            version: fields.version,
            unbound: fields.version == UNBOUND_PRIVACY_VERSION,
            compressed,
        }
    } else {
        EnvelopeVerdict::Unsupported
    }
}

/// Padded plaintext length for a payload of `payload_len` bytes:
/// the compressed-length prefix counts toward the total, the
/// total rounds up to whole padding blocks, and at least one
/// whole block is always written.
pub fn padded_plaintext_len(payload_len: usize, compressed: bool, padding_bytes: usize) -> usize {
    let offset = if compressed {
        COMPRESSED_LENGTH_BYTES
    } else {
        0
    };
    let total = offset + payload_len;
    let rounded = total.div_ceil(padding_bytes) * padding_bytes;
    rounded.max(padding_bytes)
}

/// Whether a stored compressed length fits its plaintext: above
/// zero and within the bytes after the length prefix. A plaintext
/// too short to hold the prefix is invalid, as the JavaScript
/// `DataView` read throws there.
pub fn compressed_length_valid(compressed_length: u32, plaintext_len: usize) -> bool {
    plaintext_len >= COMPRESSED_LENGTH_BYTES
        && compressed_length > 0
        && (compressed_length as usize) <= plaintext_len - COMPRESSED_LENGTH_BYTES
}

/// What a decrypted document yields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentVerdict {
    /// The document's `data` member.
    Data,
    /// The whole legacy single document, collections and all.
    LegacyDocument,
    /// Refused; like every decryption failure, this reports as an
    /// incorrect passphrase.
    IncorrectPassphrase,
}

/// Acceptance of a decrypted document: its version must match the
/// envelope's, a `data` member wins, and otherwise only an unbound
/// legacy document holding a known collection array is accepted,
/// and only where the caller allowed it.
pub fn document_verdict(
    document_version: i64,
    envelope_version: i64,
    has_data: bool,
    allow_legacy_document: bool,
    has_legacy_collection_array: bool,
) -> DocumentVerdict {
    if document_version != envelope_version {
        return DocumentVerdict::IncorrectPassphrase;
    }
    if has_data {
        return DocumentVerdict::Data;
    }
    if allow_legacy_document
        && envelope_version == UNBOUND_PRIVACY_VERSION
        && has_legacy_collection_array
    {
        return DocumentVerdict::LegacyDocument;
    }
    DocumentVerdict::IncorrectPassphrase
}

/// Whether a decrypt entry point has anything to do: an empty or
/// missing payload decrypts to `null` without touching the key.
pub fn has_payload(payload: Option<&str>) -> bool {
    payload.is_some_and(|payload| !payload.is_empty())
}

/// Where `preparePrivacyKey` gets its salt: from the existing
/// payload's envelope, or freshly random for a new account. With
/// a payload, the derived key must also decrypt it (legacy
/// documents allowed) before it is exported.
pub fn salt_comes_from_payload(payload: Option<&str>) -> bool {
    has_payload(payload)
}

/// The envelope fields encryption writes, besides salt, IV, and
/// ciphertext: always version 2, and a compression field only
/// when compression actually ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenEnvelope {
    pub version: i64,
    pub kdf_name: &'static str,
    pub kdf_hash: &'static str,
    pub kdf_iterations: u32,
    pub cipher_name: &'static str,
    pub compression_name: Option<&'static str>,
}

pub fn written_envelope(compressed: bool) -> WrittenEnvelope {
    WrittenEnvelope {
        version: PRIVACY_VERSION,
        kdf_name: "PBKDF2",
        kdf_hash: "SHA-256",
        kdf_iterations: PBKDF2_ITERATIONS,
        cipher_name: "AES-GCM",
        compression_name: compressed.then_some("gzip"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(version: i64) -> EnvelopeFields<'static> {
        EnvelopeFields {
            version_is_safe_integer: true,
            version,
            kdf_name: Some("PBKDF2"),
            kdf_hash: Some("SHA-256"),
            kdf_iterations: Some(600_000),
            cipher_name: Some("AES-GCM"),
            compression_name: None,
            has_compression: false,
        }
    }

    #[test]
    fn contexts_name_what_the_payload_holds() {
        assert_eq!(sync_collection_context("history"), "collection:history");
        assert_eq!(sync_change_context("history"), "change:history");
        assert_eq!(
            additional_data(Some("collection:history")).as_deref(),
            Some("OpenTubeX encrypted sync v2\ncollection:history")
        );
        assert_eq!(additional_data(Some("")), None);
        assert_eq!(additional_data(None), None);
    }

    #[test]
    fn version_1_authenticates_the_shared_unbound_data() {
        assert_eq!(
            additional_data_for_version(1, Some("collection:history")).as_deref(),
            Some("OpenTubeX encrypted sync v1")
        );
        assert_eq!(
            additional_data_for_version(2, Some("event")).as_deref(),
            Some("OpenTubeX encrypted sync v2\nevent")
        );
        assert_eq!(additional_data_for_version(2, None), None);
    }

    #[test]
    fn newer_versions_are_named_before_other_checks() {
        let mut newer = fields(3);
        newer.kdf_name = Some("scrypt");
        assert_eq!(parse_envelope(Some(newer)), EnvelopeVerdict::NewerVersion);
        // A non-integer version never takes the newer-version path.
        let mut fractional = fields(3);
        fractional.version_is_safe_integer = false;
        assert_eq!(
            parse_envelope(Some(fractional)),
            EnvelopeVerdict::Unsupported
        );
    }

    #[test]
    fn envelope_fields_must_match_exactly() {
        assert_eq!(
            parse_envelope(Some(fields(2))),
            EnvelopeVerdict::Accepted {
                version: 2,
                unbound: false,
                compressed: false
            }
        );
        assert_eq!(
            parse_envelope(Some(fields(1))),
            EnvelopeVerdict::Accepted {
                version: 1,
                unbound: true,
                compressed: false
            }
        );
        assert_eq!(parse_envelope(None), EnvelopeVerdict::Unsupported);
        let mut wrong_iterations = fields(2);
        wrong_iterations.kdf_iterations = Some(100_000);
        assert_eq!(
            parse_envelope(Some(wrong_iterations)),
            EnvelopeVerdict::Unsupported
        );
        let mut gzip = fields(2);
        gzip.has_compression = true;
        gzip.compression_name = Some("gzip");
        assert_eq!(
            parse_envelope(Some(gzip)),
            EnvelopeVerdict::Accepted {
                version: 2,
                unbound: false,
                compressed: true
            }
        );
        gzip.compression_name = Some("deflate");
        assert_eq!(parse_envelope(Some(gzip)), EnvelopeVerdict::Unsupported);
    }

    #[test]
    fn plaintext_pads_to_whole_blocks() {
        assert_eq!(padded_plaintext_len(10, false, 64), 64);
        assert_eq!(padded_plaintext_len(64, false, 64), 64);
        assert_eq!(padded_plaintext_len(65, false, 64), 128);
        // The compressed-length prefix counts toward the total.
        assert_eq!(padded_plaintext_len(60, true, 64), 64);
        assert_eq!(padded_plaintext_len(61, true, 64), 128);
        assert_eq!(
            padded_plaintext_len(0, false, PADDING_BLOCK_BYTES),
            64 * 1024
        );
    }

    #[test]
    fn compressed_length_must_fit_after_its_prefix() {
        assert!(compressed_length_valid(60, 64));
        assert!(!compressed_length_valid(61, 64));
        assert!(!compressed_length_valid(0, 64));
        assert!(!compressed_length_valid(1, 3));
    }

    #[test]
    fn documents_need_matching_version_and_data_or_legacy_shape() {
        assert_eq!(
            document_verdict(2, 2, true, false, false),
            DocumentVerdict::Data
        );
        assert_eq!(
            document_verdict(1, 2, true, false, false),
            DocumentVerdict::IncorrectPassphrase
        );
        assert_eq!(
            document_verdict(1, 1, false, true, true),
            DocumentVerdict::LegacyDocument
        );
        // The legacy shape is refused outside the legacy entry point,
        // and for bound version 2 payloads.
        assert_eq!(
            document_verdict(1, 1, false, false, true),
            DocumentVerdict::IncorrectPassphrase
        );
        assert_eq!(
            document_verdict(2, 2, false, true, true),
            DocumentVerdict::IncorrectPassphrase
        );
        assert_eq!(
            document_verdict(1, 1, false, true, false),
            DocumentVerdict::IncorrectPassphrase
        );
    }

    #[test]
    fn empty_payloads_decrypt_to_null_and_new_accounts_get_fresh_salt() {
        assert!(!has_payload(None));
        assert!(!has_payload(Some("")));
        assert!(has_payload(Some("{}")));
        assert!(!salt_comes_from_payload(None));
        assert!(salt_comes_from_payload(Some("{}")));
    }

    #[test]
    fn written_envelope_round_trips_through_validation() {
        for compressed in [false, true] {
            let written = written_envelope(compressed);
            let parsed = EnvelopeFields {
                version_is_safe_integer: true,
                version: written.version,
                kdf_name: Some(written.kdf_name),
                kdf_hash: Some(written.kdf_hash),
                kdf_iterations: Some(written.kdf_iterations),
                cipher_name: Some(written.cipher_name),
                compression_name: written.compression_name,
                has_compression: written.compression_name.is_some(),
            };
            assert_eq!(
                parse_envelope(Some(parsed)),
                EnvelopeVerdict::Accepted {
                    version: 2,
                    unbound: false,
                    compressed
                }
            );
        }
    }
}
