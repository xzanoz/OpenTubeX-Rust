//! Library screens: History, UserPlaylists, SubscribedChannels.
//!
//! Mirrors `src/renderer/views/History`, `UserPlaylists`, and
//! `SubscribedChannels` at list level: the shell supplies records as
//! plain models parsed from storage documents and owns storage and
//! navigation. History carries its own controls like the Vue view:
//! fuzzy search over title/author (`helpers/localSearch.js`, via
//! `opentubex_core::local_search`) with a case-sensitive toggle,
//! newest/oldest sort (`latest_played_first` default), and the
//! date-range/channel browse filters (`helpers/historyBrowse.js`);
//! entries group by local day. Playlists carry the Vue view's
//! search and eight sort orders (default latest played) with
//! first-video thumbnails; channels search name/handle and sort
//! by name either way, with the heading count badge. Sort/search
//! state is screen-local; the shell does not persist it yet, and
//! History's delete-all/repair/mark-all-watched actions still need
//! shell callbacks. History paginates like the Vue view: the first
//! [`HISTORY_PAGE_SIZE`] entries render and "Load More Videos"
//! reveals the next page, with a separate limit for search/browse
//! filters that resets when they change, so a large history does
//! not mount every row (and thumbnail) at once. The browse limit
//! is screen-local; Vue also keeps it in session storage, which
//! the shell does not supply yet.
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

/// First usable image URL among the aliases, gated like the
/// video card's `image_src` (via the model): a blank or unusable
/// earlier alias falls through instead of shadowing a usable
/// later one, which a first-present pick would not.
fn optional_image(doc: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        doc.get(key)
            .and_then(Value::as_str)
            // A synced document must not mount a megabyte data: URL
            // or a credentialed authority as an avatar/thumbnail;
            // over the cap the alias is unusable, like a bad scheme,
            // so a later usable alias still wins.
            .filter(|url| url.trim().len() <= 8192)
            .and_then(crate::model::gated_image_url)
    })
}

/// Bidi and invisible format characters that can disguise the
/// text around them, as `is_hidden_format` in `home`/`external`.
fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// Untrusted display text, bounded: control and bidi-override
/// characters drop (a U+202E in a title or channel name can
/// disguise the text around it, a newline forges extra lines in
/// a one-line row or filter option), capped at `max` chars so a
/// synced/imported document cannot mount a huge text node or
/// make the name sorts compare megabyte strings per comparison.
fn clean_display(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format(*c))
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn display_text(doc: &Value, keys: &[&str], max: usize) -> String {
    clean_display(&text(doc, keys), max)
}

/// An id from a document, cleaned like display text; over 512
/// chars it drops whole rather than truncating into a different
/// record's id, as `capped_id` in `external`.
fn id_text(doc: &Value, keys: &[&str]) -> String {
    let id = clean_display(&text(doc, keys), 513);
    if id.chars().count() > 512 {
        String::new()
    } else {
        id
    }
}

/// Most records one library list parses or mounts, as
/// `MAX_EXTERNAL_LIST` in `external`: a hostile or corrupt sync
/// document with a million rows must not freeze the screen
/// sorting, searching, and mounting them all.
const MAX_LIBRARY_LIST: usize = 10_000;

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
        // Cap like the download rows: a synced or imported
        // document is not trusted to keep titles and ids short,
        // and every field mounts in a row or a filter option.
        let capped = |keys: &[&str]| display_text(doc, keys, 255);
        Self {
            video_id: capped(&["videoId"]),
            title: capped(&["title"]),
            author: capped(&["author"]),
            author_id: capped(&["authorId"]),
            time_watched_ms: number(doc, "timeWatched")
                .unwrap_or(0)
                .clamp(-8_640_000_000_000_000, 8_640_000_000_000_000),
            is_watched: doc
                .get("isWatched")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }
}

/// Parses history documents, dropping records without a video ID:
/// they can neither open nor be removed. IDs compare trimmed,
/// matching `watch_href`: a whitespace-only ID is no ID, and
/// `" v1"` duplicates `"v1"`.
pub fn history_from_values(docs: &[Value]) -> Vec<HistoryEntry> {
    // Duplicates collapse to the newest record, whichever sort
    // the view later applies.
    let mut entries: Vec<HistoryEntry> = Vec::new();
    let mut positions: std::collections::HashMap<String, usize> = Default::default();
    for entry in docs
        .iter()
        .take(MAX_LIBRARY_LIST)
        .map(HistoryEntry::from_value)
    {
        let id = entry.video_id.trim().to_owned();
        if id.is_empty() {
            continue;
        }
        match positions.get(&id) {
            Some(&at) => {
                if entry.time_watched_ms > entries[at].time_watched_ms {
                    entries[at] = entry;
                }
            }
            None => {
                positions.insert(id, entries.len());
                entries.push(entry);
            }
        }
    }
    entries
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
    time_ms
        .saturating_add(utc_offset_minutes.saturating_mul(60_000))
        .div_euclid(DAY_MS)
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
    entries: Vec<HistoryEntry>,
    now_ms: i64,
    utc_offset_minutes: i64,
) -> Vec<HistoryDay> {
    group_history_by_day_sorted(entries, now_ms, utc_offset_minutes, false)
}

/// [`group_history_by_day`] in the view's sort order:
/// `earliest_played_first` reverses days and entries alike, like
/// the Vue view reversing its newest-first records.
pub fn group_history_by_day_sorted(
    mut entries: Vec<HistoryEntry>,
    now_ms: i64,
    utc_offset_minutes: i64,
    oldest_first: bool,
) -> Vec<HistoryDay> {
    // Newest first for the dedupe, so a duplicate always collapses
    // to its newest record; reversing afterwards gives the
    // oldest-first order without keeping the stale copy instead.
    entries.sort_by(|a, b| b.time_watched_ms.cmp(&a.time_watched_ms));
    let mut seen = std::collections::HashSet::new();
    entries.retain(|entry| {
        let id = entry.video_id.trim();
        !id.is_empty() && seen.insert(id.to_owned())
    });
    if oldest_first {
        entries.reverse();
    }
    let today = day_index(now_ms, utc_offset_minutes);
    let mut days: Vec<HistoryDay> = Vec::new();
    for entry in entries {
        let index = day_index(entry.time_watched_ms, utc_offset_minutes);
        let day_start_ms = index
            .saturating_mul(DAY_MS)
            .saturating_sub(utc_offset_minutes.saturating_mul(60_000));
        match days.last_mut() {
            Some(day) if day.day_start_ms == day_start_ms => {
                day.entries.push(entry);
            }
            _ => days.push(HistoryDay {
                day_start_ms,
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

/// Entries per History page (`dataLimit`/`searchDataLimit` in
/// `History.vue`); each "Load More Videos" click adds another
/// page to whichever limit is active.
pub const HISTORY_PAGE_SIZE: usize = 100;

/// The first `limit` entries of a day-grouped history, day order
/// and labels kept and days emptied by the cut dropped, plus
/// whether any entry stays hidden behind the limit. Vue slices
/// its flat record list before rendering; slicing the groups here
/// keeps the day headings of the entries that do render, and
/// counts after the grouping dedupe so duplicates cannot eat a
/// page slot or leave a dead Load More button.
pub fn paginate_history_days(days: Vec<HistoryDay>, limit: usize) -> (Vec<HistoryDay>, bool) {
    let total: usize = days.iter().map(|day| day.entries.len()).sum();
    let mut remaining = limit;
    let page = days
        .into_iter()
        .filter_map(|mut day| {
            if remaining == 0 {
                return None;
            }
            day.entries.truncate(remaining);
            remaining -= day.entries.len();
            Some(day)
        })
        .collect();
    (page, total > limit)
}

/// Local `HH:MM` an entry was watched, for the row's time line
/// under its day heading.
pub fn watched_time_label(time_watched_ms: i64, utc_offset_minutes: i64) -> String {
    let local_ms = time_watched_ms
        .saturating_add(utc_offset_minutes.saturating_mul(60_000))
        .rem_euclid(DAY_MS);
    format!("{:02}:{:02}", local_ms / 3_600_000, local_ms / 60_000 % 60)
}

/// Days since 1970-01-01 for a civil date (Hinnant's algorithm,
/// inverse of [`iso_date`]).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Epoch milliseconds of local midnight starting a `YYYY-MM-DD`
/// day, or `None` for anything that is not a real calendar date
/// (`parseHistoryDate` in `helpers/historyBrowse.js`, with the
/// viewer's offset supplied instead of read from `Date`).
pub fn parse_history_date(value: &str, utc_offset_minutes: i64) -> Option<i64> {
    // Date validation is core's (`history_browse`); this screen only
    // turns the validated day into local midnight at its fixed offset.
    let date = opentubex_core::history_browse::parse_history_date(Some(value))?;
    Some(
        days_from_civil(date.year, i64::from(date.month), i64::from(date.day))
            .saturating_mul(DAY_MS)
            .saturating_sub(utc_offset_minutes.saturating_mul(60_000)),
    )
}

/// Core's view of one entry for the history browse filters: empty
/// strings are missing there, as in the JavaScript.
fn core_history_entry(entry: &HistoryEntry) -> opentubex_core::history_browse::HistoryEntry {
    opentubex_core::history_browse::HistoryEntry {
        author: Some(entry.author.clone()),
        author_id: Some(entry.author_id.clone()),
        time_watched: Some(entry.time_watched_ms as f64),
    }
}

/// Channel filter options `(value, name)` from the entries,
/// duplicate names disambiguated by ID, in name order. Identity and
/// disambiguation are core's (`history_browse`); the order is plain
/// lowercase with the value as tie-break instead of a locale
/// collator, like [`sort_channels_by_name`].
pub fn history_channels(entries: &[HistoryEntry]) -> Vec<(String, String)> {
    let core_entries: Vec<_> = entries.iter().map(core_history_entry).collect();
    let mut options: Vec<(String, String)> =
        opentubex_core::history_browse::history_channels(&core_entries, |a, b| {
            a.to_lowercase().cmp(&b.to_lowercase())
        })
        .into_iter()
        .map(|channel| (channel.value, channel.name))
        .collect();
    // Core's stable sort keeps first-seen order between equal names;
    // the value tie-break keeps the option order deterministic when
    // the same channels arrive in a different history order.
    options.sort_by(|a, b| {
        a.1.to_lowercase()
            .cmp(&b.1.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    options
}

/// The History view's browse filters plus search, in input order:
/// whole local days from `from_date` to `to_date` inclusive and
/// one channel identity (`filterHistoryByDateAndChannel`), then
/// the fuzzy title/author search (`VIDEO_SEARCH_FIELDS`; quoted
/// phrases and the case-sensitive toggle match as typed). Empty
/// strings disable their filter; an unparseable date bound is
/// open, as in the JavaScript.
pub fn filter_history(
    entries: &[HistoryEntry],
    query: &str,
    case_sensitive: bool,
    from_date: &str,
    to_date: &str,
    channel: &str,
    utc_offset_minutes: i64,
) -> Vec<HistoryEntry> {
    // Date/channel browsing is core's (`history_browse`); the fixed
    // offset makes local midnight a plain shift, so the inclusive
    // end is the next local midnight core asks for. Core returns
    // references into the mapped entries, so kept rows map back by
    // address: identical entries stay distinct rows.
    let core_entries: Vec<_> = entries.iter().map(core_history_entry).collect();
    let kept: std::collections::HashSet<*const _> =
        opentubex_core::history_browse::filter_history_by_date_and_channel(
            &core_entries,
            opentubex_core::history_browse::HistoryFilters {
                from_date,
                to_date,
                channel,
            },
            |date| {
                (days_from_civil(date.year, i64::from(date.month), i64::from(date.day))
                    .saturating_mul(DAY_MS)
                    .saturating_sub(utc_offset_minutes.saturating_mul(60_000)))
                    as f64
            },
        )
        .into_iter()
        .map(|entry| entry as *const _)
        .collect();
    let browsed: Vec<HistoryEntry> = entries
        .iter()
        .zip(&core_entries)
        .filter(|(_, core_entry)| kept.contains(&(*core_entry as *const _)))
        .map(|(entry, _)| entry.clone())
        .collect();
    opentubex_core::local_search::filter_by_search(
        &browsed,
        query,
        &opentubex_core::local_search::define_search_fields(2, 0, 0),
        &opentubex_core::local_search::LocalSearchOptions {
            case_sensitive,
            ..Default::default()
        },
        |entry| {
            vec![
                opentubex_core::local_search::FieldValue::Text(entry.title.clone()),
                opentubex_core::local_search::FieldValue::Text(entry.author.clone()),
            ]
        },
    )
    .into_iter()
    .cloned()
    .collect()
}

/// One user playlist as the list shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaylistSummary {
    pub id: String,
    pub name: String,
    pub video_count: usize,
    pub protected: bool,
    /// Custom thumbnail, else the first video's, like
    /// `FtListPlaylist` (`customThumbnail || videos[0]`).
    pub thumbnail: Option<String>,
    pub created_ms: Option<i64>,
    pub last_updated_ms: Option<i64>,
    pub last_played_ms: Option<i64>,
}

impl PlaylistSummary {
    pub fn from_value(doc: &Value) -> Self {
        let videos = doc.get("videos").and_then(Value::as_array);
        let video_count = videos
            .map(Vec::len)
            .or_else(|| number(doc, "videoCount").map(|n| n.max(0) as usize))
            .unwrap_or(0);
        let thumbnail = optional_image(doc, &["customThumbnail", "thumbnail", "thumbnailUrl"])
            .or_else(|| {
                let first = videos.and_then(|videos| videos.first())?;
                optional_image(first, &["thumbnail", "thumbnailUrl"]).or_else(|| {
                    let video_id = text(first, &["videoId"]);
                    (!video_id.trim().is_empty())
                        .then(|| crate::components::video_card::thumbnail_url(&video_id, false))
                })
            });
        let epoch = |key: &str| number(doc, key).filter(|ms| *ms > 0);
        Self {
            id: id_text(doc, &["_id", "id"]),
            name: display_text(doc, &["playlistName", "name", "title"], 500),
            video_count,
            protected: doc
                .get("protected")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            thumbnail,
            created_ms: epoch("createdAt"),
            last_updated_ms: epoch("lastUpdatedAt"),
            last_played_ms: epoch("lastPlayedAt"),
        }
    }
}

/// The Playlists page's sort orders (`sortUserPlaylists` in
/// `helpers/playlists.js`, minus custom order, which needs the
/// shell's saved order): name tie-breaks every date order, and a
/// missing date counts as never, last for newest-first and first
/// for oldest-first. Unknown values keep the given order.
pub fn sort_playlists(playlists: &mut [PlaylistSummary], sort_by: &str) {
    let by_name = |a: &PlaylistSummary, b: &PlaylistSummary| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    };
    match sort_by {
        "name_ascending" => playlists.sort_by(by_name),
        "name_descending" => playlists.sort_by(|a, b| by_name(b, a)),
        "latest_created_first" => {
            playlists.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then_with(|| by_name(a, b)))
        }
        "earliest_created_first" => {
            playlists.sort_by(|a, b| a.created_ms.cmp(&b.created_ms).then_with(|| by_name(a, b)))
        }
        "latest_updated_first" => playlists.sort_by(|a, b| {
            b.last_updated_ms
                .cmp(&a.last_updated_ms)
                .then_with(|| by_name(a, b))
        }),
        "earliest_updated_first" => playlists.sort_by(|a, b| {
            a.last_updated_ms
                .cmp(&b.last_updated_ms)
                .then_with(|| by_name(a, b))
        }),
        "latest_played_first" => playlists.sort_by(|a, b| {
            b.last_played_ms
                .cmp(&a.last_played_ms)
                .then_with(|| by_name(a, b))
        }),
        "earliest_played_first" => playlists.sort_by(|a, b| {
            a.last_played_ms
                .cmp(&b.last_played_ms)
                .then_with(|| by_name(a, b))
        }),
        _ => {}
    }
}

/// Fuzzy playlist-name search (`filterPlaylistsBySearchAsync`
/// without its matching-videos toggle, which needs the videos
/// this summary does not carry).
pub fn filter_playlists(playlists: &[PlaylistSummary], query: &str) -> Vec<PlaylistSummary> {
    opentubex_core::local_search::filter_by_search(
        playlists,
        query,
        &opentubex_core::local_search::define_search_fields(1, 0, 0),
        &opentubex_core::local_search::LocalSearchOptions::default(),
        |playlist| {
            vec![opentubex_core::local_search::FieldValue::Text(
                playlist.name.clone(),
            )]
        },
    )
    .into_iter()
    .cloned()
    .collect()
}

/// Parses playlist documents in the order given; the screen
/// applies the sort (`sortUserPlaylists` in the Vue view). IDs
/// compare trimmed, matching `playlist_href` and
/// [`channels_from_values`]: a whitespace-only ID is no ID, and
/// `" p1"` duplicates `"p1"`.
pub fn playlists_from_values(docs: &[Value]) -> Vec<PlaylistSummary> {
    let mut seen = std::collections::HashSet::new();
    docs.iter()
        .take(MAX_LIBRARY_LIST)
        .map(PlaylistSummary::from_value)
        .filter(|playlist| {
            let id = playlist.id.trim();
            !id.is_empty() && seen.insert(id.to_owned())
        })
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

/// Hash-route href for a playlist, or `None` without an id,
/// trimmed like `watch_href`/`channel_href`.
pub fn playlist_href(playlist_id: &str) -> Option<String> {
    let playlist_id = playlist_id.trim();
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
            id: id_text(doc, &["id"]),
            name: display_text(doc, &["name"], 500),
            handle: {
                let handle = display_text(doc, &["handle"], 255);
                (!handle.is_empty()).then_some(handle)
            },
            // YouTube subscriptions use `thumbnail`, followed
            // platform/RSS channels use `avatar`. Gated like the
            // playlist thumbnail: a credentialed or `javascript:`
            // avatar must not reach `src`, and an unusable first
            // alias falls through to the second.
            thumbnail: optional_image(doc, &["thumbnail", "avatar"]),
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

/// Name order either way (the Channels page's name sorts; its
/// last-upload sorts need activity data this summary lacks).
pub fn sort_channels(channels: &mut [ChannelSummary], sort_by: &str) {
    sort_channels_by_name(channels);
    if sort_by == "name_descending" {
        channels.reverse();
    }
}

/// Fuzzy channel search over name and handle, the fields the
/// grid shows.
pub fn filter_channels(channels: &[ChannelSummary], query: &str) -> Vec<ChannelSummary> {
    opentubex_core::local_search::filter_by_search(
        channels,
        query,
        &opentubex_core::local_search::define_search_fields(2, 0, 0),
        &opentubex_core::local_search::LocalSearchOptions::default(),
        |channel| {
            vec![
                opentubex_core::local_search::FieldValue::Text(channel.name.clone()),
                opentubex_core::local_search::FieldValue::Text(
                    channel.handle.clone().unwrap_or_default(),
                ),
            ]
        },
    )
    .into_iter()
    .cloned()
    .collect()
}

/// Parses channel documents, dropping records without an ID, in
/// name order. IDs compare trimmed, matching `channel_href`: a
/// whitespace-only ID is no ID (an inert grid row), and
/// `" UC1"` duplicates `"UC1"`.
pub fn channels_from_values(docs: &[Value]) -> Vec<ChannelSummary> {
    let mut seen = std::collections::HashSet::new();
    let mut channels: Vec<ChannelSummary> = docs
        .iter()
        .take(MAX_LIBRARY_LIST)
        .map(ChannelSummary::from_value)
        .filter(|channel| {
            let id = channel.id.trim();
            !id.is_empty() && seen.insert(id.to_owned())
        })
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
            // Shell-supplied text, bounded like home's banner: a
            // huge or bidi-laden failure string cannot bury the
            // rows or disguise itself. Lines keep their breaks.
            let message = message
                .lines()
                .map(|line| clean_display(line, 2048))
                .collect::<Vec<_>>()
                .join("\n");
            let message: String = message.chars().take(2048).collect();
            Some(view! { <p class="feed-error" role="alert">{message}</p> }.into_any())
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

/// Watch history grouped by day, with the Vue view's search,
/// sort, and date/channel filter controls (state is local to the
/// screen). `on_remove` receives the video ID of the entry the
/// viewer asked to delete; without it no remove buttons render.
#[component]
pub fn History(
    entries: Vec<HistoryEntry>,
    now_ms: i64,
    utc_offset_minutes: i64,
    #[prop(optional)] on_remove: Option<Callback<String>>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let mut entries = entries;
    entries.truncate(MAX_LIBRARY_LIST);
    let (query, set_query) = signal(String::new());
    let (case_sensitive, set_case_sensitive) = signal(false);
    let (sort, set_sort) = signal("latest_played_first".to_owned());
    let (show_filters, set_show_filters) = signal(false);
    let (from_date, set_from_date) = signal(String::new());
    let (to_date, set_to_date) = signal(String::new());
    let (channel, set_channel) = signal(String::new());
    // Vue's two limits: browsing keeps its raised limit across a
    // search, while the search/filter limit resets to one page
    // whenever the query or a browse filter changes.
    let (data_limit, set_data_limit) = signal(HISTORY_PAGE_SIZE);
    let (search_limit, set_search_limit) = signal(HISTORY_PAGE_SIZE);
    let total = entries.len();
    let channels = history_channels(&entries);
    let busy = status == FeedStatus::Loading;
    let banner = status_banner(&status, total > 0);
    let has_browse_filters = move || {
        !from_date.get().is_empty() || !to_date.get().is_empty() || !channel.get().is_empty()
    };
    let invalid_range = move || {
        let (from, to) = (from_date.get(), to_date.get());
        !from.is_empty() && !to.is_empty() && from > to
    };
    let controls = (total > 0).then(|| {
        view! {
            <div class="historyToolbar">
                <input
                    type="search"
                    placeholder=tr("History.Search bar placeholder", "Search in History")
                    aria-label=tr("History.Search bar placeholder", "Search in History")
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        set_search_limit.set(HISTORY_PAGE_SIZE);
                        set_query.set(event_target_value(&ev));
                    }
                />
                <label>
                    <input
                        type="checkbox"
                        prop:checked=move || case_sensitive.get()
                        on:change=move |ev| set_case_sensitive.set(event_target_checked(&ev))
                    />
                    {tr("History.Case Sensitive Search", "Case Sensitive Search")}
                </label>
                <select
                    aria-label=tr("Global.Sort By", "Sort")
                    prop:value=move || sort.get()
                    on:change=move |ev| set_sort.set(event_target_value(&ev))
                >
                    <option value="latest_played_first">
                        {tr("History.DateNewestHistory", "Date Watched (Newest)")}
                    </option>
                    <option value="earliest_played_first">
                        {tr("History.DateOldestHistory", "Date Watched (Oldest)")}
                    </option>
                </select>
                <button
                    type="button"
                    aria-label=tr("Search Filters.Search Filters", "Search Filters")
                    aria-expanded=move || show_filters.get().to_string()
                    aria-controls="history-filters"
                    on:click=move |_| set_show_filters.update(|show| *show = !*show)
                >
                    {tr("Search Filters.Search Filters", "Search Filters")}
                </button>
            </div>
            <section
                id="history-filters"
                class="historyFilters"
                aria-label=tr("Search Filters.Search Filters", "Search Filters")
                hidden=move || !show_filters.get()
            >
                <label>
                    {tr("History.From Date", "From")}
                    <input
                        type="date"
                        max=move || to_date.get()
                        aria-invalid=move || invalid_range().to_string()
                        prop:value=move || from_date.get()
                        on:change=move |ev| {
                            set_search_limit.set(HISTORY_PAGE_SIZE);
                            set_from_date.set(event_target_value(&ev));
                        }
                    />
                </label>
                <label>
                    {tr("History.To Date", "To")}
                    <input
                        type="date"
                        min=move || from_date.get()
                        aria-invalid=move || invalid_range().to_string()
                        prop:value=move || to_date.get()
                        on:change=move |ev| {
                            set_search_limit.set(HISTORY_PAGE_SIZE);
                            set_to_date.set(event_target_value(&ev));
                        }
                    />
                </label>
                <select
                    aria-label=tr("History.Channel Filter", "Channel")
                    prop:value=move || channel.get()
                    on:change=move |ev| {
                        set_search_limit.set(HISTORY_PAGE_SIZE);
                        set_channel.set(event_target_value(&ev));
                    }
                >
                    <option value="">{tr("History.All Channels", "All channels")}</option>
                    {channels
                        .into_iter()
                        .map(|(value, name)| view! { <option value=value>{clean_display(&name, 500)}</option> })
                        .collect_view()}
                </select>
                <button
                    type="button"
                    disabled=move || !has_browse_filters()
                    on:click=move |_| {
                        set_search_limit.set(HISTORY_PAGE_SIZE);
                        set_from_date.set(String::new());
                        set_to_date.set(String::new());
                        set_channel.set(String::new());
                    }
                >
                    {tr("History.Clear Filters", "Clear filters")}
                </button>
                {move || {
                    invalid_range().then(|| {
                        view! {
                            <p class="historyFilterError" role="alert">
                                {tr(
                                    "History.Invalid Date Range",
                                    "The From date must be on or before the To date.",
                                )}
                            </p>
                        }
                    })
                }}
            </section>
        }
    });
    let body = move || {
        let filtered = filter_history(
            &entries,
            &query.get(),
            case_sensitive.get(),
            &from_date.get(),
            &to_date.get(),
            &channel.get(),
            utc_offset_minutes,
        );
        let days = group_history_by_day_sorted(
            filtered,
            now_ms,
            utc_offset_minutes,
            sort.get() == "earliest_played_first",
        );
        if days.is_empty() {
            if total == 0 {
                return empty_body(
                    &status,
                    tr(
                        "History.Your history list is currently empty.",
                        "Your history list is currently empty.",
                    ),
                );
            }
            let message = if has_browse_filters() {
                tr(
                    "History.Empty Filter Message",
                    "No videos in your history match these filters.",
                )
            } else {
                tr(
                    "History.Empty Search Message",
                    "There are no videos in your history that match your search",
                )
            };
            return view! { <p class="feed-empty">{message}</p> }.into_any();
        }
        let filtered = has_browse_filters() || !query.get().trim().is_empty();
        let limit = if filtered {
            search_limit.get()
        } else {
            data_limit.get()
        };
        let (days, has_more) = paginate_history_days(days, limit);
        let list = days
            .into_iter()
            .map(|day| {
                let entries = day
                    .entries
                    .into_iter()
                    .map(|entry| {
                        let video_id = entry.video_id.clone();
                        let remove_label = tr_format(
                            "History.Remove from history",
                            "Remove {title} from history",
                            &[("title", &clean_display(&entry.title, 500))],
                        );
                        let title = clean_display(
                            if entry.title.trim().is_empty() {
                                &entry.video_id
                            } else {
                                &entry.title
                            },
                            500,
                        );
                        let author = clean_display(
                            if entry.author.trim().is_empty() {
                                &entry.author_id
                            } else {
                                &entry.author
                            },
                            500,
                        );
                        let author_line = (!author.trim().is_empty()).then(|| {
                            match channel_href(&entry.author_id) {
                                Some(href) => {
                                    view! { <a class="author" dir="auto" href=href>{author}</a> }
                                        .into_any()
                                }
                                None => view! { <span class="author" dir="auto">{author}</span> }
                                    .into_any(),
                            }
                        });
                        let watched_at =
                            watched_time_label(entry.time_watched_ms, utc_offset_minutes);
                        // The Vue card dims watched videos; the class
                        // carries that, the label says it in text.
                        let entry_class = if entry.is_watched {
                            "history-entry watched"
                        } else {
                            "history-entry"
                        };
                        view! {
                            <li class=entry_class>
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
                                    <a class="title" dir="auto" href=watch_href(&entry.video_id)>
                                        {title}
                                    </a>
                                    {author_line}
                                    <span class="watchedAt">{watched_at}</span>
                                    {entry.is_watched.then(|| view! {
                                        <span class="watchedLabel">
                                            {tr("Video.Watched", "Watched")}
                                        </span>
                                    })}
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
            .collect_view();
        view! {
            {list}
            {has_more.then(|| view! {
                <button
                    type="button"
                    class="feed-load-more"
                    on:click=move |_| {
                        if filtered {
                            set_search_limit
                                .update(|limit| *limit = limit.saturating_add(HISTORY_PAGE_SIZE));
                        } else {
                            set_data_limit
                                .update(|limit| *limit = limit.saturating_add(HISTORY_PAGE_SIZE));
                        }
                    }
                >
                    {tr("Subscriptions.Load More Videos", "Load More Videos")}
                </button>
            })}
        }
        .into_any()
    };
    view! {
        <section class="history" aria-busy=busy>
            <h2 class="page-title">{tr("History.History", "History")}</h2>
            {banner}
            {controls}
            {body}
        </section>
    }
}

/// The viewer's playlists with thumbnails and video counts,
/// with the Vue view's search and sort controls (state is local;
/// the default is its `latest_played_first`). Duplicate and
/// ID-less records collapse like the storage documents.
#[component]
pub fn UserPlaylists(
    playlists: Vec<PlaylistSummary>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let mut seen = std::collections::HashSet::new();
    let playlists: Vec<PlaylistSummary> = playlists
        .into_iter()
        .filter(|playlist| {
            let id = playlist.id.trim();
            !id.is_empty() && seen.insert(id.to_owned())
        })
        .take(MAX_LIBRARY_LIST)
        .collect();
    let total = playlists.len();
    let busy = status == FeedStatus::Loading;
    let banner = status_banner(&status, total > 0);
    let (query, set_query) = signal(String::new());
    let (sort, set_sort) = signal("latest_played_first".to_owned());
    let controls = (total > 0).then(|| {
        view! {
            <div class="libraryToolbar">
                <input
                    type="search"
                    placeholder=tr("User Playlists.Search bar placeholder", "Search for Playlists")
                    aria-label=tr("User Playlists.Search bar placeholder", "Search for Playlists")
                    prop:value=move || query.get()
                    on:input=move |ev| set_query.set(event_target_value(&ev))
                />
                <select
                    aria-label=tr("Global.Sort By", "Sort")
                    prop:value=move || sort.get()
                    on:change=move |ev| set_sort.set(event_target_value(&ev))
                >
                    <option value="name_ascending">
                        {tr("User Playlists.Sort By.NameAscending", "A-Z")}
                    </option>
                    <option value="name_descending">
                        {tr("User Playlists.Sort By.NameDescending", "Z-A")}
                    </option>
                    <option value="latest_created_first">
                        {tr("User Playlists.Sort By.LatestCreatedFirst", "Date Created (Newest)")}
                    </option>
                    <option value="earliest_created_first">
                        {tr("User Playlists.Sort By.EarliestCreatedFirst", "Date Created (Oldest)")}
                    </option>
                    <option value="latest_updated_first">
                        {tr("User Playlists.Sort By.LatestUpdatedFirst", "Date Updated (Newest)")}
                    </option>
                    <option value="earliest_updated_first">
                        {tr("User Playlists.Sort By.EarliestUpdatedFirst", "Date Updated (Oldest)")}
                    </option>
                    <option value="latest_played_first">
                        {tr("User Playlists.Sort By.LatestPlayedFirst", "Date Played (Newest)")}
                    </option>
                    <option value="earliest_played_first">
                        {tr("User Playlists.Sort By.EarliestPlayedFirst", "Date Played (Oldest)")}
                    </option>
                </select>
            </div>
        }
    });
    let body = move || {
        if total == 0 {
            return empty_body(
                &status,
                tr(
                    "User Playlists.You have no playlists. Click on the create new playlist button to create a new one.",
                    "You have no playlists. Click on the create new playlist button to create a new one.",
                ),
            );
        }
        let mut shown = filter_playlists(&playlists, &query.get());
        sort_playlists(&mut shown, &sort.get());
        if shown.is_empty() {
            return view! {
                <p class="feed-empty">
                    {tr(
                        "User Playlists.Empty Search Message",
                        "There are no videos in this playlist that match your search",
                    )}
                </p>
            }
            .into_any();
        }
        view! {
            <ul>
                {shown.into_iter().map(|playlist| {
                    let name = clean_display(
                        if playlist.name.trim().is_empty() {
                            &playlist.id
                        } else {
                            &playlist.name
                        },
                        500,
                    );
                    view! {
                        <li class="playlist-item">
                            <a class="info" href=playlist_href(&playlist.id)>
                                {playlist.thumbnail.as_deref().and_then(crate::model::gated_image_url).map(|src| view! {
                                    <span class="videoThumbnail">
                                        <img
                                            class="thumbnailImage"
                                            src=src
                                            alt=""
                                            loading="lazy"
                                            decoding="async"
                                        />
                                        <span class="videoCountContainer" aria-hidden="true">
                                            {playlist.video_count}
                                        </span>
                                    </span>
                                })}
                                <span class="name" dir="auto">{name}</span>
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
        <section class="user-playlists" aria-busy=busy>
            <h2 class="page-title">{tr("Playlists", "Playlists")}</h2>
            {banner}
            {controls}
            {body}
        </section>
    }
}

/// Subscribed channels as a grid, with the Vue view's search
/// and name sort; the heading carries its count badge.
#[component]
pub fn SubscribedChannels(
    channels: Vec<ChannelSummary>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
) -> impl IntoView {
    let mut seen = std::collections::HashSet::new();
    let channels: Vec<ChannelSummary> = channels
        .into_iter()
        .filter(|channel| {
            let id = channel.id.trim();
            !id.is_empty() && seen.insert(id.to_owned())
        })
        .take(MAX_LIBRARY_LIST)
        .collect();
    let total = channels.len();
    let busy = status == FeedStatus::Loading;
    let banner = status_banner(&status, total > 0);
    let (query, set_query) = signal(String::new());
    let (sort, set_sort) = signal("name_ascending".to_owned());
    let count_badge = (total > 0).then(|| {
        let label = tr_count(
            "Global.Counts.Channel Count",
            "1 channel | {count} channels",
            total as i64,
            &total.to_string(),
        );
        let title = label.clone();
        view! {
            <span class="countBadge" title=title>
                <span aria-hidden="true">{total}</span>
                <span class="visuallyHidden">{label}</span>
            </span>
        }
    });
    let controls = (total > 0).then(|| {
        view! {
            <div class="libraryToolbar">
                <input
                    type="search"
                    placeholder=tr("Channels.Search bar placeholder", "Search Channels")
                    aria-label=tr("Channels.Search bar placeholder", "Search Channels")
                    prop:value=move || query.get()
                    on:input=move |ev| set_query.set(event_target_value(&ev))
                />
                <select
                    aria-label=tr("Global.Sort By", "Sort")
                    prop:value=move || sort.get()
                    on:change=move |ev| set_sort.set(event_target_value(&ev))
                >
                    <option value="name_ascending">
                        {tr("User Playlists.Sort By.NameAscending", "A-Z")}
                    </option>
                    <option value="name_descending">
                        {tr("User Playlists.Sort By.NameDescending", "Z-A")}
                    </option>
                </select>
            </div>
        }
    });
    let body = move || {
        if total == 0 {
            return empty_body(
                &status,
                tr("Channels.Empty", "Your channel list is currently empty."),
            );
        }
        let mut shown = filter_channels(&channels, &query.get());
        sort_channels(&mut shown, &sort.get());
        if shown.is_empty() {
            return view! {
                <p class="feed-empty">
                    {tr(
                        "Settings.Data Settings.No Matching Channels",
                        "No channels match your search",
                    )}
                </p>
            }
            .into_any();
        }
        view! {
            <ul class="channel-grid">
                {shown.into_iter().map(|channel| {
                    let name = clean_display(
                        if channel.name.trim().is_empty() {
                            &channel.id
                        } else {
                            &channel.name
                        },
                        500,
                    );
                    view! {
                        <li>
                            <a class="channel" href=channel_href(&channel.id)>
                                {channel.thumbnail.as_deref().and_then(crate::model::gated_image_url).map(|src| view! {
                                    <img
                                        class="channel-avatar"
                                        src=src
                                        alt=""
                                        loading="lazy"
                                        decoding="async"
                                    />
                                })}
                                <span class="name" dir="auto">{name}</span>
                                {channel.handle.as_deref().map(|handle| clean_display(handle, 255)).filter(|handle| !handle.is_empty()).map(|handle| view! {
                                    <span class="handle" dir="auto">{handle}</span>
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
        <section class="subscribed-channels" aria-busy=busy>
            <h2 class="page-title">{tr("Channels.Title", "Channel List")} {count_badge}</h2>
            {banner}
            {controls}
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
        // A whitespace-only ID is no ID, and a padded ID duplicates
        // its trimmed form, newest record winning.
        let padded = history_from_values(&[
            json!({ "videoId": "  ", "timeWatched": 9 }),
            json!({ "videoId": "v1", "title": "old", "timeWatched": 1 }),
            json!({ "videoId": " v1 ", "title": "new", "timeWatched": 2 }),
        ]);
        assert_eq!(padded.len(), 1);
        assert_eq!(padded[0].title, "new");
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
        // Grouping itself drops ID-less rows and collapses padded
        // duplicates, for entries that never went through parsing.
        let days = group_history_by_day(
            vec![
                entry("  ", now),
                entry(" dup ", now),
                entry("dup", now - DAY_MS),
            ],
            now,
            0,
        );
        let ids: Vec<&str> = days
            .iter()
            .flat_map(|day| day.entries.iter().map(|entry| entry.video_id.as_str()))
            .collect();
        assert_eq!(ids, [" dup "]);
    }

    #[test]
    fn playlist_href_is_a_real_hash_route() {
        assert_eq!(playlist_href("PLabc").as_deref(), Some("#/playlist/PLabc"));
        assert_eq!(playlist_href("a/b").as_deref(), Some("#/playlist/a%2Fb"));
        assert_eq!(playlist_href(""), None);
        assert_eq!(playlist_href("  "), None);
        assert_eq!(
            playlist_href(" PLabc ").as_deref(),
            Some("#/playlist/PLabc")
        );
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
            json!({ "_id": " p2", "playlistName": "Padded duplicate", "videos": [] }),
            json!({ "_id": "  ", "playlistName": "blank id", "videos": [] }),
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
    fn playlist_thumbnail_and_dates_come_from_the_document() {
        let docs = vec![
            json!({
                "_id": "p1", "playlistName": "Custom",
                "customThumbnail": "https://example.test/custom.jpg",
                "createdAt": 100, "lastUpdatedAt": 200, "lastPlayedAt": 300,
                "videos": [{ "videoId": "abc" }]
            }),
            json!({
                "_id": "p2", "playlistName": "First video",
                "videos": [{ "videoId": "xyz" }, { "videoId": "later" }]
            }),
            json!({
                "_id": "p3", "playlistName": "Saved thumb",
                "videos": [{ "videoId": "ext", "thumbnail": "https://example.test/ext.jpg" }]
            }),
            json!({ "_id": "p4", "playlistName": "Empty", "videos": [] }),
            // An unusable custom thumbnail falls through to the
            // next alias, then to the first video's aliases, then
            // to the synthesized ytimg URL.
            json!({
                "_id": "p5", "playlistName": "Bad custom",
                "customThumbnail": "javascript:alert(1)",
                "thumbnail": " https://example.test/alias.jpg ",
                "videos": [{ "videoId": "abc" }]
            }),
            json!({
                "_id": "p6", "playlistName": "Bad first",
                "customThumbnail": "  ",
                "videos": [{
                    "videoId": "ext", "thumbnail": "https://user:pw@example.test/ext.jpg",
                    "thumbnailUrl": "https://example.test/first.jpg"
                }]
            }),
            json!({
                "_id": "p7", "playlistName": "Synthesized",
                "customThumbnail": "file:///etc/passwd",
                "videos": [{ "videoId": " abc ", "thumbnail": "blob:https://example.test/id" }]
            }),
        ];
        let playlists = playlists_from_values(&docs);
        assert_eq!(
            playlists[0].thumbnail.as_deref(),
            Some("https://example.test/custom.jpg")
        );
        assert_eq!(playlists[0].created_ms, Some(100));
        assert_eq!(playlists[0].last_updated_ms, Some(200));
        assert_eq!(playlists[0].last_played_ms, Some(300));
        assert_eq!(
            playlists[1].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/xyz/maxresdefault.jpg")
        );
        assert_eq!(
            playlists[2].thumbnail.as_deref(),
            Some("https://example.test/ext.jpg")
        );
        assert_eq!(playlists[3].thumbnail, None);
        assert_eq!(playlists[3].last_played_ms, None);
        assert_eq!(
            playlists[4].thumbnail.as_deref(),
            Some("https://example.test/alias.jpg")
        );
        assert_eq!(
            playlists[5].thumbnail.as_deref(),
            Some("https://example.test/first.jpg")
        );
        assert_eq!(
            playlists[6].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/abc/maxresdefault.jpg")
        );
    }

    #[test]
    fn playlist_sort_and_search_match_the_vue_view() {
        let playlist = |id: &str, name: &str, played: Option<i64>| PlaylistSummary {
            id: id.to_owned(),
            name: name.to_owned(),
            last_played_ms: played,
            ..Default::default()
        };
        let mut playlists = vec![
            playlist("1", "banana", None),
            playlist("2", "Apple", Some(50)),
            playlist("3", "cherry", Some(90)),
        ];
        let ids = |list: &[PlaylistSummary]| list.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        // Never played goes last newest-first, first oldest-first.
        sort_playlists(&mut playlists, "latest_played_first");
        assert_eq!(ids(&playlists), ["3", "2", "1"]);
        sort_playlists(&mut playlists, "earliest_played_first");
        assert_eq!(ids(&playlists), ["1", "2", "3"]);
        sort_playlists(&mut playlists, "name_descending");
        assert_eq!(ids(&playlists), ["3", "1", "2"]);
        sort_playlists(&mut playlists, "custom");
        assert_eq!(ids(&playlists), ["3", "1", "2"]);
        assert_eq!(ids(&filter_playlists(&playlists, "apple")), ["2"]);
        assert_eq!(filter_playlists(&playlists, "").len(), 3);
        assert!(filter_playlists(&playlists, "zzz").is_empty());
    }

    #[test]
    fn channel_search_covers_handle_and_sort_reverses() {
        let docs = vec![
            json!({ "id": "UC1", "name": "Apple", "handle": "@fruit" }),
            json!({ "id": "UC2", "name": "Banana", "thumbnail": "  " }),
        ];
        let mut channels = channels_from_values(&docs);
        // Whitespace-only thumbnail is no thumbnail.
        assert_eq!(channels[1].thumbnail, None);
        let ids = |list: &[ChannelSummary]| list.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&filter_channels(&channels, "fruit")), ["UC1"]);
        assert_eq!(ids(&filter_channels(&channels, "banana")), ["UC2"]);
        sort_channels(&mut channels, "name_descending");
        assert_eq!(ids(&channels), ["UC2", "UC1"]);
    }

    #[test]
    fn watched_time_is_local() {
        // 2023-11-14T22:13:20Z is 06:13 next day at UTC+8.
        assert_eq!(watched_time_label(1_700_000_000_000, 480), "06:13");
        assert_eq!(watched_time_label(1_700_000_000_000, 0), "22:13");
        assert_eq!(watched_time_label(0, -300), "19:00");
    }

    #[test]
    fn channels_sort_by_name_case_insensitively() {
        let docs = vec![
            json!({ "id": "UC2", "name": "banana", "handle": "@banana" }),
            json!({ "id": "UC1", "name": "Apple", "thumbnail": "a.png" }),
            json!({ "id": "UC3", "name": "apple", "avatar": "b.png" }),
            json!({ "name": "no id" }),
            json!({ "id": "UC1", "name": "Duplicate" }),
            json!({ "id": "  ", "name": "blank id" }),
            json!({ "id": " UC2", "name": "padded duplicate" }),
        ];
        let channels = channels_from_values(&docs);
        let ids: Vec<&str> = channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["UC1", "UC3", "UC2"]);
        assert_eq!(channels[0].thumbnail.as_deref(), Some("a.png"));
        assert_eq!(channels[1].thumbnail.as_deref(), Some("b.png"));
        assert_eq!(channels[2].handle.as_deref(), Some("@banana"));
        assert_eq!(channels[0].handle, None);
    }

    fn watched(
        video_id: &str,
        title: &str,
        author: &str,
        author_id: &str,
        time_watched_ms: i64,
    ) -> HistoryEntry {
        HistoryEntry {
            video_id: video_id.to_owned(),
            title: title.to_owned(),
            author: author.to_owned(),
            author_id: author_id.to_owned(),
            time_watched_ms,
            ..Default::default()
        }
    }

    #[test]
    fn history_date_parse_is_local_and_strict() {
        // 2023-11-15 at UTC+8 starts 2023-11-14T16:00:00Z.
        assert_eq!(
            parse_history_date("2023-11-15", 480),
            Some(1_699_977_600_000)
        );
        assert_eq!(parse_history_date("2024-02-29", 0), Some(1_709_164_800_000));
        for bad in [
            "",
            "2023-02-29",
            "2023-13-01",
            "2023-1-15",
            "15-11-2023",
            "x",
        ] {
            assert_eq!(parse_history_date(bad, 0), None, "{bad}");
        }
    }

    #[test]
    fn history_channels_resolve_names_and_disambiguate() {
        let entries = vec![
            watched("1", "A", "Same", "UC1", 5),
            watched("2", "B", "Same", "UC2", 4),
            watched("3", "C", "Unique", "UC3", 3),
            // ID-less record of a uniquely named channel joins it.
            watched("4", "D", "Unique", "", 2),
            // ID-less record of a shared name stays its own option.
            watched("5", "E", "Same", "", 1),
            watched("6", "F", "", "", 0),
        ];
        assert_eq!(
            history_channels(&entries),
            [
                ("name:Same".to_owned(), "Same".to_owned()),
                ("id:UC1".to_owned(), "Same (UC1)".to_owned()),
                ("id:UC2".to_owned(), "Same (UC2)".to_owned()),
                ("id:UC3".to_owned(), "Unique".to_owned()),
            ]
        );
        // The channel filter uses the same identities.
        let ids = |channel: &str| {
            filter_history(&entries, "", false, "", "", channel, 0)
                .iter()
                .map(|entry| entry.video_id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("id:UC3"), ["3", "4"]);
        assert_eq!(ids("name:Same"), ["5"]);
    }

    #[test]
    fn history_filter_covers_whole_local_days() {
        // Watched 2023-11-14T22:13:20Z, already Nov 15 at UTC+8.
        let entries = vec![watched("1", "A", "Chan", "UC1", 1_700_000_000_000)];
        let count =
            |from: &str, to: &str| filter_history(&entries, "", false, from, to, "", 480).len();
        assert_eq!(count("2023-11-15", "2023-11-15"), 1);
        assert_eq!(count("2023-11-14", "2023-11-14"), 0);
        assert_eq!(count("", "2023-11-15"), 1);
        assert_eq!(count("2023-11-16", ""), 0);
        // Invalid range matches nothing; unparseable bound is open.
        assert_eq!(count("2023-11-16", "2023-11-15"), 0);
        assert_eq!(count("bogus", ""), 1);
    }

    #[test]
    fn history_search_is_fuzzy_unless_case_sensitive() {
        let entries = vec![
            watched("1", "Cooking Basics", "Kitchen", "UC1", 2),
            watched("2", "Travel Guide", "Wanderer", "UC2", 1),
        ];
        let ids = |query: &str, case_sensitive: bool| {
            filter_history(&entries, query, case_sensitive, "", "", "", 0)
                .iter()
                .map(|entry| entry.video_id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("cooking", false), ["1"]);
        assert_eq!(ids("wanderer", false), ["2"]);
        assert_eq!(ids("\"Cooking Basics\"", false), ["1"]);
        assert_eq!(ids("cooking", true), Vec::<String>::new());
        assert_eq!(ids("Cooking", true), ["1"]);
        assert_eq!(ids("", false), ["1", "2"]);
    }

    #[test]
    fn history_oldest_first_reverses_days_and_entries() {
        let now = 1_700_000_000_000;
        let entries = vec![
            entry("new", now),
            entry("old", now - 2 * DAY_MS),
            entry("mid", now - DAY_MS),
        ];
        let days = group_history_by_day_sorted(entries, now, 0, true);
        let ids: Vec<&str> = days
            .iter()
            .flat_map(|day| day.entries.iter().map(|entry| entry.video_id.as_str()))
            .collect();
        assert_eq!(ids, ["old", "mid", "new"]);
        assert_eq!(days[2].label, "Today");
    }

    #[test]
    fn history_pagination_cuts_across_day_groups_at_the_page_size() {
        // 150 entries over two days, plus a duplicate of the
        // newest that grouping collapses before the page count.
        let now = 1_700_000_000_000;
        let mut entries: Vec<HistoryEntry> = (0..150)
            .map(|index| {
                entry(
                    &format!("v{index}"),
                    now - i64::from(index / 80) * DAY_MS - i64::from(index),
                )
            })
            .collect();
        entries.push(entry("v0", now - 1_000));
        let days = group_history_by_day(entries, now, 0);
        assert_eq!(days.len(), 2);

        let (page, has_more) = paginate_history_days(days.clone(), HISTORY_PAGE_SIZE);
        assert!(has_more);
        assert_eq!(page[0].label, "Today");
        assert_eq!(page[0].entries.len(), 80);
        assert_eq!(page[1].entries.len(), 20);

        // The next page reveals the rest and the button goes away.
        let (page, has_more) = paginate_history_days(days.clone(), 2 * HISTORY_PAGE_SIZE);
        assert!(!has_more);
        assert_eq!(page.iter().map(|day| day.entries.len()).sum::<usize>(), 150);

        // A limit inside the first day drops later days whole, and
        // an exact fit leaves nothing behind the button.
        let (page, has_more) = paginate_history_days(days.clone(), 10);
        assert!(has_more);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].entries.len(), 10);
        let (_, has_more) = paginate_history_days(days, 150);
        assert!(!has_more);

        let (page, has_more) = paginate_history_days(Vec::new(), HISTORY_PAGE_SIZE);
        assert!(page.is_empty() && !has_more);
    }

    #[test]
    fn history_oldest_first_still_collapses_to_newest_and_caps_fields() {
        let entry = |title: &str, time: i64| HistoryEntry {
            video_id: "v1".to_owned(),
            title: title.to_owned(),
            time_watched_ms: time,
            ..Default::default()
        };
        let days = group_history_by_day_sorted(
            vec![entry("old", 1_000), entry("new", 2_000)],
            10_000,
            0,
            true,
        );
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].entries.len(), 1);
        assert_eq!(days[0].entries[0].title, "new");
        // Imported fields cap at 255 chars; extreme times do not
        // overflow the row label.
        let parsed = HistoryEntry::from_value(&serde_json::json!({
            "videoId": "v".repeat(1000),
            "title": "t".repeat(1000),
        }));
        assert_eq!(parsed.video_id.chars().count(), 255);
        assert_eq!(parsed.title.chars().count(), 255);
        assert_eq!(watched_time_label(i64::MAX, i64::MAX).len(), 5);
    }

    #[test]
    fn library_documents_clean_cap_and_gate_display_fields() {
        // Bidi/control characters drop and names cap, in history,
        // playlist, and channel documents alike.
        let history = HistoryEntry::from_value(&json!({
            "videoId": "v1", "title": format!("Ti\u{202e}tle\n{}", "x".repeat(400)),
            "author": "Chan\u{2066}nel", "authorId": "UC1"
        }));
        assert!(!history.title.contains('\u{202e}'));
        assert!(!history.title.contains('\n'));
        assert_eq!(history.title.chars().count(), 255);
        assert_eq!(history.author, "Channel");

        let playlists = playlists_from_values(&[
            json!({ "_id": "p1", "playlistName": format!("Mix\u{202e}{}", "y".repeat(600)) }),
            // An over-long id drops whole, never truncates into
            // another playlist's id.
            json!({ "_id": "p".repeat(600), "playlistName": "Huge id" }),
        ]);
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].name.chars().count(), 500);
        assert!(!playlists[0].name.contains('\u{202e}'));

        // A credentialed or script avatar never reaches `src`;
        // the usable `avatar` alias wins instead, and a relative
        // avatar still passes the gate.
        let channels = channels_from_values(&[
            json!({
                "id": "UC1", "name": "A\u{202e}nn", "handle": "@a\n nn",
                "thumbnail": "https://user:pw@example.test/a.jpg",
                "avatar": "https://example.test/a.jpg"
            }),
            json!({ "id": "UC2", "name": "Bob", "thumbnail": "javascript:alert(1)" }),
            json!({ "id": "c".repeat(600), "name": "Huge id" }),
        ]);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].name, "Ann");
        assert_eq!(channels[0].handle.as_deref(), Some("@a nn"));
        assert_eq!(
            channels[0].thumbnail.as_deref(),
            Some("https://example.test/a.jpg")
        );
        assert_eq!(channels[1].thumbnail, None);

        // Lists cap before sorting/mounting.
        let docs: Vec<Value> = (0..MAX_LIBRARY_LIST + 5)
            .map(|i| json!({ "id": format!("UC{i}"), "name": format!("C{i}") }))
            .collect();
        assert_eq!(channels_from_values(&docs).len(), MAX_LIBRARY_LIST);
        assert_eq!(clean_display("a\u{202e}b", 500), "ab");
    }
}
