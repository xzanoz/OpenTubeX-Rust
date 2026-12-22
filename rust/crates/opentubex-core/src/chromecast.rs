//! Port of the pure rules in `src/renderer/helpers/player/chromecast.js`:
//! mobile Google Cast/FCast over the native plugin and the desktop IPC
//! shape. Capacitor listeners, manifest rewriting, native relay calls and
//! screen-wake acquisition stay in the caller.

pub const MAX_CAST_RESOURCES: usize = 65_536;
pub const ERROR_TOO_MANY_RESOURCES: &str = "Too many Cast resources";
pub const ERROR_UNSUPPORTED_RESOURCE_URL: &str = "Unsupported Cast resource URL";
pub const ERROR_MANIFEST_EXPIRED: &str = "Cast manifest expired";
pub const ERROR_RESOURCES_DISCARDED: &str = "Cast manifest resources were discarded";
pub const ERROR_RELAY_CLOSED: &str = "Cast relay closed";
pub const ERROR_DISCONNECTED: &str = "Cast device disconnected";
pub const ERROR_FCAST_DISCONNECTED: &str = "FCast receiver disconnected";
pub const ERROR_CANCELLED: &str = "Cast cancelled";
pub const CODE_DISCONNECTED: &str = "CAST_DISCONNECTED";
pub const CODE_CANCELLED: &str = "CAST_CANCELLED";
pub const ERROR_NOT_SUPPORTED: &str = "Casting is not supported on this platform";
pub const DASH_CONTENT_TYPE: &str = "application/dash+xml";
pub const HLS_CONTENT_TYPES: [&str; 2] = ["application/x-mpegurl", "application/vnd.apple.mpegurl"];
pub const DATA_URL_SUFFIX: &str = "media";
/// The renderer has one owner, so the shared session hides owner IDs.
pub const RENDERER_OWNER_ID: u64 = 0;
/// HLS read timeout is the resource grace plus this, capped at i32 max.
pub const HLS_READ_TIMEOUT_EXTRA_MS: u64 = 15_000;
pub const HLS_READ_TIMEOUT_MAX_MS: u64 = 2_147_483_647;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastBackend {
    AndroidPlugin,
    Electron,
    Unsupported,
}

/// Google Cast and FCast need the Android plugin or the desktop main
/// process; the plugin wins when both exist.
pub fn cast_backend(has_android_plugin: bool, is_electron: bool) -> CastBackend {
    if has_android_plugin {
        CastBackend::AndroidPlugin
    } else if is_electron {
        CastBackend::Electron
    } else {
        CastBackend::Unsupported
    }
}

pub fn supports_casting(has_android_plugin: bool, is_electron: bool) -> bool {
    cast_backend(has_android_plugin, is_electron) != CastBackend::Unsupported
}

pub fn is_data_url(url: &str) -> bool {
    url.len() >= 5 && url[..5].eq_ignore_ascii_case("data:")
}

/// Cast resources must be http/https URLs without credentials.
pub fn resource_url_supported(protocol: &str, has_username: bool, has_password: bool) -> bool {
    matches!(protocol, "http:" | "https:") && !has_username && !has_password
}

pub fn resource_limit_reached(current: usize) -> bool {
    current >= MAX_CAST_RESOURCES
}

/// A URL is a segment template when it carries `$` placeholders (or ends in
/// a slash) outside HLS variable substitution and HLS manifests.
pub fn is_template_url(
    has_hls_variables: bool,
    content_type: Option<&str>,
    has_dash_context: bool,
    url: &str,
    pathname: &str,
) -> bool {
    !has_hls_variables
        && !content_type.is_some_and(|kind| HLS_CONTENT_TYPES.contains(&kind))
        && ((!has_dash_context && url.contains('$')) || pathname.ends_with('/'))
}

/// Directory end of a pathname: just past the last slash before any `$`
/// placeholder.
pub fn template_directory_end(pathname: &str) -> usize {
    let placeholder = pathname.find('$').unwrap_or(pathname.len());
    pathname[..placeholder]
        .rfind('/')
        .map_or(0, |index| index + 1)
}

pub fn resource_url(origin: &str, cast_id: &str, resource_id: u64, suffix: &str) -> String {
    format!("{origin}/{cast_id}/{resource_id}/{suffix}")
}

/// Reachable resources never expire; unreachable ones expire after their
/// grace, counted from when they first became unreachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiryAction {
    KeepReachable,
    StartGrace,
    KeepInGrace,
    Remove,
}

pub fn expiry_action(reachable: bool, expires_at: Option<u64>, now: u64) -> ExpiryAction {
    if reachable {
        return ExpiryAction::KeepReachable;
    }
    match expires_at {
        None => ExpiryAction::StartGrace,
        Some(at) if at <= now => ExpiryAction::Remove,
        Some(_) => ExpiryAction::KeepInGrace,
    }
}

pub fn is_dash_manifest(content_type: Option<&str>) -> bool {
    content_type == Some(DASH_CONTENT_TYPE)
}

/// HLS playlists with target-duration or low-latency part info get a read
/// timeout of grace + 15s; other HLS gets none. DASH gets no such field.
pub fn hls_read_timeout_ms(body: &str, grace_ms: u64) -> u64 {
    let has_timing = body.lines().any(|line| {
        line.starts_with("#EXT-X-TARGETDURATION:") || line.starts_with("#EXT-X-PART-INF:")
    });
    if has_timing {
        grace_ms
            .saturating_add(HLS_READ_TIMEOUT_EXTRA_MS)
            .min(HLS_READ_TIMEOUT_MAX_MS)
    } else {
        0
    }
}

/// Grace only ever grows when a manifest is rewritten.
pub fn grown_grace(current_ms: u64, manifest_grace_ms: u64) -> u64 {
    current_ms.max(manifest_grace_ms)
}

/// Events for another cast, or after close, are ignored.
pub fn accept_cast_event(event_cast_id: &str, own_cast_id: &str, closed: bool) -> bool {
    event_cast_id == own_cast_id && !closed
}

/// A cancelled preparation (no payload) reports CAST_CANCELLED instead of
/// starting.
pub fn start_cancelled(has_payload: bool) -> bool {
    !has_payload
}

/// FCast sends a body field only when a body is present.
pub fn fcast_packet_has_body(has_body: bool) -> bool {
    has_body
}

/// Mobile FCast rewrites manifests for a single video container; mobile
/// Google Cast does not.
pub fn single_video_container(is_fcast: bool) -> bool {
    is_fcast
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_selection() {
        assert_eq!(cast_backend(true, true), CastBackend::AndroidPlugin);
        assert_eq!(cast_backend(false, true), CastBackend::Electron);
        assert_eq!(cast_backend(false, false), CastBackend::Unsupported);
        assert!(supports_casting(true, false));
        assert!(!supports_casting(false, false));
    }

    #[test]
    fn resource_url_rules() {
        assert!(is_data_url("DATA:text/plain,x"));
        assert!(!is_data_url("https://example.com"));
        assert!(resource_url_supported("https:", false, false));
        assert!(!resource_url_supported("https:", true, false));
        assert!(!resource_url_supported("file:", false, false));
        assert!(resource_limit_reached(MAX_CAST_RESOURCES));
        assert!(!resource_limit_reached(MAX_CAST_RESOURCES - 1));
    }

    #[test]
    fn template_detection() {
        assert!(is_template_url(
            false,
            None,
            false,
            "https://h/v/$Number$.m4s",
            "/v/$Number$.m4s"
        ));
        assert!(is_template_url(false, None, true, "https://h/v/", "/v/"));
        assert!(!is_template_url(true, None, false, "https://h/$x$", "/$x$"));
        assert!(!is_template_url(
            false,
            Some("application/x-mpegurl"),
            false,
            "https://h/$x$",
            "/$x$"
        ));
        assert!(!is_template_url(
            false,
            None,
            true,
            "https://h/$x$.m4s",
            "/$x$.m4s"
        ));
        assert_eq!(template_directory_end("/v/$Number$.m4s"), 3);
        assert_eq!(template_directory_end("/a/b/seg.ts"), 5);
        assert_eq!(
            resource_url("http://127.0.0.1:9", "cast1", 7, "media.ts"),
            "http://127.0.0.1:9/cast1/7/media.ts"
        );
    }

    #[test]
    fn expiry_rules() {
        assert_eq!(
            expiry_action(true, Some(1), 100),
            ExpiryAction::KeepReachable
        );
        assert_eq!(expiry_action(false, None, 100), ExpiryAction::StartGrace);
        assert_eq!(expiry_action(false, Some(50), 100), ExpiryAction::Remove);
        assert_eq!(
            expiry_action(false, Some(150), 100),
            ExpiryAction::KeepInGrace
        );
    }

    #[test]
    fn hls_timeout_and_grace() {
        assert_eq!(
            hls_read_timeout_ms("#EXTM3U\n#EXT-X-TARGETDURATION:6\n", 1_000),
            16_000
        );
        assert_eq!(
            hls_read_timeout_ms("#EXT-X-PART-INF:PART-TARGET=1\n", 0),
            15_000
        );
        assert_eq!(hls_read_timeout_ms("#EXTM3U\nseg.ts\n", 1_000), 0);
        assert_eq!(
            hls_read_timeout_ms("#EXT-X-TARGETDURATION:6", u64::MAX - 1),
            HLS_READ_TIMEOUT_MAX_MS
        );
        assert_eq!(grown_grace(5, 9), 9);
        assert_eq!(grown_grace(9, 5), 9);
        assert!(is_dash_manifest(Some(DASH_CONTENT_TYPE)));
        assert!(!is_dash_manifest(Some("application/x-mpegurl")));
    }

    #[test]
    fn event_and_start_rules() {
        assert!(accept_cast_event("a", "a", false));
        assert!(!accept_cast_event("b", "a", false));
        assert!(!accept_cast_event("a", "a", true));
        assert!(start_cancelled(false));
        assert!(!start_cancelled(true));
        assert!(single_video_container(true));
        assert!(!single_video_container(false));
        assert!(fcast_packet_has_body(true));
    }
}
