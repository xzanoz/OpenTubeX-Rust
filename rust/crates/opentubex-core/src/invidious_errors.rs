//! Invidious and Yattee API error formatting, ported from
//! `src/renderer/helpers/api/invidiousErrors.js`, with the failure
//! classification of `requestDiagnostics.js` and the recoverable-network
//! check of `networkRecovery.js` that its tests exercise.
//!
//! Errors are plain values here: the caller describes the caught error, and
//! a formatted error keeps it as its cause. Translation is the caller's.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApiError {
    pub name: String,
    pub message: String,
    pub code: Option<String>,
    pub status: Option<i64>,
    pub is_syntax_error: bool,
    /// Marked with [`mark_non_network_error`] (the JavaScript `WeakSet`).
    pub non_network: bool,
    pub cause: Option<Box<ApiError>>,
}

impl ApiError {
    pub fn new(name: &str, message: &str) -> Self {
        Self {
            name: name.to_string(),
            message: message.to_string(),
            ..Default::default()
        }
    }
}

/// How a request failure is classified, as in `classifyRequestFailure`.
pub fn classify_request_failure(error: &ApiError) -> &'static str {
    let signature = format!(
        "{} {} {}",
        error.name,
        error.code.as_deref().unwrap_or(""),
        error.message
    )
    .to_lowercase();
    let contains = |needles: &[&str]| needles.iter().any(|needle| signature.contains(needle));

    if error.name == "AbortError" {
        return "cancellation";
    }
    // A JSON parse error quotes the response, which can contain any words,
    // and the translated message that wraps one, and its instance URL, can too.
    if error.is_syntax_error
        || error
            .cause
            .as_deref()
            .is_some_and(|cause| cause.is_syntax_error)
    {
        return "parsing";
    }
    if contains(&["cancel", "aborted", "err_canceled"]) {
        return "cancellation";
    }
    if error.code.as_deref() == Some("LOCAL_ACCESS_DENIED") {
        return "api";
    }
    if contains(&[
        "foregroundservicestartnotallowed",
        "backgroundservicestartnotallowed",
    ]) || (contains(&[
        "foreground service",
        "background service",
        "background execution",
    ]) && contains(&["not allowed", "restrict"]))
    {
        return "background restriction";
    }
    if error
        .status
        .is_some_and(|status| (100..=599).contains(&status))
        || has_http_status(&signature)
    {
        return "http";
    }
    // A connection that broke before its response arrived, such as a
    // kept-alive one the server already closed. TLS sockets report it too,
    // so it must not count as a TLS failure.
    if contains(&[
        "unexpected end of stream",
        "connection reset",
        "broken pipe",
        "connection abort",
        "refused_stream",
    ]) {
        return "network";
    }
    if contains(&["ssl", "tls", "certificate", "certpath", "handshake"]) {
        return "tls";
    }
    if contains(&["json", "parse", "parsing", "unexpected token"]) {
        return "parsing";
    }
    if contains(&[
        "unknownhost",
        "unable to resolve host",
        "gai",
        "addrinfo",
        "eai_",
        "enotfound",
        "etimedout",
        "econnreset",
        "econnrefused",
        "enetunreach",
        "ehostunreach",
        "dns",
        "network",
        "socket",
        "timeout",
        "timed out",
        "connect",
        "failed to fetch",
        "load failed",
    ]) {
        return "network";
    }
    "api"
}

/// `http 502` or `status: 502` in the lowercased signature.
fn has_http_status(signature: &str) -> bool {
    for marker in [
        "http ",
        "status code:",
        "status code ",
        "status:",
        "status ",
    ] {
        let mut rest = signature;
        while let Some(index) = rest.find(marker) {
            let digits: String = rest[index + marker.len()..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if digits.len() == 3 {
                return true;
            }
            rest = &rest[index + marker.len()..];
        }
    }
    false
}

/// True when `fetch` rejected with a browser transport/CORS TypeError (such
/// as "Failed to fetch", "NetworkError when attempting to fetch resource.",
/// or "Load failed").
pub fn is_fetch_type_error(error: &ApiError) -> bool {
    error.name == "TypeError" && classify_request_failure(error) == "network"
}

pub fn mark_non_network_error(error: &mut ApiError) {
    error.non_network = true;
}

pub fn is_recoverable_network_error(error: &ApiError) -> bool {
    if error.non_network {
        return false;
    }
    if classify_request_failure(error) == "network" {
        return true;
    }
    error
        .cause
        .as_deref()
        .is_some_and(is_recoverable_network_error)
}

type Translate<'a> = dyn Fn(&str, &[(&str, String)]) -> String + 'a;

fn translated(t: &Translate, key: &str, instance_url: &str, cause: ApiError) -> ApiError {
    ApiError {
        name: "Error".to_string(),
        message: t(key, &[("instance", instance_url.to_string())]),
        cause: Some(Box::new(cause)),
        ..Default::default()
    }
}

/// Formats an unreachable Invidious or Yattee API fetch failure into a
/// readable error while preserving the original error as its cause. Other
/// errors come back unchanged.
pub fn format_api_fetch_error(
    error: ApiError,
    instance_url: &str,
    is_yattee: bool,
    is_web: bool,
    t: &Translate,
) -> ApiError {
    if !is_fetch_type_error(&error) {
        return error;
    }
    let key = if is_yattee {
        "Yattee Server.Errors.Unreachable"
    } else if is_web {
        "Invidious.Errors.Unreachable Web"
    } else {
        "Invidious.Errors.Unreachable"
    };
    translated(t, key, instance_url, error)
}

/// Builds an error for a non-OK Invidious response that did not return a JSON
/// error payload (for example an HTML 403/502/503 page from a reverse proxy).
pub fn create_invidious_http_error(status: i64, instance_url: &str, t: &Translate) -> ApiError {
    ApiError {
        name: "Error".to_string(),
        message: t(
            "Invidious.Errors.Server error",
            &[
                ("instance", instance_url.to_string()),
                ("status", status.to_string()),
            ],
        ),
        status: Some(status),
        ..Default::default()
    }
}

/// Builds an error for a successful Invidious or Yattee response whose body
/// is not JSON, such as a bot check or rate limit page from a reverse proxy
/// that answers with HTTP 200.
pub fn create_invalid_api_response_error(
    cause: ApiError,
    instance_url: &str,
    is_yattee: bool,
    t: &Translate,
) -> ApiError {
    let key = if is_yattee {
        "Yattee Server.Errors.Invalid response"
    } else {
        "Invidious.Errors.Invalid response"
    };
    translated(t, key, instance_url, cause)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `key:{"instance":"...","status":502}`, as the JavaScript test's `t`.
    fn t(key: &str, params: &[(&str, String)]) -> String {
        let params: Vec<String> = params
            .iter()
            .map(|(name, value)| {
                if value.parse::<i64>().is_ok() {
                    format!("\"{name}\":{value}")
                } else {
                    format!("\"{name}\":\"{value}\"")
                }
            })
            .collect();
        format!("{key}:{{{}}}", params.join(","))
    }

    #[test]
    fn detects_browser_fetch_type_errors_without_matching_unrelated_errors() {
        assert!(is_fetch_type_error(&ApiError::new(
            "TypeError",
            "Failed to fetch"
        )));
        assert!(is_fetch_type_error(&ApiError::new(
            "TypeError",
            "NetworkError when attempting to fetch resource."
        )));
        assert!(is_fetch_type_error(&ApiError::new(
            "TypeError",
            "Load failed"
        )));

        assert!(!is_fetch_type_error(&ApiError::new(
            "TypeError",
            "Cannot read properties of undefined"
        )));
        assert!(!is_fetch_type_error(&ApiError::new(
            "AbortError",
            "The operation was aborted."
        )));
        let mut denied = ApiError::new("Error", "Permission denied");
        denied.code = Some("LOCAL_ACCESS_DENIED".to_string());
        assert!(!is_fetch_type_error(&denied));
        assert!(!is_fetch_type_error(&ApiError::new(
            "Error",
            "Video unavailable"
        )));
    }

    #[test]
    fn formats_unreachable_fetch_errors_with_platform_specific_guidance() {
        let fetch_error = || ApiError::new("TypeError", "Failed to fetch");

        let web =
            format_api_fetch_error(fetch_error(), "https://invidious.example", false, true, &t);
        assert_eq!(web.cause.as_deref(), Some(&fetch_error()));
        assert_eq!(
            web.message,
            "Invidious.Errors.Unreachable Web:{\"instance\":\"https://invidious.example\"}"
        );

        let desktop =
            format_api_fetch_error(fetch_error(), "https://invidious.example", false, false, &t);
        assert_eq!(
            desktop.message,
            "Invidious.Errors.Unreachable:{\"instance\":\"https://invidious.example\"}"
        );

        let yattee =
            format_api_fetch_error(fetch_error(), "https://yattee.example", true, true, &t);
        assert_eq!(
            yattee.message,
            "Yattee Server.Errors.Unreachable:{\"instance\":\"https://yattee.example\"}"
        );

        let abort = ApiError::new("AbortError", "The operation was aborted.");
        assert_eq!(
            format_api_fetch_error(abort.clone(), "https://invidious.example", false, true, &t),
            abort
        );
    }

    #[test]
    fn builds_http_errors_for_non_json_error_pages_with_status_classification() {
        let error = create_invidious_http_error(502, "https://invidious.example", &t);
        assert_eq!(error.status, Some(502));
        assert_eq!(
            error.message,
            "Invidious.Errors.Server error:{\"instance\":\"https://invidious.example\",\"status\":502}"
        );
        assert_eq!(classify_request_failure(&error), "http");
    }

    #[test]
    fn reports_unreadable_successful_responses_as_parsing_failures() {
        let mut cause = ApiError::new(
            "SyntaxError",
            "Unexpected token '<', \"<!doctype \"... is not valid JSON",
        );
        cause.is_syntax_error = true;
        // Translations and instance URLs can contain words the classifier
        // reads as network failures or cancellations.
        let translate = |key: &str, params: &[(&str, String)]| {
            format!(
                "{key} ({}): try again later, check the connection",
                params[0].1
            )
        };
        let error = create_invalid_api_response_error(
            cause.clone(),
            "https://cancel.example",
            false,
            &translate,
        );
        assert_eq!(error.cause.as_deref(), Some(&cause));
        assert_eq!(
            error.message,
            "Invidious.Errors.Invalid response (https://cancel.example): try again later, check the connection"
        );
        assert_eq!(classify_request_failure(&error), "parsing");
        assert!(!is_recoverable_network_error(&error));

        let yattee = create_invalid_api_response_error(cause, "https://yattee.example", true, &t);
        assert_eq!(
            yattee.message,
            "Yattee Server.Errors.Invalid response:{\"instance\":\"https://yattee.example\"}"
        );
    }

    #[test]
    fn preserves_recoverable_vs_non_network_status_across_wrapped_fetch_errors() {
        let wrapped = ApiError {
            cause: Some(Box::new(ApiError::new("TypeError", "Failed to fetch"))),
            ..ApiError::new("Error", "Die Instanz ist nicht erreichbar.")
        };
        assert!(is_recoverable_network_error(&wrapped));

        let mut blocked = ApiError::new("TypeError", "Failed to fetch");
        mark_non_network_error(&mut blocked);
        let mut wrapped_blocked = ApiError {
            cause: Some(Box::new(blocked)),
            ..ApiError::new(
                "Error",
                "Could not reach the instance. Check your connection.",
            )
        };
        mark_non_network_error(&mut wrapped_blocked);
        assert!(!is_recoverable_network_error(&wrapped_blocked));
    }
}
