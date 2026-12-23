//! Document CRUD over [`DocStore`], mirroring the async document API of
//! `src/datastores/sqlite.js` (`insertAsync`, `findAsync`, `findOneAsync`,
//! `updateAsync`, `removeAsync`, `replaceAllAsync`, `findSerializedAsync`)
//! at the `serde_json::Value` level. Query matching and modifier updates
//! live in `crate::query` (`matches_query`, `apply_update`); this module
//! only moves documents between the store and those functions.
//!
//! Caller boundaries, where this layer is narrower than the source:
//! - No `childField`: child rows are never read or merged into documents,
//!   and `has_children` is preserved on update. Removing a document (also
//!   through `replace_all`) still deletes its child rows, as in the source.
//! - `_id` must be text or a finite number (mapped to [`DocId`], so `'5'`
//!   and `5` stay distinct). Other `_id` types, which the source stores
//!   under a prefixed serialization, are rejected. A missing or `null`
//!   `_id` gets a generated 16-character id, as in the source.
//! - No upsert or `returnUpdatedDocs` update options, no projection or
//!   sorting, and no `updateManyAsync` / `replaceManyAsync` batching.
//! - An invalid update (`UpdateOutcome::Invalid`) fails the whole call
//!   and nothing is written; a valid update that changes nothing still
//!   counts as updated, as in the source. All modifications are
//!   prepared before any write.
//! - Writes are not wrapped in one transaction (the store exposes none),
//!   so an I/O error mid-batch can leave a partial write. Validation
//!   errors are all detected before writing.
//! - Key order in stored JSON follows `serde_json` (sorted unless the
//!   `preserve_order` feature is enabled); `find_serialized` returns the
//!   stored text verbatim either way.
//!
//! Rust-only hardening the source does not have: a document over
//! [`MAX_DOCUMENT_SIZE`] serialized bytes, a batch over
//! [`MAX_DOCUMENTS_PER_BATCH`], or a write that would take the store
//! over [`MAX_DOCUMENTS`] documents is refused before anything is
//! written, so one giant or runaway import cannot fill the disk or
//! wipe a store through `replace_all`. `replace_all` (the backup
//! restore path) may still restore up to [`MAX_DOCUMENTS`] at once.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::query::{apply_update, matches_query, UpdateOutcome};
use crate::{Doc, DocId, DocStore, StoreError};

/// Errors from the document layer. `UniqueViolation` mirrors the source's
/// `uniqueViolated` error, message included.
#[derive(Debug)]
pub enum CrudError {
    Store(StoreError),
    UniqueViolation(String),
    Invalid(String),
    Json(serde_json::Error),
}

impl std::fmt::Display for CrudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CrudError::Store(error) => write!(f, "{error}"),
            CrudError::UniqueViolation(message) | CrudError::Invalid(message) => {
                write!(f, "{message}")
            }
            CrudError::Json(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CrudError {}

impl From<StoreError> for CrudError {
    fn from(error: StoreError) -> Self {
        CrudError::Store(error)
    }
}

impl From<serde_json::Error> for CrudError {
    fn from(error: serde_json::Error) -> Self {
        CrudError::Json(error)
    }
}

pub type CrudResult<T> = std::result::Result<T, CrudError>;

/// Largest serialized document accepted, in bytes. Real documents
/// (a history entry, a playlist without its child videos, the
/// settings object) are kilobytes; 16 MiB leaves wide headroom while
/// refusing a document that would bloat every full-store scan.
pub const MAX_DOCUMENT_SIZE: usize = 16 * 1024 * 1024;
/// Most documents one `insert_many` call accepts.
pub const MAX_DOCUMENTS_PER_BATCH: usize = 100_000;
/// Most documents one datastore holds. `insert_many` refuses a batch
/// that would cross it; `replace_all` refuses a larger replacement.
pub const MAX_DOCUMENTS: usize = 1_000_000;

fn check_count(incoming: usize, existing: usize, max_batch: usize) -> CrudResult<()> {
    if incoming > max_batch {
        return Err(invalid(&format!(
            "too many documents in one batch: {incoming} over the limit of {max_batch}"
        )));
    }
    if existing.saturating_add(incoming) > MAX_DOCUMENTS {
        return Err(invalid(&format!(
            "datastore document limit of {MAX_DOCUMENTS} would be exceeded"
        )));
    }
    Ok(())
}

fn invalid(message: &str) -> CrudError {
    CrudError::Invalid(message.to_owned())
}

fn unique_violation(id: &DocId) -> CrudError {
    let key = match id {
        DocId::Text(text) => text.clone(),
        DocId::Number(number) => number.to_string(),
    };
    CrudError::UniqueViolation(format!(
        "Can't insert key {key}, it violates the unique constraint"
    ))
}

/// Text and finite-number `_id` values map to [`DocId`]; anything else
/// has no key in this layer.
fn id_of(value: &Value) -> Option<DocId> {
    match value {
        Value::String(text) => Some(DocId::Text(text.clone())),
        Value::Number(number) => number.as_f64().filter(|n| n.is_finite()).map(DocId::Number),
        _ => None,
    }
}

/// A generated `_id` like the source's `uid(16)`: 16 alphanumeric
/// characters. Uniqueness is checked against the store by the caller.
fn generated_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut state = nanos
        ^ (u64::from(std::process::id()) << 32)
        ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    (0..16)
        .map(|_| {
            // xorshift64; enough to scatter ids, not a security boundary.
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            CHARS[(state % CHARS.len() as u64) as usize] as char
        })
        .collect()
}

/// Validates one new document and returns it with its key, generating an
/// `_id` when missing or `null`, as `_prepareInsert` in the source does.
fn prepare_insert(doc: &Value) -> CrudResult<(DocId, Value)> {
    let object = doc
        .as_object()
        .ok_or_else(|| invalid("Documents must be objects"))?;
    match object.get("_id") {
        None | Some(Value::Null) => {
            let mut prepared = object.clone();
            let id = generated_id();
            prepared.insert("_id".to_owned(), Value::String(id.clone()));
            Ok((DocId::Text(id), Value::Object(prepared)))
        }
        Some(value) => {
            let id =
                id_of(value).ok_or_else(|| invalid("_id must be a string or a finite number"))?;
            Ok((id, doc.clone()))
        }
    }
}

fn stored_doc(doc: &Value, has_children: bool) -> CrudResult<Doc> {
    stored_doc_with_limit(doc, has_children, MAX_DOCUMENT_SIZE)
}

fn stored_doc_with_limit(doc: &Value, has_children: bool, max_size: usize) -> CrudResult<Doc> {
    let data = serde_json::to_string(doc)?;
    if data.len() > max_size {
        return Err(invalid(&format!(
            "document of {} bytes exceeds the limit of {max_size} bytes",
            data.len()
        )));
    }
    Ok(Doc { data, has_children })
}

/// Every stored document parsed, with its key and `has_children` flag,
/// in storage order.
fn all_parsed(store: &DocStore) -> CrudResult<Vec<(DocId, Value, bool)>> {
    store
        .all_docs()?
        .into_iter()
        .map(|(id, doc)| Ok((id, serde_json::from_str(&doc.data)?, doc.has_children)))
        .collect()
}

impl DocStore {
    /// Inserts one document, rejecting a duplicate `_id` like
    /// `insertAsync`. Returns the stored document, with its generated
    /// `_id` when it had none.
    pub fn insert(&self, doc: &Value) -> CrudResult<Value> {
        Ok(self.insert_many(std::slice::from_ref(doc))?.remove(0))
    }

    /// Inserts documents like `insertAsync` with an array: every document
    /// is validated and checked for duplicates, within the batch and
    /// against the store, before any of them is written.
    pub fn insert_many(&self, docs: &[Value]) -> CrudResult<Vec<Value>> {
        check_count(
            docs.len(),
            usize::try_from(self.count()?).unwrap_or(usize::MAX),
            MAX_DOCUMENTS_PER_BATCH,
        )?;
        let mut prepared = Vec::with_capacity(docs.len());
        for doc in docs {
            let (id, doc) = prepare_insert(doc)?;
            if prepared.iter().any(|(seen, _, _)| *seen == id) || self.get(&id)?.is_some() {
                return Err(unique_violation(&id));
            }
            // Serialize (and size-check) before any write, so a giant
            // document late in the batch writes nothing.
            let stored = stored_doc(&doc, false)?;
            prepared.push((id, doc, stored));
        }
        for (id, _, stored) in &prepared {
            self.upsert(id, stored)?;
        }
        Ok(prepared.into_iter().map(|(_, doc, _)| doc).collect())
    }

    /// Every document matching `query`, in storage order, like
    /// `findAsync`.
    pub fn find(&self, query: &Value) -> CrudResult<Vec<Value>> {
        Ok(all_parsed(self)?
            .into_iter()
            .map(|(_, doc, _)| doc)
            .filter(|doc| matches_query(doc, query))
            .collect())
    }

    /// The first document matching `query`, or `None`, like
    /// `findOneAsync`.
    pub fn find_one(&self, query: &Value) -> CrudResult<Option<Value>> {
        for (_, doc, _) in all_parsed(self)? {
            if matches_query(&doc, query) {
                return Ok(Some(doc));
            }
        }
        Ok(None)
    }

    /// Applies `update` to the first matching document, or to every
    /// match when `multi`, like `updateAsync`. Returns how many
    /// documents were updated. Changing a document's `_id` is rejected
    /// and, like an invalid update, leaves every document unchanged.
    pub fn update(&self, query: &Value, update: &Value, multi: bool) -> CrudResult<usize> {
        let mut modifications = Vec::new();
        for (id, mut doc, has_children) in all_parsed(self)? {
            if !matches_query(&doc, query) {
                continue;
            }
            if apply_update(&mut doc, update) == UpdateOutcome::Invalid {
                return Err(invalid("update could not be applied"));
            }
            let new_id = doc
                .as_object()
                .and_then(|object: &Map<String, Value>| object.get("_id"))
                .and_then(id_of);
            if new_id.as_ref() != Some(&id) {
                return Err(invalid("You cannot change a document's _id"));
            }
            modifications.push((id, doc, has_children));
            if !multi {
                break;
            }
        }
        // Serialize (and size-check) every modification before writing
        // any, so an oversize result leaves all documents unchanged.
        let mut writes = Vec::with_capacity(modifications.len());
        for (id, doc, has_children) in &modifications {
            writes.push((id, stored_doc(doc, *has_children)?));
        }
        let affected = writes.len();
        for (id, stored) in &writes {
            self.upsert(id, stored)?;
        }
        Ok(affected)
    }

    /// Removes the first matching document, or every match when `multi`,
    /// like `removeAsync`. Returns how many documents were removed.
    /// Child rows of removed documents go with them.
    pub fn remove_matching(&mut self, query: &Value, multi: bool) -> CrudResult<usize> {
        let mut ids = Vec::new();
        for (id, doc, _) in all_parsed(self)? {
            if matches_query(&doc, query) {
                ids.push(id);
                if !multi {
                    break;
                }
            }
        }
        let mut removed = 0;
        for id in &ids {
            if self.remove(id)? {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Replaces every document with `docs`, like `replaceAllAsync`. An
    /// invalid replacement (non-object, bad or duplicate `_id`) leaves
    /// the stored documents unchanged.
    pub fn replace_all(&mut self, docs: &[Value]) -> CrudResult<()> {
        // A restore may replace the whole store, so the batch cap here
        // is the datastore cap itself.
        check_count(docs.len(), 0, MAX_DOCUMENTS)?;
        let mut prepared = Vec::with_capacity(docs.len());
        for doc in docs {
            let (id, doc) = prepare_insert(doc)?;
            if prepared.iter().any(|(seen, _)| *seen == id) {
                return Err(unique_violation(&id));
            }
            // Serialize (and size-check) before deleting anything, so
            // a giant replacement cannot wipe the stored documents.
            prepared.push((id, stored_doc(&doc, false)?));
        }
        for (id, _) in self.all_docs()? {
            self.remove(&id)?;
        }
        for (id, stored) in &prepared {
            self.upsert(id, stored)?;
        }
        Ok(())
    }

    /// The stored JSON text of every document, in storage order, parsed
    /// by nobody, like `findSerializedAsync`. Dates keep their stored
    /// `{ "$$date": ... }` form.
    pub fn find_serialized(&self) -> CrudResult<Vec<String>> {
        Ok(self
            .all_docs()?
            .into_iter()
            .map(|(_, doc)| doc.data)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store() -> DocStore {
        DocStore::open_in_memory().unwrap()
    }

    #[test]
    fn insert_rejects_duplicates_and_generates_ids() {
        let store = store();
        let inserted = store.insert(&json!({"_id": "a", "kind": "x"})).unwrap();
        assert_eq!(inserted["_id"], "a");
        match store.insert(&json!({"_id": "a"})) {
            Err(CrudError::UniqueViolation(message)) => {
                assert_eq!(
                    message,
                    "Can't insert key a, it violates the unique constraint"
                )
            }
            other => panic!("duplicate _id must be rejected, got {other:?}"),
        }
        let generated = store.insert(&json!({"kind": "y"})).unwrap();
        assert_eq!(generated["_id"].as_str().unwrap().len(), 16);
        assert!(store.insert(&json!([1])).is_err());
        assert!(store.insert(&json!({"_id": true})).is_err());
        // A batch with an internal duplicate writes nothing.
        assert!(store
            .insert_many(&[json!({"_id": "b"}), json!({"_id": "b"})])
            .is_err());
        assert!(store.find_one(&json!({"_id": "b"})).unwrap().is_none());
    }

    #[test]
    fn text_and_number_ids_stay_distinct() {
        let store = store();
        store.insert(&json!({"_id": "5", "kind": "text"})).unwrap();
        store.insert(&json!({"_id": 5, "kind": "number"})).unwrap();
        assert_eq!(store.count().unwrap(), 2);
        assert_eq!(
            store.find_one(&json!({"_id": "5"})).unwrap().unwrap()["kind"],
            "text"
        );
        assert_eq!(
            store.find_one(&json!({"_id": 5})).unwrap().unwrap()["kind"],
            "number"
        );
    }

    #[test]
    fn find_update_and_remove_follow_multi() {
        let mut store = store();
        store
            .insert_many(&[
                json!({"_id": "a", "kind": "x", "n": 1}),
                json!({"_id": "b", "kind": "x", "n": 2}),
                json!({"_id": "c", "kind": "y", "n": 3}),
            ])
            .unwrap();
        assert_eq!(store.find(&json!({"kind": "x"})).unwrap().len(), 2);
        assert!(store.find_one(&json!({"kind": "z"})).unwrap().is_none());

        let query = json!({"kind": "x"});
        let update = json!({"$set": {"seen": true}});
        assert_eq!(store.update(&query, &update, false).unwrap(), 1);
        assert_eq!(store.find(&json!({"seen": true})).unwrap().len(), 1);
        assert_eq!(store.update(&query, &update, true).unwrap(), 2);
        assert_eq!(store.find(&json!({"seen": true})).unwrap().len(), 2);

        assert_eq!(store.remove_matching(&query, false).unwrap(), 1);
        assert_eq!(store.remove_matching(&json!({}), true).unwrap(), 2);
        assert_eq!(store.count().unwrap(), 0);
    }

    #[test]
    fn update_cannot_change_id() {
        let store = store();
        store.insert(&json!({"_id": "a", "n": 1})).unwrap();
        let result = store.update(&json!({"_id": "a"}), &json!({"$set": {"_id": "b"}}), false);
        assert!(matches!(result, Err(CrudError::Invalid(_))));
        assert_eq!(
            store.find_one(&json!({"_id": "a"})).unwrap().unwrap()["n"],
            1
        );
    }

    #[test]
    fn replace_all_and_find_serialized() {
        let mut store = store();
        store.insert(&json!({"_id": "old"})).unwrap();
        // Invalid replacement leaves the stored documents unchanged.
        assert!(store
            .replace_all(&[json!({"_id": "x"}), json!({"_id": "x"})])
            .is_err());
        assert!(store.find_one(&json!({"_id": "old"})).unwrap().is_some());

        store
            .replace_all(&[json!({"_id": "x", "n": 1}), json!({"_id": 7})])
            .unwrap();
        assert!(store.find_one(&json!({"_id": "old"})).unwrap().is_none());
        let serialized = store.find_serialized().unwrap();
        assert_eq!(serialized.len(), 2);
        assert!(serialized.iter().any(|text| text.contains("\"_id\":\"x\"")));
        assert!(serialized.iter().any(|text| text.contains("\"_id\":7")));
    }

    #[test]
    fn document_size_limit_boundary() {
        // Serialized form of {"_id":"a","v":"..."}: 18 bytes of framing.
        let doc = json!({"_id": "a", "v": "x".repeat(82)});
        assert_eq!(serde_json::to_string(&doc).unwrap().len(), 100);
        assert!(stored_doc_with_limit(&doc, false, 100).is_ok());
        match stored_doc_with_limit(&doc, false, 99) {
            Err(CrudError::Invalid(message)) => {
                assert!(message.contains("100 bytes"), "{message}");
                assert!(message.contains("99"), "{message}");
            }
            other => panic!("oversize document must be refused, got {other:?}"),
        }
    }

    #[test]
    fn giant_document_is_refused_and_writes_nothing() {
        let mut store = store();
        store.insert(&json!({"_id": "keep", "n": 1})).unwrap();
        let giant = json!({"_id": "big", "v": "x".repeat(MAX_DOCUMENT_SIZE)});

        assert!(matches!(store.insert(&giant), Err(CrudError::Invalid(_))));
        // A giant late in a batch: the valid head is not written either.
        assert!(store
            .insert_many(&[json!({"_id": "head"}), giant.clone()])
            .is_err());
        assert!(store.find_one(&json!({"_id": "head"})).unwrap().is_none());
        // A giant replacement does not wipe the stored documents.
        assert!(store.replace_all(&[giant]).is_err());
        assert_eq!(
            store.find_one(&json!({"_id": "keep"})).unwrap().unwrap()["n"],
            1
        );
        // An update growing a document past the limit changes nothing.
        let grow = json!({"$set": {"v": "x".repeat(MAX_DOCUMENT_SIZE)}});
        assert!(store.update(&json!({"_id": "keep"}), &grow, false).is_err());
        assert!(store
            .find_one(&json!({"_id": "keep"}))
            .unwrap()
            .unwrap()
            .get("v")
            .is_none());
        assert_eq!(store.count().unwrap(), 1);
    }

    #[test]
    fn document_count_limits() {
        assert!(check_count(MAX_DOCUMENTS_PER_BATCH, 0, MAX_DOCUMENTS_PER_BATCH).is_ok());
        assert!(check_count(MAX_DOCUMENTS_PER_BATCH + 1, 0, MAX_DOCUMENTS_PER_BATCH).is_err());
        // Exactly at the datastore cap is allowed, one over is not.
        assert!(check_count(1, MAX_DOCUMENTS - 1, MAX_DOCUMENTS_PER_BATCH).is_ok());
        assert!(check_count(1, MAX_DOCUMENTS, MAX_DOCUMENTS_PER_BATCH).is_err());
        assert!(check_count(0, MAX_DOCUMENTS, MAX_DOCUMENTS_PER_BATCH).is_ok());
        // replace_all may restore up to the datastore cap in one call.
        assert!(check_count(MAX_DOCUMENTS, 0, MAX_DOCUMENTS).is_ok());
        assert!(check_count(MAX_DOCUMENTS + 1, 0, MAX_DOCUMENTS).is_err());

        // An over-limit batch is refused before any document is read.
        let store = store();
        let batch: Vec<Value> = (0..=MAX_DOCUMENTS_PER_BATCH)
            .map(|i| json!({"_id": i}))
            .collect();
        assert!(matches!(
            store.insert_many(&batch),
            Err(CrudError::Invalid(_))
        ));
        assert_eq!(store.count().unwrap(), 0);
        // Empty batches stay valid no-ops.
        assert!(store.insert_many(&[]).unwrap().is_empty());
    }
}
