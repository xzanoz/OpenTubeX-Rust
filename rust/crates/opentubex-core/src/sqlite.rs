//! Pure decisions of `src/datastores/sqlite.js`.
//!
//! Caller boundary: the SQLite driver, NeDB model serialization, legacy
//! datafile parsing, transactions and migration I/O stay with the caller.
//! It hands in keys, field names, query shapes and stored member rows.

pub const MIGRATION_BATCH_SIZE: usize = 2000;
pub const MIGRATION_BATCH_BYTES: usize = 1024 * 1024;
pub const PREFETCH_LIFETIME_MS: u64 = 30_000;
/// Below this many `$in` values, NeDB's own matcher is as fast.
pub const SET_MATCH_MIN_VALUES: usize = 16;
pub const DATE_MARKER: &str = "\"$$date\"";

pub const SCHEMA: [&str; 4] = [
    "CREATE TABLE IF NOT EXISTS docs (id PRIMARY KEY NOT NULL, data TEXT NOT NULL, has_children INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS children (parent NOT NULL, pos INTEGER NOT NULL, data TEXT NOT NULL, PRIMARY KEY (parent, pos)) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY NOT NULL, value) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS legacy_base (id PRIMARY KEY NOT NULL, hash TEXT NOT NULL) WITHOUT ROWID",
];
pub const SELECT_DOCS: &str = "SELECT id, data, has_children FROM docs";
pub const SELECT_CHILDREN_OF: &str = "SELECT parent, data FROM children";
pub const SQL_ALL_DATA: &str = "SELECT data FROM docs";
pub const SQL_BY_ID: &str = "SELECT id, data, has_children FROM docs WHERE id = ?";
pub const SQL_BY_IDS: &str =
    "SELECT id, data, has_children FROM docs WHERE id IN (SELECT value FROM json_each(?))";
pub const SQL_EXISTING_IDS: &str =
    "SELECT id FROM docs WHERE id IN (SELECT value FROM json_each(?))";
pub const SQL_UPSERT: &str = "INSERT INTO docs (id, data, has_children) VALUES (?, ?, ?) ON CONFLICT (id) DO UPDATE SET data = excluded.data, has_children = excluded.has_children";
pub const SQL_INSERT: &str = "INSERT INTO docs (id, data, has_children) VALUES (?, ?, ?)";
pub const SQL_REMOVE: &str = "DELETE FROM docs WHERE id = ?";
pub const SQL_CHANGES: &str = "SELECT changes()";
pub const SQL_CHILDREN: &str = "SELECT pos, data FROM children WHERE parent = ? ORDER BY pos";
pub const SQL_NEXT_CHILD: &str = "SELECT coalesce(max(pos) + 1, 0) FROM children WHERE parent = ?";
pub const SQL_INSERT_CHILD: &str = "INSERT INTO children (parent, pos, data) VALUES (?, ?, ?)";
pub const SQL_REMOVE_CHILD: &str = "DELETE FROM children WHERE parent = ? AND pos = ?";
pub const SQL_COUNT: &str = "SELECT count(*) FROM docs";
pub const SQL_GET_META: &str = "SELECT value FROM meta WHERE key = ?";
pub const SQL_SET_META: &str =
    "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value";

/// The `meta` key recording that an update ran.
pub fn update_key(key: &str) -> String {
    format!("update:{key}")
}

/// `/^[A-Za-z_][A-Za-z0-9_]*$/` without a regex engine.
pub fn is_field_name(field: &str) -> bool {
    let mut chars = field.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyValue<'a> {
    Text(&'a str),
    Number(f64),
    Other,
}
/// Strings and numbers stay native SQLite values, so `'5'` and `5` differ;
/// other types use a prefixed serialization the caller produces.
pub fn key_is_native(value: KeyValue<'_>) -> bool {
    matches!(value, KeyValue::Text(_) | KeyValue::Number(_))
}
/// Keys lookups pass as they are; JSON keeps only finite numbers.
pub fn is_primitive_key(value: KeyValue<'_>) -> bool {
    match value {
        KeyValue::Text(_) => true,
        KeyValue::Number(number) => number.is_finite(),
        KeyValue::Other => false,
    }
}
/// Keys matching through `json_each`; integers beyond 2^53 read back changed.
pub fn is_json_key(value: KeyValue<'_>) -> bool {
    match value {
        KeyValue::Text(_) => true,
        KeyValue::Number(number) => {
            number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0
        }
        KeyValue::Other => false,
    }
}

/// Whether one query field qualifies for Set matching of its `$in` values:
/// plain field name, `$in` the only operator, enough string/number values,
/// and no `$where` already on the query.
pub fn set_matching_eligible(
    field: &str,
    operator_count: usize,
    values: &[KeyValue<'_>],
    query_has_where: bool,
) -> bool {
    !query_has_where
        && is_field_name(field)
        && operator_count == 1
        && values.len() >= SET_MATCH_MIN_VALUES
        && values.iter().all(|value| key_is_native(*value))
}

/// Stored JSON needs NeDB's reviver only when it holds a date marker.
pub fn needs_date_reviver(data: &str) -> bool {
    data.contains(DATE_MARKER)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKeyError {
    DollarPrefix,
    ContainsDot,
}
/// NeDB field-name rules; the `$$` markers are the only `$` exceptions.
pub fn check_field_key(
    key: &str,
    value_is_number: bool,
    value_is_true: bool,
) -> Result<(), FieldKeyError> {
    if key.starts_with('$')
        && !(key == "$$date" && value_is_number)
        && !(key == "$$deleted" && value_is_true)
        && key != "$$indexCreated"
        && key != "$$indexRemoved"
    {
        return Err(FieldKeyError::DollarPrefix);
    }
    if key.contains('.') {
        return Err(FieldKeyError::ContainsDot);
    }
    Ok(())
}

/// Whether a projection keeps `field`: empty keeps all, a first key of 1
/// means inclusion mode, anything else exclusion mode. `_id` is ignored.
pub fn projects(projection: &[(&str, i64)], field: &str) -> bool {
    let keys: Vec<(&str, i64)> = projection
        .iter()
        .copied()
        .filter(|(key, _)| *key != "_id")
        .collect();
    if keys.is_empty() {
        return true;
    }
    if keys[0].1 == 1 {
        keys.iter().any(|(key, value)| *key == field && *value == 1)
    } else {
        !keys.iter().any(|(key, _)| *key == field)
    }
}

pub fn is_modifier_update(update_keys: &[&str]) -> bool {
    update_keys.iter().any(|key| key.starts_with('$'))
}

/// Modifier paths must be top-level fields: no dots, no `__proto__`.
pub fn modifier_paths_valid(fields: &[&str]) -> bool {
    !fields
        .iter()
        .any(|field| field.contains('.') || *field == "__proto__")
}

/// Whether a `$push` value is a plain append: only `$each` may modify it.
pub fn push_is_append(push_operator_keys: Option<&[&str]>) -> bool {
    match push_operator_keys {
        None => true,
        Some(keys) => !keys
            .iter()
            .any(|key| key.starts_with('$') && *key != "$each"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDiff {
    /// Stored positions to delete, in order.
    pub remove_positions: Vec<i64>,
    /// (position, serialized member) rows to insert, in order.
    pub inserts: Vec<(i64, String)>,
}

/// Row edits turning stored members into `serialized`, keeping the longest
/// common prefix and suffix; only touched rows are removed or rewritten.
pub fn member_diff(stored: &[(i64, &str)], serialized: &[&str]) -> MemberDiff {
    let mut prefix = 0;
    while prefix < stored.len()
        && prefix < serialized.len()
        && stored[prefix].1 == serialized[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < stored.len() - prefix
        && suffix < serialized.len() - prefix
        && stored[stored.len() - 1 - suffix].1 == serialized[serialized.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mut remove_positions: Vec<i64> = stored[prefix..stored.len() - suffix]
        .iter()
        .map(|(pos, _)| *pos)
        .collect();
    let mut inserted: &[&str] = &serialized[prefix..serialized.len() - suffix];
    let mut position;
    if prefix == 0 && suffix > 0 {
        position = stored[stored.len() - suffix].0 - inserted.len() as i64;
    } else {
        position = if prefix > 0 {
            stored[prefix - 1].0 + 1
        } else {
            0
        };
        if suffix > 0 && stored[stored.len() - suffix].0 - position < inserted.len() as i64 {
            remove_positions.extend(stored[stored.len() - suffix..].iter().map(|(pos, _)| *pos));
            inserted = &serialized[prefix..];
        }
    }
    let inserts = inserted
        .iter()
        .map(|child| {
            let row = (position, child.to_string());
            position += 1;
            row
        })
        .collect();
    MemberDiff {
        remove_positions,
        inserts,
    }
}

/// Whether a migration batch must commit before adding another document.
pub fn migration_batch_full(documents: usize, bytes: usize) -> bool {
    documents >= MIGRATION_BATCH_SIZE || bytes >= MIGRATION_BATCH_BYTES
}

pub fn unique_violation_message(key: &str) -> String {
    format!("Can't insert key {key}, it violates the unique constraint")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_fields() {
        assert!(is_field_name("_id2"));
        assert!(!is_field_name("2bad"));
        assert!(!is_field_name("a.b"));
        assert!(key_is_native(KeyValue::Number(5.0)));
        assert!(!key_is_native(KeyValue::Other));
        assert!(is_primitive_key(KeyValue::Number(1.5)));
        assert!(!is_primitive_key(KeyValue::Number(f64::INFINITY)));
        assert!(is_json_key(KeyValue::Number(42.0)));
        assert!(!is_json_key(KeyValue::Number(1.5)));
        assert!(!is_json_key(KeyValue::Number(9_007_199_254_740_992.0)));
        assert_eq!(update_key("v2"), "update:v2");
        assert!(needs_date_reviver("{\"$$date\":1}"));
        assert!(!needs_date_reviver("{\"a\":1}"));
    }

    #[test]
    fn query_rules() {
        let values: Vec<KeyValue<'_>> = (0..16).map(|_| KeyValue::Text("x")).collect();
        assert!(set_matching_eligible("channelId", 1, &values, false));
        assert!(!set_matching_eligible("channelId", 1, &values[..15], false));
        assert!(!set_matching_eligible("$where", 1, &values, false));
        assert!(!set_matching_eligible("channelId", 1, &values, true));
        assert_eq!(check_field_key("name", false, false), Ok(()));
        assert_eq!(check_field_key("$$date", true, false), Ok(()));
        assert_eq!(
            check_field_key("$bad", false, false),
            Err(FieldKeyError::DollarPrefix)
        );
        assert_eq!(
            check_field_key("a.b", false, false),
            Err(FieldKeyError::ContainsDot)
        );
        assert!(projects(&[], "videos"));
        assert!(projects(&[("videos", 1), ("_id", 0)], "videos"));
        assert!(!projects(&[("videos", 1)], "posts"));
        assert!(projects(&[("videos", 0)], "posts"));
        assert!(!projects(&[("videos", 0)], "videos"));
        assert!(is_modifier_update(&["$set"]));
        assert!(!modifier_paths_valid(&["__proto__"]));
        assert!(push_is_append(Some(&["$each"])));
        assert!(!push_is_append(Some(&["$position"])));
    }

    #[test]
    fn member_diffs() {
        let stored = [(0, "a"), (1, "b"), (2, "c")];
        let append = member_diff(&stored, &["a", "b", "c", "d"]);
        assert!(append.remove_positions.is_empty());
        assert_eq!(append.inserts, [(3, "d".to_string())]);
        let prepend = member_diff(&stored, &["z", "a", "b", "c"]);
        assert!(prepend.remove_positions.is_empty());
        assert_eq!(prepend.inserts, [(-1, "z".to_string())]);
        let swap = member_diff(&stored, &["a", "x", "c"]);
        assert_eq!(swap.remove_positions, [1]);
        assert_eq!(swap.inserts, [(1, "x".to_string())]);
        let shrink = member_diff(&stored, &["a"]);
        assert_eq!(shrink.remove_positions, [1, 2]);
        assert!(shrink.inserts.is_empty());
        assert!(migration_batch_full(MIGRATION_BATCH_SIZE, 0));
        assert!(migration_batch_full(1, MIGRATION_BATCH_BYTES));
        assert!(!migration_batch_full(1, 1));
    }
}
