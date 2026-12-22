//! Port of `src/renderer/helpers/subscriptionFeedRefresh.js`:
//! refreshing a subscription feed, and the other visible feeds the
//! user chose to refresh together with it, one after another.
//!
//! Caller boundary: the store, the per-category refreshers in
//! `subscriptions.js`, sharing the channels' uploads between feeds
//! (`withSharedChannelUploads`), the Android refresh batch
//! (`withAndroidSubscriptionRefreshBatch`, titled with the
//! `Subscriptions.Subscriptions` and `Feed.Cancel Refresh` keys),
//! promises, and logging stay with the caller. It hands over the
//! `getSubscriptionFeedsRefreshedTogether` setting, the enabled
//! feed sources in order, and the refresh cancel count. No
//! JavaScript test covers this file, so the tests follow the
//! branches of the source.

/// A subscription feed category, as the refreshers are keyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubscriptionFeedCategory {
    Videos,
    Shorts,
    Live,
    Posts,
}

impl SubscriptionFeedCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Videos => "videos",
            Self::Shorts => "shorts",
            Self::Live => "live",
            Self::Posts => "posts",
        }
    }
}

/// The other feeds refreshed together with `category`, in enabled
/// source order. Automatic refreshes follow each feed's own
/// interval, and a feed the user did not choose to refresh together
/// refreshes alone.
pub fn other_feeds(
    category: SubscriptionFeedCategory,
    automatic: bool,
    refreshed_together: &[SubscriptionFeedCategory],
    enabled_sources: &[SubscriptionFeedCategory],
) -> Vec<SubscriptionFeedCategory> {
    if automatic || !refreshed_together.contains(&category) {
        return Vec::new();
    }
    enabled_sources
        .iter()
        .copied()
        .filter(|feed| *feed != category && refreshed_together.contains(feed))
        .collect()
}

/// The feeds one refresh run covers, the started feed first.
pub fn refresh_plan(
    category: SubscriptionFeedCategory,
    automatic: bool,
    refreshed_together: &[SubscriptionFeedCategory],
    enabled_sources: &[SubscriptionFeedCategory],
) -> Vec<SubscriptionFeedCategory> {
    let mut plan = vec![category];
    plan.extend(other_feeds(
        category,
        automatic,
        refreshed_together,
        enabled_sources,
    ));
    plan
}

/// `refreshSubscriptionFeeds` as a sequence: feeds refresh one
/// after another, sharing the channels' uploads, and a
/// cancellation between two feeds stops the rest, as no feed
/// refresh was running to receive it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshSequence {
    categories: Vec<SubscriptionFeedCategory>,
    next_index: usize,
    cancel_count_at_start: u64,
}

impl RefreshSequence {
    pub fn new(categories: Vec<SubscriptionFeedCategory>, cancel_count_at_start: u64) -> Self {
        Self {
            categories,
            next_index: 0,
            cancel_count_at_start,
        }
    }

    /// The next feed to refresh, or `None` when the sequence is
    /// done or the cancel count moved since it started. After each
    /// feed the caller reports it through its `onRefreshed`
    /// callback before asking for the next.
    pub fn next_feed(&mut self, cancel_count: u64) -> Option<SubscriptionFeedCategory> {
        if cancel_count != self.cancel_count_at_start {
            return None;
        }
        let category = self.categories.get(self.next_index).copied()?;
        self.next_index += 1;
        Some(category)
    }
}

/// How `startSubscriptionFeedRefresh` splits its two promises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPlan {
    /// No other feeds: the feed's own refresh is both `result` and
    /// `refreshes`.
    SingleFeed,
    /// Several feeds: `result` resolves as soon as the started
    /// feed finishes, so its page can show results while the
    /// others still refresh; `refreshes` settles once all did.
    Together,
}

pub fn start_plan(other_feeds: &[SubscriptionFeedCategory]) -> StartPlan {
    if other_feeds.is_empty() {
        StartPlan::SingleFeed
    } else {
        StartPlan::Together
    }
}

/// What settles the started feed's `result` promise in a together
/// refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultSettlement {
    /// The started feed refreshed: resolve with its result.
    ResolveWithFeedResult,
    /// All feeds finished without the started one reporting:
    /// resolve with `null`, it didn't run.
    ResolveNull,
    /// A later feed failed after the result resolved: log it, as
    /// nothing else would see it.
    LogError,
    /// The refresh failed before the result resolved: reject.
    Reject,
}

/// The settlement for each event of a together refresh.
/// `result_resolved` is whether the started feed already reported.
pub fn result_settlement(event: RefreshEvent, result_resolved: bool) -> ResultSettlement {
    match event {
        RefreshEvent::StartedFeedRefreshed => ResultSettlement::ResolveWithFeedResult,
        RefreshEvent::AllFeedsFinished => ResultSettlement::ResolveNull,
        RefreshEvent::RefreshFailed => {
            if result_resolved {
                ResultSettlement::LogError
            } else {
                ResultSettlement::Reject
            }
        }
    }
}

/// An event of a together refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshEvent {
    StartedFeedRefreshed,
    AllFeedsFinished,
    RefreshFailed,
}

#[cfg(test)]
mod tests {
    use super::SubscriptionFeedCategory::*;
    use super::*;

    #[test]
    fn together_feeds_follow_enabled_source_order() {
        let together = [Videos, Live, Shorts];
        let enabled = [Shorts, Videos, Posts, Live];
        assert_eq!(
            other_feeds(Videos, false, &together, &enabled),
            vec![Shorts, Live]
        );
        assert_eq!(
            refresh_plan(Videos, false, &together, &enabled),
            vec![Videos, Shorts, Live]
        );
    }

    #[test]
    fn automatic_or_unchosen_feeds_refresh_alone() {
        let together = [Videos, Shorts];
        let enabled = [Videos, Shorts, Live, Posts];
        assert!(other_feeds(Videos, true, &together, &enabled).is_empty());
        assert!(other_feeds(Live, false, &together, &enabled).is_empty());
        assert_eq!(refresh_plan(Live, false, &together, &enabled), vec![Live]);
    }

    #[test]
    fn sequence_stops_when_the_cancel_count_moves() {
        let mut sequence = RefreshSequence::new(vec![Videos, Shorts, Live], 3);
        assert_eq!(sequence.next_feed(3), Some(Videos));
        assert_eq!(sequence.next_feed(4), None);
        // The cancellation also covers the feeds after it.
        assert_eq!(sequence.next_feed(4), None);

        let mut sequence = RefreshSequence::new(vec![Videos], 0);
        assert_eq!(sequence.next_feed(0), Some(Videos));
        assert_eq!(sequence.next_feed(0), None);
    }

    #[test]
    fn start_plan_splits_only_for_together_refreshes() {
        assert_eq!(start_plan(&[]), StartPlan::SingleFeed);
        assert_eq!(start_plan(&[Shorts]), StartPlan::Together);
    }

    #[test]
    fn result_settles_with_the_started_feed() {
        assert_eq!(
            result_settlement(RefreshEvent::StartedFeedRefreshed, false),
            ResultSettlement::ResolveWithFeedResult
        );
        assert_eq!(
            result_settlement(RefreshEvent::AllFeedsFinished, false),
            ResultSettlement::ResolveNull
        );
        assert_eq!(
            result_settlement(RefreshEvent::RefreshFailed, false),
            ResultSettlement::Reject
        );
        assert_eq!(
            result_settlement(RefreshEvent::RefreshFailed, true),
            ResultSettlement::LogError
        );
    }
}
