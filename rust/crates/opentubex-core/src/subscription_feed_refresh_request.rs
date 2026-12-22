//! In-memory subscription feed refresh requests, ported from
//! `src/renderer/helpers/subscriptionFeedRefreshRequest.js`. No
//! JavaScript parity test exists for this module, so the tests below
//! cover the branches of the source directly.
//!
//! Caller boundary: the caller owns the Vue refs and the window
//! event listener. It forwards each
//! `opentubex-subscription-refresh-reserved` event's
//! `detail === true` check to [`SubscriptionFeedRefreshRequest::set_reserved`],
//! calls [`SubscriptionFeedRefreshRequest::request`] for a request
//! from outside the Subscriptions page (such as the launcher's
//! Refresh shortcut; requests live only in memory, so reloads and
//! back navigation cannot repeat them), and lets the page ask
//! [`SubscriptionFeedRefreshRequest::take`] whenever its state
//! changes. A renderer runs one subscription refresh at a time; an
//! automatic one, such as when the app resumes, can turn out to
//! fetch nothing, so a request waits for it to end instead of
//! counting on it.

/// The Subscriptions page state `takeSubscriptionFeedRefreshRequest`
/// reads through its `getState` callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionPageState {
    pub presented: bool,
    pub has_tab: bool,
    pub refreshing: bool,
    pub ready: bool,
}

/// The requested and reserved flags of the source module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubscriptionFeedRefreshRequest {
    requested: bool,
    reserved: bool,
}

impl SubscriptionFeedRefreshRequest {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a reserved event: only `detail === true` reserves.
    pub fn set_reserved(&mut self, detail_is_true: bool) {
        self.reserved = detail_is_true;
    }

    /// `isSubscriptionRefreshReserved`.
    pub fn is_reserved(&self) -> bool {
        self.reserved
    }

    /// `requestSubscriptionFeedRefresh`.
    pub fn request(&mut self) {
        self.requested = true;
    }

    /// Whether a request is still waiting, for the caller to observe
    /// the flag the source keeps in its ref.
    pub fn is_requested(&self) -> bool {
        self.requested
    }

    /// `takeSubscriptionFeedRefreshRequest`: whether the page should
    /// start a refresh now. Without a request the page state is not
    /// even read, as in the source. A page that is not presented, or
    /// one whose feed tab is neither refreshing nor ready, keeps the
    /// request waiting. Otherwise the request is consumed: a running
    /// refresh of the shown feed fulfills it, a page without feed
    /// tabs drops it, and only an idle page with a tab starts one.
    pub fn take(&mut self, get_state: impl FnOnce() -> SubscriptionPageState) -> bool {
        if !self.requested {
            return false;
        }
        let state = get_state();
        if !state.presented {
            return false;
        }
        if state.has_tab && !state.refreshing && !state.ready {
            return false;
        }
        self.requested = false;
        state.has_tab && !state.refreshing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(
        presented: bool,
        has_tab: bool,
        refreshing: bool,
        ready: bool,
    ) -> SubscriptionPageState {
        SubscriptionPageState {
            presented,
            has_tab,
            refreshing,
            ready,
        }
    }

    #[test]
    fn reserved_follows_the_event_detail() {
        let mut request = SubscriptionFeedRefreshRequest::new();
        assert!(!request.is_reserved());
        request.set_reserved(true);
        assert!(request.is_reserved());
        request.set_reserved(false);
        assert!(!request.is_reserved());
    }

    #[test]
    fn without_a_request_the_page_state_is_not_read() {
        let mut request = SubscriptionFeedRefreshRequest::new();
        assert!(!request.take(|| panic!("getState must not be called")));
        assert!(!request.is_requested());
    }

    #[test]
    fn an_unpresented_page_keeps_the_request_waiting() {
        let mut request = SubscriptionFeedRefreshRequest::new();
        request.request();
        assert!(!request.take(|| state(false, true, false, true)));
        assert!(request.is_requested());
        // Once presented and ready, the same request starts a refresh.
        assert!(request.take(|| state(true, true, false, true)));
        assert!(!request.is_requested());
    }

    #[test]
    fn a_tab_that_is_neither_refreshing_nor_ready_keeps_waiting() {
        let mut request = SubscriptionFeedRefreshRequest::new();
        request.request();
        assert!(!request.take(|| state(true, true, false, false)));
        assert!(request.is_requested());
    }

    #[test]
    fn a_running_refresh_fulfills_the_request() {
        let mut request = SubscriptionFeedRefreshRequest::new();
        request.request();
        // Refreshing fulfills it whether or not the page is ready.
        assert!(!request.take(|| state(true, true, true, false)));
        assert!(!request.is_requested());

        request.request();
        assert!(!request.take(|| state(true, true, true, true)));
        assert!(!request.is_requested());
    }

    #[test]
    fn a_page_without_feed_tabs_drops_the_request() {
        let mut request = SubscriptionFeedRefreshRequest::new();
        request.request();
        assert!(!request.take(|| state(true, false, false, false)));
        assert!(!request.is_requested());
    }
}
