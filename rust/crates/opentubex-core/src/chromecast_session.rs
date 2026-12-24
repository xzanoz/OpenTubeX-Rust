//! Port of the pure logic of `src/chromecastSession.js`.
//!
//! Caller boundary: the session itself (discovery, sender/media sockets,
//! heartbeat timers, power-save blocker) is async I/O and stays with the
//! caller. Ported here are the parts that decide without I/O: whether a cast
//! source may be used, validation of a start request and its captions, the
//! media state derived from a receiver status, and the control payloads.
//! `getInlineCastManifestType` from `src/castManifest.js` and
//! `MAX_CAST_SUBTITLE_BYTES` from `src/castManifestRewrite.js` are inlined.
//! `None` mirrors a missing/`null` JS field; lengths count UTF-16 code units
//! where the original compares JS string `length`.

pub const CAST_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
pub const CAST_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
pub const CAST_MEDIA: &str = "urn:x-cast:com.google.cast.media";
pub const CAST_HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";

/// Default Media Receiver, independent of YouTube.
pub const RECEIVER_APP: &str = "CC1AD845";

const MAX_CAST_SUBTITLE_BYTES: usize = 8 * 1024 * 1024;
const CONTENT_TYPES: [&str; 4] = [
    "video/mp4",
    "application/dash+xml",
    "application/x-mpegurl",
    "application/vnd.apple.mpegurl",
];

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Inlined from `src/castManifest.js`.
pub fn get_inline_cast_manifest_type(value: &str) -> Option<String> {
    let rest = value.get(..5)?;
    if !rest.eq_ignore_ascii_case("data:") {
        return None;
    }
    let after = &value[5..];
    for mime in [
        "application/dash+xml",
        "application/x-mpegurl",
        "application/vnd.apple.mpegurl",
    ] {
        if after.len() >= mime.len() && after[..mime.len()].eq_ignore_ascii_case(mime) {
            let tail = &after[mime.len()..];
            if tail.starts_with(',')
                || (tail.len() >= 14
                    && tail[..14].eq_ignore_ascii_case(";charset=UTF-8")
                    && tail[14..].starts_with(','))
            {
                return Some(mime.to_string());
            }
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct CastSource {
    pub content_type: String,
    pub url: Option<String>,
}

pub fn cast_source_available(source: Option<&CastSource>) -> bool {
    let Some(source) = source else { return false };
    if !CONTENT_TYPES.contains(&source.content_type.as_str()) {
        return false;
    }
    let Some(url) = &source.url else { return false };
    if utf16_len(url) > 6_000_000 {
        return false;
    }
    if let Some(inline_type) = get_inline_cast_manifest_type(url) {
        return source.content_type == inline_type;
    }
    is_http_url_without_credentials(url)
}

fn is_http_url_without_credentials(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.contains('@') && !url.chars().any(char::is_whitespace)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CastCaption {
    pub url: Option<String>,
    pub label: Option<String>,
    pub language: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CastStartRequest {
    pub device_id: Option<String>,
    pub source: Option<CastSource>,
    pub title: Option<String>,
    pub start_seconds: f64,
    pub paused: Option<bool>,
    pub playback_rate: f64,
    pub captions: Option<Vec<CastCaption>>,
    pub caption_index: Option<f64>,
    pub is_live: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastStartError {
    InvalidRequest,
    InvalidSubtitles,
}

impl CastStartError {
    pub fn message(self) -> &'static str {
        match self {
            CastStartError::InvalidRequest => "Invalid Cast device or media",
            CastStartError::InvalidSubtitles => "Invalid Cast subtitles",
        }
    }

    pub fn error_code(self) -> &'static str {
        match self {
            CastStartError::InvalidRequest => "CAST_INVALID_REQUEST",
            CastStartError::InvalidSubtitles => "CAST_INVALID_SUBTITLES",
        }
    }
}

/// The validation `start` performs before touching the network.
/// `device_known` is whether discovery returned the requested device.
pub fn validate_cast_start(
    device_known: bool,
    payload: &CastStartRequest,
) -> Result<(), CastStartError> {
    if !device_known
        || !cast_source_available(payload.source.as_ref())
        || payload.title.as_deref().is_none_or(|t| utf16_len(t) > 500)
        || !payload.start_seconds.is_finite()
        || payload.start_seconds < 0.0
        || payload.paused.is_none()
        || !payload.playback_rate.is_finite()
        || payload.playback_rate <= 0.0
    {
        return Err(CastStartError::InvalidRequest);
    }
    let captions: &[CastCaption] = payload.captions.as_deref().unwrap_or(&[]);
    if captions.len() > 100 || captions.iter().any(|caption| !caption_valid(caption)) {
        return Err(CastStartError::InvalidSubtitles);
    }
    Ok(())
}

fn caption_valid(caption: &CastCaption) -> bool {
    let Some(url) = &caption.url else {
        return false;
    };
    let url_ok = (has_http_prefix(url) && utf16_len(url) <= 16_000)
        || (url
            .get(..28)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:text/vtt;charset=utf-8,"))
            && utf16_len(url) <= MAX_CAST_SUBTITLE_BYTES * 3 + 64);
    url_ok
        && caption
            .label
            .as_deref()
            .is_some_and(|l| utf16_len(l) <= 256)
        && caption
            .language
            .as_deref()
            .is_some_and(|l| utf16_len(l) <= 32)
}

fn has_http_prefix(url: &str) -> bool {
    url.get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || url
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

/// The caption track IDs a LOAD request activates: the chosen caption's
/// 1-based track, or none.
pub fn active_caption_track_ids(caption_index: Option<f64>, track_count: usize) -> Vec<usize> {
    match caption_index {
        Some(index) if index.fract() == 0.0 && index >= 0.0 && (index as usize) < track_count => {
            vec![index as usize + 1]
        }
        _ => Vec::new(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReceiverStatus {
    pub player_state: Option<String>,
    pub extended_player_state: Option<String>,
    pub idle_reason: Option<String>,
    pub current_time: Option<f64>,
    pub media_duration: Option<f64>,
    pub volume_level: Option<f64>,
    pub volume_muted: Option<bool>,
    pub active_track_ids: Option<Vec<i64>>,
}

// Google TV receivers answer LOAD while the media still loads, as IDLE with
// an extended LOADING state.
pub fn is_loading(status: &ReceiverStatus) -> bool {
    status.player_state.as_deref() == Some("IDLE")
        && status.extended_player_state.as_deref() == Some("LOADING")
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaState {
    pub connected: bool,
    pub current_time: f64,
    pub duration: f64,
    pub paused: bool,
    pub buffering: bool,
    pub ended: bool,
    pub volume: f64,
    pub muted: bool,
    pub active_track_ids: Vec<i64>,
}

pub fn media_state(status: &ReceiverStatus) -> MediaState {
    let player_state = status.player_state.as_deref();
    MediaState {
        connected: true,
        // Receiver numbers are untrusted: the UI contract is times >= 0
        // (duration 0 = unknown/live) and volume within 0..=1.
        current_time: status
            .current_time
            .filter(|t| t.is_finite() && *t >= 0.0)
            .unwrap_or(0.0),
        duration: status
            .media_duration
            .filter(|t| t.is_finite() && *t >= 0.0)
            .unwrap_or(0.0),
        paused: player_state == Some("PAUSED")
            || (player_state == Some("IDLE") && !is_loading(status)),
        buffering: player_state == Some("BUFFERING") || is_loading(status),
        ended: player_state == Some("IDLE") && status.idle_reason.as_deref() == Some("FINISHED"),
        volume: status
            .volume_level
            .filter(|v| v.is_finite())
            .map_or(1.0, |v| v.clamp(0.0, 1.0)),
        muted: status.volume_muted.unwrap_or(false),
        active_track_ids: status.active_track_ids.clone().unwrap_or_default(),
    }
}

/// Whether the power-save blocker should be held for this status.
pub fn should_block_power_save(status: &ReceiverStatus) -> bool {
    matches!(
        status.player_state.as_deref(),
        Some("PLAYING" | "BUFFERING")
    )
}

/// Whether a status reply means the session is over: IDLE for a reason other
/// than finishing, and not merely loading.
pub fn status_means_disconnected(status: &ReceiverStatus) -> bool {
    status.player_state.as_deref() == Some("IDLE")
        && status.idle_reason.as_deref() != Some("FINISHED")
        && !is_loading(status)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CastControlValue {
    Number(f64),
    Bool(bool),
    None,
}

/// A control message: the namespace to send on and its payload fields, in the
/// original's order. Values are rendered by the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum CastControl {
    Media {
        message_type: &'static str,
        media_session_id: i64,
        current_time: Option<f64>,
        resume_state: Option<&'static str>,
        active_track_ids: Option<Vec<i64>>,
    },
    ReceiverVolume {
        level: Option<f64>,
        muted: Option<bool>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastControlError {
    InvalidRequest,
    InvalidSubtitles,
}

impl CastControlError {
    pub fn message(self) -> &'static str {
        match self {
            CastControlError::InvalidRequest => "Invalid Cast control",
            CastControlError::InvalidSubtitles => "Invalid Cast subtitle track",
        }
    }

    pub fn error_code(self) -> &'static str {
        match self {
            CastControlError::InvalidRequest => "CAST_INVALID_REQUEST",
            CastControlError::InvalidSubtitles => "CAST_INVALID_SUBTITLES",
        }
    }
}

/// The payload `control` builds for an action, or its validation error. The
/// original's per-action messages are in [`cast_control_error_message`].
pub fn cast_control_payload(
    action: &str,
    value: CastControlValue,
    media_session_id: i64,
    player_state: Option<&str>,
    track_count: usize,
) -> Result<CastControl, CastControlError> {
    let media = |message_type| CastControl::Media {
        message_type,
        media_session_id,
        current_time: None,
        resume_state: None,
        active_track_ids: None,
    };
    match action {
        "play" => Ok(media("PLAY")),
        "pause" => Ok(media("PAUSE")),
        "seek" => match value {
            CastControlValue::Number(seconds) if seconds.is_finite() && seconds >= 0.0 => {
                Ok(CastControl::Media {
                    message_type: "SEEK",
                    media_session_id,
                    current_time: Some(seconds),
                    resume_state: Some(if player_state == Some("PAUSED") {
                        "PLAYBACK_PAUSE"
                    } else {
                        "PLAYBACK_START"
                    }),
                    active_track_ids: None,
                })
            }
            _ => Err(CastControlError::InvalidRequest),
        },
        "volume" => match value {
            CastControlValue::Number(level)
                if level.is_finite() && (0.0..=1.0).contains(&level) =>
            {
                Ok(CastControl::ReceiverVolume {
                    level: Some(level),
                    muted: None,
                })
            }
            _ => Err(CastControlError::InvalidRequest),
        },
        "mute" => match value {
            CastControlValue::Bool(muted) => Ok(CastControl::ReceiverVolume {
                level: None,
                muted: Some(muted),
            }),
            _ => Err(CastControlError::InvalidRequest),
        },
        "caption" => match value {
            CastControlValue::Number(track)
                if track.fract() == 0.0 && track >= 0.0 && track <= track_count as f64 =>
            {
                Ok(CastControl::Media {
                    message_type: "EDIT_TRACKS_INFO",
                    media_session_id,
                    current_time: None,
                    resume_state: None,
                    active_track_ids: Some(if track == 0.0 {
                        Vec::new()
                    } else {
                        vec![track as i64]
                    }),
                })
            }
            _ => Err(CastControlError::InvalidSubtitles),
        },
        _ => Err(CastControlError::InvalidRequest),
    }
}

/// The original's error message for a rejected control action.
pub fn cast_control_error_message(action: &str) -> &'static str {
    match action {
        "seek" => "Invalid Cast seek position",
        "volume" => "Invalid Cast volume",
        "mute" => "Invalid Cast mute state",
        "caption" => "Invalid Cast subtitle track",
        _ => "Unsupported Cast control",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(content_type: &str, url: &str) -> CastSource {
        CastSource {
            content_type: content_type.into(),
            url: Some(url.into()),
        }
    }

    #[test]
    fn source_availability() {
        assert!(cast_source_available(Some(&source(
            "video/mp4",
            "https://example.com/v.mp4"
        ))));
        assert!(!cast_source_available(Some(&source(
            "video/webm",
            "https://example.com/v.webm"
        ))));
        assert!(!cast_source_available(Some(&source(
            "video/mp4",
            "file:///etc/passwd"
        ))));
        assert!(!cast_source_available(Some(&source(
            "video/mp4",
            "https://user:pass@example.com/v.mp4"
        ))));
        assert!(!cast_source_available(None));
        // Inline manifests must match their declared type.
        assert!(cast_source_available(Some(&source(
            "application/dash+xml",
            "data:application/dash+xml;charset=UTF-8,%3CMPD%2F%3E"
        ))));
        assert!(!cast_source_available(Some(&source(
            "video/mp4",
            "data:application/dash+xml,%3CMPD%2F%3E"
        ))));
    }

    fn valid_request() -> CastStartRequest {
        CastStartRequest {
            device_id: Some("tv".into()),
            source: Some(source("video/mp4", "https://example.com/v.mp4")),
            title: Some("Title".into()),
            start_seconds: 0.0,
            paused: Some(false),
            playback_rate: 1.0,
            captions: None,
            caption_index: None,
            is_live: false,
        }
    }

    #[test]
    fn start_validation() {
        assert!(validate_cast_start(true, &valid_request()).is_ok());
        assert_eq!(
            validate_cast_start(false, &valid_request()),
            Err(CastStartError::InvalidRequest)
        );
        let mut bad = valid_request();
        bad.playback_rate = 0.0;
        assert_eq!(
            validate_cast_start(true, &bad),
            Err(CastStartError::InvalidRequest)
        );
        let mut bad = valid_request();
        bad.title = Some("x".repeat(501));
        assert_eq!(
            validate_cast_start(true, &bad),
            Err(CastStartError::InvalidRequest)
        );
        let mut bad = valid_request();
        bad.captions = Some(vec![CastCaption {
            url: Some("ftp://example.com/c.vtt".into()),
            label: Some("English".into()),
            language: Some("en".into()),
        }]);
        assert_eq!(
            validate_cast_start(true, &bad),
            Err(CastStartError::InvalidSubtitles)
        );
        let mut inline = valid_request();
        inline.captions = Some(vec![CastCaption {
            url: Some("data:text/vtt;charset=utf-8,WEBVTT".into()),
            label: Some("English".into()),
            language: Some("en".into()),
        }]);
        assert!(validate_cast_start(true, &inline).is_ok());
    }

    #[test]
    fn caption_track_selection() {
        assert_eq!(active_caption_track_ids(Some(0.0), 2), vec![1]);
        assert_eq!(active_caption_track_ids(Some(2.0), 2), Vec::<usize>::new());
        assert_eq!(active_caption_track_ids(Some(0.5), 2), Vec::<usize>::new());
        assert_eq!(active_caption_track_ids(None, 2), Vec::<usize>::new());
    }

    #[test]
    fn media_state_derivation() {
        let loading = ReceiverStatus {
            player_state: Some("IDLE".into()),
            extended_player_state: Some("LOADING".into()),
            ..Default::default()
        };
        let state = media_state(&loading);
        assert!(state.buffering && !state.paused && !state.ended);
        assert_eq!(state.volume, 1.0);
        assert!(!status_means_disconnected(&loading));

        let finished = ReceiverStatus {
            player_state: Some("IDLE".into()),
            idle_reason: Some("FINISHED".into()),
            current_time: Some(f64::NAN),
            ..Default::default()
        };
        let state = media_state(&finished);
        assert!(state.ended && state.paused);
        assert_eq!(state.current_time, 0.0);
        assert!(!status_means_disconnected(&finished));

        let interrupted = ReceiverStatus {
            player_state: Some("IDLE".into()),
            idle_reason: Some("INTERRUPTED".into()),
            ..Default::default()
        };
        assert!(status_means_disconnected(&interrupted));
        assert!(should_block_power_save(&ReceiverStatus {
            player_state: Some("PLAYING".into()),
            ..Default::default()
        }));
        assert!(!should_block_power_save(&interrupted));
    }

    #[test]
    fn media_state_sanitizes_receiver_numbers() {
        // Parity with the control side: what `volume`/`seek` reject as input
        // must not reach the UI as state either.
        let state = media_state(&ReceiverStatus {
            player_state: Some("PLAYING".into()),
            current_time: Some(-5.0),
            media_duration: Some(-1.0),
            volume_level: Some(1.5),
            ..Default::default()
        });
        assert_eq!(state.current_time, 0.0);
        assert_eq!(state.duration, 0.0);
        assert_eq!(state.volume, 1.0);

        let state = media_state(&ReceiverStatus {
            current_time: Some(f64::INFINITY),
            media_duration: Some(f64::NAN),
            volume_level: Some(-0.25),
            ..Default::default()
        });
        assert_eq!(state.current_time, 0.0);
        assert_eq!(state.duration, 0.0);
        assert_eq!(state.volume, 0.0);

        // Non-finite volume falls back to the missing-volume default;
        // zero duration stays zero (unknown/live), valid values pass raw.
        let state = media_state(&ReceiverStatus {
            current_time: Some(12.5),
            media_duration: Some(0.0),
            volume_level: Some(f64::NAN),
            ..Default::default()
        });
        assert_eq!(state.current_time, 12.5);
        assert_eq!(state.duration, 0.0);
        assert_eq!(state.volume, 1.0);
        assert_eq!(
            media_state(&ReceiverStatus {
                volume_level: Some(f64::INFINITY),
                ..Default::default()
            })
            .volume,
            1.0
        );

        for bad in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
            assert_eq!(
                cast_control_payload("volume", CastControlValue::Number(bad), 7, None, 0),
                Err(CastControlError::InvalidRequest)
            );
        }
        for bad in [f64::NAN, f64::INFINITY] {
            assert_eq!(
                cast_control_payload("seek", CastControlValue::Number(bad), 7, None, 0),
                Err(CastControlError::InvalidRequest)
            );
            assert_eq!(
                cast_control_payload("caption", CastControlValue::Number(bad), 7, None, 2),
                Err(CastControlError::InvalidSubtitles)
            );
        }
    }

    #[test]
    fn control_payloads() {
        assert!(matches!(
            cast_control_payload("play", CastControlValue::None, 7, None, 0),
            Ok(CastControl::Media {
                message_type: "PLAY",
                media_session_id: 7,
                ..
            })
        ));
        let seek =
            cast_control_payload("seek", CastControlValue::Number(30.0), 7, Some("PAUSED"), 0)
                .unwrap();
        assert!(matches!(
            seek,
            CastControl::Media {
                resume_state: Some("PLAYBACK_PAUSE"),
                ..
            }
        ));
        assert_eq!(
            cast_control_payload("seek", CastControlValue::Number(-1.0), 7, None, 0),
            Err(CastControlError::InvalidRequest)
        );
        assert_eq!(
            cast_control_payload("volume", CastControlValue::Number(1.5), 7, None, 0),
            Err(CastControlError::InvalidRequest)
        );
        assert!(matches!(
            cast_control_payload("mute", CastControlValue::Bool(true), 7, None, 0),
            Ok(CastControl::ReceiverVolume {
                muted: Some(true),
                ..
            })
        ));
        let caption =
            cast_control_payload("caption", CastControlValue::Number(0.0), 7, None, 2).unwrap();
        assert!(matches!(
            caption,
            CastControl::Media { active_track_ids: Some(ref ids), .. } if ids.is_empty()
        ));
        assert_eq!(
            cast_control_payload("caption", CastControlValue::Number(3.0), 7, None, 2),
            Err(CastControlError::InvalidSubtitles)
        );
        assert_eq!(
            cast_control_payload("bogus", CastControlValue::None, 7, None, 0),
            Err(CastControlError::InvalidRequest)
        );
        assert_eq!(
            cast_control_error_message("bogus"),
            "Unsupported Cast control"
        );
    }
}
