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
//! Home also renders the local recommendations section when the
//! shell passes [`HomeRecommendations`], following the state order
//! in `Home.vue`: disabled intro, need-history note, loader, then
//! unavailable/empty notes, else the ranked cards in rank order
//! (never re-sorted by date). Ranking, candidate fetching, options
//! and feedback stay with the shell/core; this screen only shows
//! the result and forwards enable/hide/refresh clicks.
//!
//! Subscription RSS reaches both screens as raw per-channel XML
//! (`rss_feeds`: channel id + document, the `useRssFeeds` source);
//! it is parsed here with core `feed_rss`, merged under the rows
//! the shell already supplied (richer API rows win a duplicate id,
//! as in the feed dedupe), and a channel whose document fails to
//! parse adds a channel error above the list instead of failing
//! the feed, like `SubscriptionChannelErrors`.
//!
//! Subscriptions paginates like `SubscriptionsTabUi`: the first
//! [`SUBSCRIPTIONS_PAGE_SIZE`] videos render, "Load More Videos"
//! reveals the next page, so a large cached feed does not mount
//! every card at once. The limit is screen-local; Vue also keeps
//! it in session storage, which the shell does not supply yet.
//!
//! Not ported: Home section layout/customizer and shelves,
//! Subscriptions tabs (shorts/live/posts/new/feeds/platforms),
//! subscription groups, sort/filter controls, mark-all-seen and
//! refresh. Those need shell state this batch does not have.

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

/// The Home recommendations section as the shell supplies it.
/// `enabled` mirrors `enableHomeRecommendations` (off by default in
/// `settingsDefaults.js`); `have_history` mirrors
/// `recommendationsHaveHistory`. Passing `None` to [`Home`] hides
/// the section entirely, like a section switched off in the layout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HomeRecommendations {
    /// Ranked cards, best first; shown in this order.
    pub videos: Vec<VideoItem>,
    pub status: FeedStatus,
    pub enabled: bool,
    pub have_history: bool,
}

/// Which body the recommendations section shows, in the `Home.vue`
/// branch order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecommendationState {
    /// Feature off: the introduction with enable/hide actions.
    Disabled,
    /// On, but nothing to learn from yet.
    NeedHistory,
    /// First page in flight with no cards yet.
    Loading,
    /// Settled empty with an error: unavailable, with retry.
    Unavailable,
    /// Settled empty without an error.
    Empty,
    /// Cards to show (a refresh may still be in flight).
    Ready,
}

pub fn recommendation_state(recommendations: &HomeRecommendations) -> RecommendationState {
    if !recommendations.enabled {
        RecommendationState::Disabled
    } else if !opentubex_core::home_recommendations::recommendations_shown(
        recommendations.enabled,
        recommendations.have_history,
    ) {
        RecommendationState::NeedHistory
    } else if recommendations.videos.is_empty() {
        match recommendations.status {
            FeedStatus::Loading => RecommendationState::Loading,
            FeedStatus::Error(_) => RecommendationState::Unavailable,
            FeedStatus::Ready => RecommendationState::Empty,
        }
    } else {
        RecommendationState::Ready
    }
}

/// Ranked cards with duplicate ids collapsed to the first (best
/// ranked) occurrence; rank order is kept, unlike the date-sorted
/// subscription feed.
pub fn ranked_recommendations(videos: Vec<VideoItem>) -> Vec<VideoItem> {
    deduped(videos)
}

/// The Home/YouTube Home recommendation filters the shell
/// supplies: `recommendationMinimumViews` with the
/// hide-subscribed exemption, and the members-only channels
/// (`showMembersOnly` subscriptions, only when playback can
/// authenticate; core `members_only_channels` builds both lists).
/// Defaults hide nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecommendationFilter {
    pub minimum_views: f64,
    pub hide_subscribed: bool,
    pub subscribed_ids: Vec<String>,
    pub subscribed_names: Vec<String>,
    pub members_only_ids: Vec<String>,
    pub members_only_names: Vec<String>,
}

/// Recommendation cards left after the minimum-views /
/// hide-subscribed rule and the members-only rule, rank order
/// kept. Filtered before dedupe and paging so later candidates
/// backfill the slots hidden ones would have taken. `VideoItem`
/// carries no collaborator ids yet, so matching is by author id,
/// or by author name for tiles without one.
pub fn visible_recommendations(
    videos: Vec<VideoItem>,
    filter: &RecommendationFilter,
) -> Vec<VideoItem> {
    let videos = opentubex_core::minimum_views::without_hidden_recommendations(
        videos,
        filter.hide_subscribed,
        filter.minimum_views,
        &filter.subscribed_ids,
        &filter.subscribed_names,
        |video| opentubex_core::minimum_views::RecommendationFacts {
            live_now: video.is_live,
            is_upcoming: video.is_upcoming,
            view_count: video.view_count.map(|count| count as f64),
            author_id: (!video.author_id.trim().is_empty()).then_some(video.author_id.trim()),
            author: (!video.author.trim().is_empty()).then_some(video.author.trim()),
            collaborator_ids: &[],
        },
    );
    videos
        .into_iter()
        .filter(|video| {
            !opentubex_core::members_only_visibility::is_hidden_members_only_home(
                video.is_members_only,
                (!video.author_id.trim().is_empty()).then_some(video.author_id.trim()),
                (!video.author.trim().is_empty()).then_some(video.author.trim()),
                &[],
                &filter.members_only_ids,
                &filter.members_only_names,
            )
        })
        .collect()
}

/// The playlist editor's "also remove videos watched elsewhere"
/// toggle: shown only while remove-watched is on, mirroring
/// `PlaylistInfo.vue`. The shell persists the change as the
/// playlist's `removeWatchedVideosElsewhere` field (core
/// `playlist_preferences_sync` group `watchedElsewhere`).
#[component]
pub fn RemoveWatchedElsewhereToggle(
    remove_watched: bool,
    checked: bool,
    on_change: Callback<bool>,
) -> impl IntoView {
    remove_watched.then(|| {
        view! {
            <label class="remove-watched-elsewhere">
                <input
                    type="checkbox"
                    prop:checked=checked
                    on:change=move |event| on_change.run(event_target_checked(&event))
                />
                {tr(
                    "User Playlists.Also remove videos watched elsewhere",
                    "Also remove videos watched elsewhere",
                )}
            </label>
        }
    })
}

/// Recommendation cards mounted per page; the section is a shelf
/// over the feed, not a second copy of it (Vue mounts these in
/// batches, `RECOMMENDATION_MOUNT_BATCH` in Home.vue).
pub const RECOMMENDATIONS_PAGE_SIZE: usize = 24;

/// The first `limit` ranked cards plus whether more wait behind
/// Load More.
pub fn recommendation_page(videos: &[VideoItem], limit: usize) -> (&[VideoItem], bool) {
    let shown = limit.min(videos.len());
    (&videos[..shown], videos.len() > shown)
}

/// Bidi and invisible format characters that can disguise the
/// text around them wherever untrusted text is shown, as
/// `is_hidden_format` in `external`.
fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// Untrusted display text, bounded: control and bidi-override
/// characters drop (a U+202E in a channel name or error line can
/// disguise the text around it; a newline in a one-line label
/// would forge extra lines), and the length caps at `max` chars
/// so one hostile document cannot mount a huge text node. RSS
/// author/title text alone can reach the core parser's 16 KiB
/// text cap. `keep_newlines` is for the multi-line error
/// banner, whose lines are already capped and deduped upstream.
fn clean_display_text(value: &str, max: usize, keep_newlines: bool) -> String {
    value
        .chars()
        .filter(|c| (!c.is_control() || (keep_newlines && *c == '\n')) && !is_hidden_format(*c))
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Merges raw per-channel subscription RSS documents into a feed.
/// Returns the combined rows (supplied rows first, so they win the
/// grouping dedupe over an RSS copy of the same video) and one
/// error line per channel whose document did not parse.
pub fn merge_rss_feeds(
    mut videos: Vec<VideoItem>,
    rss_feeds: &[(String, String)],
) -> (Vec<VideoItem>, Vec<String>) {
    let mut errors = Vec::new();
    // Membership by set, not a scan of `errors`: a subscription
    // list with thousands of dead channels would otherwise make
    // the dedupe quadratic in the channel count.
    let mut seen_errors = std::collections::HashSet::new();
    for (channel_id, xml) in rss_feeds {
        match opentubex_core::feed_rss::parse_subscription_rss(xml, channel_id) {
            Ok(feed) => videos.extend(feed.videos.into_iter().map(|video| VideoItem {
                video_id: video.video_id,
                title: video.title,
                author: video.author,
                author_id: video.author_id,
                // RSS carries no duration (`lengthSeconds: '0:00'`)
                // and no thumbnail; the card synthesizes ytimg.
                length_seconds: 0,
                view_count: video.view_count,
                published_ms: Some(video.published_ms),
                is_short: video.is_short,
                ..Default::default()
            })),
            Err(error) => {
                // The channel id is shell-supplied text going into
                // a line-based banner: cleaned and capped like
                // other display ids, so a newline cannot forge
                // extra error lines past the banner cap. The same
                // dead channel listed twice reports once.
                let label = clean_display_text(channel_id.trim(), 64, false);
                let line = format!("{label}: {}", error.message());
                if seen_errors.insert(line.clone()) {
                    errors.push(line);
                }
            }
        }
    }
    (videos, errors)
}

/// Folds RSS channel errors into the feed status: they banner
/// above whatever rows exist once settled, and append to an
/// existing failure. While loading they wait for the settled
/// render the shell makes next.
fn status_with_rss_errors(status: FeedStatus, mut errors: Vec<String>) -> FeedStatus {
    if errors.is_empty() || status == FeedStatus::Loading {
        return status;
    }
    // Cap the banner like the shell's per-channel error lines,
    // so hundreds of dead subscriptions do not bury the feed.
    if errors.len() > 5 {
        let rest = errors.len() - 5;
        errors.truncate(5);
        errors.push(format!("\u{2026}and {rest} more channel errors"));
    }
    let joined = errors.join("\n");
    match status {
        FeedStatus::Error(message) => FeedStatus::Error(format!("{message}\n{joined}")),
        _ => FeedStatus::Error(joined),
    }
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

/// First occurrence wins for a repeated video id; entries
/// without an id are never treated as duplicates. Ids compare
/// trimmed, matching `watch_href`: a whitespace-only id is no
/// id, and `" v1"` is the same video as `"v1"`, not a second
/// card for it.
fn deduped(videos: Vec<VideoItem>) -> Vec<VideoItem> {
    let mut seen = std::collections::HashSet::new();
    videos
        .into_iter()
        .filter(|video| {
            let id = video.video_id.trim();
            id.is_empty() || seen.insert(id.to_owned())
        })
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
    // Saturating: a stored/imported timestamp near the i64
    // extremes must not overflow (panic in debug, wrap to the
    // opposite era in release) on the offset shift.
    ms.saturating_add(i64::from(utc_offset_minutes) * 60_000)
        .div_euclid(DAY_MS)
}

/// `YYYY-MM-DD` for a day count since the Unix epoch
/// (Howard Hinnant's civil-from-days algorithm).
fn date_label(day: i64) -> String {
    let z = day.saturating_add(719_468);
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
    let yesterday = today.saturating_sub(1);
    let mut days: Vec<(Option<i64>, Vec<VideoItem>)> = Vec::new();
    // Index by day: a long cached feed spans many days, and a
    // linear scan per video is quadratic in the feed size.
    let mut index: std::collections::HashMap<Option<i64>, usize> = std::collections::HashMap::new();
    for video in sorted_newest_first(deduped(videos)) {
        let day = video
            .published_ms
            .map(|ms| local_day(ms, utc_offset_minutes));
        match index.get(&day) {
            Some(&slot) => days[slot].1.push(video),
            None => {
                index.insert(day, days.len());
                days.push((day, vec![video]));
            }
        }
    }
    // Newest day first, undated last; stable for equal keys.
    days.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    days.into_iter()
        .map(|(day, videos)| FeedGroup {
            href: None,
            label: match day {
                Some(day) if day == today => tr("Search Filters.Time.Today", "Today"),
                Some(day) if day == yesterday && day != today => {
                    tr("Global.Yesterday", "Yesterday")
                }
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
    // (label still the placeholder, group) in first-seen order,
    // indexed by (keyed-by-id, key): an id-less channel named
    // like another channel's ID is a different channel, and a
    // channel really named "Unknown channel" keeps its name
    // instead of being overwritten by a later row's author.
    // The index keeps grouping linear in the feed size.
    let mut channels: Vec<(bool, FeedGroup)> = Vec::new();
    let mut index: std::collections::HashMap<(bool, String), usize> =
        std::collections::HashMap::new();
    for video in sorted_newest_first(deduped(videos)) {
        // Trimmed keys, matching `channel_href`: a whitespace-only
        // author id is no id (it must not split one unknown
        // channel into a group per spelling), and a
        // whitespace-only author is the placeholder, not a name.
        // An id past the external screens' 512-char id cap, or
        // carrying control/bidi characters, is no id either:
        // dropped whole rather than truncated into a different
        // channel's id, so no giant id reaches the group key or
        // the heading href. The label is cleaned and capped
        // like other display names, and the id-less key uses
        // that same bounded form.
        let author_id = video.author_id.trim();
        let author_id = if author_id.chars().take(513).count() > 512
            || author_id
                .chars()
                .any(|c| c.is_control() || is_hidden_format(c))
        {
            ""
        } else {
            author_id
        };
        let author = clean_display_text(video.author.trim(), 512, false);
        let key = if author_id.is_empty() {
            (false, author.clone())
        } else {
            (true, author_id.to_owned())
        };
        match index.get(&key) {
            Some(&slot) => {
                let (placeholder, group) = &mut channels[slot];
                if group.href.is_none() {
                    group.href = channel_href(author_id);
                }
                if *placeholder && !author.is_empty() {
                    group.label = author;
                    *placeholder = false;
                }
                group.videos.push(video);
            }
            None => {
                index.insert(key, channels.len());
                channels.push((
                    author.is_empty(),
                    FeedGroup {
                        href: channel_href(author_id),
                        label: if author.is_empty() {
                            tr("Stats.Unknown channel", "Unknown channel")
                        } else {
                            author
                        },
                        videos: vec![video],
                    },
                ));
            }
        }
    }
    channels.into_iter().map(|(_, group)| group).collect()
}

/// Videos per Subscriptions page (`initialDataLimit` in
/// `SubscriptionsTabUi.vue`); each "Load More Videos" click adds
/// another page.
pub const SUBSCRIPTIONS_PAGE_SIZE: usize = 100;

/// The first `limit` videos of a grouped feed, group order and
/// labels kept and groups emptied by the cut dropped, plus whether
/// any video stays hidden behind the limit. Vue slices the flat
/// list before rendering (`activeVideoList`); slicing the groups
/// here keeps the day headings of the videos that do render.
pub fn paginate_groups(groups: &[FeedGroup], limit: usize) -> (Vec<FeedGroup>, bool) {
    let total: usize = groups.iter().map(|group| group.videos.len()).sum();
    let mut remaining = limit;
    let mut page = Vec::new();
    for group in groups {
        if remaining == 0 {
            break;
        }
        let take = remaining.min(group.videos.len());
        if take == 0 {
            continue;
        }
        page.push(FeedGroup {
            label: group.label.clone(),
            href: group.href.clone(),
            videos: group.videos[..take].to_vec(),
        });
        remaining -= take;
    }
    (page, total > limit)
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
    #[prop(default = None)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let has_videos = groups.iter().any(|group| !group.videos.is_empty());
    let banner = match &status {
        // The shell's message is display text like any other:
        // cleaned and capped here, the last point before it
        // mounts, so a huge or bidi-laden failure string cannot
        // bury the feed under the banner. Its lines survive.
        FeedStatus::Error(message) => Some(
            view! {
                <div class="feed-error" role="alert">
                    <p>{clean_display_text(message, 2048, true)}</p>
                    {on_retry.map(|on_retry| view! {
                        <button type="button" on:click=move |_| on_retry.run(())>
                            {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                        </button>
                    })}
                </div>
            }
            .into_any(),
        ),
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

/// The recommendations section body, per [`RecommendationState`].
/// Action buttons render only when the shell wires the callback,
/// so a button never sits dead.
#[component]
fn RecommendationSection(
    recommendations: HomeRecommendations,
    #[prop(default = None)] on_enable: Option<Callback<()>>,
    #[prop(default = None)] on_hide: Option<Callback<()>>,
    #[prop(default = None)] on_refresh: Option<Callback<()>>,
) -> impl IntoView {
    let state = recommendation_state(&recommendations);
    let loading = recommendations.status == FeedStatus::Loading;
    let ranked = ranked_recommendations(recommendations.videos.clone());
    let (rec_limit, set_rec_limit) = signal(RECOMMENDATIONS_PAGE_SIZE);
    let refresh = (recommendations.enabled && recommendations.have_history)
        .then_some(on_refresh)
        .flatten()
        .map(|on_refresh| {
            view! {
                <button disabled=loading on:click=move |_| on_refresh.run(())>
                    {tr("KeyboardShortcutPrompt.Refresh", "Refresh")}
                </button>
            }
        });
    let body = match state {
        RecommendationState::Disabled => view! {
            <div class="recommendation-introduction">
                <p>{tr(
                    "Home Page.Recommendations description",
                    "Rank videos on your device using your watch history. Channel IDs and topic searches are sent to your selected backend to find videos.",
                )}</p>
                <p>{tr(
                    "Home Page.Related discovery privacy",
                    "Video IDs are also sent to find related videos.",
                )}</p>
                {on_enable.map(|on_enable| view! {
                    <button on:click=move |_| on_enable.run(())>
                        {tr("Home Page.Enable recommendations", "Enable recommendations")}
                    </button>
                })}
                {on_hide.map(|on_hide| view! {
                    <button on:click=move |_| on_hide.run(())>
                        {tr(
                            "Home Page.Keep disabled and hide this section",
                            "Keep disabled and hide this section",
                        )}
                    </button>
                })}
            </div>
        }
        .into_any(),
        RecommendationState::NeedHistory => view! {
            <p role="status">{tr(
                "Home Page.Recommendations need history",
                "Watch some videos with history enabled to get recommendations.",
            )}</p>
        }
        .into_any(),
        RecommendationState::Loading => view! {
            <p class="feed-loading" role="status">{tr("Global.Loading", "Loading…")}</p>
        }
        .into_any(),
        RecommendationState::Unavailable => view! {
            <div>
                <p role="status">{tr(
                    "Home Page.Recommendations unavailable",
                    "Could not load recommendations. Try again later.",
                )}</p>
                {on_refresh.map(|on_refresh| view! {
                    <button disabled=loading on:click=move |_| on_refresh.run(())>
                        {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                    </button>
                })}
            </div>
        }
        .into_any(),
        RecommendationState::Empty => view! {
            <p role="status">{tr(
                "Home Page.No recommendations",
                "No recommendations found. Try refreshing after watching more videos.",
            )}</p>
        }
        .into_any(),
        RecommendationState::Ready => view! {
            <div>
                {(loading).then(|| view! {
                    <p class="feed-loading" role="status">
                        {tr("Global.Loading", "Loading…")}
                    </p>
                })}
                // Cards stay up when a refresh fails, but not
                // silently: without this the stale ranking reads
                // as a successful refresh, unlike the feed body,
                // which banners its error above the list.
                {(matches!(recommendations.status, FeedStatus::Error(_))).then(|| view! {
                    <p role="alert">{tr(
                        "Home Page.Recommendations unavailable",
                        "Could not load recommendations. Try again later.",
                    )}</p>
                })}
                {move || {
                    let (shown, has_more) =
                        recommendation_page(&ranked, rec_limit.get());
                    let shown = shown.to_vec();
                    view! {
                        <VideoList videos=shown/>
                        {has_more.then(|| view! {
                            <button
                                type="button"
                                class="feed-load-more"
                                on:click=move |_| {
                                    set_rec_limit.update(|limit| {
                                        *limit = limit.saturating_add(RECOMMENDATIONS_PAGE_SIZE)
                                    })
                                }
                            >
                                {tr("Subscriptions.Load More Videos", "Load More Videos")}
                            </button>
                        })}
                    }
                }}
            </div>
        }
        .into_any(),
    };
    view! {
        <section class="home-recommendations" aria-busy=loading>
            <h3>
                {tr("Home Page.Recommended for you", "Recommended for you")}
                {refresh}
            </h3>
            {body}
        </section>
    }
}

/// Home: the recommendations section (when the shell passes it)
/// above the shell's activity videos grouped by channel, with any
/// subscription RSS documents merged into that feed. Props default
/// so the shell can mount `<Home/>` before data wiring lands; it
/// then shows the empty state.
#[component]
pub fn Home(
    #[prop(default = Vec::new())] videos: Vec<VideoItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = Vec::new())] rss_feeds: Vec<(String, String)>,
    #[prop(default = None)] recommendations: Option<HomeRecommendations>,
    #[prop(default = RecommendationFilter::default())] recommendation_filter: RecommendationFilter,
    #[prop(optional)] on_enable_recommendations: Option<Callback<()>>,
    #[prop(optional)] on_hide_recommendations: Option<Callback<()>>,
    #[prop(optional)] on_refresh_recommendations: Option<Callback<()>>,
    #[prop(default = None)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let (videos, rss_errors) = merge_rss_feeds(videos, &rss_feeds);
    let status = status_with_rss_errors(status, rss_errors);
    let busy = status == FeedStatus::Loading;
    // With a recommendations section on screen, an empty settled
    // activity feed adds nothing: the section is the content, as
    // in the Vue overview's visible-activity check.
    let show_feed = recommendations.is_none() || !videos.is_empty() || status != FeedStatus::Ready;
    let groups = group_by_channel(videos);
    let (limit, set_limit) = signal(SUBSCRIPTIONS_PAGE_SIZE);
    view! {
        <div class="home" aria-busy=busy>
            <h2 class="page-title">{tr("Channel.Home.Home", "Home")}</h2>
            {recommendations.map(|mut recommendations| {
                recommendations.videos =
                    visible_recommendations(recommendations.videos, &recommendation_filter);
                view! {
                <RecommendationSection
                    recommendations=recommendations
                    on_enable=on_enable_recommendations
                    on_hide=on_hide_recommendations
                    on_refresh=on_refresh_recommendations
                />
                }
            })}
            {show_feed.then(move || view! {
                {move || {
                    let (page, has_more) = paginate_groups(&groups, limit.get());
                    view! {
                        <FeedBody
                            groups=page
                            status=status.clone()
                            on_retry=on_retry
                            empty_message=tr("Home Page.Nothing here yet", "Nothing here yet")
                            empty_description=tr(
                                "Home Page.Empty description",
                                "Videos you start, playlists you use, downloads, and reminders will appear here.",
                            )
                        />
                        {has_more.then(|| view! {
                            <button
                                type="button"
                                class="feed-load-more"
                                on:click=move |_| {
                                    set_limit.update(|limit| *limit = limit.saturating_add(SUBSCRIPTIONS_PAGE_SIZE))
                                }
                            >
                                {tr("Subscriptions.Load More Videos", "Load More Videos")}
                            </button>
                        })}
                    }
                }}
            })}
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
    #[prop(default = Vec::new())] rss_feeds: Vec<(String, String)>,
    #[prop(default = 0)] now_ms: i64,
    #[prop(default = 0)] utc_offset_minutes: i32,
    #[prop(default = true)] has_subscriptions: bool,
    #[prop(default = None)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let (videos, rss_errors) = merge_rss_feeds(videos, &rss_feeds);
    let status = status_with_rss_errors(status, rss_errors);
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
    let groups = group_by_day(videos, now_ms, utc_offset_minutes);
    let (limit, set_limit) = signal(SUBSCRIPTIONS_PAGE_SIZE);
    view! {
        <div class="subscriptions" aria-busy=busy>
            <h2 class="page-title">{tr("Subscriptions.Subscriptions", "Subscriptions")}</h2>
            {move || {
                let (groups, has_more) = paginate_groups(&groups, limit.get());
                view! {
                    <FeedBody
                        groups=groups
                        status=status.clone()
                        on_retry=on_retry
                        empty_message=empty_message.clone()
                        empty_description=empty_description.clone()
                    />
                    {has_more.then(|| view! {
                        <button
                            type="button"
                            class="feed-load-more"
                            on:click=move |_| {
                                set_limit.update(|limit| *limit = limit.saturating_add(SUBSCRIPTIONS_PAGE_SIZE))
                            }
                        >
                            {tr("Subscriptions.Load More Videos", "Load More Videos")}
                        </button>
                    })}
                }
            }}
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
    fn recommendation_state_follows_home_vue_branch_order() {
        let rec = |enabled, have_history, status, videos| HomeRecommendations {
            videos,
            status,
            enabled,
            have_history,
        };
        let one = vec![video("v", "A", "a", None)];
        assert_eq!(
            recommendation_state(&rec(false, true, FeedStatus::Ready, one.clone())),
            RecommendationState::Disabled
        );
        assert_eq!(
            recommendation_state(&rec(true, false, FeedStatus::Loading, Vec::new())),
            RecommendationState::NeedHistory
        );
        assert_eq!(
            recommendation_state(&rec(true, true, FeedStatus::Loading, Vec::new())),
            RecommendationState::Loading
        );
        assert_eq!(
            recommendation_state(&rec(
                true,
                true,
                FeedStatus::Error("boom".to_owned()),
                Vec::new()
            )),
            RecommendationState::Unavailable
        );
        assert_eq!(
            recommendation_state(&rec(true, true, FeedStatus::Ready, Vec::new())),
            RecommendationState::Empty
        );
        // Cards stay up while a refresh loads or fails.
        assert_eq!(
            recommendation_state(&rec(true, true, FeedStatus::Loading, one.clone())),
            RecommendationState::Ready
        );
        assert_eq!(
            recommendation_state(&rec(true, true, FeedStatus::Error("x".into()), one)),
            RecommendationState::Ready
        );
    }

    #[test]
    fn ranked_recommendations_keep_rank_order_and_dedupe() {
        let ranked = ranked_recommendations(vec![
            video("older-top", "A", "a", Some(NOW - 5 * DAY_MS)),
            video("newer", "B", "b", Some(NOW)),
            video("older-top", "A", "a", Some(NOW - 5 * DAY_MS)),
        ]);
        let ids: Vec<&str> = ranked.iter().map(|v| v.video_id.as_str()).collect();
        assert_eq!(ids, ["older-top", "newer"]);
    }

    #[test]
    fn recommendation_filter_hides_low_views_and_members_only() {
        let mut low = video("low", "Other", "other", None);
        low.view_count = Some(999);
        let mut enough = video("enough", "Other", "other", None);
        enough.view_count = Some(1000);
        let mut subscribed_low = video("sub", "Mine", "mine", None);
        subscribed_low.view_count = Some(3);
        let mut members = video("members", "Other", "other", None);
        members.view_count = Some(5000);
        members.is_members_only = true;
        let mut members_shown = video("shown", "Club", "club", None);
        members_shown.view_count = Some(5000);
        members_shown.is_members_only = true;
        let filter = RecommendationFilter {
            minimum_views: 1000.0,
            subscribed_ids: vec!["mine".into()],
            members_only_ids: vec!["club".into()],
            ..Default::default()
        };
        let ids: Vec<String> = visible_recommendations(
            vec![low, enough, subscribed_low, members, members_shown],
            &filter,
        )
        .into_iter()
        .map(|video| video.video_id)
        .collect();
        assert_eq!(ids, ["enough", "sub", "shown"]);
        // Hide-subscribed replaces the exemption.
        let filter = RecommendationFilter {
            hide_subscribed: true,
            ..filter
        };
        let mut sub = video("sub", "Mine", "mine", None);
        sub.view_count = Some(99999);
        assert!(visible_recommendations(vec![sub], &filter).is_empty());
    }

    fn rss(channel: &str, entries: &[(&str, &str)]) -> (String, String) {
        let mut xml = format!(
            "<feed xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\">\
             <author><name>{channel}</name></author>"
        );
        for (id, published) in entries {
            xml.push_str(&format!(
                "<entry><yt:videoId>{id}</yt:videoId><title>Upload {id}</title>\
                 <link href=\"https://www.youtube.com/watch?v={id}\"/>\
                 <published>{published}</published></entry>"
            ));
        }
        xml.push_str("</feed>");
        (format!("UC-{channel}"), xml)
    }

    #[test]
    fn rss_rows_merge_under_supplied_rows_and_errors_banner() {
        let supplied = vec![video("dup", "Rich", "UC-A", Some(NOW))];
        let (videos, errors) = merge_rss_feeds(
            supplied,
            &[
                rss(
                    "A",
                    &[
                        ("dup", "2026-12-23T00:00:00Z"),
                        ("fresh", "2026-12-23T06:00:00Z"),
                    ],
                ),
                ("UC-bad".to_owned(), "<html>nope</html>".to_owned()),
            ],
        );
        assert_eq!(errors, ["UC-bad: Invalid subscription RSS root"]);
        // Grouping dedupe keeps the supplied row for "dup" and
        // sorts the RSS row in by its published time.
        let groups = group_by_channel(videos);
        assert_eq!(groups[0].label, "Rich");
        assert_eq!(groups[0].videos.len(), 2);
        assert_eq!(groups[0].videos[0].video_id, "dup");
        assert_eq!(groups[0].videos[1].title, "Upload fresh");
        assert_eq!(groups[0].videos[1].author_id, "UC-A");
        assert_eq!(groups[0].videos[1].length_seconds, 0);

        assert_eq!(
            status_with_rss_errors(FeedStatus::Ready, errors.clone()),
            FeedStatus::Error("UC-bad: Invalid subscription RSS root".to_owned())
        );
        assert_eq!(
            status_with_rss_errors(FeedStatus::Error("api".into()), errors),
            FeedStatus::Error("api\nUC-bad: Invalid subscription RSS root".to_owned())
        );
        assert_eq!(
            status_with_rss_errors(FeedStatus::Loading, vec!["e".into()]),
            FeedStatus::Loading
        );
        assert_eq!(
            status_with_rss_errors(FeedStatus::Ready, Vec::new()),
            FeedStatus::Ready
        );
    }

    #[test]
    fn pagination_cuts_across_day_groups_at_the_page_size() {
        // 150 videos over two days, as a large cached feed arrives.
        let videos: Vec<VideoItem> = (0..150)
            .map(|index| {
                video(
                    &format!("v{index}"),
                    "A",
                    "a",
                    Some(NOW - i64::from(index / 80) * DAY_MS - i64::from(index)),
                )
            })
            .collect();
        let groups = group_by_day(videos, NOW, 0);
        assert_eq!(groups.len(), 2);

        let (page, has_more) = paginate_groups(&groups, SUBSCRIPTIONS_PAGE_SIZE);
        assert!(has_more);
        assert_eq!(page[0].label, "Today");
        assert_eq!(page[0].videos.len(), 80);
        assert_eq!(page[1].label, "Yesterday");
        assert_eq!(page[1].videos.len(), 20);

        // The next page reveals the rest and the button goes away.
        let (page, has_more) = paginate_groups(&groups, 2 * SUBSCRIPTIONS_PAGE_SIZE);
        assert!(!has_more);
        assert_eq!(
            page.iter().map(|group| group.videos.len()).sum::<usize>(),
            150
        );

        // A limit inside the first group drops later groups whole.
        let (page, has_more) = paginate_groups(&groups, 10);
        assert!(has_more);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].videos.len(), 10);

        let (page, has_more) = paginate_groups(&[], SUBSCRIPTIONS_PAGE_SIZE);
        assert!(page.is_empty() && !has_more);
    }

    #[test]
    fn recommendation_page_caps_the_mounted_cards() {
        let ranked: Vec<VideoItem> = (0..30)
            .map(|index| video(&format!("v{index}"), "A", "a", None))
            .collect();
        let (shown, has_more) = recommendation_page(&ranked, RECOMMENDATIONS_PAGE_SIZE);
        assert_eq!(shown.len(), 24);
        assert!(has_more);
        let (shown, has_more) = recommendation_page(&ranked, 2 * RECOMMENDATIONS_PAGE_SIZE);
        assert_eq!(shown.len(), 30);
        assert!(!has_more);
        let (shown, has_more) = recommendation_page(&[], RECOMMENDATIONS_PAGE_SIZE);
        assert!(shown.is_empty() && !has_more);
    }

    #[test]
    fn extreme_timestamps_group_without_overflow() {
        // A stored/imported timestamp at the i64 extremes (the
        // model saturates huge JSON numbers there) must group,
        // not panic or wrap into the opposite era.
        let groups = group_by_day(
            vec![
                video("far", "A", "a", Some(i64::MAX)),
                video("past", "A", "a", Some(i64::MIN)),
            ],
            i64::MAX,
            840,
        );
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].videos[0].video_id, "far");
        assert_eq!(groups[1].videos[0].video_id, "past");
        let groups = group_by_day(vec![video("v", "A", "a", Some(i64::MIN))], i64::MIN, -720);
        assert_eq!(groups[0].label, "Today");
    }

    #[test]
    fn channel_groups_do_not_merge_on_name_id_collision() {
        // An id-less channel named like another channel's ID is
        // not that channel, and a channel really named like the
        // placeholder keeps its name.
        let groups = group_by_channel(vec![
            video("1", "UCaaa", "", Some(NOW)),
            video("2", "Real A", "UCaaa", Some(NOW - DAY_MS)),
            video("3", "Unknown channel", "UCbbb", Some(NOW - 2 * DAY_MS)),
            video("4", "Later Name", "UCbbb", Some(NOW - 3 * DAY_MS)),
        ]);
        let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(labels, ["UCaaa", "Real A", "Unknown channel"]);
        assert_eq!(groups[0].href, None);
        assert_eq!(groups[1].href.as_deref(), Some("#/channel/UCaaa"));
        assert_eq!(groups[2].videos.len(), 2);
    }

    #[test]
    fn rss_error_banner_caps_dead_channels() {
        let errors: Vec<String> = (0..8).map(|index| format!("UC{index}: down")).collect();
        let FeedStatus::Error(message) = status_with_rss_errors(FeedStatus::Ready, errors) else {
            panic!("expected an error banner");
        };
        assert_eq!(message.lines().count(), 6);
        assert!(message.ends_with("\u{2026}and 3 more channel errors"));
    }

    #[test]
    fn whitespace_ids_and_authors_group_like_missing_ones() {
        // `" v1"` is `v1`, a whitespace-only id is id-less (kept,
        // never a duplicate), and whitespace author/id spellings
        // do not split one channel into several groups.
        let groups = group_by_channel(vec![
            video(" v1", " Alice ", " UC-a ", Some(NOW)),
            video("v1", "Alice", "UC-a", Some(NOW - DAY_MS)),
            video(" ", "Alice", "UC-a", Some(NOW - 2 * DAY_MS)),
            video("  ", "Alice", "UC-a", Some(NOW - 3 * DAY_MS)),
            video("v2", " ", " ", Some(NOW - 4 * DAY_MS)),
            video("v3", "", "", Some(NOW - 5 * DAY_MS)),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, "Alice");
        assert_eq!(groups[0].href.as_deref(), Some("#/channel/UC-a"));
        assert_eq!(groups[0].videos.len(), 3);
        assert_eq!(groups[1].label, "Unknown channel");
        assert_eq!(groups[1].href, None);
        assert_eq!(groups[1].videos.len(), 2);
    }

    #[test]
    fn rss_error_lines_cannot_forge_banner_lines() {
        // A channel id carrying newlines/bidi controls or huge
        // length stays one capped banner line, and the same dead
        // channel listed twice reports once.
        let bad = (
            format!("UC\nforged\u{202e}{}", "x".repeat(200)),
            "<html>nope</html>".to_owned(),
        );
        let (_, errors) = merge_rss_feeds(Vec::new(), &[bad.clone(), bad]);
        assert_eq!(errors.len(), 1);
        assert!(!errors[0].contains('\n'));
        assert!(!errors[0].contains('\u{202e}'));
        assert!(errors[0].chars().count() < 100);
        assert!(errors[0].ends_with("Invalid subscription RSS root"));
    }

    #[test]
    fn channel_label_and_id_are_bounded_display_text() {
        // An author name carrying bidi/newline controls or past
        // the display cap mounts cleaned and capped, and an
        // overlong author id is no id: no giant heading href,
        // and the rows group by the bounded name instead.
        let long_name = format!("Chan\u{202e}\nnel{}", "x".repeat(600));
        let long_id = "U".repeat(600);
        let groups = group_by_channel(vec![
            video("1", &long_name, &long_id, Some(NOW)),
            video("2", &long_name, &long_id, Some(NOW - DAY_MS)),
            video(
                "3",
                "Bad\u{202e}Id",
                "UC\u{202e}bad",
                Some(NOW - 2 * DAY_MS),
            ),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].videos.len(), 2);
        assert_eq!(groups[0].href, None);
        assert_eq!(groups[0].label.chars().count(), 512);
        assert!(!groups[0].label.contains('\u{202e}'));
        assert!(!groups[0].label.contains('\n'));
        assert_eq!(groups[1].label, "BadId");
        assert_eq!(groups[1].href, None);
    }

    #[test]
    fn error_banner_text_is_cleaned_and_capped_lines_kept() {
        let message = format!("first\u{202e}\r\nsecond{}", "x".repeat(3000));
        let cleaned = clean_display_text(&message, 2048, true);
        assert_eq!(cleaned.chars().count(), 2048);
        assert!(cleaned.starts_with("first\nsecond"));
        assert!(!cleaned.contains('\u{202e}'));
        assert!(!cleaned.contains('\r'));
    }

    #[test]
    fn empty_feed_groups_to_nothing() {
        assert!(group_by_day(Vec::new(), NOW, 0).is_empty());
        assert!(group_by_channel(Vec::new()).is_empty());
    }
}
