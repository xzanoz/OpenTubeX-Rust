//! Loading the WEB legacy formats beside visionOS streams, ported
//! from `webLegacyFormats`, `requestWebLegacyFormats`, and the
//! `loadLegacyFormats` closure in `loadLocalVideoInfo`
//! (`src/renderer/helpers/api/local.js`). visionOS has no muxed
//! formats, so the legacy formats stay the WEB ones, held back by
//! the WEB streams' preroll.
//!
//! Caller boundary: the `/player` request, deciphering, the
//! preroll timer, and rewriting each format's URL stay with the
//! caller, which feeds the facts in and applies the plan named
//! here. `now_ms` is `Date.now()`. No JavaScript unit test covers
//! this closure directly, so the tests follow the source branches.

/// How many legacy formats the page response contributes: only a
/// load playing visionOS streams keeps the WEB muxed formats, and
/// a response without streaming data contributes none
/// (`info.streaming_data?.formats ?? []`).
pub fn web_legacy_format_count(uses_vision_os_streams: bool, format_count: Option<usize>) -> usize {
    if uses_vision_os_streams {
        format_count.unwrap_or(0)
    } else {
        0
    }
}

/// The result carries a `loadLegacyFormats` loader only when there
/// are legacy formats to load; otherwise the field is `null`.
pub fn legacy_formats_loader_available(web_legacy_format_count: usize) -> bool {
    web_legacy_format_count > 0
}

/// Where the loader's formats come from. The page's own formats
/// need its variant of the player script, so they are reused only
/// when the playing response is some other response (the account's
/// or a fresh `/player` answer) or the page fits the loaded
/// script; otherwise a fresh request is made for this script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyFormatsSource {
    /// The page formats, with the WEB preroll end already known.
    ReusePageFormats,
    /// `requestWebLegacyFormats`: a new `/player` response whose
    /// own preroll holds its formats back from when it arrives.
    RequestFresh,
}

pub fn legacy_formats_source(
    playing_response_is_page_response: bool,
    page_streams_fit_player: bool,
) -> LegacyFormatsSource {
    if !playing_response_is_page_response || page_streams_fit_player {
        LegacyFormatsSource::ReusePageFormats
    } else {
        LegacyFormatsSource::RequestFresh
    }
}

/// The fresh `/player` request for the legacy formats, for the
/// player script loaded here. It carries no client override, so
/// the session's WEB client answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyFormatsRequest<'a> {
    pub path: &'static str,
    pub video_id: &'a str,
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
    pub vis: i64,
    pub splay: bool,
    pub lact_milliseconds: &'static str,
    pub signature_timestamp: i64,
    pub po_token: Option<&'a str>,
}

pub fn legacy_formats_request<'a>(
    video_id: &'a str,
    signature_timestamp: i64,
    po_token: Option<&'a str>,
) -> LegacyFormatsRequest<'a> {
    LegacyFormatsRequest {
        path: "/player",
        video_id,
        racy_check_ok: true,
        content_check_ok: true,
        vis: 0,
        splay: false,
        lact_milliseconds: "-1",
        signature_timestamp,
        po_token,
    }
}

/// The token the loader uses: the load's own when it minted one,
/// otherwise the deferred WEB streams token request's answer
/// (`contentPoToken ?? await requestWebStreamsToken?.()`). Only a
/// missing token falls through; an empty string is kept, as `??`
/// keeps it.
pub fn legacy_formats_token<'a>(
    content_po_token: Option<&'a str>,
    requested_token: Option<&'a str>,
) -> Option<&'a str> {
    content_po_token.or(requested_token)
}

/// When a fresh response's preroll ends: its arrival plus the
/// total ad time extracted from it.
pub fn fresh_ad_end_time_unix_ms(now_ms: i64, total_ad_time_ms: f64) -> f64 {
    now_ms as f64 + total_ad_time_ms
}

/// How long the loader waits out the preroll before returning the
/// deciphered formats (`setTimeout` of `adEndTimeUnixMs -
/// Date.now()`). A preroll already over yields a negative delay,
/// which the timer treats as no wait.
pub fn preroll_wait_ms(ad_end_time_unix_ms: f64, now_ms: i64) -> f64 {
    ad_end_time_unix_ms - now_ms as f64
}

/// The `pot` parameter stamped on each format URL, present only
/// for a truthy token: an empty string stamps nothing.
pub fn pot_parameter(po_token: Option<&str>) -> Option<&str> {
    po_token.filter(|token| !token.is_empty())
}

/// The single-flight state of `legacyFormatsRequest`: concurrent
/// calls share one load, a success is cached for the rest of the
/// load, and a failure clears the slot so the next call retries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegacyFormatsGate {
    started: bool,
}

impl LegacyFormatsGate {
    /// Whether this call starts the load (`false` joins the one
    /// already running or cached).
    pub fn begin(&mut self) -> bool {
        if self.started {
            false
        } else {
            self.started = true;
            true
        }
    }

    /// The load settled. Only a failure reopens the gate.
    pub fn finish(&mut self, succeeded: bool) {
        if !succeeded {
            self.started = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_vision_os_playback_keeps_the_web_muxed_formats() {
        assert_eq!(web_legacy_format_count(true, Some(3)), 3);
        assert_eq!(web_legacy_format_count(true, Some(0)), 0);
        assert_eq!(web_legacy_format_count(true, None), 0);
        assert_eq!(web_legacy_format_count(false, Some(3)), 0);
        assert_eq!(web_legacy_format_count(false, None), 0);
    }

    #[test]
    fn the_loader_exists_only_with_formats_to_load() {
        assert!(legacy_formats_loader_available(1));
        assert!(!legacy_formats_loader_available(0));
    }

    #[test]
    fn page_formats_need_their_script_variant() {
        // Another response plays: the page formats are reused
        // whatever script the page was made for.
        assert_eq!(
            legacy_formats_source(false, false),
            LegacyFormatsSource::ReusePageFormats
        );
        assert_eq!(
            legacy_formats_source(false, true),
            LegacyFormatsSource::ReusePageFormats
        );
        assert_eq!(
            legacy_formats_source(true, true),
            LegacyFormatsSource::ReusePageFormats
        );
        assert_eq!(
            legacy_formats_source(true, false),
            LegacyFormatsSource::RequestFresh
        );
    }

    #[test]
    fn the_fresh_request_asks_the_session_client() {
        let request = legacy_formats_request("abc", 12_345, Some("tok"));
        assert_eq!(request.path, "/player");
        assert_eq!(request.video_id, "abc");
        assert!(request.racy_check_ok);
        assert!(request.content_check_ok);
        assert_eq!(request.vis, 0);
        assert!(!request.splay);
        assert_eq!(request.lact_milliseconds, "-1");
        assert_eq!(request.signature_timestamp, 12_345);
        assert_eq!(request.po_token, Some("tok"));
        assert_eq!(legacy_formats_request("abc", 1, None).po_token, None);
    }

    #[test]
    fn the_token_falls_through_only_when_missing() {
        assert_eq!(legacy_formats_token(Some("own"), Some("late")), Some("own"));
        assert_eq!(legacy_formats_token(None, Some("late")), Some("late"));
        assert_eq!(legacy_formats_token(None, None), None);
        // `??` keeps an empty string; it does not ask again.
        assert_eq!(legacy_formats_token(Some(""), Some("late")), Some(""));
    }

    #[test]
    fn the_preroll_wait_counts_from_the_response() {
        assert_eq!(fresh_ad_end_time_unix_ms(1_000, 15_000.0), 16_000.0);
        assert_eq!(preroll_wait_ms(16_000.0, 10_000), 6_000.0);
        assert_eq!(preroll_wait_ms(16_000.0, 16_000), 0.0);
        // Already over: the timer clamps the negative delay.
        assert_eq!(preroll_wait_ms(16_000.0, 20_000), -4_000.0);
    }

    #[test]
    fn only_a_truthy_token_is_stamped() {
        assert_eq!(pot_parameter(Some("tok")), Some("tok"));
        assert_eq!(pot_parameter(Some("")), None);
        assert_eq!(pot_parameter(None), None);
    }

    #[test]
    fn one_load_runs_and_only_failure_reopens_the_gate() {
        let mut gate = LegacyFormatsGate::default();
        assert!(gate.begin());
        assert!(!gate.begin());
        gate.finish(false);
        assert!(gate.begin());
        gate.finish(true);
        // A success stays cached.
        assert!(!gate.begin());
    }
}
