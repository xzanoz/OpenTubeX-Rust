//! Port of `src/renderer/helpers/player/dlnaSource.js`.
//! The unit tests below mirror `tests/unit/dlna-source.test.mjs`.

/// One candidate format. A `None` field stands in for a missing JavaScript
/// property; `requires_separate_audio` is `false` when unset, as in
/// JavaScript.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DlnaFormat<'a> {
    pub url: Option<&'a str>,
    pub mime_type: Option<&'a str>,
    pub height: Option<f64>,
    pub requires_separate_audio: bool,
    pub protocol: Option<&'a str>,
    pub ext: Option<&'a str>,
    pub acodec: Option<&'a str>,
    pub vcodec: Option<&'a str>,
    pub fps: Option<f64>,
    pub bitrate: Option<f64>,
    pub format_id: Option<&'a str>,
}

/// The separate video and audio tracks `select_dlna_tracks` picks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DlnaTracks<'a> {
    pub url: Option<&'a str>,
    pub audio_url: Option<&'a str>,
    pub height: Option<f64>,
}

/// iOS keeps registered yt-dlp media requests behind its native scheme.
pub fn is_dlna_source_url(url: Option<&str>) -> bool {
    let url = url.unwrap_or("");
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return true;
    }
    // /^capacitor:\/\/localhost\/_opentubex_media\/[a-zA-Z0-9-]+$/
    url.strip_prefix("capacitor://localhost/_opentubex_media/")
        .is_some_and(|id| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// Whether `value` starts with `prefix`, ignoring ASCII case.
fn starts_with_ignore_case(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len() && value[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// The first format with the greatest key, as JavaScript's stable descending
/// sort keeps the earliest of equals first. A missing key counts as 0.
fn best_by<T: Copy>(formats: impl Iterator<Item = T>, key: impl Fn(T) -> (f64, f64)) -> Option<T> {
    let mut best: Option<T> = None;
    for format in formats {
        if best.is_none_or(|current| key(format) > key(current)) {
            best = Some(format);
        }
    }
    best
}

/// DLNA renderers need one URL with both video and audio. OpenTubeX's adaptive
/// sources often split those tracks, so use a complete MP4 format instead.
pub fn select_dlna_source<'a>(formats: &'a [DlnaFormat<'a>]) -> Option<&'a DlnaFormat<'a>> {
    best_by(
        formats.iter().filter(|format| {
            !format.requires_separate_audio
                // /^video\/mp4(?:;|$)/i
                && format.mime_type.is_some_and(|mime_type| {
                    starts_with_ignore_case(mime_type, "video/mp4")
                        && matches!(mime_type.as_bytes().get(9), None | Some(b';'))
                })
                && is_dlna_source_url(format.url)
        }),
        |format| (format.height.unwrap_or(0.0), 0.0),
    )
}

/// Select broadly supported H.264 + AAC tracks without recompressing either.
pub fn select_dlna_tracks<'a>(formats: &[DlnaFormat<'a>]) -> Option<DlnaTracks<'a>> {
    let direct = |format: &&DlnaFormat<'a>| {
        matches!(format.protocol, Some("http" | "https")) && is_dlna_source_url(format.url)
    };
    let video = best_by(
        formats.iter().filter(|format| {
            direct(format)
                && format.ext == Some("mp4")
                && format.acodec == Some("none")
                // /^(?:avc1|h264)/i
                && format.vcodec.is_some_and(|vcodec| {
                    starts_with_ignore_case(vcodec, "avc1")
                        || starts_with_ignore_case(vcodec, "h264")
                })
        }),
        |format| (format.height.unwrap_or(0.0), format.fps.unwrap_or(0.0)),
    );
    let audio = best_by(
        formats.iter().filter(|format| {
            direct(format)
                && format.vcodec == Some("none")
                && format.ext == Some("m4a")
                // /^(?:mp4a\.40\.2|aac)$/i
                && format.acodec.is_some_and(|acodec| {
                    acodec.eq_ignore_ascii_case("mp4a.40.2")
                        || acodec.eq_ignore_ascii_case("aac")
                })
        }),
        // Non-DRC first, then the highest bitrate.
        |format| {
            (
                if format.format_id.is_some_and(|id| id.ends_with("-drc")) {
                    0.0
                } else {
                    1.0
                },
                format.bitrate.unwrap_or(0.0),
            )
        },
    );
    match (video, audio) {
        (Some(video), Some(audio)) => Some(DlnaTracks {
            url: video.url,
            audio_url: audio.url,
            height: video.height,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/dlna-source.test.mjs.
    #[test]
    fn selects_the_best_complete_mp4_stream_for_dlna_playback() {
        let formats = [
            DlnaFormat {
                url: Some("https://example.test/video-only"),
                mime_type: Some("video/mp4"),
                height: Some(1080.0),
                requires_separate_audio: true,
                ..Default::default()
            },
            DlnaFormat {
                url: Some("https://example.test/webm"),
                mime_type: Some("video/webm"),
                height: Some(720.0),
                ..Default::default()
            },
            DlnaFormat {
                url: Some("https://example.test/low"),
                mime_type: Some("video/mp4"),
                height: Some(360.0),
                ..Default::default()
            },
            DlnaFormat {
                url: Some("https://example.test/high"),
                mime_type: Some("video/mp4; codecs=\"avc1.42001E, mp4a.40.2\""),
                height: Some(480.0),
                ..Default::default()
            },
        ];
        assert_eq!(select_dlna_source(&formats), Some(&formats[3]));
        assert_eq!(
            select_dlna_source(&[DlnaFormat {
                url: Some("https://example.test/video"),
                mime_type: Some("video/mp4"),
                requires_separate_audio: true,
                ..Default::default()
            }]),
            None
        );
    }

    #[test]
    fn selects_ios_registered_progressive_mp4_urls_and_rejects_unrelated_native_assets() {
        let registered = DlnaFormat {
            url: Some(
                "capacitor://localhost/_opentubex_media/5CD72AC0-BA1B-402B-9BA3-81455F753D8A",
            ),
            mime_type: Some("video/mp4"),
            height: Some(480.0),
            ..Default::default()
        };
        let formats = [
            DlnaFormat {
                url: Some("capacitor://localhost/private.mp4"),
                mime_type: Some("video/mp4"),
                height: Some(1080.0),
                ..Default::default()
            },
            registered,
        ];
        assert_eq!(select_dlna_source(&formats), Some(&registered));
        assert_eq!(
            select_dlna_source(&[DlnaFormat {
                requires_separate_audio: true,
                ..registered
            }]),
            None
        );
    }

    #[test]
    fn selects_high_resolution_h264_and_original_aac_over_webm_av1_he_aac_and_drc() {
        let video = DlnaFormat {
            url: Some("https://media.test/1080"),
            protocol: Some("https"),
            ext: Some("mp4"),
            acodec: Some("none"),
            vcodec: Some("avc1.64002a"),
            height: Some(1080.0),
            fps: Some(60.0),
            ..Default::default()
        };
        let audio = DlnaFormat {
            url: Some("https://media.test/audio"),
            protocol: Some("https"),
            ext: Some("m4a"),
            vcodec: Some("none"),
            acodec: Some("mp4a.40.2"),
            bitrate: Some(128000.0),
            format_id: Some("140"),
            ..Default::default()
        };
        let formats = [
            DlnaFormat {
                height: Some(2160.0),
                vcodec: Some("av01.0.08M.08"),
                ..video
            },
            DlnaFormat {
                height: Some(1440.0),
                ext: Some("webm"),
                vcodec: Some("vp9"),
                ..video
            },
            DlnaFormat {
                url: Some("https://media.test/720"),
                height: Some(720.0),
                ..video
            },
            video,
            DlnaFormat {
                url: Some("https://media.test/drc"),
                format_id: Some("140-drc"),
                bitrate: Some(192000.0),
                ..audio
            },
            DlnaFormat {
                acodec: Some("mp4a.40.5"),
                ..audio
            },
            audio,
        ];
        assert_eq!(
            select_dlna_tracks(&formats),
            Some(DlnaTracks {
                url: video.url,
                audio_url: audio.url,
                height: Some(1080.0),
            })
        );
        assert_eq!(select_dlna_tracks(&[video]), None);
        assert_eq!(
            select_dlna_tracks(&[
                DlnaFormat {
                    protocol: Some("m3u8_native"),
                    ..video
                },
                audio
            ]),
            None
        );
    }
}
