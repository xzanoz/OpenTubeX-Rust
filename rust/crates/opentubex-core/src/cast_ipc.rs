//! Port of the pure rules in `src/main/castIpc.js`: Google Cast, FCast and
//! DLNA IPC handlers. Electron windows, dialogs, DNS/proxy resolution,
//! power-save blockers and the cast managers stay in the caller; only a
//! focused window may start casting and each window controls its own casts.

pub const ERROR_ACTIVE_WINDOW: &str = "Casting requires an active OpenTubeX window";
pub const ERROR_NO_FAILED_CAST: &str = "No failed cast is available to recover";
pub const ERROR_DIRECT_ROUTE: &str = "Cast media requires a direct route for validated DNS";
pub const ERROR_MEDIA_NOT_ALLOWED: &str = "Media address is not allowed";
pub const ERROR_START_NOT_AUTHORIZED: &str = "Cast start is not authorized";
pub const ERROR_PRIVATE_NOT_AUTHORIZED: &str = "Private Cast media was not authorized";
pub const ERROR_START_CANCELLED: &str = "Cast start cancelled";
pub const CODE_NOT_AUTHORIZED: &str = "CAST_NOT_AUTHORIZED";
pub const CODE_PRIVATE_NOT_AUTHORIZED: &str = "CAST_PRIVATE_NOT_AUTHORIZED";
pub const CODE_CANCELLED: &str = "CAST_CANCELLED";
pub const YOUTUBE_REFERER: &str = "https://www.youtube.com/";
pub const POWER_SAVE_BLOCKER_TYPE: &str = "prevent-app-suspension";
/// Native consent dialog: Cancel is the default and the cancel button.
pub const DIALOG_DEFAULT_ID: usize = 0;
pub const DIALOG_CANCEL_ID: usize = 0;
pub const DIALOG_YES_RESPONSE: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastProtocol {
    Dlna,
    Google,
    Fcast,
}

impl CastProtocol {
    /// Google Cast and FCast share the IPC, selected by `protocol`;
    /// anything that is not `fcast` is Google Cast.
    pub fn from_shared(protocol: Option<&str>) -> Self {
        if protocol == Some("fcast") {
            Self::Fcast
        } else {
            Self::Google
        }
    }

    pub fn dialog_title_key(self) -> &'static str {
        match self {
            Self::Dlna => "Video.Player.DLNA.Cast",
            Self::Google => "Video.Player.Google Cast.Cast",
            Self::Fcast => "Video.Player.FCast.Cast",
        }
    }
}

/// A configured private instance is kept as origin + pathname, and only for
/// http/https URLs.
pub fn private_instance(
    configured: Option<&str>,
    protocol: Option<&str>,
    origin: &str,
    pathname: &str,
) -> Option<String> {
    let configured = configured?;
    if configured.is_empty() || !matches!(protocol, Some("http:") | Some("https:")) {
        return None;
    }
    Some(format!("{origin}{pathname}"))
}

/// Encoded `.`, `/` or `\` (possibly multiply encoded) in the pathname
/// refuses private-instance authorization.
pub fn has_encoded_traversal(pathname: &str) -> bool {
    let bytes = pathname.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let mut j = i + 1;
            // Skip repeated "25" (encoded %) layers.
            while pathname[j..].len() >= 2
                && pathname[j..j + 2].eq_ignore_ascii_case("25")
                && pathname[j + 2..].len() >= 2
                && ["2e", "2f", "5c"]
                    .iter()
                    .any(|code| pathname[j + 2..j + 4].eq_ignore_ascii_case(code))
            {
                j += 2;
            }
            if pathname[j..].len() >= 2
                && ["2e", "2f", "5c"]
                    .iter()
                    .any(|code| pathname[j..j + 2].eq_ignore_ascii_case(code))
            {
                return true;
            }
            i = j;
        }
        i += 1;
    }
    false
}

pub fn authorize_private_url(
    has_private_instance: bool,
    is_instance_url: bool,
    pathname: &str,
    sender_destroyed: bool,
    dialog_approved: bool,
) -> bool {
    has_private_instance
        && is_instance_url
        && !has_encoded_traversal(pathname)
        && !sender_destroyed
        && dialog_approved
}

/// googlevideo playback URLs get YouTube Referer/Origin headers.
pub fn needs_youtube_headers(hostname: &str, pathname: &str) -> bool {
    hostname.ends_with(".googlevideo.com") && pathname == "/videoplayback"
}

pub fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// The relay cannot pin DNS through a proxy, so it refuses one.
pub fn proxy_allows_cast(resolved_proxy: &str) -> bool {
    resolved_proxy == "DIRECT"
}

/// DLNA fallback without muxing needs mux unavailable, an audio URL and a
/// string fallback media URL.
pub fn use_dlna_fallback(mux_unavailable: bool, has_audio_url: bool, has_fallback: bool) -> bool {
    mux_unavailable && has_audio_url && has_fallback
}

/// Recovery refuses a non-string cast ID, a separate audio URL, or a cast
/// that has not failed.
pub fn can_recover_dlna(cast_id_is_string: bool, has_audio_url: bool, has_failed: bool) -> bool {
    cast_id_is_string && !has_audio_url && has_failed
}

/// Recovered casts resume at the requested start plus the failed position.
pub fn recover_start_seconds(requested: Option<f64>, position: Option<f64>) -> f64 {
    let requested = requested.filter(|value| value.is_finite()).unwrap_or(0.0);
    requested + position.unwrap_or(0.0)
}

/// A cast start must match the one-shot focused-window preparation grant:
/// same preparation, frame and frame URL. It is consumed once.
pub fn preparation_matches(
    stored: Option<(&str, Option<&str>, Option<&str>)>,
    preparation_id: &str,
    frame_id: Option<&str>,
    frame_url: Option<&str>,
) -> bool {
    matches!(stored, Some((id, frame, url))
        if id == preparation_id && frame == frame_id && url == frame_url)
}

/// Private sources are authorized before launching the receiver, so the
/// consent dialog does not consume the receiver's loading timeout.
pub fn private_precheck_required(has_private_instance: bool, source_is_instance_url: bool) -> bool {
    has_private_instance && source_is_instance_url
}

/// Progress is advisory: send only to a live, attached frame.
pub fn should_send_progress(sender_destroyed: bool, has_frame: bool, frame_detached: bool) -> bool {
    !sender_destroyed && has_frame && !frame_detached
}

/// A started cast whose window is already gone is stopped again.
pub fn stop_started_cast(has_cast_id: bool, sender_destroyed: bool) -> bool {
    has_cast_id && sender_destroyed
}

/// Stopping DLNA releases the power-save blocker only if this stop actually
/// stopped the cast and no newer cast replaced the blocker meanwhile.
pub fn release_power_blocker(
    stopped: bool,
    blocker_present: bool,
    blocker_unchanged: bool,
) -> bool {
    stopped && blocker_present && blocker_unchanged
}

/// Non-string cast IDs get the inert reply for status/stop/control.
pub fn cast_id_accepted(cast_id_is_string: bool) -> bool {
    cast_id_is_string
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_selection_and_titles() {
        assert_eq!(
            CastProtocol::from_shared(Some("fcast")),
            CastProtocol::Fcast
        );
        assert_eq!(
            CastProtocol::from_shared(Some("google")),
            CastProtocol::Google
        );
        assert_eq!(CastProtocol::from_shared(None), CastProtocol::Google);
        assert_eq!(
            CastProtocol::Dlna.dialog_title_key(),
            "Video.Player.DLNA.Cast"
        );
    }

    #[test]
    fn private_instance_rules() {
        assert_eq!(
            private_instance(
                Some("http://host:1/inv"),
                Some("http:"),
                "http://host:1",
                "/inv"
            ),
            Some("http://host:1/inv".to_string())
        );
        assert_eq!(private_instance(Some(""), Some("http:"), "o", "/"), None);
        assert_eq!(private_instance(None, Some("http:"), "o", "/"), None);
        assert_eq!(
            private_instance(Some("ftp://h"), Some("ftp:"), "ftp://h", "/"),
            None
        );
    }

    #[test]
    fn encoded_traversal_is_refused() {
        assert!(has_encoded_traversal("/inv/%2e%2e/secret"));
        assert!(has_encoded_traversal("/inv/%252fsecret"));
        assert!(has_encoded_traversal("/inv/%255csecret"));
        assert!(!has_encoded_traversal("/inv/video%20name"));
        assert!(!has_encoded_traversal("/inv/plain"));
        assert!(!authorize_private_url(true, true, "/%2e", false, true));
        assert!(authorize_private_url(true, true, "/ok", false, true));
        assert!(!authorize_private_url(true, true, "/ok", true, true));
    }

    #[test]
    fn header_and_proxy_rules() {
        assert!(needs_youtube_headers(
            "rr1.googlevideo.com",
            "/videoplayback"
        ));
        assert!(!needs_youtube_headers("googlevideo.com", "/videoplayback"));
        assert!(!needs_youtube_headers("rr1.googlevideo.com", "/other"));
        assert!(is_http_url("https://example.com"));
        assert!(!is_http_url("file:///tmp/x"));
        assert!(proxy_allows_cast("DIRECT"));
        assert!(!proxy_allows_cast("PROXY host:8080"));
    }

    #[test]
    fn dlna_fallback_and_recovery() {
        assert!(use_dlna_fallback(true, true, true));
        assert!(!use_dlna_fallback(false, true, true));
        assert!(can_recover_dlna(true, false, true));
        assert!(!can_recover_dlna(true, true, true));
        assert!(!can_recover_dlna(false, false, true));
        assert_eq!(recover_start_seconds(Some(10.0), Some(5.0)), 15.0);
        assert_eq!(recover_start_seconds(Some(f64::NAN), None), 0.0);
        assert_eq!(recover_start_seconds(None, Some(3.0)), 3.0);
    }

    #[test]
    fn preparation_grant_must_match() {
        let stored = Some(("prep", Some("frame"), Some("app://x")));
        assert!(preparation_matches(
            stored,
            "prep",
            Some("frame"),
            Some("app://x")
        ));
        assert!(!preparation_matches(
            stored,
            "other",
            Some("frame"),
            Some("app://x")
        ));
        assert!(!preparation_matches(
            stored,
            "prep",
            Some("frame2"),
            Some("app://x")
        ));
        assert!(!preparation_matches(None, "prep", None, None));
    }

    #[test]
    fn progress_and_blocker_rules() {
        assert!(should_send_progress(false, true, false));
        assert!(!should_send_progress(true, true, false));
        assert!(!should_send_progress(false, true, true));
        assert!(stop_started_cast(true, true));
        assert!(!stop_started_cast(true, false));
        assert!(release_power_blocker(true, true, true));
        assert!(!release_power_blocker(true, true, false));
        assert!(private_precheck_required(true, true));
        assert!(!cast_id_accepted(false));
    }
}
