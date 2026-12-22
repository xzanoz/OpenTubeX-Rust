//! Port of the pure logic of `src/main/dlnaMux.js`: finding and
//! patching the fragmented-MP4 header FFmpeg streams (so renderers show
//! the real duration), the request gate of the muxed media server, and
//! the FFmpeg argument list. The HTTP server, the source relays and the
//! FFmpeg process stay with the caller, which feeds output chunks to
//! [`HeaderDuration`] and writes what it returns.
//!
//! One deliberate difference: a negative duration makes the JS header
//! writer throw (`writeBigUInt64BE` of a negative); here such a field
//! is left unknown instead. Callers only pass a positive remaining
//! duration, as the original does.

/// Container demuxers, which don't open other addresses, unlike playlist
/// and manifest ones.
pub const MEDIA_DEMUXERS: &str = "mov,matroska,mp3,aac,ogg,flac,wav";
/// FFmpeg's header for two tracks is a few kilobytes.
pub const MAX_HEADER_BYTES: usize = 1024 * 1024;
/// How long a mux may produce no output before it counts as failed.
pub const MUX_STALL_TIMEOUT_MS: u64 = 15_000;
/// Muxes running at once; further requests get 503.
pub const MAX_MUX_PROCESSES: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mp4Box {
    kind: [u8; 4],
    start: usize,
    end: usize,
}

fn boxes(bytes: &[u8], start: usize, end: usize) -> Vec<Mp4Box> {
    let mut found = Vec::new();
    let mut offset = start;
    while offset + 8 <= end && offset + 8 <= bytes.len() {
        let size = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        if size < 8 || offset + size > end {
            break;
        }
        let mut kind = [0u8; 4];
        kind.copy_from_slice(&bytes[offset + 4..offset + 8]);
        found.push(Mp4Box {
            kind,
            start: offset,
            end: offset + size,
        });
        offset += size;
    }
    found
}

/// Where the `moov` box that FFmpeg writes after `ftyp` ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mp4HeaderEnd {
    /// Complete header, this many bytes.
    Complete(usize),
    /// More bytes are needed.
    Incomplete,
    /// The output does not start with that header.
    NotHeader,
}

pub fn find_mp4_header_end(bytes: &[u8]) -> Mp4HeaderEnd {
    let mut offset = 0;
    while offset + 8 <= bytes.len() {
        let size = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        if size < 8 || (kind != b"ftyp" && kind != b"moov") {
            return Mp4HeaderEnd::NotHeader;
        }
        if offset + size > bytes.len() {
            return Mp4HeaderEnd::Incomplete;
        }
        if kind == b"moov" {
            return Mp4HeaderEnd::Complete(offset + size);
        }
        offset += size;
    }
    Mp4HeaderEnd::Incomplete
}

fn field_fits(b: &Mp4Box, offset: usize, size: usize) -> bool {
    b.start + offset + size <= b.end
}

fn version(bytes: &[u8], b: &Mp4Box) -> i32 {
    if field_fits(b, 8, 1) {
        i32::from(bytes[b.start + 8])
    } else {
        -1
    }
}

fn timescale(bytes: &[u8], b: &Mp4Box) -> u32 {
    let v = version(bytes, b);
    let offset = if v == 1 { 28 } else { 20 };
    if (v == 0 || v == 1) && field_fits(b, offset, 4) {
        u32::from_be_bytes(
            bytes[b.start + offset..b.start + offset + 4]
                .try_into()
                .unwrap(),
        )
    } else {
        0
    }
}

/// `Math.round(seconds * scale)` when it is a safe integer.
fn rounded_duration(seconds: f64, scale: u32) -> Option<i64> {
    let value = (seconds * f64::from(scale)).round();
    if value.is_finite() && value.abs() <= 9_007_199_254_740_991.0 {
        Some(value as i64)
    } else {
        None
    }
}

fn write_duration(bytes: &mut [u8], b: &Mp4Box, seconds: f64, scale: u32, offsets: (usize, usize)) {
    let Some(value) = rounded_duration(seconds, scale) else {
        return;
    };
    if value < 0 {
        return;
    }
    let v = version(bytes, b);
    if v == 1 && field_fits(b, offsets.1, 8) {
        bytes[b.start + offsets.1..b.start + offsets.1 + 8]
            .copy_from_slice(&(value as u64).to_be_bytes());
    } else if v == 0 && value < 0xffff_ffff && field_fits(b, offsets.0, 4) {
        // 0xffffffff means an unknown duration.
        bytes[b.start + offsets.0..b.start + offsets.0 + 4]
            .copy_from_slice(&(value as u32).to_be_bytes());
    }
}

/// Writes the presentation's duration into the header, which a streamed
/// fragmented MP4 leaves at 0. Renderers otherwise show the length of
/// the fragments they have received as the video's length: FFmpeg-based
/// ones, such as Kodi, read it from the track headers, and
/// GStreamer-based ones from `mehd`. `header` is a complete `ftyp` and
/// `moov`; a `mehd` box is inserted when `mvex` has none.
pub fn set_mp4_header_duration(header: &[u8], seconds: f64) -> Vec<u8> {
    let mut bytes = header.to_vec();
    let Some(moov) = boxes(&bytes, 0, bytes.len())
        .into_iter()
        .find(|b| &b.kind == b"moov")
    else {
        return bytes;
    };
    let mut movie_scale = 0u32;
    let mut mvex: Option<Mp4Box> = None;
    for b in boxes(&bytes, moov.start + 8, moov.end) {
        if &b.kind == b"mvhd" {
            movie_scale = timescale(&bytes, &b);
            if movie_scale != 0 {
                write_duration(&mut bytes, &b, seconds, movie_scale, (24, 32));
            }
        }
        if &b.kind == b"mvex" {
            mvex = Some(b);
        }
        if &b.kind != b"trak" {
            continue;
        }
        for part in boxes(&bytes, b.start + 8, b.end) {
            if &part.kind == b"tkhd" && movie_scale != 0 {
                write_duration(&mut bytes, &part, seconds, movie_scale, (28, 36));
            }
            if &part.kind != b"mdia" {
                continue;
            }
            for media in boxes(&bytes, part.start + 8, part.end) {
                if &media.kind == b"mdhd" {
                    let scale = timescale(&bytes, &media);
                    if scale != 0 {
                        write_duration(&mut bytes, &media, seconds, scale, (24, 32));
                    }
                }
            }
        }
    }
    let Some(mvex) = mvex else {
        return bytes;
    };
    if movie_scale == 0 {
        return bytes;
    }
    let Some(value) = rounded_duration(seconds, movie_scale) else {
        return bytes;
    };
    if value < 0 {
        return bytes;
    }
    if let Some(mehd) = boxes(&bytes, mvex.start + 8, mvex.end)
        .into_iter()
        .find(|b| &b.kind == b"mehd")
    {
        write_duration(&mut bytes, &mehd, seconds, movie_scale, (12, 12));
        return bytes;
    }
    let mut added = vec![0u8; 20];
    added[0..4].copy_from_slice(&20u32.to_be_bytes());
    added[4..8].copy_from_slice(b"mehd");
    added[8] = 1;
    added[12..20].copy_from_slice(&(value as u64).to_be_bytes());
    let mut result = Vec::with_capacity(bytes.len() + added.len());
    result.extend_from_slice(&bytes[..mvex.start + 8]);
    result.extend_from_slice(&added);
    result.extend_from_slice(&bytes[mvex.start + 8..]);
    for b in [moov, mvex] {
        let size = (b.end - b.start + added.len()) as u32;
        result[b.start..b.start + 4].copy_from_slice(&size.to_be_bytes());
    }
    result
}

/// Sets the duration in FFmpeg's header, then passes the fragments
/// through unchanged: the state of the original's Transform stream.
pub struct HeaderDuration {
    seconds: f64,
    /// `None` once the header has been dealt with.
    header: Option<Vec<u8>>,
}

impl HeaderDuration {
    pub fn new(seconds: f64) -> Self {
        Self {
            seconds,
            header: Some(Vec::new()),
        }
    }

    /// One output chunk; `None` while the header is still incomplete.
    pub fn transform(&mut self, chunk: &[u8]) -> Option<Vec<u8>> {
        let Some(header) = &mut self.header else {
            return Some(chunk.to_vec());
        };
        header.extend_from_slice(chunk);
        match find_mp4_header_end(header) {
            Mp4HeaderEnd::Incomplete if header.len() < MAX_HEADER_BYTES => None,
            Mp4HeaderEnd::Complete(end) => {
                let mut out = set_mp4_header_duration(&header[..end], self.seconds);
                out.extend_from_slice(&header[end..]);
                self.header = None;
                Some(out)
            }
            _ => {
                let out = self.header.take().unwrap();
                Some(out)
            }
        }
    }

    /// End of stream: whatever header bytes never completed.
    pub fn flush(&mut self) -> Option<Vec<u8>> {
        match self.header.take() {
            Some(header) if !header.is_empty() => Some(header),
            _ => None,
        }
    }
}

/// The muxed stream's path and the relays FFmpeg reads from. The token
/// keeps credentials scoped to each source.
pub fn muxed_media_path(token: &str) -> String {
    format!("/{token}/video.mp4")
}

pub fn relay_url(port: u16, token: &str) -> String {
    format!("http://127.0.0.1:{port}{}", muxed_media_path(token))
}

/// What the muxed media server answers a request with, before any
/// muxing starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MuxRequestDecision {
    /// Wrong path, method or renderer address.
    NotFound,
    /// An in-progress fragmented MP4 has no stable byte offsets or final size.
    RangeNotSatisfiable,
    /// Headers only.
    Head,
    /// Too many muxes already running.
    Busy,
    /// Start FFmpeg.
    Mux,
}

/// `remote_address` is the renderer's address as the socket reports it;
/// an IPv4-mapped IPv6 prefix is stripped, as in the original.
pub fn mux_request_decision(
    url: &str,
    method: &str,
    remote_address: Option<&str>,
    range: Option<&str>,
    token: &str,
    address: &str,
    running_processes: usize,
) -> MuxRequestDecision {
    let remote = remote_address.map(|a| a.strip_prefix("::ffff:").unwrap_or(a));
    if url != muxed_media_path(token)
        || (method != "GET" && method != "HEAD")
        || remote != Some(address)
    {
        return MuxRequestDecision::NotFound;
    }
    if let Some(range) = range {
        if range != "bytes=0-" {
            return MuxRequestDecision::RangeNotSatisfiable;
        }
    }
    if method == "HEAD" {
        return MuxRequestDecision::Head;
    }
    if running_processes >= MAX_MUX_PROCESSES {
        return MuxRequestDecision::Busy;
    }
    MuxRequestDecision::Mux
}

/// The response headers of the muxed stream, in order.
pub const MUX_RESPONSE_HEADERS: [(&str, &str); 3] = [
    ("content-type", "video/mp4"),
    ("accept-ranges", "none"),
    ("transfermode.dlna.org", "Streaming"),
];

/// FFmpeg's arguments for merging the video and audio relays. A source
/// that serves a DASH or HLS manifest would otherwise make FFmpeg fetch
/// the addresses in it itself, past the relay's address checks, so only
/// container demuxers over http/tcp are allowed.
pub fn ffmpeg_mux_args(video_url: &str, audio_url: &str, start_seconds: f64) -> Vec<String> {
    let mut args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for url in [video_url, audio_url] {
        if start_seconds > 0.0 {
            args.push("-ss".to_string());
            // JS `String(number)`: integers without a decimal point.
            args.push(
                if start_seconds.fract() == 0.0 && start_seconds.abs() < 1e21 {
                    format!("{}", start_seconds as i64)
                } else {
                    format!("{start_seconds}")
                },
            );
        }
        args.extend(
            [
                "-protocol_whitelist",
                "http,tcp",
                "-format_whitelist",
                MEDIA_DEMUXERS,
                "-i",
                url,
            ]
            .iter()
            .map(|s| s.to_string()),
        );
    }
    args.extend(
        [
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c",
            "copy",
            "-movflags",
            "+frag_keyframe+empty_moov+default_base_moof",
            "-f",
            "mp4",
            "pipe:1",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    args
}

/// The output begins at the start position, so this much of the video
/// remains; the header duration is only set when it is positive.
pub fn remaining_seconds(duration_seconds: f64, start_seconds: f64) -> f64 {
    duration_seconds
        - if start_seconds > 0.0 {
            start_seconds
        } else {
            0.0
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    /// A version-0 header box body with `timescale` at offset 20 from the
    /// box start (12 into the body) and room for the duration after it.
    fn timed_body(timescale: u32, extra: usize) -> Vec<u8> {
        let mut body = vec![0u8; 12 + 4 + extra];
        body[12..16].copy_from_slice(&timescale.to_be_bytes());
        body
    }

    fn header(with_mehd: bool) -> Vec<u8> {
        let mvhd = mp4_box(b"mvhd", &timed_body(1000, 8));
        let tkhd = mp4_box(b"tkhd", &timed_body(1000, 12));
        let mdhd = mp4_box(b"mdhd", &timed_body(90000, 8));
        let mdia = mp4_box(b"mdia", &mdhd);
        let mut trak_body = tkhd;
        trak_body.extend_from_slice(&mdia);
        let trak = mp4_box(b"trak", &trak_body);
        let mvex = if with_mehd {
            // Version 1 mehd: duration is the 8 bytes at offset 12.
            let mut body = vec![0u8; 12];
            body[0] = 1;
            mp4_box(b"mvex", &mp4_box(b"mehd", &body))
        } else {
            mp4_box(b"mvex", &[])
        };
        let mut moov_body = mvhd;
        moov_body.extend_from_slice(&trak);
        moov_body.extend_from_slice(&mvex);
        let mut out = mp4_box(b"ftyp", b"isom");
        out.extend_from_slice(&mp4_box(b"moov", &moov_body));
        out
    }

    fn read_u32(bytes: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn header_end_states() {
        let full = header(false);
        assert_eq!(
            find_mp4_header_end(&full),
            Mp4HeaderEnd::Complete(full.len())
        );
        assert_eq!(find_mp4_header_end(&full[..10]), Mp4HeaderEnd::Incomplete);
        assert_eq!(find_mp4_header_end(&[]), Mp4HeaderEnd::Incomplete);
        assert_eq!(
            find_mp4_header_end(&mp4_box(b"mdat", b"1234")),
            Mp4HeaderEnd::NotHeader
        );
        // A box size below 8 is not a header.
        assert_eq!(
            find_mp4_header_end(&[0, 0, 0, 4, b'f', b't', b'y', b'p']),
            Mp4HeaderEnd::NotHeader
        );
    }

    #[test]
    fn duration_is_written_into_every_header_box() {
        let out = set_mp4_header_duration(&header(true), 12.5);
        // mvhd duration at ftyp(12) + moov header(8) + 24.
        assert_eq!(read_u32(&out, 12 + 8 + 24), 12_500);
        // The mehd (version 1) holds the same in 64 bits; find it by type.
        let at = out.windows(4).position(|w| w == b"mehd").unwrap();
        let value = u64::from_be_bytes(out[at + 8..at + 16].try_into().unwrap());
        assert_eq!(value, 12_500);
        // mdhd uses its own timescale.
        let at = out.windows(4).position(|w| w == b"mdhd").unwrap();
        assert_eq!(read_u32(&out, at + 20), 12_500 * 90);
    }

    #[test]
    fn missing_mehd_is_inserted_and_sizes_grow() {
        let original = header(false);
        let out = set_mp4_header_duration(&original, 3.0);
        assert_eq!(out.len(), original.len() + 20);
        // moov size grew by the inserted box.
        assert_eq!(read_u32(&out, 12) as usize, original.len() - 12 + 20);
        let at = out.windows(4).position(|w| w == b"mehd").unwrap();
        assert_eq!(out[at + 4], 1); // version
        assert_eq!(
            u64::from_be_bytes(out[at + 8..at + 16].try_into().unwrap()),
            3000
        );
        // Still a complete header, now 20 bytes longer.
        assert_eq!(find_mp4_header_end(&out), Mp4HeaderEnd::Complete(out.len()));
    }

    #[test]
    fn unknown_or_unfittable_durations_stay_unknown() {
        // No moov: unchanged.
        let ftyp_only = mp4_box(b"ftyp", b"isom");
        assert_eq!(set_mp4_header_duration(&ftyp_only, 3.0), ftyp_only);
        // A duration past the 32-bit field (but not 0xffffffff) is not
        // written into version-0 boxes.
        let out = set_mp4_header_duration(&header(true), 5_000_000.0);
        assert_eq!(read_u32(&out, 12 + 8 + 24), 0);
    }

    #[test]
    fn header_stream_buffers_then_passes_through() {
        let full = header(false);
        let mut stream = HeaderDuration::new(3.0);
        assert_eq!(stream.transform(&full[..10]), None);
        let mut rest = full[10..].to_vec();
        rest.extend_from_slice(b"fragment");
        let out = stream.transform(&rest).unwrap();
        assert!(out.ends_with(b"fragment"));
        assert_eq!(stream.transform(b"more"), Some(b"more".to_vec()));
        assert_eq!(stream.flush(), None);

        // Output that is not a header passes through at once.
        let mut stream = HeaderDuration::new(3.0);
        assert_eq!(
            stream.transform(b"not mp4 at all"),
            Some(b"not mp4 at all".to_vec())
        );
        // A header that never completes is flushed as-is.
        let mut stream = HeaderDuration::new(3.0);
        assert_eq!(stream.transform(&full[..10]), None);
        assert_eq!(stream.flush(), Some(full[..10].to_vec()));
    }

    #[test]
    fn request_gate() {
        let decide = |url, method, remote, range, running| {
            mux_request_decision(url, method, remote, range, "tok", "192.168.1.5", running)
        };
        assert_eq!(
            decide("/tok/video.mp4", "GET", Some("192.168.1.5"), None, 0),
            MuxRequestDecision::Mux
        );
        assert_eq!(
            decide(
                "/tok/video.mp4",
                "GET",
                Some("::ffff:192.168.1.5"),
                Some("bytes=0-"),
                0
            ),
            MuxRequestDecision::Mux
        );
        assert_eq!(
            decide("/other/video.mp4", "GET", Some("192.168.1.5"), None, 0),
            MuxRequestDecision::NotFound
        );
        assert_eq!(
            decide("/tok/video.mp4", "POST", Some("192.168.1.5"), None, 0),
            MuxRequestDecision::NotFound
        );
        assert_eq!(
            decide("/tok/video.mp4", "GET", Some("192.168.1.6"), None, 0),
            MuxRequestDecision::NotFound
        );
        assert_eq!(
            decide("/tok/video.mp4", "GET", None, None, 0),
            MuxRequestDecision::NotFound
        );
        assert_eq!(
            decide(
                "/tok/video.mp4",
                "GET",
                Some("192.168.1.5"),
                Some("bytes=10-"),
                0
            ),
            MuxRequestDecision::RangeNotSatisfiable
        );
        assert_eq!(
            decide("/tok/video.mp4", "HEAD", Some("192.168.1.5"), None, 2),
            MuxRequestDecision::Head
        );
        assert_eq!(
            decide("/tok/video.mp4", "GET", Some("192.168.1.5"), None, 2),
            MuxRequestDecision::Busy
        );
        assert_eq!(
            relay_url(1234, "tok"),
            "http://127.0.0.1:1234/tok/video.mp4"
        );
    }

    #[test]
    fn ffmpeg_args_and_remaining() {
        let args = ffmpeg_mux_args("http://v", "http://a", 0.0);
        assert!(!args.iter().any(|a| a == "-ss"));
        assert_eq!(args.iter().filter(|a| *a == "-i").count(), 2);
        assert!(args
            .windows(2)
            .any(|w| w == ["-format_whitelist", MEDIA_DEMUXERS]));
        assert_eq!(args.last().map(String::as_str), Some("pipe:1"));

        let args = ffmpeg_mux_args("http://v", "http://a", 90.0);
        let seeks: Vec<&str> = args
            .windows(2)
            .filter(|w| w[0] == "-ss")
            .map(|w| w[1].as_str())
            .collect();
        assert_eq!(seeks, vec!["90", "90"]);
        let args = ffmpeg_mux_args("http://v", "http://a", 1.5);
        assert!(args.windows(2).any(|w| w == ["-ss", "1.5"]));

        assert_eq!(remaining_seconds(100.0, 30.0), 70.0);
        assert_eq!(remaining_seconds(100.0, 0.0), 100.0);
        assert_eq!(remaining_seconds(100.0, -5.0), 100.0);
    }
}
