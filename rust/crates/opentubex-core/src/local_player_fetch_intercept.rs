//! Intercepting `/player` responses during a video load, ported from
//! the `fetchFunc` closure inside `loadLocalVideoInfo` in
//! `src/renderer/helpers/api/local.js`. Reading the paid-promotion
//! duration and the premiere state out of a response is ported in
//! `paid_promotion` and the premiere helpers; that this closure
//! watches only player responses, stamps when one arrived, and fills
//! those two facts in once was not.
//!
//! Caller boundary: the fetch itself, reading the body, parsing the
//! JSON, and rebuilding a `Response` from the text stay with the
//! caller, which feeds the URL, the status, and the extracted facts
//! in and applies the plan named here. `now_ms` is `Date.now()`. No
//! JavaScript unit test covers this closure directly, so the tests
//! follow the source branches.

/// Only player responses are inspected; every other request the load
/// makes passes straight through. The check is a plain prefix on
/// `input.url`, so a URL merely starting with this string counts,
/// query or not, and a request without a `url` never does.
pub const PLAYER_URL_PREFIX: &str = "https://www.youtube.com/youtubei/v1/player";

/// Whether this request's response is inspected for the arrival
/// time, the paid-promotion duration, and the premiere state.
/// `None` is a request with no `url` property.
pub fn intercepts_player_response(url: Option<&str>) -> bool {
    url.is_some_and(|url| url.starts_with(PLAYER_URL_PREFIX))
}

/// How the load's abort signal combines with a request's own. The
/// request signal is `init?.signal ?? input?.signal`, so a nullish
/// one in `init` falls back to the request object's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalPlan {
    /// No load signal: the request keeps whatever it carried.
    Unchanged,
    /// The load signal replaces the request's (it had none).
    LoadSignal,
    /// Both signals abort the request: `anyRequestSignal`.
    Combined,
}

pub fn signal_plan(
    has_load_signal: bool,
    init_has_signal: bool,
    input_has_signal: bool,
) -> SignalPlan {
    if !has_load_signal {
        SignalPlan::Unchanged
    } else if init_has_signal || input_has_signal {
        SignalPlan::Combined
    } else {
        SignalPlan::LoadSignal
    }
}

/// What happens to a response. A refusal is returned unread:
/// youtubei.js reports it with its HTTP status, and an HTML error
/// page would only fail to parse here. An inspected body can only
/// be read once, so the caller returns a rebuilt response carrying
/// the same text, status, status text, and headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponsePlan {
    /// Hand the response back as it arrived.
    Passthrough,
    /// Read the text, stamp the arrival, fill the facts, rebuild.
    InspectAndRebuild,
}

pub fn response_plan(intercepted: bool, response_ok: bool) -> ResponsePlan {
    if intercepted && response_ok {
        ResponsePlan::InspectAndRebuild
    } else {
        ResponsePlan::Passthrough
    }
}

/// The facts the load collects from whichever player response
/// reaches it first: intercepted `/player` answers, the direct
/// request, the watch page, the account's response, and the later
/// paid-promotion request all fill the same two slots.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InterceptedPlayerFacts {
    /// When the last inspected response arrived. Unlike the other
    /// two this is overwritten, never filled in once, and the load
    /// stamps it again when the watch page (or direct request)
    /// finishes, so the ad end time counts from the later moment.
    pub response_time_ms: Option<i64>,
    /// `paidPromotionDurationMs`, starting at `null`. A response
    /// without the disclosure yields `null` again, so the slot
    /// stays open for a later response instead of sticking.
    pub paid_promotion_duration_ms: Option<f64>,
    /// `isPremiere`, starting at `undefined`. A live response whose
    /// details do not say whether it is live content yields
    /// `undefined` again and likewise leaves the slot open; a
    /// settled `false` sticks.
    pub is_premiere: Option<bool>,
}

impl InterceptedPlayerFacts {
    /// An inspected `/player` response arrived: stamp the time and
    /// fill each fact only if no earlier response settled it
    /// (`??=`).
    pub fn record_player_response(
        &mut self,
        now_ms: i64,
        paid_promotion_duration_ms: Option<f64>,
        is_premiere: Option<bool>,
    ) {
        self.response_time_ms = Some(now_ms);
        self.observe_player_response(paid_promotion_duration_ms, is_premiere);
    }

    /// A player response the load already holds (direct, watch
    /// page, account, or the paid-promotion request) fills the
    /// facts the same way, without touching the arrival stamp.
    pub fn observe_player_response(
        &mut self,
        paid_promotion_duration_ms: Option<f64>,
        is_premiere: Option<bool>,
    ) {
        if self.paid_promotion_duration_ms.is_none() {
            self.paid_promotion_duration_ms = paid_promotion_duration_ms;
        }
        if self.is_premiere.is_none() {
            self.is_premiere = is_premiere;
        }
    }

    /// The watch page or direct request finished: the stamp moves
    /// to now even if an intercepted response set it earlier.
    pub fn record_load_finished(&mut self, now_ms: i64) {
        self.response_time_ms = Some(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_player_urls_are_inspected() {
        assert!(intercepts_player_response(Some(PLAYER_URL_PREFIX)));
        assert!(intercepts_player_response(Some(
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
        )));
        // A plain prefix: a longer path segment still counts.
        assert!(intercepts_player_response(Some(
            "https://www.youtube.com/youtubei/v1/player2"
        )));
        assert!(!intercepts_player_response(Some(
            "https://www.youtube.com/youtubei/v1/next"
        )));
        assert!(!intercepts_player_response(Some(
            "https://www.youtube.com/watch?v=abc"
        )));
        // `input.url?.startsWith(...)` is falsy without a url, and
        // the scheme and host are part of the prefix.
        assert!(!intercepts_player_response(None));
        assert!(!intercepts_player_response(Some("")));
        assert!(!intercepts_player_response(Some(
            "http://www.youtube.com/youtubei/v1/player"
        )));
        assert!(!intercepts_player_response(Some(
            "https://music.youtube.com/youtubei/v1/player"
        )));
    }

    #[test]
    fn the_load_signal_combines_with_a_request_signal() {
        assert_eq!(signal_plan(false, false, false), SignalPlan::Unchanged);
        assert_eq!(signal_plan(false, true, true), SignalPlan::Unchanged);
        assert_eq!(signal_plan(true, false, false), SignalPlan::LoadSignal);
        assert_eq!(signal_plan(true, true, false), SignalPlan::Combined);
        // A nullish `init.signal` falls back to `input.signal`.
        assert_eq!(signal_plan(true, false, true), SignalPlan::Combined);
    }

    #[test]
    fn refusals_and_other_requests_pass_through_unread() {
        assert_eq!(response_plan(true, true), ResponsePlan::InspectAndRebuild);
        assert_eq!(response_plan(true, false), ResponsePlan::Passthrough);
        assert_eq!(response_plan(false, true), ResponsePlan::Passthrough);
        assert_eq!(response_plan(false, false), ResponsePlan::Passthrough);
    }

    #[test]
    fn facts_fill_once_but_the_stamp_moves() {
        let mut facts = InterceptedPlayerFacts::default();
        assert_eq!(facts.response_time_ms, None);
        facts.record_player_response(1_000, Some(5_000.0), Some(true));
        facts.record_player_response(2_000, Some(9_000.0), Some(false));
        assert_eq!(facts.response_time_ms, Some(2_000));
        assert_eq!(facts.paid_promotion_duration_ms, Some(5_000.0));
        assert_eq!(facts.is_premiere, Some(true));
        facts.record_load_finished(3_500);
        assert_eq!(facts.response_time_ms, Some(3_500));
    }

    #[test]
    fn unsettled_facts_stay_open_for_a_later_response() {
        let mut facts = InterceptedPlayerFacts::default();
        // No disclosure and an undecided premiere state settle
        // nothing, exactly like assigning `null`/`undefined` with
        // `??=`.
        facts.record_player_response(1_000, None, None);
        assert_eq!(facts.paid_promotion_duration_ms, None);
        assert_eq!(facts.is_premiere, None);
        facts.observe_player_response(Some(5_000.0), Some(false));
        assert_eq!(facts.paid_promotion_duration_ms, Some(5_000.0));
        assert_eq!(facts.is_premiere, Some(false));
        // Observing does not move the arrival stamp, and a settled
        // `false` is not reopened.
        assert_eq!(facts.response_time_ms, Some(1_000));
        facts.observe_player_response(Some(1.0), Some(true));
        assert_eq!(facts.paid_promotion_duration_ms, Some(5_000.0));
        assert_eq!(facts.is_premiere, Some(false));
    }

    #[test]
    fn each_fact_settles_independently() {
        let mut facts = InterceptedPlayerFacts::default();
        facts.observe_player_response(Some(5_000.0), None);
        facts.observe_player_response(None, Some(true));
        assert_eq!(facts.paid_promotion_duration_ms, Some(5_000.0));
        assert_eq!(facts.is_premiere, Some(true));
    }
}
