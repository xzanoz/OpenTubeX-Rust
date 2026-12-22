//! Per-profile subscription feed state, ported from
//! `src/subscriptionFeedState.js`.
//!
//! A cached entry's `is_new_in_subscription_feed` is its state in the feeds
//! of the profiles that share their data. Separate profiles see the entry
//! as new when it arrived as new (`arrived_new_in_subscription_feed`),
//! unless they saw it, which `separate_profile_feed_states` records by
//! their key. Their feeds show their own state as
//! `is_new_in_subscription_feed`, and keep the shared one in
//! `shared_new_in_subscription_feed` and the profile in
//! `subscription_feed_scope`, see [`feed_entry_in_scope`].
//!
//! Caller boundary: entries are the typed fields this module reads and
//! writes; any other fields an entry carries stay with the caller, which
//! merges them back. The entry ID is the one the JavaScript functions read
//! through `idKey` (default `'videoId'`), extracted by the caller into
//! `video_id`. Optional booleans keep JavaScript's distinction between an
//! absent field (`None`) and `false`, which the `??` and `===` checks in
//! the original depend on; a non-boolean value in JavaScript is never
//! `=== true` or `=== false`, so the caller maps it to `None` unless the
//! distinction matters, as it does for a present-but-not-`true`
//! `arrived_new_in_subscription_feed`. Where JavaScript returns an input
//! unchanged, these functions return a clone of it. The tests below mirror
//! the parts of `tests/unit/separate-profile-feed-state.test.mjs` that
//! exercise this module (the reconcile and seen-videos helpers it also
//! drives live in other modules), plus the remaining branches of the
//! source.

use std::fmt;

/// One cached or shown feed entry, as far as this module reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedEntry {
    pub video_id: String,
    pub is_new_in_subscription_feed: Option<bool>,
    pub arrived_new_in_subscription_feed: Option<bool>,
    pub shared_new_in_subscription_feed: Option<bool>,
    pub subscription_feed_scope: Option<String>,
    /// `(key, state)` pairs in insertion order; keys come from
    /// [`feed_state_key`]. `None` is the absent field, an empty list the
    /// empty object.
    pub separate_profile_feed_states: Option<Vec<(String, Option<bool>)>>,
    pub is_members_only: Option<bool>,
    pub is_collaboration: bool,
}

impl FeedEntry {
    pub fn new(video_id: &str) -> Self {
        FeedEntry {
            video_id: video_id.to_string(),
            ..FeedEntry::default()
        }
    }
}

/// The prefix keeps any profile ID, such as `__proto__`, an ordinary key.
fn feed_state_key(scope: &str) -> String {
    format!("profile:{scope}")
}

fn own_state<'a>(entry: &'a FeedEntry, key: &str) -> Option<&'a Option<bool>> {
    entry
        .separate_profile_feed_states
        .as_ref()?
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, state)| state)
}

fn set_state(entry: &mut FeedEntry, key: String, state: Option<bool>) {
    let states = entry
        .separate_profile_feed_states
        .get_or_insert_with(Vec::new);
    match states.iter_mut().find(|(name, _)| *name == key) {
        Some(existing) => existing.1 = state,
        None => states.push((key, state)),
    }
}

/// Whether a cached entry is new in the feeds of a data scope. `scope` is
/// a separate profile's ID, or `None` for the shared data.
pub fn is_new_in_feed_scope(entry: Option<&FeedEntry>, scope: Option<&str>) -> bool {
    let Some(scope) = scope else {
        return entry.and_then(|entry| entry.is_new_in_subscription_feed) == Some(true);
    };
    let own = entry.and_then(|entry| own_state(entry, &feed_state_key(scope)).copied());
    // Entries cached before separate profiles only have the shared state.
    own.flatten()
        .or_else(|| entry.and_then(|entry| entry.arrived_new_in_subscription_feed))
        .or_else(|| entry.and_then(|entry| entry.is_new_in_subscription_feed))
        == Some(true)
}

/// A cached entry as the feeds of a data scope show it.
pub fn feed_entry_in_scope(entry: &FeedEntry, scope: Option<&str>) -> FeedEntry {
    let Some(scope) = scope else {
        return entry.clone();
    };
    let mut shown = entry.clone();
    shown.is_new_in_subscription_feed = Some(is_new_in_feed_scope(Some(entry), Some(scope)));
    shown.shared_new_in_subscription_feed = Some(entry.is_new_in_subscription_feed == Some(true));
    shown.subscription_feed_scope = Some(scope.to_string());
    shown
}

/// The entry to cache for an entry of a separate profile's feeds, see
/// [`feed_entry_in_scope`]. Other entries, such as newly fetched ones, are
/// cached as they are.
pub fn to_cached_feed_entry(entry: &FeedEntry) -> FeedEntry {
    let Some(scope) = &entry.subscription_feed_scope else {
        return entry.clone();
    };
    let mut cached = entry.clone();
    cached.shared_new_in_subscription_feed = None;
    cached.subscription_feed_scope = None;
    let mut states = cached
        .separate_profile_feed_states
        .take()
        .unwrap_or_default();
    let key = feed_state_key(scope);
    // An entry that the profile sees as it arrived needs no state of its own.
    let arrived = cached
        .arrived_new_in_subscription_feed
        .or(entry.shared_new_in_subscription_feed)
        == Some(true);
    if entry.is_new_in_subscription_feed == Some(arrived) {
        states.retain(|(name, _)| *name != key);
    } else {
        match states.iter_mut().find(|(name, _)| *name == key) {
            Some(existing) => existing.1 = Some(entry.is_new_in_subscription_feed == Some(true)),
            None => states.push((key, Some(entry.is_new_in_subscription_feed == Some(true)))),
        }
    }
    cached.is_new_in_subscription_feed = Some(entry.shared_new_in_subscription_feed == Some(true));
    cached.separate_profile_feed_states = if states.is_empty() {
        None
    } else {
        Some(states)
    };
    cached
}

/// A mark that an entry was seen in the feeds of a data scope, see
/// [`preserve_subscription_seen_entries`]. `fields` carries the entry's ID
/// and members-only state.
pub fn seen_feed_entry_mark(fields: &FeedEntry, scope: Option<&str>) -> FeedEntry {
    let mut mark = fields.clone();
    match scope {
        None => mark.is_new_in_subscription_feed = Some(false),
        Some(scope) => {
            mark.separate_profile_feed_states = Some(vec![(feed_state_key(scope), Some(false))]);
        }
    }
    mark
}

fn has_seen_state(entry: &FeedEntry) -> bool {
    entry.is_new_in_subscription_feed == Some(false)
        || entry
            .separate_profile_feed_states
            .as_ref()
            .is_some_and(|states| states.iter().any(|(_, state)| *state == Some(false)))
}

/// Refresh responses can have been prepared before a seen action completed.
/// Preserve that action without replacing newer metadata or hiding new
/// entries. It applies to the shared state and to each separate profile's.
///
/// `entries` and `previous_entries` are `None` when the JavaScript caller
/// passes a non-array: a non-array `entries` yields an empty list, a
/// non-array `previous_entries` preserves nothing.
pub fn preserve_subscription_seen_entries(
    entries: Option<Vec<FeedEntry>>,
    previous_entries: Option<&[FeedEntry]>,
) -> Vec<FeedEntry> {
    let Some(entries) = entries else {
        return Vec::new();
    };
    // Later duplicates overwrite earlier ones, like `new Map(...)`.
    let mut seen: Vec<(&str, &FeedEntry)> = Vec::new();
    for entry in previous_entries.unwrap_or(&[]) {
        if has_seen_state(entry) && !entry.video_id.is_empty() {
            match seen.iter_mut().find(|(id, _)| *id == entry.video_id) {
                Some(existing) => existing.1 = entry,
                None => seen.push((&entry.video_id, entry)),
            }
        }
    }
    if seen.is_empty() {
        return entries;
    }
    entries
        .into_iter()
        .map(|entry| {
            let Some((_, previous)) = seen.iter().find(|(id, _)| *id == entry.video_id) else {
                return entry;
            };
            if previous.is_members_only == Some(true) && entry.is_members_only == Some(false) {
                return entry;
            }
            let mut result = entry;
            if previous.is_new_in_subscription_feed == Some(false)
                && result.is_new_in_subscription_feed == Some(true)
            {
                // Separate profiles still see an entry cached before they
                // existed as new. An arrived state already on the entry
                // wins over the `true` the original spreads first.
                if result.arrived_new_in_subscription_feed.is_none() {
                    result.arrived_new_in_subscription_feed = Some(true);
                }
                result.is_new_in_subscription_feed = Some(false);
            }
            let previous_states = previous
                .separate_profile_feed_states
                .clone()
                .unwrap_or_default();
            for (key, state) in previous_states {
                let current = match own_state(&result, &key) {
                    Some(own) => *own,
                    None => result
                        .arrived_new_in_subscription_feed
                        .or(result.is_new_in_subscription_feed),
                };
                if state != Some(false) || current != Some(true) {
                    continue;
                }
                set_state(&mut result, key, Some(false));
            }
            result
        })
        .collect()
}

/// The uploads of `entries` with the collaborations of `stored_entries`. A
/// channel's collaborations are found by their own check, so a videos write
/// that does not store a check keeps the stored ones, even when another
/// window stored them after this write was prepared. Their state, such as a
/// premiere that went live, comes from the write when it lists them too.
pub fn keep_stored_subscription_collaborations(
    entries: Vec<FeedEntry>,
    stored_entries: Option<&[FeedEntry]>,
) -> Vec<FeedEntry> {
    let collaborations: Vec<&FeedEntry> = stored_entries
        .unwrap_or(&[])
        .iter()
        .filter(|entry| entry.is_collaboration)
        .collect();
    if collaborations.is_empty() && !entries.iter().any(|entry| entry.is_collaboration) {
        return entries;
    }
    let uploads: Vec<FeedEntry> = entries
        .iter()
        .filter(|entry| !entry.is_collaboration)
        .cloned()
        .collect();
    // Later duplicates overwrite earlier ones, like `new Map(...)`.
    let mut written: Vec<(&str, &FeedEntry)> = Vec::new();
    for entry in entries.iter().filter(|entry| entry.is_collaboration) {
        match written.iter_mut().find(|(id, _)| *id == entry.video_id) {
            Some(existing) => existing.1 = entry,
            None => written.push((&entry.video_id, entry)),
        }
    }
    let mut result = uploads.clone();
    for collaboration in collaborations {
        if uploads
            .iter()
            .any(|upload| upload.video_id == collaboration.video_id)
        {
            continue;
        }
        let kept = written
            .iter()
            .find(|(id, _)| *id == collaboration.video_id)
            .map(|(_, entry)| *entry)
            .unwrap_or(collaboration);
        result.push(kept.clone());
    }
    result
}

/// Whether a write stores the collaborations of a check made before the
/// stored one, which another window wrote first.
pub fn is_older_collaboration_check(
    checked_at: Option<f64>,
    stored_checked_at: Option<f64>,
) -> bool {
    matches!((checked_at, stored_checked_at), (Some(checked), Some(stored)) if checked < stored)
}

/// The JavaScript `Error('Invalid subscription feed')`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidSubscriptionFeed;

impl fmt::Display for InvalidSubscriptionFeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Invalid subscription feed")
    }
}

impl std::error::Error for InvalidSubscriptionFeed {}

/// The cache field a subscription feed tab reads.
pub fn subscription_feed_field(tab: &str) -> Result<&'static str, InvalidSubscriptionFeed> {
    match tab {
        "videos" => Ok("videos"),
        "shorts" => Ok("shorts"),
        "live" => Ok("liveStreams"),
        "posts" => Ok("communityPosts"),
        _ => Err(InvalidSubscriptionFeed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(entry: &FeedEntry) -> [bool; 3] {
        [
            is_new_in_feed_scope(Some(entry), None),
            is_new_in_feed_scope(Some(entry), Some("first")),
            is_new_in_feed_scope(Some(entry), Some("second")),
        ]
    }

    fn mark(entry: &FeedEntry, scope: Option<&str>) -> FeedEntry {
        let mut fields = FeedEntry::new(&entry.video_id);
        fields.is_members_only = Some(false);
        preserve_subscription_seen_entries(
            Some(vec![entry.clone()]),
            Some(&[seen_feed_entry_mark(&fields, scope)]),
        )
        .into_iter()
        .next()
        .unwrap()
    }

    #[test]
    fn a_video_seen_in_one_profile_stays_new_in_the_others() {
        // Also one cached before separate profiles (no arrived state).
        for arrived in [Some(true), None] {
            let mut cached = FeedEntry::new("video");
            cached.is_new_in_subscription_feed = Some(true);
            cached.arrived_new_in_subscription_feed = arrived;
            assert_eq!(states(&mark(&cached, None)), [false, true, true]);
            assert_eq!(states(&mark(&cached, Some("first"))), [true, false, true]);
            assert_eq!(
                states(&mark(&mark(&cached, Some("first")), None)),
                [false, false, true]
            );
        }
    }

    #[test]
    fn a_separate_profiles_feeds_show_its_own_state_and_seen_marks() {
        let mut seen_shared = FeedEntry::new("seenShared");
        seen_shared.is_new_in_subscription_feed = Some(false);
        seen_shared.arrived_new_in_subscription_feed = Some(true);
        let mut marked_here = FeedEntry::new("markedHere");
        marked_here.is_new_in_subscription_feed = Some(true);
        marked_here.arrived_new_in_subscription_feed = Some(true);
        let cache = vec![seen_shared, marked_here];

        let mut fields = FeedEntry::new("markedHere");
        fields.is_members_only = Some(false);
        let preserved = preserve_subscription_seen_entries(
            Some(cache.clone()),
            Some(&[seen_feed_entry_mark(&fields, Some("first"))]),
        );
        let shown: Vec<bool> = preserved
            .iter()
            .map(|entry| {
                feed_entry_in_scope(entry, Some("first"))
                    .is_new_in_subscription_feed
                    .unwrap()
            })
            .collect();
        assert_eq!(shown, [true, false]);
        let shared: Vec<bool> = cache
            .iter()
            .map(|entry| {
                feed_entry_in_scope(entry, None)
                    .is_new_in_subscription_feed
                    .unwrap()
            })
            .collect();
        assert_eq!(shared, [false, true]);
    }

    #[test]
    fn caching_a_shown_entry_stores_only_its_own_state() {
        let mut cached = FeedEntry::new("video");
        cached.is_new_in_subscription_feed = Some(true);
        cached.arrived_new_in_subscription_feed = Some(true);

        // Seen here: the cached entry keeps the shared state and records
        // this profile's.
        let mut shown = feed_entry_in_scope(&cached, Some("first"));
        shown.is_new_in_subscription_feed = Some(false);
        let stored = to_cached_feed_entry(&shown);
        assert_eq!(states(&stored), [true, false, true]);
        assert_eq!(stored.shared_new_in_subscription_feed, None);
        assert_eq!(stored.subscription_feed_scope, None);

        // Seen as it arrived: no state of its own is stored.
        let shown = feed_entry_in_scope(&cached, Some("first"));
        let stored = to_cached_feed_entry(&shown);
        assert_eq!(stored.separate_profile_feed_states, None);
        assert_eq!(states(&stored), [true, true, true]);

        // Entries without a scope are cached as they are.
        assert_eq!(to_cached_feed_entry(&cached), cached);
    }

    #[test]
    fn preserve_keeps_newer_metadata_and_members_only_entries() {
        let mut previous = FeedEntry::new("video");
        previous.is_new_in_subscription_feed = Some(false);
        previous.is_members_only = Some(true);
        let mut entry = FeedEntry::new("video");
        entry.is_new_in_subscription_feed = Some(true);
        entry.is_members_only = Some(false);
        // The seen mark was for a members-only entry that is now public.
        let result = preserve_subscription_seen_entries(
            Some(vec![entry.clone()]),
            Some(&[previous.clone()]),
        );
        assert_eq!(result, [entry.clone()]);

        previous.is_members_only = Some(false);
        let result = preserve_subscription_seen_entries(Some(vec![entry]), Some(&[previous]));
        assert_eq!(result[0].is_new_in_subscription_feed, Some(false));
        assert_eq!(result[0].arrived_new_in_subscription_feed, Some(true));

        // Non-array inputs, as in the original.
        assert!(preserve_subscription_seen_entries(None, None).is_empty());
        let entry = FeedEntry::new("video");
        assert_eq!(
            preserve_subscription_seen_entries(Some(vec![entry.clone()]), None),
            [entry]
        );
    }

    #[test]
    fn stored_collaborations_survive_a_write_that_does_not_store_a_check() {
        let upload = FeedEntry::new("upload");
        let mut collaboration = FeedEntry::new("collab");
        collaboration.is_collaboration = true;
        let stored = vec![upload.clone(), collaboration.clone()];

        // A write listing only uploads keeps the stored collaboration.
        let result = keep_stored_subscription_collaborations(vec![upload.clone()], Some(&stored));
        assert_eq!(result, [upload.clone(), collaboration.clone()]);

        // A write listing the collaboration supplies its newer state.
        let mut went_live = collaboration.clone();
        went_live.is_new_in_subscription_feed = Some(true);
        let result = keep_stored_subscription_collaborations(
            vec![upload.clone(), went_live.clone()],
            Some(&stored),
        );
        assert_eq!(result, [upload.clone(), went_live]);

        // An upload with the collaboration's ID replaces it.
        let mut as_upload = FeedEntry::new("collab");
        as_upload.is_new_in_subscription_feed = Some(false);
        let result =
            keep_stored_subscription_collaborations(vec![as_upload.clone()], Some(&stored));
        assert_eq!(result, [as_upload]);

        // Nothing stored and nothing written: entries come back unchanged.
        assert_eq!(
            keep_stored_subscription_collaborations(vec![upload.clone()], None),
            [upload]
        );
    }

    #[test]
    fn older_collaboration_checks_and_feed_fields() {
        assert!(is_older_collaboration_check(Some(1.0), Some(2.0)));
        assert!(!is_older_collaboration_check(Some(2.0), Some(2.0)));
        assert!(!is_older_collaboration_check(None, Some(2.0)));
        assert!(!is_older_collaboration_check(Some(1.0), None));
        assert!(!is_older_collaboration_check(Some(f64::NAN), Some(2.0)));

        assert_eq!(subscription_feed_field("videos"), Ok("videos"));
        assert_eq!(subscription_feed_field("shorts"), Ok("shorts"));
        assert_eq!(subscription_feed_field("live"), Ok("liveStreams"));
        assert_eq!(subscription_feed_field("posts"), Ok("communityPosts"));
        assert_eq!(
            subscription_feed_field("channels"),
            Err(InvalidSubscriptionFeed)
        );
    }

    #[test]
    fn missing_entries_are_not_new() {
        assert!(!is_new_in_feed_scope(None, None));
        assert!(!is_new_in_feed_scope(None, Some("first")));
        assert!(!is_new_in_feed_scope(Some(&FeedEntry::new("video")), None));
    }
}
