//! Init/index byte ranges of fragmented MP4 and WebM streams, ported
//! from `src/renderer/helpers/player/streamByteRanges.js`.
//!
//! The caller owns fetching (`fetchGoogleVideo`, timeouts, retries);
//! this module ports the pure parsing plus the probe decisions around
//! it: whether a `Range` header is sent instead of YouTube's `range`
//! parameter, the request URL/header value, and when a larger probe
//! is worthwhile. There is no JavaScript test file for this module,
//! so the tests below follow the branches of the source.

pub const INITIAL_PROBE_BYTES: u64 = 16 * 1024;
pub const MAX_PROBE_BYTES: u64 = 1024 * 1024;
pub const MAX_PROBE_ATTEMPTS: u32 = 3;
pub const PROBE_TIMEOUT_MS: u64 = 10_000;

const MOOV: u32 = 0x6d6f_6f76;
const SIDX: u32 = 0x7369_6478;
const EBML_HEADER_ID: u32 = 0x1a45_dfa3;
const SEGMENT_ID: u32 = 0x1853_8067;
const CUES_ID: u32 = 0x1c53_bb6b;
const CLUSTER_ID: u32 = 0x1f43_b675;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamByteRanges {
    pub init_range: ByteRange,
    pub index_range: ByteRange,
}

/// JavaScript returns the ranges, `{ requiredBytes }`, or `null`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseResult {
    Ranges(StreamByteRanges),
    RequiredBytes(u64),
    Invalid,
}

fn get_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn parse_mp4_byte_ranges(bytes: &[u8]) -> ParseResult {
    let mut offset: u64 = 0;
    let mut init_end: Option<u64> = None;

    while offset + 8 <= bytes.len() as u64 {
        let at = offset as usize;
        let mut size = u64::from(get_u32(bytes, at));
        let box_type = get_u32(bytes, at + 4);
        let mut header_size: u64 = 8;

        if size == 1 {
            if offset + 16 > bytes.len() as u64 {
                return ParseResult::RequiredBytes(offset + 16);
            }
            size = u64::from(get_u32(bytes, at + 8)) * (1u64 << 32)
                + u64::from(get_u32(bytes, at + 12));
            header_size = 16;
        }

        // A size of 0 means the box extends to the end of the file, so
        // nothing can follow it.
        if size < header_size {
            return ParseResult::Invalid;
        }

        if box_type == MOOV {
            init_end = Some(offset + size - 1);
        } else if box_type == SIDX {
            return match init_end {
                None => ParseResult::Invalid,
                Some(init_end) => ParseResult::Ranges(StreamByteRanges {
                    init_range: ByteRange {
                        start: 0,
                        end: init_end,
                    },
                    index_range: ByteRange {
                        start: offset,
                        end: offset + size - 1,
                    },
                }),
            };
        }

        offset += size;
    }

    ParseResult::RequiredBytes(offset + 8)
}

fn read_vint_length(bytes: &[u8], offset: usize) -> Option<usize> {
    let first = *bytes.get(offset)?;
    if first == 0 {
        return None;
    }
    let mut length = 1usize;
    let mut mask = 0x80u8;
    while first & mask == 0 {
        length += 1;
        mask >>= 1;
    }
    Some(length)
}

struct EbmlElementHeader {
    id: u32,
    size: Option<u64>,
    data_start: u64,
}

fn read_ebml_element_header(bytes: &[u8], offset: u64) -> Option<EbmlElementHeader> {
    let at = usize::try_from(offset).ok()?;
    let id_length = read_vint_length(bytes, at)?;
    if id_length > 4 || at + id_length > bytes.len() {
        return None;
    }
    let mut id: u32 = 0;
    for i in 0..id_length {
        id = id * 256 + u32::from(bytes[at + i]);
    }

    let size_offset = at + id_length;
    let size_length = read_vint_length(bytes, size_offset)?;
    if size_offset + size_length > bytes.len() {
        return None;
    }

    // An 8-byte size vint (the standard unknown-size Segment form)
    // has no marker bits left in its first byte; shifting by 8
    // would overflow.
    let first_byte_mask = if size_length >= 8 {
        0
    } else {
        0xffu8 >> size_length
    };
    let mut size = u64::from(bytes[size_offset] & first_byte_mask);
    // An all-ones value marks an element with an unknown size.
    let mut unknown_size = size == u64::from(first_byte_mask);
    for i in 1..size_length {
        let byte = bytes[size_offset + i];
        unknown_size &= byte == 0xff;
        size = size * 256 + u64::from(byte);
    }

    Some(EbmlElementHeader {
        id,
        size: if unknown_size { None } else { Some(size) },
        data_start: (size_offset + size_length) as u64,
    })
}

fn parse_webm_byte_ranges(bytes: &[u8]) -> ParseResult {
    let Some(ebml_header) = read_ebml_element_header(bytes, 0) else {
        return ParseResult::RequiredBytes(INITIAL_PROBE_BYTES);
    };
    let Some(ebml_size) = ebml_header.size else {
        return ParseResult::Invalid;
    };
    if ebml_header.id != EBML_HEADER_ID {
        return ParseResult::Invalid;
    }

    let Some(segment) = read_ebml_element_header(bytes, ebml_header.data_start + ebml_size) else {
        return ParseResult::RequiredBytes(INITIAL_PROBE_BYTES);
    };
    if segment.id != SEGMENT_ID {
        return ParseResult::Invalid;
    }

    let mut offset = segment.data_start;
    // YouTube writes the cues before the first cluster, so they are
    // always reachable by walking the segment's children from the front.
    loop {
        let Some(element) = read_ebml_element_header(bytes, offset) else {
            return ParseResult::RequiredBytes(offset + 12);
        };

        if element.id == CUES_ID {
            let Some(size) = element.size else {
                return ParseResult::Invalid;
            };
            return ParseResult::Ranges(StreamByteRanges {
                init_range: ByteRange {
                    start: 0,
                    end: offset - 1,
                },
                index_range: ByteRange {
                    start: offset,
                    end: element.data_start + size - 1,
                },
            });
        }

        if element.id == CLUSTER_ID {
            return ParseResult::Invalid;
        }
        let Some(size) = element.size else {
            return ParseResult::Invalid;
        };
        offset = element.data_start + size;
    }
}

/// `parseStreamByteRanges`: null (here `Invalid`) when the stream
/// doesn't contain the sections needed for a DASH manifest.
pub fn parse_stream_byte_ranges(bytes: &[u8], is_webm: bool) -> ParseResult {
    if is_webm {
        parse_webm_byte_ranges(bytes)
    } else {
        parse_mp4_byte_ranges(bytes)
    }
}

/// Only googlevideo takes YouTube's range parameter. Other servers get
/// a `Range` header and the unchanged URL. Mirrors the source regex
/// `^https://[^/?#]+\.googlevideo\.com/videoplayback\?`.
pub fn send_range_header(url: &str, use_range_header: bool) -> bool {
    if use_range_header {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return true;
    };
    let Some((host, tail)) = rest.split_once('/') else {
        return true;
    };
    // [^/?#]+ before .googlevideo.com: at least one host character,
    // and no '?' or '#' inside the host part.
    let is_google_video = host
        .strip_suffix(".googlevideo.com")
        .is_some_and(|prefix| !prefix.is_empty() && !prefix.contains(['?', '#']))
        && tail.starts_with("videoplayback?");
    !is_google_video
}

/// The URL and optional `Range` header value for one probe attempt.
/// The caller performs the fetch with `PROBE_TIMEOUT_MS`.
pub fn probe_request(
    url: &str,
    requested_bytes: u64,
    use_range_header: bool,
) -> (String, Option<String>) {
    let end = requested_bytes - 1;
    if send_range_header(url, use_range_header) {
        (url.to_string(), Some(format!("bytes=0-{end}")))
    } else {
        (format!("{url}&range=0-{end}"), None)
    }
}

/// After a probe that needs more bytes: the next requested size, or
/// `None` to give up (the whole stream is already in the buffer, so a
/// larger request won't help, or the requirement exceeds the cap).
/// The caller also stops after `MAX_PROBE_ATTEMPTS` attempts and
/// returns ranges/`Invalid` results as they are.
pub fn next_probe_bytes(required_bytes: u64, buffer_len: u64, requested_bytes: u64) -> Option<u64> {
    if buffer_len < requested_bytes || required_bytes > MAX_PROBE_BYTES {
        return None;
    }
    Some((required_bytes + INITIAL_PROBE_BYTES).min(MAX_PROBE_BYTES))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4_box(size: u32, box_type: &[u8; 4], payload_len: usize) -> Vec<u8> {
        let mut bytes = size.to_be_bytes().to_vec();
        bytes.extend_from_slice(box_type);
        bytes.resize(8 + payload_len, 0);
        bytes
    }

    #[test]
    fn mp4_moov_then_sidx() {
        let mut bytes = mp4_box(16, b"ftyp", 8);
        bytes.extend(mp4_box(24, b"moov", 16));
        bytes.extend(mp4_box(20, b"sidx", 12));
        assert_eq!(
            parse_stream_byte_ranges(&bytes, false),
            ParseResult::Ranges(StreamByteRanges {
                init_range: ByteRange { start: 0, end: 39 },
                index_range: ByteRange { start: 40, end: 59 },
            })
        );
    }

    #[test]
    fn mp4_sidx_before_moov_is_invalid() {
        let bytes = mp4_box(20, b"sidx", 12);
        assert_eq!(
            parse_stream_byte_ranges(&bytes, false),
            ParseResult::Invalid
        );
    }

    #[test]
    fn mp4_zero_or_tiny_size_is_invalid() {
        assert_eq!(
            parse_stream_byte_ranges(&mp4_box(0, b"mdat", 8), false),
            ParseResult::Invalid
        );
        assert_eq!(
            parse_stream_byte_ranges(&mp4_box(7, b"free", 0), false),
            ParseResult::Invalid
        );
    }

    #[test]
    fn mp4_truncated_needs_more() {
        // One full box, then nothing: needs the next box header.
        let bytes = mp4_box(16, b"ftyp", 8);
        assert_eq!(
            parse_stream_byte_ranges(&bytes, false),
            ParseResult::RequiredBytes(24)
        );
        assert_eq!(
            parse_stream_byte_ranges(&[], false),
            ParseResult::RequiredBytes(8)
        );
    }

    #[test]
    fn mp4_largesize_box() {
        let mut bytes = 1u32.to_be_bytes().to_vec();
        bytes.extend_from_slice(b"moov");
        bytes.extend_from_slice(&32u64.to_be_bytes());
        bytes.resize(32, 0);
        bytes.extend(mp4_box(20, b"sidx", 12));
        assert_eq!(
            parse_stream_byte_ranges(&bytes, false),
            ParseResult::Ranges(StreamByteRanges {
                init_range: ByteRange { start: 0, end: 31 },
                index_range: ByteRange { start: 32, end: 51 },
            })
        );
        // Truncated largesize header asks for the full 16 bytes.
        assert_eq!(
            parse_stream_byte_ranges(&bytes[..10], false),
            ParseResult::RequiredBytes(16)
        );
    }

    fn ebml(id: &[u8], size: u8, payload_len: usize) -> Vec<u8> {
        let mut bytes = id.to_vec();
        bytes.push(0x80 | size);
        bytes.resize(id.len() + 1 + payload_len, 0);
        bytes
    }

    fn webm(children: Vec<u8>) -> Vec<u8> {
        let mut bytes = ebml(&[0x1a, 0x45, 0xdf, 0xa3], 4, 4);
        // Segment with unknown size (0xff), as YouTube writes it.
        bytes.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]);
        bytes.extend(children);
        bytes
    }

    #[test]
    fn webm_cues_before_cluster() {
        let mut children = ebml(&[0x15, 0x49, 0xa9, 0x66], 2, 2); // SeekHead-ish filler
        children.extend(ebml(&[0x1c, 0x53, 0xbb, 0x6b], 3, 3)); // Cues
        let bytes = webm(children);
        // EBML header 9 bytes, segment header 5, filler 7: cues at 21.
        assert_eq!(
            parse_stream_byte_ranges(&bytes, true),
            ParseResult::Ranges(StreamByteRanges {
                init_range: ByteRange { start: 0, end: 20 },
                index_range: ByteRange { start: 21, end: 28 },
            })
        );
    }

    #[test]
    fn webm_segment_unknown_size_8_byte_vint() {
        // The standard unknown-size Segment form is an 8-byte size
        // vint (01 ff ff ff ff ff ff ff); it must not overflow the
        // first-byte mask shift.
        let mut bytes = ebml(&[0x1a, 0x45, 0xdf, 0xa3], 4, 4);
        bytes.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
        bytes.extend_from_slice(&[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        bytes.extend(ebml(&[0x1c, 0x53, 0xbb, 0x6b], 3, 3)); // Cues
        assert_eq!(
            parse_stream_byte_ranges(&bytes, true),
            ParseResult::Ranges(StreamByteRanges {
                init_range: ByteRange { start: 0, end: 20 },
                index_range: ByteRange { start: 21, end: 28 },
            })
        );
    }

    #[test]
    fn webm_cluster_first_is_invalid() {
        let bytes = webm(ebml(&[0x1f, 0x43, 0xb6, 0x75], 2, 2));
        assert_eq!(parse_stream_byte_ranges(&bytes, true), ParseResult::Invalid);
    }

    #[test]
    fn webm_bad_or_unknown_headers() {
        assert_eq!(
            parse_stream_byte_ranges(&[], true),
            ParseResult::RequiredBytes(INITIAL_PROBE_BYTES)
        );
        // Wrong EBML id.
        let mut bytes = ebml(&[0x1a, 0x45, 0xdf, 0xa4], 0, 0);
        bytes.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]);
        assert_eq!(parse_stream_byte_ranges(&bytes, true), ParseResult::Invalid);
        // Unknown-size EBML header.
        let bytes = vec![0x1a, 0x45, 0xdf, 0xa3, 0xff];
        assert_eq!(parse_stream_byte_ranges(&bytes, true), ParseResult::Invalid);
        // Segment missing entirely: needs more bytes.
        let bytes = ebml(&[0x1a, 0x45, 0xdf, 0xa3], 4, 4);
        assert_eq!(
            parse_stream_byte_ranges(&bytes, true),
            ParseResult::RequiredBytes(INITIAL_PROBE_BYTES)
        );
        // Truncated child element asks past its offset.
        let bytes = webm(vec![0x1c, 0x53]);
        assert_eq!(
            parse_stream_byte_ranges(&bytes, true),
            ParseResult::RequiredBytes(14 + 12)
        );
    }

    #[test]
    fn probe_range_header_decision() {
        let gv = "https://rr1---sn.googlevideo.com/videoplayback?expire=1";
        assert!(!send_range_header(gv, false));
        assert!(send_range_header(gv, true));
        assert!(send_range_header(
            "https://example.com/videoplayback?x",
            false
        ));
        assert!(send_range_header(
            "http://rr1.googlevideo.com/videoplayback?x",
            false
        ));
        assert!(send_range_header(
            "https://googlevideo.com/videoplayback?x",
            false
        ));
        assert!(send_range_header(
            "https://rr1.googlevideo.com/other?x",
            false
        ));
        assert!(send_range_header(
            "https://rr1.googlevideo.com/videoplayback",
            false
        ));
    }

    #[test]
    fn probe_request_shapes() {
        let gv = "https://rr1.googlevideo.com/videoplayback?a=b";
        assert_eq!(
            probe_request(gv, INITIAL_PROBE_BYTES, false),
            (format!("{gv}&range=0-16383"), None)
        );
        assert_eq!(
            probe_request("https://cdn.example/v", INITIAL_PROBE_BYTES, false),
            (
                "https://cdn.example/v".to_string(),
                Some("bytes=0-16383".to_string())
            )
        );
    }

    #[test]
    fn next_probe_sizing() {
        assert_eq!(next_probe_bytes(20_000, 16_384, 16_384), Some(36_384));
        assert_eq!(next_probe_bytes(20_000, 100, 16_384), None);
        assert_eq!(next_probe_bytes(MAX_PROBE_BYTES + 1, 16_384, 16_384), None);
        assert_eq!(
            next_probe_bytes(MAX_PROBE_BYTES, MAX_PROBE_BYTES, MAX_PROBE_BYTES),
            Some(MAX_PROBE_BYTES)
        );
    }
}
