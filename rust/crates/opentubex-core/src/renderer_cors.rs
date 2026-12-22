//! Port of the pure decisions in `src/main/rendererCors.js`.
//!
//! Caller boundary: Electron's session hooks, frame objects, and
//! `isOpenTubeXUrl` stay with the caller, which names each frame
//! by an identity it keeps stable for that frame, says whether it
//! is the main frame and an app URL, and applies the headers this
//! policy returns. The cases mirror
//! `tests/unit/renderer-cors.test.mjs`.

use std::collections::HashMap;

/// A request header value as Electron's record holds it: one
/// string, several, or `null`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderValue {
    Single(String),
    Multiple(Vec<String>),
    Null,
}

/// Request headers in their record order.
pub type RequestHeaders = Vec<(String, HeaderValue)>;

/// Response headers in their record order, each with its values.
pub type ResponseHeaders = Vec<(String, Vec<String>)>;

/// Reads a header case-insensitively directly from the record,
/// joining several values; a `null` value reads as missing, and
/// the first matching name decides.
pub fn read_header(headers: Option<&RequestHeaders>, lower_name: &str) -> Option<String> {
    for (key, value) in headers? {
        if key.len() == lower_name.len() && key.to_lowercase() == lower_name {
            return match value {
                HeaderValue::Null => None,
                HeaderValue::Single(value) => Some(value.clone()),
                HeaderValue::Multiple(values) => Some(values.join(", ")),
            };
        }
    }
    None
}

/// The frame a request or response belongs to, as the caller
/// reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Identity of the frame object; the same frame keeps it.
    pub id: u64,
    pub url: String,
    /// Whether it is its web contents' main frame.
    pub is_main_frame: bool,
    /// Whether `isOpenTubeXUrl` accepts its URL.
    pub is_app_url: bool,
}

#[derive(Clone, Debug)]
struct RememberedRequest {
    frame_id: u64,
    origin: String,
    authenticated: bool,
    method: Option<String>,
    headers: Option<String>,
    redirect_url: Option<String>,
}

/// What `allowResponse` answers: replacement response headers,
/// and a synthetic status line for a CORS preflight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorsResponse {
    pub headers: ResponseHeaders,
    pub status_line: Option<&'static str>,
}

/// Grants the renderer CORS access as a native API client,
/// without granting the same access to embedded pages and
/// sandboxes: only requests remembered from the app's main frame
/// with the app's own origin are answered.
#[derive(Default)]
pub struct RendererCors {
    requests: HashMap<u64, RememberedRequest>,
    last_frame_url: Option<String>,
    last_app_origin: Option<String>,
}

impl RendererCors {
    pub fn new() -> Self {
        Self::default()
    }

    /// `rememberRequest`, reading the origin from the request
    /// headers.
    pub fn remember_request(
        &mut self,
        id: u64,
        frame: Option<&Frame>,
        method: &str,
        url: &str,
        request_headers: &RequestHeaders,
    ) {
        let origin = read_header(Some(request_headers), "origin");
        self.remember_with_origin(id, frame, method, url, request_headers, origin);
    }

    /// `rememberRequest` with the origin the caller checked
    /// before the renderer could change it, while the final
    /// credentials are read from the headers as sent.
    pub fn remember_request_with_origin(
        &mut self,
        id: u64,
        frame: Option<&Frame>,
        method: &str,
        url: &str,
        request_headers: &RequestHeaders,
        origin: Option<&str>,
    ) {
        self.remember_with_origin(
            id,
            frame,
            method,
            url,
            request_headers,
            origin.map(str::to_string),
        );
    }

    fn remember_with_origin(
        &mut self,
        id: u64,
        frame: Option<&Frame>,
        method: &str,
        url: &str,
        request_headers: &RequestHeaders,
        origin: Option<String>,
    ) {
        let (Some(origin), Some(frame)) = (origin.filter(|origin| !origin.is_empty()), frame)
        else {
            self.requests.remove(&id);
            return;
        };
        if !frame.is_main_frame || !frame.is_app_url {
            self.requests.remove(&id);
            return;
        }

        let app_origin = if self.last_frame_url.as_deref() == Some(frame.url.as_str()) {
            self.last_app_origin.clone().unwrap_or_default()
        } else {
            let app_origin = origin_of(&frame.url);
            self.last_frame_url = Some(frame.url.clone());
            self.last_app_origin = Some(app_origin.clone());
            app_origin
        };
        // Chromium changes Origin to null on a cross-origin
        // redirect. Only accept that for a request already
        // authorized for this exact frame, or for the preflight
        // Chromium sends to its redirect target under a new
        // request ID.
        let mut redirected = false;
        if origin == "null" {
            if self
                .requests
                .get(&id)
                .is_some_and(|request| request.frame_id == frame.id)
            {
                redirected = true;
            } else if method == "OPTIONS" {
                redirected = self.requests.values().any(|request| {
                    request.frame_id == frame.id && request.redirect_url.as_deref() == Some(url)
                });
            }
        }
        if origin != app_origin && !redirected {
            self.requests.remove(&id);
            return;
        }

        let preflight = method == "OPTIONS";
        self.requests.insert(
            id,
            RememberedRequest {
                frame_id: frame.id,
                origin,
                authenticated: read_header(Some(request_headers), "authorization").is_some(),
                method: preflight
                    .then(|| read_header(Some(request_headers), "access-control-request-method"))
                    .flatten(),
                headers: preflight
                    .then(|| read_header(Some(request_headers), "access-control-request-headers"))
                    .flatten(),
                redirect_url: None,
            },
        );
    }

    /// `allowResponse`: `None` leaves the response as it was.
    pub fn allow_response(
        &self,
        id: u64,
        frame: Option<&Frame>,
        response_headers: Option<&ResponseHeaders>,
    ) -> Option<CorsResponse> {
        let request = self.requests.get(&id)?;
        let frame = frame?;
        if request.frame_id != frame.id || !frame.is_main_frame || !frame.is_app_url {
            return None;
        }

        // Replace existing grants instead of emitting conflicting
        // duplicate headers.
        let mut headers: ResponseHeaders = Vec::new();
        if let Some(source) = response_headers {
            for (name, values) in source {
                if !is_access_control_grant(name) {
                    set_header(&mut headers, &name.to_lowercase(), values.clone());
                }
            }
        }
        set_header(
            &mut headers,
            "access-control-allow-origin",
            vec![request.origin.clone()],
        );
        set_header(
            &mut headers,
            "access-control-allow-credentials",
            vec!["true".to_string()],
        );
        let mut vary = get_header(&headers, "vary").cloned().unwrap_or_default();
        vary.push("Origin".to_string());
        set_header(&mut headers, "vary", vary);
        let exposed = headers
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| *name != "set-cookie" && *name != "set-cookie2")
            .collect::<Vec<_>>()
            .join(", ");
        set_header(&mut headers, "access-control-expose-headers", vec![exposed]);

        if request.origin == "null" || request.authenticated {
            // Do not reuse opaque-origin grants or account data
            // after credentials change.
            set_header(&mut headers, "cache-control", vec!["no-store".to_string()]);
        }

        if let Some(method) = &request.method {
            set_header(
                &mut headers,
                "access-control-allow-methods",
                vec![method.clone()],
            );
            if let Some(request_headers) = &request.headers {
                set_header(
                    &mut headers,
                    "access-control-allow-headers",
                    vec![request_headers.clone()],
                );
            }
            // Native APIs need not implement OPTIONS. Only a
            // browser-generated CORS preflight gets a synthetic
            // success; actual API error statuses survive.
            return Some(CorsResponse {
                headers,
                status_line: Some("HTTP/1.1 204 No Content"),
            });
        }

        Some(CorsResponse {
            headers,
            status_line: None,
        })
    }

    /// `rememberRedirect`: where a remembered request was sent.
    pub fn remember_redirect(&mut self, id: u64, redirect_url: &str) {
        if let Some(request) = self.requests.get_mut(&id) {
            request.redirect_url = Some(redirect_url.to_string());
        }
    }

    /// `forgetRequest`: the request is done, grant and all.
    pub fn forget_request(&mut self, id: u64) {
        self.requests.remove(&id);
    }
}

/// `protocol//host` of a frame URL, as `new URL` splits it.
fn origin_of(url: &str) -> String {
    match url.split_once("://") {
        Some((protocol, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            format!("{protocol}://{host}")
        }
        None => match url.split_once(':') {
            // A scheme without slashes, such as `app:bundle`.
            Some((protocol, rest)) => {
                let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
                format!("{protocol}://{host}")
            }
            None => url.to_string(),
        },
    }
}

/// Whether a response header is an existing CORS grant, matching
/// `/^access-control-(allow|expose)-/i`.
fn is_access_control_grant(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with("access-control-allow-") || lower.starts_with("access-control-expose-")
}

/// Sets a header as a JavaScript object would: an existing name
/// keeps its place, a new one goes last.
fn set_header(headers: &mut ResponseHeaders, name: &str, values: Vec<String>) {
    if let Some((_, existing)) = headers.iter_mut().find(|(key, _)| key == name) {
        *existing = values;
    } else {
        headers.push((name.to_string(), values));
    }
}

fn get_header<'a>(headers: &'a ResponseHeaders, name: &str) -> Option<&'a Vec<String>> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, values)| values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_frame() -> Frame {
        Frame {
            id: 1,
            url: "app://bundle/index.html#/watch/example".to_string(),
            is_main_frame: true,
            is_app_url: true,
        }
    }

    fn headers(pairs: &[(&str, &str)]) -> RequestHeaders {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), HeaderValue::Single(value.to_string())))
            .collect()
    }

    fn response_headers() -> ResponseHeaders {
        vec![
            ("Content-Range".to_string(), vec!["bytes 0-3/4".to_string()]),
            ("Set-Cookie".to_string(), vec!["synthetic=1".to_string()]),
            (
                "Access-Control-Allow-Origin".to_string(),
                vec!["https://youtube.com".to_string()],
            ),
        ]
    }

    fn remembered() -> (RendererCors, Frame) {
        let mut policy = RendererCors::new();
        let frame = app_frame();
        policy.remember_request(
            1,
            Some(&frame),
            "GET",
            "https://example.com/",
            &headers(&[("Origin", "app://bundle")]),
        );
        (policy, frame)
    }

    fn header<'a>(response: &'a CorsResponse, name: &str) -> Option<&'a Vec<String>> {
        get_header(&response.headers, name)
    }

    #[test]
    fn grants_only_the_app_origin_and_exposes_metadata() {
        let (policy, frame) = remembered();
        let result = policy
            .allow_response(1, Some(&frame), Some(&response_headers()))
            .expect("grant");
        assert_eq!(result.status_line, None);
        assert_eq!(
            header(&result, "access-control-allow-origin"),
            Some(&vec!["app://bundle".to_string()])
        );
        assert_eq!(header(&result, "Access-Control-Allow-Origin"), None);
        assert_eq!(
            header(&result, "content-range"),
            Some(&vec!["bytes 0-3/4".to_string()])
        );
        assert_eq!(
            header(&result, "access-control-allow-credentials"),
            Some(&vec!["true".to_string()])
        );
        let exposed = &header(&result, "access-control-expose-headers").expect("exposed")[0];
        assert!(exposed.contains("content-range"), "{exposed}");
        assert!(!exposed.contains("set-cookie"), "{exposed}");
        assert_eq!(header(&result, "vary"), Some(&vec!["Origin".to_string()]));
    }

    #[test]
    fn foreign_frames_and_spoofed_origins_get_nothing() {
        let frame = app_frame();
        let cases: Vec<(Option<Frame>, RequestHeaders)> = vec![
            (None, headers(&[("Origin", "app://bundle")])),
            (
                Some(Frame {
                    is_main_frame: false,
                    ..frame.clone()
                }),
                headers(&[("Origin", "app://bundle")]),
            ),
            (
                Some(Frame {
                    is_app_url: false,
                    ..frame.clone()
                }),
                headers(&[("Origin", "app://bundle")]),
            ),
            (
                Some(frame.clone()),
                headers(&[("Origin", "https://foreign.example")]),
            ),
            (Some(frame.clone()), headers(&[("Origin", "null")])),
            (Some(frame.clone()), headers(&[])),
        ];
        for (case_frame, request_headers) in cases {
            let mut policy = RendererCors::new();
            policy.remember_request(
                1,
                case_frame.as_ref(),
                "GET",
                "https://example.com/",
                &request_headers,
            );
            assert_eq!(
                policy.allow_response(1, case_frame.as_ref(), Some(&response_headers())),
                None
            );
        }
    }

    #[test]
    fn navigating_away_revokes_the_grant() {
        let (policy, frame) = remembered();
        let navigated = Frame {
            is_app_url: false,
            ..frame.clone()
        };
        assert_eq!(
            policy.allow_response(1, Some(&navigated), Some(&response_headers())),
            None
        );
        assert_eq!(
            policy.allow_response(1, None, Some(&response_headers())),
            None
        );
        let other = Frame {
            id: 2,
            ..frame.clone()
        };
        assert_eq!(
            policy.allow_response(1, Some(&other), Some(&response_headers())),
            None
        );
    }

    #[test]
    fn preflights_answer_without_masking_api_errors() {
        let mut policy = RendererCors::new();
        let frame = app_frame();
        policy.remember_request(
            1,
            Some(&frame),
            "OPTIONS",
            "https://example.com/",
            &headers(&[
                ("origin", "app://bundle"),
                ("access-control-request-method", "PUT"),
                (
                    "access-control-request-headers",
                    "authorization, content-type",
                ),
            ]),
        );
        let result = policy
            .allow_response(1, Some(&frame), Some(&response_headers()))
            .expect("preflight");
        assert_eq!(result.status_line, Some("HTTP/1.1 204 No Content"));
        assert_eq!(
            header(&result, "access-control-allow-methods"),
            Some(&vec!["PUT".to_string()])
        );
        assert_eq!(
            header(&result, "access-control-allow-headers"),
            Some(&vec!["authorization, content-type".to_string()])
        );

        // An ordinary OPTIONS request is no preflight.
        for method in ["PUT", "OPTIONS"] {
            policy.remember_request(
                1,
                Some(&frame),
                method,
                "https://example.com/",
                &headers(&[("Origin", "app://bundle")]),
            );
            let result = policy
                .allow_response(1, Some(&frame), Some(&response_headers()))
                .expect("grant");
            assert_eq!(result.status_line, None, "{method}");
        }
    }

    #[test]
    fn opaque_redirect_origins_only_for_existing_requests() {
        let (mut policy, frame) = remembered();
        policy.remember_request(
            1,
            Some(&frame),
            "GET",
            "https://example.com/",
            &headers(&[("Origin", "null")]),
        );
        let result = policy
            .allow_response(1, Some(&frame), Some(&response_headers()))
            .expect("redirect grant");
        assert_eq!(
            header(&result, "access-control-allow-origin"),
            Some(&vec!["null".to_string()])
        );
        assert_eq!(
            header(&result, "cache-control"),
            Some(&vec!["no-store".to_string()])
        );

        policy.forget_request(1);
        assert_eq!(
            policy.allow_response(1, Some(&frame), Some(&response_headers())),
            None
        );
        policy.remember_request(
            1,
            Some(&frame),
            "GET",
            "https://example.com/",
            &headers(&[("Origin", "null")]),
        );
        assert_eq!(
            policy.allow_response(1, Some(&frame), Some(&response_headers())),
            None
        );
    }

    #[test]
    fn the_redirect_targets_preflight_is_answered() {
        let redirect = "https://www.google.com/sorry/index";
        let preflight = |url: &str, method: &str, forget: bool| {
            let (mut policy, frame) = remembered();
            policy.remember_redirect(1, redirect);
            if forget {
                policy.forget_request(1);
            }
            policy.remember_request(
                2,
                Some(&frame),
                method,
                url,
                &headers(&[
                    ("Origin", "null"),
                    ("Access-Control-Request-Method", "GET"),
                    ("Access-Control-Request-Headers", "x-cookie"),
                ]),
            );
            policy.allow_response(2, Some(&frame), Some(&response_headers()))
        };
        let result = preflight(redirect, "OPTIONS", false).expect("preflight");
        assert_eq!(result.status_line, Some("HTTP/1.1 204 No Content"));
        assert_eq!(
            header(&result, "access-control-allow-origin"),
            Some(&vec!["null".to_string()])
        );
        assert_eq!(
            header(&result, "access-control-allow-headers"),
            Some(&vec!["x-cookie".to_string()])
        );
        assert_eq!(
            preflight("https://foreign.example/", "OPTIONS", false),
            None
        );
        assert_eq!(preflight(redirect, "GET", false), None);
        assert_eq!(preflight(redirect, "OPTIONS", true), None);
    }

    #[test]
    fn authorization_disables_caching_and_keeps_the_checked_origin() {
        let frame = app_frame();
        for name in ["Authorization", "authorization"] {
            let mut policy = RendererCors::new();
            policy.remember_request_with_origin(
                1,
                Some(&frame),
                "GET",
                "https://example.com/",
                &headers(&[
                    ("Origin", "https://www.youtube.com"),
                    (name, "test-account"),
                ]),
                Some("app://bundle"),
            );
            let mut source = response_headers();
            source.push((
                "Cache-Control".to_string(),
                vec!["public, max-age=3600".to_string()],
            ));
            let result = policy
                .allow_response(1, Some(&frame), Some(&source))
                .expect("grant");
            assert_eq!(
                header(&result, "cache-control"),
                Some(&vec!["no-store".to_string()]),
                "{name}"
            );
            assert_eq!(
                header(&result, "access-control-allow-origin"),
                Some(&vec!["app://bundle".to_string()])
            );
        }
        // Without credentials, the response cache stands.
        let (policy, frame) = remembered();
        let mut source = response_headers();
        source.push((
            "Cache-Control".to_string(),
            vec!["public, max-age=3600".to_string()],
        ));
        let result = policy
            .allow_response(1, Some(&frame), Some(&source))
            .expect("grant");
        assert_eq!(
            header(&result, "cache-control"),
            Some(&vec!["public, max-age=3600".to_string()])
        );
    }

    #[test]
    fn headers_read_case_insensitively_and_join() {
        let record = vec![
            (
                "X-Thing".to_string(),
                HeaderValue::Multiple(vec!["a".to_string(), "b".to_string()]),
            ),
            ("x-null".to_string(), HeaderValue::Null),
        ];
        assert_eq!(
            read_header(Some(&record), "x-thing"),
            Some("a, b".to_string())
        );
        assert_eq!(read_header(Some(&record), "x-null"), None);
        assert_eq!(read_header(Some(&record), "x-missing"), None);
        assert_eq!(read_header(None, "x-thing"), None);
    }
}
