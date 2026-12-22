//! Media-prefix cached ranges and MP4 segment lookup, ported from the pure
//! helpers of `src/renderer/helpers/player/mediaPrefixCache.js`
//! (`flattenRange`, `sliceRangeBytes`, and `findMp4SegmentRangeAtTime`).
//!
//! Caller boundary: fetching, the cache, and Shaka stay with the caller
//! (the player bridge), which owns the chunks and feeds them in. Byte
//! offsets are `f64`, the JavaScript number the original computes with.
//! Where the original's `DataView` reads would throw on a truncated `sidx`
//! box, this port returns `None`, the same answer it gives for a box that
//! does not cover the target time. The tests mirror the
//! `findMp4SegmentRangeAtTime` case in
//! `tests/unit/media-prefix-cache.test.mjs`; the range helpers have no
//! JavaScript test and are covered from the source.

/// One cached byte range as the original keeps it: the chunks received so
/// far, or the flattened bytes once the range is complete.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CachedMediaRange {
    /// The file offset the range starts at.
    pub start: i64,
    pub chunks: Vec<Vec<u8>>,
    pub flat: Option<Vec<u8>>,
    pub received_bytes: usize,
    pub done: bool,
}

/// `flattenRange`: the range's bytes as one buffer. A completed range
/// keeps the flattened buffer and drops its chunks, as in the original.
pub fn flatten_range(range: &mut CachedMediaRange) -> Vec<u8> {
    if let Some(flat) = &range.flat {
        return flat.clone();
    }
    if range.chunks.is_empty() {
        return Vec::new();
    }
    if range.chunks.len() == 1 {
        if range.done {
            let flat = range.chunks.drain(..).next().unwrap_or_default();
            range.flat = Some(flat.clone());
            return flat;
        }
        return range.chunks[0].clone();
    }
    let mut out = Vec::with_capacity(range.received_bytes);
    for chunk in &range.chunks {
        out.extend_from_slice(chunk);
    }
    out.truncate(range.received_bytes);
    if range.done {
        range.flat = Some(out.clone());
        range.chunks.clear();
    }
    out
}

/// `sliceRangeBytes`: `[start, end]` (inclusive) out of a cached range as
/// standalone bytes, safe for Shaka/MSE to transfer or mutate. An `end` of
/// `None` runs to the bytes received so far.
pub fn slice_range_bytes(range: &CachedMediaRange, start: i64, end: Option<i64>) -> Vec<u8> {
    let rel_start = start - range.start;
    let available_end = range.received_bytes as i64;
    let rel_end_exclusive = match end {
        None => available_end,
        Some(end) => (end - range.start + 1).min(available_end),
    };
    let length = (rel_end_exclusive - rel_start).max(0) as usize;
    if length == 0 {
        return Vec::new();
    }
    let rel_start = rel_start.max(0) as usize;
    if let Some(flat) = &range.flat {
        let from = rel_start.min(flat.len());
        let to = (rel_start + length).min(flat.len());
        return flat[from..to].to_vec();
    }
    let mut out = Vec::with_capacity(length);
    let mut chunk_offset = 0usize;
    for chunk in &range.chunks {
        let chunk_end = chunk_offset + chunk.len();
        if chunk_end > rel_start && chunk_offset < rel_start + length {
            let copy_start = rel_start.saturating_sub(chunk_offset);
            let copy_end = chunk.len().min(rel_start + length - chunk_offset);
            out.extend_from_slice(&chunk[copy_start..copy_end]);
            if out.len() >= length {
                break;
            }
        }
        chunk_offset = chunk_end;
    }
    out
}

/// A big-endian `u32` at `offset`, as `DataView.getUint32` reads it.
fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// `findMp4SegmentRangeAtTime`: parses an MP4 `sidx` box (starting at
/// `sidx_offset` in the file) to locate the byte range of the segment
/// containing `target_time_seconds`. `None` when the box is not a valid
/// `sidx` or does not cover the target time; the last segment answers for
/// times past its end, as in the original.
pub fn find_mp4_segment_range_at_time(
    sidx_bytes: &[u8],
    sidx_offset: f64,
    target_time_seconds: f64,
) -> Option<(f64, f64)> {
    if sidx_bytes.len() < 32 || target_time_seconds < 0.0 {
        return None;
    }
    let mut box_size = f64::from(read_u32(sidx_bytes, 0)?);
    let box_type = read_u32(sidx_bytes, 4)?;
    let mut offset = 8usize;
    if box_size == 1.0 {
        if sidx_bytes.len() < 40 {
            return None;
        }
        box_size = f64::from(read_u32(sidx_bytes, 8)?) * 2f64.powi(32)
            + f64::from(read_u32(sidx_bytes, 12)?);
        offset = 16;
    }
    if box_type != 0x7369_6478 || box_size < 32.0 {
        return None;
    }

    let version = *sidx_bytes.get(offset)?;
    offset += 4; // version + flags
    offset += 4; // reference_ID
    let timescale = read_u32(sidx_bytes, offset)?;
    offset += 4;
    if timescale == 0 {
        return None;
    }

    let (mut current_time, first_offset) = if version == 0 {
        let current_time = f64::from(read_u32(sidx_bytes, offset)?);
        let first_offset = f64::from(read_u32(sidx_bytes, offset + 4)?);
        offset += 8;
        (current_time, first_offset)
    } else {
        let current_time = f64::from(read_u32(sidx_bytes, offset)?) * 2f64.powi(32)
            + f64::from(read_u32(sidx_bytes, offset + 4)?);
        let first_offset = f64::from(read_u32(sidx_bytes, offset + 8)?) * 2f64.powi(32)
            + f64::from(read_u32(sidx_bytes, offset + 12)?);
        offset += 16;
        (current_time, first_offset)
    };
    offset += 2; // reserved
    let count_bytes = sidx_bytes.get(offset..offset + 2)?;
    let reference_count = u16::from_be_bytes([count_bytes[0], count_bytes[1]]);
    offset += 2;

    let target_ticks = target_time_seconds * f64::from(timescale);
    let mut byte_offset = sidx_offset + box_size + first_offset;
    for index in 0..reference_count {
        if offset + 12 > sidx_bytes.len() {
            break;
        }
        let first_word = read_u32(sidx_bytes, offset)?;
        let ref_type = first_word >> 31;
        let ref_size = f64::from(first_word & 0x7fff_ffff);
        let subsegment_duration = f64::from(read_u32(sidx_bytes, offset + 4)?);
        offset += 12;
        if ref_type != 0 || ref_size <= 0.0 {
            return None;
        }
        let segment_start = byte_offset;
        let segment_end = byte_offset + ref_size - 1.0;
        let next_time = current_time + subsegment_duration;
        if target_ticks < next_time || index == reference_count - 1 {
            return Some((segment_start, segment_end));
        }
        byte_offset += ref_size;
        current_time = next_time;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 3-segment version-0 `sidx` box of the JavaScript test.
    fn sidx_box() -> Vec<u8> {
        let box_size = 32 + 3 * 12;
        let mut buf = vec![0u8; box_size];
        let put_u32 = |buf: &mut [u8], offset: usize, value: u32| {
            buf[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        };
        put_u32(&mut buf, 0, box_size as u32);
        put_u32(&mut buf, 4, 0x7369_6478); // 'sidx'
        put_u32(&mut buf, 8, 0); // version 0 + flags
        put_u32(&mut buf, 12, 1); // reference_ID
        put_u32(&mut buf, 16, 1000); // timescale = 1000 ticks/sec
        put_u32(&mut buf, 20, 0); // earliest_presentation_time = 0
        put_u32(&mut buf, 24, 0); // first_offset = 0
        buf[30..32].copy_from_slice(&3u16.to_be_bytes()); // 3 segments
                                                          // Seg 0: [0s, 5s) size 10000; seg 1: [5s, 10s) size 20000;
                                                          // seg 2: [10s, 15s) size 15000.
        put_u32(&mut buf, 32, 10000);
        put_u32(&mut buf, 36, 5000);
        put_u32(&mut buf, 44, 20000);
        put_u32(&mut buf, 48, 5000);
        put_u32(&mut buf, 56, 15000);
        put_u32(&mut buf, 60, 5000);
        buf
    }

    #[test]
    fn locates_the_exact_segment_for_a_resumed_playback_position() {
        let sidx_offset = 700.0;
        let data_start = sidx_offset + (32 + 3 * 12) as f64;
        assert_eq!(
            find_mp4_segment_range_at_time(&sidx_box(), sidx_offset, 7.2),
            Some((data_start + 10000.0, data_start + 10000.0 + 20000.0 - 1.0))
        );
        assert_eq!(
            find_mp4_segment_range_at_time(&sidx_box(), sidx_offset, 0.0),
            Some((data_start, data_start + 10000.0 - 1.0))
        );
        // Past the end, the last segment answers, as in the original.
        assert_eq!(
            find_mp4_segment_range_at_time(&sidx_box(), sidx_offset, 99.0),
            Some((data_start + 30000.0, data_start + 30000.0 + 15000.0 - 1.0))
        );
    }

    #[test]
    fn rejects_boxes_that_are_not_valid_sidx() {
        assert_eq!(find_mp4_segment_range_at_time(&[0u8; 31], 0.0, 0.0), None);
        assert_eq!(find_mp4_segment_range_at_time(&sidx_box(), 0.0, -1.0), None);
        let mut wrong_type = sidx_box();
        wrong_type[4..8].copy_from_slice(b"free");
        assert_eq!(find_mp4_segment_range_at_time(&wrong_type, 0.0, 0.0), None);
        let mut no_timescale = sidx_box();
        no_timescale[16..20].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(
            find_mp4_segment_range_at_time(&no_timescale, 0.0, 0.0),
            None
        );
    }

    #[test]
    fn flatten_and_slice_follow_the_source() {
        let mut range = CachedMediaRange {
            start: 100,
            chunks: vec![vec![1, 2, 3], vec![4, 5]],
            flat: None,
            received_bytes: 5,
            done: false,
        };
        assert_eq!(slice_range_bytes(&range, 101, Some(103)), [2, 3, 4]);
        assert_eq!(slice_range_bytes(&range, 103, None), [4, 5]);
        assert_eq!(slice_range_bytes(&range, 105, Some(110)), Vec::<u8>::new());
        assert_eq!(flatten_range(&mut range), [1, 2, 3, 4, 5]);
        assert_eq!(range.chunks.len(), 2);
        range.done = true;
        assert_eq!(flatten_range(&mut range), [1, 2, 3, 4, 5]);
        assert!(range.chunks.is_empty());
        assert_eq!(slice_range_bytes(&range, 100, Some(101)), [1, 2]);

        let mut empty = CachedMediaRange::default();
        assert_eq!(flatten_range(&mut empty), Vec::<u8>::new());
    }
}
