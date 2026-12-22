//! Subscription seen post marks, ported from
//! `src/subscriptionSeenPosts.js`.
//!
//! Caller boundary: the caller owns storage and JSON. It turns each
//! saved value into raw entries the way `entriesOf` in
//! `src/seenMarks.js` does — a JSON string parsed to its array, a map
//! or store state to its values, anything malformed to no entries —
//! and maps each entry's fields by type: a non-string `postId` or a
//! non-number `seenAt` arrives as `None`. This module owns the mark
//! kind itself (which entries are valid, how two marks of one post
//! combine, what time a mark carries) and the merge the JavaScript
//! delegates to `mergeSeenMarks`: newest [`MAX_SUBSCRIPTION_SEEN_POSTS`]
//! kept, ties broken by post ID so devices retain the same set
//! regardless of merge order, result sorted by post ID. ID ordering
//! follows the JavaScript string `<`, which compares UTF-16 code
//! units. The retention cases in `tests/unit/sync-seen-videos.test.mjs`
//! are mirrored below.

use std::cmp::Ordering;
use std::collections::HashMap;

pub const MAX_SUBSCRIPTION_SEEN_POSTS: usize = 10000;

/// The field that identifies a marked post (`SEEN_POST_MARKS.idKey`).
pub const SEEN_POST_ID_KEY: &str = "postId";

/// One raw saved entry, fields already mapped by type by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct RawSeenPost {
    pub post_id: Option<String>,
    pub seen_at: Option<f64>,
}

/// A valid seen post mark.
#[derive(Debug, Clone, PartialEq)]
pub struct SeenPost {
    pub post_id: String,
    pub seen_at: f64,
}

/// `SEEN_POST_MARKS.parse`: keep entries with a non-empty string
/// `postId` and a finite, positive `seenAt`.
pub fn parse_seen_post_marks(entries: &[RawSeenPost]) -> Vec<SeenPost> {
    entries
        .iter()
        .filter_map(|entry| {
            let post_id = entry.post_id.as_ref().filter(|id| !id.is_empty())?;
            let seen_at = entry
                .seen_at
                .filter(|seen_at| seen_at.is_finite() && *seen_at > 0.0)?;
            Some(SeenPost {
                post_id: post_id.clone(),
                seen_at,
            })
        })
        .collect()
}

/// `SEEN_POST_MARKS.merge`: the later `seenAt` of the two marks.
pub fn merge_seen_post(previous: Option<&SeenPost>, entry: &SeenPost) -> SeenPost {
    SeenPost {
        post_id: entry.post_id.clone(),
        seen_at: previous
            .map_or(0.0, |previous| previous.seen_at)
            .max(entry.seen_at),
    }
}

/// `SEEN_POST_MARKS.latest`.
pub fn seen_post_latest(entry: &SeenPost) -> f64 {
    entry.seen_at
}

/// JavaScript string `<`: UTF-16 code unit order.
fn compare_ids(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `mergeSubscriptionSeenPosts`: both lists' valid marks merged by
/// post, the newest [`MAX_SUBSCRIPTION_SEEN_POSTS`] retained when the
/// list overflows, sorted by post ID.
pub fn merge_subscription_seen_posts(
    local: &[RawSeenPost],
    remote: &[RawSeenPost],
) -> Vec<SeenPost> {
    let mut by_id: HashMap<String, SeenPost> = HashMap::new();
    for entry in parse_seen_post_marks(local)
        .into_iter()
        .chain(parse_seen_post_marks(remote))
    {
        let merged = merge_seen_post(by_id.get(&entry.post_id), &entry);
        by_id.insert(entry.post_id.clone(), merged);
    }
    let mut kept: Vec<SeenPost> = by_id.into_values().collect();
    if kept.len() > MAX_SUBSCRIPTION_SEEN_POSTS {
        // Only a full list, which evicts the oldest marks, needs them
        // by age; ties break by ID so merge order cannot matter.
        kept.sort_by(|a, b| {
            seen_post_latest(b)
                .partial_cmp(&seen_post_latest(a))
                .unwrap_or(Ordering::Equal)
                .then_with(|| compare_ids(&a.post_id, &b.post_id))
        });
        kept.truncate(MAX_SUBSCRIPTION_SEEN_POSTS);
    }
    kept.sort_by(|a, b| compare_ids(&a.post_id, &b.post_id));
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(post_id: Option<&str>, seen_at: Option<f64>) -> RawSeenPost {
        RawSeenPost {
            post_id: post_id.map(str::to_string),
            seen_at,
        }
    }

    fn mark(post_id: &str, seen_at: f64) -> SeenPost {
        SeenPost {
            post_id: post_id.to_string(),
            seen_at,
        }
    }

    #[test]
    fn parse_keeps_only_valid_marks() {
        let entries = [
            raw(None, Some(1000.0)),
            raw(Some(""), Some(1000.0)),
            raw(Some("post"), None),
            raw(Some("post"), Some(0.0)),
            raw(Some("post"), Some(-5.0)),
            raw(Some("post"), Some(f64::NAN)),
            raw(Some("post"), Some(f64::INFINITY)),
            raw(Some("post"), Some(1000.0)),
        ];
        assert_eq!(parse_seen_post_marks(&entries), [mark("post", 1000.0)]);
    }

    #[test]
    fn merge_combines_to_the_latest_seen_at() {
        assert_eq!(
            merge_seen_post(None, &mark("post", 1000.0)),
            mark("post", 1000.0)
        );
        assert_eq!(
            merge_seen_post(Some(&mark("post", 2000.0)), &mark("post", 1000.0)),
            mark("post", 2000.0)
        );
        assert_eq!(seen_post_latest(&mark("post", 1000.0)), 1000.0);
    }

    #[test]
    fn malformed_data_is_ignored_and_result_sorted_by_id() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs: a malformed
        // local value (no entries) and malformed remote entries leave
        // the one valid mark.
        let remote = [
            raw(None, None),
            raw(None, None),
            raw(Some("post"), None),
            raw(Some("post"), Some(1000.0)),
        ];
        assert_eq!(
            merge_subscription_seen_posts(&[], &remote),
            [mark("post", 1000.0)]
        );
        let local = [
            raw(Some("second"), Some(2.0)),
            raw(Some("first"), Some(1.0)),
        ];
        let remote = [raw(Some("first"), Some(3.0))];
        assert_eq!(
            merge_subscription_seen_posts(&local, &remote),
            [mark("first", 3.0), mark("second", 2.0)]
        );
    }

    #[test]
    fn retains_the_newest_ten_thousand() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs.
        let marks: Vec<RawSeenPost> = (0..10002)
            .map(|index| raw(Some(&format!("post-{index}")), Some((index + 1) as f64)))
            .collect();
        let merged = merge_subscription_seen_posts(&marks, &[]);
        assert_eq!(merged.len(), MAX_SUBSCRIPTION_SEEN_POSTS);
        assert!(!merged
            .iter()
            .any(|entry| ["post-0", "post-1"].contains(&entry.post_id.as_str())));
    }

    #[test]
    fn timestamp_ties_retain_the_same_set_regardless_of_order() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs.
        let ties: Vec<RawSeenPost> = (0..10002)
            .map(|index| raw(Some(&format!("post-{index}")), Some(1000.0)))
            .collect();
        let reversed: Vec<RawSeenPost> = ties.iter().rev().cloned().collect();
        assert_eq!(
            merge_subscription_seen_posts(&ties, &[]),
            merge_subscription_seen_posts(&[], &reversed)
        );
    }
}
