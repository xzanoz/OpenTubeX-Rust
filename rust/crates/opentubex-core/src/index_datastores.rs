//! Port of the pure logic in `src/datastores/index.js`: the datastore
//! registry (which stores exist, their database names, and which are
//! legacy NeDB imports versus new stores), browser database paths,
//! profile datastore naming, legacy-change listener dispatch, and the
//! `waitForDatastores` selection and failure choice.
//!
//! Caller boundary: creating datastores (SQLite drivers, worker threads,
//! NeDB files), the Electron `userData` path, and `PROFILE_DATASTORES` /
//! `profileDatastorePrefix` (ported separately) stay with the caller.
//! The unit tests mirror `tests/unit/android-storage-startup.test.mjs`
//! where it covers this module, and the source branches otherwise.

/// How a datastore is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatastoreKind {
    /// `createDatastore`: a legacy NeDB file is imported on first use.
    Legacy,
    /// `createNewDatastore`: no legacy NeDB file to import.
    New,
}

/// One exported datastore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Datastore {
    /// The export name in the module.
    pub export_name: &'static str,
    /// The database name it is created with.
    pub database_name: &'static str,
    pub kind: DatastoreKind,
    /// Only created in the Electron main process; `null` elsewhere
    /// (web/Android use channel records in IndexedDB and load the old
    /// NeDB cache only when importing an existing installation).
    pub electron_main_only: bool,
}

/// Every datastore the module creates at load, in source order.
pub const DATASTORES: &[Datastore] = &[
    Datastore {
        export_name: "settings",
        database_name: "settings",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "profiles",
        database_name: "profiles",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "playlists",
        database_name: "playlists",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "history",
        database_name: "history",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "watchStats",
        database_name: "watch-stats",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "recommendations",
        database_name: "recommendations",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "searchHistory",
        database_name: "search-history",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "subscriptionCache",
        database_name: "subscription-cache",
        kind: DatastoreKind::Legacy,
        electron_main_only: true,
    },
    Datastore {
        export_name: "tabSession",
        database_name: "tab-session",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "liveReminders",
        database_name: "live-reminders",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    Datastore {
        export_name: "videoMetadataCache",
        database_name: "video-metadata-cache",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    // The items of followed RSS feeds and channels on other platforms.
    Datastore {
        export_name: "feedCache",
        database_name: "feed-cache",
        kind: DatastoreKind::Legacy,
        electron_main_only: false,
    },
    // Channel details and items saved from channel pages.
    Datastore {
        export_name: "channelIndex",
        database_name: "channel-index",
        kind: DatastoreKind::New,
        electron_main_only: false,
    },
    // Personal comment pins.
    Datastore {
        export_name: "commentPins",
        database_name: "comment-pins",
        kind: DatastoreKind::New,
        electron_main_only: false,
    },
    // The sync server snapshot.
    Datastore {
        export_name: "syncSnapshot",
        database_name: "sync-snapshot",
        kind: DatastoreKind::New,
        electron_main_only: false,
    },
    // The ratings of the YouTube account.
    Datastore {
        export_name: "accountRatings",
        database_name: "account-ratings",
        kind: DatastoreKind::New,
        electron_main_only: false,
    },
];

/// Whether a datastore exists on this platform: the subscription cache
/// is `null` outside the Electron main process.
pub fn datastore_exists(datastore: &Datastore, is_electron_main: bool) -> bool {
    !datastore.electron_main_only || is_electron_main
}

/// The browser `dbPath`: legacy NeDB files keep their own storage name.
pub fn browser_database_path(database_name: &str) -> String {
    format!("{database_name}.db")
}

/// A new Electron datastore's file name inside `userData`
/// (`join(userDataPath, name + '.sqlite')`; the caller joins with the
/// platform separator).
pub fn electron_new_datastore_file_name(database_name: &str) -> String {
    format!("{database_name}.sqlite")
}

/// Which SQLite worker script the Electron main process loads:
/// development builds set `__dirname` to the source directory and emit
/// to `dist`, packaged builds keep the worker beside the bundle. Disk
/// syncs run in that worker thread, so they never stall windows and
/// menus.
pub fn sqlite_worker_script(is_development: bool) -> &'static str {
    if is_development {
        "../../dist/sqliteNodeWorker.js"
    } else {
        "sqliteNodeWorker.js"
    }
}

/// The datastores `waitForDatastores` pre-inspects and waits for, by
/// database name, in order. The rest load lazily on first use.
pub const WAITED_DATASTORES: &[&str] = &[
    "settings",
    "profiles",
    "playlists",
    "history",
    "watch-stats",
    "recommendations",
    "search-history",
    "tab-session",
    "live-reminders",
    "video-metadata-cache",
];

/// `waitForDatastores`'s failure choice over `Promise.allSettled`
/// results: startup waits for every datastore, then throws the first
/// rejection in list order. `None` entries settled fulfilled; `Some`
/// carries the rejection reason the caller renders.
pub fn first_datastore_failure<T>(results: &[Option<T>]) -> Option<&T> {
    results.iter().find_map(|result| result.as_ref())
}

/// One separate profile's datastore names: `profileDatastores` creates
/// each entry of `PROFILE_DATASTORES` (key to kind, supplied by the
/// caller) as `{prefix}-{kind}` with that kind's options, on first use.
/// Returns `(key, database_name, kind)` in entry order.
pub fn profile_datastore_names(
    prefix: &str,
    profile_datastores: &[(&str, &str)],
) -> Vec<(String, String, String)> {
    profile_datastores
        .iter()
        .map(|(key, kind)| {
            (
                key.to_string(),
                format!("{prefix}-{kind}"),
                kind.to_string(),
            )
        })
        .collect()
}

/// A legacy-change notice as listeners receive it: called after an older
/// version's writes to a legacy datastore were applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyDatastoreChange {
    pub name: String,
    pub changed: u64,
    pub deleted: u64,
    pub backup: Option<String>,
}

/// The notice one datastore's `onLegacyChanges` forwards, with the
/// datastore's name merged in (`{ name, ...change }`).
pub fn legacy_change_notice(
    name: &str,
    changed: u64,
    deleted: u64,
    backup: Option<String>,
) -> LegacyDatastoreChange {
    LegacyDatastoreChange {
        name: name.to_string(),
        changed,
        deleted,
        backup,
    }
}

/// A legacy-import notice: called after an existing legacy datastore was
/// imported, once per datastore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyDatastoreImported {
    pub name: String,
    pub documents: u64,
}

pub fn legacy_import_notice(name: &str, documents: u64) -> LegacyDatastoreImported {
    LegacyDatastoreImported {
        name: name.to_string(),
        documents,
    }
}

/// A listener registry with the original's `Set` semantics: registering
/// the same listener twice keeps one entry, dispatch is in registration
/// order. Listeners are identified by the caller's token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListenerSet {
    listeners: Vec<u64>,
}

impl ListenerSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, listener: u64) {
        if !self.listeners.contains(&listener) {
            self.listeners.push(listener);
        }
    }

    /// The listeners to call, in order.
    pub fn dispatch_order(&self) -> &[u64] {
        &self.listeners
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_shape() {
        assert_eq!(DATASTORES.len(), 16);
        let subscription_cache = DATASTORES
            .iter()
            .find(|datastore| datastore.export_name == "subscriptionCache")
            .expect("subscription cache");
        assert!(subscription_cache.electron_main_only);
        assert!(!datastore_exists(subscription_cache, false));
        assert!(datastore_exists(subscription_cache, true));
        assert_eq!(
            DATASTORES
                .iter()
                .filter(|datastore| datastore.kind == DatastoreKind::New)
                .map(|datastore| datastore.database_name)
                .collect::<Vec<_>>(),
            [
                "channel-index",
                "comment-pins",
                "sync-snapshot",
                "account-ratings"
            ]
        );
        // Every waited datastore is a legacy store in the registry.
        for name in WAITED_DATASTORES {
            let datastore = DATASTORES
                .iter()
                .find(|datastore| datastore.database_name == *name)
                .expect("waited datastore exists");
            assert_eq!(datastore.kind, DatastoreKind::Legacy);
        }
    }

    #[test]
    fn paths_and_worker_script() {
        assert_eq!(browser_database_path("history"), "history.db");
        assert_eq!(
            browser_database_path("subscription-cache"),
            "subscription-cache.db"
        );
        assert_eq!(
            electron_new_datastore_file_name("channel-index"),
            "channel-index.sqlite"
        );
        assert_eq!(sqlite_worker_script(true), "../../dist/sqliteNodeWorker.js");
        assert_eq!(sqlite_worker_script(false), "sqliteNodeWorker.js");
    }

    #[test]
    fn wait_failure_is_the_first_rejection() {
        // Mirrors android-storage-startup: history fails, the rest
        // settle, and that failure is the one startup blocks on.
        let mut results: Vec<Option<&str>> = vec![None; WAITED_DATASTORES.len()];
        let history = WAITED_DATASTORES
            .iter()
            .position(|name| *name == "history")
            .expect("history is waited");
        results[history] = Some("Device storage full");
        assert_eq!(
            first_datastore_failure(&results),
            Some(&"Device storage full")
        );
        results[0] = Some("earlier failure");
        assert_eq!(first_datastore_failure(&results), Some(&"earlier failure"));
        let settled: Vec<Option<&str>> = vec![None; WAITED_DATASTORES.len()];
        assert_eq!(first_datastore_failure(&settled), None);
    }

    #[test]
    fn profile_datastore_naming() {
        let entries = [("history", "history"), ("watchStats", "watch-stats")];
        assert_eq!(
            profile_datastore_names("profile-6162", &entries),
            vec![
                (
                    "history".to_string(),
                    "profile-6162-history".to_string(),
                    "history".to_string()
                ),
                (
                    "watchStats".to_string(),
                    "profile-6162-watch-stats".to_string(),
                    "watch-stats".to_string()
                ),
            ]
        );
        assert!(profile_datastore_names("profile-6162", &[]).is_empty());
    }

    #[test]
    fn legacy_notices_and_listeners() {
        assert_eq!(
            legacy_change_notice("history", 2, 1, Some("/backups".to_string())),
            LegacyDatastoreChange {
                name: "history".to_string(),
                changed: 2,
                deleted: 1,
                backup: Some("/backups".to_string()),
            }
        );
        assert_eq!(
            legacy_import_notice("settings", 42),
            LegacyDatastoreImported {
                name: "settings".to_string(),
                documents: 42,
            }
        );
        let mut listeners = ListenerSet::new();
        listeners.add(1);
        listeners.add(2);
        listeners.add(1);
        assert_eq!(listeners.dispatch_order(), [1, 2]);
    }
}
