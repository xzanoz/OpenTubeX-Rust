//! Requesting the visionOS client's `/player` response, ported from
//! `requestVisionOsStreams`, `requestVisionOsPlayer`, and
//! `getVisionOsActionsSession` in `src/renderer/helpers/api/local.js`,
//! with the Apple TV fallback check of `getLocalAppleTvVideoInfo`.
//! The streams cache is ported in `local_visionos_streams_cache`, the
//! visitor-data pool in `local_visitor_data`, and the fallback reasons
//! in `visionos_streams`.
//!
//! Caller boundary: the HTTP request, the shared session, the visitor
//! pool, and abort signals stay with the caller, which performs the
//! request these decisions shape and reports its outcome. Client
//! constants (`Constants.CLIENTS.VISIONOS`) arrive as values. No
//! JavaScript unit test covers this request directly, so the tests
//! follow the source branches.

/// How long a visionOS request may take. It usually answers within
/// half a second; a slower answer delays the WEB streams' token.
pub const VISIONOS_STREAMS_TIMEOUT_MS: u64 = 5_000;
/// The fallback reason that earns one retry with another visitor:
/// YouTube assigns the experiment per visitor, so another one usually
/// plays in full.
pub const STREAMS_TOKEN_EXPERIMENT_REASON: &str =
    "streams that stop after about a minute without a PO token";
/// The player endpoint, asked for plain JSON.
pub const VISIONOS_PLAYER_URL: &str =
    "https://www.youtube.com/youtubei/v1/player?prettyPrint=false&alt=json";

/// Where a request's visitor data comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisitorSource {
    /// The spare pool, refilled for the next video.
    Pool,
    /// Fetched fresh outside network recovery, so a canceled preview
    /// stays out of the pool and its speculative refill.
    FreshOutsideRecovery,
}

pub fn visitor_source(is_preview: bool) -> VisitorSource {
    if is_preview {
        VisitorSource::FreshOutsideRecovery
    } else {
        VisitorSource::Pool
    }
}

/// Whether the request skips the network-recovery queue: previews must
/// never delay browsing, so they skip it and run outside recovery.
pub fn skips_network_recovery(is_preview: bool) -> bool {
    is_preview
}

/// What a fallback reason leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackStep {
    /// Use the visionOS streams.
    UseStreams,
    /// Ask again with another visitor.
    RetryWithAnotherVisitor,
    /// Fall back to the WEB streams for this reason.
    UseWebStreams,
}

/// The step for one response's fallback reason. `already_retried`
/// marks the second response, whose reason stands either way.
pub fn fallback_step(reason: Option<&str>, already_retried: bool) -> FallbackStep {
    match reason {
        None => FallbackStep::UseStreams,
        Some(STREAMS_TOKEN_EXPERIMENT_REASON) if !already_retried => {
            FallbackStep::RetryWithAnotherVisitor
        }
        Some(_) => FallbackStep::UseWebStreams,
    }
}

/// What a failed request leads to: a canceled preview is silent,
/// anything else falls back to the WEB streams.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestFailure {
    Silent,
    UseWebStreams,
}

pub fn request_failure(preview_aborted: bool) -> RequestFailure {
    if preview_aborted {
        RequestFailure::Silent
    } else {
        RequestFailure::UseWebStreams
    }
}

/// The visionOS client constants the request context is built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisionOsClient<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub device_make: &'a str,
    pub device_model: &'a str,
    pub os_name: &'a str,
    pub os_version: &'a str,
    pub user_agent: &'a str,
    /// `Constants.CLIENT_NAME_IDS.VISIONOS`, for the header.
    pub name_id: &'a str,
}

/// The client fields assigned onto a copy of the shared session's
/// context, so the shared session never carries a video's visitor
/// data. The browser name and version are deleted, the platform is
/// mobile, the language is the current content language (the shared
/// session keeps the one it was created with), and `gl` is the watch
/// page's when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisionOsContext<'a> {
    pub client_name: &'a str,
    pub client_version: &'a str,
    pub device_make: &'a str,
    pub device_model: &'a str,
    pub platform: &'static str,
    pub os_name: &'a str,
    pub os_version: &'a str,
    pub user_agent: &'a str,
    pub hl: &'a str,
    pub visitor_data: &'a str,
    pub gl: Option<&'a str>,
    pub delete_browser_name: bool,
    pub delete_browser_version: bool,
}

pub fn visionos_context<'a>(
    client: &VisionOsClient<'a>,
    content_language: &'a str,
    visitor_data: &'a str,
    watch_page_gl: Option<&'a str>,
) -> VisionOsContext<'a> {
    VisionOsContext {
        client_name: client.name,
        client_version: client.version,
        device_make: client.device_make,
        device_model: client.device_model,
        platform: "MOBILE",
        os_name: client.os_name,
        os_version: client.os_version,
        user_agent: client.user_agent,
        hl: content_language,
        visitor_data,
        gl: watch_page_gl,
        delete_browser_name: true,
        delete_browser_version: true,
    }
}

/// The request headers, in the source's order.
pub fn visionos_headers<'a>(
    client: &VisionOsClient<'a>,
    visitor_data: &'a str,
) -> [(&'static str, &'a str); 6] {
    [
        ("Accept", "*/*"),
        ("Accept-Language", "*"),
        ("Content-Type", "application/json"),
        ("User-Agent", client.user_agent),
        ("X-Goog-Visitor-Id", visitor_data),
        ("X-Youtube-Client-Name", client.name_id),
    ]
}

/// The client-version header, sent beside [`visionos_headers`].
pub fn visionos_version_header<'a>(client: &VisionOsClient<'a>) -> (&'static str, &'a str) {
    ("X-Youtube-Client-Version", client.version)
}

/// The error for a non-OK response.
pub fn http_error(status: u16) -> String {
    format!("visionOS /player responded with HTTP {status}")
}

/// Whether the shared actions session is created: lazily, once, and
/// again after a failure cleared it. It is generated locally and only
/// constructs `VideoInfo`s, never carrying visitor data.
pub fn actions_session_created(has_shared_session: bool) -> bool {
    !has_shared_session
}

/// The Apple TV fallback check: the app plays the HLS manifest, which
/// live streams have too, so an OK response without one cannot be
/// used, and a response for another video never can. A refusal with
/// its reason for this video is kept, so the error can show it.
pub fn apple_tv_fallback_reason(
    status: Option<&str>,
    has_hls_manifest: bool,
    response_video_id: Option<&str>,
    video_id: &str,
) -> Option<&'static str> {
    if status == Some("OK") && !has_hls_manifest {
        return Some("no HLS manifest");
    }
    let for_this_video = response_video_id.unwrap_or(video_id) == video_id;
    if status.is_some() && for_this_video {
        None
    } else {
        Some("response for another video")
    }
}

/// The error an Apple TV `ERROR` status throws: its reason, or the
/// generic unavailable text, with the interstitial description after
/// a colon when it adds anything. `VideoInfo` rejects the status
/// without its reason, so this throws instead.
pub fn apple_tv_error_message(reason: Option<&str>, description: Option<&str>) -> String {
    let reason = match reason {
        Some(text) if !text.is_empty() => text,
        _ => "This video is unavailable",
    };
    match description {
        Some(text) if !text.is_empty() && text != reason => format!("{reason}: {text}"),
        _ => reason.to_string(),
    }
}

/// How long an Apple TV refusal waits for the WEB client to tell
/// whether the video is paid.
pub const APPLE_TV_PAID_CHECK_MS: u64 = 2_000;

/// Whether the WEB paid check runs: only an unplayable refusal can be
/// a paid video visionOS calls unavailable or blocked.
pub fn apple_tv_paid_check_runs(status: &str) -> bool {
    status == "UNPLAYABLE"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> VisionOsClient<'static> {
        VisionOsClient {
            name: "VISIONOS",
            version: "1.0",
            device_make: "Apple",
            device_model: "RealityDevice",
            os_name: "visionOS",
            os_version: "2.0",
            user_agent: "visionOS agent",
            name_id: "101",
        }
    }

    #[test]
    fn previews_stay_out_of_the_pool_and_the_queue() {
        assert_eq!(visitor_source(true), VisitorSource::FreshOutsideRecovery);
        assert_eq!(visitor_source(false), VisitorSource::Pool);
        assert!(skips_network_recovery(true));
        assert!(!skips_network_recovery(false));
    }

    #[test]
    fn the_token_experiment_retries_once_with_another_visitor() {
        assert_eq!(fallback_step(None, false), FallbackStep::UseStreams);
        assert_eq!(
            fallback_step(Some(STREAMS_TOKEN_EXPERIMENT_REASON), false),
            FallbackStep::RetryWithAnotherVisitor
        );
        assert_eq!(
            fallback_step(Some(STREAMS_TOKEN_EXPERIMENT_REASON), true),
            FallbackStep::UseWebStreams
        );
        assert_eq!(
            fallback_step(Some("no streams"), false),
            FallbackStep::UseWebStreams
        );
    }

    #[test]
    fn a_canceled_preview_fails_silently() {
        assert_eq!(request_failure(true), RequestFailure::Silent);
        assert_eq!(request_failure(false), RequestFailure::UseWebStreams);
    }

    #[test]
    fn the_context_is_the_visionos_client_on_a_copy() {
        let context = visionos_context(&client(), "de", "visitor", Some("DE"));
        assert_eq!(context.client_name, "VISIONOS");
        assert_eq!(context.platform, "MOBILE");
        assert_eq!(context.hl, "de");
        assert_eq!(context.visitor_data, "visitor");
        assert_eq!(context.gl, Some("DE"));
        assert!(context.delete_browser_name);
        assert!(context.delete_browser_version);
        // Without a watch page there is no country to copy.
        assert_eq!(visionos_context(&client(), "en", "v", None).gl, None);
    }

    #[test]
    fn the_headers_name_the_client_and_visitor() {
        let headers = visionos_headers(&client(), "visitor");
        assert!(headers.contains(&("X-Goog-Visitor-Id", "visitor")));
        assert!(headers.contains(&("X-Youtube-Client-Name", "101")));
        assert!(headers.contains(&("User-Agent", "visionOS agent")));
        assert_eq!(
            visionos_version_header(&client()),
            ("X-Youtube-Client-Version", "1.0")
        );
        assert_eq!(http_error(403), "visionOS /player responded with HTTP 403");
    }

    #[test]
    fn the_actions_session_is_lazy_and_shared() {
        assert!(actions_session_created(false));
        assert!(!actions_session_created(true));
    }

    #[test]
    fn apple_tv_needs_the_hls_manifest_of_this_video() {
        assert_eq!(
            apple_tv_fallback_reason(Some("OK"), true, Some("abc"), "abc"),
            None
        );
        assert_eq!(
            apple_tv_fallback_reason(Some("OK"), false, Some("abc"), "abc"),
            Some("no HLS manifest")
        );
        // A refusal for this video is kept for its reason.
        assert_eq!(
            apple_tv_fallback_reason(Some("UNPLAYABLE"), false, None, "abc"),
            None
        );
        assert_eq!(
            apple_tv_fallback_reason(Some("OK"), true, Some("xyz"), "abc"),
            Some("response for another video")
        );
        assert_eq!(
            apple_tv_fallback_reason(None, true, Some("abc"), "abc"),
            Some("response for another video")
        );
    }

    #[test]
    fn an_apple_tv_error_carries_its_reason_and_description() {
        assert_eq!(
            apple_tv_error_message(Some("Gone"), Some("Removed by the uploader")),
            "Gone: Removed by the uploader"
        );
        assert_eq!(apple_tv_error_message(Some("Gone"), Some("Gone")), "Gone");
        assert_eq!(
            apple_tv_error_message(Some(""), None),
            "This video is unavailable"
        );
        assert_eq!(
            apple_tv_error_message(None, Some("")),
            "This video is unavailable"
        );
        assert!(apple_tv_paid_check_runs("UNPLAYABLE"));
        assert!(!apple_tv_paid_check_runs("LOGIN_REQUIRED"));
    }
}
