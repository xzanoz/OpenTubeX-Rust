//! Backup and import document layer, mirroring
//! `src/renderer/helpers/unifiedBackup.js`, `src/datastores/backupReaders.js`
//! and `src/renderer/helpers/import/*.js` (formats, freetube, invidious,
//! libretube, newpipe, records, takeout) at the `serde_json::Value` level:
//! the unified backup's manifest and section documents, its validation and
//! merge rules, reading backup sections from collections of documents, and
//! converting other apps' exports (NewPipe, LibreTube/Piped, Invidious,
//! Google Takeout, FreeTube/OpenTubeX rows) into subscription, playlist,
//! history and search-history documents.
//!
//! Caller boundaries, where this layer is narrower than the source:
//! - No ZIP container: the unified backup and the NewPipe backup are ZIP
//!   archives in the source (fflate). This module reads and writes the
//!   archive *entries* (`name -> JSON text`) and, for NewPipe, the rows of
//!   its SQLite tables; packing/unpacking needs a ZIP crate the workspace
//!   does not have yet (`zip` with deflate is the obvious pick), and the
//!   caller reads `newpipe.db`'s tables (rusqlite is already a dependency)
//!   into row objects. Archive size limits that need the packed bytes are
//!   the caller's; entry and total uncompressed limits are enforced here.
//! - No clock: `createdAt` and every made-up import time take the caller's
//!   `now` (milliseconds), where the source calls `Date.now()` /
//!   `new Date().toISOString()`.
//! - Playlists are whole documents with their `videos` inline, as the
//!   backup holds them; merging child rows into playlist documents (the
//!   source's `childField`) is the caller's job, as in `crate::crud`.
//! - `Date.parse` is only the ISO 8601 forms Takeout writes, read as UTC
//!   when no offset is given; URL parsing normalizes scheme/host case,
//!   default ports and an empty path, without percent- or IDNA-normalizing.
//! - Applying a backup or import to the datastores (which records merge,
//!   replace or are skipped) stays with the caller; the pure merge rules
//!   of `unifiedBackup.js` are here, and [`replace_store_docs`] is the
//!   blunt whole-collection write.
//!
//! Coordinator wiring this module needs, outside this file:
//! - `pub mod backup;` in `lib.rs`. No new dependency for this layer; the
//!   ZIP container above is the one future addition.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

/// Opens one collection's documents for a backup scope.
pub type OpenCollection<'a> = dyn FnMut(Option<&str>, &str) -> BackupResult<Vec<Value>> + 'a;

type RecordCheck<'a> = dyn Fn(&Value) -> bool + 'a;

use crate::crud::CrudError;
use crate::DocStore;

/// The main profile's ID (`MAIN_PROFILE_ID` in `src/constants.js`).
pub const MAIN_PROFILE_ID: &str = "allChannels";
/// Every section a unified backup can hold, in manifest order.
pub const BACKUP_SECTIONS: [&str; 7] = [
    "settings",
    "profiles",
    "playlists",
    "history",
    "searchHistory",
    "watchStats",
    "commentPins",
];
/// The sections of the backups whose manifest does not list them.
const SECTIONS_BEFORE_MANIFEST_LIST: [&str; 6] = [
    "settings",
    "profiles",
    "playlists",
    "history",
    "searchHistory",
    "watchStats",
];
/// The sections a separate profile keeps for itself.
pub const PROFILE_DATA_SECTIONS: [&str; 5] = [
    "playlists",
    "history",
    "searchHistory",
    "watchStats",
    "commentPins",
];
/// The watch-stats document that keeps the historical adjustment.
pub const WATCH_STATS_MIGRATION_ID: &str = "history-watch-time-v1";
/// Largest packed backup archive the source accepts (caller's ZIP check).
pub const MAX_ARCHIVE_SIZE: usize = 128 * 1024 * 1024;
const MAX_ENTRY_SIZE: usize = 256 * 1024 * 1024;
const MAX_TOTAL_SIZE: usize = 256 * 1024 * 1024;

/// A backup or import failure; the message matches the source's `Error`.
#[derive(Debug)]
pub struct BackupError(pub String);

impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for BackupError {}

fn err(message: &str) -> BackupError {
    BackupError(message.to_owned())
}

pub type BackupResult<T> = std::result::Result<T, BackupError>;

/// What an import converter returns (`ImportResult` in `records.js`):
/// the records, how many entries were left out for lacking data, and the
/// file's keys the import ignored.
#[derive(Debug, Default, PartialEq)]
pub struct ImportResult {
    pub records: Vec<Value>,
    pub skipped: usize,
    pub unknown_keys: Vec<String>,
}

fn import_result(records: Vec<Value>, skipped: usize, unknown_keys: Vec<String>) -> ImportResult {
    ImportResult {
        records,
        skipped,
        unknown_keys,
    }
}

// --- Value helpers, with JavaScript semantics where the source relies on it

fn is_record(value: &Value) -> bool {
    value.is_object()
}

fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object().and_then(|object| object.get(key))
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

fn finite_num(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
}

/// A JS number as a `Value`: integral values stay integers, so `300`
/// does not come back as `300.0`.
fn js_num(number: f64) -> Value {
    if number.is_finite() && number.fract() == 0.0 && number.abs() < 9.0e15 {
        json!(number as i64)
    } else {
        serde_json::Number::from_f64(number).map_or(Value::Null, Value::Number)
    }
}

fn object(pairs: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.insert(key.to_owned(), value);
    }
    Value::Object(map)
}

/// `{ ...base, ...over }`: an overwritten key keeps its first position.
fn spread(base: &Value, over: &Value) -> Value {
    let mut map = base.as_object().cloned().unwrap_or_default();
    if let Some(over) = over.as_object() {
        for (key, value) in over {
            map.insert(key.clone(), value.clone());
        }
    }
    Value::Object(map)
}

/// A JS `Map` keyed by string, in insertion order. Setting an existing
/// key keeps its position unless `move_to_end` (the source's
/// `delete` + `set`, which leaves a hole the values skip). Indexed, as
/// scanning every saved record for each imported one is quadratic on
/// histories with tens of thousands of entries.
#[derive(Default)]
struct OrderedMap {
    entries: Vec<Option<(String, Value)>>,
    index: HashMap<String, usize>,
}

impl OrderedMap {
    fn set(&mut self, key: String, value: Value, move_to_end: bool) {
        match self.index.get(&key).copied() {
            Some(at) if !move_to_end => {
                self.entries[at].as_mut().unwrap().1 = value;
            }
            Some(at) => {
                self.entries[at] = None;
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push(Some((key, value)));
            }
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push(Some((key, value)));
            }
        }
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.index
            .get(key)
            .and_then(|at| self.entries[*at].as_ref())
            .map(|(_, value)| value)
    }

    fn values(self) -> Vec<Value> {
        self.entries
            .into_iter()
            .flatten()
            .map(|(_, value)| value)
            .collect()
    }
}

/// Canonical map key for a JSON value used as a JS `Map`/`Set` key.
fn value_key(value: &Value) -> String {
    match value {
        Value::String(text) => format!("s:{text}"),
        _ => format!("j:{value}"),
    }
}

fn is_video_id(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        text.len() == 11
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    })
}

fn is_channel_id(text: &str) -> bool {
    text.len() == 24
        && text.starts_with("UC")
        && text[2..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// `isValidSeparateProfileId`: 1-64 UTF-16 units and at most 64 UTF-8
/// bytes (a Rust string is always well-formed).
fn is_valid_separate_profile_id(id: &str) -> bool {
    !id.is_empty() && id.encode_utf16().count() <= 64 && id.len() <= 64
}

/// Made-up times one millisecond apart that end at `now`, for exports
/// that keep their order but no times (`spacedTimes` in `records.js`).
fn spaced_time(count: usize, now: i64, index: usize) -> i64 {
    now - (count as i64 - 1 - index as i64)
}

/// `hasReachedWatchedThreshold` with the default 90% threshold: at
/// least 90% watched and no more than two minutes remaining.
fn has_reached_watched_threshold(watch_progress: f64, length_seconds: f64) -> bool {
    if !watch_progress.is_finite() || !length_seconds.is_finite() || length_seconds <= 0.0 {
        return false;
    }
    watch_progress / length_seconds * 100.0 >= 90.0 && length_seconds - watch_progress <= 120.0
}

// --- The unified backup: entries, manifest, validation

/// Whether a section is held in a backup: later sections stay out of
/// backups that would hold nothing in them, so older versions, which
/// refuse sections they don't know, still restore the rest.
fn holds_section(section: &str, value: &Value) -> bool {
    section != "commentPins" || !value.is_array() || !value.as_array().unwrap().is_empty()
}

/// The entries of a unified backup (`createUnifiedBackup`), in archive
/// order: `manifest.json`, one `<section>.json` per held section, then
/// each separate profile's sections under `profile-data/<index>/`.
/// `data` holds the selected sections and, in `profileData`, each
/// separate profile's sections by its ID. `created_at` is the manifest
/// timestamp (ISO 8601, as `new Date().toISOString()` writes).
pub fn create_unified_backup_entries(
    data: &Value,
    created_at: &str,
) -> BackupResult<Vec<(String, String)>> {
    let selected: Vec<&str> = BACKUP_SECTIONS
        .into_iter()
        .filter(|section| get(data, section).is_some())
        .collect();
    if selected.is_empty() {
        return Err(err("No backup sections selected"));
    }
    // Each separate profile's held sections, in `profileData` order.
    let mut profile_data: Vec<(&str, Vec<&str>)> = Vec::new();
    if let Some(profiles) = get(data, "profileData").and_then(Value::as_object) {
        for (id, profile) in profiles {
            let sections: Vec<&str> = PROFILE_DATA_SECTIONS
                .into_iter()
                .filter(|section| {
                    selected.contains(section)
                        && get(profile, section).is_some_and(|value| holds_section(section, value))
                })
                .collect();
            if !sections.is_empty() {
                profile_data.push((id, sections));
            }
        }
    }
    let held: Vec<&str> = selected
        .iter()
        .copied()
        .filter(|section| {
            holds_section(section, get(data, section).unwrap())
                || profile_data
                    .iter()
                    .any(|(_, sections)| sections.contains(section))
        })
        .collect();
    // A backup of only empty sections still holds them, as readers need one.
    let sections = if held.is_empty() { selected } else { held };
    // Older versions would restore a separate profile as one sharing its data.
    let has_separate_profiles = sections.contains(&"profiles")
        && get(data, "profiles")
            .and_then(Value::as_array)
            .is_some_and(|profiles| {
                profiles
                    .iter()
                    .any(|profile| get(profile, "separate") == Some(&Value::Bool(true)))
            });
    let manifest = if !profile_data.is_empty() || has_separate_profiles {
        object(vec![
            ("format", json!("opentubex-backup")),
            ("version", json!(2)),
            ("createdAt", json!(created_at)),
            ("sections", json!(sections)),
            (
                "profileData",
                Value::Array(
                    profile_data
                        .iter()
                        .map(|(id, sections)| {
                            object(vec![("id", json!(id)), ("sections", json!(sections))])
                        })
                        .collect(),
                ),
            ),
        ])
    } else {
        object(vec![
            ("format", json!("opentubex-backup")),
            ("version", json!(1)),
            ("createdAt", json!(created_at)),
            ("sections", json!(sections)),
        ])
    };

    let mut entries = vec![("manifest.json".to_owned(), manifest.to_string())];
    let mut total_size = entries[0].1.len();
    let mut add = |entries: &mut Vec<(String, String)>, name: String, value: &Value| {
        let text = value.to_string();
        if text.len() > MAX_ENTRY_SIZE {
            return Err(err("Backup entry is too large"));
        }
        total_size += text.len();
        if total_size > MAX_TOTAL_SIZE {
            return Err(err("Backup data is too large"));
        }
        entries.push((name, text));
        Ok(())
    };
    for section in &sections {
        add(
            &mut entries,
            format!("{section}.json"),
            get(data, section).unwrap(),
        )?;
    }
    for (index, (id, profile_sections)) in profile_data.iter().enumerate() {
        let profile = get(get(data, "profileData").unwrap(), id).unwrap();
        for section in profile_sections {
            add(
                &mut entries,
                format!("profile-data/{index}/{section}.json"),
                get(profile, section).unwrap(),
            )?;
        }
    }
    Ok(entries)
}

fn valid_sections(list: Option<&Value>, allowed: &[&str]) -> Option<Vec<String>> {
    let list = list?.as_array()?;
    if list.is_empty() {
        return None;
    }
    let mut sections = Vec::new();
    for section in list {
        let section = section.as_str()?;
        if !allowed.contains(&section) || sections.iter().any(|seen| seen == section) {
            return None;
        }
        sections.push(section.to_owned());
    }
    Some(sections)
}

/// Reads a unified backup's entries (`readUnifiedBackup`): the manifest
/// and the section data, with `profileData` by profile ID when present.
/// Entry sizes are the JSON text lengths; the packed archive limit is
/// the caller's ZIP check.
pub fn read_unified_backup_entries(entries: &[(String, String)]) -> BackupResult<(Value, Value)> {
    let mut by_name: HashMap<&str, &str> = HashMap::new();
    let mut total_size = 0usize;
    for (name, text) in entries {
        if by_name.contains_key(name.as_str()) || text.len() > MAX_ENTRY_SIZE {
            return Err(err("Invalid backup archive"));
        }
        total_size += text.len();
        if total_size > MAX_TOTAL_SIZE {
            return Err(err("Invalid backup archive"));
        }
        by_name.insert(name, text);
    }
    let parse = |name: &str| -> BackupResult<Value> {
        serde_json::from_str(by_name[name]).map_err(|error| BackupError(error.to_string()))
    };
    if !by_name.contains_key("manifest.json") {
        return Err(err("Backup archive has missing or unexpected files"));
    }
    let manifest = parse("manifest.json")?;
    let version = get(&manifest, "version").and_then(Value::as_i64);
    if get(&manifest, "format").and_then(Value::as_str) != Some("opentubex-backup")
        || !matches!(version, Some(1 | 2))
    {
        return Err(err("Unsupported backup version"));
    }
    let sections = match get(&manifest, "sections") {
        None | Some(Value::Null) => SECTIONS_BEFORE_MANIFEST_LIST
            .iter()
            .map(|section| section.to_string())
            .collect(),
        Some(listed) => valid_sections(Some(listed), &BACKUP_SECTIONS)
            .ok_or_else(|| err("Invalid backup sections"))?,
    };
    let mut profile_data: Vec<(String, Vec<String>)> = Vec::new();
    if version == Some(2) {
        let listed = get(&manifest, "profileData")
            .and_then(Value::as_array)
            .ok_or_else(|| err("Invalid backup sections"))?;
        let allowed: Vec<&str> = PROFILE_DATA_SECTIONS
            .into_iter()
            .filter(|section| sections.iter().any(|held| held == section))
            .collect();
        for profile in listed {
            let id = get(profile, "id").and_then(Value::as_str);
            let profile_sections = valid_sections(get(profile, "sections"), &allowed);
            match (id, profile_sections) {
                (Some(id), Some(profile_sections))
                    if !id.is_empty()
                        && id != MAIN_PROFILE_ID
                        && !profile_data.iter().any(|(seen, _)| seen == id) =>
                {
                    profile_data.push((id.to_owned(), profile_sections));
                }
                _ => return Err(err("Invalid backup sections")),
            }
        }
    }
    let mut expected: HashSet<String> = sections
        .iter()
        .map(|section| format!("{section}.json"))
        .collect();
    expected.insert("manifest.json".to_owned());
    for (index, (_, profile_sections)) in profile_data.iter().enumerate() {
        for section in profile_sections {
            expected.insert(format!("profile-data/{index}/{section}.json"));
        }
    }
    if by_name.len() != expected.len() || by_name.keys().any(|name| !expected.contains(*name)) {
        return Err(err("Backup archive has missing or unexpected files"));
    }
    let mut data = Map::new();
    for section in &sections {
        data.insert(section.clone(), parse(&format!("{section}.json"))?);
    }
    let mut data = Value::Object(data);
    validate_unified_backup(&data)?;
    if !profile_data.is_empty() {
        let mut profiles = Map::new();
        for (index, (id, profile_sections)) in profile_data.iter().enumerate() {
            let mut section_data = Map::new();
            for section in profile_sections {
                section_data.insert(
                    section.clone(),
                    parse(&format!("profile-data/{index}/{section}.json"))?,
                );
            }
            let section_data = Value::Object(section_data);
            validate_unified_backup(&section_data)?;
            profiles.insert(id.clone(), section_data);
        }
        data.as_object_mut()
            .unwrap()
            .insert("profileData".to_owned(), Value::Object(profiles));
    }
    Ok((manifest, data))
}

/// `validateBackupWatchStats`: day records and a null-or-object adjustment.
pub fn validate_backup_watch_stats(backup: &Value) -> BackupResult<()> {
    let valid_record = |record: &Value| {
        is_record(record)
            && get(record, "date")
                .and_then(Value::as_str)
                .is_some_and(|date| {
                    let bytes = date.as_bytes();
                    bytes.len() == 10
                        && bytes.iter().enumerate().all(|(index, byte)| {
                            if index == 4 || index == 7 {
                                *byte == b'-'
                            } else {
                                byte.is_ascii_digit()
                            }
                        })
                })
            && finite_num(get(record, "seconds")).is_some_and(|seconds| seconds >= 0.0)
            && matches!(get(record, "channels"), None | Some(Value::Array(_)))
    };
    let valid = is_record(backup)
        && get(backup, "records")
            .and_then(Value::as_array)
            .is_some_and(|records| records.iter().all(valid_record))
        && matches!(
            get(backup, "adjustment"),
            Some(Value::Null) | Some(Value::Object(_))
        );
    if valid {
        Ok(())
    } else {
        Err(err("Invalid backup watchStats"))
    }
}

/// `validateUnifiedBackup`: each held section's records have the shape
/// the restore relies on.
pub fn validate_unified_backup(data: &Value) -> BackupResult<()> {
    if let Some(settings) = get(data, "settings") {
        if !is_record(settings) || get(settings, "__proto__").is_some() {
            return Err(err("Invalid backup settings"));
        }
        if let Some(profile_settings) = get(settings, "profileSettings") {
            let valid = profile_settings.as_object().is_some_and(|by_id| {
                by_id.iter().all(|(id, settings)| {
                    id != "__proto__" && is_record(settings) && get(settings, "__proto__").is_none()
                })
            });
            if !valid {
                return Err(err("Invalid backup settings"));
            }
        }
    }
    let non_negative = |record: &Value, key: &str| match get(record, key) {
        None => true,
        value => finite_num(value).is_some_and(|number| number >= 0.0),
    };
    let string_field =
        |record: &Value, key: &str| get(record, key).and_then(Value::as_str).is_some();
    let sections: [(&str, &RecordCheck); 5] = [
        ("profiles", &|record: &Value| {
            // A separate profile whose ID can't name its datastores would
            // silently share the others' data.
            is_record(record)
                && get(record, "_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| {
                        !id.is_empty()
                            && (get(record, "separate") != Some(&Value::Bool(true))
                                || id == MAIN_PROFILE_ID
                                || is_valid_separate_profile_id(id))
                            && if id == MAIN_PROFILE_ID {
                                matches!(
                                    get(record, "name"),
                                    Some(Value::Null) | Some(Value::String(_))
                                )
                            } else {
                                get(record, "name")
                                    .and_then(Value::as_str)
                                    .is_some_and(|name| !name.is_empty())
                            }
                    })
                && get(record, "subscriptions")
                    .and_then(Value::as_array)
                    .is_some_and(|channels| {
                        channels
                            .iter()
                            .all(|channel| is_record(channel) && string_field(channel, "id"))
                    })
        }),
        ("playlists", &|record: &Value| {
            is_record(record)
                && string_field(record, "_id")
                && string_field(record, "playlistName")
                && get(record, "videos")
                    .and_then(Value::as_array)
                    .is_some_and(|videos| {
                        videos
                            .iter()
                            .all(|video| is_record(video) && string_field(video, "videoId"))
                    })
        }),
        ("history", &|record: &Value| {
            is_record(record)
                && string_field(record, "videoId")
                && non_negative(record, "timeWatched")
                && non_negative(record, "watchProgress")
        }),
        ("searchHistory", &|record: &Value| {
            is_record(record) && string_field(record, "_id") && string_field(record, "query")
        }),
        ("commentPins", &|record: &Value| {
            is_record(record)
                && get(record, "_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| !id.is_empty())
                && get(record, "commentIds")
                    .and_then(Value::as_array)
                    .is_some_and(|ids| ids.iter().all(Value::is_string))
        }),
    ];
    for (section, valid) in sections {
        if let Some(records) = get(data, section) {
            if !records
                .as_array()
                .is_some_and(|records| records.iter().all(valid))
            {
                return Err(BackupError(format!("Invalid backup {section}")));
            }
        }
    }
    if let Some(watch_stats) = get(data, "watchStats") {
        validate_backup_watch_stats(watch_stats)?;
    }
    Ok(())
}

// --- Merge rules for restoring a backup or a subscription import

fn subscriptions_of(profile: &Value) -> Vec<Value> {
    get(profile, "subscriptions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Whether a profile keeps its own data is chosen when it is created. A
/// saved profile keeps that choice, and the main profile never keeps
/// its data apart (`withProfileSeparation`).
pub fn with_profile_separation(profile: &Value, current: Option<&Value>) -> Value {
    let id = get(profile, "_id").and_then(Value::as_str);
    let separate = id != Some(MAIN_PROFILE_ID)
        && (id.is_none() || id.is_some_and(is_valid_separate_profile_id))
        && match current {
            Some(current) => get(current, "separate") == Some(&Value::Bool(true)),
            None => get(profile, "separate") == Some(&Value::Bool(true)),
        };
    let mut map = profile.as_object().cloned().unwrap_or_default();
    map.shift_remove("separate");
    if separate {
        map.insert("separate".to_owned(), Value::Bool(true));
    }
    Value::Object(map)
}

/// Subscription imports add the channels a profile lacks and may set
/// its icon. The saved name, colors, and channels with their settings
/// stay as they are (`mergeImportedProfile`).
pub fn merge_imported_profile(current: Option<&Value>, imported: &Value) -> Value {
    let Some(current) = current else {
        return with_profile_separation(imported, None);
    };
    let mut subscribed: HashSet<String> = subscriptions_of(current)
        .iter()
        .map(|channel| value_key(get(channel, "id").unwrap_or(&Value::Null)))
        .collect();
    let mut subscriptions = subscriptions_of(current);
    for channel in subscriptions_of(imported) {
        let key = value_key(get(&channel, "id").unwrap_or(&Value::Null));
        if subscribed.insert(key) {
            subscriptions.push(channel);
        }
    }
    let mut merged = current.clone();
    if let Some(icon) = get(imported, "icon") {
        merged
            .as_object_mut()
            .unwrap()
            .insert("icon".to_owned(), icon.clone());
    }
    merged
        .as_object_mut()
        .unwrap()
        .insert("subscriptions".to_owned(), Value::Array(subscriptions));
    merged
}

/// A restored profile: the backup's fields over the saved ones, with
/// subscriptions merged by channel ID (`mergeBackupProfile`).
pub fn merge_backup_profile(current: Option<&Value>, imported: &Value) -> Value {
    let Some(current) = current else {
        return with_profile_separation(imported, None);
    };
    let mut subscriptions = OrderedMap::default();
    for channel in subscriptions_of(current)
        .into_iter()
        .chain(subscriptions_of(imported))
    {
        let key = value_key(get(&channel, "id").unwrap_or(&Value::Null));
        subscriptions.set(key, channel, false);
    }
    let mut merged = spread(current, imported);
    merged.as_object_mut().unwrap().insert(
        "subscriptions".to_owned(),
        Value::Array(subscriptions.values()),
    );
    with_profile_separation(&merged, Some(current))
}

/// Media from other sites is keyed by its plain web address; entries
/// with other addresses, such as ones with credentials, are left out
/// (`getExternalMediaHistoryId` / `normalizeImportedPlaylistVideos`).
fn external_media_id(video_id: &str) -> Option<String> {
    let (scheme, rest) = video_id.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    if rest.is_empty() || rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (authority, None),
    };
    if host.is_empty() {
        return None;
    }
    let default_port = if scheme == "http" { "80" } else { "443" };
    let port = port.filter(|port| *port != default_port);
    let tail = if tail.is_empty() || tail.starts_with(['?', '#']) {
        format!("/{tail}")
    } else {
        tail.to_owned()
    };
    Some(format!(
        "{scheme}://{}{}{tail}",
        host.to_ascii_lowercase(),
        port.map_or(String::new(), |port| format!(":{port}"))
    ))
}

fn is_external_media_id(video_id: Option<&Value>) -> bool {
    video_id.and_then(Value::as_str).is_some_and(|id| {
        let lower = id.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://")
    })
}

fn normalize_imported_playlist_videos(videos: &[Value]) -> Vec<Value> {
    videos
        .iter()
        .filter_map(|video| {
            if !is_external_media_id(get(video, "videoId")) {
                return Some(video.clone());
            }
            let video_id = get(video, "videoId").unwrap().as_str().unwrap();
            let normalized = external_media_id(video_id)?;
            if normalized == video_id {
                Some(video.clone())
            } else {
                let mut video = video.clone();
                video
                    .as_object_mut()
                    .unwrap()
                    .insert("videoId".to_owned(), json!(normalized));
                Some(video)
            }
        })
        .collect()
}

/// Playlists synced with YouTube only take YouTube videos
/// (`playlistTakesVideo`).
fn playlist_takes_video(playlist: &Value, video_id: Option<&Value>) -> bool {
    !truthy(get(playlist, "youTube")) || !is_external_media_id(video_id)
}

/// The playlist preference groups and their edit-time keys
/// (`PREFERENCE_GROUPS` in `playlist-preferences-sync.js`): boolean
/// fields normalize to `value === true`, the threshold to an integer
/// 0-100 or null.
const PREFERENCE_GROUPS: [(&str, &[&str]); 3] = [
    (
        "preferencesUpdatedAt",
        &["addVideosToTop", "shuffleByDefault", "removeWatchedVideos"],
    ),
    (
        "watchedThresholdUpdatedAt",
        &["removeWatchedVideosThreshold"],
    ),
    ("audioOnlyUpdatedAt", &["audioOnly"]),
];

fn normalize_preference(field: &str, value: Option<&Value>) -> Value {
    if field == "removeWatchedVideosThreshold" {
        match finite_num(value) {
            Some(number) if number.fract() == 0.0 && (0.0..=100.0).contains(&number) => {
                js_num(number)
            }
            _ => Value::Null,
        }
    } else {
        Value::Bool(value == Some(&Value::Bool(true)))
    }
}

/// Restored options are a new local edit, so sync keeps them over the
/// server's copy (`withRestoredPreferencesTime` + `stampPlaylistPreferenceEdits`).
fn with_restored_preferences_time(playlist: &Value, current: Option<&Value>, now: i64) -> Value {
    let mut restored = playlist.as_object().cloned().unwrap_or_default();
    for (timestamp_key, _) in PREFERENCE_GROUPS {
        match current.and_then(|current| get(current, timestamp_key)) {
            Some(value) => {
                restored.insert(timestamp_key.to_owned(), value.clone());
            }
            None => {
                restored.shift_remove(timestamp_key);
            }
        }
    }
    for (timestamp_key, fields) in PREFERENCE_GROUPS {
        let edited = fields.iter().any(|field| {
            restored.contains_key(*field)
                && match current {
                    None => true,
                    Some(current) => {
                        normalize_preference(field, restored.get(*field))
                            != normalize_preference(field, get(current, field))
                    }
                }
        });
        if edited {
            let previous = current.and_then(|current| finite_num(get(current, timestamp_key)));
            let stamp = match previous {
                Some(previous) if previous.fract() == 0.0 && previous.abs() < 9.0e15 => {
                    now.max(previous as i64 + 1)
                }
                _ => now,
            };
            restored.insert(timestamp_key.to_owned(), json!(stamp));
        }
    }
    Value::Object(restored)
}

/// A restored playlist: the backup's fields and videos merged into the
/// saved one, which keeps its `protected` flag (`mergeBackupPlaylist`).
/// Videos already saved (by playlist item ID, else by video ID and add
/// time) are not added twice.
pub fn merge_backup_playlist(current: Option<&Value>, backup: &Value, now: i64) -> Value {
    let linked_to = match current {
        Some(current) => spread(current, backup),
        None => backup.clone(),
    };
    let backup_videos = get(backup, "videos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let imported_videos: Vec<Value> = normalize_imported_playlist_videos(&backup_videos)
        .into_iter()
        .filter(|video| playlist_takes_video(&linked_to, get(video, "videoId")))
        .collect();
    let mut imported = backup.clone();
    imported
        .as_object_mut()
        .unwrap()
        .insert("videos".to_owned(), Value::Array(imported_videos.clone()));
    let Some(current) = current else {
        return with_restored_preferences_time(&imported, None, now);
    };
    let mut videos = get(current, "videos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // Indexed, as comparing every imported video with every saved one
    // takes minutes for playlists with tens of thousands of videos.
    let mut playlist_item_ids: HashSet<String> = HashSet::new();
    let mut times_added: HashMap<String, HashSet<String>> = HashMap::new();
    let add = |video: &Value,
               playlist_item_ids: &mut HashSet<String>,
               times_added: &mut HashMap<String, HashSet<String>>| {
        if let Some(item_id) = get(video, "playlistItemId").filter(|id| !id.is_null()) {
            playlist_item_ids.insert(value_key(item_id));
        }
        times_added
            .entry(value_key(get(video, "videoId").unwrap_or(&Value::Null)))
            .or_default()
            .insert(value_key(get(video, "timeAdded").unwrap_or(&Value::Null)));
    };
    for video in &videos {
        add(video, &mut playlist_item_ids, &mut times_added);
    }
    for video in imported_videos {
        let exists = match get(&video, "playlistItemId").filter(|id| !id.is_null()) {
            Some(item_id) => playlist_item_ids.contains(&value_key(item_id)),
            None => times_added
                .get(&value_key(get(&video, "videoId").unwrap_or(&Value::Null)))
                .is_some_and(|times| {
                    times.contains(&value_key(get(&video, "timeAdded").unwrap_or(&Value::Null)))
                }),
        };
        if !exists {
            add(&video, &mut playlist_item_ids, &mut times_added);
            videos.push(video);
        }
    }
    let mut merged = spread(current, &imported);
    let map = merged.as_object_mut().unwrap();
    match get(current, "protected") {
        Some(protected) => {
            map.insert("protected".to_owned(), protected.clone());
        }
        None => {
            map.shift_remove("protected");
        }
    }
    map.insert("videos".to_owned(), Value::Array(videos));
    with_restored_preferences_time(&merged, Some(current), now)
}

/// A restored history record: the newer watch wins, keeping the
/// furthest progress and either side's watched flag
/// (`mergeBackupHistoryRecord`).
pub fn merge_backup_history_record(current: Option<&Value>, imported: &Value) -> Value {
    let Some(current) = current else {
        return imported.clone();
    };
    // `updateWatchProgress` can create a record with progress but no
    // `timeWatched` or metadata.
    let current_time = finite_num(get(current, "timeWatched")).unwrap_or(f64::NEG_INFINITY);
    let newer = match finite_num(get(imported, "timeWatched")) {
        Some(imported_time) if imported_time > current_time => imported,
        _ => current,
    };
    let progress = |record: &Value| match get(record, "watchProgress") {
        None | Some(Value::Null) => 0.0,
        value => finite_num(value).unwrap_or(0.0),
    };
    let mut merged = newer.clone();
    let map = merged.as_object_mut().unwrap();
    map.insert(
        "watchProgress".to_owned(),
        js_num(progress(current).max(progress(imported))),
    );
    map.insert(
        "isWatched".to_owned(),
        Value::Bool(
            get(current, "isWatched") == Some(&Value::Bool(true))
                || get(imported, "isWatched") == Some(&Value::Bool(true)),
        ),
    );
    merged
}

/// A restored watch-stats day: more seconds wins; the same day without
/// its channels takes them from the backup
/// (`mergeBackupWatchStatsRecord`).
pub fn merge_backup_watch_stats_record(current: Option<&Value>, imported: &Value) -> Value {
    let Some(current) = current else {
        return imported.clone();
    };
    let imported_seconds = finite_num(get(imported, "seconds")).unwrap_or(f64::NAN);
    let current_seconds = finite_num(get(current, "seconds")).unwrap_or(f64::NAN);
    if imported_seconds > current_seconds {
        return imported.clone();
    }
    let attributed = |record: &Value| {
        get(record, "channels")
            .and_then(Value::as_array)
            .is_some_and(|channels| !channels.is_empty())
    };
    if imported_seconds == current_seconds && attributed(imported) && !attributed(current) {
        imported.clone()
    } else {
        current.clone()
    }
}

/// Which historical adjustment a restore keeps
/// (`mergeBackupWatchStatsAdjustment`); `None` is the source's `null`
/// result when both sides estimated at different speeds.
pub fn merge_backup_watch_stats_adjustment(
    current_records: &[Value],
    current_adjustment: Option<&Value>,
    imported_records: &[Value],
    imported_adjustment: Option<&Value>,
) -> Option<Value> {
    let has_estimate = |records: &[Value]| {
        records
            .iter()
            .any(|record| get(record, "historyEstimateApplied") == Some(&Value::Bool(true)))
    };
    if !has_estimate(imported_records) {
        return current_adjustment.cloned();
    }
    if has_estimate(current_records)
        && current_adjustment.and_then(|a| get(a, "defaultSpeed"))
            != imported_adjustment.and_then(|a| get(a, "defaultSpeed"))
    {
        return None;
    }
    imported_adjustment.cloned()
}

// --- Reading backup sections from collections (`backupReaders.js`)

/// Playlists synced from YouTube stay on YouTube. One whose sync ended
/// keeps `youTube: null` and is a regular playlist again.
pub fn is_backed_up_playlist(playlist: &Value) -> bool {
    !truthy(get(playlist, "youTube"))
}

fn cap_history_description(description: &Value) -> Value {
    match description.as_str() {
        Some(text) if text.chars().count() > 500 => {
            json!(text.chars().take(500).collect::<String>())
        }
        _ => description.clone(),
    }
}

/// `migrateLegacyHistoryRecord`: the watched status older versions did
/// not save, and the description shortened to 500 characters.
fn migrate_legacy_history_record(record: &Value) -> Value {
    let mut migrated = record.clone();
    if !matches!(get(record, "isWatched"), Some(Value::Bool(_))) {
        let same_time = |a: Option<&Value>, b: Option<&Value>| matches!((finite_num(a), finite_num(b)), (Some(a), Some(b)) if a == b);
        let legacy_takeout = get(record, "lengthSeconds") == Some(&Value::Null)
            && finite_num(get(record, "watchProgress")) == Some(1.0)
            && get(record, "description").and_then(Value::as_str) == Some("")
            && same_time(get(record, "published"), get(record, "timeWatched"))
            && matches!(get(record, "isLive"), Some(Value::Bool(_)))
            && get(record, "type").and_then(Value::as_str) == Some("video");
        let length = finite_num(get(record, "lengthSeconds"));
        let progress = finite_num(get(record, "watchProgress"));
        let legacy_libretube = matches!(length, Some(length) if length > 0.0)
            && matches!(progress, Some(progress) if (0.0..=1.0).contains(&progress))
            && get(record, "description").and_then(Value::as_str) == Some("")
            && same_time(get(record, "published"), get(record, "timeWatched"))
            && get(record, "isLive") == Some(&Value::Bool(false))
            && get(record, "type").and_then(Value::as_str) == Some("video");
        let map = migrated.as_object_mut().unwrap();
        if legacy_takeout {
            map.insert("isWatched".to_owned(), Value::Bool(true));
            map.insert("isLive".to_owned(), Value::Bool(false));
        } else if legacy_libretube {
            let watch_progress = progress.unwrap() * length.unwrap();
            map.insert("watchProgress".to_owned(), js_num(watch_progress));
            map.insert(
                "isWatched".to_owned(),
                Value::Bool(has_reached_watched_threshold(
                    watch_progress,
                    length.unwrap(),
                )),
            );
        } else {
            map.insert(
                "isWatched".to_owned(),
                Value::Bool(has_reached_watched_threshold(
                    progress.unwrap_or(f64::NAN),
                    length.unwrap_or(f64::NAN),
                )),
            );
        }
    }
    if let Some(description) = get(&migrated, "description").cloned() {
        let capped = cap_history_description(&description);
        if capped != description {
            migrated
                .as_object_mut()
                .unwrap()
                .insert("description".to_owned(), capped);
        }
    }
    migrated
}

/// One backup section's value from a collection's documents
/// (`backupReaders`): playlists without YouTube-synced ones, history
/// newest-first with one migrated record per video, searches newest
/// first, comment pins that restore something, and watch stats as
/// `{ records, adjustment }` with days oldest first.
pub fn backup_section_value(collection: &str, docs: &[Value]) -> Value {
    match collection {
        "playlists" => Value::Array(
            docs.iter()
                .filter(|playlist| is_backed_up_playlist(playlist))
                .cloned()
                .collect(),
        ),
        "history" => {
            // Like the app's history, keep only the newest record of a
            // video that older sync runs stored twice.
            let mut order: Vec<usize> = (0..docs.len()).collect();
            order.sort_by(|&a, &b| {
                let time = |index: usize| {
                    finite_num(get(&docs[index], "timeWatched")).unwrap_or(f64::NEG_INFINITY)
                };
                time(b)
                    .partial_cmp(&time(a))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.cmp(&b))
            });
            let mut seen: HashSet<String> = HashSet::new();
            let mut records = Vec::new();
            for index in order {
                let record = &docs[index];
                if seen.insert(value_key(get(record, "videoId").unwrap_or(&Value::Null))) {
                    records.push(migrate_legacy_history_record(record));
                }
            }
            Value::Array(records)
        }
        "searchHistory" => {
            let mut records = docs.to_vec();
            records.sort_by(|a, b| {
                let time = |record: &Value| {
                    finite_num(get(record, "lastUpdatedAt")).unwrap_or(f64::NEG_INFINITY)
                };
                time(b)
                    .partial_cmp(&time(a))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            Value::Array(records)
        }
        "commentPins" => Value::Array(
            docs.iter()
                // The records that only tell sync about removed pins
                // restore nothing.
                .filter(|record| {
                    get(record, "commentIds")
                        .and_then(Value::as_array)
                        .is_some_and(|ids| !ids.is_empty())
                })
                .cloned()
                .collect(),
        ),
        "watchStats" => {
            let mut records: Vec<Value> = docs
                .iter()
                .filter(|doc| get(doc, "date").is_some())
                .cloned()
                .collect();
            records.sort_by(|a, b| {
                get(a, "date")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .cmp(get(b, "date").and_then(Value::as_str).unwrap_or(""))
            });
            let adjustment = docs
                .iter()
                .find(|doc| {
                    get(doc, "_id").and_then(Value::as_str) == Some(WATCH_STATS_MIGRATION_ID)
                })
                .and_then(|doc| get(doc, "adjustment").cloned())
                .unwrap_or(Value::Null);
            object(vec![
                ("records", Value::Array(records)),
                ("adjustment", adjustment),
            ])
        }
        _ => Value::Null,
    }
}

fn read_scope(
    open: &mut OpenCollection,
    scope: Option<&str>,
    sections: &[&str],
) -> BackupResult<Map<String, Value>> {
    let mut data = Map::new();
    for section in sections {
        if PROFILE_DATA_SECTIONS.contains(section) {
            let docs = open(scope, section)?;
            data.insert(section.to_string(), backup_section_value(section, &docs));
        }
    }
    Ok(data)
}

/// The selected sections of a backup, for
/// [`create_unified_backup_entries`] (`readBackupData`). A complete
/// backup holds every separate profile's data too, in `profileData`.
/// `open(scope, collection)` returns a collection's documents: the main
/// scope is `None`, a separate profile's scope is its ID. `settings`
/// and `profiles` are the caller's, as the source reads them apart.
pub fn read_backup_data(
    sections: &[&str],
    settings: Option<Value>,
    profiles: &[Value],
    open: &mut OpenCollection,
) -> BackupResult<Value> {
    let data_sections: Vec<&str> = sections
        .iter()
        .copied()
        .filter(|section| PROFILE_DATA_SECTIONS.contains(section))
        .collect();
    let mut data = read_scope(open, None, &data_sections)?;
    if sections.contains(&"settings") {
        if let Some(settings) = settings {
            data.insert("settings".to_owned(), settings);
        }
    }
    if sections.contains(&"profiles") {
        data.insert("profiles".to_owned(), Value::Array(profiles.to_vec()));
    }
    let separate: Vec<&Value> = if data_sections.is_empty() {
        Vec::new()
    } else {
        profiles
            .iter()
            .filter(|profile| get(profile, "separate") == Some(&Value::Bool(true)))
            .collect()
    };
    if !separate.is_empty() {
        let mut profile_data = Map::new();
        for profile in separate {
            let id = get(profile, "_id").and_then(Value::as_str).unwrap_or("");
            let scope = read_scope(open, Some(id), &data_sections)?;
            profile_data.insert(id.to_owned(), Value::Object(scope));
        }
        data.insert("profileData".to_owned(), Value::Object(profile_data));
    }
    Ok(Value::Object(data))
}

/// Every document of a store, for [`backup_section_value`] and friends.
pub fn store_docs(store: &DocStore) -> Result<Vec<Value>, CrudError> {
    store.find(&json!({}))
}

/// Replaces a store's documents wholesale (`replaceAllAsync`).
pub fn replace_store_docs(store: &mut DocStore, docs: &[Value]) -> Result<(), CrudError> {
    store.replace_all(docs)
}

// --- Import converters (`src/renderer/helpers/import/`)

/// The ID of a YouTube video URL, or of a bare video ID, as other apps
/// save them (`parseYouTubeVideoId` in `records.js`).
pub fn parse_youtube_video_id(url: &Value) -> Option<String> {
    let trimmed = url.as_str()?.trim();
    if is_video_id(&json!(trimmed)) {
        return Some(trimmed.to_owned());
    }
    let (_, rest) = trimmed.split_once("://")?;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let host = ["www.", "m.", "music."]
        .iter()
        .find_map(|prefix| host.strip_prefix(prefix))
        .unwrap_or(&host);
    let (pathname, query) = match tail.split_once('?') {
        Some((pathname, query)) => (pathname, query.split('#').next().unwrap_or("")),
        None => (tail.split('#').next().unwrap_or(""), ""),
    };
    let video_id = if host == "youtu.be" {
        pathname.strip_prefix('/').map(str::to_owned)
    } else if host == "youtube.com" {
        query_param(query, "v").or_else(|| {
            ["shorts", "live", "embed"].iter().find_map(|kind| {
                pathname
                    .strip_prefix(&format!("/{kind}/"))
                    .map(|rest| rest.split('/').next().unwrap_or("").to_owned())
            })
        })
    } else {
        None
    }?;
    is_video_id(&json!(video_id)).then_some(video_id)
}

/// One `URLSearchParams` value: percent-decoded, `+` as a space.
fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(key) == name).then(|| percent_decode(value))
    })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 2;
                    }
                    Err(_) => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// A watch history record with the defaults other apps lack: a watched
/// video, titled with its ID, which the History page's repair action
/// replaces (`historyRecord` in `records.js`). `fields` override the
/// defaults in place and append after them, as the source's spread does.
fn history_record(video_id: &str, time_watched: Value, fields: Vec<(&str, Value)>) -> Value {
    let mut record = object(vec![
        ("videoId", json!(video_id)),
        ("title", json!(video_id)),
        ("author", json!("")),
        ("authorId", json!("")),
        ("published", json!(0)),
        ("timeWatched", time_watched),
        ("description", json!("")),
        ("lengthSeconds", Value::Null),
        ("watchProgress", json!(0)),
        ("isWatched", Value::Bool(true)),
        ("isLive", Value::Bool(false)),
        ("type", json!("video")),
    ]);
    let map = record.as_object_mut().unwrap();
    for (key, value) in fields {
        map.insert(key.to_owned(), value);
    }
    record
}

/// `normalizeSearchSettings` (`src/search-history.js`).
fn normalize_search_settings(settings: Option<&Value>) -> Value {
    let text = |key: &str, default: &str| {
        settings
            .and_then(|settings| get(settings, key))
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_owned()
    };
    let mut features: Vec<String> = settings
        .and_then(|settings| get(settings, "features"))
        .and_then(Value::as_array)
        .map(|features| {
            features
                .iter()
                .filter_map(|feature| feature.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    features.sort();
    features.dedup();
    object(vec![
        ("prioritize", json!(text("prioritize", "relevance"))),
        ("time", json!(text("time", ""))),
        ("type", json!(text("type", "all"))),
        ("duration", json!(text("duration", ""))),
        ("features", json!(features)),
    ])
}

fn default_search_settings() -> Value {
    normalize_search_settings(None)
}

/// A search-history entry with normalized settings, keeping a valid
/// link type and title (`normalizeSearchHistoryEntry`).
fn normalize_search_history_entry(entry: &Value) -> Value {
    let mut normalized = entry.as_object().cloned().unwrap_or_default();
    let link_type = normalized.shift_remove("linkType");
    let title = normalized.shift_remove("title");
    let query = match normalized.get("query").and_then(Value::as_str) {
        Some(query) => query.to_owned(),
        None => normalized
            .get("_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    };
    normalized.insert("query".to_owned(), json!(query));
    let settings = normalize_search_settings(normalized.get("searchSettings"));
    normalized.insert("searchSettings".to_owned(), settings);
    if matches!(
        link_type.as_ref().and_then(Value::as_str),
        Some("video" | "channel")
    ) {
        normalized.insert("linkType".to_owned(), link_type.unwrap());
        if title
            .as_ref()
            .and_then(Value::as_str)
            .is_some_and(|title| !title.trim().is_empty())
        {
            normalized.insert("title".to_owned(), title.unwrap());
        }
    }
    Value::Object(normalized)
}

// FreeTube / OpenTubeX rows (`freetube.js`)

const REQUIRED_HISTORY_KEYS: [&str; 10] = [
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
const OPTIONAL_HISTORY_KEYS: [&str; 8] = [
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

/// The watch history export. Each record's latest row wins; only the
/// keys history saves are kept.
pub fn convert_freetube_watch_history(rows: &[Value]) -> ImportResult {
    let mut history_items = OrderedMap::default();
    let mut unknown_keys: Vec<String> = Vec::new();
    let mut skipped = 0;
    for row in rows {
        let Some(row) = row.as_object() else {
            skipped += 1;
            continue;
        };
        let mut history_object = Map::new();
        for (key, value) in row {
            if REQUIRED_HISTORY_KEYS.contains(&key.as_str())
                || OPTIONAL_HISTORY_KEYS.contains(&key.as_str())
            {
                history_object.insert(key.clone(), value.clone());
            } else if key != "paid" && !unknown_keys.contains(key) {
                unknown_keys.push(key.clone());
            }
        }
        if REQUIRED_HISTORY_KEYS
            .iter()
            .any(|key| !history_object.contains_key(*key))
        {
            skipped += 1;
            continue;
        }
        // No description if the video was marked as watched manually.
        if matches!(history_object.get("description"), None | Some(Value::Null)) {
            history_object.insert("description".to_owned(), json!(""));
        }
        let key = value_key(history_object.get("videoId").unwrap());
        history_items.set(key, Value::Object(history_object), false);
    }
    import_result(history_items.values(), skipped, unknown_keys)
}

/// The search history export (`parseExportedSearchHistoryEntry` per row).
pub fn convert_freetube_search_history(rows: &[Value]) -> ImportResult {
    let mut entries = Vec::new();
    let mut skipped = 0;
    for row in rows {
        let entry = (|| {
            if !is_record(row)
                || get(row, "_id").and_then(Value::as_str).is_none()
                || get(row, "lastUpdatedAt").and_then(Value::as_f64).is_none()
            {
                return None;
            }
            let mut entry = object(vec![
                ("_id", get(row, "_id").unwrap().clone()),
                (
                    "query",
                    match get(row, "query").and_then(Value::as_str) {
                        Some(query) => json!(query),
                        None => get(row, "_id").unwrap().clone(),
                    },
                ),
                ("lastUpdatedAt", get(row, "lastUpdatedAt").unwrap().clone()),
            ]);
            let map = entry.as_object_mut().unwrap();
            if let Some(settings) = get(row, "searchSettings").filter(|s| is_record(s)) {
                map.insert("searchSettings".to_owned(), settings.clone());
            }
            if let Some(link_type) = get(row, "linkType") {
                map.insert("linkType".to_owned(), link_type.clone());
            }
            if let Some(title) = get(row, "title") {
                map.insert("title".to_owned(), title.clone());
            }
            Some(normalize_search_history_entry(&entry))
        })();
        match entry {
            Some(entry) => entries.push(entry),
            None => skipped += 1,
        }
    }
    import_result(entries, skipped, Vec::new())
}

// Invidious (`invidious.js`): video IDs only, oldest first.

pub fn is_invidious_watch_history_export(data: &Value) -> bool {
    is_record(data) && get(data, "watch_history").is_some_and(Value::is_array)
}

pub fn is_invidious_playlists_export(data: &Value) -> bool {
    is_invidious_watch_history_export(data) && get(data, "playlists").is_some_and(Value::is_array)
}

pub fn convert_invidious_watch_history(data: &Value, now: i64) -> ImportResult {
    let history = get(data, "watch_history")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut records = OrderedMap::default();
    let mut skipped = 0;
    // Invidious has no watch times; spacing them keeps the newest last
    // entry on top.
    for (index, video_id) in history.iter().enumerate() {
        if !is_video_id(video_id) {
            skipped += 1;
            continue;
        }
        let video_id = video_id.as_str().unwrap();
        records.set(
            video_id.to_owned(),
            history_record(
                video_id,
                json!(spaced_time(history.len(), now, index)),
                Vec::new(),
            ),
            true,
        );
    }
    import_result(records.values(), skipped, Vec::new())
}

pub fn convert_invidious_playlists(data: &Value, now: i64) -> ImportResult {
    let mut playlists = Vec::new();
    let mut skipped = 0;
    for playlist in get(data, "playlists")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let title = get(&playlist, "title").and_then(Value::as_str);
        let videos = get(&playlist, "videos").and_then(Value::as_array);
        // Invidious only saves titled playlists of valid video IDs, so
        // anything else was edited by hand.
        if !is_record(&playlist)
            || title.is_none_or(|title| title.trim().is_empty())
            || videos.is_none()
        {
            skipped += 1;
            continue;
        }
        let video_ids: Vec<&str> = videos
            .unwrap()
            .iter()
            .filter(|video_id| is_video_id(video_id))
            .map(|video_id| video_id.as_str().unwrap())
            .collect();
        let mut converted = object(vec![("playlistName", json!(title.unwrap()))]);
        // An empty description must not replace the one of a saved
        // playlist with this name.
        if let Some(description) = get(&playlist, "description")
            .and_then(Value::as_str)
            .filter(|description| !description.trim().is_empty())
        {
            converted
                .as_object_mut()
                .unwrap()
                .insert("description".to_owned(), json!(description));
        }
        converted.as_object_mut().unwrap().insert(
            "videos".to_owned(),
            Value::Array(
                video_ids
                    .iter()
                    .enumerate()
                    .map(|(index, video_id)| {
                        object(vec![
                            ("videoId", json!(video_id)),
                            ("title", json!(video_id)),
                            ("lengthSeconds", json!(0)),
                            ("timeAdded", json!(spaced_time(video_ids.len(), now, index))),
                        ])
                    })
                    .collect(),
            ),
        );
        playlists.push(converted);
    }
    import_result(playlists, skipped, Vec::new())
}

// LibreTube / Piped (`libretube.js`)

fn normalize_channel_id(channel_id: Option<&Value>) -> String {
    match channel_id.and_then(Value::as_str) {
        Some(text) if is_channel_id(text.trim()) => text.trim().to_owned(),
        _ => String::new(),
    }
}

/// The channel ID of an uploader URL, or of a bare channel ID
/// (`extractChannelIdFromUploaderUrl`).
pub fn extract_channel_id_from_uploader_url(uploader_url: Option<&Value>) -> String {
    let Some(text) = uploader_url.and_then(Value::as_str) else {
        return String::new();
    };
    let trimmed = text.trim();
    let mut search_from = 0;
    while let Some(found) = trimmed[search_from..].find("channel/") {
        let start = search_from + found;
        let preceded = start == 0 || trimmed.as_bytes()[start - 1] == b'/';
        let id_start = start + "channel/".len();
        let candidate = trimmed.get(id_start..id_start + 24).unwrap_or("");
        let followed = trimmed[id_start + candidate.len()..]
            .chars()
            .next()
            .is_none_or(|next| matches!(next, '/' | '?' | '#'));
        if preceded && is_channel_id(candidate) && followed {
            return candidate.to_owned();
        }
        search_from = start + 1;
    }
    if trimmed.len() == 24 {
        return normalize_channel_id(Some(&json!(trimmed)));
    }
    String::new()
}

pub fn is_libretube_backup(data: &Value) -> bool {
    is_record(data)
        && (get(data, "format").and_then(Value::as_str) == Some("Piped")
            || get(data, "watchHistory").is_some_and(Value::is_array)
            || get(data, "subscriptions").is_some_and(Value::is_array)
            || get(data, "localSubscriptions").is_some_and(Value::is_array))
}

fn subscription_arrays(data: &Value) -> Vec<Vec<Value>> {
    if !is_record(data) {
        return Vec::new();
    }
    ["localSubscriptions", "subscriptions"]
        .into_iter()
        .filter_map(|key| get(data, key).and_then(Value::as_array).cloned())
        .collect()
}

/// Every subscription of a LibreTube backup, local ones first.
pub fn get_libretube_subscriptions(data: &Value) -> Vec<Value> {
    subscription_arrays(data).into_iter().flatten().collect()
}

pub fn is_libretube_watch_history_backup(data: &Value) -> bool {
    is_libretube_backup(data) && get(data, "watchHistory").is_some_and(Value::is_array)
}

pub fn is_libretube_search_history_backup(data: &Value) -> bool {
    is_libretube_backup(data) && get(data, "searchHistory").is_some_and(Value::is_array)
}

pub fn is_libretube_playlists_export(data: &Value) -> bool {
    is_record(data)
        && (get(data, "localPlaylists").is_some_and(Value::is_array)
            || (get(data, "format").and_then(Value::as_str) == Some("Piped")
                && get(data, "playlists").is_some_and(Value::is_array)))
}

/// One LibreTube subscription as `{ id, name, thumbnail }`, or `None`
/// without a channel ID.
pub fn convert_libretube_subscription(subscription: &Value) -> Option<Value> {
    if !is_record(subscription) {
        return None;
    }
    let channel_id = [
        normalize_channel_id(get(subscription, "channelId")),
        normalize_channel_id(get(subscription, "id")),
        extract_channel_id_from_uploader_url(get(subscription, "url")),
    ]
    .into_iter()
    .find(|id| !id.is_empty())?;
    let thumbnail = ["avatar", "thumbnail"]
        .into_iter()
        .find_map(|key| get(subscription, key).and_then(Value::as_str))
        .map_or(Value::Null, |thumbnail| json!(thumbnail));
    Some(object(vec![
        ("id", json!(channel_id)),
        (
            "name",
            json!(get(subscription, "name")
                .and_then(Value::as_str)
                .unwrap_or("")),
        ),
        ("thumbnail", thumbnail),
    ]))
}

/// LibreTube subscriptions, first occurrence of each channel.
pub fn convert_libretube_subscriptions(subscriptions: &[Value]) -> Vec<Value> {
    let mut converted = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for subscription in subscriptions {
        if let Some(subscription) = convert_libretube_subscription(subscription) {
            let id = get(&subscription, "id").unwrap().as_str().unwrap();
            if seen.insert(id.to_owned()) {
                converted.push(subscription);
            }
        }
    }
    converted
}

/// Which app a subscription JSON file came from
/// (`detectSubscriptionJsonFormat`): `youtube`, `newpipe`,
/// `libretube-backup`, `libretube-freetube`, or `None`.
pub fn detect_subscription_json_format(data: &Value) -> Option<&'static str> {
    if data.is_array() {
        return Some("youtube");
    }
    if !is_record(data) {
        return None;
    }
    let arrays = subscription_arrays(data);
    if arrays.is_empty() {
        return None;
    }
    let subscriptions: Vec<Value> = arrays.into_iter().flatten().collect();
    let has = |key: &str| {
        subscriptions
            .iter()
            .any(|s| is_record(s) && get(s, key).is_some_and(|v| !v.is_null()))
    };
    if (get(data, "format").and_then(Value::as_str) == Some("Piped")
        || get(data, "localSubscriptions").is_some_and(Value::is_array))
        && subscriptions
            .iter()
            .any(|s| convert_libretube_subscription(s).is_some())
    {
        return Some("libretube-backup");
    }
    if has("channelId") {
        return Some("libretube-backup");
    }
    if get(data, "app_version").is_some_and(|v| !v.is_null()) || has("service_id") {
        return Some("newpipe");
    }
    if subscriptions.iter().any(|s| {
        is_record(s)
            && get(s, "id").is_some_and(|v| !v.is_null())
            && get(s, "channelId").is_none_or(Value::is_null)
            && get(s, "service_id").is_none_or(Value::is_null)
    }) {
        return Some("libretube-freetube");
    }
    None
}

pub fn convert_libretube_watch_history(data: &Value, now: i64) -> ImportResult {
    let mut positions: HashMap<String, f64> = HashMap::new();
    if let Some(watch_positions) = get(data, "watchPositions").and_then(Value::as_array) {
        for position in watch_positions {
            if is_record(position) {
                if let (Some(video_id), Some(position)) = (
                    get(position, "videoId").and_then(Value::as_str),
                    finite_num(get(position, "position")),
                ) {
                    positions.insert(video_id.to_owned(), position);
                }
            }
        }
    }
    let watch_history = get(data, "watchHistory")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // LibreTube backs up its history oldest first and has no watch
    // times, so spaced times keep its newest entry on top.
    let mut history_items = OrderedMap::default();
    let mut skipped = 0;
    for (index, item) in watch_history.iter().enumerate() {
        let Some(video_id) = get(item, "videoId").and_then(Value::as_str) else {
            skipped += 1;
            continue;
        };
        if !is_record(item) {
            skipped += 1;
            continue;
        }
        let duration = finite_num(get(item, "duration"));
        let is_live = duration.is_none_or(|duration| duration <= 0.0);
        let mut watch_progress = match duration {
            Some(duration) if duration > 0.0 => duration,
            _ => 0.0,
        };
        let mut is_watched = true;
        if let (Some(position), Some(duration)) = (positions.get(video_id), duration) {
            if duration > 0.0 {
                // LibreTube stores positions in milliseconds and
                // durations in seconds.
                watch_progress = (position / 1000.0).clamp(0.0, duration);
                is_watched = has_reached_watched_threshold(watch_progress, duration);
            }
        }
        let time_watched = spaced_time(watch_history.len(), now, index);
        let title = get(item, "title").cloned().unwrap_or(json!(""));
        let author = get(item, "uploader").cloned().unwrap_or(json!(""));
        history_items.set(
            video_id.to_owned(),
            history_record(
                video_id,
                json!(time_watched),
                vec![
                    ("title", title),
                    ("author", author),
                    (
                        "authorId",
                        json!(extract_channel_id_from_uploader_url(get(
                            item,
                            "uploaderUrl"
                        ))),
                    ),
                    // History page displays `published`; LibreTube does
                    // not store watch timestamps.
                    ("published", json!(time_watched)),
                    (
                        "lengthSeconds",
                        if is_live {
                            Value::Null
                        } else {
                            js_num(duration.unwrap())
                        },
                    ),
                    ("watchProgress", js_num(watch_progress)),
                    ("isWatched", Value::Bool(is_watched)),
                    ("isLive", Value::Bool(is_live)),
                ],
            ),
            false,
        );
    }
    import_result(history_items.values(), skipped, Vec::new())
}

fn with_add_times(videos: Vec<Value>, now: i64) -> Vec<Value> {
    let count = videos.len();
    videos
        .into_iter()
        .enumerate()
        .map(|(index, mut video)| {
            video.as_object_mut().unwrap().insert(
                "timeAdded".to_owned(),
                json!(spaced_time(count, now, index)),
            );
            video
        })
        .collect()
}

/// LibreTube backups and Piped's and LibreTube's playlist exports.
/// Videos whose details are missing use their ID as the title, which
/// the Playlists page's repair action replaces. Spaced add times keep
/// the saved order; they are made up, so a repeated import must match
/// videos by ID.
pub fn convert_libretube_playlists(data: &Value, now: i64) -> ImportResult {
    let mut playlists = Vec::new();
    let mut skipped = 0;
    let local = get(data, "localPlaylists").and_then(Value::as_array);
    if let Some(local) = local.filter(|local| !local.is_empty()) {
        for entry in local {
            let playlist = get(entry, "playlist").cloned().unwrap_or(Value::Null);
            let name = get(&playlist, "name").and_then(Value::as_str);
            let videos = get(entry, "videos").and_then(Value::as_array);
            if name.is_none_or(|name| name.trim().is_empty()) || videos.is_none() {
                skipped += 1;
                continue;
            }
            let videos: Vec<Value> = videos
                .unwrap()
                .iter()
                .filter_map(|item| {
                    let video_id = parse_youtube_video_id(get(item, "videoId")?)?;
                    let duration = finite_num(get(item, "duration"));
                    Some(object(vec![
                        ("videoId", json!(video_id)),
                        (
                            "title",
                            json!(get(item, "title")
                                .and_then(Value::as_str)
                                .filter(|title| !title.is_empty())
                                .unwrap_or(&video_id)),
                        ),
                        (
                            "author",
                            json!(get(item, "uploader").and_then(Value::as_str).unwrap_or("")),
                        ),
                        (
                            "authorId",
                            json!(extract_channel_id_from_uploader_url(get(
                                item,
                                "uploaderUrl"
                            ))),
                        ),
                        (
                            "lengthSeconds",
                            js_num(match duration {
                                Some(duration) if duration > 0.0 => duration,
                                _ => 0.0,
                            }),
                        ),
                    ]))
                })
                .collect();
            let mut converted = object(vec![("playlistName", json!(name.unwrap()))]);
            // An empty description must not replace the one of a saved
            // playlist with this name.
            if let Some(description) = get(&playlist, "description")
                .and_then(Value::as_str)
                .filter(|description| !description.trim().is_empty())
            {
                converted
                    .as_object_mut()
                    .unwrap()
                    .insert("description".to_owned(), json!(description));
            }
            converted.as_object_mut().unwrap().insert(
                "videos".to_owned(),
                Value::Array(with_add_times(videos, now)),
            );
            playlists.push(converted);
        }
    } else if let Some(piped) = get(data, "playlists").and_then(Value::as_array) {
        for playlist in piped {
            let name = get(playlist, "name").and_then(Value::as_str);
            let videos = get(playlist, "videos").and_then(Value::as_array);
            if !is_record(playlist)
                || name.is_none_or(|name| name.trim().is_empty())
                || videos.is_none()
            {
                skipped += 1;
                continue;
            }
            let videos: Vec<Value> = videos
                .unwrap()
                .iter()
                .filter_map(|video| {
                    let video_id = parse_youtube_video_id(video)?;
                    Some(object(vec![
                        ("videoId", json!(video_id.clone())),
                        ("title", json!(video_id)),
                        ("lengthSeconds", json!(0)),
                    ]))
                })
                .collect();
            playlists.push(object(vec![
                ("playlistName", json!(name.unwrap())),
                ("videos", Value::Array(with_add_times(videos, now))),
            ]));
        }
    }
    import_result(playlists, skipped, Vec::new())
}

/// LibreTube backs up its searches oldest first and without their times.
pub fn convert_libretube_search_history(data: &Value, now: i64) -> ImportResult {
    let search_history = get(data, "searchHistory")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut queries = OrderedMap::default();
    let mut skipped = 0;
    for (index, item) in search_history.iter().enumerate() {
        let query = if is_record(item) {
            get(item, "query")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
        } else {
            ""
        };
        if query.is_empty() {
            skipped += 1;
            continue;
        }
        queries.set(
            query.to_owned(),
            object(vec![
                ("_id", json!(query)),
                ("query", json!(query)),
                (
                    "lastUpdatedAt",
                    json!(spaced_time(search_history.len(), now, index)),
                ),
            ]),
            true,
        );
    }
    import_result(queries.values(), skipped, Vec::new())
}

// Google Takeout (`takeout.js`)

/// ISO 8601 as Takeout writes it (`Date.parse` for those forms):
/// `YYYY-MM-DD`, optionally `Thh:mm[:ss[.fff]]` and `Z` or an offset.
/// Without an offset the time is read as UTC.
fn parse_date_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let bytes = text.as_bytes();
    let digits = |from: usize, len: usize| -> Option<i64> {
        let part = text.get(from..from + len)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let (year, month, day) = (digits(0, 4)?, digits(5, 2)?, digits(8, 2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    let mut millis = days * 86_400_000;
    if bytes.len() == 10 {
        return Some(millis);
    }
    if !matches!(bytes[10], b'T' | b't' | b' ') || bytes.len() < 16 || bytes[13] != b':' {
        return None;
    }
    let (hour, minute) = (digits(11, 2)?, digits(14, 2)?);
    if hour > 23 || minute > 59 {
        return None;
    }
    millis += (hour * 3600 + minute * 60) * 1000;
    let mut rest = &text[16..];
    if let Some(seconds) = rest.strip_prefix(':') {
        let second: i64 = seconds.get(..2)?.parse().ok()?;
        if second > 59 {
            return None;
        }
        millis += second * 1000;
        rest = &seconds[2..];
        if let Some(fraction) = rest.strip_prefix('.') {
            let digits_len = fraction
                .bytes()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if digits_len == 0 {
                return None;
            }
            let fraction_ms: i64 = format!("{:0<3}", &fraction[..digits_len.min(3)])
                .parse()
                .ok()?;
            millis += fraction_ms;
            rest = &fraction[digits_len..];
        }
    }
    let rest = rest.trim();
    if rest.is_empty() || rest.eq_ignore_ascii_case("z") {
        return Some(millis);
    }
    let (sign, offset) = match rest.strip_prefix('+') {
        Some(offset) => (1, offset),
        None => (-1, rest.strip_prefix('-')?),
    };
    // `+hh:mm` or `+hhmm`, within a day, as `Date.parse` accepts.
    let offset = match offset.as_bytes() {
        [a, b, b':', c, d] if [a, b, c, d].iter().all(|byte| byte.is_ascii_digit()) => {
            offset.replace(':', "")
        }
        [a, b, c, d] if [a, b, c, d].iter().all(|byte| byte.is_ascii_digit()) => offset.to_owned(),
        _ => return None,
    };
    if !offset.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let offset_hour: i64 = offset[..2].parse().ok()?;
    let offset_minute: i64 = offset[2..].parse().ok()?;
    if offset_hour > 23 || offset_minute > 59 {
        return None;
    }
    let offset_ms = (offset_hour * 3600 + offset_minute * 60) * 1000;
    Some(millis - sign * offset_ms)
}

/// Takeout's text before watched titles in languages whose text is known.
const KNOWN_WATCHED_PREFIXES: [&str; 1] = ["Watched "];

/// Find the localized text around watched titles, such as "Watched "
/// in English. Removed videos are titled with their URL, which shows
/// the template exactly; otherwise use the known text, or the start
/// all titles share. Ads are not imported, but share the template.
fn find_watch_title_template(titled: &[(&str, &str)]) -> (String, String) {
    let mut templates: Vec<((String, String), usize)> = Vec::new();
    for (title, title_url) in titled {
        if let Some(index) = title.find(title_url) {
            let template = (
                title[..index].to_owned(),
                title[index + title_url.len()..].to_owned(),
            );
            match templates.iter_mut().find(|(seen, _)| *seen == template) {
                Some((_, count)) => *count += 1,
                None => templates.push((template, 1)),
            }
        }
    }
    if !templates.is_empty() {
        // The most common template; the first one wins ties, as `reduce`.
        let mut best = &templates[0];
        for template in &templates[1..] {
            if template.1 > best.1 {
                best = template;
            }
        }
        return best.0.clone();
    }
    if let Some(prefix) = KNOWN_WATCHED_PREFIXES.iter().find(|prefix| {
        !titled.is_empty() && titled.iter().all(|(title, _)| title.starts_with(**prefix))
    }) {
        return (prefix.to_string(), String::new());
    }
    let distinct: HashSet<&str> = titled.iter().map(|(title, _)| *title).collect();
    if distinct.len() < 2 {
        return (String::new(), String::new());
    }
    // Without a template, a shared ending may be part of every title,
    // so keep it.
    let first: Vec<char> = titled[0].0.chars().collect();
    let mut prefix_len = first.len();
    for (title, _) in &titled[1..] {
        let title: Vec<char> = title.chars().collect();
        let mut index = 0;
        while index < prefix_len && title.get(index) == first.get(index) {
            index += 1;
        }
        prefix_len = index;
    }
    let prefix: String = first[..prefix_len].iter().collect();
    // Titles can share their first letters. Keep whole words in
    // templates that separate them with spaces.
    if prefix.chars().any(char::is_whitespace) {
        let trimmed = prefix.trim_end_matches(|c: char| !c.is_whitespace());
        (trimmed.to_owned(), String::new())
    } else {
        (prefix, String::new())
    }
}

/// Case-insensitive replace-all, for the channel URL prefix Takeout
/// writes before author IDs.
fn replace_all_ignore_case(text: &str, from: &str, to: &str) -> String {
    let lower_text = text.to_ascii_lowercase();
    let lower_from = from.to_ascii_lowercase();
    let mut result = String::new();
    let mut rest = text;
    let mut rest_lower = lower_text.as_str();
    while let Some(index) = rest_lower.find(&lower_from) {
        result.push_str(&rest[..index]);
        result.push_str(to);
        rest = &rest[index + from.len()..];
        rest_lower = &rest_lower[index + from.len()..];
    }
    result.push_str(rest);
    result
}

/// Takeout's and YouTube's own watch history export. The preview and
/// the import read the same records.
pub fn parse_takeout_watch_history(history: &[Value]) -> ImportResult {
    let mut skipped = 0;
    let is_watch_url = |item: &Value| {
        get(item, "titleUrl")
            .and_then(Value::as_str)
            .is_some_and(|url| url.contains("www.youtube.com/watch?"))
    };
    let has_youtube = |item: &Value| {
        get(item, "products")
            .and_then(Value::as_array)
            .is_some_and(|products| products.iter().any(|p| p.as_str() == Some("YouTube")))
    };
    let titled: Vec<(&str, &str)> = history
        .iter()
        .filter(|item| has_youtube(item) && is_watch_url(item))
        .filter_map(|item| {
            Some((
                get(item, "title")?.as_str()?,
                get(item, "titleUrl")?.as_str()?,
            ))
        })
        .collect();
    let records: Vec<&Value> = history
        .iter()
        .filter(|item| {
            if !has_youtube(item)
                || !is_watch_url(item)
                || get(item, "details").is_some_and(|details| !details.is_null())
            {
                return false;
            }
            let valid = get(item, "title").and_then(Value::as_str).is_some()
                && get(item, "time")
                    .and_then(Value::as_str)
                    .and_then(parse_date_ms)
                    .is_some()
                && parse_youtube_video_id(get(item, "titleUrl").unwrap()).is_some();
            if !valid {
                skipped += 1;
            }
            valid
        })
        .collect();
    let (prefix, suffix) = find_watch_title_template(&titled);
    let known_keys = [
        "header",
        "description",
        "products",
        "details",
        "activityControls",
        "title",
        "titleUrl",
        "time",
        "subtitles",
    ];
    let mut unknown_keys: Vec<String> = Vec::new();
    let entries = records
        .iter()
        .map(|record| {
            if let Some(record) = record.as_object() {
                for key in record.keys() {
                    if !known_keys.contains(&key.as_str()) && !unknown_keys.contains(key) {
                        unknown_keys.push(key.clone());
                    }
                }
            }
            let author = get(record, "subtitles")
                .and_then(Value::as_array)
                .and_then(|subtitles| subtitles.first());
            let time_watched =
                parse_date_ms(get(record, "time").unwrap().as_str().unwrap()).unwrap();
            let title = get(record, "title").unwrap().as_str().unwrap();
            let title = if title.len() >= prefix.len() + suffix.len()
                && title.starts_with(&prefix)
                && title.ends_with(&suffix)
            {
                &title[prefix.len()..title.len() - suffix.len()]
            } else {
                title
            };
            history_record(
                &parse_youtube_video_id(get(record, "titleUrl").unwrap()).unwrap(),
                json!(time_watched),
                vec![
                    ("title", json!(title)),
                    (
                        "author",
                        json!(author
                            .and_then(|author| get(author, "name"))
                            .and_then(Value::as_str)
                            .unwrap_or("")),
                    ),
                    (
                        "authorId",
                        json!(author
                            .and_then(|author| get(author, "url"))
                            .and_then(Value::as_str)
                            .map(|url| replace_all_ignore_case(
                                url,
                                "https://www.youtube.com/channel/",
                                ""
                            ))
                            .unwrap_or_default()),
                    ),
                    ("published", json!(time_watched)),
                    ("watchProgress", json!(1)),
                ],
            )
        })
        .collect();
    import_result(entries, skipped, unknown_keys)
}

/// Takeout's and YouTube's own search history export.
pub fn parse_takeout_search_history(history: &[Value]) -> ImportResult {
    let mut entries = Vec::new();
    let mut skipped = 0;
    for entry in history {
        // `products?.includes(...)` also matches a plain string.
        let has_youtube = match get(entry, "products") {
            Some(Value::Array(products)) => products.iter().any(|p| p.as_str() == Some("YouTube")),
            Some(Value::String(products)) => products.contains("YouTube"),
            _ => false,
        };
        let title_url = get(entry, "titleUrl").and_then(Value::as_str);
        if !has_youtube
            || !title_url.is_some_and(|url| url.contains("youtube.com/results?search_query"))
            || get(entry, "details").is_some_and(|details| !details.is_null())
        {
            continue;
        }
        let query = title_url
            .and_then(|url| url.split_once('?'))
            .and_then(|(_, query)| {
                query_param(query.split('#').next().unwrap_or(""), "search_query")
            });
        let last_updated_at = get(entry, "time")
            .and_then(Value::as_str)
            .and_then(parse_date_ms);
        match (query.filter(|query| !query.is_empty()), last_updated_at) {
            (Some(query), Some(last_updated_at)) => entries.push(object(vec![
                ("_id", json!(query.clone())),
                ("query", json!(query)),
                ("lastUpdatedAt", json!(last_updated_at)),
                (
                    "searchSettings",
                    match get(entry, "searchSettings").filter(|s| is_record(s)) {
                        Some(settings) => normalize_search_settings(Some(settings)),
                        None => default_search_settings(),
                    },
                ),
            ])),
            _ => skipped += 1,
        }
    }
    import_result(entries, skipped, Vec::new())
}

/// `parseCsvRecords` (`youtube-takeout-zip.js`): RFC-style quoted
/// fields; `None` for malformed quoting.
fn parse_csv_records(content: &str) -> Option<Vec<Vec<String>>> {
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    let chars: Vec<char> = text.chars().collect();
    let mut records = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut closed_quote = false;
    let mut index = 0;
    while index < chars.len() {
        let char = chars[index];
        if quoted {
            if char == '"' {
                if chars.get(index + 1) == Some(&'"') {
                    field.push('"');
                    index += 1;
                } else {
                    quoted = false;
                    closed_quote = true;
                }
            } else {
                field.push(char);
            }
        } else if char == ',' || char == '\n' || char == '\r' {
            record.push(std::mem::take(&mut field));
            closed_quote = false;
            if char != ',' {
                records.push(std::mem::take(&mut record));
                if char == '\r' && chars.get(index + 1) == Some(&'\n') {
                    index += 1;
                }
            }
        } else if char == '"' && field.is_empty() && !closed_quote {
            quoted = true;
        } else if char == '"' || closed_quote {
            return None;
        } else {
            field.push(char);
        }
        index += 1;
    }
    if quoted {
        return None;
    }
    if !field.is_empty() || !record.is_empty() || closed_quote {
        record.push(field);
        records.push(record);
    }
    Some(records)
}

/// Group names from the cells after a channel title: `;`-separated,
/// trimmed, deduplicated (`parseImportedGroupNames`).
fn parse_imported_group_names(cells: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for cell in cells {
        for name in cell.split(';') {
            let name = name.trim();
            if !name.is_empty() && !names.iter().any(|seen| seen == name) {
                names.push(name.to_owned());
            }
        }
    }
    names
}

fn decode_xml_entities(value: &str) -> String {
    let mut result = String::new();
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        let Some(end) = rest[start..].find(';') else {
            result.push_str(&rest[start..]);
            return result;
        };
        let entity = &rest[start + 1..start + end];
        let decoded = if let Some(hex) = entity
            .strip_prefix("#x")
            .or_else(|| entity.strip_prefix("#X"))
        {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else if let Some(decimal) = entity.strip_prefix('#') {
            decimal.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            match entity.to_ascii_lowercase().as_str() {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => None,
            }
        };
        match decoded {
            Some(char) => result.push(char),
            None => result.push_str(&rest[start..=start + end]),
        }
        rest = &rest[start + end + 1..];
    }
    result.push_str(rest);
    result
}

/// The feeds of an OPML subscription list (`parseOpmlFeeds` in
/// `opml.js`): outline attributes read as text, folders outermost
/// first, except an outermost one containing every feed.
fn parse_opml_feeds(content: &str) -> Vec<(String, Option<String>, Vec<String>)> {
    // Commented-out outlines are not subscriptions.
    let mut markup = String::new();
    let mut rest = content;
    while let Some(start) = rest.find("<!--") {
        markup.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    markup.push_str(rest);
    let lower = markup.to_ascii_lowercase();
    // The first `<body` that opens the body, not e.g. a `<bodyx>` before it.
    let mut search_from = 0;
    let body = loop {
        let Some(found) = lower[search_from..].find("<body") else {
            return Vec::new();
        };
        let index = search_from + found;
        if lower[index + 5..]
            .chars()
            .next()
            .is_some_and(|next| next.is_whitespace() || next == '>')
        {
            break index;
        }
        search_from = index + 5;
    };
    let markup = &markup[body..];
    let lower = markup.to_ascii_lowercase();
    let mut feeds: Vec<(String, Option<String>, Vec<String>)> = Vec::new();
    let mut open_outlines: Vec<Option<String>> = Vec::new();
    let mut position = 0;
    while let Some(found) = lower[position..].find("<outline") {
        let start = position + found;
        let after = &lower[start + "<outline".len()..];
        let Some(tag_end) = ({
            let mut quote: Option<u8> = None;
            let mut found = None;
            for (offset, byte) in markup[start..].bytes().enumerate() {
                match quote {
                    Some(q) if byte == q => quote = None,
                    Some(_) => {}
                    None if byte == b'"' || byte == b'\'' => quote = Some(byte),
                    None if byte == b'>' => {
                        found = Some(offset);
                        break;
                    }
                    None => {}
                }
            }
            found
        }) else {
            break;
        };
        let tag = &markup[start..start + tag_end + 1];
        position = start + tag_end + 1;
        let boundary = after.chars().next();
        // The source's `\b` after "outline": not a word character.
        if !boundary.is_some_and(|c| !(c.is_ascii_alphanumeric() || c == '_')) {
            continue;
        }
        // Attribute name="value" / name='value' pairs.
        let mut values: HashMap<String, String> = HashMap::new();
        let inner = &tag["<outline".len()..tag.len() - 1];
        let inner_chars: Vec<(usize, char)> = inner.char_indices().collect();
        let mut index = 0;
        while index < inner_chars.len() {
            let (byte, char) = inner_chars[index];
            if !(char.is_alphanumeric() || matches!(char, '_' | ':' | '.' | '-')) {
                index += 1;
                continue;
            }
            let name_start = byte;
            while index < inner_chars.len()
                && (inner_chars[index].1.is_alphanumeric()
                    || matches!(inner_chars[index].1, '_' | ':' | '.' | '-'))
            {
                index += 1;
            }
            let name = &inner[name_start..inner_chars.get(index).map_or(inner.len(), |c| c.0)];
            let mut probe = index;
            while probe < inner_chars.len() && inner_chars[probe].1.is_whitespace() {
                probe += 1;
            }
            if probe >= inner_chars.len() || inner_chars[probe].1 != '=' {
                continue;
            }
            probe += 1;
            while probe < inner_chars.len() && inner_chars[probe].1.is_whitespace() {
                probe += 1;
            }
            if probe >= inner_chars.len() || !matches!(inner_chars[probe].1, '"' | '\'') {
                continue;
            }
            let quote = inner_chars[probe].1;
            let value_start = inner_chars[probe].0 + 1;
            let mut value_end = inner.len();
            let mut scan = probe + 1;
            while scan < inner_chars.len() {
                if inner_chars[scan].1 == quote {
                    value_end = inner_chars[scan].0;
                    break;
                }
                scan += 1;
            }
            values.insert(
                name.to_ascii_lowercase(),
                decode_xml_entities(&inner[value_start..value_end]),
            );
            index = scan + 1;
        }
        if let Some(xml_url) = values.get("xmlurl") {
            feeds.push((
                xml_url.clone(),
                values.get("title").or_else(|| values.get("text")).cloned(),
                open_outlines.iter().flatten().cloned().collect(),
            ));
        }
        if !tag.ends_with("/>") {
            let name = values
                .get("text")
                .or_else(|| values.get("title"))
                .map(|name| name.trim().to_owned());
            open_outlines.push(match name {
                Some(name) if !values.contains_key("xmlurl") && !name.is_empty() => Some(name),
                _ => None,
            });
        }
        // Closing tags between here and the next outline. Bound
        // the close search by the next open so a file of
        // self-closing outlines stays linear.
        loop {
            let next_open = lower[position..].find("<outline");
            let window_end = next_open.unwrap_or(lower.len() - position);
            let Some(close) = lower[position..position + window_end].find("</outline") else {
                break;
            };
            let close_start = position + close;
            let Some(close_end) = markup[close_start..].find('>') else {
                break;
            };
            if markup[close_start + "</outline".len()..close_start + close_end]
                .trim()
                .is_empty()
            {
                open_outlines.pop();
            }
            position = close_start + close_end + 1;
        }
    }
    // Exports wrap all feeds in one outline, such as "YouTube
    // Subscriptions", which does not group them.
    if let Some(wrapper) = feeds.first().and_then(|feed| feed.2.first()).cloned() {
        if feeds.iter().all(|feed| feed.2.first() == Some(&wrapper)) {
            for feed in &mut feeds {
                feed.2.remove(0);
            }
        }
    }
    feeds
}

/// The YouTube channel of a feed from a YouTube or Invidious
/// subscription export (`getOpmlYouTubeChannelId`).
fn opml_youtube_channel_id(xml_url: &str) -> Option<String> {
    let (_, rest) = xml_url.split_once("://")?;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let (pathname, query) = match tail.split_once('?') {
        Some((pathname, query)) => (pathname, query.split('#').next().unwrap_or("")),
        None => (tail.split('#').next().unwrap_or(""), ""),
    };
    let id = if (host == "youtube.com" || host == "www.youtube.com")
        && pathname == "/feeds/videos.xml"
    {
        query_param(query, "channel_id")
    } else {
        // Invidious exports, such as https://yewtu.be/feed/channel/{CHANNELID}
        let trimmed = pathname.strip_suffix('/').unwrap_or(pathname);
        trimmed
            .rsplit_once("/feed/channel/")
            .map(|(_, id)| id.to_owned())
            .filter(|id| !id.contains('/'))
    }?;
    is_channel_id(&id).then_some(id)
}

/// Takeout subscriptions from one file's path and text content
/// (`parseTakeoutSubscriptions`): CSV, OPML, or the JSON export.
pub fn parse_takeout_subscriptions(path: &str, content: &str) -> BackupResult<Vec<Value>> {
    let lower_path = path.to_ascii_lowercase();
    if lower_path.ends_with(".csv") {
        let rows = parse_csv_records(content).ok_or_else(|| err("Invalid subscriptions CSV"))?;
        let mut subscriptions = Vec::new();
        for fields in rows.into_iter().skip(1) {
            if fields.iter().all(|value| value.trim().is_empty()) {
                continue;
            }
            if fields.len() < 3 || fields[0].trim().is_empty() {
                return Err(err("Invalid subscription record"));
            }
            // Columns after the channel title can name groups.
            subscriptions.push(object(vec![
                ("id", json!(fields[0])),
                ("name", json!(fields[2])),
                ("thumbnail", Value::Null),
                ("groups", json!(parse_imported_group_names(&fields[3..]))),
            ]));
        }
        return Ok(subscriptions);
    }
    if lower_path.ends_with(".opml") {
        let feeds = parse_opml_feeds(content);
        if feeds.is_empty() {
            return Err(err("Invalid subscriptions file"));
        }
        return feeds
            .into_iter()
            .map(|(xml_url, title, folders)| {
                let id = opml_youtube_channel_id(&xml_url)
                    .ok_or_else(|| err("Invalid subscription feed"))?;
                Ok(object(vec![
                    ("id", json!(id)),
                    ("name", title.map_or(Value::Null, |title| json!(title))),
                    ("thumbnail", Value::Null),
                    ("groups", json!(folders)),
                ]))
            })
            .collect();
    }
    let channels: Value =
        serde_json::from_str(content).map_err(|error| BackupError(error.to_string()))?;
    let channels = channels
        .as_array()
        .ok_or_else(|| err("Invalid subscription record"))?;
    channels
        .iter()
        .map(|channel| {
            let snippet = get(channel, "snippet").cloned().unwrap_or(Value::Null);
            let id = get(&snippet, "resourceId")
                .and_then(|resource| get(resource, "channelId"))
                .filter(|id| truthy(Some(id)))
                .ok_or_else(|| err("Invalid subscription record"))?;
            let mut subscription = object(vec![("id", id.clone())]);
            let map = subscription.as_object_mut().unwrap();
            if let Some(name) = get(&snippet, "title") {
                map.insert("name".to_owned(), name.clone());
            }
            let thumbnail = get(&snippet, "thumbnails")
                .and_then(|thumbnails| get(thumbnails, "default"))
                .and_then(|default| get(default, "url"))
                .cloned()
                .unwrap_or(Value::Null);
            map.insert("thumbnail".to_owned(), thumbnail);
            Ok(subscription)
        })
        .collect()
}

// NewPipe (`newpipe.js`): the rows of `newpipe.db`'s tables, by table
// name. Entries of other services than YouTube are skipped.

/// The sections a NewPipe backup holds.
pub const NEWPIPE_BACKUP_SECTIONS: [&str; 4] =
    ["subscriptions", "history", "playlists", "searchHistory"];
const YOUTUBE_SERVICE_ID: f64 = 0.0;

fn table_rows<'a>(tables: &'a Map<String, Value>, name: &str) -> Vec<&'a Value> {
    tables
        .get(name)
        .and_then(Value::as_array)
        .map(|rows| rows.iter().collect())
        .unwrap_or_default()
}

fn row_key(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(number) if number.fract() == 0.0 && number.abs() < 9.0e15 => {
                format!("{}", number as i64)
            }
            _ => number.to_string(),
        },
        other => value_key(other.unwrap_or(&Value::Null)),
    }
}

fn text_field(row: &Value, key: &str) -> String {
    get(row, key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

struct NewPipeStream {
    video_id: String,
    title: String,
    author: String,
    author_id: String,
    length_seconds: Option<f64>,
    published: f64,
    is_live: bool,
}

/// The YouTube videos of the streams table, by their row ID.
fn newpipe_streams(tables: &Map<String, Value>) -> HashMap<String, NewPipeStream> {
    let mut streams = HashMap::new();
    for stream in table_rows(tables, "streams") {
        let video_id = if finite_num(get(stream, "service_id")) == Some(YOUTUBE_SERVICE_ID) {
            get(stream, "url").and_then(parse_youtube_video_id)
        } else {
            None
        };
        let Some(video_id) = video_id else {
            continue;
        };
        let is_live = matches!(
            get(stream, "stream_type").and_then(Value::as_str),
            Some("LIVE_STREAM" | "AUDIO_LIVE_STREAM")
        );
        let title = text_field(stream, "title");
        streams.insert(
            row_key(get(stream, "uid")),
            NewPipeStream {
                title: if title.is_empty() {
                    video_id.clone()
                } else {
                    title
                },
                video_id,
                author: text_field(stream, "uploader"),
                author_id: extract_channel_id_from_uploader_url(get(stream, "uploader_url")),
                length_seconds: match finite_num(get(stream, "duration")) {
                    Some(duration) if !is_live && duration > 0.0 => Some(duration),
                    _ => None,
                },
                published: match finite_num(get(stream, "upload_date")) {
                    Some(date) if date > 0.0 => date,
                    _ => 0.0,
                },
                is_live,
            },
        );
    }
    streams
}

pub fn convert_newpipe_subscriptions(tables: &Map<String, Value>) -> Vec<Value> {
    let group_names: HashMap<String, String> = table_rows(tables, "feed_group")
        .iter()
        .map(|group| {
            (
                row_key(get(group, "uid")),
                text_field(group, "name").trim().to_owned(),
            )
        })
        .collect();
    let mut groups_by_subscription: HashMap<String, Vec<String>> = HashMap::new();
    for join in table_rows(tables, "feed_group_subscription_join") {
        if let Some(name) = group_names
            .get(&row_key(get(join, "group_id")))
            .filter(|name| !name.is_empty())
        {
            groups_by_subscription
                .entry(row_key(get(join, "subscription_id")))
                .or_default()
                .push(name.clone());
        }
    }
    table_rows(tables, "subscriptions")
        .into_iter()
        .filter_map(|subscription| {
            let id = if finite_num(get(subscription, "service_id")) == Some(YOUTUBE_SERVICE_ID) {
                extract_channel_id_from_uploader_url(get(subscription, "url"))
            } else {
                String::new()
            };
            if id.is_empty() {
                return None;
            }
            let thumbnail = text_field(subscription, "avatar_url");
            Some(object(vec![
                ("id", json!(id)),
                ("name", json!(text_field(subscription, "name"))),
                (
                    "thumbnail",
                    if thumbnail.is_empty() {
                        Value::Null
                    } else {
                        json!(thumbnail)
                    },
                ),
                (
                    "groups",
                    json!(groups_by_subscription
                        .get(&row_key(get(subscription, "uid")))
                        .cloned()
                        .unwrap_or_default()),
                ),
            ]))
        })
        .collect()
}

/// Each video once, with its latest watch time and its resume position.
pub fn convert_newpipe_watch_history(tables: &Map<String, Value>) -> Vec<Value> {
    let streams = newpipe_streams(tables);
    let positions: HashMap<String, Option<f64>> = table_rows(tables, "stream_state")
        .iter()
        .map(|state| {
            (
                row_key(get(state, "stream_id")),
                finite_num(get(state, "progress_time")),
            )
        })
        .collect();
    let mut last_watched: HashMap<String, f64> = HashMap::new();
    let mut watched_order: Vec<String> = Vec::new();
    for entry in table_rows(tables, "stream_history") {
        let stream_id = row_key(get(entry, "stream_id"));
        if let Some(access_date) = finite_num(get(entry, "access_date")) {
            if streams.contains_key(&stream_id) {
                match last_watched.get_mut(&stream_id) {
                    Some(seen) if access_date > *seen => *seen = access_date,
                    Some(_) => {}
                    None => {
                        watched_order.push(stream_id.clone());
                        last_watched.insert(stream_id, access_date);
                    }
                }
            }
        }
    }
    let mut records = OrderedMap::default();
    for stream_id in watched_order {
        let time_watched = last_watched[&stream_id];
        let stream = &streams[&stream_id];
        let seen_time = records
            .get(&stream.video_id)
            .and_then(|record| finite_num(get(record, "timeWatched")));
        if seen_time.is_some_and(|seen| seen > time_watched) {
            continue;
        }
        let position = positions.get(&stream_id).copied().flatten();
        // NewPipe saves no position for videos played only briefly or
        // with resuming turned off, so like other imports they count
        // as watched.
        let has_position = position.is_some() && stream.length_seconds.is_some();
        let watch_progress = if has_position {
            (position.unwrap() / 1000.0).clamp(0.0, stream.length_seconds.unwrap())
        } else {
            stream.length_seconds.unwrap_or(0.0)
        };
        records.set(
            stream.video_id.clone(),
            history_record(
                &stream.video_id,
                js_num(time_watched),
                vec![
                    ("title", json!(stream.title)),
                    ("author", json!(stream.author)),
                    ("authorId", json!(stream.author_id)),
                    ("published", js_num(stream.published)),
                    (
                        "lengthSeconds",
                        stream.length_seconds.map_or(Value::Null, js_num),
                    ),
                    ("watchProgress", js_num(watch_progress)),
                    (
                        "isWatched",
                        Value::Bool(if has_position {
                            has_reached_watched_threshold(
                                watch_progress,
                                stream.length_seconds.unwrap(),
                            )
                        } else {
                            true
                        }),
                    ),
                    ("isLive", Value::Bool(stream.is_live)),
                ],
            ),
            false,
        );
    }
    records.values()
}

/// Local playlists with their YouTube videos in NewPipe's order.
/// NewPipe saves no add times, so spaced ones keep that order when
/// sorting by date added.
pub fn convert_newpipe_playlists(tables: &Map<String, Value>, now: i64) -> Vec<Value> {
    let streams = newpipe_streams(tables);
    let mut entries_by_playlist: HashMap<String, Vec<(String, f64)>> = HashMap::new();
    for join in table_rows(tables, "playlist_stream_join") {
        entries_by_playlist
            .entry(row_key(get(join, "playlist_id")))
            .or_default()
            .push((
                row_key(get(join, "stream_id")),
                finite_num(get(join, "join_index")).unwrap_or(0.0),
            ));
    }
    let mut playlists = Vec::new();
    for playlist in table_rows(tables, "playlists") {
        let name = text_field(playlist, "name");
        if name.trim().is_empty() {
            continue;
        }
        let mut entries = entries_by_playlist
            .get(&row_key(get(playlist, "uid")))
            .cloned()
            .unwrap_or_default();
        entries.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let videos: Vec<Value> = entries
            .iter()
            .filter_map(|(stream_id, _)| {
                let stream = streams.get(stream_id)?;
                let mut video = object(vec![
                    ("videoId", json!(stream.video_id)),
                    ("title", json!(stream.title)),
                    ("author", json!(stream.author)),
                    ("authorId", json!(stream.author_id)),
                    (
                        "lengthSeconds",
                        js_num(stream.length_seconds.unwrap_or(0.0)),
                    ),
                ]);
                if stream.published > 0.0 {
                    video
                        .as_object_mut()
                        .unwrap()
                        .insert("published".to_owned(), js_num(stream.published));
                }
                Some(video)
            })
            .collect();
        // A playlist of another service's videos only.
        if !entries.is_empty() && videos.is_empty() {
            continue;
        }
        playlists.push(object(vec![
            ("playlistName", json!(name)),
            ("videos", Value::Array(with_add_times(videos, now))),
        ]));
    }
    playlists
}

/// Each YouTube search once, with its latest time.
pub fn convert_newpipe_search_history(tables: &Map<String, Value>) -> Vec<Value> {
    let mut searches: HashMap<String, f64> = HashMap::new();
    let mut search_order: Vec<String> = Vec::new();
    for entry in table_rows(tables, "search_history") {
        let query = if finite_num(get(entry, "service_id")) == Some(YOUTUBE_SERVICE_ID) {
            text_field(entry, "search").trim().to_owned()
        } else {
            String::new()
        };
        if let Some(creation_date) = finite_num(get(entry, "creation_date")) {
            if !query.is_empty() {
                match searches.get_mut(&query) {
                    Some(seen) if creation_date > *seen => *seen = creation_date,
                    Some(_) => {}
                    None => {
                        search_order.push(query.clone());
                        searches.insert(query, creation_date);
                    }
                }
            }
        }
    }
    search_order
        .into_iter()
        .map(|query| {
            let last_updated_at = searches[&query];
            object(vec![
                ("_id", json!(query.clone())),
                ("query", json!(query)),
                ("lastUpdatedAt", js_num(last_updated_at)),
            ])
        })
        .collect()
}

/// One section of a NewPipe backup from its tables
/// (`readNewPipeBackup`'s converters; extracting `newpipe.db` from the
/// ZIP and reading its tables is the caller's).
pub fn convert_newpipe_section(
    tables: &Map<String, Value>,
    section: &str,
    now: i64,
) -> BackupResult<Vec<Value>> {
    match section {
        "subscriptions" => Ok(convert_newpipe_subscriptions(tables)),
        "history" => Ok(convert_newpipe_watch_history(tables)),
        "playlists" => Ok(convert_newpipe_playlists(tables, now)),
        "searchHistory" => Ok(convert_newpipe_search_history(tables)),
        _ => Err(BackupError(format!(
            "Unknown NewPipe backup section: {section}"
        ))),
    }
}

// Format detection (`formats.js`)

/// The kind of data an import file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportKind {
    History,
    SearchHistory,
    Playlists,
}

/// The first format of a kind of data that a picked file matches, as
/// `(name, merge rule)`, or `None` (`detectImportFormat`). Rules of
/// `History.importRecords`: `replace` keeps the export's records,
/// `undated` keeps the saved watch times over made-up ones, `takeout`
/// fills the saved records' missing details, `merge` keeps saved
/// searches' times. NewPipe's backup ZIPs are read apart.
pub fn detect_import_format(
    kind: ImportKind,
    filename: &str,
    data: &Value,
) -> Option<(&'static str, Option<&'static str>)> {
    let name = filename.to_ascii_lowercase();
    let is_db = name.ends_with(".db");
    let is_json = name.ends_with(".json");
    match kind {
        ImportKind::History => {
            if is_db && data.is_array() {
                Some(("OpenTubeX", Some("replace")))
            } else if is_json && is_libretube_watch_history_backup(data) {
                Some(("LibreTube", Some("undated")))
            } else if is_json && is_invidious_watch_history_export(data) {
                Some(("Invidious", Some("undated")))
            } else if is_json && data.is_array() {
                Some(("YouTube", Some("takeout")))
            } else {
                None
            }
        }
        ImportKind::SearchHistory => {
            if is_db && data.is_array() {
                Some(("OpenTubeX", Some("merge")))
            } else if is_json && is_libretube_search_history_backup(data) {
                Some(("LibreTube", Some("undated")))
            } else if is_json && data.is_array() {
                Some(("YouTube", Some("merge")))
            } else {
                None
            }
        }
        // Exports of other apps, which hold one JSON object. Anything
        // else is a playlist database.
        ImportKind::Playlists => {
            if is_invidious_playlists_export(data) {
                Some(("Invidious", None))
            } else if is_libretube_playlists_export(data) {
                Some(("LibreTube", None))
            } else {
                None
            }
        }
    }
}

/// Detects and converts a picked import file in one step; `None` when
/// no format matches.
pub fn convert_import_format(
    kind: ImportKind,
    filename: &str,
    data: &Value,
    now: i64,
) -> Option<ImportResult> {
    let (name, _) = detect_import_format(kind, filename, data)?;
    let rows = data.as_array().map(Vec::as_slice).unwrap_or(&[]);
    Some(match (kind, name) {
        (ImportKind::History, "OpenTubeX") => convert_freetube_watch_history(rows),
        (ImportKind::History, "LibreTube") => convert_libretube_watch_history(data, now),
        (ImportKind::History, "Invidious") => convert_invidious_watch_history(data, now),
        (ImportKind::History, _) => parse_takeout_watch_history(rows),
        (ImportKind::SearchHistory, "OpenTubeX") => convert_freetube_search_history(rows),
        (ImportKind::SearchHistory, "LibreTube") => convert_libretube_search_history(data, now),
        (ImportKind::SearchHistory, _) => parse_takeout_search_history(rows),
        (ImportKind::Playlists, "Invidious") => convert_invidious_playlists(data, now),
        (ImportKind::Playlists, _) => convert_libretube_playlists(data, now),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_000_000;

    fn full_backup_data() -> Value {
        json!({
            "settings": { "backendPreference": "local" },
            "profiles": [
                { "_id": "allChannels", "name": "All Channels", "subscriptions": [] },
                { "_id": "kids", "name": "Kids", "subscriptions": [], "separate": true }
            ],
            "playlists": [
                { "_id": "local", "playlistName": "Local", "videos": [{ "videoId": "aaaaaaaaaaa", "title": "A", "timeAdded": 1 }] }
            ],
            "history": [
                { "_id": "new", "videoId": "aaaaaaaaaaa", "title": "Newest", "timeWatched": 300, "watchProgress": 100 }
            ],
            "searchHistory": [{ "_id": "first", "query": "first", "lastUpdatedAt": 1 }],
            "watchStats": { "records": [{ "_id": "day", "date": "2026-01-01", "seconds": 7 }], "adjustment": { "seconds": 3 } },
            "commentPins": [{ "_id": "main:video:pinned", "commentIds": ["comment"] }],
            "profileData": {
                "kids": {
                    "playlists": [{ "_id": "kids-local", "playlistName": "Kids Local", "videos": [] }],
                    "history": [],
                    "searchHistory": [],
                    "watchStats": { "records": [], "adjustment": null },
                    "commentPins": []
                }
            }
        })
    }

    #[test]
    fn unified_backup_round_trip_is_lossless() {
        let data = full_backup_data();
        let entries = create_unified_backup_entries(&data, "2026-12-23T00:00:00.000Z").unwrap();
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "manifest.json",
                "settings.json",
                "profiles.json",
                "playlists.json",
                "history.json",
                "searchHistory.json",
                "watchStats.json",
                "commentPins.json",
                "profile-data/0/playlists.json",
                "profile-data/0/history.json",
                "profile-data/0/searchHistory.json",
                "profile-data/0/watchStats.json",
            ]
        );
        let manifest: Value = serde_json::from_str(&entries[0].1).unwrap();
        assert_eq!(manifest["version"], 2);
        let (read_manifest, read_data) = read_unified_backup_entries(&entries).unwrap();
        assert_eq!(read_manifest, manifest);
        // The empty commentPins of the separate profile stay out, as in
        // the source; everything held comes back unchanged.
        let mut expected = data.clone();
        expected["profileData"]["kids"]
            .as_object_mut()
            .unwrap()
            .shift_remove("commentPins");
        assert_eq!(read_data, expected);
    }

    #[test]
    fn unified_backup_versions_and_empty_sections() {
        // No separate profiles: version 1, no profileData in the manifest.
        let data = json!({ "settings": {}, "history": [] });
        let entries = create_unified_backup_entries(&data, "2026-12-23T00:00:00.000Z").unwrap();
        let manifest: Value = serde_json::from_str(&entries[0].1).unwrap();
        assert_eq!(manifest["version"], 1);
        assert!(manifest.get("profileData").is_none());
        let (_, read_data) = read_unified_backup_entries(&entries).unwrap();
        assert_eq!(read_data, data);

        // An empty commentPins section alone is still held (readers
        // need one section), but beside others it stays out.
        let only_pins = json!({ "commentPins": [] });
        let entries = create_unified_backup_entries(&only_pins, "t").unwrap();
        assert_eq!(entries.len(), 2);
        let with_history = json!({ "history": [], "commentPins": [] });
        let entries = create_unified_backup_entries(&with_history, "t").unwrap();
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["manifest.json", "history.json"]);

        assert!(create_unified_backup_entries(&json!({}), "t").is_err());
    }

    #[test]
    fn unified_backup_read_rejects_bad_archives() {
        let entries = create_unified_backup_entries(
            &json!({ "history": [{ "videoId": "aaaaaaaaaaa" }] }),
            "t",
        )
        .unwrap();
        // Missing and unexpected files, duplicates.
        assert!(read_unified_backup_entries(&entries[..1]).is_err());
        let mut extra = entries.clone();
        extra.push(("extra.json".to_owned(), "[]".to_owned()));
        assert!(read_unified_backup_entries(&extra).is_err());
        let mut duplicate = entries.clone();
        duplicate.push(entries[1].clone());
        assert!(read_unified_backup_entries(&duplicate).is_err());
        // Unsupported version and invalid section data.
        let bad_version = vec![
            (
                "manifest.json".to_owned(),
                json!({ "format": "opentubex-backup", "version": 3, "sections": ["history"] })
                    .to_string(),
            ),
            ("history.json".to_owned(), "[]".to_owned()),
        ];
        assert_eq!(
            read_unified_backup_entries(&bad_version).unwrap_err().0,
            "Unsupported backup version"
        );
        let bad_history = vec![
            (
                "manifest.json".to_owned(),
                json!({ "format": "opentubex-backup", "version": 1, "sections": ["history"] })
                    .to_string(),
            ),
            (
                "history.json".to_owned(),
                "[{\"title\":\"no id\"}]".to_owned(),
            ),
        ];
        assert_eq!(
            read_unified_backup_entries(&bad_history).unwrap_err().0,
            "Invalid backup history"
        );
        // A manifest without a section list reads the pre-list sections.
        let legacy: Vec<(String, String)> = SECTIONS_BEFORE_MANIFEST_LIST
            .iter()
            .map(|section| {
                let value = if *section == "settings" {
                    json!({})
                } else if *section == "watchStats" {
                    json!({ "records": [], "adjustment": null })
                } else {
                    json!([])
                };
                (format!("{section}.json"), value.to_string())
            })
            .chain([(
                "manifest.json".to_owned(),
                json!({ "format": "opentubex-backup", "version": 1 }).to_string(),
            )])
            .collect();
        let (_, data) = read_unified_backup_entries(&legacy).unwrap();
        assert_eq!(data.as_object().unwrap().len(), 6);
    }

    #[test]
    fn backup_readers_filter_and_migrate_like_the_source() {
        // Mirrors backup-readers.test.mjs.
        let playlists = backup_section_value(
            "playlists",
            &[
                json!({ "_id": "local", "playlistName": "Local", "videos": [] }),
                json!({ "_id": "synced", "playlistName": "Synced", "youTube": { "playlistId": "PLsynced" }, "videos": [] }),
                json!({ "_id": "unlinked", "playlistName": "Unlinked", "youTube": null, "videos": [] }),
            ],
        );
        let names: Vec<&str> = playlists
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["playlistName"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Local", "Unlinked"]);

        let history = backup_section_value(
            "history",
            &[
                json!({ "_id": "new", "videoId": "aaaaaaaaaaa", "title": "Newest", "timeWatched": 300, "lengthSeconds": 100, "watchProgress": 100, "isWatched": true, "description": "" }),
                json!({ "_id": "old", "videoId": "aaaaaaaaaaa", "title": "Older", "timeWatched": 100, "lengthSeconds": 100, "watchProgress": 10, "isWatched": false, "description": "" }),
                json!({ "_id": "legacy", "videoId": "bbbbbbbbbbb", "title": "Legacy", "timeWatched": 200, "lengthSeconds": 100, "watchProgress": 95, "description": "x".repeat(600) }),
            ],
        );
        let titles: Vec<&str> = history
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["Newest", "Legacy"]);
        assert_eq!(history[1]["isWatched"], true);
        assert_eq!(history[1]["description"].as_str().unwrap().len(), 500);

        let pins = backup_section_value(
            "commentPins",
            &[
                json!({ "_id": "main:video:pinned", "commentIds": ["comment"] }),
                json!({ "_id": "main:video:unpinned", "commentIds": [] }),
            ],
        );
        assert_eq!(pins.as_array().unwrap().len(), 1);

        let stats = backup_section_value(
            "watchStats",
            &[
                json!({ "_id": "day", "date": "2026-01-01", "seconds": 7 }),
                json!({ "_id": "history-watch-time-v1", "completedAt": 1, "adjustment": { "seconds": 3 } }),
            ],
        );
        assert_eq!(stats["adjustment"], json!({ "seconds": 3 }));
        assert_eq!(stats["records"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn read_backup_data_includes_separate_profiles() {
        let profiles = vec![
            json!({ "_id": "allChannels", "name": null, "subscriptions": [] }),
            json!({ "_id": "kids", "name": "Kids", "subscriptions": [], "separate": true }),
        ];
        let mut open = |scope: Option<&str>, collection: &str| {
            Ok(vec![json!({
                "_id": format!("{}-{collection}", scope.unwrap_or("main")),
                "query": "q",
                "lastUpdatedAt": 1,
            })])
        };
        let data = read_backup_data(
            &["settings", "profiles", "searchHistory"],
            Some(json!({ "backendPreference": "local" })),
            &profiles,
            &mut open,
        )
        .unwrap();
        assert_eq!(data["searchHistory"][0]["_id"], "main-searchHistory");
        assert_eq!(
            data["profileData"]["kids"]["searchHistory"][0]["_id"],
            "kids-searchHistory"
        );
        // Only the selected sections are read.
        let mut open = |_: Option<&str>, _: &str| Ok(Vec::new());
        let data = read_backup_data(&["searchHistory"], None, &profiles, &mut open).unwrap();
        assert!(data.get("settings").is_none() && data.get("profiles").is_none());
    }

    #[test]
    fn merge_rules_keep_saved_data() {
        let current = json!({
            "_id": "kids", "name": "Kids", "separate": true,
            "subscriptions": [{ "id": "UCaaaaaaaaaaaaaaaaaaaaaa", "name": "A" }]
        });
        let imported = json!({
            "_id": "kids", "name": "Renamed", "icon": { "type": "icon" },
            "subscriptions": [
                { "id": "UCaaaaaaaaaaaaaaaaaaaaaa", "name": "A2" },
                { "id": "UCbbbbbbbbbbbbbbbbbbbbbb", "name": "B" }
            ]
        });
        // Subscription import: only the missing channel and the icon.
        let merged = merge_imported_profile(Some(&current), &imported);
        assert_eq!(merged["name"], "Kids");
        assert_eq!(merged["subscriptions"].as_array().unwrap().len(), 2);
        assert_eq!(merged["subscriptions"][0]["name"], "A");
        assert_eq!(merged["icon"], json!({ "type": "icon" }));
        // Backup restore: backup fields win, separation is kept.
        let merged = merge_backup_profile(Some(&current), &imported);
        assert_eq!(merged["name"], "Renamed");
        assert_eq!(merged["subscriptions"][0]["name"], "A2");
        assert_eq!(merged["separate"], true);
        // The main profile never keeps its data apart.
        let main =
            with_profile_separation(&json!({ "_id": "allChannels", "separate": true }), None);
        assert!(main.get("separate").is_none());

        let playlist = merge_backup_playlist(
            Some(&json!({
                "_id": "p", "playlistName": "P", "protected": true,
                "videos": [{ "videoId": "aaaaaaaaaaa", "timeAdded": 1 }]
            })),
            &json!({
                "_id": "p", "playlistName": "P", "protected": false,
                "videos": [
                    { "videoId": "aaaaaaaaaaa", "timeAdded": 1 },
                    { "videoId": "bbbbbbbbbbb", "timeAdded": 2 },
                    { "videoId": "HTTPS://Example.COM:443/watch", "timeAdded": 3 },
                    { "videoId": "https://user@example.com/watch", "timeAdded": 4 }
                ]
            }),
            NOW,
        );
        assert_eq!(playlist["protected"], true);
        let video_ids: Vec<&str> = playlist["videos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["videoId"].as_str().unwrap())
            .collect();
        assert_eq!(
            video_ids,
            ["aaaaaaaaaaa", "bbbbbbbbbbb", "https://example.com/watch"]
        );

        let history = merge_backup_history_record(
            Some(
                &json!({ "videoId": "a", "timeWatched": 10, "watchProgress": 50, "isWatched": false }),
            ),
            &json!({ "videoId": "a", "timeWatched": 20, "watchProgress": 5, "isWatched": true }),
        );
        assert_eq!(history["timeWatched"], 20);
        assert_eq!(history["watchProgress"], 50);
        assert_eq!(history["isWatched"], true);
    }

    fn freetube_record() -> Value {
        json!({
            "_id": "aaaaaaaaaaa",
            "author": "Channel",
            "authorId": "UCaaaaaaaaaaaaaaaaaaaaaa",
            "isLive": false,
            "lengthSeconds": 60,
            "published": 1,
            "timeWatched": 2,
            "title": "Exported",
            "type": "video",
            "videoId": "aaaaaaaaaaa",
            "watchProgress": 30,
        })
    }

    #[test]
    fn import_formats_detect_and_convert_like_the_source() {
        // Mirrors import-formats.test.mjs.
        let youtube_watch = json!({
            "header": "YouTube", "title": "Watched Example",
            "titleUrl": "https://www.youtube.com/watch?v=ccccccccccc",
            "time": "2025-01-01T00:00:00Z", "products": ["YouTube"]
        });
        let history_files = [
            (
                "history.db",
                json!([freetube_record()]),
                "OpenTubeX",
                "replace",
                "aaaaaaaaaaa",
            ),
            (
                "libretube.json",
                json!({ "format": "Piped", "watchHistory": [{ "videoId": "bbbbbbbbbbb", "title": "LibreTube", "duration": 60 }] }),
                "LibreTube",
                "undated",
                "bbbbbbbbbbb",
            ),
            (
                "invidious.json",
                json!({ "watch_history": ["ddddddddddd"], "playlists": [] }),
                "Invidious",
                "undated",
                "ddddddddddd",
            ),
            (
                "watch-history.json",
                json!([youtube_watch.clone()]),
                "YouTube",
                "takeout",
                "ccccccccccc",
            ),
        ];
        for (filename, data, name, rule, video_id) in history_files {
            assert_eq!(
                detect_import_format(ImportKind::History, filename, &data),
                Some((name, Some(rule))),
                "{filename}"
            );
            let result = convert_import_format(ImportKind::History, filename, &data, NOW).unwrap();
            assert_eq!(result.records[0]["videoId"], video_id, "{filename}");
            assert_eq!(
                (result.skipped, result.unknown_keys.len()),
                (0, 0),
                "{filename}"
            );
        }
        // A JSON array is a YouTube export, the rows of a database are
        // OpenTubeX's.
        assert_eq!(
            detect_import_format(ImportKind::History, "HISTORY.DB", &json!([youtube_watch])),
            Some(("OpenTubeX", Some("replace")))
        );
        assert_eq!(
            detect_import_format(
                ImportKind::History,
                "other.json",
                &json!({ "subscriptions": [] })
            ),
            None
        );

        let searches = [
            (
                "search-history.db",
                json!([{ "_id": "query", "lastUpdatedAt": 1 }]),
                "OpenTubeX",
            ),
            (
                "libretube.json",
                json!({ "format": "Piped", "searchHistory": [{ "query": "query" }] }),
                "LibreTube",
            ),
            (
                "search-history.json",
                json!([{ "title": "Searched for query", "titleUrl": "https://www.youtube.com/results?search_query=query", "time": "2025-01-01T00:00:00Z", "products": ["YouTube"] }]),
                "YouTube",
            ),
        ];
        for (filename, data, name) in searches {
            assert_eq!(
                detect_import_format(ImportKind::SearchHistory, filename, &data)
                    .map(|(name, _)| name),
                Some(name),
                "{filename}"
            );
            let result =
                convert_import_format(ImportKind::SearchHistory, filename, &data, NOW).unwrap();
            assert_eq!(result.records[0]["query"], "query", "{filename}");
        }
        assert_eq!(
            detect_import_format(
                ImportKind::Playlists,
                "invidious.json",
                &json!({ "watch_history": [], "playlists": [{ "title": "Music", "videos": ["eeeeeeeeeee"] }] })
            )
            .map(|(name, _)| name),
            Some("Invidious")
        );
        assert_eq!(
            detect_import_format(
                ImportKind::Playlists,
                "libretube.json",
                &json!({ "format": "Piped", "playlists": [{ "name": "Music", "videos": [] }] })
            )
            .map(|(name, _)| name),
            Some("LibreTube")
        );
        // A playlist database with one row is a JSON object too.
        assert_eq!(
            detect_import_format(
                ImportKind::Playlists,
                "playlists.db",
                &json!({ "playlistName": "Music", "videos": [] })
            ),
            None
        );
    }

    #[test]
    fn freetube_history_keeps_only_saved_keys() {
        let mut injected = freetube_record();
        injected["paid"] = json!(false);
        injected["injected"] = json!("value");
        let mut without_title = freetube_record();
        without_title["videoId"] = json!("bbbbbbbbbbb");
        without_title.as_object_mut().unwrap().shift_remove("title");
        let mut later = freetube_record();
        later["timeWatched"] = json!(3);
        later["description"] = json!("Later row");
        let result = convert_freetube_watch_history(&[
            injected,
            without_title,
            later.clone(),
            json!("not a record"),
        ]);
        assert_eq!(result.records, [later]);
        assert_eq!(result.skipped, 2);
        assert_eq!(result.unknown_keys, ["injected"]);
        // Videos marked as watched by hand have no description.
        let result = convert_freetube_watch_history(&[freetube_record()]);
        assert_eq!(result.records[0]["description"], "");
    }

    #[test]
    fn libretube_and_invidious_conversions() {
        let backup = json!({
            "format": "Piped",
            "localSubscriptions": [
                { "channelId": "UCaaaaaaaaaaaaaaaaaaaaaa", "name": "A", "avatar": "a.png" },
                { "url": "https://www.youtube.com/channel/UCbbbbbbbbbbbbbbbbbbbbbb", "name": "B" },
                { "channelId": "UCaaaaaaaaaaaaaaaaaaaaaa", "name": "A again" },
                { "name": "No ID" }
            ],
            "watchHistory": [
                { "videoId": "aaaaaaaaaaa", "title": "One", "uploader": "A", "duration": 100 },
                { "videoId": "bbbbbbbbbbb", "title": "Two", "duration": 0 },
                { "title": "No ID" }
            ],
            "watchPositions": [{ "videoId": "aaaaaaaaaaa", "position": 95000 }],
            "localPlaylists": [{
                "playlist": { "name": "Music", "description": "Songs" },
                "videos": [
                    { "videoId": "https://youtu.be/ccccccccccc", "title": "C", "duration": 30 },
                    { "videoId": "not a video" }
                ]
            }],
            "searchHistory": [{ "query": " cats " }, { "query": "dogs" }, { "query": "cats" }]
        });
        assert_eq!(
            detect_subscription_json_format(&backup),
            Some("libretube-backup")
        );
        let subscriptions = convert_libretube_subscriptions(&get_libretube_subscriptions(&backup));
        assert_eq!(subscriptions.len(), 2);
        assert_eq!(subscriptions[0]["thumbnail"], "a.png");
        assert_eq!(subscriptions[1]["thumbnail"], Value::Null);

        let history = convert_libretube_watch_history(&backup, NOW);
        assert_eq!(history.skipped, 1);
        assert_eq!(history.records[0]["watchProgress"], 95);
        assert_eq!(history.records[0]["isWatched"], true);
        assert_eq!(history.records[0]["timeWatched"], NOW - 2);
        assert_eq!(history.records[1]["isLive"], true);
        assert_eq!(history.records[1]["lengthSeconds"], Value::Null);

        let playlists = convert_libretube_playlists(&backup, NOW);
        assert_eq!(playlists.records[0]["playlistName"], "Music");
        assert_eq!(playlists.records[0]["description"], "Songs");
        assert_eq!(playlists.records[0]["videos"][0]["videoId"], "ccccccccccc");
        assert_eq!(playlists.records[0]["videos"][0]["timeAdded"], NOW);

        let searches = convert_libretube_search_history(&backup, NOW);
        let queries: Vec<&str> = searches
            .records
            .iter()
            .map(|r| r["query"].as_str().unwrap())
            .collect();
        assert_eq!(queries, ["dogs", "cats"]);

        let invidious = json!({
            "watch_history": ["aaaaaaaaaaa", "bad", "bbbbbbbbbbb", "aaaaaaaaaaa"],
            "playlists": [
                { "title": "Music", "description": "", "videos": ["ccccccccccc", "bad"] },
                { "title": " ", "videos": [] }
            ]
        });
        let history = convert_invidious_watch_history(&invidious, NOW);
        assert_eq!(history.skipped, 1);
        let ids: Vec<&str> = history
            .records
            .iter()
            .map(|r| r["videoId"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["bbbbbbbbbbb", "aaaaaaaaaaa"]);
        assert_eq!(history.records[1]["title"], "aaaaaaaaaaa");
        let playlists = convert_invidious_playlists(&invidious, NOW);
        assert_eq!(playlists.skipped, 1);
        assert!(playlists.records[0].get("description").is_none());
        assert_eq!(playlists.records[0]["videos"][0]["lengthSeconds"], 0);
    }

    #[test]
    fn takeout_conversions() {
        let history = parse_takeout_watch_history(&[
            json!({
                "header": "YouTube", "title": "Watched First",
                "titleUrl": "https://www.youtube.com/watch?v=aaaaaaaaaaa",
                "time": "2025-01-01T10:00:00.000Z", "products": ["YouTube"],
                "subtitles": [{ "name": "Channel A", "url": "https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa" }]
            }),
            // A removed video, titled with its URL, and an ad.
            json!({
                "title": "Watched https://www.youtube.com/watch?v=bbbbbbbbbbb",
                "titleUrl": "https://www.youtube.com/watch?v=bbbbbbbbbbb",
                "time": "2025-01-02T10:00:00+01:00", "products": ["YouTube"]
            }),
            json!({
                "title": "Watched Ad", "titleUrl": "https://www.youtube.com/watch?v=ccccccccccc",
                "time": "2025-01-03T10:00:00Z", "products": ["YouTube"],
                "details": [{ "name": "From Google Ads" }]
            }),
            json!({ "title": "Other", "products": ["Search"] }),
        ]);
        assert_eq!(history.records.len(), 2);
        assert_eq!(history.records[0]["title"], "First");
        assert_eq!(history.records[0]["author"], "Channel A");
        assert_eq!(history.records[0]["authorId"], "UCaaaaaaaaaaaaaaaaaaaaaa");
        assert_eq!(history.records[0]["watchProgress"], 1);
        assert_eq!(
            history.records[0]["timeWatched"],
            history.records[0]["published"]
        );
        assert_eq!(
            history.records[1]["title"],
            "https://www.youtube.com/watch?v=bbbbbbbbbbb"
        );

        let searches = parse_takeout_search_history(&[json!({
            "title": "Searched for cats and dogs",
            "titleUrl": "https://www.youtube.com/results?search_query=cats+and+dogs",
            "time": "2025-01-01T00:00:00Z", "products": ["YouTube"]
        })]);
        assert_eq!(searches.records[0]["query"], "cats and dogs");
        assert_eq!(
            searches.records[0]["searchSettings"]["prioritize"],
            "relevance"
        );

        let csv = "Channel ID,Channel URL,Channel title,Group\n\
                   UCaaaaaaaaaaaaaaaaaaaaaa,https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa,\"Channel, A\",Music; Tech\n";
        let subscriptions = parse_takeout_subscriptions("subscriptions.csv", csv).unwrap();
        assert_eq!(subscriptions[0]["name"], "Channel, A");
        assert_eq!(subscriptions[0]["groups"], json!(["Music", "Tech"]));

        let opml = r#"<?xml version="1.0"?><opml><body>
            <outline text="YouTube Subscriptions">
              <outline text="Music">
                <outline text="Channel A" type="rss" xmlUrl="https://www.youtube.com/feeds/videos.xml?channel_id=UCaaaaaaaaaaaaaaaaaaaaaa"/>
              </outline>
              <outline text="Channel B" type="rss" xmlUrl="https://yewtu.be/feed/channel/UCbbbbbbbbbbbbbbbbbbbbbb"/>
            </outline></body></opml>"#;
        let subscriptions = parse_takeout_subscriptions("subscriptions.opml", opml).unwrap();
        assert_eq!(subscriptions.len(), 2);
        assert_eq!(subscriptions[0]["groups"], json!(["Music"]));
        assert_eq!(subscriptions[1]["groups"], json!([]));

        let json_export = json!([{
            "snippet": {
                "resourceId": { "channelId": "UCaaaaaaaaaaaaaaaaaaaaaa" },
                "title": "Channel A",
                "thumbnails": { "default": { "url": "a.png" } }
            }
        }])
        .to_string();
        let subscriptions =
            parse_takeout_subscriptions("subscriptions.json", &json_export).unwrap();
        assert_eq!(subscriptions[0]["thumbnail"], "a.png");
        assert!(parse_takeout_subscriptions("subscriptions.json", "[{}]").is_err());
    }

    #[test]
    fn takeout_rejects_times_date_parse_rejects_and_finds_the_real_body() {
        // `Date.parse` rejects these, so the records are skipped, not
        // imported with a shifted watch time.
        for time in ["2025-01-01T10:00:00+99:99", "2025-01-01T10:00:60Z"] {
            let history = parse_takeout_watch_history(&[json!({
                "title": "Watched First",
                "titleUrl": "https://www.youtube.com/watch?v=aaaaaaaaaaa",
                "time": time, "products": ["YouTube"]
            })]);
            assert_eq!(history.records.len(), 0, "{time}");
            assert_eq!(history.skipped, 1, "{time}");
        }
        // A `<bodyx>` before the body does not hide the subscriptions.
        let opml = "<opml><bodyx>junk</bodyx><body>\
            <outline text=\"Channel A\" type=\"rss\" \
              xmlUrl=\"https://www.youtube.com/feeds/videos.xml?channel_id=UCaaaaaaaaaaaaaaaaaaaaaa\"/>\
            </body></opml>";
        let subscriptions = parse_takeout_subscriptions("subscriptions.opml", opml).unwrap();
        assert_eq!(subscriptions.len(), 1);
        assert_eq!(subscriptions[0]["name"], "Channel A");
    }

    #[test]
    fn newpipe_tables_convert() {
        let tables = json!({
            "streams": [
                { "uid": 1, "service_id": 0, "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa",
                  "title": "One", "uploader": "A",
                  "uploader_url": "https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa",
                  "duration": 100, "upload_date": 1000, "stream_type": "VIDEO_STREAM" },
                { "uid": 2, "service_id": 1, "url": "https://example.com/watch?v=bbbbbbbbbbb",
                  "title": "Other service", "duration": 10 },
                { "uid": 3, "service_id": 0, "url": "https://youtu.be/ccccccccccc",
                  "title": "", "duration": -1, "stream_type": "LIVE_STREAM" }
            ],
            "stream_history": [
                { "stream_id": 1, "access_date": 5000 },
                { "stream_id": 1, "access_date": 9000 },
                { "stream_id": 2, "access_date": 9000 },
                { "stream_id": 3, "access_date": 7000 }
            ],
            "stream_state": [{ "stream_id": 1, "progress_time": 95000 }],
            "subscriptions": [
                { "uid": 1, "service_id": 0, "url": "https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa",
                  "name": "A", "avatar_url": "a.png" },
                { "uid": 2, "service_id": 1, "url": "https://example.com/channel/x", "name": "Other" }
            ],
            "feed_group": [{ "uid": 1, "name": " Music " }],
            "feed_group_subscription_join": [{ "group_id": 1, "subscription_id": 1 }],
            "playlists": [
                { "uid": 1, "name": "Favorites" },
                { "uid": 2, "name": "Other service only" },
                { "uid": 3, "name": " " }
            ],
            "playlist_stream_join": [
                { "playlist_id": 1, "stream_id": 3, "join_index": 1 },
                { "playlist_id": 1, "stream_id": 1, "join_index": 0 },
                { "playlist_id": 2, "stream_id": 2, "join_index": 0 }
            ],
            "search_history": [
                { "service_id": 0, "search": " cats ", "creation_date": 100 },
                { "service_id": 0, "search": "cats", "creation_date": 200 },
                { "service_id": 1, "search": "dogs", "creation_date": 300 }
            ]
        });
        let tables = tables.as_object().unwrap();

        let subscriptions = convert_newpipe_section(tables, "subscriptions", NOW).unwrap();
        assert_eq!(subscriptions.len(), 1);
        assert_eq!(subscriptions[0]["groups"], json!(["Music"]));
        assert_eq!(subscriptions[0]["thumbnail"], "a.png");

        let history = convert_newpipe_section(tables, "history", NOW).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0]["videoId"], "aaaaaaaaaaa");
        assert_eq!(history[0]["timeWatched"], 9000);
        assert_eq!(history[0]["watchProgress"], 95);
        assert_eq!(history[0]["isWatched"], true);
        assert_eq!(history[1]["isLive"], true);
        assert_eq!(history[1]["title"], "ccccccccccc");

        let playlists = convert_newpipe_section(tables, "playlists", NOW).unwrap();
        assert_eq!(playlists.len(), 1);
        let ids: Vec<&str> = playlists[0]["videos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["videoId"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["aaaaaaaaaaa", "ccccccccccc"]);
        assert_eq!(playlists[0]["videos"][0]["published"], 1000);
        assert!(playlists[0]["videos"][1].get("published").is_none());

        let searches = convert_newpipe_section(tables, "searchHistory", NOW).unwrap();
        assert_eq!(searches.len(), 1);
        assert_eq!(searches[0]["lastUpdatedAt"], 200);

        assert!(convert_newpipe_section(tables, "settings", NOW).is_err());
    }

    #[test]
    fn store_docs_round_trip_through_backup_section() {
        let mut store = DocStore::open_in_memory().unwrap();
        replace_store_docs(
            &mut store,
            &[
                json!({ "_id": "first", "query": "first", "lastUpdatedAt": 1 }),
                json!({ "_id": "second", "query": "second", "lastUpdatedAt": 2 }),
            ],
        )
        .unwrap();
        let section = backup_section_value("searchHistory", &store_docs(&store).unwrap());
        let queries: Vec<&str> = section
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["query"].as_str().unwrap())
            .collect();
        assert_eq!(queries, ["second", "first"]);
    }
}
