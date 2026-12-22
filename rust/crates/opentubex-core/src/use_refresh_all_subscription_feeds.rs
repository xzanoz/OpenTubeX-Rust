//! Port of `src/renderer/composables/useRefreshAllSubscriptionFeeds.js`.
//!
//! Caller boundary: Vue reactivity, the store, the enabled feed
//! sources, the RSS and platform feed refreshers, and the lazily
//! loaded `refreshSubscriptionFeeds` (kept out of the startup
//! bundle) stay with the caller, which reports their state and
//! performs the refreshes these decisions name. Also used outside
//! setup functions, where `useI18n` is unavailable. No JavaScript
//! unit test covers this composable directly, so the tests follow
//! the source branches.

/// Above this many active subscriptions, refreshing all feeds asks
/// for confirmation first (when that setting is on).
pub const LARGE_SUBSCRIPTION_COUNT: usize = 125;

/// The active profile's subscription ids as a set
/// (`activeSubscriptionIds`): duplicates collapse, first-seen order
/// is kept, as with a JavaScript `Set`.
pub fn active_subscription_ids<'a>(channel_ids: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut ids: Vec<&str> = Vec::new();
    for id in channel_ids {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Whether the followed RSS feeds take part: only where yt-dlp is
/// supported and RSS feeds are enabled, otherwise the list is
/// empty. `supports_yt_dlp` is the caller's `supportsYtDlp` value.
pub fn rss_feeds_take_part(supports_yt_dlp: bool, enable_rss_feeds: bool) -> bool {
    supports_yt_dlp && enable_rss_feeds
}

/// What pressing refresh decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshDecision {
    /// A refresh is already running; do nothing.
    Ignored,
    /// Show the large-library confirmation warning instead.
    ShowWarning,
    /// Refresh everything now.
    RefreshAll,
}

/// The inputs `refresh` reads from the store and the enabled feeds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshInputs {
    /// `store.getters.getSubscriptionFeedRefreshInProgress`.
    pub subscription_refresh_in_progress: bool,
    /// How many subscription feed sources are enabled.
    pub enabled_feed_count: usize,
    /// `store.getters.getConfirmRefreshAllFeeds`.
    pub confirm_refresh_all_feeds: bool,
    /// `store.getters.getUseRssFeeds`.
    pub use_rss_feeds: bool,
    /// Size of the active subscription id set.
    pub active_subscription_count: usize,
}

/// What one `refreshAllFeeds` run asks the caller to start. The RSS
/// feeds and the channels followed on other platforms run alongside
/// the subscription feeds; starting another of either would abort
/// the running one, so each starts only when idle and non-empty.
/// The subscription part refreshes the enabled feeds' categories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshAllPlan {
    pub refresh_rss_feeds: bool,
    pub refresh_platform_feed: bool,
    pub refresh_subscription_feeds: bool,
}

/// The inputs `refreshAllFeeds` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshAllInputs {
    pub rss_feed_count: usize,
    pub rss_feeds_refreshing: bool,
    pub followed_channel_count: usize,
    pub platform_feed_refreshing: bool,
    pub enabled_feed_count: usize,
    pub active_subscription_count: usize,
}

/// The answer to the large-library warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningAction {
    Refresh,
    Cancel,
    NeverAskAgain,
}

/// What answering the warning asks the caller to do. The warning
/// always hides; `NeverAskAgain` also turns the confirmation
/// setting off and refreshes, like `Refresh`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WarningOutcome {
    pub disable_confirmation: bool,
    pub refresh_all: bool,
}

/// The composable's state: whether its subscription refresh is
/// running, whether one was ever attempted, and whether the warning
/// is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshAllSubscriptionFeeds {
    is_refreshing: bool,
    attempted_fetch: bool,
    show_refresh_warning: bool,
}

impl RefreshAllSubscriptionFeeds {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_refreshing(&self) -> bool {
        self.is_refreshing
    }

    pub fn attempted_fetch(&self) -> bool {
        self.attempted_fetch
    }

    pub fn show_refresh_warning(&self) -> bool {
        self.show_refresh_warning
    }

    /// `refresh`: ignored while a refresh runs; the confirmation is
    /// about the subscription feeds, not the RSS feeds or other
    /// platforms, so it only appears when subscription feeds are
    /// enabled, RSS mode is off, and the library is large.
    pub fn refresh(&mut self, inputs: &RefreshInputs) -> RefreshDecision {
        if self.is_refreshing || inputs.subscription_refresh_in_progress {
            return RefreshDecision::Ignored;
        }
        if inputs.enabled_feed_count > 0
            && inputs.confirm_refresh_all_feeds
            && !inputs.use_rss_feeds
            && inputs.active_subscription_count > LARGE_SUBSCRIPTION_COUNT
        {
            self.show_refresh_warning = true;
            return RefreshDecision::ShowWarning;
        }
        RefreshDecision::RefreshAll
    }

    /// `refreshAllFeeds`: plans the three refreshes and, when the
    /// subscription part runs, marks it refreshing and attempted
    /// until [`Self::finish_subscription_refresh`]. With no enabled
    /// feeds or no subscriptions that part is skipped, but the RSS
    /// and platform refreshes still start.
    pub fn refresh_all(&mut self, inputs: &RefreshAllInputs) -> RefreshAllPlan {
        let plan = RefreshAllPlan {
            refresh_rss_feeds: inputs.rss_feed_count > 0 && !inputs.rss_feeds_refreshing,
            refresh_platform_feed: inputs.followed_channel_count > 0
                && !inputs.platform_feed_refreshing,
            refresh_subscription_feeds: inputs.enabled_feed_count > 0
                && inputs.active_subscription_count > 0,
        };
        if plan.refresh_subscription_feeds {
            self.is_refreshing = true;
            self.attempted_fetch = true;
        }
        plan
    }

    /// The subscription refresh settled, successfully or not (the
    /// JavaScript `finally`): it is no longer refreshing, but the
    /// attempt stays recorded.
    pub fn finish_subscription_refresh(&mut self) {
        self.is_refreshing = false;
    }

    /// `handleRefreshWarning`: hides the warning and reports what
    /// the answer asks for. `None` is a dismissal without an
    /// action, which only hides it.
    pub fn handle_refresh_warning(&mut self, action: Option<WarningAction>) -> WarningOutcome {
        self.show_refresh_warning = false;
        WarningOutcome {
            disable_confirmation: action == Some(WarningAction::NeverAskAgain),
            refresh_all: matches!(
                action,
                Some(WarningAction::Refresh | WarningAction::NeverAskAgain)
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> RefreshInputs {
        RefreshInputs {
            enabled_feed_count: 2,
            active_subscription_count: 10,
            ..RefreshInputs::default()
        }
    }

    #[test]
    fn active_ids_collapse_duplicates_in_first_seen_order() {
        assert_eq!(
            active_subscription_ids(["a", "b", "a", "c", "b"]),
            ["a", "b", "c"]
        );
        assert!(active_subscription_ids([]).is_empty());
    }

    #[test]
    fn rss_feeds_need_yt_dlp_support_and_the_setting() {
        assert!(rss_feeds_take_part(true, true));
        assert!(!rss_feeds_take_part(false, true));
        assert!(!rss_feeds_take_part(true, false));
        assert!(!rss_feeds_take_part(false, false));
    }

    #[test]
    fn refresh_runs_without_a_warning_for_small_libraries() {
        let mut feeds = RefreshAllSubscriptionFeeds::new();
        assert_eq!(feeds.refresh(&inputs()), RefreshDecision::RefreshAll);
        assert!(!feeds.show_refresh_warning());
        // Exactly at the limit is not large.
        let at_limit = RefreshInputs {
            confirm_refresh_all_feeds: true,
            active_subscription_count: LARGE_SUBSCRIPTION_COUNT,
            ..inputs()
        };
        assert_eq!(feeds.refresh(&at_limit), RefreshDecision::RefreshAll);
    }

    #[test]
    fn large_libraries_warn_only_when_the_confirmation_applies() {
        let large = RefreshInputs {
            confirm_refresh_all_feeds: true,
            active_subscription_count: LARGE_SUBSCRIPTION_COUNT + 1,
            ..inputs()
        };
        let mut feeds = RefreshAllSubscriptionFeeds::new();
        assert_eq!(feeds.refresh(&large), RefreshDecision::ShowWarning);
        assert!(feeds.show_refresh_warning());
        for variant in [
            RefreshInputs {
                confirm_refresh_all_feeds: false,
                ..large
            },
            RefreshInputs {
                use_rss_feeds: true,
                ..large
            },
            RefreshInputs {
                enabled_feed_count: 0,
                ..large
            },
        ] {
            let mut feeds = RefreshAllSubscriptionFeeds::new();
            assert_eq!(feeds.refresh(&variant), RefreshDecision::RefreshAll);
            assert!(!feeds.show_refresh_warning());
        }
    }

    #[test]
    fn refresh_is_ignored_while_one_is_running() {
        let mut feeds = RefreshAllSubscriptionFeeds::new();
        let running = RefreshInputs {
            subscription_refresh_in_progress: true,
            ..inputs()
        };
        assert_eq!(feeds.refresh(&running), RefreshDecision::Ignored);
        // Its own running refresh blocks it too, until it finishes.
        feeds.refresh_all(&RefreshAllInputs {
            enabled_feed_count: 1,
            active_subscription_count: 1,
            ..RefreshAllInputs::default()
        });
        assert!(feeds.is_refreshing());
        assert_eq!(feeds.refresh(&inputs()), RefreshDecision::Ignored);
        feeds.finish_subscription_refresh();
        assert!(!feeds.is_refreshing());
        assert!(feeds.attempted_fetch());
        assert_eq!(feeds.refresh(&inputs()), RefreshDecision::RefreshAll);
    }

    #[test]
    fn refresh_all_starts_each_idle_non_empty_feed() {
        let mut feeds = RefreshAllSubscriptionFeeds::new();
        let plan = feeds.refresh_all(&RefreshAllInputs {
            rss_feed_count: 3,
            rss_feeds_refreshing: false,
            followed_channel_count: 2,
            platform_feed_refreshing: false,
            enabled_feed_count: 2,
            active_subscription_count: 10,
        });
        assert_eq!(
            plan,
            RefreshAllPlan {
                refresh_rss_feeds: true,
                refresh_platform_feed: true,
                refresh_subscription_feeds: true,
            }
        );
        assert!(feeds.is_refreshing());
        assert!(feeds.attempted_fetch());
    }

    #[test]
    fn refresh_all_skips_busy_and_empty_feeds() {
        let mut feeds = RefreshAllSubscriptionFeeds::new();
        let plan = feeds.refresh_all(&RefreshAllInputs {
            rss_feed_count: 3,
            rss_feeds_refreshing: true,
            followed_channel_count: 0,
            platform_feed_refreshing: false,
            enabled_feed_count: 0,
            active_subscription_count: 10,
        });
        assert_eq!(plan, RefreshAllPlan::default());
        // The subscription part never started, so nothing is marked.
        assert!(!feeds.is_refreshing());
        assert!(!feeds.attempted_fetch());
        // RSS and platform still start without subscriptions.
        let plan = feeds.refresh_all(&RefreshAllInputs {
            rss_feed_count: 1,
            followed_channel_count: 1,
            enabled_feed_count: 2,
            active_subscription_count: 0,
            ..RefreshAllInputs::default()
        });
        assert!(plan.refresh_rss_feeds);
        assert!(plan.refresh_platform_feed);
        assert!(!plan.refresh_subscription_feeds);
        assert!(!feeds.attempted_fetch());
    }

    #[test]
    fn warning_answers_hide_it_and_maybe_refresh() {
        let mut feeds = RefreshAllSubscriptionFeeds::new();
        let large = RefreshInputs {
            confirm_refresh_all_feeds: true,
            active_subscription_count: LARGE_SUBSCRIPTION_COUNT + 1,
            ..inputs()
        };
        feeds.refresh(&large);
        assert_eq!(
            feeds.handle_refresh_warning(Some(WarningAction::Cancel)),
            WarningOutcome::default()
        );
        assert!(!feeds.show_refresh_warning());
        feeds.refresh(&large);
        assert_eq!(
            feeds.handle_refresh_warning(Some(WarningAction::Refresh)),
            WarningOutcome {
                disable_confirmation: false,
                refresh_all: true,
            }
        );
        feeds.refresh(&large);
        assert_eq!(
            feeds.handle_refresh_warning(Some(WarningAction::NeverAskAgain)),
            WarningOutcome {
                disable_confirmation: true,
                refresh_all: true,
            }
        );
        assert_eq!(
            feeds.handle_refresh_warning(None),
            WarningOutcome::default()
        );
    }
}
