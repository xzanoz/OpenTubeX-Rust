//! Startup feed history selection, ported from
//! `src/renderer/startup/startupHistory.js`
//! (`getStartupFeedHistoryVideoIds`). No JavaScript parity test
//! exists for this module, so the tests below cover the branches of
//! the source directly.
//!
//! Caller boundary: the caller owns the store. It passes the cached
//! subscription feed's channels in `Object.values` order (a channel
//! whose `videos` is not an array is `None`, as the source skips it)
//! and the ids already in `getSubscriptionSeenVideos.byId`, then
//! reads the returned ids' history through the videoId index, so
//! watched indicators and New-feed filtering are accurate before the
//! full history loads. A video's `published` is `Some` only when it
//! is a JavaScript number; ordering of equal timestamps keeps scan
//! order, as the source's stable sort does.

/// How many of each channel's cached videos count as recent.
pub const RECENT_PER_CHANNEL: usize = 3;

/// How many of the newest cached feed videos are included.
pub const RECENT_LIMIT: usize = 40;

/// One cached feed video, as far as the selection reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct StartupVideo {
    /// `videoId`; `None` or empty is skipped, as a falsy id is.
    pub video_id: Option<String>,
    /// `isNewInSubscriptionFeed === true`.
    pub is_new_in_subscription_feed: bool,
    /// `published`, when it is a number.
    pub published: Option<f64>,
}

/// The videos whose history the first frame of the Subscriptions
/// page needs: candidate new videos (new in the feed and not yet
/// seen) in scan order, then the newest cached feed videos, newest
/// first, up to [`RECENT_LIMIT`]. Ids appear once, at their first
/// position, as the source's `Set` keeps them.
pub fn startup_feed_history_video_ids(
    channels: &[Option<&[StartupVideo]>],
    seen_video_ids: &[&str],
) -> Vec<String> {
    let mut candidate_ids: Vec<String> = Vec::new();
    let mut recent: Vec<(f64, &str)> = Vec::new();
    for channel in channels {
        let Some(videos) = channel else {
            continue;
        };
        for (index, video) in videos.iter().enumerate() {
            let Some(id) = video.video_id.as_deref().filter(|id| !id.is_empty()) else {
                continue;
            };
            if video.is_new_in_subscription_feed && !seen_video_ids.contains(&id) {
                push_unique(&mut candidate_ids, id);
            }
            if index < RECENT_PER_CHANNEL {
                if let Some(published) = video.published {
                    recent.push((published, id));
                }
            }
        }
    }
    if !recent.is_empty() {
        // Newest first; a NaN timestamp compares equal to everything,
        // as it does in the source's subtraction comparator.
        recent.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, id) in recent.iter().take(RECENT_LIMIT) {
            push_unique(&mut candidate_ids, id);
        }
    }
    candidate_ids
}

fn push_unique(ids: &mut Vec<String>, id: &str) {
    if !ids.iter().any(|existing| existing == id) {
        ids.push(id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: Option<&str>, is_new: bool, published: Option<f64>) -> StartupVideo {
        StartupVideo {
            video_id: id.map(str::to_string),
            is_new_in_subscription_feed: is_new,
            published,
        }
    }

    #[test]
    fn new_unseen_videos_come_first_in_scan_order() {
        let first = [
            video(Some("old"), false, Some(100.0)),
            video(Some("new-a"), true, Some(300.0)),
        ];
        let second = [video(Some("new-b"), true, Some(200.0))];
        let ids = startup_feed_history_video_ids(&[Some(&first), Some(&second)], &[]);
        // Candidates first, then recent newest-first without repeats.
        assert_eq!(ids, ["new-a", "new-b", "old"]);
    }

    #[test]
    fn seen_new_videos_are_not_candidates_but_stay_recent() {
        let channel = [
            video(Some("seen"), true, Some(300.0)),
            video(Some("fresh"), true, Some(200.0)),
        ];
        let ids = startup_feed_history_video_ids(&[Some(&channel)], &["seen"]);
        assert_eq!(ids, ["fresh", "seen"]);
    }

    #[test]
    fn channels_without_a_video_list_and_idless_videos_are_skipped() {
        let channel = [
            video(None, true, Some(300.0)),
            video(Some(""), true, Some(200.0)),
            video(Some("kept"), false, Some(100.0)),
        ];
        let ids = startup_feed_history_video_ids(&[None, Some(&channel)], &[]);
        assert_eq!(ids, ["kept"]);
        assert!(startup_feed_history_video_ids(&[], &[]).is_empty());
        assert!(startup_feed_history_video_ids(&[None], &[]).is_empty());
    }

    #[test]
    fn only_the_first_three_per_channel_count_as_recent() {
        let channel = [
            video(Some("a"), false, Some(10.0)),
            video(Some("b"), false, Some(20.0)),
            video(Some("c"), false, Some(30.0)),
            // Newest of all, but past the per-channel window and not
            // a new candidate, so it is left out.
            video(Some("d"), false, Some(999.0)),
            // A new candidate past the window is still included.
            video(Some("e"), true, Some(999.0)),
        ];
        let ids = startup_feed_history_video_ids(&[Some(&channel)], &[]);
        assert_eq!(ids, ["e", "c", "b", "a"]);
    }

    #[test]
    fn videos_without_a_numeric_published_are_not_recent() {
        let channel = [
            video(Some("undated"), false, None),
            video(Some("dated"), false, Some(10.0)),
        ];
        let ids = startup_feed_history_video_ids(&[Some(&channel)], &[]);
        assert_eq!(ids, ["dated"]);
    }

    #[test]
    fn recent_videos_are_capped_at_the_limit() {
        let channels: Vec<Vec<StartupVideo>> = (0..20)
            .map(|channel| {
                (0..3)
                    .map(|index| {
                        let n = channel * 3 + index;
                        video(Some(&format!("v{n}")), false, Some(n as f64))
                    })
                    .collect()
            })
            .collect();
        let refs: Vec<Option<&[StartupVideo]>> =
            channels.iter().map(|c| Some(c.as_slice())).collect();
        let ids = startup_feed_history_video_ids(&refs, &[]);
        assert_eq!(ids.len(), RECENT_LIMIT);
        assert_eq!(ids[0], "v59");
        assert_eq!(ids[RECENT_LIMIT - 1], "v20");
    }
}
