//! Port of `src/renderer/helpers/subscriptionRefreshEvents.js`: the
//! one event name shared by the subscription refresh publisher and
//! its listeners, kept in its own module so listeners do not pull
//! the publisher's API graph into the startup bundle.
//!
//! Caller boundary: dispatching the `CustomEvent` (with its
//! `{ tab }` detail, in `helpers/subscriptions.js`, which keeps a
//! synced copy of this name because unit tests evaluate that file
//! without its imports) and listening for it (in
//! `composables/useSubscriptionChannelUpdates.js`) stay with the
//! caller. There is no JavaScript unit test for this module, so
//! the tests below follow its single export.

/// The event dispatched on `window` each time a channel's
/// subscription refresh lands, so feed views can render what has
/// been fetched so far instead of waiting for the whole refresh.
pub const SUBSCRIPTION_REFRESH_CHANNEL_EVENT: &str = "opentubex-subscription-refresh-channel";

/// Whether an event name is the per-channel refresh event. The
/// match is exact: the sibling lifecycle events the publisher
/// also dispatches (`-started`, `-progress`, `-completed`,
/// `-finished`, `-cancelled`) are different events.
pub fn is_subscription_refresh_channel_event(event_name: &str) -> bool {
    event_name == SUBSCRIPTION_REFRESH_CHANNEL_EVENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_event_name_is_the_source_string() {
        assert_eq!(
            SUBSCRIPTION_REFRESH_CHANNEL_EVENT,
            "opentubex-subscription-refresh-channel"
        );
        assert!(is_subscription_refresh_channel_event(
            "opentubex-subscription-refresh-channel"
        ));
    }

    #[test]
    fn sibling_refresh_events_do_not_match() {
        for name in [
            "opentubex-subscription-refresh-started",
            "opentubex-subscription-refresh-progress",
            "opentubex-subscription-refresh-completed",
            "opentubex-subscription-refresh-finished",
            "opentubex-subscription-refresh-cancelled",
            "opentubex-subscription-refresh",
        ] {
            assert!(!is_subscription_refresh_channel_event(name), "{name}");
        }
    }

    #[test]
    fn near_misses_do_not_match() {
        assert!(!is_subscription_refresh_channel_event(""));
        assert!(!is_subscription_refresh_channel_event(
            "Opentubex-Subscription-Refresh-Channel"
        ));
        assert!(!is_subscription_refresh_channel_event(
            "opentubex-subscription-refresh-channel "
        ));
        assert!(!is_subscription_refresh_channel_event(
            "opentubex-subscription-refresh-channels"
        ));
    }
}
