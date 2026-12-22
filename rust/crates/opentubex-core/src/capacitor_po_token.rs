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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratePoTokenOptions {
    pub video_id: String,
    pub session_context: String,
    pub initial_attestation_data: String,
    pub yt_config: String,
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

/// Normalizes a `PoToken.mint` result: a missing token (`undefined` or
/// `null` in the original, both `None` here) means there is no valid,
/// attested BotGuard run. An empty string is a token and passes through,
/// as `??` only replaces nullish values.
pub fn minted_token(token: Option<String>) -> Option<String> {
    token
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
    }

    #[test]
    fn mint_options_carry_only_the_video_id() {
        assert_eq!(mint_po_token_options("abc123").video_id, "abc123");
    }

    #[test]
    fn missing_minted_token_stays_none_and_empty_string_passes() {
        assert_eq!(minted_token(None), None);
        assert_eq!(minted_token(Some(String::new())), Some(String::new()));
        assert_eq!(
            minted_token(Some("token".to_owned())),
            Some("token".to_owned())
        );
    }
}
