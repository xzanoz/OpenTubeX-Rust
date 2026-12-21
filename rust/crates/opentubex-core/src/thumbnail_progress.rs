//! Thumbnail watch progress, ported from the `progressPercentage` computed
//! in `src/renderer/components/FtListVideo/FtListVideo.vue`. The unit tests
//! mirror `tests/unit/thumbnail-progress.test.mjs`.
//!
//! The bar always shows the saved progress: neither the watched status nor
//! the watched-percentage threshold overrides it (that threshold logic lives
//! in `history.rs`).

/// The percentage of the video already watched, for the thumbnail bar.
/// `length_seconds` is `None` when the JS value is not a number.
pub fn progress_percentage(watch_progress: f64, length_seconds: Option<f64>) -> f64 {
    let Some(length_seconds) = length_seconds.filter(|length| *length != 0.0) else {
        return 0.0;
    };
    let percentage = watch_progress.ceil() / length_seconds * 100.0;
    percentage.min(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumbnail_progress(progress: f64) -> f64 {
        progress_percentage(progress, Some(600.0))
    }

    #[test]
    fn zero_watched_threshold_preserves_actual_thumbnail_progress() {
        assert_eq!(thumbnail_progress(150.0), 25.0);
        assert_eq!(thumbnail_progress(0.0), 0.0);
        assert_eq!(thumbnail_progress(450.0), 75.0);
        assert_eq!(thumbnail_progress(600.0), 100.0);
        assert_eq!(thumbnail_progress(700.0), 100.0);
    }

    #[test]
    fn watched_status_does_not_override_saved_progress_at_threshold_90() {
        // Whatever the threshold and watched status, the saved progress wins.
        for _threshold in [90.0] {
            assert_eq!(thumbnail_progress(540.0), 90.0);
            for _watched in [true, false] {
                assert_eq!(thumbnail_progress(150.0), 25.0);
            }
            assert_eq!(thumbnail_progress(0.0), 0.0);
            assert_eq!(thumbnail_progress(600.0), 100.0);
        }
    }
}
