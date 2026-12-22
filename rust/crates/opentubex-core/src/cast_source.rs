//! Port of `src/renderer/helpers/player/castSource.js`, including the
//! `getInlineCastManifestType` helper it imports from
//! `src/castManifest.js`.
//!
//! Caller boundary: the caller supplies the player's formats and the
//! current manifest URL/type and hands the chosen source to the Cast
//! receiver; checking that the receiver may fetch it (the main-process
//! `castSourceAvailable`) stays with the caller. Missing JavaScript
//! fields are `None` here.

/// One playable format, with only the fields the selection reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CastFormat<'a> {
    pub url: Option<&'a str>,
    pub mime_type: Option<&'a str>,
    pub height: Option<f64>,
    pub requires_separate_audio: bool,
}

/// A source Cast's Default Media Receiver can play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastSource<'a> {
    pub url: &'a str,
    pub content_type: &'a str,
}

/// Cast's Default Media Receiver accepts progressive MP4, DASH and HLS.
/// Prefers an adaptive manifest, then the tallest complete H.264 MP4.
pub fn select_cast_source<'a>(
    formats: &[CastFormat<'a>],
    manifest_url: Option<&'a str>,
    manifest_type: Option<&'a str>,
) -> Option<CastSource<'a>> {
    // The tallest matching format; ties keep the earlier one, like the
    // original's stable sort of the filtered copy. The caller's slice
    // is never reordered.
    let mut progressive: Option<&CastFormat<'a>> = None;
    for format in formats {
        if format.requires_separate_audio {
            continue;
        }
        let mime_type = format.mime_type.unwrap_or_default();
        if !is_mp4_mime_type(mime_type)
            || !is_http_url(format.url.unwrap_or_default())
            // `includes('codecs=')` is case-sensitive in the original,
            // while the `avc1` test is not.
            || (mime_type.contains("codecs=") && !contains_ascii_case_insensitive(mime_type, "avc1"))
        {
            continue;
        }
        let height = format.height.unwrap_or(0.0);
        let best_height = progressive.and_then(|best| best.height).unwrap_or(0.0);
        if progressive.is_none() || height > best_height {
            progressive = Some(format);
        }
    }

    let inline_type = manifest_url.and_then(get_inline_cast_manifest_type);
    let mut manifest_has_video = true;
    if inline_type == Some("application/dash+xml") {
        // The manifest body follows the first comma; a malformed
        // percent-encoding means it cannot be trusted to hold video.
        let url = manifest_url.unwrap_or_default();
        let body = url
            .split_once(',')
            .map(|(_, body)| body)
            .unwrap_or_default();
        manifest_has_video = percent_decode(body)
            .map(|decoded| manifest_declares_video(&decoded))
            .unwrap_or(false);
    }

    if manifest_has_video {
        if let (Some(url), Some(content_type)) = (manifest_url, manifest_type) {
            if (is_http_url(url) || inline_type == Some(content_type))
                && matches!(
                    content_type,
                    "application/dash+xml"
                        | "application/x-mpegurl"
                        | "application/vnd.apple.mpegurl"
                )
            {
                return Some(CastSource { url, content_type });
            }
        }
    }

    progressive.map(|format| CastSource {
        url: format.url.unwrap_or_default(),
        content_type: "video/mp4",
    })
}

/// Inline Cast manifests use percent-encoded UTF-8, as supplied by
/// playback. Returns the lowercased manifest type of a `data:` URL.
fn get_inline_cast_manifest_type(value: &str) -> Option<&'static str> {
    let rest = strip_ascii_case_insensitive_prefix(value, "data:")?;
    for content_type in [
        "application/dash+xml",
        "application/x-mpegurl",
        "application/vnd.apple.mpegurl",
    ] {
        if let Some(after) = strip_ascii_case_insensitive_prefix(rest, content_type) {
            if after.starts_with(',')
                || strip_ascii_case_insensitive_prefix(after, ";charset=UTF-8")
                    .is_some_and(|tail| tail.starts_with(','))
            {
                return Some(content_type);
            }
        }
    }
    None
}

/// `/^video\/mp4(?:;|$)/i`
fn is_mp4_mime_type(mime_type: &str) -> bool {
    strip_ascii_case_insensitive_prefix(mime_type, "video/mp4")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(';'))
}

/// `/^https?:\/\//i`
fn is_http_url(url: &str) -> bool {
    strip_ascii_case_insensitive_prefix(url, "http://").is_some()
        || strip_ascii_case_insensitive_prefix(url, "https://").is_some()
}

fn strip_ascii_case_insensitive_prefix<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &value[prefix.len()..])
}

fn contains_ascii_case_insensitive(value: &str, needle: &str) -> bool {
    value
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// `\b(?:mimeType=["']video\/|contentType=["']video["'])` case-insensitively.
fn manifest_declares_video(manifest: &str) -> bool {
    let lower = manifest.to_ascii_lowercase();
    for pattern in [
        "mimetype=\"video/",
        "mimetype='video/",
        "contenttype=\"video\"",
        "contenttype='video'",
    ] {
        let mut start = 0;
        while let Some(found) = lower[start..].find(pattern) {
            let index = start + found;
            let boundary = index == 0
                || !matches!(lower.as_bytes()[index - 1], b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_');
            if boundary {
                return true;
            }
            start = index + 1;
        }
    }
    false
}

/// `decodeURIComponent`: percent-decoded UTF-8, with `+` left as-is.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format<'a>(url: &'a str, mime_type: &'a str, height: f64) -> CastFormat<'a> {
        CastFormat {
            url: Some(url),
            mime_type: Some(mime_type),
            height: Some(height),
            requires_separate_audio: false,
        }
    }

    // Parity with tests/unit/cast-source.test.mjs. The assertions there
    // about `castSourceAvailable` cover src/main/chromecast.js, a
    // different module, so only the `selectCastSource` halves are here.
    #[test]
    fn selects_complete_h264_mp4_over_adaptive_or_unsupported() {
        let formats = [
            format(
                "https://media.test/av1",
                "video/mp4; codecs=\"av01, mp4a.40.2\"",
                1080.0,
            ),
            CastFormat {
                requires_separate_audio: true,
                ..format(
                    "https://media.test/video-only",
                    "video/mp4; codecs=\"avc1\"",
                    1080.0,
                )
            },
            format(
                "https://media.test/mp4",
                "video/mp4; codecs=\"avc1, mp4a.40.2\"",
                720.0,
            ),
            format(
                "https://media.test/low",
                "video/mp4; codecs=\"avc1, mp4a.40.2\"",
                360.0,
            ),
        ];
        assert_eq!(
            select_cast_source(&formats, None, None),
            Some(CastSource {
                url: "https://media.test/mp4",
                content_type: "video/mp4",
            })
        );
        assert_eq!(formats[0].height, Some(1080.0), "formats are not reordered");
    }

    #[test]
    fn allows_local_dash_and_remote_hls_but_excludes_others() {
        for (url, content_type) in [
            (
                "data:application/dash+xml;charset=UTF-8,%3CMPD%3E%3CAdaptationSet%20mimeType%3D%22video%2Fmp4%22%2F%3E%3C%2FMPD%3E",
                "application/dash+xml",
            ),
            ("https://media.test/live", "application/x-mpegurl"),
            ("https://media.test/vod.mpd", "application/dash+xml"),
        ] {
            assert_eq!(
                select_cast_source(&[], Some(url), Some(content_type)),
                Some(CastSource { url, content_type })
            );
        }
        for (url, content_type) in [
            ("https://media.test/sabr", "application/x-sabr"),
            ("blob:local-video", "video/mp4"),
            ("file:///video.mp4", "video/mp4"),
            ("data:text/html,hello", "application/dash+xml"),
            (
                "data:application/x-mpegurl;base64,I0VYVE0zVQ==",
                "application/x-mpegurl",
            ),
        ] {
            assert_eq!(select_cast_source(&[], Some(url), Some(content_type)), None);
        }
    }

    #[test]
    fn prefers_adaptive_manifest_over_progressive_fallback() {
        let formats = [format("https://media.test/360", "video/mp4", 360.0)];
        assert_eq!(
            select_cast_source(
                &formats,
                Some("https://media.test/4k.mpd"),
                Some("application/dash+xml")
            ),
            Some(CastSource {
                url: "https://media.test/4k.mpd",
                content_type: "application/dash+xml",
            })
        );
    }

    #[test]
    fn does_not_replace_video_with_audio_only_dash() {
        let formats = [format("https://media.test/video.mp4", "video/mp4", 0.0)];
        // encodeURIComponent('<MPD><AdaptationSet mimeType="audio/mp4"/></MPD>')
        let manifest = "data:application/dash+xml,%3CMPD%3E%3CAdaptationSet%20mimeType%3D%22audio%2Fmp4%22%2F%3E%3C%2FMPD%3E";
        assert_eq!(
            select_cast_source(&formats, Some(manifest), Some("application/dash+xml")),
            Some(CastSource {
                url: "https://media.test/video.mp4",
                content_type: "video/mp4",
            })
        );
    }

    #[test]
    fn selects_inline_hls_with_no_progressive_fallback() {
        for content_type in ["application/x-mpegurl", "application/vnd.apple.mpegurl"] {
            for charset in ["", ";charset=UTF-8"] {
                // encodeURIComponent of the playlist in the JavaScript test.
                let url = format!(
                    "data:{content_type}{charset},%23EXTM3U%0A%23EXT-X-STREAM-INF%3ABANDWIDTH%3D500000%0Ahttps%3A%2F%2Fmedia.test%2Fvideo.m3u8%0A"
                );
                assert_eq!(
                    select_cast_source(&[], Some(&url), Some(content_type)),
                    Some(CastSource {
                        url: &url,
                        content_type,
                    })
                );
                assert_eq!(
                    select_cast_source(&[], Some(&url), Some("application/dash+xml")),
                    None
                );
            }
        }
    }

    // From the source branches: a malformed inline DASH body counts as
    // audio-only, and `contentType="video"` also declares video.
    #[test]
    fn malformed_inline_dash_and_content_type_video() {
        let malformed = "data:application/dash+xml,%E0%A4%A";
        assert_eq!(
            select_cast_source(&[], Some(malformed), Some("application/dash+xml")),
            None
        );
        let content_type =
            "data:application/dash+xml,%3CAdaptationSet%20contentType%3D%22video%22%2F%3E";
        assert_eq!(
            select_cast_source(&[], Some(content_type), Some("application/dash+xml")),
            Some(CastSource {
                url: content_type,
                content_type: "application/dash+xml",
            })
        );
    }
}
