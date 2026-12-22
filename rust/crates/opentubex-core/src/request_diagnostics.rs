//! Port of `src/renderer/helpers/api/requestDiagnostics.js`.
//! Tests mirror `tests/unit/request-diagnostics.test.mjs`.
//! The caller owns the document visibility listener and clock: it hands
//! the error in as an [`ErrorInfo`] and the lifecycle inputs as values.
//! Sanitizing never exposes request secrets: URL details, authorization
//! and cookie headers, credential fields and request bodies are redacted.

const RESUME_WINDOW_MS: f64 = 5000.0;
const MAX_MESSAGE_CHARS: usize = 500;

/// An error as the diagnostics read it. `is_syntax_error` covers the
/// error itself, `cause_is_syntax_error` its `cause`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrorInfo {
    pub name: Option<String>,
    pub code: Option<String>,
    pub message: String,
    pub status: Option<i64>,
    pub is_syntax_error: bool,
    pub cause_is_syntax_error: bool,
}

impl ErrorInfo {
    pub fn message(message: &str) -> Self {
        Self {
            message: message.to_string(),
            ..Self::default()
        }
    }
}

/// A connection that broke before its response arrived, such as a
/// kept-alive one that the server or the Android proxy relay already
/// closed. TLS sockets report it too, so it must not count as a TLS
/// failure. Includes an HTTP/2 stream the server refused, which it
/// never processed. (The JavaScript `BROKEN_CONNECTION_ERROR` pattern.)
pub fn is_broken_connection_error(message: &str) -> bool {
    let message = message.to_lowercase();
    [
        "unexpected end of stream",
        "connection reset",
        "broken pipe",
        "connection abort",
        "refused_stream",
    ]
    .iter()
    .any(|needle| message.contains(needle))
}

fn strip_url_details(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut result = String::new();
    let mut rest = value;
    let mut rest_lower = lower.as_str();
    loop {
        let found = ["https://", "http://"]
            .iter()
            .filter_map(|scheme| rest_lower.find(scheme).map(|at| (at, scheme.len())))
            .min_by_key(|(at, _)| *at);
        let Some((at, scheme_len)) = found else {
            result.push_str(rest);
            return result;
        };
        result.push_str(&rest[..at]);
        let url = &rest[at..];
        let end = url
            .find(|c: char| c.is_whitespace() || c == ')')
            .unwrap_or(url.len());
        result.push_str(&url_origin(&url[..end], scheme_len));
        rest = &url[end..];
        rest_lower = &rest_lower[at + end..];
    }
}

/// The `origin` of a URL, or `<url>` when it does not parse.
fn url_origin(url: &str, scheme_len: usize) -> String {
    let scheme = url[..scheme_len - 3].to_lowercase();
    let authority = url[scheme_len..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    if host_port.is_empty() || host_port.chars().any(|c| c.is_control()) {
        return "<url>".to_string();
    }
    let host_port = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            let port: u32 = port.parse().unwrap_or(0);
            if (scheme == "https" && port == 443) || (scheme == "http" && port == 80) {
                host.to_lowercase()
            } else {
                format!("{}:{}", host.to_lowercase(), port)
            }
        }
        Some((_, port)) if !port.is_empty() => return "<url>".to_string(),
        _ => host_port.to_lowercase(),
    };
    format!("{scheme}://{host_port}")
}

/// Replaces `name: <rest of line>` (case-insensitive, word boundary)
/// with `replacement`, for every occurrence.
fn redact_header(value: &str, names: &[&str], replacement: &str) -> String {
    let lower = value.to_lowercase();
    let mut result = String::new();
    let mut index = 0;
    while index < value.len() {
        let found = names
            .iter()
            .filter_map(|name| lower[index..].find(name).map(|at| (index + at, name.len())))
            .filter(|(at, len)| {
                word_boundary_before(value, *at)
                    && value[at + len..]
                        .trim_start_matches([' ', '\t'])
                        .starts_with(':')
            })
            .min_by_key(|(at, _)| *at);
        let Some((at, len)) = found else {
            result.push_str(&value[index..]);
            break;
        };
        result.push_str(&value[index..at]);
        result.push_str(replacement);
        let line_end = value[at + len..]
            .find(['\r', '\n'])
            .map(|end| at + len + end)
            .unwrap_or(value.len());
        index = line_end;
    }
    result
}

fn word_boundary_before(value: &str, at: usize) -> bool {
    at == 0
        || !value[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// `Bearer <token>` / `Basic <token>` keep the scheme word as written.
fn redact_bearer_basic(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut result = String::new();
    let mut index = 0;
    while index < value.len() {
        let found = ["bearer", "basic"]
            .iter()
            .filter_map(|name| lower[index..].find(name).map(|at| (index + at, name.len())))
            .filter(|(at, len)| {
                word_boundary_before(value, *at) && value[at + len..].starts_with([' ', '\t'])
            })
            .min_by_key(|(at, _)| *at);
        let Some((at, len)) = found else {
            result.push_str(&value[index..]);
            break;
        };
        let token_start = at + len + value[at + len..].len()
            - value[at + len..].trim_start_matches([' ', '\t']).len();
        let token_len = value[token_start..]
            .chars()
            .take_while(|c| {
                c.is_alphanumeric() || matches!(c, '.' | '_' | '~' | '+' | '/' | '=' | '-')
            })
            .map(char::len_utf8)
            .sum::<usize>();
        if token_len == 0 {
            result.push_str(&value[index..at + len]);
            index = at + len;
            continue;
        }
        result.push_str(&value[index..at + len]);
        result.push_str(" <redacted>");
        index = token_start + token_len;
    }
    result
}

const CREDENTIAL_KEYS: &[&str] = &[
    "access_token",
    "access-token",
    "accesstoken",
    "refresh_token",
    "refresh-token",
    "refreshtoken",
    "id_token",
    "id-token",
    "idtoken",
    "api_key",
    "api-key",
    "apikey",
    "client_secret",
    "client-secret",
    "clientsecret",
    "password",
    "secret",
    "token",
];

/// `key=value`, `key: "value"` and friends keep only the key.
fn redact_credential_fields(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut result = String::new();
    let mut index = 0;
    while index < value.len() {
        let mut best: Option<(usize, usize, usize)> = None; // (at, key len, value end)
        for key in CREDENTIAL_KEYS {
            let mut search = index;
            while let Some(at) = lower[search..].find(key).map(|at| search + at) {
                if word_boundary_before(value, at) {
                    let mut rest = &value[at + key.len()..];
                    if rest.starts_with(['"', '\'']) {
                        rest = &rest[1..];
                    }
                    let rest = rest.trim_start_matches([' ', '\t']);
                    if let Some(rest) = rest.strip_prefix([':', '=']) {
                        let rest = rest.trim_start_matches([' ', '\t']);
                        let value_len = if let Some(quoted) = rest.strip_prefix('"') {
                            quoted.find('"').map(|end| end + 2)
                        } else if let Some(quoted) = rest.strip_prefix('\'') {
                            quoted.find('\'').map(|end| end + 2)
                        } else {
                            Some(
                                rest.find(|c: char| {
                                    c.is_whitespace() || matches!(c, ',' | ';' | '&' | '}')
                                })
                                .unwrap_or(rest.len()),
                            )
                        };
                        if let Some(value_len) = value_len.filter(|len| *len > 0) {
                            let value_end = value.len() - rest.len() + value_len;
                            let candidate = (at, key.len(), value_end);
                            if best.is_none_or(|current| {
                                candidate.0 < current.0
                                    || (candidate.0 == current.0 && candidate.1 > current.1)
                            }) {
                                best = Some(candidate);
                            }
                            break;
                        }
                    }
                }
                search = at + key.len();
            }
        }
        let Some((at, key_len, value_end)) = best else {
            result.push_str(&value[index..]);
            break;
        };
        result.push_str(&value[index..at + key_len]);
        result.push_str("=<redacted>");
        index = value_end;
    }
    result
}

/// `request body=<rest of line>` keeps only the label.
fn redact_request_body(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut result = String::new();
    let mut index = 0;
    while index < value.len() {
        let found = lower[index..]
            .find("request")
            .map(|at| index + at)
            .filter(|at| {
                word_boundary_before(value, *at)
                    && lower[at + "request".len()..]
                        .trim_start_matches([' ', '\t'])
                        .starts_with("body")
            });
        let Some(at) = found else {
            result.push_str(&value[index..]);
            break;
        };
        let after_body = at
            + "request".len()
            + (lower[at + "request".len()..].len()
                - lower[at + "request".len()..]
                    .trim_start_matches([' ', '\t'])
                    .len())
            + "body".len();
        let rest = value[after_body..].trim_start_matches([' ', '\t']);
        if !rest.starts_with([':', '=']) {
            result.push_str(&value[index..at + "request".len()]);
            index = at + "request".len();
            continue;
        }
        result.push_str(&value[index..at]);
        result.push_str("request body=<redacted>");
        index = value[after_body..]
            .find(['\r', '\n'])
            .map(|end| after_body + end)
            .unwrap_or(value.len());
    }
    result
}

/// The error message with URL details and secrets removed, capped at
/// 500 characters (the JavaScript cap counts UTF-16 code units).
pub fn sanitize_request_error_message(error: &ErrorInfo) -> String {
    let sanitized = strip_url_details(&error.message);
    let sanitized = redact_header(&sanitized, &["authorization"], "Authorization: <redacted>");
    let sanitized = redact_bearer_basic(&sanitized);
    let sanitized = redact_header(&sanitized, &["set-cookie", "cookie"], "Cookie: <redacted>");
    let sanitized = redact_credential_fields(&sanitized);
    let sanitized = redact_request_body(&sanitized);
    sanitized.chars().take(MAX_MESSAGE_CHARS).collect()
}

fn contains_word(signature: &str, words: &[&str]) -> bool {
    words.iter().any(|word| {
        signature.match_indices(word).any(|(at, _)| {
            word_boundary_before(signature, at)
                && signature[at + word.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
        })
    })
}

/// `http 503`, `status: 503` or `status code 503` in the signature.
fn mentions_http_status(signature: &str) -> bool {
    let bytes = signature.as_bytes();
    let digits_at = |at: usize| {
        at + 3 <= bytes.len()
            && bytes[at..at + 3].iter().all(|byte| byte.is_ascii_digit())
            && word_boundary_before(signature, at)
            && signature[at + 3..]
                .chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    };
    for (at, _) in signature.match_indices("http") {
        let rest = signature[at + 4..].trim_start_matches([' ', '\t']);
        if word_boundary_before(signature, at) && digits_at(signature.len() - rest.len()) {
            return true;
        }
    }
    for (at, _) in signature.match_indices("status") {
        if !word_boundary_before(signature, at) {
            continue;
        }
        let mut rest = signature[at + 6..].trim_start_matches([' ', '\t']);
        if let Some(after_code) = rest.strip_prefix("code") {
            rest = after_code;
        }
        let rest = rest.trim_start_matches([' ', '\t', ':']);
        if digits_at(signature.len() - rest.len()) {
            return true;
        }
    }
    false
}

/// The failure kind: `cancellation`, `parsing`, `background restriction`,
/// `http`, `tls`, `network` or `api`, checked in the JavaScript order.
pub fn classify_request_failure(error: &ErrorInfo) -> &'static str {
    let name = error.name.as_deref().unwrap_or("");
    let code = error.code.as_deref().unwrap_or("");
    let signature = format!("{name} {code} {}", error.message).to_lowercase();

    if name == "AbortError" {
        return "cancellation";
    }
    // A JSON parse error quotes the response, which can contain any
    // words, and the translated message that wraps one, and its
    // instance URL, can too.
    if error.is_syntax_error || error.cause_is_syntax_error {
        return "parsing";
    }
    if ["cancel", "aborted", "err_canceled"]
        .iter()
        .any(|needle| signature.contains(needle))
    {
        return "cancellation";
    }
    if code == "LOCAL_ACCESS_DENIED" {
        return "api";
    }
    if signature.contains("foregroundservicestartnotallowed")
        || signature.contains("backgroundservicestartnotallowed")
        || background_restriction(&signature)
    {
        return "background restriction";
    }
    if error
        .status
        .is_some_and(|status| (100..=599).contains(&status))
        || mentions_http_status(&signature)
    {
        return "http";
    }
    if is_broken_connection_error(&error.message) {
        return "network";
    }
    if ["ssl", "tls", "certificate", "certpath", "handshake"]
        .iter()
        .any(|needle| signature.contains(needle))
    {
        return "tls";
    }
    if ["json", "parse", "parsing", "unexpected token"]
        .iter()
        .any(|needle| signature.contains(needle))
    {
        return "parsing";
    }
    if [
        "unknownhost",
        "unable to resolve host",
        "gai",
        "addrinfo",
        "eai_",
        "dns",
        "network",
        "socket",
        "timeout",
        "timed out",
        "connect",
        "failed to fetch",
        "load failed",
    ]
    .iter()
    .any(|needle| signature.contains(needle))
        || contains_word(
            &signature,
            &[
                "enotfound",
                "etimedout",
                "econnreset",
                "econnrefused",
                "enetunreach",
                "ehostunreach",
            ],
        )
    {
        return "network";
    }
    "api"
}

/// `(foreground|background) service|execution ... not allowed|restrict`.
fn background_restriction(signature: &str) -> bool {
    for subject in [
        "foreground service",
        "background service",
        "background execution",
    ] {
        if let Some(at) = signature.find(subject) {
            let rest = &signature[at + subject.len()..];
            let line = rest.split('\n').next().unwrap_or("");
            if line.contains("not allowed") || line.contains("restrict") {
                return true;
            }
        }
    }
    false
}

/// Where the app was in its lifecycle when the request ran. `visible_at`
/// is when it last became visible, in epoch milliseconds.
pub fn classify_request_lifecycle(
    visibility_state: &str,
    visible_at: f64,
    now: f64,
) -> &'static str {
    if visibility_state == "hidden" {
        return "background";
    }
    if now - visible_at <= RESUME_WINDOW_MS {
        return "resume";
    }
    "foreground"
}

/// One request diagnostic, ready to log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestDiagnostic {
    pub category: String,
    pub backend: String,
    pub lifecycle: String,
    pub failure: &'static str,
    pub code: Option<String>,
    pub message: String,
}

pub fn build_request_diagnostic(
    error: &ErrorInfo,
    category: &str,
    backend: &str,
    lifecycle: &str,
) -> RequestDiagnostic {
    let code = match (&error.code, &error.name) {
        (Some(code), _) if !code.is_empty() => Some(code.clone()),
        (_, Some(name)) if name != "Error" => Some(name.clone()),
        _ => None,
    };
    RequestDiagnostic {
        category: category.to_string(),
        backend: backend.to_string(),
        lifecycle: lifecycle.to_string(),
        failure: classify_request_failure(error),
        code,
        message: sanitize_request_error_message(error),
    }
}

pub fn format_request_diagnostic(diagnostic: &RequestDiagnostic) -> String {
    let mut parts = vec![
        format!("request={}", diagnostic.category),
        format!("backend={}", diagnostic.backend),
        format!("lifecycle={}", diagnostic.lifecycle),
        format!("failure={}", diagnostic.failure),
    ];
    if let Some(code) = &diagnostic.code {
        parts.push(format!("code={code}"));
    }
    parts.push(format!("message={}", diagnostic.message));
    parts.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_request_failures_without_exposing_request_secrets() {
        let error = ErrorInfo {
            code: Some("UnknownHostException".into()),
            ..ErrorInfo::message(
                "Unable to resolve https://example.test/path?token=token-secret with Authorization: Bearer bearer-secret",
            )
        };
        assert_eq!(
            build_request_diagnostic(&error, "subscription videos", "local API", "resume"),
            RequestDiagnostic {
                category: "subscription videos".into(),
                backend: "local API".into(),
                lifecycle: "resume".into(),
                failure: "network",
                code: Some("UnknownHostException".into()),
                message: "Unable to resolve https://example.test with Authorization: <redacted>"
                    .into(),
            }
        );
    }

    #[test]
    fn distinguishes_http_tls_parsing_cancellation_and_api_failures() {
        let classify = |error: ErrorInfo| classify_request_failure(&error);
        assert_eq!(
            classify(ErrorInfo {
                status: Some(503),
                ..ErrorInfo::default()
            }),
            "http"
        );
        assert_eq!(
            classify(ErrorInfo {
                code: Some("SSLHandshakeException".into()),
                ..ErrorInfo::default()
            }),
            "tls"
        );
        assert_eq!(
            classify(ErrorInfo {
                name: Some("TypeError".into()),
                ..ErrorInfo::message("Failed to fetch")
            }),
            "network"
        );
        assert_eq!(
            classify(ErrorInfo::message("android_getaddrinfo failed: EAI_NODATA")),
            "network"
        );
        assert_eq!(
            classify(ErrorInfo {
                code: Some("ForegroundServiceStartNotAllowedException".into()),
                ..ErrorInfo::default()
            }),
            "background restriction"
        );
        assert_eq!(
            classify(ErrorInfo {
                name: Some("SyntaxError".into()),
                is_syntax_error: true,
                ..ErrorInfo::message("Unexpected token")
            }),
            "parsing"
        );
        assert_eq!(
            classify(ErrorInfo {
                name: Some("SyntaxError".into()),
                is_syntax_error: true,
                ..ErrorInfo::message("Unexpected token 'b', \"broken pipe\" is not valid JSON")
            }),
            "parsing"
        );
        assert_eq!(
            classify(ErrorInfo {
                name: Some("AbortError".into()),
                ..ErrorInfo::default()
            }),
            "cancellation"
        );
        assert_eq!(
            classify(ErrorInfo {
                status: Some(0),
                ..ErrorInfo::default()
            }),
            "api"
        );
        assert_eq!(
            classify(ErrorInfo::message("API rejected the request")),
            "api"
        );
    }

    #[test]
    fn redacts_credential_fields_cookies_and_request_bodies() {
        let sanitized = sanitize_request_error_message(&ErrorInfo::message(
            "Cookie: SID=cookie-secret\ntoken=token-secret api_key=key-secret\nrequest body={\"password\":\"body-secret\"}",
        ));
        for secret in ["cookie-secret", "token-secret", "key-secret", "body-secret"] {
            assert!(
                !sanitized.contains(secret),
                "{secret} leaked in {sanitized}"
            );
        }
        assert!(sanitized.contains("Cookie: <redacted>"), "{sanitized}");
        assert!(sanitized.contains("token=<redacted>"), "{sanitized}");
        assert!(sanitized.contains("api_key=<redacted>"), "{sanitized}");
        assert!(sanitized.contains("request body=<redacted>"), "{sanitized}");

        assert_eq!(
            sanitize_request_error_message(&ErrorInfo::message(
                "Authorization: Basic basic-secret with spaces"
            )),
            "Authorization: <redacted>"
        );
    }

    #[test]
    fn classifies_native_download_transport_codes_without_relying_on_their_messages() {
        for code in [
            "UnknownHostException",
            "ENOTFOUND",
            "ETIMEDOUT",
            "ECONNRESET",
            "ECONNREFUSED",
            "ENETUNREACH",
            "EHOSTUNREACH",
        ] {
            assert_eq!(
                classify_request_failure(&ErrorInfo {
                    code: Some(code.into()),
                    ..ErrorInfo::message("Download failed")
                }),
                "network",
                "{code}"
            );
        }
        assert_eq!(
            classify_request_failure(&ErrorInfo::message(
                "Unable to resolve host \"api.github.com\""
            )),
            "network"
        );
        assert_eq!(
            classify_request_failure(&ErrorInfo {
                code: Some("FileNotFoundException".into()),
                ..ErrorInfo::message("Missing feed")
            }),
            "api"
        );
    }
}
