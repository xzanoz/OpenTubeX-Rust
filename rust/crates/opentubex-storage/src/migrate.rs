//! Legacy NeDB migration, ported from `src/datastores/sqlite.js`:
//! `_import`, `_applyLegacyChanges`, `_removeLegacy` /
//! `_finishRetirement`, `_insertStatements`, and `keyOf`, with the
//! `LegacySource` shape of `src/datastores/sqliteNode.js` /
//! `sqliteBrowser.js`.
//!
//! The caller owns the legacy file and the open sequence, mirroring
//! `_open`: when [`DocStore::legacy_ready`] is false, call
//! [`DocStore::import_legacy`]; on a later start, when the source can
//! fingerprint and hash, call [`DocStore::apply_legacy_changes`], then
//! schedule removal with [`DocStore::legacy_removal_due`] /
//! [`DocStore::begin_legacy_removal`] /
//! [`DocStore::finish_legacy_removal`] around deleting or retiring the
//! file. A retired leftover found at open is finished first, before
//! applying changes, as in the source.
//!
//! Caller boundaries, where this port differs from the source:
//!
//! - No file I/O, timers, index creation, `updates`, or callbacks: the
//!   caller reads the datafile text (`None` for a missing file), stats
//!   the fingerprint, deletes/retires the file, creates indexes for the
//!   returned legacy index names, runs `updates` (also after an import
//!   or a change, as `_updateStatements` does), and fires
//!   `onLegacyImported` / `onLegacyChanges` from the outcomes. The hash
//!   is the caller's, as in `LegacySource.hash` (desktop: SHA-256 of the
//!   serialized document, base64); without one, no `legacy_base` rows
//!   are recorded and later changes cannot be detected, exactly as a
//!   source without `hash` behaves.
//! - Writes are not batched into the source's 2000-statement / 1 MiB
//!   commits and not wrapped in one transaction (the store exposes
//!   none). The `state = ready` marker still commits last, after a
//!   document/member count check, so an interrupted import is wiped
//!   and repeated on the next start; re-running an import is
//!   idempotent. Every document is validated before anything is
//!   wiped, so an invalid legacy document leaves the database
//!   untouched instead of half-imported.
//! - `legacyFingerprint` is removed from `meta` instead of stored as
//!   SQL `NULL`; every read in the source treats both as `null`.
//!   `importedAt` / `legacyRemoved` are stored as decimal text where
//!   the source stores numbers; the source only checks their presence.
//! - Hashes cover `serde_json`'s serialization of the parsed document
//!   (dates already in `{ "$$date": <ms> }` form, as `model.serialize`
//!   writes them). Number formatting can differ from `JSON.stringify`
//!   (for example `1.0`), so a hash recorded here may not match one
//!   the JavaScript app computes for the same document; it then treats
//!   the document as changed once and re-applies it unchanged.
//!
//! Coordinator wiring this module needs, outside this file:
//! - `pub mod migrate;` in `lib.rs`.
//! - New `DocStore` primitives in `lib.rs`, since `conn` is private:
//!   `pub fn set_legacy_base(&self, id: &DocId, hash: &str) -> Result<()>`
//!   (`INSERT INTO legacy_base (id, hash) VALUES (?, ?) ON CONFLICT (id)
//!   DO UPDATE SET hash = excluded.hash`),
//!   `pub fn remove_legacy_base(&self, id: &DocId) -> Result<()>`
//!   (`DELETE FROM legacy_base WHERE id = ?`),
//!   `pub fn all_legacy_base(&self) -> Result<Vec<(DocId, String)>>`
//!   (`SELECT id, hash FROM legacy_base`, ids mapped as in `all_docs`),
//!   `pub fn remove_meta(&self, key: &str) -> Result<()>`
//!   (`DELETE FROM meta WHERE key = ?`), and
//!   `pub fn clear_all(&mut self) -> Result<()>` (one transaction:
//!   `DELETE FROM docs`, `children`, `meta`, `legacy_base`).
//! - `get_meta` should select `CAST(value AS TEXT)` so numeric `meta`
//!   values written by the JavaScript app (`legacyRemoved`) read back
//!   instead of failing the `String` conversion.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::legacy::parse_legacy_datafile;
use crate::{Doc, DocId, DocStore, StoreError};

/// Errors from the migration: the store's own, a rejected document
/// (the source throws `Error` with the same message), or unparsable
/// JSON while serializing.
#[derive(Debug)]
pub enum MigrateError {
    Store(StoreError),
    Invalid(String),
    Json(serde_json::Error),
}

impl std::fmt::Display for MigrateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MigrateError::Store(error) => write!(f, "{error}"),
            MigrateError::Invalid(message) => write!(f, "{message}"),
            MigrateError::Json(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for MigrateError {}

impl From<StoreError> for MigrateError {
    fn from(error: StoreError) -> Self {
        MigrateError::Store(error)
    }
}

impl From<serde_json::Error> for MigrateError {
    fn from(error: serde_json::Error) -> Self {
        MigrateError::Json(error)
    }
}

pub type MigrateResult<T> = std::result::Result<T, MigrateError>;

/// What the legacy source can say about its file, mirroring the
/// optional `LegacySource.fingerprint`: `Unsupported` when the source
/// has no fingerprint function (browser), `Missing` when it returns
/// `null` (no legacy file), `Present` with its value otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyFingerprint<'a> {
    Unsupported,
    Missing,
    Present(&'a str),
}

impl<'a> LegacyFingerprint<'a> {
    fn value(self) -> Option<&'a str> {
        match self {
            LegacyFingerprint::Present(value) => Some(value),
            _ => None,
        }
    }
}

/// Result of [`DocStore::import_legacy`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyImported {
    pub documents: usize,
    /// Legacy index field names for the caller to index, as
    /// `_readLegacy` adds them to the datastore's indexes.
    pub indexes: Vec<String>,
    /// Whether to fire `onLegacyImported`: only sources that can tell
    /// an older version's later writes apart report it, and only when
    /// their legacy file existed at import.
    pub report: bool,
}

/// Result of [`DocStore::apply_legacy_changes`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyChanges {
    /// The fingerprint matches the stored one; the legacy file was
    /// not read.
    Unchanged,
    /// Changes were found but the backup callback refused, so nothing
    /// was applied and the fingerprint was left unchanged for the next
    /// start to retry, as in the source.
    Aborted { changed: usize, deleted: usize },
    /// Changes applied (possibly none, when the legacy file is gone
    /// and only its fingerprint was cleared). Fire `onLegacyChanges`
    /// when `changed` or `deleted` is nonzero.
    Applied {
        changed: usize,
        deleted: usize,
        indexes: Vec<String>,
    },
}

/// The source's `keyOf`: strings and numbers keep their native SQLite
/// value; every other `_id` uses a prefixed serialization, so it is
/// still a text key here.
pub(crate) fn key_of(id: &Value) -> MigrateResult<DocId> {
    match id {
        Value::String(text) => Ok(DocId::Text(text.clone())),
        Value::Number(number) => Ok(DocId::Number(number.as_f64().unwrap_or_default())),
        other => Ok(DocId::Text(format!(
            "\u{1}{}",
            serde_json::to_string(&serde_json::json!({ "id": other }))?
        ))),
    }
}

/// A hashable form of [`DocId`] for the base map; `-0.0` and `0.0` are
/// one key, as in SQLite and in a JS `Map`.
#[derive(PartialEq, Eq, Hash)]
enum Key {
    Text(String),
    Number(u64),
}

impl From<&DocId> for Key {
    fn from(id: &DocId) -> Self {
        match id {
            DocId::Text(text) => Key::Text(text.clone()),
            DocId::Number(number) => Key::Number(if *number == 0.0 { 0 } else { number.to_bits() }),
        }
    }
}

/// NeDB's key rules, checked by the source's `serializeDocument` on
/// every document and member it writes.
fn validate_keys(value: &Value) -> MigrateResult<()> {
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
                    return Err(MigrateError::Invalid(
                        "Field names cannot begin with the $ character".to_owned(),
                    ));
                }
                if key.contains('.') {
                    return Err(MigrateError::Invalid(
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

/// One legacy document ready to store: `_insertStatements` as data.
/// `child_field` array members become child rows and the stored
/// document keeps the field as `[]`, in place, so reassembled
/// documents keep their key order; an empty array still counts as
/// having children, as in the source.
struct Prepared {
    key: DocId,
    data: String,
    has_children: bool,
    children: Vec<String>,
    hash: Option<String>,
}

fn prepare(
    doc: &Value,
    child_field: Option<&str>,
    hash: Option<&dyn Fn(&str) -> String>,
) -> MigrateResult<Prepared> {
    validate_keys(doc)?;
    let object = doc.as_object().expect("legacy documents are objects");
    let key = key_of(object.get("_id").expect("legacy documents have _id"))?;
    let hash = hash
        .map(|hash| serde_json::to_string(doc).map(|text| hash(&text)))
        .transpose()?;
    let members = child_field
        .and_then(|field| object.get(field))
        .and_then(Value::as_array);
    let (data, children) = match (child_field, members) {
        (Some(field), Some(members)) => {
            let mut stored = object.clone();
            stored.insert(field.to_owned(), Value::Array(Vec::new()));
            let children = members
                .iter()
                .map(serde_json::to_string)
                .collect::<Result<Vec<_>, _>>()?;
            (serde_json::to_string(&Value::Object(stored))?, children)
        }
        _ => (serde_json::to_string(doc)?, Vec::new()),
    };
    Ok(Prepared {
        key,
        data,
        has_children: members.is_some(),
        children,
        hash,
    })
}

/// Every legacy document prepared, rejecting duplicate keys the way
/// the source's `INSERT` does. The parser already collapses documents
/// whose `_id`s share a JS string key; only a prefixed key colliding
/// with a literal string `_id` can still duplicate.
fn prepare_all(
    docs: &[Value],
    child_field: Option<&str>,
    hash: Option<&dyn Fn(&str) -> String>,
) -> MigrateResult<Vec<Prepared>> {
    let mut seen = HashSet::new();
    let mut prepared = Vec::with_capacity(docs.len());
    for doc in docs {
        let doc = prepare(doc, child_field, hash)?;
        if !seen.insert(Key::from(&doc.key)) {
            let key = match &doc.key {
                DocId::Text(text) => text.clone(),
                DocId::Number(number) => number.to_string(),
            };
            return Err(MigrateError::Invalid(format!(
                "Can't insert key {key}, it violates the unique constraint"
            )));
        }
        prepared.push(doc);
    }
    Ok(prepared)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

impl DocStore {
    /// Whether the import committed, the source's `state = ready`
    /// marker. When false, the caller imports instead of reading.
    pub fn legacy_ready(&self) -> MigrateResult<bool> {
        Ok(self.get_meta("state")?.as_deref() == Some("ready"))
    }

    fn store_prepared(&mut self, doc: &Prepared) -> MigrateResult<()> {
        self.upsert(
            &doc.key,
            &Doc {
                data: doc.data.clone(),
                has_children: doc.has_children,
            },
        )?;
        if doc.has_children {
            self.set_children(&doc.key, &doc.children)?;
        }
        if let Some(hash) = &doc.hash {
            self.set_legacy_base(&doc.key, hash)?;
        }
        Ok(())
    }

    /// Imports the legacy datafile, `_import` in the source: every
    /// table is wiped, the documents (with `child_field` members as
    /// child rows) and their `legacy_base` hashes are stored, the
    /// fingerprint is recorded, and `state = ready` is written last,
    /// only when the stored document and member counts match. Safe to
    /// repeat after an interrupted import; on a ready store it wipes
    /// newer data, so the caller gates it on [`Self::legacy_ready`].
    pub fn import_legacy(
        &mut self,
        datafile: Option<&str>,
        fingerprint: LegacyFingerprint,
        child_field: Option<&str>,
        hash: Option<&dyn Fn(&str) -> String>,
    ) -> MigrateResult<LegacyImported> {
        let legacy = parse_legacy_datafile(datafile);
        let prepared = prepare_all(&legacy.data, child_field, hash)?;
        let members: usize = prepared.iter().map(|doc| doc.children.len()).sum();

        self.clear_all()?;
        for doc in &prepared {
            self.store_prepared(doc)?;
        }
        match fingerprint.value() {
            Some(value) => self.set_meta("legacyFingerprint", value)?,
            None => self.remove_meta("legacyFingerprint")?,
        }
        self.set_meta("importedAt", &now_ms().to_string())?;

        let stored_docs = self.count()?;
        let mut stored_members = 0usize;
        for doc in &prepared {
            if doc.has_children {
                stored_members += self.children(&doc.key)?.len();
            }
        }
        if stored_docs != prepared.len() as i64 || stored_members != members {
            return Err(MigrateError::Invalid(format!(
                "Library import stored {stored_docs}/{} documents and {stored_members}/{members} members",
                prepared.len()
            )));
        }
        self.set_meta("state", "ready")?;
        Ok(LegacyImported {
            documents: prepared.len(),
            indexes: legacy.indexes,
            report: fingerprint.value().is_some(),
        })
    }

    /// Applies what an older version changed in the legacy datafile
    /// since it was imported or last checked, `_applyLegacyChanges`
    /// in the source. Documents it edited replace the stored ones,
    /// documents it deleted are deleted, and a document it added is
    /// added only when no stored document has that id, so a default
    /// the older version created cannot replace existing data;
    /// untouched documents keep their newer state either way. The
    /// `legacy_base` hash is recorded for every legacy document, so
    /// the next check diffs against this state.
    ///
    /// `backup` runs only when something would change, before any
    /// write; returning `false` aborts the whole apply, as a failed
    /// backup does in the source. A missing legacy file
    /// (`fingerprint: None`) only clears the stored fingerprint.
    pub fn apply_legacy_changes(
        &mut self,
        datafile: Option<&str>,
        fingerprint: Option<&str>,
        child_field: Option<&str>,
        hash: &dyn Fn(&str) -> String,
        backup: &mut dyn FnMut() -> bool,
    ) -> MigrateResult<LegacyChanges> {
        if fingerprint == self.get_meta("legacyFingerprint")?.as_deref() {
            return Ok(LegacyChanges::Unchanged);
        }
        let mut changed = 0usize;
        let mut deleted = 0usize;
        let mut indexes = Vec::new();
        // Writes are decided before any of them runs, as the source
        // builds its statement list first.
        let mut replace: Vec<Prepared> = Vec::new();
        let mut add: Vec<Prepared> = Vec::new();
        let mut record_base: Vec<(DocId, String)> = Vec::new();
        let mut remove: Vec<DocId> = Vec::new();
        if fingerprint.is_some() {
            let legacy = parse_legacy_datafile(datafile);
            indexes = legacy.indexes;
            let prepared = prepare_all(&legacy.data, child_field, Some(hash))?;
            let base: HashMap<Key, String> = self
                .all_legacy_base()?
                .into_iter()
                .map(|(id, hash)| (Key::from(&id), hash))
                .collect();
            let mut seen = HashSet::new();
            for doc in prepared {
                let key = Key::from(&doc.key);
                seen.insert(key);
                let doc_hash = doc.hash.clone().expect("hash is always computed here");
                match base.get(&Key::from(&doc.key)) {
                    None => {
                        if self.get(&doc.key)?.is_none() {
                            changed += 1;
                            add.push(doc);
                        } else {
                            record_base.push((doc.key.clone(), doc_hash));
                        }
                    }
                    Some(base_hash) if *base_hash != doc_hash => {
                        changed += 1;
                        replace.push(doc);
                    }
                    Some(_) => {}
                }
            }
            for (id, _) in self.all_legacy_base()? {
                if !seen.contains(&Key::from(&id)) {
                    deleted += 1;
                    remove.push(id);
                }
            }
        }
        if (changed > 0 || deleted > 0) && !backup() {
            return Ok(LegacyChanges::Aborted { changed, deleted });
        }
        for doc in &replace {
            self.remove(&doc.key)?;
            self.store_prepared(doc)?;
        }
        for doc in &add {
            self.store_prepared(doc)?;
        }
        for (id, hash) in &record_base {
            self.set_legacy_base(id, hash)?;
        }
        for id in &remove {
            self.remove(id)?;
            self.remove_legacy_base(id)?;
        }
        match fingerprint {
            Some(value) => self.set_meta("legacyFingerprint", value)?,
            None => self.remove_meta("legacyFingerprint")?,
        }
        Ok(LegacyChanges::Applied {
            changed,
            deleted,
            indexes,
        })
    }

    /// Whether a later start may delete the legacy datastore,
    /// `_removeLegacy`'s gate: only once this database was read back
    /// after the import, and only while the legacy file is exactly
    /// the one whose changes were applied. A file an older version
    /// recreated after a removal is kept until its changes apply.
    pub fn legacy_removal_due(&self, fingerprint: LegacyFingerprint) -> MigrateResult<bool> {
        let removed = self.get_meta("legacyRemoved")?.is_some();
        Ok(match fingerprint {
            LegacyFingerprint::Unsupported => !removed,
            LegacyFingerprint::Missing => !removed,
            LegacyFingerprint::Present(value) => {
                Some(value) == self.get_meta("legacyFingerprint")?.as_deref()
            }
        })
    }

    /// Clears `legacy_base` before the caller deletes the legacy file
    /// (the non-retiring path of `_removeLegacy`): an older version
    /// starting after the deletion creates a new legacy datastore
    /// without the library, and only the documents it adds may be
    /// applied from that. A retiring source skips this and keeps the
    /// base until the file has moved aside.
    pub fn begin_legacy_removal(&mut self) -> MigrateResult<()> {
        for (id, _) in self.all_legacy_base()? {
            self.remove_legacy_base(&id)?;
        }
        Ok(())
    }

    /// Records that the legacy datastore is removed, after the caller
    /// deleted it or retired it aside (`_finishRetirement`): the base
    /// and fingerprint go, `legacyRemoved` is stamped. The caller
    /// then deletes the retired file, if any; until this is recorded,
    /// every start retries the removal.
    pub fn finish_legacy_removal(&mut self) -> MigrateResult<()> {
        self.begin_legacy_removal()?;
        self.remove_meta("legacyFingerprint")?;
        self.set_meta("legacyRemoved", &now_ms().to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Stand-in for the desktop SHA-256: any stable hash of the text.
    fn hash(text: &str) -> String {
        let mut state = 0xcbf29ce484222325u64;
        for byte in text.bytes() {
            state ^= u64::from(byte);
            state = state.wrapping_mul(0x100000001b3);
        }
        format!("{state:016x}")
    }

    fn store() -> DocStore {
        DocStore::open_in_memory().unwrap()
    }

    fn doc(store: &DocStore, id: &str) -> Value {
        serde_json::from_str(&store.get(&id.into()).unwrap().unwrap().data).unwrap()
    }

    const LEGACY: &str = "{\"_id\":\"a\",\"v\":1}\n\
                          {\"_id\":\"b\",\"videos\":[{\"videoId\":\"x\"},{\"videoId\":\"y\"}]}\n\
                          {\"_id\":5,\"v\":\"five\"}\n\
                          {\"$$indexCreated\":{\"fieldName\":\"v\"}}\n";

    #[test]
    fn import_stores_documents_children_hashes_and_state() {
        let mut store = store();
        assert!(!store.legacy_ready().unwrap());
        let imported = store
            .import_legacy(
                Some(LEGACY),
                LegacyFingerprint::Present("fp1"),
                Some("videos"),
                Some(&hash),
            )
            .unwrap();
        assert_eq!(imported.documents, 3);
        assert_eq!(imported.indexes, ["v"]);
        assert!(imported.report);
        assert!(store.legacy_ready().unwrap());
        assert_eq!(doc(&store, "a"), json!({"_id": "a", "v": 1}));
        assert_eq!(doc(&store, "b"), json!({"_id": "b", "videos": []}));
        assert!(store.get(&"b".into()).unwrap().unwrap().has_children);
        assert_eq!(
            store.children(&"b".into()).unwrap(),
            ["{\"videoId\":\"x\"}", "{\"videoId\":\"y\"}"]
        );
        assert_eq!(
            serde_json::from_str::<Value>(&store.get(&5.0.into()).unwrap().unwrap().data).unwrap(),
            json!({"_id": 5, "v": "five"})
        );
        // One base hash per document, over the full legacy document.
        let base = store.all_legacy_base().unwrap();
        assert_eq!(base.len(), 3);
        assert!(base.contains(&(DocId::Text("a".to_owned()), hash("{\"_id\":\"a\",\"v\":1}"))));
        assert_eq!(
            store.get_meta("legacyFingerprint").unwrap().as_deref(),
            Some("fp1")
        );
    }

    #[test]
    fn reimport_is_idempotent_and_missing_file_imports_empty() {
        let mut store = store();
        for _ in 0..2 {
            let imported = store
                .import_legacy(
                    Some(LEGACY),
                    LegacyFingerprint::Present("fp1"),
                    Some("videos"),
                    Some(&hash),
                )
                .unwrap();
            assert_eq!(imported.documents, 3);
            assert_eq!(store.count().unwrap(), 3);
            assert_eq!(store.all_legacy_base().unwrap().len(), 3);
            assert_eq!(store.children(&"b".into()).unwrap().len(), 2);
        }
        let imported = store
            .import_legacy(None, LegacyFingerprint::Missing, None, Some(&hash))
            .unwrap();
        assert_eq!(imported.documents, 0);
        assert!(!imported.report);
        assert_eq!(store.count().unwrap(), 0);
        assert!(store.legacy_ready().unwrap());
        assert!(store.get_meta("legacyFingerprint").unwrap().is_none());
    }

    #[test]
    fn without_hash_no_base_is_recorded() {
        let mut store = store();
        store
            .import_legacy(Some(LEGACY), LegacyFingerprint::Unsupported, None, None)
            .unwrap();
        assert_eq!(store.count().unwrap(), 3);
        assert!(store.all_legacy_base().unwrap().is_empty());
        // No childField: the array stays in the document.
        assert_eq!(doc(&store, "b")["videos"].as_array().unwrap().len(), 2);
        assert!(!store.get(&"b".into()).unwrap().unwrap().has_children);
    }

    #[test]
    fn legacy_changes_apply_edited_added_and_deleted_only() {
        let mut store = store();
        store
            .import_legacy(
                Some(LEGACY),
                LegacyFingerprint::Present("fp1"),
                Some("videos"),
                Some(&hash),
            )
            .unwrap();
        // Newer local state the older version did not touch.
        store
            .upsert(
                &"a".into(),
                &Doc {
                    data: "{\"_id\":\"a\",\"v\":99}".to_owned(),
                    has_children: false,
                },
            )
            .unwrap();
        // Same fingerprint: not even read.
        assert_eq!(
            store
                .apply_legacy_changes(
                    Some("garbage"),
                    Some("fp1"),
                    Some("videos"),
                    &hash,
                    &mut || { panic!("no backup without changes") }
                )
                .unwrap(),
            LegacyChanges::Unchanged
        );
        // Older version: edited b, deleted a and 5, added c, and
        // created a default d that already exists here.
        store
            .upsert(
                &"d".into(),
                &Doc {
                    data: "{\"_id\":\"d\",\"v\":\"newer\"}".to_owned(),
                    has_children: false,
                },
            )
            .unwrap();
        let edited = "{\"_id\":\"b\",\"videos\":[{\"videoId\":\"z\"}]}\n\
                      {\"_id\":\"c\",\"v\":3}\n\
                      {\"_id\":\"d\",\"v\":\"default\"}\n";
        let mut backups = 0;
        let outcome = store
            .apply_legacy_changes(
                Some(edited),
                Some("fp2"),
                Some("videos"),
                &hash,
                &mut || {
                    backups += 1;
                    true
                },
            )
            .unwrap();
        assert_eq!(
            outcome,
            LegacyChanges::Applied {
                changed: 2,
                deleted: 2,
                indexes: Vec::new()
            }
        );
        assert_eq!(backups, 1);
        assert!(store.get(&"a".into()).unwrap().is_none());
        assert!(store.get(&5.0.into()).unwrap().is_none());
        assert_eq!(
            store.children(&"b".into()).unwrap(),
            ["{\"videoId\":\"z\"}"]
        );
        assert_eq!(doc(&store, "c"), json!({"_id": "c", "v": 3}));
        // The added default did not replace the newer document, but
        // its base hash was recorded.
        assert_eq!(doc(&store, "d"), json!({"_id": "d", "v": "newer"}));
        assert_eq!(store.all_legacy_base().unwrap().len(), 3);
        assert_eq!(
            store.get_meta("legacyFingerprint").unwrap().as_deref(),
            Some("fp2")
        );
        // Applying the same state again is a no-op.
        assert_eq!(
            store
                .apply_legacy_changes(
                    Some(edited),
                    Some("fp2"),
                    Some("videos"),
                    &hash,
                    &mut || { panic!("no backup without changes") }
                )
                .unwrap(),
            LegacyChanges::Unchanged
        );
    }

    #[test]
    fn failed_backup_aborts_and_missing_file_only_clears_fingerprint() {
        let mut store = store();
        store
            .import_legacy(
                Some(LEGACY),
                LegacyFingerprint::Present("fp1"),
                None,
                Some(&hash),
            )
            .unwrap();
        let outcome = store
            .apply_legacy_changes(
                Some("{\"_id\":\"a\",\"v\":2}\n"),
                Some("fp2"),
                None,
                &hash,
                &mut || false,
            )
            .unwrap();
        assert_eq!(
            outcome,
            LegacyChanges::Aborted {
                changed: 1,
                deleted: 2
            }
        );
        assert_eq!(doc(&store, "a")["v"], json!(1));
        assert_eq!(
            store.get_meta("legacyFingerprint").unwrap().as_deref(),
            Some("fp1")
        );
        // The legacy file disappearing deletes nothing.
        let outcome = store
            .apply_legacy_changes(None, None, None, &hash, &mut || {
                panic!("no backup without changes")
            })
            .unwrap();
        assert_eq!(
            outcome,
            LegacyChanges::Applied {
                changed: 0,
                deleted: 0,
                indexes: Vec::new()
            }
        );
        assert_eq!(store.count().unwrap(), 3);
        assert!(store.get_meta("legacyFingerprint").unwrap().is_none());
    }

    #[test]
    fn removal_gate_and_finish() {
        let mut store = store();
        store
            .import_legacy(
                Some(LEGACY),
                LegacyFingerprint::Present("fp1"),
                None,
                Some(&hash),
            )
            .unwrap();
        assert!(store
            .legacy_removal_due(LegacyFingerprint::Present("fp1"))
            .unwrap());
        // Recreated by an older version: keep until its changes apply.
        assert!(!store
            .legacy_removal_due(LegacyFingerprint::Present("fp2"))
            .unwrap());
        assert!(store
            .legacy_removal_due(LegacyFingerprint::Missing)
            .unwrap());
        store.begin_legacy_removal().unwrap();
        assert!(store.all_legacy_base().unwrap().is_empty());
        store.finish_legacy_removal().unwrap();
        assert!(store.get_meta("legacyRemoved").unwrap().is_some());
        assert!(store.get_meta("legacyFingerprint").unwrap().is_none());
        assert!(!store
            .legacy_removal_due(LegacyFingerprint::Missing)
            .unwrap());
        assert!(!store
            .legacy_removal_due(LegacyFingerprint::Unsupported)
            .unwrap());
        assert_eq!(store.count().unwrap(), 3);
    }

    #[test]
    fn non_primitive_ids_use_the_prefixed_key() {
        let mut store = store();
        store
            .import_legacy(
                Some("{\"_id\":true,\"v\":1}\n"),
                LegacyFingerprint::Missing,
                None,
                Some(&hash),
            )
            .unwrap();
        let key = DocId::Text("\u{1}{\"id\":true}".to_owned());
        assert!(store.get(&key).unwrap().is_some());
        assert_eq!(store.all_legacy_base().unwrap()[0].0, key);
    }

    #[test]
    fn invalid_legacy_document_leaves_the_store_untouched() {
        let mut store = store();
        store
            .import_legacy(
                Some(LEGACY),
                LegacyFingerprint::Present("fp1"),
                None,
                Some(&hash),
            )
            .unwrap();
        let result = store.import_legacy(
            Some("{\"_id\":\"x\",\"$bad\":1}\n"),
            LegacyFingerprint::Present("fp2"),
            None,
            Some(&hash),
        );
        assert!(matches!(result, Err(MigrateError::Invalid(_))));
        assert_eq!(store.count().unwrap(), 3);
        assert!(store.legacy_ready().unwrap());
    }

    #[test]
    fn feed_cache_validators_survive_import_and_a_legacy_refresh() {
        // The feed-cache datastore has no child field; its documents
        // carry the response validators a conditional refresh sends
        // back. A corrupt line and a deletion ride along, as an older
        // version's datafile can hold both.
        let legacy = "{\"_id\":\"rss:https://example.com/feed\",\"etag\":\"W/\\\"v1\\\"\",\
                      \"lastModified\":\"Wed, 23 Dec 2026 00:00:00 GMT\",\
                      \"items\":[{\"id\":\"a\"}],\"seenIds\":[\"a\"]}\n\
                      {\"_id\":\"platform:chan\",\"etag\":\"\\\"p1\\\"\",\"items\":[]}\n\
                      {\"_id\":\"rss:gone\",\"etag\":\"\\\"g1\\\"\"}\n\
                      {\"_id\":\"rss:gone\",\"$$deleted\":true}\n\
                      {\"_id\":\"rss:broken\",\"etag\":\n";
        let mut store = store();
        let imported = store
            .import_legacy(
                Some(legacy),
                LegacyFingerprint::Present("fp1"),
                None,
                Some(&hash),
            )
            .unwrap();
        assert_eq!(imported.documents, 2);
        assert_eq!(
            doc(&store, "rss:https://example.com/feed"),
            json!({
                "_id": "rss:https://example.com/feed",
                "etag": "W/\"v1\"",
                "lastModified": "Wed, 23 Dec 2026 00:00:00 GMT",
                "items": [{"id": "a"}],
                "seenIds": ["a"],
            })
        );
        assert!(store.get(&"rss:gone".into()).unwrap().is_none());

        // The older version refreshed the RSS feed: only its validator
        // and items changed. The platform document is untouched, so
        // exactly one document applies.
        let refreshed = "{\"_id\":\"rss:https://example.com/feed\",\"etag\":\"W/\\\"v2\\\"\",\
                         \"lastModified\":\"Thu, 24 Dec 2026 00:00:00 GMT\",\
                         \"items\":[{\"id\":\"b\"}],\"seenIds\":[\"a\",\"b\"]}\n\
                         {\"_id\":\"platform:chan\",\"etag\":\"\\\"p1\\\"\",\"items\":[]}\n";
        let outcome = store
            .apply_legacy_changes(Some(refreshed), Some("fp2"), None, &hash, &mut || true)
            .unwrap();
        assert_eq!(
            outcome,
            LegacyChanges::Applied {
                changed: 1,
                deleted: 0,
                indexes: Vec::new()
            }
        );
        let feed = doc(&store, "rss:https://example.com/feed");
        assert_eq!(feed["etag"], json!("W/\"v2\""));
        assert_eq!(feed["seenIds"], json!(["a", "b"]));
        assert_eq!(doc(&store, "platform:chan")["etag"], json!("\"p1\""));
    }
}
