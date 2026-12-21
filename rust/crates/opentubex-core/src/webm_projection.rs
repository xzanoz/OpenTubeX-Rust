//! WebM projection elements, ported from
//! `src/renderer/helpers/player/webmProjection.js`. The unit tests mirror
//! `tests/unit/webm-projection.test.mjs`.
//!
//! JavaScript views and buffers become a byte slice: voiding mutates it
//! in place, exactly the bytes the view covered.

const EBML_HEADER_ID: u64 = 0x1A45_DFA3;
const PROJECTION_ID: u64 = 0x7670;
const PROJECTION_TYPE_ID: u64 = 0x7671;
const PROJECTION_PRIVATE_ID: u64 = 0x7672;
const STEREO_MODE_ID: u64 = 0x53B8;
const VOID_ID: u8 = 0xEC;
// Segment > Tracks > TrackEntry > Video
const PROJECTION_PARENT_IDS: [u64; 4] = [0x1853_8067, 0x1654_AE6B, 0xAE, 0xE0];

/// Chromium 150 rejects WebM Projection elements without the optional pose
/// angles, which YouTube's VR VP9 streams omit ("Projection element is
/// incomplete; ProjectionPoseYaw required."). The player renders VR
/// itself, so turn each Projection element into a Void element of the
/// same length in place. `bytes` is a WebM initialization segment;
/// returns whether a Projection element was replaced.
pub fn void_webm_projection(bytes: &mut [u8]) -> bool {
    if bytes.len() < 4 || read_uint(bytes, 0, 4) != EBML_HEADER_ID {
        return false;
    }
    let end = bytes.len();
    void_projections(bytes, 0, end, 0)
}

fn void_projections(bytes: &mut [u8], start: usize, end: usize, depth: usize) -> bool {
    let mut replaced = false;
    let mut offset = start;
    while offset < end {
        let id_length = get_vint_length(bytes[offset]);
        let size_offset = offset + id_length;
        if id_length > 4 || size_offset >= end {
            break;
        }
        let id = read_uint(bytes, offset, id_length);
        let size_length = get_vint_length(bytes[size_offset]);
        let data_offset = size_offset + size_length;
        if size_length > 8 || data_offset > end {
            break;
        }
        let size = read_vint_value(bytes, size_offset, size_length);
        let unknown_size = is_unknown_size(bytes, size_offset, size_length);
        // Unknown sizes, and sizes past the buffer (including inexact ones
        // above 2^53), end with the parent.
        let data_end = if unknown_size {
            end
        } else {
            data_offset.saturating_add(size as usize).min(end)
        };

        if depth == PROJECTION_PARENT_IDS.len()
            && id == PROJECTION_ID
            && size_length < 8
            && !unknown_size
        {
            // The 2-byte ID becomes a 1-byte ID with a 1-byte longer size.
            bytes[offset] = VOID_ID;
            write_vint(bytes, offset + 1, size_length + 1, size);
            replaced = true;
        } else if depth < PROJECTION_PARENT_IDS.len() && id == PROJECTION_PARENT_IDS[depth] {
            replaced = void_projections(bytes, data_offset, data_end, depth + 1) || replaced;
        } else if unknown_size {
            break;
        }
        offset = data_end;
    }
    replaced
}

/// The stereo mode and projection of the first video track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebmVideoLayout {
    pub stereo_mode: u64,
    pub projection_type: Option<u64>,
    /// A copy of the ProjectionPrivate bytes.
    pub projection_private: Option<Vec<u8>>,
}

/// Reads the stereo mode and the projection of the first video track in a
/// WebM initialization segment. `None` when the segment has no video
/// track.
pub fn read_webm_video_layout(bytes: &[u8]) -> Option<WebmVideoLayout> {
    if bytes.len() < 4 || read_uint(bytes, 0, 4) != EBML_HEADER_ID {
        return None;
    }
    let [segment_id, tracks_id, track_entry_id, video_id] = PROJECTION_PARENT_IDS;
    let segment = find_child(bytes, 0, bytes.len(), segment_id)?;
    let tracks = find_child(bytes, segment.0, segment.1, tracks_id)?;
    let mut video = None;
    for track_entry in find_children(bytes, tracks.0, tracks.1, track_entry_id) {
        video = find_child(bytes, track_entry.0, track_entry.1, video_id);
        if video.is_some() {
            break;
        }
    }
    let video = video?;
    let stereo_mode = find_child(bytes, video.0, video.1, STEREO_MODE_ID);
    let projection = find_child(bytes, video.0, video.1, PROJECTION_ID);
    let projection_type = projection.and_then(|p| find_child(bytes, p.0, p.1, PROJECTION_TYPE_ID));
    let projection_private =
        projection.and_then(|p| find_child(bytes, p.0, p.1, PROJECTION_PRIVATE_ID));
    Some(WebmVideoLayout {
        // Matroska's default is mono.
        stereo_mode: stereo_mode.map_or(0, |(start, end)| read_uint(bytes, start, end - start)),
        projection_type: projection_type.map(|(start, end)| read_uint(bytes, start, end - start)),
        projection_private: projection_private.map(|(start, end)| bytes[start..end].to_vec()),
    })
}

/// The bytes of the first child with the ID.
fn find_child(bytes: &[u8], start: usize, end: usize, child_id: u64) -> Option<(usize, usize)> {
    find_children(bytes, start, end, child_id)
        .into_iter()
        .next()
}

/// The bytes of the children with the ID.
fn find_children(bytes: &[u8], start: usize, end: usize, child_id: u64) -> Vec<(usize, usize)> {
    let mut children = Vec::new();
    let mut offset = start;
    while offset < end {
        let id_length = get_vint_length(bytes[offset]);
        let size_offset = offset + id_length;
        if id_length > 4 || size_offset >= end {
            break;
        }
        let id = read_uint(bytes, offset, id_length);
        let size_length = get_vint_length(bytes[size_offset]);
        let data_offset = size_offset + size_length;
        if size_length > 8 || data_offset > end {
            break;
        }
        let unknown_size = is_unknown_size(bytes, size_offset, size_length);
        let data_end = if unknown_size {
            end
        } else {
            data_offset
                .saturating_add(read_vint_value(bytes, size_offset, size_length) as usize)
                .min(end)
        };
        if id == child_id {
            children.push((data_offset, data_end));
        }
        if unknown_size {
            break;
        }
        offset = data_end;
    }
    children
}

fn get_vint_length(first_byte: u8) -> usize {
    if first_byte == 0 {
        9
    } else {
        (first_byte.leading_zeros() + 1) as usize
    }
}

fn read_uint(bytes: &[u8], offset: usize, length: usize) -> u64 {
    let mut value = 0u64;
    for i in 0..length {
        value = value
            .wrapping_mul(256)
            .wrapping_add(bytes[offset + i] as u64);
    }
    value
}

/// Removes the length marker before accumulating, so 8-byte sizes below
/// 2^53 stay exact.
fn vint_value_mask(length: usize) -> u8 {
    if length >= 8 {
        0
    } else {
        0xFF >> length
    }
}

fn read_vint_value(bytes: &[u8], offset: usize, length: usize) -> u64 {
    let mut value = (bytes[offset] & vint_value_mask(length)) as u64;
    for i in 1..length {
        value = value * 256 + bytes[offset + i] as u64;
    }
    value
}

/// All value bits set means the size is unknown.
fn is_unknown_size(bytes: &[u8], offset: usize, length: usize) -> bool {
    if bytes[offset] & vint_value_mask(length) != vint_value_mask(length) {
        return false;
    }
    bytes[offset + 1..offset + length]
        .iter()
        .all(|byte| *byte == 0xFF)
}

fn write_vint(bytes: &mut [u8], offset: usize, length: usize, mut value: u64) {
    for i in (0..length).rev() {
        bytes[offset + i] = (value % 256) as u8;
        value /= 256;
    }
    bytes[offset] |= 0x80 >> (length - 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// `size` is hex, defaulting to a 1-byte size.
    fn element(id: &str, data: &[u8], size: Option<&str>) -> Vec<u8> {
        let mut out = hex(id);
        match size {
            Some(size) => out.extend(hex(size)),
            None => out.push(0x80 | data.len() as u8),
        }
        out.extend(data);
        out
    }

    // Shaped like the Projection element in YouTube's VR VP9 streams: no
    // pose angles.
    fn projection() -> Vec<u8> {
        let mut data = element("7671", &[1], None);
        data.extend(element("7672", &[0; 20], None));
        element("7670", &data, None)
    }

    fn ebml_header() -> Vec<u8> {
        element("1a45dfa3", &element("4282", b"webm", None), None)
    }

    fn segment_data() -> Vec<u8> {
        let mut video_data = element("b0", &[0x01, 0x00], None);
        video_data.extend(element("ba", &[0x00, 0x90], None));
        video_data.extend(projection());
        let mut track_data = element("d7", &[1], None);
        track_data.extend(element("86", b"V_VP9", None));
        track_data.extend(element("e0", &video_data, None));
        let tracks = element("1654ae6b", &element("ae", &track_data, None), None);
        let mut data = element(
            "1549a966",
            &element("2ad7b1", &[0x0f, 0x42, 0x40], None),
            None,
        );
        data.extend(tracks);
        data
    }

    fn init_segment(segment_size: &str) -> Vec<u8> {
        let mut out = ebml_header();
        out.extend(element("18538067", &segment_data(), Some(segment_size)));
        out
    }

    #[test]
    fn voids_the_projection_element_without_changing_the_segment_layout() {
        for segment_size in [
            "01ffffffffffffff".to_string(),
            format!("010000000000{:04x}", segment_data().len()),
        ] {
            let original = init_segment(&segment_size);
            let mut data = original.clone();
            assert!(void_webm_projection(&mut data));

            let offset = original
                .windows(2)
                .position(|pair| pair == [0x76, 0x70])
                .unwrap();
            let payload_size = (projection().len() - 3) as u8;
            assert_eq!(&data[offset..offset + 3], [0xEC, 0x40, payload_size]);
            assert_eq!(&data[..offset], &original[..offset]);
            assert_eq!(&data[offset + 3..], &original[offset + 3..]);
        }
    }

    #[test]
    fn handles_views_and_init_segments_truncated_after_the_tracks_element() {
        let segment = init_segment("0100000000100000");
        let mut buffer = vec![0u8; segment.len() + 8];
        buffer[4..4 + segment.len()].copy_from_slice(&segment);
        let view_len = buffer.len() - 8;
        assert!(void_webm_projection(&mut buffer[4..4 + view_len]));
        assert!(!void_webm_projection(&mut buffer[4..4 + view_len]));
    }

    #[test]
    fn leaves_rectangular_webm_and_other_containers_untouched() {
        let mut rectangular = ebml_header();
        rectangular.extend(element(
            "18538067",
            &element(
                "1654ae6b",
                &element(
                    "ae",
                    &element("e0", &element("b0", &[0x01, 0x00], None), None),
                    None,
                ),
                None,
            ),
            Some("01ffffffffffffff"),
        ));
        let mut mp4 = vec![0, 0, 0, 0x18];
        mp4.extend(b"ftypdash");
        mp4.extend([0x76, 0x70, 0x9b]);
        for data in [rectangular, mp4, Vec::new()] {
            let mut copy = data.clone();
            assert!(!void_webm_projection(&mut copy));
            assert_eq!(copy, data);
        }
    }

    #[test]
    fn reads_8_byte_placeholder_sizes_of_the_projection_parents_exactly() {
        let size8 = |data: &[u8]| format!("01{:014x}", data.len());
        // Padding the audio track covers every size modulo 16.
        for padding in 0..16 {
            let mut audio_data = element("d7", &[1], None);
            audio_data.extend(element("86", b"A_OPUS", None));
            audio_data.extend(element("ec", &vec![0; padding], None));
            let mut video_data = element("b0", &[0x01, 0x00], None);
            video_data.extend(projection());
            let mut video_track_data = element("d7", &[2], None);
            video_track_data.extend(element("e0", &video_data, Some(&size8(&video_data))));
            let mut tracks_data = element("ae", &audio_data, Some(&size8(&audio_data)));
            tracks_data.extend(element(
                "ae",
                &video_track_data,
                Some(&size8(&video_track_data)),
            ));
            let mut data = ebml_header();
            data.extend(element(
                "18538067",
                &element("1654ae6b", &tracks_data, Some(&size8(&tracks_data))),
                Some("01ffffffffffffff"),
            ));
            assert!(void_webm_projection(&mut data), "padding {padding}");
        }
    }
}
