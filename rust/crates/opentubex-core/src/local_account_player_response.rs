//! Accepting the signed-in account's `/player` response, ported from
//! `requestAccountPlayerResponse` in
//! `src/renderer/helpers/api/local.js`. Whether to ask the account at
//! all is ported in `local_playback_decisions`
//! (`shouldRequestAccountPlayer`).
//!
//! Caller boundary: importing the account module and sending its
//! request stay with the caller, which feeds the response fields
//! these decisions read. A missing field is `None`, a missing list a
//! count of zero, as the source's optional chaining sees them. No
//! JavaScript unit test covers this acceptance directly, so the tests
//! follow the source branches.

/// The account response fields the acceptance reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccountPlayerResponse<'a> {
    pub status: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub video_id: Option<&'a str>,
    pub is_live: bool,
    pub has_hls_manifest: bool,
    pub has_dash_manifest: bool,
    pub adaptive_format_count: usize,
    pub format_count: usize,
}

/// Whether the response carries streams that can play: ongoing streams
/// play only from a manifest, anything else from a manifest or a
/// format list.
pub fn has_playable_streams(response: &AccountPlayerResponse) -> bool {
    let has_manifest = response.has_hls_manifest || response.has_dash_manifest;
    if response.is_live {
        has_manifest
    } else {
        has_manifest || response.adaptive_format_count > 0 || response.format_count > 0
    }
}

/// Whether the account can play the video: an OK response for this
/// video with streams. Anything else falls back to the signed-out
/// result, as does a failed request.
pub fn account_response_accepted(response: &AccountPlayerResponse, video_id: &str) -> bool {
    response.status == Some("OK")
        && response.video_id == Some(video_id)
        && has_playable_streams(response)
}

/// The warning when the account cannot play it either, naming the
/// status and reason it answered with (`undefined` where the source
/// interpolates a missing field).
pub fn cannot_play_warning(video_id: &str, response: &AccountPlayerResponse) -> String {
    format!(
        "The YouTube account cannot play {video_id} either: {}: {}",
        response.status.unwrap_or("undefined"),
        response.reason.unwrap_or("undefined")
    )
}

/// The warning when it can, naming why YouTube asked to sign in.
pub fn playing_with_account_warning(video_id: &str, sign_in_reason: Option<&str>) -> String {
    format!(
        "Playing {video_id} with the YouTube account, as YouTube asked to sign in: {}",
        sign_in_reason.unwrap_or("undefined")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> AccountPlayerResponse<'static> {
        AccountPlayerResponse {
            status: Some("OK"),
            reason: None,
            video_id: Some("abc"),
            adaptive_format_count: 3,
            ..AccountPlayerResponse::default()
        }
    }

    #[test]
    fn an_ok_response_with_formats_is_accepted() {
        assert!(account_response_accepted(&ok(), "abc"));
        let legacy_only = AccountPlayerResponse {
            adaptive_format_count: 0,
            format_count: 1,
            ..ok()
        };
        assert!(account_response_accepted(&legacy_only, "abc"));
        let manifest_only = AccountPlayerResponse {
            adaptive_format_count: 0,
            has_dash_manifest: true,
            ..ok()
        };
        assert!(account_response_accepted(&manifest_only, "abc"));
    }

    #[test]
    fn a_live_stream_needs_a_manifest() {
        let live_formats = AccountPlayerResponse {
            is_live: true,
            ..ok()
        };
        assert!(!account_response_accepted(&live_formats, "abc"));
        let live_manifest = AccountPlayerResponse {
            is_live: true,
            has_hls_manifest: true,
            adaptive_format_count: 0,
            ..ok()
        };
        assert!(account_response_accepted(&live_manifest, "abc"));
    }

    #[test]
    fn refusals_and_other_videos_are_rejected() {
        let refused = AccountPlayerResponse {
            status: Some("LOGIN_REQUIRED"),
            reason: Some("Sign in"),
            ..ok()
        };
        assert!(!account_response_accepted(&refused, "abc"));
        assert!(!account_response_accepted(&ok(), "xyz"));
        let no_streams = AccountPlayerResponse {
            adaptive_format_count: 0,
            ..ok()
        };
        assert!(!account_response_accepted(&no_streams, "abc"));
        assert!(!account_response_accepted(
            &AccountPlayerResponse::default(),
            "abc"
        ));
    }

    #[test]
    fn the_warnings_name_the_outcome() {
        let refused = AccountPlayerResponse {
            status: Some("UNPLAYABLE"),
            reason: Some("Private video"),
            ..ok()
        };
        assert_eq!(
            cannot_play_warning("abc", &refused),
            "The YouTube account cannot play abc either: UNPLAYABLE: Private video"
        );
        assert_eq!(
            cannot_play_warning("abc", &AccountPlayerResponse::default()),
            "The YouTube account cannot play abc either: undefined: undefined"
        );
        assert_eq!(
            playing_with_account_warning("abc", Some("Please sign in")),
            "Playing abc with the YouTube account, as YouTube asked to sign in: Please sign in"
        );
    }
}
