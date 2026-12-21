//! Watch fallback warning, ported from `handleVideoInfoError` and
//! `isYtDlpPlaying` in `src/renderer/views/Watch/videoInfoLoad.js`.
//!
//! When the Invidious-compatible API fails and the load falls back to the
//! local API, which contacts YouTube directly, the user is warned once,
//! before the direct request. A private or restricted error from
//! Invidious must not replace playback yt-dlp already started. The
//! caller owns the toasts, the loads and the recovery script; this
//! decides what happens, in order.

/// Whether yt-dlp already plays the video, such as after switching to it
/// while the backend's metadata request was pending, so a failed request
/// must not show its error over the playback.
pub fn is_yt_dlp_playing(
    active_playback_engine: &str,
    manifest_present: bool,
    legacy_format_count: usize,
) -> bool {
    active_playback_engine == "yt-dlp" && (manifest_present || legacy_format_count > 0)
}

/// The backend a failed load falls back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackBackend {
    Local,
    Invidious,
}

/// The error a failed load shows, when it shows one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownError {
    /// The private-video error.
    Private,
    /// A restricted-playback error type, such as age restriction.
    Restricted(String),
    /// The backend error's own message.
    Message,
}

/// What a failed video load does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoInfoErrorOutcome {
    /// Fall back to the other backend. `warn_before_direct_request` is
    /// the one warning shown before a direct local request, for a
    /// playback load and a downloaded-metadata load alike;
    /// `api_error_toast` is the clickable API error toast a playback
    /// load also shows, and `falling_back_toast` the local API's
    /// "falling back" notice.
    Fallback {
        to: FallbackBackend,
        metadata_only: bool,
        warn_before_direct_request: bool,
        api_error_toast: bool,
        falling_back_toast: bool,
    },
    /// Downloaded metadata could not be restored and no fallback is
    /// allowed: log it and leave playback alone.
    MetadataOnlyFailed,
    /// A downloaded copy finished the load without metadata.
    DownloadedFinished,
    /// A private or restricted video: loading stops, and the error
    /// shows only when yt-dlp is not already playing it.
    Restricted {
        is_loading: bool,
        show_error: Option<ShownError>,
        show_thumbnail: bool,
    },
    /// Try the IP block recovery script, then show the error unless the
    /// recovery reloaded, a download finished, or yt-dlp took over.
    RecoverThenError,
}

/// The state `handleVideoInfoError` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoInfoError<'a> {
    /// The backend that failed: `local`, `invidious` or `yattee`.
    pub backend: &'a str,
    /// The `backendPreference` setting.
    pub backend_preference: &'a str,
    /// The `backendFallback` setting.
    pub backend_fallback: bool,
    pub supports_local_api: bool,
    /// Only downloaded metadata was loading, not playback.
    pub metadata_only: bool,
    pub error_message: &'a str,
    /// The restricted-playback error type of the message, if any.
    pub restricted_error_type: Option<&'a str>,
    /// A downloaded copy can finish this load without metadata.
    pub finish_downloaded_without_metadata: bool,
    pub yt_dlp_playing: bool,
}

fn uses_invidious_api(backend: &str) -> bool {
    backend == "invidious" || backend == "yattee"
}

fn is_private(message: &str) -> bool {
    let message = message.to_lowercase();
    message.contains("private video") || message.contains("video is private")
}

/// Decides a failed load, as `handleVideoInfoError` does.
pub fn handle_video_info_error(error: &VideoInfoError) -> VideoInfoErrorOutcome {
    // The local API always falls back to Invidious.
    let is_local = error.backend == "local";
    let can_fallback = if is_local {
        error.backend_preference == "local"
            && error.backend_fallback
            && !error.error_message.contains("private")
            && !error.error_message.contains("unavailable")
    } else {
        error.supports_local_api
            && uses_invidious_api(error.backend_preference)
            && error.backend_fallback
    };
    let to = if is_local {
        FallbackBackend::Invidious
    } else {
        FallbackBackend::Local
    };
    if error.metadata_only {
        return if can_fallback {
            VideoInfoErrorOutcome::Fallback {
                to,
                metadata_only: true,
                warn_before_direct_request: !is_local,
                api_error_toast: false,
                falling_back_toast: false,
            }
        } else {
            VideoInfoErrorOutcome::MetadataOnlyFailed
        };
    }
    if can_fallback {
        return VideoInfoErrorOutcome::Fallback {
            to,
            metadata_only: false,
            // Warn once, before the direct request.
            warn_before_direct_request: !is_local,
            api_error_toast: true,
            falling_back_toast: is_local,
        };
    }
    if !is_local {
        let private = error.restricted_error_type.is_none() && is_private(error.error_message);
        if error.restricted_error_type.is_some() || private {
            if private && error.finish_downloaded_without_metadata {
                return VideoInfoErrorOutcome::DownloadedFinished;
            }
            return VideoInfoErrorOutcome::Restricted {
                is_loading: false,
                show_error: if error.yt_dlp_playing {
                    None
                } else if private {
                    Some(ShownError::Private)
                } else {
                    error
                        .restricted_error_type
                        .map(|kind| ShownError::Restricted(kind.to_string()))
                },
                show_thumbnail: !error.yt_dlp_playing,
            };
        }
    }
    VideoInfoErrorOutcome::RecoverThenError
}

/// After the recovery attempt: whether the error shows. Switching to
/// yt-dlp during the recovery can already play the video, and its error
/// must not replace that playback.
pub fn error_shown_after_recovery(
    still_current_load: bool,
    recovery_reloaded: bool,
    finish_downloaded_without_metadata: bool,
    yt_dlp_playing: bool,
) -> bool {
    still_current_load
        && !recovery_reloaded
        && !finish_downloaded_without_metadata
        && !yt_dlp_playing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(metadata_only: bool, message: &str) -> VideoInfoError<'_> {
        VideoInfoError {
            backend: "invidious",
            backend_preference: "invidious",
            backend_fallback: true,
            supports_local_api: true,
            metadata_only,
            error_message: message,
            restricted_error_type: None,
            finish_downloaded_without_metadata: false,
            yt_dlp_playing: false,
        }
    }

    #[test]
    fn watch_fallback_warns_once_before_a_direct_request() {
        // A downloaded-metadata load and a playback load alike: the
        // warning comes first, then the local request.
        for metadata_only in [false, true] {
            let outcome = handle_video_info_error(&error(metadata_only, "Invidious failed"));
            let mut events = Vec::new();
            if let VideoInfoErrorOutcome::Fallback {
                to,
                metadata_only: metadata,
                warn_before_direct_request,
                ..
            } = outcome
            {
                assert_eq!(metadata, metadata_only);
                if warn_before_direct_request {
                    events.push("warning");
                }
                assert_eq!(to, FallbackBackend::Local);
                events.push("local");
            }
            assert_eq!(events, ["warning", "local"]);
        }
    }

    #[test]
    fn a_private_or_restricted_error_does_not_replace_yt_dlp_playback() {
        for (message, restricted) in [
            ("This video is private", None),
            ("Sign in to confirm your age", Some("age")),
        ] {
            let mut failed = error(false, message);
            failed.backend_fallback = false;
            failed.restricted_error_type = restricted;
            failed.yt_dlp_playing = is_yt_dlp_playing("yt-dlp", true, 0);
            assert!(failed.yt_dlp_playing);
            assert_eq!(
                handle_video_info_error(&failed),
                VideoInfoErrorOutcome::Restricted {
                    is_loading: false,
                    show_error: None,
                    show_thumbnail: false,
                }
            );
        }
    }

    #[test]
    fn the_same_errors_show_when_nothing_is_playing() {
        let mut private = error(false, "This video is private");
        private.backend_fallback = false;
        assert_eq!(
            handle_video_info_error(&private),
            VideoInfoErrorOutcome::Restricted {
                is_loading: false,
                show_error: Some(ShownError::Private),
                show_thumbnail: true,
            }
        );

        let mut restricted = error(false, "Sign in to confirm your age");
        restricted.backend_fallback = false;
        restricted.restricted_error_type = Some("age");
        assert!(matches!(
            handle_video_info_error(&restricted),
            VideoInfoErrorOutcome::Restricted {
                show_error: Some(ShownError::Restricted(ref kind)),
                ..
            } if kind == "age"
        ));
    }

    #[test]
    fn no_fallback_and_no_restriction_recovers_then_shows_unless_yt_dlp_took_over() {
        let mut failed = error(false, "Invidious failed");
        failed.backend_fallback = false;
        assert_eq!(
            handle_video_info_error(&failed),
            VideoInfoErrorOutcome::RecoverThenError
        );
        assert!(error_shown_after_recovery(true, false, false, false));
        assert!(!error_shown_after_recovery(true, false, false, true));
        assert!(!error_shown_after_recovery(true, true, false, false));
        assert!(!error_shown_after_recovery(false, false, false, false));
    }
}
