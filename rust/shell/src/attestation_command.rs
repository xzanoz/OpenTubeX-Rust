//! Shell command producing raw PO-token attestation for one video:
//! the caller half of `opentubex_net::attestation::
//! produce_raw_attestation`, which until now had no caller, so no
//! `initialAttestationData` ever reached the renderer's
//! `sabr_mint_request` (`rust/crates/opentubex-web/src/app.rs`).
//!
//! Caller boundary: the coordinator registers
//! `mod attestation_command;` and adds
//! `attestation_command::attestation_produce` to
//! `generate_handler!` in `lib.rs`. No state needs managing. The
//! renderer invokes `attestation_produce` with `{ videoId, locale }`
//! (`locale` may be `null`) from a shell window (`main` /
//! `window-<n>`, checked here like the `po_token` commands, so
//! the isolated mint window can never invoke it itself) and
//! merges the returned object into
//! the watch document verbatim; `sabr_mint_request` then reads
//! `initialAttestationData`, `ytConfig`, and `context` from it
//! under exactly those names.
//!
//! The fetch is anonymous: `UreqTransport` keeps no cookies and
//! reads no proxy from the environment, and the producer sends no
//! `Cookie` or `Authorization` header (see the net crate's
//! attestation module). Nothing here logs, and every error is a
//! fixed string naming at most a status or a field: the
//! attestation, the `eacrToken` inside it, the interpreter URL,
//! and the watch-page URL never appear in an error. Inputs are
//! validated at this IPC boundary before they can reach the
//! producer's URL interpolation, one fetch runs at a time so a
//! renderer loop cannot amplify into watch-page requests, and
//! the returned JSON is size-capped before it crosses IPC. On
//! Android/iOS there is no isolated mint window to consume the
//! attestation (`po_token` refuses generate there with the
//! `play-without-po-token` fallback), so producing it would
//! spend watch-page (and possibly `/att/get`) requests on every
//! SABR video for a mint that can never run: the command
//! refuses up front with the same coded
//! `po-token/unsupported-platform` error, before any network
//! request, and the renderer stays silent about it because the
//! watch page already shows the tokenless fallback. The
//! refusal is recorded in `po_token`'s shared mobile
//! negative cache (bounded backoff, `retryAfterMs` in
//! `po_token_status`, cleared by discard), so alternating
//! generate, mint-from-attestation, and attestation cannot
//! re-ask a mint that can never run on every video; the
//! error text is unchanged
//! inside and outside the suppression window.
//!
//! Validation and output shaping are pure and unit-tested below
//! without registration: `rustc --edition 2021 --test --cfg
//! attestation_command_standalone` needs `serde_json` on the
//! extern path; that cfg only removes the Tauri command and the
//! net-crate fetch, which need the shell crate.

// The standalone test cfg below is not a Cargo feature.
#![allow(unexpected_cfgs)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde_json::Value;

/// Longest video id accepted, matching the producer's own bound.
/// Real YouTube ids are 11 characters; the headroom is the net
/// crate's, kept so this boundary never rejects what it accepts.
const MAX_VIDEO_ID_BYTES: usize = 64;

/// Longest locale accepted, matching the producer's bound.
const MAX_LOCALE_BYTES: usize = 16;

/// Locale used when the renderer passes none or an empty string,
/// the same default the web crate's Innertube context uses.
const DEFAULT_LOCALE: &str = "en";

/// Cap on the serialized result crossing IPC. The attestation
/// itself is capped at 1 MiB by the producer and `ytConfig` is
/// tens of kilobytes on a real watch page, with `context`
/// duplicated out of it; four mebibytes is headroom, not a target.
const MAX_RESULT_BYTES: usize = 4 * 1024 * 1024;

/// Longest the caller waits for the fetch. The producer's own
/// budget is 10 seconds per request over at most two requests
/// (watch page, then `/att/get`), so this is headroom for
/// parsing, not a second budget: it exists so a fetch stuck
/// past its own timeouts fails its caller instead of hanging
/// the command (and the renderer awaiting it) forever. The
/// fetch itself is not cancelled and keeps the single-flight
/// guard until it ends, so a timeout never admits a second
/// concurrent watch-page request.
#[cfg_attr(attestation_command_standalone, allow(dead_code))]
const FETCH_WAIT_TIMEOUT: Duration = Duration::from_secs(45);

/// Whether this platform has an isolated mint window that can
/// consume produced attestation. Mirrors `po_token_status_for`
/// in `po_token.rs`: Android/iOS minting is unsupported, so
/// attestation production is refused there too (see module
/// docs); every desktop OS mints.
fn mint_supported(os: &str) -> bool {
    !matches!(os, "android" | "ios")
}

/// Shell windows a renderer command may come from, mirroring
/// `renderer_window` in `po_token.rs`; the `po-token` mint
/// window itself is not one, so BotGuard code running there
/// cannot ask for fresh attestation (or amplify watch-page
/// requests) even if an ACL entry ever lets it reach IPC.
fn renderer_window(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("window-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Validates the renderer's inputs and returns them in the shape
/// the producer takes. Errors never echo the input: a rejected
/// value could be session material pasted into the wrong field.
fn validate_inputs(video_id: &str, locale: Option<&str>) -> Result<(String, String), String> {
    if video_id.is_empty()
        || video_id.len() > MAX_VIDEO_ID_BYTES
        || !video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("invalid video id".to_string());
    }
    Ok((video_id.to_owned(), validate_locale(locale)?))
}

/// Normalizes a BCP 47-ish locale (`en`, `id-ID`, `zh-Hans`,
/// `en_US`) to the producer's shape: ASCII letters and `-`,
/// 2..=16 bytes. A segment carrying digits (`es-419`) cannot
/// cross that shape, so it falls back to the primary language
/// subtag instead of failing the fetch; `hl=es` still attests.
fn validate_locale(locale: Option<&str>) -> Result<String, String> {
    let locale = locale.map(str::trim).filter(|locale| !locale.is_empty());
    let Some(locale) = locale else {
        return Ok(DEFAULT_LOCALE.to_string());
    };
    if locale.len() > MAX_LOCALE_BYTES {
        return Err("invalid locale".to_string());
    }
    let mut segments = locale.split(['-', '_']);
    let primary = segments.next().unwrap_or_default();
    if !(2..=3).contains(&primary.len()) || !primary.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err("invalid locale".to_string());
    }
    let mut normalized = primary.to_ascii_lowercase();
    for segment in segments {
        if !(2..=8).contains(&segment.len()) || !segment.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err("invalid locale".to_string());
        }
        if segment.bytes().any(|b| b.is_ascii_digit()) {
            return Ok(normalized);
        }
        normalized.push('-');
        normalized.push_str(segment);
    }
    if normalized.len() > MAX_LOCALE_BYTES {
        return Err("invalid locale".to_string());
    }
    Ok(normalized)
}

/// Shapes the producer's raw values into the object
/// `sabr_mint_request` reads from the watch document:
/// `initialAttestationData` always, `ytConfig` and `context`
/// only when they are objects (a non-object would make the mint
/// request silently `None` there, so it stays absent here rather
/// than posing as usable). The attestation must carry the
/// `R.bgChallenge` object the mint checks first; anything else
/// is an error naming the field, never its value.
fn attestation_json(
    initial_attestation_data: Value,
    yt_config: Value,
    context: Value,
) -> Result<Value, String> {
    if !initial_attestation_data["R"]["bgChallenge"].is_object() {
        return Err("attestation data has no bgChallenge object".to_string());
    }
    let mut result = serde_json::Map::new();
    result.insert(
        "initialAttestationData".to_string(),
        initial_attestation_data,
    );
    if yt_config.is_object() {
        result.insert("ytConfig".to_string(), yt_config);
    }
    if context.is_object() {
        result.insert("context".to_string(), context);
    }
    let result = Value::Object(result);
    if result.to_string().len() > MAX_RESULT_BYTES {
        return Err("attestation result exceeds the size limit".to_string());
    }
    Ok(result)
}

/// One fetch at a time, process-wide. Attestation is per-video
/// mint input, never a bulk operation; a second concurrent call
/// is refused instead of queueing another watch-page request
/// against YouTube's rate-limit flow.
static IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct InFlightGuard<'a>(&'a AtomicBool);

impl<'a> InFlightGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Result<Self, String> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self(flag))
            .map_err(|_| "attestation fetch already in progress".to_string())
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Producer errors as fixed text. The net crate's `Display` is
/// already sanitized, but mapping by variant keeps that guarantee
/// local: no message the producer constructs, present or future,
/// can carry a token or URL into the renderer through here.
#[cfg(not(attestation_command_standalone))]
fn attestation_error_text(error: &opentubex_net::attestation::Error) -> String {
    use opentubex_net::attestation::Error;
    match error {
        Error::Http { status, what } => {
            format!("YouTube returned HTTP {status} for the {what}")
        }
        Error::Blocked { status } => {
            format!("YouTube blocked the watch page request (HTTP {status})")
        }
        Error::Network => "attestation request failed (network error)".to_string(),
        Error::Timeout => "attestation request timed out".to_string(),
        Error::TooLarge { what } => format!("{what} exceeds the size limit"),
        Error::Protocol(_) => "attestation protocol error".to_string(),
    }
}

/// The blocking half: anonymous producer fetch (watch page, plus
/// `/att/get` when the challenge needs it; the producer's own
/// 10-second per-request budget applies) shaped for the renderer.
/// The caller holds the single-flight guard for the whole fetch.
#[cfg(not(attestation_command_standalone))]
fn fetch_attestation(video_id: &str, locale: &str) -> Result<Value, String> {
    let transport = opentubex_net::http::UreqTransport::new();
    let raw =
        opentubex_net::attestation::produce_raw_attestation(&transport, video_id, locale, None)
            .map_err(|error| attestation_error_text(&error))?;
    attestation_json(raw.initial_attestation_data, raw.yt_config, raw.context)
}

/// Waits for the blocking fetch's result, bounded by
/// [`FETCH_WAIT_TIMEOUT`]. Both failure shapes are fixed text:
/// a disconnected channel means the fetch task died (its panic
/// payload never crosses), and a timeout means it is stuck
/// past the producer's own budget.
fn recv_fetch(
    receiver: Receiver<Result<Value, String>>,
    timeout: Duration,
) -> Result<Value, String> {
    match receiver.recv_timeout(timeout) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err("attestation fetch timed out".to_string()),
        Err(RecvTimeoutError::Disconnected) => Err("attestation fetch failed".to_string()),
    }
}

/// Raw attestation for one video, anonymously, as
/// `{ initialAttestationData, ytConfig, context }` for the
/// renderer to merge into the watch document (see the module
/// docs). `locale` is the renderer's language (`en`, `id-ID`,
/// ...); `null` or empty means `en`. The blocking fetch runs off
/// the main thread.
#[cfg(not(attestation_command_standalone))]
#[tauri::command]
pub async fn attestation_produce(
    window: tauri::WebviewWindow,
    video_id: String,
    locale: Option<String>,
) -> Result<Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    // No mint window on mobile: refuse before validating or
    // fetching, with `po_token`'s own coded refusal, so no
    // watch-page request is spent on attestation nothing can
    // consume. The renderer maps the code to silence; the
    // tokenless fallback notice is already on the watch page.
    // Recorded in the shared negative cache (see module
    // docs); the refusal itself is identical either way.
    if !mint_supported(std::env::consts::OS) {
        crate::po_token::record_mobile_refusal(crate::po_token::now_ms());
        return Err(crate::po_token::mobile_mint_refusal_for(std::env::consts::OS).to_string());
    }
    let (video_id, locale) = validate_inputs(&video_id, locale.as_deref())?;
    // Single-flight is taken before spawning, so a renderer loop
    // is refused here instead of queueing blocking threads that
    // only fail; the guard moves into the fetch task, so it is
    // held until the fetch itself ends even if this caller
    // times out or goes away first. The wait runs on its own
    // blocking thread so it can be bounded (see
    // `FETCH_WAIT_TIMEOUT`) without cancelling the fetch.
    let guard = InFlightGuard::acquire(&IN_FLIGHT)?;
    let (sender, receiver) = std::sync::mpsc::channel();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let _ = sender.send(fetch_attestation(&video_id, &locale));
    });
    tauri::async_runtime::spawn_blocking(move || recv_fetch(receiver, FETCH_WAIT_TIMEOUT))
        .await
        .map_err(|_| "attestation fetch failed".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mobile_has_no_mint_to_consume_attestation() {
        // Android/iOS refuse before any fetch (the command
        // returns `po_token`'s coded unsupported-platform
        // error); desktop platforms produce as before. The
        // refusal text itself is covered in `po_token`.
        assert!(!mint_supported("android"));
        assert!(!mint_supported("ios"));
        for os in ["linux", "macos", "windows"] {
            assert!(mint_supported(os), "{os}");
        }
    }

    #[test]
    fn only_shell_windows_may_ask() {
        assert!(renderer_window("main"));
        assert!(renderer_window("window-2"));
        assert!(!renderer_window("po-token"));
        assert!(!renderer_window("window-"));
        assert!(!renderer_window("window-x"));
        assert!(!renderer_window(""));
    }

    #[test]
    fn valid_inputs_pass_and_locale_normalizes() {
        assert_eq!(
            validate_inputs("dQw4w9WgXcQ", None).unwrap(),
            ("dQw4w9WgXcQ".to_string(), "en".to_string())
        );
        assert_eq!(
            validate_inputs("a-b_c", Some("  id-ID ")).unwrap().1,
            "id-ID"
        );
        assert_eq!(validate_inputs("v1", Some("en_US")).unwrap().1, "en-US");
        assert_eq!(validate_inputs("v1", Some("")).unwrap().1, "en");
        // Digit region falls back to the primary subtag.
        assert_eq!(validate_inputs("v1", Some("es-419")).unwrap().1, "es");
    }

    #[test]
    fn invalid_inputs_are_rejected_without_echoing_them() {
        for video_id in ["", "a b", "a/b", "a?x=1", "a&hl=en", "é", &"a".repeat(65)] {
            let error = validate_inputs(video_id, None).unwrap_err();
            assert_eq!(error, "invalid video id");
            if !video_id.is_empty() {
                assert!(!error.contains(video_id));
            }
        }
        for locale in [
            "e",
            "en-",
            "-US",
            "en--US",
            "en_US_POSIX_EXTRA",
            "123",
            "e1",
        ] {
            assert_eq!(
                validate_inputs("v1", Some(locale)).unwrap_err(),
                "invalid locale",
                "{locale}"
            );
        }
    }

    #[test]
    fn shape_matches_what_sabr_mint_request_reads() {
        let result = attestation_json(
            json!({ "R": { "bgChallenge": { "program": "p" } }, "T": "token" }),
            json!({ "EVENT_ID": "e" }),
            json!({ "client": { "clientName": "WEB" } }),
        )
        .unwrap();
        assert_eq!(
            result["initialAttestationData"]["R"]["bgChallenge"]["program"],
            "p"
        );
        assert_eq!(result["ytConfig"]["EVENT_ID"], "e");
        assert_eq!(result["context"]["client"]["clientName"], "WEB");
        assert_eq!(result.as_object().unwrap().len(), 3);
    }

    #[test]
    fn non_object_config_and_context_stay_absent() {
        let result = attestation_json(
            json!({ "R": { "bgChallenge": {} } }),
            json!("nope"),
            Value::Null,
        )
        .unwrap();
        assert!(result.get("ytConfig").is_none());
        assert!(result.get("context").is_none());
        assert!(result.get("initialAttestationData").is_some());
    }

    #[test]
    fn attestation_without_bg_challenge_is_an_error() {
        for initial in [
            json!({}),
            json!({ "R": {} }),
            json!({ "R": { "bgChallenge": "x" } }),
            json!("nope"),
        ] {
            assert_eq!(
                attestation_json(initial, json!({}), json!({})).unwrap_err(),
                "attestation data has no bgChallenge object"
            );
        }
    }

    #[test]
    fn oversized_result_is_refused() {
        let big = "x".repeat(MAX_RESULT_BYTES);
        let error = attestation_json(
            json!({ "R": { "bgChallenge": { "program": big } } }),
            json!({}),
            json!({}),
        )
        .unwrap_err();
        assert_eq!(error, "attestation result exceeds the size limit");
    }

    #[test]
    fn fetch_wait_is_bounded_and_fixed_text() {
        // A result that arrives passes through, error included.
        let (sender, receiver) = std::sync::mpsc::channel();
        sender.send(Ok(json!({ "ok": true }))).unwrap();
        assert_eq!(
            recv_fetch(receiver, Duration::from_secs(1)).unwrap(),
            json!({ "ok": true })
        );
        // A fetch task that dies without sending is a fixed
        // failure, never its panic payload.
        let (sender, receiver) = std::sync::mpsc::channel::<Result<Value, String>>();
        drop(sender);
        assert_eq!(
            recv_fetch(receiver, Duration::from_secs(1)).unwrap_err(),
            "attestation fetch failed"
        );
        // A fetch stuck past the wait fails the caller instead
        // of hanging it; the sender (and its guard) live on.
        let (_sender, receiver) = std::sync::mpsc::channel::<Result<Value, String>>();
        assert_eq!(
            recv_fetch(receiver, Duration::from_millis(10)).unwrap_err(),
            "attestation fetch timed out"
        );
    }

    #[test]
    fn only_one_fetch_runs_at_a_time() {
        let flag = AtomicBool::new(false);
        let guard = InFlightGuard::acquire(&flag).unwrap();
        assert!(InFlightGuard::acquire(&flag).is_err());
        drop(guard);
        assert!(InFlightGuard::acquire(&flag).is_ok());
    }
}
