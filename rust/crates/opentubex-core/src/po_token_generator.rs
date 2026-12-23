//! Port of the pure decision logic in `src/main/poTokenGenerator.js`:
//! generating content-bound PO tokens with BotGuard in an isolated
//! Electron session, reusing one attestation until it expires.
//!
//! Caller boundary: Electron windows/views/sessions, the BotGuard
//! script itself, timers, the promise queue, and network requests
//! stay with the caller; this module only holds the session/request
//! constants and the attestation reuse, expiry, and script-rewrite
//! decisions from values the caller resolved.

/// In-memory session partition; one session is reused and cleared
/// between attestations instead of creating one per token.
pub const SESSION_PARTITION: &str = "potoken";
pub const SESSION_CACHE: bool = false;
/// URL filters whose request headers are rewritten.
pub const GOOGLE_SCRIPT_URL_FILTER: &str = "https://www.google.com/js/*";
pub const YOUTUBEI_URL_FILTER: &str = "https://www.youtube.com/youtubei/*";
pub const YOUTUBEI_URL_PREFIX: &str = "https://www.youtube.com/youtubei/";
/// Response-header rewrite applies to every https response.
pub const RESPONSE_URL_FILTER: &str = "https://*/*";
/// Request types cancelled outright (CSP reports and pings).
pub const CANCELLED_REQUEST_TYPES: [&str; 2] = ["cspReport", "ping"];
pub const CANCELLED_URL_FILTER: &str = "<all_urls>";
/// The page the BotGuard view loads, based at YouTube.
pub const VIEW_DATA_URL: &str =
    "data:text/html,<!DOCTYPE html><html lang=\"en\"><head><title></title></head><body></body></html>";
pub const VIEW_BASE_URL: &str = "https://www.youtube.com/";
/// Offscreen view and device-metrics size.
pub const VIEW_WIDTH: u32 = 1920;
pub const VIEW_HEIGHT: u32 = 1080;
pub const DEVICE_SCALE_FACTOR: u32 = 1;
pub const SCREEN_ORIENTATION_TYPE: &str = "landscapePrimary";
/// The vendored bgutils-js can leave its snapshot pending forever,
/// so generation and minting both time out after this long.
pub const GENERATE_TIMEOUT_MS: u64 = 30 * 1000;
/// Placeholder in the cached script replaced with the call arguments.
pub const PARAMS_PLACEHOLDER: &str = "FT_PARAMS";
/// Script the view exposes to mint from a live attestation.
pub const MINT_FUNCTION: &str = "window.ftMintPoToken";
pub const VALID_FOR_SECS_EXPRESSION: &str = "window.ftPoTokenValidForSecs";

/// Headers set on InnerTube requests so fetch-based calls are
/// accepted (YouTube rejects a non-YouTube or empty referer).
pub const YOUTUBEI_HEADERS: [(&str, &str); 5] = [
    ("Referer", "https://www.youtube.com/"),
    ("Origin", "https://www.youtube.com"),
    ("Sec-Fetch-Site", "same-origin"),
    ("Sec-Fetch-Mode", "same-origin"),
    ("X-Youtube-Bootstrap-Logged-In", "false"),
];

/// Headers set on the Google script requests.
pub const GOOGLE_SCRIPT_HEADERS: [(&str, &str); 3] = [
    ("Sec-Fetch-Dest", "script"),
    ("Sec-Fetch-Site", "cross-site"),
    ("Accept-Language", "*"),
];

/// CORS headers added to every https response in the session.
pub const CORS_HEADERS: [(&str, &str); 2] = [
    ("Access-Control-Allow-Origin", "*"),
    (
        "Access-Control-Allow-Methods",
        "GET, HEAD, POST, PUT, DELETE, CONNECT, OPTIONS, TRACE, PATCH",
    ),
];

/// Which header rewrite a request URL gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderRewrite {
    Youtubei,
    GoogleScript,
}

pub fn header_rewrite(url: &str) -> HeaderRewrite {
    if url.starts_with(YOUTUBEI_URL_PREFIX) {
        HeaderRewrite::Youtubei
    } else {
        HeaderRewrite::GoogleScript
    }
}

/// Whether a request is cancelled: CSP reports and pings, any URL.
pub fn request_cancelled(request_type: &str) -> bool {
    CANCELLED_REQUEST_TYPES.contains(&request_type)
}

/// Where the bundled BotGuard script is read from, relative to the
/// main-process bundle.
pub fn bot_guard_script_path(is_development: bool) -> &'static str {
    if is_development {
        "../../dist/botGuardScript.js"
    } else {
        "botGuardScript.js"
    }
}

/// Turns the bundled BotGuard module into a script that calls its
/// default export with `FT_PARAMS`. Rspack emits the export inline
/// (`export default ...`) or as `export{name as default};`.
pub fn to_bot_guard_call(script_content: &str) -> String {
    if let Some((whole, name)) = find_named_default_export(script_content) {
        return script_content.replacen(whole, &format!(";{name}({PARAMS_PLACEHOLDER})"), 1);
    }
    format!(
        "{};ftBotGuardScript({PARAMS_PLACEHOLDER})",
        script_content.replacen("export default ", "const ftBotGuardScript=", 1)
    )
}

/// Finds `export{<word> as default};`, returning the whole match and
/// the exported name, like the source's `/export{(\w+) as default};/`.
fn find_named_default_export(script: &str) -> Option<(&str, &str)> {
    let mut search_from = 0;
    while let Some(start) = script[search_from..].find("export{") {
        let start = search_from + start;
        let rest = &script[start + "export{".len()..];
        let name_len = rest
            .char_indices()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || *c == '_')
            .last()
            .map(|(index, c)| index + c.len_utf8())
            .unwrap_or(0);
        if name_len > 0 && rest[name_len..].starts_with(" as default};") {
            let whole_len = "export{".len() + name_len + " as default};".len();
            return Some((&script[start..start + whole_len], &rest[..name_len]));
        }
        search_from = start + "export{".len();
    }
    None
}

/// Substitutes the serialized arguments for the first `FT_PARAMS`
/// placeholder, as the source's string `replace` does. The caller
/// re-serializes every value first so nothing from the renderer runs
/// as code.
pub fn fill_params(script: &str, serialized_args: &[String]) -> String {
    script.replacen(PARAMS_PLACEHOLDER, &serialized_args.join(","), 1)
}

/// The expression evaluated to mint from a live attestation; the
/// caller JSON-serializes the video ID into it.
pub fn mint_expression(serialized_video_id: &str) -> String {
    format!("{MINT_FUNCTION}({serialized_video_id})")
}

/// Timeout error messages, matching the source's wording.
pub fn mint_timeout_message() -> String {
    format!("PO token minting timed out after {GENERATE_TIMEOUT_MS}ms")
}

pub fn generate_timeout_message() -> String {
    format!("PO token generation timed out after {GENERATE_TIMEOUT_MS}ms")
}

/// How the session proxy is set before an attestation: the given
/// proxy, or back to the system route when disabled (the session
/// outlives proxy changes).
#[derive(Clone, PartialEq, Eq)]
pub enum ProxyConfig {
    Rules(String),
    System,
}

impl std::fmt::Debug for ProxyConfig {
    /// A proxy URL can carry credentials; never print it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProxyConfig::Rules(_) => f.write_str("Rules(<redacted>)"),
            ProxyConfig::System => f.write_str("System"),
        }
    }
}

pub fn proxy_config(proxy_url: Option<&str>) -> ProxyConfig {
    match proxy_url {
        Some(url) if !url.is_empty() => ProxyConfig::Rules(url.to_string()),
        _ => ProxyConfig::System,
    }
}

/// Whether minting from the current attestation is even attempted:
/// nothing attested yet (first run pending, or no attestation)
/// resolves `null` at once instead of waiting for a BotGuard run.
pub fn can_mint_from_attestation(first_time: bool, has_attestation: bool) -> bool {
    !first_time && has_attestation
}

/// Whether a stored attestation must be discarded before minting:
/// the proxy changed, it expired, or its view is gone.
pub fn attestation_stale(
    attestation_proxy: Option<&str>,
    proxy_url: Option<&str>,
    now_ms: i64,
    expires_at_ms: i64,
    view_open: bool,
) -> bool {
    attestation_proxy != proxy_url || now_ms >= expires_at_ms || !view_open
}

/// Longest attestation lifetime kept, however long the raw
/// `validForSecs` claims: a hostile or broken response must not pin
/// one attestation (and its session) for years. A day is far above
/// any real integrity-token lifetime, so parity is unaffected.
pub const MAX_VALID_FOR_SECS: f64 = 24.0 * 60.0 * 60.0;

/// Attestation expiry: its lifetime starts during the BotGuard run,
/// so it counts from before the run started. A non-finite or
/// non-positive lifetime is already expired (`i64::MIN`, so every
/// stale/keep check rejects it, where JavaScript's `NaN` expiry
/// would pass `now >= expiresAt`); an over-long one is capped at
/// [`MAX_VALID_FOR_SECS`] and the addition saturates.
pub fn expires_at_ms(started_at_ms: i64, valid_for_secs: f64) -> i64 {
    if !valid_for_secs.is_finite() || valid_for_secs <= 0.0 {
        return i64::MIN;
    }
    let capped_ms = (valid_for_secs.min(MAX_VALID_FOR_SECS) * 1000.0) as i64;
    started_at_ms.saturating_add(capped_ms)
}

/// Whether the view is kept as the live attestation (with an expiry
/// timer) instead of being closed after the run.
pub fn keep_attestation(expires_at_ms: i64, now_ms: i64) -> bool {
    expires_at_ms > now_ms
}

/// Delay until the expiry timer releases the view; never negative
/// (a past expiry fires at once, as `setTimeout` treats it).
pub fn expiry_delay_ms(expires_at_ms: i64, now_ms: i64) -> i64 {
    expires_at_ms.saturating_sub(now_ms).max(0)
}

/// What happens to a minted token and its attestation. Every token
/// from an untrusted attestation is pending attestation too, so a
/// token that is not attested discards the attestation; on the
/// mint-from-attestation path it also resolves `null`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenOutcome {
    Keep,
    DiscardAttestation,
    DiscardAndResolveNull,
}

pub fn token_outcome(is_attested: bool, from_attestation_path: bool) -> TokenOutcome {
    if is_attested {
        TokenOutcome::Keep
    } else if from_attestation_path {
        TokenOutcome::DiscardAndResolveNull
    } else {
        TokenOutcome::DiscardAttestation
    }
}

/// Whether a view counts as open: its web contents exist and are not
/// destroyed.
pub fn is_open(has_web_contents: bool, is_destroyed: bool) -> bool {
    has_web_contents && !is_destroyed
}

/// Whether closing one window closes the BotGuard views: only when
/// no other app window remains (the hidden host windows would
/// otherwise keep `window-all-closed` from firing).
pub fn closes_views_with_window(other_windows_open: usize) -> bool {
    other_windows_open == 0
}

/// Whether an attestation run can start: nothing would close the
/// view after the last app window closed, so it needs a window.
pub fn can_attest(app_window_count: usize) -> bool {
    app_window_count > 0
}

/// Mints allowed from one attestation before it is refreshed. The
/// source mints without limit until expiry; the cap bounds how long
/// one BotGuard run (and its session) serves, at a count no normal
/// viewing session reaches inside one attestation lifetime.
pub const MAX_MINTS_PER_ATTESTATION: u32 = 128;

/// Refresh this long before expiry: a mint may take the whole
/// [`GENERATE_TIMEOUT_MS`], so starting one closer than that to
/// expiry could finish against a dead attestation.
pub const REFRESH_MARGIN_MS: i64 = GENERATE_TIMEOUT_MS as i64;

/// Why a mint from the current attestation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MintRefusal {
    /// Nothing attested yet (first run pending or none kept): the
    /// from-attestation path resolves `null` at once.
    Unavailable,
    /// Kept attestation discarded; run BotGuard again.
    Refresh(RefreshReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshReason {
    ProxyChanged,
    Expired,
    ExpiringSoon,
    ViewClosed,
    MintCapReached,
    UntrustedToken,
}

/// The raw attestation state machine: the source's `firstTime` flag
/// plus the one kept attestation (proxy, expiry, mint count), with
/// the view, timers, and queue left to the caller. It stores no
/// token and its `Debug` never prints the proxy URL, which can
/// carry credentials. `generation` identifies the kept attestation
/// so a stale expiry timer cannot discard a newer one (the source
/// compares the view object for the same check).
#[derive(Clone, PartialEq, Eq)]
pub struct AttestationState {
    first_time: bool,
    proxy_url: Option<String>,
    expires_at_ms: Option<i64>,
    mint_count: u32,
    generation: u64,
}

impl Default for AttestationState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for AttestationState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AttestationState")
            .field("first_time", &self.first_time)
            .field("has_proxy", &self.proxy_url.is_some())
            .field("expires_at_ms", &self.expires_at_ms)
            .field("mint_count", &self.mint_count)
            .field("generation", &self.generation)
            .finish()
    }
}

impl AttestationState {
    pub fn new() -> Self {
        Self {
            first_time: true,
            proxy_url: None,
            expires_at_ms: None,
            mint_count: 0,
            generation: 0,
        }
    }

    /// A full generation was requested: `firstTime` clears (and the
    /// caller runs the shared init) on the first one only.
    /// Returns whether this was that first request.
    pub fn begin_generate(&mut self) -> bool {
        let first = self.first_time;
        self.first_time = false;
        first
    }

    pub fn has_attestation(&self) -> bool {
        self.expires_at_ms.is_some()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn mint_count(&self) -> u32 {
        self.mint_count
    }

    /// Record a finished BotGuard run. Kept only while unexpired
    /// (the source's `expiresAt > Date.now()`); otherwise any kept
    /// attestation is discarded and the caller closes the view.
    /// Returns the generation to arm the expiry timer with, and
    /// its delay, when kept.
    pub fn record_attestation(
        &mut self,
        proxy_url: Option<&str>,
        started_at_ms: i64,
        valid_for_secs: f64,
        now_ms: i64,
    ) -> Option<(u64, i64)> {
        let expires = expires_at_ms(started_at_ms, valid_for_secs);
        if !keep_attestation(expires, now_ms) {
            self.discard();
            return None;
        }
        self.first_time = false;
        self.proxy_url = proxy_url.map(str::to_owned);
        self.expires_at_ms = Some(expires);
        self.mint_count = 0;
        self.generation = self.generation.wrapping_add(1);
        Some((self.generation, expiry_delay_ms(expires, now_ms)))
    }

    /// Decide one mint from the kept attestation, consuming a mint
    /// slot on success. A stale, expiring, or capped attestation
    /// is discarded here, so the caller re-attests instead of
    /// minting against it; `Unavailable` discards nothing.
    pub fn take_mint_slot(
        &mut self,
        proxy_url: Option<&str>,
        now_ms: i64,
        view_open: bool,
    ) -> Result<(), MintRefusal> {
        if !can_mint_from_attestation(self.first_time, self.has_attestation()) {
            return Err(MintRefusal::Unavailable);
        }
        let expires = self.expires_at_ms.expect("kept attestation has expiry");
        let reason = if self.proxy_url.as_deref() != proxy_url {
            Some(RefreshReason::ProxyChanged)
        } else if now_ms >= expires {
            Some(RefreshReason::Expired)
        } else if !view_open {
            Some(RefreshReason::ViewClosed)
        } else if self.mint_count >= MAX_MINTS_PER_ATTESTATION {
            Some(RefreshReason::MintCapReached)
        } else if expires.saturating_sub(now_ms) <= REFRESH_MARGIN_MS {
            Some(RefreshReason::ExpiringSoon)
        } else {
            None
        };
        match reason {
            Some(reason) => {
                self.discard();
                Err(MintRefusal::Refresh(reason))
            }
            None => {
                self.mint_count += 1;
                Ok(())
            }
        }
    }

    /// Apply [`token_outcome`] to a minted token: an untrusted one
    /// discards the attestation it came from.
    pub fn record_token(&mut self, is_attested: bool, from_attestation_path: bool) -> TokenOutcome {
        let outcome = token_outcome(is_attested, from_attestation_path);
        if outcome != TokenOutcome::Keep {
            self.discard();
        }
        outcome
    }

    /// The expiry timer fired: discard only if it was armed for the
    /// attestation still kept. Returns whether it discarded.
    pub fn expiry_timer_fired(&mut self, generation: u64) -> bool {
        if self.has_attestation() && generation == self.generation {
            self.discard();
            true
        } else {
            false
        }
    }

    /// Discard the kept attestation (idempotent); the caller closes
    /// the view and clears the session when this returns `true`.
    pub fn discard(&mut self) -> bool {
        let had = self.has_attestation();
        self.proxy_url = None;
        self.expires_at_ms = None;
        self.mint_count = 0;
        if had {
            self.generation = self.generation.wrapping_add(1);
        }
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_rewrites() {
        assert_eq!(
            header_rewrite("https://www.youtube.com/youtubei/v1/player"),
            HeaderRewrite::Youtubei
        );
        assert_eq!(
            header_rewrite("https://www.google.com/js/bg.js"),
            HeaderRewrite::GoogleScript
        );
        assert!(request_cancelled("cspReport"));
        assert!(request_cancelled("ping"));
        assert!(!request_cancelled("script"));
    }

    #[test]
    fn bot_guard_call_rewrites() {
        assert_eq!(
            to_bot_guard_call("code;export{abc as default};"),
            "code;;abc(FT_PARAMS)"
        );
        assert_eq!(
            to_bot_guard_call("export default function () {}"),
            "const ftBotGuardScript=function () {};ftBotGuardScript(FT_PARAMS)"
        );
        // Only the first named export is rewritten.
        assert_eq!(
            to_bot_guard_call("export{a as default};export{b as default};"),
            ";a(FT_PARAMS)export{b as default};"
        );
        assert_eq!(
            fill_params("run(FT_PARAMS);FT_PARAMS", &["\"v\"".into(), "{}".into()]),
            "run(\"v\",{});FT_PARAMS"
        );
        assert_eq!(mint_expression("\"abc\""), "window.ftMintPoToken(\"abc\")");
    }

    #[test]
    fn proxy_and_paths() {
        assert_eq!(
            proxy_config(Some("http://127.0.0.1:8080")),
            ProxyConfig::Rules("http://127.0.0.1:8080".into())
        );
        assert_eq!(proxy_config(None), ProxyConfig::System);
        assert_eq!(proxy_config(Some("")), ProxyConfig::System);
        assert_eq!(bot_guard_script_path(true), "../../dist/botGuardScript.js");
        assert_eq!(bot_guard_script_path(false), "botGuardScript.js");
    }

    #[test]
    fn attestation_lifecycle() {
        assert!(!can_mint_from_attestation(true, true));
        assert!(!can_mint_from_attestation(false, false));
        assert!(can_mint_from_attestation(false, true));
        assert!(attestation_stale(Some("a"), Some("b"), 0, 100, true));
        assert!(attestation_stale(None, None, 100, 100, true));
        assert!(attestation_stale(None, None, 0, 100, false));
        assert!(!attestation_stale(None, None, 99, 100, true));
        assert_eq!(expires_at_ms(1_000, 60.0), 61_000);
        assert!(keep_attestation(61_000, 60_999));
        assert!(!keep_attestation(61_000, 61_000));
        assert_eq!(expiry_delay_ms(61_000, 1_000), 60_000);
    }

    #[test]
    fn token_and_window_decisions() {
        assert_eq!(token_outcome(true, true), TokenOutcome::Keep);
        assert_eq!(
            token_outcome(false, true),
            TokenOutcome::DiscardAndResolveNull
        );
        assert_eq!(
            token_outcome(false, false),
            TokenOutcome::DiscardAttestation
        );
        assert!(is_open(true, false));
        assert!(!is_open(true, true));
        assert!(!is_open(false, false));
        assert!(closes_views_with_window(0));
        assert!(!closes_views_with_window(1));
        assert!(can_attest(1));
        assert!(!can_attest(0));
        assert_eq!(
            mint_timeout_message(),
            "PO token minting timed out after 30000ms"
        );
        assert_eq!(
            generate_timeout_message(),
            "PO token generation timed out after 30000ms"
        );
    }
    #[test]
    fn expiry_rejects_invalid_and_caps_absurd_lifetimes() {
        // JavaScript NaN expiry would pass `now >= expiresAt`; here
        // every invalid lifetime is already expired.
        for valid in [f64::NAN, f64::INFINITY, 0.0, -60.0] {
            let expires = expires_at_ms(1_000, valid);
            assert!(attestation_stale(None, None, 1_000, expires, true));
            assert!(!keep_attestation(expires, 1_000));
            assert_eq!(expiry_delay_ms(expires, 1_000), 0);
        }
        assert_eq!(
            expires_at_ms(0, 10.0 * MAX_VALID_FOR_SECS),
            (MAX_VALID_FOR_SECS * 1000.0) as i64
        );
        // No overflow panic at the clock's edge.
        assert_eq!(expires_at_ms(i64::MAX, 60.0), i64::MAX);
        assert_eq!(expiry_delay_ms(1_000, 2_000), 0);
    }

    #[test]
    fn state_machine_parity_with_the_source() {
        let mut state = AttestationState::new();
        // First run pending: from-attestation mint is unavailable.
        assert_eq!(
            state.take_mint_slot(None, 0, true),
            Err(MintRefusal::Unavailable)
        );
        assert!(state.begin_generate());
        assert!(!state.begin_generate());
        assert_eq!(
            state.take_mint_slot(None, 0, true),
            Err(MintRefusal::Unavailable)
        );
        // Kept while unexpired; timer armed for its generation.
        let (generation, delay) = state
            .record_attestation(Some("http://proxy"), 0, 3600.0, 1_000)
            .expect("kept");
        assert_eq!(delay, 3_599_000);
        assert_eq!(
            state.take_mint_slot(Some("http://proxy"), 2_000, true),
            Ok(())
        );
        assert_eq!(state.mint_count(), 1);
        // A stale timer for another generation discards nothing.
        assert!(!state.expiry_timer_fired(generation + 1));
        assert!(state.has_attestation());
        // Untrusted token discards; discard is idempotent.
        assert_eq!(
            state.record_token(false, true),
            TokenOutcome::DiscardAndResolveNull
        );
        assert!(!state.has_attestation());
        assert!(!state.discard());
        // Already-expired run is not kept.
        assert_eq!(state.record_attestation(None, 0, 1.0, 2_000), None);
        assert!(!state.has_attestation());
    }

    #[test]
    fn state_machine_refresh_reasons() {
        let kept = |state: &mut AttestationState| {
            state.record_attestation(None, 0, 3600.0, 0).expect("kept")
        };
        let mut state = AttestationState::new();
        kept(&mut state);
        assert_eq!(
            state.take_mint_slot(Some("http://other"), 0, true),
            Err(MintRefusal::Refresh(RefreshReason::ProxyChanged))
        );
        kept(&mut state);
        assert_eq!(
            state.take_mint_slot(None, 0, false),
            Err(MintRefusal::Refresh(RefreshReason::ViewClosed))
        );
        kept(&mut state);
        // Inside the refresh margin (== one mint timeout) and at expiry.
        assert_eq!(
            state.take_mint_slot(None, 3_600_000 - REFRESH_MARGIN_MS, true),
            Err(MintRefusal::Refresh(RefreshReason::ExpiringSoon))
        );
        kept(&mut state);
        assert_eq!(
            state.take_mint_slot(None, 3_600_000, true),
            Err(MintRefusal::Refresh(RefreshReason::Expired))
        );
        // Mint cap: exactly MAX mints, then refresh.
        kept(&mut state);
        for _ in 0..MAX_MINTS_PER_ATTESTATION {
            assert_eq!(state.take_mint_slot(None, 0, true), Ok(()));
        }
        assert_eq!(
            state.take_mint_slot(None, 0, true),
            Err(MintRefusal::Refresh(RefreshReason::MintCapReached))
        );
        assert!(!state.has_attestation());
        // Expiry timer for the kept generation discards it.
        let (generation, _) = kept(&mut state);
        assert!(state.expiry_timer_fired(generation));
        assert!(!state.has_attestation());
    }

    #[test]
    fn debug_never_prints_the_proxy() {
        let mut state = AttestationState::new();
        state.record_attestation(Some("http://user:secret@proxy:8080"), 0, 3600.0, 0);
        let shown = format!(
            "{state:?} {:?}",
            proxy_config(Some("http://user:secret@proxy"))
        );
        assert!(!shown.contains("secret"), "{shown}");
        assert!(!shown.contains("@proxy"), "{shown}");
        assert!(shown.contains("has_proxy: true"), "{shown}");
    }
}
