//! Subscription seen video marks, ported from
//! `src/subscriptionSeenVideos.js`.
//!
//! Caller boundary: the caller owns storage and JSON. It turns each
//! saved value into raw entries the way `entriesOf` in
//! `src/seenMarks.js` does — a JSON string parsed to its array, a map
//! or store state to its values, anything malformed to no entries —
//! and maps each entry's fields by type: a non-string `videoId`, a
//! non-number `seenAt` or `unseenAt`, or a non-boolean
//! `isMembersOnly` arrives as `None`. It also decides which videos
//! are watched in history (`isHistoryEntryWatched` in
//! `src/history.js`) and passes those IDs. This module owns the mark
//! kind itself (which entries are valid, how two marks of one video
//! combine, what time a mark carries, which marks watched history
//! prunes) and the merge the JavaScript delegates to
//! `mergeSeenMarks`: watched marks pruned before the cap, newest
//! [`MAX_SUBSCRIPTION_SEEN_VIDEOS`] kept, ties broken by video ID so
//! devices retain the same set regardless of merge order, result
//! sorted by video ID. ID ordering follows the JavaScript string
//! `<`, which compares UTF-16 code units. The retention and pruning
//! cases in `tests/unit/sync-seen-videos.test.mjs` are mirrored
//! below.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const MAX_SUBSCRIPTION_SEEN_VIDEOS: usize = 10000;

/// The field that identifies a marked video (`SEEN_VIDEO_MARKS.idKey`).
pub const SEEN_VIDEO_ID_KEY: &str = "videoId";

/// One raw saved entry, fields already mapped by type by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct RawSeenVideo {
    pub video_id: Option<String>,
    pub seen_at: Option<f64>,
    pub unseen_at: Option<f64>,
    pub is_members_only: Option<bool>,
}

/// A valid seen video mark. `unseen_at` is the time of the latest
/// reverse action, present only when there is one.
#[derive(Debug, Clone, PartialEq)]
pub struct SeenVideo {
    pub video_id: String,
    pub seen_at: f64,
    pub unseen_at: Option<f64>,
    pub is_members_only: bool,
}

/// `SEEN_VIDEO_MARKS.parse`: keep entries with a non-empty string
/// `videoId` and a finite, positive `seenAt`. The other fields pass
/// through for [`merge_seen_video`] to judge.
pub fn parse_seen_video_marks(entries: &[RawSeenVideo]) -> Vec<RawSeenVideo> {
    entries
        .iter()
        .filter(|entry| {
            entry
                .video_id
                .as_deref()
                .is_some_and(|video_id| !video_id.is_empty())
                && entry
                    .seen_at
                    .is_some_and(|seen_at| seen_at.is_finite() && seen_at > 0.0)
        })
        .cloned()
        .collect()
}

/// `SEEN_VIDEO_MARKS.merge`: combine a mark with the one already held
/// for its video. The entry must have passed
/// [`parse_seen_video_marks`]. The reverse action is retained so an
/// older synced seen mark cannot undo it, and a public mark stays
/// public even when a stale device saw the members-only upload.
pub fn merge_seen_video(previous: Option<&SeenVideo>, entry: &RawSeenVideo) -> SeenVideo {
    let unseen_at = previous
        .and_then(|previous| previous.unseen_at)
        .unwrap_or(0.0)
        .max(
            entry
                .unseen_at
                .filter(|unseen_at| unseen_at.is_finite() && *unseen_at > 0.0)
                .unwrap_or(0.0),
        );
    SeenVideo {
        video_id: entry.video_id.clone().unwrap_or_default(),
        seen_at: previous
            .map_or(0.0, |previous| previous.seen_at)
            .max(entry.seen_at.unwrap_or(0.0)),
        unseen_at: (unseen_at > 0.0).then_some(unseen_at),
        is_members_only: entry.is_members_only == Some(true)
            && previous.is_none_or(|previous| previous.is_members_only),
    }
}

/// `SEEN_VIDEO_MARKS.latest`: the later of the seen and reverse
/// actions.
pub fn seen_video_latest(entry: &SeenVideo) -> f64 {
    entry.seen_at.max(entry.unseen_at.unwrap_or(0.0))
}

/// `keepsSeenVideoMark` for one mark: watched videos leave the list,
/// but a reverse mark still needs to clear older watched history on
/// other devices, even after another seen action.
pub fn keeps_seen_video_mark(entry: &SeenVideo, history_watched: bool) -> bool {
    entry.unseen_at.is_some_and(|unseen_at| unseen_at > 0.0) || !history_watched
}

/// JavaScript string `<`: UTF-16 code unit order.
fn compare_ids(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `mergeSubscriptionSeenVideos`: both lists' valid marks merged by
/// video, watched marks pruned, the newest
/// [`MAX_SUBSCRIPTION_SEEN_VIDEOS`] retained when the list overflows,
/// sorted by video ID. `watched_video_ids` are the videos the caller
/// found watched in history.
pub fn merge_subscription_seen_videos(
    local: &[RawSeenVideo],
    remote: &[RawSeenVideo],
    watched_video_ids: &HashSet<String>,
) -> Vec<SeenVideo> {
    let mut by_id: HashMap<String, SeenVideo> = HashMap::new();
    for entry in parse_seen_video_marks(local)
        .into_iter()
        .chain(parse_seen_video_marks(remote))
    {
        let merged = merge_seen_video(
            entry
                .video_id
                .as_deref()
                .and_then(|video_id| by_id.get(video_id)),
            &entry,
        );
        by_id.insert(merged.video_id.clone(), merged);
    }
    // Evict oldest marks only after removing watched videos.
    let mut kept: Vec<SeenVideo> = by_id
        .into_values()
        .filter(|entry| keeps_seen_video_mark(entry, watched_video_ids.contains(&entry.video_id)))
        .collect();
    if kept.len() > MAX_SUBSCRIPTION_SEEN_VIDEOS {
        // Only a full list, which evicts the oldest marks, needs them
        // by age; ties break by ID so merge order cannot matter.
        kept.sort_by(|a, b| {
            seen_video_latest(b)
                .partial_cmp(&seen_video_latest(a))
                .unwrap_or(Ordering::Equal)
                .then_with(|| compare_ids(&a.video_id, &b.video_id))
        });
        kept.truncate(MAX_SUBSCRIPTION_SEEN_VIDEOS);
    }
    kept.sort_by(|a, b| compare_ids(&a.video_id, &b.video_id));
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(video_id: Option<&str>, seen_at: Option<f64>) -> RawSeenVideo {
        RawSeenVideo {
            video_id: video_id.map(str::to_string),
            seen_at,
            unseen_at: None,
            is_members_only: None,
        }
    }

    fn mark(video_id: &str, seen_at: f64) -> SeenVideo {
        SeenVideo {
            video_id: video_id.to_string(),
            seen_at,
            unseen_at: None,
            is_members_only: false,
        }
    }

    fn watched(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn parse_keeps_only_valid_marks() {
        let entries = [
            raw(None, Some(1000.0)),
            raw(Some(""), Some(1000.0)),
            raw(Some("video"), None),
            raw(Some("video"), Some(0.0)),
            raw(Some("video"), Some(-5.0)),
            raw(Some("video"), Some(f64::NAN)),
            raw(Some("video"), Some(f64::INFINITY)),
            raw(Some("video"), Some(1000.0)),
        ];
        assert_eq!(
            parse_seen_video_marks(&entries),
            [raw(Some("video"), Some(1000.0))]
        );
    }

    #[test]
    fn members_only_marks_become_public_and_stay_public() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs.
        let mut members_only = raw(Some("video"), Some(1000.0));
        members_only.is_members_only = Some(true);
        let public = raw(Some("video"), Some(2000.0));
        assert_eq!(
            merge_subscription_seen_videos(&[public], &[members_only.clone()], &watched(&[])),
            [mark("video", 2000.0)]
        );
        // A later mark from a stale members-only feed cannot make a
        // seen public video new again, in either merge order.
        let mut public_mark = raw(Some("video"), Some(1000.0));
        public_mark.is_members_only = Some(false);
        let mut stale = raw(Some("video"), Some(2000.0));
        stale.is_members_only = Some(true);
        for (local, remote) in [
            (vec![public_mark.clone()], vec![stale.clone()]),
            (vec![stale], vec![public_mark]),
        ] {
            assert_eq!(
                merge_subscription_seen_videos(&local, &remote, &watched(&[])),
                [mark("video", 2000.0)]
            );
        }
        // With no public mark held, a members-only mark stays one.
        let merged = merge_subscription_seen_videos(&[], &[members_only], &watched(&[]));
        assert!(merged[0].is_members_only);
    }

    #[test]
    fn malformed_records_cannot_replace_valid_marks() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs: a malformed
        // local value (no entries) and malformed remote entries leave
        // the one valid mark.
        let remote = [
            raw(None, None),
            raw(None, None),
            raw(Some("video"), None),
            raw(Some("video"), Some(1000.0)),
        ];
        assert_eq!(
            merge_subscription_seen_videos(&[], &remote, &watched(&[])),
            [mark("video", 1000.0)]
        );
    }

    #[test]
    fn reverse_marks_survive_watched_history() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs.
        let mut unseen = raw(Some("video"), Some(2000.0));
        unseen.unseen_at = Some(2000.0);
        let later_seen = raw(Some("video"), Some(3000.0));
        let expected = SeenVideo {
            unseen_at: Some(2000.0),
            ..mark("video", 3000.0)
        };
        for (local, remote) in [
            (vec![unseen.clone()], vec![later_seen.clone()]),
            (vec![later_seen], vec![unseen]),
        ] {
            assert_eq!(
                merge_subscription_seen_videos(&local, &remote, &watched(&["video"])),
                [expected.clone()]
            );
        }
        assert_eq!(seen_video_latest(&expected), 3000.0);
        // An invalid reverse time does not keep a watched mark.
        let mut invalid_unseen = raw(Some("video"), Some(2000.0));
        invalid_unseen.unseen_at = None;
        assert_eq!(
            merge_subscription_seen_videos(&[], &[invalid_unseen], &watched(&["video"])),
            []
        );
    }

    #[test]
    fn watched_marks_are_removed_before_the_cap() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs: 10,000 watched
        // marks and a legacy watched one leave before eviction, so the
        // older retained marks (partial, live, upcoming history is
        // not watched, as the caller judged) all stay.
        let mut local: Vec<RawSeenVideo> = (0..10000)
            .map(|index| raw(Some(&format!("watched-{index}")), Some(2000.0)))
            .collect();
        local.push(raw(Some("legacyWatched"), Some(3000.0)));
        let retained: Vec<RawSeenVideo> = ["unwatched", "partial", "live", "upcoming"]
            .iter()
            .map(|video_id| raw(Some(video_id), Some(1000.0)))
            .collect();
        let mut watched_ids: HashSet<String> =
            (0..10000).map(|index| format!("watched-{index}")).collect();
        watched_ids.insert("legacyWatched".to_string());
        let merged = merge_subscription_seen_videos(&local, &retained, &watched_ids);
        let ids: Vec<&str> = merged.iter().map(|entry| entry.video_id.as_str()).collect();
        assert_eq!(ids, ["live", "partial", "unwatched", "upcoming"]);
    }

    #[test]
    fn retains_the_newest_ten_thousand_with_deterministic_ties() {
        // Mirrors tests/unit/sync-seen-videos.test.mjs.
        let marks: Vec<RawSeenVideo> = (0..10002)
            .map(|index| {
                raw(
                    Some(&format!("video-{index:05}")),
                    Some((index.max(1)) as f64),
                )
            })
            .collect();
        let merged = merge_subscription_seen_videos(&marks[..5000], &marks[5000..], &watched(&[]));
        assert_eq!(merged.len(), MAX_SUBSCRIPTION_SEEN_VIDEOS);
        assert_eq!(merged[0].video_id, "video-00002");
        assert_eq!(merged[merged.len() - 1].video_id, "video-10001");

        let tied: Vec<RawSeenVideo> = (0..10002)
            .map(|index| raw(Some(&format!("video-{index:05}")), Some(1000.0)))
            .collect();
        let reversed: Vec<RawSeenVideo> = tied.iter().rev().cloned().collect();
        assert_eq!(
            merge_subscription_seen_videos(&tied, &[], &watched(&[])),
            merge_subscription_seen_videos(&[], &reversed, &watched(&[]))
        );
        assert_eq!(
            merge_subscription_seen_videos(&tied, &[], &watched(&[])).len(),
            MAX_SUBSCRIPTION_SEEN_VIDEOS
        );
        assert_eq!(SEEN_VIDEO_ID_KEY, "videoId");
    }
}
