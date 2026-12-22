//! Pure rules of `src/datastores/syncSnapshotStore.js`: splitting a
//! sync snapshot into positioned parts, diffing parts into changed
//! and removed rows, and rebuilding the snapshot JSON from rows.
//!
//! Caller boundary: SQLite row reads/writes, JSON parsing of stored
//! rows and of the snapshot text, random revision bytes, the legacy
//! setting, and the serial operation queue stay with the caller.
//! This module decides, from already-parsed values, which rows a
//! save writes and what JSON the saved parts represent. Preserved
//! quirks: object key order matters for equality, a split empty
//! object equals a stored empty object, positions keep the longest
//! already-ordered subsequence, and precision exhaustion renumbers
//! every position from zero.

/// Meta key whose revision changes whenever any process writes.
pub const REVISION_KEY: &str = "snapshotRevision";
/// A write that keeps losing to other processes gives up.
pub const WRITE_ATTEMPTS: u32 = 5;
/// Random bytes in a new revision, hex encoded.
pub const REVISION_BYTES: usize = 12;
pub const WRITE_FAILURE_MESSAGE: &str = "Could not save the sync snapshot while others saved it";

/// A parsed JSON value; object entries keep their order.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn is_record(&self) -> bool {
        matches!(self, Json::Object(_))
    }
    fn is_empty_record(&self) -> bool {
        matches!(self, Json::Object(entries) if entries.is_empty())
    }
}

/// One stored part: a split object with ordered entries, or a value.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub position: f64,
    pub kind: PartKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PartKind {
    Value(Json),
    Entries(Vec<(String, Part)>),
}

impl Part {
    fn entries(&self) -> Option<&[(String, Part)]> {
        match &self.kind {
            PartKind::Entries(entries) => Some(entries),
            PartKind::Value(_) => None,
        }
    }
}

/// Levels below a top-level entry split into parts: a separate
/// profile's collections are two levels below `scopes`.
pub fn split_levels(key: &str) -> u32 {
    if key == "scopes" {
        3
    } else {
        1
    }
}

/// Whether two parsed JSON values have the same JSON, key order
/// included. Numbers compare as JavaScript `===` does.
pub fn json_equal(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(u, v)| json_equal(u, v))
        }
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y)
                    .all(|((ka, va), (kb, vb))| ka == kb && json_equal(va, vb))
        }
        _ => a == b,
    }
}

/// Which saved positions to keep: the most already in order (the
/// longest increasing subsequence, patience sorting).
pub fn kept_positions(positions: &[Option<f64>]) -> Vec<bool> {
    let mut kept: Vec<bool> = positions.iter().map(Option::is_some).collect();
    let mut previous = f64::NEG_INFINITY;
    let mut ordered = true;
    for position in positions.iter().flatten() {
        if *position <= previous {
            ordered = false;
            break;
        }
        previous = *position;
    }
    if ordered {
        return kept;
    }
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; positions.len()];
    for (index, position) in positions.iter().enumerate() {
        let Some(position) = position else { continue };
        let mut low = 0;
        let mut high = ends.len();
        while low < high {
            let middle = (low + high) >> 1;
            if positions[ends[middle]].unwrap() < *position {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        before[index] = if low > 0 { ends[low - 1] } else { usize::MAX };
        if low == ends.len() {
            ends.push(index);
        } else {
            ends[low] = index;
        }
    }
    kept.fill(false);
    let mut index = ends.last().copied().unwrap_or(usize::MAX);
    while index != usize::MAX {
        kept[index] = true;
        index = before[index];
    }
    kept
}

/// Positions of keys in their order, keeping as many saved
/// positions as possible and interpolating the rest between kept
/// neighbours (or counting outwards at the ends).
pub fn positions_of(previous: &[Option<f64>]) -> Vec<f64> {
    let kept = kept_positions(previous);
    let mut positions = vec![0.0; previous.len()];
    let mut start = 0;
    while start < previous.len() {
        if kept[start] {
            positions[start] = previous[start].unwrap();
            start += 1;
            continue;
        }
        let mut end = start;
        while end < previous.len() && !kept[end] {
            end += 1;
        }
        let low = (start > 0).then(|| positions[start - 1]);
        let high = (end < previous.len()).then(|| previous[end].unwrap());
        let count = (end - start) as f64;
        for offset in 0..(end - start) {
            positions[start + offset] = match (low, high) {
                (None, None) => offset as f64,
                (None, Some(high)) => high - count + offset as f64,
                (Some(low), None) => low + 1.0 + offset as f64,
                (Some(low), Some(high)) => {
                    low + (high - low) * (offset as f64 + 1.0) / (count + 1.0)
                }
            };
        }
        start = end;
    }
    // Positions between two others ran out of precision: renumber.
    if positions
        .windows(2)
        .any(|pair| pair[1].partial_cmp(&pair[0]) != Some(std::cmp::Ordering::Greater))
    {
        return (0..previous.len()).map(|index| index as f64).collect();
    }
    positions
}

fn escape_json_text(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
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

/// `JSON.stringify` of a parsed value, as far as row text needs it:
/// integral numbers print without a fraction.
pub fn json_stringify(value: &Json) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

fn write_json(value: &Json, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(number) => {
            if number.is_finite() && number.fract() == 0.0 && number.abs() < 1e21 {
                out.push_str(&format!("{}", *number as i64));
            } else if number.is_finite() {
                out.push_str(&format!("{number}"));
            } else {
                out.push_str("null");
            }
        }
        Json::Text(text) => escape_json_text(text, out),
        Json::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Json::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                escape_json_text(key, out);
                out.push(':');
                write_json(item, out);
            }
            out.push('}');
        }
    }
}

fn path_id(path: &[String]) -> String {
    json_stringify(&Json::Array(path.iter().cloned().map(Json::Text).collect()))
}

fn row_text(position: f64, value: &Json) -> String {
    json_stringify(&Json::Array(vec![Json::Number(position), value.clone()]))
}

/// The outcome of diffing saved parts against a new snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotDiff {
    pub entries: Vec<(String, Part)>,
    /// `[row id, row text]` pairs to write.
    pub changed: Vec<(String, String)>,
    /// Row ids to remove.
    pub removed: Vec<String>,
}

fn remove_part(part: &Part, path: &mut Vec<String>, removed: &mut Vec<String>) {
    removed.push(path_id(path));
    if let Some(entries) = part.entries() {
        for (key, entry) in entries {
            path.push(key.clone());
            remove_part(entry, path, removed);
            path.pop();
        }
    }
}

struct Differ {
    changed: Vec<(String, String)>,
    removed: Vec<String>,
}

impl Differ {
    fn compare_entries(
        &mut self,
        before: Option<&[(String, Part)]>,
        after: &[(String, Json)],
        path: &mut Vec<String>,
        levels_of: &dyn Fn(&str) -> u32,
    ) -> Vec<(String, Part)> {
        let parts: Vec<Option<&Part>> = after
            .iter()
            .map(|(key, _)| {
                before.and_then(|entries| {
                    entries
                        .iter()
                        .find(|(name, _)| name == key)
                        .map(|(_, part)| part)
                })
            })
            .collect();
        let positions = positions_of(
            &parts
                .iter()
                .map(|part| part.map(|part| part.position))
                .collect::<Vec<_>>(),
        );
        let mut entries = Vec::with_capacity(after.len());
        for (index, (key, value)) in after.iter().enumerate() {
            entries.push((
                key.clone(),
                self.compare(
                    parts[index],
                    value,
                    path,
                    key,
                    positions[index],
                    levels_of(key),
                ),
            ));
        }
        if let Some(before) = before {
            for (key, part) in before {
                if !after.iter().any(|(name, _)| name == key) {
                    path.push(key.clone());
                    remove_part(part, path, &mut self.removed);
                    path.pop();
                }
            }
        }
        entries
    }

    fn compare(
        &mut self,
        before: Option<&Part>,
        value: &Json,
        parent: &mut Vec<String>,
        key: &str,
        position: f64,
        levels: u32,
    ) -> Part {
        let moved = before.map(|part| part.position) != Some(position);
        if levels > 0 {
            if let Json::Object(object) = value {
                parent.push(key.to_owned());
                if moved || before.and_then(Part::entries).is_none() {
                    self.changed.push((
                        path_id(parent),
                        row_text(position, &Json::Object(Vec::new())),
                    ));
                }
                let entries =
                    self.compare_entries(before.and_then(Part::entries), object, parent, &|_| {
                        levels - 1
                    });
                parent.pop();
                return Part {
                    position,
                    kind: PartKind::Entries(entries),
                };
            }
        }
        // An empty object read from a row is the same as a split one.
        let unchanged = !moved
            && before.is_some_and(|part| match &part.kind {
                PartKind::Entries(entries) => entries.is_empty() && value.is_empty_record(),
                PartKind::Value(saved) => json_equal(saved, value),
            });
        if unchanged {
            return before.unwrap().clone();
        }
        parent.push(key.to_owned());
        if let Some(entries) = before.and_then(Part::entries) {
            for (entry_key, part) in entries {
                parent.push(entry_key.clone());
                remove_part(part, parent, &mut self.removed);
                parent.pop();
            }
        }
        self.changed
            .push((path_id(parent), row_text(position, value)));
        parent.pop();
        Part {
            position,
            kind: PartKind::Value(value.clone()),
        }
    }
}

/// The parts that store `snapshot`, and the rows that turn the
/// parts of `saved` into them.
pub fn diff_snapshot(saved: &[(String, Part)], snapshot: &[(String, Json)]) -> SnapshotDiff {
    let mut differ = Differ {
        changed: Vec::new(),
        removed: Vec::new(),
    };
    let entries = differ.compare_entries(Some(saved), snapshot, &mut Vec::new(), &split_levels);
    SnapshotDiff {
        entries,
        changed: differ.changed,
        removed: differ.removed,
    }
}

/// The parts that parsed rows store: `(path, position, value)` per
/// row. An object's entries can come before its own row; a stored
/// empty object is a split object keeping entries already read.
pub fn parts_from_rows(rows: &[(Vec<String>, f64, Json)]) -> Vec<(String, Part)> {
    fn slot<'a>(entries: &'a mut Vec<(String, Part)>, key: &str) -> &'a mut Part {
        if let Some(index) = entries.iter().position(|(name, _)| name == key) {
            return &mut entries[index].1;
        }
        entries.push((
            key.to_owned(),
            Part {
                position: 0.0,
                kind: PartKind::Entries(Vec::new()),
            },
        ));
        &mut entries.last_mut().unwrap().1
    }
    let mut root: Vec<(String, Part)> = Vec::new();
    for (path, position, value) in rows {
        let Some((key, parents)) = path.split_last() else {
            continue;
        };
        let mut entries = &mut root;
        for parent_key in parents {
            let part = slot(entries, parent_key);
            if !matches!(part.kind, PartKind::Entries(_)) {
                let kept_position = part.position;
                *part = Part {
                    position: kept_position,
                    kind: PartKind::Entries(Vec::new()),
                };
            }
            entries = match &mut part.kind {
                PartKind::Entries(entries) => entries,
                PartKind::Value(_) => unreachable!(),
            };
        }
        let existing = slot(entries, key);
        *existing = if value.is_empty_record() {
            let kept = match std::mem::replace(&mut existing.kind, PartKind::Value(Json::Null)) {
                PartKind::Entries(entries) => entries,
                PartKind::Value(_) => Vec::new(),
            };
            Part {
                position: *position,
                kind: PartKind::Entries(kept),
            }
        } else {
            Part {
                position: *position,
                kind: PartKind::Value(value.clone()),
            }
        };
    }
    fn sort(entries: &mut [(String, Part)]) {
        entries.sort_by(|(_, a), (_, b)| a.position.total_cmp(&b.position));
        for (_, part) in entries {
            if let PartKind::Entries(entries) = &mut part.kind {
                sort(entries);
            }
        }
    }
    sort(&mut root);
    root
}

/// The JSON of the snapshot that parts store.
pub fn snapshot_json(entries: &[(String, Part)]) -> String {
    let mut out = String::from("{");
    for (index, (key, part)) in entries.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        escape_json_text(key, &mut out);
        out.push(':');
        match &part.kind {
            PartKind::Entries(entries) => out.push_str(&snapshot_json(entries)),
            PartKind::Value(value) => write_json(value, &mut out),
        }
    }
    out.push('}');
    out
}

/// Anything that is not a record reads as an empty snapshot.
pub fn parse_snapshot(parsed: Option<Json>) -> Vec<(String, Json)> {
    match parsed {
        Some(Json::Object(entries)) => entries,
        _ => Vec::new(),
    }
}

/// Hex revision from the caller's random bytes.
pub fn revision_hex(bytes: &[u8; REVISION_BYTES]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Whether a lost write race retries (`attempt` counts from 1), or
/// gives up with [`WRITE_FAILURE_MESSAGE`].
pub fn write_retries(attempt: u32) -> bool {
    attempt < WRITE_ATTEMPTS
}

/// What migration writes for a legacy setting value: nothing when
/// absent, its text when a string, an empty snapshot otherwise.
pub fn legacy_migration_text(value: Option<Option<&str>>) -> Option<&str> {
    match value {
        None => None,
        Some(Some(text)) => Some(text),
        Some(None) => Some("{}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Json {
        Json::Text(value.to_owned())
    }
    fn object(entries: Vec<(&str, Json)>) -> Vec<(String, Json)> {
        entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect()
    }

    #[test]
    fn split_levels_and_equality() {
        assert_eq!(split_levels("scopes"), 3);
        assert_eq!(split_levels("history"), 1);
        assert!(json_equal(
            &Json::Object(object(vec![("a", Json::Number(1.0))])),
            &Json::Object(object(vec![("a", Json::Number(1.0))]))
        ));
        assert!(!json_equal(
            &Json::Object(object(vec![("a", Json::Number(1.0)), ("b", Json::Null)])),
            &Json::Object(object(vec![("b", Json::Null), ("a", Json::Number(1.0))]))
        ));
    }

    #[test]
    fn positions_keep_longest_ordered_run() {
        assert_eq!(
            positions_of(&[Some(2.0), Some(0.0), Some(1.0)]),
            vec![-1.0, 0.0, 1.0]
        );
        assert_eq!(positions_of(&[None, Some(5.0), None]), vec![4.0, 5.0, 6.0]);
        assert_eq!(
            positions_of(&[Some(0.0), None, Some(1.0)]),
            vec![0.0, 0.5, 1.0]
        );
        assert_eq!(positions_of(&[None, None]), vec![0.0, 1.0]);
    }

    #[test]
    fn diff_writes_only_changed_parts() {
        let snapshot = object(vec![
            (
                "history",
                Json::Object(object(vec![("a", text("1")), ("b", text("2"))])),
            ),
            ("settings", text("x")),
        ]);
        let first = diff_snapshot(&[], &snapshot);
        assert_eq!(first.changed.len(), 4);
        assert!(first.removed.is_empty());
        let again = diff_snapshot(&first.entries, &snapshot);
        assert!(again.changed.is_empty() && again.removed.is_empty());

        let changed = object(vec![
            ("history", Json::Object(object(vec![("a", text("9"))]))),
            ("settings", text("x")),
        ]);
        let diff = diff_snapshot(&first.entries, &changed);
        assert_eq!(
            diff.changed,
            vec![(r#"["history","a"]"#.to_owned(), r#"[0,"9"]"#.to_owned())]
        );
        assert_eq!(diff.removed, vec![r#"["history","b"]"#.to_owned()]);
        assert_eq!(
            snapshot_json(&diff.entries),
            r#"{"history":{"a":"9"},"settings":"x"}"#
        );
    }

    #[test]
    fn scopes_split_three_levels() {
        let snapshot = object(vec![(
            "scopes",
            Json::Object(object(vec![(
                "profile",
                Json::Object(object(vec![(
                    "history",
                    Json::Object(object(vec![(
                        "a",
                        Json::Object(object(vec![("deep", text("v"))])),
                    )])),
                )])),
            )])),
        )]);
        let diff = diff_snapshot(&[], &snapshot);
        let ids: Vec<&str> = diff.changed.iter().map(|(id, _)| id.as_str()).collect();
        assert!(ids.contains(&r#"["scopes","profile","history","a"]"#));
        assert!(!ids.iter().any(|id| id.contains("deep")));
    }

    #[test]
    fn rows_rebuild_in_position_order() {
        let rows = vec![
            (vec!["history".into(), "b".into()], 1.0, text("2")),
            (vec!["history".into()], 0.0, Json::Object(Vec::new())),
            (vec!["history".into(), "a".into()], 0.0, text("1")),
            (vec!["settings".into()], 1.0, text("x")),
        ];
        assert_eq!(
            snapshot_json(&parts_from_rows(&rows)),
            r#"{"history":{"a":"1","b":"2"},"settings":"x"}"#
        );
    }

    #[test]
    fn revision_and_migration_rules() {
        assert_eq!(revision_hex(&[0xab; REVISION_BYTES]), "ab".repeat(12));
        assert!(write_retries(4) && !write_retries(5));
        assert_eq!(legacy_migration_text(None), None);
        assert_eq!(legacy_migration_text(Some(Some("{}"))), Some("{}"));
        assert_eq!(legacy_migration_text(Some(None)), Some("{}"));
        assert!(parse_snapshot(Some(Json::Array(Vec::new()))).is_empty());
        assert!(parse_snapshot(None).is_empty());
    }
}
