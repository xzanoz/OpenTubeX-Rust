//! Home and Subscriptions screens (phase 6, batch B).
//!
//! Port of `src/renderer/views/Home/Home.vue` and
//! `src/renderer/views/Subscriptions/Subscriptions.vue` (videos tab,
//! via `components/SubscriptionsVideos.vue` +
//! `components/SubscriptionsTabUi/SubscriptionsTabUi.vue`), reduced
//! to what the shell can supply today: a flat `Vec<VideoItem>` plus a
//! [`FeedStatus`]. No fetching here; the shell owns storage/network.
//!
//! Source behavior kept:
//! - The feed itself is one flat list sorted newest first
//!   (`getSubscriptionVideosFeed`); grouping below is presentation
//!   only. The sort is redone here so an unsorted per-channel
//!   concatenation from the shell still renders newest first.
//! - Loading with no entries shows a placeholder; loading with
//!   entries keeps the list and adds a loading note (skeleton grid /
//!   `FtLoader` conditions in `SubscriptionsTabUi`, recommendations
//!   section in `Home.vue`).
//! - Errors render above the list, not instead of it
//!   (`SubscriptionChannelErrors`); with no entries the error is the
//!   whole body.
//! - Empty copy matches `static/locales/en-US.yaml`: Home "Nothing
//!   here yet", Subscriptions "Your subscribed channels currently do
//!   not have any videos."
//! - Duplicate video ids collapse to the first occurrence, like the
//!   collaboration dedupe in `getSubscriptionVideosFeed`.
//!
//! Cards are real hash-route anchors (see `video_card`), and a
//! Home channel-group heading links to that channel when its id
//! is known; day-group headings stay plain text.
//!
//! Not ported: Home section layout/customizer and shelves,
//! Subscriptions tabs (shorts/live/posts/new/feeds/platforms),
//! subscription groups, sort/filter controls, mark-all-seen, refresh
//! and pagination. Those need shell state this batch does not have.

use leptos::prelude::*;

use crate::components::video_card::{channel_href, VideoList};
use crate::i18n::tr;
use crate::model::VideoItem;

/// Load state of a feed, as supplied by the shell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FeedStatus {
    /// Fetch/refresh in flight. Entries, if any, stay visible.
    Loading,
    /// Settled; an empty list is the empty state.
    #[default]
    Ready,
    /// Settled with a failure message. Entries, if any, stay visible
    /// under the error, mirroring channel errors above the list.
    Error(String),
}

/// One labeled run of videos in a grouped feed.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedGroup {
    pub label: String,
    /// Channel page for channel groups; `None` for day groups and
    /// for channels without an id.
    pub href: Option<String>,
    pub videos: Vec<VideoItem>,
}

const DAY_MS: i64 = 86_400_000;

/// First occurrence wins for a repeated non-empty video id; entries
/// without an id are never treated as duplicates.
fn deduped(videos: Vec<VideoItem>) -> Vec<VideoItem> {
    let mut seen = std::collections::HashSet::new();
    videos
        .into_iter()
        .filter(|video| video.video_id.is_empty() || seen.insert(video.video_id.clone()))
        .collect()
}

/// Newest first by publish time, undated last, stable on ties so the
/// shell's order survives equal timestamps. The Vue feed sorts the
/// merged per-channel cache globally descending
/// (`updateVideoListAfterProcessing`); the shell may hand over that
/// same unsorted per-channel concatenation, so sorting cannot be
/// assumed here. Upcoming premieres sort by their scheduled time:
/// the announcement timestamp Vue sorts them by by default
/// (`subscriptionFeedPublished`) is not in `VideoItem` yet.
fn sorted_newest_first(mut videos: Vec<VideoItem>) -> Vec<VideoItem> {
    videos.sort_by_key(|video| std::cmp::Reverse(video.published_ms));
    videos
}

/// Whole days since the Unix epoch for `ms` shifted by the viewer's
/// UTC offset, so "today" follows local midnight, not UTC.
fn local_day(ms: i64, utc_offset_minutes: i32) -> i64 {
    (ms + i64::from(utc_offset_minutes) * 60_000).div_euclid(DAY_MS)
}

/// `YYYY-MM-DD` for a day count since the Unix epoch
/// (Howard Hinnant's civil-from-days algorithm).
fn date_label(day: i64) -> String {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// Groups a newest-first feed by local publish day: "Today",
/// "Yesterday", then the ISO date (future premieres keep their
/// date), with undated entries last under "Unknown date". Groups
/// come out newest day first; order inside a group is the feed's.
pub fn group_by_day(
    videos: Vec<VideoItem>,
    now_ms: i64,
    utc_offset_minutes: i32,
) -> Vec<FeedGroup> {
    let today = local_day(now_ms, utc_offset_minutes);
    let mut days: Vec<(Option<i64>, Vec<VideoItem>)> = Vec::new();
    for video in sorted_newest_first(deduped(videos)) {
        let day = video
            .published_ms
            .map(|ms| local_day(ms, utc_offset_minutes));
        match days.iter_mut().find(|(known, _)| *known == day) {
            Some((_, group)) => group.push(video),
            None => days.push((day, vec![video])),
        }
    }
    // Newest day first, undated last; stable for equal keys.
    days.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    days.into_iter()
        .map(|(day, videos)| FeedGroup {
            href: None,
            label: match day {
                Some(day) if day == today => tr("Search Filters.Time.Today", "Today"),
                Some(day) if day == today - 1 => tr("Global.Yesterday", "Yesterday"),
                Some(day) => date_label(day),
                None => tr("Global.Unknown date", "Unknown date"),
            },
            videos,
        })
        .collect()
}

/// Groups a feed by channel, keyed by author id when present (two
/// channels can share a name) and labeled with the author name.
/// The feed is sorted newest first first, so the channel with the
/// newest video leads and each channel's videos run newest first.
/// A label or channel link missing on a channel's first entry is
/// filled in from a later entry of the same channel.
pub fn group_by_channel(videos: Vec<VideoItem>) -> Vec<FeedGroup> {
    let mut channels: Vec<(String, FeedGroup)> = Vec::new();
    for video in sorted_newest_first(deduped(videos)) {
        let key = if video.author_id.is_empty() {
            video.author.clone()
        } else {
            video.author_id.clone()
        };
        match channels.iter_mut().find(|(known, _)| *known == key) {
            Some((_, group)) => {
                if group.href.is_none() {
                    group.href = channel_href(&video.author_id);
                }
                if group.label == tr("Stats.Unknown channel", "Unknown channel")
                    && !video.author.is_empty()
                {
                    group.label = video.author.clone();
                }
                group.videos.push(video);
            }
            None => channels.push((
                key,
                FeedGroup {
                    href: channel_href(&video.author_id),
                    label: if video.author.is_empty() {
                        tr("Stats.Unknown channel", "Unknown channel")
                    } else {
                        video.author.clone()
                    },
                    videos: vec![video],
                },
            )),
        }
    }
    channels.into_iter().map(|(_, group)| group).collect()
}

/// Shared loading/error/empty/list body for both screens. The
/// empty state shows whenever the feed is empty and settled,
/// including under an error banner (`showsEmptyState` in
/// `SubscriptionsTabUi` is independent of channel errors).
#[component]
fn FeedBody(
    groups: Vec<FeedGroup>,
    status: FeedStatus,
    empty_message: String,
    #[prop(default = String::new())] empty_description: String,
) -> impl IntoView {
    let has_videos = groups.iter().any(|group| !group.videos.is_empty());
    let banner = match &status {
        FeedStatus::Error(message) => {
            Some(view! { <p class="feed-error" role="alert">{message.clone()}</p> }.into_any())
        }
        FeedStatus::Loading if has_videos => Some(
            view! { <p class="feed-loading" role="status">{tr("Global.Loading", "Loading…")}</p> }
                .into_any(),
        ),
        _ => None,
    };
    let body = if has_videos {
        groups
            .into_iter()
            .map(|group| {
                let heading = match group.href {
                    Some(href) => view! { <a href=href>{group.label}</a> }.into_any(),
                    None => view! { {group.label} }.into_any(),
                };
                view! {
                    <section class="feed-group">
                        <h3>{heading}</h3>
                        <VideoList videos=group.videos/>
                    </section>
                }
            })
            .collect::<Vec<_>>()
            .into_any()
    } else {
        match status {
            FeedStatus::Loading => {
                view! { <p class="feed-loading" role="status">{tr("Global.Loading", "Loading…")}</p> }.into_any()
            }
            FeedStatus::Error(_) | FeedStatus::Ready => view! {
                <div class="feed-empty">
                    <p>{empty_message}</p>
                    {(!empty_description.is_empty())
                        .then(|| view! { <p>{empty_description}</p> })}
                </div>
            }
            .into_any(),
        }
    };
    view! {
        {banner}
        {body}
    }
}

/// Home: the shell's recommended/activity videos, grouped by
/// channel. Props default so the shell can mount `<Home/>` before
/// data wiring lands; it then shows the empty state.
#[component]
pub fn Home(
    #[prop(default = Vec::new())] videos: Vec<VideoItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let busy = status == FeedStatus::Loading;
    view! {
        <div class="home" aria-busy=busy>
            <h2>{tr("Channel.Home.Home", "Home")}</h2>
            <FeedBody
                groups=group_by_channel(videos)
                status=status
                empty_message=tr("Home Page.Nothing here yet", "Nothing here yet")
                empty_description=tr(
                    "Home Page.Empty description",
                    "Videos you start, playlists you use, downloads, and reminders will appear here.",
                )
            />
        </div>
    }
}

/// Subscriptions videos feed, grouped by local publish day.
/// `now_ms` and `utc_offset_minutes` come from the shell clock;
/// with the defaults (epoch, UTC) labels are plain dates.
/// `has_subscriptions` picks the empty copy like `emptyState` in
/// `SubscriptionsTabUi`: no subscriptions at all reads differently
/// from subscribed channels without videos. The shell does not pass
/// it yet, so it defaults to the subscribed wording.
#[component]
pub fn Subscriptions(
    #[prop(default = Vec::new())] videos: Vec<VideoItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = 0)] now_ms: i64,
    #[prop(default = 0)] utc_offset_minutes: i32,
    #[prop(default = true)] has_subscriptions: bool,
) -> impl IntoView {
    let busy = status == FeedStatus::Loading;
    let (empty_message, empty_description) = if has_subscriptions {
        (
            tr(
                "Subscriptions.Empty Channels",
                "Your subscribed channels currently do not have any videos.",
            ),
            String::new(),
        )
    } else {
        (
            tr("Subscriptions.No Subscriptions", "No subscriptions yet"),
            tr(
                "Subscriptions.No Subscriptions Description",
                "Import your subscriptions from another app or a backup, or search for a channel and subscribe to it.",
            ),
        )
    };
    view! {
        <div class="subscriptions" aria-busy=busy>
            <h2>{tr("Subscriptions.Subscriptions", "Subscriptions")}</h2>
            <FeedBody
                groups=group_by_day(videos, now_ms, utc_offset_minutes)
                status=status
                empty_message=empty_message
                empty_description=empty_description
            />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, author: &str, author_id: &str, published_ms: Option<i64>) -> VideoItem {
        VideoItem {
            video_id: id.to_owned(),
            author: author.to_owned(),
            author_id: author_id.to_owned(),
            published_ms,
            ..Default::default()
        }
    }

    // 2026-12-23T12:00:00Z.
    const NOW: i64 = 1_798_027_200_000;

    #[test]
    fn groups_by_day_newest_first_with_unknown_last() {
        let groups = group_by_day(
            vec![
                video("old", "A", "a", Some(NOW - 5 * DAY_MS)),
                video("today", "A", "a", Some(NOW - 3_600_000)),
                video("undated", "B", "b", None),
                video("yesterday", "B", "b", Some(NOW - DAY_MS)),
                video("today2", "B", "b", Some(NOW - 7_200_000)),
                video("premiere", "A", "a", Some(NOW + 2 * DAY_MS)),
            ],
            NOW,
            0,
        );
        let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "2026-12-25",
                "Today",
                "Yesterday",
                "2026-12-18",
                "Unknown date"
            ]
        );
        // Newest first inside the day.
        let today_ids: Vec<&str> = groups[1]
            .videos
            .iter()
            .map(|video| video.video_id.as_str())
            .collect();
        assert_eq!(today_ids, ["today", "today2"]);
    }

    #[test]
    fn day_boundary_follows_utc_offset() {
        // 2026-12-23T01:00:00Z is still 2026-12-22 at UTC-5.
        let early = NOW - 11 * 3_600_000;
        let groups = group_by_day(vec![video("v", "A", "a", Some(early))], NOW, -300);
        assert_eq!(groups[0].label, "Yesterday");
        let groups = group_by_day(vec![video("v", "A", "a", Some(early))], NOW, 0);
        assert_eq!(groups[0].label, "Today");
    }

    #[test]
    fn date_label_matches_known_dates() {
        assert_eq!(date_label(0), "1970-01-01");
        assert_eq!(date_label(local_day(NOW, 0)), "2026-12-23");
        // Leap day.
        assert_eq!(date_label(local_day(1_709_164_800_000, 0)), "2024-02-29");
    }

    #[test]
    fn groups_by_channel_in_feed_order_keyed_by_id() {
        let groups = group_by_channel(vec![
            video("1", "Same Name", "chan-a", None),
            video("2", "Other", "chan-b", None),
            video("3", "Same Name", "chan-c", None),
            video("4", "Same Name", "chan-a", None),
            video("5", "", "", None),
        ]);
        let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Same Name", "Other", "Same Name", "Unknown channel"]
        );
        assert_eq!(groups[0].videos.len(), 2);
        assert_eq!(groups[0].videos[1].video_id, "4");
        assert_eq!(groups[0].href.as_deref(), Some("#/channel/chan-a"));
        assert_eq!(groups[3].href, None);
    }

    #[test]
    fn duplicate_ids_collapse_but_id_less_entries_stay() {
        let groups = group_by_channel(vec![
            video("dup", "A", "a", None),
            video("dup", "A", "a", None),
            video("", "A", "a", None),
            video("", "A", "a", None),
        ]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].videos.len(), 3);
    }

    #[test]
    fn unsorted_feed_renders_newest_first_inside_groups() {
        // Per-channel concatenation, as the shell may supply it.
        let groups = group_by_day(
            vec![
                video("a-old", "A", "a", Some(NOW - 7_200_000)),
                video("a-new", "A", "a", Some(NOW - 3_600_000)),
                video("b-mid", "B", "b", Some(NOW - 5_400_000)),
                video("undated", "B", "b", None),
            ],
            NOW,
            0,
        );
        let today_ids: Vec<&str> = groups[0]
            .videos
            .iter()
            .map(|video| video.video_id.as_str())
            .collect();
        assert_eq!(today_ids, ["a-new", "b-mid", "a-old"]);
        assert_eq!(groups[1].label, "Unknown date");

        let groups = group_by_channel(vec![
            video("a-old", "A", "a", Some(NOW - 7_200_000)),
            video("b-new", "B", "b", Some(NOW - 3_600_000)),
            video("a-new", "A", "a", Some(NOW - 1_800_000)),
        ]);
        // Channel with the newest video leads; its videos sort too.
        assert_eq!(groups[0].label, "A");
        assert_eq!(groups[0].videos[0].video_id, "a-new");
        assert_eq!(groups[1].label, "B");
    }

    #[test]
    fn channel_label_and_link_fill_in_from_later_entries() {
        let groups = group_by_channel(vec![
            video("1", "", "chan-a", Some(NOW)),
            video("2", "Real Name", "chan-a", Some(NOW - DAY_MS)),
        ]);
        assert_eq!(groups[0].label, "Real Name");
        assert_eq!(groups[0].href.as_deref(), Some("#/channel/chan-a"));
    }

    #[test]
    fn empty_feed_groups_to_nothing() {
        assert!(group_by_day(Vec::new(), NOW, 0).is_empty());
        assert!(group_by_channel(Vec::new()).is_empty());
    }
}
