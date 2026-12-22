//! Port of `src/renderer/helpers/downloadRecording.js`.
//!
//! Caller boundary: the caller supplies the download's fields plus the
//! translator `t` and the duration/byte formatters (the JavaScript
//! imports `formatDurationAsTimestamp` from `utils.js` and
//! `formatBytes` from `fileSize.js`), so this module only decides what
//! the recording row shows. No JavaScript unit test covers this helper,
//! so the tests below are derived from the source branches.

/// Whether a live recording can be stopped and kept. iOS never marks a
/// download as live.
pub fn can_stop_recording(live: Option<bool>, status: &str) -> bool {
    live == Some(true) && status == "downloading"
}

/// The recording status line: the localized "Recording" label, then the
/// recorded duration and size when they are known, joined with `•`.
/// Empty parts are dropped, as with the original's `filter(Boolean)`.
pub fn recording_status_text(
    recorded_seconds: Option<f64>,
    recorded_bytes: Option<f64>,
    translate: &dyn Fn(&str) -> String,
    format_duration: &dyn Fn(f64) -> String,
    format_bytes: &dyn Fn(f64) -> String,
) -> String {
    let parts = [
        translate("Downloads.Recording"),
        recorded_seconds
            .filter(|seconds| seconds.is_finite())
            .map(format_duration)
            .unwrap_or_default(),
        recorded_bytes
            .filter(|bytes| bytes.is_finite())
            .map(format_bytes)
            .unwrap_or_default(),
    ];
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" • ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_live_downloading_recordings_can_stop() {
        assert!(can_stop_recording(Some(true), "downloading"));
        assert!(!can_stop_recording(Some(true), "paused"));
        assert!(!can_stop_recording(Some(false), "downloading"));
        assert!(!can_stop_recording(None, "downloading"));
    }

    #[test]
    fn status_text_joins_known_parts() {
        let text = recording_status_text(
            Some(65.0),
            Some(2048.0),
            &|key| format!("[{key}]"),
            &|seconds| format!("{seconds}s"),
            &|bytes| format!("{bytes}B"),
        );
        assert_eq!(text, "[Downloads.Recording] • 65s • 2048B");
    }

    #[test]
    fn status_text_drops_missing_and_non_finite_parts() {
        let translate = |_: &str| "Recording".to_string();
        let duration = |seconds: f64| format!("{seconds}s");
        let bytes = |bytes: f64| format!("{bytes}B");
        assert_eq!(
            recording_status_text(None, None, &translate, &duration, &bytes),
            "Recording"
        );
        assert_eq!(
            recording_status_text(
                Some(f64::NAN),
                Some(f64::INFINITY),
                &translate,
                &duration,
                &bytes
            ),
            "Recording"
        );
        assert_eq!(
            recording_status_text(Some(5.0), None, &translate, &duration, &bytes),
            "Recording • 5s"
        );
        // An empty translation is dropped too, like `filter(Boolean)`.
        assert_eq!(
            recording_status_text(Some(5.0), None, &|_| String::new(), &duration, &bytes),
            "5s"
        );
    }
}
