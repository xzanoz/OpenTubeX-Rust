//! The setup and file rules of the desktop SQLite driver
//! (`src/datastores/sqliteNodeDriver.js`), Electron's built-in
//! SQLite run inside the worker.
//!
//! Caller boundary: opening the database, running statements,
//! and touching files stay with the caller. There is no
//! JavaScript unit test for this driver, so the tests below
//! follow its rules. Preserved quirks: persistent settings apply
//! only to a database this version is creating (`user_version`
//! 0), so a newer version's database stays untouched until its
//! schema is checked, and backup names carry a millisecond
//! timestamp with no extension.

/// Databases refreshes and channel pages rebuild, so their
/// writes need not wait for the disk: in write-ahead-log mode a
/// crash still keeps every committed transaction, and only power
/// loss can drop the last ones.
pub const REBUILDABLE_DATABASES: [&str; 2] = ["subscription-cache", "channel-index"];

/// How long a statement waits on a locked database.
pub const BUSY_TIMEOUT_MS: u32 = 5000;

/// Sidecar files removed with the database on `drop`.
pub const DROP_SUFFIXES: [&str; 4] = ["", "-wal", "-shm", "-journal"];

/// The file's base name without directories or a `.sqlite`
/// suffix, as `basename(filename, '.sqlite')` computes it: the
/// suffix comes off only when something precedes it.
pub fn database_name(filename: &str) -> &str {
    let base = filename.rsplit('/').next().unwrap_or(filename);
    match base.strip_suffix(".sqlite") {
        Some(stem) if !stem.is_empty() => stem,
        _ => base,
    }
}

/// The `synchronous` pragma for a database: `NORMAL` for the
/// rebuildable ones, `FULL` so every committed write survives
/// power loss for the rest.
pub fn synchronous_mode(filename: &str) -> &'static str {
    if REBUILDABLE_DATABASES.contains(&database_name(filename)) {
        "NORMAL"
    } else {
        "FULL"
    }
}

/// Whether opening applies the persistent settings (incremental
/// auto-vacuum, write-ahead log): only while creating, before
/// the first table exists.
pub fn apply_persistent_settings(user_version: i64) -> bool {
    user_version == 0
}

/// Whether a creating database switches to the write-ahead log:
/// every file database, never `:memory:`.
pub fn use_write_ahead_log(filename: &str) -> bool {
    filename != ":memory:"
}

/// The backup file name for a database at a millisecond
/// timestamp: `<file>.backup-<timestamp>`, extension kept.
pub fn backup_name(filename: &str, timestamp_ms: i64) -> String {
    let base = filename.rsplit('/').next().unwrap_or(filename);
    format!("{base}.backup-{timestamp_ms}")
}

/// The prefix `cleanBackups` matches in the backup directory.
pub fn backup_prefix(filename: &str) -> String {
    let base = filename.rsplit('/').next().unwrap_or(filename);
    format!("{base}.backup-")
}

/// Whether a directory entry is one of this database's backups.
pub fn is_backup_name(filename: &str, entry: &str) -> bool {
    entry.starts_with(&backup_prefix(filename))
}

/// A path escaped for the single-quoted `VACUUM INTO` literal:
/// each quote doubles.
pub fn escape_sql_literal(path: &str) -> String {
    path.replace('\'', "''")
}

/// Whether a cleaned backup is vacuumed to return the pages the
/// deleted rows freed: only when some are free. A rebuild that
/// failed before runs now.
pub fn vacuum_after_clean(freelist_count: i64) -> bool {
    freelist_count > 0
}

/// Whether a failed statement batch rolls back: only a
/// transaction still open.
pub fn rollback_after_failure(transaction: bool, in_transaction: bool) -> bool {
    transaction && in_transaction
}

/// Whether a missing backup directory is swallowed while
/// cleaning backups; any other error still throws.
pub fn swallow_backup_dir_error(code: Option<&str>) -> bool {
    code == Some("ENOENT")
}

/// Whether `inspect` reads the `meta` table: only when the
/// schema listing shows it.
pub fn has_meta_table(entries: &[(&str, &str)]) -> bool {
    entries
        .iter()
        .any(|&(kind, name)| kind == "table" && name == "meta")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebuildable_databases_sync_less() {
        assert_eq!(
            synchronous_mode("/data/subscription-cache.sqlite"),
            "NORMAL"
        );
        assert_eq!(synchronous_mode("channel-index.sqlite"), "NORMAL");
        assert_eq!(synchronous_mode("/data/history.sqlite"), "FULL");
        assert_eq!(synchronous_mode(":memory:"), "FULL");
    }

    #[test]
    fn database_name_strips_directory_and_suffix() {
        assert_eq!(database_name("/data/history.sqlite"), "history");
        assert_eq!(database_name("history"), "history");
        // A bare suffix keeps its name, as basename does.
        assert_eq!(database_name(".sqlite"), ".sqlite");
    }

    #[test]
    fn persistent_settings_only_while_creating() {
        assert!(apply_persistent_settings(0));
        assert!(!apply_persistent_settings(3));
        assert!(use_write_ahead_log("/data/history.sqlite"));
        assert!(!use_write_ahead_log(":memory:"));
    }

    #[test]
    fn backup_names_carry_the_timestamp() {
        assert_eq!(
            backup_name("/data/history.sqlite", 1_700_000_000_000),
            "history.sqlite.backup-1700000000000"
        );
        assert!(is_backup_name(
            "/data/history.sqlite",
            "history.sqlite.backup-1700000000000"
        ));
        assert!(!is_backup_name(
            "/data/history.sqlite",
            "profiles.sqlite.backup-1700000000000"
        ));
        assert!(!is_backup_name("/data/history.sqlite", "history.sqlite"));
    }

    #[test]
    fn vacuum_paths_escape_quotes() {
        assert_eq!(
            escape_sql_literal("/data/o'brien.sqlite"),
            "/data/o''brien.sqlite"
        );
        assert_eq!(
            escape_sql_literal("/data/plain.sqlite"),
            "/data/plain.sqlite"
        );
    }

    #[test]
    fn cleaning_vacuums_only_with_free_pages() {
        assert!(vacuum_after_clean(4));
        assert!(!vacuum_after_clean(0));
    }

    #[test]
    fn rollback_needs_an_open_transaction() {
        assert!(rollback_after_failure(true, true));
        assert!(!rollback_after_failure(true, false));
        assert!(!rollback_after_failure(false, true));
    }

    #[test]
    fn only_a_missing_backup_directory_is_swallowed() {
        assert!(swallow_backup_dir_error(Some("ENOENT")));
        assert!(!swallow_backup_dir_error(Some("EACCES")));
        assert!(!swallow_backup_dir_error(None));
    }

    #[test]
    fn meta_is_read_only_when_present() {
        assert!(has_meta_table(&[("table", "meta"), ("index", "docs_a")]));
        assert!(!has_meta_table(&[("index", "docs_a")]));
        assert!(!has_meta_table(&[("index", "meta")]));
        assert!(!has_meta_table(&[]));
    }
}
