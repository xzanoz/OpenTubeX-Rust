//! Port of the pure decisions in
//! `src/renderer/helpers/sharedNewSubscriptionFeed.js`.
//!
//! Caller boundary: Vue's reactivity, the store, building the
//! feed itself, and the clock stay with the caller, which passes
//! what they answered in. Home and the Subscriptions page remount
//! on every navigation, so these decisions keep the built feeds
//! shared between mounts. No JavaScript unit test covers this
//! module directly, so the tests follow the source branches.

/// The settings that decide the New feed, apart from its feeds,
/// as `getNewSubscriptionFeedOptions` gathers them. The history
/// cache and the active subscriptions pass through by identity,
/// so the caller keeps those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedOptions {
    pub hide_live_streams: bool,
    pub hide_upcoming_premieres: bool,
    pub forbidden_titles: Vec<String>,
    pub only_show_latest_from_channel: bool,
    pub only_show_latest_from_channel_number: i64,
    pub restricted_playback_configured: bool,
    pub show_scheduled_live_streams_first: bool,
    /// `oldest` only when the setting says so, else `newest`.
    pub sort_by: &'static str,
}

impl FeedOptions {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        hide_live_streams: bool,
        hide_upcoming_premieres: bool,
        forbidden_titles: Vec<String>,
        only_show_latest_from_channel: bool,
        only_show_latest_from_channel_number: i64,
        restricted_playback_configured: bool,
        show_scheduled_live_streams_first: bool,
        sort_by_setting: &str,
    ) -> Self {
        Self {
            hide_live_streams,
            hide_upcoming_premieres,
            forbidden_titles,
            only_show_latest_from_channel,
            only_show_latest_from_channel_number,
            restricted_playback_configured,
            show_scheduled_live_streams_first,
            sort_by: sort_by(sort_by_setting),
        }
    }
}

/// The New feed's sort: anything but `oldest` is `newest`.
pub fn sort_by(setting: &str) -> &'static str {
    if setting == "oldest" {
        "oldest"
    } else {
        "newest"
    }
}

/// Which built feed the active group view reads: the profile feed
/// is reused whenever the view shows all profile channels, which
/// the caller judges by the subscriptions being the same list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupFeed {
    Profile,
    Group,
}

pub fn group_feed(same_subscriptions: bool) -> GroupFeed {
    if same_subscriptions {
        GroupFeed::Profile
    } else {
        GroupFeed::Group
    }
}

/// When the shared feeds stop being stable: a premiere or
/// scheduled stream in them starts, so they rebuild. Times are
/// milliseconds since the epoch, and `f64::INFINITY` is the
/// JavaScript `Infinity` a feed with nothing scheduled keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedClock {
    stable_until: f64,
    /// Bumped to invalidate the feeds; the computeds read it.
    pub clock: u64,
}

impl Default for FeedClock {
    fn default() -> Self {
        Self {
            stable_until: f64::INFINITY,
            clock: 0,
        }
    }
}

impl FeedClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// A built feed reports when it stops being stable; the
    /// shared deadline is the earliest of the feeds'.
    pub fn note_feed_stable_until(&mut self, feed_stable_until: f64) {
        self.stable_until = self.stable_until.min(feed_stable_until);
    }

    /// `expireStartedEntries`, run when a page reads the feed: a
    /// page that stays mounted keeps the clock it mounted with.
    /// Returns whether the feeds were invalidated. The two feeds
    /// report their own deadlines, which the shared one is
    /// refreshed from once it passes.
    pub fn expire_started_entries(
        &mut self,
        now: f64,
        profile_stable_until: f64,
        group_stable_until: f64,
    ) -> bool {
        if now < self.stable_until {
            return false;
        }
        self.stable_until = profile_stable_until.min(group_stable_until);
        if now >= self.stable_until {
            self.stable_until = f64::INFINITY;
            self.clock += 1;
            return true;
        }
        false
    }
}

/// One feed's own deadline, as `createFeed` tracks it beside the
/// built content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedDeadline {
    stable_until: f64,
}

impl Default for FeedDeadline {
    fn default() -> Self {
        Self {
            stable_until: f64::INFINITY,
        }
    }
}

impl FeedDeadline {
    pub fn new() -> Self {
        Self::default()
    }

    /// The feed rebuilt and reported its new deadline.
    pub fn rebuilt(&mut self, stable_until: f64) {
        self.stable_until = stable_until;
    }

    pub fn stable_until(&self) -> f64 {
        self.stable_until
    }
}

/// The categories the Subscriptions page paginates, in order.
pub const FEED_CATEGORIES: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// One entry of Home's New shelf, across categories.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeEntry<T> {
    pub category: String,
    pub entry: T,
    pub timestamp: f64,
}

/// Home's New shelf entries: every category's entries flattened
/// and sorted newest first. The sort is stable, as `toSorted`
/// is, and an uncomparable timestamp keeps its place, as a `NaN`
/// comparator result does.
pub fn home_entries<T>(categories: Vec<(String, Vec<(T, f64)>)>) -> Vec<HomeEntry<T>> {
    let mut entries: Vec<HomeEntry<T>> = categories
        .into_iter()
        .flat_map(|(category, entries)| {
            entries
                .into_iter()
                .map(move |(entry, timestamp)| HomeEntry {
                    category: category.clone(),
                    entry,
                    timestamp,
                })
        })
        .collect();
    entries.sort_by(|a, b| {
        b.timestamp
            .partial_cmp(&a.timestamp)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_oldest_setting_sorts_oldest() {
        assert_eq!(sort_by("oldest"), "oldest");
        assert_eq!(sort_by("newest"), "newest");
        assert_eq!(sort_by(""), "newest");
        let options = FeedOptions::new(
            true,
            false,
            vec!["spam".to_string()],
            true,
            3,
            false,
            true,
            "oldest",
        );
        assert_eq!(options.sort_by, "oldest");
        assert!(options.hide_live_streams);
        assert_eq!(options.only_show_latest_from_channel_number, 3);
    }

    #[test]
    fn the_group_view_reuses_the_profile_feed_for_all_channels() {
        assert_eq!(group_feed(true), GroupFeed::Profile);
        assert_eq!(group_feed(false), GroupFeed::Group);
    }

    #[test]
    fn feeds_expire_once_a_scheduled_entry_starts() {
        let mut clock = FeedClock::new();
        // Nothing scheduled: never expires.
        assert!(!clock.expire_started_entries(1_000.0, f64::INFINITY, f64::INFINITY));
        assert_eq!(clock.clock, 0);

        clock.note_feed_stable_until(2_000.0);
        clock.note_feed_stable_until(3_000.0);
        // The earliest deadline stands, and has not passed.
        assert!(!clock.expire_started_entries(1_500.0, 2_000.0, 3_000.0));
        assert_eq!(clock.clock, 0);

        // At the deadline the feeds rebuild once, and the shared
        // deadline resets until they report again.
        assert!(clock.expire_started_entries(2_000.0, 2_000.0, 3_000.0));
        assert_eq!(clock.clock, 1);
        assert!(!clock.expire_started_entries(2_500.0, 2_000.0, 3_000.0));
        assert_eq!(clock.clock, 1);
    }

    #[test]
    fn a_refreshed_deadline_can_still_be_ahead() {
        let mut clock = FeedClock::new();
        clock.note_feed_stable_until(2_000.0);
        // The shared deadline passed, but both feeds now report
        // later ones, so nothing rebuilds yet.
        assert!(!clock.expire_started_entries(2_100.0, 5_000.0, 4_000.0));
        assert_eq!(clock.clock, 0);
        assert!(clock.expire_started_entries(4_000.0, 5_000.0, 4_000.0));
        assert_eq!(clock.clock, 1);
    }

    #[test]
    fn feed_deadlines_start_unbounded() {
        let mut deadline = FeedDeadline::new();
        assert_eq!(deadline.stable_until(), f64::INFINITY);
        deadline.rebuilt(123.0);
        assert_eq!(deadline.stable_until(), 123.0);
    }

    #[test]
    fn home_entries_flatten_categories_newest_first() {
        let entries = home_entries(vec![
            ("videos".to_string(), vec![("old", 100.0), ("new", 300.0)]),
            ("shorts".to_string(), vec![("mid", 200.0), ("tie", 300.0)]),
            ("live".to_string(), Vec::new()),
        ]);
        let names: Vec<&str> = entries.iter().map(|entry| entry.entry).collect();
        // Equal timestamps keep their category order.
        assert_eq!(names, ["new", "tie", "mid", "old"]);
        assert_eq!(entries[1].category, "shorts");
        assert!(FEED_CATEGORIES.contains(&"posts"));
    }
}
