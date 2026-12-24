//! SABR session status indicator for the watch player controls.
//!
//! Labels come only from state [`SabrSession`] already records:
//! the last stream-protection status (1 attested, 2 pending,
//! 3 required), a mint in flight, a scheduled re-mint, exhausted
//! mint retries, terminal attestation failure, and withheld
//! media. The token-length heuristic (`token_attested`) is not
//! shown as acceptance; only a status 1 answer is. A failed mint
//! is likewise not labelled from `mint_failures`, which also
//! counts a token the server called invalid: its recorded
//! consequences (re-mint scheduled, retries exhausted, or
//! attestation failed) are what the indicator reports.
//!
//! `WatchShell` (in `misc.rs`) renders this beside its
//! `.player-status` span inside the reactive player closure:
//! `<SabrStatusIndicator session=state.sabr_session.clone() />`.

use leptos::prelude::*;

use crate::i18n::tr;
use crate::player::SabrSession;

/// One recorded SABR session fact, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrStatusLabel {
    MediaWithheld,
    AttestationFailed,
    AttestationRequired,
    AttestationPending,
    AttestationAccepted,
    Minting,
    MintRetryScheduled,
    MintRetriesExhausted,
    /// A session exists, but no status answer or mint state has
    /// been recorded for it yet.
    Active,
}

impl SabrStatusLabel {
    /// Stable machine-readable code for `data-sabr-status`.
    pub fn code(self) -> &'static str {
        match self {
            Self::MediaWithheld => "media-withheld",
            Self::AttestationFailed => "attestation-failed",
            Self::AttestationRequired => "attestation-required",
            Self::AttestationPending => "attestation-pending",
            Self::AttestationAccepted => "attestation-accepted",
            Self::Minting => "minting",
            Self::MintRetryScheduled => "mint-retry-scheduled",
            Self::MintRetriesExhausted => "mint-retries-exhausted",
            Self::Active => "active",
        }
    }

    fn i18n(self) -> (&'static str, &'static str) {
        match self {
            Self::MediaWithheld => ("Player.SABR media withheld", "SABR media withheld"),
            Self::AttestationFailed => {
                ("Player.SABR attestation failed", "SABR attestation failed")
            }
            Self::AttestationRequired => (
                "Player.SABR attestation required",
                "SABR attestation required",
            ),
            Self::AttestationPending => (
                "Player.SABR attestation pending",
                "SABR attestation pending",
            ),
            Self::AttestationAccepted => (
                "Player.SABR attestation accepted",
                "SABR attestation accepted",
            ),
            Self::Minting => ("Player.SABR minting PO token", "Minting PO token"),
            Self::MintRetryScheduled => (
                "Player.SABR PO token re-mint scheduled",
                "PO token re-mint scheduled",
            ),
            Self::MintRetriesExhausted => (
                "Player.SABR PO token mint retries exhausted",
                "PO token mint retries exhausted",
            ),
            Self::Active => ("Player.SABR active", "SABR active"),
        }
    }
}

/// Every recorded fact about `session`, most consequential
/// first; empty when no SABR session is active. Facts can
/// coexist (pending attestation while a mint runs and media is
/// withheld), so this returns all of them instead of picking
/// one and hiding the rest.
pub fn sabr_status_labels(session: Option<&SabrSession>) -> Vec<SabrStatusLabel> {
    let Some(session) = session else {
        return Vec::new();
    };
    let mut labels = Vec::new();
    if session.media_withheld {
        labels.push(SabrStatusLabel::MediaWithheld);
    }
    if session.attestation_failed {
        labels.push(SabrStatusLabel::AttestationFailed);
    } else if session.invalid_po_token || session.stream_protection_status == Some(3) {
        labels.push(SabrStatusLabel::AttestationRequired);
    } else if session.attestation_pending || session.stream_protection_status == Some(2) {
        labels.push(SabrStatusLabel::AttestationPending);
    } else if session.stream_protection_status == Some(1) {
        labels.push(SabrStatusLabel::AttestationAccepted);
    }
    if session.minting {
        labels.push(SabrStatusLabel::Minting);
    } else if session.next_mint_at_ms.is_some() {
        labels.push(SabrStatusLabel::MintRetryScheduled);
    }
    if session.mint_retries_exhausted {
        labels.push(SabrStatusLabel::MintRetriesExhausted);
    }
    if labels.is_empty() {
        labels.push(SabrStatusLabel::Active);
    }
    labels
}

/// Status line for the active SABR session; renders nothing
/// without one. Takes a snapshot, so the caller re-renders it
/// from its reactive player state.
#[component]
// Not `#[prop(optional)]`: that builder takes the inner
// `SabrSession`, and the caller passes its `Option` as-is.
pub fn SabrStatusIndicator(session: Option<SabrSession>) -> impl IntoView {
    let labels = sabr_status_labels(session.as_ref());
    if labels.is_empty() {
        return view! { <span class="sabr-status" hidden=true></span> }.into_any();
    }
    let codes = labels
        .iter()
        .map(|label| label.code())
        .collect::<Vec<_>>()
        .join(",");
    let text = labels
        .iter()
        .map(|label| {
            let (key, fallback) = label.i18n();
            tr(key, fallback)
        })
        .collect::<Vec<_>>()
        .join(" · ");
    view! {
        <span class="sabr-status" role="status" data-sabr-status=codes>{text}</span>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::SabrSource;
    use serde_json::json;

    fn session() -> SabrSession {
        // A short token makes `token_attested` true by length;
        // that alone must never read as accepted attestation.
        let source = SabrSource {
            scheme: "sabr1".to_owned(),
            url: "https://example.invalid/videoplayback".to_owned(),
            manifest: json!({}),
            sabr_data: json!({ "poToken": "short" }),
            fallback_source: None,
        };
        SabrSession::from_source(&source, 0, None)
    }

    #[test]
    fn no_session_has_no_labels() {
        assert_eq!(sabr_status_labels(None), Vec::new());
    }

    #[test]
    fn fresh_session_is_only_active() {
        let session = session();
        assert!(session.token_attested);
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::Active]
        );
    }

    #[test]
    fn status_answers_map_to_attestation_labels() {
        let mut session = session();
        session.stream_protection_status = Some(1);
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::AttestationAccepted]
        );

        session.stream_protection_status = Some(2);
        session.attestation_pending = true;
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::AttestationPending]
        );

        session.stream_protection_status = Some(3);
        session.attestation_pending = false;
        session.invalid_po_token = true;
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::AttestationRequired]
        );
    }

    #[test]
    fn mint_states_map_without_inventing_a_failure() {
        let mut session = session();
        session.minting = true;
        session.next_mint_at_ms = Some(1_000);
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::Minting]
        );

        // A recorded failure with its retry scheduled, then the
        // retry budget spent: both recorded facts, in order.
        session.minting = false;
        session.mint_failures = 1;
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::MintRetryScheduled]
        );

        session.next_mint_at_ms = None;
        session.mint_retries_exhausted = true;
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::MintRetriesExhausted]
        );
    }

    #[test]
    fn coexisting_facts_are_all_shown() {
        let mut session = session();
        session.media_withheld = true;
        session.attestation_pending = true;
        session.stream_protection_status = Some(2);
        session.minting = true;
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![
                SabrStatusLabel::MediaWithheld,
                SabrStatusLabel::AttestationPending,
                SabrStatusLabel::Minting,
            ]
        );
    }

    #[test]
    fn attestation_failure_overrides_pending() {
        let mut session = session();
        session.attestation_failed = true;
        session.attestation_pending = true;
        session.stream_protection_status = Some(2);
        assert_eq!(
            sabr_status_labels(Some(&session)),
            vec![SabrStatusLabel::AttestationFailed]
        );
    }
}
