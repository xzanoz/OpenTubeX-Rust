//! Failed subscription feeds of the session, ported from
//! `src/renderer/helpers/subscriptionRefreshErrors.js`.
//!
//! Caller boundary: fetching feeds, showing error boxes, and
//! reactivity stay with the caller; this holds the error state and
//! the shown-box registry as plain data. Timestamps are
//! milliseconds as in JavaScript, supplied by the caller where the
//! original defaults to `Date.now()`. No JavaScript test covers this
//! module directly, so the tests below follow the source branches.

/// A feed of a channel that can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionFeed {
    Videos,
    Shorts,
    Live,
    Posts,
}

/// Why a feed fetch failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionFeedError {
    /// Readable failure reasons.
    pub reasons: Vec<String>,
    /// Technical details for bug reports.
    pub trace: String,
    /// The channel does not exist anymore or was terminated.
    pub unavailable: bool,
}

/// A stored failure, with when the fetch failed.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredSubscriptionFeedError {
    pub error: SubscriptionFeedError,
    pub timestamp: f64,
}

/// The failed feeds of channels whose last fetch failed. Entries
/// last for the session, until a later fetch of the feed succeeds
/// or the user dismisses them.
type ErrorBoxPredicate = Box<dyn Fn(SubscriptionFeed, &str) -> bool>;

#[derive(Default)]
pub struct SubscriptionChannelErrors {
    channels: Vec<(String, Vec<(SubscriptionFeed, StoredSubscriptionFeedError)>)>,
    shown_error_boxes: Vec<(u64, ErrorBoxPredicate)>,
    next_shown_box_id: u64,
}

impl SubscriptionChannelErrors {
    pub fn new() -> Self {
        Self::default()
    }

    /// The stored errors of a channel, in first-failed feed order.
    pub fn errors_for(
        &self,
        channel_id: &str,
    ) -> Option<&[(SubscriptionFeed, StoredSubscriptionFeedError)]> {
        self.channels
            .iter()
            .find(|(id, _)| id == channel_id)
            .map(|(_, errors)| errors.as_slice())
    }

    /// Records a failed feed. Background refreshes are imported
    /// later, so their results can be older than a foreground
    /// refresh's: an error older than the stored one for the feed
    /// is dropped. Returns whether the channel had no error before.
    pub fn set_subscription_channel_error(
        &mut self,
        channel_id: &str,
        feed: SubscriptionFeed,
        error: SubscriptionFeedError,
        timestamp: f64,
    ) -> bool {
        let stored = StoredSubscriptionFeedError { error, timestamp };
        match self.channels.iter_mut().find(|(id, _)| id == channel_id) {
            Some((_, errors)) => {
                match errors.iter_mut().find(|(existing, _)| *existing == feed) {
                    Some((_, existing)) => {
                        if existing.timestamp > timestamp {
                            return false;
                        }
                        *existing = stored;
                    }
                    None => errors.push((feed, stored)),
                }
                false
            }
            None => {
                self.channels
                    .push((channel_id.to_string(), vec![(feed, stored)]));
                true
            }
        }
    }

    /// Clears the errors of feeds that loaded at `fetched_at`,
    /// keeping errors of later fetches. Pass `f64::INFINITY` to
    /// clear regardless of when the feeds loaded, as the original's
    /// default does.
    pub fn clear_subscription_channel_errors(
        &mut self,
        channel_id: &str,
        feeds: &[SubscriptionFeed],
        fetched_at: f64,
    ) {
        let Some(at) = self.channels.iter().position(|(id, _)| id == channel_id) else {
            return;
        };
        let errors = &self.channels[at].1;
        let cleared: Vec<SubscriptionFeed> = feeds
            .iter()
            .copied()
            .filter(|feed| {
                !errors
                    .iter()
                    .find(|(existing, _)| existing == feed)
                    .is_some_and(|(_, error)| error.timestamp > fetched_at)
            })
            .collect();
        if !cleared
            .iter()
            .any(|feed| errors.iter().any(|(existing, _)| existing == feed))
        {
            return;
        }
        self.channels[at]
            .1
            .retain(|(feed, _)| !cleared.contains(feed));
        if self.channels[at].1.is_empty() {
            self.channels.remove(at);
        }
    }

    /// Registers a visible error box, so that refreshes don't
    /// notify about failures the user can already see. Returns the
    /// registration to pass to
    /// [`Self::unregister_shown_subscription_error_box`].
    pub fn register_shown_subscription_error_box(
        &mut self,
        lists_error: impl Fn(SubscriptionFeed, &str) -> bool + 'static,
    ) -> u64 {
        let id = self.next_shown_box_id;
        self.next_shown_box_id += 1;
        self.shown_error_boxes.push((id, Box::new(lists_error)));
        id
    }

    /// Removes a registration from
    /// [`Self::register_shown_subscription_error_box`].
    pub fn unregister_shown_subscription_error_box(&mut self, id: u64) {
        self.shown_error_boxes
            .retain(|(existing, _)| *existing != id);
    }

    /// Whether each error box the user can see right now lists a
    /// channel's error in a feed.
    pub fn is_subscription_channel_error_shown(
        &self,
        feed: SubscriptionFeed,
        channel_id: &str,
    ) -> bool {
        self.shown_error_boxes
            .iter()
            .any(|(_, lists_error)| lists_error(feed, channel_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(reason: &str) -> SubscriptionFeedError {
        SubscriptionFeedError {
            reasons: vec![reason.to_string()],
            trace: String::new(),
            unavailable: false,
        }
    }

    #[test]
    fn first_error_for_a_channel_reports_true() {
        let mut errors = SubscriptionChannelErrors::new();
        assert!(errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Videos,
            error("offline"),
            100.0,
        ));
        assert!(!errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Shorts,
            error("offline"),
            100.0,
        ));
        assert_eq!(errors.errors_for("channel").map(<[_]>::len), Some(2));
        assert_eq!(errors.errors_for("other"), None);
    }

    #[test]
    fn older_background_error_does_not_replace_a_newer_one() {
        let mut errors = SubscriptionChannelErrors::new();
        errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Videos,
            error("newer"),
            200.0,
        );
        assert!(!errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Videos,
            error("older"),
            100.0,
        ));
        let stored = &errors.errors_for("channel").unwrap()[0].1;
        assert_eq!(stored.error.reasons, vec!["newer"]);
        assert_eq!(stored.timestamp, 200.0);
        // The same age replaces, as only a strictly newer stored
        // error wins in the original.
        errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Videos,
            error("same age"),
            200.0,
        );
        assert_eq!(
            errors.errors_for("channel").unwrap()[0].1.error.reasons,
            vec!["same age"]
        );
    }

    #[test]
    fn clearing_keeps_errors_of_later_fetches() {
        let mut errors = SubscriptionChannelErrors::new();
        errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Videos,
            error("before load"),
            100.0,
        );
        errors.set_subscription_channel_error(
            "channel",
            SubscriptionFeed::Live,
            error("after load"),
            300.0,
        );
        errors.clear_subscription_channel_errors(
            "channel",
            &[SubscriptionFeed::Videos, SubscriptionFeed::Live],
            200.0,
        );
        let remaining = errors.errors_for("channel").unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].0, SubscriptionFeed::Live);

        errors.clear_subscription_channel_errors(
            "channel",
            &[SubscriptionFeed::Live],
            f64::INFINITY,
        );
        assert_eq!(errors.errors_for("channel"), None);
        // Clearing an unknown channel or feed is a no-op.
        errors.clear_subscription_channel_errors(
            "channel",
            &[SubscriptionFeed::Posts],
            f64::INFINITY,
        );
    }

    #[test]
    fn shown_error_boxes_register_and_unregister() {
        let mut errors = SubscriptionChannelErrors::new();
        assert!(!errors.is_subscription_channel_error_shown(SubscriptionFeed::Videos, "channel"));
        let registration = errors.register_shown_subscription_error_box(|feed, channel_id| {
            feed == SubscriptionFeed::Videos && channel_id == "channel"
        });
        assert!(errors.is_subscription_channel_error_shown(SubscriptionFeed::Videos, "channel"));
        assert!(!errors.is_subscription_channel_error_shown(SubscriptionFeed::Live, "channel"));
        errors.unregister_shown_subscription_error_box(registration);
        assert!(!errors.is_subscription_channel_error_shown(SubscriptionFeed::Videos, "channel"));
    }
}
