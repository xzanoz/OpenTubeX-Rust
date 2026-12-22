//! Off-thread subscription feed processing, ported from
//! `processForegroundSubscriptionResponse`, `executeLocalBrowseRaw`,
//! `createSubscriptionInnertube`, and the
//! `offloadsSubscriptionFeedParsing` flag in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the background jobs, the Electron bridge, the
//! session, and fetching stay with the caller, which reports the
//! platform flags and whether the session exposes a raw fetch, and
//! performs the plans. There is no JavaScript unit test for these
//! helpers, so the tests follow the source branches.

/// Logged when background processing fails and parsing falls back to
/// the renderer.
pub const BACKGROUND_PROCESSING_FAILED_WARNING: &str =
    "Background feed processing failed; parsing in the renderer:";

/// Whether subscription feed parsing is offloaded at all: only the
/// native apps have somewhere to offload it to.
pub fn offloads_subscription_feed_parsing(is_native: bool) -> bool {
    is_native
}

/// How one subscription session is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubscriptionSessionOptions {
    /// Passed through untouched; the default is off.
    pub safety_mode: bool,
    /// On Capacitor the fetch asks for raw text, skipping the
    /// `Response` UTF-8 encoding when only raw text is needed.
    /// Elsewhere there is no custom fetch.
    pub raw_text_fetch: bool,
}

pub fn subscription_session_options(
    is_capacitor: bool,
    safety_mode: bool,
) -> SubscriptionSessionOptions {
    SubscriptionSessionOptions {
        safety_mode,
        raw_text_fetch: is_capacitor,
    }
}

/// Where a foreground subscription response is processed. The
/// options always gain the members-only and original-name settings
/// before this choice; Electron is checked before Capacitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForegroundProcessingPlan {
    /// Electron with raw JSON text: straight over the bridge, as a
    /// parsed graph would be copied on the renderer thread.
    ElectronRawText,
    /// Electron with a parsed graph: stringified in a background
    /// job first, so the bridge only carries the string.
    ElectronStringifyFirst,
    /// Capacitor: the `processSubscriptionFeed` background job.
    CapacitorBackgroundJob,
    /// Neither: no off-thread processing, the renderer parses.
    RendererOnly,
}

pub fn foreground_processing_plan(
    is_electron: bool,
    is_capacitor: bool,
    data_is_string: bool,
) -> ForegroundProcessingPlan {
    if is_electron {
        if data_is_string {
            ForegroundProcessingPlan::ElectronRawText
        } else {
            ForegroundProcessingPlan::ElectronStringifyFirst
        }
    } else if is_capacitor {
        ForegroundProcessingPlan::CapacitorBackgroundJob
    } else {
        ForegroundProcessingPlan::RendererOnly
    }
}

/// What a processing attempt yields the caller. Any failure is
/// swallowed into the same `None` as no offload, so the caller
/// parses in the renderer; a successful result passes through,
/// including an empty one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForegroundProcessingOutcome<T> {
    Processed(T),
    ParseInRenderer,
}

pub fn foreground_processing_outcome<T>(
    result: Result<Option<T>, ()>,
) -> ForegroundProcessingOutcome<T> {
    match result {
        Ok(Some(processed)) => ForegroundProcessingOutcome::Processed(processed),
        Ok(None) | Err(()) => ForegroundProcessingOutcome::ParseInRenderer,
    }
}

/// How a `/browse` payload is fetched for the off-thread parsers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowseRawPlan {
    /// The session's raw fetch: a POST of the JSON payload, read as
    /// text, so the parsers skip main-thread body encoding and
    /// `JSON.parse`.
    RawTextFetch,
    /// No raw fetch on the session: the regular actions call, whose
    /// parsed data is used instead.
    ActionsExecute,
}

pub fn browse_raw_plan(session_has_http_fetch: bool) -> BrowseRawPlan {
    if session_has_http_fetch {
        BrowseRawPlan::RawTextFetch
    } else {
        BrowseRawPlan::ActionsExecute
    }
}

/// The raw browse answer's shape: exactly one of raw text and parsed
/// data is present, mirroring the source's `null` for the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowseRawShape {
    pub success: bool,
    pub status_code: u16,
    pub has_raw_text: bool,
    pub has_data: bool,
}

/// The shape after the raw text fetch: success is the response's
/// `ok`, and the text is present even when empty.
pub fn browse_raw_shape_from_fetch(ok: bool, status_code: u16) -> BrowseRawShape {
    BrowseRawShape {
        success: ok,
        status_code,
        has_raw_text: true,
        has_data: false,
    }
}

/// The shape after the actions call: its own success and status,
/// with parsed data and no raw text.
pub fn browse_raw_shape_from_actions(success: bool, status_code: u16) -> BrowseRawShape {
    BrowseRawShape {
        success,
        status_code,
        has_raw_text: false,
        has_data: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_native_builds_offload() {
        assert!(offloads_subscription_feed_parsing(true));
        assert!(!offloads_subscription_feed_parsing(false));
    }

    #[test]
    fn only_capacitor_sessions_fetch_raw_text() {
        assert_eq!(
            subscription_session_options(true, false),
            SubscriptionSessionOptions {
                safety_mode: false,
                raw_text_fetch: true,
            }
        );
        assert_eq!(
            subscription_session_options(false, true),
            SubscriptionSessionOptions {
                safety_mode: true,
                raw_text_fetch: false,
            }
        );
    }

    #[test]
    fn electron_is_checked_before_capacitor() {
        assert_eq!(
            foreground_processing_plan(true, true, true),
            ForegroundProcessingPlan::ElectronRawText
        );
        assert_eq!(
            foreground_processing_plan(true, true, false),
            ForegroundProcessingPlan::ElectronStringifyFirst
        );
        assert_eq!(
            foreground_processing_plan(false, true, true),
            ForegroundProcessingPlan::CapacitorBackgroundJob
        );
        assert_eq!(
            foreground_processing_plan(false, false, false),
            ForegroundProcessingPlan::RendererOnly
        );
    }

    #[test]
    fn failures_and_empty_results_parse_in_the_renderer() {
        assert_eq!(
            foreground_processing_outcome(Ok(Some(7))),
            ForegroundProcessingOutcome::Processed(7)
        );
        assert_eq!(
            foreground_processing_outcome::<i32>(Ok(None)),
            ForegroundProcessingOutcome::ParseInRenderer
        );
        assert_eq!(
            foreground_processing_outcome::<i32>(Err(())),
            ForegroundProcessingOutcome::ParseInRenderer
        );
    }

    #[test]
    fn the_browse_shape_carries_text_or_data_never_both() {
        assert_eq!(browse_raw_plan(true), BrowseRawPlan::RawTextFetch);
        assert_eq!(browse_raw_plan(false), BrowseRawPlan::ActionsExecute);
        let fetched = browse_raw_shape_from_fetch(false, 403);
        assert!(!fetched.success);
        assert_eq!(fetched.status_code, 403);
        assert!(fetched.has_raw_text);
        assert!(!fetched.has_data);
        let executed = browse_raw_shape_from_actions(true, 200);
        assert!(executed.success);
        assert!(!executed.has_raw_text);
        assert!(executed.has_data);
    }
}
