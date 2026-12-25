//! Port of `src/renderer/helpers/import/newpipe.js`, with the small
//! helpers it imports from `records.js`, `libretube.js`, and `history.js`
//! inlined.
//! The unit tests below mirror `tests/unit/newpipe-import.test.mjs`.
//!
//! Unzipping the backup and reading its SQLite database stay with the
//! caller, which hands over the tables as [`Database`] rows; a file that
//! is no NewPipe backup (not a ZIP, or no `newpipe.db` entry) arrives as
//! `None`. Entries of other services than YouTube are skipped.

/// A SQLite cell value.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Number(f64),
    Text(String),
}

impl Cell {
    fn as_number(&self) -> Option<f64> {
        match self {
            Cell::Number(value) if value.is_finite() => Some(*value),
            _ => None,
        }
    }

    fn as_text(&self) -> &str {
        match self {
            Cell::Text(text) => text,
            _ => "",
        }
    }
}

/// One database row, by column name.
pub type Row = Vec<(String, Cell)>;

fn cell<'a>(row: &'a Row, column: &str) -> Option<&'a Cell> {
    row.iter()
        .find(|(name, _)| name == column)
        .map(|(_, value)| value)
}

fn number(row: &Row, column: &str) -> Option<f64> {
    cell(row, column).and_then(Cell::as_number)
}

fn text<'a>(row: &'a Row, column: &str) -> &'a str {
    cell(row, column).map(Cell::as_text).unwrap_or_default()
}

/// The tables of `newpipe.db`, as the caller's SQLite reader returns them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Database {
    pub tables: Vec<(String, Vec<Row>)>,
}

impl Database {
    pub fn rows(&self, table: &str) -> &[Row] {
        self.tables
            .iter()
            .find(|(name, _)| name == table)
            .map(|(_, rows)| rows.as_slice())
            .unwrap_or_default()
    }
}

pub const NEWPIPE_BACKUP_SECTIONS: [&str; 4] =
    ["subscriptions", "history", "playlists", "searchHistory"];

const YOUTUBE_SERVICE_ID: f64 = 0.0;
const LIVE_STREAM_TYPES: [&str; 2] = ["LIVE_STREAM", "AUDIO_LIVE_STREAM"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPipeSubscription {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub groups: Vec<String>,
}

/// A watch history record, with the defaults other apps' exports lack.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryRecord {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub published: f64,
    pub time_watched: f64,
    pub description: String,
    pub length_seconds: Option<f64>,
    pub watch_progress: f64,
    pub is_watched: bool,
    pub is_live: bool,
    pub record_type: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistVideo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub length_seconds: f64,
    pub published: Option<f64>,
    pub time_added: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewPipePlaylist {
    pub playlist_name: String,
    pub videos: Vec<PlaylistVideo>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchHistoryEntry {
    pub id: String,
    pub query: String,
    pub last_updated_at: f64,
}

/// The sections of one backup read; unrequested sections stay `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewPipeBackup {
    pub subscriptions: Option<Vec<NewPipeSubscription>>,
    pub history: Option<Vec<HistoryRecord>>,
    pub playlists: Option<Vec<NewPipePlaylist>>,
    pub search_history: Option<Vec<SearchHistoryEntry>>,
}

struct Stream {
    video_id: String,
    title: String,
    author: String,
    author_id: String,
    length_seconds: Option<f64>,
    published: f64,
    is_live: bool,
}

/// The YouTube videos of the streams table, by their row ID, in row order.
fn read_youtube_streams(database: &Database) -> Vec<(f64, Stream)> {
    let mut streams: Vec<(f64, Stream)> = Vec::new();
    for stream in database.rows("streams") {
        let video_id = if number(stream, "service_id") == Some(YOUTUBE_SERVICE_ID) {
            parse_youtube_video_id(text(stream, "url"))
        } else {
            None
        };
        let Some(video_id) = video_id else { continue };
        let is_live = LIVE_STREAM_TYPES.contains(&text(stream, "stream_type"));
        let title = text(stream, "title");
        let entry = Stream {
            title: if title.is_empty() {
                video_id.clone()
            } else {
                title.to_string()
            },
            video_id,
            author: text(stream, "uploader").to_string(),
            author_id: extract_channel_id_from_uploader_url(text(stream, "uploader_url")),
            length_seconds: match number(stream, "duration") {
                Some(duration) if !is_live && duration > 0.0 => Some(duration),
                _ => None,
            },
            published: match number(stream, "upload_date") {
                Some(date) if date > 0.0 => date,
                _ => 0.0,
            },
            is_live,
        };
        let uid = number(stream, "uid").unwrap_or(f64::NAN);
        if let Some(existing) = streams.iter_mut().find(|(id, _)| *id == uid) {
            existing.1 = entry;
        } else {
            streams.push((uid, entry));
        }
    }
    streams
}

fn stream_by_id(streams: &[(f64, Stream)], uid: f64) -> Option<&Stream> {
    streams
        .iter()
        .find(|(id, _)| *id == uid)
        .map(|(_, stream)| stream)
}

pub fn convert_newpipe_subscriptions(database: &Database) -> Vec<NewPipeSubscription> {
    let group_names: Vec<(f64, String)> = database
        .rows("feed_group")
        .iter()
        .map(|group| {
            (
                number(group, "uid").unwrap_or(f64::NAN),
                text(group, "name").trim().to_string(),
            )
        })
        .collect();
    let mut groups_by_subscription: Vec<(f64, Vec<String>)> = Vec::new();
    for join in database.rows("feed_group_subscription_join") {
        let group_id = number(join, "group_id").unwrap_or(f64::NAN);
        let Some(name) = group_names
            .iter()
            .find(|(uid, _)| *uid == group_id)
            .map(|(_, name)| name.clone())
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        let subscription_id = number(join, "subscription_id").unwrap_or(f64::NAN);
        if let Some(entry) = groups_by_subscription
            .iter_mut()
            .find(|(uid, _)| *uid == subscription_id)
        {
            entry.1.push(name);
        } else {
            groups_by_subscription.push((subscription_id, vec![name]));
        }
    }
    database
        .rows("subscriptions")
        .iter()
        .filter_map(|subscription| {
            let id = if number(subscription, "service_id") == Some(YOUTUBE_SERVICE_ID) {
                extract_channel_id_from_uploader_url(text(subscription, "url"))
            } else {
                String::new()
            };
            if id.is_empty() {
                return None;
            }
            let uid = number(subscription, "uid").unwrap_or(f64::NAN);
            let thumbnail = text(subscription, "avatar_url");
            Some(NewPipeSubscription {
                id,
                name: text(subscription, "name").to_string(),
                thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.to_string()),
                groups: groups_by_subscription
                    .iter()
                    .find(|(entry_uid, _)| *entry_uid == uid)
                    .map(|(_, groups)| groups.clone())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// Each video once, with its latest watch time and its resume position.
pub fn convert_newpipe_watch_history(database: &Database) -> Vec<HistoryRecord> {
    let streams = read_youtube_streams(database);
    let positions: Vec<(f64, Option<f64>)> = database
        .rows("stream_state")
        .iter()
        .map(|state| {
            (
                number(state, "stream_id").unwrap_or(f64::NAN),
                cell(state, "progress_time").and_then(Cell::as_number),
            )
        })
        .collect();
    let mut last_watched: Vec<(f64, f64)> = Vec::new();
    for history in database.rows("stream_history") {
        let stream_id = number(history, "stream_id").unwrap_or(f64::NAN);
        let Some(access_date) = number(history, "access_date") else {
            continue;
        };
        if stream_by_id(&streams, stream_id).is_none() {
            continue;
        }
        if let Some(entry) = last_watched.iter_mut().find(|(uid, _)| *uid == stream_id) {
            if access_date > entry.1 {
                entry.1 = access_date;
            }
        } else {
            last_watched.push((stream_id, access_date));
        }
    }

    let mut records: Vec<HistoryRecord> = Vec::new();
    for (stream_id, time_watched) in last_watched {
        let stream = stream_by_id(&streams, stream_id).expect("checked above");
        if records
            .iter()
            .find(|record| record.video_id == stream.video_id)
            .is_some_and(|record| record.time_watched > time_watched)
        {
            continue;
        }
        let position = positions
            .iter()
            .find(|(uid, _)| *uid == stream_id)
            .and_then(|(_, position)| *position);
        // NewPipe saves no position for videos played only briefly or with
        // resuming turned off, so like other imports they count as watched.
        let has_position = position.is_some() && stream.length_seconds.is_some();
        let watch_progress = if has_position {
            (position.unwrap() / 1000.0)
                .max(0.0)
                .min(stream.length_seconds.unwrap())
        } else {
            stream.length_seconds.unwrap_or(0.0)
        };
        let record = HistoryRecord {
            video_id: stream.video_id.clone(),
            title: stream.title.clone(),
            author: stream.author.clone(),
            author_id: stream.author_id.clone(),
            published: stream.published,
            time_watched,
            description: String::new(),
            length_seconds: stream.length_seconds,
            watch_progress,
            is_watched: if has_position {
                has_reached_watched_threshold(watch_progress, stream.length_seconds.unwrap())
            } else {
                true
            },
            is_live: stream.is_live,
            record_type: "video".to_string(),
        };
        if let Some(existing) = records
            .iter_mut()
            .find(|existing| existing.video_id == record.video_id)
        {
            *existing = record;
        } else {
            records.push(record);
        }
    }
    records
}

/// Local playlists with their YouTube videos in NewPipe's order. NewPipe
/// saves no add times, so spaced ones keep that order when sorting by
/// date added.
pub fn convert_newpipe_playlists(database: &Database, now: f64) -> Vec<NewPipePlaylist> {
    let streams = read_youtube_streams(database);
    let mut entries_by_playlist: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    for join in database.rows("playlist_stream_join") {
        let playlist_id = number(join, "playlist_id").unwrap_or(f64::NAN);
        let entry = (
            number(join, "stream_id").unwrap_or(f64::NAN),
            number(join, "join_index").unwrap_or(f64::NAN),
        );
        if let Some(existing) = entries_by_playlist
            .iter_mut()
            .find(|(uid, _)| *uid == playlist_id)
        {
            existing.1.push(entry);
        } else {
            entries_by_playlist.push((playlist_id, vec![entry]));
        }
    }

    let mut playlists = Vec::new();
    for playlist in database.rows("playlists") {
        let name = text(playlist, "name");
        if name.trim().is_empty() {
            continue;
        }
        let uid = number(playlist, "uid").unwrap_or(f64::NAN);
        let mut entries = entries_by_playlist
            .iter()
            .find(|(entry_uid, _)| *entry_uid == uid)
            .map(|(_, entries)| entries.clone())
            .unwrap_or_default();
        entries.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut videos: Vec<PlaylistVideo> = entries
            .iter()
            .filter_map(|(stream_id, _)| stream_by_id(&streams, *stream_id))
            .map(|stream| PlaylistVideo {
                video_id: stream.video_id.clone(),
                title: stream.title.clone(),
                author: stream.author.clone(),
                author_id: stream.author_id.clone(),
                length_seconds: stream.length_seconds.unwrap_or(0.0),
                published: (stream.published > 0.0).then_some(stream.published),
                time_added: 0.0,
            })
            .collect();
        // A playlist of another service's videos only.
        if !entries.is_empty() && videos.is_empty() {
            continue;
        }
        let count = videos.len();
        for (index, video) in videos.iter_mut().enumerate() {
            video.time_added = spaced_time(count, now, index);
        }
        playlists.push(NewPipePlaylist {
            playlist_name: name.to_string(),
            videos,
        });
    }
    playlists
}

/// Each YouTube search once, with its latest time.
pub fn convert_newpipe_search_history(database: &Database) -> Vec<SearchHistoryEntry> {
    let mut searches: Vec<SearchHistoryEntry> = Vec::new();
    for row in database.rows("search_history") {
        let query = if number(row, "service_id") == Some(YOUTUBE_SERVICE_ID) {
            text(row, "search").trim().to_string()
        } else {
            String::new()
        };
        let Some(creation_date) = number(row, "creation_date") else {
            continue;
        };
        if query.is_empty() {
            continue;
        }
        if let Some(entry) = searches.iter_mut().find(|entry| entry.query == query) {
            if creation_date > entry.last_updated_at {
                entry.last_updated_at = creation_date;
            }
        } else {
            searches.push(SearchHistoryEntry {
                id: query.clone(),
                query,
                last_updated_at: creation_date,
            });
        }
    }
    searches
}

/// Reads kinds of data from a NewPipe backup, all of them by default.
/// `None` when the file is no NewPipe backup (the caller found no
/// `newpipe.db` in the ZIP, or it was no ZIP at all). Unknown sections
/// are an error, as JavaScript throws.
pub fn read_newpipe_backup(
    database: Option<&Database>,
    sections: &[&str],
    now: f64,
) -> Result<Option<NewPipeBackup>, String> {
    for section in sections {
        if !NEWPIPE_BACKUP_SECTIONS.contains(section) {
            return Err(format!("Unknown NewPipe backup section: {section}"));
        }
    }
    let Some(database) = database else {
        return Ok(None);
    };
    let mut backup = NewPipeBackup::default();
    for section in sections {
        match *section {
            "subscriptions" => {
                backup.subscriptions = Some(convert_newpipe_subscriptions(database));
            }
            "history" => backup.history = Some(convert_newpipe_watch_history(database)),
            "playlists" => backup.playlists = Some(convert_newpipe_playlists(database, now)),
            "searchHistory" => {
                backup.search_history = Some(convert_newpipe_search_history(database));
            }
            _ => unreachable!("checked above"),
        }
    }
    Ok(Some(backup))
}

// --- Helpers inlined from records.js, libretube.js, and history.js ---

/// Made-up times one millisecond apart that end at `now`, for exports that
/// keep their order but no times.
fn spaced_time(count: usize, now: f64, index: usize) -> f64 {
    now - (count - 1 - index) as f64
}

fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The ID of a YouTube video URL, or of a bare video ID, as other apps
/// save them.
pub fn parse_youtube_video_id(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if is_video_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let (scheme, rest) = trimmed.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .or_else(|| host.strip_prefix("music."))
        .unwrap_or(&host);
    let (path, query) = match path_and_query.split_once('?') {
        Some((path, query)) => (path, query.split('#').next().unwrap_or_default()),
        None => (path_and_query.split('#').next().unwrap_or_default(), ""),
    };
    let video_id = if host == "youtu.be" {
        path.strip_prefix('/').map(str::to_string)
    } else if host == "youtube.com" {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("v="))
            .map(percent_decode)
            .or_else(|| {
                ["/shorts/", "/live/", "/embed/"]
                    .into_iter()
                    .find_map(|prefix| {
                        path.strip_prefix(prefix)
                            .map(|rest| rest.split('/').next().unwrap_or_default().to_string())
                    })
            })
    } else {
        None
    };
    video_id.filter(|id| is_video_id(id))
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let decoded = if bytes[index] == b'%' && index + 2 < bytes.len() {
            u8::from_str_radix(
                std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or(""),
                16,
            )
            .ok()
        } else {
            None
        };
        if let Some(byte) = decoded {
            out.push(byte);
            index += 3;
        } else if bytes[index] == b'+' {
            out.push(b' ');
            index += 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const YOUTUBE_CHANNEL_ID_LENGTH: usize = 24;

fn is_channel_id(value: &str) -> bool {
    value.len() == YOUTUBE_CHANNEL_ID_LENGTH
        && value.starts_with("UC")
        && value[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The channel ID of an uploader URL, or of a bare channel ID.
pub fn extract_channel_id_from_uploader_url(uploader_url: &str) -> String {
    let trimmed = uploader_url.trim();
    // /(?:^|\/)channel\/(UC[\w-]{22})(?:[/?#]|$)/
    let mut search_from = 0;
    while let Some(found) = trimmed[search_from..].find("channel/") {
        let start = search_from + found;
        let id_start = start + "channel/".len();
        let boundary_before = start == 0 || trimmed.as_bytes()[start - 1] == b'/';
        if boundary_before {
            let Some(candidate) = trimmed.get(id_start..id_start + YOUTUBE_CHANNEL_ID_LENGTH)
            else {
                search_from = start + 1;
                continue;
            };
            let after = trimmed[id_start + YOUTUBE_CHANNEL_ID_LENGTH..]
                .chars()
                .next();
            if is_channel_id(candidate) && after.is_none_or(|c| matches!(c, '/' | '?' | '#')) {
                return candidate.to_string();
            }
        }
        search_from = start + 1;
    }
    if trimmed.len() == YOUTUBE_CHANNEL_ID_LENGTH && is_channel_id(trimmed) {
        return trimmed.to_string();
    }
    String::new()
}

const DEFAULT_WATCHED_PERCENTAGE_THRESHOLD: f64 = 90.0;
const WATCHED_MAX_REMAINING_SECONDS: f64 = 120.0;

pub fn has_reached_watched_threshold(watch_progress: f64, length_seconds: f64) -> bool {
    if !watch_progress.is_finite() || !length_seconds.is_finite() || length_seconds <= 0.0 {
        return false;
    }
    let threshold = DEFAULT_WATCHED_PERCENTAGE_THRESHOLD;
    let has_reached_percentage = watch_progress / length_seconds * 100.0 >= threshold;
    let is_within_last_two_minutes =
        length_seconds - watch_progress <= WATCHED_MAX_REMAINING_SECONDS;
    has_reached_percentage && is_within_last_two_minutes
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    fn row(entries: Vec<(&str, Cell)>) -> Row {
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    fn num(value: f64) -> Cell {
        Cell::Number(value)
    }

    fn txt(value: &str) -> Cell {
        Cell::Text(value.to_string())
    }

    /// The backup the JS test builds in SQLite, as tables.
    fn backup_database() -> Database {
        let stream = |uid: f64,
                      service: f64,
                      url: &str,
                      title: &str,
                      kind: &str,
                      duration: f64,
                      upload: Option<f64>| {
            row(vec![
                ("uid", num(uid)),
                ("service_id", num(service)),
                ("url", txt(url)),
                ("title", txt(title)),
                ("stream_type", txt(kind)),
                ("duration", num(duration)),
                ("uploader", txt("Channel")),
                (
                    "uploader_url",
                    txt(&format!("https://www.youtube.com/channel/{CHANNEL}")),
                ),
                ("upload_date", upload.map(num).unwrap_or(Cell::Null)),
            ])
        };
        Database {
            tables: vec![
                (
                    "subscriptions".into(),
                    vec![
                        row(vec![
                            ("uid", num(1.0)),
                            ("service_id", num(0.0)),
                            (
                                "url",
                                txt(&format!("https://www.youtube.com/channel/{CHANNEL}")),
                            ),
                            ("name", txt("Channel")),
                            ("avatar_url", txt("https://yt3.example/avatar")),
                            ("notification_mode", num(0.0)),
                        ]),
                        row(vec![
                            ("uid", num(2.0)),
                            ("service_id", num(1.0)),
                            ("url", txt("https://soundcloud.com/someone")),
                            ("name", txt("Elsewhere")),
                            ("notification_mode", num(0.0)),
                        ]),
                    ],
                ),
                (
                    "feed_group".into(),
                    vec![row(vec![("uid", num(1.0)), ("name", txt("Music"))])],
                ),
                (
                    "feed_group_subscription_join".into(),
                    vec![row(vec![
                        ("group_id", num(1.0)),
                        ("subscription_id", num(1.0)),
                    ])],
                ),
                (
                    "streams".into(),
                    vec![
                        stream(
                            1.0,
                            0.0,
                            "https://www.youtube.com/watch?v=aaaaaaaaaaa",
                            "Started",
                            "VIDEO_STREAM",
                            600.0,
                            Some(1_600_000_000_000.0),
                        ),
                        stream(
                            2.0,
                            0.0,
                            "https://www.youtube.com/watch?v=bbbbbbbbbbb",
                            "Finished",
                            "VIDEO_STREAM",
                            300.0,
                            None,
                        ),
                        stream(
                            3.0,
                            0.0,
                            "https://www.youtube.com/watch?v=ccccccccccc",
                            "Live",
                            "LIVE_STREAM",
                            0.0,
                            None,
                        ),
                        stream(
                            4.0,
                            1.0,
                            "https://soundcloud.com/someone/track",
                            "Track",
                            "AUDIO_STREAM",
                            200.0,
                            None,
                        ),
                    ],
                ),
                (
                    "stream_history".into(),
                    vec![
                        row(vec![("stream_id", num(1.0)), ("access_date", num(1000.0))]),
                        row(vec![("stream_id", num(1.0)), ("access_date", num(4000.0))]),
                        row(vec![("stream_id", num(2.0)), ("access_date", num(2000.0))]),
                        row(vec![("stream_id", num(3.0)), ("access_date", num(3000.0))]),
                        row(vec![("stream_id", num(4.0)), ("access_date", num(5000.0))]),
                    ],
                ),
                (
                    "stream_state".into(),
                    vec![
                        row(vec![
                            ("stream_id", num(1.0)),
                            ("progress_time", num(30000.0)),
                        ]),
                        row(vec![
                            ("stream_id", num(2.0)),
                            ("progress_time", num(299000.0)),
                        ]),
                    ],
                ),
                (
                    "playlists".into(),
                    vec![
                        row(vec![("uid", num(1.0)), ("name", txt("Mix"))]),
                        row(vec![("uid", num(2.0)), ("name", txt("Tracks"))]),
                        row(vec![("uid", num(3.0)), ("name", txt("Empty"))]),
                    ],
                ),
                (
                    "playlist_stream_join".into(),
                    vec![
                        row(vec![
                            ("playlist_id", num(1.0)),
                            ("stream_id", num(2.0)),
                            ("join_index", num(1.0)),
                        ]),
                        row(vec![
                            ("playlist_id", num(1.0)),
                            ("stream_id", num(1.0)),
                            ("join_index", num(0.0)),
                        ]),
                        row(vec![
                            ("playlist_id", num(1.0)),
                            ("stream_id", num(4.0)),
                            ("join_index", num(2.0)),
                        ]),
                        row(vec![
                            ("playlist_id", num(1.0)),
                            ("stream_id", num(1.0)),
                            ("join_index", num(3.0)),
                        ]),
                        row(vec![
                            ("playlist_id", num(2.0)),
                            ("stream_id", num(4.0)),
                            ("join_index", num(0.0)),
                        ]),
                    ],
                ),
                (
                    "search_history".into(),
                    vec![
                        row(vec![
                            ("creation_date", num(100.0)),
                            ("service_id", num(0.0)),
                            ("search", txt("first")),
                        ]),
                        row(vec![
                            ("creation_date", num(200.0)),
                            ("service_id", num(0.0)),
                            ("search", txt("second")),
                        ]),
                        row(vec![
                            ("creation_date", num(300.0)),
                            ("service_id", num(0.0)),
                            ("search", txt("first")),
                        ]),
                        row(vec![
                            ("creation_date", num(400.0)),
                            ("service_id", num(1.0)),
                            ("search", txt("elsewhere")),
                        ]),
                    ],
                ),
            ],
        }
    }

    fn backup() -> NewPipeBackup {
        read_newpipe_backup(
            Some(&backup_database()),
            &NEWPIPE_BACKUP_SECTIONS,
            1_700_000_000_000.0,
        )
        .expect("known sections")
        .expect("a backup")
    }

    #[test]
    fn subscriptions_keep_their_groups() {
        assert_eq!(
            backup().subscriptions,
            Some(vec![NewPipeSubscription {
                id: CHANNEL.to_string(),
                name: "Channel".to_string(),
                thumbnail: Some("https://yt3.example/avatar".to_string()),
                groups: vec!["Music".to_string()],
            }])
        );
    }

    #[test]
    fn watch_history_keeps_last_watch_time_and_resume_position() {
        let records = backup().history.expect("history");
        #[allow(clippy::type_complexity)]
        let summary: Vec<(&str, f64, f64, bool, Option<f64>, bool, f64)> = records
            .iter()
            .map(|r| {
                (
                    r.video_id.as_str(),
                    r.time_watched,
                    r.watch_progress,
                    r.is_watched,
                    r.length_seconds,
                    r.is_live,
                    r.published,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "aaaaaaaaaaa",
                    4000.0,
                    30.0,
                    false,
                    Some(600.0),
                    false,
                    1_600_000_000_000.0
                ),
                ("bbbbbbbbbbb", 2000.0, 299.0, true, Some(300.0), false, 0.0),
                ("ccccccccccc", 3000.0, 0.0, true, None, true, 0.0),
            ]
        );
        assert_eq!(records[0].title, "Started");
        assert_eq!(records[0].author_id, CHANNEL);
    }

    #[test]
    fn playlists_keep_their_order_and_skip_other_services() {
        let playlists = backup().playlists.expect("playlists");
        let summary: Vec<(&str, Vec<&str>)> = playlists
            .iter()
            .map(|p| {
                (
                    p.playlist_name.as_str(),
                    p.videos.iter().map(|v| v.video_id.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("Mix", vec!["aaaaaaaaaaa", "bbbbbbbbbbb", "aaaaaaaaaaa"]),
                ("Empty", Vec::new()),
            ]
        );
        let first = &playlists[0].videos[0];
        let second = &playlists[0].videos[1];
        assert!(first.time_added < second.time_added);
        assert_eq!(first.video_id, "aaaaaaaaaaa");
        assert_eq!(first.title, "Started");
        assert_eq!(first.author, "Channel");
        assert_eq!(first.author_id, CHANNEL);
        assert_eq!(first.length_seconds, 600.0);
        assert_eq!(first.published, Some(1_600_000_000_000.0));
    }

    #[test]
    fn search_history_keeps_the_latest_time_of_each_search() {
        assert_eq!(
            backup().search_history,
            Some(vec![
                SearchHistoryEntry {
                    id: "first".to_string(),
                    query: "first".to_string(),
                    last_updated_at: 300.0,
                },
                SearchHistoryEntry {
                    id: "second".to_string(),
                    query: "second".to_string(),
                    last_updated_at: 200.0,
                },
            ])
        );
    }

    #[test]
    fn files_without_a_newpipe_database_are_no_backup() {
        assert_eq!(read_newpipe_backup(None, &["history"], 0.0), Ok(None));
        assert!(read_newpipe_backup(Some(&backup_database()), &["nope"], 0.0).is_err());
    }
}
