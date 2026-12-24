//! Shell half of sync pairing: the OS entropy source, invite
//! minting, and the HPKE adapter seam for
//! `opentubex_core::sync_pairing_transfer`, whose renderer
//! caller (`screens/misc.rs`: `pairing_invite_code`,
//! `pairing_receiver`, `pairing_seal`, `pairing_open`) is
//! generic over the core `PairingHpke`/`EntropySource` traits.
//! The renderer's `pairing_unavailable` in `app.rs` stays the
//! honest outcome until this module gains a real adapter and
//! the server exchange; nothing here claims pairing works.
//!
//! What is real: [`OsEntropy`] (the OS CSPRNG through
//! `getrandom`, already a shell dependency for the casting
//! proxy token) and [`create_invite`], which needs no HPKE.
//! What is not: the HPKE suite itself (RFC 9180 PSK mode,
//! DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, AES-256-GCM).
//! No crate in the shell tree provides it: there is no
//! x25519/aes-gcm/hkdf/hpke crate in `Cargo.lock`, and `ring`
//! (present transitively through rustls) only offers
//! `agreement::EphemeralPrivateKey`, which generates from its
//! own RNG and is consumed by `agree_ephemeral`. That breaks
//! the core contract twice: an adapter must draw all
//! randomness from the handed `EntropySource`, and
//! `PairingHpke::open` takes the recipient key by reference.
//! Hand-rolling X25519/AES-GCM here would be unaudited
//! cryptography, so [`UnavailableHpke`] fails closed instead
//! and [`pairing_handler`] refuses the exchange by name.
//! A real adapter is a dependency decision for the
//! coordinator (an `hpke`-style crate, or x25519 + aes-gcm +
//! hkdf), after which it replaces `UnavailableHpke` without
//! touching core or the renderer caller.
//!
//! Caller boundary: `lib.rs` registers `mod pairing;` (the
//! coordinator's file, not edited here). No Tauri command is
//! exposed yet: an invite code carries the pairing secret, so
//! it must not reach the renderer before the shell can also
//! register the session with the sync server, and the
//! exchange actions must not look wired while they refuse.

use opentubex_core::sync_pairing_payload::{create_pairing_invite_payload, PairingInvite};
use opentubex_core::sync_pairing_transfer::{create_pairing_invite, EntropySource, PairingHpke};
use opentubex_core::sync_server_pairing::X25519_PUBLIC_KEY_BYTES;

/// Why the pairing exchange refuses, in words the renderer can
/// show as-is. It names the missing piece instead of a generic
/// failure, so a user (and the next worker) can tell this is a
/// missing adapter, not a rejected code.
pub const PAIRING_UNAVAILABLE: &str = "Pairing is not available in this build yet: \
    it needs an HPKE adapter (DHKEM X25519, HKDF-SHA256, AES-256-GCM, PSK mode) \
    and the sync-server exchange.";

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

/// The HPKE adapter this build honestly has: none. Every
/// operation returns `None` without consuming entropy, so the
/// core transfer functions fail closed (`create_pairing_recipient`
/// yields nothing, sealing is `Failed`, opening is the one
/// unauthenticated-response error) instead of minting keys or
/// ciphertext from a stand-in. The private-key type is the
/// 32-byte shape a real adapter derives; this one never
/// produces a value of it.
pub struct UnavailableHpke;

impl PairingHpke for UnavailableHpke {
    type RecipientPrivateKey = [u8; X25519_PUBLIC_KEY_BYTES];

    fn generate_recipient_key_pair(
        &mut self,
        _entropy: &mut dyn EntropySource,
    ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Self::RecipientPrivateKey)> {
        None
    }

    fn seal(
        &mut self,
        _entropy: &mut dyn EntropySource,
        _recipient_public_key: &[u8; X25519_PUBLIC_KEY_BYTES],
        _psk_id: &[u8],
        _psk: &[u8],
        _info: &[u8],
        _additional_data: &[u8],
        _plaintext: &[u8],
    ) -> Option<([u8; X25519_PUBLIC_KEY_BYTES], Vec<u8>)> {
        None
    }

    fn open(
        &mut self,
        _recipient_key: &Self::RecipientPrivateKey,
        _encapsulated_key: &[u8; X25519_PUBLIC_KEY_BYTES],
        _psk_id: &[u8],
        _psk: &[u8],
        _info: &[u8],
        _additional_data: &[u8],
        _ciphertext: &[u8],
    ) -> Option<Vec<u8>> {
        None
    }
}

/// Mints an invite and its `opentubex-pairing-invite:` code
/// from OS entropy: the one pairing step that needs no HPKE,
/// mirroring the renderer's `pairing_invite_code` but with a
/// native entropy source (the renderer's `BrowserEntropy`
/// fails off wasm). `origin` must already be normalized and
/// `account_id` a valid account id, or this returns `None`.
/// The caller must register the session with the sync server
/// before showing the code; until that exchange exists this
/// stays shell-internal and is not a Tauri command.
pub fn create_invite(origin: &str, account_id: &str) -> Option<(PairingInvite, String)> {
    let invite = create_pairing_invite(&mut OsEntropy, origin, account_id)?;
    let code = create_pairing_invite_payload(&invite)?;
    Some((invite, code))
}

/// The pairing exchange handler, by the renderer's legacy
/// action ids (`createPairingCode` / `usePairingCode`, the
/// `PairingAction::action_payload` spellings in `misc.rs`).
/// Both need the HPKE adapter (recipient key pair, seal/open)
/// plus the server exchange, so both refuse with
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
        bind_pairing_request_to_account, parse_pairing_invite_payload, PairingQrRequest,
    };
    use opentubex_core::sync_pairing_transfer::{
        create_pairing_recipient, decrypt_pairing_key, encrypt_pairing_key, PairingPrivacyTransfer,
        PairingTransferError,
    };

    const ORIGIN: &str = "https://sync.example.com";
    const ACCOUNT_ID: &str = "0198e2d4-8ad2-7f73-8d6e-4f076707ce25";

    /// Counts fills, so a test can prove the unavailable
    /// adapter draws no entropy on its way to refusing.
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

    fn bound_request() -> opentubex_core::sync_pairing_payload::BoundPairingQrRequest {
        // Canonical base64url fields of the protocol sizes:
        // 32-byte session/public key/secret (43 chars), 16-byte
        // device id (22 chars). All `A` because the trailing
        // character's unused low bits must be zero.
        let request = PairingQrRequest {
            origin: ORIGIN.to_owned(),
            session_id: "A".repeat(43),
            recipient_public_key: "A".repeat(43),
            recipient_device_id: "A".repeat(22),
            recipient_device_name: "Phone".to_owned(),
            pairing_secret: "A".repeat(43),
        };
        bind_pairing_request_to_account(request, ACCOUNT_ID.to_owned()).expect("bound")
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
    fn unavailable_hpke_fails_closed_through_the_core_transfer() {
        let mut hpke = UnavailableHpke;
        // No recipient key pair, and no entropy spent refusing.
        let mut entropy = CountingEntropy::default();
        assert!(create_pairing_recipient(&mut hpke, &mut entropy, "Phone", None, None).is_none());
        assert_eq!(entropy.fills, 0);
        // Sealing a valid transfer fails generically; opening
        // anything is the one unauthenticated response, so a
        // relay learns nothing about which check rejected it.
        let bound = bound_request();
        let approving_device_id = "A".repeat(22);
        let mut entropy = CountingEntropy::default();
        assert_eq!(
            encrypt_pairing_key(
                &mut hpke,
                &mut entropy,
                &bound,
                &approving_device_id,
                &transfer(),
            ),
            Err(PairingTransferError::Failed)
        );
        assert_eq!(entropy.fills, 0);
        assert_eq!(
            decrypt_pairing_key(
                &mut hpke,
                &bound,
                &approving_device_id,
                &[0u8; X25519_PUBLIC_KEY_BYTES],
                "AAAA",
            ),
            Err(PairingTransferError::UnauthenticatedResponse)
        );
    }

    #[test]
    fn handler_refuses_the_exchange_by_name() {
        for action in ["createPairingCode", "usePairingCode"] {
            assert_eq!(pairing_handler(action), Err(PAIRING_UNAVAILABLE.to_owned()));
        }
        // Unknown input is refused without echoing it back.
        let refused = pairing_handler("createPairingCode; rm -rf").expect_err("refused");
        assert_eq!(refused, "unknown pairing action");
    }
}
