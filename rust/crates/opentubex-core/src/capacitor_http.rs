//! Pure decision parts of `src/renderer/helpers/api/capacitor-http.js`.
//!
//! Caller boundary: the native HTTP plugins, `Headers`/`Response` objects,
//! URL parsing, abort signals, and network recovery stay with the caller.
//! It reports parsed protocol/hostname/origin parts and header presence.

pub const DESKTOP_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
pub const YOUTUBE_AVATAR_HOSTS: [&str; 3] = [
    "yt3.ggpht.com",
    "yt4.ggpht.com",
    "yt3.googleusercontent.com",
];
pub const AVATAR_MIME_TYPES: [&str; 5] = [
    "image/avif",
    "image/gif",
    "image/jpeg",
    "image/png",
    "image/webp",
];
pub const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;
/// `Math.ceil(MAX_AVATAR_BYTES / 3) * 4` in the source.
pub const MAX_AVATAR_BASE64_LENGTH: usize = MAX_AVATAR_BYTES.div_ceil(3) * 4;
pub const AVATAR_TIMEOUT_MS: u64 = 3000;
pub const DNS_RETRY_DELAYS_MS: [u64; 2] = [150, 500];
pub const DEFAULT_NATIVE_TIMEOUT_MS: u64 = 30_000;
pub const REDIRECT_STATUSES: [u16; 5] = [301, 302, 303, 307, 308];
pub const MAX_REDIRECTS: u32 = 20;
pub const HTTPS_REQUIRED_ERROR: &str = "Capacitor local API requests require HTTPS";
pub const TEXT_BODY_ONLY_ERROR: &str =
    "Capacitor local API requests only support text request bodies";
pub const CONTENT_HEADERS_DROPPED_ON_REWRITE: [&str; 5] = [
    "content-encoding",
    "content-language",
    "content-location",
    "content-type",
    "content-length",
];
pub const HEADERS_DROPPED_CROSS_ORIGIN: [&str; 5] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "cookie2",
    "host",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryAction {
    /// Open a new connection at once, like browsers do for read-only requests.
    RetryImmediately,
    RetryAfterMs(u64),
    GiveUp,
}

/// Retry decision in `requestWithRetry`. The caller has already rethrown
/// when the signal aborted, and reports whether the broken-connection
/// pattern matched the error message.
pub fn retry_action(
    read_only: bool,
    broken_connection_retried: bool,
    broken_connection_error: bool,
    error_code: Option<&str>,
    dns_retries: usize,
) -> RetryAction {
    if read_only && !broken_connection_retried && broken_connection_error {
        return RetryAction::RetryImmediately;
    }
    if error_code != Some("UnknownHostException") || dns_retries >= DNS_RETRY_DELAYS_MS.len() {
        return RetryAction::GiveUp;
    }
    RetryAction::RetryAfterMs(DNS_RETRY_DELAYS_MS[dns_retries])
}

pub fn protocol_allowed(protocol: &str, allow_http: bool) -> bool {
    protocol == "https:" || (allow_http && protocol == "http:")
}

pub fn native_timeout_ms(requested: Option<u64>) -> u64 {
    requested.unwrap_or(DEFAULT_NATIVE_TIMEOUT_MS)
}

/// The desktop user agent is set only when the request has none.
pub fn should_set_desktop_user_agent(has_user_agent: bool) -> bool {
    !has_user_agent
}

pub fn is_redirect_status(status: u16) -> bool {
    REDIRECT_STATUSES.contains(&status)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedirectAction {
    Follow,
    /// Return the redirect response as-is.
    Stop,
    Error(&'static str),
}

/// Redirect handling in `nativeHttpFetch`. `redirect_mode` is the fetch
/// redirect mode (`follow`, `error`, or `manual`); `redirects_done` counts
/// hops already followed, so the 21st redirect is the one rejected.
pub fn redirect_action(
    status: u16,
    redirect_mode: &str,
    has_location: bool,
    redirects_done: u32,
) -> RedirectAction {
    if !is_redirect_status(status) {
        return RedirectAction::Stop;
    }
    if redirect_mode == "error" {
        return RedirectAction::Error("Redirects are not allowed for this request");
    }
    if redirect_mode != "follow" {
        return RedirectAction::Stop;
    }
    if !has_location {
        return RedirectAction::Stop;
    }
    if redirects_done >= MAX_REDIRECTS {
        return RedirectAction::Error("Too many redirects");
    }
    RedirectAction::Follow
}

/// YouTube redirects some Shorts watch pages to HTTP on the same host,
/// which browsers upgrade back to HTTPS through HSTS.
pub fn upgrade_redirect_to_https(
    allow_http: bool,
    target_protocol: &str,
    current_protocol: &str,
    same_hostname: bool,
) -> bool {
    !allow_http && target_protocol == "http:" && current_protocol == "https:" && same_hostname
}

pub const REDIRECT_CREDENTIALS_ERROR: &str = "Redirect URLs must not contain credentials";

/// Whether a redirect rewrites the method to GET and drops the body and
/// content headers, following the fetch rules the source applies.
pub fn redirect_rewrites_to_get(status: u16, method: &str) -> bool {
    let method = method.to_ascii_uppercase();
    (matches!(status, 301 | 302) && method == "POST")
        || (status == 303 && method != "GET" && method != "HEAD")
}

pub fn redirect_drops_sensitive_headers(same_origin: bool) -> bool {
    !same_origin
}

/// Statuses whose native response body becomes `null`.
pub fn body_is_null(status: u16) -> bool {
    matches!(status, 204 | 205 | 304)
}

pub fn response_ok(status: u16) -> bool {
    (200..300).contains(&status)
}

pub fn is_youtube_avatar_host(hostname: &str) -> bool {
    YOUTUBE_AVATAR_HOSTS.contains(&hostname)
}

pub fn is_avatar_mime_type(mime_type: Option<&str>) -> bool {
    mime_type.is_some_and(|mime| AVATAR_MIME_TYPES.contains(&mime))
}

/// Content type as the source reads it: before the first `;`, trimmed,
/// lowercased.
pub fn parse_mime_type(content_type: Option<&str>) -> Option<String> {
    content_type.map(|value| {
        value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
    })
}

/// Some Android DNS blocklists sinkhole yt4 while yt3 stays available.
pub fn canonical_avatar_hostname(hostname: &str) -> &str {
    if hostname == "yt4.ggpht.com" {
        "yt3.ggpht.com"
    } else {
        hostname
    }
}

/// Proxy path prefix for an Invidious instance pathname: one trailing
/// slash is stripped before `/ggpht/` is appended.
pub fn invidious_proxy_path(instance_pathname: &str) -> String {
    let base = instance_pathname
        .strip_suffix('/')
        .unwrap_or(instance_pathname);
    format!("{base}/ggpht/")
}

/// Whether an image URL may be recovered natively, mirroring
/// `getRecoverableImageUrl` on already-parsed parts. `instance` is the
/// parsed Invidious origin and pathname, `None` when it did not parse.
pub fn recoverable_image_url(
    protocol: &str,
    hostname: &str,
    origin: &str,
    pathname: &str,
    instance: Option<(&str, &str)>,
) -> bool {
    if protocol != "https:" {
        return false;
    }
    if is_youtube_avatar_host(hostname) {
        return true;
    }
    match instance {
        Some((instance_origin, instance_pathname)) => {
            origin == instance_origin
                && pathname.starts_with(&invidious_proxy_path(instance_pathname))
        }
        None => false,
    }
}

/// Acceptance check for the native avatar response. `content_length` is
/// the parsed header, `None` when it was not finite.
pub fn avatar_response_acceptable(
    response_url_recoverable: bool,
    status: u16,
    mime_type: Option<&str>,
    data_length: Option<usize>,
    content_length: Option<f64>,
) -> bool {
    response_url_recoverable
        && response_ok(status)
        && is_avatar_mime_type(mime_type)
        && matches!(data_length, Some(length) if length > 0 && length <= MAX_AVATAR_BASE64_LENGTH)
        && content_length.is_none_or(|length| length <= MAX_AVATAR_BYTES as f64)
}

pub fn avatar_data_url(mime_type: &str, base64_data: &str) -> String {
    format!("data:{mime_type};base64,{base64_data}")
}

/// The Authorization header is sent only for proxied images with one set.
pub fn avatar_sends_authorization(is_proxy: bool, has_authorization: bool) -> bool {
    is_proxy && has_authorization
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_decisions() {
        assert_eq!(
            retry_action(true, false, true, None, 0),
            RetryAction::RetryImmediately
        );
        // A POST may have reached the server, so it is not retried.
        assert_eq!(
            retry_action(false, false, true, None, 0),
            RetryAction::GiveUp
        );
        assert_eq!(retry_action(true, true, true, None, 0), RetryAction::GiveUp);
        assert_eq!(
            retry_action(false, false, false, Some("UnknownHostException"), 0),
            RetryAction::RetryAfterMs(150)
        );
        assert_eq!(
            retry_action(false, false, false, Some("UnknownHostException"), 1),
            RetryAction::RetryAfterMs(500)
        );
        assert_eq!(
            retry_action(false, false, false, Some("UnknownHostException"), 2),
            RetryAction::GiveUp
        );
        assert_eq!(
            retry_action(false, false, false, Some("Other"), 0),
            RetryAction::GiveUp
        );
    }

    #[test]
    fn protocol_and_timeout_rules() {
        assert!(protocol_allowed("https:", false));
        assert!(!protocol_allowed("http:", false));
        assert!(protocol_allowed("http:", true));
        assert!(!protocol_allowed("file:", true));
        assert_eq!(native_timeout_ms(None), 30_000);
        assert_eq!(native_timeout_ms(Some(5)), 5);
        assert!(should_set_desktop_user_agent(false));
        assert!(!should_set_desktop_user_agent(true));
    }

    #[test]
    fn redirect_decisions() {
        assert_eq!(
            redirect_action(200, "follow", true, 0),
            RedirectAction::Stop
        );
        assert_eq!(
            redirect_action(302, "error", true, 0),
            RedirectAction::Error("Redirects are not allowed for this request")
        );
        assert_eq!(
            redirect_action(302, "manual", true, 0),
            RedirectAction::Stop
        );
        assert_eq!(
            redirect_action(302, "follow", false, 0),
            RedirectAction::Stop
        );
        assert_eq!(
            redirect_action(302, "follow", true, 19),
            RedirectAction::Follow
        );
        assert_eq!(
            redirect_action(302, "follow", true, 20),
            RedirectAction::Error("Too many redirects")
        );
        assert!(upgrade_redirect_to_https(false, "http:", "https:", true));
        assert!(!upgrade_redirect_to_https(true, "http:", "https:", true));
        assert!(!upgrade_redirect_to_https(false, "http:", "https:", false));
        assert!(redirect_rewrites_to_get(302, "post"));
        assert!(!redirect_rewrites_to_get(302, "GET"));
        assert!(redirect_rewrites_to_get(303, "PUT"));
        assert!(!redirect_rewrites_to_get(303, "HEAD"));
        assert!(!redirect_rewrites_to_get(307, "POST"));
        assert!(redirect_drops_sensitive_headers(false));
        assert!(!redirect_drops_sensitive_headers(true));
        assert!(body_is_null(204) && body_is_null(205) && body_is_null(304));
        assert!(!body_is_null(200));
        assert!(response_ok(299) && !response_ok(300) && !response_ok(199));
    }

    #[test]
    fn avatar_rules() {
        assert_eq!(MAX_AVATAR_BASE64_LENGTH, 2_796_204);
        assert_eq!(canonical_avatar_hostname("yt4.ggpht.com"), "yt3.ggpht.com");
        assert_eq!(canonical_avatar_hostname("yt3.ggpht.com"), "yt3.ggpht.com");
        assert_eq!(invidious_proxy_path("/"), "/ggpht/");
        assert_eq!(invidious_proxy_path("/invidious/"), "/invidious/ggpht/");
        assert_eq!(invidious_proxy_path(""), "/ggpht/");
        assert!(recoverable_image_url(
            "https:",
            "yt3.ggpht.com",
            "https://yt3.ggpht.com",
            "/a",
            None
        ));
        assert!(!recoverable_image_url(
            "http:",
            "yt3.ggpht.com",
            "http://yt3.ggpht.com",
            "/a",
            None
        ));
        assert!(recoverable_image_url(
            "https:",
            "example.com",
            "https://example.com",
            "/ggpht/a",
            Some(("https://example.com", "/"))
        ));
        assert!(!recoverable_image_url(
            "https:",
            "example.com",
            "https://example.com",
            "/other/a",
            Some(("https://example.com", "/"))
        ));
        assert_eq!(
            parse_mime_type(Some("Image/PNG; charset=binary")).as_deref(),
            Some("image/png")
        );
        assert_eq!(parse_mime_type(None), None);
        assert!(avatar_response_acceptable(
            true,
            200,
            Some("image/webp"),
            Some(100),
            Some(75.0)
        ));
        assert!(!avatar_response_acceptable(
            true,
            200,
            Some("image/svg+xml"),
            Some(100),
            None
        ));
        assert!(!avatar_response_acceptable(
            true,
            200,
            Some("image/png"),
            Some(0),
            None
        ));
        assert!(!avatar_response_acceptable(
            true,
            200,
            Some("image/png"),
            Some(MAX_AVATAR_BASE64_LENGTH + 1),
            None
        ));
        assert!(!avatar_response_acceptable(
            true,
            200,
            Some("image/png"),
            Some(100),
            Some(MAX_AVATAR_BYTES as f64 + 1.0)
        ));
        assert!(!avatar_response_acceptable(
            false,
            200,
            Some("image/png"),
            Some(100),
            None
        ));
        assert_eq!(
            avatar_data_url("image/png", "AAAA"),
            "data:image/png;base64,AAAA"
        );
        assert!(avatar_sends_authorization(true, true));
        assert!(!avatar_sends_authorization(false, true));
    }
}
