//! SQLite storage for the Rust migration, phase 3.
//!
//! Mirrors the schema of `src/datastores/sqlite.js` exactly (tables
//! `docs`, `children`, `meta`, `legacy_base`, `WITHOUT ROWID`,
//! `PRAGMA user_version` = [`SCHEMA_VERSION`]), so a database written
//! by the JavaScript app opens here and the other way around. Document
//! bodies stay JSON text; parsing them is the caller's job, as in the
//! source. Primary keys keep strings and numbers as native SQLite
//! values, so `'5'` and `5` stay distinct like in NeDB.

pub mod archive;
pub mod backup;
pub mod children;
pub mod crud;
pub mod datastores;
pub mod legacy;
pub mod migrate;
pub mod query;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension, ToSql};

/// The library schema this version reads and writes. A database with a
/// higher `user_version` comes from a newer version and is left
/// untouched (opening it fails instead of writing).
pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: [&str; 4] = [
    "CREATE TABLE IF NOT EXISTS docs (id PRIMARY KEY NOT NULL, data TEXT NOT NULL, has_children INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS children (parent NOT NULL, pos INTEGER NOT NULL, data TEXT NOT NULL, PRIMARY KEY (parent, pos)) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY NOT NULL, value) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS legacy_base (id PRIMARY KEY NOT NULL, hash TEXT NOT NULL) WITHOUT ROWID",
];

/// A document primary key: text or number, kept distinct in SQLite.
#[derive(Clone, Debug, PartialEq)]
pub enum DocId {
    Text(String),
    Number(f64),
}

impl ToSql for DocId {
    fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
        match self {
            DocId::Text(text) => text.to_sql(),
            DocId::Number(number) => number.to_sql(),
        }
    }
}

impl From<&str> for DocId {
    fn from(text: &str) -> Self {
        DocId::Text(text.to_owned())
    }
}

impl From<f64> for DocId {
    fn from(number: f64) -> Self {
        DocId::Number(number)
    }
}

/// One stored document: JSON text plus whether it has child rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub data: String,
    pub has_children: bool,
}

/// Errors opening or using a store.
#[derive(Debug)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    /// The database `user_version` is newer than [`SCHEMA_VERSION`].
    NewerSchema {
        found: i64,
    },
    /// A document over the serialized size limit (see
    /// [`crud::MAX_DOCUMENT_SIZE`]).
    DocumentTooLarge {
        size: usize,
        limit: usize,
    },
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Sqlite(error) => write!(f, "{error}"),
            StoreError::DocumentTooLarge { size, limit } => {
                write!(f, "document of {size} bytes exceeds limit of {limit} bytes")
            }
            StoreError::NewerSchema { found } => {
                write!(
                    f,
                    "database schema version {found} is newer than {SCHEMA_VERSION}"
                )
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        StoreError::Sqlite(error)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// One datastore file (or an in-memory database for tests).
pub struct DocStore {
    conn: Connection,
}

impl DocStore {
    /// Opens (creating if needed) the database at `path`, applying the
    /// schema. Refuses a database from a newer schema version.
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    /// Opens an in-memory database with the schema applied.
    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> Result<Self> {
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::NewerSchema { found: version });
        }
        for sql in SCHEMA {
            conn.execute(sql, [])?;
        }
        if version < SCHEMA_VERSION {
            conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))?;
        }
        Ok(DocStore { conn })
    }

    /// Inserts or replaces one document.
    pub fn upsert(&self, id: &DocId, doc: &Doc) -> Result<()> {
        if doc.data.len() > crud::MAX_DOCUMENT_SIZE {
            return Err(StoreError::DocumentTooLarge {
                size: doc.data.len(),
                limit: crud::MAX_DOCUMENT_SIZE,
            });
        }
        self.conn.execute(
            "INSERT INTO docs (id, data, has_children) VALUES (?, ?, ?) ON CONFLICT (id) DO UPDATE SET data = excluded.data, has_children = excluded.has_children",
            params![id, doc.data, i64::from(doc.has_children)],
        )?;
        Ok(())
    }

    /// Reads one document by id.
    pub fn get(&self, id: &DocId) -> Result<Option<Doc>> {
        let doc = self
            .conn
            .query_row(
                "SELECT data, has_children FROM docs WHERE id = ?",
                params![id],
                |row| {
                    Ok(Doc {
                        data: row.get(0)?,
                        has_children: row.get::<_, i64>(1)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(doc)
    }

    /// Removes one document and its child rows. Returns whether the
    /// document existed.
    pub fn remove(&mut self, id: &DocId) -> Result<bool> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM children WHERE parent = ?", params![id])?;
        let removed = tx.execute("DELETE FROM docs WHERE id = ?", params![id])?;
        tx.commit()?;
        Ok(removed > 0)
    }

    /// Number of stored documents.
    pub fn count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM docs", [], |row| row.get(0))?)
    }

    /// Replaces all child rows of a document, in order.
    pub fn set_children(&mut self, parent: &DocId, children: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM children WHERE parent = ?", params![parent])?;
        for (pos, data) in children.iter().enumerate() {
            tx.execute(
                "INSERT INTO children (parent, pos, data) VALUES (?, ?, ?)",
                params![parent, pos as i64, data],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Child rows of a document, in stored order.
    pub fn children(&self, parent: &DocId) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT data FROM children WHERE parent = ? ORDER BY pos")?;
        let rows = stmt.query_map(params![parent], |row| row.get::<_, String>(0))?;
        let mut children = Vec::new();
        for row in rows {
            children.push(row?);
        }
        Ok(children)
    }

    /// Reads one `meta` value as text.
    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let value = self
            .conn
            .query_row(
                "SELECT CAST(value AS TEXT) FROM meta WHERE key = ?",
                params![key],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
        Ok(value)
    }

    /// Writes one `meta` value.
    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
    /// Every stored document with its id, in storage order.
    pub fn all_docs(&self) -> Result<Vec<(DocId, Doc)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, data, has_children FROM docs")?;
        let rows = stmt.query_map([], |row| {
            let id = match row.get_ref(0)? {
                rusqlite::types::ValueRef::Text(text) => {
                    DocId::Text(String::from_utf8_lossy(text).into_owned())
                }
                rusqlite::types::ValueRef::Integer(number) => DocId::Number(number as f64),
                rusqlite::types::ValueRef::Real(number) => DocId::Number(number),
                _ => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        0,
                        "id".to_owned(),
                        rusqlite::types::Type::Blob,
                    ))
                }
            };
            Ok((
                id,
                Doc {
                    data: row.get(1)?,
                    has_children: row.get::<_, i64>(2)? != 0,
                },
            ))
        })?;
        let mut docs = Vec::new();
        for row in rows {
            docs.push(row?);
        }
        Ok(docs)
    }
    /// Records the hash of a legacy document as imported.
    pub fn set_legacy_base(&self, id: &DocId, hash: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO legacy_base (id, hash) VALUES (?, ?) ON CONFLICT (id) DO UPDATE SET hash = excluded.hash",
            params![id, hash],
        )?;
        Ok(())
    }

    /// Forgets one legacy base hash.
    pub fn remove_legacy_base(&self, id: &DocId) -> Result<()> {
        self.conn
            .execute("DELETE FROM legacy_base WHERE id = ?", params![id])?;
        Ok(())
    }

    /// Every legacy base hash, with ids mapped like [`Self::all_docs`].
    pub fn all_legacy_base(&self) -> Result<Vec<(DocId, String)>> {
        let mut stmt = self.conn.prepare("SELECT id, hash FROM legacy_base")?;
        let rows = stmt.query_map([], |row| {
            let id = match row.get_ref(0)? {
                rusqlite::types::ValueRef::Text(text) => {
                    DocId::Text(String::from_utf8_lossy(text).into_owned())
                }
                rusqlite::types::ValueRef::Integer(number) => DocId::Number(number as f64),
                rusqlite::types::ValueRef::Real(number) => DocId::Number(number),
                _ => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        0,
                        "id".to_owned(),
                        rusqlite::types::Type::Blob,
                    ))
                }
            };
            Ok((id, row.get::<_, String>(1)?))
        })?;
        let mut base = Vec::new();
        for row in rows {
            base.push(row?);
        }
        Ok(base)
    }

    /// Removes one `meta` value.
    pub fn remove_meta(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM meta WHERE key = ?", params![key])?;
        Ok(())
    }

    /// Empties every table in one transaction, for a legacy re-import.
    pub fn clear_all(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM docs; DELETE FROM children; DELETE FROM meta; DELETE FROM legacy_base;",
        )?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(data: &str) -> Doc {
        Doc {
            data: data.to_owned(),
            has_children: false,
        }
    }

    #[test]
    fn round_trip_and_distinct_key_types() {
        let store = DocStore::open_in_memory().unwrap();
        store
            .upsert(&"5".into(), &doc("{\"kind\":\"text\"}"))
            .unwrap();
        store
            .upsert(&5.0.into(), &doc("{\"kind\":\"number\"}"))
            .unwrap();
        assert_eq!(store.count().unwrap(), 2);
        assert_eq!(
            store.get(&"5".into()).unwrap().unwrap().data,
            "{\"kind\":\"text\"}"
        );
        assert_eq!(
            store.get(&5.0.into()).unwrap().unwrap().data,
            "{\"kind\":\"number\"}"
        );
        assert!(store.get(&"missing".into()).unwrap().is_none());
    }

    #[test]
    fn upsert_replaces_and_children_keep_order() {
        let mut store = DocStore::open_in_memory().unwrap();
        let id: DocId = "playlist".into();
        store
            .upsert(
                &id,
                &Doc {
                    data: "{}".to_owned(),
                    has_children: true,
                },
            )
            .unwrap();
        store
            .set_children(&id, &["a".to_owned(), "b".to_owned(), "c".to_owned()])
            .unwrap();
        assert_eq!(store.children(&id).unwrap(), ["a", "b", "c"]);
        store.set_children(&id, &["z".to_owned()]).unwrap();
        assert_eq!(store.children(&id).unwrap(), ["z"]);
        store.upsert(&id, &doc("{\"v\":2}")).unwrap();
        assert_eq!(store.get(&id).unwrap().unwrap().data, "{\"v\":2}");
        assert!(store.remove(&id).unwrap());
        assert!(store.children(&id).unwrap().is_empty());
        assert!(!store.remove(&id).unwrap());
    }

    #[test]
    fn meta_round_trip() {
        let store = DocStore::open_in_memory().unwrap();
        assert!(store.get_meta("update:x").unwrap().is_none());
        store.set_meta("update:x", "done").unwrap();
        store.set_meta("update:x", "done-again").unwrap();
        assert_eq!(
            store.get_meta("update:x").unwrap().as_deref(),
            Some("done-again")
        );
    }

    #[test]
    fn file_database_survives_reopen_and_rejects_newer_schema() {
        let dir =
            std::env::temp_dir().join(format!("opentubex-storage-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("docs.db");
        let _ = std::fs::remove_file(&path);
        {
            let store = DocStore::open(&path).unwrap();
            store.upsert(&"history".into(), &doc("[1]")).unwrap();
        }
        {
            let store = DocStore::open(&path).unwrap();
            assert_eq!(store.get(&"history".into()).unwrap().unwrap().data, "[1]");
            store
                .conn
                .execute_batch(&format!("PRAGMA user_version = {}", SCHEMA_VERSION + 1))
                .unwrap();
        }
        match DocStore::open(&path) {
            Err(StoreError::NewerSchema { found }) => assert_eq!(found, SCHEMA_VERSION + 1),
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("newer schema must be refused"),
        }
        let _ = std::fs::remove_file(&path);
    }
}
