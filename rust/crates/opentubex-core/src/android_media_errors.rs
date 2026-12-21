//! Android media errors, ported from
//! `src/renderer/helpers/player/androidMediaErrors.js`.
//!
//! Android WebView can deliver an error event while `video.error` is null.
//! Shaka rejects an in-flight load even without a MediaError, so those
//! stale events are kept out of the new load while actual failures are
//! delivered. The DOM listener binding is not ported; this is the
//! decision its capture-phase handler makes.

/// Whether an event reaching the video element should be stopped before
/// other listeners see it: only an `error` event targeted at the video
/// itself while it has no current media error (`error_code` is `None`,
/// JavaScript's `video.error === null`).
pub fn should_suppress_android_media_error(
    event_type: &str,
    target_is_video: bool,
    error_code: Option<i32>,
) -> bool {
    event_type == "error" && target_is_video && error_code.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_media_error_does_not_abort_the_replacement_source_load() {
        assert!(should_suppress_android_media_error("error", true, None));
        // Other events, and errors from descendants such as a <source>,
        // are delivered as usual.
        assert!(!should_suppress_android_media_error(
            "loadedmetadata",
            true,
            None
        ));
        assert!(!should_suppress_android_media_error("error", false, None));
    }

    #[test]
    fn real_media_errors_still_reach_the_pending_source_load() {
        for code in [1, 2, 3, 4] {
            assert!(!should_suppress_android_media_error(
                "error",
                true,
                Some(code)
            ));
        }
    }
}
