//! Shell half of sync pairing: the OS entropy source, invite
//! minting, and the HPKE adapter for
//! `opentubex_core::sync_pairing_transfer`, whose renderer
//! caller (`screens/misc.rs`: `pairing_invite_code`,
//! `pairing_receiver`, `pairing_seal`, `pairing_open`) is
//! generic over the core `PairingHpke`/`EntropySource` traits.
//!
//! What is real: [`OsEntropy`] (the OS CSPRNG through
//! `getrandom`, already a shell dependency for the casting
//! proxy token), [`create_invite`], and [`ShellHpke`], the
//! RFC 9180 PSK-mode suite the source runs (DHKEM(X25519,
//! HKDF-SHA256), HKDF-SHA256, AES-256-GCM) through the `hpke`
//! crate. The crate is built without its `getrandom` feature,
//! so no entry point here can draw from a hidden RNG: the
//! recipient key pair derives from 32 bytes of the handed
//! [`EntropySource`] (RFC 9180 `DeriveKeyPair`, as the source
//! test vector does) and sealing runs through
//! `single_shot_seal_with_rng` over a wrapper of that same
//! source. If any fill fails, the operation fails instead of
//! sealing under weak randomness. Interop is proven offline
//! against the published protocol v1 vector in
//! `tests/unit/sync-server-pairing.test.mjs`: `VECTOR_PAYLOAD`
//! opens to the fixture transfer under the IKM-derived
//! recipient key, and a payload sealed here opens back under
//! the same vector request.
//!
//! The sync-server exchange is real too: [`PairingClient`]
//! mirrors the pairing methods of the source
//! `SyncServerClient` (`src/renderer/helpers/sync-server.js`)
//! over `ureq` — capabilities, create/get/claim/approve/
//! consume/cancel on `/v1/pairing` — with every input and
//! session record validated through core before it is sent
//! or trusted, no redirects, a 60-second timeout, a
//! capped response body, and the source client's busy
//! retry: a 429/503 carrying `Retry-After` (the sync
//! server sends it only when it rolled the request back,
//! so resending cannot apply it twice) is retried twice
//! after the asked delay, capped at five seconds, while
//! a busy status without the header (a proxy's gateway
//! error, after the server may have applied part of the
//! request) is never resent. The transport contract itself is
//! enforced in the client, not only in the `ureq`
//! implementation: an unknown or informational final
//! status, a redirect, a body past the cap, a record with
//! missing or wrongly typed required fields (extra fields
//! a newer sync server adds are ignored, as the source
//! client ignores them), and a deviant
//! capability or encrypted-sync manifest shape are all
//! refused by kind, with no server text in the error, and
//! an error status keeps its code whatever its body holds,
//! as the source throws it. It
//! is stricter than the source in
//! one place: the origin must already be a normalized HTTPS
//! pairing origin, where the source client also accepts an
//! HTTP LAN server; the recipient token and the account
//! token must not cross a plaintext hop from this shell.
//!
//! The wiring is real for all four flows:
//! [`pairing_action`] mints an invite for a connected
//! device (`createPairingCode`), registers a recipient
//! from a pasted invite (`usePairingCode` with
//! `invite: true`), registers this device as a receiver
//! showing its own QR code for a connected device to
//! scan (`createReceiverPairingCode`, the source's
//! `startReceiving` without an invite), and approves a
//! scanned QR request (`usePairingCode` with
//! `invite: false`), and [`pairing_status`] polls that
//! recipient session, then consumes and opens the sealed
//! transfer once it is approved and verifies the
//! transferred privacy key against the account's
//! encrypted sync data (the source's `verifyPrivacyKey`)
//! before handing the transfer over. A receiver-QR
//! transfer is not handed over yet: the verified
//! transfer waits shell-side (`confirmReceiverPairing` /
//! `cancelReceiverPairing`) until the user confirms the
//! comparison code matches the approving device, but only
//! until the session's own expiry: a confirm after it
//! drops and wipes the held transfer instead of joining
//! this device to an account on a stale approval, as the
//! source's receiver confirm stage does, so whoever
//! scanned the code cannot silently join this device to
//! their account. Every flow carries its session expiry
//! (the invite its TTL) and expiry is enforced at every
//! command, not only at confirm or retry: a status poll
//! sweeps any expired flow and reports it expired, an
//! action sweeps a held claim or confirm, and a poll
//! that fails transiently (404 included) or crosses the
//! expiry while it runs restores and holds nothing, so
//! no private key, token, or transfer outlives its
//! session in memory. Cancelling drops a waiting receiver
//! or invite session with the server best-effort (the
//! source `closeReceiver` / `releaseInvite`), so a
//! cancelled invite cannot still be approved.
//! [`pairing_status`] also polls a minted
//! invite (the source
//! `pollInvite`: 404 until the other device registers,
//! then the request rebuilt from that session for the
//! user to confirm by comparison code before approving). [`PairingFlowState`] holds the one active
//! flow shell-side, so the recipient private key and
//! pairing secret never cross to the renderer; only the
//! codes meant to be shown and, after approval, the
//! transfer the renderer stores in settings do. The
//! approver takes the account token, privacy key and
//! salt, and username from the renderer as command
//! arguments, claims the scanned session with the account
//! token, binds the request to the account the claim
//! returns, seals the privacy transfer (carrying the
//! fresh session token the claim mints for the new
//! device, as the source does, never this device's own
//! token) under a fresh random verification code, and
//! approves; approving a session this device's own
//! invite registered seals the comparison code both
//! devices already showed instead, as the source's
//! `approveComparisonCode || randomPairingVerificationCode`
//! does. The comparison code is derivable from the QR
//! payload itself, so sealing it for a scanned code
//! would let whoever saw the code predict what the
//! receiver confirm stage shows. The
//! claim's encrypted device info is the real thing: the
//! recipient's name sealed AES-256-GCM under the privacy
//! key exactly as the source's
//! `encryptSyncServerDeviceInfo`, proven offline against
//! a WebCrypto vector with a fixed IV. A seal or approve
//! failure after the claim keeps the claim (the source's
//! `pairingApproval`), so retrying the same code re-sends
//! the sealed payload instead of claiming an
//! already-claimed session; the kept claim is bound to
//! the username, privacy key, and salt it was claimed
//! under and to the session's expiry, so a retry after
//! signing into another account (or past expiry) sends
//! nothing, and cancelling drops the claim. A claim whose
//! answer is lost or unreadable (transport failure, a 5xx,
//! or a 2xx body that is not the claim record) may already
//! have been applied, leaving a claimed session whose fresh
//! token this device never received and so cannot approve:
//! that uncertain claim is kept like the kept claim, bound
//! to the account that sent it and to a deadline, retrying
//! the same code tries the claim once more (recovering if
//! it never landed or the server answers it again), and a
//! 409 on that retry is reported as this device's own lost
//! claim, not another device's. The approve answer is
//! shape-checked the same way: only an empty answer, an
//! empty object, or the approved session record itself
//! counts as approved; any other 2xx shape keeps the claim
//! for a retry instead of reporting paired. One honest limit:
//! the approver path is proven only against a fake
//! transport offline, not against a live sync server.
//! [`pairing_handler`] is the legacy synchronous entry
//! point and refuses everything; the commands are the
//! real path.
//!
//! Caller boundary: `lib.rs` registers `mod pairing;`,
//! manages [`PairingFlowState::default()`], and registers
//! [`pairing_action`] and [`pairing_status`] (the
//! coordinator's file, not edited here).

use hpke::rand_core::{Infallible, TryCryptoRng, TryRng};
use hpke::{Deserializable, Kem as _, OpModeR, OpModeS, PskBundle, Serializable};
use opentubex_core::sync_pairing::INVITE_TTL_MS;
use opentubex_core::sync_pairing_payload::{
    bind_pairing_request_to_account, create_pairing_invite_payload, create_pairing_qr_payload,
    is_valid_pairing_qr_request, pairing_comparison_code, pairing_request_from_invite_session,
    parse_pairing_invite_payload, parse_pairing_qr_payload, BoundPairingQrRequest, PairingInvite,
    PairingQrRequest,
};
use opentubex_core::sync_pairing_transfer::{
    create_pairing_invite, create_pairing_recipient, create_pairing_request, decrypt_pairing_key,
    encrypt_pairing_key, random_pairing_verification_code, EntropySource, PairingHpke,
    PairingPrivacyTransfer, PairingRecipient,
};
use opentubex_core::sync_server_pairing::{
    base64_url_to_bytes, is_canonical_base64_url, is_normalized_pairing_origin,
    is_valid_account_id, is_valid_token, is_valid_username, pairing_session_matches_request,
    parse_encrypted_payload, PairingRequest, PairingSession, AES_256_KEY_BYTES, DEVICE_ID_BYTES,
    HPKE_INFO, INVALID_PAIRING_CODE_MESSAGE, MAX_ENCRYPTED_PAYLOAD_BYTES, PAIRING_PROTOCOL_VERSION,
    PAIRING_SECRET_BYTES, PRIVACY_FORMAT_VERSION, PRIVACY_SALT_BYTES, RECIPIENT_TOKEN_BYTES,
    SESSION_FIELDS, SESSION_ID_BYTES, X25519_PUBLIC_KEY_BYTES,
};
use opentubex_core::sync_server_protocol::{
    bytes_to_base64, canonical_base64_to_bytes, standard_base64_to_base64_url,
};
use opentubex_core::sync_server_sessions::{
    additional_data, is_valid_device_name, padded_plaintext, IV_BYTES, SESSION_INFO_VERSION,
};

/// The one suite this adapter runs, named once so seal and
/// open cannot drift apart: DHKEM(X25519, HKDF-SHA256),
/// HKDF-SHA256, AES-256-GCM (identifiers 0x0020/0x0001/0x0002,
/// PSK mode 0x01, as the core constants pin).
type PairingKem = hpke::kem::X25519HkdfSha256;
type PairingKdf = hpke::kdf::HkdfSha256;
type PairingAead = hpke::aead::AesGcm256;

/// Payload caps from the framed wire format (version byte +
/// encapsulated key + ciphertext, at most
/// [`MAX_ENCRYPTED_PAYLOAD_BYTES`]): the largest plaintext and
/// ciphertext this adapter will touch, so a direct caller
/// cannot make it seal or open past what the relay framing
/// accepts. Additional data is the encryption-context JSON
/// (well under the same bound); it is capped there too.
const MAX_PLAINTEXT_BYTES: usize = MAX_ENCRYPTED_PAYLOAD_BYTES - 1 - X25519_PUBLIC_KEY_BYTES - 16;
const MAX_CIPHERTEXT_BYTES: usize = MAX_ENCRYPTED_PAYLOAD_BYTES - 1 - X25519_PUBLIC_KEY_BYTES;

/// The PSK id is the session id string: 32 bytes as unpadded
/// base64url, 43 characters.
const PSK_ID_BYTES: usize = 43;

/// Why approving a scanned QR request refuses when the
/// renderer did not pass this device's signed-in sync
/// account and privacy key, in words the renderer can
/// show as-is. It names the missing pieces instead of a
/// generic failure, so a user can tell this is missing
/// input, not a rejected code; no secret value is echoed.
pub const PAIRING_UNAVAILABLE: &str = "Approving a pairing code needs this \
    device's signed-in sync account and privacy key. Sign in to sync first.";

/// Why a flow past its session expiry refuses, in words
/// the renderer can show as-is: the flow is dropped and
/// its secrets wiped instead of waiting or being held
/// for a retry the server can only refuse.
const PAIRING_EXPIRED: &str = "This pairing code expired. Start pairing again.";

/// Why a claim attempt whose answer was lost refuses, in
/// words the renderer can show as-is: the claim may have
/// been applied, so this device cannot tell the user it
/// simply failed, and retrying the same code is the
/// recovery the kept uncertain claim allows.
const CLAIM_OUTCOME_UNKNOWN: &str = "The sync server's answer to claiming this \
    pairing code was lost, so this device cannot tell whether it was claimed. \
    Try the same code again, or start pairing again on the other device.";

/// Why a retry of an uncertain claim that the server now
/// refuses as already claimed refuses: the claim that
/// stuck was this device's own, its fresh token lost with
/// the answer, so the session cannot be approved from
/// here and blaming another device would be a lie.
const CLAIM_ORPHANED: &str = "This device may have claimed this pairing code, \
    but the sync server's answer was lost, so it cannot be approved from here. \
    Start pairing again on the other device.";

/// Why an approve retry refused as already used, after an
/// earlier approve answer was lost, refuses: that earlier
/// approve may have landed, so the other device may
/// already be paired.
const APPROVE_OUTCOME_UNKNOWN: &str = "This pairing code may already be \
    approved, but the sync server's answer was lost. Check the other device; \
    if it did not pair, start pairing again.";

/// Whether a failed exchange may already have been applied
/// by the server: the answer never arrived (transport), a
/// 2xx answer was not the record it had to be, or a 5xx
/// (a proxy's gateway error after the server applied part
/// of the request, as the busy-retry comment notes). A 429
/// is not here: the busy retry already resent it while the
/// server said it rolled back, and a final refusal is a
/// refusal. Other 4xx answers refused the request itself.
fn may_have_applied(error: PairingExchangeError) -> bool {
    matches!(
        error,
        PairingExchangeError::Transport
            | PairingExchangeError::InvalidResponse
            | PairingExchangeError::Http(500..=599)
    )
}

/// The shell's CSPRNG: `getrandom::fill` is the OS source
/// (BCryptGenRandom on Windows, where `/dev/urandom` does not
/// exist), the same call the casting proxy token uses. A fill
/// either fills the whole buffer or reports `false`, as the
/// core trait requires; there is no weaker fallback.
pub struct OsEntropy;

impl EntropySource for OsEntropy {
    fn fill(&mut self, dest: &mut [u8]) -> bool {
        getrandom::fill(dest).is_ok()
    }
}

/// Overwrites a secret buffer so the store is not optimized
/// away as dead; no zeroize crate is in the shell tree for
/// these few buffers.
fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // SAFETY: `byte` is a live, aligned `u8`.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

/// Wipes a secret string's bytes in place; the length is
/// kept, so the buffer stays valid UTF-8 (NUL bytes) and
/// dropping it afterwards is ordinary.
fn wipe_string(secret: &mut String) {
    // SAFETY: only the byte values change, to NUL, which is
    // valid UTF-8; the length and allocation are untouched.
    wipe(unsafe { secret.as_mut_vec() });
}

/// Wipes every string in a parsed JSON value, keys
/// included: a decrypted sync document and its envelope
/// carry user data and ciphertext in nested strings, and
/// the parsed copies must not outlive the check that
/// read them.
fn wipe_json_value(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => wipe_string(text),
        serde_json::Value::Array(items) => items.iter_mut().for_each(wipe_json_value),
        serde_json::Value::Object(map) => {
            for (mut key, mut item) in std::mem::take(map) {
                wipe_string(&mut key);
                wipe_json_value(&mut item);
            }
        }
        _ => {}
    }
}

/// Wipes an invite's secret fields; the type has no
/// wiping drop of its own, so a copy that dies here
/// (a refused step, a replaced flow) goes through this.
fn wipe_invite(invite: &mut PairingInvite) {
    wipe_string(&mut invite.pairing_secret);
    wipe_string(&mut invite.recipient_token);
}

/// Wipes a recipient's secret fields; the private key
/// wipes itself on drop.
fn wipe_recipient<K>(recipient: &mut PairingRecipient<K>) {
    wipe_string(&mut recipient.pairing_secret);
    wipe_string(&mut recipient.recipient_token);
}

/// Wipes a request's pairing secret.
fn wipe_request(request: &mut PairingQrRequest) {
    wipe_string(&mut request.pairing_secret);
}

fn is_all_zero(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == 0)
}

/// The recipient private key the adapter derives: the
/// serialized 32-byte DHKEM(X25519) scalar, kept opaque. It
/// is deliberately not `Clone`/`Copy`, its `Debug` is
/// redacted (the source keeps a non-extractable `CryptoKey`;
/// a derived `Debug` on a byte array would print the secret
/// into any log that formats a recipient), and dropping it
/// overwrites the bytes.
pub struct PairingPrivateKey([u8; X25519_PUBLIC_KEY_BYTES]);

impl PairingPrivateKey {
    pub(crate) fn from_bytes(bytes: [u8; X25519_PUBLIC_KEY_BYTES]) -> Self {
        Self(bytes)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; X25519_PUBLIC_KEY_BYTES] {
        &self.0
    }
}

impl std::fmt::Debug for PairingPrivateKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("PairingPrivateKey([redacted])")
    }
}

impl Drop for PairingPrivateKey {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// The handed [`EntropySource`] as the `hpke` crate's RNG.
/// `rand_core` 0.10 wants an infallible `CryptoRng`, but the
/// core source can fail, so a failed fill is recorded and the
/// buffer zeroed; the caller checks `failed` and discards
/// whatever the crate produced, so nothing is ever sealed or
/// minted from a fill that did not happen. A source that
/// reports success while writing only zeros (a no-op fill
/// over a zeroed buffer is the realistic shape of that bug)
/// is caught the same way through `saw_nonzero`; a constant
/// nonzero source cannot be told from real entropy here and
/// is not claimed to be.
struct EntropyRng<'a> {
    entropy: &'a mut dyn EntropySource,
    failed: bool,
    saw_nonzero: bool,
}

impl TryRng for EntropyRng<'_> {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        let mut bytes = [0u8; 4];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        let mut bytes = [0u8; 8];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Infallible> {
        if self.entropy.fill(dest) {
            self.saw_nonzero |= !is_all_zero(dest);
        } else {
            self.failed = true;
            dest.fill(0);
        }
        Ok(())
    }
}

impl TryCryptoRng for EntropyRng<'_> {}

fn to_array32(bytes: &[u8]) -> [u8; X25519_PUBLIC_KEY_BYTES] {
    let mut out = [0u8; X25519_PUBLIC_KEY_BYTES];
    out.copy_from_slice(bytes);
    out
}

/// The protocol's PSK bundle, or `None`. The crate accepts a
/// bundle whose PSK and id are both empty and then runs PSK
/// mode as unauthenticated base mode, so the seam pins the
/// wire shape itself: exactly the 32-byte pairing secret,
/// nonzero (an all-zero secret is known to anyone who saw the
/// session id, so it authenticates nobody), and the session
/// id string as the id (43 base64url characters). Anything
/// else fails closed before any entropy is drawn.
fn psk_bundle<'a>(psk_id: &'a [u8], psk: &'a [u8]) -> Option<PskBundle<'a>> {
    if psk.len() != PAIRING_SECRET_BYTES
        || is_all_zero(psk)
        || psk_id.len() != PSK_ID_BYTES
        || !psk_id
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
    {
        return None;
    }
    PskBundle::new(psk, psk_id).ok()
}

/// The shell's HPKE adapter: PSK mode only, every operation
/// failing closed (`None`) on a bad key, a bad PSK bundle, an
/// entropy failure, or a ciphertext that does not
/// authenticate, exactly as the core trait expects. Inputs
/// are validated to the protocol's wire shape before any
/// entropy is drawn, so a malformed call never spends (or
/// appears to spend) randomness.
pub struct ShellHpke;

impl PairingHpke for ShellHpke {
    type RecipientPrivateKey = PairingPrivateKey;

    fn generate_recipient_key_pair(
        &mut self,
        entropy: &mut dyn EntropySource,
    ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Self::RecipientPrivateKey)> {
        let mut ikm = [0u8; X25519_PUBLIC_KEY_BYTES];
        // A failed fill can leave partial secret bytes behind,
        // and an all-zero fill is a no-op source claiming
        // success: either way nothing is minted and the
        // buffer is wiped.
        if !entropy.fill(&mut ikm) || is_all_zero(&ikm) {
            wipe(&mut ikm);
            return None;
        }
        let (private_key, public_key) = PairingKem::derive_keypair(&ikm);
        wipe(&mut ikm);
        Some((
            to_array32(&public_key.to_bytes()),
            PairingPrivateKey::from_bytes(to_array32(&private_key.to_bytes())),
        ))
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
        // Every check that can refuse runs before entropy is
        // drawn: the protocol always seals a nonempty payload
        // under a fixed nonempty info and a context-bearing
        // additional data, and an all-zero recipient key is a
        // low-order point the crate would only reject after
        // minting an ephemeral key pair.
        if is_all_zero(recipient_public_key)
            || info != HPKE_INFO
            || additional_data.is_empty()
            || additional_data.len() > MAX_ENCRYPTED_PAYLOAD_BYTES
            || plaintext.is_empty()
            || plaintext.len() > MAX_PLAINTEXT_BYTES
        {
            return None;
        }
        let public_key =
            <PairingKem as hpke::Kem>::PublicKey::from_bytes(recipient_public_key).ok()?;
        let mode = OpModeS::Psk(psk_bundle(psk_id, psk)?);
        let mut rng = EntropyRng {
            entropy,
            failed: false,
            saw_nonzero: false,
        };
        let sealed = hpke::single_shot_seal_with_rng::<PairingAead, PairingKdf, PairingKem>(
            &mode,
            &public_key,
            info,
            plaintext,
            additional_data,
            &mut rng,
        )
        .ok()?;
        if rng.failed || !rng.saw_nonzero {
            return None;
        }
        let (encapsulated_key, ciphertext) = sealed;
        Some((to_array32(&encapsulated_key.to_bytes()), ciphertext))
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
        // The same wire-shape pins as `seal`, plus the
        // ciphertext must hold more than the AES-256-GCM tag
        // (16 bytes) around a nonempty plaintext. An all-zero
        // private key would clamp to a known scalar and an
        // all-zero encapsulated key is a low-order point; both
        // refuse here instead of relying on the DH check.
        if is_all_zero(recipient_key.as_bytes())
            || is_all_zero(encapsulated_key)
            || info != HPKE_INFO
            || additional_data.is_empty()
            || additional_data.len() > MAX_ENCRYPTED_PAYLOAD_BYTES
            || ciphertext.len() <= 16
            || ciphertext.len() > MAX_CIPHERTEXT_BYTES
        {
            return None;
        }
        let private_key =
            <PairingKem as hpke::Kem>::PrivateKey::from_bytes(recipient_key.as_bytes()).ok()?;
        let encapsulated_key =
            <PairingKem as hpke::Kem>::EncappedKey::from_bytes(encapsulated_key).ok()?;
        let mode = OpModeR::Psk(psk_bundle(psk_id, psk)?);
        hpke::single_shot_open::<PairingAead, PairingKdf, PairingKem>(
            &mode,
            &private_key,
            &encapsulated_key,
            info,
            ciphertext,
            additional_data,
        )
        .ok()
    }
}

/// Mints an invite and its `opentubex-pairing-invite:` code
/// from OS entropy, mirroring the renderer's
/// `pairing_invite_code` but with a native entropy source
/// (the renderer's `BrowserEntropy` fails off wasm). `origin`
/// must already be normalized and `account_id` a valid
/// account id, or this returns `None`. The session registers
/// with the sync server only when the other device redeems
/// the invite, as in the source. Both return values carry
/// the pairing secret: neither may be logged; the code
/// reaches the renderer only as the value the user is meant
/// to carry to the other device.
pub fn create_invite(origin: &str, account_id: &str) -> Option<(PairingInvite, String)> {
    let mut invite = create_pairing_invite(&mut OsEntropy, origin, account_id)?;
    // A payload failure drops the minted invite here;
    // wipe its secret and token instead of dropping them.
    match create_pairing_invite_payload(&invite) {
        Some(code) => Some((invite, code)),
        None => {
            wipe_invite(&mut invite);
            None
        }
    }
}

/// Why one exchange step failed. `Http` keeps the status
/// because the flow branches on it (404 while polling an
/// invite, 409 when another device used it); the rest carry
/// no server text, so nothing a server sends can reach a log
/// or the renderer through an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingExchangeError {
    /// An input failed core validation; nothing was sent.
    InvalidInput,
    /// The server does not offer key pairing.
    Unsupported,
    Http(u16),
    /// DNS, TLS, timeout, or a redirect (the source client
    /// sets `redirect: 'error'`).
    Transport,
    /// A 2xx body that is not the record the source reads.
    InvalidResponse,
    /// The account has no encrypted sync data the
    /// transferred privacy key can be checked against
    /// (the source's `Pairing Verification Unavailable`).
    VerificationUnavailable,
    /// Encrypted sync data exists but does not open under
    /// the transferred privacy key.
    PrivacyKeyMismatch,
}

/// One exchange request, as the transport sends it. Header
/// values and the body carry tokens and sealed payloads, so
/// `Debug` shows only the method, URL, and sizes.
pub struct PairingHttpRequest {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// Response cap for this request: pairing records are
    /// a few hundred bytes, an encrypted sync collection
    /// the privacy key is verified against is not.
    pub max_response_bytes: usize,
    pub timeout_secs: u64,
}

impl std::fmt::Debug for PairingHttpRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingHttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &self.headers.len())
            .field("body_bytes", &self.body.as_ref().map_or(0, String::len))
            .finish()
    }
}

/// One exchange response. The body can carry a sealed
/// payload, so `Debug` shows only status and size.
pub struct PairingHttpResponse {
    pub status: u16,
    pub body: String,
    /// The busy delay a 429/503 asked for, in seconds, as
    /// [`busy_retry_after_secs`] read it off `Retry-After`;
    /// `None` on every other answer, so the client retries
    /// only a refusal the server says it rolled back.
    pub retry_after_secs: Option<u64>,
}

impl std::fmt::Debug for PairingHttpResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingHttpResponse")
            .field("status", &self.status)
            .field("body_bytes", &self.body.len())
            .field("retry_after_secs", &self.retry_after_secs)
            .finish()
    }
}

/// The HTTP hop under [`PairingClient`], so tests pin the
/// exact wire shape against a fake and the shell keeps one
/// real implementation ([`UreqPairingTransport`]).
pub trait PairingTransport {
    fn send(
        &mut self,
        request: &PairingHttpRequest,
    ) -> Result<PairingHttpResponse, PairingExchangeError>;
}

/// The real transport: `ureq` with rustls, no redirects, no
/// environment proxy, the source client's 60-second
/// timeout (five minutes for an encrypted sync download,
/// as the source allows), and a per-request response cap
/// far above the largest record it reads so a hostile or
/// broken server cannot make the shell buffer without
/// bound. It follows the shell's session proxy (the one
/// the windows are built with), never the environment:
/// pairing carries account and recipient tokens, so a
/// configured proxy must not be bypassed by a direct
/// connection, and a proxy setting that cannot be applied
/// refuses the exchange instead of falling back to direct
/// (`proxy_unusable`). Local steps that send nothing
/// (confirm, cancel) still run under an unusable proxy;
/// only the network hop refuses.
#[derive(Default)]
pub struct UreqPairingTransport {
    proxy: Option<String>,
    proxy_unusable: bool,
}

impl UreqPairingTransport {
    /// The transport for one command, from the session
    /// proxy in force: `Ok(None)` is proxy off (direct, as
    /// the windows run), `Ok(Some(url))` routes through
    /// it, and `Err` is a configured proxy that cannot be
    /// applied, which fails closed in `send`.
    pub fn with_session_proxy(proxy: Result<Option<String>, String>) -> Self {
        match proxy {
            Ok(proxy) => Self {
                proxy,
                proxy_unusable: false,
            },
            Err(_) => Self {
                proxy: None,
                proxy_unusable: true,
            },
        }
    }
}

impl Drop for UreqPairingTransport {
    fn drop(&mut self) {
        // The proxy URL carries its credentials in userinfo.
        if let Some(proxy) = &mut self.proxy {
            wipe_string(proxy);
        }
    }
}

/// The session proxy URL as `ureq` must take it: a
/// `socks5://` proxy resolves the target locally in ureq,
/// leaking the sync server's name to the local resolver
/// the proxy was configured to avoid; `socks5h://` hands
/// resolution to the proxy, as the webview does. Other
/// schemes pass through unchanged.
fn ureq_proxy_url(url: &str) -> String {
    match url.strip_prefix("socks5://") {
        Some(rest) => format!("socks5h://{rest}"),
        None => url.to_owned(),
    }
}

const MAX_EXCHANGE_RESPONSE_BYTES: usize = 64 * 1024;
/// An encrypted sync collection is padded to 64 KiB
/// blocks before base64, so one block alone passes the
/// pairing cap; a large history collection is megabytes.
/// The cap stays finite so verification cannot be made to
/// buffer without bound.
const MAX_ENCRYPTED_SYNC_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const EXCHANGE_TIMEOUT_SECS: u64 = 60;
const ENCRYPTED_SYNC_TIMEOUT_SECS: u64 = 5 * 60;
/// The source client's busy retry (`SERVER_BUSY_RETRIES`
/// and its delay cap in `sync-server.js`): two resends,
/// waiting at most five seconds however long the server
/// asked for (it asks for thirty).
const SERVER_BUSY_RETRIES: u32 = 2;
const SERVER_BUSY_MAX_DELAY_SECS: u64 = 5;

/// The delay a busy answer asks for, the source's
/// `serverBusyRetryAfterMs` for the delta-seconds form
/// the sync server sends: only a 429/503 carrying a
/// `Retry-After` of plain digits counts, so a proxy's
/// gateway error without the header is never resent.
/// shortcut: the HTTP-date form the source also parses
/// is not read here, because the server sends seconds
/// and proxies answer without the header; a date-form
/// refusal simply fails as it did before. Read it if a
/// server in the wild starts sending dates.
fn busy_retry_after_secs(status: u16, retry_after: Option<&str>) -> Option<u64> {
    if !matches!(status, 429 | 503) {
        return None;
    }
    let value = retry_after?.trim();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // Saturating, as the source's `Number` of a huge
    // digit string still caps at the delay maximum.
    Some(value.bytes().fold(0u64, |secs, byte| {
        secs.saturating_mul(10)
            .saturating_add(u64::from(byte - b'0'))
    }))
}

impl PairingTransport for UreqPairingTransport {
    fn send(
        &mut self,
        request: &PairingHttpRequest,
    ) -> Result<PairingHttpResponse, PairingExchangeError> {
        use std::io::Read as _;
        // No caller sends a body with GET or DELETE, and
        // the builders below would drop one silently: a
        // body here is a caller bug (it can carry a sealed
        // payload), so refuse it instead of sending a
        // different request than the caller built.
        if matches!(request.method, "GET" | "DELETE") && request.body.is_some() {
            return Err(PairingExchangeError::InvalidInput);
        }
        if self.proxy_unusable {
            return Err(PairingExchangeError::Transport);
        }
        let proxy = match &self.proxy {
            Some(url) => {
                // The rewritten copy carries the proxy
                // credentials; wipe it once `ureq` has
                // taken its own.
                let mut proxy_url = ureq_proxy_url(url);
                let proxy = ureq::Proxy::new(&proxy_url);
                wipe_string(&mut proxy_url);
                Some(proxy.map_err(|_| PairingExchangeError::Transport)?)
            }
            None => None,
        };
        let config = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(proxy)
            .timeout_global(Some(std::time::Duration::from_secs(request.timeout_secs)))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        fn with_headers<B>(
            mut builder: ureq::RequestBuilder<B>,
            headers: &[(String, String)],
        ) -> ureq::RequestBuilder<B> {
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            builder
        }
        // `ureq` splits builders by body presence, so each
        // method dispatches whole; a bodyless POST (consume)
        // sends an empty body, as the source's fetch does.
        let body = request.body.as_deref().unwrap_or("");
        let response = match request.method {
            "GET" => with_headers(agent.get(&request.url), &request.headers).call(),
            "POST" => with_headers(agent.post(&request.url), &request.headers).send(body),
            "PUT" => with_headers(agent.put(&request.url), &request.headers).send(body),
            "DELETE" => with_headers(agent.delete(&request.url), &request.headers).call(),
            _ => return Err(PairingExchangeError::InvalidInput),
        }
        .map_err(|_| PairingExchangeError::Transport)?;
        let status = response.status().as_u16();
        let retry_after_secs = busy_retry_after_secs(
            status,
            response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok()),
        );
        if (300..400).contains(&status) {
            return Err(PairingExchangeError::Transport);
        }
        if !(200..300).contains(&status) {
            // The source throws the status whatever the
            // error body holds, and the flow branches on
            // 404/409, so an oversized or binary error body
            // must not replace the status with
            // `InvalidResponse` here. The body is dropped
            // unread, as no error text may reach a log;
            // the client maps the status by kind.
            return Ok(PairingHttpResponse {
                status,
                body: String::new(),
                retry_after_secs,
            });
        }
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(request.max_response_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| PairingExchangeError::Transport)?;
        if bytes.len() > request.max_response_bytes {
            return Err(PairingExchangeError::InvalidResponse);
        }
        Ok(PairingHttpResponse {
            status,
            body: String::from_utf8(bytes).map_err(|_| PairingExchangeError::InvalidResponse)?,
            retry_after_secs,
        })
    }
}

/// A session record as the server returns it, owned. It
/// carries core's `SESSION_FIELDS`; parsing rejects a
/// record missing any of them or carrying one wrongly
/// typed or valued, and ignores extra fields a newer
/// server adds, before the flow compares it against its
/// request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingSessionRecord {
    pub id: String,
    pub account_id: Option<String>,
    pub recipient_public_key: String,
    pub recipient_device_id: String,
    pub recipient_device_name: String,
    pub approving_device_id: Option<String>,
    pub expires_at_ms: i64,
    pub approved: bool,
}

impl PairingSessionRecord {
    fn as_core<'a>(&'a self, keys: &'a [&'a str]) -> PairingSession<'a> {
        PairingSession {
            keys,
            version: PAIRING_PROTOCOL_VERSION,
            id: &self.id,
            account_id: self.account_id.as_deref(),
            recipient_public_key: &self.recipient_public_key,
            recipient_device_id: &self.recipient_device_id,
            recipient_device_name: &self.recipient_device_name,
            approving_device_id: self.approving_device_id.as_deref(),
            expires_at_ms: self.expires_at_ms,
            approved: self.approved,
        }
    }

    /// The source's `pairingSessionMatchesRequest` against a
    /// bound request: every echoed field agrees, the
    /// approval state is the expected one, and the session
    /// has not expired at `now_ms`.
    pub fn matches_bound_request(
        &self,
        bound: &BoundPairingQrRequest,
        approved: bool,
        now_ms: i64,
    ) -> bool {
        let request = PairingRequest {
            session_id: &bound.request.session_id,
            account_id: Some(&bound.account_id),
            recipient_public_key: &bound.request.recipient_public_key,
            recipient_device_id: &bound.request.recipient_device_id,
            recipient_device_name: &bound.request.recipient_device_name,
        };
        pairing_session_matches_request(&self.as_core(SESSION_FIELDS), &request, approved, now_ms)
    }

    /// The same check for a session no account has claimed
    /// yet (the invite poll and the create echo).
    pub fn matches_unclaimed_request(
        &self,
        request: &PairingQrRequest,
        approved: bool,
        now_ms: i64,
    ) -> bool {
        let request = PairingRequest {
            session_id: &request.session_id,
            account_id: None,
            recipient_public_key: &request.recipient_public_key,
            recipient_device_id: &request.recipient_device_id,
            recipient_device_name: &request.recipient_device_name,
        };
        pairing_session_matches_request(&self.as_core(SESSION_FIELDS), &request, approved, now_ms)
    }
}

/// What `consume` returns: who approved, and the sealed
/// transfer [`decrypt_pairing_key`] opens. The payload is
/// validated as framed wire bytes here; authentication is
/// HPKE's, in core. Dropping it wipes the payload.
///
/// [`decrypt_pairing_key`]: opentubex_core::sync_pairing_transfer::decrypt_pairing_key
#[derive(Clone, PartialEq, Eq)]
pub struct PairingConsume {
    pub approving_device_id: String,
    pub encrypted_payload: String,
}

impl std::fmt::Debug for PairingConsume {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingConsume")
            .field("approving_device_id", &self.approving_device_id)
            .field("encrypted_payload", &"[redacted]")
            .finish()
    }
}

impl Drop for PairingConsume {
    fn drop(&mut self) {
        wipe_string(&mut self.encrypted_payload);
    }
}

fn parse_session_record(value: &serde_json::Value) -> Option<PairingSessionRecord> {
    let object = value.as_object()?;
    if !SESSION_FIELDS
        .iter()
        .all(|field| object.contains_key(*field))
        || object.get("version")?.as_u64() != Some(PAIRING_PROTOCOL_VERSION as u64)
    {
        return None;
    }
    let text = |name: &str| object.get(name)?.as_str().map(str::to_owned);
    let nullable_text = |name: &str| match object.get(name)? {
        serde_json::Value::Null => Some(None),
        serde_json::Value::String(value) => Some(Some(value.clone())),
        _ => None,
    };
    let record = PairingSessionRecord {
        id: text("id")?,
        account_id: nullable_text("account_id")?,
        recipient_public_key: text("recipient_public_key")?,
        recipient_device_id: text("recipient_device_id")?,
        recipient_device_name: text("recipient_device_name")?,
        approving_device_id: nullable_text("approving_device_id")?,
        // The source requires a safe integer; core compares
        // it against `Date.now()` milliseconds.
        expires_at_ms: object
            .get("expires_at")?
            .as_i64()
            .filter(|expires| (0..=9_007_199_254_740_991).contains(expires))?,
        approved: object.get("approved")?.as_bool()?,
    };
    // The source's device-name rule whole, including its
    // character and byte caps: a name past them is not a
    // record this flow may rebuild a request from.
    let name_ok = is_valid_device_name(&record.recipient_device_name);
    (is_canonical_base64_url(&record.id, SESSION_ID_BYTES)
        && record.account_id.as_deref().is_none_or(is_valid_account_id)
        && is_canonical_base64_url(&record.recipient_public_key, X25519_PUBLIC_KEY_BYTES)
        && is_canonical_base64_url(&record.recipient_device_id, DEVICE_ID_BYTES)
        && name_ok
        && record
            .approving_device_id
            .as_deref()
            .is_none_or(|id| is_canonical_base64_url(id, DEVICE_ID_BYTES))
        && record.approved == record.approving_device_id.is_some())
    .then_some(record)
}

/// Whether a response object carries every required
/// `fields` entry. Extra fields are ignored: a sync
/// server that grows its records must not break pairing,
/// and the source client reads only the fields it knows.
/// Presence is all this checks; each caller still
/// validates the type and value of every required field
/// it reads, so a missing or deviant required field is
/// refused exactly as before.
fn has_required_response_fields(value: &serde_json::Value, fields: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|object| fields.iter().all(|field| object.contains_key(*field)))
}

/// The `payload` of an encrypted-sync record: absent,
/// `null`, or empty is the source's "no data stored"
/// (`Ok(None)`); a present payload of any other type, or
/// a record that is not an object, is a deviant record.
fn sync_record_payload(record: &serde_json::Value) -> Result<Option<&str>, PairingExchangeError> {
    if !record.is_object() {
        return Err(PairingExchangeError::InvalidResponse);
    }
    match record.get("payload") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(payload)) if payload.is_empty() => Ok(None),
        Some(serde_json::Value::String(payload)) => Ok(Some(payload)),
        Some(_) => Err(PairingExchangeError::InvalidResponse),
    }
}

fn is_framed_payload(payload: &str) -> bool {
    base64_url_to_bytes(payload, None)
        .is_some_and(|framed| parse_encrypted_payload(&framed).is_some())
}

/// What a claim returns: the claimed session record and
/// the fresh session token the server mints for the new
/// device (`claim.jwt` in the source). That token, not
/// the approving device's own, is what the sealed
/// transfer carries, so each device keeps its own
/// revocable session. The token never reaches `Debug`,
/// and dropping the claim wipes it.
#[derive(PartialEq, Eq)]
pub struct PairingClaim {
    pub session: PairingSessionRecord,
    pub jwt: String,
}

impl std::fmt::Debug for PairingClaim {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingClaim")
            .field("session", &self.session)
            .field("jwt", &"[redacted]")
            .finish()
    }
}

impl Drop for PairingClaim {
    fn drop(&mut self) {
        wipe_string(&mut self.jwt);
    }
}

/// The pairing exchange with one sync server, mirroring the
/// source client's pairing methods. `account_token` is the
/// connected device's session token (claim and approve
/// need it); the receiving and inviting polls authenticate
/// with the recipient token instead, per call, as in the
/// source. The token never reaches `Debug`.
pub struct PairingClient<T: PairingTransport = UreqPairingTransport> {
    origin: String,
    account_token: Option<String>,
    transport: T,
}

impl<T: PairingTransport> std::fmt::Debug for PairingClient<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingClient")
            .field("origin", &self.origin)
            .field(
                "account_token",
                &self.account_token.as_ref().map(|_| "[redacted]"),
            )
            .finish_non_exhaustive()
    }
}

impl<T: PairingTransport> Drop for PairingClient<T> {
    fn drop(&mut self) {
        if let Some(token) = &mut self.account_token {
            wipe_string(token);
        }
    }
}

impl PairingClient {
    /// `origin` must already be a normalized HTTPS pairing
    /// origin (the form a QR/invite payload carries); an
    /// account token, when given, must be a valid session
    /// token. Anything else constructs nothing.
    pub fn new(
        origin: &str,
        account_token: Option<&str>,
        session_proxy: Result<Option<String>, String>,
    ) -> Option<Self> {
        Self::with_transport(
            origin,
            account_token,
            UreqPairingTransport::with_session_proxy(session_proxy),
        )
    }
}

impl<T: PairingTransport> PairingClient<T> {
    pub fn with_transport(origin: &str, account_token: Option<&str>, transport: T) -> Option<Self> {
        if !is_normalized_pairing_origin(origin)
            || account_token.is_some_and(|token| !is_valid_token(token))
        {
            return None;
        }
        Some(Self {
            origin: origin.to_owned(),
            account_token: account_token.map(str::to_owned),
            transport,
        })
    }

    fn send(
        &mut self,
        method: &'static str,
        path: &str,
        recipient_token: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, PairingExchangeError> {
        self.send_capped(
            method,
            path,
            recipient_token,
            body,
            MAX_EXCHANGE_RESPONSE_BYTES,
            EXCHANGE_TIMEOUT_SECS,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn send_capped(
        &mut self,
        method: &'static str,
        path: &str,
        recipient_token: Option<&str>,
        body: Option<serde_json::Value>,
        max_response_bytes: usize,
        timeout_secs: u64,
    ) -> Result<serde_json::Value, PairingExchangeError> {
        let mut headers = vec![
            ("Accept".to_owned(), "application/json".to_owned()),
            (
                "OpenTubeX-Client-Version".to_owned(),
                env!("CARGO_PKG_VERSION").to_owned(),
            ),
        ];
        if body.is_some() {
            headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        if let Some(token) = &self.account_token {
            headers.push(("Authorization".to_owned(), token.clone()));
        }
        if let Some(token) = recipient_token {
            headers.push(("X-Pairing-Token".to_owned(), token.to_owned()));
        }
        // The transport contract is enforced here, not only
        // in the ureq implementation, so no transport (a
        // future one, or a test fake shaped like a broken
        // server) can hand the flow a response the real one
        // never would: an unknown or informational final
        // status, a redirect the source refuses
        // (`redirect: 'error'`), or a body past the cap.
        // Nothing from the body reaches the error, so a
        // server cannot smuggle a secret or its own text
        // into a log through a refusal.
        // The body value holds a second copy of whatever
        // secret the body carries (the sealed payload, the
        // encrypted device info, the recipient token
        // hash) beside the string sent; wipe it instead
        // of dropping that copy.
        let mut body = body.map(|mut body| {
            let text = body.to_string();
            wipe_json_value(&mut body);
            text
        });
        // The source client's busy retry, enforced here so
        // every transport gets it: a 429/503 that asked for
        // a delay is resent at most twice, waiting the
        // asked delay capped at five seconds, because the
        // server sends `Retry-After` only when it rolled
        // the request back. A busy status without the
        // delay, and every other answer, is final.
        let mut retries = 0;
        let mut response = loop {
            let mut request = PairingHttpRequest {
                method,
                url: format!("{}{path}", self.origin),
                headers: headers.clone(),
                body: body.clone(),
                max_response_bytes,
                timeout_secs,
            };
            let sent = self.transport.send(&request);
            // The request clone carries the tokens and the
            // sealed payload; wipe it instead of dropping
            // the copies the retry loop made.
            for (_, value) in &mut request.headers {
                wipe_string(value);
            }
            if let Some(body) = &mut request.body {
                wipe_string(body);
            }
            let mut response = match sent {
                Ok(response) => response,
                Err(error) => {
                    // The originals carry the same tokens and
                    // sealed payload as the wiped clone; an
                    // early return must not drop them unwiped.
                    for (_, value) in &mut headers {
                        wipe_string(value);
                    }
                    if let Some(body) = &mut body {
                        wipe_string(body);
                    }
                    return Err(match error {
                        PairingExchangeError::Http(status) if (400..600).contains(&status) => {
                            PairingExchangeError::Http(status)
                        }
                        PairingExchangeError::InvalidResponse => {
                            PairingExchangeError::InvalidResponse
                        }
                        // A transport reporting a success,
                        // redirect, or unknown status as an
                        // error, or inventing a flow-level
                        // refusal (unsupported, verification),
                        // is a broken hop, not a server answer.
                        _ => PairingExchangeError::Transport,
                    });
                }
            };
            if retries >= SERVER_BUSY_RETRIES || !matches!(response.status, 429 | 503) {
                break response;
            }
            let Some(delay_secs) = response.retry_after_secs else {
                break response;
            };
            wipe_string(&mut response.body);
            retries += 1;
            std::thread::sleep(std::time::Duration::from_secs(
                delay_secs.min(SERVER_BUSY_MAX_DELAY_SECS),
            ));
        };
        for (_, value) in &mut headers {
            wipe_string(value);
        }
        if let Some(body) = &mut body {
            wipe_string(body);
        }
        // The body can carry a sealed payload or a fresh
        // token; every path below wipes this copy instead
        // of dropping it (the parsed value's own strings
        // are the caller's to wipe, as the claim does).
        let refusal = match response.status {
            200..300 if response.body.len() <= max_response_bytes => None,
            300..400 => Some(PairingExchangeError::Transport),
            400..600 => Some(PairingExchangeError::Http(response.status)),
            _ => Some(PairingExchangeError::InvalidResponse),
        };
        if let Some(error) = refusal {
            wipe_string(&mut response.body);
            return Err(error);
        }
        if response.body.is_empty() {
            return Ok(serde_json::Value::Null);
        }
        // The source returns a non-JSON 2xx body as text
        // (a plain "OK" health answer), which the capability
        // gate then reads as no capabilities; record parsers
        // reject it as not an object.
        let value = serde_json::from_str(&response.body)
            .unwrap_or_else(|_| serde_json::Value::String(std::mem::take(&mut response.body)));
        wipe_string(&mut response.body);
        Ok(value)
    }

    /// The source's capability gate before receiving:
    /// `key_pairing` and `encrypted_sync` exactly `1`, and
    /// an encrypted-sync server without `live_sync` is
    /// unsupported outright (`getCapabilities`).
    pub fn supports_pairing(&mut self) -> Result<(), PairingExchangeError> {
        let mut health = self.send("GET", "/health", None, None)?;
        // The parsed health value is wiped once the flags
        // are read out of it, on refusal as on success,
        // instead of dropping its strings.
        let checked = (|| {
            // A plain-text or otherwise shapeless health answer
            // is the old server with no capabilities, as in the
            // source; a `capabilities` value that is present
            // but not an object, or a flag that is present but
            // not the integer `0` or `1` (a string `"1"`, a
            // boolean, `1.0`, `2`), is a deviant record, not
            // evidence the feature is absent, and is refused
            // as such instead of being read as unsupported.
            let capabilities = match health.get("capabilities") {
                None | Some(serde_json::Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_object()
                        .ok_or(PairingExchangeError::InvalidResponse)?,
                ),
            };
            let flag = |name: &str| -> Result<Option<i64>, PairingExchangeError> {
                match capabilities.and_then(|capabilities| capabilities.get(name)) {
                    None => Ok(None),
                    Some(value) => match value.as_i64() {
                        Some(flag @ (0 | 1)) => Ok(Some(flag)),
                        _ => Err(PairingExchangeError::InvalidResponse),
                    },
                }
            };
            let encrypted_sync = flag("encrypted_sync")?;
            let live_sync = flag("live_sync")?;
            let key_pairing = flag("key_pairing")?;
            if encrypted_sync == Some(1) && live_sync != Some(1) {
                return Err(PairingExchangeError::Unsupported);
            }
            if key_pairing == Some(1) && encrypted_sync == Some(1) {
                Ok(())
            } else {
                Err(PairingExchangeError::Unsupported)
            }
        })();
        wipe_json_value(&mut health);
        checked
    }

    /// Registers the recipient's key (`createPairingSession`).
    /// Only the token hash crosses; the pairing secret and
    /// the recipient token stay on this device.
    pub fn create_session<K>(
        &mut self,
        recipient: &PairingRecipient<K>,
    ) -> Result<PairingSessionRecord, PairingExchangeError> {
        let mut request = PairingQrRequest {
            origin: self.origin.clone(),
            session_id: recipient.session_id.clone(),
            recipient_public_key: recipient.recipient_public_key.clone(),
            recipient_device_id: recipient.recipient_device_id.clone(),
            recipient_device_name: recipient.recipient_device_name.clone(),
            pairing_secret: recipient.pairing_secret.clone(),
        };
        // The validation request clones the pairing
        // secret; wipe that copy once it has been checked,
        // on refusal as on success.
        let valid = is_valid_pairing_qr_request(&request)
            && is_canonical_base64_url(&recipient.recipient_token_hash, RECIPIENT_TOKEN_BYTES);
        wipe_request(&mut request);
        if !valid {
            return Err(PairingExchangeError::InvalidInput);
        }
        let mut session = self.send(
            "POST",
            "/v1/pairing",
            None,
            Some(serde_json::json!({
                "version": PAIRING_PROTOCOL_VERSION,
                "id": recipient.session_id,
                "recipient_public_key": recipient.recipient_public_key,
                "recipient_device_id": recipient.recipient_device_id,
                "recipient_device_name": recipient.recipient_device_name,
                "recipient_token_hash": recipient.recipient_token_hash,
            })),
        )?;
        // The parsed value's strings are wiped once the
        // record is read out of it, as the claim does.
        let record = parse_session_record(&session);
        wipe_json_value(&mut session);
        record.ok_or(PairingExchangeError::InvalidResponse)
    }

    /// Polls a session (`getPairingSession`): 404 is the
    /// invite poll's "not registered yet", kept as
    /// [`PairingExchangeError::Http`].
    pub fn get_session(
        &mut self,
        session_id: &str,
        recipient_token: &str,
    ) -> Result<PairingSessionRecord, PairingExchangeError> {
        if !is_canonical_base64_url(session_id, SESSION_ID_BYTES)
            || !is_canonical_base64_url(recipient_token, RECIPIENT_TOKEN_BYTES)
        {
            return Err(PairingExchangeError::InvalidInput);
        }
        let mut session = self.send(
            "GET",
            &format!("/v1/pairing/{session_id}"),
            Some(recipient_token),
            None,
        )?;
        let record = parse_session_record(&session);
        wipe_json_value(&mut session);
        record.ok_or(PairingExchangeError::InvalidResponse)
    }

    /// Claims a scanned request for this account
    /// (`claimPairingSession`); the returned session is what
    /// the approval binds to, and the returned token is the
    /// new device's own session token for the sealed
    /// transfer. The request must name this client's
    /// origin, so a code for another server is never
    /// claimed here.
    pub fn claim_session(
        &mut self,
        request: &PairingQrRequest,
        encrypted_device_info: &str,
    ) -> Result<PairingClaim, PairingExchangeError> {
        if self.account_token.is_none()
            || request.origin != self.origin
            || !is_valid_pairing_qr_request(request)
            || encrypted_device_info.is_empty()
            || encrypted_device_info.len() > 4096
            || encrypted_device_info.chars().any(char::is_control)
        {
            return Err(PairingExchangeError::InvalidInput);
        }
        let mut claim = self.send(
            "POST",
            &format!("/v1/pairing/{}/claim", request.session_id),
            None,
            Some(serde_json::json!({
                "version": PAIRING_PROTOCOL_VERSION,
                "recipient_public_key": request.recipient_public_key,
                "recipient_device_id": request.recipient_device_id,
                "recipient_device_name": request.recipient_device_name,
                "encrypted_device_info": encrypted_device_info,
            })),
        )?;
        // The parsed value holds a second copy of the fresh
        // token beside the one the claim returns (which
        // wipes on drop); wipe the value on every outcome
        // instead of dropping that copy.
        let parsed = (|| {
            if !has_required_response_fields(&claim, &["session", "jwt"]) {
                return Err(PairingExchangeError::InvalidResponse);
            }
            let session = claim
                .get("session")
                .and_then(parse_session_record)
                .ok_or(PairingExchangeError::InvalidResponse)?;
            let jwt = claim
                .get("jwt")
                .and_then(serde_json::Value::as_str)
                .filter(|jwt| is_valid_token(jwt))
                .ok_or(PairingExchangeError::InvalidResponse)?;
            Ok(PairingClaim {
                session,
                jwt: jwt.to_owned(),
            })
        })();
        wipe_json_value(&mut claim);
        parsed
    }

    /// Approves with the sealed transfer
    /// (`approvePairingSession`). The payload must already
    /// be framed wire bytes; sealing is core's. The source
    /// reads nothing from the answer, but a 2xx shape this
    /// endpoint does not give (plain text from a proxy, an
    /// array, a scalar, an object that is not the approved
    /// session) is not evidence the approval landed, so it
    /// is refused as an invalid response and the caller
    /// keeps the claim for a retry instead of reporting
    /// paired. An empty answer, an empty object, and the
    /// approved session record for this session and
    /// approver (extra fields ignored, as everywhere here)
    /// are the shapes accepted.
    pub fn approve_session(
        &mut self,
        session_id: &str,
        approving_device_id: &str,
        encrypted_payload: &str,
    ) -> Result<(), PairingExchangeError> {
        if self.account_token.is_none()
            || !is_canonical_base64_url(session_id, SESSION_ID_BYTES)
            || !is_canonical_base64_url(approving_device_id, DEVICE_ID_BYTES)
            || !is_framed_payload(encrypted_payload)
        {
            return Err(PairingExchangeError::InvalidInput);
        }
        let mut answer = self.send(
            "PUT",
            &format!("/v1/pairing/{session_id}"),
            None,
            Some(serde_json::json!({
                "approving_device_id": approving_device_id,
                "encrypted_payload": encrypted_payload,
            })),
        )?;
        let checked = match &answer {
            serde_json::Value::Null => Ok(()),
            serde_json::Value::Object(object) if object.is_empty() => Ok(()),
            _ => parse_session_record(&answer)
                .filter(|session| {
                    session.id == session_id
                        && session.approved
                        && session.approving_device_id.as_deref() == Some(approving_device_id)
                })
                .map(|_| ())
                .ok_or(PairingExchangeError::InvalidResponse),
        };
        wipe_json_value(&mut answer);
        checked
    }

    /// Takes the sealed transfer once (`consumePairingSession`).
    pub fn consume_session(
        &mut self,
        session_id: &str,
        recipient_token: &str,
    ) -> Result<PairingConsume, PairingExchangeError> {
        if !is_canonical_base64_url(session_id, SESSION_ID_BYTES)
            || !is_canonical_base64_url(recipient_token, RECIPIENT_TOKEN_BYTES)
        {
            return Err(PairingExchangeError::InvalidInput);
        }
        let mut transfer = self.send(
            "POST",
            &format!("/v1/pairing/{session_id}/consume"),
            Some(recipient_token),
            None,
        )?;
        // The parsed value holds a second copy of the
        // sealed payload beside the one returned; wipe
        // the value on every outcome instead of dropping
        // that copy.
        let parsed = (|| {
            if !has_required_response_fields(
                &transfer,
                &["approving_device_id", "encrypted_payload"],
            ) {
                return Err(PairingExchangeError::InvalidResponse);
            }
            let approving_device_id = transfer
                .get("approving_device_id")
                .and_then(serde_json::Value::as_str)
                .filter(|id| is_canonical_base64_url(id, DEVICE_ID_BYTES))
                .ok_or(PairingExchangeError::InvalidResponse)?;
            let encrypted_payload = transfer
                .get("encrypted_payload")
                .and_then(serde_json::Value::as_str)
                .filter(|payload| is_framed_payload(payload))
                .ok_or(PairingExchangeError::InvalidResponse)?;
            Ok(PairingConsume {
                approving_device_id: approving_device_id.to_owned(),
                encrypted_payload: encrypted_payload.to_owned(),
            })
        })();
        wipe_json_value(&mut transfer);
        parsed
    }

    /// Deletes an unapproved session (`cancelPairingSession`)
    /// so it cannot be approved after the prompt closes.
    pub fn cancel_session(
        &mut self,
        session_id: &str,
        recipient_token: &str,
    ) -> Result<(), PairingExchangeError> {
        if !is_canonical_base64_url(session_id, SESSION_ID_BYTES)
            || !is_canonical_base64_url(recipient_token, RECIPIENT_TOKEN_BYTES)
        {
            return Err(PairingExchangeError::InvalidInput);
        }
        // The answer is not read, but its parsed strings
        // are still wiped instead of dropped.
        let mut answer = self.send(
            "DELETE",
            &format!("/v1/pairing/{session_id}"),
            Some(recipient_token),
            None,
        )?;
        wipe_json_value(&mut answer);
        Ok(())
    }

    /// The source's `verifyPrivacyKey`: with the transfer's
    /// own token (this client's account token), open the
    /// account's first encrypted sync collection under the
    /// transferred privacy key, or the legacy document
    /// when there is no collection. A pairing whose key
    /// opens nothing the account stored is refused here
    /// instead of saving a key every later sync fails
    /// under; an account with no encrypted data at all is
    /// `VerificationUnavailable`, as in the source. The
    /// key itself is never sent or echoed.
    pub fn verify_privacy_key(&mut self, privacy_key: &str) -> Result<(), PairingExchangeError> {
        if self.account_token.is_none()
            || privacy_key.len() != AES_256_KEY_BYTES.div_ceil(3) * 4
            || canonical_base64_to_bytes(privacy_key, Some(AES_256_KEY_BYTES)).is_err()
        {
            return Err(PairingExchangeError::InvalidInput);
        }
        // The source reads the manifest with the encrypted
        // sync timeout (`getEncryptedSyncManifest`), not
        // the pairing record's: a slow manifest must not
        // fail verification the collection read would pass.
        let mut manifest = self.send_capped(
            "GET",
            "/v1/encrypted_sync",
            None,
            None,
            MAX_ENCRYPTED_SYNC_RESPONSE_BYTES,
            ENCRYPTED_SYNC_TIMEOUT_SECS,
        )?;
        // A deviant manifest is refused as one, not read
        // as an empty account: a missing or non-array
        // `collections`, an entry that is not an object
        // naming its collection, or a non-boolean
        // `legacy_encrypted_data` must not quietly fall
        // through to the legacy document or to
        // `VerificationUnavailable`, which would blame the
        // account for the server's record. Extra fields
        // stay allowed; the manifest grows with the sync
        // protocol in ways this check does not read. The
        // parsed manifest is wiped once the collection
        // name and legacy flag are read out of it, on
        // refusal as on success, instead of dropping its
        // strings.
        let read = (|| {
            if !manifest.is_object() {
                return Err(PairingExchangeError::InvalidResponse);
            }
            let collections = manifest
                .get("collections")
                .and_then(serde_json::Value::as_array)
                .ok_or(PairingExchangeError::InvalidResponse)?;
            let mut first_collection: Option<String> = None;
            for entry in collections {
                let collection = entry
                    .as_object()
                    .and_then(|entry| entry.get("collection"))
                    .and_then(serde_json::Value::as_str)
                    .ok_or(PairingExchangeError::InvalidResponse)?;
                if first_collection.is_none() {
                    first_collection = Some(collection.to_owned());
                }
            }
            let legacy_encrypted_data = match manifest.get("legacy_encrypted_data") {
                None => None,
                Some(value) => Some(
                    value
                        .as_bool()
                        .ok_or(PairingExchangeError::InvalidResponse)?,
                ),
            };
            Ok((first_collection, legacy_encrypted_data))
        })();
        wipe_json_value(&mut manifest);
        let (first_collection, legacy_encrypted_data) = read?;
        if let Some(collection) = &first_collection {
            // The name comes from the server and goes into
            // the path and the authenticated context; only
            // the shapes the source mints (a collection
            // name, optionally `.<scope key>`) may pass, so
            // it cannot walk the path elsewhere.
            if collection.is_empty()
                || collection.len() > 128
                || !collection
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
                || collection.starts_with('.')
                || collection.contains("..")
            {
                return Err(PairingExchangeError::InvalidResponse);
            }
            // `since=0` keeps newer servers from refusing a
            // collection with appended changes, as in the
            // source.
            let mut record = self.send_capped(
                "GET",
                &format!("/v1/encrypted_sync/{collection}?since=0"),
                None,
                None,
                MAX_ENCRYPTED_SYNC_RESPONSE_BYTES,
                ENCRYPTED_SYNC_TIMEOUT_SECS,
            )?;
            // The record holds the account's encrypted
            // sync payload; wipe the parsed value once
            // the check has read it, on refusal as on
            // success, instead of dropping it.
            let verified = (|| {
                let payload = sync_record_payload(&record)?
                    .ok_or(PairingExchangeError::VerificationUnavailable)?;
                verify_sync_payload(
                    payload,
                    privacy_key,
                    &format!("collection:{collection}"),
                    false,
                )
                .then_some(())
                .ok_or(PairingExchangeError::PrivacyKeyMismatch)
            })();
            wipe_json_value(&mut record);
            return verified;
        }
        // With no collection, the legacy flag is the field
        // the decision rests on, so its absence is a
        // deviant manifest rather than a "no".
        let legacy_encrypted_data =
            legacy_encrypted_data.ok_or(PairingExchangeError::InvalidResponse)?;
        if legacy_encrypted_data {
            let mut record = self.send_capped(
                "GET",
                "/v1/encrypted_sync/legacy",
                None,
                None,
                MAX_ENCRYPTED_SYNC_RESPONSE_BYTES,
                ENCRYPTED_SYNC_TIMEOUT_SECS,
            )?;
            // As the collection record above: wipe the
            // parsed value once the check has read it,
            // whatever the outcome.
            let verified = (|| match sync_record_payload(&record)? {
                Some(payload) => verify_sync_payload(payload, privacy_key, "legacy", true)
                    .then_some(())
                    .ok_or(PairingExchangeError::PrivacyKeyMismatch),
                None => Err(PairingExchangeError::VerificationUnavailable),
            })();
            wipe_json_value(&mut record);
            return verified;
        }
        Err(PairingExchangeError::VerificationUnavailable)
    }
}

/// One active pairing flow, held shell-side. The recipient
/// variant owns the private key; it never leaves this
/// module, and neither variant is `Debug`-printed anywhere
/// (the core types redact their secrets regardless).
enum PairingFlow {
    /// A command step is running against the server. The
    /// placeholder makes the flow single-flight: a second
    /// command that arrives mid-step refuses instead of
    /// racing the first one's state.
    Busy,
    /// This device minted an invite for another device.
    /// Nothing is registered with the server until that
    /// device redeems it; `pairing_status` polls for that
    /// registration until `expires_at_ms` (the source
    /// invite TTL), then hands the rebuilt request to the
    /// renderer as a confirm step. Replacing the flow
    /// cancels a registered session best-effort, except
    /// when the replacement is the approval of that very
    /// session.
    Inviter {
        invite: PairingInvite,
        expires_at_ms: i64,
    },
    /// This device redeemed an invite, or registered as
    /// a receiver showing its own code, and waits for a
    /// connected account to approve its session.
    Recipient(Box<RecipientFlow>),
    /// A receiver-QR transfer that already opened and
    /// passed `verifyPrivacyKey`, held until the user
    /// confirms the comparison code matches the
    /// approving device (or cancels, which drops and
    /// wipes it). Nothing is saved before that confirm.
    ReceiverConfirm(Box<ReceiverConfirmFlow>),
    /// This device claimed a scanned request but sealing
    /// or approving it failed, so the claim is kept for a
    /// retry of the same code (the source's
    /// `pairingApproval`): the session is already claimed,
    /// and claiming it again would be refused, leaving the
    /// other device waiting on a session nobody can
    /// approve. A different code, or any other action,
    /// drops it.
    Approver(Box<ApproverFlow>),
    /// This device sent a claim whose answer was lost or
    /// unreadable, so the session may already be claimed
    /// for this account with a fresh token this device
    /// never received: it cannot be approved from here,
    /// and claiming it again is refused once it stuck.
    /// Kept so retrying the same code tries the claim
    /// once more (recovering if it never landed) and a
    /// 409 then is reported as this device's own lost
    /// claim. A different code, or any other action,
    /// drops it, as cancelling does.
    UncertainClaim(Box<UncertainClaimFlow>),
}

/// A claimed approval awaiting its seal or its approve
/// call. `token` is the fresh session token the claim
/// minted for the new device; it and the approver inputs
/// the claim was made under are wiped on drop and never
/// `Debug`-printed (the flow enum has no `Debug`). The
/// inputs stay only so a retry can prove it is still the
/// same signed-in account that claimed: a retry under a
/// different username, privacy key, or salt would seal
/// (or re-send) a transfer for the claimed account while
/// the user believes they approve into the account now
/// signed in, so it is refused instead. `expires_at_ms`
/// is the claimed session's own expiry; a retry past it
/// drops the kept claim and its secrets instead of
/// sending an approve the server can only refuse.
struct ApproverFlow {
    bound: BoundPairingQrRequest,
    approving_device_id: String,
    /// The code sealed into the transfer: the comparison
    /// code for a session this device's invite
    /// registered, a fresh random code for a scanned QR
    /// request. Kept across a retry so the code the
    /// approver showed stays the code inside.
    verification_code: String,
    token: String,
    username: String,
    privacy_key: String,
    privacy_salt: String,
    expires_at_ms: i64,
    encrypted_payload: Option<String>,
    /// An earlier approve answer was lost or unreadable,
    /// so that approve may already have landed: a retry
    /// the server then refuses as already used is
    /// reported as possibly approved, not as another
    /// device's pairing.
    approve_uncertain: bool,
}

/// A claim whose outcome this device cannot tell, kept
/// for a retry of the same code. No token, privacy key,
/// or salt is held: nothing was sealed and the claim's
/// fresh token never arrived, so only the request (its
/// pairing secret wiped on drop), the approver and
/// account it was sent under, and the deadline are kept.
/// `expires_at_ms` is the claimed session's own expiry
/// when a readable claim answer carried it, otherwise
/// one invite TTL from the attempt, the pairing
/// lifetime this shell already enforces; past it the
/// marker is swept like a kept claim instead of holding
/// the pairing secret for a retry that can only fail.
/// `invite_account_id` preserves the invite binding and
/// comparison-code choice if the retry claim lands.
struct UncertainClaimFlow {
    request: PairingQrRequest,
    approving_device_id: String,
    account_id: Option<String>,
    username: String,
    invite_account_id: Option<String>,
    expires_at_ms: i64,
}

impl Drop for UncertainClaimFlow {
    fn drop(&mut self) {
        wipe_string(&mut self.request.pairing_secret);
        wipe_string(&mut self.username);
    }
}

/// The uncertain claim a lost or unusable claim answer
/// leaves behind, bound to the account that sent it.
fn uncertain_claim(
    request: &PairingQrRequest,
    approving_device_id: &str,
    account_id: Option<&str>,
    username: &str,
    invite_account_id: Option<&str>,
    expires_at_ms: i64,
) -> Box<UncertainClaimFlow> {
    Box::new(UncertainClaimFlow {
        request: request.clone(),
        approving_device_id: approving_device_id.to_owned(),
        account_id: account_id.map(str::to_owned),
        username: username.to_owned(),
        invite_account_id: invite_account_id.map(str::to_owned),
        expires_at_ms,
    })
}

impl Drop for ApproverFlow {
    fn drop(&mut self) {
        wipe_string(&mut self.bound.request.pairing_secret);
        wipe_string(&mut self.verification_code);
        wipe_string(&mut self.token);
        wipe_string(&mut self.username);
        wipe_string(&mut self.privacy_key);
        wipe_string(&mut self.privacy_salt);
        if let Some(encrypted_payload) = &mut self.encrypted_payload {
            wipe_string(encrypted_payload);
        }
    }
}

struct RecipientFlow {
    origin: String,
    /// The registered session's own expiry, from the
    /// create echo and refreshed from every matched poll
    /// record. A poll at or past it, or a transient poll
    /// failure (404 included) that lands past it, drops
    /// the flow instead of restoring it: without the
    /// deadline a server that keeps failing the poll
    /// would hold the recipient private key and token
    /// in memory without bound, waiting forever on a
    /// session that can no longer be approved.
    expires_at_ms: i64,
    /// The inviting account for an invite recipient;
    /// `None` for a receiver showing its own code, whose
    /// account is only known once a connected device
    /// claims the session.
    account_id: Option<String>,
    /// Receiver-QR flow: the verified transfer waits for
    /// the user's comparison-code confirm instead of
    /// completing at once, as an invite recipient (which
    /// showed the code before approval) does.
    receiver_qr: bool,
    recipient: PairingRecipient<PairingPrivateKey>,
    request: PairingQrRequest,
    comparison_code: String,
}

impl Drop for RecipientFlow {
    fn drop(&mut self) {
        // The pairing secret rides twice (the recipient
        // and the request built from it) and the recipient
        // token once; the private key wipes itself.
        wipe_string(&mut self.recipient.pairing_secret);
        wipe_string(&mut self.recipient.recipient_token);
        wipe_string(&mut self.request.pairing_secret);
        wipe_string(&mut self.comparison_code);
    }
}

/// A verified receiver-QR transfer awaiting the user's
/// confirm. The transfer's secrets are wiped on drop
/// and never `Debug`-printed (the flow enum has no
/// `Debug`); they cross to the renderer only in the
/// paired reply the confirm returns. `expires_at_ms` is
/// the consumed session's own expiry, the deadline the
/// waiting stage showed: without it the verified token,
/// key, and salt would wait in memory without bound and
/// a confirm long after the approval (the user walked
/// away from the verify stage, someone else picked the
/// device up) would still join this device to that
/// account. A confirm past it drops the flow instead;
/// cancelling past it still just drops it.
struct ReceiverConfirmFlow {
    origin: String,
    recipient_device_id: String,
    recipient_device_name: String,
    expires_at_ms: i64,
    transfer: PairingPrivacyTransfer,
}

impl Drop for ReceiverConfirmFlow {
    fn drop(&mut self) {
        wipe_transfer(&mut self.transfer);
    }
}

/// Wipes a transfer's secret fields; the type has no
/// wiping drop of its own, so every path that drops one
/// (a held confirm flow, a paired reply's source, a
/// failed verification) goes through here.
fn wipe_transfer(transfer: &mut PairingPrivacyTransfer) {
    wipe_string(&mut transfer.username);
    wipe_string(&mut transfer.verification_code);
    wipe_string(&mut transfer.token);
    wipe_string(&mut transfer.key);
    wipe_string(&mut transfer.salt);
}

/// The paired reply both recipient completions return:
/// the transfer the renderer stores in settings.
fn paired_reply(
    origin: &str,
    recipient_device_id: &str,
    recipient_device_name: &str,
    transfer: &PairingPrivacyTransfer,
) -> serde_json::Value {
    serde_json::json!({
        "state": "paired",
        "origin": origin,
        "recipientDeviceId": recipient_device_id,
        "recipientDeviceName": recipient_device_name,
        "transfer": {
            "username": transfer.username,
            "token": transfer.token,
            "key": transfer.key,
            "salt": transfer.salt,
            "verificationCode": transfer.verification_code,
        },
    })
}

/// The managed pairing state: at most one flow at a time.
/// A new valid action replaces the active flow explicitly
/// (cancelling a replaced recipient session with the
/// server, best-effort) rather than being refused, because
/// the renderer has no cancel action to clear an abandoned
/// flow with (the receiver confirm/cancel actions are
/// the exception); an action that fails validation
/// leaves the
/// active flow untouched, and a step already running
/// refuses concurrent commands. Cloning shares the same
/// flow, which is how the async commands hand it to
/// `spawn_blocking`.
#[derive(Clone, Default)]
pub struct PairingFlowState {
    inner: std::sync::Arc<std::sync::Mutex<Option<PairingFlow>>>,
}

impl PairingFlowState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<PairingFlow>> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts a step: takes the active flow out and marks
    /// the state busy. Refuses while another step runs.
    fn begin(&self) -> Result<Option<PairingFlow>, String> {
        let mut slot = self.lock();
        if matches!(*slot, Some(PairingFlow::Busy)) {
            return Err("A pairing step is already in progress.".to_owned());
        }
        Ok(slot.replace(PairingFlow::Busy))
    }

    fn finish(&self, flow: Option<PairingFlow>) {
        *self.lock() = flow;
    }

    /// Clears a `Busy` placeholder a panicked step left
    /// behind, and nothing else: a flow the step already
    /// finished into the slot before panicking (a kept
    /// approver claim, a waiting recipient) is the state
    /// the user was shown and stays.
    fn clear_busy(&self) {
        let mut slot = self.lock();
        if matches!(*slot, Some(PairingFlow::Busy)) {
            *slot = None;
        }
    }

    /// Takes the pollable flow (recipient or inviter) out
    /// for a status step, marking the state busy. An
    /// approver claim is not pollable: it waits on the
    /// user retrying the same code, not on the server.
    fn take_pollable(&self) -> Result<PairingFlow, String> {
        let mut slot = self.lock();
        match slot.as_ref() {
            Some(PairingFlow::Busy) => Err("A pairing step is already in progress.".to_owned()),
            Some(PairingFlow::Recipient(_) | PairingFlow::Inviter { .. }) => Ok(slot
                .replace(PairingFlow::Busy)
                .expect("checked pollable above")),
            _ => Err("No pairing session is waiting for approval.".to_owned()),
        }
    }

    /// Takes the held flow out if it is past its expiry
    /// at `now`, so the caller drops (and wipes) it
    /// instead of holding its secrets for a confirm,
    /// retry, or poll that can only fail. Pollable flows
    /// (recipient, inviter) are included only when
    /// `pollable` is set: a status poll sweeps every
    /// variant, while an action sweeps only the held
    /// approver claim and receiver confirm, whose own
    /// retry/confirm paths would otherwise be the only
    /// moments their expiry is enforced, and leaves a
    /// pollable flow to the action's replace/cancel
    /// handling. A running step (`Busy`) owns its flow
    /// and is never swept from under it. The slot is
    /// left `Busy`, as `begin`/`take_pollable` leave it,
    /// so a concurrent command refuses while the caller
    /// cancels and drops the swept flow; the caller
    /// finishes `None` into the slot.
    fn take_expired(&self, now: i64, pollable: bool) -> Option<PairingFlow> {
        let mut slot = self.lock();
        let expired = match slot.as_ref() {
            Some(PairingFlow::Recipient(flow)) => pollable && now >= flow.expires_at_ms,
            Some(PairingFlow::Inviter { expires_at_ms, .. }) => pollable && now >= *expires_at_ms,
            Some(PairingFlow::ReceiverConfirm(flow)) => now >= flow.expires_at_ms,
            Some(PairingFlow::Approver(flow)) => now >= flow.expires_at_ms,
            Some(PairingFlow::UncertainClaim(flow)) => now >= flow.expires_at_ms,
            _ => false,
        };
        if expired {
            slot.replace(PairingFlow::Busy)
        } else {
            None
        }
    }
}

/// Runs one pairing step, recovering the flow state if
/// it panics. A step marks the state `Busy` while it
/// runs and finishes the next flow into the slot before
/// returning; a panic between the two (a bug in a parser
/// or the transport, on input the server chose) would
/// otherwise leave `Busy` in the slot for the life of
/// the process, refusing every later pairing command
/// with "already in progress" and keeping the replaced
/// flow's session uncancelled. The panic is reported as
/// the step failing, and only the placeholder is
/// cleared, so the next command starts from no flow
/// instead of a stuck one.
fn guarded<T>(state: &PairingFlowState, step: impl FnOnce() -> T) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(step)) {
        Ok(outcome) => Some(outcome),
        Err(_) => {
            state.clear_busy();
            None
        }
    }
}

/// An exchange failure in words the renderer can show
/// as-is. No server text, token, or code is ever included;
/// the HTTP status is the only detail, because the flow
/// (and the user) branch on it.
fn exchange_error(error: PairingExchangeError) -> String {
    match error {
        PairingExchangeError::Unsupported => {
            "This sync server does not support key pairing.".to_owned()
        }
        PairingExchangeError::Http(409) => {
            "This pairing code was already used by another device.".to_owned()
        }
        PairingExchangeError::Http(status) => {
            format!("The sync server refused the pairing request (HTTP {status}).")
        }
        PairingExchangeError::Transport => {
            "Could not reach the sync server. Check the server URL and connection.".to_owned()
        }
        PairingExchangeError::InvalidResponse => {
            "The sync server sent an invalid pairing response.".to_owned()
        }
        PairingExchangeError::InvalidInput => "The pairing request was invalid.".to_owned(),
        PairingExchangeError::VerificationUnavailable => {
            "Pairing could not be verified: this account has no encrypted sync data yet.".to_owned()
        }
        PairingExchangeError::PrivacyKeyMismatch => {
            "The transferred privacy key does not open this account's encrypted sync data."
                .to_owned()
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Best-effort cancel of a flow a new action replaces, so
/// a replaced recipient or invite session cannot still be
/// approved (the source `releaseInvite` deletes a session
/// registered under the invite). Failure is ignored: the
/// replacement proceeds either way, and the old session
/// expires on its own. `keep_session_id` spares the invite
/// session the replacement is about to approve.
fn cancel_replaced<T: PairingTransport>(
    replaced: Option<PairingFlow>,
    keep_session_id: Option<&str>,
    make_transport: &mut impl FnMut(&str) -> T,
) {
    // Cloned, not moved out: the recipient flow wipes its
    // secrets on drop, and the invite's are wiped below
    // once the cancel target is taken from it.
    let target = match replaced {
        Some(PairingFlow::Recipient(flow)) => Some((
            flow.origin.clone(),
            flow.recipient.session_id.clone(),
            flow.recipient.recipient_token.clone(),
        )),
        Some(PairingFlow::Inviter { mut invite, .. })
            if keep_session_id != Some(invite.session_id.as_str()) =>
        {
            let target = (
                invite.origin.clone(),
                invite.session_id.clone(),
                invite.recipient_token.clone(),
            );
            wipe_string(&mut invite.pairing_secret);
            wipe_string(&mut invite.recipient_token);
            Some(target)
        }
        Some(PairingFlow::Inviter { mut invite, .. }) => {
            // The session this replacement approves: no
            // cancel, but the invite copy still dies here.
            wipe_string(&mut invite.pairing_secret);
            wipe_string(&mut invite.recipient_token);
            None
        }
        _ => None,
    };
    if let Some((origin, session_id, mut recipient_token)) = target {
        if let Some(mut client) =
            PairingClient::with_transport(&origin, None, make_transport(&origin))
        {
            let _ = client.cancel_session(&session_id, &recipient_token);
        }
        wipe_string(&mut recipient_token);
    }
}

/// The approving device's own sync credentials, as the
/// renderer passes them for `usePairingCode` with
/// `invite: false`: the account token authorizes the
/// claim and approve calls, and the privacy key, salt,
/// and username are what the sealed transfer hands to the
/// new device. Every field is optional at the command
/// boundary (the other actions do not carry them); the
/// approver arm validates all four before anything is
/// sent. `Debug` shows presence only, never a value.
#[derive(Clone, Copy, Default)]
struct ApproverInputs<'a> {
    account_token: Option<&'a str>,
    privacy_key: Option<&'a str>,
    privacy_salt: Option<&'a str>,
    username: Option<&'a str>,
}

impl std::fmt::Debug for ApproverInputs<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ApproverInputs")
            .field("account_token", &self.account_token.map(|_| "[redacted]"))
            .field("privacy_key", &self.privacy_key.map(|_| "[redacted]"))
            .field("privacy_salt", &self.privacy_salt.map(|_| "[redacted]"))
            .field("username", &self.username.map(|_| "[redacted]"))
            .finish()
    }
}

/// AES-256-GCM seal with a 96-bit IV, returning
/// ciphertext with the 16-byte tag appended, as
/// WebCrypto's `subtle.encrypt` returns it. Through the
/// `aes-gcm` crate, already in the tree through `hpke`:
/// the hand-written block cipher this replaces computed
/// its S-box per byte and multiplied GHASH bit by bit,
/// which made opening a multi-megabyte encrypted sync
/// collection (the privacy-key verification) the slowest
/// step of pairing by orders of magnitude, for no
/// constant-time guarantee the compiler owed it. The
/// crate's hardware AES/GHASH paths are the audited
/// ones; `zeroize` clears its expanded key on drop, and
/// the key copy here is wiped by the caller as before.
/// `None` only when the crate refuses the lengths, which
/// the callers' caps already keep inside its limits, so
/// a refusal fails the step instead of sealing nothing.
fn aes256_gcm_seal(
    key: &[u8; AES_256_KEY_BYTES],
    iv: &[u8; IV_BYTES],
    aad: &[u8],
    plaintext: &[u8],
) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead as _, Payload};
    use aes_gcm::{Aes256Gcm, KeyInit as _};
    let cipher = Aes256Gcm::new(key.into());
    cipher
        .encrypt(
            iv.into(),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .ok()
}

/// AES-256-GCM open of ciphertext with the tag appended,
/// as WebCrypto's `subtle.decrypt` takes it. The crate
/// verifies the tag before producing plaintext, so a
/// wrong key or a tampered payload yields nothing.
fn aes256_gcm_open(
    key: &[u8; AES_256_KEY_BYTES],
    iv: &[u8; IV_BYTES],
    aad: &[u8],
    sealed: &[u8],
) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead as _, Payload};
    use aes_gcm::{Aes256Gcm, KeyInit as _};
    if sealed.len() < 16 {
        return None;
    }
    let cipher = Aes256Gcm::new(key.into());
    cipher.decrypt(iv.into(), Payload { msg: sealed, aad }).ok()
}

/// The claim's `encrypted_device_info`, exactly the
/// source's `encryptSyncServerDeviceInfo` as the approver
/// calls it (`approvePairing` in `SyncPairing.vue`): the
/// recipient's device name with empty system fields,
/// JSON in the source's key order, padded by core to
/// 514 bytes, sealed AES-256-GCM under the privacy key
/// with the recipient device ID bound as additional
/// data, envelope `{version, iv, ciphertext}` in
/// standard base64. An invalid name, key, or device ID
/// refuses, as the source throws.
fn encrypt_device_info(
    recipient_name: &str,
    privacy_key: &str,
    recipient_device_id: &str,
    iv: &[u8; IV_BYTES],
) -> Option<String> {
    if !is_valid_device_name(recipient_name) {
        return None;
    }
    // Each copy here (the re-encoded key, the encoded
    // device info, the ciphertext beside its base64 in
    // the envelope) is wiped as soon as its last use is
    // done, on the refusal paths too: compute the next
    // step, wipe, then propagate the refusal.
    let mut key_url = standard_base64_to_base64_url(privacy_key, Some(AES_256_KEY_BYTES)).ok()?;
    let key_bytes = base64_url_to_bytes(&key_url, Some(AES_256_KEY_BYTES));
    wipe_string(&mut key_url);
    let mut key_bytes = key_bytes?;
    let key: Option<[u8; AES_256_KEY_BYTES]> = key_bytes.as_slice().try_into().ok();
    wipe(&mut key_bytes);
    let mut key = key?;
    let mut encoded_value = serde_json::json!({
        "version": SESSION_INFO_VERSION,
        "name": recipient_name,
        "platform": "",
        "architecture": "",
        "release": "",
    });
    let mut encoded = encoded_value.to_string();
    wipe_json_value(&mut encoded_value);
    let plaintext = padded_plaintext(encoded.as_bytes());
    wipe_string(&mut encoded);
    let mut plaintext = match plaintext {
        Some(plaintext) => plaintext,
        None => {
            wipe(&mut key);
            return None;
        }
    };
    let aad = match additional_data(recipient_device_id) {
        Some(aad) => aad,
        None => {
            wipe(&mut key);
            wipe(&mut plaintext);
            return None;
        }
    };
    let ciphertext = aes256_gcm_seal(&key, iv, &aad, &plaintext);
    wipe(&mut key);
    wipe(&mut plaintext);
    let mut ciphertext = ciphertext?;
    let mut envelope = serde_json::json!({
        "version": SESSION_INFO_VERSION,
        "iv": bytes_to_base64(iv),
        "ciphertext": bytes_to_base64(&ciphertext),
    });
    wipe(&mut ciphertext);
    let envelope_text = envelope.to_string();
    wipe_json_value(&mut envelope);
    Some(envelope_text)
}

/// [`encrypt_device_info`] with the IV drawn from the OS
/// source, as the source draws it from WebCrypto, so no
/// two claims send the same envelope.
fn approver_device_info(
    recipient_name: &str,
    privacy_key: &str,
    recipient_device_id: &str,
) -> Option<String> {
    let mut iv = [0u8; IV_BYTES];
    if !OsEntropy.fill(&mut iv) || is_all_zero(&iv) {
        return None;
    }
    encrypt_device_info(recipient_name, privacy_key, recipient_device_id, &iv)
}

/// Whether one encrypted sync payload (the source's
/// `decryptSyncDocument` / `decryptLegacySyncDocument`
/// envelope) opens under `privacy_key` for `context`:
/// the envelope must be a version this build reads with
/// the exact kdf/cipher the source writes, and the GCM
/// tag must verify under the context-bound additional
/// data (version 1 payloads authenticate the one unbound
/// string, as shipped). That tag is the proof the
/// transferred key is the account's key. An uncompressed
/// payload must also hold the document shape the source
/// checks (matching version, a `data` field, or a legacy
/// collection list); a gzip-compressed one is not
/// inflated here (the shell has no gzip decoder), so its
/// document shape stays the first real sync's to check,
/// exactly as a corrupt document under the right key
/// would surface there. Plaintext, key bytes, the
/// parsed envelope, and the decrypted document are
/// wiped; nothing secret reaches an error or a log.
fn verify_sync_payload(
    payload: &str,
    privacy_key: &str,
    context: &str,
    allow_legacy_document: bool,
) -> bool {
    let Ok(mut envelope) = serde_json::from_str::<serde_json::Value>(payload) else {
        return false;
    };
    let verified = verify_sync_envelope(&envelope, privacy_key, context, allow_legacy_document);
    wipe_json_value(&mut envelope);
    verified
}

fn verify_sync_envelope(
    envelope: &serde_json::Value,
    privacy_key: &str,
    context: &str,
    allow_legacy_document: bool,
) -> bool {
    let version = envelope.get("version").and_then(serde_json::Value::as_u64);
    let kdf = envelope.get("kdf");
    let cipher = envelope.get("cipher");
    let compression_ok = match envelope.get("compression") {
        None | Some(serde_json::Value::Null) => true,
        Some(compression) => {
            compression.get("name").and_then(serde_json::Value::as_str) == Some("gzip")
        }
    };
    let compressed = matches!(
        envelope.get("compression"),
        Some(value) if !value.is_null()
    );
    if !matches!(version, Some(1 | 2))
        || kdf
            .and_then(|kdf| kdf.get("name"))
            .and_then(serde_json::Value::as_str)
            != Some("PBKDF2")
        || kdf
            .and_then(|kdf| kdf.get("hash"))
            .and_then(serde_json::Value::as_str)
            != Some("SHA-256")
        || kdf
            .and_then(|kdf| kdf.get("iterations"))
            .and_then(serde_json::Value::as_u64)
            != Some(600_000)
        || cipher
            .and_then(|cipher| cipher.get("name"))
            .and_then(serde_json::Value::as_str)
            != Some("AES-GCM")
        || !compression_ok
    {
        return false;
    }
    let Some(iv) = cipher
        .and_then(|cipher| cipher.get("iv"))
        .and_then(serde_json::Value::as_str)
        .and_then(|iv| canonical_base64_to_bytes(iv, Some(IV_BYTES)).ok())
        .and_then(|iv| <[u8; IV_BYTES]>::try_from(iv.as_slice()).ok())
    else {
        return false;
    };
    let Some(mut sealed) = envelope
        .get("ciphertext")
        .and_then(serde_json::Value::as_str)
        .and_then(|ciphertext| canonical_base64_to_bytes(ciphertext, None).ok())
        .filter(|sealed| sealed.len() >= 16)
    else {
        return false;
    };
    let Ok(mut key_bytes) = canonical_base64_to_bytes(privacy_key, Some(AES_256_KEY_BYTES)) else {
        wipe(&mut sealed);
        return false;
    };
    let Ok(mut key) = <[u8; AES_256_KEY_BYTES]>::try_from(key_bytes.as_slice()) else {
        wipe(&mut sealed);
        wipe(&mut key_bytes);
        return false;
    };
    wipe(&mut key_bytes);
    let aad = if version == Some(1) {
        b"OpenTubeX encrypted sync v1".to_vec()
    } else {
        format!("OpenTubeX encrypted sync v2\n{context}").into_bytes()
    };
    let opened = aes256_gcm_open(&key, &iv, &aad, &sealed);
    wipe(&mut key);
    wipe(&mut sealed);
    let Some(mut plaintext) = opened else {
        return false;
    };
    if compressed {
        wipe(&mut plaintext);
        return true;
    }
    // Uncompressed plaintext is the JSON document padded
    // with spaces; parse it as the source does.
    let document = serde_json::from_slice::<serde_json::Value>(&plaintext);
    wipe(&mut plaintext);
    let Ok(mut document) = document else {
        return false;
    };
    // The decrypted document is the account's sync data;
    // read the verdict out, then wipe the parsed copy
    // instead of dropping it.
    let verified = if document.get("version").and_then(serde_json::Value::as_u64) != version {
        false
    } else if document.get("data").is_some() {
        true
    } else {
        allow_legacy_document
            && version == Some(1)
            && [
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "subscriptionGroups",
                "playbackSpeeds",
            ]
            .iter()
            .any(|collection| {
                document
                    .get(collection)
                    .is_some_and(serde_json::Value::is_array)
            })
    };
    wipe_json_value(&mut document);
    verified
}

/// Registers a recipient session with the sync server
/// and parks it as the active flow: the shared half of
/// redeeming an invite and of a receiver showing its
/// own code. The capability gate runs first, and the
/// create echo must be this request, unclaimed and
/// unexpired, as in the source; anything else is not
/// the session we registered and is cancelled. The
/// reply is the code to show (the QR payload) with, for
/// an invite recipient, the comparison code both
/// devices display; a receiver showing its own code
/// displays no comparison code (the source's
/// `receiveComparisonCode` stays null there), because
/// its confirm stage shows the random code inside the
/// sealed transfer instead.
fn register_recipient<T: PairingTransport>(
    state: &PairingFlowState,
    mut recipient: PairingRecipient<PairingPrivateKey>,
    origin: String,
    account_id: Option<String>,
    receiver_qr: bool,
    make_transport: &mut impl FnMut(&str) -> T,
) -> Result<serde_json::Value, String> {
    // A failure before `begin` drops the just-minted
    // recipient (and the request and code built from it)
    // here; wipe their secrets instead of dropping the
    // copies, as the busy refusal below does.
    let mut request = match create_pairing_request(&recipient, &origin) {
        Some(request) => request,
        None => {
            wipe_recipient(&mut recipient);
            return Err(INVALID_PAIRING_CODE_MESSAGE.to_owned());
        }
    };
    let mut qr_code = match create_pairing_qr_payload(&request) {
        Some(qr_code) => qr_code,
        None => {
            wipe_recipient(&mut recipient);
            wipe_request(&mut request);
            return Err(INVALID_PAIRING_CODE_MESSAGE.to_owned());
        }
    };
    let mut comparison_code = match pairing_comparison_code(&request) {
        Some(comparison_code) => comparison_code,
        None => {
            wipe_recipient(&mut recipient);
            wipe_request(&mut request);
            wipe_string(&mut qr_code);
            return Err(INVALID_PAIRING_CODE_MESSAGE.to_owned());
        }
    };
    // A busy refusal drops the just-minted recipient,
    // request, and codes here; wipe their secrets
    // instead of dropping the copies.
    let replaced = match state.begin() {
        Ok(replaced) => replaced,
        Err(error) => {
            wipe_recipient(&mut recipient);
            wipe_request(&mut request);
            wipe_string(&mut qr_code);
            wipe_string(&mut comparison_code);
            return Err(error);
        }
    };
    cancel_replaced(replaced, None, make_transport);
    let registered = (|| {
        let mut client = PairingClient::with_transport(&origin, None, make_transport(&origin))
            .ok_or_else(|| INVALID_PAIRING_CODE_MESSAGE.to_owned())?;
        client.supports_pairing().map_err(exchange_error)?;
        let session = client.create_session(&recipient).map_err(exchange_error)?;
        if !session.matches_unclaimed_request(&request, false, now_ms()) {
            let _ = client.cancel_session(&recipient.session_id, &recipient.recipient_token);
            return Err("The sync server sent an invalid pairing response.".to_owned());
        }
        Ok(session.expires_at_ms)
    })();
    let expires_at_ms = match registered {
        Ok(expires_at_ms) => expires_at_ms,
        Err(error) => {
            // A registration failure after `begin` drops
            // the minted recipient, request, and codes
            // here; wipe their secrets instead of dropping
            // the copies, as the busy refusal above does.
            wipe_recipient(&mut recipient);
            wipe_request(&mut request);
            wipe_string(&mut qr_code);
            wipe_string(&mut comparison_code);
            state.finish(None);
            return Err(error);
        }
    };
    state.finish(Some(PairingFlow::Recipient(Box::new(RecipientFlow {
        origin,
        expires_at_ms,
        account_id,
        receiver_qr,
        recipient,
        request,
        comparison_code: comparison_code.clone(),
    }))));
    // The reply clones both codes; wipe the originals
    // instead of dropping those copies (the flow holds
    // its own comparison code, and a receiver showing
    // its own code never shows the comparison one).
    let reply = if receiver_qr {
        serde_json::json!({
            "state": "created",
            "code": qr_code,
            "comparisonCode": null,
        })
    } else {
        serde_json::json!({
            "state": "created",
            "code": qr_code,
            "comparisonCode": comparison_code,
        })
    };
    wipe_string(&mut qr_code);
    wipe_string(&mut comparison_code);
    Ok(reply)
}

/// The `pairing_action` command body, generic over the
/// transport so tests drive it against a fake. Validation
/// runs before the active flow is touched, so a rejected
/// action never destroys a waiting session; once a valid
/// action starts, it replaces the old flow even if the
/// server then refuses it. The one exception is a held
/// approver claim or receiver confirm already past its
/// session expiry: it is swept (dropped and wiped) at
/// entry whatever the action, so its secrets are not
/// held until a retry or confirm happens to arrive, and
/// a confirm, cancel, or retry naming it reports the
/// expiry instead of acting on the stale flow.
#[allow(clippy::too_many_arguments)]
fn pairing_action_with<T: PairingTransport>(
    state: &PairingFlowState,
    action: &str,
    device_name: &str,
    code: Option<&str>,
    origin: Option<&str>,
    invite: Option<bool>,
    account_id: Option<&str>,
    device_id: Option<&str>,
    approver: ApproverInputs<'_>,
    mut make_transport: impl FnMut(&str) -> T,
) -> Result<serde_json::Value, String> {
    // Sweep a held claim/confirm past its expiry before
    // anything else; dropping it wipes its secrets. What
    // remains is only what the replies below need: which
    // kind it was, its origin, and, for a claim, the
    // session a retry of the same code must not re-claim.
    enum SweptExpired {
        ReceiverConfirm { origin: String },
        Approver { origin: String, session_id: String },
    }
    let swept = state.take_expired(now_ms(), false).map(|flow| match flow {
        PairingFlow::ReceiverConfirm(flow) => SweptExpired::ReceiverConfirm {
            origin: flow.origin.clone(),
        },
        PairingFlow::Approver(flow) => SweptExpired::Approver {
            origin: flow.bound.request.origin.clone(),
            session_id: flow.bound.request.session_id.clone(),
        },
        PairingFlow::UncertainClaim(flow) => SweptExpired::Approver {
            origin: flow.request.origin.clone(),
            session_id: flow.request.session_id.clone(),
        },
        _ => unreachable!("action sweep only takes held flows"),
    });
    if swept.is_some() {
        state.finish(None);
    }
    if let Some(swept) = &swept {
        let swept_origin = match swept {
            SweptExpired::ReceiverConfirm { origin } | SweptExpired::Approver { origin, .. } => {
                origin
            }
        };
        match action {
            "confirmReceiverPairing" => {
                return Err(match swept {
                    SweptExpired::ReceiverConfirm { .. } => {
                        "This pairing code expired before it was confirmed. Start pairing again."
                            .to_owned()
                    }
                    SweptExpired::Approver { .. } => PAIRING_EXPIRED.to_owned(),
                });
            }
            "cancelReceiverPairing"
                if origin
                    .map(str::trim)
                    .filter(|origin| !origin.is_empty())
                    .is_none_or(|origin| origin == swept_origin) =>
            {
                return Ok(serde_json::json!({
                    "state": "cancelled",
                    "origin": swept_origin,
                }));
            }
            "cancelReceiverPairing" => return Err(PAIRING_EXPIRED.to_owned()),
            _ => {}
        }
    }
    let swept_approver_session = match &swept {
        Some(SweptExpired::Approver { session_id, .. }) => Some(session_id.clone()),
        _ => None,
    };
    match action {
        "createPairingCode" => {
            // The renderer passes the settings sync server
            // URL and the signed-in account id; without both,
            // valid and normalized, there is no account to
            // invite into and nothing is minted.
            let minted = origin
                .map(str::trim)
                .filter(|origin| !origin.is_empty())
                .zip(account_id.map(str::trim).filter(|id| !id.is_empty()))
                .and_then(|(origin, account_id)| create_invite(origin, account_id));
            let Some((mut invite, mut code)) = minted else {
                return Err(
                    "Pairing needs a sync account: set the sync server URL and sign in first."
                        .to_owned(),
                );
            };
            // A busy refusal drops the just-minted invite
            // and its code here; wipe both instead of
            // dropping the copies.
            let replaced = match state.begin() {
                Ok(replaced) => replaced,
                Err(error) => {
                    wipe_invite(&mut invite);
                    wipe_string(&mut code);
                    return Err(error);
                }
            };
            cancel_replaced(replaced, None, &mut make_transport);
            state.finish(Some(PairingFlow::Inviter {
                invite,
                expires_at_ms: now_ms() + INVITE_TTL_MS as i64,
            }));
            // The reply carries its own copy of the code
            // for the renderer to show; wipe the original
            // instead of dropping it.
            let reply = serde_json::json!({
                "state": "created",
                "code": code,
                "comparisonCode": null,
            });
            wipe_string(&mut code);
            Ok(reply)
        }
        "createReceiverPairingCode" => {
            // This device is being added: it registers its
            // own recipient session at the sync server the
            // user named and shows the QR code a connected
            // device scans (the source's `startReceiving`
            // without an invite). No account is known yet,
            // and no approver secret may ride along; the
            // origin must already be a normalized HTTPS
            // pairing origin, as everywhere in this shell.
            let origin = origin
                .map(str::trim)
                .filter(|origin| is_normalized_pairing_origin(origin))
                .ok_or_else(|| {
                    "Pairing needs a sync server URL: set an https sync server URL first."
                        .to_owned()
                })?;
            let mut hpke = ShellHpke;
            let recipient = create_pairing_recipient(
                &mut hpke,
                &mut OsEntropy,
                device_name.trim(),
                device_id,
                None,
            )
            .ok_or_else(|| "A device name is required to pair this device.".to_owned())?;
            register_recipient(
                state,
                recipient,
                origin.to_owned(),
                None,
                true,
                &mut make_transport,
            )
        }
        "confirmReceiverPairing" | "cancelReceiverPairing" => {
            // The receiver-QR confirm stage: confirm hands
            // the verified transfer over, cancel drops it
            // (wiped) or cancels a still-waiting receiver
            // or invite session with the server,
            // best-effort (the source `closeReceiver` /
            // `releaseInvite`: a cancelled invite's
            // registered session is deleted so it cannot
            // be approved later). A flow that is neither,
            // or a cancel naming another origin, is
            // restored untouched, so a stray confirm or
            // cancel cannot destroy a waiting flow.
            let replaced = state.begin()?;
            match replaced {
                Some(PairingFlow::ReceiverConfirm(flow))
                    if origin
                        .map(str::trim)
                        .filter(|origin| !origin.is_empty())
                        .is_none_or(|origin| origin == flow.origin) =>
                {
                    if action == "confirmReceiverPairing" && now_ms() >= flow.expires_at_ms {
                        // Past the session's expiry the held
                        // transfer is stale: drop it (wiped)
                        // rather than hand it over, so the
                        // user pairs again under a fresh
                        // approval they are present for.
                        state.finish(None);
                        Err(
                            "This pairing code expired before it was confirmed. Start pairing again."
                                .to_owned(),
                        )
                    } else if action == "confirmReceiverPairing" {
                        let value = paired_reply(
                            &flow.origin,
                            &flow.recipient_device_id,
                            &flow.recipient_device_name,
                            &flow.transfer,
                        );
                        state.finish(None);
                        Ok(value)
                    } else {
                        state.finish(None);
                        Ok(serde_json::json!({
                            "state": "cancelled",
                            "origin": flow.origin,
                        }))
                    }
                }
                Some(PairingFlow::Recipient(flow))
                    if action == "cancelReceiverPairing"
                        && origin
                            .map(str::trim)
                            .filter(|origin| !origin.is_empty())
                            .is_none_or(|origin| origin == flow.origin) =>
                {
                    let origin = flow.origin.clone();
                    cancel_replaced(
                        Some(PairingFlow::Recipient(flow)),
                        None,
                        &mut make_transport,
                    );
                    state.finish(None);
                    Ok(serde_json::json!({
                        "state": "cancelled",
                        "origin": origin,
                    }))
                }
                Some(PairingFlow::Inviter {
                    invite,
                    expires_at_ms,
                }) if action == "cancelReceiverPairing"
                    && origin
                        .map(str::trim)
                        .filter(|origin| !origin.is_empty())
                        .is_none_or(|origin| origin == invite.origin) =>
                {
                    let origin = invite.origin.clone();
                    cancel_replaced(
                        Some(PairingFlow::Inviter {
                            invite,
                            expires_at_ms,
                        }),
                        None,
                        &mut make_transport,
                    );
                    state.finish(None);
                    Ok(serde_json::json!({
                        "state": "cancelled",
                        "origin": origin,
                    }))
                }
                Some(PairingFlow::Approver(flow))
                    if action == "cancelReceiverPairing"
                        && origin
                            .map(str::trim)
                            .filter(|origin| !origin.is_empty())
                            .is_none_or(|origin| origin == flow.bound.request.origin) =>
                {
                    // A kept claim can be dropped on cancel
                    // (the source clears `pairingApproval`
                    // when the prompt closes); there is no
                    // recipient token here to delete the
                    // claimed session with, so it expires on
                    // the server unapproved. Without this a
                    // claim whose account changed could
                    // never be cleared except by starting an
                    // unrelated flow.
                    let origin = flow.bound.request.origin.clone();
                    drop(flow);
                    state.finish(None);
                    Ok(serde_json::json!({
                        "state": "cancelled",
                        "origin": origin,
                    }))
                }
                Some(PairingFlow::UncertainClaim(flow))
                    if action == "cancelReceiverPairing"
                        && origin
                            .map(str::trim)
                            .filter(|origin| !origin.is_empty())
                            .is_none_or(|origin| origin == flow.request.origin) =>
                {
                    // An uncertain claim drops on cancel
                    // like a kept claim: no recipient token
                    // here deletes the possibly claimed
                    // session, so it expires on the server
                    // unapproved, and the same code claims
                    // afresh afterwards.
                    let origin = flow.request.origin.clone();
                    drop(flow);
                    state.finish(None);
                    Ok(serde_json::json!({
                        "state": "cancelled",
                        "origin": origin,
                    }))
                }
                other => {
                    state.finish(other);
                    Err("No pairing code is waiting for confirmation.".to_owned())
                }
            }
        }
        "usePairingCode" if invite == Some(true) => {
            let mut invite = code
                .and_then(|code| parse_pairing_invite_payload(code.trim()))
                .ok_or_else(|| INVALID_PAIRING_CODE_MESSAGE.to_owned())?;
            // The invite carries the origin and account;
            // the renderer's origin argument is not trusted
            // over it.
            let mut hpke = ShellHpke;
            let recipient = create_pairing_recipient(
                &mut hpke,
                &mut OsEntropy,
                device_name.trim(),
                device_id,
                Some(&invite),
            );
            // The recipient carries the invite's secret
            // and token from here; wipe this copy whatever
            // happens next, a busy refusal in
            // `register_recipient` included.
            let origin = std::mem::take(&mut invite.origin);
            let account_id = std::mem::take(&mut invite.account_id);
            wipe_invite(&mut invite);
            let recipient = recipient
                .ok_or_else(|| "A device name is required to pair this device.".to_owned())?;
            register_recipient(
                state,
                recipient,
                origin,
                Some(account_id),
                false,
                &mut make_transport,
            )
        }
        "usePairingCode" => {
            // Approving a scanned QR request, as the source
            // `approvePairing` runs it: parse the code, check
            // it names this device's sync server, claim the
            // session with the account token, bind the
            // request to the claimed account, seal the
            // privacy transfer under the verification code
            // (comparison for an invite session, fresh
            // random for a scanned code), and approve.
            // Every input is validated before
            // the active flow is touched or anything is sent,
            // so a refused approval destroys nothing.
            let mut request = code
                .and_then(|code| parse_pairing_qr_payload(code.trim()))
                .ok_or_else(|| INVALID_PAIRING_CODE_MESSAGE.to_owned())?;
            // A validation refusal before `begin` drops
            // the parsed request here; wipe its pairing
            // secret (and the codes drawn from it) instead
            // of dropping the copies, as the busy refusal
            // below does.
            // The renderer must name this device's sync
            // server, and it must be the code's origin: the
            // claim sends the account token to
            // `request.origin` and the sealed transfer
            // carries the privacy key, so an absent origin
            // must not let a scanned code choose the server
            // those secrets go to.
            if origin
                .map(str::trim)
                .filter(|origin| !origin.is_empty())
                .is_none_or(|origin| origin != request.origin)
            {
                wipe_request(&mut request);
                return Err("This pairing code is for a different sync server.".to_owned());
            }
            // A retry of the code whose kept claim was
            // just swept past its expiry sends nothing:
            // the session is dead, and claiming it again
            // would only be refused. A different code is
            // a fresh approval and proceeds.
            if swept_approver_session.as_deref() == Some(request.session_id.as_str()) {
                wipe_request(&mut request);
                return Err(PAIRING_EXPIRED.to_owned());
            }
            // Encoded lengths first: the core validators
            // decode the whole string before checking its
            // decoded length, so an oversized renderer
            // string must refuse here instead of making
            // the shell allocate its decode and re-encode.
            let approving_device_id = match device_id.map(str::trim).filter(|id| {
                id.len() == (DEVICE_ID_BYTES * 8).div_ceil(6)
                    && is_canonical_base64_url(id, DEVICE_ID_BYTES)
            }) {
                Some(id) => id,
                None => {
                    wipe_request(&mut request);
                    return Err(
                        "Approving a pairing code needs this device's sync device ID.".to_owned(),
                    );
                }
            };
            // The four approver inputs, each in the shape
            // the source validates: a session token, the
            // privacy key and salt as standard base64 of
            // their exact lengths, and a trimmed username.
            let account_token = approver
                .account_token
                .map(str::trim)
                .filter(|token| is_valid_token(token));
            let privacy_key = approver.privacy_key.map(str::trim).filter(|key| {
                key.len() == AES_256_KEY_BYTES.div_ceil(3) * 4
                    && standard_base64_to_base64_url(key, Some(AES_256_KEY_BYTES)).is_ok()
            });
            let privacy_salt = approver.privacy_salt.map(str::trim).filter(|salt| {
                salt.len() == PRIVACY_SALT_BYTES.div_ceil(3) * 4
                    && standard_base64_to_base64_url(salt, Some(PRIVACY_SALT_BYTES)).is_ok()
            });
            let username = approver
                .username
                .map(str::trim)
                .filter(|username| is_valid_username(username));
            let (Some(account_token), Some(privacy_key), Some(privacy_salt), Some(username)) =
                (account_token, privacy_key, privacy_salt, username)
            else {
                wipe_request(&mut request);
                return Err(PAIRING_UNAVAILABLE.to_owned());
            };
            let mut comparison_code = match pairing_comparison_code(&request) {
                Some(comparison_code) => comparison_code,
                None => {
                    wipe_request(&mut request);
                    return Err(INVALID_PAIRING_CODE_MESSAGE.to_owned());
                }
            };
            let mut encrypted_device_info = match approver_device_info(
                &request.recipient_device_name,
                privacy_key,
                &request.recipient_device_id,
            ) {
                Some(encrypted_device_info) => encrypted_device_info,
                None => {
                    wipe_request(&mut request);
                    wipe_string(&mut comparison_code);
                    return Err("The pairing approval could not be prepared.".to_owned());
                }
            };

            // The code sealed into the transfer, as in the
            // source: the comparison code only when this
            // device's invite registered the session (both
            // devices already showed it), otherwise a fresh
            // random code, because the comparison code is
            // derivable from the scanned QR payload itself
            // and whoever saw it could predict the receiver
            // confirm stage. Drawn before the flow is
            // touched, so an entropy failure refuses
            // without destroying a waiting session; a retry
            // keeps the code its kept claim already chose.
            let mut random_code = match random_pairing_verification_code(&mut OsEntropy) {
                Some(random_code) => random_code,
                None => {
                    wipe_request(&mut request);
                    wipe_string(&mut comparison_code);
                    wipe_string(&mut encrypted_device_info);
                    return Err("The pairing approval could not be prepared.".to_owned());
                }
            };

            // A retry of the same code after a failed seal
            // or approve reuses the kept claim, as in the
            // source: the session is already claimed, so
            // claiming again would be refused and the other
            // device would wait on a session nobody can
            // approve. Anything else replaces the old flow.
            // A busy refusal drops the parsed request and
            // the codes drawn for it here; wipe them
            // instead of dropping the copies.
            let replaced = match state.begin() {
                Ok(replaced) => replaced,
                Err(error) => {
                    wipe_request(&mut request);
                    wipe_string(&mut comparison_code);
                    wipe_string(&mut random_code);
                    wipe_string(&mut encrypted_device_info);
                    return Err(error);
                }
            };
            let (mut approval, invite_account_id, had_uncertain) = match replaced {
                Some(PairingFlow::Approver(flow))
                    if flow.bound.request == request
                        && flow.approving_device_id == approving_device_id =>
                {
                    // The kept claim is only reusable by the
                    // account that claimed it. Past the
                    // session's expiry it is dead: drop it
                    // (and its secrets) instead of sending
                    // an approve the server can only refuse.
                    // The parsed request and the codes drawn
                    // for this retry die here too; wipe them
                    // instead of dropping the copies.
                    if now_ms() >= flow.expires_at_ms {
                        wipe_request(&mut request);
                        wipe_string(&mut comparison_code);
                        wipe_string(&mut random_code);
                        wipe_string(&mut encrypted_device_info);
                        state.finish(None);
                        return Err(PAIRING_EXPIRED.to_owned());
                    }
                    // A retry naming another account, or
                    // carrying another username, privacy
                    // key, or salt, is a different signed-in
                    // account than the one that claimed:
                    // approving would pair the new device
                    // into the claimed account under the
                    // other account's token, or seal the
                    // other account's key beside the claimed
                    // account's fresh token. Refuse without
                    // sending, and keep the claim so signing
                    // back in can still retry it (or cancel
                    // drops it).
                    if account_id
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                        .is_some_and(|id| id != flow.bound.account_id)
                        || flow.username != username
                        || flow.privacy_key != privacy_key
                        || flow.privacy_salt != privacy_salt
                    {
                        wipe_request(&mut request);
                        wipe_string(&mut comparison_code);
                        wipe_string(&mut random_code);
                        wipe_string(&mut encrypted_device_info);
                        state.finish(Some(PairingFlow::Approver(flow)));
                        return Err(
                            "The signed-in sync account changed since this pairing was claimed. Sign back in to retry, or cancel pairing."
                                .to_owned(),
                        );
                    }
                    (Some(flow), None, false)
                }
                Some(PairingFlow::UncertainClaim(flow))
                    if flow.request == request
                        && flow.approving_device_id == approving_device_id =>
                {
                    // A retry of the code whose claim
                    // answer was lost tries the claim once
                    // more below: it recovers if the claim
                    // never landed, and a 409 then proves
                    // this device's own claim stuck. Past
                    // the marker deadline it is swept like
                    // a kept claim, and a retry under
                    // another account sends nothing, so the
                    // lost claim is never attributed to (or
                    // re-claimed for) the wrong account;
                    // the marker survives for the account
                    // that sent it, or cancel drops it.
                    if now_ms() >= flow.expires_at_ms {
                        wipe_request(&mut request);
                        wipe_string(&mut comparison_code);
                        wipe_string(&mut random_code);
                        wipe_string(&mut encrypted_device_info);
                        state.finish(None);
                        return Err(PAIRING_EXPIRED.to_owned());
                    }
                    if account_id
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                        .is_some_and(|id| flow.account_id.as_deref().is_some_and(|held| held != id))
                        || flow.username != username
                    {
                        wipe_request(&mut request);
                        wipe_string(&mut comparison_code);
                        wipe_string(&mut random_code);
                        wipe_string(&mut encrypted_device_info);
                        state.finish(Some(PairingFlow::UncertainClaim(flow)));
                        return Err(
                            "The signed-in sync account changed since this pairing was claimed. Sign back in to retry, or cancel pairing."
                                .to_owned(),
                        );
                    }
                    (None, flow.invite_account_id.clone(), true)
                }
                other => {
                    // Approving the session this device's own
                    // invite registered keeps that session and
                    // seals the comparison code, but only when
                    // the request is that invite's: same
                    // origin, session, and pairing secret, for
                    // the invite's account. A scanned code that
                    // merely reuses the session id (learned
                    // from the invite code itself) is a scanned
                    // code like any other: the invite session
                    // is cancelled as replaced, and the sealed
                    // code is the fresh random one, not the
                    // comparison code derivable from the QR
                    // payload.
                    let invite_account_id = match &other {
                        Some(PairingFlow::Inviter { invite, .. })
                            if invite.origin == request.origin
                                && invite.session_id == request.session_id
                                && invite.pairing_secret == request.pairing_secret
                                && account_id
                                    .map(str::trim)
                                    .filter(|id| !id.is_empty())
                                    .is_none_or(|id| id == invite.account_id) =>
                        {
                            Some(invite.account_id.clone())
                        }
                        _ => None,
                    };
                    cancel_replaced(
                        other,
                        invite_account_id
                            .as_ref()
                            .map(|_| request.session_id.as_str()),
                        &mut make_transport,
                    );
                    (None, invite_account_id, false)
                }
            };
            // Set when the claim answer is lost or unusable
            // but the claim may have landed, so the finish
            // below keeps the uncertain claim for a retry
            // of the same code instead of dropping it.
            let mut uncertain: Option<Box<UncertainClaimFlow>> = None;
            let approved = (|| {
                let mut client = PairingClient::with_transport(
                    &request.origin,
                    Some(account_token),
                    make_transport(&request.origin),
                )
                .ok_or_else(|| INVALID_PAIRING_CODE_MESSAGE.to_owned())?;
                if approval.is_none() {
                    let named_account_id = account_id.map(str::trim).filter(|id| !id.is_empty());
                    let mut claim = match client.claim_session(&request, &encrypted_device_info) {
                        Ok(claim) => claim,
                        // The retry of an uncertain claim
                        // refused as already claimed: the
                        // claim that stuck is this device's
                        // own, its fresh token lost, so say
                        // so instead of blaming another
                        // device, and keep the marker so a
                        // further retry reports the same.
                        Err(PairingExchangeError::Http(409)) if had_uncertain => {
                            uncertain = Some(uncertain_claim(
                                &request,
                                approving_device_id,
                                named_account_id,
                                username,
                                invite_account_id.as_deref(),
                                now_ms() + INVITE_TTL_MS as i64,
                            ));
                            return Err(CLAIM_ORPHANED.to_owned());
                        }
                        // A lost or unreadable answer may
                        // already have claimed the session:
                        // keep the uncertain claim so the
                        // same code can retry the claim,
                        // instead of dropping it and letting
                        // that retry's 409 blame another
                        // device for this device's claim.
                        Err(error) if may_have_applied(error) => {
                            uncertain = Some(uncertain_claim(
                                &request,
                                approving_device_id,
                                named_account_id,
                                username,
                                invite_account_id.as_deref(),
                                now_ms() + INVITE_TTL_MS as i64,
                            ));
                            return Err(CLAIM_OUTCOME_UNKNOWN.to_owned());
                        }
                        Err(error) => return Err(exchange_error(error)),
                    };
                    // The claim must be this request, claimed
                    // for the account the renderer is signed in
                    // to (when it named one), unapproved, and
                    // unexpired, as in the source; anything else
                    // is not the session the user confirmed, and
                    // nothing is sealed or approved for it. The
                    // claim itself already landed, though, so
                    // each refusal keeps the uncertain claim:
                    // retrying the same code then reports the
                    // orphaned claim honestly instead of
                    // claiming a claimed session afresh.
                    let claimed_account_id = match claim.session.account_id.clone() {
                        Some(account_id) => account_id,
                        None => {
                            uncertain = Some(uncertain_claim(
                                &request,
                                approving_device_id,
                                named_account_id,
                                username,
                                invite_account_id.as_deref(),
                                claim.session.expires_at_ms,
                            ));
                            return Err(
                                "The pairing request changed on the sync server.".to_owned()
                            );
                        }
                    };
                    if named_account_id.is_some_and(|id| id != claimed_account_id) {
                        uncertain = Some(uncertain_claim(
                            &request,
                            approving_device_id,
                            named_account_id,
                            username,
                            invite_account_id.as_deref(),
                            claim.session.expires_at_ms,
                        ));
                        return Err("The pairing request changed on the sync server.".to_owned());
                    }
                    // An invite approval binds to the invite's
                    // account even when the renderer named no
                    // account: the recipient redeemed an invite
                    // into that account, so a claim under any
                    // other account (the approver signed in
                    // elsewhere since minting it) seals nothing.
                    if invite_account_id
                        .as_deref()
                        .is_some_and(|id| id != claimed_account_id)
                    {
                        uncertain = Some(uncertain_claim(
                            &request,
                            approving_device_id,
                            named_account_id,
                            username,
                            invite_account_id.as_deref(),
                            claim.session.expires_at_ms,
                        ));
                        return Err("The pairing request changed on the sync server.".to_owned());
                    }
                    if claim.session.expires_at_ms <= now_ms() {
                        return Err(PAIRING_EXPIRED.to_owned());
                    }
                    let bound = match bind_pairing_request_to_account(
                        request.clone(),
                        claimed_account_id,
                    ) {
                        Some(bound) => bound,
                        None => {
                            uncertain = Some(uncertain_claim(
                                &request,
                                approving_device_id,
                                named_account_id,
                                username,
                                invite_account_id.as_deref(),
                                claim.session.expires_at_ms,
                            ));
                            return Err(INVALID_PAIRING_CODE_MESSAGE.to_owned());
                        }
                    };
                    if !claim.session.matches_bound_request(&bound, false, now_ms()) {
                        uncertain = Some(uncertain_claim(
                            &request,
                            approving_device_id,
                            named_account_id,
                            username,
                            invite_account_id.as_deref(),
                            claim.session.expires_at_ms,
                        ));
                        return Err("The pairing request changed on the sync server.".to_owned());
                    }
                    approval = Some(Box::new(ApproverFlow {
                        bound,
                        approving_device_id: approving_device_id.to_owned(),
                        verification_code: if invite_account_id.is_some() {
                            comparison_code.clone()
                        } else {
                            random_code.clone()
                        },
                        token: std::mem::take(&mut claim.jwt),
                        username: username.to_owned(),
                        privacy_key: privacy_key.to_owned(),
                        privacy_salt: privacy_salt.to_owned(),
                        expires_at_ms: claim.session.expires_at_ms,
                        encrypted_payload: None,
                        approve_uncertain: false,
                    }));
                }
                let flow = approval.as_mut().expect("claimed or kept above");
                if flow.encrypted_payload.is_none() {
                    // The transfer carries the claim's fresh
                    // token for the new device, as in the
                    // source, never this device's account token.
                    let mut transfer = PairingPrivacyTransfer {
                        username: username.to_owned(),
                        token: flow.token.clone(),
                        key: privacy_key.to_owned(),
                        salt: privacy_salt.to_owned(),
                        version: PRIVACY_FORMAT_VERSION,
                        verification_code: flow.verification_code.clone(),
                    };
                    let sealed = encrypt_pairing_key(
                        &mut ShellHpke,
                        &mut OsEntropy,
                        &flow.bound,
                        approving_device_id,
                        &transfer,
                    );
                    wipe_transfer(&mut transfer);
                    flow.encrypted_payload = Some(sealed.map_err(|error| {
                        error.message().map(str::to_owned).unwrap_or_else(|| {
                            "The pairing approval could not be sealed.".to_owned()
                        })
                    })?);
                }
                let approved = {
                    let encrypted_payload =
                        flow.encrypted_payload.as_deref().expect("sealed above");
                    client.approve_session(
                        &request.session_id,
                        approving_device_id,
                        encrypted_payload,
                    )
                };
                if let Err(error) = approved {
                    // A lost or unreadable approve answer
                    // (including a 2xx shape this endpoint
                    // does not give) may already have
                    // landed, so the kept claim remembers
                    // it: a retry refused as already used
                    // then reports possibly approved
                    // instead of another device's pairing.
                    // The claim is kept either way, as
                    // before, so the retry re-sends the
                    // same sealed payload.
                    let uncertain_before = flow.approve_uncertain;
                    if may_have_applied(error) {
                        flow.approve_uncertain = true;
                    }
                    return Err(
                        if uncertain_before && error == PairingExchangeError::Http(409) {
                            APPROVE_OUTCOME_UNKNOWN.to_owned()
                        } else {
                            exchange_error(error)
                        },
                    );
                }
                Ok(flow.verification_code.clone())
            })();
            // Success clears the claim; a failure after the
            // claim keeps it so the same code can retry
            // without claiming again, and a lost or
            // unusable claim answer keeps the uncertain
            // claim so the same code can retry the claim,
            // unless the session expired while the
            // seal/approve ran: a kept claim past its
            // expiry would hold the fresh token and
            // privacy key for a retry that can only fail,
            // so it drops (wiped) here instead.
            state.finish(match approved {
                Ok(_) => None,
                Err(_) => approval
                    .filter(|flow| now_ms() < flow.expires_at_ms)
                    .map(PairingFlow::Approver)
                    .or_else(|| {
                        uncertain
                            .filter(|flow| now_ms() < flow.expires_at_ms)
                            .map(PairingFlow::UncertainClaim)
                    }),
            });
            // The parsed request and the codes drawn for
            // this attempt die at the end of the arm,
            // success or failure (a kept claim holds its
            // own copies); wipe them instead of dropping
            // the copies. The reply clones the verification
            // code, so its original is wiped too.
            let outcome = match approved {
                Ok(mut verification_code) => {
                    let reply = serde_json::json!({
                        "state": "approved",
                        "comparisonCode": verification_code,
                    });
                    wipe_string(&mut verification_code);
                    Ok(reply)
                }
                Err(error) => Err(error),
            };
            wipe_request(&mut request);
            wipe_string(&mut comparison_code);
            wipe_string(&mut random_code);
            wipe_string(&mut encrypted_device_info);
            outcome
        }
        _ => Err("unknown pairing action".to_owned()),
    }
}

/// The `pairing_status` command body, generic over the
/// transport so tests drive it against a fake. A waiting
/// poll, or one that fails transiently before the session
/// is consumed, restores the flow for the next poll, but
/// only until the session's expiry: a flow already past
/// it (recipient, invite, held approver or uncertain
/// claim, or held receiver confirm alike) is swept
/// before any poll,
/// cancelled with the server best-effort where it has a
/// recipient token, dropped and wiped, and reported as
/// expired instead of waiting, and a poll that crosses
/// the expiry while it runs restores and holds nothing.
/// A completed pairing, a session that no longer matches
/// the invite or the recipient flow, and any failure
/// after a successful consume clear it, because the
/// spent or changed session must not be consumed under
/// a swapped payload or approval.
fn pairing_status_with<T: PairingTransport>(
    state: &PairingFlowState,
    make_transport: impl FnMut(&str) -> T,
) -> Result<serde_json::Value, String> {
    pairing_status_at(state, now_ms(), make_transport)
}

fn pairing_status_at<T: PairingTransport>(
    state: &PairingFlowState,
    now: i64,
    mut make_transport: impl FnMut(&str) -> T,
) -> Result<serde_json::Value, String> {
    // Expiry first, for every variant: an expired flow
    // is not polled, restored, or held, and the renderer
    // is told it expired instead of waiting forever or
    // hearing that no session is waiting while a held
    // claim/confirm's secrets sit past their deadline.
    if let Some(flow) = state.take_expired(now, true) {
        cancel_replaced(Some(flow), None, &mut make_transport);
        state.finish(None);
        return Err(PAIRING_EXPIRED.to_owned());
    }
    let mut flow = match state.take_pollable()? {
        PairingFlow::Recipient(flow) => flow,
        PairingFlow::Inviter {
            invite,
            expires_at_ms,
        } => return inviter_poll(state, invite, expires_at_ms, now, &mut make_transport),
        _ => unreachable!("take_pollable only returns recipient or inviter"),
    };
    let origin = flow.origin.clone();
    // Set once the server answers the consume, usable
    // transfer or not: from there every failure is
    // terminal for this flow
    // (the source releases the receiver on any poll error),
    // so a later poll cannot consume the spent session
    // again and pair under a payload swapped in after the
    // first one failed to open or verify.
    let mut consumed = false;
    // Set when the session record itself no longer matches
    // this flow (claimed by another account, changed, or
    // approved with no claiming account): that refusal is
    // terminal too, as the source releases the receiver on
    // it and the inviter poll cancels and clears on its
    // changed session. Restoring the flow would keep the
    // private key and recipient token alive past the
    // refusal the user was shown, and a record swapped
    // back to a matching approval could then complete the
    // pairing on a later poll without a fresh user action.
    // A transport or status failure sets neither flag: it
    // may never have reached the server, so the flow waits
    // for the next poll.
    let mut changed = false;
    let outcome = (|| {
        let mut client =
            PairingClient::with_transport(&flow.origin, None, make_transport(&flow.origin))
                .ok_or_else(|| INVALID_PAIRING_CODE_MESSAGE.to_owned())?;
        let session = client
            .get_session(&flow.recipient.session_id, &flow.recipient.recipient_token)
            .map_err(exchange_error)?;
        // Only the inviting account may claim an invite
        // session, as in the source poll; a receiver-QR
        // session names no account until a connected
        // device claims it, and that claim binds the
        // request. Unclaimed is the waiting shape.
        if let (Some(claimed), Some(expected)) =
            (session.account_id.as_deref(), flow.account_id.as_deref())
        {
            if claimed != expected {
                changed = true;
                return Err("The pairing request changed on the sync server.".to_owned());
            }
        }
        let bound_account = session
            .account_id
            .clone()
            .or_else(|| flow.account_id.clone());
        let matches = match &bound_account {
            _ if session.account_id.is_none() => {
                session.matches_unclaimed_request(&flow.request, session.approved, now)
            }
            Some(account_id) => {
                bind_pairing_request_to_account(flow.request.clone(), account_id.clone())
                    .is_some_and(|bound| {
                        session.matches_bound_request(&bound, session.approved, now)
                    })
            }
            None => false,
        };
        if !matches {
            changed = true;
            // A record whose own expiry has passed (the
            // server shortened it past the stored
            // deadline) is expired, not merely changed;
            // either way it is terminal and cancelled.
            return Err(if session.expires_at_ms <= now {
                PAIRING_EXPIRED.to_owned()
            } else {
                "The pairing request changed on the sync server.".to_owned()
            });
        }
        // The matched record's expiry is the deadline
        // the restore/hold decisions below enforce.
        flow.expires_at_ms = session.expires_at_ms;
        if !session.approved {
            return Ok(None);
        }
        // Approved without a claiming account is not a
        // shape the source produces; never consume it.
        // The invite fallback above must not rescue it:
        // binding to the inviting account here would
        // consume an approval no account claimed, under a
        // record the server could swap in after the real
        // claim. Terminal like any changed record.
        if session.account_id.is_none() {
            changed = true;
            return Err("The pairing request changed on the sync server.".to_owned());
        }
        let mut bound = match bound_account.and_then(|account_id| {
            bind_pairing_request_to_account(flow.request.clone(), account_id)
        }) {
            Some(bound) => bound,
            None => {
                changed = true;
                return Err("The pairing request changed on the sync server.".to_owned());
            }
        };
        let consumed_transfer = match client
            .consume_session(&flow.recipient.session_id, &flow.recipient.recipient_token)
        {
            Ok(transfer) => transfer,
            Err(error) => {
                // A 2xx consume answer that is not the
                // transfer record (`InvalidResponse`: a
                // deviant shape, a non-JSON body, or a body
                // past the cap) means the server answered
                // the consume, so the session may already
                // be spent server-side even though nothing
                // usable arrived. Restoring the flow would
                // let the next poll consume it again, and
                // a payload swapped in after this answer
                // could then complete the pairing without
                // a fresh user action, the same swap the
                // post-consume failures below already refuse
                // by clearing the flow. A status or
                // transport failure may never have reached
                // the consume, so those stay transient and
                // the flow waits for the next poll.
                if error == PairingExchangeError::InvalidResponse {
                    consumed = true;
                }
                return Err(exchange_error(error));
            }
        };
        consumed = true;
        // The transfer must come from the approver the
        // session record named: a consume answer naming
        // another device is a payload swapped in between
        // the poll and the consume (sealed by whoever saw
        // the code, under their own account), not the
        // approval this session recorded, so it is never
        // opened. An approved record always names one
        // (`parse_session_record` ties the two fields).
        if session.approving_device_id.as_deref()
            != Some(consumed_transfer.approving_device_id.as_str())
        {
            wipe_string(&mut bound.request.pairing_secret);
            return Err("The pairing request changed on the sync server.".to_owned());
        }
        let mut hpke = ShellHpke;
        let decrypted = decrypt_pairing_key(
            &mut hpke,
            &bound,
            &consumed_transfer.approving_device_id,
            &flow.recipient.recipient_key,
            &consumed_transfer.encrypted_payload,
        );
        // This bound copy of the pairing secret has done
        // its work either way; the flow's own copy wipes
        // with the flow.
        wipe_string(&mut bound.request.pairing_secret);
        let mut transfer =
            decrypted.map_err(|_| "The pairing response could not be verified.".to_owned())?;
        // An invite recipient already showed the
        // comparison code, so the code inside the
        // transfer must be that code; a mismatch means
        // the approval was not for the request this
        // device displayed, as in the source. A receiver
        // showing its own code showed no comparison
        // code: the transfer carries the approver's
        // fresh random code, and the user confirms it
        // against the approving device at the verify
        // stage instead.
        if !flow.receiver_qr && transfer.verification_code != flow.comparison_code {
            wipe_transfer(&mut transfer);
            return Err("The pairing request changed on the sync server.".to_owned());
        }
        // The source's `verifyPrivacyKey`, before anything
        // is saved: the transferred token and key must
        // open the account's encrypted sync data. The
        // session is already consumed, so a failure here
        // is terminal for this pairing, as in the source.
        let verification = PairingClient::with_transport(
            &flow.origin,
            Some(&transfer.token),
            make_transport(&flow.origin),
        );
        let verified = match verification {
            Some(mut verification) => verification
                .verify_privacy_key(&transfer.key)
                .map_err(exchange_error),
            None => Err(INVALID_PAIRING_CODE_MESSAGE.to_owned()),
        };
        if let Err(error) = verified {
            wipe_transfer(&mut transfer);
            return Err(error);
        }
        Ok(Some((transfer, session.expires_at_ms)))
    })();
    // The poll may have crossed the session expiry while
    // it ran (a slow server, a busy retry): nothing is
    // restored or held past the deadline, whatever the
    // outcome was.
    let expired = now.max(now_ms()) >= flow.expires_at_ms;
    match outcome {
        Ok(None) if expired => {
            cancel_replaced(
                Some(PairingFlow::Recipient(flow)),
                None,
                &mut make_transport,
            );
            state.finish(None);
            Err(PAIRING_EXPIRED.to_owned())
        }
        Ok(None) => {
            state.finish(Some(PairingFlow::Recipient(flow)));
            Ok(serde_json::json!({ "state": "waiting", "origin": origin }))
        }
        Ok(Some((mut transfer, _))) if flow.receiver_qr && expired => {
            // Verified after the session expired: holding
            // it for a confirm would keep the token and
            // key past the approval's deadline, so it
            // drops wiped and the user pairs again.
            wipe_transfer(&mut transfer);
            state.finish(None);
            Err(PAIRING_EXPIRED.to_owned())
        }
        Ok(Some((transfer, expires_at_ms))) if flow.receiver_qr => {
            // Verified, but not saved: the transfer waits
            // shell-side until the user confirms the code
            // matches the approving device. Only the code
            // crosses to the renderer here.
            let comparison_code = transfer.verification_code.clone();
            state.finish(Some(PairingFlow::ReceiverConfirm(Box::new(
                ReceiverConfirmFlow {
                    origin: origin.clone(),
                    recipient_device_id: flow.recipient.recipient_device_id.clone(),
                    recipient_device_name: flow.recipient.recipient_device_name.clone(),
                    expires_at_ms,
                    transfer,
                },
            ))));
            Ok(serde_json::json!({
                "state": "verify",
                "origin": origin,
                "comparisonCode": comparison_code,
            }))
        }
        Ok(Some((mut transfer, _))) => {
            let value = paired_reply(
                &origin,
                &flow.recipient.recipient_device_id,
                &flow.recipient.recipient_device_name,
                &transfer,
            );
            // The reply carries its own copies for the
            // renderer to store; this one wipes, as the
            // receiver-confirm flow's does on drop.
            wipe_transfer(&mut transfer);
            state.finish(None);
            Ok(value)
        }
        Err(error) => {
            // Before the consume, a transient failed poll
            // waits for the next one. After it, the session
            // is spent: keeping the flow would let a later
            // poll consume it again, so a server (or
            // approver) that swaps the payload after a
            // decrypt, comparison-code, or privacy-key
            // failure could still complete this pairing
            // without a fresh user action. A changed
            // session record is terminal the same way, and
            // is also cancelled with the server
            // best-effort (the inviter poll's changed
            // session, the source `closeReceiver`), so the
            // session the user was just refused cannot
            // still be approved under the other account.
            // A transient failure (404 included) that
            // lands past the session expiry is terminal
            // the same way, reported as expired: restoring
            // it would hold the private key and recipient
            // token past the deadline, poll after poll,
            // on a session that can no longer be approved.
            if (changed || expired) && !consumed {
                cancel_replaced(
                    Some(PairingFlow::Recipient(flow)),
                    None,
                    &mut make_transport,
                );
                state.finish(None);
                if expired && !changed {
                    return Err(PAIRING_EXPIRED.to_owned());
                }
            } else {
                state.finish(if consumed {
                    None
                } else {
                    Some(PairingFlow::Recipient(flow))
                });
            }
            Err(error)
        }
    }
}

/// One invite poll (the source `pollInvite`): 404 means
/// the other device has not registered its key yet, so
/// the invite waits until its TTL runs out; a registered
/// session is rebuilt into the pairing request through
/// core (unclaimed, unapproved, unexpired, echoing this
/// invite) and returned as a `confirm` step carrying the
/// request code and the comparison code both devices
/// show. The code carries the pairing secret, like the
/// invite and recipient codes already returned to the
/// renderer; it is never rendered or logged there, only
/// sent back if the user approves. The inviter flow is
/// restored on waiting, confirm, and transient failure,
/// so approving that session (or replacing the flow,
/// which cancels it) stays possible, but only until the
/// invite TTL: a poll that lands past it, transient
/// failure included, cancels best-effort, wipes the
/// invite secrets, clears, and reports the expiry, as
/// does a changed session.
fn inviter_poll<T: PairingTransport>(
    state: &PairingFlowState,
    mut invite: PairingInvite,
    expires_at_ms: i64,
    now: i64,
    make_transport: &mut impl FnMut(&str) -> T,
) -> Result<serde_json::Value, String> {
    let origin = invite.origin.clone();
    let restore = |state: &PairingFlowState, invite: PairingInvite| {
        state.finish(Some(PairingFlow::Inviter {
            invite,
            expires_at_ms,
        }));
    };
    let mut client = match PairingClient::with_transport(&origin, None, make_transport(&origin)) {
        Some(client) => client,
        None => {
            if now.max(now_ms()) >= expires_at_ms {
                wipe_string(&mut invite.pairing_secret);
                wipe_string(&mut invite.recipient_token);
                state.finish(None);
                return Err(PAIRING_EXPIRED.to_owned());
            }
            restore(state, invite);
            return Err(INVALID_PAIRING_CODE_MESSAGE.to_owned());
        }
    };
    let session = match client.get_session(&invite.session_id, &invite.recipient_token) {
        Ok(session) => session,
        Err(PairingExchangeError::Http(404)) if now < expires_at_ms && now_ms() < expires_at_ms => {
            restore(state, invite);
            return Ok(serde_json::json!({ "state": "waiting", "origin": origin }));
        }
        Err(PairingExchangeError::Http(404)) => {
            // Nobody registered before the invite expired.
            let _ = client.cancel_session(&invite.session_id, &invite.recipient_token);
            // The invite has no wiping drop of its own, as
            // `cancel_replaced` already handles elsewhere.
            wipe_string(&mut invite.pairing_secret);
            wipe_string(&mut invite.recipient_token);
            state.finish(None);
            return Err(PAIRING_EXPIRED.to_owned());
        }
        Err(error) => {
            // A transient failure past the TTL restores
            // nothing: the invite secrets would otherwise
            // be held poll after poll past the deadline.
            if now.max(now_ms()) >= expires_at_ms {
                let _ = client.cancel_session(&invite.session_id, &invite.recipient_token);
                wipe_string(&mut invite.pairing_secret);
                wipe_string(&mut invite.recipient_token);
                state.finish(None);
                return Err(PAIRING_EXPIRED.to_owned());
            }
            restore(state, invite);
            return Err(exchange_error(error));
        }
    };
    let request =
        pairing_request_from_invite_session(&invite, &session.as_core(SESSION_FIELDS), now)
            .and_then(|request| {
                let comparison_code = pairing_comparison_code(&request)?;
                let code = create_pairing_qr_payload(&request)?;
                Some((request, comparison_code, code))
            });
    match request {
        Some((request, comparison_code, code)) => {
            let value = serde_json::json!({
                "state": "confirm",
                "origin": origin,
                "code": code,
                "comparisonCode": comparison_code,
                "recipientDeviceName": request.recipient_device_name,
            });
            // Registered, but the TTL ran out while the
            // poll ran: restoring would hold the invite
            // secrets past the deadline for an approval
            // of a session that is already dead.
            if now.max(now_ms()) >= expires_at_ms {
                let _ = client.cancel_session(&invite.session_id, &invite.recipient_token);
                wipe_string(&mut invite.pairing_secret);
                wipe_string(&mut invite.recipient_token);
                state.finish(None);
                return Err(PAIRING_EXPIRED.to_owned());
            }
            restore(state, invite);
            Ok(value)
        }
        None => {
            // Claimed, approved, expired, or not this
            // invite's session: delete it so it cannot be
            // approved later, as `releaseInvite` does.
            let _ = client.cancel_session(&invite.session_id, &invite.recipient_token);
            wipe_string(&mut invite.pairing_secret);
            wipe_string(&mut invite.recipient_token);
            state.finish(None);
            Err(
                if session.expires_at_ms <= now || now.max(now_ms()) >= expires_at_ms {
                    PAIRING_EXPIRED.to_owned()
                } else {
                    "The pairing request changed on the sync server.".to_owned()
                },
            )
        }
    }
}

/// Runs one pairing action for the renderer, by the legacy
/// action ids (`createPairingCode` / `usePairingCode`, plus
/// `createReceiverPairingCode` and the receiver confirm /
/// cancel pair).
/// `origin` and `account_id` come from the settings sync
/// server URL and signed-in account; `code`, `invite`, and
/// `device_id` describe a pasted code and this device.
/// Approving a scanned code (`usePairingCode` with
/// `invite: false`) additionally takes this device's
/// `account_token`, `privacy_key`, `privacy_salt`, and
/// `username`; the copies handed in here are wiped once
/// the step returns and never echoed in a reply or
/// error, though a claim kept after a failed seal or
/// approve retains the username, key, and salt it was
/// claimed under (never the account token) so a retry
/// can prove it is still that account; cancelling, a
/// retry past the session's expiry, or any replacing
/// action drops and wipes them. The blocking
/// exchange runs on `spawn_blocking`; the flow state (and
/// the recipient private key in it) stays shell-side.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn pairing_action(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PairingFlowState>,
    action: String,
    device_name: String,
    mut code: Option<String>,
    origin: Option<String>,
    invite: Option<bool>,
    account_id: Option<String>,
    device_id: Option<String>,
    mut account_token: Option<String>,
    mut privacy_key: Option<String>,
    mut privacy_salt: Option<String>,
    mut username: Option<String>,
) -> Result<serde_json::Value, String> {
    if !crate::cast_discovery::renderer_window(window.label()) {
        // The pasted code carries the pairing secret, so
        // it wipes with the approver inputs.
        for secret in [
            &mut code,
            &mut account_token,
            &mut privacy_key,
            &mut privacy_salt,
            &mut username,
        ]
        .into_iter()
        .flatten()
        {
            wipe_string(secret);
        }
        return Err("unknown window".to_string());
    }
    let flow_state = state.inner().clone();
    // The session proxy in force, read before the step:
    // pairing follows it or refuses, never goes direct
    // around a configured proxy.
    let session_proxy = {
        use tauri::Manager as _;
        crate::tray::session_proxy(window.app_handle())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut account_token = account_token;
        let mut privacy_key = privacy_key;
        let mut privacy_salt = privacy_salt;
        let mut username = username;
        let outcome = guarded(&flow_state, || {
            pairing_action_with(
                &flow_state,
                &action,
                &device_name,
                code.as_deref(),
                origin.as_deref(),
                invite,
                account_id.as_deref(),
                device_id.as_deref(),
                ApproverInputs {
                    account_token: account_token.as_deref(),
                    privacy_key: privacy_key.as_deref(),
                    privacy_salt: privacy_salt.as_deref(),
                    username: username.as_deref(),
                },
                |_| UreqPairingTransport::with_session_proxy(session_proxy.clone()),
            )
        });
        // The pasted code carries the pairing secret, so
        // it wipes with the approver inputs.
        for secret in [
            &mut code,
            &mut account_token,
            &mut privacy_key,
            &mut privacy_salt,
            &mut username,
        ]
        .into_iter()
        .flatten()
        {
            wipe_string(secret);
        }
        outcome.ok_or_else(|| "The pairing step failed.".to_owned())?
    })
    .await
    .map_err(|_| "The pairing step failed.".to_owned())?
}

/// Polls the active flow once: a recipient session is
/// `waiting` until a connected account approves, then
/// `paired` with the transfer for the renderer to store
/// (a receiver-QR session first lands at `verify`, and
/// only its confirm returns `paired`);
/// a minted invite is `waiting` until the other device
/// registers, then `confirm` with its request and
/// comparison code for the user to approve. A flow past
/// its session expiry is dropped and reported expired
/// instead of waiting. Without a pollable flow this
/// refuses instead of inventing a state.
#[tauri::command]
pub async fn pairing_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PairingFlowState>,
) -> Result<serde_json::Value, String> {
    if !crate::cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let flow_state = state.inner().clone();
    let session_proxy = {
        use tauri::Manager as _;
        crate::tray::session_proxy(window.app_handle())
    };
    tauri::async_runtime::spawn_blocking(move || {
        guarded(&flow_state, || {
            pairing_status_with(&flow_state, |_| {
                UreqPairingTransport::with_session_proxy(session_proxy.clone())
            })
        })
        .ok_or_else(|| "The pairing step failed.".to_owned())?
    })
    .await
    .map_err(|_| "The pairing step failed.".to_owned())?
}

/// The legacy synchronous pairing handler, by the same
/// action ids. It has no flow state and cannot run the
/// exchange, so it refuses and names the real path rather
/// than pretending; unknown actions refuse without echoing
/// the input back.
pub fn pairing_handler(action: &str) -> Result<(), String> {
    match action {
        "createPairingCode"
        | "usePairingCode"
        | "createReceiverPairingCode"
        | "confirmReceiverPairing"
        | "cancelReceiverPairing" => {
            Err("Pairing actions run through the pairing_action command.".to_owned())
        }
        _ => Err("unknown pairing action".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentubex_core::sync_pairing_payload::{
        bind_pairing_request_to_account, parse_pairing_invite_payload, parse_pairing_qr_payload,
        BoundPairingQrRequest, PairingQrRequest,
    };
    use opentubex_core::sync_pairing_transfer::{
        create_pairing_recipient, decrypt_pairing_key, encrypt_pairing_key, PairingPrivacyTransfer,
        PairingTransferError,
    };
    use opentubex_core::sync_server_pairing::{bytes_to_base64_url, HPKE_INFO};

    const ORIGIN: &str = "https://sync.example.com";
    const ACCOUNT_ID: &str = "0198e2d4-8ad2-7f73-8d6e-4f076707ce25";

    /// Fills with a fixed byte, so a test can prove the
    /// adapter draws its randomness from the handed source.
    struct FixedEntropy(u8);

    impl EntropySource for FixedEntropy {
        fn fill(&mut self, dest: &mut [u8]) -> bool {
            dest.fill(self.0);
            true
        }
    }

    /// Fills 0, 1, 2, ... so the recipient key pair derives
    /// from the protocol vector's IKM (`AAEC...Hh8`, the bytes
    /// 0..32).
    struct VectorEntropy;

    impl EntropySource for VectorEntropy {
        fn fill(&mut self, dest: &mut [u8]) -> bool {
            for (index, byte) in dest.iter_mut().enumerate() {
                *byte = index as u8;
            }
            true
        }
    }

    struct FailingEntropy;

    impl EntropySource for FailingEntropy {
        fn fill(&mut self, _dest: &mut [u8]) -> bool {
            false
        }
    }

    /// Counts fills, so a test can prove a refused call drew
    /// no entropy at all.
    #[derive(Default)]
    struct CountingEntropy {
        fills: usize,
    }

    impl EntropySource for CountingEntropy {
        fn fill(&mut self, dest: &mut [u8]) -> bool {
            self.fills += 1;
            dest.fill(7);
            true
        }
    }

    /// Reports success while writing only zeros: the no-op
    /// fill over a zeroed buffer.
    struct ZeroEntropy;

    impl EntropySource for ZeroEntropy {
        fn fill(&mut self, dest: &mut [u8]) -> bool {
            dest.fill(0);
            true
        }
    }

    fn transfer() -> PairingPrivacyTransfer {
        PairingPrivacyTransfer {
            username: "sync-user".to_owned(),
            token: "header.payload.signature".to_owned(),
            key: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".to_owned(),
            salt: "AAECAwQFBgcICQoLDA0ODw==".to_owned(),
            version: 1,
            verification_code: "042731".to_owned(),
        }
    }

    /// The published protocol v1 vector request from
    /// `tests/unit/sync-server-pairing.test.mjs`, bound to the
    /// fixture account.
    fn vector_request() -> BoundPairingQrRequest {
        let request = PairingQrRequest {
            origin: ORIGIN.to_owned(),
            session_id: "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8".to_owned(),
            recipient_public_key: "sfG4QN56MkGwJ0jPmwW3TcjF6EUSmHOIF712qo6-jCs".to_owned(),
            recipient_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
            recipient_device_name: "Vector laptop".to_owned(),
            pairing_secret: "oKGio6SlpqeoqaqrrK2ur7CxsrO0tba3uLm6u7y9vr8".to_owned(),
        };
        bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound")
    }

    const VECTOR_APPROVING_DEVICE_ID: &str = "QEFCQ0RFRkdISUpLTE1OTw";
    const VECTOR_PAYLOAD: &str = "AXrwPfFZ4tdXUcGojrWp6HmI8Tjc51luvaOtfwuwSoc02gY_WD6GVfCyLGKwYSuknzs_H11knturZTqjsTJrRcQt8oshhSYeR5zmADfHjlxtUOUtbFjE4FXS_YonTthVfWHiloh8tvG4Azunpwg9xCbRkx_yUqT1hHt-x2LNH8YqrdE6i019RuzpbRiUhwqd6mURrvdyDl5nuDJz5GnrrYCE2J4yf74i0V-6Ji-_WLGK2NH_L8apZxPQoshh0sYNiddX75ZcxWVcbAYGLHYdxAZNKR4M9qciId_PomIm4Op2SCCw2NH98YqJ7jD6YDLzHXEpx3K2qFlwCL0IjqzbG5rQbXg6a62l";

    #[test]
    fn os_entropy_fills_from_the_os_source() {
        let mut first = [0u8; 32];
        let mut second = [0u8; 32];
        assert!(OsEntropy.fill(&mut first));
        assert!(OsEntropy.fill(&mut second));
        assert_ne!(first, second);
    }

    #[test]
    fn invite_mints_a_code_the_core_codec_reads_back() {
        let (invite, code) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        assert!(code.starts_with("opentubex-pairing-invite:"));
        assert_eq!(parse_pairing_invite_payload(&code), Some(invite));
        // Unnormalized origin and a bad account id mint nothing.
        assert_eq!(create_invite("http://sync.example.com", ACCOUNT_ID), None);
        assert_eq!(create_invite(ORIGIN, "not-an-account"), None);
    }

    #[test]
    fn vector_payload_opens_under_the_ikm_derived_recipient_key() {
        let mut hpke = ShellHpke;
        // The vector IKM derives the vector recipient key pair,
        // byte for byte as the JS suite's deriveKeyPair does.
        let (public_key, recipient_key) = hpke
            .generate_recipient_key_pair(&mut VectorEntropy)
            .expect("key pair");
        assert_eq!(
            bytes_to_base64_url(&public_key),
            "sfG4QN56MkGwJ0jPmwW3TcjF6EUSmHOIF712qo6-jCs"
        );
        // And the published payload opens to the fixture
        // transfer through the core decrypt path.
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &vector_request(),
                VECTOR_APPROVING_DEVICE_ID,
                &recipient_key,
                VECTOR_PAYLOAD,
            )
            .ok(),
            Some(transfer())
        );
    }

    #[test]
    fn sealed_payload_opens_back_under_the_vector_request() {
        let mut hpke = ShellHpke;
        let (_, recipient_key) = hpke
            .generate_recipient_key_pair(&mut VectorEntropy)
            .expect("key pair");
        let payload = encrypt_pairing_key(
            &mut hpke,
            &mut FixedEntropy(7),
            &vector_request(),
            VECTOR_APPROVING_DEVICE_ID,
            &transfer(),
        )
        .expect("sealed");
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &vector_request(),
                VECTOR_APPROVING_DEVICE_ID,
                &recipient_key,
                &payload,
            )
            .ok(),
            Some(transfer())
        );
        // A relay response under a different pairing secret
        // does not authenticate.
        let mut forged = vector_request();
        forged.request.pairing_secret = "C".repeat(43);
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &forged,
                VECTOR_APPROVING_DEVICE_ID,
                &recipient_key,
                &payload,
            ),
            Err(PairingTransferError::UnauthenticatedResponse)
        );
    }

    #[test]
    fn recipient_mints_through_the_core_transfer() {
        let mut hpke = ShellHpke;
        let recipient = create_pairing_recipient(&mut hpke, &mut OsEntropy, "Phone", None, None)
            .expect("recipient");
        assert_eq!(recipient.recipient_public_key.len(), 43);
    }

    #[test]
    fn entropy_failure_fails_closed() {
        let mut hpke = ShellHpke;
        assert!(hpke
            .generate_recipient_key_pair(&mut FailingEntropy)
            .is_none());
        assert_eq!(
            encrypt_pairing_key(
                &mut hpke,
                &mut FailingEntropy,
                &vector_request(),
                VECTOR_APPROVING_DEVICE_ID,
                &transfer(),
            ),
            Err(PairingTransferError::Failed)
        );
    }

    #[test]
    fn seal_validates_before_drawing_entropy() {
        let mut hpke = ShellHpke;
        let (public_key, _) = hpke
            .generate_recipient_key_pair(&mut VectorEntropy)
            .expect("key pair");
        let psk = [9u8; PAIRING_SECRET_BYTES];
        // Each malformed call refuses with zero fills: an
        // empty PSK bundle must not degrade PSK mode to base
        // mode, a short PSK is not the pairing secret, and
        // the zero key / empty fields are not wire shape.
        type SealCase<'a> = (
            &'a [u8; 32],
            &'a [u8],
            &'a [u8],
            &'a [u8],
            &'a [u8],
            &'a [u8],
        );
        let zero_psk = [0u8; PAIRING_SECRET_BYTES];
        let cases: [SealCase<'_>; 10] = [
            (
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &[],
                HPKE_INFO,
                b"context",
                b"payload",
            ),
            (&public_key, b"", &[], HPKE_INFO, b"context", b"payload"),
            (
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk[..16],
                HPKE_INFO,
                b"context",
                b"payload",
            ),
            (&public_key, b"", &psk, HPKE_INFO, b"context", b"payload"),
            (
                &[0u8; 32],
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                b"payload",
            ),
            (
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                b"",
                b"context",
                b"payload",
            ),
            (
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"",
                b"payload",
            ),
            // A short PSK id is not a session id string, an
            // all-zero PSK authenticates nobody, and only the
            // protocol's exact info string seals.
            (
                &public_key,
                b"session",
                &psk,
                HPKE_INFO,
                b"context",
                b"payload",
            ),
            (
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &zero_psk,
                HPKE_INFO,
                b"context",
                b"payload",
            ),
            (
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                b"OpenTubeX key pairing v2",
                b"context",
                b"payload",
            ),
        ];
        for (key, psk_id, psk, info, additional_data, plaintext) in cases {
            let mut entropy = CountingEntropy::default();
            assert!(hpke
                .seal(
                    &mut entropy,
                    key,
                    psk_id,
                    psk,
                    info,
                    additional_data,
                    plaintext,
                )
                .is_none());
            assert_eq!(entropy.fills, 0);
        }
        let mut entropy = CountingEntropy::default();
        assert!(hpke
            .seal(
                &mut entropy,
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                b"",
            )
            .is_none());
        assert_eq!(entropy.fills, 0);
        // Past the framed payload cap, plaintext and additional
        // data refuse before entropy too.
        for (additional_data, plaintext) in [
            (
                vec![b'x'; MAX_ENCRYPTED_PAYLOAD_BYTES + 1],
                b"payload".to_vec(),
            ),
            (b"context".to_vec(), vec![b'x'; MAX_PLAINTEXT_BYTES + 1]),
        ] {
            let mut entropy = CountingEntropy::default();
            assert!(hpke
                .seal(
                    &mut entropy,
                    &public_key,
                    b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                    &psk,
                    HPKE_INFO,
                    &additional_data,
                    &plaintext,
                )
                .is_none());
            assert_eq!(entropy.fills, 0);
        }
        // The well-formed call does draw, and seals.
        let mut entropy = CountingEntropy::default();
        assert!(hpke
            .seal(
                &mut entropy,
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                b"payload",
            )
            .is_some());
        assert!(entropy.fills > 0);
    }

    #[test]
    fn zero_entropy_fails_closed() {
        let mut hpke = ShellHpke;
        assert!(hpke.generate_recipient_key_pair(&mut ZeroEntropy).is_none());
        let (public_key, _) = hpke
            .generate_recipient_key_pair(&mut VectorEntropy)
            .expect("key pair");
        assert!(hpke
            .seal(
                &mut ZeroEntropy,
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &[9u8; PAIRING_SECRET_BYTES],
                HPKE_INFO,
                b"context",
                b"payload",
            )
            .is_none());
    }

    #[test]
    fn open_refuses_malformed_inputs() {
        let mut hpke = ShellHpke;
        let (public_key, recipient_key) = hpke
            .generate_recipient_key_pair(&mut VectorEntropy)
            .expect("key pair");
        let psk = [9u8; PAIRING_SECRET_BYTES];
        let (encapsulated_key, ciphertext) = hpke
            .seal(
                &mut FixedEntropy(7),
                &public_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                b"payload",
            )
            .expect("sealed");
        let open = |hpke: &mut ShellHpke,
                    key: &PairingPrivateKey,
                    enc: &[u8; 32],
                    psk_id: &[u8],
                    psk: &[u8],
                    info: &[u8],
                    additional_data: &[u8],
                    ciphertext: &[u8]| {
            hpke.open(key, enc, psk_id, psk, info, additional_data, ciphertext)
        };
        // The well-formed open works; each mutation refuses,
        // including the empty bundle that would run as base
        // mode and the zero keys that clamp or sit at a
        // low-order point.
        assert_eq!(
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            Some(b"payload".to_vec())
        );
        let zero_key = PairingPrivateKey::from_bytes([0u8; 32]);
        for refused in [
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"",
                &[],
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk[..16],
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &zero_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &[0u8; 32],
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                b"",
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                &ciphertext[..16],
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"session",
                &psk,
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &[0u8; PAIRING_SECRET_BYTES],
                HPKE_INFO,
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                b"OpenTubeX key pairing v2",
                b"context",
                &ciphertext,
            ),
            open(
                &mut hpke,
                &recipient_key,
                &encapsulated_key,
                b"ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                &psk,
                HPKE_INFO,
                b"context",
                &vec![0u8; MAX_CIPHERTEXT_BYTES + 1],
            ),
        ] {
            assert_eq!(refused, None);
        }
    }

    #[test]
    fn handler_refuses_the_exchange_by_name() {
        // The legacy synchronous handler has no flow state;
        // it names the command instead of pretending.
        for action in ["createPairingCode", "usePairingCode"] {
            assert_eq!(
                pairing_handler(action),
                Err("Pairing actions run through the pairing_action command.".to_owned())
            );
        }
        // Unknown input is refused without echoing it back.
        let refused = pairing_handler("createPairingCode; rm -rf").expect_err("refused");
        assert_eq!(refused, "unknown pairing action");
        // Action ids are exact: case and padding do not match.
        for action in [
            "",
            "CreatePairingCode",
            " createPairingCode",
            "usePairingCode ",
        ] {
            assert_eq!(
                pairing_handler(action),
                Err("unknown pairing action".to_owned())
            );
        }
    }

    #[test]
    fn private_key_handle_is_redacted_in_debug() {
        let key = PairingPrivateKey::from_bytes([0xAB; X25519_PUBLIC_KEY_BYTES]);
        assert_eq!(key.as_bytes(), &[0xAB; X25519_PUBLIC_KEY_BYTES]);
        let shown = format!("{key:?}");
        assert_eq!(shown, "PairingPrivateKey([redacted])");
        assert!(!shown.contains("171"));
    }

    /// Records every request and answers from a queue, so a
    /// test pins the wire shape the source client sends
    /// without a server.
    #[derive(Default)]
    struct FakeTransport {
        requests: Vec<PairingHttpRequest>,
        responses: std::collections::VecDeque<PairingHttpResponse>,
    }

    impl PairingTransport for FakeTransport {
        fn send(
            &mut self,
            request: &PairingHttpRequest,
        ) -> Result<PairingHttpResponse, PairingExchangeError> {
            self.requests.push(PairingHttpRequest {
                method: request.method,
                url: request.url.clone(),
                headers: request.headers.clone(),
                body: request.body.clone(),
                max_response_bytes: request.max_response_bytes,
                timeout_secs: request.timeout_secs,
            });
            self.responses
                .pop_front()
                .ok_or(PairingExchangeError::Transport)
        }
    }

    fn session_json(account_id: Option<&str>, approved: bool) -> String {
        serde_json::json!({
            "version": 1,
            "id": "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
            "account_id": account_id,
            "recipient_public_key": "sfG4QN56MkGwJ0jPmwW3TcjF6EUSmHOIF712qo6-jCs",
            "recipient_device_id": "MDEyMzQ1Njc4OTo7PD0-Pw",
            "recipient_device_name": "Vector laptop",
            "approving_device_id": approved.then_some(VECTOR_APPROVING_DEVICE_ID),
            "expires_at": 2_000_000,
            "approved": approved,
        })
        .to_string()
    }

    fn exchange_client(responses: Vec<(u16, String)>) -> PairingClient<FakeTransport> {
        PairingClient::with_transport(
            ORIGIN,
            Some("header.payload.signature"),
            FakeTransport {
                requests: Vec::new(),
                responses: responses
                    .into_iter()
                    .map(|(status, body)| PairingHttpResponse {
                        status,
                        body,
                        retry_after_secs: None,
                    })
                    .collect(),
            },
        )
        .expect("client")
    }

    #[test]
    fn exchange_sends_the_source_wire_shape() {
        let mut client = exchange_client(vec![
            (
                200,
                r#"{"capabilities":{"key_pairing":1,"encrypted_sync":1,"live_sync":1}}"#.to_owned(),
            ),
            (201, session_json(None, false)),
            (200, session_json(None, false)),
            (
                200,
                format!(
                    r#"{{"session":{},"jwt":"fresh.pairing.token"}}"#,
                    session_json(Some(ACCOUNT_ID), false)
                ),
            ),
            (200, String::new()),
            (
                200,
                serde_json::json!({
                    "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
                    "encrypted_payload": VECTOR_PAYLOAD,
                })
                .to_string(),
            ),
            (204, String::new()),
        ]);
        let mut hpke = ShellHpke;
        let recipient = create_pairing_recipient(
            &mut hpke,
            &mut VectorEntropy,
            "Vector laptop",
            Some("MDEyMzQ1Njc4OTo7PD0-Pw"),
            Some(&PairingInvite {
                origin: ORIGIN.to_owned(),
                session_id: "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8".to_owned(),
                pairing_secret: "oKGio6SlpqeoqaqrrK2ur7CxsrO0tba3uLm6u7y9vr8".to_owned(),
                recipient_token: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8".to_owned(),
                account_id: ACCOUNT_ID.to_owned(),
            }),
        )
        .expect("recipient");
        client.supports_pairing().expect("capabilities");
        let created = client.create_session(&recipient).expect("created");
        let request = vector_request().request;
        assert!(created.matches_unclaimed_request(&request, false, 1_000));
        client
            .get_session(&request.session_id, &recipient.recipient_token)
            .expect("polled");
        let claimed = client
            .claim_session(&request, r#"{"version":1}"#)
            .expect("claimed");
        assert!(claimed
            .session
            .matches_bound_request(&vector_request(), false, 1_000));
        // The claim's fresh token for the new device, kept
        // out of Debug like every other secret here.
        assert_eq!(claimed.jwt, "fresh.pairing.token");
        assert!(!format!("{claimed:?}").contains("fresh.pairing.token"));
        client
            .approve_session(
                &request.session_id,
                VECTOR_APPROVING_DEVICE_ID,
                VECTOR_PAYLOAD,
            )
            .expect("approved");
        let consumed = client
            .consume_session(&request.session_id, &recipient.recipient_token)
            .expect("consumed");
        assert_eq!(consumed.encrypted_payload, VECTOR_PAYLOAD);
        client
            .cancel_session(&request.session_id, &recipient.recipient_token)
            .expect("cancelled");

        let sent: Vec<(&str, &str)> = client
            .transport
            .requests
            .iter()
            .map(|request| (request.method, request.url.as_str()))
            .collect();
        assert_eq!(
            sent,
            [
                ("GET", "https://sync.example.com/health"),
                ("POST", "https://sync.example.com/v1/pairing"),
                (
                    "GET",
                    "https://sync.example.com/v1/pairing/ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8"
                ),
                (
                    "POST",
                    "https://sync.example.com/v1/pairing/ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8/claim"
                ),
                (
                    "PUT",
                    "https://sync.example.com/v1/pairing/ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8"
                ),
                (
                    "POST",
                    "https://sync.example.com/v1/pairing/ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8/consume"
                ),
                (
                    "DELETE",
                    "https://sync.example.com/v1/pairing/ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8"
                ),
            ]
        );
        let header = |index: usize, name: &str| {
            client.transport.requests[index]
                .headers
                .iter()
                .find(|(header, _)| header == name)
                .map(|(_, value)| value.as_str())
        };
        // The recipient token rides only the poll/consume/
        // cancel calls; the account token only claim/approve
        // (and, harmlessly, the rest of this client's calls,
        // as the source sends its token on every request).
        assert_eq!(
            header(2, "X-Pairing-Token"),
            Some(recipient.recipient_token.as_str())
        );
        assert_eq!(header(1, "X-Pairing-Token"), None);
        assert_eq!(header(3, "Authorization"), Some("header.payload.signature"));
        let create_body: serde_json::Value =
            serde_json::from_str(client.transport.requests[1].body.as_deref().expect("body"))
                .expect("json");
        assert_eq!(
            create_body["recipient_token_hash"],
            recipient.recipient_token_hash
        );
        assert!(create_body.get("pairing_secret").is_none());
        assert!(create_body.get("recipient_token").is_none());
        // Secrets stay out of Debug.
        assert!(!format!("{client:?}").contains("header.payload.signature"));
        assert!(!format!("{:?}", client.transport.requests[3]).contains("header.payload"));
    }

    #[test]
    fn exchange_keeps_status_and_rejects_bad_records() {
        // 404/409 reach the flow as statuses, as in the source.
        let mut client = exchange_client(vec![(404, "{}".to_owned())]);
        assert_eq!(
            client.get_session(
                "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
            ),
            Err(PairingExchangeError::Http(404))
        );
        // An approved session with no approver and a
        // fractional expiry are not records.
        for body in [
            session_json(None, true).replace(VECTOR_APPROVING_DEVICE_ID, "short"),
            session_json(None, false).replace("2000000", "2000000.5"),
            session_json(Some("not-an-account"), false),
        ] {
            let mut client = exchange_client(vec![(200, body)]);
            assert_eq!(
                client.get_session(
                    "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                    "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
                ),
                Err(PairingExchangeError::InvalidResponse)
            );
        }
        // Unsupported capabilities, including encrypted sync
        // without live sync.
        for body in [
            r#"{"capabilities":{"key_pairing":0,"encrypted_sync":1,"live_sync":1}}"#,
            r#"{"capabilities":{"key_pairing":1,"encrypted_sync":1}}"#,
            "OK",
        ] {
            let mut client = exchange_client(vec![(200, body.to_owned())]);
            assert_eq!(
                client.supports_pairing(),
                Err(PairingExchangeError::Unsupported)
            );
        }
    }

    #[test]
    fn exchange_validates_before_sending() {
        // A plaintext or unnormalized origin constructs no
        // client; the source's HTTP LAN server is refused
        // here so tokens never cross a plaintext hop.
        assert!(PairingClient::new("http://192.168.1.2:8080", None, Ok(None)).is_none());
        assert!(PairingClient::new("https://sync.example.com/", None, Ok(None)).is_none());
        assert!(PairingClient::new(ORIGIN, Some("bad token"), Ok(None)).is_none());
        let mut client = exchange_client(vec![]);
        let request = vector_request().request;
        assert_eq!(
            client.get_session("short", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8"),
            Err(PairingExchangeError::InvalidInput)
        );
        assert_eq!(
            client.cancel_session(&request.session_id, "short"),
            Err(PairingExchangeError::InvalidInput)
        );
        assert_eq!(
            client.approve_session(&request.session_id, VECTOR_APPROVING_DEVICE_ID, "short"),
            Err(PairingExchangeError::InvalidInput)
        );
        let mut foreign = request.clone();
        foreign.origin = "https://other.example.com".to_owned();
        assert_eq!(
            client.claim_session(&foreign, "{}"),
            Err(PairingExchangeError::InvalidInput)
        );
        assert!(client.transport.requests.is_empty());
        // Claim and approve need the account token.
        let mut anonymous =
            PairingClient::with_transport(ORIGIN, None, FakeTransport::default()).expect("client");
        assert_eq!(
            anonymous.claim_session(&request, "{}"),
            Err(PairingExchangeError::InvalidInput)
        );
        assert!(anonymous.transport.requests.is_empty());
    }

    #[test]
    fn exchange_rejects_deviant_status_and_oversized_bodies() {
        let session_id = "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8";
        let token = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
        // Unknown and informational final statuses are not
        // answers, redirects are refused as the source
        // refuses them, and real error statuses keep their
        // code; the body never rides along in the error.
        for (status, expected) in [
            (0, PairingExchangeError::InvalidResponse),
            (99, PairingExchangeError::InvalidResponse),
            (100, PairingExchangeError::InvalidResponse),
            (199, PairingExchangeError::InvalidResponse),
            (600, PairingExchangeError::InvalidResponse),
            (999, PairingExchangeError::InvalidResponse),
            (301, PairingExchangeError::Transport),
            (308, PairingExchangeError::Transport),
            (404, PairingExchangeError::Http(404)),
            (409, PairingExchangeError::Http(409)),
            (599, PairingExchangeError::Http(599)),
        ] {
            let mut client = exchange_client(vec![(status, "server-secret-text".to_owned())]);
            let error = client
                .get_session(session_id, token)
                .expect_err("deviant status");
            assert_eq!(error, expected, "status {status}");
            assert!(!format!("{error:?}").contains("server-secret-text"));
        }
        // A body past the cap is refused before parsing,
        // even on a call whose 2xx body is otherwise
        // ignored; a body exactly at the cap still passes
        // that gate.
        let mut client = exchange_client(vec![(200, "x".repeat(MAX_EXCHANGE_RESPONSE_BYTES + 1))]);
        assert_eq!(
            client.approve_session(session_id, VECTOR_APPROVING_DEVICE_ID, VECTOR_PAYLOAD),
            Err(PairingExchangeError::InvalidResponse)
        );
        let mut client = exchange_client(vec![(
            200,
            format!("{{{} }}", " ".repeat(MAX_EXCHANGE_RESPONSE_BYTES - 3)),
        )]);
        client
            .approve_session(session_id, VECTOR_APPROVING_DEVICE_ID, VECTOR_PAYLOAD)
            .expect("at the cap");
        // A transport inventing a flow-level refusal, or
        // reporting a success or unknown status as an
        // error, is a broken hop, not a server answer.
        struct BrokenTransport(PairingExchangeError);
        impl PairingTransport for BrokenTransport {
            fn send(
                &mut self,
                _request: &PairingHttpRequest,
            ) -> Result<PairingHttpResponse, PairingExchangeError> {
                Err(self.0)
            }
        }
        for (reported, expected) in [
            (
                PairingExchangeError::Unsupported,
                PairingExchangeError::Transport,
            ),
            (
                PairingExchangeError::VerificationUnavailable,
                PairingExchangeError::Transport,
            ),
            (
                PairingExchangeError::Http(200),
                PairingExchangeError::Transport,
            ),
            (
                PairingExchangeError::Http(302),
                PairingExchangeError::Transport,
            ),
            (
                PairingExchangeError::Http(999),
                PairingExchangeError::Transport,
            ),
            (
                PairingExchangeError::Http(503),
                PairingExchangeError::Http(503),
            ),
            (
                PairingExchangeError::InvalidResponse,
                PairingExchangeError::InvalidResponse,
            ),
        ] {
            let mut client = PairingClient::with_transport(
                ORIGIN,
                Some("header.payload.signature"),
                BrokenTransport(reported),
            )
            .expect("client");
            assert_eq!(client.supports_pairing(), Err(expected));
        }
    }

    #[test]
    fn ureq_transport_keeps_error_status_whatever_the_body() {
        use std::io::{Read as _, Write as _};
        // One raw loopback answer per call, as in
        // `rss_refresh`'s transport test; no sync server.
        let serve_once = |status_line: &str, extra_headers: &str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            let url = format!(
                "http://{}/v1/pairing/x",
                listener.local_addr().expect("addr")
            );
            let mut response = format!(
                "HTTP/1.1 {status_line}\r\nContent-Length: 64\r\n{extra_headers}Connection: close\r\n\r\n"
            )
            .into_bytes();
            // Past the request's 16-byte cap and not UTF-8:
            // a body no 2xx answer may carry.
            response.resize(response.len() + 64, 0xff);
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().expect("accept");
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .expect("timeout");
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                }
                let _ = stream.write_all(&response);
            });
            url
        };
        let request = |url: String| PairingHttpRequest {
            method: "GET",
            url,
            headers: Vec::new(),
            body: None,
            max_response_bytes: 16,
            timeout_secs: 5,
        };
        // The flow branches on 404/409, and the source
        // throws the status whatever the error body holds,
        // so the real transport must not let an oversized
        // or binary error body replace it with
        // `InvalidResponse`; the body itself is dropped.
        for (status_line, status) in [("404 Not Found", 404), ("409 Conflict", 409)] {
            let response = UreqPairingTransport::default()
                .send(&request(serve_once(status_line, "")))
                .expect("error status kept");
            assert_eq!(response.status, status);
            assert!(response.body.is_empty());
            assert_eq!(response.retry_after_secs, None);
        }
        // A busy refusal carries its asked delay off the
        // header, so the client can resend it; the same
        // header on a non-busy status asks for nothing.
        let response = UreqPairingTransport::default()
            .send(&request(serve_once(
                "503 Service Unavailable",
                "Retry-After: 30\r\n",
            )))
            .expect("busy status kept");
        assert_eq!(response.status, 503);
        assert_eq!(response.retry_after_secs, Some(30));
        let response = UreqPairingTransport::default()
            .send(&request(serve_once("404 Not Found", "Retry-After: 30\r\n")))
            .expect("error status kept");
        assert_eq!(response.retry_after_secs, None);
        // The same body on a 2xx is still refused.
        assert_eq!(
            UreqPairingTransport::default()
                .send(&request(serve_once("200 OK", "")))
                .expect_err("oversized binary 2xx body"),
            PairingExchangeError::InvalidResponse
        );
    }

    #[test]
    fn exchange_retries_a_busy_server_that_asked_for_a_delay() {
        // The source client resends a 429/503 carrying
        // `Retry-After` twice, because the server sends it
        // only when it rolled the request back; a busy
        // status without the header may follow a partly
        // applied request and is never resent. Delay zero
        // keeps the test instant; the cap is the constant.
        assert_eq!(busy_retry_after_secs(503, Some("30")), Some(30));
        assert_eq!(busy_retry_after_secs(429, Some(" 0 ")), Some(0));
        assert_eq!(busy_retry_after_secs(503, None), None);
        assert_eq!(busy_retry_after_secs(503, Some("soon")), None);
        assert_eq!(busy_retry_after_secs(500, Some("30")), None);
        assert_eq!(
            busy_retry_after_secs(503, Some("99999999999999999999999999")),
            Some(u64::MAX)
        );
        let busy = |status: u16| PairingHttpResponse {
            status,
            body: "database busy".to_owned(),
            retry_after_secs: Some(0),
        };
        let client_with = |responses: Vec<PairingHttpResponse>| {
            PairingClient::with_transport(
                ORIGIN,
                Some("header.payload.signature"),
                FakeTransport {
                    requests: Vec::new(),
                    responses: responses.into(),
                },
            )
            .expect("client")
        };
        // Busy twice, then the health answer lands: three
        // sends of the same request, then success.
        let mut client = client_with(vec![
            busy(503),
            busy(429),
            PairingHttpResponse {
                status: 200,
                body: r#"{"capabilities":{"key_pairing":1,"encrypted_sync":1,"live_sync":1}}"#
                    .to_owned(),
                retry_after_secs: None,
            },
        ]);
        client.supports_pairing().expect("busy then ok");
        assert_eq!(client.transport.requests.len(), 3);
        // A server that stays busy gives up after the two
        // resends, keeping the last status.
        let mut client = client_with(vec![busy(503), busy(503), busy(503), busy(503)]);
        assert_eq!(
            client.supports_pairing(),
            Err(PairingExchangeError::Http(503))
        );
        assert_eq!(client.transport.requests.len(), 3);
        // No asked delay, no resend, however busy the
        // status looks.
        let mut client = exchange_client(vec![(503, "bad gateway".to_owned())]);
        assert_eq!(
            client.supports_pairing(),
            Err(PairingExchangeError::Http(503))
        );
        assert_eq!(client.transport.requests.len(), 1);
    }

    #[test]
    fn exchange_rejects_deviant_claim_consume_and_capability_shapes() {
        let request = vector_request().request;
        let claim = format!(
            r#"{{"session":{},"jwt":"fresh.pairing.token"}}"#,
            session_json(Some(ACCOUNT_ID), false)
        );
        // Missing and wrongly typed claim fields.
        for body in [
            format!(r#"{{"session":{}}}"#, session_json(Some(ACCOUNT_ID), false)),
            claim.replace(r#""fresh.pairing.token""#, "42"),
            claim.replace(&session_json(Some(ACCOUNT_ID), false), r#""not-a-session""#),
            "[]".to_owned(),
            "null".to_owned(),
        ] {
            let mut client = exchange_client(vec![(200, body)]);
            let error = client
                .claim_session(&request, "{}")
                .expect_err("deviant claim");
            assert_eq!(error, PairingExchangeError::InvalidResponse);
            assert!(!format!("{error:?}").contains("fresh.pairing.token"));
        }
        // The same for consume: the approver and the
        // framed payload are required, both strings.
        for body in [
            serde_json::json!({ "approving_device_id": VECTOR_APPROVING_DEVICE_ID }).to_string(),
            serde_json::json!({
                "approving_device_id": 42,
                "encrypted_payload": VECTOR_PAYLOAD,
            })
            .to_string(),
            serde_json::json!({
                "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
                "encrypted_payload": [VECTOR_PAYLOAD],
            })
            .to_string(),
        ] {
            let mut client = exchange_client(vec![(200, body)]);
            assert_eq!(
                client.consume_session(
                    &request.session_id,
                    "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
                ),
                Err(PairingExchangeError::InvalidResponse)
            );
        }
        // Capability flags present but not the integer 0
        // or 1, and a capabilities value that is not an
        // object, are deviant records, not "unsupported".
        for body in [
            r#"{"capabilities":{"key_pairing":"1","encrypted_sync":1,"live_sync":1}}"#,
            r#"{"capabilities":{"key_pairing":true,"encrypted_sync":1,"live_sync":1}}"#,
            r#"{"capabilities":{"key_pairing":1.0,"encrypted_sync":1,"live_sync":1}}"#,
            r#"{"capabilities":{"key_pairing":2,"encrypted_sync":1,"live_sync":1}}"#,
            r#"{"capabilities":{"key_pairing":1,"encrypted_sync":1,"live_sync":null}}"#,
            r#"{"capabilities":"key_pairing"}"#,
            r#"{"capabilities":[1,1,1]}"#,
        ] {
            let mut client = exchange_client(vec![(200, body.to_owned())]);
            assert_eq!(
                client.supports_pairing(),
                Err(PairingExchangeError::InvalidResponse),
                "{body}"
            );
        }
        // A device name past the source's cap is not a
        // session record; at the cap it still is.
        for (name, accepted) in [("a".repeat(80), true), ("a".repeat(81), false)] {
            let body = session_json(None, false).replace("Vector laptop", &name);
            let mut client = exchange_client(vec![(200, body)]);
            let record = client.get_session(
                &request.session_id,
                "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
            );
            assert_eq!(record.is_ok(), accepted);
        }
    }

    #[test]
    fn exchange_validates_the_approve_answer_shape() {
        let request = vector_request().request;
        // The shapes this endpoint gives: an empty answer,
        // an empty object, and the approved session record
        // for this session and approver.
        for body in [
            String::new(),
            "{}".to_owned(),
            session_json(Some(ACCOUNT_ID), true),
        ] {
            let mut client = exchange_client(vec![(200, body)]);
            client
                .approve_session(
                    &request.session_id,
                    VECTOR_APPROVING_DEVICE_ID,
                    VECTOR_PAYLOAD,
                )
                .expect("known approve shape");
        }
        // Any other 2xx shape is not evidence the approval
        // landed: plain text (a proxy or captive portal),
        // an array, a scalar, an object naming no session,
        // and a session record that is unapproved or names
        // another approver or session.
        for body in [
            "OK".to_owned(),
            "[]".to_owned(),
            "42".to_owned(),
            "true".to_owned(),
            r#"{"ok":true}"#.to_owned(),
            r#"{"error":"server-secret-text"}"#.to_owned(),
            session_json(Some(ACCOUNT_ID), false),
            session_json(Some(ACCOUNT_ID), true)
                .replace(VECTOR_APPROVING_DEVICE_ID, "AAECAwQFBgcICQoLDA0ODw"),
            session_json(Some(ACCOUNT_ID), true).replace(
                "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8",
                "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
            ),
        ] {
            let mut client = exchange_client(vec![(200, body)]);
            let error = client
                .approve_session(
                    &request.session_id,
                    VECTOR_APPROVING_DEVICE_ID,
                    VECTOR_PAYLOAD,
                )
                .expect_err("unknown approve shape");
            assert_eq!(error, PairingExchangeError::InvalidResponse);
            assert!(!format!("{error:?}").contains("server-secret-text"));
        }
    }

    #[test]
    fn exchange_ignores_extra_server_fields_but_requires_known_ones() {
        let request = vector_request().request;
        let token = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
        // A session record carrying fields this client does
        // not know (a newer server's `created_at`, a nested
        // `server` note) parses to the same record as
        // without them.
        let mut session: serde_json::Value =
            serde_json::from_str(&session_json(None, false)).expect("session json");
        session["created_at"] = serde_json::json!(1_900_000);
        session["server"] = serde_json::json!({ "region": "eu" });
        let mut client = exchange_client(vec![(200, session.to_string())]);
        let record = client
            .get_session(&request.session_id, token)
            .expect("extra session fields ignored");
        assert_eq!(record.id, request.session_id);
        assert_eq!(record.recipient_device_name, "Vector laptop");
        assert!(!record.approved);
        // Dropping a required field is still refused, extra
        // fields or not, as is a wrongly typed one.
        for mutate in [
            |session: &mut serde_json::Value| {
                session
                    .as_object_mut()
                    .expect("object")
                    .remove("expires_at");
            },
            |session: &mut serde_json::Value| {
                session["approved"] = serde_json::json!("false");
            },
        ] {
            let mut session: serde_json::Value =
                serde_json::from_str(&session_json(None, false)).expect("session json");
            session["created_at"] = serde_json::json!(1_900_000);
            mutate(&mut session);
            let mut client = exchange_client(vec![(200, session.to_string())]);
            assert_eq!(
                client.get_session(&request.session_id, token),
                Err(PairingExchangeError::InvalidResponse)
            );
        }
        // Claim: extra fields beside `session`/`jwt` and
        // inside the session are ignored; the token and
        // session still come through, and no extra server
        // text reaches `Debug`.
        let mut claimed_session: serde_json::Value =
            serde_json::from_str(&session_json(Some(ACCOUNT_ID), false)).expect("session json");
        claimed_session["created_at"] = serde_json::json!(1_900_000);
        let claim = serde_json::json!({
            "session": claimed_session,
            "jwt": "fresh.pairing.token",
            "expires_in": 3600,
            "note": "server-secret-text",
        });
        let mut client = exchange_client(vec![(200, claim.to_string())]);
        let claim = client
            .claim_session(&request, "{}")
            .expect("extra claim fields ignored");
        assert_eq!(claim.jwt, "fresh.pairing.token");
        assert_eq!(claim.session.account_id.as_deref(), Some(ACCOUNT_ID));
        assert!(!format!("{claim:?}").contains("server-secret-text"));
        // Consume: the same beside the approver and payload.
        let consume = serde_json::json!({
            "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
            "encrypted_payload": VECTOR_PAYLOAD,
            "consumed_at": 1_900_000,
        });
        let mut client = exchange_client(vec![(200, consume.to_string())]);
        let consume = client
            .consume_session(&request.session_id, token)
            .expect("extra consume fields ignored");
        assert_eq!(consume.approving_device_id, VECTOR_APPROVING_DEVICE_ID);
        assert_eq!(consume.encrypted_payload, VECTOR_PAYLOAD);
    }

    #[test]
    fn verify_privacy_key_rejects_deviant_manifest_shapes() {
        let key = transfer().key;
        // A deviant manifest is an invalid response, never
        // an empty account and never a silent legacy
        // fallback; no second request is made for it.
        for body in [
            "[]",
            r#"{"legacy_encrypted_data":true}"#,
            r#"{"collections":{},"legacy_encrypted_data":true}"#,
            r#"{"collections":[42],"legacy_encrypted_data":false}"#,
            r#"{"collections":[{"revision":1}],"legacy_encrypted_data":false}"#,
            r#"{"collections":[{"collection":42}],"legacy_encrypted_data":false}"#,
            r#"{"collections":[],"legacy_encrypted_data":"yes"}"#,
            r#"{"collections":[]}"#,
        ] {
            let mut client = exchange_client(vec![(200, body.to_owned())]);
            assert_eq!(
                client.verify_privacy_key(&key),
                Err(PairingExchangeError::InvalidResponse),
                "{body}"
            );
            assert_eq!(client.transport.requests.len(), 1, "{body}");
        }
        // A record whose payload is present but not a
        // string, or that is not an object at all, is
        // deviant; absent, null, and empty payloads stay
        // the honest "nothing stored" answer.
        for (record, expected) in [
            (
                serde_json::json!({ "payload": 42 }).to_string(),
                PairingExchangeError::InvalidResponse,
            ),
            (
                serde_json::json!({ "payload": { "ciphertext": "x" } }).to_string(),
                PairingExchangeError::InvalidResponse,
            ),
            ("[]".to_owned(), PairingExchangeError::InvalidResponse),
            (
                serde_json::json!({ "payload": "" }).to_string(),
                PairingExchangeError::VerificationUnavailable,
            ),
            (
                serde_json::json!({ "revision": 0 }).to_string(),
                PairingExchangeError::VerificationUnavailable,
            ),
        ] {
            let mut client = exchange_client(vec![(200, manifest_body()), (200, record)]);
            assert_eq!(client.verify_privacy_key(&key), Err(expected));
        }
    }

    /// A shareable fake for the command flow: one queue
    /// across every client the flow builds (cancel, create,
    /// poll, consume), echoing the registered recipient
    /// back as session records like the server does.
    #[derive(Clone, Default)]
    struct FlowTransport {
        inner: std::sync::Arc<std::sync::Mutex<FlowFake>>,
    }

    #[derive(Default)]
    struct FlowFake {
        requests: Vec<(String, String)>,
        sent: Vec<PairingHttpRequest>,
        responses: std::collections::VecDeque<FlowResponse>,
        created: Option<serde_json::Value>,
    }

    enum FlowResponse {
        Fixed(u16, String),
        CreatedSession,
        Session(Option<String>, bool),
    }

    /// One recorded request: method, URL, headers, body.
    type SentRequest = (String, String, Vec<(String, String)>, Option<String>);

    const HEALTH_OK: &str =
        r#"{"capabilities":{"key_pairing":1,"encrypted_sync":1,"live_sync":1}}"#;

    impl FlowTransport {
        fn queue(&self, responses: Vec<FlowResponse>) {
            self.inner.lock().expect("fake").responses.extend(responses);
        }

        fn requests(&self) -> Vec<(String, String)> {
            self.inner.lock().expect("fake").requests.clone()
        }

        fn sent(&self) -> Vec<SentRequest> {
            self.inner
                .lock()
                .expect("fake")
                .sent
                .iter()
                .map(|request| {
                    (
                        request.method.to_owned(),
                        request.url.clone(),
                        request.headers.clone(),
                        request.body.clone(),
                    )
                })
                .collect()
        }

        fn session_body(&self, account_id: Option<&str>, approved: bool) -> String {
            let fake = self.inner.lock().expect("fake");
            let created = fake.created.as_ref().expect("created session");
            serde_json::json!({
                "version": 1,
                "id": created["id"],
                "account_id": account_id,
                "recipient_public_key": created["recipient_public_key"],
                "recipient_device_id": created["recipient_device_id"],
                "recipient_device_name": created["recipient_device_name"],
                "approving_device_id": approved.then_some(VECTOR_APPROVING_DEVICE_ID),
                "expires_at": 4_102_444_800_000i64,
                "approved": approved,
            })
            .to_string()
        }
    }

    impl PairingTransport for FlowTransport {
        fn send(
            &mut self,
            request: &PairingHttpRequest,
        ) -> Result<PairingHttpResponse, PairingExchangeError> {
            {
                let mut fake = self.inner.lock().expect("fake");
                fake.requests
                    .push((request.method.to_owned(), request.url.clone()));
                fake.sent.push(PairingHttpRequest {
                    method: request.method,
                    url: request.url.clone(),
                    headers: request.headers.clone(),
                    body: request.body.clone(),
                    max_response_bytes: request.max_response_bytes,
                    timeout_secs: request.timeout_secs,
                });
                if request.method == "POST" && request.url.ends_with("/v1/pairing") {
                    fake.created = request
                        .body
                        .as_deref()
                        .and_then(|body| serde_json::from_str(body).ok());
                }
            }
            let response = self
                .inner
                .lock()
                .expect("fake")
                .responses
                .pop_front()
                .ok_or(PairingExchangeError::Transport)?;
            Ok(match response {
                FlowResponse::Fixed(status, body) => PairingHttpResponse {
                    status,
                    body,
                    retry_after_secs: None,
                },
                FlowResponse::CreatedSession => PairingHttpResponse {
                    status: 201,
                    body: self.session_body(None, false),
                    retry_after_secs: None,
                },
                FlowResponse::Session(account_id, approved) => PairingHttpResponse {
                    status: 200,
                    body: self.session_body(account_id.as_deref(), approved),
                    retry_after_secs: None,
                },
            })
        }
    }

    fn flow_action(
        state: &PairingFlowState,
        fake: &FlowTransport,
        action: &str,
        code: Option<&str>,
        origin: Option<&str>,
        invite: Option<bool>,
        account_id: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        flow_action_approver(
            state,
            fake,
            action,
            code,
            origin,
            invite,
            account_id,
            ApproverInputs::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn flow_action_approver(
        state: &PairingFlowState,
        fake: &FlowTransport,
        action: &str,
        code: Option<&str>,
        origin: Option<&str>,
        invite: Option<bool>,
        account_id: Option<&str>,
        approver: ApproverInputs<'_>,
    ) -> Result<serde_json::Value, String> {
        let fake = fake.clone();
        pairing_action_with(
            state,
            action,
            "Phone",
            code,
            origin,
            invite,
            account_id,
            Some("MDEyMzQ1Njc4OTo7PD0-Pw"),
            approver,
            move |_| fake.clone(),
        )
    }

    /// The signed-in approver inputs the renderer passes:
    /// the fixture account token and privacy transfer.
    fn approver_inputs() -> ApproverInputs<'static> {
        ApproverInputs {
            account_token: Some("header.payload.signature"),
            privacy_key: Some("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
            privacy_salt: Some("AAECAwQFBgcICQoLDA0ODw=="),
            username: Some("sync-user"),
        }
    }

    /// The vector request as the QR code the new device
    /// shows, and a claim answer for it that has not
    /// expired yet.
    fn qr_code() -> String {
        create_pairing_qr_payload(&vector_request().request).expect("qr code")
    }

    fn claim_body() -> String {
        format!(
            r#"{{"session":{},"jwt":"fresh.pairing.token"}}"#,
            session_json(Some(ACCOUNT_ID), false).replace("2000000", "4102444800000")
        )
    }

    fn flow_status(
        state: &PairingFlowState,
        fake: &FlowTransport,
    ) -> Result<serde_json::Value, String> {
        let fake = fake.clone();
        pairing_status_with(state, move |_| fake.clone())
    }

    /// Registers a recipient from a fresh invite against
    /// the fake; returns the created value.
    fn register_recipient(state: &PairingFlowState, fake: &FlowTransport) -> serde_json::Value {
        let (_, invite_code) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        fake.queue(vec![
            FlowResponse::Fixed(200, HEALTH_OK.to_owned()),
            FlowResponse::CreatedSession,
        ]);
        flow_action(
            state,
            fake,
            "usePairingCode",
            Some(&invite_code),
            None,
            Some(true),
            None,
        )
        .expect("registered")
    }

    #[test]
    fn create_code_needs_a_sync_account() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        for (origin, account_id) in [
            (None, None),
            (Some(""), Some(ACCOUNT_ID)),
            (Some(ORIGIN), Some("")),
            (Some("http://sync.example.com"), Some(ACCOUNT_ID)),
            (Some(ORIGIN), Some("not-an-account")),
        ] {
            let refused = flow_action(
                &state,
                &fake,
                "createPairingCode",
                None,
                origin,
                None,
                account_id,
            )
            .expect_err("refused");
            assert!(refused.contains("sync account"), "{refused}");
        }
        assert!(fake.requests().is_empty());
        // With both, an invite code the core codec reads
        // back, and no comparison code on this side.
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        assert_eq!(created["state"], "created");
        assert_eq!(created["comparisonCode"], serde_json::Value::Null);
        let invite =
            parse_pairing_invite_payload(created["code"].as_str().expect("code")).expect("invite");
        assert_eq!(invite.origin, ORIGIN);
        assert_eq!(invite.account_id, ACCOUNT_ID);
        // The inviter polls: 404 is the other device not
        // having registered yet, so it waits.
        fake.queue(vec![FlowResponse::Fixed(404, "{}".to_owned())]);
        assert_eq!(
            flow_status(&state, &fake).expect("waiting"),
            serde_json::json!({"state": "waiting", "origin": ORIGIN})
        );
        assert_eq!(
            fake.requests(),
            [(
                "GET".to_owned(),
                format!("{ORIGIN}/v1/pairing/{}", invite.session_id)
            )]
        );
    }

    /// A session record for `session_id` carrying the
    /// vector recipient's key and device, unclaimed unless
    /// `account_id` is given.
    fn invite_session_body(session_id: &str, account_id: Option<&str>) -> String {
        let recipient = vector_request().request;
        serde_json::json!({
            "version": 1,
            "id": session_id,
            "account_id": account_id,
            "recipient_public_key": recipient.recipient_public_key,
            "recipient_device_id": recipient.recipient_device_id,
            "recipient_device_name": recipient.recipient_device_name,
            "approving_device_id": null,
            "expires_at": 4_102_444_800_000i64,
            "approved": false,
        })
        .to_string()
    }

    #[test]
    fn inviter_poll_confirms_then_approver_keeps_the_session() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        let invite =
            parse_pairing_invite_payload(created["code"].as_str().expect("code")).expect("invite");

        // The other device registered: the poll rebuilds
        // its request and shows the comparison code.
        fake.queue(vec![FlowResponse::Fixed(
            200,
            invite_session_body(&invite.session_id, None),
        )]);
        let confirm = flow_status(&state, &fake).expect("confirm");
        assert_eq!(confirm["state"], "confirm");
        assert_eq!(confirm["origin"], ORIGIN);
        assert_eq!(confirm["recipientDeviceName"], "Vector laptop");
        let request =
            parse_pairing_qr_payload(confirm["code"].as_str().expect("code")).expect("request");
        assert_eq!(request.session_id, invite.session_id);
        // The rebuilt request carries the invite's secret
        // (compared, never printed) and the comparison
        // code the recipient device shows.
        assert!(request.pairing_secret == invite.pairing_secret);
        assert_eq!(
            confirm["comparisonCode"].as_str().expect("comparison"),
            pairing_comparison_code(&request).expect("comparison")
        );

        // Approving that code claims and approves the same
        // session; replacing the inviter flow must not
        // cancel it first.
        let claim = format!(
            r#"{{"session":{},"jwt":"fresh.pairing.token"}}"#,
            invite_session_body(&invite.session_id, Some(ACCOUNT_ID))
        );
        fake.queue(vec![
            FlowResponse::Fixed(200, claim),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        let approved = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            confirm["code"].as_str(),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("approved");
        assert_eq!(approved["state"], "approved");
        assert_eq!(
            approved["comparisonCode"], confirm["comparisonCode"],
            "the confirmed code is the approved one"
        );
        let requests = fake.requests();
        let methods: Vec<&str> = requests.iter().map(|(method, _)| method.as_str()).collect();
        assert_eq!(methods, ["GET", "POST", "PUT"], "no DELETE before approve");
    }

    #[test]
    fn approver_invite_match_needs_the_invite_secret_and_account() {
        // A scanned code reusing the invite's session id
        // but carrying another pairing secret is not the
        // invite's request: the invite session is cancelled
        // as replaced (a DELETE goes out before the claim)
        // instead of being kept and sealed under the
        // comparison code derivable from the QR payload.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        let invite =
            parse_pairing_invite_payload(created["code"].as_str().expect("code")).expect("invite");
        let mut scanned = vector_request().request;
        assert_ne!(scanned.pairing_secret, invite.pairing_secret);
        scanned.session_id = invite.session_id.clone();
        let scanned_code = create_pairing_qr_payload(&scanned).expect("scanned code");
        let claim = format!(
            r#"{{"session":{},"jwt":"fresh.pairing.token"}}"#,
            invite_session_body(&invite.session_id, Some(ACCOUNT_ID))
        );
        fake.queue(vec![
            FlowResponse::Fixed(200, "{}".to_owned()),
            FlowResponse::Fixed(200, claim),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        let approved = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&scanned_code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("approved as a scanned code");
        assert_eq!(approved["state"], "approved");
        let methods: Vec<String> = fake
            .requests()
            .into_iter()
            .map(|(method, _)| method)
            .collect();
        assert_eq!(methods, ["DELETE", "POST", "PUT"]);

        // The invite's own request claimed under another
        // account than the invite named seals and approves
        // nothing, even when the renderer named no account.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        let invite =
            parse_pairing_invite_payload(created["code"].as_str().expect("code")).expect("invite");
        fake.queue(vec![FlowResponse::Fixed(
            200,
            invite_session_body(&invite.session_id, None),
        )]);
        let confirm = flow_status(&state, &fake).expect("confirm");
        let claim = format!(
            r#"{{"session":{},"jwt":"fresh.pairing.token"}}"#,
            invite_session_body(
                &invite.session_id,
                Some("0198e2d4-8ad2-7f73-8d6e-4f076707ce26"),
            )
        );
        fake.queue(vec![FlowResponse::Fixed(200, claim)]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            confirm["code"].as_str(),
            Some(ORIGIN),
            Some(false),
            None,
            approver_inputs(),
        )
        .expect_err("claimed for another account");
        assert!(refused.contains("changed"), "{refused}");
        let methods: Vec<String> = fake
            .requests()
            .into_iter()
            .map(|(method, _)| method)
            .collect();
        assert_eq!(methods, ["GET", "POST"], "no approve PUT");
    }

    #[test]
    fn inviter_poll_changed_or_expired_cancels_and_clears() {
        // A session already claimed by an account is not
        // this invite's to confirm: it is deleted and the
        // flow clears.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        let invite =
            parse_pairing_invite_payload(created["code"].as_str().expect("code")).expect("invite");
        fake.queue(vec![
            FlowResponse::Fixed(
                200,
                invite_session_body(&invite.session_id, Some(ACCOUNT_ID)),
            ),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        let refused = flow_status(&state, &fake).expect_err("changed");
        assert!(refused.contains("changed"), "{refused}");
        assert!(!refused.contains(&invite.pairing_secret));
        assert_eq!(
            fake.requests().last().map(|(method, _)| method.as_str()),
            Some("DELETE")
        );
        assert!(flow_status(&state, &fake)
            .expect_err("cleared")
            .contains("No pairing session"));

        // Nobody registers before the invite TTL: the poll
        // stops waiting, cancels, and clears, reporting
        // the expiry instead of polling a dead invite.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        fake.queue(vec![FlowResponse::Fixed(404, "{}".to_owned())]);
        let fake_clone = fake.clone();
        let refused = pairing_status_at(&state, now_ms() + INVITE_TTL_MS as i64 + 1, move |_| {
            fake_clone.clone()
        })
        .expect_err("expired");
        assert!(refused.contains("expired"), "{refused}");
        assert_eq!(
            fake.requests()
                .iter()
                .map(|(method, _)| method.as_str())
                .collect::<Vec<_>>(),
            ["DELETE"],
            "swept and cancelled, never polled"
        );
        assert!(flow_status(&state, &fake)
            .expect_err("cleared")
            .contains("No pairing session"));
    }

    #[test]
    fn inviter_cancel_deletes_the_registered_session() {
        // The invited device registered and the poll
        // landed at confirm; cancelling there deletes
        // the session with the server (the source
        // `releaseInvite`) instead of leaving it
        // approvable, and clears the flow.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        let invite =
            parse_pairing_invite_payload(created["code"].as_str().expect("code")).expect("invite");
        fake.queue(vec![FlowResponse::Fixed(
            200,
            invite_session_body(&invite.session_id, None),
        )]);
        assert_eq!(
            flow_status(&state, &fake).expect("confirm")["state"],
            "confirm"
        );

        // A cancel naming another origin restores the
        // invite untouched: the next poll confirms again.
        assert!(flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some("https://other.example.com"),
            None,
            None,
        )
        .is_err());
        fake.queue(vec![FlowResponse::Fixed(
            200,
            invite_session_body(&invite.session_id, None),
        )]);
        assert_eq!(
            flow_status(&state, &fake).expect("confirm")["state"],
            "confirm"
        );

        fake.queue(vec![FlowResponse::Fixed(200, "{}".to_owned())]);
        let cancelled = flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("cancelled");
        assert_eq!(cancelled["state"], "cancelled");
        assert_eq!(cancelled["origin"], ORIGIN);
        assert!(!cancelled.to_string().contains(&invite.pairing_secret));
        let requests = fake.requests();
        let (method, url) = requests.last().expect("delete");
        assert_eq!(method, "DELETE");
        assert!(url.ends_with(&invite.session_id), "{url}");
        assert!(flow_status(&state, &fake)
            .expect_err("cleared")
            .contains("No pairing session"));
    }

    /// One encrypted sync envelope as the source writes
    /// it, sealed under key bytes `key_start..key_start+32`
    /// (the fixture transfer key is 0..32) over `document`
    /// padded with spaces.
    fn sync_payload(version: u64, aad: &[u8], document: &str, key_start: u8) -> String {
        sync_payload_compressed(version, aad, document.as_bytes(), key_start, false)
    }

    fn sync_payload_compressed(
        version: u64,
        aad: &[u8],
        plaintext: &[u8],
        key_start: u8,
        compressed: bool,
    ) -> String {
        let key: [u8; AES_256_KEY_BYTES] = std::array::from_fn(|index| key_start + index as u8);
        let iv: [u8; IV_BYTES] = std::array::from_fn(|index| 12 + index as u8);
        let mut padded = plaintext.to_vec();
        padded.resize(128, b' ');
        let sealed = aes256_gcm_seal(&key, &iv, aad, &padded).expect("seal");
        let mut envelope = serde_json::json!({
            "version": version,
            "kdf": {
                "name": "PBKDF2",
                "hash": "SHA-256",
                "iterations": 600_000,
                "salt": "AAECAwQFBgcICQoLDA0ODw==",
            },
            "cipher": { "name": "AES-GCM", "iv": bytes_to_base64(&iv) },
            "ciphertext": bytes_to_base64(&sealed),
        });
        if compressed {
            envelope["compression"] = serde_json::json!({ "name": "gzip" });
        }
        envelope.to_string()
    }

    fn collection_payload() -> String {
        sync_payload(
            2,
            b"OpenTubeX encrypted sync v2\ncollection:subscriptions",
            r#"{"version":2,"data":[]}"#,
            0,
        )
    }

    fn manifest_body() -> String {
        serde_json::json!({
            "collections": [{ "collection": "subscriptions", "revision": 1 }],
            "legacy_encrypted_data": false,
        })
        .to_string()
    }

    #[test]
    fn verify_privacy_key_opens_the_first_collection() {
        let mut client = exchange_client(vec![
            (200, manifest_body()),
            (
                200,
                serde_json::json!({ "revision": 1, "payload": collection_payload() }).to_string(),
            ),
        ]);
        client
            .verify_privacy_key(&transfer().key)
            .expect("verified");
        let requests = &client.transport.requests;
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].url, format!("{ORIGIN}/v1/encrypted_sync"));
        assert_eq!(
            requests[1].url,
            format!("{ORIGIN}/v1/encrypted_sync/subscriptions?since=0")
        );
        // The transfer token authenticates; no pairing
        // token rides along, and the manifest and the
        // collection download get the encrypted-sync cap
        // and timeout, not the pairing record's.
        assert_eq!(
            requests[0].max_response_bytes,
            MAX_ENCRYPTED_SYNC_RESPONSE_BYTES
        );
        assert_eq!(requests[0].timeout_secs, ENCRYPTED_SYNC_TIMEOUT_SECS);
        assert!(requests[1]
            .headers
            .contains(&("Authorization".to_owned(), transfer().token)));
        assert!(!requests[1]
            .headers
            .iter()
            .any(|(name, _)| name == "X-Pairing-Token"));
        assert_eq!(
            requests[1].max_response_bytes,
            MAX_ENCRYPTED_SYNC_RESPONSE_BYTES
        );
        assert_eq!(requests[1].timeout_secs, ENCRYPTED_SYNC_TIMEOUT_SECS);
    }

    #[test]
    fn verify_privacy_key_refuses_wrong_key_and_bad_shapes() {
        let key = transfer().key;
        // Sealed under another key, sealed for another
        // collection, a newer envelope version, and an
        // uncompressed document without `data` all refuse
        // as a mismatch, never as verified.
        for payload in [
            sync_payload(
                2,
                b"OpenTubeX encrypted sync v2\ncollection:subscriptions",
                r#"{"version":2,"data":[]}"#,
                32,
            ),
            sync_payload(
                2,
                b"OpenTubeX encrypted sync v2\ncollection:history",
                r#"{"version":2,"data":[]}"#,
                0,
            ),
            sync_payload(
                3,
                b"OpenTubeX encrypted sync v2\ncollection:subscriptions",
                r#"{"version":3,"data":[]}"#,
                0,
            ),
            sync_payload(
                2,
                b"OpenTubeX encrypted sync v2\ncollection:subscriptions",
                r#"{"version":2}"#,
                0,
            ),
        ] {
            let mut client = exchange_client(vec![
                (200, manifest_body()),
                (
                    200,
                    serde_json::json!({ "revision": 1, "payload": payload }).to_string(),
                ),
            ]);
            assert_eq!(
                client.verify_privacy_key(&key),
                Err(PairingExchangeError::PrivacyKeyMismatch)
            );
        }
        // A compressed payload verifies on its tag alone;
        // the shell does not inflate it.
        let compressed = sync_payload_compressed(
            2,
            b"OpenTubeX encrypted sync v2\ncollection:subscriptions",
            &[0x1f, 0x8b, 1, 2, 3],
            0,
            true,
        );
        let mut client = exchange_client(vec![
            (200, manifest_body()),
            (
                200,
                serde_json::json!({ "revision": 1, "payload": compressed }).to_string(),
            ),
        ]);
        client.verify_privacy_key(&key).expect("compressed");
        // No collection payload, and no encrypted data at
        // all, are unavailable rather than verified.
        for responses in [
            vec![
                (200, manifest_body()),
                (
                    200,
                    serde_json::json!({ "revision": 0, "payload": null }).to_string(),
                ),
            ],
            vec![(
                200,
                serde_json::json!({ "collections": [], "legacy_encrypted_data": false })
                    .to_string(),
            )],
            vec![
                (
                    200,
                    serde_json::json!({ "collections": [], "legacy_encrypted_data": true })
                        .to_string(),
                ),
                (200, serde_json::json!({ "payload": null }).to_string()),
            ],
        ] {
            let mut client = exchange_client(responses);
            assert_eq!(
                client.verify_privacy_key(&key),
                Err(PairingExchangeError::VerificationUnavailable)
            );
        }
        // A server-named collection cannot walk the path.
        let mut client = exchange_client(vec![(
            200,
            serde_json::json!({
                "collections": [{ "collection": "../pairing", "revision": 1 }],
                "legacy_encrypted_data": false,
            })
            .to_string(),
        )]);
        assert_eq!(
            client.verify_privacy_key(&key),
            Err(PairingExchangeError::InvalidResponse)
        );
        assert_eq!(client.transport.requests.len(), 1);
    }

    #[test]
    fn verify_privacy_key_falls_back_to_the_legacy_document() {
        let legacy = sync_payload(
            1,
            b"OpenTubeX encrypted sync v1",
            r#"{"version":1,"subscriptions":[]}"#,
            0,
        );
        let mut client = exchange_client(vec![
            (
                200,
                serde_json::json!({ "collections": [], "legacy_encrypted_data": true }).to_string(),
            ),
            (200, serde_json::json!({ "payload": legacy }).to_string()),
        ]);
        client
            .verify_privacy_key(&transfer().key)
            .expect("legacy verified");
        assert_eq!(
            client.transport.requests[1].url,
            format!("{ORIGIN}/v1/encrypted_sync/legacy")
        );
    }

    #[test]
    fn invite_recipient_waits_then_pairs() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        // No session yet: status refuses honestly.
        assert!(flow_status(&state, &fake).is_err());

        let created = register_recipient(&state, &fake);
        assert_eq!(created["state"], "created");
        let comparison = created["comparisonCode"].as_str().expect("comparison");
        assert_eq!(comparison.len(), 6);
        let request =
            parse_pairing_qr_payload(created["code"].as_str().expect("code")).expect("qr");
        assert_eq!(request.origin, ORIGIN);
        assert_eq!(request.recipient_device_name, "Phone");
        assert_eq!(
            fake.requests(),
            [
                ("GET".to_owned(), format!("{ORIGIN}/health")),
                ("POST".to_owned(), format!("{ORIGIN}/v1/pairing")),
            ]
        );

        fake.queue(vec![FlowResponse::Session(None, false)]);
        let waiting = flow_status(&state, &fake).expect("waiting");
        assert_eq!(
            waiting,
            serde_json::json!({"state": "waiting", "origin": ORIGIN})
        );

        // Approve: seal the transfer to the QR request with
        // the comparison code inside, as the approver does.
        let bound = bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound");
        let mut privacy = transfer();
        privacy.verification_code = comparison.to_owned();
        let payload = encrypt_pairing_key(
            &mut ShellHpke,
            &mut FixedEntropy(7),
            &bound,
            VECTOR_APPROVING_DEVICE_ID,
            &privacy,
        )
        .expect("sealed");
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(
                200,
                serde_json::json!({
                    "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
                    "encrypted_payload": payload,
                })
                .to_string(),
            ),
            // The transferred key is verified against the
            // account's first collection before pairing
            // completes (the source's `verifyPrivacyKey`).
            FlowResponse::Fixed(200, manifest_body()),
            FlowResponse::Fixed(
                200,
                serde_json::json!({ "revision": 1, "payload": collection_payload() }).to_string(),
            ),
        ]);
        let paired = flow_status(&state, &fake).expect("paired");
        let sent = fake.sent();
        assert_eq!(
            sent.last().map(|(_, url, _, _)| url.as_str()),
            Some(format!("{ORIGIN}/v1/encrypted_sync/subscriptions?since=0").as_str())
        );
        assert!(sent
            .last()
            .expect("verification request")
            .2
            .contains(&("Authorization".to_owned(), privacy.token.clone())));
        assert_eq!(paired["state"], "paired");
        assert_eq!(paired["origin"], ORIGIN);
        assert_eq!(paired["recipientDeviceId"], "MDEyMzQ1Njc4OTo7PD0-Pw");
        assert_eq!(paired["recipientDeviceName"], "Phone");
        assert_eq!(paired["transfer"]["username"], privacy.username);
        assert_eq!(paired["transfer"]["token"], privacy.token);
        assert_eq!(paired["transfer"]["key"], privacy.key);
        assert_eq!(paired["transfer"]["salt"], privacy.salt);
        assert_eq!(paired["transfer"]["verificationCode"], comparison);
        // The flow is cleared after pairing.
        assert!(flow_status(&state, &fake).is_err());
    }

    #[test]
    fn invite_recipient_refuses_a_key_that_opens_nothing() {
        // The transfer seals fine and the comparison code
        // matches, but its privacy key is not the key the
        // account's collection was sealed under: pairing
        // refuses instead of saving that key, and the
        // error carries neither key nor token.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = register_recipient(&state, &fake);
        let comparison = created["comparisonCode"].as_str().expect("comparison");
        let request =
            parse_pairing_qr_payload(created["code"].as_str().expect("code")).expect("qr");
        let bound = bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound");
        let mut privacy = transfer();
        privacy.verification_code = comparison.to_owned();
        let payload = encrypt_pairing_key(
            &mut ShellHpke,
            &mut FixedEntropy(7),
            &bound,
            VECTOR_APPROVING_DEVICE_ID,
            &privacy,
        )
        .expect("sealed");
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(
                200,
                serde_json::json!({
                    "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
                    "encrypted_payload": payload,
                })
                .to_string(),
            ),
            FlowResponse::Fixed(200, manifest_body()),
            FlowResponse::Fixed(
                200,
                serde_json::json!({
                    "revision": 1,
                    "payload": sync_payload(
                        2,
                        b"OpenTubeX encrypted sync v2\ncollection:subscriptions",
                        r#"{"version":2,"data":[]}"#,
                        32,
                    ),
                })
                .to_string(),
            ),
        ]);
        let refused = flow_status(&state, &fake).expect_err("unverified key");
        assert!(refused.contains("does not open"), "{refused}");
        assert!(!refused.contains(&privacy.key));
        assert!(!refused.contains(&privacy.token));

        // The session was already consumed when verification
        // failed, so the flow is gone: a later poll must not
        // consume the spent session again and pair under a
        // payload swapped in after the refusal, even one
        // that would verify. Nothing is sent either.
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(
                200,
                serde_json::json!({
                    "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
                    "encrypted_payload": payload,
                })
                .to_string(),
            ),
            FlowResponse::Fixed(200, manifest_body()),
            FlowResponse::Fixed(
                200,
                serde_json::json!({ "revision": 1, "payload": collection_payload() }).to_string(),
            ),
        ]);
        let sent_before = fake.requests().len();
        let gone = flow_status(&state, &fake).expect_err("flow cleared after consume");
        assert!(gone.contains("No pairing session"), "{gone}");
        assert_eq!(fake.requests().len(), sent_before);
    }

    #[test]
    fn invite_recipient_refuses_a_swapped_approver() {
        // The session record names one approving device,
        // but the consume answer hands over a transfer
        // sealed by another (whoever saw the code, under
        // their own account: it would open, carry the
        // comparison code, and verify). Pairing refuses
        // before opening it, sends no verification
        // request, and clears the spent flow.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = register_recipient(&state, &fake);
        let comparison = created["comparisonCode"].as_str().expect("comparison");
        let request =
            parse_pairing_qr_payload(created["code"].as_str().expect("code")).expect("qr");
        let bound = bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound");
        let mut privacy = transfer();
        privacy.verification_code = comparison.to_owned();
        let swapped_approver = bytes_to_base64_url(&[9u8; 16]);
        assert_ne!(swapped_approver, VECTOR_APPROVING_DEVICE_ID);
        let payload = encrypt_pairing_key(
            &mut ShellHpke,
            &mut FixedEntropy(7),
            &bound,
            &swapped_approver,
            &privacy,
        )
        .expect("sealed");
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(
                200,
                serde_json::json!({
                    "approving_device_id": swapped_approver,
                    "encrypted_payload": payload,
                })
                .to_string(),
            ),
            FlowResponse::Fixed(200, manifest_body()),
            FlowResponse::Fixed(
                200,
                serde_json::json!({ "revision": 1, "payload": collection_payload() }).to_string(),
            ),
        ]);
        let sent_before = fake.requests().len();
        let refused = flow_status(&state, &fake).expect_err("swapped approver");
        assert!(refused.contains("changed on the sync server"), "{refused}");
        assert!(!refused.contains(&privacy.key));
        assert!(!refused.contains(&privacy.token));
        // Only the poll and the consume went out; the
        // verification answers stay queued, unsent to.
        assert_eq!(fake.requests().len(), sent_before + 2);
        let gone = flow_status(&state, &fake).expect_err("flow cleared after consume");
        assert!(gone.contains("No pairing session"), "{gone}");
        assert_eq!(fake.requests().len(), sent_before + 2);
    }

    #[test]
    fn recipient_poll_changed_session_cancels_and_clears() {
        // A session claimed by another account than the
        // invite's is not this flow's to consume: the poll
        // refuses, deletes the session with the server
        // best-effort so it cannot still be approved under
        // that account, and clears the flow instead of
        // restoring it for a later poll to pair under a
        // record swapped back to a matching approval. The
        // inviter poll already cancels and clears on its
        // changed session; a transient failure still
        // restores, as the deviant-consume test covers.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = register_recipient(&state, &fake);
        let request =
            parse_pairing_qr_payload(created["code"].as_str().expect("code")).expect("qr");
        fake.queue(vec![
            FlowResponse::Session(
                Some("0198e2d4-8ad2-7f73-8d6e-4f076707ce26".to_owned()),
                false,
            ),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        let refused = flow_status(&state, &fake).expect_err("other account");
        assert!(refused.contains("changed on the sync server"), "{refused}");
        assert!(!refused.contains(&request.pairing_secret));
        let requests = fake.requests();
        let (method, url) = requests.last().expect("delete");
        assert_eq!(method, "DELETE");
        assert!(url.ends_with(&request.session_id), "{url}");
        let sent = fake.requests().len();
        let gone = flow_status(&state, &fake).expect_err("flow cleared");
        assert!(gone.contains("No pairing session"), "{gone}");
        assert_eq!(fake.requests().len(), sent);

        // A receiver session approved with no claiming
        // account is the same changed shape: never
        // consumed, cancelled, and cleared instead of
        // restored.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_receiver(&state, &fake);
        fake.queue(vec![
            FlowResponse::Session(None, true),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        let refused = flow_status(&state, &fake).expect_err("approved unclaimed");
        assert!(refused.contains("changed on the sync server"), "{refused}");
        assert_eq!(
            fake.requests().last().map(|(method, _)| method.as_str()),
            Some("DELETE")
        );
        assert!(flow_status(&state, &fake)
            .expect_err("flow cleared")
            .contains("No pairing session"));

        // The invite recipient is the same shape, not an
        // exception: its inviting account must not stand
        // in for the missing claim and let the poll
        // consume an approval no account made.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_recipient(&state, &fake);
        fake.queue(vec![
            FlowResponse::Session(None, true),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        let refused = flow_status(&state, &fake).expect_err("invite approved unclaimed");
        assert!(refused.contains("changed on the sync server"), "{refused}");
        let requests = fake.requests();
        let methods: Vec<&str> = requests.iter().map(|(method, _)| method.as_str()).collect();
        assert_eq!(methods, ["GET", "POST", "GET", "DELETE"]);
        assert!(flow_status(&state, &fake)
            .expect_err("flow cleared")
            .contains("No pairing session"));
    }

    /// Registers this device as a receiver showing its
    /// own code against the fake; returns the created
    /// value.
    fn register_receiver(state: &PairingFlowState, fake: &FlowTransport) -> serde_json::Value {
        fake.queue(vec![
            FlowResponse::Fixed(200, HEALTH_OK.to_owned()),
            FlowResponse::CreatedSession,
        ]);
        flow_action(
            state,
            fake,
            "createReceiverPairingCode",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("registered")
    }

    /// Queues an approved receiver session whose sealed
    /// transfer carries `verification`, plus the
    /// `verifyPrivacyKey` collection that opens under it.
    fn queue_approved_receiver(
        fake: &FlowTransport,
        created: &serde_json::Value,
        verification: &str,
    ) {
        let request =
            parse_pairing_qr_payload(created["code"].as_str().expect("code")).expect("qr");
        let bound = bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound");
        let mut privacy = transfer();
        privacy.verification_code = verification.to_owned();
        let payload = encrypt_pairing_key(
            &mut ShellHpke,
            &mut FixedEntropy(7),
            &bound,
            VECTOR_APPROVING_DEVICE_ID,
            &privacy,
        )
        .expect("sealed");
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(
                200,
                serde_json::json!({
                    "approving_device_id": VECTOR_APPROVING_DEVICE_ID,
                    "encrypted_payload": payload,
                })
                .to_string(),
            ),
            FlowResponse::Fixed(200, manifest_body()),
            FlowResponse::Fixed(
                200,
                serde_json::json!({ "revision": 1, "payload": collection_payload() }).to_string(),
            ),
        ]);
    }

    #[test]
    fn receiver_qr_waits_verifies_then_confirms_before_pairing() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        // No normalized https origin, no session and
        // nothing sent.
        for origin in [
            None,
            Some(""),
            Some("http://sync.example.com"),
            Some("https://sync.example.com/"),
        ] {
            assert!(flow_action(
                &state,
                &fake,
                "createReceiverPairingCode",
                None,
                origin,
                None,
                None,
            )
            .is_err());
        }
        assert!(fake.requests().is_empty());

        let created = register_receiver(&state, &fake);
        assert_eq!(created["state"], "created");
        // A receiver showing its own code displays no
        // comparison code, as in the source; the code to
        // confirm arrives inside the sealed transfer.
        assert_eq!(created["comparisonCode"], serde_json::Value::Null);
        let request =
            parse_pairing_qr_payload(created["code"].as_str().expect("code")).expect("qr");
        let comparison = pairing_comparison_code(&request).expect("comparison");
        // The approver's fresh random code, deliberately
        // not the code derivable from the QR payload.
        let verification = if comparison == "042731" {
            "042732"
        } else {
            "042731"
        };
        // Confirming before approval refuses and keeps
        // the waiting session.
        assert!(flow_action(
            &state,
            &fake,
            "confirmReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .is_err());
        fake.queue(vec![FlowResponse::Session(None, false)]);
        assert_eq!(
            flow_status(&state, &fake).expect("waiting")["state"],
            "waiting"
        );
        // Claimed but not yet approved also waits.
        fake.queue(vec![FlowResponse::Session(
            Some(ACCOUNT_ID.to_owned()),
            false,
        )]);
        assert_eq!(
            flow_status(&state, &fake).expect("waiting")["state"],
            "waiting"
        );

        // Approved: the transfer opens and its privacy
        // key verifies, but pairing does not complete
        // until the user confirms the code; the verify
        // reply carries no transfer secret.
        queue_approved_receiver(&fake, &created, verification);
        let verify = flow_status(&state, &fake).expect("verify");
        assert_eq!(verify["state"], "verify");
        assert_eq!(verify["origin"], ORIGIN);
        assert_eq!(verify["comparisonCode"], verification);
        assert!(verify.get("transfer").is_none());
        // A confirm for another origin refuses and keeps
        // the held transfer.
        assert!(flow_action(
            &state,
            &fake,
            "confirmReceiverPairing",
            None,
            Some("https://other.example.com"),
            None,
            None,
        )
        .is_err());
        let paired = flow_action(
            &state,
            &fake,
            "confirmReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("paired");
        assert_eq!(paired["state"], "paired");
        assert_eq!(paired["transfer"]["verificationCode"], verification);
        assert_eq!(paired["transfer"]["key"], transfer().key);
        assert!(flow_status(&state, &fake).is_err());
    }

    #[test]
    fn receiver_qr_cancel_discards_waiting_and_verified_flows() {
        // Cancelling while waiting cancels the session
        // with the server.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_receiver(&state, &fake);
        fake.queue(vec![FlowResponse::Fixed(200, "{}".to_owned())]);
        let cancelled = flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("cancelled");
        assert_eq!(cancelled["state"], "cancelled");
        assert_eq!(
            fake.requests().last().map(|(method, _)| method.as_str()),
            Some("DELETE")
        );
        assert!(flow_status(&state, &fake).is_err());

        // Cancelling at the verify stage drops the held
        // transfer; a later confirm finds nothing.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = register_receiver(&state, &fake);
        queue_approved_receiver(&fake, &created, "042731");
        assert_eq!(
            flow_status(&state, &fake).expect("verify")["state"],
            "verify"
        );
        let cancelled = flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("cancelled");
        assert_eq!(cancelled["state"], "cancelled");
        assert!(flow_action(
            &state,
            &fake,
            "confirmReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .is_err());
    }

    #[test]
    fn deviant_consume_answer_clears_the_flow_instead_of_reconsuming() {
        // The server answered the consume with a 2xx body
        // that is not the transfer record, so the session
        // may already be spent server-side: the flow is
        // cleared, and a later poll cannot consume the
        // session again under a payload swapped in after
        // that answer. A consume the server refused with
        // a status may never have applied, so that flow
        // waits and the next poll can still complete it.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_receiver(&state, &fake);
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(200, "{}".to_owned()),
        ]);
        assert!(flow_status(&state, &fake).is_err());
        let requests = fake.requests().len();
        assert!(flow_status(&state, &fake).is_err());
        assert_eq!(fake.requests().len(), requests);

        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let created = register_receiver(&state, &fake);
        fake.queue(vec![
            FlowResponse::Session(Some(ACCOUNT_ID.to_owned()), true),
            FlowResponse::Fixed(503, "busy".to_owned()),
        ]);
        assert!(flow_status(&state, &fake).is_err());
        queue_approved_receiver(&fake, &created, "042731");
        assert_eq!(
            flow_status(&state, &fake).expect("verify")["state"],
            "verify"
        );
    }

    #[test]
    fn receiver_confirm_after_session_expiry_drops_the_transfer() {
        // The verified transfer waits only until the
        // consumed session's expiry: a confirm after it
        // hands nothing over, names no secret, and clears
        // the flow, so a stale approval cannot join this
        // device to the account. Cancelling after expiry
        // still just drops the held transfer.
        let held = |expires_at_ms: i64| {
            let state = PairingFlowState::default();
            state.finish(Some(PairingFlow::ReceiverConfirm(Box::new(
                ReceiverConfirmFlow {
                    origin: ORIGIN.to_owned(),
                    recipient_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
                    recipient_device_name: "Phone".to_owned(),
                    expires_at_ms,
                    transfer: transfer(),
                },
            ))));
            state
        };
        let fake = FlowTransport::default();
        let state = held(now_ms() - 1);
        let refused = flow_action(
            &state,
            &fake,
            "confirmReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect_err("expired confirm");
        assert!(refused.contains("expired"), "{refused}");
        assert!(!refused.contains(&transfer().key));
        assert!(!refused.contains(&transfer().token));
        assert!(fake.requests().is_empty());
        // Cleared, not kept for a later confirm.
        assert!(flow_action(
            &state,
            &fake,
            "confirmReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .is_err());
        let state = held(now_ms() - 1);
        assert_eq!(
            flow_action(
                &state,
                &fake,
                "cancelReceiverPairing",
                None,
                Some(ORIGIN),
                None,
                None,
            )
            .expect("cancelled")["state"],
            "cancelled"
        );
    }

    #[test]
    fn recipient_poll_past_session_expiry_clears_instead_of_waiting() {
        // A transient poll failure (404 included) that
        // lands past the session expiry restores nothing:
        // the private key and recipient token drop with
        // the flow, the session is cancelled best-effort,
        // and the renderer hears expired, not a transient
        // refusal it would keep polling through.
        for status in [404, 503] {
            let state = PairingFlowState::default();
            let fake = FlowTransport::default();
            register_recipient(&state, &fake);
            let expires_at_ms = now_ms() - 1;
            match &mut *state.inner.lock().expect("state") {
                Some(PairingFlow::Recipient(flow)) => flow.expires_at_ms = expires_at_ms,
                _ => panic!("recipient flow"),
            }
            fake.queue(vec![
                FlowResponse::Fixed(status, "{}".to_owned()),
                FlowResponse::Fixed(200, "{}".to_owned()),
            ]);
            let fake_clone = fake.clone();
            // The poll clock starts before the deadline;
            // the failure lands after it.
            let refused =
                pairing_status_at(&state, expires_at_ms - 1_000, move |_| fake_clone.clone())
                    .expect_err("expired");
            assert!(refused.contains("expired"), "{refused}");
            assert_eq!(
                fake.requests()
                    .iter()
                    .map(|(method, _)| method.as_str())
                    .collect::<Vec<_>>(),
                ["GET", "POST", "GET", "DELETE"]
            );
            assert!(state.inner.lock().expect("state").is_none());
            let sent = fake.requests().len();
            assert!(flow_status(&state, &fake)
                .expect_err("cleared")
                .contains("No pairing session"));
            assert_eq!(fake.requests().len(), sent);
        }

        // Already past expiry when the poll starts: swept
        // and cancelled without polling the dead session.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_recipient(&state, &fake);
        match &mut *state.inner.lock().expect("state") {
            Some(PairingFlow::Recipient(flow)) => flow.expires_at_ms = now_ms() - 1,
            _ => panic!("recipient flow"),
        }
        fake.queue(vec![FlowResponse::Fixed(200, "{}".to_owned())]);
        let refused = flow_status(&state, &fake).expect_err("expired");
        assert!(refused.contains("expired"), "{refused}");
        assert_eq!(
            fake.requests()
                .iter()
                .map(|(method, _)| method.as_str())
                .collect::<Vec<_>>(),
            ["GET", "POST", "DELETE"]
        );
        assert!(state.inner.lock().expect("state").is_none());
    }

    #[test]
    fn expired_held_flows_are_swept_by_status_and_action() {
        // A receiver confirm past its session expiry is
        // swept by a status poll, not held until a
        // confirm happens to arrive, and reported expired
        // instead of "no session waiting".
        let state = PairingFlowState::default();
        state.finish(Some(PairingFlow::ReceiverConfirm(Box::new(
            ReceiverConfirmFlow {
                origin: ORIGIN.to_owned(),
                recipient_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
                recipient_device_name: "Phone".to_owned(),
                expires_at_ms: now_ms() - 1,
                transfer: transfer(),
            },
        ))));
        let fake = FlowTransport::default();
        let refused = flow_status(&state, &fake).expect_err("expired confirm");
        assert!(refused.contains("expired"), "{refused}");
        assert!(!refused.contains(&transfer().key));
        assert!(!refused.contains(&transfer().token));
        assert!(fake.requests().is_empty());
        assert!(state.inner.lock().expect("state").is_none());

        // The same for a kept approver claim: status
        // sweeps it, and an unrelated action sweeps it
        // and proceeds instead of holding the fresh token
        // and privacy key past the deadline.
        let held_claim = || {
            let state = PairingFlowState::default();
            let inputs = approver_inputs();
            state.finish(Some(PairingFlow::Approver(Box::new(ApproverFlow {
                bound: vector_request(),
                approving_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
                verification_code: "123456".to_owned(),
                token: "fresh.pairing.token".to_owned(),
                username: inputs.username.expect("username").to_owned(),
                privacy_key: inputs.privacy_key.expect("key").to_owned(),
                privacy_salt: inputs.privacy_salt.expect("salt").to_owned(),
                expires_at_ms: 1,
                encrypted_payload: None,
                approve_uncertain: false,
            }))));
            state
        };
        let state = held_claim();
        let refused = flow_status(&state, &fake).expect_err("expired claim");
        assert!(refused.contains("expired"), "{refused}");
        assert!(fake.requests().is_empty());
        assert!(state.inner.lock().expect("state").is_none());

        let state = held_claim();
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created after sweeping the claim");
        assert_eq!(created["state"], "created");
        assert!(matches!(
            &*state.inner.lock().expect("state"),
            Some(PairingFlow::Inviter { .. })
        ));

        // An invite poll whose transient failure lands
        // past the TTL likewise restores nothing.
        let fake_clone = fake.clone();
        fake.queue(vec![FlowResponse::Fixed(503, "busy".to_owned())]);
        let refused = pairing_status_at(&state, now_ms() + INVITE_TTL_MS as i64 + 1, move |_| {
            fake_clone.clone()
        })
        .expect_err("expired invite");
        assert!(refused.contains("expired"), "{refused}");
        assert_eq!(
            fake.requests()
                .iter()
                .map(|(method, _)| method.as_str())
                .collect::<Vec<_>>(),
            ["DELETE"],
            "swept and cancelled, never polled"
        );
        assert!(state.inner.lock().expect("state").is_none());
    }

    #[test]
    fn approver_unknown_and_bad_code_refuse_without_touching_the_flow() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_recipient(&state, &fake);
        // Approving without the signed-in account inputs
        // refuses by name, unknown actions without echoing
        // input, a bad invite as invalid.
        assert_eq!(
            flow_action(
                &state,
                &fake,
                "usePairingCode",
                Some(&qr_code()),
                Some(ORIGIN),
                Some(false),
                None
            ),
            Err(PAIRING_UNAVAILABLE.to_owned())
        );
        assert_eq!(
            flow_action(
                &state,
                &fake,
                "usePairingCode",
                Some(&qr_code()),
                Some(ORIGIN),
                None,
                None
            ),
            Err(PAIRING_UNAVAILABLE.to_owned())
        );
        assert_eq!(
            flow_action(&state, &fake, "dropTables", None, None, None, None),
            Err("unknown pairing action".to_owned())
        );
        assert_eq!(
            flow_action(
                &state,
                &fake,
                "usePairingCode",
                Some("not a code"),
                None,
                Some(true),
                None
            ),
            Err(INVALID_PAIRING_CODE_MESSAGE.to_owned())
        );
        // The waiting recipient survived every refusal.
        fake.queue(vec![FlowResponse::Session(None, false)]);
        assert_eq!(
            flow_status(&state, &fake).expect("waiting")["state"],
            "waiting"
        );
    }

    #[test]
    fn aes256_gcm_matches_published_vectors() {
        // AES-256-GCM with zero key and IV over empty
        // plaintext and additional data is the tag alone
        // (Node WebCrypto-equivalent `aes-256-gcm`).
        assert_eq!(
            aes256_gcm_seal(&[0u8; AES_256_KEY_BYTES], &[0u8; IV_BYTES], &[], &[]).expect("seal"),
            [
                0x53, 0x0f, 0x8a, 0xfb, 0xc7, 0x45, 0x36, 0xb9, 0xa9, 0x63, 0xb4, 0xf1, 0xc4, 0xcb,
                0x73, 0x8b,
            ]
        );
        // Open is seal's inverse and refuses a flipped
        // tag, ciphertext, or additional-data byte.
        let key: [u8; AES_256_KEY_BYTES] = std::array::from_fn(|index| index as u8);
        let sealed =
            aes256_gcm_seal(&key, &[7u8; IV_BYTES], b"context", b"document").expect("seal");
        assert_eq!(
            aes256_gcm_open(&key, &[7u8; IV_BYTES], b"context", &sealed).as_deref(),
            Some(b"document".as_slice())
        );
        for index in [0, sealed.len() - 1] {
            let mut tampered = sealed.clone();
            tampered[index] ^= 1;
            assert!(aes256_gcm_open(&key, &[7u8; IV_BYTES], b"context", &tampered).is_none());
        }
        assert!(aes256_gcm_open(&key, &[7u8; IV_BYTES], b"other", &sealed).is_none());
        assert!(aes256_gcm_open(&key, &[7u8; IV_BYTES], b"context", &sealed[..15]).is_none());
    }

    #[test]
    fn device_info_matches_the_webcrypto_vector() {
        // Offline interop vector: WebCrypto AES-256-GCM
        // over the source scheme (padded JSON, device-ID
        // additional data) with key bytes 0..32, IV bytes
        // 12..24, the vector recipient name and device ID.
        // Generated with Node's crypto.subtle, the same
        // WebCrypto the renderer runs; any drift in key
        // order, padding, AAD, or the cipher breaks it.
        let iv: [u8; IV_BYTES] = [12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];
        let sealed = encrypt_device_info(
            "Vector laptop",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
            "MDEyMzQ1Njc4OTo7PD0-Pw",
            &iv,
        )
        .expect("sealed");
        assert_eq!(
            sealed,
            "{\"version\":1,\"iv\":\"DA0ODxAREhMUFRYX\",\"ciphertext\":\"mK8S+gkTjiBeRSb3q7oKxTtigIvURxn8/sGOj5aArJtcgwVVw+kEEXOSejSB3nf4tnSZ/YuVZtAmlg452Zk/yn4IeunTnv4jkBTSGjNpKLIYCrFHUdYANpYtz8sepCWbtaPe6D02WqRpjSul6Z4k8GEvfDz1fy10ZeDEmmP95C4/5+t9d0CMMRHVF6FP2Vckg48SCJDRzkk5pAyfWP/NU2JkW+DSPD2d7N3TNpjp7NpvebHJeb85z0IhI/vD3+sosLNCrX4UAm76Q07bI0hcR5dOi1EIUexMLPK9xsDqs2kKzVY4MnzJGhFwh93y7Yo08I+PL3ooN5ESvqS5jgOhdb0SXFHa4VYByB0Z06SGYkp2Q8IuOlqNQZ2ks31pz4O+xkrb7g7x1h+ixSlfx1g3XidYt2l9JOWORFP3iVGAWQhG5qOJBkjwK2AFrWm4+vYkANxYmc+lzWTWKnPxHjlokA5QQSipgVUVZWOdh8C0Asq+gicGf0OeYQG87JJ3VJcdtNDwGkVbkypEQEoR9aSy1zqZKhzX/CvTiFkKbj6UsGgOA1XMc+yOn04uJv956N+bxWG43kGtD2H2V90XMpjvZLHA1Cdz0LWmM566VmxtMGZ2KAGWmg0yCiTIoqBabjEO3YGaqzadUxX9FJuSd8vNJAVpdXDr2Lx9ldXf2Zt813b0028ohuXLZhrfDL2AWbSp7Vw=\"}"
        );
        // The source throws on an invalid name, key, or
        // device ID; here each refuses.
        assert!(encrypt_device_info(
            "",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
            "MDEyMzQ1Njc4OTo7PD0-Pw",
            &iv
        )
        .is_none());
        assert!(
            encrypt_device_info("Vector laptop", "not-a-key", "MDEyMzQ1Njc4OTo7PD0-Pw", &iv)
                .is_none()
        );
        assert!(encrypt_device_info(
            "Vector laptop",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
            "nope",
            &iv
        )
        .is_none());
    }

    #[test]
    fn approver_claims_seals_and_approves() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(204, String::new()),
        ]);
        let approved = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&qr_code()),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("approved");
        // A scanned code seals a fresh random verification
        // code, not the comparison code derivable from
        // the QR payload; the reply shows that same code
        // for the user to compare with the receiver.
        assert_eq!(approved["state"], "approved");
        let verification = approved["comparisonCode"].as_str().expect("verification");
        assert_eq!(verification.len(), 6);
        assert!(verification.bytes().all(|byte| byte.is_ascii_digit()));
        let sent = fake.sent();
        assert_eq!(sent.len(), 2);
        // Claim first, with the account token; approve
        // second. No capability or poll call in between.
        assert_eq!(sent[0].0, "POST");
        assert!(sent[0].1.ends_with("/claim"), "{}", sent[0].1);
        assert_eq!(
            sent[0]
                .2
                .iter()
                .find(|(name, _)| name == "Authorization")
                .map(|(_, value)| value.as_str()),
            Some("header.payload.signature")
        );
        let claim_sent: serde_json::Value =
            serde_json::from_str(sent[0].3.as_deref().expect("claim body")).expect("json");
        assert_eq!(claim_sent["recipient_device_name"], "Vector laptop");
        // The device-info envelope is the real AES-256-GCM
        // seal (530 bytes: padded plaintext plus tag); the
        // fixed-IV vector test below pins its exact bytes.
        let device_info: serde_json::Value = serde_json::from_str(
            claim_sent["encrypted_device_info"]
                .as_str()
                .expect("device info"),
        )
        .expect("envelope");
        assert_eq!(device_info["version"], 1);
        assert_eq!(device_info["iv"].as_str().expect("iv").len(), 16);
        assert_eq!(
            device_info["ciphertext"]
                .as_str()
                .expect("ciphertext")
                .len(),
            708
        );
        assert_eq!(sent[1].0, "PUT");
        let approve_sent: serde_json::Value =
            serde_json::from_str(sent[1].3.as_deref().expect("approve body")).expect("json");
        assert_eq!(
            approve_sent["approving_device_id"],
            "MDEyMzQ1Njc4OTo7PD0-Pw"
        );
        // Nothing secret crosses in clear: not the account
        // token, the fresh token, the privacy key, or the
        // username.
        let approve_body = sent[1].3.as_deref().expect("approve body");
        for secret in [
            "header.payload.signature",
            "fresh.pairing.token",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
            "sync-user",
        ] {
            assert!(!approve_body.contains(secret), "{secret}");
        }
        // The sealed payload opens under the recipient key
        // to the transfer with the claim's fresh token and
        // the shown verification code inside.
        let mut hpke = ShellHpke;
        let (_, recipient_key) = hpke
            .generate_recipient_key_pair(&mut VectorEntropy)
            .expect("key pair");
        let opened = decrypt_pairing_key(
            &mut hpke,
            &vector_request(),
            "MDEyMzQ1Njc4OTo7PD0-Pw",
            &recipient_key,
            approve_sent["encrypted_payload"].as_str().expect("payload"),
        )
        .expect("opened");
        assert_eq!(opened.username, "sync-user");
        assert_eq!(opened.token, "fresh.pairing.token");
        assert_eq!(opened.key, "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=");
        assert_eq!(opened.salt, "AAECAwQFBgcICQoLDA0ODw==");
        assert_eq!(opened.verification_code, verification);
        // Approver inputs stay out of Debug.
        assert!(!format!("{:?}", approver_inputs()).contains("header.payload"));
    }

    #[test]
    fn approver_refuses_missing_or_bad_inputs_without_sending() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let code = qr_code();
        let full = approver_inputs();
        // Oversized credentials refuse on encoded length,
        // before the core decoder allocates for them.
        let huge = "A".repeat(100_000);
        // Each missing or malformed credential refuses by
        // name, before any request.
        for approver in [
            ApproverInputs {
                account_token: None,
                ..full
            },
            ApproverInputs {
                account_token: Some("bad token"),
                ..full
            },
            ApproverInputs {
                privacy_key: None,
                ..full
            },
            ApproverInputs {
                privacy_key: Some("not-base64!!"),
                ..full
            },
            ApproverInputs {
                privacy_key: Some(&huge),
                ..full
            },
            ApproverInputs {
                privacy_salt: Some(&huge),
                ..full
            },
            ApproverInputs {
                privacy_salt: None,
                ..full
            },
            ApproverInputs {
                privacy_salt: Some("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
                ..full
            },
            ApproverInputs {
                username: None,
                ..full
            },
            ApproverInputs {
                username: Some("  "),
                ..full
            },
        ] {
            assert_eq!(
                flow_action_approver(
                    &state,
                    &fake,
                    "usePairingCode",
                    Some(&code),
                    Some(ORIGIN),
                    Some(false),
                    Some(ACCOUNT_ID),
                    approver,
                ),
                Err(PAIRING_UNAVAILABLE.to_owned())
            );
        }
        // A code for another sync server refuses too, as
        // does an approval naming no server at all: the
        // scanned code must not choose where the account
        // token and sealed privacy key are sent.
        for origin in [
            None,
            Some(""),
            Some("   "),
            Some("https://other.example.com"),
        ] {
            let refused = flow_action_approver(
                &state,
                &fake,
                "usePairingCode",
                Some(&code),
                origin,
                Some(false),
                Some(ACCOUNT_ID),
                full,
            )
            .expect_err("origin mismatch");
            assert!(refused.contains("different sync server"), "{refused}");
        }
        assert!(fake.requests().is_empty());
    }

    #[test]
    fn approver_refuses_a_malformed_code_without_sending() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let (_, invite_code) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        // Not a code at all, and an invite code where a QR
        // request belongs: both the source's invalid-code
        // refusal, with the secrets never sent anywhere.
        for code in ["not a code", invite_code.as_str(), ""] {
            assert_eq!(
                flow_action_approver(
                    &state,
                    &fake,
                    "usePairingCode",
                    Some(code),
                    Some(ORIGIN),
                    Some(false),
                    Some(ACCOUNT_ID),
                    approver_inputs(),
                ),
                Err(INVALID_PAIRING_CODE_MESSAGE.to_owned())
            );
        }
        assert!(fake.requests().is_empty());
    }

    #[test]
    fn approver_claim_failure_never_approves() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        // The claim is refused (already claimed): the
        // approval PUT is never sent.
        fake.queue(vec![FlowResponse::Fixed(409, "{}".to_owned())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&qr_code()),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("claim refused");
        assert!(refused.contains("already used"), "{refused}");
        assert_eq!(fake.requests().len(), 1);
        assert!(fake.requests()[0].1.ends_with("/claim"));
        // A claim for a different account than the renderer
        // is signed in to also stops before sealing.
        fake.queue(vec![FlowResponse::Fixed(200, claim_body())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&qr_code()),
            Some(ORIGIN),
            Some(false),
            Some("0198e2d4-8ad2-7f73-8d6e-4f076707ce26"),
            approver_inputs(),
        )
        .expect_err("account mismatch");
        assert!(refused.contains("changed on the sync server"), "{refused}");
        assert_eq!(fake.requests().len(), 2);
        assert!(fake.requests()[1].1.ends_with("/claim"));
    }

    #[test]
    fn approver_uncertain_claim_recovers_or_reports_the_orphan() {
        // The claim answer is lost (a 5xx after the server
        // may have applied it): the error says this device
        // cannot tell, no approve is sent, and retrying the
        // same code claims again and recovers when that
        // claim lands.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let code = qr_code();
        fake.queue(vec![FlowResponse::Fixed(500, "{}".to_owned())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("claim answer lost");
        assert!(
            refused.contains("cannot tell whether it was claimed"),
            "{refused}"
        );
        assert_eq!(fake.sent().len(), 1);
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(204, String::new()),
        ]);
        let approved = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("retry claim recovered");
        assert_eq!(approved["state"], "approved");
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert!(sent[1].1.ends_with("/claim"), "{}", sent[1].1);
        assert_eq!(sent[2].0, "PUT");

        // The same lost answer, but the retry claim is
        // refused as already claimed: that claim was this
        // device's own, so the error says so instead of
        // blaming another device, and it keeps saying so
        // on a further retry. Cancelling drops the marker,
        // after which the same refusal is the generic one.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        fake.queue(vec![FlowResponse::Fixed(200, "not-a-claim".to_owned())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("claim answer unreadable");
        assert!(
            refused.contains("cannot tell whether it was claimed"),
            "{refused}"
        );
        for _ in 0..2 {
            fake.queue(vec![FlowResponse::Fixed(409, "{}".to_owned())]);
            let refused = flow_action_approver(
                &state,
                &fake,
                "usePairingCode",
                Some(&code),
                Some(ORIGIN),
                Some(false),
                Some(ACCOUNT_ID),
                approver_inputs(),
            )
            .expect_err("orphaned claim");
            assert!(refused.contains("may have claimed"), "{refused}");
            assert!(!refused.contains("another device"), "{refused}");
        }
        // A retry under another account sends nothing and
        // keeps the marker for the account that claimed.
        let changed = ApproverInputs {
            username: Some("other-user"),
            ..approver_inputs()
        };
        let sent_before = fake.sent().len();
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            None,
            changed,
        )
        .expect_err("changed account");
        assert!(refused.contains("account changed"), "{refused}");
        assert_eq!(fake.sent().len(), sent_before);
        let cancelled = flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("cancelled");
        assert_eq!(cancelled["state"], "cancelled");
        fake.queue(vec![FlowResponse::Fixed(409, "{}".to_owned())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("generic already claimed");
        assert!(refused.contains("already used"), "{refused}");

        // A readable claim for another account than the
        // renderer named also landed, so its retry 409 is
        // the orphan report, not another device's pairing.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        fake.queue(vec![FlowResponse::Fixed(200, claim_body())]);
        flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some("0198e2d4-8ad2-7f73-8d6e-4f076707ce26"),
            approver_inputs(),
        )
        .expect_err("account mismatch");
        fake.queue(vec![FlowResponse::Fixed(409, "{}".to_owned())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some("0198e2d4-8ad2-7f73-8d6e-4f076707ce26"),
            approver_inputs(),
        )
        .expect_err("orphaned mismatch claim");
        assert!(refused.contains("may have claimed"), "{refused}");

        // An uncertain claim past its deadline is swept
        // like a kept claim: the retry reports expired and
        // sends nothing.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        state.finish(Some(PairingFlow::UncertainClaim(Box::new(
            UncertainClaimFlow {
                request: vector_request().request,
                approving_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
                account_id: Some(ACCOUNT_ID.to_owned()),
                username: "sync-user".to_owned(),
                invite_account_id: None,
                expires_at_ms: 1,
            },
        ))));
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("expired uncertain claim");
        assert!(refused.contains("expired"), "{refused}");
        assert!(fake.sent().is_empty());
        assert!(state.inner.lock().expect("state").is_none());
    }

    #[test]
    fn approver_unknown_approve_shape_keeps_the_claim_for_a_retry() {
        // The approve answer is a shape this endpoint does
        // not give: not reported approved, and the claim
        // is kept so the same code re-sends the approval.
        // That retry refused as already used then reports
        // possibly approved, because the first approve may
        // have landed; a later accepted retry still
        // completes from the kept claim without re-claiming.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let code = qr_code();
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(200, "OK".to_owned()),
        ]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("unknown approve shape");
        assert!(refused.contains("invalid pairing response"), "{refused}");
        fake.queue(vec![FlowResponse::Fixed(409, "{}".to_owned())]);
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("approve may have landed");
        assert!(refused.contains("may already be approved"), "{refused}");
        assert!(!refused.contains("another device"), "{refused}");
        fake.queue(vec![FlowResponse::Fixed(204, String::new())]);
        let approved = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("retry approved");
        assert_eq!(approved["state"], "approved");
        let sent = fake.sent();
        assert_eq!(sent.len(), 4);
        assert!(sent[0].1.ends_with("/claim"), "{}", sent[0].1);
        assert!(sent[1..].iter().all(|request| request.0 == "PUT"));
    }

    #[test]
    fn approver_retry_reuses_the_claim_after_a_failed_approve() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        // Claim succeeds, the approve PUT is refused once,
        // then accepted: the source keeps `pairingApproval`
        // and its Try Again only re-sends the approval,
        // because the session is already claimed and a
        // second claim would be refused.
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(500, "{}".to_owned()),
            FlowResponse::Fixed(204, String::new()),
        ]);
        let code = qr_code();
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("approve refused");
        assert!(refused.contains("HTTP 500"), "{refused}");
        let approved = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("retry approved");
        assert_eq!(approved["state"], "approved");
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert!(sent[0].1.ends_with("/claim"), "{}", sent[0].1);
        assert_eq!(sent[1].0, "PUT");
        // The retry is the same PUT with the same sealed
        // payload, not a second claim or a re-seal.
        assert_eq!(sent[2].0, "PUT");
        assert_eq!(sent[2].1, sent[1].1);
        assert_eq!(sent[2].3, sent[1].3);
        // Success cleared the kept claim.
        assert!(flow_status(&state, &fake)
            .expect_err("no session")
            .contains("No pairing session"));

        // A different code after a failed approve drops the
        // kept claim and claims afresh instead of approving
        // the old session under the new code.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(500, "{}".to_owned()),
            FlowResponse::Fixed(200, claim_body()),
        ]);
        flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("approve refused");
        let mut other = vector_request().request;
        other.recipient_device_name = "Other laptop".to_owned();
        let other_code = create_pairing_qr_payload(&other).expect("other code");
        // The fresh claim's session echoes the first
        // request, so it stops at the match check; what
        // matters is that a claim was sent, not a PUT.
        flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&other_code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("changed");
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[2].0, "POST");
        assert!(sent[2].1.ends_with("/claim"), "{}", sent[2].1);
    }

    #[test]
    fn approver_retry_refuses_a_changed_account_and_cancel_drops_the_claim() {
        // Claim succeeds, approve is refused: the claim is
        // kept. Retrying the same code after signing into
        // another account (same shape, different privacy
        // key) must not approve the claimed session under
        // that account or seal its key beside the claimed
        // account's fresh token: nothing is sent, no secret
        // is echoed, and the claim survives for the account
        // that made it. Cancelling then drops the claim, so
        // the same code claims afresh instead of reusing it.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(500, "{}".to_owned()),
        ]);
        let code = qr_code();
        flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("approve refused");
        let changed = ApproverInputs {
            privacy_key: Some("BAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
            ..approver_inputs()
        };
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            None,
            changed,
        )
        .expect_err("changed account");
        assert!(refused.contains("account changed"), "{refused}");
        assert!(!refused.contains("BAECAwQF"), "{refused}");
        assert_eq!(fake.sent().len(), 2);
        // A cancel naming another origin leaves the claim
        // untouched, as with the other flows.
        flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some("https://other.example.com"),
            None,
            None,
        )
        .expect_err("wrong origin");
        assert_eq!(fake.sent().len(), 2);
        let cancelled = flow_action(
            &state,
            &fake,
            "cancelReceiverPairing",
            None,
            Some(ORIGIN),
            None,
            None,
        )
        .expect("cancelled");
        assert_eq!(cancelled["state"], "cancelled");
        assert_eq!(fake.sent().len(), 2);
        fake.queue(vec![
            FlowResponse::Fixed(200, claim_body()),
            FlowResponse::Fixed(204, String::new()),
        ]);
        flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect("fresh claim approved");
        let sent = fake.sent();
        assert_eq!(sent.len(), 4);
        assert!(sent[2].1.ends_with("/claim"), "{}", sent[2].1);
        assert_eq!(sent[3].0, "PUT");

        // A kept claim past its session expiry is dropped
        // without sending, not held for a retry the server
        // can only refuse.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let inputs = approver_inputs();
        *state.inner.lock().expect("state") = Some(PairingFlow::Approver(Box::new(ApproverFlow {
            bound: vector_request(),
            approving_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
            verification_code: "123456".to_owned(),
            token: "fresh.pairing.token".to_owned(),
            username: inputs.username.expect("username").to_owned(),
            privacy_key: inputs.privacy_key.expect("key").to_owned(),
            privacy_salt: inputs.privacy_salt.expect("salt").to_owned(),
            expires_at_ms: 1,
            encrypted_payload: None,
            approve_uncertain: false,
        })));
        let refused = flow_action_approver(
            &state,
            &fake,
            "usePairingCode",
            Some(&code),
            Some(ORIGIN),
            Some(false),
            Some(ACCOUNT_ID),
            approver_inputs(),
        )
        .expect_err("expired claim");
        assert!(refused.contains("expired"), "{refused}");
        assert!(fake.sent().is_empty());
        assert!(state.inner.lock().expect("state").is_none());
    }

    #[test]
    fn new_action_replaces_the_old_flow_and_cancels_it() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        register_recipient(&state, &fake);
        // A valid new action replaces the recipient flow;
        // the old session is cancelled best-effort first.
        fake.queue(vec![FlowResponse::Fixed(204, String::new())]);
        let created = flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect("created");
        assert_eq!(created["state"], "created");
        assert!(fake
            .requests()
            .iter()
            .any(|(method, url)| method == "DELETE"
                && url.starts_with(&format!("{ORIGIN}/v1/pairing/"))));
        assert!(flow_status(&state, &fake).is_err());

        // While a step runs, concurrent commands refuse.
        *state.inner.lock().expect("state") = Some(PairingFlow::Busy);
        assert!(flow_action(
            &state,
            &fake,
            "createPairingCode",
            None,
            Some(ORIGIN),
            None,
            Some(ACCOUNT_ID),
        )
        .expect_err("busy")
        .contains("already in progress"));
        assert!(flow_status(&state, &fake)
            .expect_err("busy")
            .contains("already in progress"));
    }

    #[test]
    fn a_panicked_step_clears_busy_instead_of_sticking() {
        let state = PairingFlowState::default();
        // A step that marks Busy and then panics: the
        // placeholder is cleared, so the next step can
        // begin instead of refusing forever.
        let outcome: Option<()> = guarded(&state, || {
            let _ = state.begin().expect("begin");
            panic!("step bug");
        });
        assert!(outcome.is_none());
        assert!(state.begin().expect("begin after panic").is_none());
        state.finish(None);
        // A step that finished a flow into the slot and
        // then panics keeps that flow: only the Busy
        // placeholder is cleared.
        let (invite, _) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        let outcome: Option<()> = guarded(&state, || {
            let _ = state.begin().expect("begin");
            state.finish(Some(PairingFlow::Inviter {
                invite,
                expires_at_ms: now_ms() + 60_000,
            }));
            panic!("late bug");
        });
        assert!(outcome.is_none());
        assert!(matches!(&*state.lock(), Some(PairingFlow::Inviter { .. })));
    }

    #[test]
    fn pairing_transport_follows_the_session_proxy_or_refuses() {
        // socks5 resolves at the proxy, not locally.
        assert_eq!(
            ureq_proxy_url("socks5://user:pass@127.0.0.1:9050"),
            "socks5h://user:pass@127.0.0.1:9050"
        );
        assert_eq!(
            ureq_proxy_url("http://127.0.0.1:3128"),
            "http://127.0.0.1:3128"
        );
        let request = PairingHttpRequest {
            method: "GET",
            url: format!("{ORIGIN}/health"),
            headers: Vec::new(),
            body: None,
            max_response_bytes: 16,
            timeout_secs: 5,
        };
        // A configured proxy that cannot be applied
        // refuses before any connection, never direct.
        let mut unusable = UreqPairingTransport::with_session_proxy(Err("bad proxy".to_owned()));
        assert_eq!(
            unusable.send(&request).expect_err("unusable proxy"),
            PairingExchangeError::Transport
        );
        // So does a proxy URL ureq cannot parse.
        let mut invalid =
            UreqPairingTransport::with_session_proxy(Ok(Some("socks5://".to_owned())));
        assert_eq!(
            invalid.send(&request).expect_err("invalid proxy"),
            PairingExchangeError::Transport
        );
        // A body on GET or DELETE is refused, never
        // silently dropped: no caller sends one, and the
        // builders would send a different request than
        // the caller built.
        for method in ["GET", "DELETE"] {
            let mut transport = UreqPairingTransport::default();
            let request = PairingHttpRequest {
                method,
                url: format!("{ORIGIN}/health"),
                headers: Vec::new(),
                body: Some("{}".to_owned()),
                max_response_bytes: 16,
                timeout_secs: 5,
            };
            assert_eq!(
                transport.send(&request).expect_err("body refused"),
                PairingExchangeError::InvalidInput
            );
        }
    }

    #[test]
    fn wipe_json_value_zeroes_nested_strings() {
        let mut value = serde_json::json!({
            "ciphertext": "secret",
            "nested": ["abc", {"key": "value"}],
            "count": 1,
        });
        wipe_json_value(&mut value);
        // Keys are wiped and dropped with their values, so
        // the whole object is empty afterwards.
        assert!(value.as_object().expect("object").is_empty());
        let mut list = serde_json::json!(["secret", 1]);
        wipe_json_value(&mut list);
        assert_eq!(list[0], "\0\0\0\0\0\0");
        assert_eq!(list[1], 1);
    }

    #[test]
    fn wipe_helpers_zero_pairing_secrets() {
        // The early-refusal paths wipe through these
        // helpers before dropping; the secret fields they
        // clear must be zeroed in place, length kept.
        let mut request = vector_request().request;
        wipe_request(&mut request);
        assert!(!request.pairing_secret.is_empty());
        assert!(request.pairing_secret.bytes().all(|byte| byte == 0));
        let (mut invite, mut code) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        wipe_invite(&mut invite);
        wipe_string(&mut code);
        assert!(invite.pairing_secret.bytes().all(|byte| byte == 0));
        assert!(invite.recipient_token.bytes().all(|byte| byte == 0));
        let mut hpke = ShellHpke;
        let mut recipient =
            create_pairing_recipient(&mut hpke, &mut OsEntropy, "Phone", None, None)
                .expect("recipient");
        wipe_recipient(&mut recipient);
        assert!(recipient.pairing_secret.bytes().all(|byte| byte == 0));
        assert!(recipient.recipient_token.bytes().all(|byte| byte == 0));
    }

    #[test]
    fn busy_refusal_sends_nothing_for_new_recipient_or_approver() {
        // While a step runs, minting a recipient (from an
        // invite or as a receiver) and approving a scanned
        // code refuse before anything is sent; the minted
        // secrets are wiped on that path instead of
        // dropped, and the running step keeps its slot.
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        *state.inner.lock().expect("state") = Some(PairingFlow::Busy);
        let (_, invite_code) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        for refused in [
            flow_action(
                &state,
                &fake,
                "createReceiverPairingCode",
                None,
                Some(ORIGIN),
                None,
                None,
            ),
            flow_action(
                &state,
                &fake,
                "usePairingCode",
                Some(&invite_code),
                None,
                Some(true),
                None,
            ),
            flow_action_approver(
                &state,
                &fake,
                "usePairingCode",
                Some(&qr_code()),
                Some(ORIGIN),
                Some(false),
                Some(ACCOUNT_ID),
                approver_inputs(),
            ),
        ] {
            assert!(
                refused.expect_err("busy").contains("already in progress"),
                "busy refusal"
            );
        }
        assert!(fake.requests().is_empty());
        assert!(matches!(&*state.lock(), Some(PairingFlow::Busy)));
    }

    #[test]
    fn server_refusal_reports_without_leaking_the_code() {
        let state = PairingFlowState::default();
        let fake = FlowTransport::default();
        let (_, invite_code) = create_invite(ORIGIN, ACCOUNT_ID).expect("invite");
        // Unsupported server: no session is kept.
        fake.queue(vec![FlowResponse::Fixed(
            200,
            r#"{"capabilities":{"key_pairing":0,"encrypted_sync":1,"live_sync":1}}"#.to_owned(),
        )]);
        let refused = flow_action(
            &state,
            &fake,
            "usePairingCode",
            Some(&invite_code),
            None,
            Some(true),
            None,
        )
        .expect_err("unsupported");
        assert!(refused.contains("does not support key pairing"));
        assert!(!refused.contains(&invite_code));
        assert!(flow_status(&state, &fake).is_err());
        // A used invite (409 on create) says so, still
        // without the code, and keeps no session.
        fake.queue(vec![
            FlowResponse::Fixed(200, HEALTH_OK.to_owned()),
            FlowResponse::Fixed(409, "{}".to_owned()),
        ]);
        let refused = flow_action(
            &state,
            &fake,
            "usePairingCode",
            Some(&invite_code),
            None,
            Some(true),
            None,
        )
        .expect_err("used");
        assert!(refused.contains("already used"));
        assert!(!refused.contains(&invite_code));
        assert!(flow_status(&state, &fake).is_err());
    }

    #[test]
    fn suite_identifiers_match_the_source_scheme() {
        // The adapter must instantiate exactly these RFC 9180
        // identifiers (the JS suite: DhkemX25519HkdfSha256,
        // HkdfSha256, Aes256Gcm, PSK mode); a crate default of
        // ChaCha20Poly1305 or base mode would silently break
        // wire compatibility.
        use opentubex_core::sync_pairing_transfer::{
            HPKE_AEAD_ID, HPKE_KDF_ID, HPKE_KEM_ID, HPKE_MODE_PSK,
        };
        assert_eq!(HPKE_KEM_ID, 0x0020);
        assert_eq!(HPKE_KDF_ID, 0x0001);
        assert_eq!(HPKE_AEAD_ID, 0x0002);
        assert_eq!(HPKE_MODE_PSK, 0x01);
        assert_eq!(<PairingKem as hpke::Kem>::KEM_ID, HPKE_KEM_ID);
    }
}
