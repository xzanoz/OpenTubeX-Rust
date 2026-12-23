//! Library screens: History, UserPlaylists, SubscribedChannels.
//!
//! Mirrors `src/renderer/views/History`, `UserPlaylists`, and
//! `SubscribedChannels` at list level: the shell supplies records as
//! plain models parsed from storage documents and owns storage,
//! search, sorting preferences, and navigation. History groups by
//! local day (newest first, like the Vue default
//! `latest_played_first`); channels sort by name.
//!
//! Rows are real hash-route anchors (`#/watch/<id>`,
//! `#/playlist/<id>`, `#/channel/<id>`) so keyboard, middle-click
//! and mobile long-press work without shell callbacks. Each screen
//! takes an optional `status` (default ready): loading/error show
//! above any rows already present, and replace the empty message
//! when there are none, matching the feed screens. Duplicate ids
//! collapse to the first record (newest, for history), like the
//! keyed storage documents these lists come from.

use serde_json::Value;

use crate::i18n::{tr, tr_count, tr_format};

fn text(doc: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| doc.get(key).and_then(Value::as_str))
        .unwrap_or_default()
        .to_owned()
}

fn number(doc: &Value, key: &str) -> Option<i64> {
    doc.get(key).and_then(|value| {
        value
            .as_i64()
            .or_else(|| value.as_f64().map(|n| n as i64))
            .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
    })
}

fn optional_text(doc: &Value, keys: &[&str]) -> Option<String> {
    let value = text(doc, keys);
    (!value.is_empty()).then_some(value)
}

/// One watch-history record (`timeWatched` is epoch milliseconds).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryEntry {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub time_watched_ms: i64,
    pub is_watched: bool,
}

impl HistoryEntry {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            video_id: text(doc, &["videoId"]),
            title: text(doc, &["title"]),
            author: text(doc, &["author"]),
            author_id: text(doc, &["authorId"]),
            time_watched_ms: number(doc, "timeWatched").unwrap_or(0),
            is_watched: doc
                .get("isWatched")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }
}

/// Parses history documents, dropping records without a video ID:
/// they can neither open nor be removed.
pub fn history_from_values(docs: &[Value]) -> Vec<HistoryEntry> {
    docs.iter()
        .map(HistoryEntry::from_value)
        .filter(|entry| !entry.video_id.is_empty())
        .collect()
}

/// Entries watched on one local day, newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryDay {
    /// Epoch milliseconds of local midnight starting this day.
    pub day_start_ms: i64,
    /// `Today`, `Yesterday`, or the ISO date `YYYY-MM-DD`.
    pub label: String,
    pub entries: Vec<HistoryEntry>,
}

const DAY_MS: i64 = 86_400_000;

fn day_index(time_ms: i64, utc_offset_minutes: i64) -> i64 {
    (time_ms + utc_offset_minutes * 60_000).div_euclid(DAY_MS)
}

/// ISO date for a day count since 1970-01-01 (civil-from-days).
fn iso_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
}

/// Groups entries by local day, newest day and entry first.
/// `utc_offset_minutes` is the viewer's offset east of UTC
/// (e.g. 480 for UTC+8); `now_ms` decides Today/Yesterday.
pub fn group_history_by_day(
    mut entries: Vec<HistoryEntry>,
    now_ms: i64,
    utc_offset_minutes: i64,
) -> Vec<HistoryDay> {
    entries.sort_by(|a, b| b.time_watched_ms.cmp(&a.time_watched_ms));
    let mut seen = std::collections::HashSet::new();
    entries.retain(|entry| seen.insert(entry.video_id.clone()));
    let today = day_index(now_ms, utc_offset_minutes);
    let mut days: Vec<HistoryDay> = Vec::new();
    for entry in entries {
        let index = day_index(entry.time_watched_ms, utc_offset_minutes);
        match days.last_mut() {
            Some(day) if day.day_start_ms == index * DAY_MS - utc_offset_minutes * 60_000 => {
                day.entries.push(entry);
            }
            _ => days.push(HistoryDay {
                day_start_ms: index * DAY_MS - utc_offset_minutes * 60_000,
                label: match today - index {
                    0 => tr("Search Filters.Time.Today", "Today"),
                    1 => tr("Global.Yesterday", "Yesterday"),
                    _ => iso_date(index),
                },
                entries: vec![entry],
            }),
        }
    }
    days
}

/// One user playlist as the list shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaylistSummary {
    pub id: String,
    pub name: String,
    pub video_count: usize,
    pub protected: bool,
}

impl PlaylistSummary {
    pub fn from_value(doc: &Value) -> Self {
        let video_count = doc
            .get("videos")
            .and_then(Value::as_array)
            .map(Vec::len)
            .or_else(|| number(doc, "videoCount").map(|n| n.max(0) as usize))
            .unwrap_or(0);
        Self {
            id: text(doc, &["_id", "id"]),
            name: text(doc, &["playlistName", "name", "title"]),
            video_count,
            protected: doc
                .get("protected")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }
}

/// Parses playlist documents in the order given; the shell applies
/// the user's sort preference (`sortUserPlaylists` in the Vue view).
pub fn playlists_from_values(docs: &[Value]) -> Vec<PlaylistSummary> {
    let mut seen = std::collections::HashSet::new();
    docs.iter()
        .map(PlaylistSummary::from_value)
        .filter(|playlist| !playlist.id.is_empty() && seen.insert(playlist.id.clone()))
        .collect()
}

pub fn video_count_label(count: usize) -> String {
    tr_count(
        "Global.Counts.Video Count",
        "1 video | {count} videos",
        count as i64,
        &count.to_string(),
    )
}

/// Hash-route href for a playlist, or `None` without an id.
pub fn playlist_href(playlist_id: &str) -> Option<String> {
    (!playlist_id.is_empty()).then(|| {
        format!(
            "#{}",
            crate::data::Route::Playlist {
                id: playlist_id.to_owned()
            }
            .to_path()
        )
    })
}

/// One subscribed channel as the grid shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelSummary {
    pub id: String,
    pub name: String,
    pub handle: Option<String>,
    pub thumbnail: Option<String>,
}

impl ChannelSummary {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            id: text(doc, &["id"]),
            name: text(doc, &["name"]),
            handle: optional_text(doc, &["handle"]),
            // YouTube subscriptions use `thumbnail`, followed
            // platform/RSS channels use `avatar`.
            thumbnail: optional_text(doc, &["thumbnail", "avatar"]),
        }
    }
}

/// Case-insensitive name order, ID as the stable tie-break.
pub fn sort_channels_by_name(channels: &mut [ChannelSummary]) {
    channels.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Parses channel documents, dropping records without an ID, in
/// name order.
pub fn channels_from_values(docs: &[Value]) -> Vec<ChannelSummary> {
    let mut seen = std::collections::HashSet::new();
    let mut channels: Vec<ChannelSummary> = docs
        .iter()
        .map(ChannelSummary::from_value)
        .filter(|channel| !channel.id.is_empty() && seen.insert(channel.id.clone()))
        .collect();
    sort_channels_by_name(&mut channels);
    channels
}

// ---- components ----

use leptos::prelude::*;

use super::home::FeedStatus;
use crate::components::video_card::{channel_href, thumbnail_url, watch_href};

/// Loading/error note above rows that are already present.
fn status_banner(status: &FeedStatus, has_rows: bool) -> Option<AnyView> {
    match status {
        FeedStatus::Error(message) => {
            Some(view! { <p class="feed-error" role="alert">{message.clone()}</p> }.into_any())
        }
        FeedStatus::Loading if has_rows => Some(
            view! { <p class="feed-loading" role="status">{tr("Global.Loading", "Loading…")}</p> }
                .into_any(),
        ),
        _ => None,
    }
}

/// Whole body when there are no rows: loading and error replace
/// the empty message instead of stacking with it.
fn empty_body(status: &FeedStatus, empty_message: String) -> AnyView {
    match status {
        FeedStatus::Loading => {
            view! { <p class="feed-loading" role="status">{tr("Global.Loading", "Loading…")}</p> }
                .into_any()
        }
        // The banner above already carries the error.
        FeedStatus::Error(_) => ().into_any(),
        FeedStatus::Ready => view! { <p class="feed-empty">{empty_message}</p> }.into_any(),
    }
}

/// Watch history grouped by day. `on_remove` receives the video ID
/// of the entry the viewer asked to delete; without it no remove
/// buttons render.
#[component]
pub fn History(
    entries: Vec<HistoryEntry>,
    now_ms: i64,
    utc_offset_minutes: i64,
    #[prop(optional)] on_remove: Option<Callback<String>>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let days = group_history_by_day(entries, now_ms, utc_offset_minutes);
    let banner = status_banner(&status, !days.is_empty());
    let body = if days.is_empty() {
        empty_body(
            &status,
            tr(
                "History.Your history list is currently empty.",
                "Your history list is currently empty.",
            ),
        )
    } else {
        days.into_iter()
            .map(|day| {
                let entries = day
                    .entries
                    .into_iter()
                    .map(|entry| {
                        let video_id = entry.video_id.clone();
                        let remove_label = tr_format(
                            "History.Remove from history",
                            "Remove {title} from history",
                            &[("title", &entry.title)],
                        );
                        let title = if entry.title.is_empty() {
                            entry.video_id.clone()
                        } else {
                            entry.title.clone()
                        };
                        let author = if entry.author.is_empty() {
                            entry.author_id.clone()
                        } else {
                            entry.author.clone()
                        };
                        let author_line =
                            (!author.is_empty()).then(|| match channel_href(&entry.author_id) {
                                Some(href) => {
                                    view! { <a class="author" href=href>{author}</a> }.into_any()
                                }
                                None => view! { <span class="author">{author}</span> }.into_any(),
                            });
                        view! {
                            <li class="history-entry">
                                // Same target as the title link below;
                                // keep one tab stop per entry.
                                <a
                                    href=watch_href(&entry.video_id)
                                    tabindex="-1"
                                    aria-hidden="true"
                                >
                                    <div class="videoThumbnail">
                                        <img
                                            class="thumbnailImage"
                                            src=thumbnail_url(&entry.video_id, false)
                                            alt=""
                                            loading="lazy"
                                            decoding="async"
                                        />
                                    </div>
                                </a>
                                <span class="info">
                                    <a class="title" href=watch_href(&entry.video_id)>{title}</a>
                                    {author_line}
                                </span>
                                {on_remove.map(|on_remove| view! {
                                    <button
                                        type="button"
                                        aria-label=remove_label
                                        on:click=move |_| on_remove.run(video_id.clone())
                                    >
                                        {tr("User Playlists.Remove", "Remove")}
                                    </button>
                                })}
                            </li>
                        }
                    })
                    .collect_view();
                view! {
                    <section class="history-day">
                        <h3>{day.label}</h3>
                        <ul>{entries}</ul>
                    </section>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <section class="history">
            <h2>{tr("History.History", "History")}</h2>
            {banner}
            {body}
        </section>
    }
}

/// The viewer's playlists with their video counts, in given order.
#[component]
pub fn UserPlaylists(
    playlists: Vec<PlaylistSummary>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let banner = status_banner(&status, !playlists.is_empty());
    let body = if playlists.is_empty() {
        empty_body(
            &status,
            tr("User Playlists.No playlists yet", "No playlists yet."),
        )
    } else {
        view! {
            <ul>
                {playlists.into_iter().map(|playlist| {
                    let name = if playlist.name.is_empty() {
                        playlist.id.clone()
                    } else {
                        playlist.name.clone()
                    };
                    view! {
                        <li class="playlist-item">
                            <a class="info" href=playlist_href(&playlist.id)>
                                <span class="name">{name}</span>
                                <span class="video-count">
                                    {video_count_label(playlist.video_count)}
                                </span>
                            </a>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        <section class="user-playlists">
            <h2>{tr("Playlists", "Playlists")}</h2>
            {banner}
            {body}
        </section>
    }
}

/// Subscribed channels as a grid, always in name order.
#[component]
pub fn SubscribedChannels(
    channels: Vec<ChannelSummary>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let mut channels = channels;
    sort_channels_by_name(&mut channels);
    let banner = status_banner(&status, !channels.is_empty());
    let body = if channels.is_empty() {
        empty_body(
            &status,
            tr(
                "Channels.No subscribed channels yet",
                "No subscribed channels yet.",
            ),
        )
    } else {
        view! {
            <ul class="channel-grid">
                {channels.into_iter().map(|channel| {
                    let name = if channel.name.is_empty() {
                        channel.id.clone()
                    } else {
                        channel.name.clone()
                    };
                    view! {
                        <li>
                            <a class="channel" href=channel_href(&channel.id)>
                                {channel.thumbnail.map(|src| view! {
                                    <img
                                        class="channel-avatar"
                                        src=src
                                        alt=""
                                        loading="lazy"
                                        decoding="async"
                                    />
                                })}
                                <span class="name">{name}</span>
                                {channel.handle.map(|handle| view! {
                                    <span class="handle">{handle}</span>
                                })}
                            </a>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        <section class="subscribed-channels">
            <h2>{tr("Channels.Channels", "Channels")}</h2>
            {banner}
            {body}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(video_id: &str, time_watched_ms: i64) -> HistoryEntry {
        HistoryEntry {
            video_id: video_id.to_owned(),
            time_watched_ms,
            ..Default::default()
        }
    }

    #[test]
    fn history_parses_storage_fields_and_drops_idless() {
        let docs = vec![
            json!({
                "videoId": "abc", "title": "T", "author": "A",
                "authorId": "UC1", "timeWatched": 1_700_000_000_000_i64,
                "isWatched": true
            }),
            json!({ "title": "no id", "timeWatched": 5 }),
            json!({ "videoId": "def", "timeWatched": "42" }),
        ];
        let entries = history_from_values(&docs);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].title, "T");
        assert_eq!(entries[0].time_watched_ms, 1_700_000_000_000);
        assert!(entries[0].is_watched);
        assert_eq!(entries[1].time_watched_ms, 42);
        assert!(!entries[1].is_watched);
    }

    #[test]
    fn history_groups_by_local_day_newest_first() {
        // 2023-11-14T22:13:20Z; at UTC+8 that is already Nov 15.
        let now = 1_700_000_000_000;
        let entries = vec![
            entry("old", now - 3 * DAY_MS),
            entry("today-early", now - 60_000),
            entry("yesterday", now - DAY_MS),
            entry("today-late", now),
        ];
        let days = group_history_by_day(entries, now, 480);
        let labels: Vec<&str> = days.iter().map(|day| day.label.as_str()).collect();
        assert_eq!(labels, ["Today", "Yesterday", "2023-11-12"]);
        let today_ids: Vec<&str> = days[0]
            .entries
            .iter()
            .map(|entry| entry.video_id.as_str())
            .collect();
        assert_eq!(today_ids, ["today-late", "today-early"]);
        // Local midnight Nov 15 at UTC+8 is Nov 14 16:00Z.
        assert_eq!(days[0].day_start_ms, 1_699_977_600_000);
    }

    #[test]
    fn history_duplicates_collapse_to_newest() {
        let now = 1_700_000_000_000;
        let days = group_history_by_day(
            vec![
                entry("dup", now - DAY_MS),
                entry("other", now),
                entry("dup", now),
            ],
            now,
            0,
        );
        let ids: Vec<&str> = days
            .iter()
            .flat_map(|day| day.entries.iter().map(|entry| entry.video_id.as_str()))
            .collect();
        assert_eq!(ids, ["other", "dup"]);
    }

    #[test]
    fn playlist_href_is_a_real_hash_route() {
        assert_eq!(playlist_href("PLabc").as_deref(), Some("#/playlist/PLabc"));
        assert_eq!(playlist_href("a/b").as_deref(), Some("#/playlist/a%2Fb"));
        assert_eq!(playlist_href(""), None);
    }

    #[test]
    fn iso_date_covers_epoch_and_leap_day() {
        assert_eq!(iso_date(0), "1970-01-01");
        assert_eq!(iso_date(11_016), "2000-02-29");
        assert_eq!(iso_date(-1), "1969-12-31");
    }

    #[test]
    fn playlists_count_videos_and_keep_order() {
        let docs = vec![
            json!({
                "_id": "p1", "playlistName": "Watch Later",
                "protected": true, "videos": [{}, {}, {}]
            }),
            json!({ "_id": "p2", "playlistName": "Empty", "videos": [] }),
            json!({ "playlistName": "no id", "videos": [{}] }),
            json!({ "id": "p3", "name": "Bookmarked", "videoCount": 7 }),
            json!({ "_id": "p1", "playlistName": "Duplicate", "videos": [] }),
        ];
        let playlists = playlists_from_values(&docs);
        let names: Vec<&str> = playlists.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Watch Later", "Empty", "Bookmarked"]);
        assert_eq!(playlists[0].video_count, 3);
        assert!(playlists[0].protected);
        assert_eq!(playlists[2].video_count, 7);
        assert_eq!(video_count_label(1), "1 video");
        assert_eq!(video_count_label(0), "0 videos");
        assert_eq!(video_count_label(3), "3 videos");
    }

    #[test]
    fn channels_sort_by_name_case_insensitively() {
        let docs = vec![
            json!({ "id": "UC2", "name": "banana", "handle": "@banana" }),
            json!({ "id": "UC1", "name": "Apple", "thumbnail": "a.png" }),
            json!({ "id": "UC3", "name": "apple", "avatar": "b.png" }),
            json!({ "name": "no id" }),
            json!({ "id": "UC1", "name": "Duplicate" }),
        ];
        let channels = channels_from_values(&docs);
        let ids: Vec<&str> = channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["UC1", "UC3", "UC2"]);
        assert_eq!(channels[0].thumbnail.as_deref(), Some("a.png"));
        assert_eq!(channels[1].thumbnail.as_deref(), Some("b.png"));
        assert_eq!(channels[2].handle.as_deref(), Some("@banana"));
        assert_eq!(channels[0].handle, None);
    }
}
