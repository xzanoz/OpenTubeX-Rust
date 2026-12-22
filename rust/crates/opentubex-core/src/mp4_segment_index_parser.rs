//! Port of `src/renderer/helpers/player/Mp4SegmentIndexParser.js`,
//! itself based on Shaka Player's `mp4_segment_index_parser.js`.
//!
//! Caller boundary: Shaka's `Mp4Parser` box walk, its error type, and
//! the init segment reference stay with the caller (the player is the
//! documented thin JS bridge). The caller hands over the `sidx` full
//! box it found: its version (`None` when the box carries none), its
//! size in bytes, and the payload bytes from `reference_ID` on, which
//! is where the original's reader starts. Numbers are `f64`, as
//! JavaScript numbers are, including the 64-bit fields. There is no
//! direct JavaScript unit test for this module; the tests below follow
//! the branches of the source.

/// Why parsing a segment index failed, by the Shaka error code the
/// original throws (critical severity, media category), except the
/// development assertion and a truncated payload, where the original
/// throws a plain error from its reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidxError {
    /// No `sidx` box was found: `MP4_SIDX_WRONG_BOX_TYPE`.
    WrongBoxType,
    /// A timescale of zero: `MP4_SIDX_INVALID_TIMESCALE`.
    InvalidTimescale,
    /// A reference to another SIDX, which is not supported:
    /// `MP4_SIDX_TYPE_NOT_SUPPORTED`.
    HierarchicalNotSupported,
    /// In development, a full box without a version.
    MissingVersion,
    /// The payload ends before a field the structure promises.
    Truncated,
}

impl SidxError {
    pub fn as_str(self) -> &'static str {
        match self {
            SidxError::WrongBoxType => "MP4_SIDX_WRONG_BOX_TYPE",
            SidxError::InvalidTimescale => "MP4_SIDX_INVALID_TIMESCALE",
            SidxError::HierarchicalNotSupported => "MP4_SIDX_TYPE_NOT_SUPPORTED",
            SidxError::MissingVersion => {
                "Assertion failure: SIDX is a full box and should have a valid version."
            }
            SidxError::Truncated => "SIDX payload is truncated",
        }
    }
}

/// One segment of the index, as the fields the original passes to
/// Shaka's `SegmentReference` besides the init segment reference,
/// which the caller attaches.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentReference {
    pub start_time: f64,
    pub end_time: f64,
    /// The segment URL, with its start time and segment number.
    pub uris: Vec<String>,
    pub start_byte: f64,
    pub end_byte: f64,
    pub timestamp_offset: f64,
    pub append_window_start: f64,
    pub append_window_end: f64,
}

/// The references of a parsed index, or the wrong-box-type error when
/// the data held no `sidx` box, as `parseMp4SegmentIndex` decides
/// after the box walk.
pub fn require_sidx_references(
    references: Option<Vec<SegmentReference>>,
) -> Result<Vec<SegmentReference>, SidxError> {
    references.ok_or(SidxError::WrongBoxType)
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    fn skip(&mut self, count: usize) -> Result<(), SidxError> {
        self.take(count).map(|_| ())
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], SidxError> {
        let end = self.offset.checked_add(count).ok_or(SidxError::Truncated)?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(SidxError::Truncated)?;
        self.offset = end;
        Ok(slice)
    }

    fn read_uint16(&mut self) -> Result<u16, SidxError> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn read_uint32(&mut self) -> Result<u32, SidxError> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }

    /// A 64-bit field as a JavaScript number, losing integer
    /// precision past 2^53 exactly as there.
    fn read_uint64(&mut self) -> Result<f64, SidxError> {
        let high = self.read_uint32()? as f64;
        let low = self.read_uint32()? as f64;
        Ok(high * 4_294_967_296.0 + low)
    }
}

/// Parses segment references from an ISO BMFF SIDX structure.
/// `sidx_offset` is the SIDX's offset, in bytes, from the start of the
/// MP4 container, `uri` the location of the MP4 file that contains
/// the segments, and `box_size` the whole `sidx` box's size, which
/// the first segment's byte range counts from. `development` mirrors
/// `process.env.NODE_ENV === 'development'`.
#[allow(clippy::too_many_arguments)]
pub fn parse_sidx(
    sidx_offset: f64,
    uri: &str,
    timestamp_offset: f64,
    append_window_start: f64,
    append_window_end: f64,
    box_version: Option<u8>,
    box_size: f64,
    payload: &[u8],
    development: bool,
) -> Result<Vec<SegmentReference>, SidxError> {
    if development && box_version.is_none() {
        return Err(SidxError::MissingVersion);
    }

    let mut reader = Reader {
        bytes: payload,
        offset: 0,
    };
    // Skip reference_ID (32 bits).
    reader.skip(4)?;

    let timescale = reader.read_uint32()?;
    if timescale == 0 {
        return Err(SidxError::InvalidTimescale);
    }
    let timescale = timescale as f64;

    let (earliest_presentation_time, first_offset) = if box_version == Some(0) {
        (reader.read_uint32()? as f64, reader.read_uint32()? as f64)
    } else {
        (reader.read_uint64()?, reader.read_uint64()?)
    };

    // Skip reserved (16 bits).
    reader.skip(2)?;
    let reference_count = reader.read_uint16()?;

    // Subtract the presentation time offset.
    let mut unscaled_start_time = earliest_presentation_time;
    let mut start_byte = sidx_offset + box_size + first_offset;
    let mut references = Vec::new();

    for index in 0..reference_count {
        // `chunk` is 1 bit for `reference_type`, and 31 bits for
        // `reference_size`.
        let chunk = reader.read_uint32()?;
        let reference_type = chunk >> 31;
        let reference_size = (chunk & 0x7fff_ffff) as f64;

        let subsegment_duration = reader.read_uint32()? as f64;

        // Skipping 1 bit for `startsWithSap`, 3 bits for `sapType`,
        // and 28 bits for `sapDelta`.
        reader.skip(4)?;

        // If `reference_type` is 1 then the reference is to another
        // SIDX. We do not support this.
        if reference_type == 1 {
            return Err(SidxError::HierarchicalNotSupported);
        }

        // The media timestamps inside the container.
        let native_start_time = unscaled_start_time / timescale;
        let native_end_time = (unscaled_start_time + subsegment_duration) / timescale;

        // `Math.round` rounds halves toward positive infinity.
        let start_time_ms = ((native_start_time + timestamp_offset) * 1000.0 + 0.5).floor() as i64;
        let uris = vec![format!(
            "{uri}&startTimeMs={start_time_ms}&sq={}",
            index + 1
        )];

        references.push(SegmentReference {
            start_time: native_start_time + timestamp_offset,
            end_time: native_end_time + timestamp_offset,
            uris,
            start_byte,
            end_byte: start_byte + reference_size - 1.0,
            timestamp_offset,
            append_window_start,
            append_window_end,
        });

        unscaled_start_time += subsegment_duration;
        start_byte += reference_size;
    }

    Ok(references)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload_v0(
        timescale: u32,
        earliest: u32,
        first_offset: u32,
        refs: &[(u32, u32)],
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1u32.to_be_bytes()); // reference_ID
        bytes.extend_from_slice(&timescale.to_be_bytes());
        bytes.extend_from_slice(&earliest.to_be_bytes());
        bytes.extend_from_slice(&first_offset.to_be_bytes());
        bytes.extend_from_slice(&0u16.to_be_bytes()); // reserved
        bytes.extend_from_slice(&(refs.len() as u16).to_be_bytes());
        for (chunk, duration) in refs {
            bytes.extend_from_slice(&chunk.to_be_bytes());
            bytes.extend_from_slice(&duration.to_be_bytes());
            bytes.extend_from_slice(&0x8000_0000u32.to_be_bytes()); // SAP fields
        }
        bytes
    }

    #[test]
    fn version_zero_segments_chain_times_bytes_and_urls() {
        // 1000 ticks a second, starting at 5s, first segment 100 bytes
        // past the box; two 2s segments of 300 and 200 bytes.
        let payload = payload_v0(1000, 5000, 100, &[(300, 2000), (200, 2000)]);
        let references = parse_sidx(
            1000.0,
            "https://example.com/video.mp4?x=1",
            0.5,
            0.0,
            f64::INFINITY,
            Some(0),
            56.0,
            &payload,
            false,
        )
        .unwrap();
        assert_eq!(references.len(), 2);
        assert_eq!(references[0].start_time, 5.5);
        assert_eq!(references[0].end_time, 7.5);
        assert_eq!(
            references[0].uris,
            vec!["https://example.com/video.mp4?x=1&startTimeMs=5500&sq=1"]
        );
        assert_eq!(references[0].start_byte, 1156.0);
        assert_eq!(references[0].end_byte, 1455.0);
        assert_eq!(references[0].timestamp_offset, 0.5);
        assert_eq!(references[0].append_window_end, f64::INFINITY);
        assert_eq!(references[1].start_time, 7.5);
        assert_eq!(references[1].end_time, 9.5);
        assert_eq!(
            references[1].uris,
            vec!["https://example.com/video.mp4?x=1&startTimeMs=7500&sq=2"]
        );
        assert_eq!(references[1].start_byte, 1456.0);
        assert_eq!(references[1].end_byte, 1655.0);
    }

    #[test]
    fn version_one_reads_64_bit_presentation_time_and_offset() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&1u32.to_be_bytes());
        payload.extend_from_slice(&90000u32.to_be_bytes()); // timescale
        payload.extend_from_slice(&5_000_000_000u64.to_be_bytes()); // earliest
        payload.extend_from_slice(&4_000_000_000u64.to_be_bytes()); // first offset
        payload.extend_from_slice(&0u16.to_be_bytes());
        payload.extend_from_slice(&1u16.to_be_bytes());
        payload.extend_from_slice(&10u32.to_be_bytes());
        payload.extend_from_slice(&90000u32.to_be_bytes());
        payload.extend_from_slice(&0u32.to_be_bytes());
        let references =
            parse_sidx(0.0, "uri?", 0.0, 0.0, 10.0, Some(1), 8.0, &payload, false).unwrap();
        assert_eq!(references[0].start_time, 5_000_000_000.0 / 90000.0);
        assert_eq!(references[0].start_byte, 4_000_000_008.0);
        assert_eq!(references[0].end_byte, 4_000_000_017.0);
    }

    #[test]
    fn start_time_ms_rounds_halves_up_like_math_round() {
        // 1 tick at timescale 2000 is 0.5ms, which rounds to 1.
        let payload = payload_v0(2000, 1, 0, &[(10, 2000)]);
        let references =
            parse_sidx(0.0, "uri?", 0.0, 0.0, 1.0, Some(0), 0.0, &payload, false).unwrap();
        assert_eq!(references[0].uris, vec!["uri?&startTimeMs=1&sq=1"]);
    }

    #[test]
    fn zero_timescale_and_hierarchical_references_fail() {
        let payload = payload_v0(0, 0, 0, &[]);
        assert_eq!(
            parse_sidx(0.0, "uri?", 0.0, 0.0, 1.0, Some(0), 0.0, &payload, false),
            Err(SidxError::InvalidTimescale)
        );
        // The second reference points at another SIDX; even though the
        // first parsed, the whole index fails.
        let payload = payload_v0(1000, 0, 0, &[(10, 1000), (0x8000_000a, 1000)]);
        assert_eq!(
            parse_sidx(0.0, "uri?", 0.0, 0.0, 1.0, Some(0), 0.0, &payload, false),
            Err(SidxError::HierarchicalNotSupported)
        );
    }

    #[test]
    fn missing_version_asserts_only_in_development() {
        let payload = payload_v0(1000, 0, 0, &[]);
        assert_eq!(
            parse_sidx(0.0, "uri?", 0.0, 0.0, 1.0, None, 0.0, &payload, true),
            Err(SidxError::MissingVersion)
        );
        // Outside development a missing version is not 0, so the
        // 64-bit branch reads it; the short payload runs out.
        assert_eq!(
            parse_sidx(0.0, "uri?", 0.0, 0.0, 1.0, None, 0.0, &payload, false),
            Err(SidxError::Truncated)
        );
    }

    #[test]
    fn truncated_payloads_fail_instead_of_panicking() {
        for cut in [0, 3, 4, 8, 12, 16, 18, 20] {
            let payload = payload_v0(1000, 0, 0, &[(10, 1000)]);
            assert_eq!(
                parse_sidx(
                    0.0,
                    "uri?",
                    0.0,
                    0.0,
                    1.0,
                    Some(0),
                    0.0,
                    &payload[..cut],
                    false
                ),
                Err(SidxError::Truncated),
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn no_sidx_box_is_the_wrong_box_type() {
        assert_eq!(require_sidx_references(None), Err(SidxError::WrongBoxType));
        assert_eq!(require_sidx_references(Some(Vec::new())), Ok(Vec::new()));
        assert_eq!(SidxError::WrongBoxType.as_str(), "MP4_SIDX_WRONG_BOX_TYPE");
    }
}
