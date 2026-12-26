//! Port of the pure decisions in `src/botGuardScript.js`: request
//! deadlines, the BotGuard challenge flow, and integrity-token validity.
//!
//! Caller boundary: `fetch`, timers, `AbortController`, evaluating the
//! interpreter JavaScript, `BotGuardClient`, `WebPoMinter`, and the
//! `window` globals stay with the caller. This module only computes the
//! timeout a request gets, which step comes next, the request shapes,
//! and the exact error strings the script throws.

/// One request (send plus read) fails after this long, well before the
/// hosts end the whole run at 30 seconds.
pub const REQUEST_TIMEOUT_MS: f64 = 10_000.0;
/// Slow earlier steps must not push a later request past this budget.
pub const RUN_REQUEST_BUDGET_MS: f64 = 25_000.0;
/// The snapshot call's own timeout argument.
pub const SNAPSHOT_TIMEOUT_MS: f64 = 10_000.0;
/// The fixed key sent with the BotGuard response to `GenerateIT`.
pub const REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
/// Where a missing interpreter URL is fetched from.
pub const ATTESTATION_URL: &str =
    "https://www.youtube.com/youtubei/v1/att/get?prettyPrint=false&alt=json";
pub const ENGAGEMENT_TYPE: &str = "ENGAGEMENT_TYPE_UNBOUND";

/// JavaScript `Math.min`: a `NaN` argument makes the result `NaN`,
/// unlike `f64::min`, which ignores it.
pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// JavaScript `Math.max`, with the same `NaN` propagation.
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// The deadline every request in one run shares: `Date.now()` at the
/// start plus the run budget.
pub fn request_deadline(start_ms: f64) -> f64 {
    start_ms + RUN_REQUEST_BUDGET_MS
}

/// How long one request may take: the per-request cap, shortened to
/// whatever is left before the run deadline, never below zero. A
/// deadline already passed gives 0, so the timeout fires at once; a
/// `NaN` clock reading stays `NaN`, as in JavaScript.
pub fn request_timeout_ms(deadline_ms: f64, now_ms: f64) -> f64 {
    js_max(0.0, js_min(REQUEST_TIMEOUT_MS, deadline_ms - now_ms))
}

/// The `host` of a URL as `new URL(url).host` reports it (hostname plus
/// port when present), for the timeout message. The caller passes URLs
/// the script itself built or received; anything without a `://`
/// authority yields an empty host rather than JavaScript's throw.
pub fn url_host(url: &str) -> &str {
    let Some((_, rest)) = url.split_once("://") else {
        return "";
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Userinfo, if any, is not part of the host.
    match authority.rsplit_once('@') {
        Some((_, host)) => host,
        None => authority,
    }
}

/// The error a timed-out request rejects with.
pub fn timeout_error(url: &str) -> String {
    format!("BotGuard request to {} timed out", url_host(url))
}

/// What the challenge data says to do next.
#[derive(Clone, PartialEq, Eq)]
pub enum ChallengeStep {
    /// An interpreter URL is already present; load it.
    LoadInterpreter(String),
    /// A challenge exists but carries no interpreter URL; fetch one
    /// from the attestation endpoint first.
    FetchChallenge,
    /// No `bgChallenge`: the script throws
    /// `Failed to get BotGuard challenge`.
    MissingChallenge,
    /// A fetched challenge whose interpreter URL is absent. JavaScript
    /// reads it without optional chaining there, so this is the
    /// `TypeError` from calling `startsWith` on `undefined`, not the
    /// missing-challenge error.
    MissingInterpreterUrl,
}

impl std::fmt::Debug for ChallengeStep {
    /// The interpreter URL is a trusted-resource URL; never print it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChallengeStep::LoadInterpreter(_) => f.write_str("LoadInterpreter(<redacted>)"),
            ChallengeStep::FetchChallenge => f.write_str("FetchChallenge"),
            ChallengeStep::MissingChallenge => f.write_str("MissingChallenge"),
            ChallengeStep::MissingInterpreterUrl => f.write_str("MissingInterpreterUrl"),
        }
    }
}

/// The first look at `initialAttestationData.R`: no challenge throws,
/// a missing or empty interpreter URL (both falsy) fetches, anything
/// else loads as-is.
pub fn initial_challenge_step(
    has_bg_challenge: bool,
    interpreter_url: Option<&str>,
) -> ChallengeStep {
    if !has_bg_challenge {
        return ChallengeStep::MissingChallenge;
    }
    match interpreter_url {
        Some(url) if !url.is_empty() => ChallengeStep::LoadInterpreter(url.to_string()),
        _ => ChallengeStep::FetchChallenge,
    }
}

/// The look at the fetched challenge: no challenge throws the same
/// error, but the interpreter URL is read unguarded, so only its
/// absence is special; an empty string is loaded (and fails later as
/// a request to an empty URL), exactly as in JavaScript.
pub fn fetched_challenge_step(
    has_bg_challenge: bool,
    interpreter_url: Option<&str>,
) -> ChallengeStep {
    if !has_bg_challenge {
        return ChallengeStep::MissingChallenge;
    }
    match interpreter_url {
        Some(url) => ChallengeStep::LoadInterpreter(url.to_string()),
        None => ChallengeStep::MissingInterpreterUrl,
    }
}

/// Protocol-relative interpreter URLs are pinned to HTTPS; anything
/// else, including a single leading slash, passes through unchanged.
pub fn normalize_interpreter_url(url: &str) -> String {
    match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    }
}

/// Headers of the attestation request, in the script's order. The
/// visitor data and client version come from the session context.
pub fn attestation_headers(
    visitor_data: &str,
    client_version: &str,
) -> [(&'static str, String); 4] {
    [
        ("Accept", "*/*".to_string()),
        ("Content-Type", "application/json".to_string()),
        ("X-Goog-Visitor-Id", visitor_data.to_string()),
        ("X-Youtube-Client-Version", client_version.to_string()),
    ]
}

/// The fifth header, constant across runs, kept apart because the
/// array above is the per-session part. (JavaScript sends all five;
/// `X-Youtube-Client-Name: 1` is the web client.)
pub const ATTESTATION_CLIENT_NAME: (&str, &str) = ("X-Youtube-Client-Name", "1");

/// The error for a non-OK attestation response. Status only: the
/// URL query and the response body can both echo session material,
/// so neither rides into an error a log line could carry. The
/// parameters stay for the caller's shape.
pub fn challenge_response_error(_url: &str, status: u16, _body: &str) -> String {
    format!("Attestation request failed with status {status}")
}

/// An empty interpreter script is `Could not load VM.`; any non-empty
/// text, even whitespace, is evaluated.
pub fn interpreter_loaded(javascript: &str) -> Result<(), &'static str> {
    if javascript.is_empty() {
        Err("Could not load VM.")
    } else {
        Ok(())
    }
}

/// Headers of the `GenerateIT` request apart from the API key, which
/// the caller supplies from the vendored `bgutils-js`, never a CDN
/// build. (The interpreter URL above is remote by design: it comes
/// from the BotGuard challenge itself.)
pub const GENERATE_IT_HEADERS: [(&str, &str); 2] = [
    ("content-type", "application/json+protobuf"),
    ("x-user-agent", "grpc-web-javascript/0.1"),
];

/// The `GenerateIT` body: `[requestKey, botGuardResponse]`.
pub fn generate_it_body(bot_guard_response: &str) -> [&str; 2] {
    [REQUEST_KEY, bot_guard_response]
}

/// The integrity token is `response[0]` and must be a string; anything
/// else (including a missing element) throws
/// `Could not get integrity token`. An empty string passes.
pub fn integrity_token(first: Option<&str>) -> Result<&str, &'static str> {
    first.ok_or("Could not get integrity token")
}

/// How long minted tokens stay valid: `response[1] - (response[2] ?? 0)`.
/// A missing third element counts as zero; `NaN` propagates.
pub fn po_token_valid_for_secs(total: f64, elapsed: Option<f64>) -> f64 {
    total - elapsed.unwrap_or(0.0)
}

/// [`po_token_valid_for_secs`] for keeping an attestation: `None`
/// when the raw response values give a non-finite or non-positive
/// lifetime (missing/non-numeric elements arrive as `NaN` from the
/// caller), instead of JavaScript's `NaN` expiry that no
/// `now >= expiresAt` check ever trips. The caller still caps the
/// lifetime when computing expiry.
pub fn po_token_valid_for_secs_checked(total: f64, elapsed: Option<f64>) -> Option<f64> {
    // Reject non-finite elapsed before clamping: `f64::max` ignores
    // NaN, so NaN (and -inf) would otherwise clamp to 0 and pass.
    if elapsed.is_some_and(|e| !e.is_finite()) {
        return None;
    }
    // A negative elapsed from a broken/hostile response must not
    // inflate the lifetime past what was actually granted.
    let valid = po_token_valid_for_secs(total, elapsed.map(|e| e.max(0.0)));
    (valid.is_finite() && valid > 0.0).then_some(valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_is_capped_per_request_and_by_the_deadline() {
        let deadline = request_deadline(1_000.0);
        assert_eq!(deadline, 26_000.0);
        // Plenty of budget left: the per-request cap wins.
        assert_eq!(request_timeout_ms(deadline, 1_000.0), 10_000.0);
        // Late in the run: only what is left.
        assert_eq!(request_timeout_ms(deadline, 20_000.0), 6_000.0);
        assert_eq!(request_timeout_ms(deadline, 26_000.0), 0.0);
        // Past the deadline clamps to zero, never negative.
        assert_eq!(request_timeout_ms(deadline, 99_000.0), 0.0);
    }

    #[test]
    fn nan_clock_readings_propagate_like_javascript() {
        assert!(request_timeout_ms(f64::NAN, 0.0).is_nan());
        assert!(request_timeout_ms(1_000.0, f64::NAN).is_nan());
        assert!(js_min(1.0, f64::NAN).is_nan());
        assert!(js_max(f64::NAN, 1.0).is_nan());
        assert_eq!(js_min(-0.0, 0.0), 0.0);
    }

    #[test]
    fn timeout_error_names_the_host_with_port() {
        assert_eq!(
            timeout_error("https://www.youtube.com/youtubei/v1/att/get?x=1"),
            "BotGuard request to www.youtube.com timed out"
        );
        assert_eq!(url_host("https://example.com:8443/a"), "example.com:8443");
        assert_eq!(url_host("https://user@example.com/a"), "example.com");
        assert_eq!(url_host("//example.com/a"), "");
        assert_eq!(url_host("https://[::1]:8080/a"), "[::1]:8080");
    }

    #[test]
    fn initial_challenge_branches() {
        assert_eq!(
            initial_challenge_step(false, Some("//x")),
            ChallengeStep::MissingChallenge
        );
        assert_eq!(
            initial_challenge_step(true, None),
            ChallengeStep::FetchChallenge
        );
        // An empty string is falsy, so it fetches too.
        assert_eq!(
            initial_challenge_step(true, Some("")),
            ChallengeStep::FetchChallenge
        );
        assert_eq!(
            initial_challenge_step(true, Some("//x")),
            ChallengeStep::LoadInterpreter("//x".to_string())
        );
    }

    #[test]
    fn fetched_challenge_reads_the_url_unguarded() {
        assert_eq!(
            fetched_challenge_step(false, None),
            ChallengeStep::MissingChallenge
        );
        assert_eq!(
            fetched_challenge_step(true, None),
            ChallengeStep::MissingInterpreterUrl
        );
        // Empty is not absent here: it loads and fails as a request.
        assert_eq!(
            fetched_challenge_step(true, Some("")),
            ChallengeStep::LoadInterpreter(String::new())
        );
    }

    #[test]
    fn only_protocol_relative_urls_gain_https() {
        assert_eq!(
            normalize_interpreter_url("//interpreter.example/x.js"),
            "https://interpreter.example/x.js"
        );
        assert_eq!(normalize_interpreter_url("///x"), "https:///x");
        assert_eq!(normalize_interpreter_url("/x"), "/x");
        assert_eq!(
            normalize_interpreter_url("https://interpreter.example/x.js"),
            "https://interpreter.example/x.js"
        );
        assert_eq!(normalize_interpreter_url(""), "");
    }

    #[test]
    fn attestation_request_shape() {
        let headers = attestation_headers("visitor", "2.20240101");
        assert_eq!(headers[0], ("Accept", "*/*".to_string()));
        assert_eq!(headers[2].1, "visitor");
        assert_eq!(headers[3].1, "2.20240101");
        assert_eq!(ATTESTATION_CLIENT_NAME, ("X-Youtube-Client-Name", "1"));
        let error = challenge_response_error("https://www.youtube.com/x?key=secret", 403, "no");
        assert_eq!(error, "Attestation request failed with status 403");
        assert!(!error.contains("secret"));
    }

    #[test]
    fn interpreter_and_token_checks() {
        assert_eq!(interpreter_loaded(""), Err("Could not load VM."));
        assert_eq!(interpreter_loaded(" "), Ok(()));
        assert_eq!(generate_it_body("resp"), [REQUEST_KEY, "resp"]);
        assert_eq!(integrity_token(Some("tok")), Ok("tok"));
        assert_eq!(integrity_token(Some("")), Ok(""));
        assert_eq!(integrity_token(None), Err("Could not get integrity token"));
    }

    #[test]
    fn token_validity_subtracts_elapsed_or_zero() {
        assert_eq!(po_token_valid_for_secs(3600.0, Some(120.0)), 3480.0);
        assert_eq!(po_token_valid_for_secs(3600.0, None), 3600.0);
        assert!(po_token_valid_for_secs(f64::NAN, None).is_nan());
    }
    #[test]
    fn checked_validity_rejects_raw_garbage() {
        assert_eq!(
            po_token_valid_for_secs_checked(3600.0, Some(120.0)),
            Some(3480.0)
        );
        assert_eq!(po_token_valid_for_secs_checked(3600.0, None), Some(3600.0));
        // Negative elapsed must not inflate the granted lifetime.
        assert_eq!(
            po_token_valid_for_secs_checked(3600.0, Some(-86_400.0)),
            Some(3600.0)
        );
        // Missing/non-numeric response elements, elapsed past total,
        // and infinities keep no attestation.
        for (total, elapsed) in [
            (f64::NAN, None),
            (3600.0, Some(f64::NAN)),
            (120.0, Some(120.0)),
            (120.0, Some(3600.0)),
            (f64::INFINITY, None),
            (-1.0, None),
        ] {
            assert_eq!(po_token_valid_for_secs_checked(total, elapsed), None);
        }
    }

    #[test]
    fn debug_never_prints_the_interpreter_url() {
        let step = initial_challenge_step(true, Some("//interpreter.example/secret-path.js"));
        let shown = format!("{step:?}");
        assert_eq!(shown, "LoadInterpreter(<redacted>)");
        assert!(!shown.contains("secret"), "{shown}");
    }
}
