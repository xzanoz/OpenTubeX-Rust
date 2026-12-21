//! Port of the pure `fillTsVideoGap` from
//! `src/renderer/helpers/player/twitchTsVideoGap.js` (Shaka registration
//! excluded).
//!
//! Shaka transmuxes TS video and audio into separate MP4 tracks. When
//! Twitch's video stops early within a segment, its final MP4 sample ends
//! before the audio track, causing Shaka to seek across the gap. Hold that
//! frame instead.

use std::borrow::Cow;

const VIDEO_TIMESCALE: f64 = 90_000.0;
const MIN_GAP_TICKS: f64 = VIDEO_TIMESCALE / 2.0;

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn find_box(bytes: &[u8], start: usize, end: usize, kind: &[u8; 4]) -> Option<(usize, usize)> {
    let mut offset = start;
    while offset + 8 <= end {
        let size = read_u32(bytes, offset) as usize;
        if size < 8 || offset + size > end {
            return None;
        }
        if &bytes[offset + 4..offset + 8] == kind {
            return Some((offset + 8, offset + size));
        }
        offset += size;
    }
    None
}

/// Extend the final TS video sample when the segment has a video hole.
/// Borrows the input unchanged when there is nothing to fill, like the
/// original returning the same buffer.
pub fn fill_ts_video_gap(bytes: &[u8], segment_duration: f64) -> Cow<'_, [u8]> {
    if !segment_duration.is_finite() || segment_duration <= 0.0 {
        return Cow::Borrowed(bytes);
    }
    let trun = find_box(bytes, 0, bytes.len(), b"moof")
        .and_then(|(start, end)| find_box(bytes, start, end, b"traf"))
        .and_then(|(start, end)| find_box(bytes, start, end, b"trun"));
    let Some((trun_start, trun_end)) = trun.filter(|(start, end)| start + 12 <= *end) else {
        return Cow::Borrowed(bytes);
    };

    let flags = read_u32(bytes, trun_start) & 0x00ff_ffff;
    let count = read_u32(bytes, trun_start + 4);
    if flags & 0x100 == 0 || count == 0 {
        return Cow::Borrowed(bytes);
    }
    let mut offset = trun_start + 8;
    if flags & 0x1 != 0 {
        offset += 4;
    }
    if flags & 0x4 != 0 {
        offset += 4;
    }
    let sample_size = 4
        + if flags & 0x200 != 0 { 4 } else { 0 }
        + if flags & 0x400 != 0 { 4 } else { 0 }
        + if flags & 0x800 != 0 { 4 } else { 0 };
    let mut duration: u64 = 0;
    let mut last_duration_offset = 0;
    for _ in 0..count {
        if offset + sample_size > trun_end {
            return Cow::Borrowed(bytes);
        }
        last_duration_offset = offset;
        duration += u64::from(read_u32(bytes, offset));
        offset += sample_size;
    }

    let missing = (segment_duration * VIDEO_TIMESCALE).round() - duration as f64;
    let last = f64::from(read_u32(bytes, last_duration_offset));
    if missing < MIN_GAP_TICKS || last + missing > f64::from(u32::MAX) {
        return Cow::Borrowed(bytes);
    }
    let mut filled = bytes.to_vec();
    filled[last_duration_offset..last_duration_offset + 4]
        .copy_from_slice(&((last + missing) as u32).to_be_bytes());
    Cow::Owned(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(payload.len() + 8);
        bytes.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(payload);
        bytes
    }

    fn segment(durations: &[u32]) -> Vec<u8> {
        let mut trun = Vec::new();
        trun.extend_from_slice(&0x0100_0f01u32.to_be_bytes());
        trun.extend_from_slice(&(durations.len() as u32).to_be_bytes());
        trun.extend_from_slice(&0u32.to_be_bytes());
        for duration in durations {
            trun.extend_from_slice(&duration.to_be_bytes());
            trun.extend_from_slice(&[0; 12]);
        }
        make_box(b"moof", &make_box(b"traf", &make_box(b"trun", &trun)))
    }

    fn sample_durations(bytes: &[u8]) -> Vec<u32> {
        let count = read_u32(bytes, 28) as usize;
        (0..count).map(|i| read_u32(bytes, 36 + i * 16)).collect()
    }

    // Mirrors tests/unit/twitch-ts-video-gap.test.mjs.
    #[test]
    fn fills_a_hole_by_holding_the_final_frame_through_the_segment_end() {
        let bytes = segment(&[90_000, 90_000, 90_000]);
        let result = fill_ts_video_gap(&bytes, 10.0);
        assert_eq!(sample_durations(&result), [90_000, 90_000, 720_000]);
    }

    #[test]
    fn leaves_small_gaps_and_invalid_segments_unchanged() {
        let bytes = segment(&[90_000, 90_000, 90_000]);
        // 3s of samples in a 3.4s segment: below the half-second minimum.
        assert!(matches!(fill_ts_video_gap(&bytes, 3.4), Cow::Borrowed(_)));
        assert!(matches!(fill_ts_video_gap(&bytes, 0.0), Cow::Borrowed(_)));
        assert!(matches!(
            fill_ts_video_gap(&bytes, f64::NAN),
            Cow::Borrowed(_)
        ));
        assert!(matches!(fill_ts_video_gap(&[], 10.0), Cow::Borrowed(_)));
    }
}
