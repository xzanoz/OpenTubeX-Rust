//! OpenTubeX's and FreeTube's own exports, ported from
//! `src/renderer/helpers/import/freetube.js` (with the search-history
//! entry parsing of `src/search-history.js` and the shared import result
//! inlined).
//!
//! The exports hold one JSON record per row; loosely typed rows arrive as
//! the small [`Value`] below. The unit tests mirror the FreeTube cases in
//! `tests/unit/import-formats.test.mjs`.

/// A loosely typed value from an export file.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Record(Vec<(String, Value)>),
}

impl Value {
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Record(fields) => fields
                .iter()
                .rev()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(value) => Some(value),
            _ => None,
        }
    }
}

/// What a converter returns: the records to save, how many entries were
/// left out for lacking data, and the file keys the import ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportResult<T> {
    pub records: Vec<T>,
    pub skipped: usize,
    pub unknown_keys: Vec<String>,
}

const REQUIRED_HISTORY_KEYS: &[&str] = &[
    "author",
    "authorId",
    "isLive",
    "lengthSeconds",
    "published",
    "timeWatched",
    "title",
    "type",
    "videoId",
    "watchProgress",
];

const OPTIONAL_HISTORY_KEYS: &[&str] = &[
    // `_id` absent if marked as watched manually
    "_id",
    "lastViewedPlaylistId",
    "lastViewedPlaylistItemId",
    "lastViewedPlaylistType",
    "isMembersOnly",
    "isWatched",
    "viewCount",
    "description",
];

const IGNORED_HISTORY_KEYS: &[&str] = &["paid"];

/// The watch history export. Each record's latest row wins, in the
/// position of its first. Only the keys history saves are kept, so a
/// crafted export cannot smuggle other data in; records that lack a
/// required key are skipped.
pub fn convert_freetube_watch_history(rows: &[Value]) -> ImportResult<Vec<(String, Value)>> {
    let mut records: Vec<(String, Vec<(String, Value)>)> = Vec::new();
    let mut unknown_keys: Vec<String> = Vec::new();
    let mut skipped = 0;

    for row in rows {
        let Value::Record(fields) = row else {
            skipped += 1;
            continue;
        };
        let mut record: Vec<(String, Value)> = Vec::new();
        for (key, value) in fields {
            if REQUIRED_HISTORY_KEYS.contains(&key.as_str())
                || OPTIONAL_HISTORY_KEYS.contains(&key.as_str())
            {
                match record.iter_mut().find(|(name, _)| name == key) {
                    Some((_, slot)) => *slot = value.clone(),
                    None => record.push((key.clone(), value.clone())),
                }
            } else if !IGNORED_HISTORY_KEYS.contains(&key.as_str()) && !unknown_keys.contains(key) {
                unknown_keys.push(key.clone());
            }
        }
        if REQUIRED_HISTORY_KEYS
            .iter()
            .any(|key| !record.iter().any(|(name, _)| name == key))
        {
            skipped += 1;
            continue;
        }
        // FreeTube history export does not have this data if the video was
        // marked as watched manually, setting default value. A null
        // description defaults the same way (`?? ''`).
        match record.iter_mut().find(|(name, _)| name == "description") {
            Some((_, slot)) if *slot == Value::Null => {
                *slot = Value::String(String::new());
            }
            Some(_) => {}
            None => record.push(("description".to_string(), Value::String(String::new()))),
        }
        // The map key is the videoId value itself, of whatever type.
        let video_id = format!(
            "{:?}",
            record
                .iter()
                .find(|(name, _)| name == "videoId")
                .map(|(_, value)| value)
        );
        match records.iter_mut().find(|(id, _)| *id == video_id) {
            Some((_, slot)) => *slot = record,
            None => records.push((video_id, record)),
        }
    }

    ImportResult {
        records: records.into_iter().map(|(_, record)| record).collect(),
        skipped,
        unknown_keys,
    }
}

/// The filter settings of a search, normalized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSettings {
    pub prioritize: String,
    pub time: String,
    pub kind: String,
    pub duration: String,
    pub features: Vec<String>,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            prioritize: "relevance".to_string(),
            time: String::new(),
            kind: "all".to_string(),
            duration: String::new(),
            features: Vec::new(),
        }
    }
}

fn normalize_search_settings(settings: Option<&Value>) -> SearchSettings {
    let defaults = SearchSettings::default();
    let string = |key: &str, fallback: String| {
        settings
            .and_then(|settings| settings.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or(fallback)
    };
    let mut features: Vec<String> = Vec::new();
    if let Some(Value::Array(values)) = settings.and_then(|settings| settings.get("features")) {
        for value in values {
            if let Some(feature) = value.as_str() {
                if !features.iter().any(|known| known == feature) {
                    features.push(feature.to_string());
                }
            }
        }
        features.sort();
    }
    SearchSettings {
        prioritize: string("prioritize", defaults.prioritize),
        time: string("time", defaults.time),
        kind: string("type", defaults.kind),
        duration: string("duration", defaults.duration),
        features,
    }
}

/// A search history entry. Link entries open a video or channel instead of
/// searching for their query, the pasted link; `link_type` and `title`
/// are kept only when valid, as imports can contain anything.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHistoryEntry {
    pub id: String,
    pub query: String,
    pub last_updated_at: f64,
    pub search_settings: SearchSettings,
    pub link_type: Option<String>,
    pub title: Option<String>,
}

/// Reads a record of an OpenTubeX or FreeTube search history export:
/// `None` for a record without the required fields.
fn parse_exported_search_history_entry(record: &Value) -> Option<SearchHistoryEntry> {
    let id = record.get("_id")?.as_str()?;
    let last_updated_at = match record.get("lastUpdatedAt") {
        Some(Value::Number(value)) => *value,
        _ => return None,
    };
    let query = record
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_string();
    let search_settings = match record.get("searchSettings") {
        Some(settings @ Value::Record(_)) => normalize_search_settings(Some(settings)),
        _ => normalize_search_settings(None),
    };
    let link_type = record
        .get("linkType")
        .and_then(Value::as_str)
        .filter(|kind| matches!(*kind, "video" | "channel"))
        .map(str::to_string);
    let title = link_type.as_ref().and_then(|_| {
        record
            .get("title")
            .and_then(Value::as_str)
            .filter(|title| !title.trim().is_empty())
            .map(str::to_string)
    });
    Some(SearchHistoryEntry {
        id: id.to_string(),
        query,
        last_updated_at,
        search_settings,
        link_type,
        title,
    })
}

/// The search history export.
pub fn convert_freetube_search_history(rows: &[Value]) -> ImportResult<SearchHistoryEntry> {
    let mut records = Vec::new();
    let mut skipped = 0;
    for row in rows {
        match parse_exported_search_history_entry(row) {
            Some(entry) => records.push(entry),
            None => skipped += 1,
        }
    }
    ImportResult {
        records,
        skipped,
        unknown_keys: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(fields: Vec<(&str, Value)>) -> Value {
        Value::Record(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    fn text(value: &str) -> Value {
        Value::String(value.to_string())
    }

    fn freetube_record() -> Vec<(&'static str, Value)> {
        vec![
            ("_id", text("aaaaaaaaaaa")),
            ("author", text("Channel")),
            ("authorId", text("UCaaaaaaaaaaaaaaaaaaaaaa")),
            ("isLive", Value::Bool(false)),
            ("lengthSeconds", Value::Number(60.0)),
            ("published", Value::Number(1.0)),
            ("timeWatched", Value::Number(2.0)),
            ("title", text("Exported")),
            ("type", text("video")),
            ("videoId", text("aaaaaaaaaaa")),
            ("watchProgress", Value::Number(30.0)),
        ]
    }

    fn field<'a>(record: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
        record
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    #[test]
    fn history_keeps_only_saved_keys_and_skips_incomplete_records() {
        // Mirrors the import-formats test.
        let mut injected = freetube_record();
        injected.push(("paid", Value::Bool(false)));
        injected.push(("injected", text("value")));
        let untitled: Vec<_> = freetube_record()
            .into_iter()
            .map(|(key, value)| {
                if key == "videoId" {
                    (key, text("bbbbbbbbbbb"))
                } else {
                    (key, value)
                }
            })
            .filter(|(key, _)| *key != "title")
            .collect();
        let mut later = freetube_record();
        later.retain(|(key, _)| *key != "timeWatched");
        later.push(("timeWatched", Value::Number(3.0)));
        later.push(("description", text("Later row")));

        let result = convert_freetube_watch_history(&[
            record(injected),
            record(untitled),
            record(later),
            text("not a record"),
        ]);
        assert_eq!(result.records.len(), 1);
        assert_eq!(result.skipped, 2);
        assert_eq!(result.unknown_keys, ["injected"]);
        let kept = &result.records[0];
        assert_eq!(field(kept, "timeWatched"), Some(&Value::Number(3.0)));
        assert_eq!(field(kept, "description"), Some(&text("Later row")));
        assert_eq!(field(kept, "paid"), None);
        assert_eq!(field(kept, "injected"), None);
    }

    #[test]
    fn manually_watched_videos_get_an_empty_description() {
        let result = convert_freetube_watch_history(&[record(freetube_record())]);
        assert_eq!(result.skipped, 0);
        assert_eq!(result.unknown_keys, Vec::<String>::new());
        assert_eq!(field(&result.records[0], "description"), Some(&text("")));
    }

    #[test]
    fn search_history_entries_are_normalized_or_skipped() {
        let result = convert_freetube_search_history(&[
            record(vec![
                ("_id", text("query")),
                ("lastUpdatedAt", Value::Number(1.0)),
            ]),
            record(vec![
                ("_id", text("https://www.youtube.com/watch?v=aaaaaaaaaaa")),
                ("query", text("https://www.youtube.com/watch?v=aaaaaaaaaaa")),
                ("lastUpdatedAt", Value::Number(2.0)),
                ("linkType", text("video")),
                ("title", text("A video")),
                (
                    "searchSettings",
                    record(vec![
                        ("prioritize", text("date")),
                        (
                            "features",
                            Value::Array(vec![
                                text("hd"),
                                text("hd"),
                                Value::Number(3.0),
                                text("4k"),
                            ]),
                        ),
                    ]),
                ),
            ]),
            record(vec![("_id", text("no time"))]),
            text("not a record"),
        ]);
        assert_eq!(result.skipped, 2);
        assert_eq!(result.records.len(), 2);
        let plain = &result.records[0];
        assert_eq!(plain.query, "query");
        assert_eq!(plain.search_settings, SearchSettings::default());
        assert_eq!(plain.link_type, None);
        let link = &result.records[1];
        assert_eq!(link.link_type.as_deref(), Some("video"));
        assert_eq!(link.title.as_deref(), Some("A video"));
        assert_eq!(link.search_settings.prioritize, "date");
        assert_eq!(link.search_settings.features, ["4k", "hd"]);
    }
}
