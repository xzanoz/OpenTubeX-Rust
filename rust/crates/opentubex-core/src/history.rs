//! Watch history, ported from `src/history.js`: the watched threshold,
//! retention cutoff, legacy-record migration, newest-first deduplication,
//! and the import merges. The unit tests mirror `tests/unit/history.test.mjs`
//! plus the other functions' documented behavior.
//!
//! JavaScript records are loosely typed objects. Here every field the
//! module reads or writes is an `Option`: `None` is an absent, `null`, or
//! `undefined` value, and numeric strings have already been coerced to
//! `f64` by whoever builds the struct (the JavaScript `Number(value)`
//! coercion). Fields history.js never touches (thumbnail, playlist
//! context, ...) are not represented, so the merges cannot fill those
//! from an import the way the JavaScript object spread does. `Date.now()`
//! is a parameter, `now_ms`.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;

/// From `src/constants.js`, re-exported by `src/history.js`.
pub const DEFAULT_WATCHED_PERCENTAGE_THRESHOLD: f64 = 90.0;
/// From `src/constants.js`, re-exported by `src/history.js`.
pub const WATCHED_MAX_REMAINING_SECONDS: f64 = 120.0;

const MILLISECONDS_PER_DAY: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// Playback after which a video joins the history, so opening it only to
/// read its comments leaves the history unchanged.
pub const HISTORY_MIN_PLAYBACK_SECONDS: f64 = 5.0;

/// The most characters of a video's description that history keeps. Every
/// window loads the whole history at startup, and only the list layout's
/// two-line snippet and recommendations read the description.
pub const HISTORY_DESCRIPTION_MAX_LENGTH: usize = 500;

/// A history record, with the fields `src/history.js` reads or writes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryRecord {
    /// The datastore document ID, JavaScript's `_id`.
    pub id: Option<String>,
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    /// Milliseconds since the epoch.
    pub published: Option<f64>,
    pub length_seconds: Option<f64>,
    /// Seconds watched, as a fraction of the length in legacy LibreTube
    /// records (see [`migrate_legacy_history_record`]).
    pub watch_progress: Option<f64>,
    /// Milliseconds since the epoch; absent on progress-only records.
    pub time_watched: Option<f64>,
    pub is_watched: Option<bool>,
    pub is_live: Option<bool>,
    pub is_upcoming: Option<bool>,
    /// Seconds since the epoch.
    pub premiere_timestamp: Option<f64>,
    /// JavaScript's `type`, e.g. `"video"`.
    pub type_: Option<String>,
}

/// The oldest timestamp history retention keeps; `None` when history is
/// kept forever. `days` is the already-coerced `Number(days)`.
pub fn get_retention_cutoff(days: f64, now_ms: f64) -> Option<f64> {
    if days.fract() != 0.0 || days < 1.0 {
        return None;
    }
    Some(now_ms - days * MILLISECONDS_PER_DAY)
}

pub fn can_mark_history_entry_as_watched(entry: Option<&HistoryRecord>, now_ms: f64) -> bool {
    if entry.is_some_and(|entry| entry.is_live == Some(true)) {
        return false;
    }
    let Some(entry) = entry.filter(|entry| entry.is_upcoming == Some(true)) else {
        return true;
    };
    let Some(premiere_timestamp) = entry.premiere_timestamp else {
        return false;
    };
    let premiere_timestamp = premiere_timestamp * 1000.0;
    premiere_timestamp.is_finite() && premiere_timestamp <= now_ms
}

pub fn is_history_entry_watched(entry: Option<&HistoryRecord>, now_ms: f64) -> bool {
    let Some(entry) = entry else {
        return false;
    };
    if !can_mark_history_entry_as_watched(Some(entry), now_ms) {
        return false;
    }
    if let Some(is_watched) = entry.is_watched {
        return is_watched;
    }
    has_reached_watched_threshold(
        entry.watch_progress.unwrap_or(f64::NAN),
        entry.length_seconds.unwrap_or(f64::NAN),
        DEFAULT_WATCHED_PERCENTAGE_THRESHOLD,
    )
}

pub fn has_reached_watched_threshold(
    watch_progress: f64,
    length_seconds: f64,
    watched_percentage_threshold: f64,
) -> bool {
    if !watch_progress.is_finite() || !length_seconds.is_finite() || length_seconds <= 0.0 {
        return false;
    }
    let threshold = if watched_percentage_threshold.is_finite()
        && (0.0..=100.0).contains(&watched_percentage_threshold)
    {
        watched_percentage_threshold
    } else {
        DEFAULT_WATCHED_PERCENTAGE_THRESHOLD
    };
    let has_reached_percentage = watch_progress / length_seconds * 100.0 >= threshold;
    if threshold == 0.0 || threshold == 100.0 {
        return has_reached_percentage;
    }
    let is_within_last_two_minutes =
        length_seconds - watch_progress <= WATCHED_MAX_REMAINING_SECONDS;
    has_reached_percentage && is_within_last_two_minutes
}

fn is_legacy_youtube_takeout_record(record: &HistoryRecord) -> bool {
    record.length_seconds.is_none()
        && record.watch_progress == Some(1.0)
        && record.description.as_deref() == Some("")
        && record.published == record.time_watched
        && record.is_live.is_some()
        && record.type_.as_deref() == Some("video")
}

/// LibreTube history imported before watched-status support stored progress
/// as a fraction, while OpenTubeX otherwise stores progress in seconds.
fn is_legacy_libretube_record(record: &HistoryRecord) -> bool {
    matches!(record.length_seconds, Some(length) if length.is_finite() && length > 0.0)
        && matches!(record.watch_progress, Some(progress)
            if progress.is_finite() && (0.0..=1.0).contains(&progress))
        && record.description.as_deref() == Some("")
        && record.published == record.time_watched
        && record.is_live == Some(false)
        && record.type_.as_deref() == Some("video")
}

/// The start of a description that history keeps. Like SQLite's `substr`,
/// which shortens descriptions saved before the limit once, this counts
/// code points, so both keep the same text and no emoji gets split.
pub fn cap_history_description(description: &str) -> Cow<'_, str> {
    match description
        .char_indices()
        .nth(HISTORY_DESCRIPTION_MAX_LENGTH)
    {
        Some((end, _)) => Cow::Borrowed(&description[..end]),
        None => Cow::Borrowed(description),
    }
}

/// The record as history saves it, with the watched status older versions
/// did not save and the description shortened.
pub fn migrate_legacy_history_record(record: &HistoryRecord) -> HistoryRecord {
    let mut migrated = migrate_watched_status(record);
    if let Some(description) = &migrated.description {
        migrated.description = Some(cap_history_description(description).into_owned());
    }
    migrated
}

fn migrate_watched_status(record: &HistoryRecord) -> HistoryRecord {
    let mut migrated = record.clone();
    if record.is_watched.is_some() {
        return migrated;
    }
    if is_legacy_youtube_takeout_record(record) {
        migrated.is_watched = Some(true);
        migrated.is_live = Some(false);
    } else if is_legacy_libretube_record(record) {
        let watch_progress = record.watch_progress.unwrap() * record.length_seconds.unwrap();
        migrated.watch_progress = Some(watch_progress);
        migrated.is_watched = Some(has_reached_watched_threshold(
            watch_progress,
            record.length_seconds.unwrap(),
            DEFAULT_WATCHED_PERCENTAGE_THRESHOLD,
        ));
    } else {
        migrated.is_watched = Some(has_reached_watched_threshold(
            record.watch_progress.unwrap_or(f64::NAN),
            record.length_seconds.unwrap_or(f64::NAN),
            DEFAULT_WATCHED_PERCENTAGE_THRESHOLD,
        ));
    }
    migrated
}

fn time_watched(record: &HistoryRecord) -> f64 {
    record.time_watched.unwrap_or(f64::NEG_INFINITY)
}

/// Sorts history newest first, with progress-only records that have no
/// watch time last.
pub fn compare_history_records_newest_first(a: &HistoryRecord, b: &HistoryRecord) -> Ordering {
    let difference = time_watched(b) - time_watched(a);
    // JavaScript returns the difference, or 0 when it is 0 or NaN.
    if difference.is_nan() || difference == 0.0 {
        Ordering::Equal
    } else if difference > 0.0 {
        Ordering::Greater
    } else {
        Ordering::Less
    }
}

/// Sorts stored history newest first and keeps one record per video: the
/// newest, or the first stored when several were watched at the same time.
/// Older sync runs could store a video twice. Returns the kept records
/// and the document IDs of the duplicates.
pub fn newest_unique_history_records(
    records: &[HistoryRecord],
) -> (Vec<HistoryRecord>, Vec<Option<String>>) {
    let mut order: Vec<usize> = (0..records.len()).collect();
    // Like compare_history_records_newest_first, keeping the stored order
    // for equal times. A NaN watch time sorts last, with the records that
    // have none, instead of comparing equal to everything.
    order.sort_by(|&a, &b| {
        let time = |index: usize| {
            let time = time_watched(&records[index]);
            if time.is_nan() {
                f64::NEG_INFINITY
            } else {
                time
            }
        };
        time(b)
            .partial_cmp(&time(a))
            .unwrap_or(Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    let mut duplicate_ids = Vec::new();
    for index in order {
        let record = &records[index];
        if seen.contains(&record.video_id) {
            duplicate_ids.push(record.id.clone());
        } else {
            seen.insert(record.video_id.clone());
            unique.push(record.clone());
        }
    }
    (unique, duplicate_ids)
}

/// JavaScript `Math.max`, which is NaN when either side is.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

fn fill_string(merged: &mut Option<String>, imported: &Option<String>) {
    if merged.as_deref().is_none_or(str::is_empty) {
        *merged = imported.clone();
    }
}

fn fill<T: Clone>(merged: &mut Option<T>, imported: &Option<T>) {
    if merged.is_none() {
        *merged = imported.clone();
    }
}

/// Takeout entries only know the title, channel and watch time, so the
/// saved record keeps its details (duration, resume position, thumbnail)
/// and the import only fills fields it lacks and moves the watch time
/// forward.
pub fn merge_takeout_history_record(
    current: Option<&HistoryRecord>,
    imported: &HistoryRecord,
) -> HistoryRecord {
    let Some(current) = current else {
        return imported.clone();
    };
    let mut merged = current.clone();
    // The channel name and ID only belong together, so fill neither when
    // the saved one points elsewhere.
    let same_channel = (current.author_id.as_deref().is_none_or(str::is_empty)
        || current.author_id == imported.author_id)
        && (current.author.as_deref().is_none_or(str::is_empty)
            || current.author == imported.author);
    fill_string(&mut merged.id, &imported.id);
    fill_string(&mut merged.video_id, &imported.video_id);
    fill_string(&mut merged.title, &imported.title);
    if same_channel {
        fill_string(&mut merged.author, &imported.author);
        fill_string(&mut merged.author_id, &imported.author_id);
    }
    fill_string(&mut merged.description, &imported.description);
    fill(&mut merged.published, &imported.published);
    fill(&mut merged.length_seconds, &imported.length_seconds);
    fill(&mut merged.is_live, &imported.is_live);
    fill(&mut merged.is_upcoming, &imported.is_upcoming);
    fill(&mut merged.premiere_timestamp, &imported.premiere_timestamp);
    fill_string(&mut merged.type_, &imported.type_);
    merged.time_watched = Some(js_max(
        current.time_watched.unwrap_or(0.0),
        imported.time_watched.unwrap_or(f64::NAN),
    ));
    merged.watch_progress = Some(js_max(
        current.watch_progress.unwrap_or(0.0),
        imported.watch_progress.unwrap_or(f64::NAN),
    ));
    merged.is_watched = Some(current.is_watched == Some(true) || imported.is_watched == Some(true));
    merged
}

/// LibreTube backups, Invidious exports, and the YouTube account's watch
/// history have no watch times, and without a saved position the import
/// counts a video as watched. A saved record keeps its watch time and
/// progress, and the import only fills what it lacks.
pub fn merge_undated_history_record(
    current: Option<&HistoryRecord>,
    imported: &HistoryRecord,
) -> HistoryRecord {
    let Some(current) = current else {
        return imported.clone();
    };
    let mut merged = merge_takeout_history_record(Some(current), imported);
    let watch_progress = current.watch_progress.or(imported.watch_progress);
    merged.time_watched = current.time_watched.or(imported.time_watched);
    merged.watch_progress = watch_progress;
    // Records that only save the position have no watched status.
    merged.is_watched = current.is_watched.or_else(|| {
        if current.watch_progress.is_some() {
            Some(has_reached_watched_threshold(
                watch_progress.unwrap_or(f64::NAN),
                merged.length_seconds.unwrap_or(f64::NAN),
                DEFAULT_WATCHED_PERCENTAGE_THRESHOLD,
            ))
        } else {
            imported.is_watched
        }
    });
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_MS: f64 = 1_700_000_000_000.0;

    // The five tests below mirror tests/unit/history.test.mjs.
    #[test]
    fn uses_a_configurable_watched_percentage_threshold() {
        assert!(has_reached_watched_threshold(0.0, 600.0, 0.0));
        assert!(!has_reached_watched_threshold(6.0, 600.0, 1.0));
        assert!(has_reached_watched_threshold(480.0, 600.0, 50.0));
        assert!(has_reached_watched_threshold(600.0, 600.0, 100.0));
    }

    #[test]
    fn only_bypasses_the_hybrid_rule_at_zero_and_one_hundred_percent() {
        assert!(has_reached_watched_threshold(0.0, 3600.0, 0.0));
        assert!(!has_reached_watched_threshold(3240.0, 3600.0, 90.0));
        assert!(!has_reached_watched_threshold(3599.0, 3600.0, 100.0));
    }

    #[test]
    fn rejects_invalid_video_progress_and_falls_back_from_invalid_thresholds() {
        assert!(!has_reached_watched_threshold(f64::NAN, 60.0, 50.0));
        assert!(!has_reached_watched_threshold(30.0, 0.0, 50.0));
        assert!(!has_reached_watched_threshold(0.0, 60.0, -1.0));
        assert!(!has_reached_watched_threshold(3240.0, 3600.0, 101.0));
    }

    #[test]
    fn active_live_content_cannot_be_marked_as_watched() {
        let live = HistoryRecord {
            is_live: Some(true),
            ..Default::default()
        };
        assert!(!can_mark_history_entry_as_watched(Some(&live), NOW_MS));
        let live_watched = HistoryRecord {
            is_watched: Some(true),
            ..live.clone()
        };
        assert!(!is_history_entry_watched(Some(&live_watched), NOW_MS));
        let not_live = HistoryRecord {
            is_live: Some(false),
            ..Default::default()
        };
        assert!(can_mark_history_entry_as_watched(Some(&not_live), NOW_MS));
        let watched = HistoryRecord {
            is_watched: Some(true),
            ..not_live.clone()
        };
        assert!(is_history_entry_watched(Some(&watched), NOW_MS));
        let progressed = HistoryRecord {
            watch_progress: Some(540.0),
            length_seconds: Some(600.0),
            ..not_live
        };
        assert!(is_history_entry_watched(Some(&progressed), NOW_MS));
    }

    #[test]
    fn upcoming_premieres_become_markable_after_their_scheduled_time() {
        let now = NOW_MS / 1000.0;
        let upcoming = |premiere_timestamp: Option<f64>, is_watched: Option<bool>| HistoryRecord {
            is_upcoming: Some(true),
            premiere_timestamp,
            is_watched,
            ..Default::default()
        };
        assert!(!can_mark_history_entry_as_watched(
            Some(&upcoming(None, None)),
            NOW_MS
        ));
        assert!(!can_mark_history_entry_as_watched(
            Some(&upcoming(Some(now + 60.0), None)),
            NOW_MS
        ));
        assert!(!is_history_entry_watched(
            Some(&upcoming(Some(now + 60.0), Some(true))),
            NOW_MS
        ));
        assert!(can_mark_history_entry_as_watched(
            Some(&upcoming(Some(now - 60.0), None)),
            NOW_MS
        ));
        assert!(is_history_entry_watched(
            Some(&upcoming(Some(now - 60.0), Some(true))),
            NOW_MS
        ));
        let live_premiere = HistoryRecord {
            is_live: Some(true),
            ..upcoming(Some(now - 60.0), None)
        };
        assert!(!can_mark_history_entry_as_watched(
            Some(&live_premiere),
            NOW_MS
        ));
        let not_upcoming = HistoryRecord {
            is_upcoming: Some(false),
            is_watched: Some(true),
            ..Default::default()
        };
        assert!(can_mark_history_entry_as_watched(
            Some(&not_upcoming),
            NOW_MS
        ));
        assert!(is_history_entry_watched(Some(&not_upcoming), NOW_MS));
    }

    #[test]
    fn retention_cutoff_needs_a_whole_number_of_days() {
        assert_eq!(
            get_retention_cutoff(30.0, NOW_MS),
            Some(NOW_MS - 30.0 * MILLISECONDS_PER_DAY)
        );
        for days in [0.0, -1.0, 1.5, f64::NAN, f64::INFINITY] {
            assert_eq!(get_retention_cutoff(days, NOW_MS), None, "{days}");
        }
    }

    #[test]
    fn descriptions_are_capped_by_code_points() {
        assert_eq!(cap_history_description("short"), "short");
        let long = "a".repeat(600);
        assert_eq!(cap_history_description(&long).len(), 500);
        // Emoji count once, so none is split and 400 of them stay whole.
        let emoji = "😀".repeat(400);
        assert_eq!(cap_history_description(&emoji), emoji);
        assert_eq!(
            cap_history_description(&"😀".repeat(600)).chars().count(),
            500
        );
    }

    #[test]
    fn legacy_records_gain_a_watched_status() {
        let takeout = HistoryRecord {
            watch_progress: Some(1.0),
            description: Some(String::new()),
            published: Some(100.0),
            time_watched: Some(100.0),
            is_live: Some(true),
            type_: Some("video".to_string()),
            ..Default::default()
        };
        let migrated = migrate_legacy_history_record(&takeout);
        assert_eq!(migrated.is_watched, Some(true));
        assert_eq!(migrated.is_live, Some(false));

        let libretube = HistoryRecord {
            length_seconds: Some(600.0),
            watch_progress: Some(0.95),
            ..takeout.clone()
        };
        let migrated = migrate_legacy_history_record(&HistoryRecord {
            is_live: Some(false),
            ..libretube
        });
        assert_eq!(migrated.watch_progress, Some(570.0));
        assert_eq!(migrated.is_watched, Some(true));

        // A record that already has a status keeps it, description capped.
        let current = HistoryRecord {
            is_watched: Some(false),
            description: Some("a".repeat(600)),
            ..Default::default()
        };
        let migrated = migrate_legacy_history_record(&current);
        assert_eq!(migrated.is_watched, Some(false));
        assert_eq!(migrated.description.unwrap().len(), 500);
    }

    #[test]
    fn newest_unique_keeps_the_newest_record_per_video() {
        let record = |id: &str, video_id: &str, time_watched: Option<f64>| HistoryRecord {
            id: Some(id.to_string()),
            video_id: Some(video_id.to_string()),
            time_watched,
            ..Default::default()
        };
        let records = vec![
            record("old-a", "a", Some(100.0)),
            record("b", "b", None),
            record("new-a", "a", Some(200.0)),
            record("same-time-a", "a", Some(200.0)),
        ];
        let (unique, duplicate_ids) = newest_unique_history_records(&records);
        let kept: Vec<&str> = unique.iter().map(|r| r.id.as_deref().unwrap()).collect();
        assert_eq!(kept, ["new-a", "b"]);
        assert_eq!(
            duplicate_ids,
            [Some("same-time-a".to_string()), Some("old-a".to_string())]
        );
        assert_eq!(
            compare_history_records_newest_first(&records[0], &records[2]),
            Ordering::Greater
        );
    }

    #[test]
    fn takeout_merge_fills_only_what_the_saved_record_lacks() {
        let saved = HistoryRecord {
            video_id: Some("abcdefghijk".to_string()),
            title: Some("Saved title".to_string()),
            author_id: Some("UCchannel".to_string()),
            length_seconds: Some(600.0),
            watch_progress: Some(321.0),
            time_watched: Some(2000.0),
            is_watched: Some(false),
            ..Default::default()
        };
        let imported = HistoryRecord {
            title: Some("Takeout title".to_string()),
            author: Some("Channel".to_string()),
            author_id: Some("UCchannel".to_string()),
            watch_progress: Some(1.0),
            time_watched: Some(1000.0),
            is_watched: Some(true),
            is_live: Some(false),
            ..Default::default()
        };
        let merged = merge_takeout_history_record(Some(&saved), &imported);
        assert_eq!(merged.title.as_deref(), Some("Saved title"));
        assert_eq!(merged.author.as_deref(), Some("Channel"));
        assert_eq!(merged.length_seconds, Some(600.0));
        assert_eq!(merged.watch_progress, Some(321.0));
        assert_eq!(merged.time_watched, Some(2000.0));
        assert_eq!(merged.is_watched, Some(true));
        assert_eq!(merged.is_live, Some(false));

        // Neither half of another channel's name and ID joins the record.
        let other_channel = HistoryRecord {
            author_id: Some("UCsaved".to_string()),
            ..saved.clone()
        };
        let merged = merge_takeout_history_record(Some(&other_channel), &imported);
        assert_eq!(merged.author, None);
        assert_eq!(merged.author_id.as_deref(), Some("UCsaved"));

        assert_eq!(merge_takeout_history_record(None, &imported), imported);
    }

    #[test]
    fn undated_merge_keeps_the_saved_time_and_progress() {
        let saved = HistoryRecord {
            length_seconds: Some(600.0),
            watch_progress: Some(570.0),
            time_watched: Some(2000.0),
            ..Default::default()
        };
        let imported = HistoryRecord {
            watch_progress: Some(1.0),
            time_watched: Some(0.0),
            is_watched: Some(true),
            ..Default::default()
        };
        let merged = merge_undated_history_record(Some(&saved), &imported);
        assert_eq!(merged.time_watched, Some(2000.0));
        assert_eq!(merged.watch_progress, Some(570.0));
        // No saved status, so the saved position decides.
        assert_eq!(merged.is_watched, Some(true));
        assert_eq!(merge_undated_history_record(None, &imported), imported);
    }
}
