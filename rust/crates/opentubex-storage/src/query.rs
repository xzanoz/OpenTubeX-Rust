//! NeDB-style query matching and update modifiers over JSON documents.
//!
//! Port of the matching `src/datastores/sqlite.js` delegates to NeDB's
//! `model.match` / `model.modify` (plus `withSetMatching`'s large-`$in`
//! rewrite, whose semantics this keeps: array members match, recursively,
//! and strings never equal numbers), restricted to the operators the app
//! and `tests/unit/sqlite-datastore.test.mjs` actually use. `$and` and
//! `$addToSet` are not used there; they are included because the porting
//! brief lists them and NeDB defines them.
//!
//! Caller boundary: documents and queries are plain JSON
//! (`serde_json::Value`, `preserve_order`). There is no error channel, so
//! what NeDB throws on (unknown operator, `$inc` on a string, a dotted
//! modifier path, changing `_id`, mixing modifier and replacement keys)
//! matches nothing / changes nothing here; the caller decides whether
//! that is an error, as `sqlite.js` does with `checkModifierPaths` and
//! its `_id` check. `$where` functions are not JSON and never match; the
//! caller translates them (a `$pull` by ID set becomes
//! `{ field: { $in: [...] } }`). `$$date` values stay plain objects;
//! reviving dates is the caller's job, as in `sqlite.js`'s `deserialize`.

use serde_json::{Map, Number, Value};

/// True when `doc` matches the NeDB-style `query`.
///
/// An empty query matches everything. Keys are implicitly ANDed; `$or`
/// and `$not` take subqueries. A field key may be a dot path
/// (`"a.b"`), traversing objects and arrays of objects. Equality is
/// deep, `'5'` never equals `5`, and an array field matches a value
/// equal to any member, recursively. Field operators: `$in`, `$nin`,
/// `$ne`, `$gt`, `$gte`, `$lt`, `$lte`, `$exists`, `$elemMatch`.
/// `$ne`/`$nin` also match a missing field. Range operators compare
/// only same-type values (number with number, string with string), per
/// array member, so `{ at: { $gt: 5, $lt: 25 } }` matches `[1, 30]`.
pub fn matches_query(doc: &Value, query: &Value) -> bool {
    let Some(query) = query.as_object() else {
        return false;
    };
    query.iter().all(|(key, condition)| match key.as_str() {
        "$or" => condition
            .as_array()
            .is_some_and(|subs| subs.iter().any(|sub| matches_query(doc, sub))),
        "$and" => condition
            .as_array()
            .is_some_and(|subs| subs.iter().all(|sub| matches_query(doc, sub))),
        "$not" => !matches_query(doc, condition),
        _ if key.starts_with('$') => false,
        _ => match_condition(&field_values(doc, key), condition),
    })
}

/// Outcome of [`apply_update`]: a valid update that changes nothing is
/// distinct from an invalid one, as in NeDB (the first writes nothing,
/// the second throws).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    Changed,
    Unchanged,
    Invalid,
}

/// Applies a NeDB-style `update` to `doc`.
///
/// Modifier updates support `$set`, `$unset`, `$inc`, `$push` (plain
/// value or `{ $each: [...] }`), `$pull` (equal members, or members
/// matching a subquery / operator object) and `$addToSet` (plain or
/// `$each`). Modifier paths are top-level fields only, as
/// `checkModifierPaths` in `sqlite.js` requires. An update with no
/// `$` keys replaces the whole document, keeping its `_id`. The update
/// is atomic: an invalid modifier leaves `doc` untouched, as NeDB
/// prepares every change before writing.
pub fn apply_update(doc: &mut Value, update: &Value) -> UpdateOutcome {
    let Some(update) = update.as_object() else {
        return UpdateOutcome::Invalid;
    };
    let mut next = doc.clone();
    if !apply(&mut next, update) {
        return UpdateOutcome::Invalid;
    }
    if deep_eq(&next, doc) {
        return UpdateOutcome::Unchanged;
    }
    *doc = next;
    UpdateOutcome::Changed
}

fn apply(doc: &mut Value, update: &Map<String, Value>) -> bool {
    let modifiers = update.keys().filter(|key| key.starts_with('$')).count();
    if modifiers == 0 {
        // Replacement: keep the stored `_id`, refuse to change it.
        let mut replacement = update.clone();
        if let Some(id) = doc.get("_id") {
            match replacement.get("_id") {
                Some(new_id) if !deep_eq(new_id, id) => return false,
                Some(_) => {}
                None => {
                    let mut with_id = Map::new();
                    with_id.insert("_id".to_owned(), id.clone());
                    with_id.extend(replacement);
                    replacement = with_id;
                }
            }
        }
        *doc = Value::Object(replacement);
        return true;
    }
    if modifiers != update.len() {
        return false;
    }
    let Some(fields) = doc.as_object_mut() else {
        return false;
    };
    for (op, changes) in update {
        let Some(changes) = changes.as_object() else {
            return false;
        };
        for (field, value) in changes {
            if field.contains('.') || field == "__proto__" {
                return false;
            }
            if !apply_modifier(fields, op, field, value) {
                return false;
            }
        }
    }
    true
}

fn apply_modifier(fields: &mut Map<String, Value>, op: &str, field: &str, value: &Value) -> bool {
    match op {
        "$set" => {
            fields.insert(field.to_owned(), value.clone());
            true
        }
        "$unset" => {
            fields.remove(field);
            true
        }
        "$inc" => {
            let Some(amount) = value.as_number() else {
                return false;
            };
            match fields.get(field) {
                None => {
                    fields.insert(field.to_owned(), value.clone());
                    true
                }
                Some(Value::Number(current)) => match add_numbers(current, amount) {
                    Some(sum) => {
                        fields.insert(field.to_owned(), Value::Number(sum));
                        true
                    }
                    None => false,
                },
                Some(_) => false,
            }
        }
        "$push" | "$addToSet" => {
            let items: Vec<Value> = match each_items(value) {
                Some(items) => items.to_vec(),
                None if is_operator_object(value) => return false,
                None => vec![value.clone()],
            };
            let array = match fields
                .entry(field.to_owned())
                .or_insert_with(|| Value::Array(Vec::new()))
            {
                Value::Array(array) => array,
                _ => return false,
            };
            for item in items {
                if op == "$push" || !array.iter().any(|member| deep_eq(member, &item)) {
                    array.push(item);
                }
            }
            true
        }
        "$pull" => match fields.get_mut(field) {
            None => true,
            Some(Value::Array(array)) => {
                array.retain(|member| !pull_matches(member, value));
                true
            }
            Some(_) => false,
        },
        _ => false,
    }
}

/// The `$each` list of a `$push`/`$addToSet` value, if it is one.
fn each_items(value: &Value) -> Option<&[Value]> {
    let object = value.as_object()?;
    if object.len() == 1 {
        object.get("$each")?.as_array().map(Vec::as_slice)
    } else {
        None
    }
}

fn pull_matches(member: &Value, condition: &Value) -> bool {
    if is_operator_object(condition) {
        match_condition(&[Some(member)], condition)
    } else if condition.is_object() {
        matches_query(member, condition)
    } else {
        deep_eq(member, condition)
    }
}

fn add_numbers(a: &Number, b: &Number) -> Option<Number> {
    if let (Some(a), Some(b)) = (a.as_i64(), b.as_i64()) {
        if let Some(sum) = a.checked_add(b) {
            return Some(sum.into());
        }
    }
    Number::from_f64(a.as_f64()? + b.as_f64()?)
}

/// Values at a dot path: one per array branch, `None` where missing.
fn field_values<'a>(doc: &'a Value, path: &str) -> Vec<Option<&'a Value>> {
    let mut values = vec![Some(doc)];
    for part in path.split('.') {
        let mut next = Vec::new();
        for value in values {
            match value {
                Some(Value::Object(object)) => next.push(object.get(part)),
                Some(Value::Array(array)) => {
                    if let Ok(index) = part.parse::<usize>() {
                        next.push(array.get(index));
                    } else {
                        next.extend(array.iter().map(|member| member.get(part)));
                    }
                }
                _ => next.push(None),
            }
        }
        values = next;
    }
    values
}

fn is_operator_object(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|object| !object.is_empty() && object.keys().all(|key| key.starts_with('$')))
}

fn match_condition(values: &[Option<&Value>], condition: &Value) -> bool {
    if !is_operator_object(condition) {
        return values
            .iter()
            .any(|value| value.is_some_and(|value| equals_or_member(value, condition)));
    }
    condition
        .as_object()
        .unwrap()
        .iter()
        .all(|(op, operand)| match op.as_str() {
            "$exists" => values.iter().any(Option::is_some) == truthy(operand),
            "$ne" => !values
                .iter()
                .any(|value| value.is_some_and(|value| equals_or_member(value, operand))),
            "$in" => operand.as_array().is_some_and(|options| {
                values.iter().any(|value| {
                    value.is_some_and(|value| {
                        options.iter().any(|option| equals_or_member(value, option))
                    })
                })
            }),
            "$nin" => operand.as_array().is_some_and(|options| {
                !values.iter().any(|value| {
                    value.is_some_and(|value| {
                        options.iter().any(|option| equals_or_member(value, option))
                    })
                })
            }),
            "$gt" | "$gte" | "$lt" | "$lte" => values.iter().any(|value| {
                value.is_some_and(|value| {
                    any_member(value, &|member| {
                        compare(member, operand).is_some_and(|ord| match op.as_str() {
                            "$gt" => ord == std::cmp::Ordering::Greater,
                            "$gte" => ord != std::cmp::Ordering::Less,
                            "$lt" => ord == std::cmp::Ordering::Less,
                            _ => ord != std::cmp::Ordering::Greater,
                        })
                    })
                })
            }),
            "$elemMatch" => values.iter().any(|value| {
                value.is_some_and(|value| match value {
                    Value::Array(array) => array.iter().any(|member| {
                        if is_operator_object(operand) {
                            match_condition(&[Some(member)], operand)
                        } else {
                            matches_query(member, operand)
                        }
                    }),
                    _ => false,
                })
            }),
            _ => false,
        })
}

/// `value` equals `expected`, or is an array with a member that does,
/// recursively, as NeDB and `withSetMatching` match array fields.
fn equals_or_member(value: &Value, expected: &Value) -> bool {
    deep_eq(value, expected)
        || match value {
            Value::Array(array) => array
                .iter()
                .any(|member| equals_or_member(member, expected)),
            _ => false,
        }
}

fn any_member(value: &Value, test: &impl Fn(&Value) -> bool) -> bool {
    test(value)
        || match value {
            Value::Array(array) => array.iter().any(|member| any_member(member, test)),
            _ => false,
        }
}

/// Same-type ordering for range operators; other pairings never match.
fn compare(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            if let (Some(a), Some(b)) = (a.as_i64(), b.as_i64()) {
                Some(a.cmp(&b))
            } else {
                a.as_f64()?.partial_cmp(&b.as_f64()?)
            }
        }
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        _ => None,
    }
}

fn truthy(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false))
        && value.as_f64() != Some(0.0)
        && value.as_str() != Some("")
}

/// Deep equality with numeric values compared by value, not spelling:
/// `5` equals `5.0`, but neither equals `"5"`.
fn deep_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            compare(&Value::Number(a.clone()), &Value::Number(b.clone()))
                == Some(std::cmp::Ordering::Equal)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| deep_eq(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| deep_eq(value, other)))
        }
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn equality_types_and_array_members() {
        // sqlite-datastore.test.mjs: '5' and 5 stay distinct, array
        // fields match their members, nested arrays too.
        assert!(matches_query(&json!({"_id": "5"}), &json!({"_id": "5"})));
        assert!(!matches_query(&json!({"_id": 5}), &json!({"_id": "5"})));
        assert!(matches_query(&json!({"_id": 5.0}), &json!({"_id": 5})));
        assert!(matches_query(
            &json!({"videoId": ["x"]}),
            &json!({"videoId": "x"})
        ));
        assert!(matches_query(
            &json!({"videoId": [["x"]]}),
            &json!({"videoId": {"$in": ["x", "y"]}})
        ));
        assert!(matches_query(
            &json!({"videoId": "x", "kind": ["other", "item"]}),
            &json!({"videoId": "x", "kind": "item"})
        ));
        assert!(matches_query(&json!({"a": 1}), &json!({})));
        assert!(!matches_query(&json!({"a": 1}), &json!({"a": 1, "b": 2})));
        assert!(matches_query(
            &json!({"icon": {"name": "x", "size": 2}}),
            &json!({"icon": {"size": 2, "name": "x"}})
        ));
        assert!(!matches_query(&json!({}), &json!({"icon": null})));
        assert!(matches_query(
            &json!({"icon": null}),
            &json!({"icon": null})
        ));
    }

    #[test]
    fn in_nin_ne_and_exists() {
        let doc = json!({"_id": 5, "protected": true});
        assert!(matches_query(&doc, &json!({"_id": {"$in": ["5", 5]}})));
        assert!(!matches_query(&doc, &json!({"_id": {"$in": ["5"]}})));
        assert!(matches_query(
            &doc,
            &json!({"_id": {"$nin": ["5", "missing"]}})
        ));
        assert!(!matches_query(&doc, &json!({"_id": {"$nin": [5]}})));
        assert!(matches_query(&doc, &json!({"gone": {"$nin": [1]}})));
        // base.js: { addVideosToTop: { $ne: true } } must match missing.
        assert!(matches_query(
            &doc,
            &json!({"addVideosToTop": {"$ne": true}})
        ));
        assert!(!matches_query(&doc, &json!({"protected": {"$ne": true}})));
        assert!(matches_query(
            &doc,
            &json!({"protected": {"$exists": true}})
        ));
        assert!(matches_query(&doc, &json!({"gone": {"$exists": false}})));
        assert!(!matches_query(&doc, &json!({"gone": {"$exists": true}})));
        assert!(!matches_query(&doc, &json!({"_id": {"$where": 1}})));
        assert!(!matches_query(&doc, &json!({"$where": 1})));
    }

    #[test]
    fn ranges_match_nedb() {
        // sqlite-datastore.test.mjs range fixture.
        let queries = [
            (json!({"at": {"$gte": 15}}), vec!["mid", "high", "members"]),
            (json!({"at": {"$gt": 5, "$lt": 25}}), vec!["mid", "members"]),
            (json!({"at": {"$lte": 15}}), vec!["low", "mid", "members"]),
            (json!({"at": {"$lt": 2}}), vec!["members"]),
            (json!({"at": {"$lt": 10}}), vec!["low", "members"]),
        ];
        let docs = [
            json!({"_id": "low", "at": 5}),
            json!({"_id": "mid", "at": 15}),
            json!({"_id": "high", "at": 25}),
            json!({"_id": "members", "at": [1, 30]}),
            json!({"_id": "text", "at": "20"}),
            json!({"_id": "missing"}),
        ];
        for (query, expected) in queries {
            let found: Vec<&str> = docs
                .iter()
                .filter(|doc| matches_query(doc, &query))
                .map(|doc| doc["_id"].as_str().unwrap())
                .collect();
            assert_eq!(found, expected, "{query}");
        }
        assert!(matches_query(
            &json!({"date": "2026-01-02"}),
            &json!({"date": {"$gt": "2026-01-01"}})
        ));
    }

    #[test]
    fn or_not_elem_match_and_dot_path() {
        // base.js profile icon repair and subscription checks.
        let icon = json!({"_id": "main", "$or": [{"icon": null}, {"icon": {"$exists": false}}]});
        assert!(matches_query(&json!({"_id": "main"}), &icon));
        assert!(matches_query(&json!({"_id": "main", "icon": null}), &icon));
        assert!(!matches_query(
            &json!({"_id": "main", "icon": {"name": "x"}}),
            &icon
        ));
        let subscribed = json!({"subscriptions": {"$elemMatch": {"id": "UCa"}}});
        assert!(matches_query(
            &json!({"subscriptions": [{"id": "UCb"}, {"id": "UCa"}]}),
            &subscribed
        ));
        assert!(!matches_query(
            &json!({"subscriptions": [{"id": "UCb"}]}),
            &json!({"$not": {"subscriptions": {"$elemMatch": {"id": "UCb"}}}})
        ));
        assert!(matches_query(
            &json!({"subscriptions": [{"id": "UCa"}, {"id": "UCb"}]}),
            &json!({"subscriptions": {"$elemMatch": {"id": {"$in": ["UCb"]}}}})
        ));
        assert!(matches_query(
            &json!({"a": {"b": [{"c": 1}, {"c": 2}]}}),
            &json!({"a.b.c": 2})
        ));
        assert!(matches_query(
            &json!({"a": {"b": 1}}),
            &json!({"$and": [{"a.b": 1}, {"a": {"$exists": true}}]})
        ));
    }

    #[test]
    fn set_unset_inc() {
        let mut doc = json!({"_id": "p", "title": "Old", "pending": 1});
        assert_eq!(
            apply_update(&mut doc, &json!({"$set": {"title": "New"}})),
            UpdateOutcome::Changed
        );
        assert_ne!(
            apply_update(&mut doc, &json!({"$set": {"title": "New"}})),
            UpdateOutcome::Changed
        );
        assert_eq!(
            apply_update(&mut doc, &json!({"$unset": {"pending": true}})),
            UpdateOutcome::Changed
        );
        assert_ne!(
            apply_update(&mut doc, &json!({"$unset": {"pending": true}})),
            UpdateOutcome::Changed
        );
        assert_eq!(doc, json!({"_id": "p", "title": "New"}));

        // base.js watchStats: $inc creates, then adds, beside $set.
        let mut stats = json!({"_id": "2026-01-01"});
        assert_eq!(
            apply_update(
                &mut stats,
                &json!({"$inc": {"seconds": 30}, "$set": {"date": "2026-01-01"}})
            ),
            UpdateOutcome::Changed
        );
        assert_eq!(
            apply_update(&mut stats, &json!({"$inc": {"seconds": 1.5}})),
            UpdateOutcome::Changed
        );
        assert_eq!(stats["seconds"], json!(31.5));
        // $inc on a string is invalid and changes nothing, atomically.
        let before = stats.clone();
        assert_ne!(
            apply_update(&mut stats, &json!({"$inc": {"date": 1}, "$set": {"x": 1}})),
            UpdateOutcome::Changed
        );
        assert_eq!(stats, before);
    }

    #[test]
    fn push_pull_add_to_set() {
        let mut doc = json!({"_id": "p", "videos": [{"playlistItemId": "a"}]});
        assert_eq!(
            apply_update(
                &mut doc,
                &json!({"$push": {"videos": {"playlistItemId": "b"}}})
            ),
            UpdateOutcome::Changed
        );
        assert_eq!(
            apply_update(
                &mut doc,
                &json!({"$push": {"videos": {"$each": [{"playlistItemId": "c"}]}}})
            ),
            UpdateOutcome::Changed
        );
        assert_eq!(
            apply_update(
                &mut doc,
                &json!({"$pull": {"videos": {"playlistItemId": "a"}}})
            ),
            UpdateOutcome::Changed
        );
        assert_eq!(
            doc["videos"],
            json!([{"playlistItemId": "b"}, {"playlistItemId": "c"}])
        );
        assert_ne!(
            apply_update(
                &mut doc,
                &json!({"$pull": {"videos": {"playlistItemId": "gone"}}})
            ),
            UpdateOutcome::Changed
        );
        // The $where $pull in base.js, translated by the caller.
        assert_eq!(
            apply_update(
                &mut doc,
                &json!({"$pull": {"videos": {"playlistItemId": {"$in": ["b"]}}}})
            ),
            UpdateOutcome::Changed
        );
        let mut fresh = json!({"_id": "q"});
        assert_eq!(
            apply_update(&mut fresh, &json!({"$push": {"videos": 1}})),
            UpdateOutcome::Changed
        );
        assert_ne!(
            apply_update(&mut fresh, &json!({"$addToSet": {"videos": 1}})),
            UpdateOutcome::Changed
        );
        assert_eq!(
            apply_update(
                &mut fresh,
                &json!({"$addToSet": {"videos": {"$each": [1, 2]}}})
            ),
            UpdateOutcome::Changed
        );
        assert_eq!(fresh["videos"], json!([1, 2]));
        assert_ne!(
            apply_update(&mut fresh, &json!({"$push": {"_id": 1}})),
            UpdateOutcome::Changed
        );
    }

    #[test]
    fn replacement_and_invalid_updates() {
        let mut doc = json!({"_id": "p", "title": "Old", "extra": 1});
        assert_eq!(
            apply_update(&mut doc, &json!({"title": "New"})),
            UpdateOutcome::Changed
        );
        assert_eq!(doc, json!({"_id": "p", "title": "New"}));
        assert_ne!(
            apply_update(&mut doc, &json!({"_id": "other", "title": "X"})),
            UpdateOutcome::Changed
        );
        assert_ne!(
            apply_update(&mut doc, &json!({"$set": {"nested.path": 1}})),
            UpdateOutcome::Changed
        );
        assert_ne!(
            apply_update(&mut doc, &json!({"$set": {"title": "X"}, "plain": 1})),
            UpdateOutcome::Changed
        );
        assert_ne!(
            apply_update(&mut doc, &json!({"$rename": {"title": "t"}})),
            UpdateOutcome::Changed
        );
        assert_eq!(doc, json!({"_id": "p", "title": "New"}));
    }
}
