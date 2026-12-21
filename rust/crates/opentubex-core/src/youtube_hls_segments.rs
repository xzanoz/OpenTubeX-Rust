//! Port of `src/renderer/helpers/player/youtubeHlsSegments.js`.
//!
//! The JavaScript matches `/(\/videoplayback\/\S*)\/file\/seg\.ts(?=$|[?#])/gm`
//! and replaces with `$1/file/seg.mp4`, which only ever rewrites the `.ts`
//! of the last qualifying segment in each non-whitespace run. That is
//! reproduced directly here instead of pulling in a regex crate.

const SEGMENT: &str = "/file/seg.ts";

/// Byte offsets of the `.ts` to rename, in playlist order.
fn segment_extensions(playlist: &str) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut search_from = 0;
    while let Some(found) = playlist[search_from..].find("/videoplayback/") {
        let start = search_from + found;
        // \S* cannot cross whitespace, so the match stays in this run.
        let run_end = playlist[start..]
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map_or(playlist.len(), |(i, _)| start + i);
        // Greedy \S*: the last /file/seg.ts in the run whose next character
        // is end-of-line, end-of-string, '?' or '#'.
        let candidate = playlist[start..run_end]
            .match_indices(SEGMENT)
            .map(|(i, _)| start + i)
            .filter(|&at| {
                let after = at + SEGMENT.len();
                after == playlist.len()
                    || matches!(
                        playlist[after..].chars().next(),
                        Some('?' | '#' | '\n' | '\r')
                    )
            })
            .last();
        match candidate {
            Some(at) => {
                offsets.push(at + SEGMENT.len() - ".ts".len());
                search_from = at + SEGMENT.len();
            }
            None => search_from = start + "/videoplayback/".len(),
        }
    }
    offsets
}

/// YouTube names every HLS segment `/file/seg.ts`, including the fragmented
/// MP4 segments of its VP9 renditions. Shaka takes the container from that
/// extension and creates an MPEG-TS SourceBuffer for VP9, which Chromium
/// rejects (3015). An `EXT-X-MAP` init segment marks fragmented MP4, so name
/// those segments `.mp4`. Returns the renamed playlist, or `None` when
/// nothing changed.
pub fn rename_youtube_fmp4_hls_segments(playlist: &str) -> Option<String> {
    if !playlist.contains("#EXT-X-MAP:") {
        return None;
    }
    let offsets = segment_extensions(playlist);
    if offsets.is_empty() {
        return None;
    }
    let mut renamed = String::with_capacity(playlist.len() + offsets.len());
    let mut copied = 0;
    for offset in offsets {
        renamed.push_str(&playlist[copied..offset]);
        renamed.push_str(".mp4");
        copied = offset + ".ts".len();
    }
    renamed.push_str(&playlist[copied..]);
    Some(renamed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://rr1---sn-example.googlevideo.com/videoplayback/id/0123456789abcdef/itag/606/playlist/index.m3u8";

    // Mirrors tests/unit/youtube-hls-segments.test.mjs.
    #[test]
    fn youtube_fmp4_segments_are_named_mp4_so_shaka_does_not_treat_vp9_as_mpeg_ts() {
        let playlist = [
            "#EXTM3U".to_string(),
            format!("#EXT-X-MAP:URI=\"{BASE}/govp/slices%3D0-1000/gosq/0?is=1&file=seg.ts\""),
            "#EXTINF:5.333,".to_string(),
            format!("{BASE}/govp/slices%3D0-1000/gosq/0/file/seg.ts"),
            "#EXTINF:4.458,".to_string(),
            format!("{BASE}/govp/slices%3D0-218,1001-2000/gosq/1/file/seg.ts"),
            "#EXT-X-ENDLIST".to_string(),
        ]
        .join("\n");

        assert_eq!(
            rename_youtube_fmp4_hls_segments(&playlist),
            Some(
                playlist
                    .replace("gosq/0/file/seg.ts", "gosq/0/file/seg.mp4")
                    .replace("gosq/1/file/seg.ts", "gosq/1/file/seg.mp4")
            )
        );
    }

    #[test]
    fn youtube_mpeg_ts_segments_keep_their_name() {
        let playlist = format!("#EXTM3U\n#EXTINF:5.333333,\n{BASE}/file/seg.ts\n#EXT-X-ENDLIST\n");
        assert_eq!(rename_youtube_fmp4_hls_segments(&playlist), None);
    }

    #[test]
    fn other_servers_fmp4_segments_keep_their_name() {
        let playlist = "#EXTM3U\n#EXT-X-MAP:URI=\"https://cdn.example.test/init.mp4\"\n#EXTINF:6,\nhttps://cdn.example.test/stream/file/seg.ts\n#EXT-X-ENDLIST\n";
        assert_eq!(rename_youtube_fmp4_hls_segments(playlist), None);
    }
}
