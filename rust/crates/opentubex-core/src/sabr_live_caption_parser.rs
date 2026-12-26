//! Port of `src/renderer/helpers/player/SabrLiveCaptionParser.js`.
//!
//! Caller boundary: Shaka's WebVTT parser and text engine stay with
//! the caller. This module carries the format constants, the
//! registration decision, and the fragmented-MP4 walk that hands each
//! non-empty `mdat` sample to that parser as a complete WebVTT
//! document; the parser is told the manifest type is HLS, as it only
//! applies `X-TIMESTAMP-MAP` then. No JavaScript unit test covers
//! this parser directly, so the tests follow the source branches.

/// The WebVTT caption format of live streams; their other caption
/// formats use YouTube's own XML.
pub const SABR_LIVE_CAPTION_ITAG: u32 = 387;

/// YouTube's MIME type for the caption formats, with no codecs that
/// would tell them apart.
pub const SABR_LIVE_CAPTION_MIME_TYPE: &str = "text/mp4";

/// The manifest type the WebVTT parser is given, so it applies each
/// document's `X-TIMESTAMP-MAP` to place cues on the media timeline,
/// as in HLS. The parser's own `setManifestType` is then a no-op:
/// whatever the player later reports, HLS stands.
pub const VTT_MANIFEST_TYPE: &str = "HLS";

/// Whether the parser registers with Shaka's text engine under
/// [`SABR_LIVE_CAPTION_MIME_TYPE`]: only in builds with the local
/// API, which is where SABR captions arrive.
pub fn registers_parser(supports_local_api: bool) -> bool {
    supports_local_api
}

/// The caption documents in one media segment: the payload of every
/// top-level `mdat` box, in order, with empty samples left out, as
/// segments without captions have an empty sample. Each document is
/// handed to the caller's WebVTT parser with the segment's time
/// context, URI, and images. An init segment needs no parsing: each
/// segment initializes itself, so `parseInit` does nothing.
///
/// A box header that runs past the end of the data, or a box size
/// smaller than its own header, ends the walk with the documents
/// found so far.
pub fn caption_documents(data: &[u8]) -> Vec<&[u8]> {
    let mut documents = Vec::new();
    let mut offset = 0usize;
    while offset + 8 <= data.len() {
        let size32 = u32::from_be_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = &data[offset + 4..offset + 8];
        let (header, size) = match size32 {
            // The box runs to the end of the segment.
            0 => (8, data.len() - offset),
            // The real size follows as a 64-bit value.
            1 => {
                if offset + 16 > data.len() {
                    break;
                }
                let large = u64::from_be_bytes(data[offset + 8..offset + 16].try_into().unwrap());
                // `as usize` truncates on wasm32: a size of 2^32+16
                // would read as a plausible 16-byte box. Refuse a
                // size this target cannot even address.
                let Ok(size) = usize::try_from(large) else {
                    break;
                };
                (16, size)
            }
            size => (8, size),
        };
        if size < header || offset.checked_add(size).is_none_or(|end| end > data.len()) {
            break;
        }
        if kind == b"mdat" && size > header {
            // A segment of tiny boxes must not grow this list
            // without bound; one segment carries a handful of
            // caption documents, never thousands.
            if documents.len() >= 4096 {
                break;
            }
            documents.push(&data[offset + header..offset + size]);
        }
        offset += size;
    }
    documents
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_of(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut data = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        data.extend_from_slice(kind);
        data.extend_from_slice(payload);
        data
    }

    #[test]
    fn registration_follows_the_local_api() {
        assert!(registers_parser(true));
        assert!(!registers_parser(false));
    }

    #[test]
    fn every_non_empty_mdat_sample_is_a_document() {
        let mut segment = box_of(b"styp", b"iso6");
        segment.extend(box_of(b"mdat", b"WEBVTT\n\n00:01.000 --> 00:02.000\nHi\n"));
        segment.extend(box_of(b"mdat", b""));
        segment.extend(box_of(b"mdat", b"WEBVTT second"));
        assert_eq!(
            caption_documents(&segment),
            vec![
                &b"WEBVTT\n\n00:01.000 --> 00:02.000\nHi\n"[..],
                &b"WEBVTT second"[..]
            ]
        );
        // No mdat at all, and empty input, have no documents.
        assert!(caption_documents(&box_of(b"moof", b"1234")).is_empty());
        assert!(caption_documents(&[]).is_empty());
    }

    #[test]
    fn box_sizes_follow_the_mp4_forms() {
        // Size zero: the mdat runs to the end of the segment.
        let mut to_end = 0u32.to_be_bytes().to_vec();
        to_end.extend_from_slice(b"mdat");
        to_end.extend_from_slice(b"WEBVTT tail");
        assert_eq!(caption_documents(&to_end), vec![&b"WEBVTT tail"[..]]);

        // Size one: a 64-bit size follows the type.
        let payload = b"WEBVTT large";
        let mut large = 1u32.to_be_bytes().to_vec();
        large.extend_from_slice(b"mdat");
        large.extend_from_slice(&((payload.len() + 16) as u64).to_be_bytes());
        large.extend_from_slice(payload);
        assert_eq!(caption_documents(&large), vec![&payload[..]]);
    }

    #[test]
    fn a_truncated_box_ends_the_walk() {
        let mut segment = box_of(b"mdat", b"WEBVTT first");
        // A header claiming more than the segment holds.
        segment.extend_from_slice(&100u32.to_be_bytes());
        segment.extend_from_slice(b"mdat");
        segment.extend_from_slice(b"short");
        assert_eq!(caption_documents(&segment), vec![&b"WEBVTT first"[..]]);

        // A size smaller than its own header cannot be walked past.
        let mut bad = 4u32.to_be_bytes().to_vec();
        bad.extend_from_slice(b"mdat");
        bad.extend(box_of(b"mdat", b"WEBVTT unreachable"));
        assert!(caption_documents(&bad).is_empty());
        // A partial header is nothing.
        assert!(caption_documents(b"\x00\x00\x00").is_empty());
        let many = box_of(b"mdat", b"x").repeat(5000);
        assert_eq!(caption_documents(&many).len(), 4096);
    }
}
