//! Port of `src/renderer/helpers/api/capacitor-po-token.js`.
//!
//! Caller boundary: registering the Capacitor `PoToken` plugin, running
//! BotGuard in the native WebView, the attested-token retry loop
//! (`mintAttestedPoToken`, already ported as `attested_po_token`), and
//! `JSON.stringify` of the session context / attestation data / ytConfig
//! stay with the caller, which passes those JSON strings in. This module
//! only builds the plugin options and normalizes the minted token. No
//! JavaScript unit test covers this file, so the tests below follow the
//! branches of the source.

/// The Capacitor plugin name registered by the original.
pub const PO_TOKEN_PLUGIN: &str = "PoToken";

/// Options for `PoToken.generate`: the video id plus the three
/// JSON-stringified payloads, under the original's field names.
#[derive(Clone, PartialEq, Eq)]
pub struct GeneratePoTokenOptions {
    pub video_id: String,
    pub session_context: String,
    pub initial_attestation_data: String,
    pub yt_config: String,
}

/// Redacted: the attestation data and session context are
/// session material and must not reach a log through `{:?}`.
impl std::fmt::Debug for GeneratePoTokenOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratePoTokenOptions")
            .field("video_id", &self.video_id)
            .field("session_context", &"<redacted>")
            .field("initial_attestation_data", &"<redacted>")
            .field("yt_config", &"<redacted>")
            .finish()
    }
}

pub fn generate_po_token_options(
    video_id: impl Into<String>,
    session_context_json: impl Into<String>,
    initial_attestation_data_json: impl Into<String>,
    yt_config_json: impl Into<String>,
) -> GeneratePoTokenOptions {
    GeneratePoTokenOptions {
        video_id: video_id.into(),
        session_context: session_context_json.into(),
        initial_attestation_data: initial_attestation_data_json.into(),
        yt_config: yt_config_json.into(),
    }
}

/// Options for `PoToken.mint`, which mints a video-bound token from the
/// native attestation without running BotGuard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MintPoTokenOptions {
    pub video_id: String,
}

pub fn mint_po_token_options(video_id: impl Into<String>) -> MintPoTokenOptions {
    MintPoTokenOptions {
        video_id: video_id.into(),
    }
}

/// Longest minted token worth keeping. Real PO tokens are a few
/// hundred bytes; the cap matches the attestation transport's
/// token bound and stops a broken native result from being copied
/// into every SABR request and stream URL.
const MAX_MINTED_TOKEN_BYTES: usize = 16 * 1024;

/// Normalizes a `PoToken.mint` result: a missing token (`undefined` or
/// `null` in the original, both `None` here) means there is no valid,
/// attested BotGuard run. An empty or blank string is no token either,
/// whatever `??` does in the original: sending `poToken: ""` would
/// claim attestation the request does not have (the Innertube
/// transport judges it the same way). Surrounding whitespace is a
/// copy artifact and is trimmed; an over-cap value is dropped.
pub fn minted_token(token: Option<String>) -> Option<String> {
    token
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty() && token.len() <= MAX_MINTED_TOKEN_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_options_carry_video_and_json_payloads() {
        let options = generate_po_token_options("abc123", "{\"c\":1}", "{\"a\":2}", "{\"y\":3}");
        assert_eq!(options.video_id, "abc123");
        assert_eq!(options.session_context, "{\"c\":1}");
        assert_eq!(options.initial_attestation_data, "{\"a\":2}");
        assert_eq!(options.yt_config, "{\"y\":3}");
        let shown = format!("{options:?}");
        assert!(shown.contains("<redacted>"), "{shown}");
    }

    #[test]
    fn mint_options_carry_only_the_video_id() {
        assert_eq!(mint_po_token_options("abc123").video_id, "abc123");
    }

    #[test]
    fn missing_or_blank_minted_token_is_no_token() {
        assert_eq!(minted_token(None), None);
        assert_eq!(minted_token(Some(String::new())), None);
        assert_eq!(minted_token(Some("  \t".to_owned())), None);
        assert_eq!(
            minted_token(Some(" token ".to_owned())),
            Some("token".to_owned())
        );
        assert_eq!(
            minted_token(Some("t".repeat(MAX_MINTED_TOKEN_BYTES + 1))),
            None
        );
    }
}
