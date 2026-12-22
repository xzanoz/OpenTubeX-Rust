//! Feeds refreshed together, ported from
//! `src/renderer/helpers/feedsRefreshedTogether.js`.
//!
//! Caller boundary: Vue refs, the store, `BroadcastChannel`, the feed
//! refresh/cancel functions and dynamic imports stay with the caller.
//! This module holds the tracked-refresh set and the subscription
//! cancellation counter, and decides which feeds refresh, cancel, or
//! start together; the caller runs the effects in the order the
//! original does. Refresh promises are caller-side tokens: `track`
//! records that a feed is tracked, and `settle` mirrors the tracked
//! promise settling, including the replacement check. No JS unit test
//! covers this module; the tests below come from the source branches.

/// A feed that can refresh together with the others, by its tab ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OtherFeed {
    Feeds,
    Platforms,
}

impl OtherFeed {
    pub fn as_str(self) -> &'static str {
        match self {
            OtherFeed::Feeds => "feeds",
            OtherFeed::Platforms => "platforms",
        }
    }
}

/// A feed whose refresh the user can start together with others: the
/// other feeds, and the subscription feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feed {
    Feeds,
    Platforms,
    Subscriptions,
}

impl Feed {
    pub fn as_str(self) -> &'static str {
        match self {
            Feed::Feeds => "feeds",
            Feed::Platforms => "platforms",
            Feed::Subscriptions => "subscriptions",
        }
    }

    pub fn from_other(feed: OtherFeed) -> Self {
        match feed {
            OtherFeed::Feeds => Feed::Feeds,
            OtherFeed::Platforms => Feed::Platforms,
        }
    }
}

/// `OTHER_FEEDS_REFRESHED_TOGETHER`: the other feeds the app supports,
/// in the order of their tabs. Without yt-dlp there are none.
pub fn other_feeds_refreshed_together(
    supports_yt_dlp: bool,
    supports_platform_follows: bool,
) -> Vec<OtherFeed> {
    if !supports_yt_dlp {
        return Vec::new();
    }
    let mut feeds = Vec::new();
    if supports_platform_follows {
        feeds.push(OtherFeed::Platforms);
    }
    feeds.push(OtherFeed::Feeds);
    feeds
}

/// The RSS feeds a together-refresh would refresh: none without yt-dlp
/// or with RSS feeds disabled. The caller passes the followed count.
pub fn refreshed_rss_feed_count(
    supports_yt_dlp: bool,
    enable_rss_feeds: bool,
    followed_rss_feeds: usize,
) -> usize {
    if supports_yt_dlp && enable_rss_feeds {
        followed_rss_feeds
    } else {
        0
    }
}

/// The other feeds that have nothing to refresh, which can't be chosen.
pub fn unavailable_other_feeds(
    supported: &[OtherFeed],
    refreshed_rss_feeds: usize,
    followed_channels: usize,
) -> Vec<OtherFeed> {
    supported
        .iter()
        .copied()
        .filter(|feed| match feed {
            OtherFeed::Feeds => refreshed_rss_feeds == 0,
            OtherFeed::Platforms => followed_channels == 0,
        })
        .collect()
}

/// The running refreshes the user started together, by feed, plus the
/// count of canceled subscription refreshes. A tracked entry carries a
/// generation so a later refresh of the same feed replaces it, as the
/// original's promise identity check does.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RefreshesTogether {
    tracked: Vec<(Feed, u64)>,
    next_generation: u64,
    subscription_cancellations: u64,
}

impl RefreshesTogether {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_tracked(&self, feed: Feed) -> bool {
        self.tracked.iter().any(|(tracked, _)| *tracked == feed)
    }

    /// The tracked feeds, in the order they were first tracked, like
    /// the original map's keys.
    pub fn tracked_feeds(&self) -> Vec<Feed> {
        self.tracked.iter().map(|(feed, _)| *feed).collect()
    }

    pub fn subscription_cancellations(&self) -> u64 {
        self.subscription_cancellations
    }

    /// Track a feed's refresh. Tracking a feed that already refreshes
    /// together keeps it tracked until both settle: the caller models
    /// that by settling the earlier generation only when both are done,
    /// and the returned generation identifies this tracking.
    pub fn track(&mut self, feed: Feed) -> u64 {
        self.next_generation += 1;
        let generation = self.next_generation;
        match self
            .tracked
            .iter_mut()
            .find(|(tracked, _)| *tracked == feed)
        {
            Some(slot) => slot.1 = generation,
            None => self.tracked.push((feed, generation)),
        }
        generation
    }

    /// The tracked promise for `generation` settled. It is forgotten
    /// only if a later refresh of the same feed has not replaced it.
    pub fn settle(&mut self, feed: Feed, generation: u64) {
        if let Some(index) = self
            .tracked
            .iter()
            .position(|(tracked, gen)| *tracked == feed && *gen == generation)
        {
            self.tracked.remove(index);
        }
    }

    /// The feeds whose refreshes stop when those of `feeds` are
    /// canceled: the feeds themselves, and the others the user started
    /// together with them.
    pub fn feeds_canceled_together(&self, feeds: &[Feed]) -> Vec<Feed> {
        let mut canceled: Vec<Feed> = Vec::new();
        let together = feeds.iter().any(|feed| self.is_tracked(*feed));
        for feed in feeds {
            if !canceled.contains(feed) {
                canceled.push(*feed);
            }
        }
        if together {
            for feed in self.tracked_feeds() {
                if !canceled.contains(&feed) {
                    canceled.push(feed);
                }
            }
        }
        canceled
    }

    /// Cancel the refreshes of `feeds` and of the others started
    /// together with them. Returns the cancel effects for the caller to
    /// run in order, and the list to post to the other windows.
    pub fn cancel_feed_refreshes(&mut self, feeds: &[Feed]) -> CancelPlan {
        let canceled = self.feeds_canceled_together(feeds);
        let plan = self.cancel_refreshes(&canceled);
        CancelPlan {
            post_to_other_windows: canceled,
            ..plan
        }
    }

    /// A cancel message from another window. `None` when the message
    /// is not a feed list touching a refresh tracked here, as the
    /// original's guard decides; otherwise the effects to run for the
    /// feeds this window cancels itself, which excludes the feeds the
    /// other window already canceled everywhere.
    pub fn cancel_message(&mut self, data: Option<&[Feed]>) -> Option<CancelPlan> {
        let data = data?;
        if !data.iter().any(|feed| self.is_tracked(*feed)) {
            return None;
        }
        // The other window canceled the refreshes of these feeds in
        // every window already.
        if data.contains(&Feed::Subscriptions) {
            self.subscription_cancellations += 1;
        }
        let canceled: Vec<Feed> = self
            .feeds_canceled_together(data)
            .into_iter()
            .filter(|feed| !data.contains(feed))
            .collect();
        Some(self.cancel_refreshes(&canceled))
    }

    fn cancel_refreshes(&mut self, feeds: &[Feed]) -> CancelPlan {
        let mut plan = CancelPlan {
            cancel_rss_feeds: feeds.contains(&Feed::Feeds),
            cancel_platform_feed: feeds.contains(&Feed::Platforms),
            cancel_subscriptions: feeds.contains(&Feed::Subscriptions),
            post_to_other_windows: Vec::new(),
        };
        if plan.cancel_subscriptions {
            self.subscription_cancellations += 1;
            plan.cancel_subscriptions = true;
        }
        plan
    }

    /// Whether a subscription refresh that was loading its module when
    /// canceled may still start: only if no cancellation landed since.
    pub fn subscription_refresh_may_start(&self, cancellations_at_start: u64) -> bool {
        self.subscription_cancellations == cancellations_at_start
    }
}

/// The cancel effects, in the original's order: RSS, platforms, then
/// subscriptions.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CancelPlan {
    pub cancel_rss_feeds: bool,
    pub cancel_platform_feed: bool,
    pub cancel_subscriptions: bool,
    pub post_to_other_windows: Vec<Feed>,
}

/// What `startOtherFeedRefreshes` reads: the chosen together list, the
/// feed whose own refresh runs, and the running/available state.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StartContext<'a> {
    pub together: &'a [&'a str],
    pub rss_feeds_refreshing: bool,
    pub refreshed_rss_feeds: usize,
    pub platform_feed_refreshing: bool,
    pub followed_channels: usize,
    /// Categories of the enabled subscription feed sources, in order.
    pub subscription_categories: &'a [&'a str],
    pub subscription_refresh_in_progress: bool,
    pub active_profile_subscriptions: usize,
}

/// The refreshes to start alongside `feed`'s own. A feed that refreshes
/// already keeps refreshing, as starting it again would abort the
/// running refresh. `subscription_categories` in the plan are the
/// chosen categories to refresh, in source order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StartPlan<'a> {
    pub start_rss_feeds: bool,
    pub start_platform_feed: bool,
    pub subscription_categories: Vec<&'a str>,
}

impl StartPlan<'_> {
    /// Whether anything started, which is what makes the caller track
    /// the feed's own refresh together with the started ones.
    pub fn started_any(&self) -> bool {
        self.start_rss_feeds || self.start_platform_feed || !self.subscription_categories.is_empty()
    }
}

pub fn start_other_feed_refreshes<'a>(context: &StartContext<'a>, feed: Feed) -> StartPlan<'a> {
    let mut plan = StartPlan::default();
    if feed != Feed::Feeds
        && context.together.contains(&"feeds")
        && !context.rss_feeds_refreshing
        && context.refreshed_rss_feeds > 0
    {
        plan.start_rss_feeds = true;
    }
    if feed != Feed::Platforms
        && context.together.contains(&"platforms")
        && !context.platform_feed_refreshing
        && context.followed_channels > 0
    {
        plan.start_platform_feed = true;
    }
    if feed != Feed::Subscriptions {
        let categories: Vec<&str> = context
            .subscription_categories
            .iter()
            .copied()
            .filter(|category| context.together.contains(category))
            .collect();
        if !categories.is_empty()
            && !context.subscription_refresh_in_progress
            && context.active_profile_subscriptions > 0
        {
            plan.subscription_categories = categories;
        }
    }
    plan
}

/// Whether `refreshFeedTogether` starts the others and tracks: only
/// when the user chose this feed to refresh together. The feed's own
/// refresh runs and returns either way.
pub fn refresh_together_chosen(together: &[&str], feed: OtherFeed) -> bool {
    together.contains(&feed.as_str())
}

/// Whether `refreshSubscriptionFeedTogether` starts the others:
/// user-started (not automatic) and the category was chosen.
pub fn subscription_refresh_together_chosen(
    together: &[&str],
    category: &str,
    automatic: bool,
) -> bool {
    !automatic && together.contains(&category)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_other_feeds_follow_yt_dlp_and_platforms() {
        assert_eq!(other_feeds_refreshed_together(false, true), vec![]);
        assert_eq!(
            other_feeds_refreshed_together(true, false),
            vec![OtherFeed::Feeds]
        );
        assert_eq!(
            other_feeds_refreshed_together(true, true),
            vec![OtherFeed::Platforms, OtherFeed::Feeds]
        );
    }

    #[test]
    fn unavailable_feeds_have_nothing_to_refresh() {
        let supported = [OtherFeed::Platforms, OtherFeed::Feeds];
        assert_eq!(unavailable_other_feeds(&supported, 3, 2), vec![]);
        assert_eq!(
            unavailable_other_feeds(&supported, 0, 2),
            vec![OtherFeed::Feeds]
        );
        assert_eq!(
            unavailable_other_feeds(&supported, 3, 0),
            vec![OtherFeed::Platforms]
        );
        assert_eq!(refreshed_rss_feed_count(true, true, 4), 4);
        assert_eq!(refreshed_rss_feed_count(true, false, 4), 0);
        assert_eq!(refreshed_rss_feed_count(false, true, 4), 0);
    }

    #[test]
    fn canceling_one_cancels_the_together_set() {
        let mut state = RefreshesTogether::new();
        // Nothing tracked together: only the named feed cancels.
        let plan = state.cancel_feed_refreshes(&[Feed::Feeds]);
        assert!(plan.cancel_rss_feeds);
        assert!(!plan.cancel_platform_feed);
        assert_eq!(plan.post_to_other_windows, vec![Feed::Feeds]);

        state.track(Feed::Feeds);
        state.track(Feed::Subscriptions);
        let plan = state.cancel_feed_refreshes(&[Feed::Feeds]);
        assert!(plan.cancel_rss_feeds);
        assert!(plan.cancel_subscriptions);
        assert_eq!(
            plan.post_to_other_windows,
            vec![Feed::Feeds, Feed::Subscriptions]
        );
        assert_eq!(state.subscription_cancellations(), 1);
    }

    #[test]
    fn settle_forgets_only_the_current_tracking() {
        let mut state = RefreshesTogether::new();
        let first = state.track(Feed::Feeds);
        let second = state.track(Feed::Feeds);
        state.settle(Feed::Feeds, first);
        assert!(state.is_tracked(Feed::Feeds));
        state.settle(Feed::Feeds, second);
        assert!(!state.is_tracked(Feed::Feeds));
    }

    #[test]
    fn cancel_message_from_another_window() {
        let mut state = RefreshesTogether::new();
        state.track(Feed::Feeds);
        state.track(Feed::Platforms);
        // Not a feed list, or nothing tracked here: ignored.
        assert_eq!(state.cancel_message(None), None);
        assert_eq!(state.cancel_message(Some(&[Feed::Subscriptions])), None);
        // The other window canceled feeds everywhere; platforms is ours.
        let plan = state.cancel_message(Some(&[Feed::Feeds])).unwrap();
        assert!(!plan.cancel_rss_feeds);
        assert!(plan.cancel_platform_feed);
        assert!(plan.post_to_other_windows.is_empty());
        // A subscriptions cancel from elsewhere counts here too.
        let plan = state
            .cancel_message(Some(&[Feed::Feeds, Feed::Subscriptions]))
            .unwrap();
        assert!(plan.cancel_platform_feed);
        assert!(!plan.cancel_subscriptions);
        assert_eq!(state.subscription_cancellations(), 1);
        assert!(!state.subscription_refresh_may_start(0));
        assert!(state.subscription_refresh_may_start(1));
    }

    fn start_context() -> StartContext<'static> {
        StartContext {
            together: &["feeds", "platforms", "videos"],
            rss_feeds_refreshing: false,
            refreshed_rss_feeds: 2,
            platform_feed_refreshing: false,
            followed_channels: 3,
            subscription_categories: &["videos", "live"],
            subscription_refresh_in_progress: false,
            active_profile_subscriptions: 5,
        }
    }

    #[test]
    fn start_plan_skips_own_running_and_empty_feeds() {
        let plan = start_other_feed_refreshes(&start_context(), Feed::Subscriptions);
        assert!(plan.start_rss_feeds);
        assert!(plan.start_platform_feed);
        assert!(plan.subscription_categories.is_empty());
        assert!(plan.started_any());

        let plan = start_other_feed_refreshes(&start_context(), Feed::Feeds);
        assert!(!plan.start_rss_feeds);
        assert!(plan.start_platform_feed);
        assert_eq!(plan.subscription_categories, vec!["videos"]);

        let busy = StartContext {
            rss_feeds_refreshing: true,
            platform_feed_refreshing: true,
            subscription_refresh_in_progress: true,
            ..start_context()
        };
        assert!(!start_other_feed_refreshes(&busy, Feed::Platforms).started_any());

        let empty = StartContext {
            refreshed_rss_feeds: 0,
            followed_channels: 0,
            active_profile_subscriptions: 0,
            ..start_context()
        };
        assert!(!start_other_feed_refreshes(&empty, Feed::Platforms).started_any());

        let unchosen = StartContext {
            together: &[],
            ..start_context()
        };
        assert!(!start_other_feed_refreshes(&unchosen, Feed::Platforms).started_any());
    }

    #[test]
    fn together_choices_gate_the_other_refreshes() {
        assert!(refresh_together_chosen(&["feeds"], OtherFeed::Feeds));
        assert!(!refresh_together_chosen(&["feeds"], OtherFeed::Platforms));
        assert!(subscription_refresh_together_chosen(
            &["videos"],
            "videos",
            false
        ));
        assert!(!subscription_refresh_together_chosen(
            &["videos"],
            "videos",
            true
        ));
        assert!(!subscription_refresh_together_chosen(
            &["live"],
            "videos",
            false
        ));
    }
}
