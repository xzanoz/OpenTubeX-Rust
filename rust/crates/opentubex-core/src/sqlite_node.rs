//! The worker-lane, legacy-file, and path rules of the desktop SQLite
//! entry point (`src/datastores/sqliteNode.js`).
//!
//! Caller boundary: worker threads, NeDB parsing, hashing, and every
//! filesystem operation stay with the caller. There is no JavaScript
//! unit test for this module itself (datastore behaviour is covered by
//! `tests/unit/sqlite-datastore.test.mjs`), so the tests below follow
//! its rules. Preserved quirks: a failed worker only fails its own
//! requests even when its exit arrives after a replacement started,
//! the legacy temporary file is removed before the main file (it holds
//! an older state an interrupted removal would leave to be read), and
//! a symlinked legacy file keeps the library at its target, dangling
//! link included.

/// Heavy background caches get their own worker thread so subscription
/// refreshes, channel indexing, and sync snapshots never stall
/// interactive reads and writes.
pub const BACKGROUND_CACHE_DATABASES: [&str; 5] = [
    "subscription-cache",
    "channel-index",
    "video-metadata-cache",
    "sync-snapshot",
    "feed-cache",
];

/// Which worker thread a database runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Interactive,
    Background,
}

/// `kind` names the datastore, which a linked or separate profile's
/// file name may not; it defaults to the file's base name.
pub fn lane_for(kind: &str) -> Lane {
    if BACKGROUND_CACHE_DATABASES.contains(&kind) {
        Lane::Background
    } else {
        Lane::Interactive
    }
}

/// Node's `basename(filename, '.sqlite')`: the last path segment with
/// a trailing `.sqlite` removed when present.
pub fn default_kind(filename: &str) -> &str {
    let base = filename.rsplit('/').next().unwrap_or(filename);
    base.strip_suffix(".sqlite").unwrap_or(base)
}

/// Driver methods forwarded to the worker; only `execute` carries the
/// transaction flag (defaulting to false), the rest just their target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverMethod {
    Inspect,
    Execute { transaction: bool },
    Backup,
    CleanBackups,
    Drop,
    Close,
}

pub fn method_name(method: DriverMethod) -> &'static str {
    match method {
        DriverMethod::Inspect => "inspect",
        DriverMethod::Execute { .. } => "execute",
        DriverMethod::Backup => "backup",
        DriverMethod::CleanBackups => "cleanBackups",
        DriverMethod::Drop => "drop",
        DriverMethod::Close => "close",
    }
}

/// A worker reply: `error === undefined` resolves, anything else
/// rejects with the error's message and code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerReply<T> {
    Result(T),
    Error {
        message: String,
        code: Option<String>,
    },
}

pub fn worker_reply<T>(result: T, error: Option<(&str, Option<&str>)>) -> WorkerReply<T> {
    match error {
        None => WorkerReply::Result(result),
        Some((message, code)) => WorkerReply::Error {
            message: message.to_string(),
            code: code.map(str::to_string),
        },
    }
}

/// A failing worker is forgotten only while it is still the lane's
/// worker; its own pending requests fail either way.
pub fn forget_failed_worker(is_current: bool) -> bool {
    is_current
}

pub fn worker_exit_error(code: i64) -> String {
    format!("Library worker exited with code {code}")
}

/// Which legacy NeDB file is read: the main file, else its temporary
/// file (NeDB recovers the temporary only when the main is missing),
/// else nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacySource {
    Main,
    Temporary,
    Missing,
}

pub fn legacy_source(main_exists: bool, temporary_exists: bool) -> LegacySource {
    if main_exists {
        LegacySource::Main
    } else if temporary_exists {
        LegacySource::Temporary
    } else {
        LegacySource::Missing
    }
}

pub fn temporary_path(filename: &str) -> String {
    format!("{filename}~")
}

pub fn retired_path(filename: &str) -> String {
    format!("{filename}.retired")
}

/// The fingerprint showing when an older version has written since:
/// which file, its size, and its modification time, JSON-encoded as
/// `["db",size,mtimeMs]` (or `"db~"` for the temporary file).
pub fn fingerprint(source: LegacySource, size: u64, mtime_ms: f64) -> Option<String> {
    let tag = match source {
        LegacySource::Main => "db",
        LegacySource::Temporary => "db~",
        LegacySource::Missing => return None,
    };
    let mtime = if mtime_ms.fract() == 0.0 {
        format!("{}", mtime_ms as i64)
    } else {
        format!("{mtime_ms}")
    };
    Some(format!("[\"{tag}\",{size},{mtime}]"))
}

/// A legacy line counts as a record only when it parses to a non-null
/// object carrying `_id`; anything else is skipped.
pub fn is_record(parsed_is_object: bool, has_id: bool) -> bool {
    parsed_is_object && has_id
}

/// Removing documents rewrites the main file; with no source file, or
/// nothing to remove, it reports false and writes nothing.
pub fn should_rewrite_legacy(has_source: bool, has_lines: bool) -> bool {
    has_source && has_lines
}

/// Files removed, in order: the temporary file first, then the main.
pub fn remove_order(filename: &str) -> [String; 2] {
    [temporary_path(filename), filename.to_string()]
}

/// Retiring: the temporary file is removed first unless it is the one
/// read, then the read file is renamed to `.retired` in one step, so
/// the datafile is either complete or retired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetirePlan {
    pub remove_temporary_first: bool,
    pub rename_source_to_retired: bool,
}

pub fn retire_plan(source: LegacySource) -> RetirePlan {
    RetirePlan {
        remove_temporary_first: source == LegacySource::Main,
        rename_source_to_retired: source != LegacySource::Missing,
    }
}

/// Where a datastore and its legacy file live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatastorePaths {
    pub legacy: String,
    pub filename: String,
}

fn join(directory: &str, name: &str) -> String {
    format!("{}/{name}", directory.trim_end_matches('/'))
}

fn dirname(path: &str) -> &str {
    path.rsplit_once('/')
        .map_or(".", |(dir, _)| if dir.is_empty() { "/" } else { dir })
}

/// A legacy file that is a symbolic link, for example to another
/// drive, keeps the library at its target: an existing link resolves
/// to its real path, a dangling one to where its target was (which
/// simply has nothing to import). The SQLite file sits beside the
/// resolved legacy file, named after it.
pub fn desktop_datastore_paths(
    directory: &str,
    name: &str,
    symlink_target: Option<&str>,
    link_target_exists: bool,
    real_path: Option<&str>,
) -> DatastorePaths {
    let legacy = join(directory, &format!("{name}.db"));
    match symlink_target {
        None => DatastorePaths {
            filename: join(directory, &format!("{name}.sqlite")),
            legacy,
        },
        Some(target) => {
            let resolved = if link_target_exists {
                real_path.unwrap_or(target).to_string()
            } else if target.starts_with('/') {
                target.to_string()
            } else {
                join(dirname(&legacy), target)
            };
            let base = resolved.rsplit('/').next().unwrap_or(&resolved);
            let stem = base.strip_suffix(".db").unwrap_or(base);
            DatastorePaths {
                filename: join(dirname(&resolved), &format!("{stem}.sqlite")),
                legacy: resolved,
            }
        }
    }
}

/// A desktop datastore has a legacy source only when a legacy file
/// name was given.
pub fn has_legacy_source(legacy_filename: Option<&str>) -> bool {
    legacy_filename.is_some_and(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_caches_run_on_the_background_lane() {
        assert_eq!(lane_for("subscription-cache"), Lane::Background);
        assert_eq!(lane_for("feed-cache"), Lane::Background);
        assert_eq!(lane_for("history"), Lane::Interactive);
        assert_eq!(default_kind("/profiles/a/history.sqlite"), "history");
        assert_eq!(default_kind("history.db"), "history.db");
        assert_eq!(
            lane_for(default_kind("/x/sync-snapshot.sqlite")),
            Lane::Background
        );
    }

    #[test]
    fn worker_replies_and_failures() {
        assert_eq!(worker_reply(3, None), WorkerReply::Result(3));
        assert_eq!(
            worker_reply((), Some(("gone", Some("ENOENT")))),
            WorkerReply::Error {
                message: "gone".to_string(),
                code: Some("ENOENT".to_string()),
            }
        );
        assert!(forget_failed_worker(true));
        assert!(!forget_failed_worker(false));
        assert_eq!(worker_exit_error(1), "Library worker exited with code 1");
        assert_eq!(
            method_name(DriverMethod::Execute { transaction: true }),
            "execute"
        );
        assert_eq!(method_name(DriverMethod::CleanBackups), "cleanBackups");
    }

    #[test]
    fn legacy_source_prefers_main_then_temporary() {
        assert_eq!(legacy_source(true, true), LegacySource::Main);
        assert_eq!(legacy_source(false, true), LegacySource::Temporary);
        assert_eq!(legacy_source(false, false), LegacySource::Missing);
        assert_eq!(
            fingerprint(LegacySource::Main, 12, 34.0).as_deref(),
            Some("[\"db\",12,34]")
        );
        assert_eq!(
            fingerprint(LegacySource::Temporary, 12, 34.5).as_deref(),
            Some("[\"db~\",12,34.5]")
        );
        assert_eq!(fingerprint(LegacySource::Missing, 0, 0.0), None);
        assert!(is_record(true, true));
        assert!(!is_record(true, false));
        assert!(!should_rewrite_legacy(false, true));
    }

    #[test]
    fn removal_and_retirement_orders() {
        assert_eq!(
            remove_order("/a/history.db"),
            ["/a/history.db~", "/a/history.db"]
        );
        assert_eq!(
            retire_plan(LegacySource::Main),
            RetirePlan {
                remove_temporary_first: true,
                rename_source_to_retired: true
            }
        );
        assert_eq!(
            retire_plan(LegacySource::Temporary),
            RetirePlan {
                remove_temporary_first: false,
                rename_source_to_retired: true
            }
        );
        assert_eq!(
            retire_plan(LegacySource::Missing),
            RetirePlan {
                remove_temporary_first: false,
                rename_source_to_retired: false
            }
        );
        assert_eq!(retired_path("/a/history.db"), "/a/history.db.retired");
    }

    #[test]
    fn plain_paths_sit_in_the_profile_directory() {
        let paths = desktop_datastore_paths("/profiles/a", "history", None, false, None);
        assert_eq!(paths.legacy, "/profiles/a/history.db");
        assert_eq!(paths.filename, "/profiles/a/history.sqlite");
    }

    #[test]
    fn symlinked_legacy_keeps_the_library_at_its_target() {
        let paths = desktop_datastore_paths(
            "/profiles/a",
            "history",
            Some("/drive/history.db"),
            true,
            Some("/drive/real/history.db"),
        );
        assert_eq!(paths.legacy, "/drive/real/history.db");
        assert_eq!(paths.filename, "/drive/real/history.sqlite");
        // A dangling relative link resolves beside the link itself.
        let paths = desktop_datastore_paths(
            "/profiles/a",
            "history",
            Some("../shared/history.db"),
            false,
            None,
        );
        assert_eq!(paths.legacy, "/profiles/a/../shared/history.db");
        assert_eq!(paths.filename, "/profiles/a/../shared/history.sqlite");
        assert!(has_legacy_source(Some("/a/history.db")));
        assert!(!has_legacy_source(None));
        assert!(!has_legacy_source(Some("")));
    }
}
