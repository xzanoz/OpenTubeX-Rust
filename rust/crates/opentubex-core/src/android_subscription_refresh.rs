//! Port of `src/renderer/helpers/androidSubscriptionRefresh.js`.
//!
//! Caller boundary: the Capacitor `SubscriptionRefresh` and
//! `LocalNotifications` plugins, the start controller (already
//! ported in `android_subscription_refresh_start`), promises,
//! and `Capacitor.convertFileSrc` stay with the caller; this
//! owns the pure decisions around them. Preserved quirks: a
//! missing plugin reports a refresh as acquired so the caller
//! proceeds unguarded, progress is deduplicated after rounding
//! per start, an empty fingerprint list still counts as a list
//! (JavaScript truthiness), and a batch caches its notification
//! permission answer for every start inside it.

/// Native plugin name registered once on Android.
pub const PLUGIN_NAME: &str = "SubscriptionRefresh";
/// Pending results per bridge call; each call waits for the UI
/// thread, which is busy while the app draws.
pub const RESULT_BATCH_SIZE: usize = 100;
/// Listener event names.
pub const NOTIFICATIONS_QUEUED_EVENT: &str = "notificationsQueued";
pub const CANCELLED_EVENT: &str = "cancelled";
/// Error when acknowledging pending results removes nothing.
pub const ACKNOWLEDGE_ERROR: &str = "Unable to acknowledge pending subscription refresh data";

/// Whether a permission display state needs a request first.
pub fn should_request_permission(display: &str) -> bool {
    display == "prompt" || display == "prompt-with-rationale"
}

/// Whether notifications are denied in a display state. A
/// failed permission check also reports not denied, matching
/// the original's catch.
pub fn notifications_denied(display: Option<&str>) -> bool {
    display == Some("denied")
}

/// Outcome of starting native refresh work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartOutcome {
    pub acquired: bool,
    pub notifications_denied: bool,
}

/// Start outcome with no plugin: acquired, nothing denied, so
/// the refresh runs without native guarding.
pub fn start_without_plugin() -> StartOutcome {
    StartOutcome {
        acquired: true,
        notifications_denied: false,
    }
}

/// Start outcome when the start controller already has a start
/// for another refresh: not acquired, permission not asked.
pub fn start_rejected() -> StartOutcome {
    StartOutcome {
        acquired: false,
        notifications_denied: false,
    }
}

/// Start outcome once the native start resolves: acquired only
/// when it handed back a token.
pub fn start_resolved(token_present: bool, denied: bool) -> StartOutcome {
    StartOutcome {
        acquired: token_present,
        notifications_denied: denied,
    }
}

/// Progress as sent natively: JavaScript `Math.round`, halves
/// toward positive infinity.
pub fn rounded_progress(progress: f64) -> i64 {
    (progress + 0.5).floor() as i64
}

/// The rounded progress to send, or `None` when this start
/// already sent the same rounded value.
pub fn progress_to_send(last_sent: Option<i64>, progress: f64) -> Option<i64> {
    let rounded = rounded_progress(progress);
    if last_sent == Some(rounded) {
        None
    } else {
        Some(rounded)
    }
}

/// Whether a queued progress update may still call natively:
/// its start must still be current and hold a token.
pub fn should_send_update(is_current: bool, token_present: bool) -> bool {
    is_current && token_present
}

/// Whether finishing may call natively: only with a token.
pub fn should_send_finish(token_present: bool) -> bool {
    token_present
}

/// Normalize a possibly missing native list to an empty list,
/// as the upload-notification and pending-result reads do.
pub fn normalize_list<T>(list: Option<Vec<T>>) -> Vec<T> {
    list.unwrap_or_default()
}

/// Whether native refresh work is active; only an exact `true`
/// from the plugin counts, and no plugin means inactive.
pub fn is_active(plugin_present: bool, active: Option<bool>) -> bool {
    plugin_present && active == Some(true)
}

/// Pending-results request: the feed imported last comes first
/// so its tab shows loading once; an empty feed type is omitted
/// (JavaScript falsiness), and the limit is the batch size.
pub fn pending_results_request(feed_type: Option<&str>) -> (Option<&str>, usize) {
    (feed_type.filter(|feed| !feed.is_empty()), RESULT_BATCH_SIZE)
}

/// Where the pending-result source reads from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultSource {
    /// Electron completes results before queueing them and
    /// hands them back one at a time.
    Electron,
    Android,
    /// No plugin: no results.
    None,
}

pub fn result_source(is_electron: bool, plugin_present: bool) -> ResultSource {
    if is_electron {
        ResultSource::Electron
    } else if plugin_present {
        ResultSource::Android
    } else {
        ResultSource::None
    }
}

/// How acknowledging pending results proceeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcknowledgeAction {
    /// Electron acknowledges each id in turn and never skips.
    ElectronEach,
    /// One native call with ids and skipped ids.
    Native,
    /// No plugin, or nothing to acknowledge.
    Skip,
}

pub fn acknowledge_action(
    is_electron: bool,
    plugin_present: bool,
    ids_len: usize,
) -> AcknowledgeAction {
    if is_electron {
        AcknowledgeAction::ElectronEach
    } else if plugin_present && ids_len > 0 {
        AcknowledgeAction::Native
    } else {
        AcknowledgeAction::Skip
    }
}

/// Native acknowledgement succeeds only when it removed rows.
pub fn acknowledge_result(removed: bool) -> Result<(), &'static str> {
    if removed {
        Ok(())
    } else {
        Err(ACKNOWLEDGE_ERROR)
    }
}

/// Batch state: the notification permission answer asked once
/// while the activity is available, reused by starts inside
/// the batch and cleared when it ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshBatch {
    notifications_denied: Option<bool>,
}

impl RefreshBatch {
    pub fn new() -> Self {
        RefreshBatch {
            notifications_denied: None,
        }
    }

    /// Begin a batch. The cached answer is only stored when the
    /// native batch was acquired; otherwise the refresh does
    /// not run and nothing is cached. Returns whether to run.
    pub fn begin(&mut self, acquired: bool, denied: bool) -> bool {
        if acquired {
            self.notifications_denied = Some(denied);
        }
        acquired
    }

    /// The cached permission answer for a start, or `None` when
    /// the start must ask for itself.
    pub fn cached_notifications_denied(&self) -> Option<bool> {
        self.notifications_denied
    }

    /// End the batch, clearing the cached answer even when the
    /// native end call fails.
    pub fn end(&mut self) {
        self.notifications_denied = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_states() {
        assert!(should_request_permission("prompt"));
        assert!(should_request_permission("prompt-with-rationale"));
        assert!(!should_request_permission("granted"));
        assert!(!should_request_permission("denied"));
        assert!(notifications_denied(Some("denied")));
        assert!(!notifications_denied(Some("granted")));
        assert!(!notifications_denied(None));
    }

    #[test]
    fn start_outcomes() {
        assert_eq!(
            start_without_plugin(),
            StartOutcome {
                acquired: true,
                notifications_denied: false
            }
        );
        assert_eq!(
            start_rejected(),
            StartOutcome {
                acquired: false,
                notifications_denied: false
            }
        );
        assert!(start_resolved(true, true).acquired);
        assert!(start_resolved(true, true).notifications_denied);
        assert!(!start_resolved(false, false).acquired);
    }

    #[test]
    fn progress_rounds_and_deduplicates() {
        assert_eq!(rounded_progress(41.4), 41);
        assert_eq!(rounded_progress(41.5), 42);
        assert_eq!(rounded_progress(-1.5), -1);
        assert_eq!(progress_to_send(None, 41.4), Some(41));
        assert_eq!(progress_to_send(Some(41), 41.49), None);
        assert_eq!(progress_to_send(Some(41), 41.5), Some(42));
        assert!(should_send_update(true, true));
        assert!(!should_send_update(false, true));
        assert!(!should_send_update(true, false));
        assert!(should_send_finish(true));
        assert!(!should_send_finish(false));
    }

    #[test]
    fn results_and_acknowledgement() {
        assert_eq!(
            pending_results_request(Some("videos")),
            (Some("videos"), 100)
        );
        assert_eq!(pending_results_request(Some("")), (None, 100));
        assert_eq!(pending_results_request(None), (None, 100));
        assert_eq!(result_source(true, false), ResultSource::Electron);
        assert_eq!(result_source(false, true), ResultSource::Android);
        assert_eq!(result_source(false, false), ResultSource::None);
        assert_eq!(
            acknowledge_action(true, false, 0),
            AcknowledgeAction::ElectronEach
        );
        assert_eq!(
            acknowledge_action(false, true, 2),
            AcknowledgeAction::Native
        );
        assert_eq!(acknowledge_action(false, true, 0), AcknowledgeAction::Skip);
        assert_eq!(acknowledge_action(false, false, 2), AcknowledgeAction::Skip);
        assert_eq!(acknowledge_result(true), Ok(()));
        assert_eq!(acknowledge_result(false), Err(ACKNOWLEDGE_ERROR));
    }

    #[test]
    fn lists_and_activity() {
        assert_eq!(normalize_list::<i32>(None), Vec::<i32>::new());
        assert_eq!(normalize_list(Some(vec![1, 2])), vec![1, 2]);
        assert!(is_active(true, Some(true)));
        assert!(!is_active(true, Some(false)));
        assert!(!is_active(true, None));
        assert!(!is_active(false, Some(true)));
    }

    #[test]
    fn batch_caches_permission_answer() {
        let mut batch = RefreshBatch::new();
        assert_eq!(batch.cached_notifications_denied(), None);
        assert!(!batch.begin(false, true));
        assert_eq!(batch.cached_notifications_denied(), None);
        assert!(batch.begin(true, true));
        assert_eq!(batch.cached_notifications_denied(), Some(true));
        batch.end();
        assert_eq!(batch.cached_notifications_denied(), None);
    }
}
