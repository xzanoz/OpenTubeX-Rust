//! Pure decision parts of `src/renderer/helpers/player/dlnaCast.js`.
//!
//! Caller boundary: the native plugin, Vue lifecycle, screen wake lock,
//! and the DLNA protocol messages stay with the caller, which also reports
//! whether a source address is a DLNA source URL (`isDlnaSourceUrl` from
//! `dlnaSource.js`, already ported). `None` mirrors a missing JS field.

use std::collections::HashSet;

pub const MAX_DESCRIPTION_LENGTH: usize = 256_000;
pub const MAX_TITLE_LENGTH: usize = 500;

/// A parsed absolute http(s) address: origin and pathname as `URL` gives.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUrl {
    origin: String,
    pathname: String,
}

fn parse_http_url(value: &str) -> Option<ParsedUrl> {
    if value.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return None;
    }
    let (scheme, rest) = value.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    // Credentials do not take part in the origin.
    let host_port = authority.rsplit('@').next().unwrap_or("");
    if host_port.is_empty() {
        return None;
    }
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (host_port, None),
    };
    if host.is_empty() {
        return None;
    }
    let default_port = if scheme == "http" { "80" } else { "443" };
    let origin = match port {
        Some(port) if port != default_port => {
            format!("{scheme}://{}:{port}", host.to_ascii_lowercase())
        }
        _ => format!("{scheme}://{}", host.to_ascii_lowercase()),
    };
    let path = &rest[authority_end..];
    let pathname = if path.starts_with('/') {
        path.split(['?', '#']).next().unwrap_or("/").to_string()
    } else {
        "/".to_string()
    };
    Some(ParsedUrl { origin, pathname })
}

/// `scopedAuthorization`: an authorization is forwarded only when one of
/// the media sources is on the same origin and under its path. The value
/// must be a string; the caller passes `None` otherwise.
pub fn authorization_is_scoped(
    authorization_value: Option<&str>,
    authorization_url: Option<&str>,
    media_url: Option<&str>,
    audio_url: Option<&str>,
) -> bool {
    if authorization_value.is_none() {
        return false;
    }
    let Some(instance) = authorization_url.and_then(parse_http_url) else {
        return false;
    };
    let path = instance.pathname.trim_end_matches('/');
    [media_url, audio_url].into_iter().flatten().any(|raw| {
        parse_http_url(raw).is_some_and(|source| {
            source.origin == instance.origin
                && (source.pathname == path
                    || source
                        .pathname
                        .strip_prefix(path)
                        .is_some_and(|rest| rest.starts_with('/')))
        })
    })
}

/// `getIosMediaUrls`: the native media URLs a set of sources play from,
/// including streams inside a `data:` manifest, deduplicated in first-seen
/// order. Non-string sources are `None` and skipped; a `data:` source that
/// fails to percent-decode is skipped whole.
pub fn ios_media_urls(sources: &[Option<&str>]) -> Vec<String> {
    const PREFIX: &str = "capacitor://localhost/_opentubex_media/";
    let mut urls: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for source in sources.iter().flatten() {
        let text = if source.starts_with("data:") {
            match percent_decode(source) {
                Some(decoded) => decoded,
                None => continue,
            }
        } else {
            source.to_string()
        };
        let mut rest = text.as_str();
        while let Some(start) = rest.find(PREFIX) {
            let tail = &rest[start + PREFIX.len()..];
            let id_len = tail
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
                .count();
            if id_len > 0 {
                let url = format!("{PREFIX}{}", &tail[..id_len]);
                if seen.insert(url.clone()) {
                    urls.push(url);
                }
            }
            rest = &tail[id_len..];
        }
    }
    urls
}

/// `decodeURIComponent`: percent escapes decode as UTF-8, a bare `%` or a
/// truncated escape throws.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// One SSDP response as the native side reports it.
#[derive(Clone, Copy, Debug)]
pub struct SsdpResponse<'a> {
    /// The description location `parseSsdpLocation` found, if any.
    pub location: Option<&'a str>,
    pub address: &'a str,
}

/// Discovery deduplicates description locations, keeping the address of
/// the last response for each, in first-seen location order (Map order).
pub fn dedupe_locations(responses: &[SsdpResponse<'_>]) -> Vec<(String, String)> {
    let mut locations: Vec<(String, String)> = Vec::new();
    for response in responses {
        if let Some(location) = response.location {
            match locations.iter_mut().find(|(known, _)| known == location) {
                Some(entry) => entry.1 = response.address.to_string(),
                None => locations.push((location.to_string(), response.address.to_string())),
            }
        }
    }
    locations
}

/// A device description longer than the limit is dropped.
pub fn description_accepted(length: usize) -> bool {
    length <= MAX_DESCRIPTION_LENGTH
}

/// The error `request` throws for a non-2xx native response.
pub fn request_error(status: u16) -> Option<String> {
    if (200..300).contains(&status) {
        None
    } else {
        Some(format!("DLNA request failed with HTTP {status}"))
    }
}

/// `start` validation, in the original's order of outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartDecision {
    Start,
    /// "Device or media is unavailable"
    Unavailable,
    /// "Another video is already casting"
    AlreadyCasting,
}

pub struct StartRequest {
    pub device_known: bool,
    pub media_is_source_url: bool,
    /// `None` when no audio URL was given.
    pub audio_is_source_url: Option<bool>,
    /// `None` when no fallback media URL was given.
    pub fallback_is_source_url: Option<bool>,
    /// The title, when it is a string.
    pub title: Option<String>,
    pub cast_active: bool,
    pub starting: bool,
    pub stopping: bool,
}

pub fn start_decision(request: &StartRequest) -> StartDecision {
    let title_ok = request
        .title
        .as_ref()
        .is_some_and(|title| title.encode_utf16().count() <= MAX_TITLE_LENGTH);
    if !request.device_known
        || !request.media_is_source_url
        || request.audio_is_source_url == Some(false)
        || request.fallback_is_source_url == Some(false)
        || !title_ok
    {
        return StartDecision::Unavailable;
    }
    if request.cast_active || request.starting || request.stopping {
        return StartDecision::AlreadyCasting;
    }
    StartDecision::Start
}

impl StartDecision {
    pub fn error_message(self) -> Option<&'static str> {
        match self {
            StartDecision::Start => None,
            StartDecision::Unavailable => Some("Device or media is unavailable"),
            StartDecision::AlreadyCasting => Some("Another video is already casting"),
        }
    }
}

/// Whether a failed relay start falls back to the complete media URL:
/// only a split audio source with a fallback does.
pub fn should_use_fallback(has_audio_url: bool, has_fallback_media_url: bool) -> bool {
    has_audio_url && has_fallback_media_url
}

/// Which optional fields `startRelay` sends the native side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayFields {
    pub authorization: bool,
    pub audio: bool,
    pub duration: bool,
}

pub fn relay_fields(
    has_scoped_authorization: bool,
    has_audio_url: bool,
    duration_seconds: Option<f64>,
) -> RelayFields {
    RelayFields {
        authorization: has_scoped_authorization,
        audio: has_audio_url,
        duration: has_audio_url && duration_seconds.is_some_and(|duration| duration > 0.0),
    }
}

/// Whether the cast seeks after Play: a non-split source with a finite,
/// positive start. Returns the seek target.
pub fn seek_target(has_audio_url: bool, start_seconds: Option<f64>) -> Option<f64> {
    if has_audio_url {
        return None;
    }
    start_seconds.filter(|start| start.is_finite() && *start > 0.0)
}

/// `relayState`: a stopped relay is not a failed one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayState {
    pub stopped: bool,
    pub failed: bool,
}

pub fn relay_state(failed: bool, stopped: bool) -> RelayState {
    RelayState {
        stopped,
        failed: failed && !stopped,
    }
}

/// `recover` may restart a cast only while it is the active one, has no
/// separate audio, and its relay failed without being stopped.
pub fn can_recover(is_active_cast: bool, has_audio_url: bool, failed: bool, stopped: bool) -> bool {
    is_active_cast && !has_audio_url && failed && !stopped
}

/// The start position a recovered cast resumes from: the renderer's
/// reported position on top of the relay's base, or the requested start
/// when the renderer does not report one.
pub fn recover_start_seconds(
    requested_start: Option<f64>,
    base_seconds: Option<f64>,
    reported_position: Option<f64>,
) -> f64 {
    let requested = requested_start
        .filter(|start| start.is_finite())
        .unwrap_or(0.0);
    let base = base_seconds
        .filter(|base| base.is_finite() && *base >= 0.0)
        .unwrap_or(requested);
    match reported_position {
        Some(position) => base + position,
        None => requested,
    }
}

/// `stop` only stops the active cast.
pub fn can_stop(is_active_cast: bool) -> bool {
    is_active_cast
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_authorization_paths() {
        let auth = (Some("Bearer x"), Some("https://instance.example/api/v1/"));
        assert!(authorization_is_scoped(
            auth.0,
            auth.1,
            Some("https://instance.example/api/v1/videos/1"),
            None
        ));
        assert!(authorization_is_scoped(
            auth.0,
            auth.1,
            Some("https://instance.example/api/v1"),
            None
        ));
        // A sibling path that merely shares the prefix is out of scope.
        assert!(!authorization_is_scoped(
            auth.0,
            auth.1,
            Some("https://instance.example/api/v1beta/videos/1"),
            None
        ));
        assert!(!authorization_is_scoped(
            auth.0,
            auth.1,
            Some("https://other.example/api/v1/videos/1"),
            None
        ));
        assert!(!authorization_is_scoped(
            auth.0,
            auth.1,
            Some("http://instance.example/api/v1/videos/1"),
            None
        ));
        // The audio source can be the one in scope.
        assert!(authorization_is_scoped(
            auth.0,
            auth.1,
            Some("https://cdn.example/v.mp4"),
            Some("https://instance.example/api/v1/audio")
        ));
        // Default ports and host case do not change the origin.
        assert!(authorization_is_scoped(
            Some("Bearer x"),
            Some("https://INSTANCE.example:443/api"),
            Some("https://instance.example/api/v"),
            None
        ));
        // No string value, or an unparsable address: never forwarded.
        assert!(!authorization_is_scoped(
            None,
            auth.1,
            Some("https://instance.example/api/v1/v"),
            None
        ));
        assert!(!authorization_is_scoped(
            auth.0,
            Some("not a url"),
            Some("https://instance.example/api/v1/v"),
            None
        ));
        assert!(!authorization_is_scoped(auth.0, auth.1, None, None));
        // A root authorization path scopes the whole origin.
        assert!(authorization_is_scoped(
            Some("Bearer x"),
            Some("https://instance.example/"),
            Some("https://instance.example/anything"),
            None
        ));
    }

    #[test]
    fn ios_media_url_extraction() {
        let sources = [
            Some("capacitor://localhost/_opentubex_media/abc-123"),
            None,
            Some("https://example.com/video.mp4"),
            Some("data:text/plain,capacitor%3A%2F%2Flocalhost%2F_opentubex_media%2Fxyz_9"),
            // A repeat is deduplicated.
            Some("prefix capacitor://localhost/_opentubex_media/abc-123 suffix"),
            // A malformed data: source is skipped whole.
            Some("data:,%E0%A4%A"),
            // The ID stops at the first character outside [\w-].
            Some("capacitor://localhost/_opentubex_media/id.with.dots"),
            Some("capacitor://localhost/_opentubex_media/"),
        ];
        assert_eq!(
            ios_media_urls(&sources),
            vec![
                "capacitor://localhost/_opentubex_media/abc-123".to_string(),
                "capacitor://localhost/_opentubex_media/xyz_9".to_string(),
                "capacitor://localhost/_opentubex_media/id".to_string(),
            ]
        );
        assert!(ios_media_urls(&[]).is_empty());
    }

    #[test]
    fn discovery_dedupe_and_limits() {
        let responses = [
            SsdpResponse {
                location: Some("http://tv/desc.xml"),
                address: "192.168.1.2",
            },
            SsdpResponse {
                location: None,
                address: "192.168.1.3",
            },
            SsdpResponse {
                location: Some("http://box/desc.xml"),
                address: "192.168.1.4",
            },
            SsdpResponse {
                location: Some("http://tv/desc.xml"),
                address: "192.168.1.5",
            },
        ];
        assert_eq!(
            dedupe_locations(&responses),
            vec![
                ("http://tv/desc.xml".to_string(), "192.168.1.5".to_string()),
                ("http://box/desc.xml".to_string(), "192.168.1.4".to_string()),
            ]
        );
        assert!(description_accepted(MAX_DESCRIPTION_LENGTH));
        assert!(!description_accepted(MAX_DESCRIPTION_LENGTH + 1));
        assert_eq!(request_error(200), None);
        assert_eq!(request_error(299), None);
        assert_eq!(
            request_error(500).as_deref(),
            Some("DLNA request failed with HTTP 500")
        );
        assert_eq!(
            request_error(199).as_deref(),
            Some("DLNA request failed with HTTP 199")
        );
    }

    fn start_request() -> StartRequest {
        StartRequest {
            device_known: true,
            media_is_source_url: true,
            audio_is_source_url: None,
            fallback_is_source_url: None,
            title: Some("Video".to_string()),
            cast_active: false,
            starting: false,
            stopping: false,
        }
    }

    #[test]
    fn start_decisions() {
        assert_eq!(start_decision(&start_request()), StartDecision::Start);
        assert_eq!(StartDecision::Start.error_message(), None);

        let mut request = start_request();
        request.device_known = false;
        assert_eq!(start_decision(&request), StartDecision::Unavailable);

        let mut request = start_request();
        request.audio_is_source_url = Some(false);
        assert_eq!(start_decision(&request), StartDecision::Unavailable);

        let mut request = start_request();
        request.fallback_is_source_url = Some(false);
        assert_eq!(start_decision(&request), StartDecision::Unavailable);

        let mut request = start_request();
        request.title = Some("x".repeat(MAX_TITLE_LENGTH));
        assert_eq!(start_decision(&request), StartDecision::Start);
        request.title = Some("x".repeat(MAX_TITLE_LENGTH + 1));
        assert_eq!(start_decision(&request), StartDecision::Unavailable);
        request.title = None;
        assert_eq!(start_decision(&request), StartDecision::Unavailable);

        // Unavailable is reported before already-casting.
        let mut request = start_request();
        request.cast_active = true;
        request.device_known = false;
        assert_eq!(start_decision(&request), StartDecision::Unavailable);
        request.device_known = true;
        assert_eq!(start_decision(&request), StartDecision::AlreadyCasting);
        assert_eq!(
            StartDecision::AlreadyCasting.error_message(),
            Some("Another video is already casting")
        );
    }

    #[test]
    fn relay_and_seek_decisions() {
        assert!(should_use_fallback(true, true));
        assert!(!should_use_fallback(false, true));
        assert!(!should_use_fallback(true, false));

        assert_eq!(
            relay_fields(true, true, Some(120.0)),
            RelayFields {
                authorization: true,
                audio: true,
                duration: true
            }
        );
        assert!(!relay_fields(false, true, Some(0.0)).duration);
        assert!(!relay_fields(false, false, Some(120.0)).duration);
        assert!(!relay_fields(false, true, None).duration);

        assert_eq!(seek_target(false, Some(30.0)), Some(30.0));
        assert_eq!(seek_target(true, Some(30.0)), None);
        assert_eq!(seek_target(false, Some(0.0)), None);
        assert_eq!(seek_target(false, Some(-1.0)), None);
        assert_eq!(seek_target(false, Some(f64::NAN)), None);
        assert_eq!(seek_target(false, None), None);
    }

    #[test]
    fn recover_decisions() {
        assert_eq!(
            relay_state(true, true),
            RelayState {
                stopped: true,
                failed: false
            }
        );
        assert_eq!(
            relay_state(true, false),
            RelayState {
                stopped: false,
                failed: true
            }
        );
        assert!(can_recover(true, false, true, false));
        assert!(!can_recover(false, false, true, false));
        assert!(!can_recover(true, true, true, false));
        assert!(!can_recover(true, false, true, true));
        assert!(!can_recover(true, false, false, false));

        // Reported position rides on the relay base.
        assert_eq!(
            recover_start_seconds(Some(10.0), Some(100.0), Some(5.0)),
            105.0
        );
        // No report: the requested start.
        assert_eq!(recover_start_seconds(Some(10.0), Some(100.0), None), 10.0);
        // An unusable base falls back to the requested start.
        assert_eq!(
            recover_start_seconds(Some(10.0), Some(-1.0), Some(5.0)),
            15.0
        );
        assert_eq!(recover_start_seconds(None, None, Some(5.0)), 5.0);
        assert_eq!(recover_start_seconds(Some(f64::NAN), None, None), 0.0);

        assert!(can_stop(true));
        assert!(!can_stop(false));
    }
}
