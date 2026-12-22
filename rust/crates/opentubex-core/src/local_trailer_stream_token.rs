//! The stream token for a trailer that plays in place of an
//! unavailable video, ported from the trailer branch of
//! `loadLocalVideoInfo` in `src/renderer/helpers/api/local.js`.
//! Which fields the trailer replaces is shaped in
//! `local_video_info_result`; where its token comes from was not.
//!
//! Caller boundary: minting tokens and reading the trailer info
//! stay with the caller, which feeds the facts in. The token is
//! bound to the video ID, so the trailer's streams need their own
//! whenever the video's streams would have carried one. No
//! JavaScript unit test covers this branch directly, so the tests
//! follow the source.

/// The facts the branch reads. `has_stream_token` is the truthiness
/// of `streamPoToken` at that point (already cleared when visionOS
/// or account streams play), and `has_token_minter` whether
/// `mintPoToken` was set up for this load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrailerTokenFacts {
    pub has_trailer: bool,
    pub status_is_ok: bool,
    pub has_stream_token: bool,
    pub has_token_minter: bool,
}

/// Where the playing streams' token comes from once the trailer
/// branch has run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailerTokenPlan {
    /// The trailer does not take over, or the streams carry no
    /// token to replace: `streamPoToken` stands as it was.
    KeepStreamToken,
    /// Mint a token bound to the trailer's video ID through the
    /// load's minter, which also becomes the returned minter.
    MintForTrailer,
    /// The direct `/player` request minted its token from the last
    /// attestation; mint the trailer's from that attestation. No
    /// attestation token means the trailer plays tokenless.
    MintFromAttestation,
}

pub fn trailer_token_plan(facts: TrailerTokenFacts) -> TrailerTokenPlan {
    if !facts.has_trailer || facts.status_is_ok || !facts.has_stream_token {
        TrailerTokenPlan::KeepStreamToken
    } else if facts.has_token_minter {
        TrailerTokenPlan::MintForTrailer
    } else {
        TrailerTokenPlan::MintFromAttestation
    }
}

/// The token the trailer plays with under
/// [`TrailerTokenPlan::MintFromAttestation`]:
/// `mintContentPoTokenFromAttestation(trailerId) ?? undefined`.
/// Only a missing token becomes tokenless; an empty string is
/// kept, as `??` keeps it.
pub fn attestation_trailer_token(minted: Option<&str>) -> Option<&str> {
    minted
}

/// Whether a minting failure fails the whole load. Minting
/// through the load's minter is awaited unguarded, so its error
/// propagates; the attestation path reports a missing token as a
/// value instead.
pub fn mint_failure_fails_load(plan: TrailerTokenPlan) -> bool {
    plan == TrailerTokenPlan::MintForTrailer
}

/// Whether the returned minter is the trailer-bound one: only the
/// minting branch replaces `mintStreamPoToken`; every other path
/// keeps the load's own minter.
pub fn minter_rebound_to_trailer(plan: TrailerTokenPlan) -> bool {
    plan == TrailerTokenPlan::MintForTrailer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> TrailerTokenFacts {
        TrailerTokenFacts {
            has_trailer: true,
            status_is_ok: false,
            has_stream_token: true,
            has_token_minter: true,
        }
    }

    #[test]
    fn a_playing_trailer_mints_its_own_token() {
        assert_eq!(
            trailer_token_plan(facts()),
            TrailerTokenPlan::MintForTrailer
        );
        let direct = TrailerTokenFacts {
            has_token_minter: false,
            ..facts()
        };
        assert_eq!(
            trailer_token_plan(direct),
            TrailerTokenPlan::MintFromAttestation
        );
    }

    #[test]
    fn no_takeover_or_no_token_keeps_the_stream_token() {
        for changed in [
            TrailerTokenFacts {
                has_trailer: false,
                ..facts()
            },
            TrailerTokenFacts {
                status_is_ok: true,
                ..facts()
            },
            TrailerTokenFacts {
                has_stream_token: false,
                ..facts()
            },
        ] {
            assert_eq!(
                trailer_token_plan(changed),
                TrailerTokenPlan::KeepStreamToken
            );
        }
        // Even with no minter either, a tokenless load mints
        // nothing for the trailer.
        let tokenless = TrailerTokenFacts {
            has_stream_token: false,
            has_token_minter: false,
            ..facts()
        };
        assert_eq!(
            trailer_token_plan(tokenless),
            TrailerTokenPlan::KeepStreamToken
        );
    }

    #[test]
    fn a_missing_attestation_token_plays_tokenless() {
        assert_eq!(attestation_trailer_token(Some("tok")), Some("tok"));
        assert_eq!(attestation_trailer_token(None), None);
        assert_eq!(attestation_trailer_token(Some("")), Some(""));
    }

    #[test]
    fn only_the_minter_path_propagates_and_rebinds() {
        assert!(mint_failure_fails_load(TrailerTokenPlan::MintForTrailer));
        assert!(!mint_failure_fails_load(
            TrailerTokenPlan::MintFromAttestation
        ));
        assert!(!mint_failure_fails_load(TrailerTokenPlan::KeepStreamToken));
        assert!(minter_rebound_to_trailer(TrailerTokenPlan::MintForTrailer));
        assert!(!minter_rebound_to_trailer(
            TrailerTokenPlan::MintFromAttestation
        ));
        assert!(!minter_rebound_to_trailer(
            TrailerTokenPlan::KeepStreamToken
        ));
    }
}
