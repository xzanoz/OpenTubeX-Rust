//! Port of `src/renderer/composables/useSubscriptionChannelUpdates.js`.
//!
//! Caller boundary: Vue watchers and lifecycle, the window event listener,
//! timers, the store, and rebuilding the feed stay with the caller. This
//! module decides which tabs count, how long publishing waits, and what
//! each watcher does with a pending update. Times are milliseconds, as
//! `Date.now()` gives them.

/// Rebuilding and sorting the whole feed for every channel would be
/// wasteful with hundreds of subscriptions, so updates are coalesced.
pub const FEED_UPDATE_INTERVAL_MS: f64 = 100.0;
/// Large refreshes publish in batches, waiting long enough to keep
/// publishing to a small share of the refresh time.
pub const LARGE_REFRESH_UPDATE_INTERVAL_MS: f64 = 2000.0;
pub const LARGE_REFRESH_IDLE_RATIO: f64 = 10.0;
pub const MAX_INCREMENTAL_CHANNELS: usize = 20;
/// Publishing waits until tab swipes and the tab organizer have settled.
pub const PAGE_GESTURE_GRACE_MS: f64 = 500.0;

/// The feed tabs whose channel updates are versioned.
pub const UPDATE_TABS: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// The index of a tab in [`UPDATE_TABS`], or `None` for anything else.
pub fn update_tab_index(tab: &str) -> Option<usize> {
    UPDATE_TABS.iter().position(|known| *known == tab)
}

/// Whether `tab in updateVersions` holds in the source. The `in` operator
/// also sees `Object.prototype`, so names like `toString` pass this check
/// even though they are not feed tabs; the source then increments a fresh
/// own property that no watcher reads.
pub fn tab_in_update_versions(tab: &str) -> bool {
    update_tab_index(tab).is_some()
        || matches!(
            tab,
            "constructor"
                | "hasOwnProperty"
                | "isPrototypeOf"
                | "propertyIsEnumerable"
                | "toLocaleString"
                | "toString"
                | "valueOf"
                | "__defineGetter__"
                | "__defineSetter__"
                | "__lookupGetter__"
                | "__lookupSetter__"
                | "__proto__"
        )
}

/// Whether this tab's feed is refreshing or importing.
pub fn is_refreshing(
    refresh_in_progress: bool,
    refresh_tab: Option<&str>,
    tab: &str,
    import_tab: Option<&str>,
) -> bool {
    (refresh_in_progress && refresh_tab == Some(tab)) || import_tab == Some(tab)
}

/// `Math.max`: a `NaN` on either side makes the result `NaN`, unlike
/// `f64::max`, which discards it.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// How long publishing waits between batches. A large refreshing feed
/// waits at least [`LARGE_REFRESH_UPDATE_INTERVAL_MS`], and ten times the
/// last publish's duration when that is longer.
pub fn update_interval(
    is_refreshing: bool,
    is_large_feed: bool,
    subscription_count: usize,
    last_publish_duration_ms: f64,
) -> f64 {
    if is_refreshing && (is_large_feed || subscription_count > MAX_INCREMENTAL_CHANNELS) {
        return js_max(
            LARGE_REFRESH_UPDATE_INTERVAL_MS,
            last_publish_duration_ms * LARGE_REFRESH_IDLE_RATIO,
        );
    }
    FEED_UPDATE_INTERVAL_MS
}

/// Whether the tab counts as presented: no tab context (`None`) and any
/// value but `false` count, as `isTabPresented?.value !== false` does.
pub fn is_presented(is_tab_presented: Option<bool>) -> bool {
    is_tab_presented != Some(false)
}

/// Whether a scheduled publish may run now.
pub fn should_run(is_active: bool, presented: bool, page_gesture_active: bool) -> bool {
    is_active && presented && !page_gesture_active
}

/// Whether a publish may be scheduled: not while one is already pending
/// or running, and not while the tab is away or a gesture runs.
pub fn should_schedule(
    is_active: bool,
    presented: bool,
    page_gesture_active: bool,
    publishing: bool,
    timeout_pending: bool,
) -> bool {
    is_active && presented && !page_gesture_active && !publishing && !timeout_pending
}

/// The timer delay for the next publish: the rest of the update interval
/// since the last publish and the rest of the gesture grace period,
/// whichever ends later, never negative.
pub fn schedule_delay_ms(
    now_ms: f64,
    last_run_ms: f64,
    page_gesture_ended_at_ms: f64,
    update_interval_ms: f64,
) -> f64 {
    let remaining = js_max(
        update_interval_ms - (now_ms - last_run_ms),
        PAGE_GESTURE_GRACE_MS - (now_ms - page_gesture_ended_at_ms),
    );
    js_max(remaining, 0.0)
}

/// The last publish's duration, from its start to after rendering.
pub fn publish_duration_ms(started_at_ms: f64, finished_at_ms: f64) -> f64 {
    finished_at_ms - started_at_ms
}

/// What the refreshing watcher does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshingChange {
    /// A new refresh shows its first channel without waiting for a batch:
    /// the last run resets to zero.
    ResetLastRun,
    /// A finished or cancelled refresh publishes its pending update
    /// without waiting for the batch: clear the timer and reschedule.
    ClearAndSchedule,
    Nothing,
}

pub fn on_refreshing_change(refreshing: bool, update_pending: bool) -> RefreshingChange {
    if refreshing {
        return RefreshingChange::ResetLastRun;
    }
    if update_pending {
        RefreshingChange::ClearAndSchedule
    } else {
        RefreshingChange::Nothing
    }
}

/// What the page gesture watcher does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureChange {
    /// A gesture starting cancels the pending timer.
    ClearTimeout,
    /// A gesture ending stamps the grace period and reschedules a pending
    /// update.
    StampAndSchedule,
    /// A gesture ending stamps the grace period; nothing is pending.
    StampOnly,
}

pub fn on_gesture_change(active: bool, update_pending: bool) -> GestureChange {
    if active {
        return GestureChange::ClearTimeout;
    }
    if update_pending {
        GestureChange::StampAndSchedule
    } else {
        GestureChange::StampOnly
    }
}

/// What the presented watcher does, when there is a tab context at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentedChange {
    ClearTimeout,
    Schedule,
    Nothing,
}

pub fn on_presented_change(presented: bool, update_pending: bool) -> PresentedChange {
    if !presented {
        return PresentedChange::ClearTimeout;
    }
    if update_pending {
        PresentedChange::Schedule
    } else {
        PresentedChange::Nothing
    }
}

/// Whether activation or a finished publish reschedules a pending update.
pub fn reschedule_pending(update_pending: bool) -> bool {
    update_pending
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_four_feed_tabs_are_versioned() {
        assert_eq!(update_tab_index("videos"), Some(0));
        assert_eq!(update_tab_index("posts"), Some(3));
        assert_eq!(update_tab_index("channels"), None);
        assert_eq!(update_tab_index(""), None);
    }

    #[test]
    fn the_in_operator_also_sees_the_prototype() {
        assert!(tab_in_update_versions("live"));
        assert!(tab_in_update_versions("toString"));
        assert!(tab_in_update_versions("__proto__"));
        assert!(!tab_in_update_versions("channels"));
        assert_eq!(update_tab_index("toString"), None);
    }

    #[test]
    fn refreshing_is_this_tabs_refresh_or_import() {
        assert!(is_refreshing(true, Some("videos"), "videos", None));
        assert!(!is_refreshing(true, Some("shorts"), "videos", None));
        assert!(!is_refreshing(false, Some("videos"), "videos", None));
        assert!(is_refreshing(false, None, "videos", Some("videos")));
        assert!(!is_refreshing(false, None, "videos", Some("live")));
    }

    #[test]
    fn small_or_idle_feeds_publish_every_hundred_ms() {
        assert_eq!(update_interval(false, true, 500, 900.0), 100.0);
        assert_eq!(update_interval(true, false, 20, 900.0), 100.0);
        assert_eq!(update_interval(true, false, 0, 0.0), 100.0);
    }

    #[test]
    fn large_refreshes_wait_two_seconds_or_ten_publish_durations() {
        assert_eq!(update_interval(true, true, 0, 100.0), 2000.0);
        assert_eq!(update_interval(true, false, 21, 100.0), 2000.0);
        assert_eq!(update_interval(true, true, 0, 300.0), 3000.0);
        assert!(update_interval(true, true, 0, f64::NAN).is_nan());
    }

    #[test]
    fn presented_means_not_explicitly_hidden() {
        assert!(is_presented(None));
        assert!(is_presented(Some(true)));
        assert!(!is_presented(Some(false)));
    }

    #[test]
    fn running_and_scheduling_have_their_gates() {
        assert!(should_run(true, true, false));
        assert!(!should_run(false, true, false));
        assert!(!should_run(true, false, false));
        assert!(!should_run(true, true, true));
        assert!(should_schedule(true, true, false, false, false));
        assert!(!should_schedule(true, true, false, true, false));
        assert!(!should_schedule(true, true, false, false, true));
    }

    #[test]
    fn delay_is_the_later_of_interval_and_gesture_grace() {
        // Last publish 40 ms ago of a 100 ms interval, gesture long over.
        assert_eq!(schedule_delay_ms(1040.0, 1000.0, 0.0, 100.0), 60.0);
        // Gesture ended 100 ms ago, so 400 ms of grace remain.
        assert_eq!(schedule_delay_ms(1100.0, 0.0, 1000.0, 100.0), 400.0);
        // Both long past: publish at once, never a negative delay.
        assert_eq!(schedule_delay_ms(10000.0, 0.0, 0.0, 100.0), 0.0);
        // A fresh refresh resets the last run to zero, so no wait.
        assert_eq!(schedule_delay_ms(5000.0, 0.0, 0.0, 2000.0), 0.0);
        assert!(schedule_delay_ms(f64::NAN, 0.0, 0.0, 100.0).is_nan());
    }

    #[test]
    fn publish_duration_spans_rendering() {
        assert_eq!(publish_duration_ms(1000.0, 1250.0), 250.0);
        assert_eq!(publish_duration_ms(1000.0, 1000.0), 0.0);
    }

    #[test]
    fn watchers_reset_clear_or_reschedule() {
        assert_eq!(
            on_refreshing_change(true, false),
            RefreshingChange::ResetLastRun
        );
        assert_eq!(
            on_refreshing_change(false, true),
            RefreshingChange::ClearAndSchedule
        );
        assert_eq!(
            on_refreshing_change(false, false),
            RefreshingChange::Nothing
        );
        assert_eq!(on_gesture_change(true, true), GestureChange::ClearTimeout);
        assert_eq!(
            on_gesture_change(false, true),
            GestureChange::StampAndSchedule
        );
        assert_eq!(on_gesture_change(false, false), GestureChange::StampOnly);
        assert_eq!(
            on_presented_change(false, true),
            PresentedChange::ClearTimeout
        );
        assert_eq!(on_presented_change(true, true), PresentedChange::Schedule);
        assert_eq!(on_presented_change(true, false), PresentedChange::Nothing);
        assert!(reschedule_pending(true));
        assert!(!reschedule_pending(false));
    }
}
