//! Remaining screens, phase 6: Trending, Popular, Hashtag, Stats,
//! About, Downloads, RemovedVideos, TimestampNotes, Post,
//! ProfileSettings, the channel Community / in-channel Search
//! tabs and external-media playback.
//!
//! Sources are the matching files under `src/renderer/views/`, plus
//! `helpers/downloadFilters.js`, `helpers/downloadActivity.js`,
//! `helpers/downloadErrors.js`, `helpers/downloadRecording.js`,
//! `helpers/downloadPlayback.js`, `helpers/player/castSource.js`,
//! `helpers/player/dlnaSource.js`, the WatchCast, WatchChromecast
//! and WatchDlnaCast components, `helpers/timestampNotes.js`,
//! `helpers/watchStatsChannels.js`, `helpers/fileSize.js` and
//! `helpers/versionDisplay.js` where a view delegates its logic.
//! Models are local and parsed from `serde_json::Value` documents
//! shaped like the renderer objects; the shell supplies
//! storage/networking and these screens never fetch. Video lists
//! reuse [`VideoItem`] and `components::video_card`. Labels read
//! the active locale through `crate::i18n::tr`, with the English
//! string as fallback. Charts, menus, swipe actions
//! and windowed lists stay out until their shell state exists; the
//! numbers behind them are ported as pure functions. Downloads and
//! casting stop at that same line: yt-dlp/FFmpeg processes, file
//! access, receiver discovery and cast sessions are native/shell
//! work reported through callbacks, never faked here.

use std::collections::{BTreeMap, HashSet};

use leptos::prelude::*;
use opentubex_core::{
    download_errors as core_errors, download_playback as core_playback, download_row as core_row,
    download_selection as core_selection, download_size as core_size, downloads_view as core_view,
};
use serde_json::Value;

use super::home::FeedStatus;
use super::misc::format_count;
use crate::components::video_card::{format_duration, VideoList};
use crate::i18n::{tr, tr_count, tr_format};
use crate::model::VideoItem;

// ---------------------------------------------------------------- helpers

fn text(doc: &Value, key: &str) -> String {
    doc.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(doc: &Value, key: &str) -> Option<i64> {
    doc.get(key).and_then(|value| {
        value
            .as_i64()
            .or_else(|| value.as_f64().map(|n| n as i64))
            .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
    })
}

fn flag(doc: &Value, key: &str) -> bool {
    doc.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn array<'a>(doc: &'a Value, key: &str) -> &'a [Value] {
    doc.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// One line of untrusted display text: cleaned and capped like
/// post text, with the line breaks `clean_post_text` keeps for
/// bodies gone, so a synced/imported name or title cannot forge
/// extra rows or mount a huge text node.
fn clean_line(value: &str, max: usize) -> String {
    clean_post_text(value.trim(), max)
        .replace(['\n', '\t'], "")
        .trim()
        .to_owned()
}

/// An id from a document, cleaned like display text; over 512
/// chars it drops whole rather than truncating into a different
/// record's id, as `capped_id` in `external`.
fn bounded_id(value: &str) -> String {
    let id = clean_line(value, 513);
    if id.chars().count() > 512 {
        String::new()
    } else {
        id
    }
}

/// A profile color for the inline `style`: only the shapes the
/// profile editor writes (hex, `transparent`, the two theme
/// variables) survive. Anything else from a synced/imported
/// document could append declarations (`;background-image:
/// url(...)`) and beacon or overlay the page.
fn safe_color(value: &str) -> String {
    let color = value.trim();
    let hex = color.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    if hex
        || matches!(
            color,
            "transparent" | "var(--primary-color)" | "var(--text-with-main-color)"
        )
    {
        color.to_owned()
    } else {
        String::new()
    }
}

/// Most rows one feed document may contribute, matching the
/// search merge cap: trending/popular/hashtag and the cached
/// home/subscription feeds all read through here, and an
/// unbounded document would mount/clone without limit.
pub const FEED_VIDEOS_MAX: usize = 10_000;

/// Videos from a bare array or a `{videos|items|results: [...]}` doc,
/// dropping entries without an id and collapsing duplicate ids to
/// the first occurrence, feed order kept. Ids compare trimmed,
/// matching `watch_href`: a whitespace-only id is no id (it
/// would render an inert card), and `" v1"` duplicates `"v1"`.
pub fn videos_from_value(doc: &Value) -> Vec<VideoItem> {
    let items = match doc.as_array() {
        Some(items) => items.as_slice(),
        None => ["videos", "items", "results"]
            .iter()
            .map(|key| array(doc, key))
            .find(|items| !items.is_empty())
            .unwrap_or(&[]),
    };
    let mut seen = HashSet::new();
    items
        .iter()
        .map(VideoItem::from_value)
        .filter(|video| {
            let id = video.video_id.trim();
            !id.is_empty() && seen.insert(id.to_owned())
        })
        .take(FEED_VIDEOS_MAX)
        .collect()
}

fn matches(query: &str, fields: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || fields
            .iter()
            .any(|field| field.to_lowercase().contains(&query))
}

/// `formatBytes` in `helpers/fileSize.js`: binary units, at most
/// one decimal below 10 and none above, thousands grouped, halves
/// rounded up as `Intl.NumberFormat` does. The shell localizes the
/// separators itself.
pub fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".to_owned();
    }
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let index = ((bytes as f64).log(1024.0).floor() as usize).min(UNITS.len() - 1);
    let value = bytes as f64 / 1024f64.powi(index as i32);
    let rounded = if value < 10.0 {
        (value * 10.0).round() / 10.0
    } else {
        value.round()
    };
    let text = format!("{rounded:.1}");
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, "0"));
    let mut grouped = String::new();
    for (position, digit) in integer.chars().enumerate() {
        if position > 0 && (integer.len() - position) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if fraction == "0" {
        format!("{grouped} {}", UNITS[index])
    } else {
        format!("{grouped}.{fraction} {}", UNITS[index])
    }
}

/// `formatWatchDuration`: whole minutes, `Less than a minute` under
/// 60 seconds, `0 minutes` at zero.
pub fn format_watch_duration(seconds: i64) -> String {
    if seconds < 60 && seconds > 0 {
        return tr("Stats.Less than a minute", "Less than a minute");
    }
    let minutes = if seconds <= 0 {
        0
    } else {
        (seconds as f64 / 60.0).round() as i64
    };
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (0, m) => tr_format(
            "Stats.Minutes",
            "{minutes} minutes",
            &[("minutes", &m.to_string())],
        ),
        (h, 0) => tr_format("Stats.Hours", "{hours} hours", &[("hours", &h.to_string())]),
        (h, m) => tr_format(
            "Stats.Hours and minutes",
            "{hours} hours {minutes} minutes",
            &[("hours", &h.to_string()), ("minutes", &m.to_string())],
        ),
    }
}

// Civil date <-> day count (Howard Hinnant's algorithms), so period
// math needs no date crate. Day 0 is 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// `2026-12-23` -> day count; anything else is `None`. Strict:
/// exactly `YYYY-MM-DD` with a real calendar day, so an imported
/// `2026-02-31` does not silently become March 3, `2026-2-3` and
/// `+2026-02-03` do not alias a canonical key, and a huge year
/// cannot overflow the civil-date math. Watch stats cannot
/// predate the app or run past 2200.
pub fn parse_date_key(key: &str) -> Option<i64> {
    let bytes = key.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let field = |range: std::ops::Range<usize>| -> Option<i64> {
        let text = &key[range];
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse().ok())
            .flatten()
    };
    let (year, month, day) = (field(0..4)?, field(5..7)?, field(8..10)?);
    if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=month_days)
        .contains(&day)
        .then(|| days_from_civil(year, month, day))
}

pub fn date_key(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn feed_body(
    videos: Vec<VideoItem>,
    status: &FeedStatus,
    empty: String,
    on_retry: Option<Callback<()>>,
) -> AnyView {
    let retry_button = move || {
        on_retry.map(|on_retry| {
            view! {
                <button type="button" on:click=move |_| on_retry.run(())>
                    {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                </button>
            }
        })
    };
    if !videos.is_empty() {
        // Stale rows stay up, but a failed or running refresh
        // still says so above them, like Home's FeedBody.
        let banner = match status {
            FeedStatus::Error(message) => Some(
                view! {
                    <div class="feed-error" role="alert">
                        <p>{message.clone()}</p>
                        {retry_button()}
                    </div>
                }
                .into_any(),
            ),
            FeedStatus::Loading => Some(
                view! { <p class="feed-loading" role="status">{tr("Global.Loading", "Loading…")}</p> }
                    .into_any(),
            ),
            FeedStatus::Ready => None,
        };
        return view! {
            {banner}
            <VideoList videos=videos/>
        }
        .into_any();
    }
    match status {
        FeedStatus::Loading => view! {
            <div class="feed-skeleton" role="status" aria-label=tr("Global.Loading", "Loading…")>
                {(0..6)
                    .map(|_| {
                        view! {
                            <div class="skeleton-card" aria-hidden="true">
                                <div class="skeleton-thumb"></div>
                                <div class="skeleton-line skeleton-line-wide"></div>
                                <div class="skeleton-line"></div>
                            </div>
                        }
                    })
                    .collect_view()}
            </div>
        }
        .into_any(),
        FeedStatus::Error(message) => view! {
            <div class="feed-error" role="alert">
                <p>{message.clone()}</p>
                {retry_button()}
            </div>
        }
        .into_any(),
        FeedStatus::Ready => view! { <p class="empty">{empty}</p> }.into_any(),
    }
}

// --------------------------------------------------------------- trending

/// Trending tabs in display order (Trending.vue).
pub const TRENDING_TABS: &[(&str, &str)] = &[
    ("gaming", "Gaming"),
    ("music", "Music"),
    ("sports", "Sports"),
    ("podcasts", "Podcasts"),
];

/// Localized trending tab label; the const label is the fallback.
pub fn trending_tab_label(id: &str, fallback: &str) -> String {
    let key = match id {
        "gaming" => "Trending.Gaming",
        "music" => "Trending.Music",
        "sports" => "Trending.Sports",
        "podcasts" => "Channel.Podcasts.Podcasts",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// Unknown or stale stored tabs fall back to gaming, the default.
pub fn normalize_trending_tab(requested: &str) -> &'static str {
    TRENDING_TABS
        .iter()
        .map(|(id, _)| *id)
        .find(|id| *id == requested)
        .unwrap_or("gaming")
}

/// Arrow-key order wraps: gaming -> music -> sports -> podcasts.
pub fn next_trending_tab(current: &str, forward: bool) -> &'static str {
    let index = TRENDING_TABS
        .iter()
        .position(|(id, _)| *id == normalize_trending_tab(current))
        .unwrap_or(0);
    let next = if forward {
        (index + 1) % TRENDING_TABS.len()
    } else {
        (index + TRENDING_TABS.len() - 1) % TRENDING_TABS.len()
    };
    TRENDING_TABS[next].0
}

/// Category a tab click must reload, if any (`changeTab` in
/// Trending.vue): re-clicking the current tab is a no-op, so it
/// never refetches the category already shown.
pub fn trending_reload_tab(current: &str, requested: &str) -> Option<&'static str> {
    let requested = normalize_trending_tab(requested);
    (normalize_trending_tab(current) != requested).then_some(requested)
}

/// Category an arrow key on the `current` tab moves to, wrapping
/// like [`next_trending_tab`]; other keys keep the tab. Without
/// this the tablist only answered Tab+Enter, unlike the hashtag
/// tabs' arrow handling.
pub fn trending_arrow_tab(current: &str, key: &str) -> Option<&'static str> {
    match key {
        "ArrowRight" => Some(next_trending_tab(current, true)),
        "ArrowLeft" => Some(next_trending_tab(current, false)),
        _ => None,
    }
}

/// Trending: category tabs over the shell-supplied videos for the
/// `tab` category. Switching tabs reports the new category through
/// `on_tab` once; the shell reloads it and answers by passing that
/// category as `tab` with its videos/status. Until then the panel
/// shows the loader, never the previous category's videos under
/// the new tab (Trending.vue shows `FtLoader` for a category with
/// no cached results). Without `on_tab` nothing can reload, so
/// clicks keep the shown category instead of faking a switch.
#[component]
pub fn Trending(
    #[prop(default = Vec::new())] videos: Vec<VideoItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = "gaming".to_owned())] tab: String,
    #[prop(optional)] on_tab: Option<Callback<String>>,
    #[prop(default = None)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let loaded_tab = normalize_trending_tab(&tab).to_owned();
    let (tab, set_tab) = signal(loaded_tab.clone());
    view! {
        <section class="trendingPage">
            <h2 class="page-title">{tr("Trending.Trending", "Trending")}</h2>
            <div class="chip-row" role="tablist" aria-label=tr("Trending.Trending Tabs", "Trending Tabs")>
                {TRENDING_TABS
                    .iter()
                    .map(|(id, label)| {
                        let label = trending_tab_label(id, label);
                        let id = id.to_string();
                        let active = id.clone();
                        let pressed = id.clone();
                        let clicked = id.clone();
                        view! {
                            <button
                                id=format!("trendingTab-{id}")
                                role="tab"
                                aria-controls="trendingPanel"
                                class:selectedTab=move || tab.get() == active
                                aria-selected=move || (tab.get() == pressed).to_string()
                                on:click=move |_| {
                                    let Some(next) =
                                        trending_reload_tab(&tab.get_untracked(), &clicked)
                                    else {
                                        return;
                                    };
                                    let Some(on_tab) = on_tab else {
                                        return;
                                    };
                                    set_tab.set(next.to_owned());
                                    on_tab.run(next.to_owned());
                                }
                                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                    // Arrows move from the focused tab
                                    // and reload like a click on the
                                    // target; without `on_tab` nothing
                                    // can reload, so keep the category.
                                    let Some(next) =
                                        trending_arrow_tab(&id, &event.key())
                                    else {
                                        return;
                                    };
                                    let Some(on_tab) = on_tab else {
                                        return;
                                    };
                                    event.prevent_default();
                                    if trending_reload_tab(&tab.get_untracked(), next)
                                        .is_some()
                                    {
                                        set_tab.set(next.to_owned());
                                        on_tab.run(next.to_owned());
                                    }
                                }
                            >
                                {label}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <div
                id="trendingPanel"
                role="tabpanel"
                aria-labelledby=move || format!("trendingTab-{}", tab.get())
            >
                {move || {
                    if tab.get() == loaded_tab {
                        feed_body(
                            videos.clone(),
                            &status,
                            tr("Trending.No trending videos", "No trending videos"),
                            on_retry,
                        )
                    } else {
                        feed_body(
                            Vec::new(),
                            &FeedStatus::Loading,
                            tr("Trending.No trending videos", "No trending videos"),
                            None,
                        )
                    }
                }}
            </div>
        </section>
    }
}

// ---------------------------------------------------------------- popular

/// Most Popular: the Invidious popular feed as supplied, order kept.
#[component]
pub fn Popular(
    #[prop(default = Vec::new())] videos: Vec<VideoItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = None)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <section class="popularPage">
            <h2 class="page-title">{tr("Most Popular", "Most Popular")}</h2>
            {feed_body(
                videos,
                &status,
                tr("Most Popular Feed Empty", "No popular videos"),
                on_retry,
            )}
        </section>
    }
}

// ---------------------------------------------------------------- hashtag

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HashtagInfo {
    pub tag: String,
    pub video_count: Option<i64>,
    pub channel_count: Option<i64>,
    pub videos: Vec<VideoItem>,
    pub shorts: Vec<VideoItem>,
    pub has_more: bool,
}

impl HashtagInfo {
    /// Reads `{hashtag, counts:{videoCount, channelCount}, videos,
    /// shorts, hasMore}`; counts also accepted at the top level.
    pub fn from_value(doc: &Value) -> Self {
        let counts = doc.get("counts").unwrap_or(doc);
        Self {
            tag: normalize_hashtag(&text(doc, "hashtag")),
            video_count: number(counts, "videoCount").filter(|n| *n >= 0),
            channel_count: number(counts, "channelCount").filter(|n| *n >= 0),
            videos: videos_from_value(doc.get("videos").unwrap_or(&Value::Null)),
            shorts: videos_from_value(doc.get("shorts").unwrap_or(&Value::Null)),
            has_more: flag(doc, "hasMore"),
        }
    }
}

/// Route params arrive with or without the leading `#`.
pub fn normalize_hashtag(raw: &str) -> String {
    let cleaned = clean_line(raw, 200);
    let tag = cleaned.trim().trim_start_matches('#').trim();
    if tag.is_empty() {
        String::new()
    } else {
        format!("#{tag}")
    }
}

/// `1.2K videos • 34 channels`, parts dropped when unknown.
pub fn hashtag_stats_text(info: &HashtagInfo) -> String {
    let mut parts = Vec::new();
    if let Some(count) = info.video_count {
        parts.push(tr_count(
            "Global.Counts.Video Count",
            "{count} videos",
            count,
            &format_count(count),
        ));
    }
    if let Some(count) = info.channel_count {
        parts.push(tr_count(
            "Global.Counts.Channel Count",
            "{count} channels",
            count,
            &format_count(count),
        ));
    }
    parts.join(" • ")
}

/// Fetch-more button state: hidden without a next page or without
/// a callback to run (a dead control), disabled while a page is
/// already loading so pagination cannot double-fire.
pub fn fetch_more_state(has_more: bool, has_callback: bool, loading: bool) -> Option<bool> {
    (has_more && has_callback).then_some(loading)
}

/// Arrow keys move between the two hashtag tabs (Hashtag.vue
/// `focusTab`); other keys keep the current tab.
pub fn hashtag_arrow_tab(current: &str, key: &str) -> Option<&'static str> {
    match (current, key) {
        ("videos", "ArrowRight") | ("shorts", "ArrowLeft") => Some(if current == "videos" {
            "shorts"
        } else {
            "videos"
        }),
        _ => None,
    }
}

/// Hashtag page: heading, counts, Videos/Shorts tabs (only when
/// the shell supplied shorts, as Hashtag.vue), fetch-more for the
/// active tab.
#[component]
pub fn Hashtag(
    info: HashtagInfo,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_fetch_more: Option<Callback<String>>,
) -> impl IntoView {
    let (tab, set_tab) = signal("videos".to_owned());
    let stats = hashtag_stats_text(&info);
    let has_shorts = !info.shorts.is_empty();
    let fetch_more = fetch_more_state(
        info.has_more,
        on_fetch_more.is_some(),
        matches!(status, FeedStatus::Loading),
    );
    let (videos, shorts) = (info.videos, info.shorts);
    let arrow = move |event: leptos::ev::KeyboardEvent| {
        if let Some(next) = hashtag_arrow_tab(&tab.get(), &event.key()) {
            event.prevent_default();
            set_tab.set(next.to_owned());
        }
    };
    view! {
        <section class="hashtagPage">
            <h2 id="hashtagHeading">{info.tag}</h2>
            {(!stats.is_empty()).then(|| view! { <p class="hashtagStats">{stats}</p> })}
            {has_shorts.then(|| {
                view! {
                    <div role="tablist" aria-labelledby="hashtagHeading">
                        <button
                            id="hashtagVideosTab"
                            role="tab"
                            aria-controls="hashtagPanel"
                            aria-selected=move || (tab.get() == "videos").to_string()
                            on:click=move |_| set_tab.set("videos".to_owned())
                            on:keydown=arrow
                        >
                            {tr("Global.Videos", "Videos")}
                        </button>
                        <button
                            id="hashtagShortsTab"
                            role="tab"
                            aria-controls="hashtagPanel"
                            aria-selected=move || (tab.get() == "shorts").to_string()
                            on:click=move |_| set_tab.set("shorts".to_owned())
                            on:keydown=arrow
                        >
                            {tr("Global.Shorts", "Shorts")}
                        </button>
                    </div>
                }
            })}
            <div
                id="hashtagPanel"
                role=has_shorts.then_some("tabpanel")
                aria-labelledby=move || {
                    has_shorts.then(|| {
                        if tab.get() == "shorts" {
                            "hashtagShortsTab"
                        } else {
                            "hashtagVideosTab"
                        }
                    })
                }
            >
                {move || {
                    let items = if tab.get() == "shorts" {
                        shorts.clone()
                    } else {
                        videos.clone()
                    };
                    feed_body(
                        items,
                        &status,
                        tr(
                            "Hashtag.This hashtag does not currently have any videos",
                            "This hashtag does not currently have any videos",
                        ),
                        None,
                    )
                }}
            </div>
            {fetch_more.map(|disabled| {
                view! {
                    <button
                        disabled=disabled
                        on:click=move |_| {
                            if let Some(on_fetch_more) = on_fetch_more {
                                on_fetch_more.run(tab.get());
                            }
                        }
                    >
                        {tr("Search Filters.Fetch more results", "Fetch more results")}
                    </button>
                }
            })}
        </section>
    }
}

// ------------------------------------------------------------------ stats

/// One channel's watch time on one day; `videos`/`completed` are
/// video ids, as `summarizeChannelWatchTime` consumes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelWatch {
    pub id: String,
    pub name: String,
    pub seconds: i64,
    pub videos: Vec<String>,
    pub completed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchDay {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub seconds: i64,
    pub channels: Vec<ChannelWatch>,
}

/// One entry per channel id: later names win, seconds sum
/// (saturating), video keys union under the same cap.
fn merge_channel_watch(entries: Vec<ChannelWatch>) -> Vec<ChannelWatch> {
    let mut merged: Vec<ChannelWatch> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for entry in entries {
        match index.get(&entry.id).map(|at| &mut merged[*at]) {
            Some(kept) => {
                if !entry.name.is_empty() {
                    kept.name = entry.name;
                }
                kept.seconds = kept.seconds.saturating_add(entry.seconds);
                for (slot, extra) in [
                    (&mut kept.videos, entry.videos),
                    (&mut kept.completed, entry.completed),
                ] {
                    for key in extra {
                        if slot.len() < 1000 && !slot.contains(&key) {
                            slot.push(key);
                        }
                    }
                }
            }
            None => {
                index.insert(entry.id.clone(), merged.len());
                merged.push(entry);
            }
        }
    }
    merged
}

/// Reads `{watchSecondsByDate: {date: seconds}, watchChannelsByDate:
/// {date: [channel]}}` (the store shape) or `{days: [{date, seconds,
/// channels}]}`. Days come back sorted, seconds clamped at zero.
pub fn stats_from_value(doc: &Value) -> Vec<WatchDay> {
    let mut by_date: BTreeMap<String, WatchDay> = BTreeMap::new();
    // `normalizeChannelWatchTimes`: an entry needs a usable id and
    // non-negative seconds, names cap at 512 chars, video keys
    // dedupe. Counts cap too: stats arrive from imports and sync,
    // and one day naming a million channels or videos is not a
    // day anyone watched.
    fn keys(item: &Value, key: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        array(item, key)
            .iter()
            .filter_map(Value::as_str)
            .filter(|key| !key.is_empty() && key.chars().count() <= 2048)
            .filter(|key| seen.insert((*key).to_owned()))
            .take(1000)
            .map(str::to_owned)
            .collect()
    }
    fn channel(item: &Value) -> Option<ChannelWatch> {
        let id = text(item, "id");
        let seconds = number(item, "seconds").filter(|seconds| *seconds >= 0)?;
        (!id.is_empty() && id.chars().count() <= 2048).then(|| ChannelWatch {
            id,
            name: text(item, "name").chars().take(512).collect(),
            seconds,
            videos: keys(item, "videos"),
            completed: keys(item, "completed"),
        })
    }
    fn channels(items: &[Value]) -> Vec<ChannelWatch> {
        merge_channel_watch(items.iter().take(1000).filter_map(channel).collect())
    }
    if let Some(map) = doc.get("watchSecondsByDate").and_then(Value::as_object) {
        for (date, seconds) in map {
            if parse_date_key(date).is_some() {
                by_date.entry(date.clone()).or_default().date = date.clone();
                by_date.get_mut(date).unwrap().seconds = seconds.as_i64().unwrap_or(0).max(0);
            }
        }
    }
    if let Some(map) = doc.get("watchChannelsByDate").and_then(Value::as_object) {
        for (date, entries) in map {
            if parse_date_key(date).is_some() {
                let day = by_date.entry(date.clone()).or_insert_with(|| WatchDay {
                    date: date.clone(),
                    ..Default::default()
                });
                day.channels = entries
                    .as_array()
                    .map(|items| channels(items))
                    .unwrap_or_default();
            }
        }
    }
    for item in array(doc, "days") {
        let date = text(item, "date");
        if parse_date_key(&date).is_some() {
            // The same day in both shapes, or twice in `days`, is
            // one day reported twice: keep the larger total and
            // merge the channels instead of the later copy
            // silently replacing the earlier one.
            let day = by_date.entry(date.clone()).or_insert_with(|| WatchDay {
                date: date.clone(),
                ..Default::default()
            });
            day.seconds = day.seconds.max(number(item, "seconds").unwrap_or(0).max(0));
            let extra = channels(array(item, "channels"));
            if !extra.is_empty() {
                let mut all = std::mem::take(&mut day.channels);
                all.extend(extra);
                day.channels = merge_channel_watch(all);
            }
        }
    }
    by_date.into_values().collect()
}

/// Records watched seconds on a day (`recordWatchTime` plus the
/// `addWatchTime` mutation): a strict date key, non-negative
/// seconds, and zero seconds never start a day, they only mark a
/// video completed on a day that already exists. The channel
/// entry merges under the same caps `stats_from_value` reads
/// with, days stay sorted, and totals saturate instead of
/// wrapping. Answers whether anything was recorded; persisting
/// the result stays with the caller.
pub fn record_watch_seconds(
    days: &mut Vec<WatchDay>,
    date: &str,
    seconds: i64,
    channel: Option<ChannelWatch>,
) -> bool {
    if parse_date_key(date).is_none() || seconds < 0 {
        return false;
    }
    let channel = channel.filter(|entry| {
        !entry.id.is_empty()
            && entry.id.chars().count() <= 2048
            && entry.seconds >= 0
            && (seconds > 0 || !entry.completed.is_empty())
    });
    if seconds == 0 && channel.is_none() {
        return false;
    }
    let at = match days.binary_search_by(|day| day.date.as_str().cmp(date)) {
        Ok(at) => at,
        Err(at) => {
            if seconds == 0 {
                return false;
            }
            days.insert(
                at,
                WatchDay {
                    date: date.to_owned(),
                    ..Default::default()
                },
            );
            at
        }
    };
    let day = &mut days[at];
    day.seconds = day.seconds.max(0).saturating_add(seconds);
    if let Some(mut entry) = channel {
        entry.name = entry.name.chars().take(512).collect();
        for slot in [&mut entry.videos, &mut entry.completed] {
            let mut seen = HashSet::new();
            slot.retain(|key| {
                !key.is_empty() && key.chars().count() <= 2048 && seen.insert(key.clone())
            });
            slot.truncate(1000);
        }
        let mut all = std::mem::take(&mut day.channels);
        all.push(entry);
        day.channels = merge_channel_watch(all);
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatSummary {
    pub label: String,
    pub seconds: i64,
    pub hint: String,
}

/// Summary cards: today, last 7 days, total, daily average over the
/// recorded span. `today` is a date key from the shell clock; with
/// no valid key the latest recorded day stands in.
pub fn stat_summaries(days: &[WatchDay], today: &str) -> Vec<StatSummary> {
    let today = parse_date_key(today)
        .or_else(|| {
            days.iter()
                .filter_map(|day| parse_date_key(&day.date))
                .max()
        })
        .unwrap_or(0);
    // Saturating throughout: seconds arrive from imports and
    // sync, and two absurd days must not overflow the totals.
    let seconds_on = |wanted: i64| {
        days.iter()
            .filter(|day| parse_date_key(&day.date) == Some(wanted))
            .fold(0i64, |sum, day| sum.saturating_add(day.seconds.max(0)))
    };
    let total: i64 = days
        .iter()
        .fold(0i64, |sum, day| sum.saturating_add(day.seconds.max(0)));
    let first = days
        .iter()
        .filter_map(|day| parse_date_key(&day.date))
        .min()
        .unwrap_or(today);
    let span = (today - first + 1).max(1);
    vec![
        StatSummary {
            label: tr("Stats.Today", "Today"),
            seconds: seconds_on(today),
            hint: tr("Stats.So far today", "So far today"),
        },
        StatSummary {
            label: tr("Stats.This week", "This week"),
            seconds: (0..7).fold(0i64, |sum, back| {
                sum.saturating_add(seconds_on(today - back))
            }),
            hint: tr("Stats.Last 7 days", "Last 7 days"),
        },
        StatSummary {
            label: tr("Stats.Total watch time", "Total watch time"),
            seconds: total,
            hint: tr("Stats.All recorded time", "All recorded time"),
        },
        StatSummary {
            label: tr("Stats.Daily average", "Daily average"),
            seconds: total / span,
            hint: tr("Stats.Per calendar day", "Per calendar day"),
        },
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatPoint {
    pub label: String,
    pub seconds: i64,
    /// Bar height, 0-100; a nonzero point keeps a 3% floor, as the
    /// weekly chart does.
    pub percentage: f64,
}

fn points(buckets: Vec<(String, i64)>) -> Vec<StatPoint> {
    let maximum = buckets.iter().map(|(_, s)| *s).max().unwrap_or(0);
    buckets
        .into_iter()
        .map(|(label, seconds)| StatPoint {
            label,
            seconds,
            percentage: if maximum == 0 {
                0.0
            } else {
                (seconds as f64 / maximum as f64 * 100.0).max(if seconds > 0 { 3.0 } else { 0.0 })
            },
        })
        .collect()
}

/// Range values from `WATCH_STATS_RANGES`, with their labels.
pub const STATS_RANGES: &[(&str, &str)] = &[
    ("7", "Last 7 days"),
    ("14", "Last 14 days"),
    ("30", "Last 30 days"),
    ("90", "Last 90 days"),
    ("365", "Last 12 months"),
    ("all", "All time"),
];

/// Localized range label; the const label is the fallback.
pub fn stats_range_label(value: &str, fallback: &str) -> String {
    let key = match value {
        "7" => "Stats.Last 7 days",
        "14" => "Stats.Last 14 days",
        "30" => "Stats.Last 30 days",
        "90" => "Stats.Last 90 days",
        "365" => "Stats.Last 12 months",
        "all" => "Stats.All time",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// Chart points for a range ending today: daily up to 90 days,
/// monthly for 12 months and all time. Missing days read as zero.
pub fn period_points(days: &[WatchDay], range: &str, today: &str) -> Vec<StatPoint> {
    let today = parse_date_key(today)
        .or_else(|| {
            days.iter()
                .filter_map(|day| parse_date_key(&day.date))
                .max()
        })
        .unwrap_or(0);
    // Duplicate dates sum, as `stat_summaries` counts them; a
    // plain collect would keep only the last copy.
    let mut by_day: BTreeMap<i64, i64> = BTreeMap::new();
    for day in days {
        if let Some(key) = parse_date_key(&day.date) {
            let slot = by_day.entry(key).or_insert(0);
            *slot = slot.saturating_add(day.seconds.max(0));
        }
    }
    match range {
        "7" | "14" | "30" | "90" => {
            let span: i64 = range.parse().unwrap_or(14);
            points(
                (0..span)
                    .map(|offset| {
                        let day = today - span + 1 + offset;
                        (date_key(day), by_day.get(&day).copied().unwrap_or(0))
                    })
                    .collect(),
            )
        }
        _ => {
            let (year, month, _) = civil_from_days(today);
            let months: Vec<(i64, i64)> = if range == "365" {
                (0..12)
                    .map(|back| {
                        let total = year * 12 + (month - 1) - (11 - back);
                        (total / 12, total % 12 + 1)
                    })
                    .collect()
            } else {
                let mut seen: Vec<(i64, i64)> = by_day
                    .keys()
                    .map(|day| {
                        let (y, m, _) = civil_from_days(*day);
                        (y, m)
                    })
                    .collect();
                seen.dedup();
                seen
            };
            // One pass into month buckets; scanning every day
            // per month is quadratic on a long all-time history.
            let mut by_month: BTreeMap<(i64, i64), i64> = BTreeMap::new();
            for (day, seconds) in &by_day {
                let (y, m, _) = civil_from_days(*day);
                let slot = by_month.entry((y, m)).or_insert(0);
                *slot = slot.saturating_add(*seconds);
            }
            points(
                months
                    .into_iter()
                    .map(|(y, m)| {
                        (
                            format!("{y:04}-{m:02}"),
                            by_month.get(&(y, m)).copied().unwrap_or(0),
                        )
                    })
                    .collect(),
            )
        }
    }
}

/// Last 8 weeks as 7-day buckets ending today, oldest first.
pub fn weekly_points(days: &[WatchDay], today: &str) -> Vec<StatPoint> {
    let today = parse_date_key(today)
        .or_else(|| {
            days.iter()
                .filter_map(|day| parse_date_key(&day.date))
                .max()
        })
        .unwrap_or(0);
    // Duplicate dates sum, as `stat_summaries` counts them; a
    // plain collect would keep only the last copy.
    let mut by_day: BTreeMap<i64, i64> = BTreeMap::new();
    for day in days {
        if let Some(key) = parse_date_key(&day.date) {
            let slot = by_day.entry(key).or_insert(0);
            *slot = slot.saturating_add(day.seconds.max(0));
        }
    }
    points(
        (0..8)
            .map(|week| {
                let end = today - (7 - week) * 7;
                let seconds = (0..7).fold(0i64, |sum, back| {
                    sum.saturating_add(by_day.get(&(end - back)).copied().unwrap_or(0))
                });
                (date_key(end - 6), seconds)
            })
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelWatchSummary {
    pub id: String,
    pub name: String,
    pub seconds: i64,
    pub videos: usize,
    pub completed: usize,
}

impl ChannelWatchSummary {
    pub fn completion_rate(&self) -> Option<f64> {
        (self.videos > 0).then(|| self.completed as f64 / self.videos as f64)
    }
}

/// `summarizeChannelWatchTime`: later days' names win, video and
/// completed ids deduplicate, completed counts only started videos.
/// `sort` is `time`, `videos` or `completion` (StatsBreakdown).
pub fn channel_breakdown(days: &[WatchDay], sort: &str) -> Vec<ChannelWatchSummary> {
    let mut by_id: BTreeMap<String, (String, i64, HashSet<String>, HashSet<String>)> =
        BTreeMap::new();
    let mut sorted: Vec<&WatchDay> = days.iter().collect();
    sorted.sort_by(|a, b| a.date.cmp(&b.date));
    for day in sorted {
        for entry in &day.channels {
            // No id, no channel: unrelated entries must not merge
            // into one anonymous row.
            if entry.id.is_empty() {
                continue;
            }
            let total = by_id.entry(entry.id.clone()).or_default();
            if !entry.name.is_empty() {
                total.0 = entry.name.clone();
            }
            total.1 = total.1.saturating_add(entry.seconds.max(0));
            total.2.extend(entry.videos.iter().cloned());
            total.3.extend(entry.completed.iter().cloned());
        }
    }
    let mut rows: Vec<ChannelWatchSummary> = by_id
        .into_iter()
        .map(
            |(id, (name, seconds, videos, completed))| ChannelWatchSummary {
                completed: completed.intersection(&videos).count(),
                videos: videos.len(),
                id,
                name,
                seconds,
            },
        )
        .collect();
    rows.sort_by(|a, b| {
        let key = |row: &ChannelWatchSummary| match sort {
            "videos" => row.videos as f64,
            "completion" => row.completion_rate().unwrap_or(0.0),
            _ => row.seconds as f64,
        };
        key(b)
            .partial_cmp(&key(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.seconds.cmp(&a.seconds))
            .then(a.name.cmp(&b.name))
    });
    rows
}

/// Stats: summary cards, period bars, last-8-weeks bars and the
/// channel breakdown (8 rows until expanded, as StatsBreakdown).
#[component]
pub fn Stats(
    #[prop(default = Vec::new())] days: Vec<WatchDay>,
    #[prop(default = String::new())] today: String,
) -> impl IntoView {
    let (range, set_range) = signal("14".to_owned());
    let (sort, set_sort) = signal("time".to_owned());
    let (show_all, set_show_all) = signal(false);
    let summaries = stat_summaries(&days, &today);
    let has_data = days.iter().any(|day| day.seconds > 0);
    let chart_days = days.clone();
    let chart_today = today.clone();
    let weekly = weekly_points(&days, &today);
    let breakdown_days = days;
    let bars = |points: Vec<StatPoint>| {
        points
            .into_iter()
            .map(|point| {
                let height = format!("height:{}%", point.percentage);
                let label = format!("{}: {}", point.label, format_watch_duration(point.seconds));
                view! {
                    <div class="statBar" title=label.clone() aria-label=label>
                        <div class="statBarFill" style=height></div>
                        <span class="statBarLabel">{point.label}</span>
                    </div>
                }
            })
            .collect_view()
    };
    view! {
        <section class="statsPage">
            <h2 class="page-title">{tr("Stats.Stats", "Stats")}</h2>
            <div class="summaryGrid" aria-label=tr("Stats.Watch time summary", "Watch time summary")>
                {summaries
                    .into_iter()
                    .map(|summary| {
                        view! {
                            <article class="summaryCard">
                                <span class="summaryLabel">{summary.label}</span>
                                <strong>{format_watch_duration(summary.seconds)}</strong>
                                <span class="summaryHint">{summary.hint}</span>
                            </article>
                        }
                    })
                    .collect_view()}
            </div>
            {if has_data {
                view! {
                    <div>
                        <label>
                            {tr("Stats.Range", "Range")}
                            <select on:change=move |ev| set_range.set(event_target_value(&ev))>
                                {STATS_RANGES
                                    .iter()
                                    .map(|(value, label)| {
                                        let label = stats_range_label(value, label);
                                        view! {
                                            <option value=*value prop:selected=*value == "14">
                                                {label}
                                            </option>
                                        }
                                    })
                                    .collect_view()}
                            </select>
                        </label>
                        <div class="periodChart" role="group">
                            {move || bars(period_points(&chart_days, &range.get(), &chart_today))}
                        </div>
                        <h3>{tr("Stats.Week by week", "Week by week")}</h3>
                        <p>{tr("Stats.Last 8 weeks", "Last 8 weeks")}</p>
                        <div class="weeklyChart">{bars(weekly)}</div>
                        <h3>{tr("Stats.Breakdown Title", "Breakdown")}</h3>
                        <label>
                            {tr("Stats.Sort by", "Sort by")}
                            <select on:change=move |ev| set_sort.set(event_target_value(&ev))>
                                <option value="time" prop:selected=true>{tr("Stats.Watch time", "Watch time")}</option>
                                <option value="videos">{tr("Global.Videos", "Videos")}</option>
                                <option value="completion">{tr("Stats.Completion rate", "Completion rate")}</option>
                            </select>
                        </label>
                        {move || {
                            let rows = channel_breakdown(&breakdown_days, &sort.get());
                            let total = rows.len();
                            let visible: Vec<_> = if show_all.get() {
                                rows
                            } else {
                                rows.into_iter().take(8).collect()
                            };
                            view! {
                                <div>
                                    <ol class="breakdownList">
                                        {visible
                                            .into_iter()
                                            .map(|row| {
                                                let name = if row.name.is_empty() {
                                                    tr("Stats.Unknown channel", "Unknown channel")
                                                } else {
                                                    row.name.clone()
                                                };
                                                let meta = tr_count(
                                                    "Global.Counts.Video Count",
                                                    "{count} videos",
                                                    row.videos as i64,
                                                    &row.videos.to_string(),
                                                );
                                                view! {
                                                    <li class="breakdownRow">
                                                        <span>{name}</span>
                                                        <strong>
                                                            {format_watch_duration(row.seconds)}
                                                        </strong>
                                                        <span>{meta}</span>
                                                    </li>
                                                }
                                            })
                                            .collect_view()}
                                    </ol>
                                    {(total > 8).then(|| {
                                        view! {
                                            <button on:click=move |_| {
                                                set_show_all.update(|shown| *shown = !*shown)
                                            }>
                                                {move || {
                                                    if show_all.get() {
                                                        tr("Stats.Show fewer", "Show fewer")
                                                    } else {
                                                        tr_format(
                                                            "Stats.Show all",
                                                            "Show all ({count})",
                                                            &[("count", &total.to_string())],
                                                        )
                                                    }
                                                }}
                                            </button>
                                        }
                                    })}
                                </div>
                            }
                        }}
                    </div>
                }
                    .into_any()
            } else {
                view! { <p class="empty">{tr("Stats.No data", "No data")}</p> }.into_any()
            }}
        </section>
    }
}

// ------------------------------------------------------------------ about

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AboutInfo {
    pub version: String,
    pub commit: String,
    pub runtimes: Vec<(String, String)>,
}

impl AboutInfo {
    /// Reads `{version, commit, runtimes: [{name, version}]}`.
    pub fn from_value(doc: &Value) -> Self {
        // The commit lands in a GitHub href path, so only a
        // plain hex hash survives; anything else is no commit,
        // never a path the document chose.
        let commit = text(doc, "commit");
        let commit = commit.trim();
        Self {
            version: clean_line(&text(doc, "version"), 64),
            commit: if !commit.is_empty()
                && commit.len() <= 64
                && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                commit.to_owned()
            } else {
                String::new()
            },
            runtimes: array(doc, "runtimes")
                .iter()
                .take(100)
                .map(|item| {
                    (
                        clean_line(&text(item, "name"), 128),
                        clean_line(&text(item, "version"), 128),
                    )
                })
                .filter(|(name, _)| !name.is_empty())
                .collect(),
        }
    }
}

/// `getNightlyCommit`: short commit only for nightly versions.
pub fn nightly_commit(version: &str, commit: &str) -> String {
    let nightly = version
        .strip_suffix(|c: char| c.is_ascii_digit())
        .map(|head| {
            let mut parts = head
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .split('-');
            matches!(parts.next(), Some(v) if v.split('.').count() == 3
                && v.split('.').all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())))
                && parts.next() == Some("nightly")
                && parts.next() == Some("")
        })
        .unwrap_or(false);
    if nightly && !commit.is_empty() {
        commit.chars().take(7).collect()
    } else {
        String::new()
    }
}

/// Link sections from About.vue; labels are English fallbacks,
/// localized at render by [`about_label`].
pub const ABOUT_SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "Project",
        &[
            ("Website", "https://opentubex.org/"),
            ("Downloads", "https://opentubex.org/downloads/"),
            ("Changelog", "https://opentubex.org/changelog/"),
            (
                "GitHub releases",
                "https://github.com/OpenTubeX/OpenTubeX/releases",
            ),
        ],
    ),
    (
        "Help",
        &[
            ("Documentation", "https://opentubex.org/docs/"),
            (
                "Discussions",
                "https://github.com/OpenTubeX/OpenTubeX/discussions/",
            ),
            (
                "Report a problem",
                "https://github.com/OpenTubeX/OpenTubeX/issues",
            ),
        ],
    ),
    (
        "Community",
        &[
            ("Fluxer", "https://fluxer.opentubex.org"),
            ("Matrix", "https://matrix.opentubex.org"),
        ],
    ),
    (
        "Contribute",
        &[
            ("Source code", "https://github.com/OpenTubeX/OpenTubeX"),
            ("AGPLv3", "https://www.gnu.org/licenses/agpl-3.0.en.html"),
            ("Translate", "https://translate.opentubex.org"),
            ("Donate", "https://opentubex.org/donate/"),
        ],
    ),
];

/// Localized About section/link label (`About.*` in the locale
/// files); unknown labels (Fluxer) keep the English fallback.
pub fn about_label(label: &str) -> String {
    let key = match label {
        "Project" => "About.Project",
        "Website" => "About.Website",
        "Downloads" => "About.Downloads",
        "Changelog" => "About.Changelog",
        "GitHub releases" => "About.GitHub releases",
        "Help" => "About.Help",
        "Documentation" => "About.Documentation",
        "Discussions" => "About.Discussions",
        "Report a problem" => "About.Report a problem",
        "Community" => "About.Community",
        "Matrix" => "About.Matrix",
        "Contribute" => "About.Contribute",
        "Source code" => "About.Source code",
        "AGPLv3" => "About.AGPLv3",
        "Translate" => "About.Translate",
        "Donate" => "About.Donate",
        _ => return label.to_owned(),
    };
    tr(key, label)
}

#[component]
pub fn About(info: AboutInfo) -> impl IntoView {
    let commit = nightly_commit(&info.version, &info.commit);
    let commit_url = format!(
        "https://github.com/OpenTubeX/OpenTubeX/commit/{}",
        info.commit
    );
    view! {
        <section class="about">
            <h2 class="page-title">{tr("About.App Name", "OpenTubeX")}</h2>
            <p class="version">
                {tr_format(
                    "About.Version",
                    "v{version} Beta",
                    &[("version", info.version.trim_start_matches('v'))],
                )}
            </p>
            {(!commit.is_empty()).then(|| {
                view! {
                    <p class="commit">
                        {tr("About.Commit Prefix", "Commit: ")}
                        <a href=commit_url>{commit}</a>
                    </p>
                }
            })}
            {(!info.runtimes.is_empty()).then(|| {
                view! {
                    <dl class="runtimeVersions">
                        {info
                            .runtimes
                            .into_iter()
                            .map(|(name, version)| {
                                view! {
                                    <div>
                                        <dt>{name}</dt>
                                        <dd>{version}</dd>
                                    </div>
                                }
                            })
                            .collect_view()}
                    </dl>
                }
            })}
            {ABOUT_SECTIONS
                .iter()
                .map(|(title, links)| {
                    view! {
                        <figure class="chunk">
                            <h3>{about_label(title)}</h3>
                            <div class="links">
                                {links
                                    .iter()
                                    .map(|(label, href)| {
                                        view! { <a href=*href>{about_label(label)}</a> }
                                    })
                                    .collect_view()}
                            </div>
                            {(*title == "Help").then(|| {
                                view! {
                                    <div class="note">
                                        {tr(
                                            "About.Please check for duplicates before posting",
                                            "Please check for duplicates before posting",
                                        )}
                                    </div>
                                }
                            })}
                        </figure>
                    }
                })
                .collect_view()}
        </section>
    }
}

// -------------------------------------------------------------- downloads
//
// Caller boundary: running yt-dlp/FFmpeg, pausing or canceling its
// process, reading file availability and sizes, sharing files, and
// playing a downloaded file are native/shell work the browser build
// cannot do. This section parses the records the shell supplies,
// derives queue order, per-status actions and the row text (status,
// activity, transfer speed/ETA as supplied strings, errors), reports
// most choices through callbacks, and runs the resume and
// log/open/remove-file actions itself through the shell's
// `ytdlp_download_*` commands (disabled, with a note, on the plain
// web build). Speed and ETA are yt-dlp's own strings, never
// computed here.

/// One carrier string, capped in characters. The shell already
/// caps titles and authors at 255 (`ytDlpDownloads.js`); a synced
/// or imported carrier is not trusted to, and an uncapped title,
/// path or output line would mount whole in the row.
fn capped_text(doc: &Value, key: &str, max_chars: usize) -> String {
    text(doc, key).chars().take(max_chars).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadFile {
    pub title: String,
    pub author: String,
    pub extension: String,
    pub video_id: String,
    pub path: String,
    /// `available !== false` in the renderer: only an explicit false
    /// makes a file unplayable, so this defaults to true when parsed.
    pub available: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Download {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub status: String,
    pub started: bool,
    pub live: bool,
    pub percent: f64,
    pub size_bytes: Option<i64>,
    pub mode: String,
    pub destination: String,
    pub destinations: Vec<String>,
    pub files: Vec<DownloadFile>,
    pub completed_at_ms: Option<i64>,
    pub queue_position: Option<i64>,
    pub availability: String,
    pub error_message: String,
    pub video_id: String,
    pub playlist_id: String,
    pub has_retry_payload: bool,
    pub step: String,
    pub output: String,
    /// yt-dlp's transfer strings, e.g. `1.23MiB/s` and `00:42`.
    pub speed: String,
    pub eta: String,
    pub waiting_for: String,
    pub current_title: String,
    pub current_video_id: String,
    pub playlist_index: i64,
    pub playlist_count: i64,
    pub retry_is_playlist: bool,
    pub retry_video_ids: Vec<String>,
    pub destination_count: i64,
    pub available_destination_count: i64,
    pub estimated_size_bytes: Option<i64>,
    pub available_space_bytes: Option<i64>,
    pub space_warning: String,
    pub title_truncated: bool,
    pub has_log: bool,
    pub template: String,
    pub recorded_seconds: Option<f64>,
    pub recorded_bytes: Option<i64>,
    pub step_started_at_ms: Option<i64>,
    /// The caller computed `isExternalMediaDownload` (a non-YouTube
    /// `retryPayload.externalUrl`); URL classification stays outside.
    pub external_media: bool,
    /// The user's own file, added rather than downloaded: bulk
    /// remove-files must never delete it (core `download_selection`).
    pub imported: bool,
    /// History id of an external-media download, when the carrier
    /// carries one; playlist saving keys on it.
    pub external_history_id: String,
    /// `retryPayload.externalUrl`, for core's external-media test.
    pub external_url: String,
}

impl Download {
    pub fn from_value(doc: &Value) -> Self {
        let retry = doc.get("retryPayload");
        Self {
            id: number(doc, "id").unwrap_or(0),
            title: capped_text(doc, "title", 255),
            author: capped_text(doc, "author", 255),
            status: capped_text(doc, "status", 32),
            started: flag(doc, "started"),
            live: flag(doc, "live"),
            percent: doc.get("percent").and_then(Value::as_f64).unwrap_or(0.0),
            size_bytes: number(doc, "sizeBytes"),
            mode: capped_text(doc, "mode", 32),
            destination: capped_text(doc, "destination", 4096),
            destinations: array(doc, "destinations")
                .iter()
                .take(1000)
                .filter_map(|v| v.as_str().map(|v| v.chars().take(4096).collect()))
                .collect(),
            files: array(doc, "files")
                .iter()
                .take(1000)
                .map(|file| DownloadFile {
                    title: capped_text(file, "title", 255),
                    author: capped_text(file, "author", 255),
                    extension: capped_text(file, "extension", 16),
                    video_id: capped_text(file, "videoId", 255),
                    path: capped_text(file, "path", 4096),
                    available: file.get("available").and_then(Value::as_bool) != Some(false),
                })
                .collect(),
            completed_at_ms: number(doc, "completedAt"),
            queue_position: number(doc, "queuePosition"),
            availability: capped_text(doc, "availability", 32),
            error_message: capped_text(doc, "errorMessage", 4096),
            video_id: capped_text(doc, "videoId", 255),
            playlist_id: capped_text(doc, "playlistId", 255),
            has_retry_payload: retry.is_some_and(|v| !v.is_null()),
            step: capped_text(doc, "step", 64),
            output: capped_text(doc, "output", 4096),
            speed: capped_text(doc, "speed", 64),
            eta: capped_text(doc, "eta", 64),
            waiting_for: capped_text(doc, "waitingFor", 64),
            current_title: capped_text(doc, "currentTitle", 255),
            current_video_id: capped_text(doc, "currentVideoId", 255),
            playlist_index: number(doc, "playlistIndex").unwrap_or(0),
            playlist_count: number(doc, "playlistCount").unwrap_or(0),
            retry_is_playlist: retry.is_some_and(|v| flag(v, "isPlaylist")),
            retry_video_ids: retry
                .map(|v| {
                    array(v, "videoIds")
                        .iter()
                        .take(1000)
                        .filter_map(|id| id.as_str().map(|id| id.chars().take(255).collect()))
                        .collect()
                })
                .unwrap_or_default(),
            destination_count: number(doc, "destinationCount").unwrap_or(0),
            available_destination_count: number(doc, "availableDestinationCount").unwrap_or(0),
            estimated_size_bytes: number(doc, "estimatedSizeBytes"),
            available_space_bytes: number(doc, "availableSpaceBytes"),
            space_warning: capped_text(doc, "spaceWarning", 64),
            title_truncated: flag(doc, "titleTruncated"),
            has_log: flag(doc, "hasLog"),
            template: capped_text(doc, "template", 255),
            recorded_seconds: doc
                .get("recordedSeconds")
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite()),
            recorded_bytes: number(doc, "recordedBytes"),
            step_started_at_ms: number(doc, "stepStartedAt"),
            external_media: flag(doc, "externalMedia"),
            imported: flag(doc, "imported"),
            external_history_id: retry
                .map(|v| capped_text(v, "externalHistoryId", 255))
                .unwrap_or_default(),
            external_url: retry
                .map(|v| capped_text(v, "externalUrl", 4096))
                .unwrap_or_default(),
        }
    }

    pub fn progress_percent(&self) -> f64 {
        core_row::progress_percentage(self.percent)
    }

    /// The one author shared by every file, else empty (DownloadRow).
    pub fn channel_name(&self) -> String {
        let authors: Vec<Option<&str>> = self
            .files
            .iter()
            .map(|file| Some(file.author.as_str()))
            .collect();
        core_row::channel_name(&authors).to_owned()
    }

    pub fn is_paused(&self) -> bool {
        core_row::is_paused(&self.status)
    }

    /// A pause, or a download the shell found interrupted (the app
    /// stopped mid-transfer), can be resumed from its partial file.
    pub fn is_resumable(&self) -> bool {
        core_view::is_resumable(&self.status)
    }

    /// Statuses the row can still control (pause/resume/cancel).
    pub fn is_controllable(&self) -> bool {
        core_row::is_controllable(&self.status)
    }

    /// Waiting in the queue, so it can move earlier or later.
    pub fn is_queue_pending(&self) -> bool {
        core_row::is_queue_pending(&self.status, self.started)
    }

    pub fn is_recording(&self) -> bool {
        self.live && self.status == "downloading"
    }

    /// The progress bar shows only while work runs, or while a queued
    /// download installs the missing tools (`step === 'setup'`).
    pub fn shows_progress(&self) -> bool {
        core_row::shows_progress(&self.status, Some(&self.step))
    }

    /// Only a plain transfer has a meaningful percentage.
    pub fn progress_indeterminate(&self) -> bool {
        self.status != "downloading" || self.live
    }

    pub fn can_retry(&self) -> bool {
        core_row::can_retry(
            &self.status,
            self.has_retry_payload || !self.video_id.is_empty() || !self.playlist_id.is_empty(),
        )
    }
}

/// Platform gates the renderer reads from build flags; the shell
/// supplies them, the browser build is none of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadPlatform {
    pub android: bool,
    pub ios: bool,
    pub capacitor: bool,
}

impl Download {
    /// `canAccessFiles`: a finished file on disk the shell can open,
    /// share or delete. Capacitor also exposes a failed download's
    /// partial files.
    pub fn can_access_files(&self, platform: DownloadPlatform) -> bool {
        core_row::can_access_files(
            &self.status,
            platform.capacitor,
            !self.destination.is_empty(),
            Some(&self.availability),
        )
    }

    /// `canPlay`: playback-supported mode with at least one playable
    /// file. Android also plays what a failed download saved.
    pub fn can_play(&self, platform: DownloadPlatform) -> bool {
        (self.status == "completed" || (platform.android && self.status == "failed"))
            && matches!(self.mode.as_str(), "video" | "audio")
            && self
                .files
                .iter()
                .any(|file| self.plays_file(file, platform))
    }

    fn plays_file(&self, file: &DownloadFile, platform: DownloadPlatform) -> bool {
        file.available
            && (!platform.ios
                || matches!(
                    file.extension.to_lowercase().as_str(),
                    "mp4" | "m4a" | "mp3" | "mov" | "aac"
                ))
            && (!self.external_media || downloaded_file_mime_type(self, file).is_some())
    }
}

/// `downloadedFileMimeType`: the type the player gets for a file, or
/// none for files it cannot play. Audio in a video container keeps
/// its audio type.
pub fn downloaded_file_mime_type(download: &Download, file: &DownloadFile) -> Option<&'static str> {
    let extension = if file.extension.is_empty() {
        file.path.rsplit('.').next().unwrap_or_default()
    } else {
        file.extension.as_str()
    }
    .to_lowercase();
    if download.mode == "audio" && extension == "webm" {
        return Some("audio/webm");
    }
    if download.mode == "audio" && extension == "mp4" {
        return Some("audio/mp4");
    }
    Some(match extension.as_str() {
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4v" | "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => return None,
    })
}

/// Downloads from an array or the store's `{id: download}` map,
/// newest id first either way. The store keys are the ids, so a
/// positive key wins over a missing, null or mismatched inner id;
/// duplicate positive ids collapse to the first row, since two
/// rows sharing an id would both drive the same shell job.
pub fn downloads_from_value(doc: &Value) -> Vec<Download> {
    let mut downloads: Vec<Download> = match doc.as_array() {
        Some(items) => items.iter().map(Download::from_value).collect(),
        None => doc
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(key, value)| {
                        let mut download = Download::from_value(value);
                        if let Ok(key_id) = key.parse::<i64>() {
                            if key_id > 0 {
                                download.id = key_id;
                            }
                        }
                        download
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };
    downloads.sort_by_key(|download| std::cmp::Reverse(download.id));
    let mut seen = HashSet::new();
    downloads.retain(|download| download.id <= 0 || seen.insert(download.id));
    downloads
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadSection {
    Active,
    Queued,
    Finished,
    Canceled,
}

/// Section membership from Downloads.vue: a started pause stays
/// active, an unstarted one queues; an interrupted download was
/// running, so it stays with the active rows until resumed or
/// canceled. Anything not listed is finished.
pub fn classify_download(download: &Download) -> DownloadSection {
    if core_view::is_active(&download.status, download.started) {
        DownloadSection::Active
    } else if core_view::is_queued(&download.status, download.started) {
        DownloadSection::Queued
    } else if core_view::is_cancelled(&download.status) {
        DownloadSection::Canceled
    } else {
        DownloadSection::Finished
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadSections {
    pub active: Vec<Download>,
    pub queued: Vec<Download>,
    pub finished: Vec<Download>,
    pub canceled: Vec<Download>,
}

pub fn partition_downloads(downloads: &[Download]) -> DownloadSections {
    let mut sections = DownloadSections::default();
    for download in downloads {
        match classify_download(download) {
            DownloadSection::Active => sections.active.push(download.clone()),
            DownloadSection::Queued => sections.queued.push(download.clone()),
            DownloadSection::Finished => sections.finished.push(download.clone()),
            DownloadSection::Canceled => sections.canceled.push(download.clone()),
        }
    }
    // `compareQueuedDownloads`: queue position (id when absent),
    // then id, so the shown order is the order moves swap within.
    sections.queued.sort_by_key(|download| {
        (
            core_view::queue_sort_key(download.queue_position, download.id),
            download.id,
        )
    });
    sections
}

/// One waiting row's place in the queue: 1-based position among the
/// waiting rows for the status text and whether it can move each
/// way. The stored `queuePosition` is only the sort key (a counter
/// that need not start at 1), so the position shown is the rank it
/// sorts to, as Downloads.vue passes `index + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueuePlace {
    pub position: i64,
    pub can_move_earlier: bool,
    pub can_move_later: bool,
}

/// Place of `queued[index]`, which must already be in queue order
/// ([`partition_downloads`]). A row that is not waiting (downloading,
/// a started pause, finished) or an index past the end has no place
/// and cannot move. Moving swaps the effective queue position
/// (`queuePosition`, else id) with the neighboring waiting row;
/// duplicate positions are renumbered by the move itself, so a
/// tied neighbor can still be swapped past.
pub fn queue_place(queued: &[Download], index: usize) -> QueuePlace {
    let none = QueuePlace {
        position: 0,
        can_move_earlier: false,
        can_move_later: false,
    };
    let Some(download) = queued.get(index) else {
        return none;
    };
    if !download.is_queue_pending() {
        return none;
    }
    let earlier = queued[..index]
        .iter()
        .rev()
        .find(|row| row.is_queue_pending());
    let later = queued[index + 1..]
        .iter()
        .find(|row| row.is_queue_pending());
    QueuePlace {
        position: queued[..=index]
            .iter()
            .filter(|row| row.is_queue_pending())
            .count() as i64,
        can_move_earlier: earlier.is_some(),
        can_move_later: later.is_some(),
    }
}

/// Core's view of one download for the completed-download filter
/// (`download_filters`): the fields the search, format and period
/// logic reads, nothing else.
fn core_download(download: &Download) -> opentubex_core::download_filters::Download {
    opentubex_core::download_filters::Download {
        id: download.id,
        title: download.title.clone(),
        files: download
            .files
            .iter()
            .map(|file| opentubex_core::download_filters::DownloadFile {
                title: Some(file.title.clone()),
                author: Some(file.author.clone()),
                extension: Some(file.extension.clone()),
                path: None,
            })
            .collect(),
        author: Some(download.author.clone()),
        destinations: download.destinations.clone(),
        destination: Some(download.destination.clone()),
        completed_at: download.completed_at_ms,
        size_bytes: download.size_bytes,
    }
}

/// `downloadFormats`: file extensions plus destination extensions,
/// lowercased and deduplicated in first-seen order, junk extensions
/// dropped. The logic is core's (`download_filters`).
pub fn download_formats(download: &Download) -> Vec<String> {
    opentubex_core::download_filters::download_formats(&core_download(download))
}

/// Start of the current week (Monday), month or year containing
/// `now_ms`, in UTC; the shell clock offset is not applied here. An
/// unknown period reads as the month, as in `downloadFilters.js`
/// and core's filter.
pub fn download_period_start_ms(now_ms: i64, period: &str) -> i64 {
    let day = now_ms.div_euclid(86_400_000);
    let start_day = match period {
        // 1970-01-01 was a Thursday; Monday is (day + 3) mod 7 back.
        "week" => day - (day + 3).rem_euclid(7),
        "year" => {
            let (year, _, _) = civil_from_days(day);
            days_from_civil(year, 1, 1)
        }
        _ => {
            let (year, month, _) = civil_from_days(day);
            days_from_civil(year, month, 1)
        }
    };
    start_day.saturating_mul(86_400_000)
}

/// `filterCompletedDownloads`: query over title and file
/// title/author, format, completion period, and the eight sort
/// orders with their id tie-breaks. Query, period and sort are
/// core's (`download_filters`, fuzzy per-term search like
/// `localSearch.js`); this screen only restricts the input to
/// completed rows, as the section it feeds shows the other
/// finished rows unfiltered after them.
pub fn filter_completed_downloads(
    downloads: &[Download],
    query: &str,
    format: &str,
    period: &str,
    sort: &str,
    now_ms: i64,
) -> Vec<Download> {
    let completed: Vec<&Download> = downloads
        .iter()
        .filter(|download| download.status == "completed")
        .collect();
    let core_downloads: Vec<_> = completed.iter().map(|d| core_download(d)).collect();
    // Core returns references into the mapped rows; map back by
    // address so duplicate ids keep their own row. `now_ms` clamps
    // to the JavaScript Date range core's period math assumes.
    let index_by_ptr: std::collections::HashMap<*const _, usize> = core_downloads
        .iter()
        .enumerate()
        .map(|(index, download)| (download as *const _, index))
        .collect();
    opentubex_core::download_filters::filter_completed_downloads(
        &core_downloads,
        &opentubex_core::download_filters::FilterOptions {
            query,
            format,
            period,
            sort,
        },
        now_ms.clamp(-8_640_000_000_000_000, 8_640_000_000_000_000),
    )
    .into_iter()
    .map(|download| completed[index_by_ptr[&(download as *const _)]].clone())
    .collect()
}

/// Format filter values (Downloads.vue `formatValues`): the empty
/// all-formats value first, then every completed download's formats
/// deduplicated and sorted. Other statuses never contribute.
pub fn download_format_filter_values(downloads: &[Download]) -> Vec<String> {
    let mut formats: Vec<String> = downloads
        .iter()
        .filter(|download| download.status == "completed")
        .flat_map(download_formats)
        .collect();
    formats.sort();
    formats.dedup();
    let mut values = vec![String::new()];
    values.extend(formats);
    values
}

/// Format filter label: all formats, else the uppercased extension.
pub fn download_format_filter_label(value: &str) -> String {
    if value.is_empty() {
        tr("Downloads.All Formats", "All formats")
    } else {
        value.to_uppercase()
    }
}

/// Date filter values with English fallbacks (Downloads.vue
/// `dateValues`/`dateNames`).
pub const DOWNLOAD_DATE_FILTERS: &[(&str, &str)] = &[
    ("", "Any Time"),
    ("week", "This Week"),
    ("month", "This Month"),
    ("year", "This Year"),
];

/// Localized date filter label; the const label is the fallback.
pub fn download_date_filter_label(value: &str, fallback: &str) -> String {
    let key = match value {
        "" => "Search Filters.Time.Any Time",
        "week" => "Search Filters.Time.This Week",
        "month" => "Search Filters.Time.This Month",
        "year" => "Search Filters.Time.This Year",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// Sort values with English fallbacks (Downloads.vue
/// `sortValues`/`sortNames`); `date-desc` is the default.
pub const DOWNLOAD_SORTS: &[(&str, &str)] = &[
    ("date-desc", "Newest first"),
    ("date-asc", "Oldest first"),
    ("title-asc", "Video title (A-Z)"),
    ("title-desc", "Video title (Z-A)"),
    ("channel-asc", "Author (A-Z)"),
    ("channel-desc", "Author (Z-A)"),
    ("size-desc", "Largest first"),
    ("size-asc", "Smallest first"),
];

/// Localized sort label; the const label is the fallback.
pub fn download_sort_label(value: &str, fallback: &str) -> String {
    let key = match value {
        "date-desc" => "Subscriptions.Newest First",
        "date-asc" => "Subscriptions.Oldest First",
        "title-asc" => "Playlist.Sort By.VideoTitleAscending",
        "title-desc" => "Playlist.Sort By.VideoTitleDescending",
        "channel-asc" => "Playlist.Sort By.AuthorAscending",
        "channel-desc" => "Playlist.Sort By.AuthorDescending",
        "size-desc" => "Downloads.Largest First",
        "size-asc" => "Downloads.Smallest First",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// Total size on disk; missing files do not count.
pub fn downloads_total_size(downloads: &[Download]) -> i64 {
    downloads
        .iter()
        .filter(|download| download.availability != "missing")
        .fold(0i64, |total, download| {
            total.saturating_add(download.size_bytes.unwrap_or(0).max(0))
        })
}

/// Bulk actions that currently do something, in menu order. Pausing
/// all leaves live recordings running, so they do not count.
pub fn download_bulk_actions(downloads: &[Download]) -> Vec<&'static str> {
    let mut actions = Vec::new();
    if downloads
        .iter()
        .any(|d| core_view::is_pausable(&d.status, d.live))
    {
        actions.push("pause-all");
    }
    if downloads.iter().any(|d| d.is_resumable()) {
        actions.push("resume-all");
    }
    if downloads.iter().any(|d| core_view::is_failed(&d.status)) {
        actions.push("retry-all");
    }
    if downloads
        .iter()
        .any(|d| core_view::is_clearable(&d.status, &d.availability))
    {
        actions.push("clear-failed");
    }
    actions
}

/// Row context the list supplies: queue place, a retry already in
/// flight, and the platform gates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadActionContext {
    pub can_move_earlier: bool,
    pub can_move_later: bool,
    pub retrying: bool,
    pub platform: DownloadPlatform,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadAction {
    pub id: &'static str,
    pub enabled: bool,
}

fn action(id: &'static str) -> DownloadAction {
    DownloadAction { id, enabled: true }
}

/// Row actions for one download, in DownloadRow's order. A live
/// recording stops instead of pausing; a finished download clears
/// from the list, and only deletes files through `remove-file`.
pub fn download_actions(
    download: &Download,
    context: DownloadActionContext,
) -> Vec<DownloadAction> {
    let mut actions = Vec::new();
    if download.is_controllable() {
        if download.is_queue_pending() {
            actions.push(DownloadAction {
                id: "move-earlier",
                enabled: context.can_move_earlier,
            });
            actions.push(DownloadAction {
                id: "move-later",
                enabled: context.can_move_later,
            });
        }
        if download.is_resumable() {
            actions.push(action("resume"));
        } else if download.is_recording() {
            actions.push(action("stop"));
        } else if !download.live {
            actions.push(action("pause"));
        }
        if download.has_log {
            actions.push(action("log"));
        }
        actions.push(action("cancel"));
        return actions;
    }
    if download.can_retry() {
        actions.push(DownloadAction {
            id: "retry",
            enabled: !context.retrying,
        });
    }
    if download.can_play(context.platform) {
        actions.push(action("play"));
        if !context.platform.ios {
            actions.push(action("queue"));
        }
    }
    if download.can_access_files(context.platform) {
        actions.push(action("open"));
        actions.push(action("remove-file"));
    }
    if download.has_log {
        actions.push(action("log"));
    }
    actions.push(action("clear"));
    actions
}

/// Localized download action button; the action id stays the
/// callback value.
pub fn download_action_label(action_id: &str) -> String {
    let (key, fallback) = match action_id {
        "pause" => ("Downloads.Pause Download", "Pause download"),
        "resume" => ("Downloads.Resume Download", "Resume download"),
        "stop" => ("Downloads.Stop Recording", "Stop recording"),
        "cancel" => ("Downloads.Cancel Download", "Cancel download"),
        "move-earlier" => ("Downloads.Move Earlier", "Move earlier"),
        "move-later" => ("Downloads.Move Later", "Move later"),
        "retry" => ("Downloads.Retry Download", "Retry download"),
        "play" => ("Downloads.Play Download", "Play download"),
        "queue" => ("Video.Add to Queue", "Add to queue"),
        "open" => ("Downloads.Show in Folder", "Show in Folder"),
        "remove-file" => ("Downloads.Remove File", "Remove file"),
        "log" => ("Downloads.Log.Show", "Show log"),
        "clear" => ("Downloads.Clear From List", "Clear from list"),
        "pause-all" => ("Downloads.Pause All", "Pause all"),
        "resume-all" => ("Downloads.Resume All", "Resume all"),
        "retry-all" => ("Downloads.Retry All", "Retry all"),
        "clear-failed" => (
            "Downloads.Clear Failed Canceled Skipped And Missing",
            "Clear failed, canceled, skipped and missing",
        ),
        _ => return action_id.to_owned(),
    };
    tr(key, fallback)
}

/// Decorative arrow beside a move label (DownloadRow's `arrow-up` /
/// `arrow-down`), drawn as the inline stroke icons elsewhere in the
/// web screens; other actions keep their text label alone.
pub fn download_move_icon_path(action_id: &str) -> Option<&'static str> {
    match action_id {
        "move-earlier" => Some("M8 13V3M4 6.5 8 2.5l4 4"),
        "move-later" => Some("M8 3v10M4 9.5l4 4 4-4"),
        _ => None,
    }
}

/// Decorative icon beside a labeled download button: the move
/// arrows, resume (row and bulk), the file actions this screen
/// runs itself (log, open, remove-file) and their
/// confirm/retry/cancel companions. `None` keeps the text label
/// alone.
pub fn download_action_icon_path(action_id: &str) -> Option<&'static str> {
    match action_id {
        "resume" | "resume-all" => Some("M5 3.5v9l8-4.5z"),
        "log" => Some("M4 2h5l3 3v9H4zM9 2v3h3M6.5 8h3M6.5 11h3"),
        "open" => {
            Some("M2 5a1 1 0 0 1 1-1h3l1.5 2H13a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z")
        }
        "remove-file" => Some("M3 4h10M6.5 4V2.5h3V4M4.5 4l.7 9h5.6l.7-9M6.8 6.5v4M9.2 6.5v4"),
        "retry-file" => Some("M13 8a5 5 0 1 1-1.5-3.5M13 2v3h-3"),
        "confirm" => Some("M3 8.5l3.5 3.5L13 4.5"),
        "dismiss" => Some("M4 4l8 8M12 4l-8 8"),
        _ => download_move_icon_path(action_id),
    }
}

/// The shell command for a row's file action, with the same
/// `{"id": …}` argument the pause/resume/cancel commands take.
/// `open` is Show in Folder, so it asks the shell for the folder;
/// without `folder` the shell opens the file itself. `None` for
/// every other action, and for a row without a real id: those
/// never reach the shell.
pub fn download_file_command(action_id: &str, id: i64) -> Option<(&'static str, Value)> {
    if id <= 0 {
        return None;
    }
    let (command, args) = match action_id {
        "log" => ("ytdlp_download_log", serde_json::json!({ "id": id })),
        "open" => (
            "ytdlp_download_open",
            serde_json::json!({ "id": id, "folder": true }),
        ),
        "remove-file" => (
            "ytdlp_download_remove_file",
            serde_json::json!({ "id": id }),
        ),
        _ => return None,
    };
    Some((command, args))
}

/// A shell reply carrying an `error` message, capped like the
/// invoke error line. Such a reply is a failure however the rest
/// of it is shaped; reading it as success would claim a resume,
/// folder open or file removal that never happened.
pub fn download_reply_error(reply: &Value) -> Option<String> {
    let error = reply.get("error")?.as_str()?.trim();
    (!error.is_empty()).then(|| {
        if error.chars().count() > 300 {
            format!("{}…", error.chars().take(300).collect::<String>())
        } else {
            error.to_owned()
        }
    })
}

/// The shell command resuming one paused or interrupted download,
/// with the same `{"id": …}` argument the pause/cancel and file
/// commands take. `None` for a row without a real id.
pub fn download_resume_command(id: i64) -> Option<(&'static str, Value)> {
    (id > 0).then(|| ("ytdlp_download_resume", serde_json::json!({ "id": id })))
}

/// What a `ytdlp_download_resume` reply means for the row, said
/// honestly: the shell may only have queued the download behind
/// others, so a bare confirmation never claims it is downloading.
/// `Err` is the message for the row's error line (with its Retry
/// button): no such download, or still paused/interrupted.
pub fn download_resume_reply_text(reply: &Value) -> Result<String, String> {
    if let Some(error) = download_reply_error(reply) {
        return Err(error);
    }
    match reply {
        Value::Bool(false) | Value::Null => Err(tr(
            "Downloads.No Such Download",
            "The shell has no download with that id.",
        )),
        Value::Object(fields) => match fields.get("status").and_then(Value::as_str) {
            Some("queued") => Ok(match fields.get("queuePosition").and_then(Value::as_i64) {
                Some(position) if position > 0 => tr_format(
                    "Downloads.Queued Position",
                    "Queued, position {position}",
                    &[("position", &position.to_string())],
                ),
                _ => tr("Downloads.Queued", "Queued"),
            }),
            Some("preparing") => Ok(tr("Downloads.Preparing", "Preparing")),
            Some("downloading") => Ok(tr("Downloads.Downloading", "Downloading")),
            Some("processing") => Ok(tr("Downloads.Processing", "Processing")),
            Some("paused" | "pausing") => Err(tr(
                "Downloads.Still Paused",
                "The download is still paused.",
            )),
            Some("interrupted") => Err(tr(
                "Downloads.Still Interrupted",
                "The download is still interrupted.",
            )),
            // A finished row did not resume, whatever the reply
            // shape; claiming a request would strand the row with
            // Resume disabled and nothing running.
            Some("failed" | "cancelled" | "completed" | "skipped") => Err(tr(
                "Downloads.Resume Refused",
                "The download did not resume.",
            )),
            _ => Ok(resume_requested_text()),
        },
        _ => Ok(resume_requested_text()),
    }
}

fn resume_requested_text() -> String {
    tr(
        "Downloads.Resume Requested",
        "Resume requested. It continues when a download slot is free.",
    )
}

/// Log text from a `ytdlp_download_log` reply: the string itself,
/// a `lines` array, or a `log`/`text`/`output` field. `None` when
/// the shell reports no such download (`false`/`null`) or the reply
/// carries no log at all; an empty string is a real reply with
/// nothing recorded.
pub fn download_log_text(reply: &Value) -> Option<String> {
    // The shell caps its log at 200 lines; cap again here so a
    // reply of any shape cannot mount an unbounded text node. A
    // reply that is neither the log text nor an object carrying it
    // is unreadable (`None`), not an empty log: the row must not
    // report "no log recorded" for a reply it never understood.
    const MAX_LOG_CHARS: usize = 65_536;
    let text = match reply {
        Value::String(text) => Some(text.clone()),
        Value::Object(fields) => fields
            .get("lines")
            .and_then(Value::as_array)
            .and_then(|lines| {
                // A lines array holding non-strings is a reply this
                // row never understood, not an empty log.
                lines
                    .iter()
                    .map(Value::as_str)
                    .collect::<Option<Vec<_>>>()
                    .map(|lines| lines.join("\n"))
            })
            .or_else(|| {
                ["log", "text", "output"]
                    .iter()
                    .find_map(|key| fields.get(*key).and_then(Value::as_str))
                    .map(str::to_owned)
            }),
        _ => None,
    }?;
    Some(if text.chars().count() > MAX_LOG_CHARS {
        format!("{}…", text.chars().take(MAX_LOG_CHARS).collect::<String>())
    } else {
        text
    })
}

/// Whether the Tauri shell injected `window.__TAURI__.core.invoke`.
/// Its absence is the plain web build, where log/open/remove-file
/// are honestly unavailable instead of failing on click.
#[cfg(target_arch = "wasm32")]
fn download_shell_available() -> bool {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::JsValue;

    fn get(object: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(object, &JsValue::from_str(name))
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }
    leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| get(&window, "__TAURI__"))
        .and_then(|tauri| get(&tauri, "core"))
        .is_some_and(|core| get(&core, "invoke").is_some())
}

#[cfg(not(target_arch = "wasm32"))]
fn download_shell_available() -> bool {
    false
}

/// One shell-command invoke (download file actions, cast
/// discovery), replying with the shell's JSON value or its error
/// text. The plain web build never gets here (the buttons are
/// disabled), but answers honestly if it does.
#[cfg(not(target_arch = "wasm32"))]
fn invoke_shell_command(
    _command: &'static str,
    _args: Value,
    done: Box<dyn FnOnce(Result<Value, String>)>,
) {
    done(Err(
        "This needs the desktop app; the web build cannot do this.".to_owned(),
    ));
}

#[cfg(target_arch = "wasm32")]
fn invoke_shell_command(
    command: &'static str,
    args: Value,
    done: Box<dyn FnOnce(Result<Value, String>)>,
) {
    use leptos::web_sys::js_sys::{Function, Reflect, JSON};
    use wasm_bindgen::{JsCast, JsValue};

    fn get(object: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(object, &JsValue::from_str(name))
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }
    fn error_text(value: &JsValue) -> String {
        let text = value
            .as_string()
            .or_else(|| get(value, "message").and_then(|message| message.as_string()))
            .filter(|text| !text.is_empty())
            .or_else(|| {
                JSON::stringify(value)
                    .ok()
                    .and_then(|text| JsValue::from(text).as_string())
            })
            .unwrap_or_else(|| "The shell request failed.".to_owned());
        // Shell errors can echo a whole yt-dlp tail; the row only
        // needs the head of it, the log button has the rest.
        if text.chars().count() > 300 {
            format!("{}…", text.chars().take(300).collect::<String>())
        } else {
            text
        }
    }

    let Some(core) = leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| get(&window, "__TAURI__"))
        .and_then(|tauri| get(&tauri, "core"))
        .filter(|core| get(core, "invoke").is_some())
    else {
        done(Err(
            "This needs the desktop app; the web build cannot do this.".to_owned(),
        ));
        return;
    };
    let promise = JSON::parse(&args.to_string())
        .map_err(|error| error_text(&error))
        .and_then(|args| {
            let function = get(&core, "invoke")
                .and_then(|invoke| invoke.dyn_into::<Function>().ok())
                .ok_or_else(|| "The shell request failed.".to_owned())?;
            function
                .call2(&core, &JsValue::from_str(command), &args)
                .map_err(|error| error_text(&error))
        });
    let promise = match promise {
        Ok(promise) => promise,
        Err(message) => {
            done(Err(message));
            return;
        }
    };
    let Some(then) = get(&promise, "then").and_then(|value| value.dyn_into::<Function>().ok())
    else {
        done(Err("The shell request failed.".to_owned()));
        return;
    };
    let shared = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
    let ok_shared = shared.clone();
    let ok = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| {
        if let Some(done) = ok_shared.borrow_mut().take() {
            let reply = if value.is_undefined() || value.is_null() {
                Ok(Value::Null)
            } else {
                JSON::stringify(&value)
                    .ok()
                    .and_then(|text| JsValue::from(text).as_string())
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .ok_or_else(|| "The shell reply could not be read.".to_owned())
            };
            done(reply);
        }
        JsValue::UNDEFINED
    });
    let call_shared = shared.clone();
    let err = wasm_bindgen::closure::Closure::once_into_js(move |error: JsValue| {
        if let Some(done) = shared.borrow_mut().take() {
            done(Err(error_text(&error)));
        }
        JsValue::UNDEFINED
    });
    // A synchronous throw from `then` itself never reaches either
    // callback; without this the row would stay busy forever with
    // no error shown.
    if let Err(error) = then.call2(&promise, &ok, &err) {
        if let Some(done) = call_shared.borrow_mut().take() {
            done(Err(error_text(&error)));
        }
    }
}

/// Core's borrowed view of one download for the activity logic
/// (`download_activity`).
fn core_activity_download(download: &Download) -> opentubex_core::download_activity::Download<'_> {
    opentubex_core::download_activity::Download {
        status: &download.status,
        step: Some(&download.step),
        output: Some(&download.output),
        has_log: Some(download.has_log),
        live: Some(download.live),
        percent: Some(download.percent),
        speed: Some(&download.speed),
        eta: Some(&download.eta),
        step_started_at: download.step_started_at_ms.map(|ms| ms as f64),
    }
}

/// What a running download is doing, more precisely than its status
/// (`downloadActivityText`): yt-dlp retries and sleeps from its last
/// output line, the transfer step, or the post-processor name. The
/// decision is core's (`download_activity`, with the JavaScript
/// matchers' word boundaries and search past a malformed first
/// retry line); this screen only supplies the localized strings.
pub fn download_activity_text(download: &Download) -> String {
    use opentubex_core::download_activity::ActivityValue;
    opentubex_core::download_activity::download_activity_text(
        &core_activity_download(download),
        |key, value| match value {
            Some(ActivityValue::Attempt(attempt)) => tr_format(
                key,
                "Retrying after an error (attempt {attempt})…",
                &[("attempt", &attempt.to_string())],
            ),
            Some(ActivityValue::Seconds(seconds)) => {
                // The locale string names the placeholder {seconds},
                // where tr_count only fills {count}.
                tr_count(
                    key,
                    "Waiting {seconds} second… | Waiting {seconds} seconds…",
                    seconds,
                    &seconds.to_string(),
                )
                .replace("{seconds}", &seconds.to_string())
            }
            // Activity text never carries a time value; the transfer
            // line below owns that placeholder.
            Some(ActivityValue::Time(time)) => tr_format(key, "{time} left", &[("time", time)]),
            None => tr(
                key,
                match key {
                    "Downloads.Activity.Setting Up Tools" => "Setting up yt-dlp and FFmpeg…",
                    "Downloads.Activity.Solving Challenge" => "Solving YouTube's challenge…",
                    "Downloads.Activity.Fetching Info" => "Fetching video info…",
                    "Downloads.Activity.Downloading Video" => "Downloading video",
                    "Downloads.Activity.Downloading Audio" => "Downloading audio",
                    "Downloads.Activity.Fixing File" => "Fixing the media file…",
                    "Downloads.Activity.Merging" => "Merging video and audio…",
                    "Downloads.Activity.Converting Audio" => "Converting audio…",
                    "Downloads.Activity.Converting Video" => "Converting video…",
                    "Downloads.Activity.Embedding Subtitles" => "Embedding subtitles…",
                    "Downloads.Activity.Embedding Cover Art" => "Embedding cover art…",
                    "Downloads.Activity.Adding Metadata" => "Adding metadata…",
                    "Downloads.Activity.Fetching Segments" => "Fetching segments…",
                    "Downloads.Activity.Removing Segments" => "Removing segments…",
                    "Downloads.Activity.Splitting Chapters" => "Splitting chapters…",
                    "Downloads.Activity.Converting Subtitles" => "Converting subtitles…",
                    "Downloads.Activity.Converting Cover Art" => "Converting cover art…",
                    "Downloads.Activity.Joining Files" => "Joining files…",
                    "Downloads.Activity.Moving Files" => "Moving files…",
                    "Downloads.Activity.Saving" => "Saving…",
                    _ => "Processing",
                },
            ),
        },
    )
}

/// Whether the row keeps a second line for yt-dlp's output or the
/// transfer numbers (`hasDownloadDetailLine`, core's decision).
pub fn has_download_detail_line(download: &Download) -> bool {
    opentubex_core::download_activity::has_download_detail_line(&core_activity_download(download))
}

/// The line yt-dlp printed last, while progress does not show work.
pub fn download_output_line(download: &Download) -> &str {
    if has_download_detail_line(download) {
        &download.output
    } else {
        ""
    }
}

/// When the current phase started, for the elapsed time beside it.
/// Transfers show progress and remaining time instead.
pub fn download_activity_start(download: &Download) -> Option<i64> {
    opentubex_core::download_activity::download_activity_start(&core_activity_download(download))
        .map(|ms| ms as i64)
}

/// Progress with one decimal, as `formatDownloadPercent` renders it
/// in English; the shell localizes the decimal separator itself.
pub fn format_download_percent(percent: f64) -> String {
    let percent = core_row::progress_percentage(percent);
    format!("{:.1}%", (percent * 10.0).round() / 10.0)
}

/// A transfer's progress, speed and remaining time in one line.
/// Empty unless a plain (not live) transfer is running.
pub fn download_transfer_text(download: &Download) -> String {
    if download.status != "downloading" || download.live {
        return String::new();
    }
    let mut parts = vec![format_download_percent(download.percent)];
    if !download.speed.is_empty() {
        parts.push(download.speed.clone());
    }
    if !download.eta.is_empty() {
        parts.push(tr_format(
            "Downloads.Activity.Time Left",
            "{time} left",
            &[("time", &download.eta)],
        ));
    }
    parts.join(" • ")
}

/// A live recording's length and size so far.
pub fn recording_status_text(download: &Download) -> String {
    let mut parts = vec![tr("Downloads.Recording", "Recording")];
    if let Some(seconds) = download.recorded_seconds {
        parts.push(format_duration(seconds.floor() as i64));
    }
    if let Some(bytes) = download.recorded_bytes {
        parts.push(format_bytes(bytes));
    }
    parts.join(" • ")
}

/// The row's status line: recording or activity text first, then the
/// status itself. Completed and canceled rows say nothing, and an
/// unknown status reads as failed, as in DownloadRow. A waiting row
/// (queued, or paused before it ever started) keeps its queue
/// position beside the reason it waits, so queued and paused rows
/// stay distinct without hiding where they sit; a downloading or
/// started-paused row never claims a queue position.
pub fn download_status_text(download: &Download, queue_position: i64) -> String {
    if download.is_recording() {
        return recording_status_text(download);
    }
    let queued_position = (download.is_queue_pending() && queue_position > 0).then(|| {
        tr_format(
            "Downloads.Queued Position",
            "Queued, position {position}",
            &[("position", &queue_position.to_string())],
        )
    });
    let with_position = |text: String| match &queued_position {
        Some(position) => format!("{text} • {position}"),
        None => text,
    };
    // A stopped transfer keeps the progress it reached, so a paused
    // or interrupted row says how far it got before Resume.
    let with_percent = |download: &Download, text: String| {
        let percent = download.progress_percent();
        if percent > 0.0 && percent < 100.0 {
            format!("{text} • {}", format_download_percent(percent))
        } else {
            text
        }
    };
    let activity = download_activity_text(download);
    if !activity.is_empty() {
        return with_position(activity);
    }
    // Core picks the status key; this row only renders it, keeping
    // the queue position beside a waiting row and the reached
    // percent beside a stopped one. A started queued row claims no
    // position, so core only sees a position for a pending row.
    let key = core_row::status_text_key(
        &download.status,
        download.live,
        false,
        Some(&download.waiting_for),
        if download.is_queue_pending() {
            queue_position
        } else {
            0
        },
    );
    match key {
        // Live downloading is the recording line, handled above.
        None => recording_status_text(download),
        Some("") => String::new(),
        Some("Downloads.Queued Position") => {
            queued_position.unwrap_or_else(|| tr("Downloads.Queued", "Queued"))
        }
        Some("Downloads.Paused") => {
            with_position(with_percent(download, tr("Downloads.Paused", "Paused")))
        }
        Some("Downloads.Interrupted") => {
            with_percent(download, tr("Downloads.Interrupted", "Interrupted"))
        }
        Some(key) => {
            let fallback = match key {
                "Downloads.Waiting for Unmetered Network" => "Waiting for an unmetered network",
                "Downloads.Waiting for Charging" => "Waiting for a charger",
                "Downloads.Queued" => "Queued",
                "Downloads.Pausing" => "Pausing",
                "Downloads.Downloading" => "Downloading",
                "Downloads.Preparing" => "Preparing",
                "Downloads.Processing" => "Processing",
                "Downloads.Automatic Download Skipped" => "Skipped by automatic download filters",
                _ => "Download failed",
            };
            // Only a waiting row carries its position beside the
            // reason; the other keys here never queue-pend.
            if matches!(
                key,
                "Downloads.Waiting for Unmetered Network" | "Downloads.Waiting for Charging"
            ) {
                with_position(tr(key, fallback))
            } else {
                tr(key, fallback)
            }
        }
    }
}

/// The playlist video a controllable download is on, since the
/// progress bar restarts for each one.
pub fn download_current_video_text(download: &Download) -> String {
    if !download.is_controllable() || !download.retry_is_playlist {
        return String::new();
    }
    let video_ids: Vec<&str> = download
        .retry_video_ids
        .iter()
        .map(String::as_str)
        .collect();
    let index = core_row::current_video_index(
        download.playlist_index,
        &video_ids,
        Some(&download.current_video_id),
    );
    let count = if download.playlist_count != 0 {
        download.playlist_count
    } else {
        download.retry_video_ids.len() as i64
    };
    let mut parts = Vec::new();
    if index > 0 && count > 0 {
        parts.push(tr_format(
            "Downloads.Playlist Video Position",
            "Video {index} of {count}",
            &[("index", &index.to_string()), ("count", &count.to_string())],
        ));
    }
    if !download.current_title.is_empty() {
        parts.push(download.current_title.clone());
    }
    parts.join(" • ")
}

/// Android refused yt-dlp's native libraries (GrapheneOS), which no
/// yt-dlp update can fix.
pub fn is_blocked_native_code_error(error: &str) -> bool {
    let Some(rest) = error.split("couldn't map \"").nth(1) else {
        return false;
    };
    let Some((path, tail)) = rest.split_once("\" segment ") else {
        return false;
    };
    path.contains("/youtubedl-android/")
        && tail
            .split_once(": Permission denied")
            .is_some_and(|(segment, _)| {
                !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit())
            })
}

/// Whether updating or switching yt-dlp could help a failed download.
pub fn suggests_yt_dlp_update(error: &str) -> bool {
    error != "DOWNLOAD_STOPPED_UNEXPECTEDLY" && !is_blocked_native_code_error(error)
}

/// Application error codes become sentences; yt-dlp's own diagnostic
/// output passes through unchanged (`downloadErrorMessage`).
pub fn download_error_message(error: &str) -> String {
    let (key, fallback) = match error {
        "DOWNLOAD_EXPORT_FAILED" => ("Downloads.Export Failed", "Could not save the file"),
        "IOS_DOWNLOAD_FAILED" => ("Downloads.Download Failed", "Download failed"),
        "DOWNLOAD_STOPPED_UNEXPECTEDLY" => (
            "Downloads.Download Stopped Unexpectedly",
            "The download stopped unexpectedly.",
        ),
        "INVALID_MEDIA_URL" => ("Video.Invalid Media URL", "Invalid media URL"),
        _ if is_blocked_native_code_error(error) => (
            "Downloads.Native Code Blocked",
            "Android blocked yt-dlp from loading its native libraries.",
        ),
        _ => return error.to_owned(),
    };
    tr(key, fallback)
}

/// The row's error line. A completed playlist download carries an
/// error message when yt-dlp skipped videos, so it shows there too,
/// and an interrupted download shows why it stopped.
pub fn download_error_text(download: &Download) -> String {
    // Core decides whether the line shows and which coded key it
    // carries; `None` is the caller's formatted message below. An
    // empty message is also `None` in core, so it ends here first.
    if download.error_message.is_empty() {
        return String::new();
    }
    match core_row::error_text_key(
        &download.status,
        has_skipped_playlist_videos(download),
        Some(&download.error_message),
    ) {
        Some("") => String::new(),
        Some("Downloads.Insufficient Disk Space") => tr_format(
            "Downloads.Insufficient Disk Space",
            "Not enough disk space. About {required} is needed and {available} is available.",
            &[
                (
                    "required",
                    &format_bytes(download.estimated_size_bytes.unwrap_or(0)),
                ),
                (
                    "available",
                    &format_bytes(download.available_space_bytes.unwrap_or(0)),
                ),
            ],
        ),
        Some("Downloads.yt-dlp Not Found") => tr(
            "Downloads.yt-dlp Not Found",
            "yt-dlp was not found. Install it or set its path in Settings.",
        ),
        _ => download_error_message(&download.error_message),
    }
}

/// Whether some playlist videos were skipped, from the same error
/// message a completed download carries.
pub fn has_skipped_playlist_videos(download: &Download) -> bool {
    core_row::has_skipped_playlist_videos(&download.status, Some(&download.error_message))
}

/// Missing or partial files, for a completed download.
pub fn download_availability_text(download: &Download) -> String {
    match core_row::availability_text_key(&download.status, Some(&download.availability)) {
        "Downloads.Files Missing" => tr_count(
            "Downloads.Files Missing",
            "The downloaded files are no longer available on the filesystem.",
            download.destination_count,
            &download.destination_count.to_string(),
        ),
        "Downloads.Files Available" => tr_format(
            "Downloads.Files Available",
            "{available} of {total} downloaded files are available.",
            &[
                (
                    "available",
                    &download.available_destination_count.to_string(),
                ),
                ("total", &download.destination_count.to_string()),
            ],
        ),
        _ => String::new(),
    }
}

/// Disk-space warning while a download is still controllable.
pub fn download_space_warning_text(download: &Download) -> String {
    // Core shows the unknown-size warning only for a finite byte
    // count, so an absent count passes as NaN, as in the row port.
    match core_row::space_warning_key(
        &download.status,
        Some(&download.space_warning),
        download
            .available_space_bytes
            .map_or(f64::NAN, |available| available as f64),
    ) {
        "Downloads.Unknown Download Size" => tr_format(
            "Downloads.Unknown Download Size",
            "Download size is unknown. {available} is available on the destination filesystem.",
            &[(
                "available",
                &format_bytes(download.available_space_bytes.unwrap_or(0)),
            )],
        ),
        "Downloads.Disk Space Check Unavailable" => tr(
            "Downloads.Disk Space Check Unavailable",
            "Available disk space could not be checked before starting this download.",
        ),
        _ => String::new(),
    }
}

fn download_mode_label(mode: &str) -> String {
    match core_row::mode_label_key(mode) {
        "" => String::new(),
        key @ "Downloads.Video" => tr(key, "Video"),
        key @ "Downloads.Audio" => tr(key, "Audio"),
        key => tr(key, "Subtitles"),
    }
}

/// `downloadTemplateName`: a built-in template's label, or the name
/// of a custom `template:<name>`; anything else is unnamed.
pub fn download_template_name(template: &str) -> String {
    let (key, fallback) = match template {
        "video:best" => ("Downloads.Templates.Video Best", "Video - Best Quality"),
        "video:best:mp4" => return format!("{} (MP4)", download_template_name("video:best")),
        "video:1080" | "video:1080:mp4" | "video:720" | "video:720:mp4" | "video:480"
        | "video:480:mp4" => {
            let resolution = template
                .trim_start_matches("video:")
                .trim_end_matches(":mp4");
            let name = tr_format(
                "Downloads.Templates.Video Resolution",
                "Video - {resolution}",
                &[("resolution", &format!("{resolution}p"))],
            );
            return if template.ends_with(":mp4") {
                format!("{name} (MP4)")
            } else {
                name
            };
        }
        "audio:best" => ("Downloads.Templates.Audio Best", "Audio - Best Quality"),
        "audio:mp3" => {
            return tr_format(
                "Downloads.Templates.Audio Format",
                "Audio - {format}",
                &[("format", "MP3")],
            )
        }
        "subtitles:srt" => {
            return tr_format(
                "Downloads.Templates.Subtitles Format",
                "Subtitles - {format}",
                &[("format", "SRT")],
            )
        }
        "subtitles:vtt" => {
            return tr_format(
                "Downloads.Templates.Subtitles Format",
                "Subtitles - {format}",
                &[("format", "VTT")],
            )
        }
        _ => {
            return template
                .strip_prefix("template:")
                .unwrap_or_default()
                .to_owned()
        }
    };
    tr(key, fallback)
}

/// The full row summary: mode, template used, and size when known.
pub fn download_summary(download: &Download) -> String {
    let template = download_template_name(&download.template);
    [
        download_mode_label(&download.mode),
        if template.is_empty() {
            String::new()
        } else {
            tr_format(
                "Downloads.Template Used",
                "Template: {name}",
                &[("name", &template)],
            )
        },
        match download.size_bytes {
            Some(size) if size > 0 => format_bytes(size),
            _ => String::new(),
        },
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" • ")
}

/// The compact (phone) summary: formats or mode, then size, which a
/// zero size still shows.
pub fn download_compact_summary(download: &Download) -> String {
    let formats = download_formats(download)
        .iter()
        .map(|format| format.to_uppercase())
        .collect::<Vec<_>>()
        .join(", ");
    [
        if formats.is_empty() {
            download_mode_label(&download.mode)
        } else {
            formats
        },
        match download.size_bytes {
            Some(size) if size >= 0 => format_bytes(size),
            _ => String::new(),
        },
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" | ")
}

/// Destination paths, capped so a playlist download does not fill
/// the page, with how many more there are. Downloads from before
/// the file list was recorded only know their last file.
pub fn download_destinations(download: &Download) -> (Vec<String>, usize) {
    let all: Vec<String> = if download.destinations.is_empty() {
        if download.destination.is_empty() {
            Vec::new()
        } else {
            vec![download.destination.clone()]
        }
    } else {
        download.destinations.clone()
    };
    let hidden = core_row::hidden_destination_count(all.len());
    let visible = core_row::visible_destination_count(all.len());
    (all.into_iter().take(visible).collect(), hidden)
}

/// Core playback view of one web download. Lossy where the web
/// record carries less than core: no thumbnail/author id, and the
/// retry payload collapses to the external history id, so an
/// external download without one stays unplayable here exactly as
/// core's queue builder treats it.
pub fn core_playback_download(download: &Download) -> core_playback::Download {
    fn some(text: &str) -> Option<String> {
        (!text.is_empty()).then(|| text.to_owned())
    }
    core_playback::Download {
        id: download.id,
        status: download.status.clone(),
        mode: download.mode.clone(),
        title: some(&download.title),
        thumbnail: None,
        video_id: some(&download.video_id),
        playlist_id: some(&download.playlist_id),
        playlist_key: None,
        author: some(&download.author),
        author_id: None,
        retry_payload: download
            .has_retry_payload
            .then(|| core_playback::RetryPayload {
                external_url: some(&download.external_url),
                rss_feed_url: None,
                external_is_youtube: false,
                external_history_id: some(&download.external_history_id),
                start_seconds: None,
                end_seconds: None,
                has_sections_argument: false,
                global_sections: false,
            }),
        files: Some(
            download
                .files
                .iter()
                .map(|file| core_playback::DownloadFile {
                    video_id: some(&file.video_id),
                    path: some(&file.path),
                    extension: some(&file.extension),
                    title: some(&file.title),
                    author: some(&file.author),
                    author_id: None,
                    available: Some(file.available),
                    is_short: None,
                    duration: None,
                })
                .collect(),
        ),
    }
}

/// Whether Play All / Play from here may offer this download: core's
/// predicate, so the iOS extension list (including `m4v`) matches.
pub fn download_can_play_in_order(download: &Download, platform: DownloadPlatform) -> bool {
    core_playback::can_play_download(
        &core_playback_download(download),
        platform.android,
        platform.ios,
    )
}

/// One confirmed bulk action from select mode, carrying only the
/// visible selected ids in shown order. Removal sends ids, never
/// paths; the caller refreshes records and runs the shell batches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadsSelectionAction {
    AddToPlaylist(Vec<i64>),
    AddToQueue(Vec<i64>),
    RemoveFiles(Vec<i64>),
    ClearFromList(Vec<i64>),
}

/// Video ids a download can contribute to a playlist: its files'
/// ids, else its own. Retry ids are not downloaded files, so they
/// stay out.
pub fn download_playlist_video_ids(download: &Download) -> Vec<String> {
    let mut ids: Vec<String> = download
        .files
        .iter()
        .map(|file| file.video_id.clone())
        .filter(|id| !id.is_empty())
        .collect();
    if ids.is_empty() && !download.video_id.is_empty() {
        ids.push(download.video_id.clone());
    }
    ids
}

/// Whether this download may join a playlist from select mode.
pub fn download_can_save_in_playlist(download: &Download, hide_playlists: bool) -> bool {
    core_selection::can_save_download_in_playlist(
        hide_playlists,
        download.external_media,
        !download_playlist_video_ids(download).is_empty(),
        (!download.external_history_id.is_empty()).then_some(download.external_history_id.as_str()),
        false,
    )
}

/// Whether bulk remove-files may delete this download's files.
pub fn download_can_remove_files(download: &Download, platform: DownloadPlatform) -> bool {
    core_selection::can_remove_download_files(
        &download.status,
        !download.destination.is_empty() || !download.destinations.is_empty(),
        Some(download.availability.as_str()),
        download.imported,
        platform.capacitor,
    )
}

/// The Details Not Loaded banner state for a download prompt lookup:
/// `None` hides it, `Some(None)` shows it without a reason,
/// `Some(Some(reason))` shows the cleaned reason. Wraps core's
/// `download_lookup_error`; the ENOENT wording localizes here.
pub fn download_lookup_banner(
    has_formats: bool,
    live_status: Option<&str>,
    error: Option<&str>,
    no_formats_reason: Option<&str>,
) -> Option<Option<String>> {
    core_errors::download_lookup_error(has_formats, live_status, error, no_formats_reason, |key| {
        tr(key, "yt-dlp was not found")
    })
    .map(|reason| (!reason.is_empty()).then_some(reason))
}

/// Whether a size estimate may show beside a download choice:
/// custom arguments that change the streams hide it, container-only
/// arguments keep it. Classification only; never an allowlist.
pub fn download_size_estimate_visible(
    mode: &str,
    custom_arguments: &[Option<&str>],
    is_ios: bool,
) -> bool {
    mode != "subtitles" && !core_size::custom_argument_effects(custom_arguments, is_ios).streams
}

/// Details Not Loaded banner with Retry, for the download prompt
/// when the format lookup failed. Options stay usable upstream;
/// this only explains the missing sizes. `error` is
/// [`download_lookup_banner`]'s result.
#[component]
pub fn DownloadDetailsNotLoaded(
    #[prop(default = None)] error: Option<Option<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    error.map(|reason| {
        view! {
            <div class="downloadFileError" role="alert">
                <span>
                    {tr("Downloads.Details Not Loaded", "Details not loaded")}
                    {reason.map(|reason| format!(": {reason}"))}
                </span>
                {on_retry.map(|on_retry| {
                    view! {
                        <button
                            type="button"
                            class="downloadAction"
                            on:click=move |_| on_retry.run(())
                        >
                            {tr("Global.Retry", "Retry")}
                        </button>
                    }
                })}
            </div>
        }
    })
}

fn download_row(
    download: Download,
    place: Option<QueuePlace>,
    platform: DownloadPlatform,
    on_action: Option<Callback<(i64, String)>>,
    selection: Option<(RwSignal<core_selection::DownloadSelection>, Vec<i64>)>,
    play_from_here: Option<Callback<()>>,
) -> impl IntoView {
    let id = download.id;
    let channel = if core_view::is_completed(&download.status) {
        download.channel_name()
    } else {
        String::new()
    };
    let current_video = download_current_video_text(&download);
    let status = download_status_text(&download, place.map_or(0, |place| place.position));
    let output = download_output_line(&download).to_owned();
    let transfer = download_transfer_text(&download);
    let detail_line = has_download_detail_line(&download);
    let summary = download_summary(&download);
    let availability = download_availability_text(&download);
    let space_warning = download_space_warning_text(&download);
    let error = download_error_text(&download);
    let skipped = has_skipped_playlist_videos(&download);
    let title_truncated = download.title_truncated;
    let percent = download.progress_percent();
    let shows_progress = download.shows_progress();
    let indeterminate = download.progress_indeterminate();
    let (destinations, hidden_destinations) = download_destinations(&download);
    let actions = download_actions(
        &download,
        DownloadActionContext {
            can_move_earlier: place.is_some_and(|place| place.can_move_earlier),
            can_move_later: place.is_some_and(|place| place.can_move_later),
            retrying: false,
            platform,
        },
    );
    // Resume and log/open/remove-file run here against the shell
    // instead of the caller's callback, so the row owns their busy,
    // error and confirm states. On the plain web build there is no
    // shell: the buttons stay disabled and the page says why.
    let shell = download_shell_available();
    let busy = RwSignal::new(None::<&'static str>);
    let failure = RwSignal::new(None::<(&'static str, String)>);
    let confirming_remove = RwSignal::new(false);
    let log_text = RwSignal::new(None::<String>);
    let removed = RwSignal::new(false);
    let resumed = RwSignal::new(false);
    let file_status = RwSignal::new(String::new());
    let run_file_action = move |action_id: &'static str| {
        if busy.get_untracked().is_some() {
            return;
        }
        let Some((command, args)) = download_file_command(action_id, id) else {
            return;
        };
        busy.set(Some(action_id));
        failure.set(None);
        file_status.set(String::new());
        invoke_shell_command(
            command,
            args,
            Box::new(move |reply| {
                busy.set(None);
                match reply {
                    Err(message) => failure.set(Some((action_id, message))),
                    // A null reply confirms nothing: claiming the
                    // file opened or was removed would be a lie the
                    // row cannot take back.
                    Ok(Value::Bool(false) | Value::Null) => failure.set(Some((
                        action_id,
                        tr(
                            "Downloads.No Such Download",
                            "The shell has no download with that id.",
                        ),
                    ))),
                    Ok(reply) => match download_reply_error(&reply) {
                        Some(error) => failure.set(Some((action_id, error))),
                        None => match action_id {
                            "log" => match download_log_text(&reply) {
                                Some(text) => log_text.set(Some(
                                    Some(text)
                                        .filter(|text| !text.trim().is_empty())
                                        .unwrap_or_else(|| {
                                            tr("Downloads.Log.Empty", "No log was recorded.")
                                        }),
                                )),
                                None => failure.set(Some((
                                    action_id,
                                    tr(
                                        "Downloads.Log.Unreadable",
                                        "The shell reply could not be read.",
                                    ),
                                ))),
                            },
                            "open" => file_status.set(tr(
                                "Downloads.Opened In Folder",
                                "Opened in the file manager.",
                            )),
                            _ => {
                                removed.set(true);
                                file_status.set(tr("Downloads.File Removed", "File removed."));
                            }
                        },
                    },
                }
            }),
        );
    };
    let run_resume = move || {
        if busy.get_untracked().is_some() || resumed.get_untracked() {
            return;
        }
        let Some((command, args)) = download_resume_command(id) else {
            return;
        };
        busy.set(Some("resume"));
        failure.set(None);
        file_status.set(String::new());
        invoke_shell_command(
            command,
            args,
            Box::new(move |reply| {
                busy.set(None);
                match reply.and_then(|reply| download_resume_reply_text(&reply)) {
                    // The row snapshot still says paused/interrupted
                    // until the shell's next update, so the accepted
                    // state shows as its own status line and Resume
                    // stays disabled instead of offering a second run.
                    Ok(text) => {
                        resumed.set(true);
                        file_status.set(text);
                    }
                    Err(message) => failure.set(Some(("resume", message))),
                }
            }),
        );
    };
    let icon = |action_id: &'static str| {
        download_action_icon_path(action_id).map(|path| {
            view! {
                <svg
                    aria-hidden="true"
                    focusable="false"
                    width="16"
                    height="16"
                    viewBox="0 0 16 16"
                >
                    <path
                        d=path
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </svg>
            }
        })
    };
    let row_selection = selection.clone();
    let shown_ids = selection.as_ref().map(|(_, shown)| shown.clone());
    view! {
        <li
            class="downloadRow"
            on:click=move |event: leptos::ev::MouseEvent| {
                // In select mode a row click toggles, Shift extending
                // the range; the actions and checkbox stop their own
                // clicks from reaching here twice.
                if let (Some((selection, _)), Some(shown)) = (&row_selection, &shown_ids) {
                    if selection.get_untracked().is_selecting() {
                        selection.update(|selection| {
                            selection.remember_range_click(event.shift_key());
                            selection.toggle_row(id, shown);
                        });
                    }
                }
            }
        >
            {selection.map(|(selection, shown)| {
                view! {
                    <span
                        on:click=move |event: leptos::ev::MouseEvent| {
                            event.stop_propagation();
                            if selection.get_untracked().is_selecting() {
                                selection.update(|selection| {
                                    selection.remember_range_click(event.shift_key());
                                    selection.toggle_row(id, &shown);
                                });
                            }
                        }
                    >
                        <input
                            type="checkbox"
                            aria-label=tr("Downloads.Select Download", "Select download")
                            prop:checked=move || selection.get().is_selected(id)
                        />
                    </span>
                }
            })}
            <span class="downloadTitle">{download.title}</span>
            {(!channel.is_empty()).then(|| view! { <span>{channel}</span> })}
            {(!current_video.is_empty())
                .then(|| view! { <span class="downloadCurrentVideo">{current_video}</span> })}
            {(!status.is_empty())
                .then(|| view! { <span class="downloadStatus">{status}</span> })}
            {if !output.is_empty() {
                view! { <span class="downloadOutput">{output}</span> }.into_any()
            } else if detail_line && !transfer.is_empty() {
                view! { <span class="downloadTransfer">{transfer}</span> }.into_any()
            } else {
                view! { <span></span> }.into_any()
            }}
            {(!availability.is_empty())
                .then(|| view! { <span class="downloadAvailability">{availability}</span> })}
            {shows_progress.then(|| {
                // No value while indeterminate: a set value makes
                // assistive tech announce a percentage the transfer
                // does not have (preparing/processing/live).
                if indeterminate {
                    view! { <progress max="100" data-indeterminate=true></progress> }.into_any()
                } else {
                    view! {
                        <progress
                            max="100"
                            prop:value=percent
                            aria-valuetext=format_download_percent(percent)
                        >
                            {format_download_percent(percent)}
                        </progress>
                    }
                    .into_any()
                }
            })}
            {(!summary.is_empty()).then(|| view! { <span>{summary}</span> })}
            {(!space_warning.is_empty())
                .then(|| view! { <span class="downloadSpaceWarning">{space_warning}</span> })}
            {skipped.then(|| {
                view! {
                    <span class="downloadWarning">
                        {tr(
                            "Downloads.Some Videos Not Downloaded",
                            "Some videos in this playlist could not be downloaded.",
                        )}
                    </span>
                }
            })}
            {(!error.is_empty())
                .then(|| view! { <span class="downloadError">{error}</span> })}
            {title_truncated.then(|| {
                view! {
                    <span class="downloadWarning">
                        {tr(
                            "Downloads.File Name Shortened",
                            "The file name was shortened because the video title was too long.",
                        )}
                    </span>
                }
            })}
            {(!destinations.is_empty()).then(|| {
                view! {
                    <ul class="destinationList">
                        {destinations
                            .into_iter()
                            .map(|destination| view! { <li>{destination}</li> })
                            .collect_view()}
                        {(hidden_destinations > 0).then(|| {
                            view! {
                                <li>
                                    {tr_count(
                                        "Downloads.More Files",
                                        "{count} more files",
                                        hidden_destinations as i64,
                                        &hidden_destinations.to_string(),
                                    )}
                                </li>
                            }
                        })}
                    </ul>
                }
            })}
            <div
                class="downloadActions"
                on:click=move |event: leptos::ev::MouseEvent| event.stop_propagation()
            >
                {play_from_here.map(|play_from_here| {
                    view! {
                        <button
                            type="button"
                            class="downloadAction"
                            on:click=move |_| play_from_here.run(())
                        >
                            {tr("Downloads.Play From Here", "Play from here")}
                        </button>
                    }
                })}
                {actions
                    .into_iter()
                    .map(|action| {
                        let file_action = matches!(action.id, "log" | "open" | "remove-file");
                        let shell_action = file_action || action.id == "resume";
                        let unavailable = tr(
                            "Downloads.File Actions Unavailable",
                            "Not available in the web build; this needs the desktop app.",
                        );
                        view! {
                            <button
                                type="button"
                                class="downloadAction"
                                title=if shell_action && !shell {
                                    unavailable
                                } else {
                                    String::new()
                                }
                                aria-busy=move || (busy.get() == Some(action.id)).to_string()
                                disabled=move || {
                                    if shell_action {
                                        !action.enabled
                                            || !shell
                                            || (file_action
                                                && download_file_command(action.id, id).is_none())
                                            || (action.id == "resume"
                                                && (download_resume_command(id).is_none()
                                                    || resumed.get()))
                                            || busy.get().is_some()
                                            || (removed.get() && action.id != "log")
                                    } else {
                                        !action.enabled
                                            || on_action.is_none()
                                            // No real id, no caller action:
                                            // id 0 would drive whichever
                                            // row the caller finds first.
                                            || id <= 0
                                            // A removed file cannot play
                                            // or queue any more.
                                            || (removed.get()
                                                && matches!(action.id, "play" | "queue"))
                                            // A resumed row no longer waits
                                            // in the queue, so it cannot move.
                                            || (resumed.get()
                                                && matches!(
                                                    action.id,
                                                    "move-earlier" | "move-later"
                                                ))
                                    }
                                }
                                on:click=move |_| {
                                    if action.id == "remove-file" {
                                        // Deleting the file asks first,
                                        // inline under the row.
                                        failure.set(None);
                                        confirming_remove.set(true);
                                    } else if action.id == "resume" {
                                        run_resume();
                                    } else if file_action {
                                        run_file_action(action.id);
                                    } else if let Some(on_action) = on_action {
                                        on_action.run((id, action.id.to_owned()));
                                    }
                                }
                            >
                                {icon(action.id)}
                                {move || {
                                    if busy.get() == Some(action.id) {
                                        tr("Downloads.Working", "Working…")
                                    } else {
                                        download_action_label(action.id)
                                    }
                                }}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            {move || {
                confirming_remove.get().then(|| {
                    view! {
                        <div class="downloadConfirm" role="group">
                            <span>
                                {tr(
                                    "Downloads.Remove File Confirm",
                                    "Remove the downloaded file from disk? This cannot be undone.",
                                )}
                            </span>
                            <button
                                type="button"
                                class="downloadAction"
                                disabled=move || busy.get().is_some()
                                on:click=move |_| {
                                    confirming_remove.set(false);
                                    run_file_action("remove-file");
                                }
                            >
                                {icon("confirm")}
                                {tr("Downloads.Remove File", "Remove file")}
                            </button>
                            <button
                                type="button"
                                class="downloadAction"
                                on:click=move |_| confirming_remove.set(false)
                            >
                                {icon("dismiss")}
                                {tr("Global.Cancel", "Cancel")}
                            </button>
                        </div>
                    }
                })
            }}
            {move || {
                failure.get().map(|(action_id, message)| {
                    view! {
                        <div class="downloadFileError" role="alert">
                            <span>{message}</span>
                            <button
                                type="button"
                                class="downloadAction"
                                disabled=move || busy.get().is_some()
                                on:click=move |_| {
                                    if action_id == "remove-file" {
                                        // A retry deletes too, so it
                                        // confirms again first.
                                        failure.set(None);
                                        confirming_remove.set(true);
                                    } else if action_id == "resume" {
                                        run_resume();
                                    } else {
                                        run_file_action(action_id);
                                    }
                                }
                            >
                                {icon("retry-file")}
                                {tr("Global.Retry", "Retry")}
                            </button>
                        </div>
                    }
                })
            }}
            {move || {
                let status = file_status.get();
                (!status.is_empty())
                    .then(|| view! { <span class="downloadStatus" role="status">{status}</span> })
            }}
            {move || {
                log_text.get().map(|text| {
                    view! {
                        <div class="downloadLogPanel">
                            <pre class="downloadLog">{text}</pre>
                            <button
                                type="button"
                                class="downloadAction"
                                on:click=move |_| log_text.set(None)
                            >
                                {icon("dismiss")}
                                {tr("Downloads.Log.Hide", "Hide log")}
                            </button>
                        </div>
                    }
                })
            }}
        </li>
    }
}

/// Select-mode toolbar: select-all (mixed when partial), the live
/// visible-selected count, core's toolbar actions, the overflow
/// Clear From List, Done, and the inline confirmation the two
/// destructive actions ask first. Actions carry only visible
/// selected ids; hidden-by-filter selections never execute.
fn download_selection_toolbar(
    selection: RwSignal<core_selection::DownloadSelection>,
    confirming: RwSignal<Option<DownloadsSelectionAction>>,
    visible_finished: Memo<Vec<Download>>,
    platform: DownloadPlatform,
    hide_playlists: bool,
    has_trash: bool,
    on_selection_action: Option<Callback<DownloadsSelectionAction>>,
) -> impl IntoView {
    move || {
        if !selection.get().is_selecting() {
            return view! { <div></div> }.into_any();
        }
        let rows = visible_finished.get();
        let shown_ids: Vec<i64> = rows.iter().map(|d| d.id).collect();
        let selected = selection.get();
        let visible_selected = selected.visible_selected_ids(&shown_ids);
        let count = visible_selected.len();
        let all_shown = selected.all_shown_selected(&shown_ids);
        let chosen: Vec<&Download> = rows
            .iter()
            .filter(|d| visible_selected.contains(&d.id))
            .collect();
        let toolbar = core_selection::selection_toolbar(
            hide_playlists,
            platform.ios,
            shown_ids.len(),
            count,
            chosen
                .iter()
                .any(|d| download_can_save_in_playlist(d, hide_playlists)),
            chosen
                .iter()
                .any(|d| download_can_play_in_order(d, platform)),
            chosen
                .iter()
                .any(|d| download_can_remove_files(d, platform)),
            false,
        );
        let dispatch = move |action: DownloadsSelectionAction| {
            if let Some(on_selection_action) = on_selection_action {
                on_selection_action.run(action);
            }
        };
        let action_buttons = toolbar
            .actions
            .into_iter()
            .map(|(action, enabled)| {
                let ids = visible_selected.clone();
                let fallback = match action {
                    core_selection::SelectionAction::AddToPlaylist => "Add to playlist",
                    core_selection::SelectionAction::AddToQueue => "Add to queue",
                    core_selection::SelectionAction::RemoveFiles => "Remove files",
                };
                view! {
                    <button
                        type="button"
                        disabled=!enabled || on_selection_action.is_none()
                        on:click=move |_| match action {
                            core_selection::SelectionAction::AddToPlaylist => {
                                dispatch(DownloadsSelectionAction::AddToPlaylist(ids.clone()))
                            }
                            core_selection::SelectionAction::AddToQueue => {
                                dispatch(DownloadsSelectionAction::AddToQueue(ids.clone()))
                            }
                            core_selection::SelectionAction::RemoveFiles => {
                                confirming.set(Some(DownloadsSelectionAction::RemoveFiles(
                                    ids.clone(),
                                )))
                            }
                        }
                    >
                        {tr(action.label_key(), fallback)}
                    </button>
                }
            })
            .collect_view();
        let clear_ids = visible_selected.clone();
        let confirm_view = confirming.get().map(|pending| {
            let (question, confirm_label) = match &pending {
                DownloadsSelectionAction::RemoveFiles(ids) => {
                    let candidates: Vec<core_selection::RemovalCandidate<'_>> = rows
                        .iter()
                        .filter(|d| ids.contains(&d.id))
                        .map(|d| core_selection::RemovalCandidate {
                            id: d.id,
                            title: &d.title,
                            can_remove_files: download_can_remove_files(d, platform),
                        })
                        .collect();
                    let question = core_selection::removal_question(&candidates, has_trash);
                    let stays = question
                        .message_keys
                        .contains(&"Downloads.Downloads Without Removable Files Stay");
                    (
                        format!(
                            "{}{}",
                            tr(
                                question.title_key,
                                "Remove the selected files from disk?",
                            ),
                            if stays {
                                tr(
                                    "Downloads.Downloads Without Removable Files Stay",
                                    " Downloads without removable files stay in the list.",
                                )
                            } else {
                                String::new()
                            },
                        ),
                        tr(question.action_key, "Remove files"),
                    )
                }
                _ => (
                    tr(
                        core_selection::CLEARED_FILES_STAY_KEY,
                        "Clear the selected downloads from the list? Their files stay on this device.",
                    ),
                    tr(core_selection::CLEAR_FROM_LIST_KEY, "Clear from list"),
                ),
            };
            view! {
                <div class="downloadConfirm" role="group">
                    <span>{question}</span>
                    <button
                        type="button"
                        disabled=on_selection_action.is_none()
                        on:click=move |_| {
                            confirming.set(None);
                            dispatch(pending.clone());
                        }
                    >
                        {confirm_label}
                    </button>
                    <button type="button" on:click=move |_| confirming.set(None)>
                        {tr("Global.Cancel", "Cancel")}
                    </button>
                </div>
            }
        });
        view! {
            <div class="downloadsBulk" role="toolbar">
                <input
                    type="checkbox"
                    aria-label=tr(core_selection::SELECT_ALL_KEY, "Select all")
                    disabled=!toolbar.select_all_enabled
                    prop:checked=all_shown == core_selection::AllShownSelected::All
                    prop:indeterminate=all_shown == core_selection::AllShownSelected::Mixed
                    on:click=move |_| {
                        let shown: Vec<i64> =
                            visible_finished.get_untracked().iter().map(|d| d.id).collect();
                        selection.update(|selection| selection.toggle_all_shown(&shown));
                    }
                />
                <span aria-live="polite">
                    {tr_format(
                        core_selection::SELECTED_COUNT_KEY,
                        "{number} selected",
                        &[("number", &count.to_string())],
                    )}
                </span>
                {action_buttons}
                <details>
                    <summary>{tr(core_selection::MORE_OPTIONS_KEY, "More options")}</summary>
                    <button
                        type="button"
                        disabled=!toolbar.overflow_enabled || on_selection_action.is_none()
                        on:click=move |_| {
                            confirming.set(Some(DownloadsSelectionAction::ClearFromList(
                                clear_ids.clone(),
                            )))
                        }
                    >
                        {tr(core_selection::CLEAR_FROM_LIST_KEY, "Clear from list")}
                    </button>
                </details>
                <button
                    type="button"
                    on:click=move |_| {
                        confirming.set(None);
                        selection.update(|selection| {
                            selection.end();
                        });
                    }
                >
                    {tr(core_selection::DONE_KEY, "Done")}
                </button>
                {confirm_view}
            </div>
        }
        .into_any()
    }
}

/// Downloads: total size, bulk actions, and the Downloading / Queue
/// / Downloaded / Canceled sections. Completed rows filter by the
/// search box; other finished rows always show after them. An empty
/// list shows the empty state instead of the header.
#[component]
pub fn Downloads(
    #[prop(default = Vec::new())] downloads: Vec<Download>,
    #[prop(default = 0)] now_ms: i64,
    #[prop(default = DownloadPlatform::default())] platform: DownloadPlatform,
    #[prop(optional)] on_bulk: Option<Callback<String>>,
    #[prop(optional)] on_action: Option<Callback<(i64, String)>>,
    /// Play All / Play from here: the visible finished ids in shown
    /// order (Play from here sends the slice from its row). The
    /// caller refreshes records and runs core's play plan.
    #[prop(optional)]
    on_play_downloads: Option<Callback<Vec<i64>>>,
    /// Confirmed select-mode bulk actions, visible selected ids.
    #[prop(optional)]
    on_selection_action: Option<Callback<DownloadsSelectionAction>>,
    #[prop(default = false)] hide_playlists: bool,
    /// Whether remove-files can offer the trash; mobile is always
    /// permanent, so the caller leaves this false there.
    #[prop(default = false)]
    has_trash: bool,
) -> impl IntoView {
    if downloads.is_empty() {
        return view! {
            <section class="downloadsPage">
                <h2 class="page-title">{tr("Settings.Download Settings.Download Settings", "Downloads")}</h2>
                <p role="status">{tr("Downloads.No Downloads", "No downloads yet")}</p>
                <p>
                    {tr(
                        "Downloads.No Downloads Description",
                        "Downloads you start will appear here.",
                    )}
                </p>
            </section>
        }
        .into_any();
    }
    let (query, set_query) = signal(String::new());
    let (show_filters, set_show_filters) = signal(false);
    let (format_filter, set_format_filter) = signal(String::new());
    let (date_filter, set_date_filter) = signal(String::new());
    let (sort_order, set_sort_order) = signal("date-desc".to_owned());
    let format_values = download_format_filter_values(&downloads);
    let total = format_bytes(downloads_total_size(&downloads));
    let bulk = download_bulk_actions(&downloads);
    let sections = partition_downloads(&downloads);
    let finished = sections.finished.clone();
    let has_completed = finished.iter().any(|d| d.status == "completed");
    let selection = RwSignal::new(core_selection::DownloadSelection::new());
    let confirming = RwSignal::new(None::<DownloadsSelectionAction>);
    // The one visible-finished list Play All, Play from here and
    // select mode all read: completed rows filtered and sorted,
    // then the other finished rows, as upstream shows them.
    let visible_finished = {
        let finished = finished.clone();
        Memo::new(move |_| {
            let mut rows = filter_completed_downloads(
                &finished,
                &query.get(),
                &format_filter.get(),
                &date_filter.get(),
                &sort_order.get(),
                now_ms,
            );
            rows.extend(
                finished
                    .iter()
                    .filter(|download| download.status != "completed")
                    .cloned(),
            );
            rows
        })
    };
    // Select mode ends itself when its downloads leave the finished
    // list, as upstream does.
    {
        let finished_ids: Vec<i64> = finished.iter().map(|d| d.id).collect();
        Effect::new(move |_| {
            let _ = visible_finished.get();
            if selection.get_untracked().should_end(&finished_ids) {
                selection.update(|selection| {
                    selection.end();
                });
                confirming.set(None);
            }
        });
    }
    let queued_rows: Vec<(Download, QueuePlace)> = sections
        .queued
        .iter()
        .enumerate()
        .map(|(index, download)| (download.clone(), queue_place(&sections.queued, index)))
        .collect();
    let section = |title: String, rows: Vec<Download>| {
        (!rows.is_empty()).then(|| {
            view! {
                <section class="downloadSection">
                    <h3>{title}</h3>
                    <ul>
                        {rows
                            .into_iter()
                            .map(|download| download_row(download, None, platform, on_action, None, None))
                            .collect_view()}
                    </ul>
                </section>
            }
        })
    };
    view! {
        <section
            class="downloadsPage"
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                if event.key() == "Escape"
                    && selection
                        .try_update(|selection| selection.escape())
                        .unwrap_or(false)
                {
                    confirming.set(None);
                    event.prevent_default();
                }
            }
        >
            <h2 class="page-title">{tr("Settings.Download Settings.Download Settings", "Downloads")}</h2>
            <p>{tr_format("Downloads.Total Size", "Total Size: {size}", &[("size", &total)])}</p>
            {(!download_shell_available()
                && downloads.iter().any(|download| {
                    download.has_log
                        || download.can_access_files(platform)
                        || download.is_resumable()
                }))
            .then(|| {
                view! {
                    <p class="downloadShellNote" role="status">
                        {tr(
                            "Downloads.File Actions Unavailable Note",
                            "Resume, Show log, Show in Folder and Remove file need the \
                             desktop app and are not available in the web build.",
                        )}
                    </p>
                }
            })}
            <div class="downloadsBulk">
                {bulk
                    .into_iter()
                    .map(|action| {
                        // Bulk resume fans out to the shell, so the
                        // plain web build disables it like the row's.
                        let shell_bulk = action == "resume-all";
                        let icon = download_action_icon_path(action).map(|path| {
                            view! {
                                <svg
                                    aria-hidden="true"
                                    focusable="false"
                                    width="16"
                                    height="16"
                                    viewBox="0 0 16 16"
                                >
                                    <path
                                        d=path
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="1.6"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                    />
                                </svg>
                            }
                        });
                        view! {
                            <button
                                title=if shell_bulk && !download_shell_available() {
                                    tr(
                                        "Downloads.File Actions Unavailable",
                                        "Not available in the web build; this needs the \
                                         desktop app.",
                                    )
                                } else {
                                    String::new()
                                }
                                disabled=on_bulk.is_none()
                                    || (shell_bulk && !download_shell_available())
                                on:click=move |_| {
                                    if let Some(on_bulk) = on_bulk {
                                        on_bulk.run(action.to_owned());
                                    }
                                }
                            >
                                {icon}
                                {download_action_label(action)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            {section(tr("Downloads.Downloading", "Downloading"), sections.active)}
            {(!queued_rows.is_empty()).then(|| {
                view! {
                    <section class="downloadSection">
                        <h3>{tr("Downloads.Queue", "Queue")}</h3>
                        <ul>
                            {queued_rows
                                .into_iter()
                                .map(|(download, place)| {
                                    download_row(download, Some(place), platform, on_action, None, None)
                                })
                                .collect_view()}
                        </ul>
                    </section>
                }
            })}
            {(!finished.is_empty()).then(|| {
                view! {
                    <section class="downloadSection">
                        <div class="downloadSectionHeading">
                            <h3>{tr("Downloads.Downloaded", "Downloaded")}</h3>
                            {move || {
                                let rows = visible_finished.get();
                                (!platform.ios
                                    && rows.iter().any(|d| {
                                        download_can_play_in_order(d, platform)
                                    }))
                                .then(|| {
                                    view! {
                                        <button
                                            type="button"
                                            disabled=on_play_downloads.is_none()
                                            on:click=move |_| {
                                                if let Some(on_play_downloads) =
                                                    on_play_downloads
                                                {
                                                    on_play_downloads.run(
                                                        visible_finished
                                                            .get_untracked()
                                                            .iter()
                                                            .map(|d| d.id)
                                                            .collect(),
                                                    );
                                                }
                                            }
                                        >
                                            {tr("User Playlists.Play all", "Play all")}
                                        </button>
                                    }
                                })
                            }}
                            <button
                                type="button"
                                aria-pressed=move || {
                                    selection.get().is_selecting().to_string()
                                }
                                on:click=move |_| {
                                    confirming.set(None);
                                    selection.update(|selection| {
                                        if selection.is_selecting() {
                                            selection.end();
                                        } else {
                                            selection.start();
                                        }
                                    });
                                }
                            >
                                {tr(core_selection::SELECT_KEY, "Select downloads")}
                            </button>
                            {has_completed.then(|| {
                                view! {
                                    <button
                                        aria-expanded=move || show_filters.get().to_string()
                                        on:click=move |_| {
                                            set_show_filters.update(|shown| *shown = !*shown)
                                        }
                                    >
                                        {tr("Search Filters.Search Filters", "Search Filters")}
                                    </button>
                                }
                            })}
                        </div>
                        {download_selection_toolbar(
                            selection,
                            confirming,
                            visible_finished,
                            platform,
                            hide_playlists,
                            has_trash,
                            on_selection_action,
                        )}
                        {move || {
                            (has_completed && show_filters.get()).then(|| {
                                let format_options = format_values.clone();
                                view! {
                                    <div class="downloadFilterPanel">
                                        <label>
                                            {tr(
                                                "Downloads.Search Completed",
                                                "Search completed downloads by title or channel",
                                            )}
                                            <input
                                                type="search"
                                                placeholder=tr("Search Bar.Search", "Search")
                                                prop:value=move || query.get()
                                                on:input=move |ev| {
                                                    set_query.set(event_target_value(&ev))
                                                }
                                            />
                                        </label>
                                        <div class="downloadFilters">
                                            <select
                                                aria-label=tr("Downloads.Format", "Format")
                                                on:change=move |ev| {
                                                    set_format_filter
                                                        .set(event_target_value(&ev))
                                                }
                                            >
                                                {format_options
                                                    .into_iter()
                                                    .map(|value| {
                                                        let label =
                                                            download_format_filter_label(&value);
                                                        let selected = value.clone();
                                                        view! {
                                                            <option
                                                                value=value
                                                                prop:selected=move || {
                                                                    format_filter.get() == selected
                                                                }
                                                            >
                                                                {label}
                                                            </option>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </select>
                                            <select
                                                aria-label=tr(
                                                    "Search Filters.Time.Time",
                                                    "Time",
                                                )
                                                on:change=move |ev| {
                                                    set_date_filter.set(event_target_value(&ev))
                                                }
                                            >
                                                {DOWNLOAD_DATE_FILTERS
                                                    .iter()
                                                    .map(|(value, label)| {
                                                        let label =
                                                            download_date_filter_label(value, label);
                                                        let selected = value.to_string();
                                                        view! {
                                                            <option
                                                                value=*value
                                                                prop:selected=move || {
                                                                    date_filter.get() == selected
                                                                }
                                                            >
                                                                {label}
                                                            </option>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </select>
                                            <select
                                                aria-label=tr("Global.Sort By", "Sort By")
                                                on:change=move |ev| {
                                                    set_sort_order.set(event_target_value(&ev))
                                                }
                                            >
                                                {DOWNLOAD_SORTS
                                                    .iter()
                                                    .map(|(value, label)| {
                                                        let label =
                                                            download_sort_label(value, label);
                                                        let selected = value.to_string();
                                                        view! {
                                                            <option
                                                                value=*value
                                                                prop:selected=move || {
                                                                    sort_order.get() == selected
                                                                }
                                                            >
                                                                {label}
                                                            </option>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </select>
                                        </div>
                                    </div>
                                }
                            })
                        }}
                        {move || {
                            let rows = visible_finished.get();
                            let no_matching = has_completed
                                && !rows.iter().any(|d| d.status == "completed");
                            let shown_ids: Vec<i64> =
                                rows.iter().map(|d| d.id).collect();
                            let selecting = selection.get().is_selecting();
                            view! {
                                <div>
                                    {no_matching.then(|| {
                                        view! {
                                            <p role="status">
                                                {tr(
                                                    "Downloads.No Matching Downloads",
                                                    "No Matching Downloads",
                                                )}
                                            </p>
                                        }
                                    })}
                                    <ul>
                                        {rows
                                            .into_iter()
                                            .enumerate()
                                            .map(|(index, download)| {
                                                let row_selection = selecting.then(|| {
                                                    (selection, shown_ids.clone())
                                                });
                                                let play_from_here = (!platform.ios
                                                    && download_can_play_in_order(
                                                        &download,
                                                        platform,
                                                    )
                                                    && on_play_downloads.is_some())
                                                .then(|| {
                                                    let ids: Vec<i64> =
                                                        shown_ids[index..].to_vec();
                                                    Callback::new(move |()| {
                                                        if let Some(on_play_downloads) =
                                                            on_play_downloads
                                                        {
                                                            on_play_downloads.run(ids.clone());
                                                        }
                                                    })
                                                });
                                                download_row(
                                                    download,
                                                    None,
                                                    platform,
                                                    on_action,
                                                    row_selection,
                                                    play_from_here,
                                                )
                                            })
                                            .collect_view()}
                                    </ul>
                                </div>
                            }
                        }}
                    </section>
                }
            })}
            {section(tr("Downloads.Canceled", "Canceled"), sections.canceled)}
        </section>
    }
    .into_any()
}

// --------------------------------------------------------------- casting
//
// Caller boundary: discovering receivers on the LAN, the Google
// Cast/FCast/DLNA sessions, relaying or muxing media for a TV, and
// polling receiver status are native/shell work (main/cast*.js,
// main/dlna*.js, Capacitor plugins); a browser page cannot do them.
// This section selects the source a receiver can play, merges the
// protocols' device lists, derives option and error states, turns
// a chosen control into the command the shell sends, and runs
// Google Cast/FCast discovery itself through the shell's
// `remote_cast_discover` command (unavailable, with a note, on
// the plain web build); choosing a listed receiver reports it
// to the caller, whose `remote_cast_start`/`remote_cast_stop`
// commands run that session like DLNA's.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastProtocol {
    Google,
    Fcast,
    Dlna,
}

impl CastProtocol {
    pub fn id(self) -> &'static str {
        match self {
            CastProtocol::Google => "google",
            CastProtocol::Fcast => "fcast",
            CastProtocol::Dlna => "dlna",
        }
    }

    /// Brand names, the same in every locale.
    pub fn name(self) -> &'static str {
        match self {
            CastProtocol::Google => "Google Cast",
            CastProtocol::Fcast => "FCast",
            CastProtocol::Dlna => "DLNA",
        }
    }
}

/// Enabled protocols in WatchCast's order.
pub fn cast_protocols(google: bool, fcast: bool, dlna: bool) -> Vec<CastProtocol> {
    [
        (google, CastProtocol::Google),
        (fcast, CastProtocol::Fcast),
        (dlna, CastProtocol::Dlna),
    ]
    .into_iter()
    .filter(|(enabled, _)| *enabled)
    .map(|(_, protocol)| protocol)
    .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CastOption {
    pub label: String,
    /// Empty for a status row or divider, which cannot be chosen.
    pub value: String,
    pub disabled: bool,
    pub active: bool,
    pub divider: bool,
}

impl CastOption {
    fn status(label: String) -> Self {
        Self {
            label,
            disabled: true,
            ..Default::default()
        }
    }

    fn divider() -> Self {
        Self {
            divider: true,
            ..Default::default()
        }
    }
}

/// One protocol controller's state as WatchCast sees it. For DLNA
/// the caller sets `casting` while busy or connected, matching the
/// `casting-change` the DLNA controller emits.
#[derive(Clone, Debug, PartialEq)]
pub struct CastProtocolState {
    pub protocol: CastProtocol,
    pub busy: bool,
    pub casting: bool,
    pub loading: bool,
    pub options: Vec<CastOption>,
}

impl CastProtocolState {
    pub fn is_active(&self) -> bool {
        self.busy || self.casting
    }
}

/// The first active protocol, in enabled order.
pub fn cast_active_protocol(states: &[CastProtocolState]) -> Option<CastProtocol> {
    states
        .iter()
        .find(|state| state.is_active())
        .map(|state| state.protocol)
}

/// A starting, casting or stopping protocol keeps the others
/// unavailable.
pub fn cast_protocol_disabled(states: &[CastProtocolState], protocol: CastProtocol) -> bool {
    states
        .iter()
        .any(|state| state.protocol != protocol && state.is_active())
}

/// Protocols a refresh-all actually refreshes: every enabled one
/// that is not disabled by another protocol's session.
pub fn cast_refresh_targets(states: &[CastProtocolState]) -> Vec<CastProtocol> {
    states
        .iter()
        .map(|state| state.protocol)
        .filter(|protocol| !cast_protocol_disabled(states, *protocol))
        .collect()
}

/// Whether a controller accepts a device refresh. Google Cast and
/// FCast also refuse while connected; DLNA refreshes its list even
/// then, but never twice at once.
pub fn cast_can_refresh(
    protocol: CastProtocol,
    loading: bool,
    casting: bool,
    disposed: bool,
) -> bool {
    !loading && !disposed && (protocol == CastProtocol::Dlna || !casting)
}

/// Whether any protocol has a live cast session. A starting
/// session (`busy`) does not count yet: the hold follows the
/// session the shell confirmed, so a failed start never takes
/// one, and a disconnect or error that clears `casting`
/// releases it.
pub fn cast_session_active(states: &[CastProtocolState]) -> bool {
    states.iter().any(|state| state.casting)
}

/// The shell command for one cast power-save transition.
pub fn cast_power_save_command(acquire: bool) -> &'static str {
    if acquire {
        "power_save_blocker_start"
    } else {
        "power_save_blocker_stop"
    }
}

/// The arguments for one cast power-save transition: the
/// `cast` holder, which the shell keys apart from the
/// window's playback hold, so stopping a cast never drops
/// a hold local playback still wants and pausing playback
/// never drops the cast's.
pub fn cast_power_save_args() -> Value {
    serde_json::json!({ "holder": "cast" })
}

/// The renderer's cast power-save hold: while a cast session is
/// live the machine relaying it must stay awake, the hold
/// Electron's cast managers took with `prevent-app-suspension`
/// (DLNA in `main/castIpc.js`, Google Cast/FCast in their
/// sessions). This tracks what was asked of the shell so each
/// transition invokes once: `sync` answers the command to send
/// (`Some(true)` acquire, `Some(false)` release), `settle`
/// records the shell's answer and answers the follow-up when
/// the wanted state moved while the invoke was in flight (a
/// stop during acquire releases as soon as the acquire lands;
/// a restart during release re-acquires). A failed invoke is
/// the caller's to show and never retries on its own, so a
/// shell without the blocker (the plain web build, mobile)
/// says so once instead of looping; the next cast toggle, or
/// `release` on unmount, asks again. Releasing a hold this
/// state never took answers `None`, so an idle watch page
/// never drops the local player's own hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CastPowerSaveHold {
    wanted: bool,
    held: bool,
    pending: Option<bool>,
    refused: Option<bool>,
}

impl CastPowerSaveHold {
    /// Whether the shell confirmed the hold is in force.
    pub fn held(&self) -> bool {
        self.held
    }

    /// Follows the cast session: acquire while one is live,
    /// release when none is.
    pub fn sync(&mut self, active: bool) -> Option<bool> {
        self.wanted = active;
        if self.refused == Some(active) {
            return None;
        }
        self.refused = None;
        if self.pending.is_some() || self.held == active {
            return None;
        }
        self.pending = Some(active);
        Some(active)
    }

    /// Records the shell's answer to a `sync` command; a
    /// success that lands after the wanted state moved answers
    /// the command that catches up.
    pub fn settle(&mut self, requested: bool, ok: bool) -> Option<bool> {
        if self.pending == Some(requested) {
            self.pending = None;
        }
        if !ok {
            self.refused = Some(requested);
            return None;
        }
        self.held = requested;
        if self.held != self.wanted {
            return self.sync(self.wanted);
        }
        None
    }

    /// Unmount: want the hold gone, retrying a release the
    /// shell refused earlier. An acquire still in flight
    /// settles into its release through `settle`.
    pub fn release(&mut self) -> Option<bool> {
        self.refused = None;
        self.sync(false)
    }
}

/// Keeps the shell's power-save blocker held while a cast
/// session is live on this watch page, releasing it when the
/// session stops, disconnects, or errors out of `casting`,
/// and on unmount. A refused hold is shown in the cast error
/// line, never swallowed and never dressed up as held: on the
/// plain web build the invoke itself answers that there is no
/// shell, and a mobile shell answers that the blocker is
/// desktop only. The shell keys this hold apart from the
/// window's playback hold (`cast_power_save_args`), so the
/// two never release each other.
pub fn watch_cast_power_save(states: RwSignal<Vec<CastProtocolState>>, error: RwSignal<String>) {
    use std::sync::{Arc, Mutex};

    fn request(hold: &Arc<Mutex<CastPowerSaveHold>>, error: RwSignal<String>, acquire: bool) {
        let hold = hold.clone();
        invoke_shell_command(
            cast_power_save_command(acquire),
            cast_power_save_args(),
            Box::new(move |reply| {
                let next = hold
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .settle(acquire, reply.is_ok());
                if let Err(message) = reply {
                    let message = format!(
                        "Cast power-save hold {}: {message}",
                        if acquire {
                            "unavailable"
                        } else {
                            "not released"
                        }
                    );
                    // After unmount the error line is gone with
                    // the page; the console still gets it.
                    if error.try_set(message.clone()).is_none() {
                        #[cfg(target_arch = "wasm32")]
                        if let Some(console) = leptos::web_sys::window().and_then(|window| {
                            use leptos::web_sys::js_sys::Reflect;
                            use wasm_bindgen::JsValue;
                            Reflect::get(&JsValue::from(window), &JsValue::from_str("console")).ok()
                        }) {
                            use leptos::web_sys::js_sys::{Function, Reflect};
                            use wasm_bindgen::{JsCast, JsValue};
                            if let Ok(log) = Reflect::get(&console, &JsValue::from_str("error"))
                                .and_then(|log| log.dyn_into::<Function>())
                            {
                                let _ = log.call1(&console, &JsValue::from_str(&message));
                            }
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = message;
                    }
                }
                if let Some(next) = next {
                    request(&hold, error, next);
                }
            }),
        );
    }

    let hold = Arc::new(Mutex::new(CastPowerSaveHold::default()));
    let effect_hold = hold.clone();
    Effect::new(move |_| {
        let active = states.with(|states| cast_session_active(states));
        let acquire = effect_hold
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sync(active);
        if let Some(acquire) = acquire {
            request(&effect_hold, error, acquire);
        }
    });
    on_cleanup(move || {
        let acquire = hold.lock().unwrap_or_else(|e| e.into_inner()).release();
        if let Some(acquire) = acquire {
            request(&hold, error, acquire);
        }
    });
}

#[derive(Clone, Debug, PartialEq)]
pub struct CastDeviceRow {
    pub protocol: CastProtocol,
    pub label: String,
    pub value: String,
    pub disabled: bool,
    pub active: bool,
}

/// Every protocol's devices in one list; dividers and the refresh
/// row stay out, and a protocol another session disables shows its
/// rows disabled.
pub fn cast_device_rows(states: &[CastProtocolState]) -> Vec<CastDeviceRow> {
    states
        .iter()
        .flat_map(|state| {
            let protocol_disabled = cast_protocol_disabled(states, state.protocol);
            state
                .options
                .iter()
                .filter(|option| !option.divider && option.value != "refresh")
                .map(move |option| CastDeviceRow {
                    protocol: state.protocol,
                    label: option.label.clone(),
                    value: option.value.clone(),
                    // A starting session (`busy`) locks its own
                    // rows too, so a second device cannot race the
                    // first start; the active row stays clickable
                    // while casting, which is how it stops.
                    disabled: option.disabled || protocol_disabled || state.busy,
                    active: option.active,
                })
        })
        .collect()
}

/// Phones list a single protocol directly and several as submenus;
/// an active protocol always lists directly. Returns the protocol
/// to list directly, or none for the submenu layout.
pub fn cast_mobile_direct_protocol(states: &[CastProtocolState]) -> Option<CastProtocol> {
    if let Some(active) = cast_active_protocol(states) {
        return Some(active);
    }
    if states.len() == 1 {
        return Some(states[0].protocol);
    }
    None
}

/// A format the player could hand to a receiver.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CastFormat {
    pub mime_type: String,
    pub url: String,
    pub height: i64,
    pub requires_separate_audio: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CastSource {
    pub url: String,
    pub content_type: String,
    pub height: i64,
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn is_mp4_mime(mime_type: &str) -> bool {
    let lower = mime_type.to_lowercase();
    lower == "video/mp4" || lower.starts_with("video/mp4;")
}

/// The type of an inline `data:` Cast manifest, if it is one.
pub fn inline_cast_manifest_type(url: &str) -> Option<&'static str> {
    let lower = url.to_lowercase();
    for manifest_type in [
        "application/dash+xml",
        "application/x-mpegurl",
        "application/vnd.apple.mpegurl",
    ] {
        for suffix in [",", ";charset=utf-8,"] {
            if lower.starts_with(&format!("data:{manifest_type}{suffix}")) {
                return Some(manifest_type);
            }
        }
    }
    None
}

/// Percent-decode as `decodeURIComponent` does: malformed escapes or
/// invalid UTF-8 are an error, `+` stays a plus.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// `selectCastSource`: a DASH/HLS manifest the Default Media
/// Receiver can load wins, else the tallest progressive MP4 with
/// H.264 (or no codec named). An inline DASH manifest without a
/// video adaptation set is audio-only and falls through.
pub fn select_cast_source(
    formats: &[CastFormat],
    manifest_url: Option<&str>,
    manifest_type: Option<&str>,
) -> Option<CastSource> {
    let progressive = formats
        .iter()
        .filter(|format| {
            !format.requires_separate_audio
                && is_mp4_mime(&format.mime_type)
                && is_http_url(&format.url)
                && (!format.mime_type.to_lowercase().contains("codecs=")
                    || format.mime_type.to_lowercase().contains("avc1"))
        })
        .max_by_key(|format| format.height);
    let inline_type = manifest_url.and_then(inline_cast_manifest_type);
    let mut manifest_has_video = true;
    if inline_type == Some("application/dash+xml") {
        let url = manifest_url.unwrap_or_default();
        let body = url.split_once(',').map_or("", |(_, body)| body);
        manifest_has_video = percent_decode(body).is_some_and(|decoded| {
            let lower = decoded.to_lowercase();
            lower.contains("mimetype=\"video/")
                || lower.contains("mimetype='video/")
                || lower.contains("contenttype=\"video\"")
                || lower.contains("contenttype='video'")
        });
    }
    if manifest_has_video {
        if let (Some(url), Some(content_type)) = (manifest_url, manifest_type) {
            if (is_http_url(url) || inline_type == Some(content_type))
                && matches!(
                    content_type,
                    "application/dash+xml"
                        | "application/x-mpegurl"
                        | "application/vnd.apple.mpegurl"
                )
            {
                return Some(CastSource {
                    url: url.to_owned(),
                    content_type: content_type.to_owned(),
                    height: 0,
                });
            }
        }
    }
    progressive.map(|format| CastSource {
        url: format.url.clone(),
        content_type: "video/mp4".to_owned(),
        height: format.height,
    })
}

/// DLNA source URLs: http(s), plus iOS's registered native media
/// scheme.
pub fn is_dlna_source_url(url: &str) -> bool {
    if is_http_url(url) {
        return true;
    }
    url.strip_prefix("capacitor://localhost/_opentubex_media/")
        .is_some_and(|id| {
            !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

/// `selectDlnaSource`: DLNA renderers need one URL with both video
/// and audio, so the tallest complete MP4.
pub fn select_dlna_source(formats: &[CastFormat]) -> Option<CastSource> {
    formats
        .iter()
        .filter(|format| {
            !format.requires_separate_audio
                && is_mp4_mime(&format.mime_type)
                && is_dlna_source_url(&format.url)
        })
        .max_by_key(|format| format.height)
        .map(|format| CastSource {
            url: format.url.clone(),
            content_type: "video/mp4".to_owned(),
            height: format.height,
        })
}

/// A yt-dlp format, for picking separate DLNA tracks the native
/// relay muxes without recompressing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DlnaTrackFormat {
    pub protocol: String,
    pub url: String,
    pub extension: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub height: i64,
    pub fps: i64,
    pub bitrate: i64,
    pub format_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DlnaTracks {
    pub url: String,
    pub audio_url: String,
    pub height: i64,
}

/// `selectDlnaTracks`: H.264 video (tallest, then fastest) plus AAC
/// audio (loudest, with `-drc` variants last). Both or nothing.
pub fn select_dlna_tracks(formats: &[DlnaTrackFormat]) -> Option<DlnaTracks> {
    let direct = |format: &DlnaTrackFormat| {
        matches!(format.protocol.as_str(), "http" | "https") && is_dlna_source_url(&format.url)
    };
    let video = formats
        .iter()
        .filter(|format| {
            direct(format)
                && format.extension == "mp4"
                && format.audio_codec == "none"
                && (format.video_codec.to_lowercase().starts_with("avc1")
                    || format.video_codec.to_lowercase().starts_with("h264"))
        })
        .max_by_key(|format| (format.height, format.fps))?;
    let audio = formats
        .iter()
        .filter(|format| {
            direct(format)
                && format.video_codec == "none"
                && format.extension == "m4a"
                && matches!(
                    format.audio_codec.to_lowercase().as_str(),
                    "mp4a.40.2" | "aac"
                )
        })
        .max_by_key(|format| (!format.format_id.ends_with("-drc"), format.bitrate))?;
    Some(DlnaTracks {
        url: video.url.clone(),
        audio_url: audio.url.clone(),
        height: video.height,
    })
}

/// The merged (separate-track) DLNA source wins only when it is
/// taller than the combined MP4, or there is no combined one.
pub fn dlna_preferred_source(
    combined: Option<CastSource>,
    merged: Option<CastSource>,
) -> Option<CastSource> {
    match (combined, merged) {
        (Some(combined), Some(merged)) => {
            if merged.height > combined.height {
                Some(merged)
            } else {
                Some(combined)
            }
        }
        (combined, merged) => merged.or(combined),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CastDevice {
    pub id: String,
    pub name: String,
}

/// The DLNA controller's options: stop while casting, then loading,
/// no devices, and no MP4 source in that order, else the devices.
/// Refresh is always offered.
pub fn dlna_cast_options(
    devices: &[CastDevice],
    loading: bool,
    busy: bool,
    casting_device_name: Option<&str>,
    has_source: bool,
) -> Vec<CastOption> {
    let mut options = Vec::new();
    if casting_device_name.is_some() {
        options.push(CastOption {
            label: tr("Video.Player.DLNA.Stop", "Stop casting"),
            value: "stop".to_owned(),
            disabled: busy,
            ..Default::default()
        });
        options.push(CastOption::divider());
    }
    if loading {
        options.push(CastOption::status(tr(
            "Theme Discovery.Loading",
            "Loading…",
        )));
    } else if devices.is_empty() {
        options.push(CastOption::status(tr(
            "Video.Player.DLNA.No Devices",
            "No DLNA devices found",
        )));
    } else if !has_source {
        options.push(CastOption::status(tr(
            "Video.Player.DLNA.No MP4 Source",
            "No compatible MP4 stream for this video",
        )));
    } else {
        options.extend(devices.iter().map(|device| CastOption {
            label: device.name.clone(),
            value: device.id.clone(),
            disabled: busy || casting_device_name.is_some(),
            active: casting_device_name == Some(device.name.as_str()),
            ..Default::default()
        }));
    }
    options.push(CastOption::divider());
    options.push(CastOption {
        label: tr("Theme Discovery.Refresh", "Refresh"),
        value: "refresh".to_owned(),
        ..Default::default()
    });
    options
}

/// Receiver playback status the shell polls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CastPlaybackStatus {
    pub current_time: f64,
    pub duration: f64,
    pub paused: bool,
    pub volume: f64,
    pub muted: bool,
    pub buffering: bool,
    pub active_track_ids: Vec<i64>,
}

/// The Google Cast/FCast controller's options. Connected, they are
/// the receiver controls; otherwise loading, no source, and no
/// devices in that order (the reverse of DLNA's last two), else the
/// devices as `device-<id>`.
#[allow(clippy::too_many_arguments)]
pub fn remote_cast_options(
    protocol: CastProtocol,
    devices: &[CastDevice],
    loading: bool,
    busy: bool,
    casting: bool,
    has_source: bool,
    is_live: bool,
    status: &CastPlaybackStatus,
    caption_labels: &[String],
) -> Vec<CastOption> {
    if casting {
        let mut options = vec![
            CastOption::status(format!(
                "{} / {}",
                format_duration(status.current_time.floor() as i64),
                format_duration(status.duration.floor() as i64)
            )),
            CastOption {
                label: if status.paused {
                    tr("Video.Player.Scroll Mini Player.Play", "Play")
                } else {
                    tr("Video.Player.Scroll Mini Player.Pause", "Pause")
                },
                value: if status.paused { "play" } else { "pause" }.to_owned(),
                disabled: busy,
                ..Default::default()
            },
            CastOption {
                label: tr("Video.Player.Google Cast.Rewind", "Rewind 10 seconds"),
                value: "rewind".to_owned(),
                disabled: busy || is_live,
                ..Default::default()
            },
            CastOption {
                label: tr("Video.Player.Google Cast.Forward", "Forward 10 seconds"),
                value: "forward".to_owned(),
                disabled: busy || is_live,
                ..Default::default()
            },
            CastOption {
                label: tr("KeyboardShortcutPrompt.Volume Down", "Volume down"),
                value: "volume-down".to_owned(),
                disabled: busy,
                ..Default::default()
            },
            CastOption {
                label: tr("KeyboardShortcutPrompt.Volume Up", "Volume up"),
                value: "volume-up".to_owned(),
                disabled: busy,
                ..Default::default()
            },
            CastOption {
                label: if status.muted {
                    tr("Video.Player.SponsorBlock.MuteToastUnmute", "Unmute")
                } else {
                    tr("Video.Player.SponsorBlock.MuteActionType", "Mute")
                },
                value: "mute".to_owned(),
                disabled: busy,
                ..Default::default()
            },
        ];
        if !caption_labels.is_empty() {
            options.push(CastOption::divider());
            options.push(CastOption {
                label: tr("Video.Player.Google Cast.Subtitles Off", "Subtitles off"),
                value: "caption-0".to_owned(),
                disabled: busy,
                active: status.active_track_ids.is_empty(),
                ..Default::default()
            });
            options.extend(
                caption_labels
                    .iter()
                    .enumerate()
                    .map(|(index, label)| CastOption {
                        label: label.clone(),
                        value: format!("caption-{}", index + 1),
                        disabled: busy,
                        active: status.active_track_ids.contains(&(index as i64 + 1)),
                        ..Default::default()
                    }),
            );
        }
        options.push(CastOption::divider());
        options.push(CastOption {
            label: tr(
                "Video.Player.Google Cast.Return",
                "Return to local playback",
            ),
            value: "stop".to_owned(),
            disabled: busy,
            ..Default::default()
        });
        return options;
    }
    let (no_source, no_devices) = if protocol == CastProtocol::Fcast {
        (
            tr(
                "Video.Player.FCast.No Source",
                "No compatible stream for FCast",
            ),
            tr("Video.Player.FCast.No Devices", "No FCast receivers found"),
        )
    } else {
        (
            tr(
                "Video.Player.Google Cast.No Source",
                "No compatible stream for Google Cast",
            ),
            tr(
                "Video.Player.Google Cast.No Devices",
                "No Google Cast devices found",
            ),
        )
    };
    let mut options = if loading {
        vec![CastOption::status(tr(
            "Theme Discovery.Loading",
            "Loading…",
        ))]
    } else if !has_source {
        vec![CastOption::status(no_source)]
    } else if devices.is_empty() {
        vec![CastOption::status(no_devices)]
    } else {
        devices
            .iter()
            .map(|device| CastOption {
                label: device.name.clone(),
                value: format!("device-{}", device.id),
                disabled: busy,
                ..Default::default()
            })
            .collect()
    };
    options.push(CastOption::divider());
    options.push(CastOption {
        label: tr("Theme Discovery.Refresh", "Refresh"),
        value: "refresh".to_owned(),
        disabled: loading || busy,
        ..Default::default()
    });
    options
}

#[derive(Clone, Debug, PartialEq)]
pub enum CastControl {
    Refresh,
    Stop,
    Play,
    Pause,
    Seek(f64),
    Volume(f64),
    Mute(bool),
    Caption(i64),
    Device(String),
}

/// What a chosen remote-cast option means, with seek and volume
/// clamped to the receiver's range. Unknown choices do nothing.
pub fn cast_control_for_choice(choice: &str, status: &CastPlaybackStatus) -> Option<CastControl> {
    Some(match choice {
        "refresh" => CastControl::Refresh,
        "stop" => CastControl::Stop,
        "play" => CastControl::Play,
        "pause" => CastControl::Pause,
        "rewind" | "forward" => {
            let delta = if choice == "forward" { 10.0 } else { -10.0 };
            let mut value = (status.current_time + delta).max(0.0);
            if status.duration > 0.0 {
                value = value.min(status.duration);
            }
            CastControl::Seek(value)
        }
        "volume-up" | "volume-down" => {
            let delta = if choice == "volume-up" { 0.1 } else { -0.1 };
            CastControl::Volume((status.volume + delta).clamp(0.0, 1.0))
        }
        "mute" => CastControl::Mute(!status.muted),
        _ => {
            if let Some(track) = choice.strip_prefix("caption-") {
                CastControl::Caption(track.parse().ok()?)
            } else if let Some(device) = choice.strip_prefix("device-") {
                CastControl::Device(device.to_owned())
            } else {
                return None;
            }
        }
    })
}

/// Startup stage or buffering line over the player, empty when the
/// receiver is simply playing.
pub fn cast_progress_label(
    stage: Option<&str>,
    casting: bool,
    buffering: bool,
    device_name: &str,
) -> String {
    match stage {
        Some("preparing") => tr(
            "Video.Player.Google Cast.Preparing Video",
            "Preparing video for casting…",
        ),
        Some("connecting") => tr_format(
            "Video.Player.Google Cast.Connecting",
            "Connecting to {device}…",
            &[("device", device_name)],
        ),
        Some("launching") => tr(
            "Video.Player.Google Cast.Starting Receiver",
            "Starting the Cast receiver…",
        ),
        Some("loading") => tr(
            "Video.Player.Google Cast.Loading Video",
            "Loading video on the receiver…",
        ),
        _ if casting && buffering => tr_format(
            "Video.Player.Google Cast.Buffering",
            "Buffering on {device}…",
            &[("device", device_name)],
        ),
        _ => String::new(),
    }
}

/// The toast for a failed Google Cast/FCast action: a known error
/// code becomes its sentence, else the shell's message with the IPC
/// wrapper stripped, else the plain failure.
pub fn cast_error_message(code: Option<&str>, message: &str) -> String {
    let known = code.and_then(|code| {
        let (key, fallback) = match code {
            "CAST_UNTRUSTED_CERTIFICATE" => (
                "Video.Player.Google Cast.Untrusted Receiver",
                "The receiver's certificate is not trusted. Use an authenticated Google Cast receiver.",
            ),
            "CAST_INVALID_AUTHENTICATION" => (
                "Video.Player.Google Cast.Invalid Authentication",
                "The receiver sent an invalid authentication response.",
            ),
            "CAST_AUTHENTICATION_DECLINED" => (
                "Video.Player.Google Cast.Authentication Declined",
                "The receiver declined authentication.",
            ),
            "CAST_AUDIO_ONLY" => (
                "Video.Player.Google Cast.Audio Only Receiver",
                "The receiver only supports audio casting.",
            ),
            "CAST_DISCONNECTED" => (
                "Video.Player.Google Cast.Disconnected",
                "Receiver disconnected.",
            ),
            "CAST_TIMEOUT" => (
                "Video.Player.Google Cast.Timeout",
                "Receiver did not respond.",
            ),
            "CAST_BUSY" => (
                "Video.Player.Google Cast.Busy",
                "Another window is already casting.",
            ),
            "CAST_NOT_AUTHORIZED" => (
                "Video.Player.Google Cast.Not Authorized",
                "Activate this window and try again.",
            ),
            "CAST_INVALID_REQUEST" => (
                "Video.Player.Google Cast.Invalid Request",
                "Invalid casting request.",
            ),
            "CAST_IPV4_REQUIRED" => (
                "Video.Player.Google Cast.IPv4 Required",
                "An IPv4 connection is required.",
            ),
            "CAST_LAUNCH_FAILED" => (
                "Video.Player.Google Cast.Launch Failed",
                "Could not start the receiver.",
            ),
            "CAST_LOAD_FAILED" => (
                "Video.Player.Google Cast.Load Failed",
                "Receiver could not load the video.",
            ),
            "CAST_CANCELLED" => (
                "Video.Player.Google Cast.Cancelled",
                "Casting was canceled.",
            ),
            "CAST_PRIVATE_NOT_AUTHORIZED" => (
                "Video.Player.Google Cast.Private Not Authorized",
                "Private media access was not approved.",
            ),
            "CAST_INVALID_SUBTITLES" => (
                "Video.Player.Google Cast.Invalid Subtitles",
                "Invalid casting subtitles.",
            ),
            "CAST_DISCOVERY_FAILED" => (
                "Video.Player.Google Cast.Discovery Failed",
                "Could not discover receivers.",
            ),
            _ => return None,
        };
        Some(tr(key, fallback))
    });
    let reason = known.unwrap_or_else(|| strip_ipc_error_prefix(message).to_owned());
    if reason.is_empty() {
        tr("Video.Player.Google Cast.Error", "Could not cast the video")
    } else {
        tr_format(
            "Video.Player.Google Cast.Error With Details",
            "Could not cast the video: {error}",
            &[("error", &reason)],
        )
    }
}

/// Electron wraps handler errors as
/// `Error invoking remote method '<name>': Error: <message>`.
fn strip_ipc_error_prefix(message: &str) -> &str {
    let Some(rest) = message.strip_prefix("Error invoking remote method '") else {
        return message;
    };
    let Some((_, rest)) = rest.split_once("': ") else {
        return message;
    };
    rest.strip_prefix("Error: ").unwrap_or(rest)
}

/// The toast for failed DLNA discovery: a denied local-network
/// permission keeps the shell's own explanation.
pub fn dlna_discovery_error_message(code: Option<&str>, message: &str) -> String {
    if code == Some("LOCAL_ACCESS_DENIED") && !message.is_empty() {
        message.to_owned()
    } else {
        tr("Video.Player.DLNA.Error", "Could not cast the video")
    }
}

/// What the picker can honestly show, in precedence order: the
/// plain web has no shell to discover with, a running search beats
/// a stale error, an error beats the empty list, and only then is
/// "nothing listed yet" the whole story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastPickerStatus {
    Unavailable,
    Loading,
    Error,
    Empty,
    Ready,
}

pub fn cast_picker_status(
    states: &[CastProtocolState],
    error: &str,
    shell_available: bool,
) -> CastPickerStatus {
    if !shell_available {
        CastPickerStatus::Unavailable
    } else if states.iter().any(|state| state.loading) {
        CastPickerStatus::Loading
    } else if !error.is_empty() {
        CastPickerStatus::Error
    } else if cast_device_rows(states).is_empty() {
        CastPickerStatus::Empty
    } else {
        CastPickerStatus::Ready
    }
}

/// Protocols a picker refresh may actually ask the shell about:
/// every enabled one not disabled by another protocol's session
/// and accepting a refresh (`cast_can_refresh`). DLNA discovery
/// is the caller's (`cast_discover`, with `cast_start`/
/// `cast_stop` for its session); Google Cast and FCast discovery
/// runs here through `remote_cast_discover`, and choosing a
/// listed receiver goes back to the caller for its
/// `remote_cast_start`/`remote_cast_stop` session.
pub fn cast_picker_refresh_targets(states: &[CastProtocolState]) -> Vec<CastProtocol> {
    cast_refresh_targets(states)
        .into_iter()
        .filter(|protocol| {
            states
                .iter()
                .find(|state| state.protocol == *protocol)
                .is_some_and(|state| {
                    cast_can_refresh(*protocol, state.loading, state.casting, false)
                })
        })
        .collect()
}

/// The shell command discovering one remote protocol's
/// receivers, with the `{protocol}` argument
/// `remote_cast_discover` takes (`google`/`fcast`, the
/// `CastProtocol::id` values). `None` for DLNA, which keeps its
/// own `cast_discover` command in the caller.
pub fn cast_discovery_command(protocol: CastProtocol) -> Option<(&'static str, Value)> {
    (protocol != CastProtocol::Dlna).then(|| {
        (
            "remote_cast_discover",
            serde_json::json!({ "protocol": protocol.id() }),
        )
    })
}

/// Device options from a `remote_cast_discover` reply
/// (`[{id, name}]`, sorted by name in the shell): rows without
/// an id are dropped, a missing name falls back to the id, and
/// duplicate ids collapse to the first. Rows are choosable:
/// the caller starts (or stops) the session for the chosen
/// receiver through the shell's remote cast commands.
pub fn cast_discovery_options(reply: &Value) -> Vec<CastOption> {
    let mut seen = HashSet::new();
    reply
        .as_array()
        .map(|devices| {
            devices
                .iter()
                .take(1000)
                .filter_map(|device| {
                    let id = device.get("id").and_then(Value::as_str)?;
                    // The id goes back to the shell as the
                    // receiver to start, under the same bound
                    // `cast_control_args` enforces.
                    if id.trim().is_empty()
                        || id.len() > 128
                        || id.chars().any(char::is_control)
                        || !seen.insert(id.to_owned())
                    {
                        return None;
                    }
                    let name = clean_line(
                        device
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                        200,
                    );
                    Some(CastOption {
                        label: if name.is_empty() {
                            clean_line(id, 200)
                        } else {
                            name
                        },
                        value: id.to_owned(),
                        disabled: false,
                        active: false,
                        divider: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Picker states with this screen's own discovery rounds folded
/// in: a remote protocol's loading flag and listed receivers
/// replace the caller's (which never discovers those), while
/// its busy/casting flags stay the caller's. The caller's
/// active receiver stays active in the merged list (and is
/// kept even if a later round no longer lists it), so its row
/// remains the way to stop that session. Protocols the caller
/// did not enable never appear.
pub fn cast_picker_states(
    states: &[CastProtocolState],
    discovered: &[CastProtocolState],
) -> Vec<CastProtocolState> {
    states
        .iter()
        .map(|state| {
            let mut merged = state.clone();
            if let Some(found) = discovered
                .iter()
                .find(|found| found.protocol == state.protocol)
            {
                merged.loading = found.loading;
                merged.options = found.options.clone();
                for active in state.options.iter().filter(|option| option.active) {
                    match merged
                        .options
                        .iter_mut()
                        .find(|option| option.value == active.value)
                    {
                        Some(option) => option.active = true,
                        None => merged.options.push(active.clone()),
                    }
                }
            }
            merged
        })
        .collect()
}

/// Decorative icon beside a labeled picker button, drawn as the
/// inline stroke icons elsewhere in the web screens.
pub fn cast_picker_icon_path(action: &str) -> Option<&'static str> {
    match action {
        "device" => Some("M2 3.5h12v8H2zM5.5 14h5M8 11.5V14"),
        "refresh" | "retry" => Some("M13 8a5 5 0 1 1-1.5-3.5M13 2v3h-3"),
        "play" => Some("M5 3.5v9l7-4.5z"),
        "pause" => Some("M5.5 3.5v9M10.5 3.5v9"),
        "volume" => Some("M2.5 6h2.5L8.5 3v10L5 10H2.5zM11 5.5a3.5 3.5 0 0 1 0 5"),
        "mute" => Some("M2.5 6h2.5L8.5 3v10L5 10H2.5zM11 6l3 4M14 6l-3 4"),
        _ => None,
    }
}

/// Cast device picker: every enabled protocol's rows in one list,
/// a refresh choice, and the last error when the shell reports one.
/// Choosing a row (or refreshing DLNA) reports
/// `(protocol id, value)` to the caller, whose shell commands
/// run that session; choosing the active row again stops it.
/// Google Cast and FCast refresh here through
/// `remote_cast_discover` and list what answered as choosable
/// rows. The plain web build says
/// casting is unavailable up front instead of failing on click,
/// a running search and a starting session say so, an error
/// offers retry through the same refresh path, and an
/// unsearched list is empty, never dressed up as "no devices
/// found" (that wording waits for a finished search).
#[component]
pub fn CastMenu(
    // Signals, not snapshots: the caller updates DLNA/session
    // state and its error line while this picker stays mounted,
    // and a snapshot prop would force the caller to remount the
    // picker on every such change, wiping the discovery rounds
    // below (and stranding their in-flight replies).
    #[prop(default = RwSignal::new(Vec::new()))] states: RwSignal<Vec<CastProtocolState>>,
    #[prop(default = RwSignal::new(String::new()))] error: RwSignal<String>,
    #[prop(optional)] on_choose: Option<Callback<(String, String)>>,
) -> impl IntoView {
    // Same shell probe the download file actions use; its absence
    // is the plain web build.
    let shell_available = download_shell_available();
    // This screen's Google Cast/FCast discovery rounds, local to
    // the picker for as long as it stays mounted; the receivers
    // are remembered in the shell either way.
    let discovered = RwSignal::new(Vec::<CastProtocolState>::new());
    let discovery_error = RwSignal::new(String::new());
    let searched = RwSignal::new(false);
    let refresh = Callback::new(move |_: ()| {
        if discovered.get_untracked().iter().any(|state| state.loading) {
            return;
        }
        // Targets from the caller's current states, not the ones
        // at mount: a session that started (or stopped) since
        // changes which protocols may refresh.
        let refresh_targets = cast_picker_refresh_targets(&states.get_untracked());
        searched.set(true);
        discovery_error.set(String::new());
        for protocol in &refresh_targets {
            let protocol = *protocol;
            let Some((command, args)) = cast_discovery_command(protocol) else {
                // DLNA refresh is the caller's command.
                if let Some(on_choose) = on_choose {
                    on_choose.run((protocol.id().to_owned(), "refresh".to_owned()));
                }
                continue;
            };
            discovered.update(|rounds| {
                match rounds.iter_mut().find(|state| state.protocol == protocol) {
                    Some(state) => state.loading = true,
                    None => rounds.push(CastProtocolState {
                        protocol,
                        busy: false,
                        casting: false,
                        loading: true,
                        options: Vec::new(),
                    }),
                }
            });
            invoke_shell_command(
                command,
                args,
                Box::new(move |reply| {
                    // try_*: the picker may have unmounted while
                    // the browse ran; its reply then has nowhere
                    // to land and must not touch a disposed signal.
                    let _ = discovered.try_update(|rounds| {
                        if let Some(state) =
                            rounds.iter_mut().find(|state| state.protocol == protocol)
                        {
                            state.loading = false;
                            if let Ok(reply) = &reply {
                                state.options = cast_discovery_options(reply);
                            }
                        }
                    });
                    if let Err(message) = reply {
                        // A failed browse is an error, never an
                        // empty list; both protocols failing
                        // keeps both messages.
                        let message = format!("{}: {message}", protocol.name());
                        let _ = discovery_error.try_update(|error| {
                            if error.is_empty() {
                                *error = message;
                            } else {
                                error.push_str("; ");
                                error.push_str(&message);
                            }
                        });
                    }
                }),
            );
        }
    });
    let icon = |action: &'static str| {
        cast_picker_icon_path(action).map(|path| {
            view! {
                <svg
                    aria-hidden="true"
                    focusable="false"
                    width="16"
                    height="16"
                    viewBox="0 0 16 16"
                >
                    <path
                        d=path
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </svg>
            }
        })
    };
    view! {
        <section class="castMenu">
            <h3>{tr("Video.Player.Cast", "Cast")}</h3>
            {move || {
                let caller_states = states.get();
                let caller_error = error.get();
                let combined = cast_picker_states(&caller_states, &discovered.get());
                let remote_error = discovery_error.get();
                let shown_error = if caller_error.is_empty() {
                    remote_error.clone()
                } else {
                    caller_error.clone()
                };
                let status = cast_picker_status(&combined, &shown_error, shell_available);
                let rows = cast_device_rows(&combined);
                let refreshing = combined.iter().any(|state| state.loading);
                let starting = combined.iter().any(|state| state.busy);
                let can_refresh = cast_picker_refresh_targets(&caller_states)
                    .iter()
                    .any(|protocol| *protocol != CastProtocol::Dlna || on_choose.is_some());
                let retry = status == CastPickerStatus::Error && can_refresh;
                if status == CastPickerStatus::Unavailable {
                    view! {
                        <p role="status">
                            {tr(
                                "Video.Player.Cast Unavailable",
                                "Casting is not available in the web build. \
                                 Use the desktop app to cast to a device on \
                                 your network.",
                            )}
                        </p>
                    }
                        .into_any()
                } else {
                    view! {
                        <div>
                            {(status == CastPickerStatus::Loading)
                                .then(|| {
                                    view! {
                                        <p role="status" aria-live="polite">
                                            {tr(
                                                "Video.Player.Cast Searching",
                                                "Searching for devices…",
                                            )}
                                        </p>
                                    }
                                })}
                            {starting
                                .then(|| {
                                    view! {
                                        <p role="status" aria-live="polite">
                                            {tr(
                                                "Video.Player.Cast Starting",
                                                "Starting cast…",
                                            )}
                                        </p>
                                    }
                                })}
                            {(!caller_error.is_empty())
                                .then(|| view! { <p role="alert">{caller_error.clone()}</p> })}
                            {(!remote_error.is_empty())
                                .then(|| view! { <p role="alert">{remote_error}</p> })}
                            {(status == CastPickerStatus::Empty && can_refresh)
                                .then(|| {
                                    view! {
                                        <p role="status">
                                            {if searched.get() {
                                                tr(
                                                    "Video.Player.Cast No Devices Found",
                                                    "No devices found. Refresh to \
                                                     search again.",
                                                )
                                            } else {
                                                tr(
                                                    "Video.Player.Cast Empty",
                                                    "No devices listed yet. Refresh to \
                                                     search your network.",
                                                )
                                            }}
                                        </p>
                                    }
                                })}
                            <ul>
                                {rows
                                    .into_iter()
                                    .map(|row| {
                                        let protocol = row.protocol.id().to_owned();
                                        let protocol_name = (row.protocol
                                            != CastProtocol::Dlna)
                                            .then(|| row.protocol.name());
                                        let value = row.value.clone();
                                        view! {
                                            <li>
                                                <button
                                                    disabled=row.disabled
                                                        || row.value.is_empty()
                                                        || on_choose.is_none()
                                                    aria-pressed=row.active
                                                    on:click=move |_| {
                                                        if let Some(on_choose) = on_choose {
                                                            on_choose.run((
                                                                protocol.clone(),
                                                                value.clone(),
                                                            ));
                                                        }
                                                    }
                                                >
                                                    {icon("device")}
                                                    {row.label}
                                                    {protocol_name
                                                        .map(|name| view! { <span>{name}</span> })}
                                                    {row.active.then(|| {
                                                        view! {
                                                            <span>
                                                                {tr(
                                                                    "Video.Player.DLNA.Stop",
                                                                    "Stop casting",
                                                                )}
                                                            </span>
                                                        }
                                                    })}
                                                </button>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                            <button
                                disabled=refreshing || !can_refresh
                                on:click=move |_| refresh.run(())
                            >
                                {icon(if retry { "retry" } else { "refresh" })}
                                {if retry {
                                    tr("Global.Retry", "Retry")
                                } else {
                                    tr("Theme Discovery.Refresh", "Refresh")
                                }}
                            </button>
                        </div>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

/// Receiver playback state from the shell's
/// `remote_cast_status` reply, for the connected Google Cast /
/// FCast session. Times are seconds, volume is 0..=1.
#[derive(Clone, Debug, PartialEq)]
pub struct CastMediaState {
    pub connected: bool,
    pub current_time: f64,
    pub duration: f64,
    pub paused: bool,
    pub buffering: bool,
    pub ended: bool,
    pub volume: f64,
    pub muted: bool,
}

/// Parse a `remote_cast_status` reply: an `{error}` reply is an
/// error with a bounded message, a disconnected receiver is
/// `Ok(None)`, and a connected one has its numbers clamped to
/// finite, non-negative values (volume to 0..=1). Missing or
/// mistyped fields read as zero/false, never as a guess.
pub fn cast_media_state_from_value(reply: &Value) -> Result<Option<CastMediaState>, String> {
    if let Some(error) = reply.get("error").filter(|error| !error.is_null()) {
        let cleaned: String = error
            .as_str()
            .unwrap_or_default()
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let bounded: String = cleaned.trim().chars().take(200).collect();
        if !bounded.is_empty() {
            return Err(bounded);
        }
        let code: String = reply
            .get("errorCode")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        return Err(if code.trim().is_empty() {
            "Cast status failed".to_owned()
        } else {
            format!("Cast status failed ({})", code.trim())
        });
    }
    if !reply.is_object() {
        return Err("Invalid cast status reply".to_owned());
    }
    if !flag(reply, "connected") {
        return Ok(None);
    }
    let non_negative = |key: &str| {
        reply
            .get(key)
            .and_then(Value::as_f64)
            .filter(|number| number.is_finite())
            .map_or(0.0, |number| number.max(0.0))
    };
    Ok(Some(CastMediaState {
        connected: true,
        current_time: non_negative("currentTime"),
        duration: non_negative("duration"),
        paused: flag(reply, "paused"),
        buffering: flag(reply, "buffering"),
        ended: flag(reply, "ended"),
        volume: non_negative("volume").min(1.0),
        muted: flag(reply, "muted"),
    }))
}

/// Arguments for the shell's `remote_cast_control` command, or
/// `None` when anything is out of bounds: only the Google Cast
/// and FCast protocols, a short control-free receiver id, a
/// whitelisted action, and a value of the shape that action
/// takes (none for play/pause, finite non-negative seconds for
/// seek, 0..=1 for volume, a bool for mute, a non-negative
/// integer track id for caption).
pub fn cast_control_args(
    protocol: &str,
    cast_id: &str,
    action: &str,
    value: Option<Value>,
) -> Option<Value> {
    if !matches!(protocol, "google" | "fcast")
        || cast_id.trim().is_empty()
        || cast_id.len() > 128
        || cast_id.chars().any(char::is_control)
    {
        return None;
    }
    let number = value.as_ref().and_then(Value::as_f64);
    let valid = match action {
        "play" | "pause" => value.is_none(),
        "seek" => number.is_some_and(|number| number.is_finite() && number >= 0.0),
        "volume" => number.is_some_and(|number| (0.0..=1.0).contains(&number)),
        "mute" => value.as_ref().is_some_and(Value::is_boolean),
        "caption" => value.as_ref().is_some_and(|value| {
            value.as_u64().is_some() || value.as_i64().is_some_and(|track| track >= 0)
        }),
        _ => false,
    };
    valid.then(|| {
        serde_json::json!({
            "protocol": protocol,
            "castId": cast_id,
            "action": action,
            "value": value,
        })
    })
}

/// Playback time as `m:ss`, or `h:mm:ss` from an hour up.
/// Negative and non-finite values read as zero.
pub fn cast_time_label(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds as u64
    } else {
        0
    };
    if total >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            total / 3600,
            total % 3600 / 60,
            total % 60
        )
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}

/// Playback controls for a connected cast receiver: position,
/// play/pause, ten-second seeks, mute and volume, reported to
/// the caller as `(action, value)` for its
/// `remote_cast_control` call. Renders nothing while no
/// receiver is connected; every control is disabled while a
/// command is in flight or no callback is wired.
#[component]
pub fn CastControls(
    #[prop(default = None)] state: Option<CastMediaState>,
    #[prop(default = false)] busy: bool,
    #[prop(optional)] on_control: Option<Callback<(String, Option<Value>)>>,
    #[prop(optional)] on_refresh: Option<Callback<()>>,
) -> impl IntoView {
    let icon = |action: &'static str| {
        cast_picker_icon_path(action).map(|path| {
            view! {
                <svg
                    aria-hidden="true"
                    focusable="false"
                    width="16"
                    height="16"
                    viewBox="0 0 16 16"
                >
                    <path
                        d=path
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </svg>
            }
        })
    };
    state.filter(|state| state.connected).map(|state| {
        let disabled = busy || on_control.is_none();
        let (play_action, play_label) = if state.paused {
            ("play", tr("Video.Player.Play", "Play"))
        } else {
            ("pause", tr("Video.Player.Pause", "Pause"))
        };
        let seek_target = |delta: f64| {
            let target = (state.current_time + delta).max(0.0);
            if state.duration > 0.0 {
                target.min(state.duration)
            } else {
                target
            }
        };
        let seek_back = seek_target(-10.0);
        let seek_forward = seek_target(10.0);
        let muted = state.muted;
        let mute_label = if muted {
            tr("Video.Player.Unmute", "Unmute")
        } else {
            tr("Video.Player.Mute", "Mute")
        };
        let volume_percent = (state.volume.clamp(0.0, 1.0) * 100.0).round() as i64;
        view! {
            <section class="castControls">
                <div class="castControlsRow">
                    <button
                        type="button"
                        disabled=disabled
                        aria-label=play_label
                        on:click=move |_| {
                            if let Some(on_control) = on_control {
                                on_control.run((play_action.to_owned(), None));
                            }
                        }
                    >
                        {icon(play_action)}
                    </button>
                    <button
                        type="button"
                        disabled=disabled
                        aria-label=tr(
                            "Video.Player.Seek Back",
                            "Seek back 10 seconds",
                        )
                        on:click=move |_| {
                            if let Some(on_control) = on_control {
                                on_control.run((
                                    "seek".to_owned(),
                                    Some(serde_json::json!(seek_back)),
                                ));
                            }
                        }
                    >
                        "-10"
                    </button>
                    <span class="castTime">
                        {format!(
                            "{} / {}",
                            cast_time_label(state.current_time),
                            cast_time_label(state.duration),
                        )}
                    </span>
                    <button
                        type="button"
                        disabled=disabled
                        aria-label=tr(
                            "Video.Player.Seek Forward",
                            "Seek forward 10 seconds",
                        )
                        on:click=move |_| {
                            if let Some(on_control) = on_control {
                                on_control.run((
                                    "seek".to_owned(),
                                    Some(serde_json::json!(seek_forward)),
                                ));
                            }
                        }
                    >
                        "+10"
                    </button>
                    {on_refresh.map(|on_refresh| {
                        view! {
                            <button
                                type="button"
                                disabled=busy
                                aria-label=tr(
                                    "Video.Player.Cast Refresh Status",
                                    "Refresh cast status",
                                )
                                on:click=move |_| on_refresh.run(())
                            >
                                {icon("refresh")}
                            </button>
                        }
                    })}
                </div>
                <div class="castControlsRow">
                    <button
                        type="button"
                        disabled=disabled
                        aria-label=mute_label
                        aria-pressed=muted
                        on:click=move |_| {
                            if let Some(on_control) = on_control {
                                on_control.run((
                                    "mute".to_owned(),
                                    Some(serde_json::json!(!muted)),
                                ));
                            }
                        }
                    >
                        {icon(if muted { "mute" } else { "volume" })}
                    </button>
                    <input
                        type="range"
                        min="0"
                        max="100"
                        step="1"
                        value=volume_percent.to_string()
                        disabled=disabled
                        aria-label=tr("Video.Player.Volume", "Volume")
                        on:change=move |ev| {
                            if let (Some(on_control), Ok(percent)) =
                                (on_control, event_target_value(&ev).parse::<f64>())
                            {
                                if percent.is_finite() {
                                    on_control.run((
                                        "volume".to_owned(),
                                        Some(serde_json::json!(
                                            percent.clamp(0.0, 100.0) / 100.0
                                        )),
                                    ));
                                }
                            }
                        }
                    />
                </div>
            </section>
        }
    })
}

// ----------------------------------------------------------- removed videos

/// Status filter values from RemovedVideos.vue.
pub const REMOVED_STATUSES: &[&str] = &[
    "",
    "deleted",
    "private",
    "unlisted",
    "unavailable",
    "unverified",
];

pub fn removed_status_label(status: &str) -> String {
    let (key, fallback) = match status {
        "deleted" => ("Removed Videos.Statuses.Deleted", "Deleted"),
        "private" => ("Removed Videos.Statuses.Private", "Private"),
        "unlisted" => ("Removed Videos.Statuses.Unlisted", "Unlisted"),
        "unavailable" => ("Removed Videos.Statuses.Unavailable", "Unavailable"),
        "unverified" => ("Removed Videos.Statuses.Unverified", "Unverified"),
        _ => ("Removed Videos.All Statuses", "All Statuses"),
    };
    tr(key, fallback)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemovedVideo {
    pub video_id: String,
    pub title: String,
    pub channel_name: String,
    pub channel_id: String,
    pub status: String,
    pub published_ms: Option<i64>,
    pub last_seen_ms: Option<i64>,
    pub detected_ms: i64,
    pub length_seconds: i64,
    pub kept: bool,
}

impl RemovedVideo {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            video_id: bounded_id(&text(doc, "videoId")),
            title: clean_line(&text(doc, "title"), 500),
            channel_name: clean_line(&text(doc, "channelName"), 500),
            channel_id: bounded_id(&text(doc, "channelId")),
            status: clean_line(&text(doc, "status"), 64),
            published_ms: number(doc, "published").filter(|ms| *ms >= 0),
            last_seen_ms: number(doc, "lastSeenAt").filter(|ms| *ms >= 0),
            detected_ms: number(doc, "detectedAt").unwrap_or(0).max(0),
            length_seconds: number(doc, "lengthSeconds").unwrap_or(0).max(0),
            kept: flag(doc, "kept"),
        }
    }
}

pub fn removed_videos_from_value(doc: &Value) -> Vec<RemovedVideo> {
    // Scan and mount caps like the community page, and duplicate
    // ids collapse to the first so Keep/Dismiss never acts on
    // two rows for one video.
    let mut seen = HashSet::new();
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(10_000)
                .map(RemovedVideo::from_value)
                .filter(|video| !video.video_id.is_empty() && seen.insert(video.video_id.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// Distinct `(channel_id, name)` pairs for the channel filter,
/// name-sorted; the latest name for an id wins.
pub fn removed_channels(videos: &[RemovedVideo]) -> Vec<(String, String)> {
    let mut by_id: BTreeMap<String, String> = BTreeMap::new();
    for video in videos {
        if !video.channel_id.is_empty() {
            by_id.insert(
                video.channel_id.clone(),
                if video.channel_name.is_empty() {
                    video.channel_id.clone()
                } else {
                    video.channel_name.clone()
                },
            );
        }
    }
    let mut channels: Vec<(String, String)> = by_id.into_iter().collect();
    channels.sort_by(|a, b| a.1.cmp(&b.1));
    channels
}

/// Channel, status and detected-within-days filters, as the view
/// combines them. `detected_days` of 0 means any time.
pub fn filter_removed_videos(
    videos: &[RemovedVideo],
    channel_id: &str,
    status: &str,
    detected_days: i64,
    now_ms: i64,
) -> Vec<RemovedVideo> {
    let detected_after = if detected_days > 0 {
        now_ms.saturating_sub(detected_days.saturating_mul(86_400_000))
    } else {
        i64::MIN
    };
    videos
        .iter()
        .filter(|video| channel_id.is_empty() || video.channel_id == channel_id)
        .filter(|video| status.is_empty() || video.status == status)
        .filter(|video| video.detected_ms >= detected_after)
        .cloned()
        .collect()
}

fn day_label(ms: Option<i64>) -> String {
    ms.map(|ms| date_key(ms.div_euclid(86_400_000)))
        .unwrap_or_default()
}

/// Removed Videos: filters over the tracked list, Keep/Dismiss per
/// row reported through `on_action` as `(video_id, action)`.
#[component]
pub fn RemovedVideos(
    #[prop(default = Vec::new())] videos: Vec<RemovedVideo>,
    #[prop(default = true)] tracking_enabled: bool,
    #[prop(default = 0)] now_ms: i64,
    #[prop(optional)] on_action: Option<Callback<(String, String)>>,
) -> impl IntoView {
    let (channel, set_channel) = signal(String::new());
    let (status, set_status) = signal(String::new());
    let (detected, set_detected) = signal(0i64);
    let channels = removed_channels(&videos);
    let total = videos.len();
    view! {
        <section class="removedVideosPage">
            <h2 class="page-title">{tr("Removed Videos.Removed Videos", "Removed Videos")}</h2>
            {(!tracking_enabled).then(|| view! { <p role="status">{tr("Removed Videos.Tracking Off", "Tracking Off")}</p> })}
            <div class="removedVideoFilters">
                <select
                    aria-label=tr("Channels.Channel Column", "Channel")
                    on:change=move |ev| set_channel.set(event_target_value(&ev))
                >
                    <option value="">{tr("Profile.All Channels", "All Channels")}</option>
                    {channels
                        .into_iter()
                        .map(|(id, name)| view! { <option value=id>{name}</option> })
                        .collect_view()}
                </select>
                <select
                    aria-label=tr("Removed Videos.Status Filter", "Status")
                    on:change=move |ev| set_status.set(event_target_value(&ev))
                >
                    {REMOVED_STATUSES
                        .iter()
                        .map(|value| {
                            view! {
                                <option value=*value>{removed_status_label(value)}</option>
                            }
                        })
                        .collect_view()}
                </select>
                <select
                    aria-label=tr("Removed Videos.Detected Filter", "Detected")
                    on:change=move |ev| {
                        set_detected.set(event_target_value(&ev).parse().unwrap_or(0))
                    }
                >
                    <option value="0">{tr("Removed Videos.Any time", "Any time")}</option>
                    <option value="7">{tr("Stats.Last 7 days", "Last 7 days")}</option>
                    <option value="30">{tr("Stats.Last 30 days", "Last 30 days")}</option>
                    <option value="365">{tr("Removed Videos.Last year", "Last year")}</option>
                </select>
            </div>
            {move || {
                let rows = filter_removed_videos(
                    &videos,
                    &channel.get(),
                    &status.get(),
                    detected.get(),
                    now_ms,
                );
                if rows.is_empty() {
                    let message = if total > 0 {
                        tr(
                            "Removed Videos.Empty Filter Message",
                            "No removed videos match these filters",
                        )
                    } else {
                        tr("Removed Videos.Empty", "No removed videos")
                    };
                    return view! { <p class="empty">{message}</p> }.into_any();
                }
                view! {
                    <ul class="removedVideoList">
                        {rows
                            .into_iter()
                            .map(|video| {
                                let title = if video.title.is_empty() {
                                    video.video_id.clone()
                                } else {
                                    video.title.clone()
                                };
                                let channel = if video.channel_name.is_empty() {
                                    video.channel_id.clone()
                                } else {
                                    video.channel_name.clone()
                                };
                                let keep_id = video.video_id.clone();
                                let dismiss_id = video.video_id.clone();
                                view! {
                                    <li class="removedVideo">
                                        {(video.length_seconds > 0).then(|| {
                                            view! {
                                                <span class="removedVideoDuration">
                                                    {format_duration(video.length_seconds)}
                                                </span>
                                            }
                                        })}
                                        <span class="removedVideoTitle">{title}</span>
                                        <span>{channel}</span>
                                        <span>{removed_status_label(&video.status)}</span>
                                        <span>
                                            {format!(
                                                "{} • {}",
                                                tr_format(
                                                    "Removed Videos.Last Seen",
                                                    "Last seen {date}",
                                                    &[("date", &day_label(video.last_seen_ms))],
                                                ),
                                                tr_format(
                                                    "Removed Videos.Detected",
                                                    "Detected {date}",
                                                    &[(
                                                        "date",
                                                        &day_label(Some(video.detected_ms)),
                                                    )],
                                                ),
                                            )}
                                        </span>
                                        <button on:click=move |_| {
                                            if let Some(on_action) = on_action {
                                                on_action.run((keep_id.clone(), "keep".to_owned()));
                                            }
                                        }>
                                            {tr("Removed Videos.Keep", "Keep")}
                                        </button>
                                        <button on:click=move |_| {
                                            if let Some(on_action) = on_action {
                                                on_action
                                                    .run((dismiss_id.clone(), "dismiss".to_owned()));
                                            }
                                        }>
                                            {tr("Dismiss", "Dismiss")}
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }}
        </section>
    }
}

// ---------------------------------------------------------- timestamp notes

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimestampNote {
    pub id: String,
    pub video_id: String,
    pub external_url: String,
    pub title: String,
    pub channel_name: String,
    pub thumbnail: String,
    pub seconds: i64,
    pub text: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl TimestampNote {
    /// A marker is a note without text.
    pub fn is_marker(&self) -> bool {
        self.text.is_empty()
    }

    pub fn group_key(&self) -> String {
        if self.external_url.is_empty() {
            format!("youtube:{}", self.video_id)
        } else {
            format!("external:{}", self.external_url)
        }
    }
}

/// An external note target that may leave the app (route query,
/// shareable URL, Markdown export): credential-free http(s) only,
/// the same bar `parse_external_target` sets for opening one.
/// `javascript:`, `data:`, whitespace-smuggled schemes, and URLs
/// carrying a password all fail; a protocol-relative address
/// upgrades to https, as image URLs do.
fn safe_external_note_url(raw: &str) -> Option<String> {
    let url = safe_image_url(raw)?;
    let authority = url
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest))
        .unwrap_or_default();
    (!authority.is_empty() && !authority.contains('@')).then_some(url)
}

/// Percent-encodes one route path segment or query value, so a
/// stored id or URL containing `&`, `#`, `?` or `/` cannot break
/// out of its slot and swallow the timestamp beside it.
fn encode_note_route_part(part: &str) -> String {
    let mut encoded = String::with_capacity(part.len());
    for byte in part.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// `normalizeTimestampNotes`: drops entries that are not notes and
/// duplicate ids, defaults the optional strings. Notes arrive
/// from imports and sync, so the external target and thumbnail
/// keep only safe http(s) addresses, a note needs a video or a
/// safe external target to point at, and the moment stays within
/// a year of seconds.
/// Longest note text, as `TIMESTAMP_NOTE_MAX_LENGTH` in the
/// source; the prompt enforces it and imports are cut to it.
pub const TIMESTAMP_NOTE_MAX_CHARS: usize = 5000;
/// Notes one document may carry in; past this the rest is not a
/// library anyone wrote, it is a sync or import gone wrong.
pub const TIMESTAMP_NOTES_MAX: usize = 10_000;
/// Latest stamp a note may carry (2200-01-01), the same horizon
/// `parse_date_key` sets for stats: a stamp at `i64::MAX` would
/// pin its group first forever and collide with the empty-group
/// sentinel.
const NOTE_MAX_STAMP_MS: i64 = 7_258_118_400_000;

pub fn normalize_timestamp_notes(doc: &Value) -> Vec<TimestampNote> {
    let mut seen = HashSet::new();
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(TIMESTAMP_NOTES_MAX)
                .filter_map(|item| {
                    let id = text(item, "id");
                    let video_id = text(item, "videoId");
                    let external_url =
                        safe_external_note_url(&text(item, "externalUrl")).unwrap_or_default();
                    let valid = !id.is_empty()
                        && id.chars().count() <= 512
                        && video_id.chars().count() <= 512
                        && seen.insert(id.clone())
                        && item.get("videoId").is_some_and(Value::is_string)
                        && item.get("text").is_some_and(Value::is_string)
                        && (!video_id.is_empty() || !external_url.is_empty())
                        && number(item, "seconds").is_some_and(|n| (0..=31_536_000).contains(&n))
                        && ["createdAt", "updatedAt"].iter().all(|key| {
                            number(item, key).is_some_and(|n| (0..=NOTE_MAX_STAMP_MS).contains(&n))
                        });
                    valid.then(|| TimestampNote {
                        id,
                        video_id,
                        external_url,
                        title: text(item, "title").chars().take(512).collect(),
                        channel_name: text(item, "channelName").chars().take(512).collect(),
                        thumbnail: safe_image_url(&text(item, "thumbnail")).unwrap_or_default(),
                        seconds: number(item, "seconds").unwrap_or(0),
                        text: text(item, "text")
                            .chars()
                            .take(TIMESTAMP_NOTE_MAX_CHARS)
                            .collect(),
                        created_at_ms: number(item, "createdAt").unwrap_or(0),
                        updated_at_ms: number(item, "updatedAt").unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Builds one note (`createTimestampNote`) from the caller's
/// draft, id (a UUID there) and clock included: the text trims and caps
/// at the prompt's limit, the moment clamps into the range
/// `normalize_timestamp_notes` reads back, and only a safe
/// external target keeps its thumbnail. `None` when the note
/// would point nowhere or carry no id, so a created note always
/// survives a normalize round trip.
pub fn create_timestamp_note(mut note: TimestampNote) -> Option<TimestampNote> {
    note.external_url = safe_external_note_url(&note.external_url).unwrap_or_default();
    if note.id.is_empty()
        || note.id.chars().count() > 512
        || note.video_id.chars().count() > 512
        || (note.video_id.is_empty() && note.external_url.is_empty())
    {
        return None;
    }
    if note.external_url.is_empty() {
        note.thumbnail.clear();
    } else {
        note.thumbnail = safe_image_url(&note.thumbnail).unwrap_or_default();
    }
    note.title = note.title.chars().take(512).collect();
    note.channel_name = note.channel_name.chars().take(512).collect();
    note.seconds = note.seconds.clamp(0, 31_536_000);
    note.text = note
        .text
        .trim()
        .chars()
        .take(TIMESTAMP_NOTE_MAX_CHARS)
        .collect();
    note.created_at_ms = note.created_at_ms.clamp(0, NOTE_MAX_STAMP_MS);
    note.updated_at_ms = note.created_at_ms;
    Some(note)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimestampNoteGroup {
    pub key: String,
    pub video_id: String,
    pub external_url: String,
    pub title: String,
    pub channel_name: String,
    pub thumbnail: String,
    pub notes: Vec<TimestampNote>,
    pub updated_at_ms: i64,
    pub first_created_at_ms: i64,
    pub last_created_at_ms: i64,
}

/// `groupTimestampNotes`: group by video, type filter (`all`,
/// `notes`, `markers`), query over group title/channel falling back
/// to note text, notes ordered by moment, groups by `sort`
/// (`newest`, `oldest`, `title`). The latest note carrying a title,
/// channel or thumbnail supplies the group's.
pub fn group_timestamp_notes(
    notes: &[TimestampNote],
    query: &str,
    kind: &str,
    sort: &str,
) -> Vec<TimestampNoteGroup> {
    // A pasted megabyte is not a search; cap what every note is
    // matched against.
    let query: String = query.chars().take(512).collect();
    let query = query.as_str();
    let mut groups: BTreeMap<String, TimestampNoteGroup> = BTreeMap::new();
    let mut metadata_at: BTreeMap<String, [i64; 3]> = BTreeMap::new();
    for note in notes {
        if (kind == "notes" && note.is_marker()) || (kind == "markers" && !note.is_marker()) {
            continue;
        }
        let key = note.group_key();
        let group = groups
            .entry(key.clone())
            .or_insert_with(|| TimestampNoteGroup {
                key: key.clone(),
                video_id: note.video_id.clone(),
                external_url: note.external_url.clone(),
                first_created_at_ms: i64::MAX,
                ..Default::default()
            });
        let taken = metadata_at.entry(key).or_insert([-1; 3]);
        for (index, (value, slot)) in [
            (&note.title, &mut group.title),
            (&note.channel_name, &mut group.channel_name),
            (&note.thumbnail, &mut group.thumbnail),
        ]
        .into_iter()
        .enumerate()
        {
            if !value.is_empty() && note.created_at_ms >= taken[index] {
                *slot = value.clone();
                taken[index] = note.created_at_ms;
            }
        }
        group.updated_at_ms = group.updated_at_ms.max(note.updated_at_ms);
        group.first_created_at_ms = group.first_created_at_ms.min(note.created_at_ms);
        group.last_created_at_ms = group.last_created_at_ms.max(note.created_at_ms);
        group.notes.push(note.clone());
    }
    let mut result: Vec<TimestampNoteGroup> = groups
        .into_values()
        .filter_map(|mut group| {
            if !matches(query, &[&group.title, &group.channel_name]) {
                group.notes.retain(|note| matches(query, &[&note.text]));
                if group.notes.is_empty() {
                    return None;
                }
            }
            group
                .notes
                .sort_by_key(|note| (note.seconds, note.created_at_ms));
            Some(group)
        })
        .collect();
    result.sort_by(|a, b| match sort {
        "title" => {
            let title = |group: &TimestampNoteGroup| {
                if group.title.is_empty() {
                    group.video_id.clone()
                } else {
                    group.title.clone()
                }
            };
            title(a)
                .to_lowercase()
                .cmp(&title(b).to_lowercase())
                .then(b.last_created_at_ms.cmp(&a.last_created_at_ms))
        }
        "oldest" => a.first_created_at_ms.cmp(&b.first_created_at_ms),
        _ => b.last_created_at_ms.cmp(&a.last_created_at_ms),
    });
    result
}

/// A same-video note within `tolerance_seconds` of a new marker.
pub fn find_nearby_note<'a>(
    notes: &'a [TimestampNote],
    video_id: &str,
    external_url: &str,
    seconds: i64,
    tolerance_seconds: i64,
) -> Option<&'a TimestampNote> {
    let key = if external_url.is_empty() {
        format!("youtube:{video_id}")
    } else {
        format!("external:{external_url}")
    };
    notes.iter().find(|note| {
        note.group_key() == key
            && tolerance_seconds >= 0
            && (note.seconds as i128 - seconds as i128).abs() <= tolerance_seconds as i128
    })
}

/// Route opening the note's video at its moment. Both slots are
/// percent-encoded: an external URL's own `&`/`#` must not eat
/// the `timestamp` parameter, and an id must not add a segment.
pub fn timestamp_note_route(note: &TimestampNote) -> String {
    match safe_external_note_url(&note.external_url) {
        Some(url) => format!(
            "/external-media?url={}&timestamp={}",
            encode_note_route_part(&url),
            note.seconds.max(0)
        ),
        None => format!(
            "/watch/{}?timestamp={}",
            encode_note_route_part(&note.video_id),
            note.seconds.max(0)
        ),
    }
}

/// Shareable URL of the moment; `t=` is appended like
/// `appendTimestamp`. An external target that is not safe
/// credential-free http(s) never reaches a share or a Markdown
/// export: the note falls back to its YouTube address.
pub fn timestamp_note_url(note: &TimestampNote) -> String {
    let base = match safe_external_note_url(&note.external_url) {
        Some(url) => url,
        None => format!(
            "https://youtu.be/{}",
            encode_note_route_part(&note.video_id)
        ),
    };
    // `appendTimestamp`: `t=` lands in the query, before any
    // fragment (appended after `#` it would be fragment text and
    // the moment would be lost), and an existing `t=` is
    // replaced instead of doubled.
    let (head, fragment) = match base.split_once('#') {
        Some((head, fragment)) => (head.to_owned(), format!("#{fragment}")),
        None => (base, String::new()),
    };
    let seconds = note.seconds.max(0);
    let (path, query) = match head.split_once('?') {
        Some((path, query)) => (path.to_owned(), query.to_owned()),
        None => (head, String::new()),
    };
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|part| !part.is_empty() && !part.starts_with("t=") && *part != "t")
        .map(str::to_owned)
        .collect();
    parts.push(format!("t={seconds}"));
    format!("{path}?{}{fragment}", parts.join("&"))
}

/// `formatTimestampNote`: one Markdown list item linking the moment.
pub fn format_timestamp_note(note: &TimestampNote) -> String {
    let target = timestamp_note_url(note)
        .replace('(', "%28")
        .replace(')', "%29")
        .replace(' ', "%20")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace('"', "%22");
    let text = note.text.trim().replace('\n', "\n  ");
    if text.is_empty() {
        format!("- [{}]({target})", format_duration(note.seconds))
    } else {
        format!("- [{}]({target}) {text}", format_duration(note.seconds))
    }
}

/// Timestamp Notes: search, type and sort over grouped notes, with
/// checkbox selection reported for deletion through `on_delete`.
#[component]
pub fn TimestampNotes(
    #[prop(default = Vec::new())] notes: Vec<TimestampNote>,
    #[prop(default = true)] enabled: bool,
    #[prop(optional)] on_open: Option<Callback<String>>,
    #[prop(optional)] on_delete: Option<Callback<Vec<String>>>,
) -> impl IntoView {
    let (query, set_query) = signal(String::new());
    let (kind, set_kind) = signal("all".to_owned());
    let (sort, set_sort) = signal("newest".to_owned());
    let (selected, set_selected) = signal(Vec::<String>::new());
    let total = notes.len();
    let note_ids: Vec<String> = notes.iter().map(|note| note.id.clone()).collect();
    view! {
        <section class="timestampNotesPage">
            <h2 class="page-title">{tr("Timestamp Notes.Notes", "Notes")}</h2>
            {(!enabled).then(|| view! {
                        <p role="status">
                            {tr("Timestamp Notes.Turned Off", "Timestamp notes are turned off")}
                        </p>
                    })}
            <div class="notesToolbar">
                <input
                    type="search"
                    placeholder=tr("Timestamp Notes.Search", "Search notes")
                    aria-label=tr("Timestamp Notes.Search", "Search notes")
                    prop:value=move || query.get()
                    on:input=move |ev| set_query.set(event_target_value(&ev))
                />
                <select aria-label=tr("Timestamp Notes.Type", "Type") on:change=move |ev| set_kind.set(event_target_value(&ev))>
                    <option value="all">{tr("Timestamp Notes.All Types", "All")}</option>
                    <option value="notes">{tr("Timestamp Notes.Only Notes", "Notes")}</option>
                    <option value="markers">{tr("Timestamp Notes.Only Markers", "Markers")}</option>
                </select>
                <select aria-label=tr("Global.Sort By", "Sort") on:change=move |ev| set_sort.set(event_target_value(&ev))>
                    <option value="newest">{tr("Timestamp Notes.Newest First", "Newest")}</option>
                    <option value="oldest">{tr("Timestamp Notes.Oldest First", "Oldest")}</option>
                    <option value="title">{tr("Timestamp Notes.Title Order", "Title")}</option>
                </select>
                <span aria-live="polite">
                    {move || {
                        let count = selected.get().len();
                        tr_count(
                            "Timestamp Notes.Selected Count",
                            "{count} selected",
                            count as i64,
                            &count.to_string(),
                        )
                    }}
                </span>
                <button on:click=move |_| {
                    // Only ids still on the page, once each: a
                    // selection outliving its notes (deleted or
                    // reloaded under it) must not delete by stale
                    // or duplicated id, and an empty selection
                    // deletes nothing.
                    let ids: Vec<String> = selected
                        .get()
                        .into_iter()
                        .filter(|id| note_ids.contains(id))
                        .collect();
                    if let (Some(on_delete), false) = (on_delete, ids.is_empty()) {
                        on_delete.run(ids);
                        set_selected.set(Vec::new());
                    }
                }>
                    {tr("Profile.Delete Selected", "Delete selected")}
                </button>
            </div>
            {move || {
                let groups = group_timestamp_notes(&notes, &query.get(), &kind.get(), &sort.get());
                if groups.is_empty() {
                    let message = if total > 0 {
                        tr("Timestamp Notes.Empty Search", "No notes match your search")
                    } else {
                        tr("Timestamp Notes.Empty", "No timestamp notes yet")
                    };
                    return view! { <p class="empty">{message}</p> }.into_any();
                }
                view! {
                    <div class="noteGroups">
                        {groups
                            .into_iter()
                            .map(|group| {
                                let title = if group.title.is_empty() {
                                    group.video_id.clone()
                                } else {
                                    group.title.clone()
                                };
                                view! {
                                    <section class="noteGroup">
                                        <h3>{title}</h3>
                                        <p>{group.channel_name}</p>
                                        <ul>
                                            {group
                                                .notes
                                                .into_iter()
                                                .map(|note| {
                                                    let id = note.id.clone();
                                                    let checked_id = note.id.clone();
                                                    let route = timestamp_note_route(&note);
                                                    let label = if note.is_marker() {
                                                        tr("Timestamp Notes.Marker", "Marker")
                                                    } else {
                                                        note.text.clone()
                                                    };
                                                    view! {
                                                        <li class="noteRow">
                                                            <input
                                                                type="checkbox"
                                                                aria-label=tr("Timestamp Notes.Select Note", "Select note")
                                                                prop:checked=move || {
                                                                    selected.get().contains(&checked_id)
                                                                }
                                                                on:change=move |ev| {
                                                                    let checked =
                                                                        event_target_checked(&ev);
                                                                    set_selected
                                                                        .update(|ids| {
                                                                            if checked {
                                                                                if !ids.contains(&id) {
                                                                                    ids.push(id.clone());
                                                                                }
                                                                            } else {
                                                                                ids.retain(|kept| kept != &id);
                                                                            }
                                                                        });
                                                                }
                                                            />
                                                            <button on:click=move |_| {
                                                                if let Some(on_open) = on_open {
                                                                    on_open.run(route.clone());
                                                                }
                                                            }>
                                                                {format_duration(note.seconds)}
                                                            </button>
                                                            <span>{label}</span>
                                                        </li>
                                                    }
                                                })
                                                .collect_view()}
                                        </ul>
                                    </section>
                                }
                            })
                            .collect_view()}
                    </div>
                }
                    .into_any()
            }}
        </section>
    }
}

// ------------------------------------------------------- YouTube live chat

/// Appends parsed live-chat comments the way the burst list
/// keeps them: at most `MAX_LIVE_CHAT_ROWS` rows with the oldest
/// dropping off, a repeat of a shown id ignored (a reconnect or
/// a replay overlap replays), and no row without an id, which
/// could neither key nor be removed. Field lengths cap here
/// because comments arrive from the network: one message is not
/// a megabyte of text. Fetching continuations stays with the
/// caller, which hands each batch in.
pub fn append_youtube_live_chat(
    messages: &mut Vec<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
    incoming: Vec<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
) {
    for mut comment in incoming.into_iter().take(500) {
        if comment.id.is_empty()
            || comment.id.chars().count() > 512
            || messages.iter().any(|shown| shown.id == comment.id)
        {
            continue;
        }
        comment.author.name = comment.author.name.chars().take(200).collect();
        comment.message = comment.message.chars().take(2000).collect();
        comment.translation_text = comment.translation_text.chars().take(2000).collect();
        comment.timestamp_text = comment.timestamp_text.chars().take(64).collect();
        if let Some(super_chat) = &mut comment.super_chat {
            super_chat.amount = super_chat.amount.chars().take(64).collect();
        }
        messages.push(comment);
    }
    let cap = opentubex_core::live_chat_burst::MAX_LIVE_CHAT_ROWS;
    if messages.len() > cap {
        messages.drain(..messages.len() - cap);
    }
}

/// Applies a moderator removal to shown comments: a removal
/// carrying a deleted-state message replaces the text in place
/// (the row stays, what it said does not), one without removes
/// the row. Matching is the core rule, by item or by author.
pub fn apply_youtube_live_chat_removal(
    messages: &mut Vec<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
    removal: &opentubex_core::live_chat_removal::LiveChatRemoval,
) {
    use opentubex_core::live_chat_removal::{removes_live_chat_comment, LiveChatComment};
    match &removal.deleted_message {
        Some(deleted) => {
            let deleted: String = deleted.chars().take(2000).collect();
            for comment in messages.iter_mut() {
                let probe = LiveChatComment {
                    id: comment.id.clone(),
                    author_id: Some(comment.author.id.clone()),
                };
                if removes_live_chat_comment(removal, &probe) {
                    comment.message = deleted.clone();
                    comment.translation_text.clear();
                    comment.translatable = false;
                    comment.super_chat = None;
                }
            }
        }
        None => messages.retain(|comment| {
            !removes_live_chat_comment(
                removal,
                &LiveChatComment {
                    id: comment.id.clone(),
                    author_id: Some(comment.author.id.clone()),
                },
            )
        }),
    }
}

/// Whether the live-chat panel may open, mirroring Watch's
/// `liveChatAvailable`: a replay answers to `hideLiveChatReplay`
/// alone, a live or upcoming stream to `hideLiveChat`. Offline
/// and pending-`/next` gates stay with the caller, which knows
/// them; this is only the setting/state half, ready for the
/// replay/upcoming wiring in `app.rs`.
pub fn youtube_live_chat_available(
    is_replay: bool,
    is_live: bool,
    is_upcoming: bool,
    hide_live_chat: bool,
    hide_live_chat_replay: bool,
) -> bool {
    if is_replay {
        !hide_live_chat_replay
    } else {
        !hide_live_chat && (is_live || is_upcoming)
    }
}

/// One replayed chat action and the player position it belongs
/// to, in page order: a removal after an add at the same offset
/// must land after it. Release due events with the core
/// `take_due_replay_comments` over [`Self::offset_ms`], then fold
/// adds/removals through `append_youtube_live_chat` /
/// `apply_youtube_live_chat_removal` like a live page.
#[derive(Clone, Debug, PartialEq)]
pub enum YoutubeLiveChatReplayEvent {
    Add {
        offset_ms: f64,
        comment: Box<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
    },
    Remove {
        offset_ms: f64,
        removal: opentubex_core::live_chat_removal::LiveChatRemoval,
    },
}

impl YoutubeLiveChatReplayEvent {
    pub fn offset_ms(&self) -> f64 {
        match self {
            Self::Add { offset_ms, .. } | Self::Remove { offset_ms, .. } => *offset_ms,
        }
    }
}

/// One parsed `live_chat/get_live_chat_replay` page: its events,
/// the continuation that polls the next page (`None` at the end
/// of the replay), and how far ahead of the player the page
/// reached, for the core `should_prefetch_replay` check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YoutubeLiveChatReplayPage {
    pub events: Vec<YoutubeLiveChatReplayEvent>,
    pub continuation: Option<String>,
    pub fetched_until_ms: f64,
}

/// Plain text from an Innertube text node: `simpleText`, or runs
/// joined (an emoji run contributes its shortcut), as the live
/// parser in `app.rs` reads them.
fn youtube_live_chat_text(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(text) = value.get("simpleText").and_then(Value::as_str) {
        return text.to_owned();
    }
    value
        .get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .take(100)
                .map(|run| {
                    run.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| {
                            run.get("emoji")
                                .and_then(|emoji| emoji.get("shortcuts"))
                                .and_then(Value::as_array)
                                .and_then(|shortcuts| shortcuts.first())
                                .and_then(Value::as_str)
                        })
                        .unwrap_or_default()
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// One replay row from its renderer, the fields the panel shows
/// plus owner/moderator/verified flags; badge and thumbnail stay
/// empty, as `YoutubeLiveChat` renders neither. `None` without
/// an id, which could neither key nor be removed. Length caps
/// land in `append_youtube_live_chat`, as for live rows.
fn youtube_live_chat_replay_comment(
    renderer: &Value,
    channel_id: &str,
    super_chat: bool,
) -> Option<opentubex_core::live_chat_message_text::ParsedLiveChatComment> {
    use opentubex_core::live_chat_message_text::{
        ParsedLiveChatAuthor, ParsedLiveChatComment, ParsedSuperChat,
    };
    let id = renderer.get("id").and_then(Value::as_str)?.to_owned();
    if id.is_empty() {
        return None;
    }
    let author_id = renderer
        .get("authorExternalChannelId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let icon_types: Vec<&str> = renderer
        .get("authorBadges")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(10)
                .filter_map(|row| {
                    row.get("liveChatAuthorBadgeRenderer")
                        .and_then(|badge| badge.get("icon"))
                        .and_then(|icon| icon.get("iconType"))
                        .and_then(Value::as_str)
                })
                .collect()
        })
        .unwrap_or_default();
    let message = youtube_live_chat_text(renderer.get("message"));
    Some(ParsedLiveChatComment {
        id,
        timestamp_text: youtube_live_chat_text(renderer.get("timestampText")),
        translatable: message.chars().any(|c| c.is_alphabetic()),
        translation_text: message.clone(),
        message,
        author: ParsedLiveChatAuthor {
            is_owner: !channel_id.is_empty() && author_id == channel_id,
            is_moderator: icon_types.contains(&"MODERATOR"),
            is_verified: icon_types.contains(&"VERIFIED"),
            is_member: false,
            id: author_id,
            name: youtube_live_chat_text(renderer.get("authorName")),
            thumbnail_url: String::new(),
        },
        badge: None,
        super_chat: super_chat.then(|| ParsedSuperChat {
            amount: youtube_live_chat_text(renderer.get("purchaseAmountText")),
            color_class: String::new(),
        }),
    })
}

/// Parses one `live_chat/get_live_chat_replay` answer, ready for
/// the wiring to poll: each `replayChatItemAction` stamps its
/// inner adds (text and Super Chat) and moderator removals with
/// the core replay offset, and the first bounded continuation
/// (16 KiB, no whitespace or controls, the live poll's bound)
/// hands on. `hideLiveChatReplay` is honoured here, not just at
/// panel-open time: hidden means an empty page with no
/// continuation, so a caller that polls what it is handed stops
/// instead of fetching a replay nobody may see. Events cap at
/// 500, the append helper's batch bound; a document without the
/// continuation contents is an empty final page.
pub fn parse_youtube_live_chat_replay(
    doc: &Value,
    channel_id: &str,
    hide_live_chat_replay: bool,
) -> YoutubeLiveChatReplayPage {
    use opentubex_core::live_chat_removal::{get_live_chat_removal, LiveChatAction};
    let mut page = YoutubeLiveChatReplayPage::default();
    if hide_live_chat_replay {
        return page;
    }
    let Some(continuation) = doc
        .get("continuationContents")
        .and_then(|contents| contents.get("liveChatContinuation"))
    else {
        return page;
    };
    if let Some(actions) = continuation.get("actions").and_then(Value::as_array) {
        'actions: for action in actions.iter().take(500) {
            let Some(replay) = action.get("replayChatItemAction") else {
                continue;
            };
            let offset_ms = opentubex_core::live_chat_replay::parse_replay_offset_ms(
                replay.get("videoOffsetTimeMsec").and_then(Value::as_str),
            );
            page.fetched_until_ms = page.fetched_until_ms.max(offset_ms);
            let Some(inner) = replay.get("actions").and_then(Value::as_array) else {
                continue;
            };
            for inner in inner.iter().take(500) {
                if page.events.len() >= 500 {
                    break 'actions;
                }
                if let Some(item) = inner
                    .get("addChatItemAction")
                    .and_then(|add| add.get("item"))
                {
                    let comment = item
                        .get("liveChatTextMessageRenderer")
                        .and_then(|renderer| {
                            youtube_live_chat_replay_comment(renderer, channel_id, false)
                        })
                        .or_else(|| {
                            item.get("liveChatPaidMessageRenderer")
                                .and_then(|renderer| {
                                    youtube_live_chat_replay_comment(renderer, channel_id, true)
                                })
                        });
                    if let Some(comment) = comment {
                        page.events.push(YoutubeLiveChatReplayEvent::Add {
                            offset_ms,
                            comment: Box::new(comment),
                        });
                    }
                    continue;
                }
                let text_field = |action: &Value, key: &str| {
                    action.get(key).and_then(Value::as_str).map(str::to_owned)
                };
                let removal_action = if let Some(mark) = inner.get("markChatItemAsDeletedAction") {
                    Some(LiveChatAction::MarkChatItemAsDeleted {
                        target_item_id: text_field(mark, "targetItemId"),
                        deleted_message: youtube_live_chat_text(mark.get("deletedStateMessage")),
                    })
                } else if let Some(mark) = inner.get("markChatItemsByAuthorAsDeletedAction") {
                    Some(LiveChatAction::MarkChatItemsByAuthorAsDeleted {
                        external_channel_id: text_field(mark, "externalChannelId"),
                        deleted_message: youtube_live_chat_text(mark.get("deletedStateMessage")),
                    })
                } else if let Some(remove) = inner.get("removeChatItemAction") {
                    Some(LiveChatAction::RemoveChatItem {
                        target_item_id: text_field(remove, "targetItemId"),
                    })
                } else {
                    inner.get("removeChatItemByAuthorAction").map(|remove| {
                        LiveChatAction::RemoveChatItemByAuthor {
                            external_channel_id: text_field(remove, "externalChannelId"),
                        }
                    })
                };
                if let Some(removal) = removal_action.and_then(get_live_chat_removal) {
                    page.events
                        .push(YoutubeLiveChatReplayEvent::Remove { offset_ms, removal });
                }
            }
        }
    }
    page.continuation = continuation
        .get("continuations")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter().take(10).find_map(|entry| {
                let token = entry
                    .as_object()?
                    .values()
                    .next()?
                    .get("continuation")?
                    .as_str()?;
                (!token.is_empty()
                    && token.len() <= 16 * 1024
                    && !token.chars().any(|c| c.is_whitespace() || c.is_control()))
                .then(|| token.to_owned())
            })
        });
    page
}

/// YouTube live chat rows: author, moment, Super Chat amount and
/// text, keyed by comment id so an arrival mounts one row.
/// Continuation fetching and the burst pacing behind
/// `append_youtube_live_chat` stay with the caller.
#[component]
pub fn YoutubeLiveChat(
    #[prop(default = Vec::new())] messages: Vec<
        opentubex_core::live_chat_message_text::ParsedLiveChatComment,
    >,
) -> impl IntoView {
    view! {
        <section class="youtubeLiveChat" aria-label=tr("Video.Live Chat", "Live chat")>
            <h3>{tr("Video.Live Chat", "Live chat")}</h3>
            {messages.is_empty().then(|| view! {
                <p class="empty" role="status">
                    {tr("Live Chat.Empty", "No chat messages yet")}
                </p>
            })}
            <ul class="youtubeLiveChatMessages">
                <For
                    each=move || messages.clone()
                    key=|comment| comment.id.clone()
                    children=move |comment: opentubex_core::live_chat_message_text::ParsedLiveChatComment| {
                        view! {
                            <li class="youtubeLiveChatMessage">
                                {(!comment.timestamp_text.is_empty()).then(|| view! {
                                    <span class="youtubeLiveChatTime">{comment.timestamp_text}</span>
                                    {" "}
                                })}
                                <span class="youtubeLiveChatName">{comment.author.name}</span>
                                {comment.super_chat.map(|super_chat| view! {
                                    {" "}
                                    <span class="youtubeLiveChatSuperChat">{super_chat.amount}</span>
                                })}
                                {": "}
                                <span class="youtubeLiveChatText">{comment.message}</span>
                            </li>
                        }
                    }
                />
            </ul>
        </section>
    }
}

// ------------------------------------------------------------------- post

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PostStatus {
    Loading,
    Unsupported,
    NotFound,
    Failed,
    #[default]
    Ready,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostInfo {
    pub post_id: String,
    pub author: String,
    pub author_id: String,
    pub author_thumbnail: String,
    pub text: String,
    pub published_text: String,
    pub like_count: Option<i64>,
    pub comment_count: Option<i64>,
    /// `image`, `multiImage`, `video`, `poll`, `quiz`, `playlist`,
    /// `sharedPost`, `error`, or empty.
    pub attachment_kind: String,
    pub image_urls: Vec<String>,
    pub video: Option<VideoItem>,
    /// Comment metadata the card badges; posts leave these false.
    pub is_pinned: bool,
    pub is_edited: bool,
    pub is_owner: bool,
    pub is_hearted: bool,
    pub is_verified: bool,
    /// `replies.continuation`: the token `comment_replies_url`
    /// needs, kept instead of dropped so the shell can wire the
    /// replies fetch. `comment_count` carries the reply count.
    pub reply_token: Option<String>,
    /// Poll/quiz choices, a playlist title, an attachment error,
    /// or a shared post's text: attachments with no image/video
    /// still say something instead of rendering empty.
    pub attachment_lines: Vec<String>,
    pub total_votes: Option<i64>,
}

/// Counts come from an untrusted instance: negative or absurd
/// values drop instead of rendering (`-5 likes`, `9e18 comments`).
/// The first plausible spelling wins, so a broken `likeCount`
/// cannot shadow a valid `voteCount` behind it.
fn clean_count(counts: impl IntoIterator<Item = Option<i64>>) -> Option<i64> {
    counts
        .into_iter()
        .flatten()
        .find(|count| (0..=1_000_000_000_000).contains(count))
}

/// Untrusted display text, bounded: control and bidi-override
/// characters drop (a U+202E in an author name or body can
/// disguise the text around it, as in the download labels),
/// newlines and tabs survive, and the length caps at `max`
/// chars so one hostile doc cannot mount a huge text node.
fn clean_post_text(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|c| {
            (!c.is_control() || matches!(c, '\n' | '\t'))
                && !matches!(
                    c,
                    '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
        })
        .take(max)
        .collect()
}

/// Image URLs from an untrusted instance: only http(s) loads,
/// protocol-relative upgrades to https, anything else
/// (`javascript:`, `data:`, relative paths resolving against the
/// app origin) drops. Whitespace/control bytes reject outright,
/// they only appear in scheme-smuggling attempts.
fn safe_image_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    if url.is_empty()
        || url.len() > 2048
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    // The authority must name a host and carry no userinfo:
    // `https://`, `https:///path` and `https://user:pass@host`
    // are not image URLs an instance should be handing out. A
    // non-numeric port or percent-encoded host never loads
    // either, and accepting one as an author thumbnail would
    // shadow the valid spelling behind it.
    let authority_ok = |rest: &str| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty() || authority.contains('@') {
            return false;
        }
        let port_ok =
            |port: &str| port.is_empty() || port.bytes().all(|byte| byte.is_ascii_digit());
        if let Some(bracketed) = authority.strip_prefix('[') {
            return match bracketed.split_once(']') {
                Some((host, "")) => !host.is_empty(),
                Some((host, port)) => {
                    !host.is_empty()
                        && port
                            .strip_prefix(':')
                            .is_some_and(|port| !port.is_empty() && port_ok(port))
                }
                None => false,
            };
        }
        let host = match authority.rsplit_once(':') {
            Some((host, port)) => {
                if !port_ok(port) {
                    return false;
                }
                host
            }
            None => authority,
        };
        !host.is_empty()
            && !host.contains([':', '%'])
            && !host.starts_with('.')
            && !host.contains("..")
    };
    if let Some(rest) = url.strip_prefix("//") {
        return authority_ok(rest).then(|| format!("https://{rest}"));
    }
    let lower = url.to_ascii_lowercase();
    ["https://", "http://"]
        .iter()
        .find_map(|scheme| lower.strip_prefix(scheme))
        .filter(|rest| authority_ok(rest))
        .map(|_| url.to_owned())
}

/// Post bodies arrive as HTML (`postText` after
/// `parseInvidiousCommunityData`, raw `contentHtml` before it); the
/// card renders plain text, so tags drop and line breaks survive.
pub fn strip_post_html(html: &str) -> String {
    fn decode_entity(entity: &str) -> Option<String> {
        let named = match entity {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "nbsp" => " ",
            _ => "",
        };
        if !named.is_empty() {
            return Some(named.to_owned());
        }
        let digits = entity.strip_prefix('#')?;
        let (radix, digits) = match digits.strip_prefix(['x', 'X']) {
            Some(hex) => (16, hex),
            None => (10, digits),
        };
        if digits.is_empty() || digits.len() > 8 {
            return None;
        }
        let code = u32::from_str_radix(digits, radix).ok()?;
        // NUL, controls, surrogates and out-of-range points are
        // not text; the replacement char keeps the spot visible.
        Some(
            char::from_u32(code)
                .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
                .unwrap_or('\u{fffd}')
                .to_string(),
        )
    }
    // One pass: entities decode exactly once (`&amp;lt;` stays
    // `&lt;`), script/style bodies and comments drop whole, and
    // a `>` inside a quoted attribute cannot leak the rest of
    // the attribute as text.
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while !rest.is_empty() {
        match rest.find(['<', '&']) {
            None => {
                out.push_str(rest);
                break;
            }
            Some(at) => {
                out.push_str(&rest[..at]);
                rest = &rest[at..];
            }
        }
        if let Some(entity) = rest.strip_prefix('&') {
            // Only the next 11 chars can hold a decodable
            // entity; searching the whole rest for ';' makes
            // a run of bare '&' quadratic.
            let window = entity
                .char_indices()
                .nth(11)
                .map_or(entity.len(), |(index, _)| index);
            let decoded = entity[..window]
                .find(';')
                .and_then(|end| decode_entity(&entity[..end]).map(|text| (text, end)));
            match decoded {
                Some((text, end)) => {
                    out.push_str(&text);
                    rest = &entity[end + 1..];
                }
                None => {
                    out.push('&');
                    rest = entity;
                }
            }
            continue;
        }
        // rest starts with '<'. A tag needs a letter, '/' or '!'
        // next; `a < b` and `<3` stay text.
        let after = &rest[1..];
        if !after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
            out.push('<');
            rest = after;
            continue;
        }
        if let Some(comment) = after.strip_prefix("!--") {
            rest = match comment.find("-->") {
                Some(end) => &comment[end + 3..],
                None => "",
            };
            continue;
        }
        // Tag end, respecting quoted attribute values.
        let mut quote = None;
        let mut end = None;
        for (index, c) in after.char_indices() {
            match quote {
                Some(open) if c == open => quote = None,
                Some(_) => {}
                None if c == '"' || c == '\'' => quote = Some(c),
                None if c == '>' => {
                    end = Some(index);
                    break;
                }
                None => {}
            }
        }
        let Some(end) = end else { break };
        let tag = after[..end].trim();
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        rest = &after[end + 1..];
        if !closing && matches!(name.as_str(), "script" | "style") {
            // Drop the body up to the matching close tag. The
            // search is case-insensitive in place: lowercasing
            // the whole rest per script tag is quadratic on a
            // body full of them. `</scriptx>` is not a close
            // tag, the name must end at a delimiter.
            let close = format!("</{name}");
            let bytes = rest.as_bytes();
            let mut at = None;
            let mut from = 0;
            while from + close.len() <= bytes.len() {
                match bytes[from..]
                    .windows(close.len())
                    .position(|window| window.eq_ignore_ascii_case(close.as_bytes()))
                {
                    Some(found) => {
                        let start = from + found;
                        let after = bytes.get(start + close.len());
                        if after.is_none_or(|byte| {
                            matches!(byte, b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r')
                        }) {
                            at = Some(start);
                            break;
                        }
                        from = start + 2;
                    }
                    None => break,
                }
            }
            rest = match at {
                Some(at) => match rest[at..].find('>') {
                    Some(gt) => &rest[at + gt + 1..],
                    None => "",
                },
                None => "",
            };
        } else if matches!(name.as_str(), "br" | "p" | "div" | "li") {
            out.push('\n');
        }
    }
    // Raw control/bidi characters in the source drop here too,
    // not only the entity-decoded ones.
    clean_post_text(
        &out.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        usize::MAX,
    )
}

/// An id an instance hands out, trimmed: whitespace-only is
/// no id (it would shadow the valid spelling behind it and
/// collapse distinct rows in the community dedupe), embedded
/// whitespace/control is not an id either, and an over-long
/// id drops instead of truncating into another post's
/// identity.
fn bounded_post_id(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()
        && value.len() <= 512
        && !value.chars().any(|c| c.is_control() || c.is_whitespace()))
    .then(|| value.to_owned())
}

impl PostInfo {
    /// Reads a community post doc: `{postId, author, authorId,
    /// authorThumbnails: [{url}], postContent: {type, content},
    /// likeCount, commentCount, publishedTime}`. Plain `text` and
    /// `imageUrls` shapes are accepted too, as is the raw Invidious
    /// shape before `parseInvidiousCommunityData` (`commentId`,
    /// `contentHtml`, `replyCount`, `attachment: {type,
    /// imageThumbnails | images | videoId}`).
    pub fn from_value(doc: &Value) -> Self {
        let content = doc.get("postContent").unwrap_or(&Value::Null);
        let inner = content.get("content").unwrap_or(&Value::Null);
        let attachment = doc.get("attachment").unwrap_or(&Value::Null);
        // Lazy: stripping a hostile `contentHtml` that a plain
        // `text` already shadowed is wasted work per card. A
        // whitespace-only spelling is empty here, so it cannot
        // shadow the real body behind it, and the cap applies
        // after trimming so leading bulk cannot eat the text.
        let nonempty = |value: String| (!value.trim().is_empty()).then_some(value);
        let body = nonempty(text(doc, "text"))
            .or_else(|| nonempty(text(content, "text")))
            .or_else(|| nonempty(text(doc, "contentText")))
            .or_else(|| nonempty(strip_post_html(&text(doc, "postText"))))
            .or_else(|| nonempty(strip_post_html(&text(doc, "contentHtml"))))
            .or_else(|| nonempty(text(doc, "content")))
            .or_else(|| inner.as_str().and_then(|value| nonempty(value.to_owned())))
            .unwrap_or_default();
        let body_text = clean_post_text(body.trim(), 32_768);
        let mut image_urls: Vec<String> = array(doc, "imageUrls")
            .iter()
            .take(100)
            .filter_map(|v| v.as_str().and_then(safe_image_url))
            .collect();
        // Flat `[{url}]` (image) and nested `[[{url}]]` (multiImage)
        // both occur, parsed and raw; one image per nested group.
        // The scan stops once enough candidates are held: the
        // card keeps 20 after dedupe, the rest is hostile bulk.
        fn push_images(image_urls: &mut Vec<String>, items: &[Value]) {
            for item in items.iter().take(100) {
                if image_urls.len() >= 100 {
                    break;
                }
                match item.as_array() {
                    Some(group) => image_urls.extend(
                        group
                            .iter()
                            .find_map(|image| safe_image_url(&text(image, "url"))),
                    ),
                    None => image_urls.extend(safe_image_url(&text(item, "url"))),
                }
            }
        }
        if let Some(images) = inner.as_array() {
            push_images(&mut image_urls, images);
        } else if inner.is_object() {
            image_urls.extend(safe_image_url(&text(inner, "url")));
        }
        push_images(&mut image_urls, array(attachment, "imageThumbnails"));
        push_images(&mut image_urls, array(attachment, "images"));
        // One card, bounded: duplicates collapse, a hostile doc
        // cannot queue hundreds of image loads.
        let mut seen_images = HashSet::new();
        image_urls.retain(|url| seen_images.insert(url.clone()));
        image_urls.truncate(20);
        let video = [inner, attachment]
            .into_iter()
            .find(|item| item.is_object() && !text(item, "videoId").trim().is_empty())
            .map(VideoItem::from_value);
        let post_id = bounded_post_id(&text(doc, "postId"))
            .or_else(|| bounded_post_id(&text(doc, "commentId")))
            .unwrap_or_default();
        let kind = nonempty(text(content, "type"))
            .or_else(|| nonempty(text(attachment, "type")))
            .unwrap_or_default();
        let kind = clean_post_text(kind.trim(), 64);
        let published = nonempty(text(doc, "publishedTime"))
            .or_else(|| nonempty(text(doc, "publishedText")))
            .unwrap_or_default();
        // Poll/quiz choices (parsed `postContent.content`, raw
        // `attachment.choices`), playlist title, attachment
        // error, shared-post text. Quiz correctness is not
        // marked: the original hides it until answered.
        let choices: &[Value] = match inner.as_array() {
            Some(items) if matches!(kind.as_str(), "poll" | "quiz") => items,
            _ => array(attachment, "choices"),
        };
        let mut attachment_lines: Vec<String> = choices
            .iter()
            .take(100)
            .map(|choice| clean_post_text(&strip_post_html(&text(choice, "text")), 4096))
            .filter(|line| !line.is_empty())
            .take(20)
            .collect();
        if attachment_lines.is_empty() {
            let line = match kind.as_str() {
                "playlist" => [text(inner, "title"), text(attachment, "title")]
                    .into_iter()
                    .find(|title| !title.trim().is_empty())
                    .unwrap_or_default(),
                "error" => [text(content, "message"), text(attachment, "error")]
                    .into_iter()
                    .find(|message| !message.trim().is_empty())
                    .unwrap_or_default(),
                "sharedPost" => nonempty(text(inner, "text"))
                    .or_else(|| nonempty(strip_post_html(&text(inner, "postText"))))
                    .or_else(|| nonempty(strip_post_html(&text(inner, "contentHtml"))))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let line = clean_post_text(line.trim(), 4096);
            if !line.is_empty() {
                attachment_lines.push(line);
            }
        }
        let replies = doc.get("replies").unwrap_or(&Value::Null);
        Self {
            post_id,
            author: clean_post_text(text(doc, "author").trim(), 255),
            author_id: bounded_post_id(&text(doc, "authorId")).unwrap_or_default(),
            author_thumbnail: array(doc, "authorThumbnails")
                .iter()
                .take(20)
                .find_map(|thumb| safe_image_url(&text(thumb, "url")))
                .or_else(|| safe_image_url(&text(doc, "authorThumb")))
                .or_else(|| safe_image_url(&text(doc, "authorThumbnailUrl")))
                .unwrap_or_default(),
            text: body_text,
            published_text: clean_post_text(published.trim(), 128),
            like_count: clean_count([
                number(doc, "likeCount"),
                number(doc, "voteCount"),
                number(doc, "likes"),
            ]),
            comment_count: clean_count([
                number(doc, "commentCount"),
                number(doc, "replyCount"),
                number(replies, "replyCount"),
                number(doc, "numReplies"),
            ]),
            attachment_kind: kind,
            image_urls,
            video,
            is_pinned: flag(doc, "isPinned"),
            is_edited: flag(doc, "isEdited"),
            is_owner: flag(doc, "authorIsChannelOwner") || flag(doc, "isOwner"),
            // `creatorHeart: false` (or an empty object) is no
            // heart, not a hearted badge.
            is_hearted: flag(doc, "isHearted")
                || doc.get("creatorHeart").is_some_and(|heart| {
                    heart.as_bool() == Some(true)
                        || heart.as_object().is_some_and(|heart| !heart.is_empty())
                }),
            is_verified: flag(doc, "verified") || flag(doc, "authorVerified"),
            reply_token: [text(replies, "continuation"), text(doc, "replyToken")]
                .into_iter()
                .map(|token| token.trim().to_owned())
                .find(|token| {
                    !token.is_empty()
                        && token.len() <= 4096
                        && !token.chars().any(|c| c.is_control() || c.is_whitespace())
                }),
            attachment_lines,
            total_votes: clean_count([
                number(content, "totalVotes"),
                number(attachment, "totalVotes"),
            ]),
        }
    }
}

/// Single community post with its comment count; the comment list
/// itself belongs to the comments screen.
#[component]
pub fn Post(
    #[prop(optional)] post: Option<PostInfo>,
    #[prop(default = PostStatus::Ready)] status: PostStatus,
    #[prop(default = false)] hide_comments: bool,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    match (status, post) {
        (PostStatus::Loading, _) => {
            view! { <p role="status">{tr("Global.Loading", "Loading…")}</p> }.into_any()
        }
        (PostStatus::Unsupported, _) => view! {
            <p role="status">
                {tr_format(
                    "Yattee Server.Unsupported page",
                    "This page is not available with the Yattee server. Turn on “{fallbackSetting}” to load it with the local API.",
                    &[(
                        "fallbackSetting",
                        &tr(
                            "Settings.General Settings.Fallback to Non-Preferred Backend on Failure",
                            "Fallback to non-preferred backend on failure",
                        ),
                    )],
                )}
            </p>
        }
        .into_any(),
        (PostStatus::NotFound, _) => view! {
            <p role="status">
                {tr(
                    "Channel.Posts.Post unavailable",
                    "This post was deleted or does not exist",
                )}
            </p>
        }
        .into_any(),
        (PostStatus::Failed, _) => view! {
            <div>
                <p role="alert">
                    {tr("Channel.Posts.Post Load Error", "The post could not be loaded.")}
                </p>
                {on_retry.map(|on_retry| {
                    view! {
                        <button on:click=move |_| on_retry.run(())>
                            {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                        </button>
                    }
                })}
            </div>
        }
        .into_any(),
        (PostStatus::Ready, None) => view! {
            <p class="empty">
                {tr(
                    "Channel.Posts.Post unavailable",
                    "This post was deleted or does not exist",
                )}
            </p>
        }
        .into_any(),
        (PostStatus::Ready, Some(post)) => {
            let counts = [
                post.like_count.map(|count| {
                    tr_count(
                        "Global.Counts.Like Count",
                        "{count} likes",
                        count,
                        &format_count(count),
                    )
                }),
                (!hide_comments)
                    .then(|| {
                        post.comment_count.map(|count| {
                            tr_count(
                                "Global.Counts.Comment Count",
                                "{count} comments",
                                count,
                                &format_count(count),
                            )
                        })
                    })
                    .flatten(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" • ");
            // Comment badges the parser used to drop. Plain text,
            // no icon font dependency in this card.
            let badges = [
                post.is_pinned.then(|| tr("Comments.Pinned by", "Pinned")),
                post.is_owner
                    .then(|| tr("Comments.From creator", "From creator")),
                post.is_verified.then(|| tr("Channel.Verified", "Verified")),
                post.is_hearted.then(|| tr("Comments.Hearted", "Hearted")),
                post.is_edited.then(|| tr("Comments.Edited", "(edited)")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" • ");
            let attachment_lines = post.attachment_lines.clone();
            // A known attachment with no readable lines still
            // names itself instead of vanishing from the card.
            let attachment_fallback = attachment_lines.is_empty().then(|| match post
                .attachment_kind
                .as_str()
            {
                "poll" => Some(tr("Channel.Posts.Poll", "Poll")),
                "quiz" => Some(tr("Channel.Posts.Quiz", "Quiz")),
                "playlist" => Some(tr("Playlist.Playlist", "Playlist")),
                "sharedPost" => Some(tr(
                    "Channel.Posts.Original post unavailable",
                    "Original post unavailable",
                )),
                _ => None,
            }).flatten();
            // The locale template names {votes}, tr_count fills
            // {count}; substitute both so neither leaks raw.
            let votes = post.total_votes.map(|votes| {
                tr_count(
                    "Channel.Posts.votes",
                    "{count} votes",
                    votes,
                    &format_count(votes),
                )
                .replace("{votes}", &format_count(votes))
            });
            view! {
                <article class="postCard">
                    <header>
                        {(!post.author_thumbnail.is_empty()).then(|| {
                            view! {
                                <img
                                    class="authorThumbnail"
                                    src=post.author_thumbnail.clone()
                                    alt=""
                                    loading="lazy"
                                />
                            }
                        })}
                        <span class="postAuthor">{post.author}</span>
                        {(!badges.is_empty()).then(|| {
                            view! { <span class="postBadges">{badges}</span> }
                        })}
                        {(!post.published_text.is_empty()).then(|| {
                            view! { <span class="publishedText">{post.published_text.clone()}</span> }
                        })}
                    </header>
                    {(!post.text.is_empty()).then(|| view! { <p>{post.text.clone()}</p> })}
                    {post
                        .image_urls
                        .into_iter()
                        .map(|url| view! { <img class="postImage" src=url alt="" loading="lazy"/> })
                        .collect_view()}
                    {post.video.map(|video| {
                        view! { <VideoList videos=vec![video]/> }
                    })}
                    {(!attachment_lines.is_empty()).then(|| {
                        view! {
                            <ul class="postAttachment">
                                {attachment_lines
                                    .into_iter()
                                    .map(|line| view! { <li>{line}</li> })
                                    .collect_view()}
                            </ul>
                        }
                    })}
                    {attachment_fallback.map(|label| {
                        view! { <p class="postAttachment">{label}</p> }
                    })}
                    {votes.map(|votes| view! { <p class="postCounts">{votes}</p> })}
                    {(!counts.is_empty()).then(|| view! { <p class="postCounts">{counts}</p> })}
                </article>
            }
            .into_any()
        }
    }
}

// ------------------------------------------------------- channel tabs
//
// Community and in-channel Search (Channel.vue). The shell fetches
// `channels/{id}/community` and `channels/{id}/search?q=&page=` from
// Invidious and hands the documents over; these screens never fetch.
// Local-API (youtubei) shapes are not read here: community posts
// arrive parsed by `parseInvidiousCommunityData` or raw, search rows
// are the Invidious video/playlist objects `searchInvidiousChannel`
// returns, optionally pre-typed with `channelSearchResultType`.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommunityPage {
    pub posts: Vec<PostInfo>,
    /// Continuation token for the next page, when the doc has one.
    pub continuation: Option<String>,
}

/// Reads `{comments: [...], continuation}` (raw Invidious),
/// `{posts: [...]}` (parsed), a bare array, or the merged channel
/// doc's `tabItems`. Posts without an id drop and duplicate ids
/// collapse to the first, feed order kept.
pub fn community_page_from_value(doc: &Value) -> CommunityPage {
    // The first spelling that yields a usable row wins: a
    // `comments` array of id-less error rows must not shadow
    // the real `posts` behind it. The scan caps like the feed
    // merge, so a hostile page cannot make either pass walk
    // an unbounded array of duplicates.
    let usable = |items: &[Value]| {
        items.iter().take(10_000).any(|item| {
            bounded_post_id(&text(item, "postId")).is_some()
                || bounded_post_id(&text(item, "commentId")).is_some()
        })
    };
    let items = match doc.as_array() {
        Some(items) => items.as_slice(),
        None => ["comments", "posts", "tabItems", "results"]
            .iter()
            .map(|key| array(doc, key))
            .find(|items| usable(items))
            .unwrap_or(&[]),
    };
    // Dedupe on the trimmed id before parsing: a duplicate or
    // id-less row never pays the strip/clean cost, and the
    // list caps so a hostile page cannot mount unbounded cards
    // (merged load-more pages stay far below this).
    let mut seen = HashSet::new();
    let mut posts = Vec::new();
    for item in items.iter().take(10_000) {
        if posts.len() >= 2000 {
            break;
        }
        let id = bounded_post_id(&text(item, "postId"))
            .or_else(|| bounded_post_id(&text(item, "commentId")));
        if id.is_some_and(|id| seen.insert(id)) {
            posts.push(PostInfo::from_value(item));
        }
    }
    CommunityPage {
        posts,
        continuation: doc
            .get("continuation")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|token| {
                !token.is_empty()
                    && token.len() <= 4096
                    && !token.chars().any(|c| c.is_control() || c.is_whitespace())
            })
            .map(str::to_owned),
    }
}

/// The tab's local filter (`communityQuery` in Channel.vue) over
/// post text and author.
pub fn filter_community_posts(posts: &[PostInfo], query: &str) -> Vec<PostInfo> {
    // Lowercase the query once, not once per post (`matches`
    // re-lowercases it for every row on every keystroke).
    let query = query.trim().to_lowercase();
    posts
        .iter()
        .filter(|post| {
            query.is_empty()
                || post.text.to_lowercase().contains(&query)
                || post.author.to_lowercase().contains(&query)
        })
        .cloned()
        .collect()
}

/// Panel `loading`/`error` props as one `FeedStatus`: a non-empty
/// error wins over loading, so a failed load-more stays visible
/// above the entries already shown.
pub fn panel_feed_status(loading: bool, error: Option<&str>) -> FeedStatus {
    match error
        .map(|message| clean_line(message, 500))
        .filter(|message| !message.is_empty())
    {
        Some(message) => FeedStatus::Error(message),
        None if loading => FeedStatus::Loading,
        None => FeedStatus::Ready,
    }
}

/// Channel Community tab: local post search (shown like Channel.vue,
/// once there is more than one post or a query), post cards, and
/// fetch-more while a continuation exists. Loading and error keep
/// any posts already shown, as `FeedStatus` promises.
#[component]
pub fn ChannelCommunity(
    #[prop(default = Vec::new())] posts: Vec<PostInfo>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = false)] has_more: bool,
    #[prop(optional)] on_open: Option<Callback<String>>,
    #[prop(optional)] on_fetch_more: Option<Callback<()>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    channel_community_view(posts, status, has_more, on_open, on_fetch_more, on_retry)
}

/// Community panel for shell wiring: posts come from props, the
/// fetch-more button shows exactly while `on_load_more` is supplied
/// (the shell drops it when no continuation remains), and
/// `loading`/`error` map through [`panel_feed_status`]. A loading
/// line also shows above posts already on screen, where the tab
/// body itself only reports loading for an empty list.
#[component]
pub fn CommunityPanel(
    #[prop(default = Vec::new())] posts: Vec<PostInfo>,
    #[prop(default = false)] loading: bool,
    #[prop(default = None)] error: Option<String>,
    #[prop(default = None)] on_load_more: Option<Callback<()>>,
    #[prop(optional)] on_open: Option<Callback<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let status = panel_feed_status(loading, error.as_deref());
    let show_loading = status == FeedStatus::Loading && !posts.is_empty();
    view! {
        <div class="communityPanelWrap">
            {show_loading.then(|| {
                view! { <p role="status">{tr("Global.Loading", "Loading…")}</p> }
            })}
            {channel_community_view(
                posts,
                status,
                on_load_more.is_some(),
                on_open,
                on_load_more,
                on_retry,
            )}
        </div>
    }
}

fn channel_community_view(
    posts: Vec<PostInfo>,
    status: FeedStatus,
    has_more: bool,
    on_open: Option<Callback<String>>,
    on_fetch_more: Option<Callback<()>>,
    on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let (query, set_query) = signal(String::new());
    let total = posts.len();
    let error = match &status {
        FeedStatus::Error(message) => Some(message.clone()),
        _ => None,
    };
    let loading = matches!(status, FeedStatus::Loading);
    view! {
        <section
            id="communityPanel"
            class="communityPanel"
            role="tabpanel"
            aria-labelledby="communityTab"
        >
            {error.map(|message| {
                view! {
                    <div>
                        <p role="alert">{message}</p>
                        {on_retry.map(|on_retry| {
                            view! {
                                <button on:click=move |_| on_retry.run(())>
                                    {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                                </button>
                            }
                        })}
                    </div>
                }
            })}
            {move || {
                (total > 1 || !query.get().is_empty()).then(|| {
                    view! {
                        <input
                            type="search"
                            class="channelListSearch"
                            maxlength="255"
                            placeholder=tr("Form Inputs.Search Text Hint", "Enter search terms")
                            aria-label=tr("Channel.Posts.Search Posts", "Search Posts")
                            prop:value=move || query.get()
                            on:input=move |ev| set_query.set(event_target_value(&ev))
                        />
                    }
                })
            }}
            {move || {
                let shown = filter_community_posts(&posts, &query.get());
                if !shown.is_empty() {
                    return view! {
                        <div class="communityPosts">
                            {shown
                                .into_iter()
                                .map(|post| {
                                    let post_id = post.post_id.clone();
                                    view! {
                                        <div class="communityPost">
                                            <Post post=post/>
                                            {on_open.map(|on_open| {
                                                view! {
                                                    <button on:click=move |_| {
                                                        on_open.run(post_id.clone())
                                                    }>
                                                        {tr(
                                                            "Channel.Posts.View Full Post",
                                                            "View Full Post",
                                                        )}
                                                    </button>
                                                }
                                            })}
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                        .into_any();
                }
                if loading {
                    view! { <p role="status">{tr("Global.Loading", "Loading…")}</p> }.into_any()
                } else if total > 0 {
                    // Posts exist; the local filter hid them all.
                    view! {
                        <p class="empty" role="status">
                            {tr(
                                "Channel.Your search results have returned 0 results",
                                "Your search results have returned 0 results",
                            )}
                        </p>
                    }
                        .into_any()
                } else if matches!(status, FeedStatus::Error(_)) {
                    // The alert above already says what happened.
                    view! { <span></span> }.into_any()
                } else {
                    view! {
                        <p class="empty">
                            {tr(
                                "Channel.Posts.This channel currently does not have any posts",
                                "This channel currently does not have any posts",
                            )}
                        </p>
                    }
                        .into_any()
                }
            }}
            {fetch_more_state(has_more, on_fetch_more.is_some(), loading).map(|disabled| {
                view! {
                    <button
                        disabled=disabled
                        on:click=move |_| {
                            if let Some(on_fetch_more) = on_fetch_more {
                                on_fetch_more.run(());
                            }
                        }
                    >
                        {tr("Search Filters.Fetch more results", "Fetch more results")}
                    </button>
                }
            })}
        </section>
    }
}

/// One in-channel search row; `kind` is a `CHANNEL_SEARCH_FILTERS`
/// value from `channel-search.js` (`videos`, `shorts`, `live`,
/// `playlists`, `unlisted`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelSearchResult {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub author: String,
    pub length_seconds: i64,
    pub published_ms: Option<i64>,
    pub video_count: Option<i64>,
}

impl ChannelSearchResult {
    /// `getInvidiousChannelSearchResultType`: playlists by type,
    /// live/upcoming next, then the 180s short fallback. A supplied
    /// `channelSearchResultType` (saved/unlisted rows) wins.
    pub fn from_value(doc: &Value) -> Self {
        let supplied = text(doc, "channelSearchResultType").trim().to_lowercase();
        let length_seconds = number(doc, "lengthSeconds").unwrap_or(0).max(0);
        let kind = if CHANNEL_SEARCH_FILTERS
            .iter()
            .any(|(id, _)| *id == supplied && supplied != "all")
        {
            supplied
        } else if text(doc, "type").trim().eq_ignore_ascii_case("playlist") {
            "playlists".to_owned()
        } else if flag(doc, "liveNow") || flag(doc, "isUpcoming") {
            "live".to_owned()
        } else if (1..=180).contains(&length_seconds) {
            "shorts".to_owned()
        } else {
            "videos".to_owned()
        };
        let id = if kind == "playlists" {
            text(doc, "playlistId")
        } else {
            text(doc, "videoId")
        };
        Self {
            kind,
            id: bounded_id(&if id.trim().is_empty() {
                text(doc, "id")
            } else {
                id
            }),
            title: clean_line(&text(doc, "title"), 500),
            author: clean_line(&text(doc, "author"), 500),
            length_seconds,
            // Invidious `published` is epoch seconds, local rows
            // carry milliseconds; magnitude tells them apart
            // (same rule as `VideoItem`), so a mixed list sorts
            // by date, not by unit. Non-positive is no date.
            published_ms: number(doc, "published").filter(|n| *n > 0).map(|n| {
                if n < 10_000_000_000 {
                    n * 1000
                } else {
                    n
                }
            }),
            video_count: clean_count([number(doc, "videoCount")]),
        }
    }
}

/// Reads the bare Invidious array, Yattee's `{videos: [...]}` wrap,
/// `{results: [...]}` or the merged doc's `tabItems`. Rows without
/// an id or title drop; duplicate kind+id collapse to the first.
pub fn channel_search_results_from_value(doc: &Value) -> Vec<ChannelSearchResult> {
    let items = match doc.as_array() {
        Some(items) => items.as_slice(),
        None => ["tabItems", "results", "videos"]
            .iter()
            .map(|key| array(doc, key))
            .find(|items| !items.is_empty())
            .unwrap_or(&[]),
    };
    let mut seen = HashSet::new();
    items
        .iter()
        .take(10_000)
        .map(ChannelSearchResult::from_value)
        .filter(|row| {
            !row.id.is_empty()
                && !row.title.is_empty()
                // Same video as shorts and videos is one row;
                // playlists keep their own ID namespace.
                && seen.insert((row.kind == "playlists", row.id.clone()))
        })
        .collect()
}

/// Result-type filters in display order (`channel-search.js`).
pub const CHANNEL_SEARCH_FILTERS: &[(&str, &str)] = &[
    ("all", "All"),
    ("videos", "Videos"),
    ("shorts", "Shorts"),
    ("live", "Live"),
    ("playlists", "Playlists"),
    ("unlisted", "Unlisted"),
];

/// Localized filter label; the const label is the fallback.
pub fn channel_search_filter_label(id: &str, fallback: &str) -> String {
    let key = match id {
        "all" => "Channel.All Results",
        "videos" => "Global.Videos",
        "shorts" => "Global.Shorts",
        "live" => "Global.Live",
        "playlists" => "Channel.Playlists.Playlists",
        "unlisted" => "Video.Unlisted",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// Unknown filters fall back to `all`, as a new search resets it.
pub fn normalize_channel_search_filter(requested: &str) -> &'static str {
    CHANNEL_SEARCH_FILTERS
        .iter()
        .map(|(id, _)| *id)
        .find(|id| *id == requested)
        .unwrap_or("all")
}

/// `availableChannelSearchFilters`: `all`, then one per visible
/// channel tab, plus `unlisted` only when such a row exists. With
/// no tab list supplied, kinds present in the results stand in.
pub fn available_channel_search_filters(
    results: &[ChannelSearchResult],
    visible_tabs: &[String],
) -> Vec<&'static str> {
    CHANNEL_SEARCH_FILTERS
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| match *id {
            "all" => true,
            "unlisted" => results.iter().any(|row| row.kind == "unlisted"),
            kind => {
                if visible_tabs.is_empty() {
                    results.iter().any(|row| row.kind == kind)
                } else {
                    visible_tabs.iter().any(|tab| tab == kind)
                }
            }
        })
        .collect()
}

/// `filterChannelSearchResults`.
pub fn filter_channel_search_results(
    results: &[ChannelSearchResult],
    filter: &str,
) -> Vec<ChannelSearchResult> {
    let filter = normalize_channel_search_filter(filter);
    results
        .iter()
        .filter(|row| filter == "all" || row.kind == filter)
        .cloned()
        .collect()
}

/// `relevance` keeps the fetched order; `newest`/`oldest` sort by
/// publish time, rows without one last either way.
pub fn sort_channel_search_results(
    mut results: Vec<ChannelSearchResult>,
    sort: &str,
) -> Vec<ChannelSearchResult> {
    match sort {
        "newest" | "oldest" => {
            let newest = sort == "newest";
            results.sort_by(|a, b| match (a.published_ms, b.published_ms) {
                (Some(a), Some(b)) => {
                    if newest {
                        b.cmp(&a)
                    } else {
                        a.cmp(&b)
                    }
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
        }
        _ => {}
    }
    results
}

fn channel_search_meta(row: &ChannelSearchResult) -> String {
    let mut parts = Vec::new();
    if !row.author.is_empty() {
        parts.push(row.author.clone());
    }
    match row.kind.as_str() {
        "live" => parts.push(tr("Global.Live", "Live")),
        "playlists" => {
            if let Some(count) = row.video_count.filter(|n| *n >= 0) {
                parts.push(tr_count(
                    "Global.Counts.Video Count",
                    "{count} videos",
                    count,
                    &format_count(count),
                ));
            }
        }
        _ if row.length_seconds > 0 => parts.push(format_duration(row.length_seconds)),
        _ => {}
    }
    parts.join(" • ")
}

/// What a channel-search submit does: with an `on_search` callback
/// the shell fetches and supplies fresh results through props, so
/// the query is never only a local filter; without one the panel
/// filters the supplied results itself. The query is trimmed
/// either way, and an empty remote query still reaches the shell
/// so it can clear back to the unsearched tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelSearchSubmit {
    Remote(String),
    Local(String),
}

pub fn channel_search_submit(query: &str, has_on_search: bool) -> ChannelSearchSubmit {
    let query = query.trim().to_owned();
    if has_on_search {
        ChannelSearchSubmit::Remote(query)
    } else {
        ChannelSearchSubmit::Local(query)
    }
}

/// The local fallback filter over title and author.
pub fn filter_channel_search_by_query(
    results: &[ChannelSearchResult],
    query: &str,
) -> Vec<ChannelSearchResult> {
    results
        .iter()
        .filter(|row| matches(query, &[&row.title, &row.author]))
        .cloned()
        .collect()
}

/// Rows the panel shows for a submitted query: remote results are
/// the props exactly as supplied (the shell already searched),
/// local results pass through the fallback filter.
pub fn channel_search_panel_results(
    results: &[ChannelSearchResult],
    submitted_query: &str,
    remote: bool,
) -> Vec<ChannelSearchResult> {
    if remote {
        results.to_vec()
    } else {
        filter_channel_search_by_query(results, submitted_query)
    }
}

/// In-channel Search tab: result-type filters, relevance/newest/
/// oldest sort (shown like Channel.vue, with more pages or more
/// than one result), and the rows. `unavailable` is the channel
/// refusing search; it is not an empty result.
#[component]
pub fn ChannelSearch(
    #[prop(default = String::new())] query: String,
    #[prop(default = Vec::new())] results: Vec<ChannelSearchResult>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = false)] unavailable: bool,
    #[prop(default = Vec::new())] tabs: Vec<String>,
    #[prop(default = false)] has_more: bool,
    #[prop(optional)] on_open: Option<Callback<ChannelSearchResult>>,
    #[prop(optional)] on_fetch_more: Option<Callback<()>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    channel_search_view(
        query,
        results,
        status,
        unavailable,
        tabs,
        has_more,
        on_open,
        on_fetch_more,
        on_retry,
    )
}

/// Channel Search panel for shell wiring: a search form over the
/// tab body. Submitting calls `on_search` with the trimmed query
/// when supplied and the rows then come from the `results` prop
/// untouched; without `on_search` the submit filters `results`
/// locally by title/author, starting from the initial `query`.
/// The fetch-more button shows exactly while `on_load_more` is
/// supplied, and `loading`/`error` map through
/// [`panel_feed_status`], with a loading line above rows already
/// on screen. Result-type filters derive from the rows shown; the
/// tab-list and unavailable states stay on [`ChannelSearch`].
#[component]
pub fn ChannelSearchPanel(
    #[prop(default = String::new())] query: String,
    #[prop(default = Vec::new())] results: Vec<ChannelSearchResult>,
    #[prop(default = false)] loading: bool,
    #[prop(default = None)] error: Option<String>,
    #[prop(optional)] on_search: Option<Callback<String>>,
    #[prop(default = None)] on_load_more: Option<Callback<()>>,
    #[prop(optional)] on_open: Option<Callback<ChannelSearchResult>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let remote = on_search.is_some();
    let (input, set_input) = signal(query.clone());
    let (submitted, set_submitted) = signal(if remote { String::new() } else { query });
    let status = panel_feed_status(loading, error.as_deref());
    let show_loading = status == FeedStatus::Loading && !results.is_empty();
    view! {
        <div class="channelSearchPanel">
            <form
                class="channelSearchForm"
                on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    match channel_search_submit(&input.get(), remote) {
                        ChannelSearchSubmit::Remote(query) => {
                            if let Some(on_search) = on_search {
                                on_search.run(query);
                            }
                        }
                        ChannelSearchSubmit::Local(query) => set_submitted.set(query),
                    }
                }
            >
                <input
                    type="search"
                    class="channelListSearch"
                    maxlength="255"
                    placeholder=tr("Form Inputs.Search Text Hint", "Enter search terms")
                    aria-label=tr("Channel.Search Channel", "Search Channel")
                    prop:value=move || input.get()
                    on:input=move |ev| set_input.set(event_target_value(&ev))
                />
                <button type="submit">{tr("Search", "Search")}</button>
            </form>
            {show_loading.then(|| {
                view! { <p role="status">{tr("Global.Loading", "Loading…")}</p> }
            })}
            {move || {
                channel_search_view(
                    String::new(),
                    channel_search_panel_results(&results, &submitted.get(), remote),
                    status.clone(),
                    false,
                    Vec::new(),
                    on_load_more.is_some(),
                    on_open,
                    on_load_more,
                    on_retry,
                )
            }}
        </div>
    }
}

#[allow(clippy::too_many_arguments)]
fn channel_search_view(
    query: String,
    results: Vec<ChannelSearchResult>,
    status: FeedStatus,
    unavailable: bool,
    tabs: Vec<String>,
    has_more: bool,
    on_open: Option<Callback<ChannelSearchResult>>,
    on_fetch_more: Option<Callback<()>>,
    on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let (filter, set_filter) = signal("all".to_owned());
    let (sort, set_sort) = signal("relevance".to_owned());
    let total = results.len();
    let filters = available_channel_search_filters(&results, &tabs);
    let error = match &status {
        FeedStatus::Error(message) => Some(message.clone()),
        _ => None,
    };
    let loading = matches!(status, FeedStatus::Loading);
    let failed = error.is_some();
    view! {
        <section class="channelSearch" role="tabpanel" aria-labelledby="searchTab">
            {(!query.is_empty()).then(|| view! { <p class="channelSearchQuery">{query}</p> })}
            {error.map(|message| {
                view! {
                    <div>
                        <p role="alert">{message}</p>
                        {on_retry.map(|on_retry| {
                            view! {
                                <button on:click=move |_| on_retry.run(())>
                                    {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                                </button>
                            }
                        })}
                    </div>
                }
            })}
            <div class="channelSearchControls">
                <div
                    class="channelSearchFilters"
                    role="group"
                    aria-label=tr("Channel.Search Result Types", "Search result types")
                >
                    {filters
                        .into_iter()
                        .map(|id| {
                            let label = CHANNEL_SEARCH_FILTERS
                                .iter()
                                .find(|(known, _)| *known == id)
                                .map(|(known, fallback)| {
                                    channel_search_filter_label(known, fallback)
                                })
                                .unwrap_or_else(|| id.to_owned());
                            let active = id.to_owned();
                            let pressed = id.to_owned();
                            view! {
                                <button
                                    type="button"
                                    class="channelSearchFilter"
                                    class:selected=move || filter.get() == active
                                    aria-pressed=move || (filter.get() == pressed).to_string()
                                    on:click=move |_| set_filter.set(id.to_owned())
                                >
                                    {label}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                {(has_more || total > 1).then(|| {
                    view! {
                        <select
                            class="channelSearchSort"
                            aria-label=tr("Global.Sort By", "Sort By")
                            on:change=move |ev| set_sort.set(event_target_value(&ev))
                        >
                            <option value="relevance" prop:selected=true>
                                {tr("Search Filters.Prioritize.Most Relevant", "Most Relevant")}
                            </option>
                            <option value="newest">
                                {tr("Channel.Videos.Sort Types.Newest", "Newest")}
                            </option>
                            <option value="oldest">
                                {tr("Channel.Videos.Sort Types.Oldest", "Oldest")}
                            </option>
                        </select>
                    }
                })}
            </div>
            {move || {
                let shown = sort_channel_search_results(
                    filter_channel_search_results(&results, &filter.get()),
                    &sort.get(),
                );
                if !shown.is_empty() {
                    return view! {
                        <ul class="channelSearchResults">
                            {shown
                                .into_iter()
                                .map(|row| {
                                    let opened = row.clone();
                                    let meta = channel_search_meta(&row);
                                    view! {
                                        <li>
                                            <button
                                                class="search-result"
                                                disabled=on_open.is_none()
                                                data-kind=row.kind.clone()
                                                on:click=move |_| {
                                                    if let Some(on_open) = on_open {
                                                        on_open.run(opened.clone());
                                                    }
                                                }
                                            >
                                                <span class="result-title">{row.title}</span>
                                                {(!meta.is_empty()).then(|| {
                                                    view! {
                                                        <span class="result-subtitle">{meta}</span>
                                                    }
                                                })}
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any();
                }
                if loading {
                    view! { <p role="status">{tr("Global.Loading", "Loading…")}</p> }.into_any()
                } else if unavailable {
                    view! {
                        <p class="empty" role="status">
                            {tr(
                                "Channel.This channel does not allow searching",
                                "This channel does not allow searching",
                            )}
                        </p>
                    }
                        .into_any()
                } else if failed && total == 0 {
                    view! { <span></span> }.into_any()
                } else {
                    view! {
                        <p class="empty">
                            {tr(
                                "Channel.Your search results have returned 0 results",
                                "Your search results have returned 0 results",
                            )}
                        </p>
                    }
                        .into_any()
                }
            }}
            {fetch_more_state(has_more, on_fetch_more.is_some(), loading).map(|disabled| {
                view! {
                    <button
                        disabled=disabled
                        on:click=move |_| {
                            if let Some(on_fetch_more) = on_fetch_more {
                                on_fetch_more.run(());
                            }
                        }
                    >
                        {tr("Search Filters.Fetch more results", "Fetch more results")}
                    </button>
                }
            })}
        </section>
    }
}

// --------------------------------------------------------- profile settings

pub const MAIN_PROFILE_ID: &str = "allChannels";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileSubscription {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub bg_color: String,
    pub text_color: String,
    /// `icon`, `emoji`, `image`, `initial`, or empty.
    pub icon_kind: String,
    pub icon_value: String,
    pub separate: bool,
    pub subscriptions: Vec<ProfileSubscription>,
}

impl Profile {
    /// Reads `{_id, name, bgColor, textColor, icon: {type, value},
    /// separate, subscriptions: [{id, name, thumbnail}]}`.
    pub fn from_value(doc: &Value) -> Self {
        let icon = doc.get("icon").unwrap_or(&Value::Null);
        let mut seen = HashSet::new();
        Self {
            id: {
                let id = text(doc, "_id");
                bounded_id(&if id.trim().is_empty() {
                    text(doc, "id")
                } else {
                    id
                })
            },
            name: clean_line(&text(doc, "name"), 200),
            bg_color: safe_color(&text(doc, "bgColor")),
            text_color: safe_color(&text(doc, "textColor")),
            icon_kind: clean_line(&text(icon, "type"), 32),
            icon_value: clean_line(&text(icon, "value"), 64),
            separate: flag(doc, "separate"),
            subscriptions: array(doc, "subscriptions")
                .iter()
                .take(10_000)
                .map(|sub| ProfileSubscription {
                    id: bounded_id(&text(sub, "id")),
                    name: clean_line(&text(sub, "name"), 500),
                    thumbnail: safe_image_url(&text(sub, "thumbnail")).unwrap_or_default(),
                })
                .filter(|sub| !sub.id.is_empty() && seen.insert(sub.id.clone()))
                .collect(),
        }
    }

    pub fn is_main(&self) -> bool {
        self.id == MAIN_PROFILE_ID
    }

    /// Avatar text: the emoji/icon value, else the name's initial.
    pub fn avatar_text(&self) -> String {
        if matches!(self.icon_kind.as_str(), "emoji" | "icon") && !self.icon_value.is_empty() {
            self.icon_value.clone()
        } else {
            self.name
                .chars()
                .next()
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_default()
        }
    }
}

pub fn profiles_from_value(doc: &Value) -> Vec<Profile> {
    let mut seen = HashSet::new();
    let mut profiles: Vec<Profile> = doc
        .as_array()
        .map(|items| {
            items
                .iter()
                .take(1000)
                .map(Profile::from_value)
                .filter(|profile| !profile.id.is_empty() && seen.insert(profile.id.clone()))
                .collect()
        })
        .unwrap_or_default();
    // Main profile first, the rest in stored order.
    profiles.sort_by_key(|profile| !profile.is_main());
    profiles
}

pub fn filter_profile_subscriptions<'a>(
    profile: &'a Profile,
    query: &str,
) -> Vec<&'a ProfileSubscription> {
    profile
        .subscriptions
        .iter()
        .filter(|sub| matches(query, &[&sub.name, &sub.id]))
        .collect()
}

/// Profile Manager: profile list, Customization / Manage Profile
/// Subscriptions tabs for the opened profile.
#[component]
pub fn ProfileSettings(
    #[prop(default = Vec::new())] profiles: Vec<Profile>,
    #[prop(optional)] on_select: Option<Callback<String>>,
    #[prop(optional)] on_create: Option<Callback<()>>,
) -> impl IntoView {
    let first = profiles
        .first()
        .map(|profile| profile.id.clone())
        .unwrap_or_default();
    let (opened, set_opened) = signal(first);
    let (tab, set_tab) = signal("customization".to_owned());
    let (query, set_query) = signal(String::new());
    let list = profiles.clone();
    view! {
        <section class="profileSettings">
            <h2 class="page-title">{tr("Profile.Profile Manager", "Profile Manager")}</h2>
            <div class="profileList">
                {list
                    .into_iter()
                    .map(|profile| {
                        let id = profile.id.clone();
                        let active = profile.id.clone();
                        let style = format!(
                            "background-color:{};color:{}",
                            profile.bg_color, profile.text_color
                        );
                        view! {
                            <button
                                class:openedProfile=move || opened.get() == active
                                style=style
                                on:click=move |_| {
                                    set_opened.set(id.clone());
                                    if let Some(on_select) = on_select {
                                        on_select.run(id.clone());
                                    }
                                }
                            >
                                <span class="profileAvatar">{profile.avatar_text()}</span>
                                {profile.name.clone()}
                                {profile
                                    .is_main()
                                    .then(|| view! { <span>{tr("Profile.Main suffix", " (main)")}</span> })}
                            </button>
                        }
                    })
                    .collect_view()}
                <button on:click=move |_| {
                    if let Some(on_create) = on_create {
                        on_create.run(());
                    }
                }>
                    {tr("Profile.Create New Profile", "Create New Profile")}
                </button>
            </div>
            <div role="tablist" aria-label=tr("Profile.Profile Settings", "Profile")>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "customization").to_string()
                    on:click=move |_| set_tab.set("customization".to_owned())
                >
                    {tr("Profile.Customization", "Customization")}
                </button>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "subscriptions").to_string()
                    on:click=move |_| set_tab.set("subscriptions".to_owned())
                >
                    {tr(
                        "Profile.Manage Profile Subscriptions",
                        "Manage Profile Subscriptions",
                    )}
                </button>
            </div>
            {move || {
                let Some(profile) = profiles.iter().find(|profile| profile.id == opened.get())
                else {
                    return view! { <p class="empty">{tr("Profile.No profiles", "No profiles")}</p> }
                        .into_any();
                };
                if tab.get() == "subscriptions" {
                    let rows: Vec<ProfileSubscription> =
                        filter_profile_subscriptions(profile, &query.get())
                            .into_iter()
                            .cloned()
                            .collect();
                    view! {
                        <div role="tabpanel">
                            <input
                                type="search"
                                placeholder=tr("Profile.Search subscriptions", "Search subscriptions")
                                aria-label=tr("Profile.Search subscriptions", "Search subscriptions")
                                prop:value=move || query.get()
                                on:input=move |ev| set_query.set(event_target_value(&ev))
                            />
                            <ul class="profileSubscriptions">
                                {rows
                                    .into_iter()
                                    .map(|sub| {
                                        let name = if sub.name.is_empty() {
                                            sub.id.clone()
                                        } else {
                                            sub.name.clone()
                                        };
                                        view! { <li>{name}</li> }
                                    })
                                    .collect_view()}
                            </ul>
                        </div>
                    }
                        .into_any()
                } else {
                    view! {
                        <div role="tabpanel" class="profileCustomization">
                            <p>{tr_format("Profile.Name", "Name: {name}", &[("name", &profile.name)])}</p>
                            <p>
                                {tr_format(
                                    "Profile.Background",
                                    "Background: {color}",
                                    &[("color", &profile.bg_color)],
                                )}
                            </p>
                            <p>
                                {tr_format(
                                    "Profile.Text",
                                    "Text: {color}",
                                    &[("color", &profile.text_color)],
                                )}
                            </p>
                            {(profile.separate).then(|| view! { <p>{tr("Profile.Keep Settings Separate", "Separate settings")}</p> })}
                        </div>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

// ------------------------------------------------------- settings panels
//
// Caller boundary: every panel except General from
// `SETTINGS_SECTION_COMPONENTS` in Settings.vue. Rows are the
// `setting=`/`setting-key=` controls of the matching
// `components/Settings/<Panel>/*.vue` files, in section order,
// with the Vue i18n key and its en-US label. Kind follows the
// control and the `settingsDefaults.js` default type: switches
// toggle, known Vue selects and sliders render as those controls
// (catalogs in `misc`), other numeric defaults edit as numbers,
// string defaults edit as text, array/object defaults as their
// JSON spelling, and the Yattee password as a password field.
// Custom controls without a setting key (theme gallery, data
// import/export and storage actions, sync pairing, account
// sign-in, download templates) are shell/native work and are
// not faked here. Storage stays with the shell: values arrive
// as the settings map and changes leave through `on_change`,
// the same `(key, value)` shape the General panel uses.

use super::misc::{
    enrich_setting_def, setting_select_options, setting_slider_spec, settings_panel_label,
    slider_position, slider_readout, slider_value, SettingDef, SettingKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPanelKind {
    Toggle,
    Text,
    Number,
    Json,
    Password,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsPanelRow {
    pub panel: &'static str,
    pub key: &'static str,
    pub label_key: &'static str,
    pub label: &'static str,
    pub kind: SettingsPanelKind,
}

const fn row(
    panel: &'static str,
    key: &'static str,
    label_key: &'static str,
    label: &'static str,
    kind: SettingsPanelKind,
) -> SettingsPanelRow {
    SettingsPanelRow {
        panel,
        key,
        label_key,
        label,
        kind,
    }
}

use SettingsPanelKind::{Json, Number, Password, Text, Toggle};

/// All non-General panel rows; see the boundary note above.
pub const SETTINGS_PANEL_ROWS: &[SettingsPanelRow] = &[
    row("appearance", "capacitorLayoutMode", "Settings.General Settings.Mobile Layout.Mobile Layout", "Mobile layout", Text),
    row("appearance", "tvLayout", "Settings.Theme Settings.TV Layout", "TV layout", Toggle),
    row("appearance", "uiScale", "Settings.Theme Settings.UI Scale", "UI scale", Number),
    row("appearance", "customTitleBar", "Settings.Theme Settings.Use Custom Title Bar", "Use custom title bar", Toggle),
    row("appearance", "uiDensity", "Settings.Theme Settings.UI Density.UI Density", "Spacing", Text),
    row("appearance", "uiRoundness", "Settings.Theme Settings.UI Roundness", "Corner roundness", Number),
    row("appearance", "modalBackdrop", "Settings.Theme Settings.Modal Backdrop.Modal Backdrop", "Dialog background", Text),
    row("appearance", "linkUnderline", "Settings.General Settings.Link Underlines.Link Underlines", "Link underlines", Text),
    row("appearance", "reducedMotion", "Settings.General Settings.Reduced Motion.Reduced Motion", "Reduced motion", Text),
    row("appearance", "animationSpeed", "Settings.Theme Settings.Animation Speed", "Animation speed", Number),
    row("appearance", "scrollSpeed", "Settings.Theme Settings.Scroll Speed", "Scroll speed", Number),
    row("appearance", "alwaysShowScrollbars", "Settings.Theme Settings.Always Show Scrollbars", "Always show scrollbars", Toggle),
    row("appearance", "scrollbarTrackClicks", "Settings.Theme Settings.Click Scrollbar Track to Scroll", "Click scrollbar track to scroll", Toggle),
    row("appearance", "scrollbarThumbWidth", "Settings.Theme Settings.Scrollbar Width", "Scrollbar width", Number),
    row("appearance", "expandSideBar", "Settings.Theme Settings.Expand Side Bar by Default", "Expand side bar by default", Toggle),
    row("appearance", "hideLabelsSideBar", "Settings.Theme Settings.Hide Side Bar Labels", "Hide side bar labels", Toggle),
    row("appearance", "hideSideBarOnWatchPages", "Settings.Theme Settings.Hide Side Bar on Watch Pages", "Hide side bar on watch pages", Toggle),
    row("appearance", "hideHeaderLogo", "Settings.Theme Settings.Hide OpenTubeX Header Logo", "Hide OpenTubeX header logo", Toggle),
    row("appearance", "moveDownloadsToAppHeader", "Settings.Theme Settings.Move Downloads to App Header", "Move downloads to app header", Toggle),
    row("appearance", "moveSettingsToAppHeader", "Settings.Theme Settings.Move Settings to App Header", "Move settings to app header", Toggle),
    row("appearance", "alwaysShowMobileSearchBar", "Settings.Theme Settings.Always Show Mobile Search Bar", "Always show mobile search bar", Toggle),
    row("appearance", "visibleSearchSuggestions", "Settings.Theme Settings.Visible Search Suggestions", "Visible search suggestions", Number),
    row("appearance", "appFont", "Settings.Theme Settings.Font.App Font", "App font", Json),
    row("appearance", "fontSize", "Settings.Theme Settings.Font Size", "Font size", Number),
    row("appearance", "mainColor", "Settings.Theme Settings.Main Color Theme.Main Color Theme", "Main Color Theme", Text),
    row("appearance", "secColor", "Settings.Theme Settings.Secondary Color Theme", "Secondary Color Theme", Text),
    row("appearance", "iconPack", "Settings.Theme Settings.Icon Pack.Icon Pack", "Icon pack", Text),
    row("appearance", "listType", "Settings.General Settings.Video View Type.Video View Type", "Video layout", Text),
    row("appearance", "gridColumns", "Settings.General Settings.Grid Columns.Grid Columns", "Grid columns", Number),
    row("appearance", "thumbnailSize", "Settings.Theme Settings.Thumbnail Size", "Thumbnail size", Number),
    row("appearance", "playlistViewType", "Settings.General Settings.Playlist View Type.Playlist View Type", "Playlist layout", Text),
    row("appearance", "playlistGridColumns", "Settings.General Settings.Grid Columns.Playlist Grid Columns", "Playlist grid columns", Number),
    row("appearance", "playlistThumbnailSize", "Settings.Theme Settings.Playlist Thumbnail Size", "Playlist thumbnail size", Number),
    row("appearance", "titleLineLimit", "Settings.General Settings.Title Lines.Title Lines", "Title lines", Number),
    row("appearance", "showDistractionFreeTitles", "Settings.Distraction Free Settings.Display Titles Without Excessive Capitalisation", "Display titles without excessive capitalization and punctuation", Toggle),
    row("appearance", "shortenViewCounts", "Settings.Distraction Free Settings.Shorten View Counts", "Shorten view, comment and comment like counts", Toggle),
    row("appearance", "showWatchDates", "Settings.Distraction Free Settings.Show Watch Dates", "Show watch dates", Toggle),
    row("appearance", "showVideoMenuButton", "Settings.General Settings.Show Video Menu Button", "Show menu buttons on videos and playlists", Toggle),
    row("appearance", "showQueueMenuButtons", "Settings.General Settings.Show Queue Menu Buttons", "Show menu buttons in the queue", Toggle),
    row("appearance", "showWatchPlaylistMenuButtons", "Settings.General Settings.Show Watch Playlist Menu Buttons", "Show menu buttons in the playlist panel", Toggle),
    row("appearance", "extraThumbnailAction", "Settings.General Settings.Extra Thumbnail Action Button.Extra Thumbnail Action Button", "Extra button on thumbnails", Text),
    row("appearance", "thumbnailPreference", "Settings.General Settings.Thumbnail Preference.Thumbnail Preference", "Thumbnail preference", Text),
    row("appearance", "thumbnailPreviewMode", "Settings.General Settings.Thumbnail Previews", "Thumbnail previews", Text),
    row("appearance", "thumbnailDataSaverMode", "Settings.General Settings.Data Saver Thumbnails", "Data saver thumbnails", Text),
    row("playback", "preferredCaptionLocale", "Settings.Player Settings.Caption Appearance.Preferred Language", "Preferred caption language", Text),
    row("playback", "enableCaptionTranslations", "Settings.Player Settings.Caption Appearance.Auto-select Translated Captions", "Auto-select translated captions", Toggle),
    row("playback", "defaultQuality", "Settings.Player Settings.Default Quality.Default Quality", "Default quality", Text),
    row("playback", "meteredNetworkQualityLimit", "Settings.Player Settings.Quality Limit on Metered Networks.Quality Limit on Metered Networks", "Quality limit on metered networks", Text),
    row("playback", "defaultVideoFormat", "Settings.Player Settings.Default Media Format.Default Media Format", "Default media format", Text),
    row("playback", "bufferAhead", "Settings.Player Settings.Buffering.Buffer Ahead", "Buffer ahead", Number),
    row("playback", "bufferBehind", "Settings.Player Settings.Buffering.Rewind Buffer", "Rewind buffer", Number),
    row("playback", "bufferBeforePlaying", "Settings.Player Settings.Buffering.Buffer Before Playing", "Buffer before playing", Number),
    row("playback", "enableSubtitlesByDefault", "Settings.Player Settings.Turn on Subtitles by Default", "Enable subtitles by default", Toggle),
    row("playback", "autoSelectDubs", "Settings.Player Settings.Auto Select Dubs", "Dub videos in languages you don't read", Toggle),
    row("playback", "autoOpenChapters", "Settings.Player Settings.Automatically Open Chapters", "Automatically open chapters", Toggle),
    row("playback", "ambientMode", "Global.Ambient Mode", "Ambient Mode", Toggle),
    row("playback", "ambientModeStrength", "Settings.Player Settings.Ambient Mode Strength", "Ambient Mode strength", Number),
    row("playback", "expandedAmbientMode", "Settings.Player Settings.Expanded Ambient Mode", "Expanded Ambient Mode", Toggle),
    row("playback", "musicVisualizer", "Settings.Player Settings.Music Visualizer", "Music visualizer", Toggle),
    row("playback", "pauseOnStreamRecovery", "Settings.Player Settings.Pause on Stream Recovery", "Pause after playback errors", Toggle),
    row("playback", "continuePlaybackWhenScreenIsLocked", "Settings.Player Settings.Continue Playback When Screen Is Locked", "Continue playback when the screen is locked", Toggle),
    row("playback", "switchToAudioInBackground", "Settings.Player Settings.Switch to Audio in Background", "Switch to audio formats in the background", Toggle),
    row("playback", "ignoreHeadphoneControls", "Settings.Player Settings.Ignore Headphone Controls", "Ignore headphone controls", Toggle),
    row("playback", "rememberVolume", "Settings.Player Settings.Remember Volume", "Remember volume", Toggle),
    row("playback", "defaultVolume", "Settings.Player Settings.Default Volume", "Default volume", Number),
    row("playback", "videoVolumeInterval", "Settings.Player Settings.Video Volume Interval", "Volume steps", Number),
    row("playback", "normalizeLoudness", "Settings.Player Settings.Normalize Loudness", "Normalize loudness", Toggle),
    row("playback", "pauseWhenMuted", "Settings.Player Settings.Pause When Muted", "Pause when muted", Toggle),
    row("playback", "defaultSkipInterval", "Settings.Player Settings.Fast-Forward Interval", "Fast-forward interval", Number),
    row("playback", "defaultRewindInterval", "Settings.Player Settings.Rewind Interval", "Rewind interval", Number),
    row("playback", "seekIntervalMultiplyByPlaybackRate", "Settings.Player Settings.Multiply Seek Interval by Playback Rate", "Skip farther at higher speeds", Toggle),
    row("playback", "rewindOnResume", "Settings.Player Settings.Rewind on Resume", "Rewind on resume", Number),
    row("playback", "rewindOnResumeMinimumPause", "Settings.Player Settings.Minimum Pause Before Rewinding", "Minimum pause before rewinding", Number),
    row("playback", "enableSeekHistory", "Settings.Player Settings.Enable Seek History", "Remember where you skipped from", Toggle),
    row("playback", "autoplayVideos", "Settings.Player Settings.Autoplay Videos", "Start videos automatically", Toggle),
    row("playback", "autoplayPlaylists", "Settings.Player Settings.Autoplay Playlists", "Autoplay playlist videos", Toggle),
    row("playback", "playNextVideo", "Settings.Player Settings.Play Next Video", "Autoplay recommended videos", Toggle),
    row("playback", "skipUnavailablePlaylistVideos", "Settings.Player Settings.Skip Unavailable Playlist Videos", "Skip unavailable playlist videos", Toggle),
    row("playback", "showUpNextPrompt", "Settings.Player Settings.Show Up Next Prompt", "Show Up Next before videos end", Toggle),
    row("playback", "defaultInterval", "Settings.Player Settings.Next Video Interval", "Autoplay countdown timer", Number),
    row("playback", "defaultAutoplayInterruptionIntervalHours", "Settings.Player Settings.Autoplay Interruption Timer", "Autoplay interruption timer", Number),
    row("playback", "defaultPlayback", "Settings.Player Settings.Default Playback Rate", "Default playback speed", Number),
    row("playback", "maxVideoPlaybackRate", "Settings.Player Settings.Max Video Playback Rate", "Maximum playback speed", Number),
    row("playback", "videoPlaybackRateInterval", "Settings.Player Settings.Video Playback Rate Interval", "Playback speed steps", Number),
    row("playback", "holdPlaybackRateMultiplier", "Settings.Player Settings.Hold to Speed Up.Hold to Speed Up", "Hold to speed up", Number),
    row("playback", "showPlaybackRateAdjustedTimestamp", "Settings.Player Settings.Show Playback Rate Adjusted Timestamp", "Show times adjusted to the playback speed", Toggle),
    row("playback", "useQuickPlaybackSpeedBar", "Settings.Player Settings.Use Quick Playback Speed Bar", "Use quick playback speed bar", Toggle),
    row("playback", "useCustomShortsPlayer", "Settings.Player Settings.Use YouTube-style Shorts", "Use YouTube-style Shorts", Toggle),
    row("playback", "loopShorts", "Settings.Player Settings.Loop Shorts", "Loop Shorts", Toggle),
    row("playback", "autoplayNextShort", "Settings.Player Settings.Autoplay Next Short", "Autoplay next Short", Toggle),
    row("playback", "usePlayerMenuGrid", "Settings.Theme Settings.Use Grid Player Menu", "Show the player menu as a grid", Toggle),
    row("playback", "useFrostedGlassPlayerUi", "Settings.Theme Settings.Frosted Glass Player UI", "Frosted glass player UI", Toggle),
    row("playback", "showVolumeBoostToggle", "Video.Player.Volume Boost.Volume Boost", "Volume Boost", Toggle),
    row("playback", "showMonoAudioToggle", "Settings.Player Settings.Mono Audio", "Mono audio", Toggle),
    row("playback", "showMusicModeToggle", "Video.Player.Music Mode", "Music Mode", Toggle),
    row("playback", "showSkipSilenceButton", "Settings.Player Settings.Skip Silence", "Skip silence", Toggle),
    row("playback", "enableSkipSilenceByDefault", "Settings.Player Settings.Player Controls.On by Default", "On by default", Toggle),
    row("playback", "showLightsOffToggle", "Settings.Player Settings.Lights Off", "Lights off", Toggle),
    row("playback", "showHideVideoToggle", "Video.Player.Hide Video", "Hide Video", Toggle),
    row("playback", "showMirrorVideoToggle", "Settings.Player Settings.Mirror Video", "Mirror video", Toggle),
    row("playback", "showRotateVideoMenu", "Video.Player.Rotate Video.Rotate Video", "Rotate Video", Toggle),
    row("playback", "castProtocols", "Settings.Player Settings.Player Controls.Cast To", "Cast to", Json),
    row("playback", "showSeekBarFilmstrip", "Settings.Player Settings.Player Controls.Seek Bar Filmstrip", "Seek bar filmstrip", Toggle),
    row("playback", "displayVideoPlayButton", "Settings.Player Settings.Player Controls.Center Play Button", "Center play button", Toggle),
    row("playback", "videoVolumeMouseScroll", "Settings.Player Settings.Scroll Volume Over Video Player", "Scroll volume over video player", Toggle),
    row("playback", "videoPlaybackRateMouseScroll", "Settings.Player Settings.Scroll Playback Rate Over Video Player", "Scroll playback rate over video player", Toggle),
    row("playback", "videoSkipMouseScroll", "Settings.Player Settings.Skip by Scrolling Over Video Player", "Skip by scrolling over video player", Toggle),
    row("playback", "navigationKeysFollowFocus", "Settings.Player Settings.Navigation Keys Follow Focus", "Navigation keys follow focus", Toggle),
    row("playback", "enableVideoZoom", "Settings.Player Settings.Enable Video Zoom", "Enable video zoom", Toggle),
    row("playback", "enableMobileFullscreenSwipe", "Settings.Player Settings.Swipe Up or Down to Enter or Exit Fullscreen", "Swipe up or down to enter or exit fullscreen", Toggle),
    row("playback", "enableMobileFullscreenSeek", "Settings.Player Settings.Swipe Left or Right to Seek in Fullscreen", "Swipe left or right to seek in fullscreen", Toggle),
    row("playback", "showMobileSeekPreview", "Settings.Player Settings.Show Swipe to Seek Preview", "Show swipe-to-seek preview", Toggle),
    row("playback", "enableDoubleTapSeek", "Settings.Player Settings.Double-Tap the Sides to Skip", "Double-tap the sides of the video to skip", Toggle),
    row("playback", "enableMobileChapterTaps", "Settings.Player Settings.Double-Tap With Two Fingers to Skip Chapters", "Double-tap with two fingers to skip chapters", Toggle),
    row("playback", "mobileFullscreenBrightness", "Settings.Player Settings.Swipe Gestures.Fullscreen Brightness", "Full brightness in fullscreen", Toggle),
    row("playback", "mobileLeftSwipeAction", "Settings.Player Settings.Swipe Gestures.Left", "Left-side swipe", Text),
    row("playback", "mobileRightSwipeAction", "Settings.Player Settings.Swipe Gestures.Right", "Right-side swipe", Text),
    row("playback", "defaultViewingMode", "Settings.Player Settings.Default Viewing Mode.Default Viewing Mode", "Default viewing mode", Text),
    row("playback", "mobileAutoPictureInPicture", "Settings.Player Settings.Auto Picture in Picture.Auto Picture in Picture", "Automatically enter Picture-in-Picture", Toggle),
    row("playback", "autoPictureInPictureTriggers", "Settings.Player Settings.Auto Picture in Picture.Auto Picture in Picture", "Automatically enter Picture-in-Picture", Json),
    row("playback", "keepPlayingOnNavigation", "Settings.Player Settings.Keep Playing After Leaving Video", "Keep playing after leaving a video", Toggle),
    row("playback", "keepPlayerVisibleOnScroll", "Settings.Player Settings.Keep Player Visible When Scrolling", "Keep player visible when scrolling", Toggle),
    row("playback", "enterFullscreenOnDisplayRotate", "Settings.Player Settings.Enter Fullscreen on Display Rotate", "Enter fullscreen when the screen rotates to landscape", Toggle),
    row("playback", "fullscreenRotationIgnoresSystemLock", "Settings.Player Settings.Ignore System Rotation Lock for Fullscreen", "Ignore system rotation lock for fullscreen", Toggle),
    row("playback", "rotateFullscreenToLandscape", "Settings.Player Settings.Rotate Wide Videos to Landscape in Fullscreen", "Rotate wide videos to landscape in fullscreen", Toggle),
    row("playback", "keepStatusBarHiddenInFullscreen", "Settings.Player Settings.Keep Status Bar Hidden in Fullscreen", "Keep status bar hidden in fullscreen", Toggle),
    row("playback", "playingInterfaceHideDelay", "Settings.Distraction Free Settings.Playing Interface Hide Delay", "Hide controls during playback after", Number),
    row("playback", "enableScreenshot", "Settings.Player Settings.Screenshot.Enable", "Enable screenshot", Toggle),
    row("playback", "screenshotMode", "Settings.Player Settings.Screenshot.Mode", "Screenshot mode", Text),
    row("playback", "screenshotFormat", "Settings.Player Settings.Screenshot.Format Label", "Screenshot format", Text),
    row("playback", "screenshotQuality", "Settings.Player Settings.Screenshot.Quality Label", "Screenshot quality", Number),
    row("playback", "screenshotFilenamePattern", "Settings.Player Settings.Screenshot.File Name Label", "Filename pattern", Text),
    row("playback", "enableTimestampNotes", "Settings.Player Settings.Timestamp Notes.Enable", "Enable timestamp notes", Toggle),
    row("playback", "showPlayerControlsWhenPaused", "Settings.Distraction Free Settings.Show Player Controls", "Show player controls", Toggle),
    row("playback", "showVideoTitleWhenPaused", "Settings.Distraction Free Settings.Show Video Title", "Show video title", Toggle),
    row("playback", "showFullscreenActionsWhenPaused", "Settings.Distraction Free Settings.Show Bottom Right Actions Dock", "Show the actions in the bottom right", Toggle),
    row("playback", "pausedInterfaceHideDelay", "Settings.Distraction Free Settings.Paused Interface Hide Delay", "Hide controls while paused after", Number),
    row("add-ons", "useAiSlopList", "Settings.AiSList Settings.Hide AI Slop Channels", "Hide channels that post low-effort AI videos", Toggle),
    row("add-ons", "useDeArrowTitles", "Settings.SponsorBlock Settings.UseDeArrowTitles", "Use DeArrow video titles", Toggle),
    row("add-ons", "useDeArrowThumbnails", "Settings.SponsorBlock Settings.UseDeArrowThumbnails", "Use DeArrow for thumbnails", Toggle),
    row("add-ons", "showDeArrowBadge", "Settings.SponsorBlock Settings.Always Show DeArrow Badge", "Always show DeArrow badge", Toggle),
    row("add-ons", "deArrowThumbnailGeneratorUrl", "Settings.SponsorBlock Settings['DeArrow Thumbnail Generator API Url (Default is https://dearrow-thumb.ajay.app)']", "DeArrow thumbnail API URL", Text),
    row("add-ons", "useReturnYouTubeDislikes", "Settings.Return YouTube Dislike Settings.Enable Return YouTube Dislike", "Enable Return YouTube Dislike", Toggle),
    row("add-ons", "returnYouTubeDislikesUrl", "Settings.Return YouTube Dislike Settings.Return YouTube Dislike Url", "API URL", Text),
    row("add-ons", "useSponsorBlock", "Settings.SponsorBlock Settings.Enable SponsorBlock", "Enable SponsorBlock", Toggle),
    row("add-ons", "sponsorBlockShowSkippedToast", "Settings.SponsorBlock Settings.Notify when sponsor segment is skipped", "Show notice after a segment is skipped", Toggle),
    row("add-ons", "sponsorBlockSkippedToastDuration", "Settings.SponsorBlock Settings.Skip notification timeout", "Skip notification timeout", Number),
    row("add-ons", "sponsorBlockEnableSubmission", "Settings.SponsorBlock Settings.Enable SponsorBlock Submission", "Enable SponsorBlock submission", Toggle),
    row("add-ons", "sponsorBlockUrl", "Settings.SponsorBlock Settings['SponsorBlock API Url (Default is https://sponsor.ajay.app)']", "SponsorBlock API URL", Text),
    row("add-ons", "sponsorBlockUserId", "Settings.SponsorBlock Settings.SponsorBlock Private User ID (optional)", "Private user ID (optional)", Text),
    row("add-ons", "useVoiceOverTranslation", "Settings.Player Settings.Voice-over Translation.Enable", "Enable voice-over translation", Toggle),
    row("add-ons", "voiceOverTranslationPrepareInBackground", "Settings.Player Settings.Voice-over Translation.Prepare in Background", "Start preparing voice-over translations in the background", Toggle),
    row("add-ons", "voiceOverTranslationLanguage", "Settings.Player Settings.Voice-over Translation.Language", "Voice-over translation language", Text),
    row("add-ons", "voiceOverTranslationVolume", "Settings.Player Settings.Voice-over Translation.Voice Volume", "Translated voice volume", Number),
    row("add-ons", "voiceOverTranslationOriginalVolume", "Settings.Player Settings.Voice-over Translation.Original Volume", "Original audio volume", Number),
    row("subscriptions", "enableChannelSettings", "Settings.Channel Settings.Enable Channel Playback Settings", "Enable channel playback settings", Toggle),
    row("subscriptions", "enableRssFeeds", "Settings.Subscription Settings.Enable RSS Feeds", "Follow RSS feeds from other websites", Toggle),
    row("subscriptions", "rssFeedsAutoRefreshInterval", "Settings.Subscription Settings.Auto Refresh Interval", "Auto refresh interval", Text),
    row("subscriptions", "fetchSubscriptionsAutomatically", "Settings.Subscription Settings.Fetch Feed on Startup", "Fetch feed on startup", Toggle),
    row("subscriptions", "enableClosedAppSubscriptionRefresh", "Settings.Subscription Settings.Refresh Subscriptions While App Is Closed", "Refresh subscriptions while app is closed", Toggle),
    row("subscriptions", "showNewSubscriptionFeed", "Settings.Subscription Settings.Show New Content Feed", "Show new content feed", Toggle),
    row("subscriptions", "showNewSubscriptionFeedIndicators", "Settings.Subscription Settings.Show New Content Indicators", "Show new content indicators", Toggle),
    row("subscriptions", "pinSubscriptionsHeader", "Settings.Subscription Settings.Pin Header While Scrolling", "Pin page header while scrolling", Toggle),
    row("subscriptions", "showScheduledLiveStreamsFirst", "Settings.Subscription Settings.Show Scheduled Live Streams / Premieres First", "Show scheduled live streams / premieres first", Toggle),
    row("subscriptions", "includeSubscriptionCollaborations", "Settings.Subscription Settings.Show Collaborations From Other Channels", "Show collaborations from other channels", Toggle),
    row("subscriptions", "unsubscriptionPopupStatus", "Settings.Subscription Settings.Confirm Before Unsubscribing", "Confirm before unsubscribing", Toggle),
    row("subscriptions", "onlyShowLatestFromChannel", "Settings.Subscription Settings.Limit the number of videos displayed for each channel", "Limit the number of videos displayed for each channel", Toggle),
    row("subscriptions", "onlyShowLatestFromChannelNumber", "Settings.Subscription Settings.To", "To", Number),
    row("subscriptions", "subscriptionFeedAutoRefreshInterval", "Global.Videos", "Videos", Text),
    row("subscriptions", "subscriptionShortsAutoRefreshInterval", "Global.Shorts", "Shorts", Text),
    row("subscriptions", "subscriptionLiveAutoRefreshInterval", "Global.Live", "Live", Text),
    row("subscriptions", "subscriptionPostsAutoRefreshInterval", "Global.Posts", "Posts", Text),
    row("subscriptions", "useRssFeeds", "Settings.Subscription Settings.Fetch Feeds from RSS", "Load YouTube feeds through RSS", Toggle),
    row("subscriptions", "fastSubscriptionRefresh", "Settings.Subscription Settings.Faster Subscription Refresh", "Faster subscription refresh", Toggle),
    row("subscriptions", "saveChannelData", "Settings.Subscription Settings.Save Channel Data", "Save channel data", Toggle),
    row("subscriptions", "indexSubscribedChannels", "Settings.Subscription Settings.Index Subscribed Channels", "Save subscribed channels in the background", Toggle),
    row("subscriptions", "trackRemovedVideos", "Settings.Subscription Settings.Track Removed Videos", "Track removed videos", Toggle),
    row("subscriptions", "removedVideoRetentionDays", "Settings.Subscription Settings.Keep Removed Videos For", "Keep removed videos for", Number),
    row("subscriptions", "removedVideoCheckIntervalHours", "Settings.Subscription Settings.Check Older Videos", "Check older videos", Number),
    row("subscriptions", "removedVideoNotifications", "Settings.Subscription Settings.Notify About Removed Videos", "Notify about removed videos", Toggle),
    row("subscriptions", "enableTwitchPage", "Settings.Subscription Settings.Platforms.Enable Twitch Page", "Enable Twitch page", Toggle),
    row("subscriptions", "platformFeedAutoRefreshInterval", "Settings.Subscription Settings.Auto Refresh Interval", "Auto refresh interval", Text),
    row("subscriptions", "peerTubeSearchServer", "Settings.Subscription Settings.Platforms.PeerTube Search Server", "PeerTube search server", Text),
    row("download", "enableDownloads", "Settings.Download Settings.Enable Downloads", "Enable downloads", Toggle),
    row("download", "deleteWatchedVideoDownloads", "Settings.Download Settings.Remove Watched Videos", "Remove video downloads after watching", Toggle),
    row("download", "deleteListenedEpisodeDownloads", "Settings.Download Settings.Remove Listened Episodes", "Remove episode downloads after listening", Toggle),
    row("download", "ytDlpMaxConcurrentDownloads", "Settings.Download Settings.Concurrent Downloads", "Concurrent downloads", Number),
    row("download", "ytDlpDownloadBandwidthLimit", "Settings.Download Settings.Bandwidth Limit", "Bandwidth limit (KiB/s)", Text),
    row("download", "ytDlpAutomaticDownloadConditions", "Settings.Download Settings.Automatic Download Conditions.Download Automatically Only", "Download automatically only", Json),
    row("download", "enableThumbnailSaving", "Settings.Thumbnail Saving.Enable", "Enable thumbnail saving", Toggle),
    row("download", "thumbnailFilenamePattern", "Settings.Thumbnail Saving.File Name Label", "Filename pattern", Text),
    row("focus", "searchMinimumViews", "Settings.Distraction Free Settings.Minimum Views in Search Results", "Minimum views in search results", Number),
    row("focus", "recommendationMinimumViews", "Settings.Distraction Free Settings.Minimum Views in Recommendations", "Minimum views in recommendations", Number),
    row("focus", "aiVideoSummaryMode", "Settings.Distraction Free Settings.AI Video Summaries", "AI video summaries", Text),
    row("focus", "videoCardAiSummaries", "Settings.Distraction Free Settings.Video Card AI Summaries.Video Card AI Summaries", "AI summaries on video cards", Json),
    row("focus", "videoDescriptionMode", "Settings.Distraction Free Settings.Video Descriptions", "Video descriptions", Text),
    row("focus", "blockedItemsMode", "Settings.Distraction Free Settings.Blocked Items.Blocked Items", "Blocked items", Text),
    row("focus", "grayscaleMode", "Settings.Distraction Free Settings.Digital Wellbeing.Grayscale", "Grayscale", Text),
    row("focus", "grayscaleScope", "Settings.Distraction Free Settings.Digital Wellbeing.Apply Grayscale To", "Apply grayscale to", Text),
    row("focus", "dailyWatchTimeLimit", "Settings.Distraction Free Settings.Digital Wellbeing.Daily Watch Time Limit", "Daily watch time limit", Number),
    row("focus", "dailyWatchTimeLimitDevices", "Settings.Distraction Free Settings.Digital Wellbeing.Count Watch Time From", "Count watch time from", Text),
    row("focus", "dailyShortsLimit", "Settings.Distraction Free Settings.Digital Wellbeing.Daily Shorts Limit", "Daily Shorts limit", Number),
    row("focus", "dailyLimitAction", "Settings.Distraction Free Settings.Digital Wellbeing.When a Limit Is Reached", "When a limit is reached", Text),
    row("focus", "breakReminderInterval", "Settings.Distraction Free Settings.Digital Wellbeing.Take a Break Reminder", "Take a break reminder", Number),
    row("focus", "breakReminderAction", "Settings.Distraction Free Settings.Digital Wellbeing.Break Reminder Action", "When it's time for a break", Text),
    row("focus", "bedtimeReminder", "Settings.Distraction Free Settings.Digital Wellbeing.Bedtime Reminder", "Bedtime reminder", Toggle),
    row("focus", "bedtimeStart", "Settings.Distraction Free Settings.Digital Wellbeing.Bedtime Start", "Bedtime start", Text),
    row("focus", "bedtimeEnd", "Settings.Distraction Free Settings.Digital Wellbeing.Bedtime End", "Bedtime end", Text),
    row("focus", "bedtimeWaitForVideoEnd", "Settings.Distraction Free Settings.Digital Wellbeing.Wait Until the Video Ends", "Wait until the video ends", Toggle),
    row("focus", "bedtimeSilenceNotifications", "Settings.Distraction Free Settings.Digital Wellbeing.Silence Upload Notifications at Bedtime", "Silence upload notifications at bedtime", Toggle),
    row("focus", "stopAutoplayAtBedtimeAndLimit", "Settings.Distraction Free Settings.Digital Wellbeing.Stop Autoplay at Bedtime and After the Daily Limit", "Stop autoplay at bedtime and after the daily limit", Toggle),
    row("focus", "hideUnsubscribeButton", "Settings.Parental Control Settings.Hide Unsubscribe Button", "Hide unsubscribe button", Toggle),
    row("focus", "showFamilyFriendlyOnly", "Settings.Parental Control Settings.Show Family Friendly Only", "Show family friendly only", Toggle),
    row("focus", "hideSearchBar", "Settings.Parental Control Settings.Hide Search Bar", "Hide search bar", Toggle),
    row("focus", "disableChannelLinks", "Settings.Parental Control Settings.Disable Channel Links", "Disable channel links", Toggle),
    row("focus", "hideUploader", "Settings.Parental Control Settings.Hide Uploader on Watch page", "Hide uploader on watch page", Toggle),
    row("privacy", "rememberHistory", "Settings.Privacy Settings.Remember History", "Remember watch history", Toggle),
    row("privacy", "watchedProgressSavingMode", "Settings.Privacy Settings.Save Watched Progress", "Save watched progress", Text),
    row("privacy", "saveVideoHistoryWithLastViewedPlaylist", "Settings.Privacy Settings.Save Watched Videos With Last Viewed Playlist", "Remember the playlist you watched a video in", Toggle),
    row("privacy", "enableWatchStats", "Settings.Privacy Settings.Enable Watch Statistics", "Enable watch statistics", Toggle),
    row("privacy", "statsWeekStartsOn", "Settings.Privacy Settings.Week Starts On", "Week starts on", Text),
    row("privacy", "rememberSearchHistory", "Settings.Privacy Settings.Remember Search History", "Remember search history", Toggle),
    row("privacy", "enableSearchSuggestions", "Settings.General Settings.Enable Search Suggestions", "Enable search suggestions", Toggle),
    row("privacy", "rememberTabNavigationHistory", "Settings.General Settings.Remember Tab Navigation History", "Remember the back and forward history of tabs", Toggle),
    row("privacy", "externalLinkHandling", "Settings.General Settings.External Link Handling.External Link Handling", "Links to other websites", Text),
    row("privacy", "internetConnectivityChecks", "Settings.Privacy Settings.Internet Connectivity Checks", "Internet connectivity checks", Toggle),
    row("privacy", "historyRetentionDays", "Settings.Privacy Settings.Keep Forever Placeholder", "Keep forever", Text),
    row("privacy", "searchHistoryRetentionDays", "Settings.Privacy Settings.Keep Forever Placeholder", "Keep forever", Text),
    row("privacy", "watchedPercentageThreshold", "Settings.Privacy Settings.Watched Percentage Threshold", "Count videos as watched after", Number),
    row("data", "ytDlpPlaybackCacheMaxEntrySize", "Settings.Storage Settings.Playback URL Cache Entry Size", "yt-dlp stream URL cache size per video", Number),
    row("data", "enableVideoMetadataCache", "Settings.Privacy Settings.Cache Video Metadata", "Metadata history", Toggle),
    row("sync", "syncServerEnabled", "Settings.Sync Settings.Enable Sync", "Enable sync", Toggle),
    row("sync", "syncServerUrl", "Settings.Sync Settings.Server URL", "Server URL", Text),
    row("sync", "syncServerUsername", "Settings.Sync Settings.Username", "Username", Text),
    row("sync", "syncServerAutoSync", "Settings.Sync Settings.Sync Automatically", "Sync automatically", Toggle),
    row("sync", "youTubeAccountPlayback", "Settings.YouTube Account Settings.Play With Account", "Automatically play blocked videos with this account", Toggle),
    row("sync", "youTubeAccountSyncSubscriptions", "Settings.YouTube Account Settings.Sync Subscriptions", "Sync subscriptions with YouTube", Toggle),
    row("sync", "youTubeAccountSyncPlaylists", "Settings.YouTube Account Settings.Sync Playlists", "Sync playlists with YouTube", Toggle),
    row("sync", "youTubeAccountWatchHistory", "Settings.YouTube Account Settings.Add to YouTube Watch History", "Add watched videos to YouTube history", Toggle),
    row("sync", "youTubeAccountLoadRatings", "Settings.YouTube Account Settings.Show Ratings From YouTube", "Show your likes and dislikes from YouTube", Toggle),
    row("sync", "youTubeAccountReplyNotifications", "Settings.YouTube Account Settings.Watch Posted Comments", "Watch comments I post for replies", Toggle),
    row("sync", "twitchAccountSyncFollows", "Settings.Twitch Account Settings.Sync Follows", "Sync followed channels with Twitch", Toggle),
    row("sync", "twitchAccountEarnChannelPoints", "Settings.Twitch Account Settings.Earn Channel Points", "Earn channel points and watch streaks", Toggle),
    row("advanced", "diagnosticLogging", "Settings.Diagnostics.Enable Logging", "Enable diagnostic logging", Toggle),
    row("advanced", "externalPlayer", "Settings.External Player Settings.External Player", "External player", Text),
    row("advanced", "externalPlayerIgnoreWarnings", "Settings.External Player Settings.Ignore Unsupported Action Warnings", "Ignore unsupported action warnings", Toggle),
    row("advanced", "externalPlayerIgnoreDefaultArgs", "Settings.External Player Settings.Ignore Default Arguments", "Ignore default arguments", Toggle),
    row("advanced", "ytDlpSource", "Settings.External Software Settings.yt-dlp Source", "yt-dlp source", Text),
    row("advanced", "ytDlpChannel", "Settings.External Software Settings.yt-dlp Channel", "yt-dlp channel", Text),
    row("advanced", "ytDlpFfmpegSource", "Settings.External Software Settings.FFmpeg Source", "FFmpeg source", Text),
    row("advanced", "externalSoftwareUpdateMode", "Settings.External Software Settings.Managed Tool Updates", "Managed tool updates", Text),
    row("advanced", "ytDlpPlaybackAuthMode", "Settings.External Software Settings.Cookie Source", "Cookie source", Text),
    row("advanced", "ytDlpPlaybackCookiesBrowser", "Settings.External Software Settings.Browser for Cookies", "Browser for cookies", Text),
    row("advanced", "ytDlpPlaybackCookiesBrowserProfile", "Settings.External Software Settings.Browser Profile", "Browser profile (optional)", Text),
    row("advanced", "ytDlpCookieUses", "Settings.External Software Settings.Cookie Uses.Use Cookies For", "Use cookies for", Json),
    row("advanced", "backendPreference", "Settings.General Settings.Preferred API Backend.Preferred API Backend", "Preferred API backend", Text),
    row("advanced", "backendFallback", "Settings.General Settings.Fallback to Non-Preferred Backend on Failure", "Fallback to non-preferred backend on failure", Toggle),
    row("advanced", "videoPlaybackEngine", "Settings.General Settings.Stream Extraction Method.Stream Extraction Method", "Stream extraction method", Text),
    row("advanced", "playbackEngineFallback", "Settings.General Settings.Automatically switch stream extraction methods", "Automatically switch stream extraction methods", Toggle),
    row("advanced", "builtInStreams", "Settings.General Settings.Built-in Streams.Built-in Streams", "Built-in streams", Text),
    row("advanced", "alwaysUseBackupMediaServer", "Settings.General Settings.Always Use Backup Media Server", "Always use backup media server", Toggle),
    row("advanced", "preferredVideoCodec", "Settings.General Settings.Preferred Video Codec", "Preferred video codec", Text),
    row("advanced", "proxyVideos", "Settings.Player Settings.Proxy Videos Through Invidious", "Proxy videos through Invidious", Toggle),
    row("advanced", "yatteeProxyVideos", "Settings.General Settings.Yattee Server.Proxy Videos", "Proxy videos through the Yattee server", Toggle),
    row("advanced", "defaultInvidiousInstance", "Settings.General Settings.Current Invidious Instance", "Invidious instance", Text),
    row("advanced", "yatteeServerUrl", "Settings.General Settings.Yattee Server.Server URL", "Yattee server URL", Text),
    row("advanced", "yatteeUsername", "Settings.General Settings.Yattee Server.Username", "Username", Text),
    row("advanced", "yatteePassword", "Settings.General Settings.Yattee Server.Password", "Password", Password),
    row("advanced", "segmentPrefetchLimit", "Settings.Player Settings.Parallel Segment Loading", "Parallel segment loading", Number),
    row("advanced", "ytDlpPreloadCount", "Settings.Player Settings.Upcoming Videos to Preload", "Upcoming videos to preload", Number),
    row("advanced", "ytDlpPreloadConcurrency", "Settings.Player Settings.Concurrent Preloads", "Concurrent preloads", Number),
    row("advanced", "confirmLargePlaylistPreload", "Settings.Player Settings.Ask Before Preloading Large Playlists", "Ask before preloading large playlists", Toggle),
];

/// Panel ids covered here, in `SETTINGS_PANELS` menu order.
pub const SETTINGS_PANEL_IDS: &[&str] = &[
    "appearance",
    "playback",
    "add-ons",
    "subscriptions",
    "download",
    "focus",
    "privacy",
    "data",
    "sync",
    "advanced",
];

pub fn settings_panel_rows(panel: &str) -> Vec<&'static SettingsPanelRow> {
    SETTINGS_PANEL_ROWS
        .iter()
        .filter(|row| row.panel == panel)
        .collect()
}

pub fn settings_panel_row(panel: &str, key: &str) -> Option<&'static SettingsPanelRow> {
    SETTINGS_PANEL_ROWS
        .iter()
        .find(|row| row.panel == panel && row.key == key)
}

/// Stored value as the row's editable text: strings as-is,
/// everything else in JSON spelling (the General panel's rule).
pub fn settings_panel_value_text(row: &SettingsPanelRow, value: Option<&Value>) -> String {
    match (row.kind, value) {
        (_, Some(Value::String(text))) => text.clone(),
        (SettingsPanelKind::Toggle, Some(Value::Bool(on))) => on.to_string(),
        (_, Some(value)) if !value.is_null() => value.to_string(),
        _ => String::new(),
    }
}

/// Parses edited text back to the stored type. Invalid numbers
/// and JSON are rejected, never saved as strings.
pub fn coerce_settings_panel_value(row: &SettingsPanelRow, raw: &str) -> Option<Value> {
    // Known Vue selects/sliders keep their stored types: a
    // numeric select stores a number, a slider stores its
    // clamped, snapped number, and an unknown option is
    // rejected instead of saved.
    if !matches!(
        row.kind,
        SettingsPanelKind::Toggle | SettingsPanelKind::Json | SettingsPanelKind::Password
    ) {
        if let Some((_, spec)) = setting_slider_spec(row.key) {
            let number: f64 = raw.trim().parse().ok()?;
            return number
                .is_finite()
                .then(|| slider_value(row.key, &spec, number));
        }
        if let Some(options) = setting_select_options(row.key) {
            if !options.iter().any(|(value, _)| value == raw) {
                return None;
            }
            let mut def = SettingDef {
                key: row.key.to_owned(),
                label: String::new(),
                panel: row.panel.to_owned(),
                description: String::new(),
                kind: SettingKind::Text,
                value: Value::String(raw.to_owned()),
            };
            enrich_setting_def(&mut def);
            return def
                .apply_change(Value::String(raw.to_owned()))
                .then_some(def.value);
        }
    }
    match row.kind {
        SettingsPanelKind::Toggle => match raw {
            "true" => Some(Value::Bool(true)),
            "false" => Some(Value::Bool(false)),
            _ => None,
        },
        SettingsPanelKind::Text | SettingsPanelKind::Password => {
            Some(Value::String(raw.to_owned()))
        }
        SettingsPanelKind::Number => {
            let raw = raw.trim();
            raw.parse::<i64>().map(Value::from).ok().or_else(|| {
                raw.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
            })
        }
        SettingsPanelKind::Json => serde_json::from_str(raw.trim()).ok(),
    }
}

/// Applies one edit to the settings map; `false` (map untouched)
/// for an unknown panel/key or a value the row kind rejects.
pub fn apply_settings_panel_change(values: &mut Value, panel: &str, key: &str, raw: &str) -> bool {
    let Some(row) = settings_panel_row(panel, key) else {
        return false;
    };
    let Some(value) = coerce_settings_panel_value(row, raw) else {
        return false;
    };
    if !values.is_object() {
        *values = Value::Object(Default::default());
    }
    values
        .as_object_mut()
        .unwrap()
        .insert(key.to_owned(), value);
    true
}

/// Stored-value default from `src/settingsDefaults.js` (web
/// values where the default is platform-conditional), so a
/// fresh profile shows the real default instead of off/empty.
pub fn settings_panel_default(key: &str) -> Option<Value> {
    match key {
        "capacitorLayoutMode" => Some(serde_json::json!("auto")),
        "tvLayout" => Some(serde_json::json!(false)),
        "uiScale" => Some(serde_json::json!(100)),
        "customTitleBar" => Some(serde_json::json!(false)),
        "uiDensity" => Some(serde_json::json!("default")),
        "uiRoundness" => Some(serde_json::json!(100)),
        "modalBackdrop" => Some(serde_json::json!("blur")),
        "linkUnderline" => Some(serde_json::json!("hover")),
        "reducedMotion" => Some(serde_json::json!("system")),
        "animationSpeed" => Some(serde_json::json!(100)),
        "scrollSpeed" => Some(serde_json::json!(100)),
        "alwaysShowScrollbars" => Some(serde_json::json!(false)),
        "scrollbarTrackClicks" => Some(serde_json::json!(false)),
        "scrollbarThumbWidth" => Some(serde_json::json!(6)),
        "expandSideBar" => Some(serde_json::json!(false)),
        "hideLabelsSideBar" => Some(serde_json::json!(false)),
        "hideSideBarOnWatchPages" => Some(serde_json::json!(true)),
        "hideHeaderLogo" => Some(serde_json::json!(false)),
        "moveDownloadsToAppHeader" => Some(serde_json::json!(false)),
        "moveSettingsToAppHeader" => Some(serde_json::json!(false)),
        "alwaysShowMobileSearchBar" => Some(serde_json::json!(false)),
        "visibleSearchSuggestions" => Some(serde_json::json!(10)),
        "appFont" => Some(serde_json::json!("Geist Variable")),
        "fontSize" => Some(serde_json::json!(100)),
        "mainColor" => Some(serde_json::json!("Red")),
        "secColor" => Some(serde_json::json!("Blue")),
        "iconPack" => Some(serde_json::json!("material")),
        "listType" => Some(serde_json::json!("grid")),
        "gridColumns" => Some(serde_json::json!(0)),
        "thumbnailSize" => Some(serde_json::json!(100)),
        "playlistViewType" => Some(serde_json::json!("grid")),
        "playlistGridColumns" => Some(serde_json::json!(0)),
        "playlistThumbnailSize" => Some(serde_json::json!(100)),
        "titleLineLimit" => Some(serde_json::json!(2)),
        "showDistractionFreeTitles" => Some(serde_json::json!(false)),
        "shortenViewCounts" => Some(serde_json::json!(true)),
        "showWatchDates" => Some(serde_json::json!(false)),
        "showVideoMenuButton" => Some(serde_json::json!(false)),
        "showQueueMenuButtons" => Some(serde_json::json!(true)),
        "showWatchPlaylistMenuButtons" => Some(serde_json::json!(true)),
        "extraThumbnailAction" => Some(serde_json::json!("")),
        "thumbnailPreference" => Some(serde_json::json!("")),
        "thumbnailPreviewMode" => Some(serde_json::json!("animated")),
        "thumbnailDataSaverMode" => Some(serde_json::json!("off")),
        "preferredCaptionLocale" => Some(serde_json::json!("")),
        "enableCaptionTranslations" => Some(serde_json::json!(false)),
        "defaultQuality" => Some(serde_json::json!("1080")),
        "meteredNetworkQualityLimit" => Some(serde_json::json!("none")),
        "defaultVideoFormat" => Some(serde_json::json!("dash")),
        "bufferAhead" => Some(serde_json::json!(180)),
        "bufferBehind" => Some(serde_json::json!(300)),
        "bufferBeforePlaying" => Some(serde_json::json!(0)),
        "enableSubtitlesByDefault" => Some(serde_json::json!(false)),
        "autoSelectDubs" => Some(serde_json::json!(false)),
        "autoOpenChapters" => Some(serde_json::json!(false)),
        "ambientMode" => Some(serde_json::json!(false)),
        "ambientModeStrength" => Some(serde_json::json!(50)),
        "expandedAmbientMode" => Some(serde_json::json!(false)),
        "musicVisualizer" => Some(serde_json::json!(true)),
        "pauseOnStreamRecovery" => Some(serde_json::json!(false)),
        "continuePlaybackWhenScreenIsLocked" => Some(serde_json::json!(true)),
        "switchToAudioInBackground" => Some(serde_json::json!(false)),
        "ignoreHeadphoneControls" => Some(serde_json::json!(false)),
        "rememberVolume" => Some(serde_json::json!(true)),
        "defaultVolume" => Some(serde_json::json!(1)),
        "videoVolumeInterval" => Some(serde_json::json!(5)),
        "normalizeLoudness" => Some(serde_json::json!(true)),
        "pauseWhenMuted" => Some(serde_json::json!(false)),
        "defaultSkipInterval" => Some(serde_json::json!(5)),
        "defaultRewindInterval" => Some(serde_json::json!(5)),
        "seekIntervalMultiplyByPlaybackRate" => Some(serde_json::json!(false)),
        "rewindOnResume" => Some(serde_json::json!(0)),
        "rewindOnResumeMinimumPause" => Some(serde_json::json!(0)),
        "enableSeekHistory" => Some(serde_json::json!(false)),
        "autoplayVideos" => Some(serde_json::json!(true)),
        "autoplayPlaylists" => Some(serde_json::json!(true)),
        "playNextVideo" => Some(serde_json::json!(false)),
        "skipUnavailablePlaylistVideos" => Some(serde_json::json!(true)),
        "showUpNextPrompt" => Some(serde_json::json!(false)),
        "defaultInterval" => Some(serde_json::json!(5)),
        "defaultAutoplayInterruptionIntervalHours" => Some(serde_json::json!(3)),
        "defaultPlayback" => Some(serde_json::json!(1)),
        "maxVideoPlaybackRate" => Some(serde_json::json!(3)),
        "videoPlaybackRateInterval" => Some(serde_json::json!(0.25)),
        "holdPlaybackRateMultiplier" => Some(serde_json::json!(2)),
        "showPlaybackRateAdjustedTimestamp" => Some(serde_json::json!(false)),
        "useQuickPlaybackSpeedBar" => Some(serde_json::json!(false)),
        "useCustomShortsPlayer" => Some(serde_json::json!(true)),
        "loopShorts" => Some(serde_json::json!(true)),
        "autoplayNextShort" => Some(serde_json::json!(false)),
        "usePlayerMenuGrid" => Some(serde_json::json!(true)),
        "useFrostedGlassPlayerUi" => Some(serde_json::json!(true)),
        "showVolumeBoostToggle" => Some(serde_json::json!(false)),
        "showMonoAudioToggle" => Some(serde_json::json!(false)),
        "showMusicModeToggle" => Some(serde_json::json!(false)),
        "showSkipSilenceButton" => Some(serde_json::json!(false)),
        "enableSkipSilenceByDefault" => Some(serde_json::json!(false)),
        "showLightsOffToggle" => Some(serde_json::json!(false)),
        "showHideVideoToggle" => Some(serde_json::json!(false)),
        "showMirrorVideoToggle" => Some(serde_json::json!(false)),
        "showRotateVideoMenu" => Some(serde_json::json!(false)),
        "castProtocols" => Some(serde_json::json!([])),
        "showSeekBarFilmstrip" => Some(serde_json::json!(true)),
        "displayVideoPlayButton" => Some(serde_json::json!(false)),
        "videoVolumeMouseScroll" => Some(serde_json::json!(false)),
        "videoPlaybackRateMouseScroll" => Some(serde_json::json!(false)),
        "videoSkipMouseScroll" => Some(serde_json::json!(false)),
        "navigationKeysFollowFocus" => Some(serde_json::json!(false)),
        "enableVideoZoom" => Some(serde_json::json!(true)),
        "enableMobileFullscreenSwipe" => Some(serde_json::json!(true)),
        "enableMobileFullscreenSeek" => Some(serde_json::json!(false)),
        "showMobileSeekPreview" => Some(serde_json::json!(true)),
        "enableDoubleTapSeek" => Some(serde_json::json!(true)),
        "enableMobileChapterTaps" => Some(serde_json::json!(true)),
        "mobileFullscreenBrightness" => Some(serde_json::json!(false)),
        "mobileLeftSwipeAction" => Some(serde_json::json!("disabled")),
        "mobileRightSwipeAction" => Some(serde_json::json!("disabled")),
        "defaultViewingMode" => Some(serde_json::json!("default")),
        "mobileAutoPictureInPicture" => Some(serde_json::json!(true)),
        "autoPictureInPictureTriggers" => Some(serde_json::json!([])),
        "keepPlayingOnNavigation" => Some(serde_json::json!(true)),
        "keepPlayerVisibleOnScroll" => Some(serde_json::json!(true)),
        "enterFullscreenOnDisplayRotate" => Some(serde_json::json!(true)),
        "fullscreenRotationIgnoresSystemLock" => Some(serde_json::json!(false)),
        "rotateFullscreenToLandscape" => Some(serde_json::json!(true)),
        "keepStatusBarHiddenInFullscreen" => Some(serde_json::json!(false)),
        "playingInterfaceHideDelay" => Some(serde_json::json!(2.5)),
        "enableScreenshot" => Some(serde_json::json!(false)),
        "screenshotMode" => Some(serde_json::json!("prompt_folder")),
        "screenshotFormat" => Some(serde_json::json!("png")),
        "screenshotQuality" => Some(serde_json::json!(95)),
        "screenshotFilenamePattern" => Some(serde_json::json!("%Y%M%D-%H%N%S")),
        "enableTimestampNotes" => Some(serde_json::json!(false)),
        "showPlayerControlsWhenPaused" => Some(serde_json::json!(true)),
        "showVideoTitleWhenPaused" => Some(serde_json::json!(true)),
        "showFullscreenActionsWhenPaused" => Some(serde_json::json!(true)),
        "pausedInterfaceHideDelay" => Some(serde_json::json!(2.5)),
        "useAiSlopList" => Some(serde_json::json!(false)),
        "useDeArrowTitles" => Some(serde_json::json!(false)),
        "useDeArrowThumbnails" => Some(serde_json::json!(false)),
        "showDeArrowBadge" => Some(serde_json::json!(false)),
        "deArrowThumbnailGeneratorUrl" => Some(serde_json::json!("https://dearrow-thumb.ajay.app")),
        "useReturnYouTubeDislikes" => Some(serde_json::json!(false)),
        "returnYouTubeDislikesUrl" => Some(serde_json::json!("https://ryd-proxy.kavin.rocks")),
        "useSponsorBlock" => Some(serde_json::json!(false)),
        "sponsorBlockShowSkippedToast" => Some(serde_json::json!(true)),
        "sponsorBlockSkippedToastDuration" => Some(serde_json::json!(6)),
        "sponsorBlockEnableSubmission" => Some(serde_json::json!(false)),
        "sponsorBlockUrl" => Some(serde_json::json!("https://sponsor.ajay.app")),
        "sponsorBlockUserId" => Some(serde_json::json!("")),
        "useVoiceOverTranslation" => Some(serde_json::json!(false)),
        "voiceOverTranslationPrepareInBackground" => Some(serde_json::json!(false)),
        "voiceOverTranslationLanguage" => Some(serde_json::json!("en")),
        "voiceOverTranslationVolume" => Some(serde_json::json!(100)),
        "voiceOverTranslationOriginalVolume" => Some(serde_json::json!(10)),
        "enableChannelSettings" => Some(serde_json::json!(true)),
        "enableRssFeeds" => Some(serde_json::json!(false)),
        "rssFeedsAutoRefreshInterval" => Some(serde_json::json!("0")),
        "fetchSubscriptionsAutomatically" => Some(serde_json::json!(true)),
        "enableClosedAppSubscriptionRefresh" => Some(serde_json::json!(true)),
        "showNewSubscriptionFeed" => Some(serde_json::json!(true)),
        "showNewSubscriptionFeedIndicators" => Some(serde_json::json!(false)),
        "pinSubscriptionsHeader" => Some(serde_json::json!(true)),
        "showScheduledLiveStreamsFirst" => Some(serde_json::json!(true)),
        "includeSubscriptionCollaborations" => Some(serde_json::json!(true)),
        "unsubscriptionPopupStatus" => Some(serde_json::json!(false)),
        "onlyShowLatestFromChannel" => Some(serde_json::json!(false)),
        "onlyShowLatestFromChannelNumber" => Some(serde_json::json!(1)),
        "subscriptionFeedAutoRefreshInterval" => Some(serde_json::json!("0")),
        "subscriptionShortsAutoRefreshInterval" => Some(serde_json::json!("0")),
        "subscriptionLiveAutoRefreshInterval" => Some(serde_json::json!("0")),
        "subscriptionPostsAutoRefreshInterval" => Some(serde_json::json!("0")),
        "useRssFeeds" => Some(serde_json::json!(false)),
        "fastSubscriptionRefresh" => Some(serde_json::json!(false)),
        "saveChannelData" => Some(serde_json::json!(false)),
        "indexSubscribedChannels" => Some(serde_json::json!(false)),
        "trackRemovedVideos" => Some(serde_json::json!(false)),
        "removedVideoRetentionDays" => Some(serde_json::json!(90)),
        "removedVideoCheckIntervalHours" => Some(serde_json::json!(24)),
        "removedVideoNotifications" => Some(serde_json::json!(true)),
        "enableTwitchPage" => Some(serde_json::json!(true)),
        "platformFeedAutoRefreshInterval" => Some(serde_json::json!("0")),
        "peerTubeSearchServer" => Some(serde_json::json!("")),
        "enableDownloads" => Some(serde_json::json!(true)),
        "deleteWatchedVideoDownloads" => Some(serde_json::json!(false)),
        "deleteListenedEpisodeDownloads" => Some(serde_json::json!(false)),
        "ytDlpMaxConcurrentDownloads" => Some(serde_json::json!(2)),
        "ytDlpDownloadBandwidthLimit" => Some(serde_json::json!("0")),
        "ytDlpAutomaticDownloadConditions" => Some(serde_json::json!([])),
        "enableThumbnailSaving" => Some(serde_json::json!(false)),
        "thumbnailFilenamePattern" => Some(serde_json::json!("%c - %v [%i]")),
        "searchMinimumViews" => Some(serde_json::json!(0)),
        "recommendationMinimumViews" => Some(serde_json::json!(0)),
        "aiVideoSummaryMode" => Some(serde_json::json!("hide")),
        "videoCardAiSummaries" => Some(serde_json::json!([])),
        "videoDescriptionMode" => Some(serde_json::json!("collapsed")),
        "blockedItemsMode" => Some(serde_json::json!("hide")),
        "grayscaleMode" => Some(serde_json::json!("off")),
        "grayscaleScope" => Some(serde_json::json!("app")),
        "dailyWatchTimeLimit" => Some(serde_json::json!(0)),
        "dailyWatchTimeLimitDevices" => Some(serde_json::json!("all")),
        "dailyShortsLimit" => Some(serde_json::json!(0)),
        "dailyLimitAction" => Some(serde_json::json!("pause")),
        "breakReminderInterval" => Some(serde_json::json!(0)),
        "breakReminderAction" => Some(serde_json::json!("pause")),
        "bedtimeReminder" => Some(serde_json::json!(false)),
        "bedtimeStart" => Some(serde_json::json!("22:00")),
        "bedtimeEnd" => Some(serde_json::json!("06:00")),
        "bedtimeWaitForVideoEnd" => Some(serde_json::json!(true)),
        "bedtimeSilenceNotifications" => Some(serde_json::json!(false)),
        "stopAutoplayAtBedtimeAndLimit" => Some(serde_json::json!(false)),
        "hideUnsubscribeButton" => Some(serde_json::json!(false)),
        "showFamilyFriendlyOnly" => Some(serde_json::json!(false)),
        "hideSearchBar" => Some(serde_json::json!(false)),
        "disableChannelLinks" => Some(serde_json::json!(false)),
        "hideUploader" => Some(serde_json::json!(false)),
        "rememberHistory" => Some(serde_json::json!(true)),
        "watchedProgressSavingMode" => Some(serde_json::json!("auto")),
        "saveVideoHistoryWithLastViewedPlaylist" => Some(serde_json::json!(true)),
        "enableWatchStats" => Some(serde_json::json!(true)),
        "statsWeekStartsOn" => Some(serde_json::json!("1")),
        "rememberSearchHistory" => Some(serde_json::json!(true)),
        "enableSearchSuggestions" => Some(serde_json::json!(true)),
        "rememberTabNavigationHistory" => Some(serde_json::json!(false)),
        "externalLinkHandling" => Some(serde_json::json!("")),
        "internetConnectivityChecks" => Some(serde_json::json!(true)),
        "historyRetentionDays" => Some(serde_json::json!("")),
        "searchHistoryRetentionDays" => Some(serde_json::json!("")),
        "watchedPercentageThreshold" => Some(serde_json::json!(90)),
        "ytDlpPlaybackCacheMaxEntrySize" => Some(serde_json::json!(5)),
        "enableVideoMetadataCache" => Some(serde_json::json!(false)),
        "syncServerEnabled" => Some(serde_json::json!(false)),
        "syncServerUrl" => Some(serde_json::json!("https://sync.opentubex.org")),
        "syncServerUsername" => Some(serde_json::json!("")),
        "syncServerAutoSync" => Some(serde_json::json!(true)),
        "youTubeAccountPlayback" => Some(serde_json::json!(false)),
        "youTubeAccountSyncSubscriptions" => Some(serde_json::json!(false)),
        "youTubeAccountSyncPlaylists" => Some(serde_json::json!(false)),
        "youTubeAccountWatchHistory" => Some(serde_json::json!(false)),
        "youTubeAccountLoadRatings" => Some(serde_json::json!(false)),
        "youTubeAccountReplyNotifications" => Some(serde_json::json!(true)),
        "twitchAccountSyncFollows" => Some(serde_json::json!(false)),
        "twitchAccountEarnChannelPoints" => Some(serde_json::json!(false)),
        "diagnosticLogging" => Some(serde_json::json!(false)),
        "externalPlayer" => Some(serde_json::json!("")),
        "externalPlayerIgnoreWarnings" => Some(serde_json::json!(false)),
        "externalPlayerIgnoreDefaultArgs" => Some(serde_json::json!(false)),
        "ytDlpSource" => Some(serde_json::json!("system")),
        "ytDlpChannel" => Some(serde_json::json!("stable")),
        "ytDlpFfmpegSource" => Some(serde_json::json!("system")),
        "externalSoftwareUpdateMode" => Some(serde_json::json!("ask")),
        "ytDlpPlaybackAuthMode" => Some(serde_json::json!("none")),
        "ytDlpPlaybackCookiesBrowser" => Some(serde_json::json!("")),
        "ytDlpPlaybackCookiesBrowserProfile" => Some(serde_json::json!("")),
        "ytDlpCookieUses" => Some(serde_json::json!([])),
        "backendPreference" => Some(serde_json::json!("invidious")),
        "backendFallback" => Some(serde_json::json!(false)),
        "videoPlaybackEngine" => Some(serde_json::json!("built-in")),
        "playbackEngineFallback" => Some(serde_json::json!(true)),
        "builtInStreams" => Some(serde_json::json!("auto")),
        "alwaysUseBackupMediaServer" => Some(serde_json::json!(false)),
        "preferredVideoCodec" => Some(serde_json::json!("auto")),
        "proxyVideos" => Some(serde_json::json!(true)),
        "yatteeProxyVideos" => Some(serde_json::json!(true)),
        "defaultInvidiousInstance" => Some(serde_json::json!("")),
        "yatteeServerUrl" => Some(serde_json::json!("")),
        "yatteeUsername" => Some(serde_json::json!("")),
        "yatteePassword" => Some(serde_json::json!("")),
        "segmentPrefetchLimit" => Some(serde_json::json!(1)),
        "ytDlpPreloadCount" => Some(serde_json::json!(0)),
        "ytDlpPreloadConcurrency" => Some(serde_json::json!(2)),
        "confirmLargePlaylistPreload" => Some(serde_json::json!(true)),
        _ => None,
    }
}

/// Rows as `SettingDef`s for the shared `Settings` screen, so the
/// coordinator can merge them with the General defs instead of
/// mounting a panel component. Numbers/JSON keep JSON spelling
/// in text rows, like `settings_defs` in app.rs.
pub fn settings_panel_defs(panel: &str, values: &Value) -> Vec<SettingDef> {
    settings_panel_rows(panel)
        .into_iter()
        .map(|row| {
            let stored = values.get(row.key);
            let fallback = settings_panel_default(row.key);
            let effective = stored.or(fallback.as_ref());
            let (kind, value) = match row.kind {
                SettingsPanelKind::Toggle => (
                    SettingKind::Toggle,
                    Value::Bool(effective.and_then(Value::as_bool).unwrap_or(false)),
                ),
                _ => (
                    SettingKind::Text,
                    Value::String(settings_panel_value_text(row, effective)),
                ),
            };
            let mut def = SettingDef {
                key: row.key.to_owned(),
                label: tr(row.label_key, row.label),
                panel: row.panel.to_owned(),
                description: String::new(),
                kind,
                value,
            };
            // Known selects/sliders arrive as their real control,
            // not a text row the caller must enrich first.
            enrich_setting_def(&mut def);
            def
        })
        .collect()
}

/// One non-General settings panel: catalog rows over the stored
/// settings map, changes reported as `(key, value)`.
#[component]
pub fn SettingsPanel(
    panel: &'static str,
    #[prop(default = Value::Null)] values: Value,
    #[prop(optional)] on_change: Option<Callback<(String, Value)>>,
) -> impl IntoView {
    let (values, set_values) = signal(values);
    let title = settings_panel_label(panel, panel);
    let rows = settings_panel_rows(panel);
    view! {
        <section class="settingsPanel" data-panel=panel>
            <h3>{title}</h3>
            {if rows.is_empty() {
                view! { <p class="empty">{tr("Settings.No Settings Found", "No Settings")}</p> }
                    .into_any()
            } else {
                view! {
                    <div class="settings-rows">
                        {rows
                            .into_iter()
                            .map(|row| {
                                let label = tr(row.label_key, row.label);
                                let key = row.key;
                                let emit = move |raw: String| {
                                    let mut next = values.get_untracked();
                                    if apply_settings_panel_change(&mut next, panel, key, &raw) {
                                        let value = next.get(key).cloned().unwrap_or(Value::Null);
                                        set_values.set(next);
                                        if let Some(on_change) = on_change {
                                            on_change.run((key.to_owned(), value));
                                        }
                                    }
                                };
                                let control = if let Some(mut options) =
                                    setting_select_options(key)
                                        .filter(|_| row.kind != SettingsPanelKind::Toggle)
                                {
                                    let current = settings_panel_value_text(
                                        row,
                                        values.get_untracked().get(key),
                                    );
                                    if !current.is_empty()
                                        && !options.iter().any(|(value, _)| *value == current)
                                    {
                                        options.push((current.clone(), current));
                                    }
                                    view! {
                                        <select
                                            aria-label=label.clone()
                                            prop:value=move || {
                                                settings_panel_value_text(
                                                    row,
                                                    values.get().get(key),
                                                )
                                            }
                                            on:change=move |ev| emit(event_target_value(&ev))
                                        >
                                            {options
                                                .into_iter()
                                                .map(|(value, label)| {
                                                    view! {
                                                        <option value=value>{label}</option>
                                                    }
                                                })
                                                .collect_view()}
                                        </select>
                                    }
                                    .into_any()
                                } else if let Some((_, spec)) = setting_slider_spec(key)
                                    .filter(|_| row.kind == SettingsPanelKind::Number)
                                {
                                    view! {
                                        <span class="setting-slider">
                                            <span class="setting-slider-value">
                                                {move || {
                                                    slider_readout(
                                                        &spec,
                                                        slider_position(
                                                            key,
                                                            &spec,
                                                            values
                                                                .get()
                                                                .get(key)
                                                                .unwrap_or(&Value::Null),
                                                        ),
                                                    )
                                                }}
                                            </span>
                                            <input
                                                type="range"
                                                aria-label=label.clone()
                                                min=spec.min.to_string()
                                                max=spec.max.to_string()
                                                step=spec.step.to_string()
                                                prop:value=move || {
                                                    slider_position(
                                                        key,
                                                        &spec,
                                                        values
                                                            .get()
                                                            .get(key)
                                                            .unwrap_or(&Value::Null),
                                                    )
                                                    .to_string()
                                                }
                                                on:change=move |ev| {
                                                    emit(event_target_value(&ev))
                                                }
                                            />
                                        </span>
                                    }
                                    .into_any()
                                } else {
                                    match row.kind {
                                    SettingsPanelKind::Toggle => view! {
                                        <input
                                            type="checkbox"
                                            aria-label=label.clone()
                                            prop:checked=move || {
                                                values.get().get(key).and_then(Value::as_bool)
                                                    .unwrap_or(false)
                                            }
                                            on:change=move |ev| {
                                                emit(event_target_checked(&ev).to_string())
                                            }
                                        />
                                    }
                                    .into_any(),
                                    kind => {
                                        let input_type = match kind {
                                            SettingsPanelKind::Number => "number",
                                            SettingsPanelKind::Password => "password",
                                            _ => "text",
                                        };
                                        view! {
                                            <input
                                                type=input_type
                                                aria-label=label.clone()
                                                autocomplete="off"
                                                prop:value=move || {
                                                    settings_panel_value_text(
                                                        row,
                                                        values.get().get(key),
                                                    )
                                                }
                                                on:change=move |ev| emit(event_target_value(&ev))
                                            />
                                        }
                                        .into_any()
                                    }
                                    }
                                };
                                view! {
                                    <div class="setting-row">
                                        <span class="setting-label">{label}</span>
                                        {control}
                                    </div>
                                }
                            })
                            .collect_view()}
                    </div>
                }
                .into_any()
            }}
        </section>
    }
}

macro_rules! settings_panel_component {
    ($name:ident, $panel:literal) => {
        #[component]
        pub fn $name(
            #[prop(default = Value::Null)] values: Value,
            #[prop(optional)] on_change: Option<Callback<(String, Value)>>,
        ) -> impl IntoView {
            SettingsPanel(SettingsPanelProps {
                panel: $panel,
                values,
                on_change,
            })
        }
    };
}

settings_panel_component!(AppearanceSettingsPanel, "appearance");
settings_panel_component!(PlaybackSettingsPanel, "playback");
settings_panel_component!(AddOnsSettingsPanel, "add-ons");
settings_panel_component!(SubscriptionsSettingsPanel, "subscriptions");
settings_panel_component!(DownloadSettingsPanel, "download");
settings_panel_component!(FocusSettingsPanel, "focus");
settings_panel_component!(PrivacySettingsPanel, "privacy");
settings_panel_component!(DataSettingsPanel, "data");
settings_panel_component!(SyncSettingsPanel, "sync");
settings_panel_component!(AdvancedSettingsPanel, "advanced");

// ------------------------------------------------------- external playback
//
// `ExternalMedia.vue` plays the yt-dlp stream the shell resolves
// (`source.manifestSrc` / `source.legacyFormats`, plus a separate
// audio track). The web build has no yt-dlp, so playback here is,
// in order: a stream address the shell already resolved, a direct
// media file, or the platform's own embed player derived from the
// item page (`src/platforms/*.js` page shapes). Platforms whose
// page address cannot name an embed (Rumble page slugs, Bilibili
// live rooms, media.ccc.de talks) and anything unrecognized stay
// `Unsupported`: the screen says so and links the original page
// instead of pretending to play.

/// How one external item can play in this build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalPlayback {
    /// The platform's embed player in an iframe.
    Embed { src: String },
    /// A native `<video>` (or `<audio>` when `audio`) element.
    Native { src: String, audio: bool },
    /// Nothing here can play it; link the original page.
    Unsupported,
}

struct PageUrl {
    host: String,
    authority: String,
    segments: Vec<String>,
    query: String,
}

/// Credential-free http(s) address split for embed derivation;
/// anything else (other schemes, embedded credentials, no host)
/// is `None`, matching `httpsUrl` in `src/platforms/normalize.js`
/// plus the plain-http media the external route accepts.
fn parse_page_url(url: &str) -> Option<PageUrl> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))?;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = authority
        .rsplit_once(':')
        .map_or(authority, |(host, _)| host)
        .to_ascii_lowercase();
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    let tail = tail.split('#').next().unwrap_or_default();
    let (path, query) = tail.split_once('?').map_or((tail, ""), |(p, q)| (p, q));
    Some(PageUrl {
        host,
        authority: authority.to_ascii_lowercase(),
        segments: path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect(),
        query: query.to_owned(),
    })
}

fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name && !value.is_empty()).then(|| value.to_owned())
    })
}

fn encode_query_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// An embed ID made only of the characters the platforms mint;
/// page segments carrying anything else are not IDs we rebuild.
fn is_token(value: &str, extra: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

/// Twitch embeds refuse to load without a `parent` naming the
/// embedding host, so the shell supplies its own hostname; a
/// scheme, port or path here is a caller bug, not a parent.
fn valid_parent_host(parent: &str) -> bool {
    let parent = parent.trim().to_ascii_lowercase();
    parent == "localhost"
        || (parent.contains('.')
            && parent.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !label.starts_with('-')
                    && !label.ends_with('-')
            }))
}

fn start_offset(start_seconds: f64) -> u64 {
    if start_seconds.is_finite() && start_seconds > 0.0 {
        start_seconds as u64
    } else {
        0
    }
}

/// Twitch VOD start as its `time=1h2m3s` embed parameter.
fn twitch_time(seconds: u64) -> String {
    let (hours, minutes, rest) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    let mut time = String::new();
    if hours > 0 {
        time.push_str(&format!("{hours}h"));
    }
    if minutes > 0 {
        time.push_str(&format!("{minutes}m"));
    }
    time.push_str(&format!("{rest}s"));
    time
}

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm", "mov", "m4v", "ogv", "m3u8"];
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "m4a", "ogg", "oga", "wav", "opus", "flac"];

/// `Some(audio)` when the address path names a media file a
/// native element can attempt (HLS only where the browser does).
fn direct_media_kind(url: &str) -> Option<bool> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let extension = path.rsplit('.').next()?.to_ascii_lowercase();
    if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
        Some(false)
    } else if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
        Some(true)
    } else {
        None
    }
}

fn native_src(url: &str, start: u64) -> String {
    if start > 0 && !url.contains('#') {
        format!("{url}#t={start}")
    } else {
        url.to_owned()
    }
}

/// The embed for one platform page, or `Unsupported` where the
/// page address cannot name one. Host decides, not the claimed
/// platform, except PeerTube, which lives on any host and so
/// needs the platform to vouch for its `/w/` shape.
fn embed_playback(
    platform: &str,
    page: &PageUrl,
    parent_host: &str,
    start: u64,
) -> ExternalPlayback {
    let segments: Vec<&str> = page.segments.iter().map(String::as_str).collect();
    let host = page.host.as_str();
    let embed = |src: String| ExternalPlayback::Embed { src };
    match host {
        "twitch.tv" | "www.twitch.tv" | "m.twitch.tv" | "clips.twitch.tv" | "player.twitch.tv" => {
            if !valid_parent_host(parent_host) {
                return ExternalPlayback::Unsupported;
            }
            let parent = encode_query_value(&parent_host.trim().to_ascii_lowercase());
            let clip = |slug: &str| {
                is_token(slug, "_-").then(|| {
                    embed(format!(
                        "https://clips.twitch.tv/embed?clip={slug}&parent={parent}&autoplay=false"
                    ))
                })
            };
            let found = match (host, segments.as_slice()) {
                ("clips.twitch.tv", [slug]) => clip(slug),
                (_, [login, "clip", slug])
                    if opentubex_core::twitch_urls::is_twitch_login(login) =>
                {
                    clip(slug)
                }
                (_, ["videos", id]) if is_token(id, "") => Some(embed(format!(
                    "https://player.twitch.tv/?video={id}&parent={parent}&autoplay=false{}",
                    if start > 0 {
                        format!("&time={}", twitch_time(start))
                    } else {
                        String::new()
                    }
                ))),
                ("player.twitch.tv", _) => query_param(&page.query, "channel")
                    .filter(|login| opentubex_core::twitch_urls::is_twitch_login(login))
                    .map(|login| {
                        embed(format!(
                            "https://player.twitch.tv/?channel={}&parent={parent}&autoplay=false",
                            login.to_ascii_lowercase()
                        ))
                    })
                    .or_else(|| {
                        query_param(&page.query, "video")
                            .filter(|id| is_token(id, ""))
                            .map(|id| {
                                embed(format!(
                                    "https://player.twitch.tv/?video={id}&parent={parent}&autoplay=false"
                                ))
                            })
                    }),
                (_, [login])
                    if opentubex_core::twitch_urls::is_twitch_login(login)
                        && !matches!(
                            *login,
                            "directory" | "settings" | "subscriptions" | "inventory"
                                | "drops" | "wallet" | "friends" | "messages" | "search"
                                | "login" | "signup" | "turbo" | "following" | "videos"
                                | "clips" | "collections" | "schedule" | "about"
                        ) =>
                {
                    Some(embed(format!(
                        "https://player.twitch.tv/?channel={}&parent={parent}&autoplay=false",
                        login.to_ascii_lowercase()
                    )))
                }
                _ => None,
            };
            found.unwrap_or(ExternalPlayback::Unsupported)
        }
        "dailymotion.com" | "www.dailymotion.com" | "dai.ly" => {
            // Dailymotion sunset the legacy /embed endpoint in
            // Feb 2026: it now redirects to a player that
            // answers 403 without a Player ID from the site
            // owner's own Dailymotion Studio account
            // (geo.dailymotion.com/player/{PLAYER_ID}.html).
            // No embed is derivable; the plain web plays the
            // HLS master natively instead (`dailymotion_load`
            // in screens::external), and elsewhere playback
            // stays honestly unsupported with the original
            // link below instead of a blank 403 iframe.
            ExternalPlayback::Unsupported
        }
        "bilibili.com" | "www.bilibili.com" | "player.bilibili.com" => {
            let key = match segments.as_slice() {
                ["video", id] if id.starts_with("BV") && is_token(id, "") => {
                    Some(format!("bvid={id}"))
                }
                ["video", id] if id.len() > 2 && id.starts_with("av") && is_token(&id[2..], "") => {
                    Some(format!("aid={}", &id[2..]))
                }
                _ if host == "player.bilibili.com" => query_param(&page.query, "bvid")
                    .filter(|id| id.starts_with("BV") && is_token(id, ""))
                    .map(|id| format!("bvid={id}"))
                    .or_else(|| {
                        query_param(&page.query, "aid")
                            .filter(|id| is_token(id, ""))
                            .map(|id| format!("aid={id}"))
                    }),
                _ => None,
            };
            match key {
                Some(key) => embed(format!(
                    "https://player.bilibili.com/player.html?{key}&autoplay=0{}",
                    if start > 0 {
                        format!("&t={start}")
                    } else {
                        String::new()
                    }
                )),
                // Live rooms (live.bilibili.com) name no embed here.
                None => ExternalPlayback::Unsupported,
            }
        }
        "soundcloud.com" | "www.soundcloud.com" => {
            const RESERVED: &[&str] = &[
                "charts",
                "creators",
                "discover",
                "groups",
                "messages",
                "notifications",
                "people",
                "premium",
                "pro",
                "search",
                "settings",
                "stream",
                "tags",
                "terms",
                "upload",
                "you",
            ];
            let playable = (segments.len() == 2 || (segments.len() == 3 && segments[1] == "sets"))
                && !RESERVED.contains(&segments[0])
                && segments.iter().all(|part| is_token(part, "_-"));
            if playable {
                let track = format!("https://soundcloud.com/{}", segments.join("/"));
                embed(format!(
                    "https://w.soundcloud.com/player/?url={}&auto_play=false",
                    encode_query_value(&track)
                ))
            } else {
                ExternalPlayback::Unsupported
            }
        }
        "odysee.com" | "www.odysee.com" => {
            // Claim pages are `@channel:prefix/name:prefix` or
            // `name:prefix` (odysee.js `webUrl`); the embed page
            // is the same path under `$/embed/`.
            let claim = |part: &str| {
                let (name, prefix) = part.split_once(':').unwrap_or((part, ""));
                is_token(name.trim_start_matches('@'), "_-.")
                    && (prefix.is_empty() || is_token(prefix, ""))
            };
            if (segments.len() == 1 || segments.len() == 2)
                && segments.iter().all(|part| claim(part))
                && !segments[0].starts_with('$')
            {
                embed(format!("https://odysee.com/$/embed/{}", segments.join("/")))
            } else {
                ExternalPlayback::Unsupported
            }
        }
        "rumble.com" | "www.rumble.com" => match segments.as_slice() {
            // Only an address that already names the embed ID
            // plays; a watch page slug does not contain it.
            ["embed", id] if is_token(id, "") => embed(format!("https://rumble.com/embed/{id}/")),
            _ => ExternalPlayback::Unsupported,
        },
        _ if platform == "peertube" => {
            let id = match segments.as_slice() {
                ["w", id] | ["videos", "watch", id] | ["videos", "embed", id] => *id,
                _ => "",
            };
            if id.len() >= 8 && is_token(id, "-") {
                embed(format!(
                    "https://{}/videos/embed/{id}{}",
                    page.authority,
                    if start > 0 {
                        format!("?start={start}")
                    } else {
                        String::new()
                    }
                ))
            } else {
                ExternalPlayback::Unsupported
            }
        }
        // media.ccc.de talks and everything else: no embed is
        // derivable from the page address alone.
        _ => ExternalPlayback::Unsupported,
    }
}

/// How `url` (an item page from `src/platforms/`) plays here:
/// the shell-resolved `stream_url` first, as `ExternalMedia.vue`
/// plays its yt-dlp source, then a direct media file, then the
/// platform embed. `parent_host` is this build's own hostname,
/// which Twitch embeds require. `start_seconds` is the route's
/// timestamp, carried into whichever player takes it.
pub fn external_playback(
    platform: &str,
    url: &str,
    stream_url: &str,
    parent_host: &str,
    audio_only: bool,
    start_seconds: f64,
) -> ExternalPlayback {
    let start = start_offset(start_seconds);
    if parse_page_url(stream_url).is_some() {
        return ExternalPlayback::Native {
            src: native_src(stream_url.trim(), start),
            audio: audio_only || direct_media_kind(stream_url) == Some(true),
        };
    }
    let Some(page) = parse_page_url(url) else {
        return ExternalPlayback::Unsupported;
    };
    if let Some(audio) = direct_media_kind(url) {
        return ExternalPlayback::Native {
            src: native_src(url.trim(), start),
            audio: audio_only || audio,
        };
    }
    embed_playback(platform, &page, parent_host, start)
}

/// The player for one external item: platform embed, native
/// element for a resolved stream or media file, or an honest
/// cannot-play note. The original page stays linked under every
/// outcome, so a blocked embed or a dead stream still leaves a
/// way to watch, as the hostname link does in `ExternalMedia.vue`.
#[component]
pub fn ExternalPlayer(
    #[prop(default = String::new())] platform: String,
    url: String,
    #[prop(default = String::new())] title: String,
    #[prop(default = String::new())] poster: String,
    #[prop(default = String::new())] stream_url: String,
    #[prop(default = String::new())] parent_host: String,
    #[prop(default = false)] audio_only: bool,
    #[prop(default = 0.0)] start_seconds: f64,
) -> impl IntoView {
    let playback = external_playback(
        &platform,
        &url,
        &stream_url,
        &parent_host,
        audio_only,
        start_seconds,
    );
    let (failed, set_failed) = signal(false);
    let frame_title = if title.trim().is_empty() {
        tr("External.Media player", "Media player")
    } else {
        title.clone()
    };
    let original = parse_page_url(&url).is_some().then(|| {
        view! {
            <p class="externalPlayerOriginal">
                <a href=url.clone() target="_blank" rel="noopener noreferrer">
                    {tr("External.Open the original page", "Open the original page")}
                </a>
            </p>
        }
    });
    let cannot_play = move |message: String| {
        view! {
            <p class="externalPlayerUnavailable" role="status">{message}</p>
        }
    };
    view! {
        <div class="externalPlayer">
            {match playback {
                ExternalPlayback::Embed { src } => view! {
                    <iframe
                        class="externalPlayerFrame"
                        src=src
                        title=frame_title
                        style="aspect-ratio:16/9;width:100%;border:0"
                        referrerpolicy="strict-origin-when-cross-origin"
                        allow="autoplay; fullscreen; picture-in-picture; encrypted-media"
                        allowfullscreen=true
                    ></iframe>
                }
                    .into_any(),
                ExternalPlayback::Native { src, audio: true } => view! {
                    <div>
                        {move || {
                            failed.get().then(|| {
                                cannot_play(tr(
                                    "External.Stream could not be loaded",
                                    "The stream could not be loaded here.",
                                ))
                            })
                        }}
                        <audio
                            class="externalPlayerAudio"
                            src=src
                            style="width:100%"
                            controls=true
                            preload="metadata"
                            on:error=move |_| set_failed.set(true)
                        ></audio>
                    </div>
                }
                    .into_any(),
                ExternalPlayback::Native { src, audio: false } => view! {
                    <div>
                        {move || {
                            failed.get().then(|| {
                                cannot_play(tr(
                                    "External.Stream could not be loaded",
                                    "The stream could not be loaded here.",
                                ))
                            })
                        }}
                        <video
                            class="externalPlayerVideo"
                            src=src
                            poster=(!poster.trim().is_empty()).then(|| poster.clone())
                            style="aspect-ratio:16/9;width:100%;background:#000"
                            controls=true
                            playsinline=true
                            preload="metadata"
                            on:error=move |_| set_failed.set(true)
                        ></video>
                    </div>
                }
                    .into_any(),
                ExternalPlayback::Unsupported => cannot_play(tr(
                    "External.Playback unavailable",
                    "This media cannot be played in this build yet.",
                ))
                    .into_any(),
            }}
            {original}
        </div>
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings_panels_cover_every_non_general_panel_once() {
        // Menu order from SETTINGS_PANELS minus general; every row
        // belongs to a listed panel and keys never repeat.
        assert_eq!(SETTINGS_PANEL_IDS.len(), 10);
        let mut keys = std::collections::HashSet::new();
        for row in SETTINGS_PANEL_ROWS {
            assert!(SETTINGS_PANEL_IDS.contains(&row.panel), "{}", row.key);
            assert!(keys.insert(row.key), "duplicate {}", row.key);
            assert!(
                !row.label.is_empty() && !row.label_key.is_empty(),
                "{}",
                row.key
            );
        }
        for panel in SETTINGS_PANEL_IDS {
            assert!(!settings_panel_rows(panel).is_empty(), "{panel}");
        }
        // Instance credentials carry a password; no panel row
        // may render them as plain text.
        assert!(settings_panel_rows("advanced")
            .iter()
            .all(|row| row.key != "invidiousInstanceCredentials"));
        assert!(settings_panel_rows("general").is_empty());
        assert!(settings_panel_rows("nope").is_empty());
        // Spot parity with the Vue sections.
        assert_eq!(
            settings_panel_row("privacy", "rememberHistory")
                .unwrap()
                .kind,
            SettingsPanelKind::Toggle
        );
        assert_eq!(
            settings_panel_row("advanced", "yatteePassword")
                .unwrap()
                .kind,
            SettingsPanelKind::Password
        );
        assert!(settings_panel_row("privacy", "autoplayVideos").is_none());
    }

    #[test]
    fn settings_panel_coercion_keeps_stored_types() {
        let number = settings_panel_row("download", "ytDlpMaxConcurrentDownloads").unwrap();
        assert_eq!(coerce_settings_panel_value(number, "4"), Some(json!(4)));
        assert_eq!(coerce_settings_panel_value(number, "many"), None);
        assert_eq!(coerce_settings_panel_value(number, ""), None);
        let toggle = settings_panel_row("privacy", "rememberHistory").unwrap();
        assert_eq!(
            coerce_settings_panel_value(toggle, "true"),
            Some(json!(true))
        );
        assert_eq!(coerce_settings_panel_value(toggle, "yes"), None);
        let json_row = SETTINGS_PANEL_ROWS
            .iter()
            .find(|row| row.kind == SettingsPanelKind::Json)
            .unwrap();
        assert_eq!(
            coerce_settings_panel_value(json_row, "[1, 2]"),
            Some(json!([1, 2]))
        );
        assert_eq!(coerce_settings_panel_value(json_row, "[1,"), None);
        let text = settings_panel_row("advanced", "yatteeServerUrl").unwrap();
        assert_eq!(
            coerce_settings_panel_value(text, "https://example.test"),
            Some(json!("https://example.test"))
        );
        // Known selects reject unknown options; sliders clamp and
        // snap to their Vue bounds instead of saving raw numbers.
        let quality = settings_panel_row("playback", "defaultQuality").unwrap();
        assert_eq!(
            coerce_settings_panel_value(quality, "720"),
            Some(json!("720"))
        );
        assert_eq!(coerce_settings_panel_value(quality, "9999"), None);
        let scale = settings_panel_row("appearance", "uiScale").unwrap();
        assert_eq!(coerce_settings_panel_value(scale, "999"), Some(json!(300)));
        assert_eq!(coerce_settings_panel_value(scale, "102"), Some(json!(100)));
        // Sync config rows exist on a fresh profile, with the
        // Vue default server, so pairing has an origin.
        let sync_defs = settings_panel_defs("sync", &Value::Null);
        let sync_value = |key: &str| &sync_defs.iter().find(|def| def.key == key).unwrap().value;
        assert_eq!(
            sync_value("syncServerUrl"),
            &json!("https://sync.opentubex.org")
        );
        assert_eq!(sync_value("syncServerEnabled"), &json!(false));
        assert_eq!(sync_value("syncServerAutoSync"), &json!(true));
        // `defaultVolume` slider percent stores as a fraction.
        let volume = settings_panel_row("playback", "defaultVolume").unwrap();
        assert_eq!(coerce_settings_panel_value(volume, "25"), Some(json!(0.25)));
        // Panel defs carry the real control kinds.
        let defs = settings_panel_defs(
            "appearance",
            &json!({"uiScale": 125, "uiDensity": "compact"}),
        );
        let kind_of = |key: &str| &defs.iter().find(|def| def.key == key).unwrap().kind;
        assert!(matches!(kind_of("uiScale"), SettingKind::Slider(_)));
        assert!(matches!(kind_of("uiDensity"), SettingKind::Select(_)));
    }

    #[test]
    fn settings_panel_apply_and_defs_round_trip() {
        let mut values = json!({"rememberHistory": true, "ytDlpMaxConcurrentDownloads": 2});
        assert!(apply_settings_panel_change(
            &mut values,
            "privacy",
            "rememberHistory",
            "false"
        ));
        assert_eq!(values["rememberHistory"], json!(false));
        // Wrong panel, unknown key and bad number leave the map alone.
        assert!(!apply_settings_panel_change(
            &mut values,
            "data",
            "rememberHistory",
            "true"
        ));
        assert!(!apply_settings_panel_change(
            &mut values,
            "privacy",
            "nope",
            "true"
        ));
        assert!(!apply_settings_panel_change(
            &mut values,
            "download",
            "ytDlpMaxConcurrentDownloads",
            "many"
        ));
        assert_eq!(values["ytDlpMaxConcurrentDownloads"], json!(2));
        let defs = settings_panel_defs("privacy", &values);
        let history = defs
            .iter()
            .find(|def| def.key == "rememberHistory")
            .unwrap();
        assert_eq!(history.panel, "privacy");
        assert_eq!(history.kind, SettingKind::Toggle);
        assert_eq!(history.value, json!(false));
        assert!(!history.label.is_empty());
        // Missing values read as off / empty, never panic.
        let defs = settings_panel_defs("data", &Value::Null);
        assert!(defs.iter().all(|def| def.panel == "data"));
    }

    #[test]
    fn videos_dedupe_and_drop_id_less() {
        let doc = json!({"videos": [
            {"videoId": "a", "title": "One"},
            {"videoId": "a", "title": "Dupe"},
            {"title": "No id"},
            {"videoId": "b"}
        ]});
        let videos = videos_from_value(&doc);
        assert_eq!(videos.len(), 2);
        assert_eq!(videos[0].title, "One");
        assert_eq!(videos_from_value(&json!([])).len(), 0);
        // Whitespace-only ids are id-less, padded ids duplicate
        // their trimmed form, and one document contributes at
        // most FEED_VIDEOS_MAX rows.
        let doc = json!([
            {"videoId": "  "},
            {"videoId": " a"},
            {"videoId": "a"},
        ]);
        assert_eq!(videos_from_value(&doc).len(), 1);
        let many = Value::Array(
            (0..FEED_VIDEOS_MAX + 5)
                .map(|index| json!({ "videoId": format!("v{index}") }))
                .collect(),
        );
        assert_eq!(videos_from_value(&many).len(), FEED_VIDEOS_MAX);
    }

    #[test]
    fn trending_tabs_normalize_and_wrap() {
        assert_eq!(normalize_trending_tab("music"), "music");
        assert_eq!(normalize_trending_tab("news"), "gaming");
        assert_eq!(next_trending_tab("podcasts", true), "gaming");
        assert_eq!(next_trending_tab("gaming", false), "podcasts");
        assert_eq!(next_trending_tab("music", true), "sports");
        // A category change reloads exactly that category;
        // re-clicking the shown one reloads nothing.
        assert_eq!(trending_reload_tab("gaming", "music"), Some("music"));
        assert_eq!(trending_reload_tab("music", "music"), None);
        assert_eq!(trending_reload_tab("news", "gaming"), None);
        assert_eq!(trending_reload_tab("music", "news"), Some("gaming"));
        // Arrow keys wrap from the focused tab; other keys and
        // stale tab names follow the same normalization.
        assert_eq!(trending_arrow_tab("podcasts", "ArrowRight"), Some("gaming"));
        assert_eq!(trending_arrow_tab("gaming", "ArrowLeft"), Some("podcasts"));
        assert_eq!(trending_arrow_tab("music", "ArrowRight"), Some("sports"));
        assert_eq!(trending_arrow_tab("music", "Enter"), None);
        assert_eq!(trending_arrow_tab("news", "ArrowRight"), Some("music"));
    }

    #[test]
    fn hashtag_counts_and_stats_text() {
        let info = HashtagInfo::from_value(&json!({
            "hashtag": "rust",
            "counts": {"videoCount": 12500, "channelCount": 34},
            "videos": [{"videoId": "a"}],
            "hasMore": true
        }));
        assert_eq!(info.tag, "#rust");
        assert_eq!(hashtag_stats_text(&info), "12.5K videos • 34 channels");
        assert!(info.has_more);
        assert_eq!(normalize_hashtag(" #x "), "#x");
        assert_eq!(hashtag_stats_text(&HashtagInfo::default()), "");
    }

    #[test]
    fn fetch_more_hidden_without_callback_disabled_while_loading() {
        // No next page or no callback: no dead button at all.
        assert_eq!(fetch_more_state(false, true, false), None);
        assert_eq!(fetch_more_state(true, false, false), None);
        // A page already loading disables it against double-fire.
        assert_eq!(fetch_more_state(true, true, true), Some(true));
        assert_eq!(fetch_more_state(true, true, false), Some(false));
    }

    #[test]
    fn hashtag_arrow_keys_switch_tabs() {
        assert_eq!(hashtag_arrow_tab("videos", "ArrowRight"), Some("shorts"));
        assert_eq!(hashtag_arrow_tab("shorts", "ArrowLeft"), Some("videos"));
        assert_eq!(hashtag_arrow_tab("videos", "ArrowLeft"), None);
        assert_eq!(hashtag_arrow_tab("shorts", "Enter"), None);
    }

    #[test]
    fn bytes_and_watch_duration_format() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(20 * 1024 * 1024), "20 MiB");
        assert_eq!(format_watch_duration(0), "0 minutes");
        assert_eq!(format_watch_duration(30), "Less than a minute");
        assert_eq!(format_watch_duration(3600), "1 hours");
        assert_eq!(format_watch_duration(5400), "1 hours 30 minutes");
    }

    fn stats_days() -> Vec<WatchDay> {
        stats_from_value(&json!({
            "watchSecondsByDate": {"2026-12-22": 600, "2026-12-23": 3600, "bad": 5},
            "watchChannelsByDate": {
                "2026-12-22": [{"id": "c1", "name": "Old", "seconds": 600,
                                "videos": ["v1"], "completed": ["v1", "ghost"]}],
                "2026-12-23": [{"id": "c1", "name": "New", "seconds": 3600,
                                "videos": ["v1", "v2"], "completed": ["v2"]}]
            }
        }))
    }

    #[test]
    fn stats_parse_summaries_and_points() {
        let days = stats_days();
        assert_eq!(days.len(), 2);
        let summaries = stat_summaries(&days, "2026-12-23");
        assert_eq!(summaries[0].seconds, 3600);
        assert_eq!(summaries[1].seconds, 4200);
        assert_eq!(summaries[2].seconds, 4200);
        assert_eq!(summaries[3].seconds, 2100);
        let week = period_points(&days, "7", "2026-12-23");
        assert_eq!(week.len(), 7);
        assert_eq!(week[6].label, "2026-12-23");
        assert_eq!(week[6].percentage, 100.0);
        assert_eq!(week[0].seconds, 0);
        let months = period_points(&days, "365", "2026-12-23");
        assert_eq!(months.len(), 12);
        assert_eq!(months[11].label, "2026-12");
        assert_eq!(months[11].seconds, 4200);
        let weekly = weekly_points(&days, "2026-12-23");
        assert_eq!(weekly.len(), 8);
        assert_eq!(weekly[7].seconds, 4200);
    }

    #[test]
    fn stats_absurd_seconds_saturate_instead_of_overflowing() {
        let days = stats_from_value(&json!({
            "watchSecondsByDate": {"2026-12-22": i64::MAX, "2026-12-23": i64::MAX,
                                   "2026-02-31": 500},
            "watchChannelsByDate": {
                "2026-12-22": [{"id": "c1", "name": "A", "seconds": i64::MAX,
                                "videos": ["v1"], "completed": []}],
                "2026-12-23": [{"id": "c1", "name": "A", "seconds": i64::MAX,
                                "videos": ["v1"], "completed": []}]
            }
        }));
        // The impossible date is dropped, the totals saturate.
        assert_eq!(days.len(), 2);
        let summaries = stat_summaries(&days, "2026-12-23");
        assert_eq!(summaries[1].seconds, i64::MAX);
        assert_eq!(summaries[2].seconds, i64::MAX);
        assert_eq!(weekly_points(&days, "2026-12-23")[7].seconds, i64::MAX);
        assert_eq!(
            period_points(&days, "365", "2026-12-23")[11].seconds,
            i64::MAX
        );
        assert_eq!(channel_breakdown(&days, "time")[0].seconds, i64::MAX);
    }

    #[test]
    fn stats_channels_cap_merge_and_record() {
        // Duplicate channel entries merge, unusable ones drop,
        // keys dedupe, and the same day in `days` merges instead
        // of replacing the store copy.
        let days = stats_from_value(&json!({
            "watchSecondsByDate": {"2026-12-23": 100},
            "watchChannelsByDate": {"2026-12-23": [
                {"id": "c1", "name": "Old", "seconds": 60,
                 "videos": ["v1", "v1", ""], "completed": []},
                {"id": "c1", "name": "New", "seconds": 40,
                 "videos": ["v2"], "completed": ["v1"]},
                {"id": "", "name": "Nobody", "seconds": 999,
                 "videos": ["vx"], "completed": []},
                {"id": "c2", "name": "Negative", "seconds": -5,
                 "videos": [], "completed": []}
            ]},
            "days": [{"date": "2026-12-23", "seconds": 50, "channels": [
                {"id": "c3", "name": "Other", "seconds": 50,
                 "videos": ["v3"], "completed": []}
            ]}]
        }));
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].seconds, 100);
        assert_eq!(days[0].channels.len(), 2);
        assert_eq!(days[0].channels[0].name, "New");
        assert_eq!(days[0].channels[0].seconds, 100);
        assert_eq!(days[0].channels[0].videos, ["v1", "v2"]);
        assert_eq!(days[0].channels[0].completed, ["v1"]);

        // Recording: zero never starts a day, a completed mark
        // lands on an existing day, bad dates and negative
        // seconds record nothing, days stay sorted.
        let mut days = days;
        let done = ChannelWatch {
            id: "c1".to_owned(),
            completed: vec!["v2".to_owned()],
            ..Default::default()
        };
        assert!(!record_watch_seconds(
            &mut days,
            "2026-12-24",
            0,
            Some(done.clone())
        ));
        assert!(!record_watch_seconds(&mut days, "2026-02-31", 60, None));
        assert!(!record_watch_seconds(&mut days, "2026-12-24", -1, None));
        assert!(record_watch_seconds(&mut days, "2026-12-23", 0, Some(done)));
        assert_eq!(days[0].channels[0].completed, ["v1", "v2"]);
        assert!(record_watch_seconds(&mut days, "2026-12-22", 30, None));
        assert_eq!(days[0].date, "2026-12-22");
        assert_eq!(days[1].seconds, 100);

        // Duplicate dates in a hand-built list sum in the chart,
        // as they do in the summaries.
        let dup = vec![
            WatchDay {
                date: "2026-12-23".to_owned(),
                seconds: 10,
                channels: vec![],
            },
            WatchDay {
                date: "2026-12-23".to_owned(),
                seconds: 5,
                channels: vec![],
            },
        ];
        assert_eq!(period_points(&dup, "7", "2026-12-23")[6].seconds, 15);
        assert_eq!(weekly_points(&dup, "2026-12-23")[7].seconds, 15);
    }

    #[test]
    fn channel_breakdown_dedupes_and_sorts() {
        let rows = channel_breakdown(&stats_days(), "time");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "New");
        assert_eq!(rows[0].seconds, 4200);
        assert_eq!(rows[0].videos, 2);
        // "ghost" was never started, so it does not count.
        assert_eq!(rows[0].completed, 2);
        assert_eq!(rows[0].completion_rate(), Some(1.0));
    }

    #[test]
    fn date_keys_round_trip() {
        assert_eq!(date_key(0), "1970-01-01");
        assert_eq!(
            parse_date_key("2024-02-29"),
            Some(days_from_civil(2024, 2, 29))
        );
        assert_eq!(
            date_key(parse_date_key("2026-12-23").unwrap()),
            "2026-12-23"
        );
        assert_eq!(parse_date_key("2026-13-01"), None);
        assert_eq!(parse_date_key("nope"), None);
        // Strict shape and real calendar days: no rollover, no
        // alias spellings, no overflowing year.
        assert_eq!(parse_date_key("2026-02-31"), None);
        assert_eq!(parse_date_key("2023-02-29"), None);
        assert_eq!(parse_date_key("2026-04-31"), None);
        assert_eq!(parse_date_key("2026-2-03"), None);
        assert_eq!(parse_date_key("+2026-02-03"), None);
        assert_eq!(parse_date_key("999999999-01-01"), None);
        assert_eq!(parse_date_key("2026-12-23 "), None);
    }

    #[test]
    fn nightly_commit_only_for_nightly() {
        assert_eq!(nightly_commit("1.2.3-nightly-45", "abcdef1234"), "abcdef1");
        assert_eq!(nightly_commit("1.2.3", "abcdef1234"), "");
        assert_eq!(nightly_commit("1.2.3-nightly-45", ""), "");
        assert_eq!(nightly_commit("1.2-nightly-45", "abcdef1234"), "");
    }

    fn download(id: i64, status: &str) -> Download {
        Download {
            id,
            title: format!("Video {id}"),
            status: status.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn downloads_parse_map_and_partition() {
        let downloads = downloads_from_value(&json!({
            "1": {"id": 1, "status": "completed", "sizeBytes": 100},
            "2": {"id": 2, "status": "paused", "started": true},
            "3": {"id": 3, "status": "paused"},
            "4": {"id": 4, "status": "cancelled"},
            "5": {"id": 5, "status": "queued", "queuePosition": 0},
            "6": {"id": 6, "status": "interrupted", "started": true}
        }));
        assert_eq!(downloads[0].id, 6);
        let sections = partition_downloads(&downloads);
        // The started pause and the interrupted download stay active.
        assert_eq!(
            sections.active.iter().map(|d| d.id).collect::<Vec<_>>(),
            [6, 2]
        );
        assert_eq!(
            sections.queued.iter().map(|d| d.id).collect::<Vec<_>>(),
            [5, 3]
        );
        assert_eq!(sections.finished.len(), 1);
        assert_eq!(sections.canceled.len(), 1);
        // The store key is the id: a null or mismatched inner id
        // takes the key instead of becoming a dead or duplicate row.
        let keyed = downloads_from_value(&json!({
            "7": {"id": null, "status": "queued"},
            "8": {"id": 7, "status": "queued"},
            "9": {"status": "queued"}
        }));
        assert_eq!(keyed.iter().map(|d| d.id).collect::<Vec<_>>(), [9, 8, 7]);
        // Duplicate positive ids in an array collapse to one row.
        let dupes = downloads_from_value(&json!([
            {"id": 3, "status": "queued"},
            {"id": 3, "status": "downloading"},
            {"id": 0, "status": "failed"}
        ]));
        assert_eq!(dupes.iter().map(|d| d.id).collect::<Vec<_>>(), [3, 0]);
    }

    #[test]
    fn download_file_commands_and_log_reply() {
        // The three file actions invoke their shell commands with
        // the row id; nothing else, and no id-less row, reaches it.
        assert_eq!(
            download_file_command("log", 7),
            Some(("ytdlp_download_log", json!({ "id": 7 })))
        );
        // Show in Folder asks for the folder, not the file itself.
        assert_eq!(
            download_file_command("open", 7),
            Some(("ytdlp_download_open", json!({ "id": 7, "folder": true })))
        );
        assert_eq!(
            download_file_command("remove-file", 7),
            Some(("ytdlp_download_remove_file", json!({ "id": 7 })))
        );
        assert_eq!(download_file_command("pause", 7), None);
        assert_eq!(download_file_command("log", 0), None);
        // Resume invokes its shell command with the row id, and an
        // id-less row never reaches the shell.
        assert_eq!(
            download_resume_command(7),
            Some(("ytdlp_download_resume", json!({ "id": 7 })))
        );
        assert_eq!(download_resume_command(0), None);
        // A bare confirmation does not claim the transfer restarted;
        // a status reply reads as that status, queue place included.
        assert_eq!(
            download_resume_reply_text(&json!(true)),
            Ok("Resume requested. It continues when a download slot is free.".to_owned())
        );
        assert_eq!(
            download_resume_reply_text(&json!({ "status": "queued", "queuePosition": 3 })),
            Ok("Queued, position 3".to_owned())
        );
        assert_eq!(
            download_resume_reply_text(&json!({ "status": "queued" })),
            Ok("Queued".to_owned())
        );
        assert_eq!(
            download_resume_reply_text(&json!({ "status": "downloading" })),
            Ok("Downloading".to_owned())
        );
        // No such download, or still stopped, is an error with Retry.
        assert!(download_resume_reply_text(&json!(false)).is_err());
        assert!(download_resume_reply_text(&Value::Null).is_err());
        assert_eq!(
            download_resume_reply_text(&json!({ "status": "paused" })),
            Err("The download is still paused.".to_owned())
        );
        assert_eq!(
            download_resume_reply_text(&json!({ "status": "interrupted" })),
            Err("The download is still interrupted.".to_owned())
        );
        // Every file-action and resume button carries an icon beside
        // its label.
        for action in [
            "log",
            "open",
            "remove-file",
            "retry-file",
            "confirm",
            "dismiss",
            "resume",
            "resume-all",
        ] {
            assert!(download_action_icon_path(action).is_some(), "{action}");
        }
        // Log replies: bare string or a log/text/output field; a
        // false/null reply means the shell knows no such download.
        assert_eq!(download_log_text(&json!("tail")), Some("tail".to_owned()));
        assert_eq!(
            download_log_text(&json!({ "log": "tail" })),
            Some("tail".to_owned())
        );
        assert_eq!(download_log_text(&json!(true)), None);
        assert_eq!(download_log_text(&json!({})), None);
        assert_eq!(
            download_log_text(&json!({ "lines": [] })),
            Some(String::new())
        );
        // Non-string log lines are an unreadable reply, not an
        // empty log; an error reply is a failure, not a success.
        assert_eq!(download_log_text(&json!({ "lines": [42, null] })), None);
        assert_eq!(
            download_reply_error(&json!({ "error": "download-not-found" })).as_deref(),
            Some("download-not-found")
        );
        assert_eq!(download_reply_error(&json!({ "error": "  " })), None);
        assert_eq!(
            download_resume_reply_text(&json!({ "error": "invalid-download" })),
            Err("invalid-download".to_owned())
        );
        assert_eq!(download_log_text(&json!(false)), None);
        assert_eq!(download_log_text(&Value::Null), None);
        // A finished status never reads as a resume request, and
        // an oversized log reply is capped before it mounts.
        assert!(download_resume_reply_text(&json!({ "status": "failed" })).is_err());
        assert!(download_resume_reply_text(&json!({ "status": "completed" })).is_err());
        let long_log = "x".repeat(100_000);
        assert_eq!(
            download_log_text(&json!(long_log)).map(|text| text.chars().count()),
            Some(65_537)
        );
    }

    #[test]
    fn download_carrier_strings_and_arrays_are_capped() {
        let long = "y".repeat(10_000);
        let parsed = Download::from_value(&json!({
            "id": 1,
            "title": long,
            "destination": long,
            "output": long,
            "files": (0..2000).map(|_| json!({"title": long, "extension": long})).collect::<Vec<_>>(),
            "destinations": (0..2000).map(|_| long.clone()).collect::<Vec<_>>(),
            "retryPayload": {"videoIds": (0..2000).map(|_| long.clone()).collect::<Vec<_>>()}
        }));
        assert_eq!(parsed.title.chars().count(), 255);
        assert_eq!(parsed.destination.chars().count(), 4096);
        assert_eq!(parsed.output.chars().count(), 4096);
        assert_eq!(parsed.files.len(), 1000);
        assert_eq!(parsed.files[0].extension.chars().count(), 16);
        assert_eq!(parsed.destinations.len(), 1000);
        assert_eq!(parsed.retry_video_ids.len(), 1000);
        // A junk extension is not a format; the total saturates
        // instead of wrapping and ignores negative sizes.
        let mut junk = download(2, "completed");
        junk.files = vec![DownloadFile {
            extension: "../mp4".to_owned(),
            ..Default::default()
        }];
        assert!(download_formats(&junk).is_empty());
        junk.files.clear();
        junk.destination = format!("/tmp/movie.{}", "a".repeat(64));
        assert!(download_formats(&junk).is_empty());
        let mut huge = download(3, "completed");
        huge.size_bytes = Some(i64::MAX);
        let mut negative = download(4, "completed");
        negative.size_bytes = Some(-5);
        assert_eq!(
            downloads_total_size(&[huge.clone(), huge, negative]),
            i64::MAX
        );
    }

    #[test]
    fn download_formats_filter_and_bulk() {
        let mut done = download(1, "completed");
        done.destination = "/tmp/movie.MP4?x=1".to_owned();
        done.size_bytes = Some(2048);
        done.completed_at_ms = Some(1_798_027_200_000); // 2026-12-23T12:00Z
        done.files = vec![DownloadFile {
            title: "Song".to_owned(),
            author: "Singer".to_owned(),
            extension: "mp3".to_owned(),
            video_id: "a".to_owned(),
            ..Default::default()
        }];
        assert_eq!(download_formats(&done), ["mp3", "mp4"]);
        assert_eq!(done.channel_name(), "Singer");
        // Filter panel values: all-formats first, completed formats
        // sorted and deduplicated; other statuses contribute none.
        let mut other = download(9, "failed");
        other.destination = "/tmp/clip.webm".to_owned();
        assert_eq!(
            download_format_filter_values(&[done.clone(), other]),
            ["", "mp3", "mp4"]
        );
        assert_eq!(download_format_filter_values(&[]), [""]);
        assert_eq!(download_format_filter_label(""), "All formats");
        assert_eq!(download_format_filter_label("mp4"), "MP4");
        assert_eq!(
            DOWNLOAD_DATE_FILTERS
                .iter()
                .map(|(v, _)| *v)
                .collect::<Vec<_>>(),
            ["", "week", "month", "year"]
        );
        assert_eq!(
            DOWNLOAD_SORTS.iter().map(|(v, _)| *v).collect::<Vec<_>>(),
            [
                "date-desc",
                "date-asc",
                "title-asc",
                "title-desc",
                "channel-asc",
                "channel-desc",
                "size-desc",
                "size-asc"
            ]
        );
        assert_eq!(download_date_filter_label("week", "This Week"), "This Week");
        assert_eq!(
            download_sort_label("size-asc", "Smallest first"),
            "Smallest first"
        );
        let now = 1_798_027_200_000;
        assert_eq!(
            filter_completed_downloads(&[done.clone()], "singer", "mp4", "month", "date-desc", now)
                .len(),
            1
        );
        assert_eq!(
            filter_completed_downloads(&[done.clone()], "", "webm", "", "date-desc", now).len(),
            0
        );
        // Search terms may split across title and file author, as
        // localSearch does; a whole-phrase substring would miss it.
        assert_eq!(
            filter_completed_downloads(&[done.clone()], "singer song", "", "", "date-desc", now)
                .len(),
            1
        );
        // An unknown period reads as the current month, not as an
        // open window that keeps every completed row.
        assert_eq!(
            filter_completed_downloads(&[done.clone()], "", "", "bogus", "date-desc", now).len(),
            1
        );
        // Completed in December, so a January "month" window drops it.
        let january = now + 20 * 86_400_000;
        assert_eq!(
            filter_completed_downloads(&[done.clone()], "", "", "month", "date-desc", january)
                .len(),
            0
        );
        let mut missing = download(2, "completed");
        missing.availability = "missing".to_owned();
        missing.size_bytes = Some(999);
        assert_eq!(downloads_total_size(&[done, missing.clone()]), 2048);
        assert_eq!(
            download_bulk_actions(&[missing, download(3, "failed"), download(4, "paused")]),
            ["resume-all", "retry-all", "clear-failed"]
        );
        // An interrupted download alone also offers resume-all.
        assert_eq!(
            download_bulk_actions(&[download(6, "interrupted")]),
            ["resume-all"]
        );
        let mut live = download(5, "downloading");
        live.live = true;
        assert!(download_bulk_actions(&[live]).is_empty());
    }

    fn action_ids(download: &Download, context: DownloadActionContext) -> Vec<&'static str> {
        download_actions(download, context)
            .iter()
            .map(|action| action.id)
            .collect()
    }

    #[test]
    fn download_selection_and_playback_helpers() {
        let mut download = Download {
            id: 7,
            status: "completed".to_owned(),
            mode: "video".to_owned(),
            destination: "/tmp/a.mp4".to_owned(),
            video_id: "vid".to_owned(),
            files: vec![DownloadFile {
                video_id: "vid".to_owned(),
                path: "/tmp/a.mp4".to_owned(),
                extension: "m4v".to_owned(),
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let ios = DownloadPlatform {
            ios: true,
            ..Default::default()
        };
        // Core's iOS list includes m4v.
        assert!(download_can_play_in_order(&download, ios));
        assert!(download_can_remove_files(&download, ios));
        download.imported = true;
        assert!(!download_can_remove_files(&download, ios));
        assert!(download_can_save_in_playlist(&download, false));
        assert!(!download_can_save_in_playlist(&download, true));
        assert_eq!(download_playlist_video_ids(&download), vec!["vid"]);
    }

    #[test]
    fn download_lookup_banner_and_size_visibility() {
        assert_eq!(download_lookup_banner(true, None, Some("x"), None), None);
        assert_eq!(
            download_lookup_banner(false, Some("is_upcoming"), Some("x"), None),
            None
        );
        assert_eq!(download_lookup_banner(false, None, None, None), Some(None));
        assert!(download_lookup_banner(false, None, Some("ENOENT"), None)
            .is_some_and(|reason| reason.is_some()));
        assert!(download_size_estimate_visible(
            "video",
            &[Some("--write-description --sub-langs en")],
            false
        ));
        assert!(!download_size_estimate_visible(
            "video",
            &[Some("-f best")],
            false
        ));
        assert!(download_size_estimate_visible(
            "video",
            &[Some("--merge-output-format mkv")],
            false
        ));
        assert!(!download_size_estimate_visible(
            "video",
            &[Some("--merge-output-format mkv")],
            true
        ));
        assert!(!download_size_estimate_visible("subtitles", &[], false));
    }

    #[test]
    fn download_actions_follow_status() {
        let context = DownloadActionContext::default();
        assert_eq!(
            action_ids(&download(1, "downloading"), context),
            ["pause", "cancel"]
        );
        // An unstarted pause sits in the queue and can move.
        assert_eq!(
            action_ids(&download(1, "paused"), context),
            ["move-earlier", "move-later", "resume", "cancel"]
        );
        // A queued download can move, but not past either end.
        let queued = download(1, "queued");
        let actions = download_actions(&queued, context);
        assert_eq!(
            actions.iter().map(|a| a.id).collect::<Vec<_>>(),
            ["move-earlier", "move-later", "pause", "cancel"]
        );
        assert!(!actions[0].enabled && !actions[1].enabled);
        let middle = DownloadActionContext {
            can_move_earlier: true,
            can_move_later: true,
            ..context
        };
        assert!(download_actions(&queued, middle)
            .iter()
            .all(|action| action.enabled));
        // A started pause is not queue-pending any more.
        let mut started_pause = download(1, "paused");
        started_pause.started = true;
        assert_eq!(action_ids(&started_pause, middle), ["resume", "cancel"]);
        // An interrupted download resumes or cancels; it does not
        // move in the queue it is no longer waiting in.
        let mut interrupted = download(1, "interrupted");
        interrupted.started = true;
        assert_eq!(action_ids(&interrupted, middle), ["resume", "cancel"]);
        interrupted.has_log = true;
        assert_eq!(
            action_ids(&interrupted, middle),
            ["resume", "log", "cancel"]
        );
        // A live recording stops instead of pausing; live but not
        // downloading offers neither.
        let mut live = download(1, "downloading");
        live.live = true;
        assert_eq!(action_ids(&live, context), ["stop", "cancel"]);
        live.status = "processing".to_owned();
        assert_eq!(action_ids(&live, context), ["cancel"]);
        // Failed without anything to retry from only clears.
        let mut failed = download(1, "failed");
        assert_eq!(action_ids(&failed, context), ["clear"]);
        failed.video_id = "a".to_owned();
        assert_eq!(action_ids(&failed, context), ["retry", "clear"]);
        let retrying = DownloadActionContext {
            retrying: true,
            ..context
        };
        assert!(!download_actions(&failed, retrying)[0].enabled);
        // Completed: play and queue need a playable file, open and
        // remove-file need a destination that is not missing.
        let mut done = download(1, "completed");
        assert_eq!(action_ids(&done, context), ["clear"]);
        done.mode = "video".to_owned();
        done.destination = "/tmp/movie.mp4".to_owned();
        done.files = vec![DownloadFile {
            extension: "mp4".to_owned(),
            available: true,
            ..Default::default()
        }];
        assert_eq!(
            action_ids(&done, context),
            ["play", "queue", "open", "remove-file", "clear"]
        );
        done.availability = "missing".to_owned();
        assert_eq!(action_ids(&done, context), ["play", "queue", "clear"]);
        done.files[0].available = false;
        assert_eq!(action_ids(&done, context), ["clear"]);
        // iOS has no add-to-queue and only plays its extensions.
        done.availability = String::new();
        done.files[0].available = true;
        done.files[0].extension = "mkv".to_owned();
        let ios = DownloadActionContext {
            platform: DownloadPlatform {
                ios: true,
                ..Default::default()
            },
            ..context
        };
        assert_eq!(action_ids(&done, ios), ["open", "remove-file", "clear"]);
        done.files[0].extension = "mp4".to_owned();
        assert_eq!(
            action_ids(&done, ios),
            ["play", "open", "remove-file", "clear"]
        );
        // The log button appears only while the shell keeps the log.
        let mut logged = download(1, "downloading");
        logged.has_log = true;
        assert_eq!(action_ids(&logged, context), ["pause", "log", "cancel"]);
    }

    #[test]
    fn download_queue_places_and_map_ids() {
        let downloads = downloads_from_value(&json!({
            "7": {"status": "queued", "queuePosition": 2},
            "9": {"status": "queued", "queuePosition": 1},
            "8": {"status": "queued"}
        }));
        // Records take their id from the store key, newest first.
        assert_eq!(
            downloads.iter().map(|d| d.id).collect::<Vec<_>>(),
            [9, 8, 7]
        );
        let queued = partition_downloads(&downloads).queued;
        assert_eq!(queued.iter().map(|d| d.id).collect::<Vec<_>>(), [9, 7, 8]);
        assert_eq!(
            queue_place(&queued, 0),
            QueuePlace {
                position: 1,
                can_move_earlier: false,
                can_move_later: true
            }
        );
        assert_eq!(queue_place(&queued, 2).position, 3);
        assert!(!queue_place(&queued, 2).can_move_later);
        // The stored queuePosition is a sort counter, not the rank:
        // positions 10 and 20 still read as first and second.
        let sparse = downloads_from_value(&json!({
            "1": {"status": "queued", "queuePosition": 10},
            "2": {"status": "paused", "queuePosition": 20}
        }));
        let sparse = partition_downloads(&sparse).queued;
        assert_eq!(queue_place(&sparse, 0).position, 1);
        assert_eq!(queue_place(&sparse, 1).position, 2);
        assert!(queue_place(&sparse, 1).can_move_earlier);
        // Equal effective positions cannot swap, whether the tie is
        // two stored values or one stored value meeting an id.
        let tied = downloads_from_value(&json!({
            "1": {"status": "queued", "queuePosition": 5},
            "2": {"status": "queued", "queuePosition": 5},
            "5": {"status": "queued"}
        }));
        let tied = partition_downloads(&tied).queued;
        assert_eq!(
            tied.iter().map(|d| d.id).collect::<Vec<_>>(),
            [1, 2, 5],
            "ties order by id, as compareQueuedDownloads does"
        );
        assert!(queue_place(&tied, 0).can_move_later);
        assert!(queue_place(&tied, 1).can_move_earlier);
        assert!(queue_place(&tied, 2).can_move_earlier);
        // Rows that are not waiting have no place and cannot move,
        // and they do not count toward a waiting row's position.
        let mut started_pause = download(3, "paused");
        started_pause.started = true;
        let mixed = [
            download(1, "downloading"),
            download(2, "queued"),
            started_pause,
            download(4, "queued"),
        ];
        assert_eq!(queue_place(&mixed, 0).position, 0);
        assert!(!queue_place(&mixed, 0).can_move_later);
        assert_eq!(queue_place(&mixed, 2).position, 0);
        assert_eq!(queue_place(&mixed, 3).position, 2);
        assert!(queue_place(&mixed, 3).can_move_earlier);
        assert_eq!(queue_place(&mixed, 4).position, 0);
        // Move labels carry distinct arrows; other actions none.
        assert!(download_move_icon_path("move-earlier").is_some());
        assert!(download_move_icon_path("move-later").is_some());
        assert_ne!(
            download_move_icon_path("move-earlier"),
            download_move_icon_path("move-later")
        );
        assert_eq!(download_move_icon_path("pause"), None);
    }

    #[test]
    fn download_transfer_status_and_activity_text() {
        let mut transfer = download(1, "downloading");
        transfer.percent = 42.04;
        transfer.speed = "1.23MiB/s".to_owned();
        transfer.eta = "00:42".to_owned();
        assert_eq!(
            download_transfer_text(&transfer),
            "42.0% • 1.23MiB/s • 00:42 left"
        );
        transfer.percent = 150.0;
        assert!(download_transfer_text(&transfer).starts_with("100.0%"));
        transfer.live = true;
        assert_eq!(download_transfer_text(&transfer), "");
        assert_eq!(format_download_percent(f64::NAN), "0.0%");

        let mut queued = download(2, "queued");
        assert_eq!(download_status_text(&queued, 3), "Queued, position 3");
        assert_eq!(download_status_text(&queued, 0), "Queued");
        // Waiting on the charger or on tool setup keeps the place.
        queued.waiting_for = "charging".to_owned();
        assert_eq!(
            download_status_text(&queued, 3),
            "Waiting for a charger • Queued, position 3"
        );
        queued.step = "setup".to_owned();
        queued.waiting_for = String::new();
        assert!(queued.shows_progress());
        assert_eq!(
            download_status_text(&queued, 1),
            "Setting up yt-dlp and FFmpeg… • Queued, position 1"
        );
        // A pause that never started waits in the queue and says so;
        // a started pause and a running transfer claim no position.
        assert_eq!(
            download_status_text(&download(6, "paused"), 2),
            "Paused • Queued, position 2"
        );
        let mut started_pause = download(6, "paused");
        started_pause.started = true;
        assert_eq!(download_status_text(&started_pause, 2), "Paused");
        // Stopped rows keep the progress they reached, and an
        // interrupted row never claims a queue position.
        let mut stopped = download(6, "paused");
        stopped.percent = 42.04;
        assert_eq!(
            download_status_text(&stopped, 2),
            "Paused • 42.0% • Queued, position 2"
        );
        stopped.status = "interrupted".to_owned();
        stopped.started = true;
        assert_eq!(download_status_text(&stopped, 2), "Interrupted • 42.0%");
        assert_eq!(
            download_status_text(&download(6, "interrupted"), 0),
            "Interrupted"
        );
        assert_eq!(
            download_status_text(&download(6, "downloading"), 2),
            "Downloading"
        );
        // A started queued row claims no position; waiting reasons
        // keep theirs, and the remaining statuses read as before.
        let mut started_queued = download(6, "queued");
        started_queued.started = true;
        assert_eq!(download_status_text(&started_queued, 3), "Queued");
        queued.step = String::new();
        queued.waiting_for = "unmetered".to_owned();
        assert_eq!(
            download_status_text(&queued, 3),
            "Waiting for an unmetered network • Queued, position 3"
        );
        assert_eq!(download_status_text(&download(6, "pausing"), 0), "Pausing");
        // Preparing always carries activity text, which wins.
        assert_eq!(
            download_status_text(&download(6, "preparing"), 0),
            "Fetching video info…"
        );
        assert_eq!(
            download_status_text(&download(6, "processing"), 0),
            "Processing"
        );
        assert_eq!(
            download_status_text(&download(6, "failed"), 0),
            "Download failed"
        );
        assert_eq!(download_status_text(&download(3, "completed"), 0), "");
        assert_eq!(download_status_text(&download(3, "cancelled"), 0), "");
        assert_eq!(
            download_status_text(&download(3, "skipped"), 0),
            "Skipped by automatic download filters"
        );
        assert_eq!(
            download_status_text(&download(3, "mystery"), 0),
            "Download failed"
        );
        // Paused rows show no progress bar in the renderer.
        assert!(!download(4, "paused").shows_progress());
        assert!(download(4, "downloading").shows_progress());
        assert!(download(4, "preparing").progress_indeterminate());

        let mut preparing = download(5, "preparing");
        preparing.output = "[youtube] Solving JS challenges using node".to_owned();
        assert_eq!(
            download_activity_text(&preparing),
            "Solving YouTube's challenge…"
        );
        preparing.output = "WARNING: Retrying fragment 3 (2/inf)...".to_owned();
        assert_eq!(
            download_activity_text(&preparing),
            "Retrying after an error (attempt 2)…"
        );
        // A malformed first retry line does not hide a later real
        // one, and a forged prefix glued to the word is no retry.
        preparing.output = "Retrying soon. Retrying (3/5)...".to_owned();
        assert_eq!(
            download_activity_text(&preparing),
            "Retrying after an error (attempt 3)…"
        );
        preparing.output = "xRetrying (3/5)...".to_owned();
        assert_eq!(download_activity_text(&preparing), "Fetching video info…");
        preparing.output = "Sleeping 4.6 seconds".to_owned();
        assert_eq!(download_activity_text(&preparing), "Waiting 5 seconds…");
        let mut processing = download(6, "processing");
        processing.step = "Merger".to_owned();
        assert_eq!(
            download_activity_text(&processing),
            "Merging video and audio…"
        );
        processing.step = "FixupM4a".to_owned();
        assert_eq!(
            download_activity_text(&processing),
            "Fixing the media file…"
        );
        processing.step = "Unknown".to_owned();
        assert_eq!(download_activity_text(&processing), "Processing");
        assert!(has_download_detail_line(&processing));
        assert_eq!(download_output_line(&download(7, "paused")), "");

        let mut recording = download(8, "downloading");
        recording.live = true;
        recording.recorded_seconds = Some(125.9);
        recording.recorded_bytes = Some(1536);
        assert_eq!(
            download_status_text(&recording, 0),
            "Recording • 2:05 • 1.5 KiB"
        );
    }

    #[test]
    fn download_error_availability_and_summary_text() {
        let mut failed = download(1, "failed");
        failed.error_message = "ENOENT".to_owned();
        assert!(download_error_text(&failed).starts_with("yt-dlp was not found"));
        failed.error_message = "DOWNLOAD_STOPPED_UNEXPECTEDLY".to_owned();
        assert_eq!(
            download_error_text(&failed),
            "The download stopped unexpectedly."
        );
        assert!(!suggests_yt_dlp_update(&failed.error_message));
        failed.error_message = "ERROR: unable to download video data".to_owned();
        assert_eq!(
            download_error_text(&failed),
            "ERROR: unable to download video data"
        );
        assert!(suggests_yt_dlp_update(&failed.error_message));
        let blocked =
            "couldn't map \"/data/app/youtubedl-android/lib.so\" segment 2: Permission denied";
        assert!(is_blocked_native_code_error(blocked));
        assert!(!suggests_yt_dlp_update(blocked));
        failed.error_message = "INSUFFICIENT_SPACE".to_owned();
        failed.estimated_size_bytes = Some(2048);
        failed.available_space_bytes = Some(512);
        assert_eq!(
            download_error_text(&failed),
            "Not enough disk space. About 2 KiB is needed and 512 B is available."
        );
        // A completed playlist download shows its skipped-videos error.
        let mut done = download(2, "completed");
        done.error_message = "Some videos are unavailable".to_owned();
        assert!(has_skipped_playlist_videos(&done));
        assert_eq!(download_error_text(&done), "Some videos are unavailable");
        assert_eq!(download_error_text(&download(3, "paused")), "");
        // An interrupted download shows why it stopped.
        let mut interrupted = download(3, "interrupted");
        interrupted.error_message = "DOWNLOAD_STOPPED_UNEXPECTEDLY".to_owned();
        assert_eq!(
            download_error_text(&interrupted),
            "The download stopped unexpectedly."
        );
        // Coded errors render for interrupted too; other statuses
        // with a message still show no error line.
        interrupted.error_message = "ENOENT".to_owned();
        assert!(download_error_text(&interrupted).starts_with("yt-dlp was not found"));
        interrupted.error_message = "INSUFFICIENT_SPACE".to_owned();
        interrupted.estimated_size_bytes = Some(2048);
        interrupted.available_space_bytes = Some(512);
        assert_eq!(
            download_error_text(&interrupted),
            "Not enough disk space. About 2 KiB is needed and 512 B is available."
        );
        let mut paused = download(3, "paused");
        paused.error_message = "ENOENT".to_owned();
        assert_eq!(download_error_text(&paused), "");

        done.error_message = String::new();
        done.availability = "partial".to_owned();
        done.available_destination_count = 2;
        done.destination_count = 3;
        assert_eq!(
            download_availability_text(&done),
            "2 of 3 downloaded files are available."
        );
        done.availability = "missing".to_owned();
        assert!(download_availability_text(&done).contains("no longer available"));

        let mut queued = download(4, "queued");
        queued.space_warning = "unknown-estimate".to_owned();
        queued.available_space_bytes = Some(1024);
        assert_eq!(
            download_space_warning_text(&queued),
            "Download size is unknown. 1 KiB is available on the destination filesystem."
        );
        queued.status = "completed".to_owned();
        assert_eq!(download_space_warning_text(&queued), "");

        let mut summary = download(5, "completed");
        summary.mode = "video".to_owned();
        summary.template = "template:My preset".to_owned();
        summary.size_bytes = Some(0);
        // A zero size stays out of the full summary, in the compact one.
        assert_eq!(download_summary(&summary), "Video • Template: My preset");
        assert_eq!(
            download_template_name("video:720:mp4"),
            "Video - 720p (MP4)"
        );
        assert_eq!(download_template_name("nonsense"), "");
        summary.files = vec![DownloadFile {
            extension: "mp4".to_owned(),
            available: true,
            ..Default::default()
        }];
        assert_eq!(download_compact_summary(&summary), "MP4 | 0 B");

        let mut many = download(6, "completed");
        many.destinations = (0..5).map(|i| format!("/tmp/{i}.mp4")).collect();
        let (visible, hidden) = download_destinations(&many);
        assert_eq!(visible.len(), 3);
        assert_eq!(hidden, 2);
        many.destinations.clear();
        many.destination = "/tmp/only.mp4".to_owned();
        assert_eq!(download_destinations(&many).0, ["/tmp/only.mp4"]);
    }

    #[test]
    fn format_bytes_matches_file_size_js() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(-5), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1,023 B");
        assert_eq!(format_bytes(1024), "1 KiB");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(9 * 1024), "9 KiB");
        assert_eq!(format_bytes(10 * 1024), "10 KiB");
        assert_eq!(format_bytes(1023 * 1024), "1,023 KiB");
        assert_eq!(format_bytes(1024 * 1024), "1 MiB");
    }

    fn cast_format(mime: &str, url: &str, height: i64) -> CastFormat {
        CastFormat {
            mime_type: mime.to_owned(),
            url: url.to_owned(),
            height,
            requires_separate_audio: false,
        }
    }

    #[test]
    fn cast_source_selection_matches_js() {
        let formats = vec![
            cast_format(
                "video/mp4; codecs=\"avc1.640028\"",
                "https://x/720.mp4",
                720,
            ),
            cast_format("video/mp4; codecs=\"vp09\"", "https://x/1080.mp4", 1080),
            cast_format("video/webm", "https://x/2160.webm", 2160),
            cast_format("video/mp4", "https://x/360.mp4", 360),
        ];
        // No manifest: tallest progressive MP4 without a non-H.264 codec.
        let source = select_cast_source(&formats, None, None).unwrap();
        assert_eq!(source.url, "https://x/720.mp4");
        assert_eq!(source.content_type, "video/mp4");
        // A loadable manifest wins over progressive.
        let source = select_cast_source(
            &formats,
            Some("https://x/manifest.mpd"),
            Some("application/dash+xml"),
        )
        .unwrap();
        assert_eq!(source.content_type, "application/dash+xml");
        // An inline audio-only DASH manifest falls through.
        let audio_only = "data:application/dash+xml,%3CMPD%3E%3CAdaptationSet%20mimeType%3D%22audio%2Fmp4%22%2F%3E%3C%2FMPD%3E";
        assert_eq!(
            inline_cast_manifest_type(audio_only),
            Some("application/dash+xml")
        );
        let source =
            select_cast_source(&formats, Some(audio_only), Some("application/dash+xml")).unwrap();
        assert_eq!(source.url, "https://x/720.mp4");
        let with_video = "data:application/dash+xml;charset=UTF-8,%3CAdaptationSet%20contentType%3D%22video%22%3E";
        let source =
            select_cast_source(&formats, Some(with_video), Some("application/dash+xml")).unwrap();
        assert_eq!(source.url, with_video);
        // A manifest type the receiver cannot load is ignored.
        assert_eq!(
            select_cast_source(&formats, Some("https://x/m"), Some("video/webm"))
                .unwrap()
                .url,
            "https://x/720.mp4"
        );
        assert!(select_cast_source(&[], None, None).is_none());
        let mut separate = cast_format("video/mp4", "https://x/v.mp4", 1080);
        separate.requires_separate_audio = true;
        assert!(select_cast_source(&[separate], None, None).is_none());
    }

    #[test]
    fn dlna_source_and_tracks_match_js() {
        let formats = vec![
            cast_format("video/mp4", "https://x/720.mp4", 720),
            cast_format(
                "video/mp4",
                "capacitor://localhost/_opentubex_media/abc-123",
                1080,
            ),
            cast_format("video/mp4", "file:///tmp/movie.mp4", 2160),
        ];
        assert_eq!(
            select_dlna_source(&formats).unwrap().height,
            1080,
            "the iOS native scheme counts, file:// does not"
        );
        assert!(!is_dlna_source_url(
            "capacitor://localhost/_opentubex_media/a/b"
        ));

        let track = |extension: &str, vcodec: &str, acodec: &str| DlnaTrackFormat {
            protocol: "https".to_owned(),
            url: format!("https://x/{extension}-{vcodec}-{acodec}"),
            extension: extension.to_owned(),
            video_codec: vcodec.to_owned(),
            audio_codec: acodec.to_owned(),
            ..Default::default()
        };
        let mut video = track("mp4", "avc1.640028", "none");
        video.height = 1080;
        video.fps = 30;
        let mut faster = track("mp4", "h264", "none");
        faster.height = 1080;
        faster.fps = 60;
        faster.url = "https://x/fast.mp4".to_owned();
        let mut drc = track("m4a", "none", "mp4a.40.2");
        drc.bitrate = 256;
        drc.format_id = "251-drc".to_owned();
        drc.url = "https://x/drc.m4a".to_owned();
        let mut audio = track("m4a", "none", "aac");
        audio.bitrate = 128;
        audio.url = "https://x/audio.m4a".to_owned();
        let tracks = select_dlna_tracks(&[video, faster, drc, audio]).unwrap();
        assert_eq!(tracks.url, "https://x/fast.mp4");
        assert_eq!(tracks.audio_url, "https://x/audio.m4a");
        assert_eq!(tracks.height, 1080);
        // Both tracks or nothing.
        assert!(select_dlna_tracks(&[track("mp4", "avc1", "none")]).is_none());

        let combined = CastSource {
            url: "combined".to_owned(),
            content_type: "video/mp4".to_owned(),
            height: 720,
        };
        let merged = CastSource {
            height: 720,
            ..combined.clone()
        };
        // Equal height keeps the combined file; taller merged wins.
        assert_eq!(
            dlna_preferred_source(Some(combined.clone()), Some(merged.clone()))
                .unwrap()
                .url,
            "combined"
        );
        let taller = CastSource {
            url: "merged".to_owned(),
            height: 1080,
            ..merged
        };
        assert_eq!(
            dlna_preferred_source(Some(combined), Some(taller))
                .unwrap()
                .url,
            "merged"
        );
    }

    #[test]
    fn cast_options_and_protocol_state_match_js() {
        let devices = vec![CastDevice {
            id: "tv1".to_owned(),
            name: "Living room TV".to_owned(),
        }];
        // DLNA: no devices is reported before no source.
        let options = dlna_cast_options(&[], false, false, None, false);
        assert_eq!(options[0].label, "No DLNA devices found");
        assert!(options[0].disabled);
        let options = dlna_cast_options(&devices, false, false, None, false);
        assert_eq!(options[0].label, "No compatible MP4 stream for this video");
        let options = dlna_cast_options(&devices, true, false, None, true);
        assert_eq!(options[0].label, "Loading…");
        let options = dlna_cast_options(&devices, false, false, Some("Living room TV"), true);
        assert_eq!(options[0].value, "stop");
        let device = options.iter().find(|o| o.value == "tv1").unwrap();
        assert!(device.active && device.disabled);
        assert_eq!(options.last().unwrap().value, "refresh");

        // Google Cast: no source is reported before no devices.
        let status = CastPlaybackStatus::default();
        let options = remote_cast_options(
            CastProtocol::Google,
            &[],
            false,
            false,
            false,
            false,
            false,
            &status,
            &[],
        );
        assert_eq!(options[0].label, "No compatible stream for Google Cast");
        let options = remote_cast_options(
            CastProtocol::Fcast,
            &[],
            false,
            false,
            false,
            true,
            false,
            &status,
            &[],
        );
        assert_eq!(options[0].label, "No FCast receivers found");
        let options = remote_cast_options(
            CastProtocol::Google,
            &devices,
            false,
            true,
            false,
            true,
            false,
            &status,
            &[],
        );
        assert_eq!(options[0].value, "device-tv1");
        assert!(options[0].disabled, "busy disables device rows");
        assert!(options.last().unwrap().disabled, "busy disables refresh");

        // Connected: receiver controls, live disables seeking.
        let status = CastPlaybackStatus {
            current_time: 65.0,
            duration: 600.0,
            paused: true,
            volume: 0.5,
            muted: false,
            buffering: false,
            active_track_ids: vec![1],
        };
        let options = remote_cast_options(
            CastProtocol::Google,
            &devices,
            false,
            false,
            true,
            true,
            true,
            &status,
            &["English".to_owned()],
        );
        let values: Vec<&str> = options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(
            values,
            [
                "",
                "play",
                "rewind",
                "forward",
                "volume-down",
                "volume-up",
                "mute",
                "",
                "caption-0",
                "caption-1",
                "",
                "stop"
            ]
        );
        assert_eq!(options[0].label, "1:05 / 10:00");
        assert!(options[2].disabled && options[3].disabled);
        assert!(options[9].active && !options[8].active);

        // One active protocol disables the others and refreshes alone.
        let state = |protocol, busy, casting| CastProtocolState {
            protocol,
            busy,
            casting,
            loading: false,
            options: vec![
                CastOption {
                    label: "TV".to_owned(),
                    value: "tv1".to_owned(),
                    ..Default::default()
                },
                CastOption {
                    label: "Refresh".to_owned(),
                    value: "refresh".to_owned(),
                    ..Default::default()
                },
            ],
        };
        let states = vec![
            state(CastProtocol::Google, false, false),
            state(CastProtocol::Dlna, false, true),
        ];
        assert_eq!(cast_active_protocol(&states), Some(CastProtocol::Dlna));
        assert!(cast_protocol_disabled(&states, CastProtocol::Google));
        assert!(!cast_protocol_disabled(&states, CastProtocol::Dlna));
        assert_eq!(cast_refresh_targets(&states), [CastProtocol::Dlna]);
        let rows = cast_device_rows(&states);
        assert_eq!(rows.len(), 2, "refresh rows stay out of the device list");
        assert!(rows[0].disabled && !rows[1].disabled);
        assert_eq!(
            cast_mobile_direct_protocol(&states),
            Some(CastProtocol::Dlna)
        );
        let idle = vec![
            state(CastProtocol::Google, false, false),
            state(CastProtocol::Fcast, false, false),
        ];
        assert_eq!(cast_mobile_direct_protocol(&idle), None);
        assert_eq!(
            cast_protocols(true, false, true),
            [CastProtocol::Google, CastProtocol::Dlna]
        );
        assert!(!cast_can_refresh(CastProtocol::Google, false, true, false));
        assert!(cast_can_refresh(CastProtocol::Dlna, false, true, false));
        assert!(!cast_can_refresh(CastProtocol::Dlna, true, false, false));
    }

    #[test]
    fn cast_controls_and_errors_match_js() {
        let status = CastPlaybackStatus {
            current_time: 595.0,
            duration: 600.0,
            volume: 0.95,
            muted: true,
            ..Default::default()
        };
        assert_eq!(
            cast_control_for_choice("forward", &status),
            Some(CastControl::Seek(600.0))
        );
        assert_eq!(
            cast_control_for_choice("rewind", &status),
            Some(CastControl::Seek(585.0))
        );
        assert_eq!(
            cast_control_for_choice("volume-up", &status),
            Some(CastControl::Volume(1.0))
        );
        assert_eq!(
            cast_control_for_choice("mute", &status),
            Some(CastControl::Mute(false))
        );
        assert_eq!(
            cast_control_for_choice("caption-2", &status),
            Some(CastControl::Caption(2))
        );
        assert_eq!(
            cast_control_for_choice("device-tv1", &status),
            Some(CastControl::Device("tv1".to_owned()))
        );
        assert_eq!(cast_control_for_choice("nonsense", &status), None);
        // No duration yet: forward is not clamped to zero.
        let live = CastPlaybackStatus {
            current_time: 30.0,
            ..Default::default()
        };
        assert_eq!(
            cast_control_for_choice("forward", &live),
            Some(CastControl::Seek(40.0))
        );

        assert_eq!(
            cast_error_message(Some("CAST_TIMEOUT"), "ignored"),
            "Could not cast the video: Receiver did not respond."
        );
        assert_eq!(
            cast_error_message(
                None,
                "Error invoking remote method 'cast-start': Error: socket closed"
            ),
            "Could not cast the video: socket closed"
        );
        assert_eq!(cast_error_message(None, ""), "Could not cast the video");
        assert_eq!(
            dlna_discovery_error_message(Some("LOCAL_ACCESS_DENIED"), "Allow local network"),
            "Allow local network"
        );
        assert_eq!(
            dlna_discovery_error_message(Some("OTHER"), "boom"),
            "Could not cast the video"
        );
        assert_eq!(
            cast_progress_label(Some("connecting"), false, false, "TV"),
            "Connecting to TV…"
        );
        assert_eq!(
            cast_progress_label(None, true, true, "TV"),
            "Buffering on TV…"
        );
        assert_eq!(cast_progress_label(None, true, false, "TV"), "");
    }

    #[test]
    fn cast_media_state_args_and_time_label() {
        // Connected reply parses whole; out-of-range numbers clamp.
        let state = cast_media_state_from_value(&json!({
            "connected": true,
            "currentTime": 65.5,
            "duration": 600,
            "paused": true,
            "buffering": false,
            "ended": false,
            "volume": 0.4,
            "muted": true,
            "activeTrackIds": [1],
        }))
        .unwrap()
        .unwrap();
        assert_eq!(
            state,
            CastMediaState {
                connected: true,
                current_time: 65.5,
                duration: 600.0,
                paused: true,
                buffering: false,
                ended: false,
                volume: 0.4,
                muted: true,
            }
        );
        let clamped = cast_media_state_from_value(&json!({
            "connected": true,
            "currentTime": -5,
            "duration": "600",
            "volume": 1.7,
        }))
        .unwrap()
        .unwrap();
        assert_eq!(clamped.current_time, 0.0);
        assert_eq!(clamped.duration, 0.0, "mistyped numbers read as zero");
        assert_eq!(clamped.volume, 1.0);
        assert!(!clamped.paused && !clamped.muted);
        let negative_volume = cast_media_state_from_value(&json!({
            "connected": true,
            "volume": -0.5,
        }))
        .unwrap()
        .unwrap();
        assert_eq!(negative_volume.volume, 0.0);

        // Disconnected (or no connected flag) is Ok(None).
        assert_eq!(
            cast_media_state_from_value(&json!({"connected": false, "currentTime": 9})),
            Ok(None)
        );
        assert_eq!(cast_media_state_from_value(&json!({})), Ok(None));

        // Errors win over a connected flag and stay bounded.
        assert_eq!(
            cast_media_state_from_value(&json!({
                "error": "receiver gone",
                "errorCode": "CAST_TIMEOUT",
                "connected": true,
            })),
            Err("receiver gone".to_owned())
        );
        let long = "x".repeat(500);
        let err = cast_media_state_from_value(&json!({"error": long})).unwrap_err();
        assert_eq!(err.chars().count(), 200);
        assert_eq!(
            cast_media_state_from_value(&json!({"error": "", "errorCode": "NO_ROUTE"})),
            Err("Cast status failed (NO_ROUTE)".to_owned())
        );
        assert_eq!(
            cast_media_state_from_value(&json!({"error": true})),
            Err("Cast status failed".to_owned())
        );
        assert!(cast_media_state_from_value(&json!(null)).is_err());
        assert!(cast_media_state_from_value(&json!([1, 2])).is_err());

        // Control args: every whitelisted action in shape.
        assert_eq!(
            cast_control_args("google", "tv1", "play", None),
            Some(json!({
                "protocol": "google",
                "castId": "tv1",
                "action": "play",
                "value": null,
            }))
        );
        assert!(cast_control_args("fcast", "tv1", "pause", None).is_some());
        assert_eq!(
            cast_control_args("google", "tv1", "seek", Some(json!(42.5))).unwrap()["value"],
            json!(42.5)
        );
        assert!(cast_control_args("google", "tv1", "seek", Some(json!(0))).is_some());
        assert!(cast_control_args("google", "tv1", "volume", Some(json!(0))).is_some());
        assert!(cast_control_args("google", "tv1", "volume", Some(json!(1))).is_some());
        assert!(cast_control_args("google", "tv1", "mute", Some(json!(true))).is_some());
        assert!(cast_control_args("google", "tv1", "caption", Some(json!(0))).is_some());
        assert!(cast_control_args("google", "tv1", "caption", Some(json!(3))).is_some());
        assert!(cast_control_args("google", &"t".repeat(128), "play", None).is_some());

        // Out of bounds in any dimension is refused.
        for args in [
            cast_control_args("dlna", "tv1", "play", None),
            cast_control_args("", "tv1", "play", None),
            cast_control_args("google", "", "play", None),
            cast_control_args("google", "   ", "play", None),
            cast_control_args("google", &"t".repeat(129), "play", None),
            cast_control_args("google", "tv\n1", "play", None),
            cast_control_args("google", "tv1", "stop", None),
            cast_control_args("google", "tv1", "play", Some(json!(1))),
            cast_control_args("google", "tv1", "pause", Some(json!(null))),
            cast_control_args("google", "tv1", "seek", None),
            cast_control_args("google", "tv1", "seek", Some(json!(-1))),
            cast_control_args("google", "tv1", "seek", Some(json!("42"))),
            cast_control_args("google", "tv1", "volume", Some(json!(1.01))),
            cast_control_args("google", "tv1", "volume", Some(json!(-0.1))),
            cast_control_args("google", "tv1", "mute", Some(json!(1))),
            cast_control_args("google", "tv1", "caption", Some(json!(-1))),
            cast_control_args("google", "tv1", "caption", Some(json!(1.5))),
            cast_control_args("google", "tv1", "caption", None),
        ] {
            assert_eq!(args, None);
        }

        assert_eq!(cast_time_label(0.0), "0:00");
        assert_eq!(cast_time_label(9.9), "0:09");
        assert_eq!(cast_time_label(65.0), "1:05");
        assert_eq!(cast_time_label(3599.0), "59:59");
        assert_eq!(cast_time_label(3600.0), "1:00:00");
        assert_eq!(cast_time_label(3661.7), "1:01:01");
        assert_eq!(cast_time_label(-3.0), "0:00");
        assert_eq!(cast_time_label(f64::NAN), "0:00");
        assert_eq!(cast_time_label(f64::INFINITY), "0:00");

        for action in ["play", "pause", "mute", "volume", "refresh"] {
            assert!(cast_picker_icon_path(action).is_some(), "{action} icon");
        }
    }

    #[test]
    fn cast_power_save_hold_follows_the_session() {
        let state = |busy, casting| CastProtocolState {
            protocol: CastProtocol::Dlna,
            busy,
            casting,
            loading: false,
            options: Vec::new(),
        };
        // Only a confirmed session counts; starting or idle
        // states never take the hold.
        assert!(!cast_session_active(&[]));
        assert!(!cast_session_active(&[state(true, false)]));
        assert!(cast_session_active(&[
            state(false, false),
            state(false, true)
        ]));
        assert_eq!(cast_power_save_command(true), "power_save_blocker_start");
        assert_eq!(cast_power_save_command(false), "power_save_blocker_stop");
        // The cast hold names its own holder, apart from the
        // window's playback hold.
        assert_eq!(cast_power_save_args(), json!({ "holder": "cast" }));

        let mut hold = CastPowerSaveHold::default();
        // Idle and unmount without a hold ask nothing, so the
        // local player's own hold is never dropped from here.
        assert_eq!(hold.sync(false), None);
        assert_eq!(hold.release(), None);
        // Acquire once while casting; repeats ask nothing.
        assert_eq!(hold.sync(true), Some(true));
        assert_eq!(hold.sync(true), None);
        assert!(!hold.held());
        assert_eq!(hold.settle(true, true), None);
        assert!(hold.held());
        assert_eq!(hold.sync(true), None);
        // Stop releases once.
        assert_eq!(hold.sync(false), Some(false));
        assert_eq!(hold.settle(false, true), None);
        assert!(!hold.held());
        assert_eq!(hold.release(), None);

        // A refused acquire (plain web, mobile shell) is not
        // held and does not retry until the session toggles.
        assert_eq!(hold.sync(true), Some(true));
        assert_eq!(hold.settle(true, false), None);
        assert!(!hold.held());
        assert_eq!(hold.sync(true), None);
        assert_eq!(hold.sync(false), None);
        assert_eq!(hold.sync(true), Some(true));
        assert_eq!(hold.settle(true, true), None);
        // A refused release stays held; unmount retries it.
        assert_eq!(hold.sync(false), Some(false));
        assert_eq!(hold.settle(false, false), None);
        assert!(hold.held());
        assert_eq!(hold.release(), Some(false));
        assert_eq!(hold.settle(false, true), None);
        assert!(!hold.held());

        // Stop while the acquire is in flight: the landing
        // acquire releases at once. Restart while the release
        // is in flight re-acquires the same way.
        assert_eq!(hold.sync(true), Some(true));
        assert_eq!(hold.sync(false), None);
        assert_eq!(hold.settle(true, true), Some(false));
        assert_eq!(hold.sync(true), None);
        assert_eq!(hold.settle(false, true), Some(true));
        assert_eq!(hold.settle(true, true), None);
        assert!(hold.held());
        // Unmount with the hold in force releases it.
        assert_eq!(hold.release(), Some(false));
        assert_eq!(hold.settle(false, true), None);
        assert!(!hold.held());
    }

    #[test]
    fn cast_picker_status_and_targets_are_honest() {
        let state = |protocol, loading, busy, options| CastProtocolState {
            protocol,
            busy,
            casting: false,
            loading,
            options,
        };
        let device = vec![CastOption {
            label: "TV".to_owned(),
            value: "tv1".to_owned(),
            ..Default::default()
        }];
        let idle = vec![
            state(CastProtocol::Google, false, false, Vec::new()),
            state(CastProtocol::Fcast, false, false, Vec::new()),
            state(CastProtocol::Dlna, false, false, Vec::new()),
        ];
        // Plain web wins over everything; then loading, error,
        // empty, and only a listed device is ready.
        assert_eq!(
            cast_picker_status(&idle, "boom", false),
            CastPickerStatus::Unavailable
        );
        assert_eq!(cast_picker_status(&idle, "", true), CastPickerStatus::Empty);
        assert_eq!(
            cast_picker_status(&idle, "boom", true),
            CastPickerStatus::Error
        );
        let searching = vec![state(CastProtocol::Dlna, true, false, Vec::new())];
        assert_eq!(
            cast_picker_status(&searching, "stale", true),
            CastPickerStatus::Loading
        );
        let listed = vec![state(CastProtocol::Dlna, false, false, device.clone())];
        assert_eq!(
            cast_picker_status(&listed, "", true),
            CastPickerStatus::Ready
        );
        // Every enabled protocol refreshes now: DLNA through the
        // caller, Google Cast/FCast through `remote_cast_discover`
        // here, and their listed receivers are choosable.
        assert_eq!(
            cast_picker_refresh_targets(&idle),
            [
                CastProtocol::Google,
                CastProtocol::Fcast,
                CastProtocol::Dlna
            ]
        );
        assert_eq!(
            cast_picker_refresh_targets(&idle[..1]),
            [CastProtocol::Google]
        );
        // A casting Google Cast session refuses its own refresh
        // (and disables DLNA's), so nothing refreshes.
        let casting = vec![
            CastProtocolState {
                casting: true,
                ..state(CastProtocol::Google, false, false, Vec::new())
            },
            state(CastProtocol::Dlna, false, false, Vec::new()),
        ];
        assert!(cast_picker_refresh_targets(&casting).is_empty());
        // The command carries the protocol id the shell parses;
        // DLNA keeps its own command and gets none here.
        assert_eq!(
            cast_discovery_command(CastProtocol::Google),
            Some(("remote_cast_discover", json!({ "protocol": "google" })))
        );
        assert_eq!(
            cast_discovery_command(CastProtocol::Fcast),
            Some(("remote_cast_discover", json!({ "protocol": "fcast" })))
        );
        assert_eq!(cast_discovery_command(CastProtocol::Dlna), None);
        // Discovery replies list choosable rows: id-less and
        // duplicate rows drop, a missing name falls back to the
        // id, and an empty reply is an empty list.
        let found = cast_discovery_options(&json!([
            {"id": "receiver-1", "name": "Bedroom"},
            {"id": "receiver-2"},
            {"id": "receiver-1", "name": "Duplicate"},
            {"name": "No id"},
            {"id": "", "name": "Empty id"}
        ]));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].label, "Bedroom");
        assert_eq!(found[1].label, "receiver-2");
        assert!(found
            .iter()
            .all(|option| !option.disabled && !option.active));
        assert!(cast_discovery_options(&json!([])).is_empty());
        assert!(cast_discovery_options(&json!({})).is_empty());
        // A discovery round folds into its protocol's state
        // (loading + rows), keeping the caller's busy flag, and
        // never invents a protocol the caller did not enable.
        let merged = cast_picker_states(
            &idle,
            &[
                state(CastProtocol::Fcast, true, true, found.clone()),
                state(CastProtocol::Google, false, false, found.clone()),
            ],
        );
        assert!(!merged[0].loading && merged[0].options.len() == 2);
        assert!(merged[1].loading && !merged[1].busy);
        assert!(merged[2].options.is_empty());
        assert_eq!(
            cast_picker_status(&merged, "", true),
            CastPickerStatus::Loading
        );
        let google_only = cast_picker_states(
            &idle[..1],
            &[state(CastProtocol::Fcast, false, false, Vec::new())],
        );
        assert_eq!(google_only.len(), 1);
        // The caller's active receiver survives the merge, so
        // its row stays clickable to stop the session, even
        // when a later round no longer lists it.
        let casting_google = vec![CastProtocolState {
            casting: true,
            options: vec![CastOption {
                label: "Bedroom".to_owned(),
                value: "receiver-1".to_owned(),
                active: true,
                ..Default::default()
            }],
            ..state(CastProtocol::Google, false, false, Vec::new())
        }];
        let merged = cast_picker_states(
            &casting_google,
            &[state(CastProtocol::Google, false, false, found.clone())],
        );
        assert!(merged[0].casting);
        assert_eq!(merged[0].options.len(), 2);
        assert!(merged[0].options[0].active && !merged[0].options[0].disabled);
        assert!(!merged[0].options[1].active);
        let merged = cast_picker_states(
            &casting_google,
            &[state(CastProtocol::Google, false, false, Vec::new())],
        );
        assert_eq!(merged[0].options.len(), 1);
        assert!(merged[0].options[0].active);
        // A starting session locks its own device rows.
        let starting = vec![state(CastProtocol::Dlna, false, true, device)];
        assert!(cast_device_rows(&starting)[0].disabled);
        // Every labeled picker button has an icon.
        for action in ["device", "refresh", "retry"] {
            assert!(cast_picker_icon_path(action).is_some(), "{action}");
        }
        assert_eq!(cast_picker_icon_path("stop"), None);
    }

    #[test]
    fn removed_filter_channels_and_labels() {
        let videos = removed_videos_from_value(&json!([
            {"videoId": "a", "channelId": "c1", "channelName": "Beta",
             "status": "deleted", "detectedAt": 1000},
            {"videoId": "b", "channelId": "c2", "channelName": "Alpha",
             "status": "private", "detectedAt": 9000},
            {"channelId": "c3"}
        ]));
        assert_eq!(videos.len(), 2);
        assert_eq!(
            removed_channels(&videos),
            [
                ("c2".to_owned(), "Alpha".to_owned()),
                ("c1".to_owned(), "Beta".to_owned())
            ]
        );
        assert_eq!(filter_removed_videos(&videos, "c1", "", 0, 10_000).len(), 1);
        assert_eq!(
            filter_removed_videos(&videos, "", "private", 0, 10_000)[0].video_id,
            "b"
        );
        // Detected within the last day of now=10000ms: both qualify
        // only when the window reaches back past 1000.
        assert_eq!(
            filter_removed_videos(&videos, "", "", 1, 86_400_000 + 5_000).len(),
            1
        );
        assert_eq!(removed_status_label("unverified"), "Unverified");
        assert_eq!(removed_status_label(""), "All Statuses");
    }

    fn note(id: &str, video: &str, seconds: i64, text: &str, created: i64) -> TimestampNote {
        TimestampNote {
            id: id.to_owned(),
            video_id: video.to_owned(),
            title: format!("Title {video}"),
            channel_name: "Chan".to_owned(),
            seconds,
            text: text.to_owned(),
            created_at_ms: created,
            updated_at_ms: created,
            ..Default::default()
        }
    }

    #[test]
    fn notes_normalize_group_and_search() {
        let notes = normalize_timestamp_notes(&json!([
            {"id": "1", "videoId": "a", "seconds": 30, "text": "hello",
             "createdAt": 10, "updatedAt": 10, "title": "First"},
            {"id": "1", "videoId": "a", "seconds": 1, "text": "dupe",
             "createdAt": 11, "updatedAt": 11},
            {"id": "2", "videoId": "a", "seconds": 5, "text": "",
             "createdAt": 20, "updatedAt": 20},
            {"id": "3", "videoId": "b", "seconds": -1, "text": "bad",
             "createdAt": 1, "updatedAt": 1},
            {"videoId": "b", "seconds": 1, "text": "no id",
             "createdAt": 1, "updatedAt": 1}
        ]));
        assert_eq!(notes.len(), 2);
        let groups = group_timestamp_notes(&notes, "", "all", "newest");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "First");
        // Ordered by moment: marker at 5s before the note at 30s.
        assert_eq!(groups[0].notes[0].seconds, 5);
        assert!(groups[0].notes[0].is_marker());
        assert_eq!(
            group_timestamp_notes(&notes, "", "markers", "newest")[0]
                .notes
                .len(),
            1
        );
        assert_eq!(
            group_timestamp_notes(&notes, "hello", "all", "newest").len(),
            1
        );
        assert_eq!(
            group_timestamp_notes(&notes, "absent", "all", "newest").len(),
            0
        );
        assert!(find_nearby_note(&notes, "a", "", 32, 2).is_some());
        assert!(find_nearby_note(&notes, "a", "", 40, 2).is_none());
    }

    #[test]
    fn note_route_url_and_markdown() {
        let mut item = note("1", "abc", 90, "look here", 1);
        assert_eq!(timestamp_note_route(&item), "/watch/abc?timestamp=90");
        assert_eq!(timestamp_note_url(&item), "https://youtu.be/abc?t=90");
        assert_eq!(
            format_timestamp_note(&item),
            "- [1:30](https://youtu.be/abc?t=90) look here"
        );
        item.external_url = "https://example.com/v?x=1".to_owned();
        assert_eq!(timestamp_note_url(&item), "https://example.com/v?x=1&t=90");
        // The route encodes the target, so its own query cannot
        // swallow the timestamp.
        assert_eq!(
            timestamp_note_route(&item),
            "/external-media?url=https%3A%2F%2Fexample.com%2Fv%3Fx%3D1&timestamp=90"
        );
        // Unsafe external targets never reach a share or export.
        for evil in [
            "javascript:alert(1)",
            "data:text/html;base64,PHNjcmlwdD4=",
            "https://user:secret@example.com/v",
            " java\tscript:alert(1)",
        ] {
            item.external_url = evil.to_owned();
            assert_eq!(
                timestamp_note_url(&item),
                "https://youtu.be/abc?t=90",
                "{evil}"
            );
            assert_eq!(
                timestamp_note_route(&item),
                "/watch/abc?timestamp=90",
                "{evil}"
            );
            assert!(
                !format_timestamp_note(&item).contains("javascript:"),
                "{evil}"
            );
        }
        // Normalizing clears them and drops notes pointing nowhere.
        let notes = normalize_timestamp_notes(&json!([
            {"id": "1", "videoId": "a", "externalUrl": "javascript:alert(1)",
             "thumbnail": "javascript:alert(1)", "seconds": 5, "text": "x",
             "createdAt": 1, "updatedAt": 1},
            {"id": "2", "videoId": "", "externalUrl": "javascript:alert(1)",
             "seconds": 5, "text": "x", "createdAt": 1, "updatedAt": 1},
            {"id": "3", "videoId": "", "externalUrl": "https://example.com/v?a=1&b=2",
             "seconds": 5, "text": "x", "createdAt": 1, "updatedAt": 1},
            {"id": "4", "videoId": "a", "seconds": i64::MAX, "text": "x",
             "createdAt": 1, "updatedAt": 1}
        ]));
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].external_url, "");
        assert_eq!(notes[0].thumbnail, "");
        assert_eq!(notes[1].external_url, "https://example.com/v?a=1&b=2");
    }

    #[test]
    fn notes_create_caps_and_fragment_url() {
        // A created note round-trips through normalize, text
        // trims and caps, and a note pointing nowhere is refused.
        let created = create_timestamp_note(TimestampNote {
            id: "n1".to_owned(),
            video_id: "abc".to_owned(),
            title: "Title".to_owned(),
            channel_name: "Chan".to_owned(),
            thumbnail: "https://img/x.jpg".to_owned(),
            seconds: -5,
            text: "  hello  ".to_owned(),
            created_at_ms: 1_700_000_000_000,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(created.seconds, 0);
        assert_eq!(created.text, "hello");
        assert_eq!(created.thumbnail, "");
        assert!(create_timestamp_note(TimestampNote {
            id: "n2".to_owned(),
            external_url: "javascript:alert(1)".to_owned(),
            ..Default::default()
        })
        .is_none());
        assert!(create_timestamp_note(TimestampNote {
            video_id: "abc".to_owned(),
            ..Default::default()
        })
        .is_none());

        // Import caps: overlong text cuts to the prompt limit, a
        // stamp past the horizon drops the note.
        let notes = normalize_timestamp_notes(&json!([
            {"id": "1", "videoId": "a", "seconds": 5,
             "text": "x".repeat(6000), "createdAt": 1, "updatedAt": 1},
            {"id": "2", "videoId": "a", "seconds": 5, "text": "future",
             "createdAt": i64::MAX, "updatedAt": 1}
        ]));
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].text.chars().count(), TIMESTAMP_NOTE_MAX_CHARS);

        // `t=` lands in the query before the fragment and
        // replaces an existing one instead of doubling it.
        let mut item = note("1", "abc", 90, "x", 1);
        item.external_url = "https://example.com/v?t=3&x=1#part".to_owned();
        assert_eq!(
            timestamp_note_url(&item),
            "https://example.com/v?x=1&t=90#part"
        );
        item.external_url = "https://example.com/v#part".to_owned();
        assert_eq!(timestamp_note_url(&item), "https://example.com/v?t=90#part");
    }

    #[test]
    fn youtube_live_chat_appends_caps_and_removes() {
        use opentubex_core::live_chat_message_text::{ParsedLiveChatAuthor, ParsedLiveChatComment};
        use opentubex_core::live_chat_removal::LiveChatRemoval;
        let comment = |id: &str, author: &str, text: &str| ParsedLiveChatComment {
            id: id.to_owned(),
            timestamp_text: String::new(),
            message: text.to_owned(),
            translation_text: String::new(),
            translatable: false,
            author: ParsedLiveChatAuthor {
                id: author.to_owned(),
                name: author.to_owned(),
                thumbnail_url: String::new(),
                is_owner: false,
                is_moderator: false,
                is_verified: false,
                is_member: false,
            },
            badge: None,
            super_chat: None,
        };
        let mut messages = Vec::new();
        append_youtube_live_chat(
            &mut messages,
            vec![
                comment("1", "ann", "hi"),
                comment("1", "ann", "replay"),
                comment("", "ann", "no id"),
                comment("2", "bob", "spam"),
                comment("3", "bob", "more spam"),
            ],
        );
        assert_eq!(messages.len(), 3);
        // Deleted-state removal replaces the text in place.
        apply_youtube_live_chat_removal(
            &mut messages,
            &LiveChatRemoval {
                item_id: Some("2".to_owned()),
                author_id: None,
                deleted_message: Some("[message deleted]".to_owned()),
            },
        );
        assert_eq!(messages[1].message, "[message deleted]");
        // Plain removal by author takes the row out.
        apply_youtube_live_chat_removal(
            &mut messages,
            &LiveChatRemoval {
                item_id: None,
                author_id: Some("bob".to_owned()),
                deleted_message: None,
            },
        );
        assert_eq!(messages.len(), 1);
        // The row cap drops the oldest.
        let many: Vec<_> = (0..200)
            .map(|n| comment(&format!("m{n}"), "ann", "x"))
            .collect();
        append_youtube_live_chat(&mut messages, many);
        assert_eq!(
            messages.len(),
            opentubex_core::live_chat_burst::MAX_LIVE_CHAT_ROWS
        );
        assert_eq!(messages[0].id, "m50");
    }

    #[test]
    fn youtube_live_chat_replay_parses_offsets_and_hides() {
        // Availability: replay answers to hideLiveChatReplay
        // alone, live/upcoming to hideLiveChat.
        assert!(youtube_live_chat_available(true, false, false, true, false));
        assert!(!youtube_live_chat_available(true, true, true, false, true));
        assert!(youtube_live_chat_available(false, false, true, false, true));
        assert!(youtube_live_chat_available(
            false, true, false, false, false
        ));
        assert!(!youtube_live_chat_available(false, true, true, true, false));
        assert!(!youtube_live_chat_available(
            false, false, false, false, false
        ));

        let doc = json!({
            "continuationContents": {"liveChatContinuation": {
                "continuations": [{"liveChatReplayContinuationData": {
                    "continuation": "tok-1_2", "timeUntilLastMessageMsec": 4000
                }}],
                "actions": [
                    {"replayChatItemAction": {
                        "videoOffsetTimeMsec": "1500",
                        "actions": [{"addChatItemAction": {"item": {
                            "liveChatTextMessageRenderer": {
                                "id": "m1",
                                "timestampText": {"simpleText": "0:01"},
                                "authorName": {"simpleText": "ann"},
                                "authorExternalChannelId": "chan",
                                "message": {"runs": [{"text": "hi "},
                                    {"emoji": {"shortcuts": [":wave:"]}}]}
                            }
                        }}}]
                    }},
                    {"replayChatItemAction": {
                        "videoOffsetTimeMsec": "9000",
                        "actions": [
                            {"addChatItemAction": {"item": {
                                "liveChatPaidMessageRenderer": {
                                    "id": "m2",
                                    "authorName": {"simpleText": "bob"},
                                    "authorExternalChannelId": "other",
                                    "authorBadges": [{"liveChatAuthorBadgeRenderer": {
                                        "icon": {"iconType": "MODERATOR"}}}],
                                    "purchaseAmountText": {"simpleText": "$5.00"},
                                    "message": {"simpleText": "thanks"}
                                }
                            }}},
                            {"removeChatItemAction": {"targetItemId": "m1"}},
                            {"addChatItemAction": {"item": {
                                "liveChatTextMessageRenderer": {"message": {"simpleText": "no id"}}
                            }}}
                        ]
                    }},
                    {"addChatItemAction": {"item": {}}}
                ]
            }}
        });
        let page = parse_youtube_live_chat_replay(&doc, "chan", false);
        assert_eq!(page.continuation.as_deref(), Some("tok-1_2"));
        assert_eq!(page.fetched_until_ms, 9000.0);
        assert_eq!(page.events.len(), 3);
        assert_eq!(page.events[0].offset_ms(), 1500.0);
        match &page.events[0] {
            YoutubeLiveChatReplayEvent::Add { comment, .. } => {
                assert_eq!(comment.message, "hi :wave:");
                assert_eq!(comment.timestamp_text, "0:01");
                assert!(comment.author.is_owner);
            }
            other => panic!("expected add, got {other:?}"),
        }
        match &page.events[1] {
            YoutubeLiveChatReplayEvent::Add { comment, .. } => {
                assert!(comment.author.is_moderator);
                assert_eq!(
                    comment.super_chat.as_ref().map(|chat| chat.amount.as_str()),
                    Some("$5.00")
                );
            }
            other => panic!("expected add, got {other:?}"),
        }
        match &page.events[2] {
            YoutubeLiveChatReplayEvent::Remove { offset_ms, removal } => {
                assert_eq!(*offset_ms, 9000.0);
                assert_eq!(removal.item_id.as_deref(), Some("m1"));
            }
            other => panic!("expected removal, got {other:?}"),
        }

        // hideLiveChatReplay: empty page, no continuation to poll.
        let hidden = parse_youtube_live_chat_replay(&doc, "chan", true);
        assert_eq!(hidden, YoutubeLiveChatReplayPage::default());

        // A smuggled continuation and a shapeless document both
        // end the replay instead of handing on a token.
        let bad = json!({"continuationContents": {"liveChatContinuation": {
            "continuations": [{"liveChatReplayContinuationData": {"continuation": "a b"}}],
            "actions": []
        }}});
        assert_eq!(
            parse_youtube_live_chat_replay(&bad, "chan", false).continuation,
            None
        );
        assert_eq!(
            parse_youtube_live_chat_replay(&json!({}), "chan", false),
            YoutubeLiveChatReplayPage::default()
        );
    }

    #[test]
    fn post_parses_content_shapes() {
        let post = PostInfo::from_value(&json!({
            "postId": "p1", "author": "Chan", "authorId": "c1",
            "authorThumbnails": [{"url": "https://img/a.jpg"}],
            "postContent": {"type": "multiImage", "content": [
                {"url": "https://img/1.jpg"}, {"url": "https://img/2.jpg"}]},
            "text": "Hello", "likeCount": 1200, "commentCount": 34
        }));
        assert_eq!(post.author_thumbnail, "https://img/a.jpg");
        assert_eq!(post.image_urls.len(), 2);
        assert_eq!(post.attachment_kind, "multiImage");
        assert_eq!(post.like_count, Some(1200));
        let video_post = PostInfo::from_value(&json!({
            "postId": "p2",
            "postContent": {"type": "video",
                            "content": {"videoId": "v1", "title": "Clip"}}
        }));
        assert_eq!(video_post.video.unwrap().video_id, "v1");
    }

    #[test]
    fn profiles_main_first_avatar_and_filter() {
        let profiles = profiles_from_value(&json!([
            {"_id": "p1", "name": "Kids", "bgColor": "#000", "textColor": "#fff",
             "icon": {"type": "emoji", "value": "K"},
             "subscriptions": [{"id": "c1", "name": "Alpha"}, {"id": "c2", "name": "Beta"}]},
            {"_id": "allChannels", "name": "Main"}
        ]));
        assert!(profiles[0].is_main());
        assert_eq!(profiles[0].avatar_text(), "M");
        assert_eq!(profiles[1].avatar_text(), "K");
        assert_eq!(filter_profile_subscriptions(&profiles[1], "alp").len(), 1);
        assert_eq!(filter_profile_subscriptions(&profiles[1], "").len(), 2);
    }

    #[test]
    fn extra_parsers_clean_cap_and_gate_untrusted_fields() {
        // Profile colors land in an inline style: only editor
        // shapes survive, an appended declaration does not.
        let profiles = profiles_from_value(&json!([
            {"_id": "p1", "name": "A\u{202e}B", "bgColor": "red;background-image:url(https://evil.example/x)",
             "textColor": "var(--text-with-main-color)",
             "subscriptions": [
                 {"id": "c1", "name": "One", "thumbnail": "https://user:pass@img.example/a.jpg"},
                 {"id": "c1", "name": "Dupe"},
                 {"id": "c2", "name": "Two", "thumbnail": "//img.example/b.jpg"}]},
            {"_id": "p1", "name": "Dupe profile"}
        ]));
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "AB");
        assert_eq!(profiles[0].bg_color, "");
        assert_eq!(profiles[0].text_color, "var(--text-with-main-color)");
        assert_eq!(profiles[0].subscriptions.len(), 2);
        assert_eq!(profiles[0].subscriptions[0].thumbnail, "");
        assert_eq!(
            profiles[0].subscriptions[1].thumbnail,
            "https://img.example/b.jpg"
        );
        // The About commit lands in an href path: hex only.
        let about = AboutInfo::from_value(&json!({
            "version": "1.0.0-nightly-1", "commit": "../../issues",
            "runtimes": [{"name": "Electron", "version": "1"}]
        }));
        assert_eq!(about.commit, "");
        assert_eq!(about.runtimes.len(), 1);
        // Removed/channel-search rows: bidi drops, duplicate and
        // overlong ids drop whole, the day filter cannot overflow.
        let removed = removed_videos_from_value(&json!([
            {"videoId": "v1", "title": "T\u{202e}x", "detectedAt": 5},
            {"videoId": "v1", "title": "Dupe"},
            {"videoId": "x".repeat(600), "title": "Long id"}
        ]));
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].title, "Tx");
        assert_eq!(
            filter_removed_videos(&removed, "", "", i64::MAX, i64::MIN).len(),
            1
        );
        let rows = channel_search_results_from_value(&json!([
            {"videoId": "v1", "title": "T\u{202e}x", "author": "A".repeat(600)}
        ]));
        assert_eq!(rows[0].title, "Tx");
        assert_eq!(rows[0].author.chars().count(), 500);
        // Discovery labels clean and cap; an overlong receiver id
        // the shell command would refuse never lists.
        let found = cast_discovery_options(&json!([
            {"id": "r1", "name": "Bed\u{202e}room"},
            {"id": "x".repeat(200), "name": "Long"}
        ]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "Bedroom");
    }

    #[test]
    fn community_page_reads_raw_and_parsed_docs() {
        let raw = community_page_from_value(&json!({
            "continuation": "tok",
            "comments": [
                {"commentId": "p1", "author": "Chan", "authorId": "c1",
                 "contentHtml": "Hello <b>world</b><br>again &amp; more",
                 "publishedText": "2 days ago", "likeCount": 12, "replyCount": 3,
                 "attachment": {"type": "multiImage", "images": [
                     [{"url": "https://img/1.jpg"}, {"url": "https://img/1s.jpg"}],
                     [{"url": "https://img/2.jpg"}]]}},
                {"commentId": "p1", "contentHtml": "duplicate"},
                {"contentHtml": "no id"},
                {"commentId": "p2", "contentHtml": "clip",
                 "attachment": {"type": "video", "videoId": "v1", "title": "Clip"}}
            ]
        }));
        assert_eq!(raw.continuation.as_deref(), Some("tok"));
        assert_eq!(raw.posts.len(), 2);
        assert_eq!(raw.posts[0].text, "Hello world\nagain & more");
        assert_eq!(raw.posts[0].comment_count, Some(3));
        assert_eq!(
            raw.posts[0].image_urls,
            ["https://img/1.jpg", "https://img/2.jpg"]
        );
        assert_eq!(raw.posts[1].video.as_ref().unwrap().video_id, "v1");

        let parsed = community_page_from_value(&json!({"posts": [
            {"postId": "p3", "postText": "<p>Parsed</p>", "voteCount": 7,
             "postContent": {"type": "image", "content": [{"url": "https://img/3.jpg"}]}}
        ]}));
        assert_eq!(parsed.continuation, None);
        assert_eq!(parsed.posts[0].text, "Parsed");
        assert_eq!(parsed.posts[0].like_count, Some(7));
        assert!(community_page_from_value(&json!(null)).posts.is_empty());
        assert_eq!(strip_post_html("a<script>x</script>"), "a");
        // Single-pass decode, numeric entities, script/style
        // bodies and quoted-attribute `>` never leak as text.
        assert_eq!(strip_post_html("&amp;lt;b&amp;gt;"), "&lt;b&gt;");
        assert_eq!(strip_post_html("&#65;&#x42;&#x1F600;"), "AB\u{1F600}");
        assert_eq!(
            strip_post_html("a<style>.x{}</style>b<script>var x=1;</script>c"),
            "abc"
        );
        assert_eq!(
            strip_post_html("<a title=\"2 > 1\">link</a> &unknown; a < b"),
            "link &unknown; a < b"
        );
        assert_eq!(strip_post_html("x<!-- hidden -->y"), "xy");
        assert_eq!(strip_post_html("&#0;&#xD800;"), "\u{fffd}\u{fffd}");
    }

    #[test]
    fn community_filter_matches_text_and_author() {
        let page = community_page_from_value(&json!([
            {"postId": "p1", "author": "Chan", "text": "Rust release"},
            {"postId": "p2", "author": "Other", "text": "Cooking"}
        ]));
        assert_eq!(filter_community_posts(&page.posts, " RUST ").len(), 1);
        assert_eq!(
            filter_community_posts(&page.posts, "other")[0].post_id,
            "p2"
        );
        assert_eq!(filter_community_posts(&page.posts, "").len(), 2);
        assert!(filter_community_posts(&page.posts, "zzz").is_empty());
    }

    #[test]
    fn post_drops_untrusted_counts_images_and_keeps_metadata() {
        let comment = PostInfo::from_value(&json!({
            "commentId": "k1", "author": "Chan", "contentHtml": "hi",
            "authorThumbnails": [{"url": "javascript:alert(1)"},
                                 {"url": "//yt3.example/a.jpg"}],
            "likeCount": -5, "isPinned": true, "isEdited": true,
            "authorIsChannelOwner": true, "verified": true,
            "creatorHeart": {"creatorThumbnail": "https://img/h.jpg"},
            "replies": {"replyCount": 4, "continuation": "tok-1"},
            "imageUrls": ["data:image/svg+xml,x", "https://img/1.jpg",
                          "https://img/1.jpg", "/relative.jpg"]
        }));
        assert_eq!(comment.like_count, None);
        assert_eq!(comment.comment_count, Some(4));
        assert_eq!(comment.reply_token.as_deref(), Some("tok-1"));
        assert!(comment.is_pinned && comment.is_edited && comment.is_owner);
        assert!(comment.is_hearted && comment.is_verified);
        assert_eq!(comment.author_thumbnail, "https://yt3.example/a.jpg");
        assert_eq!(comment.image_urls, ["https://img/1.jpg"]);

        let huge = PostInfo::from_value(&json!({
            "postId": "p9", "likeCount": 9_000_000_000_000_000_i64,
            "commentCount": "12"
        }));
        assert_eq!(huge.like_count, None);
        assert_eq!(huge.comment_count, Some(12));
    }

    #[test]
    fn post_attachment_lines_cover_poll_quiz_playlist_error() {
        let poll = PostInfo::from_value(&json!({
            "commentId": "p1", "contentHtml": "vote",
            "attachment": {"type": "poll", "totalVotes": 30, "choices": [
                {"text": "Cats"}, {"text": "Dogs &amp; co"}]}
        }));
        assert_eq!(poll.attachment_kind, "poll");
        assert_eq!(poll.attachment_lines, ["Cats", "Dogs & co"]);
        assert_eq!(poll.total_votes, Some(30));

        let quiz = PostInfo::from_value(&json!({
            "postId": "p2",
            "postContent": {"type": "quiz", "totalVotes": -1, "content": [
                {"text": "2+2?", "isCorrect": true}]}
        }));
        assert_eq!(quiz.attachment_lines, ["2+2?"]);
        assert_eq!(quiz.total_votes, None);

        let playlist = PostInfo::from_value(&json!({
            "commentId": "p3",
            "attachment": {"type": "playlist", "title": "Mix", "playlistId": "PL1"}
        }));
        assert_eq!(playlist.attachment_lines, ["Mix"]);

        let error = PostInfo::from_value(&json!({
            "postId": "p4",
            "postContent": {"type": "error", "message": "Private video"}
        }));
        assert_eq!(error.attachment_lines, ["Private video"]);
    }

    #[test]
    fn post_hardening_caps_bidi_counts_and_image_authority() {
        // `</scriptx>` does not close a script body, uppercase
        // close tags do, and bidi overrides drop raw or decoded.
        assert_eq!(strip_post_html("a<script>x</scriptx>y</SCRIPT>b"), "ab");
        assert_eq!(strip_post_html("a\u{202e}b&#x202e;c"), "abc");
        // A run of bare '&' with no ';' stays literal text.
        assert_eq!(strip_post_html("&&&&"), "&&&&");

        let post = PostInfo::from_value(&json!({
            "postId": "p1",
            "author": format!("Chan\u{202e}{}", "x".repeat(400)),
            "text": "y".repeat(40_000),
            "likeCount": -5, "voteCount": 42,
            "commentCount": 9_000_000_000_000_000_i64, "replyCount": 7,
            "authorThumbnails": [{"url": "https://user:pass@img.example/a.jpg"},
                                 {"url": "https://"},
                                 {"url": "https:///path.jpg"},
                                 {"url": "//img.example/b.jpg"}],
            "imageUrls": ["https://user@img.example/1.jpg"],
            "replies": {"continuation": "tok with spaces"}
        }));
        assert_eq!(post.author.chars().count(), 255);
        assert!(!post.author.contains('\u{202e}'));
        assert_eq!(post.text.chars().count(), 32_768);
        // Broken first spellings do not shadow valid fallbacks.
        assert_eq!(post.like_count, Some(42));
        assert_eq!(post.comment_count, Some(7));
        assert_eq!(post.author_thumbnail, "https://img.example/b.jpg");
        assert!(post.image_urls.is_empty());
        assert_eq!(post.reply_token, None);

        // Continuation tokens cap like reply tokens, and the
        // post list caps instead of mounting unbounded cards.
        let page = community_page_from_value(&json!({
            "continuation": "t".repeat(5000),
            "comments": [{"commentId": "p1", "contentHtml": "hi"}]
        }));
        assert_eq!(page.continuation, None);
        assert_eq!(page.posts.len(), 1);
        let many: Vec<Value> = (0..2100)
            .map(|index| json!({"commentId": format!("p{index}"), "contentHtml": "hi"}))
            .collect();
        assert_eq!(
            community_page_from_value(&Value::Array(many)).posts.len(),
            2000
        );
    }

    #[test]
    fn post_whitespace_spellings_do_not_shadow_fallbacks() {
        let post = PostInfo::from_value(&json!({
            "postId": " ", "commentId": " k1 ", "author": "  Chan  ",
            "authorId": " c1 ", "text": "   ",
            "contentHtml": "real body", "publishedTime": " ",
            "publishedText": "2 days ago", "creatorHeart": false,
            "authorThumbnails": [{"url": "https://img.example:bad/a.jpg"},
                                 {"url": "https://img.example/a.jpg"}],
            "postContent": {"type": " poll "},
            "attachment": {"choices": [{"text": "Cats"}]}
        }));
        assert_eq!(post.post_id, "k1");
        assert_eq!(post.author, "Chan");
        assert_eq!(post.author_id, "c1");
        assert_eq!(post.text, "real body");
        assert_eq!(post.published_text, "2 days ago");
        assert!(!post.is_hearted);
        assert_eq!(post.author_thumbnail, "https://img.example/a.jpg");
        assert_eq!(post.attachment_kind, "poll");
        assert_eq!(post.attachment_lines, ["Cats"]);

        // Leading bulk cannot eat the body cap, and a blank
        // inner video id cannot shadow the attachment video.
        let padded = PostInfo::from_value(&json!({
            "postId": "p1", "text": format!("{}real", " ".repeat(40_000)),
            "postContent": {"type": "video", "content": {"videoId": " "}},
            "attachment": {"type": "video", "videoId": "v9", "title": "Clip"}
        }));
        assert_eq!(padded.text, "real");
        assert_eq!(padded.video.unwrap().video_id, "v9");

        // Id-less `comments` rows do not shadow `posts`, and
        // dedupe compares trimmed ids.
        let page = community_page_from_value(&json!({
            "comments": [{"commentId": " "}, {"commentId": "a b"}],
            "posts": [{"postId": " p1 ", "text": "hi"},
                      {"postId": "p1", "text": "duplicate"}]
        }));
        assert_eq!(page.posts.len(), 1);
        assert_eq!(page.posts[0].post_id, "p1");
        assert_eq!(page.posts[0].text, "hi");
    }

    #[test]
    fn channel_search_classifies_invidious_rows() {
        let rows = channel_search_results_from_value(&json!([
            {"type": "video", "videoId": "v1", "title": "Long", "lengthSeconds": 600,
             "published": 100},
            {"type": "video", "videoId": "v2", "title": "Short", "lengthSeconds": 180,
             "published": 300},
            {"type": "video", "videoId": "v3", "title": "Live", "lengthSeconds": 0,
             "liveNow": true},
            {"type": "video", "videoId": "v4", "title": "Soon", "isUpcoming": true},
            {"type": "playlist", "playlistId": "pl1", "title": "List", "videoCount": 9},
            {"type": "video", "videoId": "v5", "title": "Saved",
             "channelSearchResultType": "unlisted", "lengthSeconds": 60},
            {"type": "video", "videoId": "v1", "title": "Long again"},
            {"type": "video", "videoId": "v2", "title": "Short as video", "lengthSeconds": 600},
            {"type": "playlist", "playlistId": "v2", "title": "Same id playlist"},
            {"type": "channel", "authorId": "c1", "title": "Chan"},
            {"type": "video", "title": "No id"}
        ]));
        let kinds: Vec<&str> = rows.iter().map(|row| row.kind.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "videos",
                "shorts",
                "live",
                "live",
                "playlists",
                "unlisted",
                "playlists"
            ]
        );
        assert_eq!(rows[4].video_count, Some(9));
        assert!(channel_search_results_from_value(&json!(null)).is_empty());
        let wrapped = channel_search_results_from_value(
            &json!({"videos": [{"videoId": "v9", "title": "Yattee", "lengthSeconds": 999}]}),
        );
        assert_eq!(wrapped[0].kind, "videos");
    }

    #[test]
    fn channel_search_trims_and_normalizes_published() {
        let rows = channel_search_results_from_value(&json!([
            {"videoId": " ", "title": "Blank id", "lengthSeconds": 600},
            {"videoId": "v1", "title": "  ", "lengthSeconds": 600},
            {"type": " Playlist ", "playlistId": " pl1 ", "title": " List ",
             "videoCount": -2},
            {"videoId": "v2", "title": "Seconds", "lengthSeconds": -9,
             "published": 1_700_000_000},
            {"videoId": "v3", "title": "Millis", "lengthSeconds": 600,
             "published": 1_600_000_000_000i64,
             "channelSearchResultType": " Videos "}
        ]));
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["pl1", "v2", "v3"]
        );
        assert_eq!(rows[0].kind, "playlists");
        assert_eq!(rows[0].video_count, None);
        assert_eq!(rows[1].length_seconds, 0);
        assert_eq!(rows[1].published_ms, Some(1_700_000_000_000));
        // Mixed units sort by date: seconds row is the newer one.
        let newest = sort_channel_search_results(rows, "newest");
        assert_eq!(newest[0].id, "v2");
        assert_eq!(newest[1].id, "v3");
    }

    #[test]
    fn channel_search_filters_and_sort() {
        let rows = channel_search_results_from_value(&json!([
            {"videoId": "v1", "title": "Old", "lengthSeconds": 600, "published": 100},
            {"videoId": "v2", "title": "New short", "lengthSeconds": 30, "published": 300},
            {"playlistId": "pl1", "title": "List", "type": "playlist"}
        ]));
        assert_eq!(normalize_channel_search_filter("bogus"), "all");
        assert_eq!(filter_channel_search_results(&rows, "shorts").len(), 1);
        assert_eq!(filter_channel_search_results(&rows, "bogus").len(), 3);
        // Tabs decide the offered filters; unlisted needs such a row.
        let tabs = vec!["videos".to_owned(), "playlists".to_owned()];
        assert_eq!(
            available_channel_search_filters(&rows, &tabs),
            ["all", "videos", "playlists"]
        );
        assert_eq!(
            available_channel_search_filters(&rows, &[]),
            ["all", "videos", "shorts", "playlists"]
        );
        let newest = sort_channel_search_results(rows.clone(), "newest");
        assert_eq!(
            newest.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["v2", "v1", "pl1"]
        );
        let oldest = sort_channel_search_results(rows.clone(), "oldest");
        assert_eq!(
            oldest.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["v1", "v2", "pl1"]
        );
        assert_eq!(sort_channel_search_results(rows, "relevance")[0].id, "v1");
    }

    #[test]
    fn panel_status_error_wins_over_loading() {
        assert_eq!(panel_feed_status(false, None), FeedStatus::Ready);
        assert_eq!(panel_feed_status(true, None), FeedStatus::Loading);
        assert_eq!(panel_feed_status(true, Some("  ")), FeedStatus::Loading);
        assert_eq!(
            panel_feed_status(true, Some(" boom ")),
            FeedStatus::Error("boom".to_owned())
        );
        assert_eq!(
            panel_feed_status(false, Some("boom")),
            FeedStatus::Error("boom".to_owned())
        );
    }

    #[test]
    fn channel_search_submit_remote_or_local() {
        // With a callback the trimmed query goes to the shell, even
        // empty, so it can fetch or clear; without one it stays a
        // local filter.
        assert_eq!(
            channel_search_submit("  rust  ", true),
            ChannelSearchSubmit::Remote("rust".to_owned())
        );
        assert_eq!(
            channel_search_submit("   ", true),
            ChannelSearchSubmit::Remote(String::new())
        );
        assert_eq!(
            channel_search_submit("  rust  ", false),
            ChannelSearchSubmit::Local("rust".to_owned())
        );
    }

    #[test]
    fn channel_search_panel_results_remote_untouched_local_filtered() {
        let rows = channel_search_results_from_value(&json!([
            {"videoId": "v1", "title": "Rust release", "author": "Chan",
             "lengthSeconds": 600},
            {"videoId": "v2", "title": "Cooking", "author": "Rust Kitchen",
             "lengthSeconds": 600},
            {"videoId": "v3", "title": "Travel", "author": "Other",
             "lengthSeconds": 600}
        ]));
        // Remote: props pass through even when they do not match
        // the query text, because the shell already searched.
        assert_eq!(channel_search_panel_results(&rows, "zzz", true).len(), 3);
        // Local fallback: title or author, case-insensitive.
        let local = channel_search_panel_results(&rows, " RUST ", false);
        assert_eq!(
            local.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["v1", "v2"]
        );
        assert_eq!(channel_search_panel_results(&rows, "", false).len(), 3);
        assert!(filter_channel_search_by_query(&rows, "zzz").is_empty());
    }

    #[test]
    fn external_playback_embeds_per_platform() {
        let play = |platform: &str, url: &str| {
            external_playback(platform, url, "", "yt.example.org", false, 0.0)
        };
        let embed = |src: &str| ExternalPlayback::Embed {
            src: src.to_owned(),
        };
        // Twitch live, VOD and clip all need the parent host.
        assert_eq!(
            play("twitch", "https://www.twitch.tv/Some_Streamer"),
            embed("https://player.twitch.tv/?channel=some_streamer&parent=yt.example.org&autoplay=false")
        );
        assert_eq!(
            external_playback(
                "twitch",
                "https://www.twitch.tv/videos/123456",
                "",
                "yt.example.org",
                false,
                3723.0
            ),
            embed("https://player.twitch.tv/?video=123456&parent=yt.example.org&autoplay=false&time=1h2m3s")
        );
        assert_eq!(
            play("twitch", "https://clips.twitch.tv/SomeClip-123"),
            embed("https://clips.twitch.tv/embed?clip=SomeClip-123&parent=yt.example.org&autoplay=false")
        );
        // Without a usable parent the embed cannot load: say so.
        assert_eq!(
            external_playback(
                "twitch",
                "https://www.twitch.tv/some_streamer",
                "",
                "",
                false,
                0.0
            ),
            ExternalPlayback::Unsupported
        );
        // The legacy Dailymotion embed was sunset in Feb 2026
        // and answers 403 without the owner's Player ID, so
        // playback is unsupported until Zan supplies one.
        assert_eq!(
            play(
                "dailymotion",
                "https://www.dailymotion.com/video/x8abcde_some-title"
            ),
            ExternalPlayback::Unsupported
        );
        assert_eq!(
            play("bilibili", "https://www.bilibili.com/video/BV1xx411c7mD"),
            embed("https://player.bilibili.com/player.html?bvid=BV1xx411c7mD&autoplay=0")
        );
        assert_eq!(
            play("soundcloud", "https://soundcloud.com/artist-name/track-name"),
            embed("https://w.soundcloud.com/player/?url=https%3A%2F%2Fsoundcloud.com%2Fartist-name%2Ftrack-name&auto_play=false")
        );
        assert_eq!(
            play("odysee", "https://odysee.com/@channel:1/video-name:2"),
            embed("https://odysee.com/$/embed/@channel:1/video-name:2")
        );
        assert_eq!(
            play(
                "peertube",
                "https://videos.example.org/w/12345678-1234-1234-1234-123456789abc"
            ),
            embed("https://videos.example.org/videos/embed/12345678-1234-1234-1234-123456789abc")
        );
        assert_eq!(
            play("rumble", "https://rumble.com/embed/v123abc/"),
            embed("https://rumble.com/embed/v123abc/")
        );
    }

    #[test]
    fn external_playback_native_and_honest_fallback() {
        // A shell-resolved stream wins over the page embed, as the
        // yt-dlp source does in ExternalMedia.vue.
        assert_eq!(
            external_playback(
                "twitch",
                "https://www.twitch.tv/some_streamer",
                "https://cdn.example.org/live.m3u8",
                "yt.example.org",
                false,
                90.0
            ),
            ExternalPlayback::Native {
                src: "https://cdn.example.org/live.m3u8#t=90".to_owned(),
                audio: false
            }
        );
        assert_eq!(
            external_playback("", "https://example.org/song.mp3", "", "", false, 0.0),
            ExternalPlayback::Native {
                src: "https://example.org/song.mp3".to_owned(),
                audio: true
            }
        );
        // Page shapes that cannot name an embed stay unsupported
        // rather than guessing an ID: Rumble watch slug, Bilibili
        // live room, media.ccc.de talk, unknown sites, bad input.
        for (platform, url) in [
            ("rumble", "https://rumble.com/v123abc-some-title.html"),
            ("bilibili", "https://live.bilibili.com/12345"),
            ("mediaccc", "https://media.ccc.de/v/38c3-some-talk"),
            ("", "https://example.org/watch?v=1"),
            ("twitch", "https://www.twitch.tv/directory"),
            ("soundcloud", "https://soundcloud.com/discover"),
            ("", "javascript:alert(1)"),
            ("", "https://user:pass@example.org/video.mp4"),
            ("", ""),
        ] {
            assert_eq!(
                external_playback(platform, url, "", "yt.example.org", false, 0.0),
                ExternalPlayback::Unsupported,
                "{url}"
            );
        }
        // A PeerTube /w/ shape on an unknown platform claim is not
        // trusted: any host could serve that path.
        assert_eq!(
            external_playback(
                "",
                "https://videos.example.org/w/12345678-1234-1234-1234-123456789abc",
                "",
                "",
                false,
                0.0
            ),
            ExternalPlayback::Unsupported
        );
    }
}
