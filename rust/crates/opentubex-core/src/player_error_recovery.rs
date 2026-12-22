//! Player error recovery decisions, ported from
//! `src/renderer/views/Watch/playerErrorRecovery.js`: the order the
//! recovery strategies are tried in, which of them apply to an error,
//! the specific 403 messages, and the format fallback choice.
//!
//! Caller boundary: the caller owns the player, the view, timers, and
//! reload budgets. It describes the error and playback state as plain
//! values, tries each applicable strategy in order until one handles
//! the error (the source loop stops at the first `recover` that
//! returns true), and performs the reloads and fallbacks itself.
//! Network reachability and stream-URL checks stay with the caller,
//! passed in as booleans.

/// Delay before retrying an Android transient HTTP error in place.
pub const ANDROID_HTTP_ERROR_RETRY_DELAY_MS: u64 = 750;
pub const HTTP_STATUS_FORBIDDEN: u16 = 403;
pub const HTTP_STATUS_RATE_LIMITED: u16 = 429;
pub const RATE_LIMITED_MESSAGE: &str = "[BAD_HTTP_STATUS: 429] Ratelimited";
pub const SESSION_EXPIRED_MESSAGE: &str =
    "[BAD_HTTP_STATUS: 403] YouTube watch session expired. Please reopen this video.";
pub const VIDEO_ERROR_SESSION_EXPIRED_MESSAGE: &str =
    "[VIDEO_ERROR] YouTube watch session expired. Please reopen this video.";

/// The Shaka error codes the strategies branch on; anything else is
/// `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerErrorCode {
    HttpError,
    Timeout,
    BadHttpStatus,
    VideoError,
    Other,
}

/// One entry of `PLAYER_ERROR_STRATEGIES`, in source order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryStrategy {
    /// Offline HTTP error: keep the stream, Shaka retries on the
    /// window online event.
    KeepStreamWhileOffline,
    /// Recoverable network error: retry once the host is reachable.
    RetryWhenReachable,
    /// Android transient HTTP error: retry in place after a delay.
    RetryAndroidTransientHttp,
    /// Timeout: retry once reachable, treating it as a lost
    /// connection.
    RetryTimeoutWhenReachable,
    /// yt-dlp engine: refresh its streams once.
    RefreshYtDlpStreams,
    /// HTTP 429: rate limited.
    RateLimited,
    /// HTTP 403: forbidden stream recovery.
    ForbiddenStream,
    /// Legacy format video error after the session expired.
    LegacySessionExpired,
    /// Always applies: refresh the SABR stream.
    RefreshSabrStream,
    /// Always applies: recover the built-in stream after a network
    /// error.
    RecoverBuiltInStream,
    /// yt-dlp engine: fall back to the other playback engine.
    YtDlpEngineFallback,
    /// Always applies: fall back to another format.
    FallBackToOtherFormat,
}

/// The error and playback state the `applies` checks read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryContext {
    pub code: PlayerErrorCode,
    /// The HTTP status from the error data, for `BadHttpStatus`.
    pub http_status: Option<u16>,
    pub online: bool,
    /// The active playback engine is yt-dlp.
    pub yt_dlp_engine: bool,
    /// `isRecoverableNetworkError` on the error's cause.
    pub recoverable_network_error: bool,
    /// The in-place network retry budget is still available.
    pub network_retry_available: bool,
    pub android_transient_http_recovery_enabled: bool,
    /// The active format is the legacy one.
    pub legacy_format: bool,
    /// The streaming data expiry has passed.
    pub session_expired: bool,
}

/// The strategies that apply, in the order the source tries them.
/// The last three groups always apply, so the list is never empty;
/// a strategy whose recovery fails falls through to the next.
pub fn applicable_strategies(context: &RecoveryContext) -> Vec<RecoveryStrategy> {
    use PlayerErrorCode::{BadHttpStatus, HttpError, Timeout, VideoError};
    use RecoveryStrategy::*;
    let mut strategies = Vec::new();
    if context.code == HttpError && !context.online {
        strategies.push(KeepStreamWhileOffline);
    }
    if context.code == HttpError && !context.yt_dlp_engine && context.recoverable_network_error {
        strategies.push(RetryWhenReachable);
    }
    if context.code == HttpError
        && context.network_retry_available
        && context.android_transient_http_recovery_enabled
    {
        strategies.push(RetryAndroidTransientHttp);
    }
    if context.code == Timeout && !context.yt_dlp_engine {
        strategies.push(RetryTimeoutWhenReachable);
    }
    if context.yt_dlp_engine {
        strategies.push(RefreshYtDlpStreams);
    }
    if context.code == BadHttpStatus && context.http_status == Some(HTTP_STATUS_RATE_LIMITED) {
        strategies.push(RateLimited);
    }
    if context.code == BadHttpStatus && context.http_status == Some(HTTP_STATUS_FORBIDDEN) {
        strategies.push(ForbiddenStream);
    }
    if context.code == VideoError && context.legacy_format && context.session_expired {
        strategies.push(LegacySessionExpired);
    }
    strategies.push(RefreshSabrStream);
    strategies.push(RecoverBuiltInStream);
    if context.yt_dlp_engine {
        strategies.push(YtDlpEngineFallback);
    }
    strategies.push(FallBackToOtherFormat);
    strategies
}

/// The specific 403 message: an expired session first, then the
/// music-video geo-block variant, then the plain IP-block one.
pub fn forbidden_stream_message(session_expired: bool, is_music_video: bool) -> &'static str {
    if session_expired {
        SESSION_EXPIRED_MESSAGE
    } else if is_music_video {
        "[BAD_HTTP_STATUS: 403] Potential causes: IP block, streaming URL deciphering failed or music video geo-block"
    } else {
        "[BAD_HTTP_STATUS: 403] Potential causes: IP block or streaming URL deciphering failed"
    }
}

/// How the yt-dlp refresh treats the failed source: a timeout keeps
/// the cached source and reloads the error's own URL, any other
/// error invalidates the source first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YtDlpRefreshPlan {
    pub invalidate_source: bool,
    pub reload_error_url: bool,
}

pub fn yt_dlp_refresh_plan(code: PlayerErrorCode) -> YtDlpRefreshPlan {
    let timeout = code == PlayerErrorCode::Timeout;
    YtDlpRefreshPlan {
        invalidate_source: !timeout,
        reload_error_url: timeout,
    }
}

/// The active playback format, for the format fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveFormat {
    Dash,
    Legacy,
    Audio,
}

/// What `fallBackToOtherFormat` decides before any await.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatFallback {
    /// Stop playback recovery: try the other engine, else show the
    /// unable-to-recover error. Audio is an explicit mode, never a
    /// silent fallback for a broken video stream.
    Stop,
    /// Switch to the DASH format.
    FallBackToDash,
    /// DASH failed: prepare the legacy formats, then fall back to
    /// them if ready, else stop.
    PrepareLegacyFormats,
}

pub fn format_fallback(
    active_format: ActiveFormat,
    manifest_is_sabr: bool,
    is_live: bool,
    is_post_live_dvr: bool,
    legacy_format_count: usize,
) -> FormatFallback {
    if active_format == ActiveFormat::Dash
        && manifest_is_sabr
        && !is_live
        && !is_post_live_dvr
        && legacy_format_count == 0
    {
        return FormatFallback::Stop;
    }
    if is_live || is_post_live_dvr {
        return if active_format == ActiveFormat::Dash {
            FormatFallback::Stop
        } else {
            FormatFallback::FallBackToDash
        };
    }
    match active_format {
        ActiveFormat::Dash => FormatFallback::PrepareLegacyFormats,
        ActiveFormat::Legacy => FormatFallback::Stop,
        ActiveFormat::Audio => FormatFallback::FallBackToDash,
    }
}

/// The unable-to-recover message shown when stopping, prefixed with
/// the caller's error label.
pub fn unable_to_recover_message(error_label: &str) -> String {
    format!("{error_label} Unable to recover the video stream. Please reload this video.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(code: PlayerErrorCode) -> RecoveryContext {
        RecoveryContext {
            code,
            http_status: None,
            online: true,
            yt_dlp_engine: false,
            recoverable_network_error: false,
            network_retry_available: false,
            android_transient_http_recovery_enabled: false,
            legacy_format: false,
            session_expired: false,
        }
    }

    #[test]
    fn always_applying_strategies_close_the_list() {
        assert_eq!(
            applicable_strategies(&context(PlayerErrorCode::Other)),
            [
                RecoveryStrategy::RefreshSabrStream,
                RecoveryStrategy::RecoverBuiltInStream,
                RecoveryStrategy::FallBackToOtherFormat,
            ]
        );
    }

    #[test]
    fn offline_http_error_keeps_the_stream_first() {
        let mut ctx = context(PlayerErrorCode::HttpError);
        ctx.online = false;
        ctx.recoverable_network_error = true;
        let strategies = applicable_strategies(&ctx);
        assert_eq!(strategies[0], RecoveryStrategy::KeepStreamWhileOffline);
        assert_eq!(strategies[1], RecoveryStrategy::RetryWhenReachable);
    }

    #[test]
    fn android_retry_needs_budget_and_setting() {
        let mut ctx = context(PlayerErrorCode::HttpError);
        ctx.network_retry_available = true;
        assert!(!applicable_strategies(&ctx).contains(&RecoveryStrategy::RetryAndroidTransientHttp));
        ctx.android_transient_http_recovery_enabled = true;
        assert!(applicable_strategies(&ctx).contains(&RecoveryStrategy::RetryAndroidTransientHttp));
    }

    #[test]
    fn yt_dlp_engine_gets_refresh_and_engine_fallback() {
        let mut ctx = context(PlayerErrorCode::Timeout);
        ctx.yt_dlp_engine = true;
        let strategies = applicable_strategies(&ctx);
        // A yt-dlp timeout skips the reachable retry.
        assert!(!strategies.contains(&RecoveryStrategy::RetryTimeoutWhenReachable));
        assert_eq!(strategies[0], RecoveryStrategy::RefreshYtDlpStreams);
        assert_eq!(
            strategies[strategies.len() - 2],
            RecoveryStrategy::YtDlpEngineFallback
        );
    }

    #[test]
    fn status_and_legacy_strategies() {
        let mut ctx = context(PlayerErrorCode::BadHttpStatus);
        ctx.http_status = Some(429);
        assert!(applicable_strategies(&ctx).contains(&RecoveryStrategy::RateLimited));
        ctx.http_status = Some(403);
        let strategies = applicable_strategies(&ctx);
        assert!(strategies.contains(&RecoveryStrategy::ForbiddenStream));
        assert!(!strategies.contains(&RecoveryStrategy::RateLimited));

        let mut ctx = context(PlayerErrorCode::VideoError);
        ctx.legacy_format = true;
        assert!(!applicable_strategies(&ctx).contains(&RecoveryStrategy::LegacySessionExpired));
        ctx.session_expired = true;
        assert!(applicable_strategies(&ctx).contains(&RecoveryStrategy::LegacySessionExpired));
    }

    #[test]
    fn forbidden_messages() {
        assert_eq!(
            forbidden_stream_message(true, true),
            SESSION_EXPIRED_MESSAGE
        );
        assert!(forbidden_stream_message(false, true).ends_with("music video geo-block"));
        assert!(forbidden_stream_message(false, false).ends_with("deciphering failed"));
    }

    #[test]
    fn yt_dlp_refresh_plan_by_code() {
        assert_eq!(
            yt_dlp_refresh_plan(PlayerErrorCode::Timeout),
            YtDlpRefreshPlan {
                invalidate_source: false,
                reload_error_url: true,
            }
        );
        assert_eq!(
            yt_dlp_refresh_plan(PlayerErrorCode::HttpError),
            YtDlpRefreshPlan {
                invalidate_source: true,
                reload_error_url: false,
            }
        );
    }

    #[test]
    fn format_fallback_decisions() {
        use ActiveFormat::*;
        // SABR DASH with no legacy formats stops instead of dropping
        // to audio.
        assert_eq!(
            format_fallback(Dash, true, false, false, 0),
            FormatFallback::Stop
        );
        assert_eq!(
            format_fallback(Dash, true, false, false, 2),
            FormatFallback::PrepareLegacyFormats
        );
        assert_eq!(
            format_fallback(Dash, false, true, false, 2),
            FormatFallback::Stop
        );
        assert_eq!(
            format_fallback(Legacy, false, true, false, 2),
            FormatFallback::FallBackToDash
        );
        assert_eq!(
            format_fallback(Legacy, false, false, false, 2),
            FormatFallback::Stop
        );
        assert_eq!(
            format_fallback(Audio, false, false, false, 2),
            FormatFallback::FallBackToDash
        );
        assert_eq!(
            unable_to_recover_message("[VIDEO_ERROR]"),
            "[VIDEO_ERROR] Unable to recover the video stream. Please reload this video."
        );
    }
}
