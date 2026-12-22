//! Remaining screens, phase 6: Trending, Popular, Hashtag, Stats,
//! About, Downloads, RemovedVideos, TimestampNotes, Post and
//! ProfileSettings.
//!
//! Sources are the matching files under `src/renderer/views/`, plus
//! `helpers/downloadFilters.js`, `helpers/timestampNotes.js`,
//! `helpers/watchStatsChannels.js`, `helpers/fileSize.js` and
//! `helpers/versionDisplay.js` where a view delegates its logic.
//! Models are local and parsed from `serde_json::Value` documents
//! shaped like the renderer objects; the shell supplies
//! storage/networking and these screens never fetch. Video lists
//! reuse [`VideoItem`] and `components::video_card`. Labels read
//! the active locale through `crate::i18n::tr`, with the English
//! string as fallback. Charts, menus, swipe actions
//! and windowed lists stay out until their shell state exists; the
//! numbers behind them are ported as pure functions.

use std::collections::{BTreeMap, HashSet};

use leptos::prelude::*;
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

/// Videos from a bare array or a `{videos|items|results: [...]}` doc,
/// dropping entries without an id and collapsing duplicate ids to
/// the first occurrence, feed order kept.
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
        .filter(|video| !video.video_id.is_empty() && seen.insert(video.video_id.clone()))
        .collect()
}

fn matches(query: &str, fields: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || fields
            .iter()
            .any(|field| field.to_lowercase().contains(&query))
}

/// `formatBytes` in `helpers/fileSize.js`: binary units, one decimal
/// below 10, none above.
pub fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".to_owned();
    }
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let index = ((bytes as f64).log(1024.0).floor() as usize).min(UNITS.len() - 1);
    let value = bytes as f64 / 1024f64.powi(index as i32);
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[index])
    } else {
        format!("{value:.0} {}", UNITS[index])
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

/// `2026-12-23` -> day count; anything else is `None`.
pub fn parse_date_key(key: &str) -> Option<i64> {
    let mut parts = key.split('-');
    let (year, month, day) = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

pub fn date_key(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn feed_body(videos: Vec<VideoItem>, status: &FeedStatus, empty: String) -> AnyView {
    if !videos.is_empty() {
        return view! { <VideoList videos=videos/> }.into_any();
    }
    match status {
        FeedStatus::Loading => {
            view! { <p role="status">{tr("Global.Loading", "Loading…")}</p> }.into_any()
        }
        FeedStatus::Error(message) => view! { <p role="alert">{message.clone()}</p> }.into_any(),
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

/// Trending: category tabs over the shell-supplied videos for the
/// selected tab. Switching tabs only reports through `on_tab`; the
/// shell refetches and passes the new list.
#[component]
pub fn Trending(
    #[prop(default = Vec::new())] videos: Vec<VideoItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(default = "gaming".to_owned())] tab: String,
    #[prop(optional)] on_tab: Option<Callback<String>>,
) -> impl IntoView {
    let (tab, set_tab) = signal(normalize_trending_tab(&tab).to_owned());
    view! {
        <section class="trendingPage">
            <h2>{tr("Trending.Trending", "Trending")}</h2>
            <div role="tablist" aria-label=tr("Trending.Trending Tabs", "Trending Tabs")>
                {TRENDING_TABS
                    .iter()
                    .map(|(id, label)| {
                        let label = trending_tab_label(id, label);
                        let id = id.to_string();
                        let active = id.clone();
                        let pressed = id.clone();
                        view! {
                            <button
                                role="tab"
                                class:selectedTab=move || tab.get() == active
                                aria-selected=move || (tab.get() == pressed).to_string()
                                on:click=move |_| {
                                    set_tab.set(id.clone());
                                    if let Some(on_tab) = on_tab {
                                        on_tab.run(id.clone());
                                    }
                                }
                            >
                                {label}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <div id="trendingPanel" role="tabpanel">
                {feed_body(
                    videos,
                    &status,
                    tr("Trending.No trending videos", "No trending videos"),
                )}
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
) -> impl IntoView {
    view! {
        <section class="popularPage">
            <h2>{tr("Most Popular", "Most Popular")}</h2>
            {feed_body(
                videos,
                &status,
                tr("Most Popular.No popular videos", "No popular videos"),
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
            video_count: number(counts, "videoCount"),
            channel_count: number(counts, "channelCount"),
            videos: videos_from_value(doc.get("videos").unwrap_or(&Value::Null)),
            shorts: videos_from_value(doc.get("shorts").unwrap_or(&Value::Null)),
            has_more: flag(doc, "hasMore"),
        }
    }
}

/// Route params arrive with or without the leading `#`.
pub fn normalize_hashtag(raw: &str) -> String {
    let tag = raw.trim().trim_start_matches('#').trim();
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

/// Hashtag page: heading, counts, Videos/Shorts tabs (Shorts only
/// when the shell supplied any), fetch-more for the active tab.
#[component]
pub fn Hashtag(
    info: HashtagInfo,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_fetch_more: Option<Callback<String>>,
) -> impl IntoView {
    let (tab, set_tab) = signal("videos".to_owned());
    let stats = hashtag_stats_text(&info);
    let has_shorts = !info.shorts.is_empty();
    let has_more = info.has_more;
    let (videos, shorts) = (info.videos, info.shorts);
    view! {
        <section class="hashtagPage">
            <h2>{info.tag}</h2>
            {(!stats.is_empty()).then(|| view! { <p class="hashtagStats">{stats}</p> })}
            <div role="tablist" aria-label=tr("Hashtag.Hashtag", "Hashtag")>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "videos").to_string()
                    on:click=move |_| set_tab.set("videos".to_owned())
                >
                    {tr("Global.Videos", "Videos")}
                </button>
                {has_shorts.then(|| {
                    view! {
                        <button
                            role="tab"
                            aria-selected=move || (tab.get() == "shorts").to_string()
                            on:click=move |_| set_tab.set("shorts".to_owned())
                        >
                            {tr("Global.Shorts", "Shorts")}
                        </button>
                    }
                })}
            </div>
            {move || {
                let items = if tab.get() == "shorts" {
                    shorts.clone()
                } else {
                    videos.clone()
                };
                feed_body(
                    items,
                    &status,
                    tr("Hashtag.No videos for this hashtag", "No videos for this hashtag"),
                )
            }}
            {has_more.then(|| {
                view! {
                    <button on:click=move |_| {
                        if let Some(on_fetch_more) = on_fetch_more {
                            on_fetch_more.run(tab.get());
                        }
                    }>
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

/// Reads `{watchSecondsByDate: {date: seconds}, watchChannelsByDate:
/// {date: [channel]}}` (the store shape) or `{days: [{date, seconds,
/// channels}]}`. Days come back sorted, seconds clamped at zero.
pub fn stats_from_value(doc: &Value) -> Vec<WatchDay> {
    let mut by_date: BTreeMap<String, WatchDay> = BTreeMap::new();
    let channel = |item: &Value| ChannelWatch {
        id: text(item, "id"),
        name: text(item, "name"),
        seconds: number(item, "seconds").unwrap_or(0).max(0),
        videos: array(item, "videos")
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        completed: array(item, "completed")
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    };
    if let Some(map) = doc.get("watchSecondsByDate").and_then(Value::as_object) {
        for (date, seconds) in map {
            if parse_date_key(date).is_some() {
                by_date.entry(date.clone()).or_default().date = date.clone();
                by_date.get_mut(date).unwrap().seconds = seconds.as_i64().unwrap_or(0).max(0);
            }
        }
    }
    if let Some(map) = doc.get("watchChannelsByDate").and_then(Value::as_object) {
        for (date, channels) in map {
            if parse_date_key(date).is_some() {
                let day = by_date.entry(date.clone()).or_insert_with(|| WatchDay {
                    date: date.clone(),
                    ..Default::default()
                });
                day.channels = channels
                    .as_array()
                    .map(|items| items.iter().map(&channel).collect())
                    .unwrap_or_default();
            }
        }
    }
    for item in array(doc, "days") {
        let date = text(item, "date");
        if parse_date_key(&date).is_some() {
            by_date.insert(
                date.clone(),
                WatchDay {
                    date,
                    seconds: number(item, "seconds").unwrap_or(0).max(0),
                    channels: array(item, "channels").iter().map(&channel).collect(),
                },
            );
        }
    }
    by_date.into_values().collect()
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
    let seconds_on = |wanted: i64| {
        days.iter()
            .filter(|day| parse_date_key(&day.date) == Some(wanted))
            .map(|day| day.seconds)
            .sum::<i64>()
    };
    let total: i64 = days.iter().map(|day| day.seconds.max(0)).sum();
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
            seconds: (0..7).map(|back| seconds_on(today - back)).sum(),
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
    let by_day: BTreeMap<i64, i64> = days
        .iter()
        .filter_map(|day| parse_date_key(&day.date).map(|key| (key, day.seconds.max(0))))
        .collect();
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
            points(
                months
                    .into_iter()
                    .map(|(y, m)| {
                        let seconds = by_day
                            .iter()
                            .filter(|(day, _)| {
                                let (dy, dm, _) = civil_from_days(**day);
                                (dy, dm) == (y, m)
                            })
                            .map(|(_, s)| *s)
                            .sum();
                        (format!("{y:04}-{m:02}"), seconds)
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
    let by_day: BTreeMap<i64, i64> = days
        .iter()
        .filter_map(|day| parse_date_key(&day.date).map(|key| (key, day.seconds.max(0))))
        .collect();
    points(
        (0..8)
            .map(|week| {
                let end = today - (7 - week) * 7;
                let seconds = (0..7)
                    .map(|back| by_day.get(&(end - back)).copied().unwrap_or(0))
                    .sum();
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
            let total = by_id.entry(entry.id.clone()).or_default();
            if !entry.name.is_empty() {
                total.0 = entry.name.clone();
            }
            total.1 += entry.seconds.max(0);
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
            <h2>{tr("Stats.Stats", "Stats")}</h2>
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
        Self {
            version: text(doc, "version"),
            commit: text(doc, "commit"),
            runtimes: array(doc, "runtimes")
                .iter()
                .map(|item| (text(item, "name"), text(item, "version")))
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
            <h2>{tr("About.App Name", "OpenTubeX")}</h2>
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadFile {
    pub title: String,
    pub author: String,
    pub extension: String,
    pub video_id: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Download {
    pub id: i64,
    pub title: String,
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
}

impl Download {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            id: number(doc, "id").unwrap_or(0),
            title: text(doc, "title"),
            status: text(doc, "status"),
            started: flag(doc, "started"),
            live: flag(doc, "live"),
            percent: doc.get("percent").and_then(Value::as_f64).unwrap_or(0.0),
            size_bytes: number(doc, "sizeBytes"),
            mode: text(doc, "mode"),
            destination: text(doc, "destination"),
            destinations: array(doc, "destinations")
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            files: array(doc, "files")
                .iter()
                .map(|file| DownloadFile {
                    title: text(file, "title"),
                    author: text(file, "author"),
                    extension: text(file, "extension"),
                    video_id: text(file, "videoId"),
                })
                .collect(),
            completed_at_ms: number(doc, "completedAt"),
            queue_position: number(doc, "queuePosition"),
            availability: text(doc, "availability"),
            error_message: text(doc, "errorMessage"),
            video_id: text(doc, "videoId"),
            playlist_id: text(doc, "playlistId"),
            has_retry_payload: doc.get("retryPayload").is_some_and(|v| !v.is_null()),
        }
    }

    pub fn progress_percent(&self) -> f64 {
        if self.percent.is_finite() {
            self.percent.clamp(0.0, 100.0)
        } else {
            0.0
        }
    }

    /// The one author shared by every file, else empty (DownloadRow).
    pub fn channel_name(&self) -> String {
        let mut authors: Vec<&str> = self
            .files
            .iter()
            .map(|file| file.author.as_str())
            .filter(|author| !author.is_empty())
            .collect();
        authors.sort_unstable();
        authors.dedup();
        if authors.len() == 1 {
            authors[0].to_owned()
        } else {
            String::new()
        }
    }
}

/// Downloads from an array or the store's `{id: download}` map,
/// newest id first either way.
pub fn downloads_from_value(doc: &Value) -> Vec<Download> {
    let mut downloads: Vec<Download> = match doc.as_array() {
        Some(items) => items.iter().map(Download::from_value).collect(),
        None => doc
            .as_object()
            .map(|map| map.values().map(Download::from_value).collect())
            .unwrap_or_default(),
    };
    downloads.sort_by_key(|download| std::cmp::Reverse(download.id));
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
/// active, an unstarted one queues; anything not listed is finished.
pub fn classify_download(download: &Download) -> DownloadSection {
    match download.status.as_str() {
        "preparing" | "downloading" | "processing" | "pausing" => DownloadSection::Active,
        "paused" if download.started => DownloadSection::Active,
        "queued" | "paused" => DownloadSection::Queued,
        "cancelled" => DownloadSection::Canceled,
        _ => DownloadSection::Finished,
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
    sections
        .queued
        .sort_by_key(|download| download.queue_position.unwrap_or(download.id));
    sections
}

/// `downloadFormats`: file extensions plus destination extensions,
/// lowercased and deduplicated.
pub fn download_formats(download: &Download) -> Vec<String> {
    let paths: Vec<&str> = if download.destinations.is_empty() {
        vec![download.destination.as_str()]
    } else {
        download.destinations.iter().map(String::as_str).collect()
    };
    let mut formats: Vec<String> = download
        .files
        .iter()
        .map(|file| file.extension.to_lowercase())
        .chain(paths.iter().filter_map(|path| {
            let clean = path.split(['?', '#']).next().unwrap_or(path);
            clean
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_lowercase())
                .filter(|ext| !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        }))
        .filter(|format| !format.is_empty())
        .collect();
    formats.sort();
    formats.dedup();
    formats
}

/// Start of the current week (Monday), month or year containing
/// `now_ms`, in UTC; the shell clock offset is not applied here.
pub fn download_period_start_ms(now_ms: i64, period: &str) -> i64 {
    let day = now_ms.div_euclid(86_400_000);
    let start_day = match period {
        // 1970-01-01 was a Thursday; Monday is (day + 3) mod 7 back.
        "week" => day - (day + 3).rem_euclid(7),
        "month" => {
            let (year, month, _) = civil_from_days(day);
            days_from_civil(year, month, 1)
        }
        "year" => {
            let (year, _, _) = civil_from_days(day);
            days_from_civil(year, 1, 1)
        }
        _ => return i64::MIN,
    };
    start_day * 86_400_000
}

/// `filterCompletedDownloads`: query over title and file
/// title/author, format, completion period, and the four sort
/// orders with their id tie-breaks.
pub fn filter_completed_downloads(
    downloads: &[Download],
    query: &str,
    format: &str,
    period: &str,
    sort: &str,
    now_ms: i64,
) -> Vec<Download> {
    let start = download_period_start_ms(now_ms, period);
    let mut visible: Vec<Download> = downloads
        .iter()
        .filter(|download| download.status == "completed")
        .filter(|download| {
            let mut fields = vec![download.title.as_str()];
            for file in &download.files {
                fields.push(file.title.as_str());
                fields.push(file.author.as_str());
            }
            matches(query, &fields)
        })
        .filter(|download| {
            format.is_empty() || download_formats(download).iter().any(|f| f == format)
        })
        .filter(|download| {
            period.is_empty()
                || download
                    .completed_at_ms
                    .is_some_and(|completed| completed >= start)
        })
        .cloned()
        .collect();
    visible.sort_by(|a, b| match sort {
        "size-desc" => b
            .size_bytes
            .unwrap_or(-1)
            .cmp(&a.size_bytes.unwrap_or(-1))
            .then(b.id.cmp(&a.id)),
        "size-asc" => a
            .size_bytes
            .unwrap_or(i64::MAX)
            .cmp(&b.size_bytes.unwrap_or(i64::MAX))
            .then(b.id.cmp(&a.id)),
        "date-asc" => a
            .completed_at_ms
            .unwrap_or(i64::MAX)
            .cmp(&b.completed_at_ms.unwrap_or(i64::MAX))
            .then(a.id.cmp(&b.id)),
        _ => b
            .completed_at_ms
            .unwrap_or(-1)
            .cmp(&a.completed_at_ms.unwrap_or(-1))
            .then(b.id.cmp(&a.id)),
    });
    visible
}

/// Total size on disk; missing files do not count.
pub fn downloads_total_size(downloads: &[Download]) -> i64 {
    downloads
        .iter()
        .filter(|download| download.availability != "missing")
        .map(|download| download.size_bytes.unwrap_or(0).max(0))
        .sum()
}

/// Bulk actions that currently do something, in menu order. Pausing
/// all leaves live recordings running, so they do not count.
pub fn download_bulk_actions(downloads: &[Download]) -> Vec<&'static str> {
    let mut actions = Vec::new();
    if downloads.iter().any(|d| {
        matches!(
            d.status.as_str(),
            "queued" | "preparing" | "downloading" | "processing"
        ) && !d.live
    }) {
        actions.push("pause-all");
    }
    if downloads
        .iter()
        .any(|d| matches!(d.status.as_str(), "paused" | "pausing"))
    {
        actions.push("resume-all");
    }
    if downloads.iter().any(|d| d.status == "failed") {
        actions.push("retry-all");
    }
    if downloads.iter().any(|d| {
        matches!(d.status.as_str(), "failed" | "cancelled" | "skipped")
            || (d.status == "completed" && d.availability == "missing")
    }) {
        actions.push("clear-failed");
    }
    actions
}

/// Row actions for one download, from DownloadRow's menu conditions.
pub fn download_actions(download: &Download) -> Vec<&'static str> {
    let mut actions = Vec::new();
    match download.status.as_str() {
        "queued" | "preparing" | "downloading" | "processing" => actions.push("pause"),
        "paused" | "pausing" => actions.push("resume"),
        _ => {}
    }
    if matches!(download.status.as_str(), "failed" | "cancelled")
        && (download.has_retry_payload
            || !download.video_id.is_empty()
            || !download.playlist_id.is_empty())
    {
        actions.push("retry");
    }
    if download.status == "completed" && download.availability != "missing" {
        actions.push("open");
    }
    actions.push("remove");
    actions
}

/// Localized download action button; the action id stays the
/// callback value and the English fallback text.
pub fn download_action_label(action: &str) -> String {
    let key = match action {
        "pause" => "Downloads.Pause Download",
        "resume" => "Downloads.Resume Download",
        "retry" => "Downloads.Retry Download",
        "open" => "Downloads.Play Download",
        "remove" => "Downloads.Clear From List",
        "pause-all" => "Downloads.Pause All",
        "resume-all" => "Downloads.Resume All",
        "retry-all" => "Downloads.Retry All",
        "clear-failed" => "Downloads.Clear Failed Canceled Skipped And Missing",
        _ => return action.to_owned(),
    };
    tr(key, action)
}

/// Localized download status; unknown statuses show as supplied.
pub fn download_status_label(status: &str) -> String {
    let (key, fallback) = match status {
        "preparing" => ("Downloads.Preparing", "preparing"),
        "processing" => ("Downloads.Processing", "processing"),
        "queued" => ("Downloads.Queued", "queued"),
        "paused" => ("Downloads.Paused", "paused"),
        "pausing" => ("Downloads.Pausing", "pausing"),
        "downloading" => ("Downloads.Downloading", "downloading"),
        "completed" => ("Downloads.Download Complete", "completed"),
        "failed" => ("Downloads.Download Failed", "failed"),
        "cancelled" => ("Downloads.Download Cancelled", "cancelled"),
        _ => return status.to_owned(),
    };
    tr(key, fallback)
}

fn download_row(download: Download, on_action: Option<Callback<(i64, String)>>) -> impl IntoView {
    let id = download.id;
    let channel = download.channel_name();
    let formats = download_formats(&download)
        .iter()
        .map(|format| format.to_uppercase())
        .collect::<Vec<_>>()
        .join(", ");
    let size = download.size_bytes.map(format_bytes).unwrap_or_default();
    let summary = [formats, size]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    let percent = download.progress_percent();
    let failed = download.status == "failed";
    let actions = download_actions(&download);
    let show_progress = matches!(
        download.status.as_str(),
        "preparing" | "downloading" | "processing" | "pausing" | "paused" | "queued"
    );
    view! {
        <li class="downloadRow">
            <span class="downloadTitle">{download.title}</span>
            {(!channel.is_empty()).then(|| view! { <span>{channel}</span> })}
            <span class="downloadStatus">{download_status_label(&download.status)}</span>
            {show_progress.then(|| {
                view! {
                    <progress max="100" prop:value=percent>
                        {format!("{percent:.0}%")}
                    </progress>
                }
            })}
            {(!summary.is_empty()).then(|| view! { <span>{summary}</span> })}
            {(!download.error_message.is_empty() && failed).then(|| {
                view! { <span class="downloadError">{download.error_message.clone()}</span> }
            })}
            {actions
                .into_iter()
                .map(|action| {
                    view! {
                        <button on:click=move |_| {
                            if let Some(on_action) = on_action {
                                on_action.run((id, action.to_owned()));
                            }
                        }>
                            {download_action_label(action)}
                        </button>
                    }
                })
                .collect_view()}
        </li>
    }
}

/// Downloads: total size, bulk actions, and the Downloading / Queue
/// / Downloaded / Canceled sections. Completed rows filter by the
/// search box; other finished rows always show after them.
#[component]
pub fn Downloads(
    #[prop(default = Vec::new())] downloads: Vec<Download>,
    #[prop(default = 0)] now_ms: i64,
    #[prop(optional)] on_bulk: Option<Callback<String>>,
    #[prop(optional)] on_action: Option<Callback<(i64, String)>>,
) -> impl IntoView {
    let (query, set_query) = signal(String::new());
    let total = format_bytes(downloads_total_size(&downloads));
    let bulk = download_bulk_actions(&downloads);
    let sections = partition_downloads(&downloads);
    let finished = sections.finished.clone();
    let section = |title: String, rows: Vec<Download>| {
        (!rows.is_empty()).then(|| {
            view! {
                <section class="downloadSection">
                    <h3>{title}</h3>
                    <ul>
                        {rows
                            .into_iter()
                            .map(|download| download_row(download, on_action))
                            .collect_view()}
                    </ul>
                </section>
            }
        })
    };
    view! {
        <section class="downloadsPage">
            <h2>{tr("Settings.Download Settings.Download Settings", "Downloads")}</h2>
            <p>{tr_format("Downloads.Total Size", "Total Size: {size}", &[("size", &total)])}</p>
            <div class="downloadsBulk">
                {bulk
                    .into_iter()
                    .map(|action| {
                        view! {
                            <button on:click=move |_| {
                                if let Some(on_bulk) = on_bulk {
                                    on_bulk.run(action.to_owned());
                                }
                            }>
                                {download_action_label(action)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            {section(tr("Downloads.Downloading", "Downloading"), sections.active)}
            {section(tr("Downloads.Queue", "Queue"), sections.queued)}
            <section class="downloadSection">
                <h3>{tr("Downloads.Downloaded", "Downloaded")}</h3>
                <input
                    type="search"
                    placeholder=tr("Downloads.Search Completed", "Search downloads")
                    aria-label=tr("Downloads.Search Completed", "Search downloads")
                    prop:value=move || query.get()
                    on:input=move |ev| set_query.set(event_target_value(&ev))
                />
                {move || {
                    let mut rows =
                        filter_completed_downloads(&finished, &query.get(), "", "", "date-desc", now_ms);
                    rows.extend(
                        finished
                            .iter()
                            .filter(|download| download.status != "completed")
                            .cloned(),
                    );
                    if rows.is_empty() {
                        view! {
                            <p role="status">
                                {tr("Downloads.No Matching Downloads", "No Matching Downloads")}
                            </p>
                        }
                        .into_any()
                    } else {
                        view! {
                            <ul>
                                {rows
                                    .into_iter()
                                    .map(|download| download_row(download, on_action))
                                    .collect_view()}
                            </ul>
                        }
                            .into_any()
                    }
                }}
            </section>
            {section(tr("Downloads.Canceled", "Canceled"), sections.canceled)}
        </section>
    }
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
            video_id: text(doc, "videoId"),
            title: text(doc, "title"),
            channel_name: text(doc, "channelName"),
            channel_id: text(doc, "channelId"),
            status: text(doc, "status"),
            published_ms: number(doc, "published"),
            last_seen_ms: number(doc, "lastSeenAt"),
            detected_ms: number(doc, "detectedAt").unwrap_or(0),
            length_seconds: number(doc, "lengthSeconds").unwrap_or(0),
            kept: flag(doc, "kept"),
        }
    }
}

pub fn removed_videos_from_value(doc: &Value) -> Vec<RemovedVideo> {
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .map(RemovedVideo::from_value)
                .filter(|video| !video.video_id.is_empty())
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
        now_ms - detected_days * 86_400_000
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
            <h2>{tr("Removed Videos.Removed Videos", "Removed Videos")}</h2>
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

/// `normalizeTimestampNotes`: drops entries that are not notes and
/// duplicate ids, defaults the optional strings.
pub fn normalize_timestamp_notes(doc: &Value) -> Vec<TimestampNote> {
    let mut seen = HashSet::new();
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = text(item, "id");
                    let valid = !id.is_empty()
                        && seen.insert(id.clone())
                        && item.get("videoId").is_some_and(Value::is_string)
                        && item.get("text").is_some_and(Value::is_string)
                        && ["seconds", "createdAt", "updatedAt"]
                            .iter()
                            .all(|key| number(item, key).is_some_and(|n| n >= 0));
                    valid.then(|| TimestampNote {
                        id,
                        video_id: text(item, "videoId"),
                        external_url: text(item, "externalUrl"),
                        title: text(item, "title"),
                        channel_name: text(item, "channelName"),
                        thumbnail: text(item, "thumbnail"),
                        seconds: number(item, "seconds").unwrap_or(0),
                        text: text(item, "text"),
                        created_at_ms: number(item, "createdAt").unwrap_or(0),
                        updated_at_ms: number(item, "updatedAt").unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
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
    notes
        .iter()
        .find(|note| note.group_key() == key && (note.seconds - seconds).abs() <= tolerance_seconds)
}

/// Route opening the note's video at its moment.
pub fn timestamp_note_route(note: &TimestampNote) -> String {
    if note.external_url.is_empty() {
        format!("/watch/{}?timestamp={}", note.video_id, note.seconds)
    } else {
        format!(
            "/external-media?url={}&timestamp={}",
            note.external_url, note.seconds
        )
    }
}

/// Shareable URL of the moment; `t=` is appended like `appendTimestamp`.
pub fn timestamp_note_url(note: &TimestampNote) -> String {
    let base = if note.external_url.is_empty() {
        format!("https://youtu.be/{}", note.video_id)
    } else {
        note.external_url.clone()
    };
    let separator = if base.contains('?') { '&' } else { '?' };
    format!("{base}{separator}t={}", note.seconds)
}

/// `formatTimestampNote`: one Markdown list item linking the moment.
pub fn format_timestamp_note(note: &TimestampNote) -> String {
    let target = timestamp_note_url(note)
        .replace('(', "%28")
        .replace(')', "%29")
        .replace(' ', "%20");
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
    view! {
        <section class="timestampNotesPage">
            <h2>{tr("Timestamp Notes.Notes", "Notes")}</h2>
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
                    if let Some(on_delete) = on_delete {
                        on_delete.run(selected.get());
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
                                                                                ids.push(id.clone());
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
    /// `image`, `multiImage`, `video`, `poll`, or empty.
    pub attachment_kind: String,
    pub image_urls: Vec<String>,
    pub video: Option<VideoItem>,
}

impl PostInfo {
    /// Reads a community post doc: `{postId, author, authorId,
    /// authorThumbnails: [{url}], postContent: {type, content},
    /// likeCount, commentCount, publishedTime}`. Plain `text` and
    /// `imageUrls` shapes are accepted too.
    pub fn from_value(doc: &Value) -> Self {
        let content = doc.get("postContent").unwrap_or(&Value::Null);
        let inner = content.get("content").unwrap_or(&Value::Null);
        let body_text = [
            text(doc, "text"),
            text(content, "text"),
            text(doc, "contentText"),
        ]
        .into_iter()
        .find(|value| !value.is_empty())
        .or_else(|| inner.as_str().map(str::to_owned))
        .unwrap_or_default();
        let mut image_urls: Vec<String> = array(doc, "imageUrls")
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        if let Some(images) = inner.as_array() {
            image_urls.extend(
                images
                    .iter()
                    .map(|image| text(image, "url"))
                    .filter(|url| !url.is_empty()),
            );
        } else if inner.is_object() && !text(inner, "url").is_empty() {
            image_urls.push(text(inner, "url"));
        }
        let video = inner
            .as_object()
            .filter(|_| !text(inner, "videoId").is_empty())
            .map(|_| VideoItem::from_value(inner));
        Self {
            post_id: text(doc, "postId"),
            author: text(doc, "author"),
            author_id: text(doc, "authorId"),
            author_thumbnail: array(doc, "authorThumbnails")
                .first()
                .map(|thumb| text(thumb, "url"))
                .unwrap_or_default(),
            text: body_text,
            published_text: text(doc, "publishedTime"),
            like_count: number(doc, "likeCount"),
            comment_count: number(doc, "commentCount"),
            attachment_kind: text(content, "type"),
            image_urls,
            video,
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
                {tr(
                    "Post.Unsupported backend",
                    "This page is not supported by the selected backend",
                )}
            </p>
        }
        .into_any(),
        (PostStatus::NotFound, _) => {
            view! { <p role="status">{tr("Post.Post unavailable", "Post unavailable")}</p> }
                .into_any()
        }
        (PostStatus::Failed, _) => view! {
            <div>
                <p role="alert">{tr("Post.Failed to load post", "Failed to load post")}</p>
                <button on:click=move |_| {
                    if let Some(on_retry) = on_retry {
                        on_retry.run(());
                    }
                }>
                    {tr("Storage Startup Error.Retry", "Retry")}
                </button>
            </div>
        }
        .into_any(),
        (PostStatus::Ready, None) => {
            view! { <p class="empty">{tr("Post.Post unavailable", "Post unavailable")}</p> }
                .into_any()
        }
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
            view! {
                <article class="postCard">
                    <header>
                        {(!post.author_thumbnail.is_empty()).then(|| {
                            view! {
                                <img
                                    class="authorThumbnail"
                                    src=post.author_thumbnail.clone()
                                    alt=""
                                />
                            }
                        })}
                        <span class="postAuthor">{post.author}</span>
                        {(!post.published_text.is_empty()).then(|| {
                            view! { <span class="publishedText">{post.published_text.clone()}</span> }
                        })}
                    </header>
                    {(!post.text.is_empty()).then(|| view! { <p>{post.text.clone()}</p> })}
                    {post
                        .image_urls
                        .into_iter()
                        .map(|url| view! { <img class="postImage" src=url alt=""/> })
                        .collect_view()}
                    {post.video.map(|video| {
                        view! { <VideoList videos=vec![video]/> }
                    })}
                    {(!counts.is_empty()).then(|| view! { <p class="postCounts">{counts}</p> })}
                </article>
            }
            .into_any()
        }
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
        Self {
            id: {
                let id = text(doc, "_id");
                if id.is_empty() {
                    text(doc, "id")
                } else {
                    id
                }
            },
            name: text(doc, "name"),
            bg_color: text(doc, "bgColor"),
            text_color: text(doc, "textColor"),
            icon_kind: text(icon, "type"),
            icon_value: text(icon, "value"),
            separate: flag(doc, "separate"),
            subscriptions: array(doc, "subscriptions")
                .iter()
                .map(|sub| ProfileSubscription {
                    id: text(sub, "id"),
                    name: text(sub, "name"),
                    thumbnail: text(sub, "thumbnail"),
                })
                .filter(|sub| !sub.id.is_empty())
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
    let mut profiles: Vec<Profile> = doc
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(Profile::from_value)
                .filter(|profile| !profile.id.is_empty())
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
            <h2>{tr("Profile.Profile Manager", "Profile Manager")}</h2>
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

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    }

    #[test]
    fn trending_tabs_normalize_and_wrap() {
        assert_eq!(normalize_trending_tab("music"), "music");
        assert_eq!(normalize_trending_tab("news"), "gaming");
        assert_eq!(next_trending_tab("podcasts", true), "gaming");
        assert_eq!(next_trending_tab("gaming", false), "podcasts");
        assert_eq!(next_trending_tab("music", true), "sports");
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
            "5": {"id": 5, "status": "queued", "queuePosition": 0}
        }));
        assert_eq!(downloads[0].id, 5);
        let sections = partition_downloads(&downloads);
        assert_eq!(sections.active.len(), 1);
        assert_eq!(sections.active[0].id, 2);
        assert_eq!(
            sections.queued.iter().map(|d| d.id).collect::<Vec<_>>(),
            [5, 3]
        );
        assert_eq!(sections.finished.len(), 1);
        assert_eq!(sections.canceled.len(), 1);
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
        }];
        assert_eq!(download_formats(&done), ["mp3", "mp4"]);
        assert_eq!(done.channel_name(), "Singer");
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
        let mut live = download(5, "downloading");
        live.live = true;
        assert!(download_bulk_actions(&[live]).is_empty());
    }

    #[test]
    fn download_actions_follow_status() {
        assert_eq!(
            download_actions(&download(1, "downloading")),
            ["pause", "remove"]
        );
        assert_eq!(
            download_actions(&download(1, "paused")),
            ["resume", "remove"]
        );
        let mut failed = download(1, "failed");
        assert_eq!(download_actions(&failed), ["remove"]);
        failed.video_id = "a".to_owned();
        assert_eq!(download_actions(&failed), ["retry", "remove"]);
        assert_eq!(
            download_actions(&download(1, "completed")),
            ["open", "remove"]
        );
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
}
