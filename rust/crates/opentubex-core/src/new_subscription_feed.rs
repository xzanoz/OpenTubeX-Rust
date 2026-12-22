//! The New subscription feed, ported from
//! `src/renderer/helpers/newSubscriptionFeed.js`.
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the store getters arrive as plain booleans (the
//! original reads them for truthiness, except the collaborations flag,
//! which it compares to `true`), caches arrive as the entries under each
//! channel, and the helpers this module calls in JavaScript are
//! precomputed per entry: whether its feed type is enabled for its
//! subscription, whether a members-only entry is visible, whether the
//! preferences hide it, its sort timestamps, and its scheduled start. The
//! per-channel limit stays a closure, as it reads the subscriptions
//! itself. `now` is the caller's clock, in milliseconds.

use std::collections::{HashMap, HashSet};

/// The distraction-free and feed settings the source selection reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeedGetters {
    pub hide_subscriptions_videos: bool,
    pub hide_subscriptions_shorts: bool,
    pub hide_live_streams: bool,
    pub hide_subscriptions_live: bool,
    pub hide_subscriptions_community: bool,
    pub use_rss_feeds: bool,
    pub include_subscription_collaborations: bool,
}

/// One enabled subscription feed. Only the videos feed carries
/// `include_collaborations`; the others leave it `None`, as in JavaScript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedSource {
    pub category: &'static str,
    pub entries_key: &'static str,
    pub include_collaborations: Option<bool>,
}

/// The locally cached subscription feeds enabled by the current
/// distraction-free settings.
pub fn enabled_subscription_feed_sources(getters: &FeedGetters) -> Vec<FeedSource> {
    let mut feeds = Vec::new();
    if !getters.hide_subscriptions_videos {
        feeds.push(FeedSource {
            category: "videos",
            entries_key: "videos",
            include_collaborations: Some(getters.include_subscription_collaborations),
        });
    }
    if !getters.hide_subscriptions_shorts {
        feeds.push(FeedSource {
            category: "shorts",
            entries_key: "videos",
            include_collaborations: None,
        });
    }
    if !getters.hide_live_streams && !getters.hide_subscriptions_live {
        feeds.push(FeedSource {
            category: "live",
            entries_key: "videos",
            include_collaborations: None,
        });
    }
    if !getters.hide_subscriptions_community && !getters.use_rss_feeds {
        feeds.push(FeedSource {
            category: "posts",
            entries_key: "posts",
            include_collaborations: None,
        });
    }
    feeds
}

/// The YouTube subscription feeds, in the order of their tabs.
pub const SUBSCRIPTION_FEED_CATEGORIES: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// The subscription feeds the distraction-free settings hide, which do not
/// refresh.
pub fn hidden_subscription_feeds(getters: &FeedGetters) -> Vec<&'static str> {
    let shown: HashSet<&str> = enabled_subscription_feed_sources(getters)
        .iter()
        .map(|feed| feed.category)
        .collect();
    SUBSCRIPTION_FEED_CATEGORIES
        .into_iter()
        .filter(|feed| !shown.contains(feed))
        .collect()
}

/// The content types the New feed can include, in the order of its tabs.
pub const NEW_SUBSCRIPTION_FEED_CONTENT_TYPES: [&str; 6] =
    ["videos", "shorts", "live", "posts", "platforms", "feeds"];

/// Whether the New feed includes a content type. It includes every type the
/// user has not excluded, so new types show up by default. `excluded` is
/// `None` when the stored value is not an array.
pub fn is_new_subscription_feed_content_type(
    excluded: Option<&[&str]>,
    content_type: &str,
) -> bool {
    match excluded {
        Some(excluded) => !excluded.contains(&content_type),
        None => true,
    }
}

/// The enabled subscription feeds whose content the New feed includes.
pub fn new_subscription_feed_sources(
    getters: &FeedGetters,
    excluded: Option<&[&str]>,
) -> Vec<FeedSource> {
    enabled_subscription_feed_sources(getters)
        .into_iter()
        .filter(|feed| is_new_subscription_feed_content_type(excluded, feed.category))
        .collect()
}

/// Changes when the feeds the New feed reads change, but not with their
/// caches.
pub fn new_subscription_feed_sources_key(
    getters: &FeedGetters,
    excluded: Option<&[&str]>,
) -> String {
    new_subscription_feed_sources(getters, excluded)
        .iter()
        .map(|feed| {
            format!(
                "{}:{}",
                feed.category,
                feed.include_collaborations == Some(true)
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A subscription the feed may read, after the caller's validity check.
#[derive(Clone, Debug, PartialEq)]
pub struct Subscription {
    pub id: String,
    /// The feed categories this subscription's type enables.
    pub enabled_categories: Vec<String>,
    pub daily_video_limit: Option<f64>,
}

/// What the history cache says about an entry's video.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HistoryEntry {
    pub is_upcoming: bool,
    pub is_live: bool,
    /// `Number(premiereTimestamp)` in the original; `None` when that is
    /// not finite. Seconds since 1970.
    pub premiere_timestamp: Option<f64>,
    pub watched: bool,
}

/// One cached subscription entry, with the helper results the original
/// computes for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedEntry {
    pub video_id: Option<String>,
    pub post_id: Option<String>,
    pub author: Option<String>,
    pub is_collaboration: bool,
    pub members_only_visible: bool,
    pub hidden_by_preferences: bool,
    /// `getSubscriptionVideoSortTimestamp` with the caller's
    /// scheduled-first setting, for media entries.
    pub media_sort_timestamp: Option<f64>,
    /// The same with its defaults, for posts.
    pub post_sort_timestamp: Option<f64>,
    pub published_time: Option<f64>,
    /// `getUpcomingPremiereTimestamp`, in milliseconds.
    pub scheduled_start: Option<f64>,
    pub history: Option<HistoryEntry>,
}

/// One feed's cache: the entries under each channel, or `None` where the
/// cache holds nothing readable for that channel.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedCache {
    pub category: String,
    pub include_collaborations: bool,
    pub channels: Vec<(String, Option<Vec<FeedEntry>>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildOptions {
    pub now: f64,
    pub forbidden_titles: Vec<String>,
    pub only_show_latest_from_channel: bool,
    pub only_show_latest_from_channel_number: f64,
    /// `newest` or `oldest`; anything else sorts newest, as in JavaScript.
    pub sort_by: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedContent {
    pub videos: Vec<FeedEntry>,
    pub shorts: Vec<FeedEntry>,
    pub live: Vec<FeedEntry>,
    pub posts: Vec<FeedEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewSubscriptionFeed {
    pub content: FeedContent,
    /// The earliest scheduled start that changes how entries are hidden
    /// and sorted, so callers can reuse the result until then. Infinite
    /// when nothing is scheduled.
    pub stable_until: f64,
}

/// Applies the New feed's seen, history, filtering, deduplication,
/// per-channel, and sorting rules to cached subscription entries.
/// `apply_limit` is the original's per-channel limit, given the media
/// entries and the latest-from-channel count, or `None` when only the
/// subscriptions' own limits apply.
pub fn build_new_subscription_feed(
    feeds: Vec<FeedCache>,
    subscriptions: &[Subscription],
    options: &BuildOptions,
    apply_limit: impl FnOnce(Vec<FeedEntry>, Option<f64>) -> Vec<FeedEntry>,
) -> NewSubscriptionFeed {
    let now = options.now;
    let mut stable_until = f64::INFINITY;
    let mut entries: HashMap<&str, Vec<FeedEntry>> = HashMap::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let subscriptions_by_id: HashMap<&str, &Subscription> = subscriptions
        .iter()
        .map(|subscription| (subscription.id.as_str(), subscription))
        .collect();

    for feed in feeds {
        for (channel_id, source) in feed.channels {
            let Some(subscription) = subscriptions_by_id.get(channel_id.as_str()) else {
                continue;
            };
            if !subscription
                .enabled_categories
                .iter()
                .any(|category| category == &feed.category)
            {
                continue;
            }
            let Some(source) = source.filter(|source| !source.is_empty()) else {
                continue;
            };
            for entry in source {
                if entry.is_collaboration && !feed.include_collaborations {
                    continue;
                }
                if !entry.members_only_visible {
                    continue;
                }
                // Premiere history depends on the clock, so recheck it
                // even when this channel's entry snapshot has not changed.
                if entry.video_id.is_some() {
                    if let Some(history) = &entry.history {
                        let premiere_start = upcoming_history_premiere_start(history, now);
                        if premiere_start < stable_until {
                            stable_until = premiere_start;
                        }
                        if history.watched {
                            continue;
                        }
                    }
                }
                let Some(id) = entry.video_id.clone().or_else(|| entry.post_id.clone()) else {
                    continue;
                };
                if !seen_ids.insert(id) {
                    continue;
                }
                entries
                    .entry(match feed.category.as_str() {
                        "shorts" => "shorts",
                        "live" => "live",
                        "posts" => "posts",
                        _ => "videos",
                    })
                    .or_default()
                    .push(entry);
            }
        }
    }

    let mut media_entries: Vec<(String, FeedEntry, f64)> = Vec::new();
    for category in ["videos", "shorts", "live"] {
        for entry in entries.remove(category).unwrap_or_default() {
            if let Some(scheduled_start) = entry.scheduled_start {
                if scheduled_start > now && scheduled_start < stable_until {
                    stable_until = scheduled_start;
                }
            }
            let timestamp =
                new_subscription_entry_timestamp(entry.media_sort_timestamp, entry.published_time);
            media_entries.push((category.to_string(), entry, timestamp));
        }
    }

    media_entries.retain(|(_, entry, _)| !entry.hidden_by_preferences);
    // JavaScript's sort is stable, and so is this one.
    media_entries.sort_by(|a, b| b.2.total_cmp(&a.2));

    let has_per_channel_limit = subscriptions_by_id.values().any(|subscription| {
        subscription
            .daily_video_limit
            .is_some_and(|limit| limit.fract() == 0.0 && limit > 0.0)
    });
    let mut media_by_category: HashMap<&str, Vec<FeedEntry>> = HashMap::new();
    if options.only_show_latest_from_channel || has_per_channel_limit {
        let categories_by_video_id: HashMap<Option<String>, String> = media_entries
            .iter()
            .map(|(category, entry, _)| (entry.video_id.clone(), category.clone()))
            .collect();
        let limited = apply_limit(
            media_entries
                .into_iter()
                .map(|(_, entry, _)| entry)
                .collect(),
            options
                .only_show_latest_from_channel
                .then_some(options.only_show_latest_from_channel_number),
        );
        for entry in limited {
            if let Some(category) = categories_by_video_id.get(&entry.video_id) {
                media_by_category
                    .entry(match category.as_str() {
                        "shorts" => "shorts",
                        "live" => "live",
                        _ => "videos",
                    })
                    .or_default()
                    .push(entry);
            }
        }
    } else {
        for (category, entry, _) in media_entries {
            media_by_category
                .entry(match category.as_str() {
                    "shorts" => "shorts",
                    "live" => "live",
                    _ => "videos",
                })
                .or_default()
                .push(entry);
        }
    }

    let mut posts = entries.remove("posts").unwrap_or_default();
    posts.sort_by(|a, b| {
        new_subscription_entry_timestamp(b.post_sort_timestamp, b.published_time).total_cmp(
            &new_subscription_entry_timestamp(a.post_sort_timestamp, a.published_time),
        )
    });
    posts.retain(|entry| {
        let lower_case_author = entry.author.as_deref().map(str::to_lowercase);
        entry.post_id.is_some()
            && !options.forbidden_titles.iter().any(|text| {
                lower_case_author
                    .as_deref()
                    .is_some_and(|author| author.contains(text.as_str()))
            })
    });

    let apply_sort_preference = |mut category_entries: Vec<FeedEntry>| {
        if options.sort_by == "oldest" {
            category_entries.reverse();
        }
        category_entries
    };

    NewSubscriptionFeed {
        content: FeedContent {
            videos: apply_sort_preference(media_by_category.remove("videos").unwrap_or_default()),
            shorts: apply_sort_preference(media_by_category.remove("shorts").unwrap_or_default()),
            live: apply_sort_preference(media_by_category.remove("live").unwrap_or_default()),
            posts: apply_sort_preference(posts),
        },
        stable_until,
    }
}

/// When a watched premiere's history entry starts counting as watched.
fn upcoming_history_premiere_start(history: &HistoryEntry, now: f64) -> f64 {
    if !history.is_upcoming || history.is_live {
        return f64::INFINITY;
    }
    match history.premiere_timestamp {
        Some(timestamp) if timestamp.is_finite() && timestamp * 1000.0 > now => timestamp * 1000.0,
        _ => f64::INFINITY,
    }
}

/// Sorts scheduled entries like the subscription feed and posts by their
/// publication time: the sort timestamp, then the published time, then 0.
pub fn new_subscription_entry_timestamp(
    sort_timestamp: Option<f64>,
    published_time: Option<f64>,
) -> f64 {
    sort_timestamp.or(published_time).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(video_id: &str) -> FeedEntry {
        FeedEntry {
            video_id: Some(video_id.to_string()),
            members_only_visible: true,
            ..FeedEntry::default()
        }
    }

    fn subscription(id: &str) -> Subscription {
        Subscription {
            id: id.to_string(),
            enabled_categories: SUBSCRIPTION_FEED_CATEGORIES
                .iter()
                .map(|category| category.to_string())
                .collect(),
            daily_video_limit: None,
        }
    }

    fn feed(category: &str, channels: Vec<(String, Option<Vec<FeedEntry>>)>) -> FeedCache {
        FeedCache {
            category: category.to_string(),
            include_collaborations: false,
            channels,
        }
    }

    fn options() -> BuildOptions {
        BuildOptions {
            now: 1_000.0,
            forbidden_titles: Vec::new(),
            only_show_latest_from_channel: false,
            only_show_latest_from_channel_number: 0.0,
            sort_by: "newest".to_string(),
        }
    }

    fn ids(entries: &[FeedEntry]) -> Vec<&str> {
        entries
            .iter()
            .map(|entry| {
                entry
                    .video_id
                    .as_deref()
                    .or(entry.post_id.as_deref())
                    .unwrap_or("")
            })
            .collect()
    }

    #[test]
    fn enabled_and_hidden_feeds_follow_the_settings() {
        let getters = FeedGetters::default();
        let sources = enabled_subscription_feed_sources(&getters);
        assert_eq!(
            sources.iter().map(|feed| feed.category).collect::<Vec<_>>(),
            ["videos", "shorts", "live", "posts"]
        );
        assert_eq!(sources[0].entries_key, "videos");
        assert_eq!(sources[0].include_collaborations, Some(false));
        assert_eq!(sources[3].entries_key, "posts");
        assert_eq!(sources[3].include_collaborations, None);
        assert!(hidden_subscription_feeds(&getters).is_empty());

        let getters = FeedGetters {
            hide_subscriptions_videos: true,
            hide_live_streams: true,
            use_rss_feeds: true,
            include_subscription_collaborations: true,
            ..FeedGetters::default()
        };
        assert_eq!(
            enabled_subscription_feed_sources(&getters)
                .iter()
                .map(|feed| feed.category)
                .collect::<Vec<_>>(),
            ["shorts"]
        );
        assert_eq!(
            hidden_subscription_feeds(&getters),
            ["videos", "live", "posts"]
        );

        // Live also hides on its own setting, posts on theirs.
        let getters = FeedGetters {
            hide_subscriptions_live: true,
            hide_subscriptions_community: true,
            hide_subscriptions_shorts: true,
            ..FeedGetters::default()
        };
        assert_eq!(
            hidden_subscription_feeds(&getters),
            ["shorts", "live", "posts"]
        );
    }

    #[test]
    fn content_types_include_everything_not_excluded() {
        assert!(is_new_subscription_feed_content_type(None, "videos"));
        assert!(is_new_subscription_feed_content_type(
            Some(&["shorts"]),
            "videos"
        ));
        assert!(!is_new_subscription_feed_content_type(
            Some(&["shorts"]),
            "shorts"
        ));
        // A type the app does not know yet shows up by default.
        assert!(is_new_subscription_feed_content_type(
            Some(&["shorts"]),
            "clips"
        ));

        let getters = FeedGetters {
            include_subscription_collaborations: true,
            ..FeedGetters::default()
        };
        assert_eq!(
            new_subscription_feed_sources(&getters, Some(&["live", "posts"]))
                .iter()
                .map(|feed| feed.category)
                .collect::<Vec<_>>(),
            ["videos", "shorts"]
        );
        assert_eq!(
            new_subscription_feed_sources_key(&getters, Some(&["live", "posts"])),
            "videos:true,shorts:false"
        );
        assert_eq!(
            new_subscription_feed_sources_key(&FeedGetters::default(), None),
            "videos:false,shorts:false,live:false,posts:false"
        );
    }

    #[test]
    fn build_deduplicates_and_skips_unreadable_entries() {
        let mut collaboration = entry("collab");
        collaboration.is_collaboration = true;
        let mut members_only = entry("members");
        members_only.members_only_visible = false;
        let mut watched = entry("watched");
        watched.history = Some(HistoryEntry {
            watched: true,
            ..HistoryEntry::default()
        });
        let feeds = vec![
            feed(
                "videos",
                vec![
                    (
                        "channel-a".to_string(),
                        Some(vec![
                            entry("one"),
                            collaboration.clone(),
                            members_only,
                            watched,
                            FeedEntry::default(),
                        ]),
                    ),
                    ("unknown".to_string(), Some(vec![entry("two")])),
                    ("channel-b".to_string(), None),
                    ("channel-c".to_string(), Some(Vec::new())),
                ],
            ),
            // The same video in shorts is a duplicate of the videos one.
            feed(
                "shorts",
                vec![("channel-a".to_string(), Some(vec![entry("one")]))],
            ),
        ];
        let subscriptions = vec![
            subscription("channel-a"),
            subscription("channel-b"),
            subscription("channel-c"),
        ];
        let built =
            build_new_subscription_feed(feeds, &subscriptions, &options(), |entries, _| entries);
        assert_eq!(ids(&built.content.videos), ["one"]);
        assert!(built.content.shorts.is_empty());
        assert_eq!(built.stable_until, f64::INFINITY);

        // With collaborations included, the collaboration entry appears.
        let mut feeds = vec![feed(
            "videos",
            vec![("channel-a".to_string(), Some(vec![collaboration]))],
        )];
        feeds[0].include_collaborations = true;
        let built = build_new_subscription_feed(
            feeds,
            &[subscription("channel-a")],
            &options(),
            |entries, _| entries,
        );
        assert_eq!(ids(&built.content.videos), ["collab"]);
    }

    #[test]
    fn build_respects_disabled_feed_types() {
        let mut only_shorts = subscription("channel-a");
        only_shorts.enabled_categories = vec!["shorts".to_string()];
        let feeds = vec![
            feed(
                "videos",
                vec![("channel-a".to_string(), Some(vec![entry("one")]))],
            ),
            feed(
                "shorts",
                vec![("channel-a".to_string(), Some(vec![entry("two")]))],
            ),
        ];
        let built =
            build_new_subscription_feed(feeds, &[only_shorts], &options(), |entries, _| entries);
        assert!(built.content.videos.is_empty());
        assert_eq!(ids(&built.content.shorts), ["two"]);
    }

    #[test]
    fn build_sorts_media_and_tracks_stable_until() {
        let mut older = entry("older");
        older.published_time = Some(100.0);
        let mut newer = entry("newer");
        newer.media_sort_timestamp = Some(300.0);
        newer.published_time = Some(50.0);
        let mut scheduled = entry("scheduled");
        scheduled.published_time = Some(200.0);
        scheduled.scheduled_start = Some(5_000.0);
        let mut hidden = entry("hidden");
        hidden.published_time = Some(400.0);
        hidden.hidden_by_preferences = true;
        let mut premiere_history = entry("premiere");
        premiere_history.published_time = Some(10.0);
        premiere_history.history = Some(HistoryEntry {
            is_upcoming: true,
            premiere_timestamp: Some(3.0),
            ..HistoryEntry::default()
        });

        let feeds = vec![feed(
            "videos",
            vec![(
                "channel-a".to_string(),
                Some(vec![older, newer, scheduled, hidden, premiere_history]),
            )],
        )];
        let built = build_new_subscription_feed(
            feeds,
            &[subscription("channel-a")],
            &options(),
            |entries, _| entries,
        );
        assert_eq!(
            ids(&built.content.videos),
            ["newer", "scheduled", "older", "premiere"]
        );
        // The history premiere at 3000 ms starts before the scheduled
        // stream at 5000 ms, so the result is stable until then.
        assert_eq!(built.stable_until, 3_000.0);
    }

    #[test]
    fn stable_until_ignores_live_and_past_premieres() {
        let mut live = entry("live");
        live.history = Some(HistoryEntry {
            is_upcoming: true,
            is_live: true,
            premiere_timestamp: Some(3.0),
            ..HistoryEntry::default()
        });
        let mut past = entry("past");
        past.history = Some(HistoryEntry {
            is_upcoming: true,
            premiere_timestamp: Some(0.5),
            ..HistoryEntry::default()
        });
        let mut undated = entry("undated");
        undated.scheduled_start = Some(500.0);
        let feeds = vec![feed(
            "live",
            vec![("channel-a".to_string(), Some(vec![live, past, undated]))],
        )];
        let built = build_new_subscription_feed(
            feeds,
            &[subscription("channel-a")],
            &options(),
            |entries, _| entries,
        );
        assert_eq!(built.stable_until, f64::INFINITY);
    }

    #[test]
    fn build_applies_the_per_channel_limit() {
        let feeds = vec![
            feed(
                "videos",
                vec![(
                    "channel-a".to_string(),
                    Some(vec![entry("one"), entry("two")]),
                )],
            ),
            feed(
                "shorts",
                vec![("channel-a".to_string(), Some(vec![entry("three")]))],
            ),
        ];
        let mut options = options();
        options.only_show_latest_from_channel = true;
        options.only_show_latest_from_channel_number = 2.0;
        let built = build_new_subscription_feed(
            feeds.clone(),
            &[subscription("channel-a")],
            &options,
            |entries, limit| {
                assert_eq!(limit, Some(2.0));
                entries.into_iter().take(2).collect()
            },
        );
        assert_eq!(ids(&built.content.videos), ["one", "two"]);
        assert!(built.content.shorts.is_empty());

        // A subscription's own daily limit triggers the limit too, with no
        // latest-from-channel count.
        let mut limited = subscription("channel-a");
        limited.daily_video_limit = Some(1.0);
        let built =
            build_new_subscription_feed(feeds, &[limited], &self::options(), |entries, limit| {
                assert_eq!(limit, None);
                entries.into_iter().take(1).collect()
            });
        assert_eq!(ids(&built.content.videos), ["one"]);
    }

    #[test]
    fn build_filters_and_sorts_posts() {
        let post = |post_id: &str, author: &str, published: f64| FeedEntry {
            post_id: Some(post_id.to_string()),
            author: Some(author.to_string()),
            members_only_visible: true,
            published_time: Some(published),
            ..FeedEntry::default()
        };
        let feeds = vec![feed(
            "posts",
            vec![(
                "channel-a".to_string(),
                Some(vec![
                    post("old", "Alice", 100.0),
                    post("new", "Bob", 300.0),
                    post("blocked", "Mallory Spam", 400.0),
                    // No post id: not a post the feed can show.
                    FeedEntry {
                        author: Some("Alice".to_string()),
                        members_only_visible: true,
                        published_time: Some(500.0),
                        ..FeedEntry::default()
                    },
                ]),
            )],
        )];
        let mut options = options();
        options.forbidden_titles = vec!["spam".to_string()];
        let built = build_new_subscription_feed(
            feeds,
            &[subscription("channel-a")],
            &options,
            |entries, _| entries,
        );
        assert_eq!(ids(&built.content.posts), ["new", "old"]);
    }

    #[test]
    fn oldest_sort_reverses_each_category() {
        let mut first = entry("first");
        first.published_time = Some(100.0);
        let mut second = entry("second");
        second.published_time = Some(200.0);
        let feeds = vec![feed(
            "videos",
            vec![("channel-a".to_string(), Some(vec![first, second]))],
        )];
        let mut options = options();
        options.sort_by = "oldest".to_string();
        let built = build_new_subscription_feed(
            feeds,
            &[subscription("channel-a")],
            &options,
            |entries, _| entries,
        );
        assert_eq!(ids(&built.content.videos), ["first", "second"]);
    }

    #[test]
    fn entry_timestamp_falls_back_in_order() {
        assert_eq!(new_subscription_entry_timestamp(Some(5.0), Some(3.0)), 5.0);
        assert_eq!(new_subscription_entry_timestamp(None, Some(3.0)), 3.0);
        assert_eq!(new_subscription_entry_timestamp(None, None), 0.0);
    }
}
