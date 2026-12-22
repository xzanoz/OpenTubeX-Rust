//! Port of `src/renderer/helpers/player/WebmSegmentIndexParser.js`
//! (itself based on Shaka Player's `webm_segment_index_parser.js`).
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of its source. The `EbmlParser` it imports
//! (ported in `ebml_parser.rs`) is inlined here so this file stands
//! alone.
//!
//! Caller boundary: fetching the cueing and init bytes and building
//! Shaka's `SegmentReference` objects stay with the caller, which
//! passes the init segment reference through as an opaque string and
//! turns each [`WebmSegmentReference`] into its player's shape. The
//! JS `shaka.util.Error` codes become [`WebmIndexError`] variants.

const EBML_ID: u64 = 0x1a45_dfa3;
const SEGMENT_ID: u64 = 0x1853_8067;
const INFO_ID: u64 = 0x1549_a966;
const TIMECODE_SCALE_ID: u64 = 0x002a_d7b1;
const DURATION_ID: u64 = 0x4489;
const CUES_ID: u64 = 0x1c53_bb6b;
const CUE_POINT_ID: u64 = 0xbb;
const CUE_TIME_ID: u64 = 0xb3;
const CUE_TRACK_POSITIONS_ID: u64 = 0xb7;
const CUE_CLUSTER_POSITION: u64 = 0xf1;

/// Why parsing failed, mirroring the Shaka error codes the original
/// throws, plus the EBML reader's own failures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebmIndexError {
    /// `WEBM_CUES_ELEMENT_MISSING`.
    CuesElementMissing,
    /// `WEBM_EBML_HEADER_ELEMENT_MISSING`.
    EbmlHeaderElementMissing,
    /// `WEBM_SEGMENT_ELEMENT_MISSING`.
    SegmentElementMissing,
    /// `WEBM_INFO_ELEMENT_MISSING`.
    InfoElementMissing,
    /// `WEBM_DURATION_ELEMENT_MISSING`.
    DurationElementMissing,
    /// `WEBM_CUE_TIME_ELEMENT_MISSING`.
    CueTimeElementMissing,
    /// `WEBM_CUE_TRACK_POSITIONS_ELEMENT_MISSING`.
    CueTrackPositionsElementMissing,
    /// `EBML_OVERFLOW`: a zero first vint byte, an ID wider than
    /// 7 bytes, or a uint wider than 8 bytes.
    EbmlOverflow,
    /// `JS_INTEGER_OVERFLOW`: more than the 53 meaningful bits a
    /// JavaScript number holds exactly.
    JsIntegerOverflow,
    /// `EBML_BAD_FLOATING_POINT_SIZE`.
    BadFloatingPointSize,
    /// The buffer ends inside a variable-sized integer, which Shaka's
    /// reader rejects as out of bounds.
    Truncated,
}

/// What the caller knows about the WebM file the segments belong to.
#[derive(Clone, Debug, PartialEq)]
pub struct WebmIndexRequest {
    /// The location of the WebM file that contains the segments. The
    /// segment URLs receive the start time and segment number.
    pub uri: String,
    /// The caller's init segment reference, passed through untouched.
    pub init_segment_reference: Option<String>,
    pub timestamp_offset: f64,
    pub append_window_start: f64,
    pub append_window_end: f64,
}

/// One segment of the WebM file, in `shaka.media.SegmentReference`
/// terms.
#[derive(Clone, Debug, PartialEq)]
pub struct WebmSegmentReference {
    pub start_time: f64,
    pub end_time: f64,
    pub uri: String,
    pub start_byte: u64,
    /// `None` for the last segment, which runs to the end of the file.
    pub end_byte: Option<u64>,
    pub init_segment_reference: Option<String>,
    pub timestamp_offset: f64,
    pub append_window_start: f64,
    pub append_window_end: f64,
}

// ------------------------------------------------------------- EBML

struct EbmlParser<'a> {
    data: &'a [u8],
    position: usize,
    base_offset: usize,
}

#[derive(Clone, Copy)]
struct EbmlElement<'a> {
    id: u64,
    data: &'a [u8],
    offset: usize,
}

impl<'a> EbmlParser<'a> {
    fn new(data: &'a [u8]) -> Self {
        EbmlParser {
            data,
            position: 0,
            base_offset: 0,
        }
    }

    fn has_more_data(&self) -> bool {
        self.position < self.data.len()
    }

    fn parse_element(&mut self) -> Result<EbmlElement<'a>, WebmIndexError> {
        let id = self.parse_id()?;
        let vint = self.parse_vint()?;
        let size = if is_dynamic_size_value(vint) {
            self.data.len() - self.position
        } else {
            get_vint_value(vint)? as usize
        };
        let element_size = size.min(self.data.len() - self.position);
        let element = EbmlElement {
            id,
            data: &self.data[self.position..self.position + element_size],
            offset: self.base_offset + self.position,
        };
        self.position += element_size;
        Ok(element)
    }

    fn parse_id(&mut self) -> Result<u64, WebmIndexError> {
        let vint = self.parse_vint()?;
        if vint.len() > 7 {
            return Err(WebmIndexError::EbmlOverflow);
        }
        let mut id = 0u64;
        for &byte in vint {
            id = 256 * id + u64::from(byte);
        }
        Ok(id)
    }

    fn parse_vint(&mut self) -> Result<&'a [u8], WebmIndexError> {
        let first_byte = *self
            .data
            .get(self.position)
            .ok_or(WebmIndexError::Truncated)?;
        if first_byte == 0 {
            return Err(WebmIndexError::EbmlOverflow);
        }
        let num_bytes = first_byte.leading_zeros() as usize + 1;
        let end = self.position + num_bytes;
        let vint = self
            .data
            .get(self.position..end)
            .ok_or(WebmIndexError::Truncated)?;
        self.position = end;
        Ok(vint)
    }
}

impl<'a> EbmlElement<'a> {
    fn create_parser(&self) -> EbmlParser<'a> {
        EbmlParser {
            data: self.data,
            position: 0,
            base_offset: self.offset,
        }
    }

    fn get_uint(&self) -> Result<u64, WebmIndexError> {
        if self.data.len() > 8 {
            return Err(WebmIndexError::EbmlOverflow);
        }
        if self.data.len() == 8 && self.data[0] & 0xe0 != 0 {
            return Err(WebmIndexError::JsIntegerOverflow);
        }
        let mut value = 0u64;
        for &byte in self.data {
            value = 256 * value + u64::from(byte);
        }
        Ok(value)
    }

    fn get_float(&self) -> Result<f64, WebmIndexError> {
        match self.data.len() {
            4 => Ok(f64::from(f32::from_be_bytes(
                self.data.try_into().expect("4 bytes"),
            ))),
            8 => Ok(f64::from_be_bytes(self.data.try_into().expect("8 bytes"))),
            _ => Err(WebmIndexError::BadFloatingPointSize),
        }
    }
}

fn get_vint_value(vint: &[u8]) -> Result<u64, WebmIndexError> {
    if vint.len() == 8 && vint[1] & 0xe0 != 0 {
        return Err(WebmIndexError::JsIntegerOverflow);
    }
    let mut value = 0u64;
    for (i, &item) in vint.iter().enumerate() {
        if i == 0 {
            let mask = 0x1u8 << (8 - vint.len());
            value = u64::from(item & (mask - 1));
        } else {
            value = 256 * value + u64::from(item);
        }
    }
    Ok(value)
}

const DYNAMIC_SIZES: [&[u8]; 8] = [
    &[0xff],
    &[0x7f, 0xff],
    &[0x3f, 0xff, 0xff],
    &[0x1f, 0xff, 0xff, 0xff],
    &[0x0f, 0xff, 0xff, 0xff, 0xff],
    &[0x07, 0xff, 0xff, 0xff, 0xff, 0xff],
    &[0x03, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    &[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
];

fn is_dynamic_size_value(vint: &[u8]) -> bool {
    DYNAMIC_SIZES.contains(&vint)
}

// ------------------------------------------------------------ parsing

/// Parses segment references from a WebM container: `cues_data` is the
/// container's cueing data section, `init_data` its headers.
pub fn parse_webm_segment_index(
    cues_data: &[u8],
    init_data: &[u8],
    request: &WebmIndexRequest,
) -> Result<Vec<WebmSegmentReference>, WebmIndexError> {
    let container = parse_webm_container(init_data)?;
    let cues_element = EbmlParser::new(cues_data).parse_element()?;
    if cues_element.id != CUES_ID {
        return Err(WebmIndexError::CuesElementMissing);
    }
    parse_cues(cues_element, &container, request)
}

struct Container {
    segment_offset: usize,
    /// Seconds per timecode unit.
    timecode_scale: f64,
    /// Duration in seconds.
    duration: f64,
}

fn parse_webm_container(init_data: &[u8]) -> Result<Container, WebmIndexError> {
    let mut parser = EbmlParser::new(init_data);
    // Check that the data starts with the EBML header, but skip its
    // contents.
    if parser.parse_element()?.id != EBML_ID {
        return Err(WebmIndexError::EbmlHeaderElementMissing);
    }
    let segment_element = parser.parse_element()?;
    if segment_element.id != SEGMENT_ID {
        return Err(WebmIndexError::SegmentElementMissing);
    }
    // This value is used as the initial offset to the first referenced
    // segment.
    let segment_offset = segment_element.offset;
    let (timecode_scale, duration) = parse_segment(segment_element)?;
    Ok(Container {
        segment_offset,
        timecode_scale,
        duration,
    })
}

fn parse_segment(segment_element: EbmlElement) -> Result<(f64, f64), WebmIndexError> {
    let mut parser = segment_element.create_parser();
    while parser.has_more_data() {
        let element = parser.parse_element()?;
        if element.id == INFO_ID {
            return parse_info(element);
        }
    }
    Err(WebmIndexError::InfoElementMissing)
}

fn parse_info(info_element: EbmlElement) -> Result<(f64, f64), WebmIndexError> {
    let mut parser = info_element.create_parser();
    // The timecode scale factor in nanoseconds per unit; by default the
    // unit is milliseconds.
    let mut timecode_scale_nanoseconds = 1_000_000u64;
    let mut duration_scale: Option<f64> = None;
    while parser.has_more_data() {
        let element = parser.parse_element()?;
        if element.id == TIMECODE_SCALE_ID {
            timecode_scale_nanoseconds = element.get_uint()?;
        } else if element.id == DURATION_ID {
            duration_scale = Some(element.get_float()?);
        }
    }
    let Some(duration_scale) = duration_scale else {
        return Err(WebmIndexError::DurationElementMissing);
    };
    let timecode_scale = timecode_scale_nanoseconds as f64 / 1_000_000_000.0;
    Ok((timecode_scale, duration_scale * timecode_scale))
}

/// JavaScript `Math.round`: halves round toward positive infinity.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn parse_cues(
    cues_element: EbmlElement,
    container: &Container,
    request: &WebmIndexRequest,
) -> Result<Vec<WebmSegmentReference>, WebmIndexError> {
    let mut references = Vec::new();
    let mut parser = cues_element.create_parser();
    let mut last: Option<(f64, u64)> = None;
    let mut sequence = 1u64;
    let reference =
        |start: f64, end: f64, start_byte: u64, end_byte: Option<u64>, sequence: u64| {
            WebmSegmentReference {
                start_time: start + request.timestamp_offset,
                end_time: end + request.timestamp_offset,
                uri: format!(
                    "{}&startTimeMs={}&sq={}",
                    request.uri,
                    js_round((start + request.timestamp_offset) * 1000.0) as i64,
                    sequence
                ),
                start_byte,
                end_byte,
                init_segment_reference: request.init_segment_reference.clone(),
                timestamp_offset: request.timestamp_offset,
                append_window_start: request.append_window_start,
                append_window_end: request.append_window_end,
            }
        };
    while parser.has_more_data() {
        let element = parser.parse_element()?;
        if element.id != CUE_POINT_ID {
            continue;
        }
        let (unscaled_time, relative_offset) = parse_cue_point(element)?;
        let current_time = container.timecode_scale * unscaled_time as f64;
        let current_offset = container.segment_offset as u64 + relative_offset;
        if let Some((last_time, last_offset)) = last {
            references.push(reference(
                last_time,
                current_time,
                last_offset,
                Some(current_offset - 1),
                sequence,
            ));
            sequence += 1;
        }
        last = Some((current_time, current_offset));
    }
    if let Some((last_time, last_offset)) = last {
        references.push(reference(
            last_time,
            container.duration,
            last_offset,
            None,
            sequence,
        ));
    }
    Ok(references)
}

/// The referenced segment's start time in timecode units and its offset
/// in bytes, relative to the segment element.
fn parse_cue_point(cue_point: EbmlElement) -> Result<(u64, u64), WebmIndexError> {
    let mut parser = cue_point.create_parser();
    let cue_time = parser.parse_element()?;
    if cue_time.id != CUE_TIME_ID {
        return Err(WebmIndexError::CueTimeElementMissing);
    }
    let unscaled_time = cue_time.get_uint()?;
    let cue_track_positions = parser.parse_element()?;
    if cue_track_positions.id != CUE_TRACK_POSITIONS_ID {
        return Err(WebmIndexError::CueTrackPositionsElementMissing);
    }
    let mut track_parser = cue_track_positions.create_parser();
    let mut relative_offset = 0;
    while track_parser.has_more_data() {
        let element = track_parser.parse_element()?;
        if element.id == CUE_CLUSTER_POSITION {
            relative_offset = element.get_uint()?;
            break;
        }
    }
    Ok((unscaled_time, relative_offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An EBML element with a one-byte size (payloads stay under 127).
    fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.push(0x80 | data.len() as u8);
        out.extend_from_slice(data);
        out
    }

    fn uint_element(id: &[u8], value: u64) -> Vec<u8> {
        let bytes = value.to_be_bytes();
        let first = bytes.iter().position(|byte| *byte != 0).unwrap_or(7);
        element(id, &bytes[first..])
    }

    fn init_data() -> Vec<u8> {
        // Info: timecode scale 1_000_000 ns (1 ms), duration 10_000 units.
        let mut info_data = uint_element(&[0x2a, 0xd7, 0xb1], 1_000_000);
        info_data.extend(element(&[0x44, 0x89], &10_000f64.to_be_bytes()));
        let info = element(&[0x15, 0x49, 0xa9, 0x66], &info_data);
        // A void element before the info, which the parser skips.
        let mut segment_data = element(&[0xec], &[0, 0]);
        segment_data.extend(info);
        let mut out = element(&[0x1a, 0x45, 0xdf, 0xa3], &[1, 2, 3]);
        out.extend(element(&[0x18, 0x53, 0x80, 0x67], &segment_data));
        out
    }

    fn cue_point(time: u64, cluster_position: Option<u64>) -> Vec<u8> {
        let mut track_data = uint_element(&[0xf7], 1); // CueTrack, skipped
        if let Some(position) = cluster_position {
            track_data.extend(uint_element(&[0xf1], position));
        }
        let mut data = uint_element(&[0xb3], time);
        data.extend(element(&[0xb7], &track_data));
        element(&[0xbb], &data)
    }

    fn cues_data() -> Vec<u8> {
        let mut data = element(&[0xec], &[0]); // skipped, not a cue point
        data.extend(cue_point(0, Some(100)));
        data.extend(cue_point(4_000, Some(5_000)));
        data.extend(cue_point(8_000, None));
        element(&[0x1c, 0x53, 0xbb, 0x6b], &data)
    }

    fn request() -> WebmIndexRequest {
        WebmIndexRequest {
            uri: "https://example.test/video.webm?x=1".to_string(),
            init_segment_reference: Some("init".to_string()),
            timestamp_offset: 0.5,
            append_window_start: 0.0,
            append_window_end: f64::INFINITY,
        }
    }

    #[test]
    fn parses_segment_references_from_cues() {
        let init = init_data();
        // EBML header (3 data bytes) is 4 + 1 + 3 = 8 bytes; the segment
        // element's data starts after its 4-byte ID and 1-byte size.
        let segment_offset = 8 + 5;
        let references = parse_webm_segment_index(&cues_data(), &init, &request()).unwrap();
        assert_eq!(references.len(), 3);
        assert_eq!(references[0].start_time, 0.5);
        assert_eq!(references[0].end_time, 4.5);
        assert_eq!(
            references[0].uri,
            "https://example.test/video.webm?x=1&startTimeMs=500&sq=1"
        );
        assert_eq!(references[0].start_byte, segment_offset + 100);
        assert_eq!(references[0].end_byte, Some(segment_offset + 4_999));
        assert_eq!(
            references[0].init_segment_reference.as_deref(),
            Some("init")
        );
        assert_eq!(references[1].start_time, 4.5);
        assert_eq!(references[1].end_time, 8.5);
        assert!(references[1].uri.ends_with("&startTimeMs=4500&sq=2"));
        // No cluster position means offset 0; the last segment runs to
        // the duration and the end of the file.
        assert_eq!(references[2].start_byte, segment_offset);
        assert_eq!(references[2].end_time, 10.5);
        assert_eq!(references[2].end_byte, None);
        assert!(references[2].uri.ends_with("&sq=3"));
    }

    #[test]
    fn empty_cues_give_no_references() {
        let cues = element(&[0x1c, 0x53, 0xbb, 0x6b], &[]);
        assert_eq!(
            parse_webm_segment_index(&cues, &init_data(), &request()),
            Ok(Vec::new())
        );
    }

    #[test]
    fn default_timecode_scale_and_float32_duration() {
        let info_data = element(&[0x44, 0x89], &2_500f32.to_be_bytes());
        let info = element(&[0x15, 0x49, 0xa9, 0x66], &info_data);
        let mut init = element(&[0x1a, 0x45, 0xdf, 0xa3], &[]);
        init.extend(element(&[0x18, 0x53, 0x80, 0x67], &info));
        let mut cues = cue_point(1_000, Some(10));
        cues = element(&[0x1c, 0x53, 0xbb, 0x6b], &cues);
        let mut request = request();
        request.timestamp_offset = 0.0;
        let references = parse_webm_segment_index(&cues, &init, &request).unwrap();
        assert_eq!(references[0].start_time, 1.0);
        assert_eq!(references[0].end_time, 2.5);
    }

    #[test]
    fn missing_elements_report_their_shaka_codes() {
        let init = init_data();
        let cues = cues_data();
        let void = element(&[0xec], &[0]);
        assert_eq!(
            parse_webm_segment_index(&void, &init, &request()),
            Err(WebmIndexError::CuesElementMissing)
        );
        assert_eq!(
            parse_webm_segment_index(&cues, &void, &request()),
            Err(WebmIndexError::EbmlHeaderElementMissing)
        );
        let mut no_segment = element(&[0x1a, 0x45, 0xdf, 0xa3], &[]);
        no_segment.extend(void.clone());
        assert_eq!(
            parse_webm_segment_index(&cues, &no_segment, &request()),
            Err(WebmIndexError::SegmentElementMissing)
        );
        let mut no_info = element(&[0x1a, 0x45, 0xdf, 0xa3], &[]);
        no_info.extend(element(&[0x18, 0x53, 0x80, 0x67], &void));
        assert_eq!(
            parse_webm_segment_index(&cues, &no_info, &request()),
            Err(WebmIndexError::InfoElementMissing)
        );
        let info = element(
            &[0x15, 0x49, 0xa9, 0x66],
            &uint_element(&[0x2a, 0xd7, 0xb1], 5),
        );
        let mut no_duration = element(&[0x1a, 0x45, 0xdf, 0xa3], &[]);
        no_duration.extend(element(&[0x18, 0x53, 0x80, 0x67], &info));
        assert_eq!(
            parse_webm_segment_index(&cues, &no_duration, &request()),
            Err(WebmIndexError::DurationElementMissing)
        );
        // A cue point whose first child is not the cue time.
        let bad_point = element(&[0xbb], &uint_element(&[0xf1], 3));
        let bad_cues = element(&[0x1c, 0x53, 0xbb, 0x6b], &bad_point);
        assert_eq!(
            parse_webm_segment_index(&bad_cues, &init, &request()),
            Err(WebmIndexError::CueTimeElementMissing)
        );
        // A cue point without track positions.
        let bad_point = element(&[0xbb], &uint_element(&[0xb3], 3));
        let bad_cues = element(&[0x1c, 0x53, 0xbb, 0x6b], &bad_point);
        assert_eq!(
            parse_webm_segment_index(&bad_cues, &init, &request()),
            Err(WebmIndexError::Truncated)
        );
        let mut point_data = uint_element(&[0xb3], 3);
        point_data.extend(element(&[0xec], &[0]));
        let bad_cues = element(&[0x1c, 0x53, 0xbb, 0x6b], &element(&[0xbb], &point_data));
        assert_eq!(
            parse_webm_segment_index(&bad_cues, &init, &request()),
            Err(WebmIndexError::CueTrackPositionsElementMissing)
        );
    }

    #[test]
    fn malformed_ebml_is_an_error_not_a_panic() {
        assert_eq!(
            parse_webm_segment_index(&[], &init_data(), &request()),
            Err(WebmIndexError::Truncated)
        );
        assert_eq!(
            parse_webm_segment_index(&cues_data(), &[0x00], &request()),
            Err(WebmIndexError::EbmlOverflow)
        );
        assert_eq!(
            parse_webm_segment_index(&cues_data(), &[0x40], &request()),
            Err(WebmIndexError::Truncated)
        );
        // A duration float of neither 4 nor 8 bytes.
        let info = element(&[0x15, 0x49, 0xa9, 0x66], &element(&[0x44, 0x89], &[0; 5]));
        let mut init = element(&[0x1a, 0x45, 0xdf, 0xa3], &[]);
        init.extend(element(&[0x18, 0x53, 0x80, 0x67], &info));
        assert_eq!(
            parse_webm_segment_index(&cues_data(), &init, &request()),
            Err(WebmIndexError::BadFloatingPointSize)
        );
    }
}
