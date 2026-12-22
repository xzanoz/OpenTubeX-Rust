//! The record of saved thumbnails, ported from
//! `src/main/savedThumbnailRecords.js` (with `isVideoId` from
//! `src/sharedUtils.js`, which it imports).
//!
//! The caller owns the file: reading it (a missing file means an
//! empty record, other read errors propagate and are retried on the
//! next load so a save does not replace the file with an empty
//! record), JSON parsing, sharing one in-flight load between
//! windows, serializing writes, and atomic writing. This module
//! ports the pure parts: which parsed entries survive, insertion
//! order with the oldest entries evicted past the cap, and the JSON
//! text that is written. There is no JavaScript test file for this
//! module, so the tests below follow the branches of the source.

pub const MAX_RECORDED_THUMBNAILS: usize = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub struct SavedThumbnailRecord {
    pub path: String,
    pub saved_at: f64,
}

/// Insertion-ordered records, oldest first, like the JavaScript Map.
pub type SavedThumbnailRecords = Vec<(String, SavedThumbnailRecord)>;

/// A YouTube video ID, without anything around it: `/^[\w-]{11}$/`.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// One parsed JSON entry as the caller reports it: `path` is `None`
/// when `record?.path` is not a string, and `saved_at` is
/// `Number(record.savedAt)` (NaN when not numeric).
pub struct ParsedEntry {
    pub video_id: String,
    pub path: Option<String>,
    pub saved_at: f64,
}

/// `readRecords` after a successful parse: only valid video IDs with
/// a string path survive, `Number(record.savedAt) || 0` for the time.
/// A repeated ID keeps its first position with the last value, as a
/// JavaScript Map `set` does. A corrupted file yields an empty
/// record; the caller reports that and passes no entries.
pub fn records_from_entries(entries: Vec<ParsedEntry>) -> SavedThumbnailRecords {
    let mut records: SavedThumbnailRecords = Vec::new();
    for entry in entries {
        let Some(path) = entry.path else { continue };
        if !is_video_id(&entry.video_id) {
            continue;
        }
        let saved_at = if entry.saved_at == 0.0 || entry.saved_at.is_nan() {
            0.0
        } else {
            entry.saved_at
        };
        let record = SavedThumbnailRecord { path, saved_at };
        match records.iter_mut().find(|(id, _)| *id == entry.video_id) {
            Some((_, existing)) => *existing = record,
            None => records.push((entry.video_id, record)),
        }
    }
    records
}

/// `record` once the records are loaded: the newest entries stay
/// last, so the oldest ones go first past the cap. The caller
/// supplies `saved_at` (`Date.now()`) and writes `records_to_json`.
pub fn record_saved_thumbnail(
    records: &mut SavedThumbnailRecords,
    video_id: &str,
    file_path: &str,
    saved_at: f64,
) {
    record_saved_thumbnail_with_cap(
        records,
        video_id,
        file_path,
        saved_at,
        MAX_RECORDED_THUMBNAILS,
    );
}

pub fn record_saved_thumbnail_with_cap(
    records: &mut SavedThumbnailRecords,
    video_id: &str,
    file_path: &str,
    saved_at: f64,
    max_recorded: usize,
) {
    records.retain(|(id, _)| id != video_id);
    records.push((
        video_id.to_string(),
        SavedThumbnailRecord {
            path: file_path.to_string(),
            saved_at,
        },
    ));
    while records.len() > max_recorded {
        records.remove(0);
    }
}

fn escape_json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

fn format_saved_at(saved_at: f64) -> String {
    // JSON.stringify of a finite number; integers print without a
    // fraction. Non-finite values become null, as in JavaScript.
    if !saved_at.is_finite() {
        return "null".to_string();
    }
    if saved_at == saved_at.trunc() && saved_at.abs() < 1e21 {
        format!("{}", saved_at as i64)
    } else {
        format!("{saved_at}")
    }
}

/// `JSON.stringify(Object.fromEntries(loaded))`.
pub fn records_to_json(records: &SavedThumbnailRecords) -> String {
    let mut out = String::from("{");
    for (index, (video_id, record)) in records.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        escape_json_string(video_id, &mut out);
        out.push_str(":{\"path\":");
        escape_json_string(&record.path, &mut out);
        out.push_str(",\"savedAt\":");
        out.push_str(&format_saved_at(record.saved_at));
        out.push('}');
    }
    out.push('}');
    out
}

/// The shared in-flight load: windows that ask while the file is read
/// share the read, and a failed read is retried later.
#[derive(Debug, Default)]
pub struct LoadGate {
    loading_or_loaded: bool,
}

impl LoadGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// True when the caller should start the read; false when it
    /// shares the in-flight (or finished) one.
    pub fn begin_load(&mut self) -> bool {
        if self.loading_or_loaded {
            false
        } else {
            self.loading_or_loaded = true;
            true
        }
    }

    /// A failed read clears the gate so the next ask retries.
    pub fn load_failed(&mut self) {
        self.loading_or_loaded = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, path: Option<&str>, saved_at: f64) -> ParsedEntry {
        ParsedEntry {
            video_id: id.to_string(),
            path: path.map(str::to_string),
            saved_at,
        }
    }

    #[test]
    fn video_id_shape() {
        assert!(is_video_id("dQw4w9WgXcQ"));
        assert!(is_video_id("a_b-cdefghi"));
        assert!(!is_video_id("short"));
        assert!(!is_video_id("dQw4w9WgXcQQ"));
        assert!(!is_video_id("dQw4w9WgXc!"));
        assert!(!is_video_id(""));
    }

    #[test]
    fn entries_are_filtered_and_times_normalized() {
        let records = records_from_entries(vec![
            entry("dQw4w9WgXcQ", Some("/a.jpg"), 123.0),
            entry("bad id!", Some("/b.jpg"), 1.0),
            entry("aaaaaaaaaaa", None, 1.0),
            entry("bbbbbbbbbbb", Some("/c.jpg"), f64::NAN),
            entry("ccccccccccc", Some("/d.jpg"), 0.0),
        ]);
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].1.saved_at, 123.0);
        assert_eq!(records[1].1.saved_at, 0.0);
        assert_eq!(records[2].1.saved_at, 0.0);
    }

    #[test]
    fn duplicate_entry_keeps_first_position_last_value() {
        let records = records_from_entries(vec![
            entry("aaaaaaaaaaa", Some("/old.jpg"), 1.0),
            entry("bbbbbbbbbbb", Some("/b.jpg"), 2.0),
            entry("aaaaaaaaaaa", Some("/new.jpg"), 3.0),
        ]);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].0, "aaaaaaaaaaa");
        assert_eq!(records[0].1.path, "/new.jpg");
        assert_eq!(records[0].1.saved_at, 3.0);
    }

    #[test]
    fn recording_moves_to_end_and_evicts_oldest() {
        let mut records = records_from_entries(vec![
            entry("aaaaaaaaaaa", Some("/a.jpg"), 1.0),
            entry("bbbbbbbbbbb", Some("/b.jpg"), 2.0),
            entry("ccccccccccc", Some("/c.jpg"), 3.0),
        ]);
        record_saved_thumbnail_with_cap(&mut records, "aaaaaaaaaaa", "/a2.jpg", 4.0, 3);
        let ids: Vec<&str> = records.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["bbbbbbbbbbb", "ccccccccccc", "aaaaaaaaaaa"]);
        record_saved_thumbnail_with_cap(&mut records, "ddddddddddd", "/d.jpg", 5.0, 3);
        let ids: Vec<&str> = records.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["ccccccccccc", "aaaaaaaaaaa", "ddddddddddd"]);
    }

    #[test]
    fn json_output_escapes_and_formats() {
        let records = vec![(
            "aaaaaaaaaaa".to_string(),
            SavedThumbnailRecord {
                path: "C:\\pics\\\"a\"\n.jpg".to_string(),
                saved_at: 1_700_000_000_000.0,
            },
        )];
        assert_eq!(
            records_to_json(&records),
            "{\"aaaaaaaaaaa\":{\"path\":\"C:\\\\pics\\\\\\\"a\\\"\\n.jpg\",\"savedAt\":1700000000000}}"
        );
        assert_eq!(records_to_json(&Vec::new()), "{}");
    }

    #[test]
    fn load_gate_shares_and_retries_after_failure() {
        let mut gate = LoadGate::new();
        assert!(gate.begin_load());
        assert!(!gate.begin_load());
        gate.load_failed();
        assert!(gate.begin_load());
        assert!(!gate.begin_load());
    }
}
