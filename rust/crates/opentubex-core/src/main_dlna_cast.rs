//! Pure decision parts of `src/main/dlnaCast.js`.
//!
//! Caller boundary: UDP sockets, fetch, random token generation, the media
//! servers, and the DLNA protocol bodies stay with the caller. It reports
//! parsed URL parts and whether the device address is an IP literal
//! (`isIP` from `node:net`); title length is the JS string length.

pub const SSDP_ADDRESS: &str = "239.255.255.250";
pub const SSDP_PORT: u16 = 1900;
pub const DISCOVERY_TIME_MS: u64 = 2500;
pub const MAX_RESPONSE_BYTES: usize = 256_000;
pub const DEVICE_FETCH_TIMEOUT_MS: u64 = 3000;
pub const AV_TRANSPORT_TIMEOUT_MS: u64 = 5000;
pub const MAX_TITLE_LENGTH: usize = 500;
pub const MEDIA_TOKEN_BYTES: usize = 24;
pub const CAST_ID_BYTES: usize = 16;
pub const AV_TRANSPORT_CONTENT_TYPE: &str = "text/xml; charset=\"utf-8\"";

pub fn ssdp_search_request() -> String {
    [
        "M-SEARCH * HTTP/1.1",
        &format!("HOST: {SSDP_ADDRESS}:{SSDP_PORT}"),
        "MAN: \"ssdp:discover\"",
        "MX: 2",
        "ST: urn:schemas-upnp-org:device:MediaRenderer:1",
        "",
        "",
    ]
    .join("\r\n")
}

pub fn soap_action_header(service_type: &str, action: &str) -> String {
    format!("\"{service_type}#{action}\"")
}

pub fn av_transport_http_error(action: &str, status: u16) -> String {
    format!("{action} failed with HTTP {status}")
}

/// Only `GetPositionInfo` reads its response body; other actions cancel it.
pub fn reads_response_body(action: &str) -> bool {
    action == "GetPositionInfo"
}

pub const RESPONSE_TOO_LARGE_ERROR: &str = "DLNA response is too large";

/// Validation order in `startDlnaCast`, before the busy check.
/// `media_url_parsed` is false when `new URL(payload.mediaUrl)` threw.
#[allow(clippy::too_many_arguments)]
pub fn start_validation_error(
    media_url_parsed: bool,
    device_found: bool,
    media_protocol: &str,
    media_has_username: bool,
    media_has_password: bool,
    device_address_is_ip: bool,
    title_length: Option<usize>,
) -> Option<&'static str> {
    if !media_url_parsed {
        return Some("Invalid media URL");
    }
    if !device_found
        || !matches!(media_protocol, "http:" | "https:")
        || media_has_username
        || media_has_password
        || !device_address_is_ip
    {
        return Some("Device or media URL is unavailable");
    }
    match title_length {
        Some(length) if length <= MAX_TITLE_LENGTH => None,
        _ => Some("Invalid video title"),
    }
}

/// Audio validation, only when `payload.audioUrl !== undefined`.
pub fn audio_validation_error(
    audio_url_parsed: bool,
    audio_protocol: &str,
    audio_has_username: bool,
    audio_has_password: bool,
    ffmpeg_path_is_string: bool,
) -> Option<&'static str> {
    if !audio_url_parsed {
        return Some("Invalid audio source");
    }
    if !matches!(audio_protocol, "http:" | "https:")
        || audio_has_username
        || audio_has_password
        || !ffmpeg_path_is_string
    {
        return Some("Invalid audio source or FFmpeg is unavailable");
    }
    None
}

/// A cast started before the old one's Stop arrives would be stopped by it,
/// so starting, active, and stopping all block a new cast.
pub fn cast_busy(active: bool, starting: bool, stopping: bool) -> bool {
    active || starting || stopping
}

pub const CAST_BUSY_ERROR: &str = "Another window is already casting";

/// Muxed-server start offset: non-finite becomes 0, negatives clamp to 0.
pub fn normalized_start_seconds(start_seconds: Option<f64>) -> f64 {
    match start_seconds {
        Some(value) if value.is_finite() => value.max(0.0),
        _ => 0.0,
    }
}

/// Muxed-server duration: non-finite becomes 0, the value is otherwise kept.
pub fn normalized_duration_seconds(duration_seconds: Option<f64>) -> f64 {
    match duration_seconds {
        Some(value) if value.is_finite() => value,
        _ => 0.0,
    }
}

pub fn media_address(local_address: &str, port: u16, token: &str) -> String {
    format!("http://{local_address}:{port}/{token}/video.mp4")
}

/// Without audio the renderer is seeked after Play; the muxed server
/// already starts at the offset.
pub fn should_seek_after_start(has_audio: bool, start_seconds: Option<f64>) -> bool {
    !has_audio && matches!(start_seconds, Some(value) if value.is_finite() && value > 0.0)
}

/// `stopDlnaCast` guard: an absent owner matches any cast, an absent cast
/// id matches any cast of that owner.
pub fn stop_allowed(
    active: Option<(i64, &str)>,
    owner_id: Option<i64>,
    cast_id: Option<&str>,
) -> bool {
    let Some((active_owner, active_cast)) = active else {
        return false;
    };
    match owner_id {
        None => true,
        Some(owner) => active_owner == owner && cast_id.is_none_or(|id| active_cast == id),
    }
}

pub fn is_active_cast(active_cast_id: Option<&str>, cast_id: &str) -> bool {
    active_cast_id == Some(cast_id)
}

pub fn has_cast_failed(active: Option<(i64, &str, bool)>, owner_id: i64, cast_id: &str) -> bool {
    matches!(active, Some((owner, id, mux_failed))
        if owner == owner_id && id == cast_id && mux_failed)
}

pub fn position_allowed(active: Option<(i64, &str)>, owner_id: i64, cast_id: &str) -> bool {
    matches!(active, Some((owner, id)) if owner == owner_id && id == cast_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssdp_request_matches_source() {
        assert_eq!(
            ssdp_search_request(),
            "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\n\
             MAN: \"ssdp:discover\"\r\nMX: 2\r\n\
             ST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n"
        );
        assert_eq!(soap_action_header("urn:x", "Play"), "\"urn:x#Play\"");
        assert_eq!(
            av_transport_http_error("Play", 500),
            "Play failed with HTTP 500"
        );
        assert!(reads_response_body("GetPositionInfo"));
        assert!(!reads_response_body("Stop"));
    }

    #[test]
    fn start_validation_order() {
        let ok = |title| start_validation_error(true, true, "https:", false, false, true, title);
        assert_eq!(
            start_validation_error(false, false, "", false, false, false, None),
            Some("Invalid media URL")
        );
        assert_eq!(
            start_validation_error(true, false, "https:", false, false, true, Some(1)),
            Some("Device or media URL is unavailable")
        );
        assert_eq!(
            start_validation_error(true, true, "file:", false, false, true, Some(1)),
            Some("Device or media URL is unavailable")
        );
        assert_eq!(
            start_validation_error(true, true, "http:", true, false, true, Some(1)),
            Some("Device or media URL is unavailable")
        );
        assert_eq!(
            start_validation_error(true, true, "http:", false, false, false, Some(1)),
            Some("Device or media URL is unavailable")
        );
        assert_eq!(ok(None), Some("Invalid video title"));
        assert_eq!(ok(Some(501)), Some("Invalid video title"));
        assert_eq!(ok(Some(500)), None);
        assert_eq!(ok(Some(0)), None);
    }

    #[test]
    fn audio_validation_messages() {
        assert_eq!(
            audio_validation_error(false, "", false, false, true),
            Some("Invalid audio source")
        );
        assert_eq!(
            audio_validation_error(true, "https:", false, false, false),
            Some("Invalid audio source or FFmpeg is unavailable")
        );
        assert_eq!(
            audio_validation_error(true, "https:", false, true, true),
            Some("Invalid audio source or FFmpeg is unavailable")
        );
        assert_eq!(
            audio_validation_error(true, "http:", false, false, true),
            None
        );
    }

    #[test]
    fn busy_and_offsets() {
        assert!(cast_busy(false, false, true));
        assert!(cast_busy(false, true, false));
        assert!(!cast_busy(false, false, false));
        assert_eq!(normalized_start_seconds(Some(-3.0)), 0.0);
        assert_eq!(normalized_start_seconds(Some(f64::NAN)), 0.0);
        assert_eq!(normalized_start_seconds(None), 0.0);
        assert_eq!(normalized_start_seconds(Some(2.5)), 2.5);
        assert_eq!(normalized_duration_seconds(Some(-3.0)), -3.0);
        assert_eq!(normalized_duration_seconds(Some(f64::INFINITY)), 0.0);
        assert_eq!(
            media_address("192.168.1.2", 8080, "ab12"),
            "http://192.168.1.2:8080/ab12/video.mp4"
        );
        assert!(should_seek_after_start(false, Some(1.0)));
        assert!(!should_seek_after_start(true, Some(1.0)));
        assert!(!should_seek_after_start(false, Some(0.0)));
        assert!(!should_seek_after_start(false, None));
    }

    #[test]
    fn stop_and_status_guards() {
        let active = Some((7, "cast1"));
        assert!(!stop_allowed(None, None, None));
        assert!(stop_allowed(active, None, Some("other")));
        assert!(stop_allowed(active, Some(7), None));
        assert!(stop_allowed(active, Some(7), Some("cast1")));
        assert!(!stop_allowed(active, Some(7), Some("other")));
        assert!(!stop_allowed(active, Some(8), None));
        assert!(is_active_cast(Some("cast1"), "cast1"));
        assert!(!is_active_cast(None, "cast1"));
        assert!(has_cast_failed(Some((7, "cast1", true)), 7, "cast1"));
        assert!(!has_cast_failed(Some((7, "cast1", false)), 7, "cast1"));
        assert!(!has_cast_failed(None, 7, "cast1"));
        assert!(position_allowed(active, 7, "cast1"));
        assert!(!position_allowed(active, 8, "cast1"));
    }
}
