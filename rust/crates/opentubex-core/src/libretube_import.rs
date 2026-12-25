//! Port of `src/renderer/helpers/import/libretube.js`, with the small
//! helpers it imports from `records.js`, `history.js` and `sharedUtils.js`
//! inlined (none has a standalone port of just those pieces).
//! The unit tests below mirror `tests/unit/libretube-import.test.mjs`.
//!
//! Loosely typed export data is the small [`Value`] below; `now` parameters
//! stand in for `Date.now()`.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    fn is_record(&self) -> bool {
        matches!(self, Value::Object(_))
    }

    fn is_nullish(&self) -> bool {
        matches!(self, Value::Null)
    }
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key)
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    field(value, key)
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportResult {
    pub records: Vec<Value>,
    pub skipped: usize,
    pub unknown_keys: Vec<String>,
}

fn import_result(records: Vec<Value>, skipped: usize) -> ImportResult {
    ImportResult {
        records,
        skipped,
        unknown_keys: Vec::new(),
    }
}

/// Made-up times one millisecond apart that end at `now`.
fn spaced_time(count: usize, now: f64, index: usize) -> f64 {
    now - (count as f64 - 1.0 - index as f64)
}

fn is_video_id(value: &str) -> bool {
    value.chars().count() == 11
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The ID of a YouTube video URL, or of a bare video ID.
fn parse_youtube_video_id(value: Option<&Value>) -> Option<String> {
    let url = value?.as_str()?.trim();
    if is_video_id(url) {
        return Some(url.to_string());
    }
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let (host, path_and_query) = match rest.split_once('/') {
        Some((host, tail)) => (host, format!("/{tail}")),
        None => (rest, String::new()),
    };
    let host = host.split(':').next().unwrap_or(host).to_lowercase();
    let host = ["www.", "m.", "music."]
        .iter()
        .find_map(|prefix| host.strip_prefix(prefix))
        .unwrap_or(&host);
    let (path, query) = match path_and_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path_and_query.as_str(), None),
    };
    let video_id = if host == "youtu.be" {
        path.strip_prefix('/').map(str::to_string)
    } else if host == "youtube.com" {
        query
            .and_then(|query| {
                query.split('&').find_map(|pair| {
                    pair.strip_prefix("v=")
                        .map(|v| v.split('#').next().unwrap_or(v).to_string())
                })
            })
            .or_else(|| {
                ["/shorts/", "/live/", "/embed/"]
                    .iter()
                    .find_map(|prefix| path.strip_prefix(prefix))
                    .map(|tail| tail.split('/').next().unwrap_or(tail).to_string())
            })
    } else {
        None
    }?;
    is_video_id(&video_id).then_some(video_id)
}

fn normalize_channel_id(value: Option<&Value>) -> String {
    let Some(text) = value.and_then(Value::as_str) else {
        return String::new();
    };
    let trimmed = text.trim();
    if is_channel_id(trimmed) {
        trimmed.to_string()
    } else {
        String::new()
    }
}

fn is_channel_id(text: &str) -> bool {
    text.len() == 24
        && text.starts_with("UC")
        && text[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn to_finite_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) if number.is_finite() => Some(*number),
        _ => None,
    }
}

fn subscription_arrays(data: &Value) -> Vec<&[Value]> {
    if !data.is_record() {
        return Vec::new();
    }
    ["localSubscriptions", "subscriptions"]
        .iter()
        .filter_map(|key| field(data, key).and_then(Value::as_array))
        .collect()
}

pub fn extract_channel_id_from_uploader_url(value: Option<&Value>) -> String {
    let Some(text) = value.and_then(Value::as_str) else {
        return String::new();
    };
    let trimmed = text.trim();
    // /(?:^|\/)channel\/(UC[\w-]{22})(?:[/?#]|$)/
    for (index, _) in trimmed.match_indices("channel/") {
        if index > 0 && !trimmed[..index].ends_with('/') {
            continue;
        }
        let rest = &trimmed[index + "channel/".len()..];
        if let Some(candidate) = rest.get(..24) {
            if is_channel_id(candidate) {
                let after = rest[24..].chars().next();
                if after.is_none() || matches!(after, Some('/' | '?' | '#')) {
                    return candidate.to_string();
                }
            }
        }
    }
    if trimmed.len() == 24 {
        return normalize_channel_id(Some(&Value::String(trimmed.to_string())));
    }
    String::new()
}

pub fn is_libretube_backup(data: &Value) -> bool {
    data.is_record()
        && (string_field(data, "format").as_deref() == Some("Piped")
            || field(data, "watchHistory").is_some_and(|v| v.as_array().is_some())
            || field(data, "subscriptions").is_some_and(|v| v.as_array().is_some())
            || field(data, "localSubscriptions").is_some_and(|v| v.as_array().is_some()))
}

pub fn get_libretube_subscriptions(backup_data: &Value) -> Vec<Value> {
    subscription_arrays(backup_data)
        .into_iter()
        .flat_map(|items| items.iter().cloned())
        .collect()
}

pub fn is_libretube_watch_history_backup(data: &Value) -> bool {
    is_libretube_backup(data) && field(data, "watchHistory").is_some_and(|v| v.as_array().is_some())
}

pub fn convert_libretube_subscription(subscription: &Value) -> Option<Value> {
    if !subscription.is_record() {
        return None;
    }
    let channel_id = [
        normalize_channel_id(field(subscription, "channelId")),
        normalize_channel_id(field(subscription, "id")),
        extract_channel_id_from_uploader_url(field(subscription, "url")),
    ]
    .into_iter()
    .find(|id| !id.is_empty())?;
    let thumbnail = string_field(subscription, "avatar")
        .or_else(|| string_field(subscription, "thumbnail"))
        .map(Value::String)
        .unwrap_or(Value::Null);
    Some(Value::Object(vec![
        ("id".into(), Value::String(channel_id)),
        (
            "name".into(),
            Value::String(string_field(subscription, "name").unwrap_or_default()),
        ),
        ("thumbnail".into(), thumbnail),
    ]))
}

pub fn convert_libretube_subscriptions(subscriptions: &[Value]) -> Vec<Value> {
    let mut converted = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for subscription in subscriptions {
        if let Some(record) = convert_libretube_subscription(subscription) {
            let id = string_field(&record, "id").unwrap_or_default();
            if !seen.contains(&id) {
                seen.push(id);
                converted.push(record);
            }
        }
    }
    converted
}

pub fn detect_subscription_json_format(data: &Value) -> Option<&'static str> {
    if data.as_array().is_some() {
        return Some("youtube");
    }
    if !data.is_record() {
        return None;
    }
    let arrays = subscription_arrays(data);
    if arrays.is_empty() {
        return None;
    }
    let subscriptions: Vec<&Value> = arrays.iter().flat_map(|items| items.iter()).collect();
    let has = |key: &str| {
        subscriptions
            .iter()
            .any(|s| s.is_record() && field(s, key).is_some_and(|v| !v.is_nullish()))
    };
    if (string_field(data, "format").as_deref() == Some("Piped")
        || field(data, "localSubscriptions").is_some_and(|v| v.as_array().is_some()))
        && subscriptions
            .iter()
            .any(|s| convert_libretube_subscription(s).is_some())
    {
        return Some("libretube-backup");
    }
    if has("channelId") {
        return Some("libretube-backup");
    }
    if field(data, "app_version").is_some_and(|v| !v.is_nullish()) || has("service_id") {
        return Some("newpipe");
    }
    if subscriptions.iter().any(|s| {
        s.is_record()
            && field(s, "id").is_some_and(|v| !v.is_nullish())
            && field(s, "channelId").is_none_or(|v| v.is_nullish())
            && field(s, "service_id").is_none_or(|v| v.is_nullish())
    }) {
        return Some("libretube-freetube");
    }
    None
}

/// From `history.js`: 90% watched, or within the last two minutes.
fn has_reached_watched_threshold(watch_progress: f64, length_seconds: f64) -> bool {
    if !watch_progress.is_finite() || !length_seconds.is_finite() || length_seconds <= 0.0 {
        return false;
    }
    watch_progress / length_seconds * 100.0 >= 90.0 || length_seconds - watch_progress <= 120.0
}

pub fn convert_libretube_watch_history(backup_data: &Value, now: f64) -> ImportResult {
    let empty = Vec::new();
    let history = field(backup_data, "watchHistory")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut positions: Vec<(String, f64)> = Vec::new();
    if let Some(items) = field(backup_data, "watchPositions").and_then(Value::as_array) {
        for position in items {
            if !position.is_record() {
                continue;
            }
            if let (Some(video_id), Some(value)) = (
                string_field(position, "videoId"),
                to_finite_number(field(position, "position")),
            ) {
                positions.retain(|(id, _)| *id != video_id);
                positions.push((video_id, value));
            }
        }
    }
    let mut records: Vec<Value> = Vec::new();
    let mut skipped = 0;
    for (index, item) in history.iter().enumerate() {
        let Some(video_id) = item
            .is_record()
            .then(|| string_field(item, "videoId"))
            .flatten()
        else {
            skipped += 1;
            continue;
        };
        let duration = to_finite_number(field(item, "duration"));
        let is_live = duration.is_none_or(|d| d <= 0.0);
        let watch_position = positions
            .iter()
            .find(|(id, _)| *id == video_id)
            .map(|(_, value)| *value);
        let (mut watch_progress, mut is_watched) =
            (duration.filter(|d| *d > 0.0).unwrap_or(0.0), true);
        if let (Some(position), Some(duration)) = (watch_position, duration.filter(|d| *d > 0.0)) {
            // LibreTube stores positions in milliseconds, durations in seconds.
            watch_progress = (position / 1000.0).clamp(0.0, duration);
            is_watched = has_reached_watched_threshold(watch_progress, duration);
        }
        let time_watched = spaced_time(history.len(), now, index);
        let record = Value::Object(vec![
            ("videoId".into(), Value::String(video_id.clone())),
            (
                "title".into(),
                field(item, "title")
                    .filter(|v| !v.is_nullish())
                    .cloned()
                    .unwrap_or_else(|| Value::String(String::new())),
            ),
            (
                "author".into(),
                field(item, "uploader")
                    .filter(|v| !v.is_nullish())
                    .cloned()
                    .unwrap_or_else(|| Value::String(String::new())),
            ),
            (
                "authorId".into(),
                Value::String(extract_channel_id_from_uploader_url(field(
                    item,
                    "uploaderUrl",
                ))),
            ),
            ("published".into(), Value::Number(time_watched)),
            ("timeWatched".into(), Value::Number(time_watched)),
            ("description".into(), Value::String(String::new())),
            (
                "lengthSeconds".into(),
                if is_live {
                    Value::Null
                } else {
                    Value::Number(duration.unwrap())
                },
            ),
            ("watchProgress".into(), Value::Number(watch_progress)),
            ("isWatched".into(), Value::Bool(is_watched)),
            ("isLive".into(), Value::Bool(is_live)),
            ("type".into(), Value::String("video".into())),
        ]);
        // A Map keyed by videoId: later entries replace earlier ones.
        records.retain(|r| string_field(r, "videoId").as_deref() != Some(&video_id));
        records.push(record);
    }
    import_result(records, skipped)
}

pub fn is_libretube_playlists_export(data: &Value) -> bool {
    data.is_record()
        && (field(data, "localPlaylists").is_some_and(|v| v.as_array().is_some())
            || (string_field(data, "format").as_deref() == Some("Piped")
                && field(data, "playlists").is_some_and(|v| v.as_array().is_some())))
}

fn with_add_times(mut videos: Vec<Value>, now: f64) -> Vec<Value> {
    let count = videos.len();
    for (index, video) in videos.iter_mut().enumerate() {
        if let Value::Object(entries) = video {
            entries.push((
                "timeAdded".into(),
                Value::Number(spaced_time(count, now, index)),
            ));
        }
    }
    videos
}

pub fn convert_libretube_playlists(data: &Value, now: f64) -> ImportResult {
    let mut playlists = Vec::new();
    let mut skipped = 0;
    let local = field(data, "localPlaylists").and_then(Value::as_array);
    if let Some(local) = local.filter(|items| !items.is_empty()) {
        for entry in local {
            let playlist = field(entry, "playlist").cloned().unwrap_or(Value::Null);
            let name = string_field(&playlist, "name");
            let videos = field(entry, "videos").and_then(Value::as_array);
            let (Some(name), Some(videos)) = (name.filter(|name| !name.trim().is_empty()), videos)
            else {
                skipped += 1;
                continue;
            };
            let videos: Vec<Value> = videos
                .iter()
                .filter_map(|item| {
                    let video_id = parse_youtube_video_id(field(item, "videoId"))?;
                    let title = string_field(item, "title")
                        .filter(|title| !title.is_empty())
                        .unwrap_or_else(|| video_id.clone());
                    let duration = to_finite_number(field(item, "duration"));
                    Some(Value::Object(vec![
                        ("videoId".into(), Value::String(video_id)),
                        ("title".into(), Value::String(title)),
                        (
                            "author".into(),
                            Value::String(string_field(item, "uploader").unwrap_or_default()),
                        ),
                        (
                            "authorId".into(),
                            Value::String(extract_channel_id_from_uploader_url(field(
                                item,
                                "uploaderUrl",
                            ))),
                        ),
                        (
                            "lengthSeconds".into(),
                            Value::Number(duration.filter(|d| *d > 0.0).unwrap_or(0.0)),
                        ),
                    ]))
                })
                .collect();
            let mut record = vec![("playlistName".into(), Value::String(name))];
            // An empty description must not replace a saved playlist's one.
            if let Some(description) =
                string_field(&playlist, "description").filter(|d| !d.trim().is_empty())
            {
                record.push(("description".into(), Value::String(description)));
            }
            record.push(("videos".into(), Value::Array(with_add_times(videos, now))));
            playlists.push(Value::Object(record));
        }
    } else if let Some(items) = field(data, "playlists").and_then(Value::as_array) {
        for playlist in items {
            let name = playlist
                .is_record()
                .then(|| string_field(playlist, "name"))
                .flatten()
                .filter(|name| !name.trim().is_empty());
            let videos = field(playlist, "videos").and_then(Value::as_array);
            let (Some(name), Some(videos)) = (name, videos) else {
                skipped += 1;
                continue;
            };
            let videos: Vec<Value> = videos
                .iter()
                .filter_map(|item| parse_youtube_video_id(Some(item)))
                .map(|video_id| {
                    Value::Object(vec![
                        ("videoId".into(), Value::String(video_id.clone())),
                        ("title".into(), Value::String(video_id)),
                        ("lengthSeconds".into(), Value::Number(0.0)),
                    ])
                })
                .collect();
            playlists.push(Value::Object(vec![
                ("playlistName".into(), Value::String(name)),
                ("videos".into(), Value::Array(with_add_times(videos, now))),
            ]));
        }
    }
    import_result(playlists, skipped)
}

pub fn is_libretube_search_history_backup(data: &Value) -> bool {
    is_libretube_backup(data)
        && field(data, "searchHistory").is_some_and(|v| v.as_array().is_some())
}

pub fn convert_libretube_search_history(backup_data: &Value, now: f64) -> ImportResult {
    let empty = Vec::new();
    let history = field(backup_data, "searchHistory")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut queries: Vec<(String, f64)> = Vec::new();
    let mut skipped = 0;
    for (index, item) in history.iter().enumerate() {
        let query = if item.is_record() {
            string_field(item, "query")
                .map(|q| q.trim().to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        if query.is_empty() {
            skipped += 1;
            continue;
        }
        queries.retain(|(existing, _)| *existing != query);
        queries.push((query, spaced_time(history.len(), now, index)));
    }
    let records = queries
        .into_iter()
        .map(|(query, last_updated_at)| {
            Value::Object(vec![
                ("_id".into(), Value::String(query.clone())),
                ("query".into(), Value::String(query)),
                ("lastUpdatedAt".into(), Value::Number(last_updated_at)),
            ])
        })
        .collect();
    import_result(records, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(entries: Vec<(&str, Value)>) -> Value {
        Value::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    fn s(text: &str) -> Value {
        Value::String(text.to_string())
    }

    fn n(number: f64) -> Value {
        Value::Number(number)
    }

    fn number_field(value: &Value, key: &str) -> f64 {
        match field(value, key) {
            Some(Value::Number(number)) => *number,
            other => panic!("{key}: {other:?}"),
        }
    }

    #[test]
    fn watch_positions_are_read_as_milliseconds() {
        let result = convert_libretube_watch_history(
            &obj(vec![
                (
                    "watchHistory",
                    Value::Array(vec![
                        obj(vec![
                            ("videoId", s("aaaaaaaaaaa")),
                            ("title", s("Early")),
                            ("duration", n(3600.0)),
                        ]),
                        obj(vec![
                            ("videoId", s("bbbbbbbbbbb")),
                            ("title", s("Finished")),
                            ("duration", n(600.0)),
                        ]),
                        obj(vec![("title", s("No video ID"))]),
                    ]),
                ),
                (
                    "watchPositions",
                    Value::Array(vec![
                        obj(vec![("videoId", s("aaaaaaaaaaa")), ("position", n(3600.0))]),
                        obj(vec![
                            ("videoId", s("bbbbbbbbbbb")),
                            ("position", n(590_000.0)),
                        ]),
                    ]),
                ),
            ]),
            1000.0,
        );
        assert_eq!(result.skipped, 1);
        let (early, finished) = (&result.records[0], &result.records[1]);
        assert_eq!(number_field(early, "watchProgress"), 3.6);
        assert_eq!(field(early, "isWatched"), Some(&Value::Bool(false)));
        assert_eq!(number_field(finished, "watchProgress"), 590.0);
        assert_eq!(field(finished, "isWatched"), Some(&Value::Bool(true)));
        assert!(number_field(finished, "timeWatched") > number_field(early, "timeWatched"));
    }

    fn local_playlist() -> Value {
        obj(vec![
            (
                "playlist",
                obj(vec![
                    ("id", n(1.0)),
                    ("name", s("Music")),
                    ("thumbnailUrl", s("")),
                    ("description", s("Songs")),
                ]),
            ),
            (
                "videos",
                Value::Array(vec![
                    obj(vec![
                        ("id", n(1.0)),
                        ("playlistId", n(1.0)),
                        ("videoId", s("aaaaaaaaaaa")),
                        ("title", s("First")),
                        ("uploader", s("Channel")),
                        ("uploaderUrl", s("/channel/UCaaaaaaaaaaaaaaaaaaaaaa")),
                        ("duration", n(60.0)),
                    ]),
                    obj(vec![
                        ("id", n(2.0)),
                        ("playlistId", n(1.0)),
                        ("videoId", s("not a video")),
                    ]),
                    obj(vec![
                        ("id", n(3.0)),
                        ("playlistId", n(1.0)),
                        ("videoId", s("bbbbbbbbbbb")),
                    ]),
                ]),
            ),
        ])
    }

    #[test]
    fn backups_import_their_local_playlists_with_video_details() {
        let backup = obj(vec![
            ("format", s("Piped")),
            ("version", n(1.0)),
            ("localPlaylists", Value::Array(vec![local_playlist()])),
            (
                "playlists",
                Value::Array(vec![obj(vec![
                    ("name", s("Music")),
                    ("type", s("playlist")),
                    ("visibility", s("private")),
                    (
                        "videos",
                        Value::Array(vec![s("https://www.youtube.com/watch?v=aaaaaaaaaaa")]),
                    ),
                ])]),
            ),
        ]);
        assert!(is_libretube_playlists_export(&backup));
        assert_eq!(
            convert_libretube_playlists(&backup, 1000.0).records,
            [obj(vec![
                ("playlistName", s("Music")),
                ("description", s("Songs")),
                (
                    "videos",
                    Value::Array(vec![
                        obj(vec![
                            ("videoId", s("aaaaaaaaaaa")),
                            ("title", s("First")),
                            ("author", s("Channel")),
                            ("authorId", s("UCaaaaaaaaaaaaaaaaaaaaaa")),
                            ("lengthSeconds", n(60.0)),
                            ("timeAdded", n(999.0)),
                        ]),
                        obj(vec![
                            ("videoId", s("bbbbbbbbbbb")),
                            ("title", s("bbbbbbbbbbb")),
                            ("author", s("")),
                            ("authorId", s("")),
                            ("lengthSeconds", n(0.0)),
                            ("timeAdded", n(1000.0)),
                        ]),
                    ]),
                ),
            ])]
        );
    }

    #[test]
    fn piped_playlist_exports_import_their_video_urls_in_order() {
        let piped = obj(vec![
            ("format", s("Piped")),
            ("version", n(1.0)),
            (
                "playlists",
                Value::Array(vec![
                    obj(vec![
                        ("name", s("Later")),
                        ("type", s("playlist")),
                        ("visibility", s("private")),
                        (
                            "videos",
                            Value::Array(vec![
                                s("https://youtube.com/watch?v=ccccccccccc"),
                                s("https://example.com/watch?v=ddddddddddd"),
                                s("https://youtu.be/eeeeeeeeeee"),
                            ]),
                        ),
                    ]),
                    obj(vec![
                        ("name", s("")),
                        (
                            "videos",
                            Value::Array(vec![s("https://youtube.com/watch?v=fffffffffff")]),
                        ),
                    ]),
                ]),
            ),
        ]);
        assert!(is_libretube_playlists_export(&piped));
        // Invidious exports have playlists too, but no format.
        assert!(!is_libretube_playlists_export(&obj(vec![
            ("watch_history", Value::Array(vec![])),
            ("playlists", Value::Array(vec![])),
        ])));
        let result = convert_libretube_playlists(&piped, 1000.0);
        assert_eq!(result.skipped, 1);
        assert_eq!(
            result.records,
            [obj(vec![
                ("playlistName", s("Later")),
                (
                    "videos",
                    Value::Array(vec![
                        obj(vec![
                            ("videoId", s("ccccccccccc")),
                            ("title", s("ccccccccccc")),
                            ("lengthSeconds", n(0.0)),
                            ("timeAdded", n(999.0)),
                        ]),
                        obj(vec![
                            ("videoId", s("eeeeeeeeeee")),
                            ("title", s("eeeeeeeeeee")),
                            ("lengthSeconds", n(0.0)),
                            ("timeAdded", n(1000.0)),
                        ]),
                    ]),
                ),
            ])]
        );
    }

    #[test]
    fn search_history_keeps_its_newest_last_search_on_top() {
        let result = convert_libretube_search_history(
            &obj(vec![(
                "searchHistory",
                Value::Array(vec![
                    obj(vec![("query", s("first"))]),
                    obj(vec![("query", s(" "))]),
                    obj(vec![("query", s("second"))]),
                    Value::Null,
                    obj(vec![("query", s("first "))]),
                ]),
            )]),
            1000.0,
        );
        assert_eq!(result.skipped, 2);
        let entries: Vec<(String, f64)> = result
            .records
            .iter()
            .map(|record| {
                (
                    string_field(record, "query").unwrap(),
                    number_field(record, "lastUpdatedAt"),
                )
            })
            .collect();
        assert_eq!(
            entries,
            [("second".to_string(), 998.0), ("first".to_string(), 1000.0)]
        );
    }
}
