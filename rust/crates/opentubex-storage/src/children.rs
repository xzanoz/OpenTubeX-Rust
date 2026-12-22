//! Member (child row) operations, ported from `src/datastores/sqlite.js`:
//! `findMembersAsync`, `patchMembersAsync`, `findFieldsAsync`,
//! `removeMembersAsync`, `prependMembersAsync`, and
//! `findSerializedWithChildrenAsync`.
//!
//! Caller boundaries, where this port differs from the source:
//!
//! - The source reads and writes only the matching child rows in SQL;
//!   here every operation loads the parent's child rows through
//!   [`DocStore::children`] and rewrites them through
//!   [`DocStore::set_children`]. Results match, cost does not: a large
//!   playlist is parsed and rewritten whole.
//! - Exclusion comes from `&mut self` on the writes, not from the
//!   source's operation queue. Two processes sharing one database file
//!   can still interleave, and a crash between the parent upsert and
//!   the child rewrite in `prepend_members` leaves them inconsistent.
//! - There is no dropped state and no configured `childField` on
//!   [`DocStore`]; callers pass `child_field` where the source requires
//!   one and do not call these on a dropped store.
//! - Dates keep their stored `{ "$$date": <ms> }` form in [`Value`]s;
//!   the source revives them into `Date` objects. Only
//!   `find_serialized_with_children` converts them, to the ISO text
//!   `JSON.stringify` writes for a `Date`.
//! - Key order in rewritten documents follows `serde_json`'s map:
//!   sorted, unless the crate enables its `preserve_order` feature.
//!   The source keeps insertion order, which snapshot comparisons of
//!   `find_serialized_with_children` rely on.
//!
//! `find_fields` and `find_serialized_with_children` need one
//! primitive `lib.rs` does not have yet, `DocStore::all_docs` returning
//! every `(DocId, Doc)` pair; see the batch report for its exact
//! signature and body.

use serde_json::{Map, Value};

use crate::{DocId, DocStore, StoreError};

/// Errors from the member operations: the store's own, a rejected
/// field name or document key (the source throws `Error` with the same
/// message), or unparsable stored JSON.
#[derive(Debug)]
pub enum ChildrenError {
    Store(StoreError),
    Invalid(String),
    Json(serde_json::Error),
}

impl std::fmt::Display for ChildrenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChildrenError::Store(error) => write!(f, "{error}"),
            ChildrenError::Invalid(message) => write!(f, "{message}"),
            ChildrenError::Json(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ChildrenError {}

impl From<StoreError> for ChildrenError {
    fn from(error: StoreError) -> Self {
        ChildrenError::Store(error)
    }
}

impl From<serde_json::Error> for ChildrenError {
    fn from(error: serde_json::Error) -> Self {
        ChildrenError::Json(error)
    }
}

pub type ChildrenResult<T> = std::result::Result<T, ChildrenError>;

/// One field condition of [`DocStore::find_fields`], as in the source:
/// a string to equal, a `$in` list of strings, or a numeric range
/// (`$gt`/`$gte`/`$lt`/`$lte`). Array values never match, unlike NeDB.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldQuery {
    Eq(String),
    In(Vec<String>),
    Range {
        gt: Option<f64>,
        gte: Option<f64>,
        lt: Option<f64>,
        lte: Option<f64>,
    },
}

/// The source's `FIELD_NAME`: `/^[A-Za-z_][A-Za-z0-9_]*$/`.
fn valid_field(field: &str) -> bool {
    let mut chars = field.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn check_member_field(field: &str) -> ChildrenResult<()> {
    if valid_field(field) {
        Ok(())
    } else {
        Err(ChildrenError::Invalid(format!(
            "Unsupported member field: {field}"
        )))
    }
}

/// NeDB's key rules, checked by the source's `serializeDocument` on
/// every member it writes.
fn validate_keys(value: &Value) -> ChildrenResult<()> {
    match value {
        Value::Array(items) => items.iter().try_for_each(validate_keys),
        Value::Object(map) => {
            for (key, item) in map {
                if key.starts_with('$')
                    && !(key == "$$date" && item.is_number())
                    && !(key == "$$deleted" && item == &Value::Bool(true))
                    && key != "$$indexCreated"
                    && key != "$$indexRemoved"
                {
                    return Err(ChildrenError::Invalid(
                        "Field names cannot begin with the $ character".to_owned(),
                    ));
                }
                if key.contains('.') {
                    return Err(ChildrenError::Invalid(
                        "Field names cannot contain a .".to_owned(),
                    ));
                }
                validate_keys(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Equality as the source's `json_extract(data, '$.field') IN (SELECT
/// value FROM json_each(?))` sees it: numbers compare numerically
/// across integer and real, booleans read as 1 and 0 (so `true`
/// matches `1`), strings compare exactly, and null matches nothing,
/// not even null. Objects and arrays compare by their JSON text,
/// which is what `json_extract` returns for them.
fn sqlite_eq(stored: &Value, wanted: &Value) -> bool {
    fn number(value: &Value) -> Option<f64> {
        match value {
            Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
            Value::Number(number) => number.as_f64(),
            _ => None,
        }
    }
    if stored.is_null() || wanted.is_null() {
        return false;
    }
    if let (Some(a), Some(b)) = (number(stored), number(wanted)) {
        // Keep large integers exact where both sides carry them.
        if let (Some(a), Some(b)) = (stored.as_i64(), wanted.as_i64()) {
            return a == b;
        }
        if let (Some(a), Some(b)) = (stored.as_u64(), wanted.as_u64()) {
            return a == b;
        }
        return a == b;
    }
    match (stored, wanted) {
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Array(_), Value::Array(_)) | (Value::Object(_), Value::Object(_)) => {
            let stored_text = stored.to_string();
            let wanted_text = wanted.to_string();
            stored_text == wanted_text
        }
        _ => false,
    }
}

fn member_matches(member: &Value, field: &str, values: &[Value]) -> bool {
    match member.get(field) {
        Some(stored) => values.iter().any(|wanted| sqlite_eq(stored, wanted)),
        None => false,
    }
}

fn parse_children(store: &DocStore, id: &DocId) -> ChildrenResult<Vec<Value>> {
    store
        .children(id)?
        .iter()
        .map(|data| serde_json::from_str(data).map_err(ChildrenError::from))
        .collect()
}

fn write_children(store: &mut DocStore, id: &DocId, members: &[Value]) -> ChildrenResult<()> {
    let rows: Vec<String> = members.iter().map(Value::to_string).collect();
    store.set_children(id, &rows)?;
    Ok(())
}

/// Merges `parent_set` into the stored parent document, as the
/// source's `json_set` update does. A missing parent stays missing.
fn apply_parent_set(
    store: &DocStore,
    id: &DocId,
    parent_set: &Map<String, Value>,
) -> ChildrenResult<()> {
    if parent_set.is_empty() {
        return Ok(());
    }
    let Some(mut doc) = store.get(id)? else {
        return Ok(());
    };
    let mut parent: Value = serde_json::from_str(&doc.data)?;
    let Some(object) = parent.as_object_mut() else {
        return Err(ChildrenError::Invalid(
            "parent document is not an object".to_owned(),
        ));
    };
    for (key, value) in parent_set {
        object.insert(key.clone(), value.clone());
    }
    doc.data = parent.to_string();
    store.upsert(id, &doc)?;
    Ok(())
}

impl DocStore {
    /// Members of the document `id` whose `field` has one of `values`,
    /// in stored order. The source has no `ORDER BY`; stored order is
    /// what its primary-key scan returns.
    pub fn find_members(
        &self,
        id: &DocId,
        field: &str,
        values: &[Value],
    ) -> ChildrenResult<Vec<Value>> {
        check_member_field(field)?;
        Ok(parse_children(self, id)?
            .into_iter()
            .filter(|member| member_matches(member, field, values))
            .collect())
    }

    /// Replaces the members of `id` whose `field` has one of `values`
    /// with what `patch` returns for them; `None` (or a null value,
    /// as in the source) keeps the member. Returns how many members
    /// were replaced. Nothing is written when a replacement breaks
    /// NeDB's key rules.
    pub fn patch_members(
        &mut self,
        id: &DocId,
        field: &str,
        values: &[Value],
        mut patch: impl FnMut(&Value) -> Option<Value>,
    ) -> ChildrenResult<usize> {
        check_member_field(field)?;
        let mut members = parse_children(self, id)?;
        let mut replaced = 0;
        for member in &mut members {
            if !member_matches(member, field, values) {
                continue;
            }
            if let Some(replacement) = patch(member).filter(|value| !value.is_null()) {
                validate_keys(&replacement)?;
                *member = replacement;
                replaced += 1;
            }
        }
        if replaced > 0 {
            write_children(self, id, &members)?;
        }
        Ok(replaced)
    }

    /// Removes the members of `id` whose `match_field` matches any of
    /// `values`, then merges `parent_set` into the parent document.
    /// Empty `values` removes nothing but still applies `parent_set`.
    /// Returns how many members were removed; the source returns
    /// nothing.
    pub fn remove_members(
        &mut self,
        id: &DocId,
        child_field: &str,
        match_field: &str,
        values: &[Value],
        parent_set: &Map<String, Value>,
    ) -> ChildrenResult<usize> {
        if child_field.is_empty() {
            return Err(ChildrenError::Invalid(
                "removeMembersAsync requires a childField".to_owned(),
            ));
        }
        check_member_field(match_field)?;
        for key in parent_set.keys() {
            if !valid_field(key) {
                return Err(ChildrenError::Invalid(format!(
                    "Unsupported parent field: {key}"
                )));
            }
        }
        for value in parent_set.values() {
            validate_keys(value)?;
        }
        let mut removed = 0;
        if !values.is_empty() {
            let members = parse_children(self, id)?;
            let kept: Vec<Value> = members
                .into_iter()
                .filter(|member| {
                    let matches = member_matches(member, match_field, values);
                    removed += usize::from(matches);
                    !matches
                })
                .collect();
            if removed > 0 {
                write_children(self, id, &kept)?;
            }
        }
        apply_parent_set(self, id, parent_set)?;
        Ok(removed)
    }

    /// Prepends `members` ahead of the stored members of `id` when
    /// `predicate` holds for the stored parent document (whose
    /// `child_field` is the empty placeholder, as in the source), and
    /// merges `parent_set` into that document. With `unique_field`,
    /// nothing is added if a stored member already has the value of
    /// one of `members` in that field. Returns 1 when it wrote, 0
    /// when the document is missing, the predicate fails, or the
    /// unique check blocks it.
    pub fn prepend_members(
        &mut self,
        id: &DocId,
        child_field: &str,
        members: &[Value],
        predicate: impl FnOnce(&Value) -> bool,
        parent_set: &Map<String, Value>,
        unique_field: Option<&str>,
    ) -> ChildrenResult<usize> {
        if child_field.is_empty() {
            return Err(ChildrenError::Invalid(
                "prependMembersAsync requires a childField".to_owned(),
            ));
        }
        if let Some(field) = unique_field {
            check_member_field(field)?;
        }
        let Some(mut doc) = self.get(id)? else {
            return Ok(0);
        };
        let parent: Value = serde_json::from_str(&doc.data)?;
        if !predicate(&parent) {
            return Ok(0);
        }
        let stored = parse_children(self, id)?;
        if let Some(field) = unique_field {
            let wanted: Vec<Value> = members
                .iter()
                .map(|member| member.get(field).cloned().unwrap_or(Value::Null))
                .collect();
            if stored
                .iter()
                .any(|member| member_matches(member, field, &wanted))
            {
                return Ok(0);
            }
        }
        for member in members {
            validate_keys(member)?;
        }
        let Value::Object(mut object) = parent else {
            return Err(ChildrenError::Invalid(
                "parent document is not an object".to_owned(),
            ));
        };
        for (key, value) in parent_set {
            object.insert(key.clone(), value.clone());
        }
        object.insert(child_field.to_owned(), Value::Array(Vec::new()));
        let updated = Value::Object(object);
        validate_keys(&updated)?;
        doc.data = updated.to_string();
        doc.has_children = true;
        self.upsert(id, &doc)?;
        let all: Vec<Value> = members.iter().cloned().chain(stored).collect();
        write_children(self, id, &all)?;
        Ok(1)
    }

    /// The values at `paths` of the documents whose fields match
    /// `query`, one array per document in the order of `paths`, with
    /// null for missing values. Paths are dotted field names through
    /// objects. An empty query matches every document.
    pub fn find_fields(
        &self,
        query: &[(&str, FieldQuery)],
        paths: &[&str],
    ) -> ChildrenResult<Vec<Vec<Value>>> {
        for (field, condition) in query {
            let supported = valid_field(field)
                && match condition {
                    FieldQuery::Eq(_) | FieldQuery::In(_) => true,
                    FieldQuery::Range { gt, gte, lt, lte } => {
                        let bounds = [gt, gte, lt, lte];
                        bounds.iter().any(|bound| bound.is_some())
                            && bounds
                                .iter()
                                .filter_map(|bound| **bound)
                                .all(|bound| bound.is_finite())
                    }
                };
            if !supported {
                return Err(ChildrenError::Invalid("Unsupported field query".to_owned()));
            }
        }
        if paths.is_empty() || !paths.iter().all(|path| path.split('.').all(valid_field)) {
            return Err(ChildrenError::Invalid("Unsupported field paths".to_owned()));
        }
        let mut rows = Vec::new();
        for (_id, doc) in self.all_docs()? {
            let document: Value = serde_json::from_str(&doc.data)?;
            if !query
                .iter()
                .all(|(field, condition)| field_matches(document.get(field), condition))
            {
                continue;
            }
            rows.push(
                paths
                    .iter()
                    .map(|path| {
                        path.split('.')
                            .try_fold(&document, |value, part| value.get(part))
                            .cloned()
                            .unwrap_or(Value::Null)
                    })
                    .collect(),
            );
        }
        Ok(rows)
    }

    /// The JSON text of every document with its members under
    /// `child_field`, as `JSON.stringify` writes the documents a full
    /// find returns. Member text is joined without parsing it, so it
    /// keeps its stored form; documents without members keep theirs,
    /// unless a stored date needs reviving into ISO text.
    pub fn find_serialized_with_children(&self, child_field: &str) -> ChildrenResult<Vec<String>> {
        if child_field.is_empty() {
            return Err(ChildrenError::Invalid(
                "Serialized reads with members need a childField".to_owned(),
            ));
        }
        let mut serialized = Vec::new();
        for (id, doc) in self.all_docs()? {
            if !doc.has_children {
                serialized.push(revive_serialized(&doc.data)?);
                continue;
            }
            let children = self.children(&id)?;
            if doc.data.contains("\"$$date\"")
                || children.iter().any(|data| data.contains("\"$$date\""))
            {
                let mut parent: Value = serde_json::from_str(&doc.data)?;
                let members: Vec<Value> = children
                    .iter()
                    .map(|data| serde_json::from_str(data))
                    .collect::<std::result::Result<_, _>>()?;
                let Some(object) = parent.as_object_mut() else {
                    return Err(ChildrenError::Invalid(
                        "parent document is not an object".to_owned(),
                    ));
                };
                object.insert(child_field.to_owned(), Value::Array(members));
                serialized.push(revive_dates(parent).to_string());
                continue;
            }
            // The members take the place of their stored placeholder,
            // so the text keeps the key order of the document.
            let mut parent: Value = serde_json::from_str(&doc.data)?;
            let Some(object) = parent.as_object_mut() else {
                return Err(ChildrenError::Invalid(
                    "parent document is not an object".to_owned(),
                ));
            };
            object
                .entry(child_field.to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
            let members = format!("[{}]", children.join(","));
            let entries: Vec<String> = object
                .iter()
                .map(|(key, value)| {
                    let quoted = Value::String(key.clone()).to_string();
                    if key == child_field {
                        format!("{quoted}:{members}")
                    } else {
                        format!("{quoted}:{value}")
                    }
                })
                .collect();
            serialized.push(format!("{{{}}}", entries.join(",")));
        }
        Ok(serialized)
    }
}

fn field_matches(stored: Option<&Value>, condition: &FieldQuery) -> bool {
    match condition {
        FieldQuery::Eq(wanted) => stored.and_then(Value::as_str) == Some(wanted.as_str()),
        FieldQuery::In(wanted) => stored
            .and_then(Value::as_str)
            .is_some_and(|stored| wanted.iter().any(|wanted| wanted == stored)),
        FieldQuery::Range { gt, gte, lt, lte } => {
            // Booleans read as 0 and 1 in json_extract; the source
            // keeps them out with a json_type check, and a Value::Bool
            // is not a number here either.
            let Some(number) = stored.and_then(Value::as_f64) else {
                return false;
            };
            gt.is_none_or(|bound| number > bound)
                && gte.is_none_or(|bound| number >= bound)
                && lt.is_none_or(|bound| number < bound)
                && lte.is_none_or(|bound| number <= bound)
        }
    }
}

/// Stored text with any `{ "$$date": <ms> }` revived to the ISO text
/// `JSON.stringify` writes for a `Date`; other text passes through.
fn revive_serialized(data: &str) -> ChildrenResult<String> {
    if data.contains("\"$$date\"") {
        Ok(revive_dates(serde_json::from_str(data)?).to_string())
    } else {
        Ok(data.to_owned())
    }
}

fn revive_dates(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(revive_dates).collect()),
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(ms) = map.get("$$date").and_then(Value::as_f64) {
                    return Value::String(iso_from_ms(ms as i64));
                }
            }
            Value::Object(
                map.into_iter()
                    .map(|(key, item)| (key, revive_dates(item)))
                    .collect(),
            )
        }
        other => other,
    }
}

/// `Date.prototype.toISOString` for a millisecond timestamp.
fn iso_from_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let day_ms = ms.rem_euclid(86_400_000);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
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
    let year_text = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else {
        format!("{}{:06}", if year < 0 { "-" } else { "+" }, year.abs())
    };
    format!(
        "{year_text}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        day_ms / 3_600_000,
        day_ms / 60_000 % 60,
        day_ms / 1000 % 60,
        day_ms % 1000
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Doc;

    fn store_with_playlist() -> (DocStore, DocId) {
        let mut store = DocStore::open_in_memory().unwrap();
        let id: DocId = "p".into();
        store
            .upsert(
                &id,
                &Doc {
                    data: json!({"_id": "p", "playlistName": "P", "videos": []}).to_string(),
                    has_children: true,
                },
            )
            .unwrap();
        write_children(
            &mut store,
            &id,
            &[
                json!({"videoId": "a", "length": 10}),
                json!({"videoId": "b", "length": 20}),
                json!({"videoId": "a", "length": 30}),
            ],
        )
        .unwrap();
        (store, id)
    }

    fn video_ids(members: &[Value]) -> Vec<&str> {
        members
            .iter()
            .map(|member| member["videoId"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn find_members_matches_values_in_stored_order() {
        let (store, id) = store_with_playlist();
        let found = store
            .find_members(&id, "videoId", &[json!("b"), json!("missing")])
            .unwrap();
        assert_eq!(found, [json!({"videoId": "b", "length": 20})]);
        let found = store.find_members(&id, "videoId", &[json!("a")]).unwrap();
        assert_eq!(video_ids(&found), ["a", "a"]);
        // Numbers match across integer and real; strings stay distinct.
        assert_eq!(
            store
                .find_members(&id, "length", &[json!(20.0)])
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .find_members(&id, "length", &[json!("20")])
            .unwrap()
            .is_empty());
        // Null matches nothing, and a missing field matches nothing.
        assert!(store
            .find_members(&id, "length", &[Value::Null])
            .unwrap()
            .is_empty());
        assert!(store
            .find_members(&id, "absent", &[json!("a")])
            .unwrap()
            .is_empty());
        assert!(matches!(
            store.find_members(&id, "video-id", &[json!("a")]),
            Err(ChildrenError::Invalid(_))
        ));
    }

    #[test]
    fn patch_members_replaces_keeps_and_counts() {
        let (mut store, id) = store_with_playlist();
        let replaced = store
            .patch_members(&id, "videoId", &[json!("a")], |member| {
                (member["length"] == json!(10)).then(|| json!({"videoId": "a", "length": 11}))
            })
            .unwrap();
        assert_eq!(replaced, 1);
        let members = parse_children(&store, &id).unwrap();
        assert_eq!(members[0]["length"], json!(11));
        assert_eq!(members[2]["length"], json!(30));
        // A null replacement keeps the member, as in the source.
        let replaced = store
            .patch_members(&id, "videoId", &[json!("b")], |_| Some(Value::Null))
            .unwrap();
        assert_eq!(replaced, 0);
        // An invalid replacement key writes nothing.
        assert!(store
            .patch_members(&id, "videoId", &[json!("b")], |_| {
                Some(json!({"bad.key": 1}))
            })
            .is_err());
        assert_eq!(parse_children(&store, &id).unwrap(), members);
    }

    #[test]
    fn remove_members_applies_parent_set() {
        let (mut store, id) = store_with_playlist();
        let parent_set: Map<String, Value> =
            json!({"lastUpdatedAt": 5}).as_object().unwrap().clone();
        let removed = store
            .remove_members(&id, "videos", "videoId", &[json!("a")], &parent_set)
            .unwrap();
        assert_eq!(removed, 2);
        assert_eq!(video_ids(&parse_children(&store, &id).unwrap()), ["b"]);
        let parent: Value = serde_json::from_str(&store.get(&id).unwrap().unwrap().data).unwrap();
        assert_eq!(parent["lastUpdatedAt"], json!(5));
        assert!(store.get(&id).unwrap().unwrap().has_children);
        // Empty values remove nothing but still apply the parent set.
        let parent_set: Map<String, Value> =
            json!({"lastUpdatedAt": 6}).as_object().unwrap().clone();
        assert_eq!(
            store
                .remove_members(&id, "videos", "videoId", &[], &parent_set)
                .unwrap(),
            0
        );
        let parent: Value = serde_json::from_str(&store.get(&id).unwrap().unwrap().data).unwrap();
        assert_eq!(parent["lastUpdatedAt"], json!(6));
        assert!(store
            .remove_members(&id, "", "videoId", &[], &Map::new())
            .is_err());
        assert!(store
            .remove_members(
                &id,
                "videos",
                "videoId",
                &[],
                &json!({"bad-key": 1}).as_object().unwrap().clone()
            )
            .is_err());
    }

    #[test]
    fn prepend_members_orders_checks_and_sets_parent() {
        let (mut store, id) = store_with_playlist();
        let parent_set: Map<String, Value> =
            json!({"lastUpdatedAt": 7}).as_object().unwrap().clone();
        // The predicate sees the stored placeholder, not the members.
        let written = store
            .prepend_members(
                &id,
                "videos",
                &[json!({"videoId": "top"})],
                |doc| doc["videos"] == json!([]),
                &parent_set,
                Some("videoId"),
            )
            .unwrap();
        assert_eq!(written, 1);
        assert_eq!(
            video_ids(&parse_children(&store, &id).unwrap()),
            ["top", "a", "b", "a"]
        );
        let parent: Value = serde_json::from_str(&store.get(&id).unwrap().unwrap().data).unwrap();
        assert_eq!(parent["lastUpdatedAt"], json!(7));
        assert_eq!(parent["videos"], json!([]));
        // The unique field blocks the whole prepend.
        let written = store
            .prepend_members(
                &id,
                "videos",
                &[json!({"videoId": "new"}), json!({"videoId": "b"})],
                |_| true,
                &Map::new(),
                Some("videoId"),
            )
            .unwrap();
        assert_eq!(written, 0);
        assert_eq!(parse_children(&store, &id).unwrap().len(), 4);
        // A failing predicate and a missing document write nothing.
        assert_eq!(
            store
                .prepend_members(
                    &id,
                    "videos",
                    &[json!({"videoId": "x"})],
                    |_| false,
                    &Map::new(),
                    None
                )
                .unwrap(),
            0
        );
        assert_eq!(
            store
                .prepend_members(
                    &"gone".into(),
                    "videos",
                    &[json!({"videoId": "x"})],
                    |_| true,
                    &Map::new(),
                    None
                )
                .unwrap(),
            0
        );
        assert!(store
            .prepend_members(&id, "", &[], |_| true, &Map::new(), None)
            .is_err());
        assert!(store
            .prepend_members(&id, "videos", &[], |_| true, &Map::new(), Some("bad-field"))
            .is_err());
    }

    #[test]
    fn find_fields_matches_strings_lists_and_ranges() {
        let store = DocStore::open_in_memory().unwrap();
        for doc in [
            json!({"_id": "low", "kind": "item", "at": 5, "item": {"isUpcoming": true}}),
            json!({"_id": "mid", "kind": "item", "at": 15}),
            json!({"_id": "high", "kind": "other", "at": 25}),
            json!({"_id": "members", "kind": ["item"], "at": [1, 30]}),
            json!({"_id": "flag", "kind": "item", "at": true}),
        ] {
            store
                .upsert(
                    &doc["_id"].as_str().unwrap().into(),
                    &Doc {
                        data: doc.to_string(),
                        has_children: false,
                    },
                )
                .unwrap();
        }
        let mut rows = store
            .find_fields(
                &[("kind", FieldQuery::Eq("item".to_owned()))],
                &["_id", "item.isUpcoming"],
            )
            .unwrap();
        rows.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
        assert_eq!(
            rows,
            [
                vec![json!("flag"), Value::Null],
                vec![json!("low"), json!(true)],
                vec![json!("mid"), Value::Null],
            ]
        );
        let rows = store
            .find_fields(
                &[(
                    "at",
                    FieldQuery::Range {
                        gt: Some(5.0),
                        gte: None,
                        lt: Some(25.0),
                        lte: None,
                    },
                )],
                &["_id"],
            )
            .unwrap();
        assert_eq!(rows, [vec![json!("mid")]]);
        let rows = store
            .find_fields(
                &[("kind", FieldQuery::In(vec!["other".to_owned()]))],
                &["_id", "at"],
            )
            .unwrap();
        assert_eq!(rows, [vec![json!("high"), json!(25)]]);
        assert!(store.find_fields(&[], &[]).is_err());
        assert!(store
            .find_fields(&[("bad-field", FieldQuery::Eq("x".into()))], &["_id"])
            .is_err());
        assert!(store.find_fields(&[], &["item..isUpcoming"]).is_err());
        assert!(store
            .find_fields(
                &[(
                    "at",
                    FieldQuery::Range {
                        gt: Some(f64::INFINITY),
                        gte: None,
                        lt: None,
                        lte: None,
                    },
                )],
                &["_id"]
            )
            .is_err());
    }

    #[test]
    fn serialized_with_children_joins_members_and_revives_dates() {
        let (mut store, id) = store_with_playlist();
        store
            .upsert(
                &"plain".into(),
                &Doc {
                    data: json!({"_id": "plain", "playlistName": "Plain"}).to_string(),
                    has_children: false,
                },
            )
            .unwrap();
        store
            .upsert(
                &"dated".into(),
                &Doc {
                    data: json!({"_id": "dated", "createdAt": {"$$date": 5}, "videos": []})
                        .to_string(),
                    has_children: true,
                },
            )
            .unwrap();
        write_children(
            &mut store,
            &"dated".into(),
            &[json!({"videoId": "c", "addedAt": {"$$date": 6}})],
        )
        .unwrap();
        let mut serialized = store.find_serialized_with_children("videos").unwrap();
        serialized.sort();
        let parsed: Vec<Value> = serialized
            .iter()
            .map(|text| serde_json::from_str(text).unwrap())
            .collect();
        assert_eq!(
            parsed,
            [
                json!({"_id": "dated", "createdAt": "1970-01-01T00:00:00.005Z",
                       "videos": [{"videoId": "c", "addedAt": "1970-01-01T00:00:00.006Z"}]}),
                json!({"_id": "p", "playlistName": "P", "videos": [
                    {"videoId": "a", "length": 10},
                    {"videoId": "b", "length": 20},
                    {"videoId": "a", "length": 30},
                ]}),
                json!({"_id": "plain", "playlistName": "Plain"}),
            ]
        );
        assert!(store.find_serialized_with_children("").is_err());
        let _ = id;
    }

    #[test]
    fn iso_from_ms_matches_date_to_iso_string() {
        assert_eq!(iso_from_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_from_ms(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(iso_from_ms(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
    }
}
