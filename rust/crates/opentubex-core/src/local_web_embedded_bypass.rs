//! The WEB_EMBEDDED age-restriction fallback of a video load, ported
//! from the embedded-player block inside `loadLocalVideoInfo` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: creating the embedded session, loading the player
//! script, and the `getBasicInfo` request stay with the caller, which
//! reports the playability facts and the bypass answer's shape and
//! performs the adoption this module decides. The age-restriction
//! check on the raw response (`isAgeRestrictedPlayability`) arrives
//! as a flag. There is no direct JavaScript unit test for this
//! fallback, so the tests follow the source branches.

/// Whether to try the embedded player: an unplayable or
/// sign-in-required video whose reason is the age check, or a video
/// whose trailer is age-restricted (the trailer then plays through
/// the embedded player instead). `reason` is the parsed
/// `info.playability_status.reason`; `age_restricted` is
/// `isAgeRestrictedPlayability` on the raw response, which also
/// recognizes the restriction when the reason is localized.
pub fn should_try_web_embedded(
    status: Option<&str>,
    reason: Option<&str>,
    age_restricted: bool,
    has_trailer: bool,
    trailer_age_restricted: bool,
) -> bool {
    ((status == Some("UNPLAYABLE") || status == Some("LOGIN_REQUIRED"))
        && (reason == Some("Sign in to confirm your age") || age_restricted))
        || (has_trailer && trailer_age_restricted)
}

/// Which video the embedded request asks for: the trailer's, named by
/// the error screen, when an age-restricted trailer is what plays;
/// the video's own otherwise. The error screen's ID is passed through
/// as found, so a screen without one yields `None`, as the source
/// hands `undefined` to `getBasicInfo`.
pub fn bypass_video_id<'a>(
    has_trailer: bool,
    trailer_age_restricted: bool,
    error_screen_video_id: Option<&'a str>,
    video_id: &'a str,
) -> Option<&'a str> {
    if has_trailer && trailer_age_restricted {
        error_screen_video_id
    } else {
        Some(video_id)
    }
}

/// The embedded request's shape. The session copies the WEB session's
/// visitor data and, once ready, its player (the signature timestamp
/// inside it is what `getBasicInfo` needs); the content PO token is
/// the load's own, which may be absent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebEmbeddedRequest {
    pub client_type: &'static str,
    pub client: &'static str,
    pub video_id: Option<String>,
    pub copy_visitor_data: bool,
    pub assign_player: bool,
    pub po_token: Option<String>,
}

pub fn web_embedded_request(video_id: Option<&str>, po_token: Option<&str>) -> WebEmbeddedRequest {
    WebEmbeddedRequest {
        client_type: "WEB_EMBEDDED",
        client: "WEB_EMBEDDED",
        video_id: video_id.map(str::to_string),
        copy_visitor_data: true,
        assign_player: true,
        po_token: po_token.map(str::to_string),
    }
}

/// Whether the bypass answer replaces the original info: only an `OK`
/// status with streaming data. Anything else, and any failure, keeps
/// the original response, trailer included.
pub fn adopts_bypass(status: Option<&str>, has_streaming_data: bool) -> bool {
    status == Some("OK") && has_streaming_data
}

/// The fields adoption copies from the bypass info, in source order.
/// The client info switches to the embedded session's client too, and
/// the trailer flags clear, since the video itself now plays.
pub const ADOPTED_FIELDS: [&str; 6] = [
    "playability_status",
    "streaming_data",
    "basic_info.start_timestamp",
    "basic_info.duration",
    "captions",
    "storyboards",
];

/// The warning logged when the fallback errors; the original response
/// is used instead.
pub const FAILURE_WARNING: &str =
    "WEB_EMBEDDED fallback errored, using the original response instead";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_age_checked_video_tries_the_embedded_player() {
        assert!(should_try_web_embedded(
            Some("UNPLAYABLE"),
            Some("Sign in to confirm your age"),
            false,
            false,
            false
        ));
        assert!(should_try_web_embedded(
            Some("LOGIN_REQUIRED"),
            Some("Sign in to confirm your age"),
            false,
            false,
            false
        ));
        // A localized reason still counts through the raw check.
        assert!(should_try_web_embedded(
            Some("UNPLAYABLE"),
            Some("Masuk untuk mengonfirmasi usia Anda"),
            true,
            false,
            false
        ));
    }

    #[test]
    fn other_refusals_do_not_try_it() {
        // Private, removed, or region-blocked: not an age check.
        assert!(!should_try_web_embedded(
            Some("UNPLAYABLE"),
            Some("Private video"),
            false,
            false,
            false
        ));
        assert!(!should_try_web_embedded(
            Some("LOGIN_REQUIRED"),
            Some("Sign in to confirm you're not a bot"),
            false,
            false,
            false
        ));
        // A playable video never needs the fallback, whatever the
        // reason field holds.
        assert!(!should_try_web_embedded(
            Some("OK"),
            Some("Sign in to confirm your age"),
            true,
            false,
            false
        ));
        assert!(!should_try_web_embedded(None, None, false, false, false));
    }

    #[test]
    fn an_age_restricted_trailer_tries_it_on_its_own() {
        assert!(should_try_web_embedded(
            Some("UNPLAYABLE"),
            Some("This video is unavailable"),
            false,
            true,
            true
        ));
        // A trailer that plays normally is not a reason.
        assert!(!should_try_web_embedded(
            Some("UNPLAYABLE"),
            Some("This video is unavailable"),
            false,
            true,
            false
        ));
        assert!(!should_try_web_embedded(
            Some("UNPLAYABLE"),
            Some("This video is unavailable"),
            false,
            false,
            true
        ));
    }

    #[test]
    fn the_trailer_id_is_requested_only_for_a_trailer() {
        assert_eq!(
            bypass_video_id(true, true, Some("trailer-id"), "video-id"),
            Some("trailer-id")
        );
        // An error screen without a video ID passes undefined through.
        assert_eq!(bypass_video_id(true, true, None, "video-id"), None);
        assert_eq!(
            bypass_video_id(true, false, Some("trailer-id"), "video-id"),
            Some("video-id")
        );
        assert_eq!(
            bypass_video_id(false, false, None, "video-id"),
            Some("video-id")
        );
    }

    #[test]
    fn the_request_reuses_the_web_session() {
        let request = web_embedded_request(Some("video-id"), Some("token"));
        assert_eq!(request.client_type, "WEB_EMBEDDED");
        assert_eq!(request.client, "WEB_EMBEDDED");
        assert_eq!(request.video_id.as_deref(), Some("video-id"));
        assert!(request.copy_visitor_data);
        assert!(request.assign_player);
        assert_eq!(request.po_token.as_deref(), Some("token"));
        // The token may be absent, as on a load that minted none.
        assert_eq!(web_embedded_request(None, None).po_token, None);
    }

    #[test]
    fn only_a_playable_bypass_is_adopted() {
        assert!(adopts_bypass(Some("OK"), true));
        assert!(!adopts_bypass(Some("OK"), false));
        assert!(!adopts_bypass(Some("UNPLAYABLE"), true));
        assert!(!adopts_bypass(None, true));
        assert_eq!(ADOPTED_FIELDS.len(), 6);
        assert_eq!(
            FAILURE_WARNING,
            "WEB_EMBEDDED fallback errored, using the original response instead"
        );
    }
}
