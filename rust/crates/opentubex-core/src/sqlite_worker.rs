//! The opening, capacity, and message rules of the web SQLite worker
//! (`src/datastores/sqliteWorker.js`), which runs the library databases
//! in OPFS for the web build.
//!
//! Caller boundary: Web Locks, OPFS, the sqlite-wasm module, preparing
//! and stepping statements, and `postMessage` stay with the caller.
//! There is no JavaScript unit test for this worker itself (the pool
//! behaviour is covered by `tests/unit/sqlite-worker-pool.test.mjs`),
//! so the tests below follow its rules. Preserved quirks: a failed
//! pool start is forgotten so the next call retries, but a storage
//! refusal keeps its `storage-unavailable` code while other pool
//! failures are reported as another tab holding the library, and
//! persistent settings apply only to a brand-new database
//! (`user_version` 0) while the journal mode applies up to the schema
//! version, so a newer database is left untouched until refused.

/// Web Lock held for the worker's lifetime; the pool opens every file
/// exclusively, so only one tab can use it.
pub const LIBRARY_LOCK_NAME: &str = "opentubex-library";
/// How long acquiring the lock may wait: a reload waits briefly for the
/// previous worker, a new tab for the handover.
pub const LOCK_TIMEOUT_MS: u64 = 10_000;
/// OPFS SAH pool name and its directory.
pub const POOL_NAME: &str = "opentubex-library";
pub const POOL_DIRECTORY: &str = "/opentubex-library";
/// Files the pool starts with room for.
pub const POOL_INITIAL_CAPACITY: u32 = 32;
/// A failed pool start must not delete the databases already in it.
pub const PRESERVE_ON_INIT_FAILURE: bool = true;
/// Each database needs a file for itself and one for its journal.
pub const FILES_PER_DATABASE: u32 = 2;

/// Browsers provide neither locks nor OPFS on plain http:// addresses.
pub fn secure_context_error(is_secure_context: bool) -> Option<&'static str> {
    (!is_secure_context).then_some(
        "Unable to open the library. OpenTubeX can only store it when opened over HTTPS or on localhost.",
    )
}

/// A pool failure, told apart by whether it already carries a code:
/// Firefox refusing the site's storage keeps `storage-unavailable`,
/// anything else is another tab holding the pool's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolError {
    pub message: String,
    pub code: Option<&'static str>,
}

pub fn storage_unavailable_error(name: &str, message: &str) -> PoolError {
    PoolError {
        message: format!("Unable to open the browser's storage for this site. ({name}: {message})"),
        code: Some("storage-unavailable"),
    }
}

pub fn pool_open_error(message: &str, code: Option<&'static str>) -> PoolError {
    match code {
        // Already coded (storage refusal): rethrown as it is.
        Some(code) => PoolError {
            message: message.to_string(),
            code: Some(code),
        },
        None => PoolError {
            message: format!(
                "Unable to open the library. If OpenTubeX is open in another tab, close it and try again. ({message})"
            ),
            code: None,
        },
    }
}

/// One opening per library, so concurrent first calls share a
/// connection; a failed opening is forgotten for the next call.
pub fn should_start_opening(already_opening_or_open: bool) -> bool {
    !already_opening_or_open
}

/// The file a database lives in inside the pool.
pub fn database_file_name(name: &str) -> String {
    format!("/{name}.sqlite")
}

/// Its journal file, created only when the database first writes.
pub fn journal_file_name(name: &str) -> String {
    format!("/{name}.sqlite-journal")
}

/// Files `drop` unlinks, database first, then its journal.
pub fn drop_file_names(name: &str) -> [String; 2] {
    [database_file_name(name), journal_file_name(name)]
}

/// How many already-opened databases still owe the pool a journal
/// file: every opened name but this one whose journal is absent.
pub fn pending_journals(opened: &[&str], pool_files: &[&str], opening: &str) -> u32 {
    opened
        .iter()
        .filter(|name| **name != opening && !pool_files.contains(&journal_file_name(name).as_str()))
        .count() as u32
}

/// Room the pool must reserve before opening: its current files, the
/// journals other databases will create on first write, and this
/// database's own two files. The pool never grows on its own, and
/// opening a file in a full pool fails.
pub fn reserve_minimum_capacity(file_count: u32, pending_journals: u32) -> u32 {
    file_count + pending_journals + FILES_PER_DATABASE
}

/// The `PRAGMA` statements run on a freshly opened database, in order.
/// Settings that change the file apply only to a database this version
/// created; the truncate journal (this VFS has no shared memory for a
/// write-ahead log) applies up to the schema version; full sync is
/// restored last, after the new-database writes skipped their sync.
pub fn open_pragmas(user_version: i64, schema_version: i64) -> Vec<&'static str> {
    let mut pragmas = Vec::new();
    if user_version == 0 {
        pragmas.push("PRAGMA synchronous = OFF");
        pragmas.push("PRAGMA auto_vacuum = INCREMENTAL");
    }
    if user_version <= schema_version {
        pragmas.push("PRAGMA journal_mode = TRUNCATE");
    }
    pragmas.push("PRAGMA synchronous = FULL");
    pragmas
}

/// Statements wrapping an `execute`: a transaction begins immediately,
/// commits on success, and rolls back on failure (a failed rollback is
/// swallowed by the caller). Without a transaction, none of them run.
pub fn transaction_statements(transaction: bool, succeeded: bool) -> Vec<&'static str> {
    if !transaction {
        return Vec::new();
    }
    if succeeded {
        vec!["BEGIN IMMEDIATE", "COMMIT"]
    } else {
        vec!["BEGIN IMMEDIATE", "ROLLBACK"]
    }
}

/// A prepared statement binds only when parameters were given, and is
/// always reset (clearing bindings) afterwards, even on failure.
pub fn should_bind(parameter_count: usize) -> bool {
    parameter_count > 0
}

/// The reply posted back for a message: the result, or the error's
/// message (falling back to its string form) and code when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerReply<T> {
    Result(T),
    Error {
        message: String,
        code: Option<&'static str>,
    },
}

pub fn error_reply<T>(
    message: Option<&str>,
    string_form: &str,
    code: Option<&'static str>,
) -> WorkerReply<T> {
    WorkerReply::Error {
        message: message.unwrap_or(string_form).to_string(),
        code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insecure_context_is_refused_with_the_https_message() {
        assert!(secure_context_error(true).is_none());
        assert!(secure_context_error(false)
            .unwrap()
            .contains("HTTPS or on localhost"));
    }

    #[test]
    fn storage_refusal_keeps_its_code_other_failures_blame_another_tab() {
        let storage = storage_unavailable_error("NotFoundError", "gone");
        assert_eq!(storage.code, Some("storage-unavailable"));
        assert!(storage.message.contains("(NotFoundError: gone)"));
        let kept = pool_open_error(&storage.message, storage.code);
        assert_eq!(kept, storage);
        let other = pool_open_error("locked", None);
        assert_eq!(other.code, None);
        assert!(other.message.contains("another tab"));
        assert!(other.message.ends_with("(locked)"));
    }

    #[test]
    fn capacity_covers_current_files_pending_journals_and_this_database() {
        // Two databases opened together: the second opening still owes
        // room for the first one's journal.
        let opened = ["a", "b"];
        let files = ["/a.sqlite", "/b.sqlite"];
        assert_eq!(pending_journals(&opened, &files, "b"), 1);
        assert_eq!(reserve_minimum_capacity(2, 1), 5);
        let with_journal = ["/a.sqlite", "/a.sqlite-journal", "/b.sqlite"];
        assert_eq!(pending_journals(&opened, &with_journal, "b"), 0);
        // The opening database itself is never counted.
        assert_eq!(pending_journals(&["b"], &[], "b"), 0);
    }

    #[test]
    fn pragmas_depend_on_the_database_version() {
        assert_eq!(
            open_pragmas(0, 1),
            [
                "PRAGMA synchronous = OFF",
                "PRAGMA auto_vacuum = INCREMENTAL",
                "PRAGMA journal_mode = TRUNCATE",
                "PRAGMA synchronous = FULL",
            ]
        );
        assert_eq!(
            open_pragmas(1, 1),
            [
                "PRAGMA journal_mode = TRUNCATE",
                "PRAGMA synchronous = FULL"
            ]
        );
        // A newer version's database stays untouched but for full sync.
        assert_eq!(open_pragmas(2, 1), ["PRAGMA synchronous = FULL"]);
    }

    #[test]
    fn transaction_wrapping_and_file_names() {
        assert_eq!(
            transaction_statements(true, true),
            ["BEGIN IMMEDIATE", "COMMIT"]
        );
        assert_eq!(
            transaction_statements(true, false),
            ["BEGIN IMMEDIATE", "ROLLBACK"]
        );
        assert!(transaction_statements(false, false).is_empty());
        assert_eq!(
            drop_file_names("history"),
            ["/history.sqlite", "/history.sqlite-journal"]
        );
        assert!(should_start_opening(false));
        assert!(!should_start_opening(true));
        assert!(should_bind(1));
        assert!(!should_bind(0));
    }

    #[test]
    fn error_reply_falls_back_to_the_string_form() {
        let reply: WorkerReply<()> = error_reply(None, "boom", None);
        assert_eq!(
            reply,
            WorkerReply::Error {
                message: "boom".to_string(),
                code: None
            }
        );
        let reply: WorkerReply<()> =
            error_reply(Some("coded"), "ignored", Some("storage-unavailable"));
        assert_eq!(
            reply,
            WorkerReply::Error {
                message: "coded".to_string(),
                code: Some("storage-unavailable"),
            }
        );
    }
}
