//! Port of `parseLegacyDatafile` in `src/datastores/sqlite.js` and
//! `legacyLinesWithout` in `src/datastores/legacyLines.js`.
//!
//! `parseLegacyDatafile` loads a legacy NeDB datafile exactly as NeDB does
//! (`@seald-io/nedb` `Persistence#treatRawData` with
//! `corruptAlertThreshold: 1`, so corrupt lines are skipped, never an
//! error): later lines replace earlier documents with the same `_id`,
//! `$$deleted: true` removes one, `$$indexCreated` / `$$indexRemoved`
//! maintain the index set, and lines that are not documents are ignored.
//! Order matches the JavaScript object NeDB collects documents in:
//! integer-like `_id` keys first in ascending order, then the rest in
//! first-insertion order (an update keeps its position, a document
//! re-added after deletion moves to the end).
//!
//! Caller boundary: the caller reads the datafile and passes its text
//! (`None` for a missing file, mirroring JS `null`). Documents come back
//! as JSON values in NeDB's serialized form, so a date stays
//! `{"$$date": <milliseconds>}` instead of becoming a JS `Date`; storing
//! or re-serializing them needs no conversion. Field order inside a
//! document is the datafile's, which needs serde_json's `preserve_order`
//! feature.
//!
//! shortcut: a `$$date` whose value is not a number (NeDB only ever
//! writes numbers) is kept as-is instead of going through JS `Date`
//! parsing, and numbers or lone-surrogate strings that JS `JSON.parse`
//! accepts but serde_json rejects count as corrupt lines.

use std::collections::HashMap;

use serde_json::{Map, Value};

/// The live documents and index field names of a legacy datafile,
/// mirroring `{ data, indexes }` in the source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegacyDatafile {
    pub data: Vec<Value>,
    pub indexes: Vec<String>,
}

/// Parses a legacy NeDB datafile exactly as NeDB loads it: deleted
/// documents, repeated updates and corrupted lines resolve the same way.
pub fn parse_legacy_datafile(raw: Option<&str>) -> LegacyDatafile {
    let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
        return LegacyDatafile::default();
    };
    let mut data_by_id = JsObjectMap::default();
    let mut indexes = JsObjectMap::default();
    for line in raw.split('\n').filter(|line| !line.is_empty()) {
        // A line NeDB cannot parse is corrupt and skipped; a JSON `null`
        // line also lands here, as reading `._id` of it throws in JS.
        let Ok(doc) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let doc = revive(doc);
        let Some(doc) = doc.as_object() else {
            continue;
        };
        if let Some(id) = doc.get("_id").filter(|id| is_truthy(id)) {
            let key = js_key(id);
            if doc.get("$$deleted") == Some(&Value::Bool(true)) {
                data_by_id.delete(&key);
            } else {
                data_by_id.set(key, Value::Object(doc.clone()));
            }
        } else if let Some(field_name) = doc
            .get("$$indexCreated")
            .filter(|created| is_truthy(created))
            .and_then(|created| created.get("fieldName"))
            .filter(|field_name| !field_name.is_null())
        {
            indexes.set(js_key(field_name), Value::Null);
        } else if let Some(field_name) = doc.get("$$indexRemoved").and_then(Value::as_str) {
            indexes.delete(field_name);
        }
    }
    LegacyDatafile {
        data: data_by_id.into_values(),
        indexes: indexes.into_keys(),
    }
}

/// The lines of a NeDB datafile without the given documents, including
/// their earlier versions and deletions, or `None` when it has none of
/// them.
pub fn legacy_lines_without(raw: Option<&str>, ids: &[String]) -> Option<Vec<String>> {
    let lines: Vec<&str> = raw
        .unwrap_or_default()
        .split('\n')
        .filter(|line| !line.is_empty())
        .collect();
    let kept: Vec<String> = lines
        .iter()
        .filter(|line| match serde_json::from_str::<Value>(line) {
            // NeDB decides what to make of a line it cannot parse, and a
            // JSON `null` line throws on `._id` the same way.
            Err(_) => true,
            Ok(Value::Null) => true,
            Ok(doc) => !doc
                .get("_id")
                .and_then(Value::as_str)
                .is_some_and(|id| ids.iter().any(|removed| removed == id)),
        })
        .map(|line| line.to_string())
        .collect();
    (kept.len() != lines.len()).then_some(kept)
}

/// NeDB's deserialize reviver, kept in serialized form: any object
/// holding a numeric `$$date` collapses to just that date, dropping
/// sibling keys, exactly as it becomes a JS `Date`.
fn revive(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(revive).collect()),
        Value::Object(mut object) => {
            if let Some(milliseconds) = object.get("$$date").and_then(Value::as_f64) {
                // JS `Date` truncates to whole milliseconds and is
                // invalid outside ±8.64e15, which serializes as null.
                let milliseconds = milliseconds.trunc();
                let date = if milliseconds.abs() <= 8.64e15 {
                    Value::from(milliseconds as i64)
                } else {
                    Value::Null
                };
                return Value::Object(Map::from_iter([("$$date".to_string(), date)]));
            }
            for value in object.values_mut() {
                *value = revive(std::mem::take(value));
            }
            Value::Object(object)
        }
        other => other,
    }
}

/// JS truthiness for a parsed JSON value.
fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(boolean) => *boolean,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(string) => !string.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// The object key JS derives from a value, `String(value)`: this is what
/// makes `_id` `5` and `"5"` the same document in NeDB's load.
fn js_key(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(boolean) => boolean.to_string(),
        Value::Number(number) => js_number_key(number.as_f64().unwrap_or_default()),
        Value::String(string) => string.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                if item.is_null() {
                    String::new()
                } else {
                    js_key(item)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// JS `String(number)`: plain decimal inside [1e-6, 1e21), exponent
/// notation with a signed exponent outside it.
fn js_number_key(number: f64) -> String {
    if number == 0.0 {
        return "0".to_string();
    }
    if (1e-6..1e21).contains(&number.abs()) {
        return number.to_string();
    }
    let scientific = format!("{number:e}");
    match scientific.split_once('e') {
        Some((mantissa, exponent)) if !exponent.starts_with('-') => {
            format!("{mantissa}e+{exponent}")
        }
        _ => scientific,
    }
}

/// A JS plain object used as a string-keyed map: assigning an existing
/// key keeps its position, deleting and re-adding moves it to the end,
/// and enumeration puts integer-like keys first, ascending.
#[derive(Default)]
struct JsObjectMap {
    slots: Vec<Option<(String, Value)>>,
    positions: HashMap<String, usize>,
}

impl JsObjectMap {
    fn set(&mut self, key: String, value: Value) {
        match self.positions.get(&key) {
            Some(&position) => {
                if let Some(slot) = &mut self.slots[position] {
                    slot.1 = value;
                }
            }
            None => {
                self.positions.insert(key.clone(), self.slots.len());
                self.slots.push(Some((key, value)));
            }
        }
    }

    fn delete(&mut self, key: &str) {
        if let Some(position) = self.positions.remove(key) {
            self.slots[position] = None;
        }
    }

    fn into_entries(self) -> Vec<(String, Value)> {
        let mut integer_keyed: Vec<(u32, (String, Value))> = Vec::new();
        let mut rest: Vec<(String, Value)> = Vec::new();
        for entry in self.slots.into_iter().flatten() {
            match integer_index(&entry.0) {
                Some(index) => integer_keyed.push((index, entry)),
                None => rest.push(entry),
            }
        }
        integer_keyed.sort_by_key(|(index, _)| *index);
        integer_keyed
            .into_iter()
            .map(|(_, entry)| entry)
            .chain(rest)
            .collect()
    }

    fn into_values(self) -> Vec<Value> {
        self.into_entries()
            .into_iter()
            .map(|(_, value)| value)
            .collect()
    }

    fn into_keys(self) -> Vec<String> {
        self.into_entries()
            .into_iter()
            .map(|(key, _)| key)
            .collect()
    }
}

/// The array index a JS object key counts as, if any: a canonical
/// integer string below 2^32 - 1.
fn integer_index(key: &str) -> Option<u32> {
    let index: u32 = key.parse().ok()?;
    (index < u32::MAX && index.to_string() == key).then_some(index)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn ids(data: &[Value]) -> Vec<Value> {
        data.iter().map(|doc| doc["_id"].clone()).collect()
    }

    #[test]
    fn missing_or_empty_datafile_is_empty() {
        for raw in [None, Some("")] {
            assert_eq!(parse_legacy_datafile(raw), LegacyDatafile::default());
        }
    }

    #[test]
    fn imports_a_legacy_log_exactly_as_nedb_loads_it() {
        // The datafile from tests/unit/sqlite-datastore.test.mjs, whose
        // expected result is NeDB's own load of the same lines.
        let raw = [
            json!({"_id": "a", "videoId": "a", "watchProgress": 1, "timeWatched": 3}).to_string(),
            json!({"_id": "b", "videoId": "b", "watchedAt": {"$$date": 1700000000000i64}, "nested": {"list": [1, "two", null]}}).to_string(),
            json!({"_id": "a", "videoId": "a", "watchProgress": 50, "timeWatched": 3}).to_string(),
            json!({"_id": "c", "videoId": "c"}).to_string(),
            json!({"$$deleted": true, "_id": "c"}).to_string(),
            json!({"$$indexCreated": {"fieldName": "videoId"}}).to_string(),
            "{\"_id\":\"broken\",".to_string(),
            json!({"_id": "d", "videoId": "d", "title": "Ünïcödé ✓ \"quoted\"\n"}).to_string(),
        ]
        .join("\n")
            + "\n";
        let parsed = parse_legacy_datafile(Some(&raw));
        assert_eq!(ids(&parsed.data), [json!("a"), json!("b"), json!("d")]);
        assert_eq!(parsed.data[0]["watchProgress"], json!(50));
        assert_eq!(
            parsed.data[1]["watchedAt"],
            json!({"$$date": 1700000000000i64})
        );
        assert_eq!(parsed.data[1]["nested"], json!({"list": [1, "two", null]}));
        assert_eq!(parsed.indexes, ["videoId"]);
    }

    #[test]
    fn update_keeps_position_and_readd_after_delete_moves_to_end() {
        let raw = "{\"_id\":\"a\",\"v\":1}\n{\"_id\":\"b\",\"v\":1}\n{\"_id\":\"a\",\"v\":2}\n\
                   {\"_id\":\"b\",\"$$deleted\":true}\n{\"_id\":\"b\",\"v\":3}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(ids(&parsed.data), [json!("a"), json!("b")]);
        assert_eq!(parsed.data[0]["v"], json!(2));
        assert_eq!(parsed.data[1]["v"], json!(3));
    }

    #[test]
    fn deleted_only_counts_when_exactly_true() {
        let raw = "{\"_id\":\"a\",\"v\":1}\n{\"_id\":\"a\",\"$$deleted\":1}\n\
                   {\"_id\":\"b\",\"v\":1}\n{\"_id\":\"b\",\"$$deleted\":\"true\"}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(ids(&parsed.data), [json!("a"), json!("b")]);
        assert_eq!(parsed.data[0]["$$deleted"], json!(1));
    }

    #[test]
    fn corrupt_and_non_document_lines_are_skipped() {
        // As in the Android native migration test: only the document
        // survives null, number, array, string and broken lines.
        let raw =
            "null\n42\n[]\n\"stray text\"\ntrue\nbroken\n  \n\n{\"_id\":\"retained\",\"value\":42}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(parsed.data, [json!({"_id": "retained", "value": 42})]);
        assert!(parsed.indexes.is_empty());
    }

    #[test]
    fn falsy_ids_are_not_documents() {
        let raw = "{\"_id\":\"\",\"v\":1}\n{\"_id\":0,\"v\":2}\n{\"_id\":false,\"v\":3}\n\
                   {\"_id\":null,\"v\":4}\n{\"v\":5}\n{\"_id\":\"\",\"$$indexCreated\":{\"fieldName\":\"v\"}}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert!(parsed.data.is_empty());
        assert_eq!(parsed.indexes, ["v"]);
    }

    #[test]
    fn indexes_are_created_removed_and_ordered_like_a_js_object() {
        let raw = "{\"$$indexCreated\":{\"fieldName\":\"videoId\",\"unique\":true}}\n\
                   {\"$$indexCreated\":{\"fieldName\":\"10\"}}\n\
                   {\"$$indexCreated\":{\"fieldName\":\"2\"}}\n\
                   {\"$$indexRemoved\":\"videoId\"}\n\
                   {\"$$indexCreated\":{\"fieldName\":\"videoId\"}}\n\
                   {\"$$indexRemoved\":42}\n\
                   {\"$$indexCreated\":{\"fieldName\":null}}\n\
                   {\"$$indexCreated\":\"videoId\"}\n\
                   {\"_id\":\"a\",\"$$indexCreated\":{\"fieldName\":\"title\"}}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(parsed.indexes, ["2", "10", "videoId"]);
        assert_eq!(ids(&parsed.data), [json!("a")]);
    }

    #[test]
    fn numeric_and_string_ids_collide_and_sort_like_js_keys() {
        let raw = "{\"_id\":\"10\",\"v\":\"ten\"}\n{\"_id\":2,\"v\":\"two\"}\n\
                   {\"_id\":\"a\",\"v\":1}\n{\"_id\":\"2\",\"v\":\"two-updated\"}\n\
                   {\"_id\":5,\"v\":\"five\"}\n{\"_id\":\"5\",\"$$deleted\":true}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(ids(&parsed.data), [json!("2"), json!("10"), json!("a")]);
        assert_eq!(parsed.data[0]["v"], json!("two-updated"));
    }

    #[test]
    fn non_string_ids_key_by_their_js_string() {
        let raw = "{\"_id\":true,\"v\":1}\n{\"_id\":\"true\",\"v\":2}\n\
                   {\"_id\":[1,2],\"v\":3}\n{\"_id\":\"1,2\",\"$$deleted\":true}\n\
                   {\"_id\":1e21,\"v\":4}\n{\"_id\":\"1e+21\",\"v\":5}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(ids(&parsed.data), [json!("true"), json!("1e+21")]);
        assert_eq!(parsed.data[0]["v"], json!(2));
        assert_eq!(parsed.data[1]["v"], json!(5));
    }

    #[test]
    fn dates_collapse_like_nedb_deserialize() {
        let raw = "{\"_id\":\"a\",\"at\":{\"$$date\":1700000000000,\"extra\":1},\"list\":[{\"$$date\":1.9}]}\n\
                   {\"$$date\":1700000000000,\"_id\":\"gone\"}\n\
                   {\"_id\":\"b\",\"at\":{\"$$date\":9007199254740993}}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(ids(&parsed.data), [json!("a"), json!("b")]);
        assert_eq!(parsed.data[0]["at"], json!({"$$date": 1700000000000i64}));
        assert_eq!(parsed.data[0]["list"], json!([{"$$date": 1}]));
    }

    #[test]
    fn crlf_duplicate_keys_and_no_trailing_newline() {
        let raw = "{\"_id\":\"a\",\"v\":1,\"v\":2}\r\n{\"_id\":\"b\",\"v\":3}";
        let parsed = parse_legacy_datafile(Some(raw));
        assert_eq!(ids(&parsed.data), [json!("a"), json!("b")]);
        assert_eq!(parsed.data[0]["v"], json!(2));
    }

    #[test]
    fn lines_without_removes_every_version_of_the_documents() {
        let raw = "{\"_id\":\"a\",\"v\":1}\n{\"_id\":\"b\",\"v\":1}\n{\"_id\":\"a\",\"v\":2}\n\
                   {\"$$deleted\":true,\"_id\":\"a\"}\n{\"$$indexCreated\":{\"fieldName\":\"v\"}}\n";
        let kept = legacy_lines_without(Some(raw), &["a".to_string()]);
        assert_eq!(
            kept,
            Some(vec![
                "{\"_id\":\"b\",\"v\":1}".to_string(),
                "{\"$$indexCreated\":{\"fieldName\":\"v\"}}".to_string(),
            ])
        );
    }

    #[test]
    fn lines_without_is_none_when_nothing_matches() {
        for raw in [None, Some(""), Some("\n\n")] {
            assert_eq!(legacy_lines_without(raw, &["a".to_string()]), None);
        }
        let raw = "{\"_id\":\"b\"}\n{\"_id\":5}\nbroken\nnull\n42";
        assert_eq!(
            legacy_lines_without(Some(raw), &["a".to_string(), "5".to_string()]),
            None
        );
    }
}
