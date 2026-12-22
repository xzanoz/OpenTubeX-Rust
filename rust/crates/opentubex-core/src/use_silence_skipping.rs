//! Pure rules from `src/renderer/components/FtShakaVideoPlayer/opentubex/useSilenceSkipping.js`.
//! Caller owns Vue reactivity, Shaka requests, Web Audio analysers, media
//! elements, timers, and seeking; this module only decides ranges/thresholds.

pub const ANALYSIS_GAP_SECONDS: f64 = 1.0;
pub const ANALYSIS_PLAYBACK_RATE: f64 = 4.0;
pub const ANALYSER_FFT_SIZE: usize = 4096;
pub const AUDIBLE_PEAK_THRESHOLD_DB: f64 = -25.0;
pub const BUFFER_RETENTION_SECONDS: f64 = 30.0;
pub const FALLBACK_THRESHOLD_DB: f64 = -40.0;
pub const HYSTERESIS_DB: f64 = 3.0;
pub const MAX_CAPTURED_SEGMENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_HISTORY_SAMPLES: usize = 600;
pub const MIN_HISTORY_SAMPLES: usize = 60;
pub const MIN_SILENCE_SECONDS: f64 = 0.7;
pub const MIN_SKIP_SECONDS: f64 = 0.25;
pub const RANGE_MERGE_GAP_SECONDS: f64 = 0.05;
pub const SILENCE_END_PADDING_SECONDS: f64 = 0.15;
pub const SPEECH_PEAK_THRESHOLD_DB: f64 = -35.0;
pub const THRESHOLD_UPDATE_INTERVAL_SAMPLES: u32 = 30;
pub const SILENT_DB: f64 = -100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SilenceRange {
    pub start: f64,
    pub end: f64,
}

/// Drop ranges shorter than the minimum, sort by start, merge close ranges.
pub fn merge_silence_ranges(ranges: &[SilenceRange]) -> Vec<SilenceRange> {
    let mut kept: Vec<SilenceRange> = ranges
        .iter()
        .copied()
        .filter(|r| r.end - r.start >= MIN_SILENCE_SECONDS)
        .collect();
    kept.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut merged: Vec<SilenceRange> = Vec::new();
    for current in kept {
        match merged.last_mut() {
            Some(prev) if current.start <= prev.end + RANGE_MERGE_GAP_SECONDS => {
                prev.end = prev.end.max(current.end);
            }
            _ => merged.push(current),
        }
    }
    merged
}

/// Dynamic threshold from volume history; `None` until enough samples.
pub fn dynamic_threshold_db(history: &[f64]) -> Option<f64> {
    if history.len() < MIN_HISTORY_SAMPLES {
        return None;
    }
    let mut sorted = history.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let noise_floor = sorted[(sorted.len() as f64 * 0.15).floor() as usize];
    Some((noise_floor + 3.0).clamp(-60.0, -30.0))
}

/// Push a finite sample, evicting oldest beyond the history cap.
pub fn push_volume_sample(history: &mut Vec<f64>, volume_db: f64) {
    if volume_db.is_finite() {
        history.push(volume_db);
        if history.len() > MAX_HISTORY_SAMPLES {
            history.remove(0);
        }
    }
}

pub fn amplitude_to_db(amplitude: f64) -> f64 {
    if amplitude == 0.0 {
        SILENT_DB
    } else {
        20.0 * amplitude.log10()
    }
}

/// Audible peak, or speech peak above dynamic threshold plus hysteresis.
pub fn contains_audible_sound(peak_db: f64, volume_db: f64, dynamic_db: f64) -> bool {
    peak_db >= AUDIBLE_PEAK_THRESHOLD_DB
        || (peak_db >= SPEECH_PEAK_THRESHOLD_DB && volume_db > dynamic_db + HYSTERESIS_DB)
}

/// Seek target inside a silence range, if the skip is long enough.
pub fn skip_target(range: SilenceRange, current_time: f64) -> Option<f64> {
    let target = range.end - SILENCE_END_PADDING_SECONDS;
    (target - current_time >= MIN_SKIP_SECONDS).then_some(target)
}

/// Whether a captured segment ending at `end` may be released.
pub fn should_release_segment(end: f64, end_time: f64) -> bool {
    end.is_finite() && end <= end_time
}

pub fn captured_bytes_within_limit(bytes: usize) -> bool {
    bytes <= MAX_CAPTURED_SEGMENT_BYTES
}

/// Generation tracker: requests begun before a reset are no longer current.
/// Caller maps request objects to stable ids.
#[derive(Default)]
pub struct RequestPresentationTracker {
    presentation: u64,
    seen: Vec<(u64, u64)>,
}

impl RequestPresentationTracker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn begin_request(&mut self, id: u64) {
        if !self.seen.iter().any(|(seen_id, _)| *seen_id == id) {
            self.seen.push((id, self.presentation));
        }
    }
    pub fn is_current(&self, id: u64) -> bool {
        self.seen
            .iter()
            .any(|(seen_id, gen)| *seen_id == id && *gen == self.presentation)
    }
    pub fn reset(&mut self) {
        self.presentation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: f64, end: f64) -> SilenceRange {
        SilenceRange { start, end }
    }

    #[test]
    fn short_ranges_dropped_and_close_ranges_merged() {
        let merged = merge_silence_ranges(&[range(2.0, 3.0), range(0.0, 0.5), range(3.04, 4.0)]);
        assert_eq!(merged, vec![range(2.0, 4.0)]);
    }

    #[test]
    fn threshold_needs_minimum_history_and_clamps() {
        assert_eq!(dynamic_threshold_db(&[-50.0; 59]), None);
        assert_eq!(dynamic_threshold_db(&[-50.0; 60]), Some(-47.0));
        assert_eq!(dynamic_threshold_db(&[-10.0; 60]), Some(-30.0));
        assert_eq!(dynamic_threshold_db(&[-90.0; 60]), Some(-60.0));
    }

    #[test]
    fn history_is_capped_and_ignores_non_finite() {
        let mut history = vec![-50.0; MAX_HISTORY_SAMPLES];
        push_volume_sample(&mut history, f64::NAN);
        assert_eq!(history.len(), MAX_HISTORY_SAMPLES);
        push_volume_sample(&mut history, -20.0);
        assert_eq!(history.len(), MAX_HISTORY_SAMPLES);
        assert_eq!(history.last(), Some(&-20.0));
    }

    #[test]
    fn db_and_audibility_rules() {
        assert_eq!(amplitude_to_db(0.0), -100.0);
        assert!((amplitude_to_db(0.1) + 20.0).abs() < 1e-9);
        assert!(contains_audible_sound(-25.0, -90.0, -40.0));
        assert!(contains_audible_sound(-35.0, -36.0, -40.0));
        assert!(!contains_audible_sound(-35.0, -37.0, -40.0));
        assert!(!contains_audible_sound(-36.0, -10.0, -40.0));
    }

    #[test]
    fn skip_target_keeps_end_padding_and_minimum() {
        assert_eq!(skip_target(range(1.0, 3.0), 1.0), Some(2.85));
        assert_eq!(skip_target(range(1.0, 3.0), 2.7), None);
    }

    #[test]
    fn release_and_capture_limits() {
        assert!(should_release_segment(5.0, 5.0));
        assert!(!should_release_segment(5.1, 5.0));
        assert!(!should_release_segment(f64::INFINITY, 5.0));
        assert!(captured_bytes_within_limit(MAX_CAPTURED_SEGMENT_BYTES));
        assert!(!captured_bytes_within_limit(MAX_CAPTURED_SEGMENT_BYTES + 1));
    }

    #[test]
    fn tracker_invalidates_after_reset() {
        let mut tracker = RequestPresentationTracker::new();
        tracker.begin_request(7);
        assert!(tracker.is_current(7));
        assert!(!tracker.is_current(8));
        tracker.reset();
        assert!(!tracker.is_current(7));
        tracker.begin_request(7);
        assert!(!tracker.is_current(7));
        tracker.begin_request(9);
        assert!(tracker.is_current(9));
    }
}
