//! Pure validation and derivation parts of `src/tvos/runtime/crypto.js`,
//! the Web Crypto subset OpenTubeX uses on tvOS.
//!
//! Caller boundary: the native CryptoKit functions (digests, HMAC, PBKDF2,
//! AES-GCM, random bytes) stay with the caller. HKDF is composed here over
//! a caller-supplied HMAC, exactly as the JS composes it over
//! `native.hmac`. Errors carry the DOMException name and message the JS
//! throws.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CryptoError {
    pub name: &'static str,
    pub message: String,
}

impl CryptoError {
    fn new(name: &'static str, message: String) -> Self {
        CryptoError { name, message }
    }
}

pub type CryptoResult<T> = Result<T, CryptoError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn as_str(self) -> &'static str {
        match self {
            Hash::Sha1 => "SHA-1",
            Hash::Sha256 => "SHA-256",
            Hash::Sha384 => "SHA-384",
            Hash::Sha512 => "SHA-512",
        }
    }

    /// HASH_BYTES: the digest length.
    pub fn byte_len(self) -> usize {
        match self {
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
            Hash::Sha384 => 48,
            Hash::Sha512 => 64,
        }
    }

    /// HASH_BLOCK_BITS: the default HMAC key length.
    pub fn block_bits(self) -> u32 {
        match self {
            Hash::Sha1 | Hash::Sha256 => 512,
            Hash::Sha384 | Hash::Sha512 => 1024,
        }
    }
}

/// `normalizeHash`: the upper-cased name must be a supported hash. The
/// caller passes the string form of a string or `{ name }` algorithm.
pub fn normalize_hash(name: &str) -> CryptoResult<Hash> {
    match name.to_ascii_uppercase().as_str() {
        "SHA-1" => Ok(Hash::Sha1),
        "SHA-256" => Ok(Hash::Sha256),
        "SHA-384" => Ok(Hash::Sha384),
        "SHA-512" => Ok(Hash::Sha512),
        other => Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported hash {other}"),
        )),
    }
}

/// `normalizeAlgorithm`'s name handling: upper-cased, hash normalized when
/// present. Returns the name and the normalized hash, if any.
pub fn normalize_algorithm(name: &str, hash: Option<&str>) -> CryptoResult<(String, Option<Hash>)> {
    let hash = hash.map(normalize_hash).transpose()?;
    Ok((name.to_ascii_uppercase(), hash))
}

/// The private key record `checkKey` reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyData {
    pub name: String,
    pub hash: Option<Hash>,
    pub usages: Vec<String>,
    pub extractable: bool,
}

/// `checkKey`: the key must be of the named kind and allow the usage.
/// `None` is a value that is not a CryptoKey at all.
pub fn check_key(key: Option<&KeyData>, name: &str, usage: &str) -> CryptoResult<()> {
    let Some(key) = key else {
        return Err(CryptoError::new(
            "TypeError",
            "Expected a CryptoKey".to_string(),
        ));
    };
    if key.name != name {
        return Err(CryptoError::new(
            "InvalidAccessError",
            format!("The key is not a {name} key"),
        ));
    }
    if !key.usages.iter().any(|allowed| allowed == usage) {
        return Err(CryptoError::new(
            "InvalidAccessError",
            format!("The key does not allow {usage}"),
        ));
    }
    Ok(())
}

/// The public `algorithm` object a CryptoKey exposes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublicAlgorithm {
    AesGcm {
        length_bits: usize,
    },
    Hmac {
        hash: Option<Hash>,
        length_bits: usize,
    },
    Named {
        name: String,
    },
}

pub fn public_algorithm(name: &str, hash: Option<Hash>, raw_len: usize) -> PublicAlgorithm {
    match name {
        "AES-GCM" => PublicAlgorithm::AesGcm {
            length_bits: raw_len * 8,
        },
        "HMAC" => PublicAlgorithm::Hmac {
            hash,
            length_bits: raw_len * 8,
        },
        other => PublicAlgorithm::Named {
            name: other.to_string(),
        },
    }
}

/// `derivedKeyBits`: how many bits a derived or generated key of this
/// algorithm has. `length` is the algorithm's optional length in bits; a
/// non-integer JS length never matches the AES sizes.
pub fn derived_key_bits(name: &str, hash: Option<Hash>, length: Option<f64>) -> CryptoResult<u32> {
    match name {
        "AES-GCM" => match length {
            Some(128.0) => Ok(128),
            Some(192.0) => Ok(192),
            Some(256.0) => Ok(256),
            _ => Err(CryptoError::new(
                "OperationError",
                "AES keys must be 128, 192 or 256 bits long".to_string(),
            )),
        },
        "HMAC" => match length {
            Some(0.0) => Err(CryptoError::new(
                "OperationError",
                "HMAC keys cannot be empty".to_string(),
            )),
            // The JS falls back to the hash's block size; a missing hash
            // there is a TypeError from the table lookup, surfaced here as
            // an unsupported-hash error naming the absence.
            Some(bits) => Ok(bits as u32),
            None => hash.map(Hash::block_bits).ok_or_else(|| {
                CryptoError::new(
                    "NotSupportedError",
                    "Unsupported hash undefined".to_string(),
                )
            }),
        },
        other => Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported derived key {other}"),
        )),
    }
}

/// `importKey` validation: raw format, a supported algorithm, and AES key
/// sizes. Returns the normalized algorithm name.
pub fn validate_import_key(
    format: &str,
    raw_len: usize,
    algorithm_name: &str,
    algorithm_hash: Option<&str>,
) -> CryptoResult<(String, Option<Hash>)> {
    if format != "raw" {
        return Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported key format {format}"),
        ));
    }
    let (name, hash) = normalize_algorithm(algorithm_name, algorithm_hash)?;
    if name == "AES-GCM" && ![16, 24, 32].contains(&raw_len) {
        return Err(CryptoError::new(
            "DataError",
            "AES keys must be 128, 192 or 256 bits long".to_string(),
        ));
    }
    if !["AES-GCM", "HMAC", "PBKDF2", "HKDF"].contains(&name.as_str()) {
        return Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported algorithm {name}"),
        ));
    }
    Ok((name, hash))
}

/// `exportKey` validation.
pub fn validate_export_key(format: &str, extractable: bool) -> CryptoResult<()> {
    if format != "raw" {
        return Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported key format {format}"),
        ));
    }
    if !extractable {
        return Err(CryptoError::new(
            "InvalidAccessError",
            "The key is not extractable".to_string(),
        ));
    }
    Ok(())
}

/// `generateKey` validation: only AES-GCM and HMAC keys are generated, of
/// `derivedKeyBits` size. Returns the byte length to ask the native side
/// for.
pub fn generate_key_len(
    algorithm_name: &str,
    algorithm_hash: Option<&str>,
    length: Option<f64>,
) -> CryptoResult<usize> {
    let (name, hash) = normalize_algorithm(algorithm_name, algorithm_hash)?;
    if name != "AES-GCM" && name != "HMAC" {
        return Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported algorithm {name}"),
        ));
    }
    Ok((derived_key_bits(&name, hash, length)? / 8) as usize)
}

/// What `deriveBytes` asks the native side to compute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DerivePlan {
    Pbkdf2 {
        hash: Hash,
        iterations: u32,
        bits: u32,
    },
    Hkdf {
        hash: Hash,
        bytes: usize,
    },
}

/// `deriveBytes` validation. The caller then runs PBKDF2 natively or
/// [`hkdf`] over its HMAC.
pub fn derive_plan(
    algorithm_name: &str,
    hash: Option<Hash>,
    iterations: Option<f64>,
    key: Option<&KeyData>,
    bits: f64,
    usage: &str,
) -> CryptoResult<DerivePlan> {
    if bits % 8.0 != 0.0 {
        return Err(CryptoError::new(
            "OperationError",
            "Derived lengths must be whole bytes".to_string(),
        ));
    }
    match algorithm_name {
        "PBKDF2" => {
            check_key(key, "PBKDF2", usage)?;
            let valid = iterations.is_some_and(|iterations| {
                iterations.fract() == 0.0 && (1.0..=4_294_967_295.0).contains(&iterations)
            });
            if !valid || bits == 0.0 {
                return Err(CryptoError::new(
                    "OperationError",
                    "PBKDF2 needs a positive iteration count and length".to_string(),
                ));
            }
            Ok(DerivePlan::Pbkdf2 {
                hash: hash.ok_or_else(|| {
                    CryptoError::new(
                        "NotSupportedError",
                        "Unsupported hash undefined".to_string(),
                    )
                })?,
                iterations: iterations.unwrap_or(0.0) as u32,
                bits: bits as u32,
            })
        }
        "HKDF" => {
            check_key(key, "HKDF", usage)?;
            Ok(DerivePlan::Hkdf {
                hash: hash.ok_or_else(|| {
                    CryptoError::new(
                        "NotSupportedError",
                        "Unsupported hash undefined".to_string(),
                    )
                })?,
                bytes: (bits / 8.0) as usize,
            })
        }
        other => Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported algorithm {other}"),
        )),
    }
}

/// `hkdf` over a caller-supplied HMAC. An empty salt becomes a zero salt of
/// the hash length, and the one-byte block counter caps the output.
pub fn hkdf<F: Fn(Hash, &[u8], &[u8]) -> Vec<u8>>(
    hmac: F,
    salt: &[u8],
    material: &[u8],
    info: &[u8],
    hash: Hash,
    length: usize,
) -> CryptoResult<Vec<u8>> {
    let hash_len = hash.byte_len();
    if length > 255 * hash_len {
        return Err(CryptoError::new(
            "OperationError",
            "HKDF cannot derive that many bytes".to_string(),
        ));
    }
    let zero_salt = vec![0u8; hash_len];
    let prk = hmac(
        hash,
        if salt.is_empty() { &zero_salt } else { salt },
        material,
    );
    let mut output = Vec::with_capacity(length);
    let mut previous: Vec<u8> = Vec::new();
    let mut block: u8 = 1;
    while output.len() < length {
        let mut input = previous.clone();
        input.extend_from_slice(info);
        input.push(block);
        previous = hmac(hash, &prk, &input);
        output.extend_from_slice(&previous);
        block = block.wrapping_add(1);
    }
    output.truncate(length);
    Ok(output)
}

/// `sign`/`verify` validation; returns the key's hash for the native HMAC.
pub fn validate_hmac_use(
    algorithm_name: &str,
    key: Option<&KeyData>,
    usage: &str,
) -> CryptoResult<Option<Hash>> {
    let (name, _) = normalize_algorithm(algorithm_name, None)?;
    if name != "HMAC" {
        return Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported algorithm {name}"),
        ));
    }
    check_key(key, "HMAC", usage)?;
    Ok(key.and_then(|key| key.hash))
}

/// The `verify` comparison: every expected byte is compared, a length
/// difference counts, and missing actual bytes read as zero.
pub fn signature_matches(expected: &[u8], actual: &[u8]) -> bool {
    let mut difference = expected.len() ^ actual.len();
    for (index, byte) in expected.iter().enumerate() {
        difference |= usize::from(byte ^ actual.get(index).copied().unwrap_or(0));
    }
    difference == 0
}

/// `aesGcm` validation; returns the tag length (128 by default). A native
/// failure becomes the generic OperationError, via [`aes_gcm_failure`].
pub fn validate_aes_gcm(
    algorithm_name: &str,
    key: Option<&KeyData>,
    encrypt: bool,
    tag_length: Option<f64>,
) -> CryptoResult<f64> {
    let (name, _) = normalize_algorithm(algorithm_name, None)?;
    if name != "AES-GCM" {
        return Err(CryptoError::new(
            "NotSupportedError",
            format!("Unsupported algorithm {name}"),
        ));
    }
    check_key(key, "AES-GCM", if encrypt { "encrypt" } else { "decrypt" })?;
    Ok(tag_length.unwrap_or(128.0))
}

pub fn aes_gcm_failure() -> CryptoError {
    CryptoError::new(
        "OperationError",
        "The operation failed for an operation-specific reason".to_string(),
    )
}

/// The integer array kinds `getRandomValues` accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegerArrayKind {
    Int8,
    Uint8,
    Uint8Clamped,
    Int16,
    Uint16,
    Int32,
    Uint32,
    BigInt64,
    BigUint64,
    /// Float arrays, DataView, and anything else.
    Other,
}

pub fn validate_get_random_values(kind: IntegerArrayKind, byte_length: usize) -> CryptoResult<()> {
    if kind == IntegerArrayKind::Other {
        return Err(CryptoError::new(
            "TypeMismatchError",
            "The data is not an integer array".to_string(),
        ));
    }
    if byte_length > 65536 {
        return Err(CryptoError::new(
            "QuotaExceededError",
            "At most 65536 bytes can be requested".to_string(),
        ));
    }
    Ok(())
}

/// `randomUUID` formatting over 16 native random bytes: version 4,
/// variant 1.
pub fn random_uuid_from_bytes(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, usages: &[&str]) -> KeyData {
        KeyData {
            name: name.to_string(),
            hash: Some(Hash::Sha256),
            usages: usages.iter().map(|usage| usage.to_string()).collect(),
            extractable: true,
        }
    }

    #[test]
    fn hash_normalization() {
        assert_eq!(normalize_hash("sha-256"), Ok(Hash::Sha256));
        assert_eq!(normalize_hash("SHA-1"), Ok(Hash::Sha1));
        assert_eq!(Hash::Sha384.byte_len(), 48);
        assert_eq!(Hash::Sha512.block_bits(), 1024);
        let error = normalize_hash("md5").unwrap_err();
        assert_eq!(error.name, "NotSupportedError");
        assert_eq!(error.message, "Unsupported hash MD5");

        let (name, hash) = normalize_algorithm("hmac", Some("sha-384")).unwrap();
        assert_eq!(name, "HMAC");
        assert_eq!(hash, Some(Hash::Sha384));
        assert!(normalize_algorithm("HMAC", Some("nope")).is_err());
    }

    #[test]
    fn key_checks() {
        assert!(check_key(Some(&key("HMAC", &["sign"])), "HMAC", "sign").is_ok());
        assert_eq!(
            check_key(None, "HMAC", "sign").unwrap_err().name,
            "TypeError"
        );
        assert_eq!(
            check_key(Some(&key("AES-GCM", &["sign"])), "HMAC", "sign")
                .unwrap_err()
                .message,
            "The key is not a HMAC key"
        );
        assert_eq!(
            check_key(Some(&key("HMAC", &["verify"])), "HMAC", "sign")
                .unwrap_err()
                .message,
            "The key does not allow sign"
        );
    }

    #[test]
    fn public_algorithms() {
        assert_eq!(
            public_algorithm("AES-GCM", None, 32),
            PublicAlgorithm::AesGcm { length_bits: 256 }
        );
        assert_eq!(
            public_algorithm("HMAC", Some(Hash::Sha256), 16),
            PublicAlgorithm::Hmac {
                hash: Some(Hash::Sha256),
                length_bits: 128
            }
        );
        assert_eq!(
            public_algorithm("PBKDF2", None, 8),
            PublicAlgorithm::Named {
                name: "PBKDF2".to_string()
            }
        );
    }

    #[test]
    fn derived_bits() {
        assert_eq!(derived_key_bits("AES-GCM", None, Some(192.0)), Ok(192));
        assert!(derived_key_bits("AES-GCM", None, Some(129.0)).is_err());
        assert!(derived_key_bits("AES-GCM", None, None).is_err());
        assert_eq!(derived_key_bits("HMAC", Some(Hash::Sha256), None), Ok(512));
        assert_eq!(
            derived_key_bits("HMAC", Some(Hash::Sha512), Some(256.0)),
            Ok(256)
        );
        assert!(derived_key_bits("HMAC", Some(Hash::Sha256), Some(0.0)).is_err());
        assert_eq!(
            derived_key_bits("HKDF", None, None).unwrap_err().message,
            "Unsupported derived key HKDF"
        );
    }

    #[test]
    fn import_export_generate_validation() {
        assert_eq!(
            validate_import_key("raw", 32, "aes-gcm", None).unwrap().0,
            "AES-GCM"
        );
        assert_eq!(
            validate_import_key("jwk", 32, "AES-GCM", None)
                .unwrap_err()
                .name,
            "NotSupportedError"
        );
        assert_eq!(
            validate_import_key("raw", 15, "AES-GCM", None)
                .unwrap_err()
                .name,
            "DataError"
        );
        assert!(validate_import_key("raw", 15, "PBKDF2", Some("SHA-256")).is_ok());
        assert!(validate_import_key("raw", 15, "RSA", None).is_err());

        assert!(validate_export_key("raw", true).is_ok());
        assert_eq!(
            validate_export_key("raw", false).unwrap_err().name,
            "InvalidAccessError"
        );
        assert!(validate_export_key("spki", true).is_err());

        assert_eq!(generate_key_len("AES-GCM", None, Some(128.0)), Ok(16));
        assert_eq!(generate_key_len("HMAC", Some("SHA-384"), None), Ok(128));
        assert!(generate_key_len("HKDF", Some("SHA-256"), None).is_err());
    }

    #[test]
    fn derive_plans() {
        let pbkdf2 = key("PBKDF2", &["deriveBits"]);
        assert_eq!(
            derive_plan(
                "PBKDF2",
                Some(Hash::Sha256),
                Some(1000.0),
                Some(&pbkdf2),
                256.0,
                "deriveBits"
            ),
            Ok(DerivePlan::Pbkdf2 {
                hash: Hash::Sha256,
                iterations: 1000,
                bits: 256
            })
        );
        // Whole bytes only, checked before the key.
        assert_eq!(
            derive_plan(
                "PBKDF2",
                Some(Hash::Sha256),
                Some(1.0),
                None,
                7.0,
                "deriveBits"
            )
            .unwrap_err()
            .message,
            "Derived lengths must be whole bytes"
        );
        for iterations in [Some(0.0), Some(1.5), Some(4_294_967_296.0), None] {
            assert!(derive_plan(
                "PBKDF2",
                Some(Hash::Sha256),
                iterations,
                Some(&pbkdf2),
                256.0,
                "deriveBits"
            )
            .is_err());
        }
        assert!(derive_plan(
            "PBKDF2",
            Some(Hash::Sha256),
            Some(1.0),
            Some(&pbkdf2),
            0.0,
            "deriveBits"
        )
        .is_err());

        let hkdf_key = key("HKDF", &["deriveKey"]);
        assert_eq!(
            derive_plan(
                "HKDF",
                Some(Hash::Sha512),
                None,
                Some(&hkdf_key),
                0.0,
                "deriveKey"
            ),
            Ok(DerivePlan::Hkdf {
                hash: Hash::Sha512,
                bytes: 0
            })
        );
        assert!(derive_plan("ECDH", None, None, None, 256.0, "deriveBits").is_err());
    }

    #[test]
    fn hkdf_composition() {
        // A stand-in HMAC that records its inputs in its output.
        let fake = |_hash: Hash, key: &[u8], data: &[u8]| {
            let mut out = vec![key.len() as u8, data.len() as u8];
            out.extend_from_slice(data);
            out.resize(32, 0);
            out
        };
        let derived = hkdf(fake, &[], b"material", b"info", Hash::Sha256, 40).unwrap();
        assert_eq!(derived.len(), 40);
        // The first expand block records the 32-byte PRK as its key and
        // the info plus counter byte as its data.
        assert_eq!(&derived[..2], &[32, 5]);
        assert_eq!(
            hkdf(fake, b"salt", b"m", b"", Hash::Sha256, 0)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            hkdf(fake, b"salt", b"m", b"", Hash::Sha1, 255 * 20 + 1)
                .unwrap_err()
                .name,
            "OperationError"
        );
    }

    #[test]
    fn hmac_and_aes_validation() {
        let hmac_key = key("HMAC", &["sign", "verify"]);
        assert_eq!(
            validate_hmac_use("hmac", Some(&hmac_key), "sign"),
            Ok(Some(Hash::Sha256))
        );
        assert!(validate_hmac_use("AES-GCM", Some(&hmac_key), "sign").is_err());
        assert!(validate_hmac_use("HMAC", Some(&hmac_key), "encrypt").is_err());

        assert!(signature_matches(&[1, 2, 3], &[1, 2, 3]));
        assert!(!signature_matches(&[1, 2, 3], &[1, 2]));
        assert!(!signature_matches(&[1, 2], &[1, 2, 0]));
        assert!(!signature_matches(&[0], &[]));
        assert!(signature_matches(&[], &[]));

        let aes_key = key("AES-GCM", &["encrypt"]);
        assert_eq!(
            validate_aes_gcm("AES-GCM", Some(&aes_key), true, None),
            Ok(128.0)
        );
        assert_eq!(
            validate_aes_gcm("AES-GCM", Some(&aes_key), true, Some(96.0)),
            Ok(96.0)
        );
        assert!(validate_aes_gcm("AES-GCM", Some(&aes_key), false, None).is_err());
        assert_eq!(aes_gcm_failure().name, "OperationError");
    }

    #[test]
    fn random_values_and_uuid() {
        assert!(validate_get_random_values(IntegerArrayKind::Uint8, 65536).is_ok());
        assert_eq!(
            validate_get_random_values(IntegerArrayKind::Uint8, 65537)
                .unwrap_err()
                .name,
            "QuotaExceededError"
        );
        assert_eq!(
            validate_get_random_values(IntegerArrayKind::Other, 1)
                .unwrap_err()
                .name,
            "TypeMismatchError"
        );
        assert_eq!(
            random_uuid_from_bytes([0xff; 16]),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
        assert_eq!(
            random_uuid_from_bytes([0; 16]),
            "00000000-0000-4000-8000-000000000000"
        );
    }
}
