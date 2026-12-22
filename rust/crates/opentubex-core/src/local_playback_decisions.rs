//! Playback-source decisions, ported from `shouldRequestAccountPlayer`,
//! `wantsVisionOsStreams`, `canStartFromVisionOsStreams`,
//! `pageStreamsFitPlayer`, and the post-ID path match of
//! `getLocalPostIdOfVideoId` / `createPostIdError` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the store getters, `isSignedInToYouTube`,
//! `isAgeRestrictedPlayability`, and `isVisionOsStreamsEnabled` arrive
//! as plain values, as do the parsed playability fields; requesting
//! the player responses stays with the caller. There is no direct
//! JavaScript unit test for these helpers, so the tests follow the
//! source branches.

/// The playability fields the account-player decision reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Playability<'a> {
    pub status: Option<&'a str>,
    pub reason: Option<&'a str>,
    /// `isAgeRestrictedPlayability(playability)` in the source.
    pub age_restricted: bool,
}

/// Whether to request the video as the signed-in YouTube account,
/// because YouTube asks signed-out viewers to sign in, as for a bot
/// check, an IP block, or an age restriction. `requested` is whether
/// the user asked to play this video with the account, which otherwise
/// only happens with the setting that does it for every such video.
pub fn should_request_account_player(
    requested: bool,
    account_playback_setting: bool,
    signed_in: bool,
    playability: Option<Playability<'_>>,
) -> bool {
    if !(requested || account_playback_setting) || !signed_in {
        return false;
    }
    let Some(playability) = playability else {
        return false;
    };
    if playability.status == Some("LOGIN_REQUIRED") {
        return true;
    }
    if playability.status != Some("UNPLAYABLE") {
        return false;
    }
    // The user asked after the error, which judged the reason in
    // English. Its language here is the content language's, like an
    // unplayable "Please sign in".
    requested
        || playability.reason == Some("Please sign in")
        || playability.reason == Some("Sign in to confirm your age")
        || playability.age_restricted
}

/// Whether playback loads of the built-in engine try the visionOS
/// streams. They lack the SABR and legacy formats that the user may
/// have chosen instead. `vision_os_enabled` is
/// `isVisionOsStreamsEnabled(videoId)`, which also checks whether
/// googlevideo refused this video's streams.
pub fn wants_vision_os_streams(
    built_in_streams: &str,
    default_video_format: &str,
    vision_os_enabled: bool,
) -> bool {
    built_in_streams != "sabr" && default_video_format != "legacy" && vision_os_enabled
}

/// Whether a visionOS response can start playback before the WEB
/// metadata arrives. Panoramic videos need the WEB session for their
/// HLS rendition. `partial_spherical` is
/// `data.playerConfig?.vrConfig?.partialSpherical`, and
/// `projection_types` holds each adaptive format's `projectionType`.
pub fn can_start_from_vision_os_streams(
    partial_spherical: Option<bool>,
    projection_types: &[Option<&str>],
) -> bool {
    partial_spherical != Some(true)
        && projection_types
            .iter()
            .all(|projection| matches!(projection, None | Some("") | Some("RECTANGULAR")))
}

/// Whether a watch page's stream URLs fit the player script loaded
/// for it. Some sessions get a variant of the script, such as
/// `player_es6_tcl`, with its own signature timestamp and URL
/// transforms; googlevideo refuses the page's streams deciphered with
/// the default one. `page_timestamp` is `Number(ytConfig?.STS)`, so
/// `NaN` when the page names none.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN timestamp must fit, as in JS
pub fn page_streams_fit_player(page_timestamp: f64, player_signature_timestamp: f64) -> bool {
    !(page_timestamp > 0.0) || page_timestamp == player_signature_timestamp
}

/// The post ID a resolved pathname names (`/^\/post\/([\w-]+)\/?$/`),
/// or `None` for anything else. YouTube shares posts as youtu.be
/// links, and lists some in trending, with IDs that look like a
/// video's; their watch page redirects to the post.
pub fn post_id_from_path(pathname: &str) -> Option<&str> {
    let rest = pathname.strip_prefix("/post/")?;
    let id = rest.strip_suffix('/').unwrap_or(rest);
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(id)
}

/// The error for a video ID that YouTube resolves to a post, which
/// the watch page opens instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostIdError {
    pub message: String,
    pub post_id: String,
}

pub fn create_post_id_error(video_id: &str, post_id: &str) -> PostIdError {
    PostIdError {
        message: format!("{video_id} is the ID of post {post_id}"),
        post_id: post_id.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playability<'a>(status: &'a str, reason: Option<&'a str>) -> Option<Playability<'a>> {
        Some(Playability {
            status: Some(status),
            reason,
            age_restricted: false,
        })
    }

    #[test]
    fn account_player_needs_opt_in_and_sign_in() {
        let login = playability("LOGIN_REQUIRED", None);
        assert!(should_request_account_player(true, false, true, login));
        assert!(should_request_account_player(false, true, true, login));
        assert!(!should_request_account_player(false, false, true, login));
        assert!(!should_request_account_player(true, true, false, login));
        assert!(!should_request_account_player(true, true, true, None));
        assert!(!should_request_account_player(
            true,
            true,
            true,
            playability("OK", None)
        ));
    }

    #[test]
    fn unplayable_needs_a_sign_in_reason_unless_requested() {
        for reason in ["Please sign in", "Sign in to confirm your age"] {
            assert!(should_request_account_player(
                false,
                true,
                true,
                playability("UNPLAYABLE", Some(reason))
            ));
        }
        assert!(!should_request_account_player(
            false,
            true,
            true,
            playability("UNPLAYABLE", Some("Bitte anmelden"))
        ));
        assert!(!should_request_account_player(
            false,
            true,
            true,
            playability("UNPLAYABLE", None)
        ));
        // Asking after the error is enough on its own.
        assert!(should_request_account_player(
            true,
            false,
            true,
            playability("UNPLAYABLE", Some("Bitte anmelden"))
        ));
        let age_restricted = Some(Playability {
            status: Some("UNPLAYABLE"),
            reason: Some("Altersbeschränkung"),
            age_restricted: true,
        });
        assert!(should_request_account_player(
            false,
            true,
            true,
            age_restricted
        ));
    }

    #[test]
    fn vision_os_streams_yield_to_sabr_and_legacy() {
        assert!(wants_vision_os_streams("visionos", "dash", true));
        assert!(!wants_vision_os_streams("sabr", "dash", true));
        assert!(!wants_vision_os_streams("visionos", "legacy", true));
        assert!(!wants_vision_os_streams("visionos", "dash", false));
    }

    #[test]
    fn panoramic_vision_os_waits_for_the_web_session() {
        assert!(can_start_from_vision_os_streams(None, &[]));
        assert!(can_start_from_vision_os_streams(
            Some(false),
            &[None, Some(""), Some("RECTANGULAR")]
        ));
        assert!(!can_start_from_vision_os_streams(Some(true), &[None]));
        assert!(!can_start_from_vision_os_streams(
            None,
            &[Some("RECTANGULAR"), Some("MESH")]
        ));
    }

    #[test]
    fn page_streams_fit_without_a_page_timestamp() {
        assert!(page_streams_fit_player(f64::NAN, 12345.0));
        assert!(page_streams_fit_player(0.0, 12345.0));
        assert!(page_streams_fit_player(-1.0, 12345.0));
        assert!(page_streams_fit_player(12345.0, 12345.0));
        assert!(!page_streams_fit_player(999.0, 12345.0));
    }

    #[test]
    fn post_paths_name_their_post() {
        assert_eq!(post_id_from_path("/post/abc-DEF_123"), Some("abc-DEF_123"));
        assert_eq!(post_id_from_path("/post/abc/"), Some("abc"));
        assert_eq!(post_id_from_path("/post/"), None);
        assert_eq!(post_id_from_path("/post//"), None);
        assert_eq!(post_id_from_path("/post/a/b"), None);
        assert_eq!(post_id_from_path("/post/a.b"), None);
        assert_eq!(post_id_from_path("/watch/abc"), None);
        assert_eq!(post_id_from_path("post/abc"), None);

        let error = create_post_id_error("video1", "post1");
        assert_eq!(error.message, "video1 is the ID of post post1");
        assert_eq!(error.post_id, "post1");
    }
}
