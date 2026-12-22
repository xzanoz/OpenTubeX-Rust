//! Requesting `/player` and `/next` directly with a locally generated
//! session, ported from `requestDirectPlayer` in
//! `src/renderer/helpers/api/local.js`. The fallback reasons and the
//! refusal memory are ported in `direct_player`; loading `/next` when
//! YouTube refuses it is ported in `local_watch_next_loading`.
//!
//! Caller boundary: minting the PO token, creating the session,
//! loading the player script, and sending both requests stay with the
//! caller, which reports each outcome these decisions read. Whether a
//! failure classifies as an HTTP refusal is the caller's
//! `classifyRequestFailure`. No JavaScript unit test covers this
//! request directly, so the tests follow the source branches.

/// The watch-page client fields a locally generated session copies:
/// the client build, but not the identifiers that would link it to
/// that session. A field the watch page lacks is left alone.
pub const DIRECT_PLAYER_CLIENT_FIELDS: [&str; 8] = [
    "gl",
    "clientVersion",
    "osName",
    "osVersion",
    "browserName",
    "browserVersion",
    "platform",
    "clientFormFactor",
];

/// Whether the direct request is attempted at all: while BotGuard's
/// background attestation runs, minting from it would wait, so loads
/// use the watch page meanwhile; without a minted token there is
/// nothing to send.
pub fn direct_player_attempted(
    background_attestation_running: bool,
    po_token_minted: bool,
) -> bool {
    !background_attestation_running && po_token_minted
}

/// The client fields copied from the watch page: those it defines, in
/// [`DIRECT_PLAYER_CLIENT_FIELDS`] order.
pub fn copied_client_fields<'a>(
    watch_page_fields: &[(&'a str, Option<&'a str>)],
) -> Vec<(&'a str, &'a str)> {
    let mut copied = Vec::new();
    for field in DIRECT_PLAYER_CLIENT_FIELDS {
        if let Some((_, Some(value))) = watch_page_fields.iter().find(|(name, _)| *name == field) {
            copied.push((field, *value));
        }
    }
    copied
}

/// The `/player` request body fields beyond the video ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectPlayerBody<'a> {
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
    pub vis: i64,
    pub splay: bool,
    pub lact_milliseconds: &'static str,
    pub signature_timestamp: i64,
    pub po_token: &'a str,
    /// A reload playback context rides along when the caller has one.
    pub has_reload_context: bool,
}

pub fn direct_player_body(
    signature_timestamp: i64,
    po_token: &str,
    has_reload_context: bool,
) -> DirectPlayerBody<'_> {
    DirectPlayerBody {
        racy_check_ok: true,
        content_check_ok: true,
        vis: 0,
        splay: false,
        lact_milliseconds: "-1",
        signature_timestamp,
        po_token,
        has_reload_context,
    }
}

/// The `/next` request fields, sent beside `/player` so the metadata
/// is ready with the streams; a fallback cancels it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectNextBody {
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
}

pub fn direct_next_body() -> DirectNextBody {
    DirectNextBody {
        racy_check_ok: true,
        content_check_ok: true,
    }
}

/// What the direct request came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectPlayerOutcome {
    /// No attestation or no token: the watch page loads as usual.
    NotAttempted,
    /// The response plays; `/next` is already in flight.
    Playing,
    /// Fall back to the watch page. A refused fallback is YouTube's
    /// answer, not a lost connection, and is remembered as one.
    Fallback { reason: String, refused: bool },
}

/// The outcome for a `/player` response's fallback reason, if any.
pub fn response_outcome(fallback_reason: Option<&str>) -> DirectPlayerOutcome {
    match fallback_reason {
        None => DirectPlayerOutcome::Playing,
        Some(reason) => DirectPlayerOutcome::Fallback {
            reason: reason.to_string(),
            refused: true,
        },
    }
}

/// The outcome for a failed request: the error's message (or the error
/// itself where it has none), refused only when the failure is an
/// HTTP refusal.
pub fn failure_outcome(
    message: Option<&str>,
    error_text: &str,
    is_http: bool,
) -> DirectPlayerOutcome {
    DirectPlayerOutcome::Fallback {
        reason: message.unwrap_or(error_text).to_string(),
        refused: is_http,
    }
}

/// Whether the in-flight `/next` request is canceled: on every
/// fallback, so the watch page load is not shadowed by it.
pub fn cancels_next(outcome: &DirectPlayerOutcome) -> bool {
    matches!(outcome, DirectPlayerOutcome::Fallback { .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_direct_request_needs_a_token_and_no_background_run() {
        assert!(direct_player_attempted(false, true));
        assert!(!direct_player_attempted(true, true));
        assert!(!direct_player_attempted(false, false));
        assert!(!direct_player_attempted(true, false));
    }

    #[test]
    fn only_defined_watch_page_fields_are_copied_in_order() {
        let fields = [
            ("platform", Some("DESKTOP")),
            ("gl", Some("DE")),
            ("osName", None),
            ("visitorData", Some("secret")),
            ("browserName", Some("Chrome")),
        ];
        assert_eq!(
            copied_client_fields(&fields),
            [
                ("gl", "DE"),
                ("browserName", "Chrome"),
                ("platform", "DESKTOP")
            ]
        );
        assert!(copied_client_fields(&[]).is_empty());
    }

    #[test]
    fn the_player_body_carries_the_token_and_timestamp() {
        let body = direct_player_body(19_900, "token", true);
        assert!(body.racy_check_ok);
        assert!(body.content_check_ok);
        assert_eq!(body.vis, 0);
        assert!(!body.splay);
        assert_eq!(body.lact_milliseconds, "-1");
        assert_eq!(body.signature_timestamp, 19_900);
        assert_eq!(body.po_token, "token");
        assert!(body.has_reload_context);
        assert!(!direct_player_body(1, "t", false).has_reload_context);
        let next = direct_next_body();
        assert!(next.racy_check_ok);
        assert!(next.content_check_ok);
    }

    #[test]
    fn a_refused_response_is_a_refused_fallback() {
        assert_eq!(response_outcome(None), DirectPlayerOutcome::Playing);
        let refused = response_outcome(Some("LOGIN_REQUIRED"));
        assert_eq!(
            refused,
            DirectPlayerOutcome::Fallback {
                reason: "LOGIN_REQUIRED".to_string(),
                refused: true,
            }
        );
        assert!(cancels_next(&refused));
        assert!(!cancels_next(&DirectPlayerOutcome::Playing));
        assert!(!cancels_next(&DirectPlayerOutcome::NotAttempted));
    }

    #[test]
    fn a_failed_request_falls_back_with_its_message() {
        assert_eq!(
            failure_outcome(Some("boom"), "Error: boom", false),
            DirectPlayerOutcome::Fallback {
                reason: "boom".to_string(),
                refused: false,
            }
        );
        assert_eq!(
            failure_outcome(None, "HTTP 403", true),
            DirectPlayerOutcome::Fallback {
                reason: "HTTP 403".to_string(),
                refused: true,
            }
        );
    }
}
