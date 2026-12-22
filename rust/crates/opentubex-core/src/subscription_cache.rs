//! Pure decisions of `src/renderer/store/modules/subscription-cache.js`.
//!
//! Caller boundary: Vuex state/commits, datastore handlers, snapshot
//! timers/idle callbacks, feed-entry transforms and seen-mark stores stay
//! with the caller. It hands in ids, flags and already-read entries.

/// Cache key and feed tab for each video cache, in index order.
pub const VIDEO_CACHE_TABS: [(&str, &str); 3] = [
    ("videoCache", "videos"),
    ("shortsCache", "shorts"),
    ("liveCache", "live"),
];
/// Mutations that replace or clear multiple channels at once.
pub const VIDEO_LIST_RESET_MUTATIONS: [&str; 3] =
    ["clearCaches", "clearCachesForManyChannels", "setCaches"];
/// Single-channel mutations, with the tab index they update incrementally.
pub const VIDEO_LIST_CHANNEL_MUTATIONS: [(&str, usize); 3] = [
    ("updateVideoCacheByChannel", 0),
    ("updateShortsCacheByChannel", 1),
    ("updateLiveCacheByChannel", 2),
];
pub const SNAPSHOT_SAVE_DELAY_MS: u64 = 1500;
pub const SNAPSHOT_IDLE_TIMEOUT_MS: u64 = 2000;
pub const FEED_TABS: [&str; 4] = ["videos", "shorts", "live", "posts"];

pub fn is_reset_mutation(name: &str) -> bool {
    VIDEO_LIST_RESET_MUTATIONS.contains(&name)
}
pub fn channel_mutation_tab(name: &str) -> Option<usize> {
    VIDEO_LIST_CHANNEL_MUTATIONS
        .iter()
        .find(|(mutation, _)| *mutation == name)
        .map(|(_, tab)| *tab)
}

/// Channels holding one video in one tab, deduplicated in first-seen order:
/// the index stores a bare channel id for one, a list for collaborations.
pub fn add_channel_to_index(channels: &mut Vec<String>, channel_id: &str) {
    if !channels.iter().any(|id| id == channel_id) {
        channels.push(channel_id.to_string());
    }
}
pub fn remove_channel_from_index(channels: &mut Vec<String>, channel_id: &str) {
    channels.retain(|id| id != channel_id);
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEntry<'a> {
    One(&'a str),
    Many(&'a [String]),
}
/// How the index stores a channel list; empty lists are deleted.
pub fn index_entry(channels: &[String]) -> Option<IndexEntry<'_>> {
    match channels {
        [] => None,
        [only] => Some(IndexEntry::One(only)),
        many => Some(IndexEntry::Many(many)),
    }
}

/// One cache tab as the caller read it: channels with their video ids.
pub struct CacheTab<'a> {
    pub cache_key: &'a str,
    pub tab: &'a str,
    pub channels: &'a [(&'a str, &'a [&'a str])],
}
/// Every (cacheKey, tab, channelId) holding a video, tab by tab.
pub fn find_video_channels<'a>(
    tabs: &[CacheTab<'a>],
    video_id: &str,
) -> Vec<(&'a str, &'a str, &'a str)> {
    let mut result = Vec::new();
    for tab in tabs {
        for (channel_id, videos) in tab.channels {
            if videos.contains(&video_id) {
                result.push((tab.cache_key, tab.tab, *channel_id));
            }
        }
    }
    result
}

pub fn is_refresh_or_import_active(refresh_in_progress: bool, import_tab: Option<&str>) -> bool {
    refresh_in_progress || import_tab.is_some()
}
/// Whether the store shows the startup snapshot, or no cache after a
/// failed read.
pub fn lacks_full_cache(partial: bool, ready: bool) -> bool {
    partial || !ready
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotSave {
    /// No snapshot support, a partial cache, or saves held by a clear.
    Skip,
    /// Refresh/import running: save once it ends.
    Pending,
    Schedule,
}
pub fn snapshot_save_decision(
    supported: bool,
    partial: bool,
    saves_held: u32,
    refresh_or_import_active: bool,
) -> SnapshotSave {
    if !supported || partial || saves_held > 0 {
        SnapshotSave::Skip
    } else if refresh_or_import_active {
        SnapshotSave::Pending
    } else {
        SnapshotSave::Schedule
    }
}

/// Ids whose unseen mark is at least as new as their seen mark. A zero
/// unseen count means there is nothing to check.
pub fn unseen_ids<'a>(entries: &[(&'a str, f64, f64)], unseen_count: usize) -> Vec<&'a str> {
    if unseen_count == 0 {
        return Vec::new();
    }
    entries
        .iter()
        .filter(|(_, unseen_at, seen_at)| unseen_at >= seen_at)
        .map(|(id, _, _)| *id)
        .collect()
}
/// A snapshot is unusable when an unseen override is missing from it.
pub fn has_missing_unseen_override(
    unseen_video_ids: &[&str],
    unseen_post_ids: &[&str],
    snapshot_video_ids: &[&str],
    snapshot_post_ids: &[&str],
) -> bool {
    unseen_video_ids
        .iter()
        .any(|id| !snapshot_video_ids.contains(id))
        || unseen_post_ids
            .iter()
            .any(|id| !snapshot_post_ids.contains(id))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollaborationsCheckedAt {
    /// Not checked in this write: stored collaborations are kept.
    Undefined,
    Null,
    At(f64),
}
/// Without the collaborations setting the check time is cleared, so turning
/// it on again checks the channel soon.
pub fn collaborations_checked_at(
    include_collaborations: bool,
    checked_at: CollaborationsCheckedAt,
) -> CollaborationsCheckedAt {
    if include_collaborations {
        checked_at
    } else {
        CollaborationsCheckedAt::Null
    }
}
/// Cached entries keep their identity when nothing changed.
pub fn entries_unchanged(changed: &[bool]) -> bool {
    changed.iter().all(|changed| !changed)
}
/// Stored profiles whose channels count: the main profile and separate
/// profiles with a subscription list.
pub fn profile_channels_count(is_main: bool, separate: bool, has_subscriptions: bool) -> bool {
    is_main || (separate && has_subscriptions)
}
/// A queued write chains onto the pending one; the queue entry is dropped
/// only by the write that is still the latest.
pub fn queue_write_chains(has_pending: bool) -> bool {
    has_pending
}
pub fn queue_entry_cleared(is_latest_queued: bool) -> bool {
    is_latest_queued
}
/// Next upcoming premiere strictly after now, keeping the earliest.
pub fn next_premiere_timestamp(
    current: Option<f64>,
    premiere_timestamp: f64,
    now: f64,
) -> Option<f64> {
    if premiere_timestamp > now && current.is_none_or(|next| premiere_timestamp < next) {
        Some(premiere_timestamp)
    } else {
        current
    }
}
/// Collaboration entries are skipped when excluded or already collected.
pub fn skip_collaboration(
    is_collaboration: bool,
    include_collaborations: bool,
    already_collected: bool,
) -> bool {
    is_collaboration && (!include_collaborations || already_collected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutations() {
        assert!(is_reset_mutation("setCaches"));
        assert!(!is_reset_mutation("updateVideoCacheByChannel"));
        assert_eq!(channel_mutation_tab("updateShortsCacheByChannel"), Some(1));
        assert_eq!(channel_mutation_tab("clearCaches"), None);
    }

    #[test]
    fn video_channel_index() {
        let mut channels = Vec::new();
        add_channel_to_index(&mut channels, "a");
        add_channel_to_index(&mut channels, "a");
        add_channel_to_index(&mut channels, "b");
        assert_eq!(channels, ["a", "b"]);
        assert!(matches!(index_entry(&channels), Some(IndexEntry::Many(_))));
        remove_channel_from_index(&mut channels, "a");
        assert_eq!(index_entry(&channels), Some(IndexEntry::One("b")));
        remove_channel_from_index(&mut channels, "b");
        assert_eq!(index_entry(&channels), None);

        let videos: &[(&str, &[&str])] = &[("a", &["v1", "v2"]), ("b", &["v2"])];
        let shorts: &[(&str, &[&str])] = &[("a", &["v3"])];
        let tabs = [
            CacheTab {
                cache_key: "videoCache",
                tab: "videos",
                channels: videos,
            },
            CacheTab {
                cache_key: "shortsCache",
                tab: "shorts",
                channels: shorts,
            },
        ];
        assert_eq!(
            find_video_channels(&tabs, "v2"),
            [("videoCache", "videos", "a"), ("videoCache", "videos", "b")]
        );
        assert!(find_video_channels(&tabs, "gone").is_empty());
    }

    #[test]
    fn snapshot_decisions() {
        assert!(is_refresh_or_import_active(false, Some("videos")));
        assert!(!is_refresh_or_import_active(false, None));
        assert!(lacks_full_cache(true, true));
        assert!(lacks_full_cache(false, false));
        assert!(!lacks_full_cache(false, true));
        assert_eq!(
            snapshot_save_decision(false, false, 0, false),
            SnapshotSave::Skip
        );
        assert_eq!(
            snapshot_save_decision(true, true, 0, false),
            SnapshotSave::Skip
        );
        assert_eq!(
            snapshot_save_decision(true, false, 1, false),
            SnapshotSave::Skip
        );
        assert_eq!(
            snapshot_save_decision(true, false, 0, true),
            SnapshotSave::Pending
        );
        assert_eq!(
            snapshot_save_decision(true, false, 0, false),
            SnapshotSave::Schedule
        );
    }

    #[test]
    fn unseen_and_collaborations() {
        let entries = [("v1", 10.0, 5.0), ("v2", 1.0, 5.0), ("v3", 5.0, 5.0)];
        assert_eq!(unseen_ids(&entries, 2), ["v1", "v3"]);
        assert!(unseen_ids(&entries, 0).is_empty());
        assert!(has_missing_unseen_override(&["v1"], &[], &[], &[]));
        assert!(!has_missing_unseen_override(
            &["v1"],
            &["p1"],
            &["v1"],
            &["p1"]
        ));
        assert_eq!(
            collaborations_checked_at(false, CollaborationsCheckedAt::At(7.0)),
            CollaborationsCheckedAt::Null
        );
        assert_eq!(
            collaborations_checked_at(true, CollaborationsCheckedAt::Undefined),
            CollaborationsCheckedAt::Undefined
        );
        assert!(entries_unchanged(&[false, false]));
        assert!(!entries_unchanged(&[false, true]));
        assert!(profile_channels_count(true, false, false));
        assert!(profile_channels_count(false, true, true));
        assert!(!profile_channels_count(false, true, false));
        assert!(queue_write_chains(true));
        assert!(queue_entry_cleared(true));
        assert_eq!(next_premiere_timestamp(None, 100.0, 50.0), Some(100.0));
        assert_eq!(next_premiere_timestamp(Some(80.0), 100.0, 50.0), Some(80.0));
        assert_eq!(next_premiere_timestamp(None, 40.0, 50.0), None);
        assert!(skip_collaboration(true, false, false));
        assert!(skip_collaboration(true, true, true));
        assert!(!skip_collaboration(true, true, false));
        assert!(!skip_collaboration(false, false, true));
    }
}
