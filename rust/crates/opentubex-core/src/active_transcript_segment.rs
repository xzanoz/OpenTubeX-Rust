//! Port of `src/renderer/components/WatchVideoTranscript/activeTranscriptSegment.js`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TranscriptSegment {
    pub index: i64,
    pub start: f64,
    pub end: f64,
    /// Greatest end time through this position; `None` mirrors a missing
    /// `activeUntil`, which the original treats as positive infinity.
    pub active_until: Option<f64>,
}

/// Finds the latest-starting cue that is active at the current playback
/// time, or -1 when none is.
pub fn find_active_transcript_segment_index(
    segments: &[TranscriptSegment],
    current_time: f64,
) -> i64 {
    let mut low = 0isize;
    let mut high = segments.len() as isize - 1;
    let mut candidate = -1isize;

    while low <= high {
        let middle = (low + high) / 2;
        if segments[middle as usize].start <= current_time {
            candidate = middle;
            low = middle + 1;
        } else {
            high = middle - 1;
        }
    }

    let mut index = candidate;
    while index >= 0 {
        let segment = &segments[index as usize];
        if current_time < segment.end {
            return segment.index;
        }
        if segment.active_until.unwrap_or(f64::INFINITY) <= current_time {
            break;
        }
        index -= 1;
    }

    -1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(index: i64, start: f64, end: f64, active_until: Option<f64>) -> TranscriptSegment {
        TranscriptSegment {
            index,
            start,
            end,
            active_until,
        }
    }

    fn segments() -> [TranscriptSegment; 3] {
        [
            segment(0, 0.0, 10.0, Some(10.0)),
            segment(1, 4.0, 5.0, Some(10.0)),
            segment(2, 12.0, 13.0, Some(13.0)),
        ]
    }

    // Mirrors tests/unit/active-transcript-segment.test.mjs.
    #[test]
    fn falls_back_to_an_earlier_overlapping_cue_when_the_latest_cue_has_ended() {
        assert_eq!(find_active_transcript_segment_index(&segments(), 4.5), 1);
        assert_eq!(find_active_transcript_segment_index(&segments(), 6.0), 0);
    }

    #[test]
    fn returns_no_cue_in_transcript_gaps_or_outside_its_range() {
        assert_eq!(find_active_transcript_segment_index(&[], 0.0), -1);
        assert_eq!(find_active_transcript_segment_index(&segments(), -1.0), -1);
        assert_eq!(find_active_transcript_segment_index(&segments(), 11.0), -1);
        assert_eq!(find_active_transcript_segment_index(&segments(), 13.0), -1);
    }

    #[test]
    fn checks_earlier_overlapping_cues_when_active_until_is_missing() {
        let legacy = [segment(0, 0.0, 10.0, None), segment(1, 4.0, 5.0, None)];
        assert_eq!(find_active_transcript_segment_index(&legacy, 6.0), 0);
    }
}
