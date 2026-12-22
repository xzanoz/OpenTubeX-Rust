//! Pure snapshot parts of `src/datastores/browserSubscriptionCache.js`.
//!
//! Caller boundary: IndexedDB, transactions, and prefetch timers stay with
//! the caller. A record's entries are carried as opaque values with the
//! metadata the compaction reads; `None` mirrors a missing or non-number JS
//! field, and a feed's `timestamp: None` mirrors an absent
//! `<field>Timestamp` property.

use std::cmp::Ordering;

pub const PREFETCH_LIFETIME_MS: f64 = 30_000.0;
pub const STARTUP_SNAPSHOT_KEY: &str = "startupSnapshot";
pub const STARTUP_SNAPSHOT_DELTA_PREFIX: &str = "delta:";
pub const CLEAR_KEY: &str = "cleared";
pub const STARTUP_SNAPSHOT_VERSION: u32 = 1;

/// Feed order matches `Object.entries` order of the limits objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Videos,
    Shorts,
    LiveStreams,
    CommunityPosts,
}

impl Feed {
    pub const ALL: [Feed; 4] = [
        Feed::Videos,
        Feed::Shorts,
        Feed::LiveStreams,
        Feed::CommunityPosts,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Feed::Videos => "videos",
            Feed::Shorts => "shorts",
            Feed::LiveStreams => "liveStreams",
            Feed::CommunityPosts => "communityPosts",
        }
    }

    pub fn timestamp_key(self) -> &'static str {
        match self {
            Feed::Videos => "videosTimestamp",
            Feed::Shorts => "shortsTimestamp",
            Feed::LiveStreams => "liveStreamsTimestamp",
            Feed::CommunityPosts => "communityPostsTimestamp",
        }
    }

    /// STARTUP_SNAPSHOT_LIMITS, across all channels.
    pub fn snapshot_limit(self) -> usize {
        match self {
            Feed::Videos => 150,
            Feed::Shorts | Feed::LiveStreams => 60,
            Feed::CommunityPosts => 40,
        }
    }

    /// STARTUP_SNAPSHOT_CHANNEL_LIMITS, within one channel record.
    pub fn channel_limit(self) -> usize {
        match self {
            Feed::Videos => 10,
            Feed::Shorts | Feed::LiveStreams | Feed::CommunityPosts => 5,
        }
    }

    fn index(self) -> usize {
        match self {
            Feed::Videos => 0,
            Feed::Shorts => 1,
            Feed::LiveStreams => 2,
            Feed::CommunityPosts => 3,
        }
    }
}

/// The fields of one feed entry that compaction reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntryMeta {
    pub published: Option<f64>,
    pub published_time: Option<f64>,
    pub is_new_in_subscription_feed: bool,
    pub arrived_new_in_subscription_feed: bool,
    /// `separateProfileFeedStates != null`
    pub has_separate_profile_feed_states: bool,
}

/// `entryTimestamp`: `published`, else `publishedTime`, else 0. A NaN
/// number stays NaN, as in JS.
pub fn entry_timestamp(meta: &EntryMeta) -> f64 {
    meta.published.or(meta.published_time).unwrap_or(0.0)
}

/// Entries that can appear in the New feed are always kept.
pub fn is_always_included(meta: &EntryMeta) -> bool {
    meta.is_new_in_subscription_feed
        || meta.arrived_new_in_subscription_feed
        || meta.has_separate_profile_feed_states
}

/// Which entries survive a limit: every always-included entry, plus the
/// newest `limit` of the rest. The original order is preserved, and equal
/// timestamps keep their original order, as with JS's stable sort. A NaN
/// timestamp compares equal to everything, as a NaN comparator result does.
pub fn select_kept(metas: &[EntryMeta], limit: usize) -> Vec<bool> {
    let mut keep: Vec<bool> = metas.iter().map(is_always_included).collect();
    let mut candidates: Vec<usize> = (0..metas.len()).filter(|&i| !keep[i]).collect();
    if candidates.len() > limit {
        candidates.sort_by(|&a, &b| {
            entry_timestamp(&metas[b])
                .partial_cmp(&entry_timestamp(&metas[a]))
                .unwrap_or(Ordering::Equal)
        });
        candidates.truncate(limit);
    }
    for index in candidates {
        keep[index] = true;
    }
    keep
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeedData<T> {
    pub entries: Vec<(EntryMeta, T)>,
    pub timestamp: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelRecord<T> {
    pub id: String,
    pub collaborations_checked_at: Option<f64>,
    /// One slot per feed, in `Feed::ALL` order; `None` is a non-array field.
    pub feeds: [Option<FeedData<T>>; 4],
}

impl<T> ChannelRecord<T> {
    pub fn feed(&self, feed: Feed) -> Option<&FeedData<T>> {
        self.feeds[feed.index()].as_ref()
    }
}

fn compact_feed<T: Clone>(data: &FeedData<T>, keep: &[bool]) -> FeedData<T> {
    FeedData {
        entries: data
            .entries
            .iter()
            .zip(keep)
            .filter(|(_, kept)| **kept)
            .map(|(entry, _)| entry.clone())
            .collect(),
        timestamp: data.timestamp,
    }
}

/// `compactSingleChannelRecord`: per-channel limits, for delta persistence.
pub fn compact_single_channel_record<T: Clone>(record: &ChannelRecord<T>) -> ChannelRecord<T> {
    let mut feeds: [Option<FeedData<T>>; 4] = [None, None, None, None];
    for feed in Feed::ALL {
        if let Some(data) = record.feed(feed) {
            let metas: Vec<EntryMeta> = data.entries.iter().map(|(meta, _)| *meta).collect();
            let keep = select_kept(&metas, feed.channel_limit());
            feeds[feed.index()] = Some(compact_feed(data, &keep));
        }
    }
    ChannelRecord {
        id: record.id.clone(),
        collaborations_checked_at: record.collaborations_checked_at,
        feeds,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartupSnapshot<T> {
    pub version: u32,
    pub records: Vec<ChannelRecord<T>>,
}

/// `buildSubscriptionCacheStartupSnapshot`: the newest entries per feed
/// across all channels, with every channel's timestamps kept.
pub fn build_startup_snapshot<T: Clone>(records: &[ChannelRecord<T>]) -> StartupSnapshot<T> {
    // keep[feed][record] is that record's kept flags for the feed.
    let mut keep: [Vec<Vec<bool>>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for feed in Feed::ALL {
        let mut metas: Vec<EntryMeta> = Vec::new();
        let mut owners: Vec<(usize, usize)> = Vec::new();
        for (record_index, record) in records.iter().enumerate() {
            if let Some(data) = record.feed(feed) {
                for (entry_index, (meta, _)) in data.entries.iter().enumerate() {
                    metas.push(*meta);
                    owners.push((record_index, entry_index));
                }
            }
        }
        let selected = select_kept(&metas, feed.snapshot_limit());
        let mut per_record: Vec<Vec<bool>> = records
            .iter()
            .map(|record| vec![false; record.feed(feed).map_or(0, |data| data.entries.len())])
            .collect();
        for ((record_index, entry_index), kept) in owners.iter().zip(&selected) {
            per_record[*record_index][*entry_index] = *kept;
        }
        keep[feed.index()] = per_record;
    }

    let compact_records = records
        .iter()
        .enumerate()
        .map(|(record_index, record)| {
            let mut feeds: [Option<FeedData<T>>; 4] = [None, None, None, None];
            for feed in Feed::ALL {
                if let Some(data) = record.feed(feed) {
                    feeds[feed.index()] =
                        Some(compact_feed(data, &keep[feed.index()][record_index]));
                }
            }
            ChannelRecord {
                id: record.id.clone(),
                collaborations_checked_at: record.collaborations_checked_at,
                feeds,
            }
        })
        .collect();

    StartupSnapshot {
        version: STARTUP_SNAPSHOT_VERSION,
        records: compact_records,
    }
}

/// The metadata key a channel's delta is stored under.
pub fn delta_key(channel_id: &str) -> String {
    format!("{STARTUP_SNAPSHOT_DELTA_PREFIX}{channel_id}")
}

/// Whether `compactDeltas` drops one stored delta: this instance's writes
/// up to the full read's sequence, and other instances' writes from before
/// the read started.
pub fn delta_is_included(
    token: Option<&str>,
    instance_token: &str,
    seq: Option<f64>,
    read_seq: f64,
    at: Option<f64>,
    read_at: f64,
) -> bool {
    if token == Some(instance_token) {
        // `value.seq <= source.seq`; a missing seq is undefined in JS and
        // the comparison is false.
        seq.is_some_and(|seq| seq <= read_seq)
    } else {
        at.is_some_and(|at| at < read_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(published: f64) -> EntryMeta {
        EntryMeta {
            published: Some(published),
            ..EntryMeta::default()
        }
    }

    fn record(id: &str, videos: Vec<(EntryMeta, i32)>) -> ChannelRecord<i32> {
        ChannelRecord {
            id: id.to_string(),
            collaborations_checked_at: None,
            feeds: [
                Some(FeedData {
                    entries: videos,
                    timestamp: Some(99.0),
                }),
                None,
                None,
                None,
            ],
        }
    }

    #[test]
    fn timestamps_and_always_included() {
        assert_eq!(entry_timestamp(&meta(5.0)), 5.0);
        assert_eq!(
            entry_timestamp(&EntryMeta {
                published_time: Some(7.0),
                ..EntryMeta::default()
            }),
            7.0
        );
        assert_eq!(entry_timestamp(&EntryMeta::default()), 0.0);
        assert!(entry_timestamp(&meta(f64::NAN)).is_nan());

        assert!(is_always_included(&EntryMeta {
            is_new_in_subscription_feed: true,
            ..EntryMeta::default()
        }));
        assert!(is_always_included(&EntryMeta {
            arrived_new_in_subscription_feed: true,
            ..EntryMeta::default()
        }));
        assert!(is_always_included(&EntryMeta {
            has_separate_profile_feed_states: true,
            ..EntryMeta::default()
        }));
        assert!(!is_always_included(&meta(1.0)));
    }

    #[test]
    fn select_kept_newest_plus_always() {
        let mut metas: Vec<EntryMeta> = (0..15).map(|i| meta(i as f64)).collect();
        metas[0].is_new_in_subscription_feed = true;
        let keep = select_kept(&metas, 10);
        // The oldest is always included; the newest ten of the rest stay.
        assert!(keep[0]);
        assert!(!keep[1]);
        assert!(!keep[4]);
        assert!(keep[5]);
        assert!(keep[14]);
        assert_eq!(keep.iter().filter(|kept| **kept).count(), 11);
    }

    #[test]
    fn select_kept_under_limit_and_ties() {
        let metas = vec![meta(1.0), meta(1.0), meta(1.0)];
        assert_eq!(select_kept(&metas, 5), vec![true, true, true]);
        // Equal timestamps: stable order keeps the earliest.
        assert_eq!(select_kept(&metas, 2), vec![true, true, false]);
        assert_eq!(select_kept(&[], 2), Vec::<bool>::new());
        assert_eq!(select_kept(&metas, 0), vec![false, false, false]);
    }

    #[test]
    fn compact_single_channel() {
        let videos: Vec<(EntryMeta, i32)> = (0..12).map(|i| (meta(i as f64), i)).collect();
        let mut original = record("chan", videos);
        original.collaborations_checked_at = Some(123.0);
        let compact = compact_single_channel_record(&original);
        let feed = compact.feed(Feed::Videos).unwrap();
        let values: Vec<i32> = feed.entries.iter().map(|(_, value)| *value).collect();
        assert_eq!(values, vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(feed.timestamp, Some(99.0));
        assert_eq!(compact.collaborations_checked_at, Some(123.0));
        assert!(compact.feed(Feed::Shorts).is_none());
    }

    #[test]
    fn startup_snapshot_across_channels() {
        // 100 videos per channel, timestamps interleaved by channel offset.
        let make = |id: &str, offset: i32| {
            record(
                id,
                (0..100)
                    .map(|i| (meta(f64::from(i * 2 + offset)), i * 2 + offset))
                    .collect(),
            )
        };
        let snapshot = build_startup_snapshot(&[make("a", 0), make("b", 1)]);
        assert_eq!(snapshot.version, 1);
        let total: usize = snapshot
            .records
            .iter()
            .map(|r| r.feed(Feed::Videos).unwrap().entries.len())
            .sum();
        assert_eq!(total, 150);
        // The single newest entry overall belongs to channel b.
        let b = snapshot.records[1].feed(Feed::Videos).unwrap();
        assert_eq!(b.entries.last().unwrap().1, 199);
        assert_eq!(b.timestamp, Some(99.0));
    }

    #[test]
    fn startup_snapshot_keeps_new_entries() {
        let mut videos: Vec<(EntryMeta, i32)> = (0..200).map(|i| (meta(i as f64), i)).collect();
        videos[0].0.arrived_new_in_subscription_feed = true;
        let snapshot = build_startup_snapshot(&[record("a", videos)]);
        let feed = snapshot.records[0].feed(Feed::Videos).unwrap();
        assert_eq!(feed.entries.len(), 151);
        assert_eq!(feed.entries[0].1, 0);
    }

    #[test]
    fn delta_keys_and_inclusion() {
        assert_eq!(delta_key("UCx"), "delta:UCx");
        // Own writes up to the read's sequence.
        assert!(delta_is_included(
            Some("me"),
            "me",
            Some(3.0),
            3.0,
            None,
            100.0
        ));
        assert!(!delta_is_included(
            Some("me"),
            "me",
            Some(4.0),
            3.0,
            None,
            100.0
        ));
        assert!(!delta_is_included(
            Some("me"),
            "me",
            None,
            3.0,
            Some(1.0),
            100.0
        ));
        // Other instances' writes from before the read started.
        assert!(delta_is_included(
            Some("other"),
            "me",
            Some(9.0),
            3.0,
            Some(99.0),
            100.0
        ));
        assert!(!delta_is_included(
            Some("other"),
            "me",
            None,
            3.0,
            Some(100.0),
            100.0
        ));
        assert!(!delta_is_included(None, "me", None, 3.0, None, 100.0));
    }

    #[test]
    fn feed_names_and_limits() {
        assert_eq!(Feed::Videos.as_str(), "videos");
        assert_eq!(Feed::LiveStreams.timestamp_key(), "liveStreamsTimestamp");
        assert_eq!(Feed::Videos.snapshot_limit(), 150);
        assert_eq!(Feed::CommunityPosts.snapshot_limit(), 40);
        assert_eq!(Feed::Videos.channel_limit(), 10);
        assert_eq!(Feed::Shorts.channel_limit(), 5);
    }
}
