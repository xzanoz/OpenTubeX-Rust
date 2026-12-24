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
//! What is not real yet: the sync-server exchange. The
//! renderer's `pairing_unavailable` in `app.rs` stays the
//! honest outcome until the shell can also register the
//! session with the server, so [`pairing_handler`] still
//! refuses the exchange by name and no Tauri command is
//! exposed: an invite code carries the pairing secret, so it
//! must not reach the renderer before that registration
//! exists, and the exchange actions must not look wired while
//! they refuse. Next step, in order: register the session
//! with the sync server from the shell, wire the relay
//! exchange through [`ShellHpke`], and only then expose a
//! Tauri command; the HPKE adapter itself needs no further
//! step, it is proven against the vector above.
//!
//! Caller boundary: `lib.rs` registers `mod pairing;` (the
//! coordinator's file, not edited here).

use hpke::rand_core::{Infallible, TryCryptoRng, TryRng};
use hpke::{Deserializable, Kem as _, OpModeR, OpModeS, PskBundle, Serializable};
use opentubex_core::sync_pairing_payload::{create_pairing_invite_payload, PairingInvite};
use opentubex_core::sync_pairing_transfer::{create_pairing_invite, EntropySource, PairingHpke};
use opentubex_core::sync_server_pairing::{
    HPKE_INFO, MAX_ENCRYPTED_PAYLOAD_BYTES, PAIRING_SECRET_BYTES, X25519_PUBLIC_KEY_BYTES,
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

/// Why the pairing exchange refuses, in words the renderer can
/// show as-is. It names the missing piece instead of a generic
/// failure, so a user (and the next worker) can tell this is a
/// missing server exchange, not a rejected code.
pub const PAIRING_UNAVAILABLE: &str = "Pairing is not available in this build yet: \
    it still needs the sync-server exchange.";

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
/// account id, or this returns `None`. The caller must
/// register the session with the sync server before showing
/// the code; until that exchange exists this stays
/// shell-internal and is not a Tauri command. Both return
/// values carry the pairing secret: neither may be logged.
pub fn create_invite(origin: &str, account_id: &str) -> Option<(PairingInvite, String)> {
    let invite = create_pairing_invite(&mut OsEntropy, origin, account_id)?;
    let code = create_pairing_invite_payload(&invite)?;
    Some((invite, code))
}

/// The pairing exchange handler, by the renderer's legacy
/// action ids (`createPairingCode` / `usePairingCode`, the
/// `PairingAction::action_payload` spellings in `misc.rs`).
/// The HPKE adapter is real now, but both actions also need
/// the sync-server exchange, so both refuse with
/// [`PAIRING_UNAVAILABLE`] rather than pending forever or
/// pretending. Unknown actions refuse without echoing the
/// input back.
pub fn pairing_handler(action: &str) -> Result<(), String> {
    match action {
        "createPairingCode" | "usePairingCode" => Err(PAIRING_UNAVAILABLE.to_owned()),
        _ => Err("unknown pairing action".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentubex_core::sync_pairing_payload::{
        bind_pairing_request_to_account, parse_pairing_invite_payload, BoundPairingQrRequest,
        PairingQrRequest,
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
        for action in ["createPairingCode", "usePairingCode"] {
            assert_eq!(pairing_handler(action), Err(PAIRING_UNAVAILABLE.to_owned()));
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
