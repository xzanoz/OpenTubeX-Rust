//! HPKE key transfer and randomness of
//! `src/renderer/helpers/sync-server-pairing.js`:
//! `createPairingInvite`, `createPairingRecipient`,
//! `createPairingRequest`, `encryptPairingKey`,
//! `decryptPairingKey`, `randomPairingDeviceId`, and
//! `randomPairingVerificationCode`, on top of the payload codec in
//! [`crate::sync_pairing_payload`].
//!
//! The source scheme, exactly as `@hpke/core` plus
//! `@hpke/dhkem-x25519` run it: HPKE (RFC 9180) in PSK mode,
//! DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, AES-256-GCM,
//! `info` = [`crate::sync_server_pairing::HPKE_INFO`], PSK id =
//! the session id string bytes, PSK = the decoded pairing
//! secret, and the encryption-context JSON as additional data.
//! The framed payload is version byte, 32-byte encapsulated key,
//! ciphertext, base64url-encoded.
//!
//! Caller boundary: the curve/KDF/AEAD work itself and the
//! entropy behind it. Core has no dependencies, so both arrive
//! through traits: [`EntropySource`] is the shell's CSPRNG
//! (the source's `crypto.getRandomValues`) and [`PairingHpke`]
//! is the shell's HPKE implementation. Everything else (draw
//! order, validation, PSK/info/additional-data wiring, framing,
//! plaintext shape, error mapping) is decided here, so a shell
//! adapter only has to run the suite above. An adapter must
//! draw all of its randomness from the [`EntropySource`] it is
//! handed, never from a hidden RNG, so tests stay deterministic
//! and the shell keeps one auditable entropy path. Deriving the
//! recipient key pair from 32 entropy bytes (RFC 9180
//! `DeriveKeyPair`, as the source test vector does) satisfies
//! this and produces keys wire-compatible with the source's
//! `generateKeyPair`.
//!
//! Origins must already be normalized, as in
//! [`crate::sync_pairing_payload`]; the source's
//! `normalizePairingOrigin` rewriting stays with the caller.

use crate::sync_pairing_payload::{
    is_valid_bound_pairing_qr_request, is_valid_pairing_invite, is_valid_pairing_key_payload,
    is_valid_pairing_qr_request, pairing_key_payload_json, parse_pairing_key_plaintext, sha256,
    BoundPairingQrRequest, PairingInvite, PairingKeyPayload, PairingQrRequest,
};
use crate::sync_server_pairing::{
    base64_url_to_bytes, bytes_to_base64_url, encryption_context_json, is_canonical_base64_url,
    is_normalized_pairing_origin, is_valid_account_id, parse_encrypted_payload,
    saved_device_id_is_reusable, serialize_encrypted_payload, verification_code_from_random,
    AES_256_KEY_BYTES, DEVICE_ID_BYTES, HPKE_INFO, MAX_ENCRYPTED_PAYLOAD_BYTES,
    MIN_ENCRYPTED_PAYLOAD_BYTES, PAIRING_SECRET_BYTES, PRIVACY_FORMAT_VERSION, PRIVACY_SALT_BYTES,
    RECIPIENT_TOKEN_BYTES, SESSION_ID_BYTES, UNAUTHENTICATED_RESPONSE_MESSAGE,
    UNSUPPORTED_PRIVACY_FORMAT_MESSAGE, X25519_PUBLIC_KEY_BYTES,
};
use crate::sync_server_protocol::{
    base64_url_to_standard_base64, is_valid_sync_server_device_name, standard_base64_to_base64_url,
};

/// RFC 9180 algorithm identifiers of the source suite, for the
/// shell adapter and its own tests: DHKEM(X25519, HKDF-SHA256),
/// HKDF-SHA256, AES-256-GCM, PSK mode.
pub const HPKE_KEM_ID: u16 = 0x0020;
pub const HPKE_KDF_ID: u16 = 0x0001;
pub const HPKE_AEAD_ID: u16 = 0x0002;
pub const HPKE_MODE_PSK: u8 = 0x01;

/// The shell's cryptographically secure randomness
/// (`crypto.getRandomValues` in the source). Filling must either
/// fill the whole buffer or return `false`; a partial fill
/// reported as success would silently weaken every secret
/// drawn here.
pub trait EntropySource {
    fn fill(&mut self, dest: &mut [u8]) -> bool;
}

/// The shell's HPKE suite (see the module docs for the exact
/// scheme). `seal` encapsulates to the recipient public key and
/// returns the encapsulated key with the ciphertext, tag
/// included; `open` reverses it and fails on any mismatch of
/// key, PSK, info, additional data, or ciphertext. The private
/// key type is the adapter's own opaque handle, as the source
/// keeps a `CryptoKey` it never serializes.
pub trait PairingHpke {
    type RecipientPrivateKey;

    fn generate_recipient_key_pair(
        &mut self,
        entropy: &mut dyn EntropySource,
    ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Self::RecipientPrivateKey)>;

    #[allow(clippy::too_many_arguments)]
    fn seal(
        &mut self,
        entropy: &mut dyn EntropySource,
        recipient_public_key: &[u8; X25519_PUBLIC_KEY_BYTES],
        psk_id: &[u8],
        psk: &[u8],
        info: &[u8],
        additional_data: &[u8],
        plaintext: &[u8],
    ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Vec<u8>)>;

    #[allow(clippy::too_many_arguments)]
    fn open(
        &mut self,
        recipient_key: &Self::RecipientPrivateKey,
        encapsulated_key: &[u8; X25519_PUBLIC_KEY_BYTES],
        psk_id: &[u8],
        psk: &[u8],
        info: &[u8],
        additional_data: &[u8],
        ciphertext: &[u8],
    ) -> Option<Vec<u8>>;
}

fn random_base64_url(entropy: &mut dyn EntropySource, length: usize) -> Option<String> {
    let mut bytes = vec![0u8; length];
    // An all-zero fill is a no-op source claiming success (the
    // shell adapter rejects it for the key pair and sealing):
    // minting it would publish a known session id, pairing
    // secret, recipient token, or device id. A real draw is
    // all-zero with probability 2^-128 or less at these sizes.
    (entropy.fill(&mut bytes) && bytes.iter().any(|byte| *byte != 0))
        .then(|| bytes_to_base64_url(&bytes))
}

/// `createPairingInvite`: session id, pairing secret, and
/// recipient token drawn in the source's order. The origin must
/// already be normalized; anything else is rejected rather than
/// rewritten.
pub fn create_pairing_invite(
    entropy: &mut dyn EntropySource,
    origin: &str,
    account_id: &str,
) -> Option<PairingInvite> {
    // Reject a plainly invalid origin or account before drawing
    // secrets for an invite that cannot be used; the full wire
    // check below still decides.
    if !is_normalized_pairing_origin(origin) || !is_valid_account_id(account_id) {
        return None;
    }
    let invite = PairingInvite {
        origin: origin.to_owned(),
        session_id: random_base64_url(entropy, SESSION_ID_BYTES)?,
        pairing_secret: random_base64_url(entropy, PAIRING_SECRET_BYTES)?,
        recipient_token: random_base64_url(entropy, RECIPIENT_TOKEN_BYTES)?,
        account_id: account_id.to_owned(),
    };
    is_valid_pairing_invite(&invite).then_some(invite)
}

/// `randomPairingDeviceId`.
pub fn random_pairing_device_id(entropy: &mut dyn EntropySource) -> Option<String> {
    random_base64_url(entropy, DEVICE_ID_BYTES)
}

/// `randomPairingVerificationCode`: rejection sampling over
/// random u32s, as in the source, so all million codes are
/// equally likely. The source reads a native-endian
/// `Uint32Array`; little-endian is every platform it runs on,
/// and the value is random either way. Redraws are capped so a
/// broken entropy source fails instead of looping forever; the
/// cap is unreachable with a working one.
pub fn random_pairing_verification_code(entropy: &mut dyn EntropySource) -> Option<String> {
    for _ in 0..128 {
        let mut bytes = [0u8; 4];
        if !entropy.fill(&mut bytes) {
            return None;
        }
        if let Some(code) = verification_code_from_random(u32::from_le_bytes(bytes)) {
            return Some(code);
        }
    }
    None
}

/// What `createPairingRecipient` returns: everything the new
/// device registers with the server and shows in its QR code,
/// plus the private key it alone keeps. The recipient token
/// itself never enters the QR payload; only its SHA-256 hash is
/// registered, so the server can recognize the invited device
/// without holding the token.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingRecipient<K> {
    pub session_id: String,
    pub recipient_device_id: String,
    pub recipient_device_name: String,
    pub recipient_public_key: String,
    pub pairing_secret: String,
    pub recipient_token: String,
    pub recipient_token_hash: String,
    pub recipient_key: K,
}

/// Secrets stay out of logs: the source keeps the private key in
/// a non-extractable `CryptoKey`, so `Debug` here shows the
/// public fields and redacts the pairing secret, the recipient
/// token, and the private key itself.
impl<K> std::fmt::Debug for PairingRecipient<K> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingRecipient")
            .field("session_id", &self.session_id)
            .field("recipient_device_id", &self.recipient_device_id)
            .field("recipient_device_name", &self.recipient_device_name)
            .field("recipient_public_key", &self.recipient_public_key)
            .field("pairing_secret", &"[redacted]")
            .field("recipient_token", &"[redacted]")
            .field("recipient_token_hash", &self.recipient_token_hash)
            .field("recipient_key", &"[redacted]")
            .finish()
    }
}

/// `createPairingRecipient`. With an invite, the session id,
/// pairing secret, and recipient token come from it; without
/// one they are drawn fresh. A canonical saved device id is
/// kept, anything else is replaced. Entropy is drawn in the
/// source's order: key pair, recipient token, session id,
/// device id, skipping whatever the invite or the saved id
/// already supplies.
pub fn create_pairing_recipient<H: PairingHpke>(
    hpke: &mut H,
    entropy: &mut dyn EntropySource,
    device_name: &str,
    saved_device_id: Option<&str>,
    invite: Option<&PairingInvite>,
) -> Option<PairingRecipient<H::RecipientPrivateKey>> {
    // The BOM edge check matches the wire request: JavaScript
    // `trim` strips U+FEFF, Rust `trim` keeps it, so without it
    // a recipient could be minted whose request never validates.
    if invite.is_some_and(|invite| !is_valid_pairing_invite(invite))
        || !is_valid_sync_server_device_name(device_name)
        || device_name.starts_with('\u{feff}')
        || device_name.ends_with('\u{feff}')
    {
        return None;
    }
    let (public_key, recipient_key) = hpke.generate_recipient_key_pair(entropy)?;
    // An all-zero public key is a low-order point no approver
    // can seal to; an adapter that mints one drew no entropy.
    if public_key.iter().all(|byte| *byte == 0) {
        return None;
    }
    let recipient_token_bytes = match invite {
        Some(invite) => base64_url_to_bytes(&invite.recipient_token, Some(RECIPIENT_TOKEN_BYTES))?,
        None => {
            let mut bytes = vec![0u8; RECIPIENT_TOKEN_BYTES];
            // Same all-zero rejection as `random_base64_url`:
            // the token is a secret, not an identifier.
            if !entropy.fill(&mut bytes) || bytes.iter().all(|byte| *byte == 0) {
                return None;
            }
            bytes
        }
    };
    let session_id = match invite {
        Some(invite) => invite.session_id.clone(),
        None => random_base64_url(entropy, SESSION_ID_BYTES)?,
    };
    let recipient_device_id = if saved_device_id_is_reusable(saved_device_id) {
        saved_device_id.expect("reusable id is present").to_owned()
    } else {
        random_pairing_device_id(entropy)?
    };
    let pairing_secret = match invite {
        Some(invite) => invite.pairing_secret.clone(),
        None => random_base64_url(entropy, PAIRING_SECRET_BYTES)?,
    };
    Some(PairingRecipient {
        session_id,
        recipient_device_id,
        recipient_device_name: device_name.to_owned(),
        recipient_public_key: bytes_to_base64_url(&public_key),
        pairing_secret,
        recipient_token: bytes_to_base64_url(&recipient_token_bytes),
        recipient_token_hash: bytes_to_base64_url(&sha256(&recipient_token_bytes)),
        recipient_key,
    })
}

/// `createPairingRequest`: the QR request for a recipient at an
/// already-normalized origin.
pub fn create_pairing_request<K>(
    recipient: &PairingRecipient<K>,
    origin: &str,
) -> Option<PairingQrRequest> {
    let request = PairingQrRequest {
        origin: origin.to_owned(),
        session_id: recipient.session_id.clone(),
        recipient_public_key: recipient.recipient_public_key.clone(),
        recipient_device_id: recipient.recipient_device_id.clone(),
        recipient_device_name: recipient.recipient_device_name.clone(),
        pairing_secret: recipient.pairing_secret.clone(),
    };
    is_valid_pairing_qr_request(&request).then_some(request)
}

/// The account authorization and privacy key one device hands
/// to another, in the privacy store's own shape: key and salt
/// are standard base64 here and become base64url only inside
/// the sealed payload, as in the source.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingPrivacyTransfer {
    pub username: String,
    pub token: String,
    pub key: String,
    pub salt: String,
    pub version: u8,
    pub verification_code: String,
}

/// Same redaction as [`PairingRecipient`]: the account token and
/// the privacy key and salt never reach a log line through
/// `Debug`.
impl std::fmt::Debug for PairingPrivacyTransfer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingPrivacyTransfer")
            .field("username", &self.username)
            .field("token", &"[redacted]")
            .field("key", &"[redacted]")
            .field("salt", &"[redacted]")
            .field("version", &self.version)
            .field("verification_code", &"[redacted]")
            .finish()
    }
}

/// The two failures the source gives their own message; every
/// other failure is the caller's generic pairing failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingTransferError {
    UnsupportedPrivacyFormat,
    UnauthenticatedResponse,
    Failed,
}

impl PairingTransferError {
    pub fn message(self) -> Option<&'static str> {
        match self {
            Self::UnsupportedPrivacyFormat => Some(UNSUPPORTED_PRIVACY_FORMAT_MESSAGE),
            Self::UnauthenticatedResponse => Some(UNAUTHENTICATED_RESPONSE_MESSAGE),
            Self::Failed => None,
        }
    }
}

fn psk(bound: &BoundPairingQrRequest) -> Option<(Vec<u8>, Vec<u8>)> {
    // The PSK id is the session id string itself, not its
    // decoded bytes; the PSK key is the decoded pairing secret.
    Some((
        bound.request.session_id.clone().into_bytes(),
        base64_url_to_bytes(&bound.request.pairing_secret, Some(PAIRING_SECRET_BYTES))?,
    ))
}

fn additional_data(bound: &BoundPairingQrRequest, approving_device_id: &str) -> Option<Vec<u8>> {
    if !is_valid_bound_pairing_qr_request(bound)
        || !is_canonical_base64_url(approving_device_id, DEVICE_ID_BYTES)
    {
        return None;
    }
    Some(
        encryption_context_json(
            &bound.request.origin,
            &bound.account_id,
            &bound.request.session_id,
            &bound.request.recipient_public_key,
            &bound.request.recipient_device_id,
            approving_device_id,
        )
        .into_bytes(),
    )
}

/// `encryptPairingKey`: seals the transfer to the recipient
/// under the pairing secret, bound to the server, account,
/// session, and both devices through the additional data.
pub fn encrypt_pairing_key<H: PairingHpke>(
    hpke: &mut H,
    entropy: &mut dyn EntropySource,
    bound: &BoundPairingQrRequest,
    approving_device_id: &str,
    privacy: &PairingPrivacyTransfer,
) -> Result<String, PairingTransferError> {
    // The source's order: bound request, key/salt conversion,
    // privacy-format version, payload fields, and only then the
    // approving device inside the encryption context. Checking
    // the approving id first would mask the unsupported-format
    // message the source shows for a newer privacy store.
    if !is_valid_bound_pairing_qr_request(bound) {
        return Err(PairingTransferError::Failed);
    }
    let payload = PairingKeyPayload {
        username: privacy.username.clone(),
        token: privacy.token.clone(),
        privacy_key: standard_base64_to_base64_url(&privacy.key, Some(AES_256_KEY_BYTES))
            .map_err(|()| PairingTransferError::Failed)?,
        privacy_salt: standard_base64_to_base64_url(&privacy.salt, Some(PRIVACY_SALT_BYTES))
            .map_err(|()| PairingTransferError::Failed)?,
        verification_code: privacy.verification_code.clone(),
    };
    if privacy.version != PRIVACY_FORMAT_VERSION {
        return Err(PairingTransferError::UnsupportedPrivacyFormat);
    }
    if !is_valid_pairing_key_payload(&payload) {
        return Err(PairingTransferError::Failed);
    }
    let recipient_public_key: [u8; X25519_PUBLIC_KEY_BYTES] = base64_url_to_bytes(
        &bound.request.recipient_public_key,
        Some(X25519_PUBLIC_KEY_BYTES),
    )
    .and_then(|bytes| bytes.try_into().ok())
    .ok_or(PairingTransferError::Failed)?;
    let (psk_id, mut psk_key) = psk(bound).ok_or(PairingTransferError::Failed)?;
    let additional_data =
        additional_data(bound, approving_device_id).ok_or(PairingTransferError::Failed)?;
    let mut plaintext = pairing_key_payload_json(&payload).into_bytes();
    // A username/token within their own caps can still exceed
    // the framed payload cap; fail before sealing (version byte
    // + encapsulated key + AES-GCM tag around the plaintext)
    // instead of spending entropy on an unframeable payload.
    // `serialize_encrypted_payload` remains the final check.
    if 1 + X25519_PUBLIC_KEY_BYTES + plaintext.len() + 16 > MAX_ENCRYPTED_PAYLOAD_BYTES {
        plaintext.fill(0);
        psk_key.fill(0);
        return Err(PairingTransferError::Failed);
    }
    let sealed = hpke.seal(
        entropy,
        &recipient_public_key,
        &psk_id,
        &psk_key,
        HPKE_INFO,
        &additional_data,
        &plaintext,
    );
    plaintext.fill(0);
    psk_key.fill(0);
    let (encapsulated_key, ciphertext) = sealed.ok_or(PairingTransferError::Failed)?;
    let framed = serialize_encrypted_payload(&encapsulated_key, &ciphertext)
        .ok_or(PairingTransferError::Failed)?;
    Ok(bytes_to_base64_url(&framed))
}

/// `decryptPairingKey`: opens a sealed transfer. Every failure,
/// including a malformed request or payload, is the source's
/// one unauthenticated-response error, so a relay learns
/// nothing about which check rejected it.
pub fn decrypt_pairing_key<H: PairingHpke>(
    hpke: &mut H,
    bound: &BoundPairingQrRequest,
    approving_device_id: &str,
    recipient_key: &H::RecipientPrivateKey,
    payload: &str,
) -> Result<PairingPrivacyTransfer, PairingTransferError> {
    decrypt_pairing_key_inner(hpke, bound, approving_device_id, recipient_key, payload)
        .ok_or(PairingTransferError::UnauthenticatedResponse)
}

fn decrypt_pairing_key_inner<H: PairingHpke>(
    hpke: &mut H,
    bound: &BoundPairingQrRequest,
    approving_device_id: &str,
    recipient_key: &H::RecipientPrivateKey,
    payload: &str,
) -> Option<PairingPrivacyTransfer> {
    let additional_data = additional_data(bound, approving_device_id)?;
    // Bound the encoded length before decoding, so a relay
    // cannot make this allocate for a payload the framing cap
    // would reject anyway (framed bytes encode at 4 chars per
    // 3 bytes, unpadded).
    if !(MIN_ENCRYPTED_PAYLOAD_BYTES.div_ceil(3) * 4..=MAX_ENCRYPTED_PAYLOAD_BYTES.div_ceil(3) * 4)
        .contains(&payload.len())
    {
        return None;
    }
    let framed = base64_url_to_bytes(payload, None)?;
    let (encapsulated_key, ciphertext) = parse_encrypted_payload(&framed)?;
    let encapsulated_key: &[u8; X25519_PUBLIC_KEY_BYTES] = encapsulated_key.try_into().ok()?;
    let (psk_id, mut psk_key) = psk(bound)?;
    let plaintext = hpke.open(
        recipient_key,
        encapsulated_key,
        &psk_id,
        &psk_key,
        HPKE_INFO,
        &additional_data,
        ciphertext,
    );
    psk_key.fill(0);
    // Consume the plaintext instead of cloning it: the clone
    // would keep the token and privacy key alive past the wipe.
    let serialized = match String::from_utf8(plaintext?) {
        Ok(serialized) => serialized,
        Err(error) => {
            error.into_bytes().fill(0);
            return None;
        }
    };
    let parsed = parse_pairing_key_plaintext(&serialized);
    serialized.into_bytes().fill(0);
    let parsed = parsed?;
    Some(PairingPrivacyTransfer {
        username: parsed.username,
        token: parsed.token,
        key: base64_url_to_standard_base64(&parsed.privacy_key, Some(AES_256_KEY_BYTES)).ok()?,
        salt: base64_url_to_standard_base64(&parsed.privacy_salt, Some(PRIVACY_SALT_BYTES)).ok()?,
        version: PRIVACY_FORMAT_VERSION,
        verification_code: parsed.verification_code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync_pairing_payload::bind_pairing_request_to_account;

    const ORIGIN: &str = "https://sync.example.com";
    const ACCOUNT_ID: &str = "0198e2d4-8ad2-7f73-8d6e-4f076707ce25";

    /// Scripted entropy: hands out the queued chunks in order,
    /// so a test pins exactly which bytes each draw consumed.
    struct ScriptedEntropy {
        chunks: std::collections::VecDeque<Vec<u8>>,
    }

    impl ScriptedEntropy {
        fn new(chunks: &[&[u8]]) -> Self {
            Self {
                chunks: chunks.iter().map(|chunk| chunk.to_vec()).collect(),
            }
        }
    }

    impl EntropySource for ScriptedEntropy {
        fn fill(&mut self, dest: &mut [u8]) -> bool {
            match self.chunks.pop_front() {
                Some(chunk) if chunk.len() == dest.len() => {
                    dest.copy_from_slice(&chunk);
                    true
                }
                _ => false,
            }
        }
    }

    /// Deterministic stand-in for the HPKE suite, for wiring
    /// tests only: a keyed byte stream plus a checksum tag over
    /// every input the real suite binds. It records what it was
    /// handed so tests can pin the PSK, info, and additional
    /// data. It is not cryptography and never leaves the tests.
    #[derive(Default)]
    struct FakeHpke {
        sealed_psk_id: Vec<u8>,
        sealed_psk: Vec<u8>,
        sealed_info: Vec<u8>,
        sealed_additional_data: Vec<u8>,
        sealed_recipient_public_key: Vec<u8>,
        opened: usize,
    }

    const TAG_BYTES: usize = 16;

    fn fake_tag(parts: &[&[u8]]) -> [u8; TAG_BYTES] {
        let mut tag = [0u8; TAG_BYTES];
        for part in parts {
            for (index, byte) in part.iter().enumerate() {
                tag[index % TAG_BYTES] = tag[index % TAG_BYTES].wrapping_add(*byte).rotate_left(1);
            }
        }
        tag
    }

    fn fake_stream(key_material: &[&[u8]], length: usize) -> Vec<u8> {
        let tag = fake_tag(key_material);
        (0..length)
            .map(|index| tag[index % TAG_BYTES] ^ (index as u8))
            .collect()
    }

    impl PairingHpke for FakeHpke {
        type RecipientPrivateKey = [u8; X25519_PUBLIC_KEY_BYTES];

        fn generate_recipient_key_pair(
            &mut self,
            entropy: &mut dyn EntropySource,
        ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Self::RecipientPrivateKey)> {
            let mut private_key = [0u8; X25519_PUBLIC_KEY_BYTES];
            entropy.fill(&mut private_key).then_some(())?;
            // The fake public key is the private key reversed,
            // so seal and open can agree on it.
            let mut public_key = private_key;
            public_key.reverse();
            Some((public_key, private_key))
        }

        fn seal(
            &mut self,
            entropy: &mut dyn EntropySource,
            recipient_public_key: &[u8; X25519_PUBLIC_KEY_BYTES],
            psk_id: &[u8],
            psk: &[u8],
            info: &[u8],
            additional_data: &[u8],
            plaintext: &[u8],
        ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Vec<u8>)> {
            self.sealed_psk_id = psk_id.to_vec();
            self.sealed_psk = psk.to_vec();
            self.sealed_info = info.to_vec();
            self.sealed_additional_data = additional_data.to_vec();
            self.sealed_recipient_public_key = recipient_public_key.to_vec();
            let mut encapsulated_key = [0u8; X25519_PUBLIC_KEY_BYTES];
            entropy.fill(&mut encapsulated_key).then_some(())?;
            let material: &[&[u8]] = &[
                recipient_public_key,
                &encapsulated_key,
                psk_id,
                psk,
                info,
                additional_data,
            ];
            let stream = fake_stream(material, plaintext.len());
            let mut ciphertext: Vec<u8> = plaintext
                .iter()
                .zip(stream)
                .map(|(byte, key)| byte ^ key)
                .collect();
            ciphertext.extend_from_slice(&fake_tag(&[&ciphertext, psk, additional_data]));
            Some((encapsulated_key, ciphertext))
        }

        fn open(
            &mut self,
            recipient_key: &Self::RecipientPrivateKey,
            encapsulated_key: &[u8; X25519_PUBLIC_KEY_BYTES],
            psk_id: &[u8],
            psk: &[u8],
            info: &[u8],
            additional_data: &[u8],
            ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            self.opened += 1;
            let (body, tag) = ciphertext.split_at(ciphertext.len().checked_sub(TAG_BYTES)?);
            if tag != fake_tag(&[body, psk, additional_data]) {
                return None;
            }
            let mut public_key = *recipient_key;
            public_key.reverse();
            let material: &[&[u8]] = &[
                &public_key,
                encapsulated_key,
                psk_id,
                psk,
                info,
                additional_data,
            ];
            let stream = fake_stream(material, body.len());
            Some(
                body.iter()
                    .zip(stream)
                    .map(|(byte, key)| byte ^ key)
                    .collect(),
            )
        }
    }

    fn transfer() -> PairingPrivacyTransfer {
        // The source test's TRANSFER: standard-base64 key/salt.
        PairingPrivacyTransfer {
            username: "sync-user".to_owned(),
            token: "header.payload.signature".to_owned(),
            key: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".to_owned(),
            salt: "AAECAwQFBgcICQoLDA0ODw==".to_owned(),
            version: 1,
            verification_code: "042731".to_owned(),
        }
    }

    fn recipient_with_invite() -> (FakeHpke, PairingRecipient<[u8; 32]>, PairingInvite) {
        let invite = PairingInvite {
            origin: ORIGIN.to_owned(),
            session_id: bytes_to_base64_url(&[0x20; SESSION_ID_BYTES]),
            pairing_secret: bytes_to_base64_url(&[0xa0; PAIRING_SECRET_BYTES]),
            recipient_token: bytes_to_base64_url(&(0..32).collect::<Vec<u8>>()),
            account_id: ACCOUNT_ID.to_owned(),
        };
        let mut hpke = FakeHpke::default();
        // Only the key pair and the fresh device id draw entropy.
        let mut entropy = ScriptedEntropy::new(&[&[7u8; 32], &[3u8; 16]]);
        let recipient = create_pairing_recipient(
            &mut hpke,
            &mut entropy,
            "Phone",
            Some("corrupt"),
            Some(&invite),
        )
        .expect("recipient");
        (hpke, recipient, invite)
    }

    #[test]
    fn invite_draws_session_secret_and_token_in_source_order() {
        let mut entropy = ScriptedEntropy::new(&[&[1u8; 32], &[2u8; 32], &[3u8; 32]]);
        let invite = create_pairing_invite(&mut entropy, ORIGIN, ACCOUNT_ID).expect("invite");
        assert_eq!(invite.session_id, bytes_to_base64_url(&[1u8; 32]));
        assert_eq!(invite.pairing_secret, bytes_to_base64_url(&[2u8; 32]));
        assert_eq!(invite.recipient_token, bytes_to_base64_url(&[3u8; 32]));
        assert!(is_valid_pairing_invite(&invite));
        // Unnormalized origin, bad account, and dry entropy fail.
        // The first two are rejected before any entropy is drawn,
        // as the source normalizes the origin before drawing.
        let mut entropy = ScriptedEntropy::new(&[&[1u8; 32], &[2u8; 32], &[3u8; 32]]);
        assert_eq!(
            create_pairing_invite(&mut entropy, "http://sync.example.com", ACCOUNT_ID),
            None
        );
        assert_eq!(entropy.chunks.len(), 3);
        assert_eq!(
            create_pairing_invite(&mut entropy, ORIGIN, "not-an-account"),
            None
        );
        assert_eq!(entropy.chunks.len(), 3);
        let mut entropy = ScriptedEntropy::new(&[&[1u8; 32]]);
        assert_eq!(
            create_pairing_invite(&mut entropy, ORIGIN, ACCOUNT_ID),
            None
        );
    }

    #[test]
    fn verification_code_rejection_samples_and_pads() {
        // A draw at the rejection limit is redrawn, as in the
        // source; the accepted draw keeps leading zeros.
        let limit = crate::sync_server_pairing::VERIFICATION_CODE_LIMIT;
        let mut entropy = ScriptedEntropy::new(&[&limit.to_le_bytes(), &42u32.to_le_bytes()]);
        assert_eq!(
            random_pairing_verification_code(&mut entropy).as_deref(),
            Some("000042")
        );
        let mut entropy = ScriptedEntropy::new(&[]);
        assert_eq!(random_pairing_verification_code(&mut entropy), None);
        let mut entropy = ScriptedEntropy::new(&[&[9u8; 16]]);
        assert_eq!(
            random_pairing_device_id(&mut entropy),
            Some(bytes_to_base64_url(&[9u8; 16]))
        );
    }

    #[test]
    fn recipient_takes_invite_secrets_and_hashes_the_token() {
        let (_hpke, recipient, invite) = recipient_with_invite();
        assert_eq!(recipient.session_id, invite.session_id);
        assert_eq!(recipient.pairing_secret, invite.pairing_secret);
        assert_eq!(recipient.recipient_token, invite.recipient_token);
        // SHA-256 of bytes 0..32, base64url: the hash the source
        // registers instead of the token.
        assert_eq!(
            recipient.recipient_token_hash,
            "Yw3NKWbEM2aRElRIu7JbT_QSpJxzLbLIq8G4WBvXEN0"
        );
        // The corrupt saved id was replaced by the drawn one.
        assert_eq!(
            recipient.recipient_device_id,
            bytes_to_base64_url(&[3u8; 16])
        );
        let request = create_pairing_request(&recipient, ORIGIN).expect("request");
        assert_eq!(request.recipient_public_key, recipient.recipient_public_key);
        assert!(is_valid_pairing_qr_request(&request));
        assert_eq!(create_pairing_request(&recipient, "http://x.example"), None);
    }

    #[test]
    fn recipient_without_invite_draws_fresh_secrets_and_keeps_saved_id() {
        let saved = bytes_to_base64_url(&[5u8; 16]);
        let mut hpke = FakeHpke::default();
        // Key pair, token, session id, pairing secret; the saved
        // device id draws nothing.
        let mut entropy = ScriptedEntropy::new(&[&[7u8; 32], &[1u8; 32], &[2u8; 32], &[4u8; 32]]);
        let recipient =
            create_pairing_recipient(&mut hpke, &mut entropy, "Pixel", Some(&saved), None)
                .expect("recipient");
        assert_eq!(recipient.recipient_device_id, saved);
        assert_eq!(recipient.recipient_token, bytes_to_base64_url(&[1u8; 32]));
        assert_eq!(recipient.session_id, bytes_to_base64_url(&[2u8; 32]));
        assert_eq!(recipient.pairing_secret, bytes_to_base64_url(&[4u8; 32]));
        // A bad device name or a malformed invite draws nothing
        // and fails.
        let mut entropy = ScriptedEntropy::new(&[]);
        assert_eq!(
            create_pairing_recipient(&mut hpke, &mut entropy, " Phone", None, None),
            None
        );
        // A BOM edge is untrimmed in the source (JavaScript
        // `trim` strips U+FEFF) and rejected by the wire request,
        // so the recipient must not be minted with it either.
        let mut entropy = ScriptedEntropy::new(&[&[7u8; 32], &[1u8; 32], &[2u8; 32], &[4u8; 32]]);
        assert_eq!(
            create_pairing_recipient(&mut hpke, &mut entropy, "\u{feff}Pixel", None, None),
            None
        );
        assert_eq!(entropy.chunks.len(), 4);
    }

    #[test]
    fn encrypt_wires_psk_info_and_context_then_decrypt_round_trips() {
        let (mut hpke, recipient, _invite) = recipient_with_invite();
        let request = create_pairing_request(&recipient, ORIGIN).expect("request");
        let bound = bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound");
        let approving_device_id = bytes_to_base64_url(&[8u8; 16]);
        let mut entropy = ScriptedEntropy::new(&[&[6u8; 32]]);
        let payload = encrypt_pairing_key(
            &mut hpke,
            &mut entropy,
            &bound,
            &approving_device_id,
            &transfer(),
        )
        .expect("sealed");
        // The exact wiring the source hands @hpke/core.
        assert_eq!(hpke.sealed_info, b"OpenTubeX key pairing v1");
        assert_eq!(hpke.sealed_psk_id, bound.request.session_id.as_bytes());
        assert_eq!(hpke.sealed_psk, [0xa0; PAIRING_SECRET_BYTES]);
        assert_eq!(
            hpke.sealed_recipient_public_key,
            base64_url_to_bytes(&recipient.recipient_public_key, Some(32)).unwrap()
        );
        assert_eq!(
            hpke.sealed_additional_data,
            encryption_context_json(
                ORIGIN,
                ACCOUNT_ID,
                &bound.request.session_id,
                &recipient.recipient_public_key,
                &recipient.recipient_device_id,
                &approving_device_id,
            )
            .into_bytes()
        );
        // Framing: version byte, encapsulated key, ciphertext.
        let framed = base64_url_to_bytes(&payload, None).expect("framed");
        assert_eq!(framed[0], 1);
        assert_eq!(&framed[1..33], &[6u8; 32]);
        assert!(parse_encrypted_payload(&framed).is_some());

        let received = decrypt_pairing_key(
            &mut hpke,
            &bound,
            &approving_device_id,
            &recipient.recipient_key,
            &payload,
        )
        .expect("opened");
        assert_eq!(received, transfer());
    }

    #[test]
    fn decrypt_rejects_tampered_binding_secret_and_payload() {
        let (mut hpke, recipient, _invite) = recipient_with_invite();
        let request = create_pairing_request(&recipient, ORIGIN).expect("request");
        let bound =
            bind_pairing_request_to_account(request.clone(), ACCOUNT_ID.to_owned()).expect("bound");
        let approving_device_id = bytes_to_base64_url(&[8u8; 16]);
        let mut entropy = ScriptedEntropy::new(&[&[6u8; 32]]);
        let payload = encrypt_pairing_key(
            &mut hpke,
            &mut entropy,
            &bound,
            &approving_device_id,
            &transfer(),
        )
        .expect("sealed");
        let unauthenticated = Err(PairingTransferError::UnauthenticatedResponse);
        // Another approving device, another session, a forged
        // pairing secret, and a flipped payload byte all fail
        // with the one message, as in the source tests.
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &bound,
                &bytes_to_base64_url(&[9u8; 16]),
                &recipient.recipient_key,
                &payload,
            ),
            unauthenticated
        );
        let mut tampered = request.clone();
        tampered.session_id = "A".repeat(43);
        // Built directly: a relayed request need not pass the
        // bind helper for decrypt to have to reject it.
        let tampered = BoundPairingQrRequest {
            request: tampered,
            account_id: ACCOUNT_ID.to_owned(),
        };
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &tampered,
                &approving_device_id,
                &recipient.recipient_key,
                &payload,
            ),
            unauthenticated
        );
        let mut forged = request;
        forged.pairing_secret = "C".repeat(43);
        let forged = BoundPairingQrRequest {
            request: forged,
            account_id: ACCOUNT_ID.to_owned(),
        };
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &forged,
                &approving_device_id,
                &recipient.recipient_key,
                &payload,
            ),
            unauthenticated
        );
        let mut flipped = payload.clone();
        let replacement = if flipped.as_bytes()[10] == b'A' {
            "B"
        } else {
            "A"
        };
        flipped.replace_range(10..11, replacement);
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &bound,
                &approving_device_id,
                &recipient.recipient_key,
                &flipped,
            ),
            unauthenticated
        );
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &bound,
                &approving_device_id,
                &recipient.recipient_key,
                "not-a-payload",
            ),
            unauthenticated
        );
        // An encoded payload past the framing cap (1536 framed
        // bytes encode to 2048 chars) is refused before decoding
        // or opening, however large the relay makes it.
        let opened = hpke.opened;
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &bound,
                &approving_device_id,
                &recipient.recipient_key,
                &"A".repeat(2049),
            ),
            unauthenticated
        );
        assert_eq!(hpke.opened, opened);
        assert_eq!(
            PairingTransferError::UnauthenticatedResponse.message(),
            Some(UNAUTHENTICATED_RESPONSE_MESSAGE)
        );
    }

    #[test]
    fn encrypt_rejects_unsupported_format_and_bad_transfer() {
        let (mut hpke, recipient, _invite) = recipient_with_invite();
        let request = create_pairing_request(&recipient, ORIGIN).expect("request");
        let bound = bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound");
        let approving_device_id = bytes_to_base64_url(&[8u8; 16]);
        let mut entropy = ScriptedEntropy::new(&[&[6u8; 32]]);
        let mut future = transfer();
        future.version = 2;
        assert_eq!(
            encrypt_pairing_key(
                &mut hpke,
                &mut entropy,
                &bound,
                &approving_device_id,
                &future
            ),
            Err(PairingTransferError::UnsupportedPrivacyFormat)
        );
        assert_eq!(
            PairingTransferError::UnsupportedPrivacyFormat.message(),
            Some(UNSUPPORTED_PRIVACY_FORMAT_MESSAGE)
        );
        // The version check precedes the approving-device check,
        // as in the source, so a bad approving id cannot mask it.
        let mut entropy = ScriptedEntropy::new(&[&[6u8; 32]]);
        assert_eq!(
            encrypt_pairing_key(&mut hpke, &mut entropy, &bound, "corrupt", &future),
            Err(PairingTransferError::UnsupportedPrivacyFormat)
        );
        // Key material that is not canonical standard base64 of
        // the right size, and a short verification code, fail
        // before anything is sealed.
        for bad in [
            PairingPrivacyTransfer {
                key: "AAEC".to_owned(),
                ..transfer()
            },
            PairingPrivacyTransfer {
                salt: "AAECAwQFBgcICQoLDA0ODw".to_owned(),
                ..transfer()
            },
            PairingPrivacyTransfer {
                verification_code: "42731".to_owned(),
                ..transfer()
            },
            PairingPrivacyTransfer {
                username: " sync-user".to_owned(),
                ..transfer()
            },
        ] {
            let mut entropy = ScriptedEntropy::new(&[&[6u8; 32]]);
            assert_eq!(
                encrypt_pairing_key(&mut hpke, &mut entropy, &bound, &approving_device_id, &bad),
                Err(PairingTransferError::Failed)
            );
        }
        // A token within its own cap can still make a plaintext
        // that cannot fit the framed payload cap; that fails
        // before sealing, so no entropy is spent on it.
        let oversized = PairingPrivacyTransfer {
            token: "a".repeat(2000),
            ..transfer()
        };
        let mut entropy = ScriptedEntropy::new(&[&[6u8; 32]]);
        assert_eq!(
            encrypt_pairing_key(
                &mut hpke,
                &mut entropy,
                &bound,
                &approving_device_id,
                &oversized
            ),
            Err(PairingTransferError::Failed)
        );
        assert_eq!(entropy.chunks.len(), 1);
    }

    #[test]
    fn zero_entropy_mints_no_secret() {
        // A source that reports success while writing only zeros
        // must not mint a known session id, pairing secret,
        // recipient token, or device id.
        struct ZeroEntropy;
        impl EntropySource for ZeroEntropy {
            fn fill(&mut self, dest: &mut [u8]) -> bool {
                dest.fill(0);
                true
            }
        }
        assert_eq!(
            create_pairing_invite(&mut ZeroEntropy, ORIGIN, ACCOUNT_ID),
            None
        );
        assert_eq!(random_pairing_device_id(&mut ZeroEntropy), None);
        let mut hpke = FakeHpke::default();
        assert_eq!(
            create_pairing_recipient(&mut hpke, &mut ZeroEntropy, "Phone", None, None),
            None
        );
        // Isolate the recipient-token draw: a real key pair, then
        // an all-zero token.
        let mut entropy = ScriptedEntropy::new(&[&[7u8; 32], &[0u8; 32]]);
        assert_eq!(
            create_pairing_recipient(&mut hpke, &mut entropy, "Phone", None, None),
            None
        );
    }

    #[test]
    fn debug_output_redacts_pairing_secrets() {
        let (_hpke, recipient, _invite) = recipient_with_invite();
        let shown = format!("{recipient:?}");
        assert!(shown.contains("[redacted]"));
        assert!(!shown.contains(&recipient.pairing_secret));
        assert!(!shown.contains(&recipient.recipient_token));
        assert!(shown.contains(&recipient.recipient_public_key));
        let shown = format!("{:?}", transfer());
        assert!(!shown.contains("header.payload.signature"));
        assert!(!shown.contains(&transfer().key));
        assert!(!shown.contains(&transfer().salt));
        assert!(!shown.contains("042731"));
        assert!(shown.contains("sync-user"));
    }

    #[test]
    fn protocol_v1_vector_payload_frames_as_the_source_wrote_it() {
        // VECTOR_PAYLOAD from tests/unit/sync-server-pairing.test.mjs:
        // sealed by the real suite to the vector recipient. Core
        // cannot open it without an HPKE adapter, but the
        // framing must parse exactly: version 1, the published
        // encapsulated key, and a 231-byte ciphertext (215-byte
        // plaintext JSON plus the 16-byte GCM tag).
        let vector = "AXrwPfFZ4tdXUcGojrWp6HmI8Tjc51luvaOtfwuwSoc02gY_WD6GVfCyLGKwYSuknzs_H11knturZTqjsTJrRcQt8oshhSYeR5zmADfHjlxtUOUtbFjE4FXS_YonTthVfWHiloh8tvG4Azunpwg9xCbRkx_yUqT1hHt-x2LNH8YqrdE6i019RuzpbRiUhwqd6mURrvdyDl5nuDJz5GnrrYCE2J4yf74i0V-6Ji-_WLGK2NH_L8apZxPQoshh0sYNiddX75ZcxWVcbAYGLHYdxAZNKR4M9qciId_PomIm4Op2SCCw2NH98YqJ7jD6YDLzHXEpx3K2qFlwCL0IjqzbG5rQbXg6a62l";
        let framed = base64_url_to_bytes(vector, None).expect("canonical base64url");
        assert_eq!(framed.len(), 264);
        let (encapsulated_key, ciphertext) = parse_encrypted_payload(&framed).expect("framed");
        assert_eq!(
            bytes_to_base64_url(encapsulated_key),
            "evA98Vni11dRwaiOtanoeYjxONznWW69o61_C7BKhzQ"
        );
        assert_eq!(ciphertext.len(), 231);
        // The plaintext the vector seals, in KEY_FIELDS order.
        let plaintext = pairing_key_payload_json(&PairingKeyPayload {
            username: "sync-user".to_owned(),
            token: "header.payload.signature".to_owned(),
            privacy_key: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8".to_owned(),
            privacy_salt: "AAECAwQFBgcICQoLDA0ODw".to_owned(),
            verification_code: "042731".to_owned(),
        });
        assert_eq!(plaintext.len() + 16, ciphertext.len());
    }
}
