//! The application's datastore catalog and where each datastore lives,
//! ported from `src/datastores/index.js` (which datastores exist, which
//! have a legacy NeDB file, and which `waitForDatastores` waits for),
//! `src/datastores/datastoreOptions.js` (child field and indexes),
//! `src/datastores/profileDatastoreNames.js` (a separate profile's
//! datastores and their `profile-<hex>-` file prefix),
//! `desktopDatastorePaths` in `src/datastores/sqliteNode.js` (desktop
//! file paths, including a legacy file that is a symbolic link), the
//! file names in `src/main/storage.js`, and the method tables in
//! `src/datastores/opentubex/api.js` with the action resolution in
//! `src/datastores/opentubex/protocol.js` ([`DATASTORE_APIS`]). Running
//! a method, its validation, broadcasts and reply shaping stay with
//! the caller; this catalog only says which methods exist and which
//! action names each one.
//!
//! Opening a catalog datastore runs the source's desktop open
//! sequence (`_open` in `src/datastores/sqlite.js` over
//! `createNedbFileSource` in `src/datastores/sqliteNode.js`): a legacy
//! NeDB file is imported on first open, an older version's later
//! writes to it are applied (after a `VACUUM INTO` backup beside the
//! database, named `<file>.backup-<milliseconds>` as the source names
//! it) and the file is then retired and deleted, and the catalog's
//! indexes and one-time `updates` are created and run. The legacy
//! fingerprint is the source's JSON `[kind, size, mtimeMs]`, and
//! document hashes are SHA-256 of the serialized document, base64, as
//! the source computes them, so a database either app wrote opens in
//! the other. [`OpenedDatastore::remove_older_copies`] is the
//! source's `removeOlderCopiesAsync` over the same files.
//!
//! Caller boundaries, where this port stops short of the source:
//!
//! - A database this crate wrote before the open sequence existed
//!   holds documents but no `state = ready` marker. The source would
//!   wipe and import over it; here the legacy file's documents are
//!   merged in instead (added only where the id is absent, as
//!   applying an older version's changes does), so no written
//!   document is lost. The `onLegacyImported` / `onLegacyChanges`
//!   notices have no caller here and are not fired.
//! - Legacy removal runs during open instead of unawaited after it,
//!   and a failed apply or removal is reported on stderr and retried
//!   on the next open, as the source logs and retries.
//! - The data directory is the caller's: Electron's `userData` path on
//!   desktop. It must already exist; opening does not create it.
//! - This is the desktop set. On web/Android the source leaves
//!   `subscription-cache` uncreated (`desktop_only`) and reads its
//!   legacy cache separately; a caller there skips that entry.
//! - Opening is eager and uncached: every call opens new connections.
//!   The source creates each datastore once at import and caches a
//!   profile's set; keeping one set per profile is the caller's job,
//!   as is dropping a profile's files when the profile is deleted.
//! - Profile IDs arrive as `&str`, so the source's well-formedness
//!   check (no unpaired surrogates) cannot fail here.

use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::legacy::legacy_lines_without;
use crate::migrate::{key_of, LegacyChanges, LegacyFingerprint, MigrateError};
use crate::{DocStore, StoreError};

/// A one-time SQL update a datastore runs once, keyed in `meta` so it
/// is not repeated (the source's `updates` option).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreUpdate {
    pub key: &'static str,
    pub sql: &'static str,
}

/// One kind of datastore in the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreSpec {
    /// The logical name, also the file stem: `watch-stats` lives in
    /// `watch-stats.sqlite` (and `watch-stats.db` before migration).
    pub name: &'static str,
    /// The export name in `src/datastores/index.js`, e.g. `watchStats`.
    pub key: &'static str,
    /// Whether an older version's NeDB `<name>.db` file may exist to
    /// import. Datastores created with `createNewDatastore` have none.
    pub legacy: bool,
    /// Only created on desktop; elsewhere the source leaves it null.
    pub desktop_only: bool,
    /// Waited for at startup by the source's `waitForDatastores`.
    pub eager_load: bool,
    /// The document field stored as child rows, if any.
    pub child_field: Option<&'static str>,
    /// Document fields with a lookup index.
    pub indexes: &'static [&'static str],
    /// Child-row fields with a lookup index.
    pub child_indexes: &'static [&'static str],
    /// Multi-field document indexes, fields in order.
    pub composite_indexes: &'static [&'static [&'static str]],
    /// One-time updates, run once each under their `key`.
    pub updates: &'static [DatastoreUpdate],
}

const fn base(name: &'static str, key: &'static str, legacy: bool) -> DatastoreSpec {
    DatastoreSpec {
        name,
        key,
        legacy,
        desktop_only: false,
        eager_load: false,
        child_field: None,
        indexes: &[],
        child_indexes: &[],
        composite_indexes: &[],
        updates: &[],
    }
}

/// Every datastore the application opens, in the source's creation
/// order. A separate profile keeps its own copies of the kinds in
/// [`PROFILE_DATASTORE_NAMES`], under prefixed file names.
pub const DATASTORES: &[DatastoreSpec] = &[
    DatastoreSpec {
        eager_load: true,
        ..base("settings", "settings", true)
    },
    DatastoreSpec {
        eager_load: true,
        ..base("profiles", "profiles", true)
    },
    DatastoreSpec {
        eager_load: true,
        child_field: Some("videos"),
        child_indexes: &["videoId", "playlistItemId"],
        ..base("playlists", "playlists", true)
    },
    DatastoreSpec {
        eager_load: true,
        // `lastViewedPlaylistId` keeps deleting a playlist from parsing
        // the whole history; `timeWatched` indexes recent-watch lookups
        // and retention pruning.
        indexes: &["videoId", "lastViewedPlaylistId", "timeWatched"],
        updates: &[DatastoreUpdate {
            // Shortens descriptions saved before history kept only
            // their first 500 code points (`HISTORY_DESCRIPTION_MAX_LENGTH`
            // in `src/history.js`); substr and length count code points.
            // Checking the whole document's length first spares short
            // ones the parse.
            key: "historyDescriptions500",
            sql: "UPDATE docs SET data = json_set(data, '$.description', \
                  substr(json_extract(data, '$.description'), 1, 500)) \
                  WHERE length(data) > 500 \
                  AND json_type(data, '$.description') = 'text' \
                  AND length(json_extract(data, '$.description')) > 500",
        }],
        ..base("history", "history", true)
    },
    DatastoreSpec {
        eager_load: true,
        indexes: &["date"],
        ..base("watch-stats", "watchStats", true)
    },
    DatastoreSpec {
        eager_load: true,
        // Expired recommendation pruning scans by `updatedAt`.
        indexes: &["updatedAt"],
        ..base("recommendations", "recommendations", true)
    },
    DatastoreSpec {
        eager_load: true,
        // Each search looks up the saved one with the same query.
        indexes: &["query"],
        ..base("search-history", "searchHistory", true)
    },
    DatastoreSpec {
        desktop_only: true,
        ..base("subscription-cache", "subscriptionCache", true)
    },
    DatastoreSpec {
        eager_load: true,
        ..base("tab-session", "tabSession", true)
    },
    DatastoreSpec {
        eager_load: true,
        ..base("live-reminders", "liveReminders", true)
    },
    DatastoreSpec {
        eager_load: true,
        // `type` finds the removed videos of the subscriptions among
        // the revisions.
        indexes: &["videoId", "type"],
        ..base("video-metadata-cache", "videoMetadataCache", true)
    },
    // The items of followed RSS feeds and channels on other platforms.
    base("feed-cache", "feedCache", true),
    DatastoreSpec {
        // Channel pages read a channel's documents; counts and the
        // palette read by kind; the composite index accelerates
        // per-channel tab reads during subscription refreshes.
        indexes: &["channelId", "kind"],
        composite_indexes: &[&["channelId", "kind", "tab"]],
        ..base("channel-index", "channelIndex", false)
    },
    // Personal comment pins.
    base("comment-pins", "commentPins", false),
    // The sync server snapshot.
    base("sync-snapshot", "syncSnapshot", false),
    // The ratings of the YouTube account.
    base("account-ratings", "accountRatings", false),
];

/// The datastore kinds each separate profile keeps for itself, in the
/// source's order.
pub const PROFILE_DATASTORE_NAMES: &[&str] = &[
    "history",
    "watch-stats",
    "recommendations",
    "playlists",
    "search-history",
    "comment-pins",
];

/// The catalog entry for a logical name, if there is one.
pub fn spec(name: &str) -> Option<&'static DatastoreSpec> {
    DATASTORES.iter().find(|spec| spec.name == name)
}

/// The catalog entry for an export key (`watchStats`), if there is one.
pub fn spec_by_key(key: &str) -> Option<&'static DatastoreSpec> {
    DATASTORES.iter().find(|spec| spec.key == key)
}

/// One method OpenTubeX added to a datastore, from the tables in
/// `src/datastores/opentubex/api.js`. A request names it by `name`,
/// unless `action` is one of upstream's `DBActions` instead (the full
/// reads), as `defineDatastoreApi` keys them in `protocol.js`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreMethodSpec {
    pub name: &'static str,
    /// The numeric action, when it is not the method's name.
    pub action: Option<i64>,
    /// Left out of the window proxy; only the main process sends it.
    pub internal: bool,
}

const fn method(name: &'static str) -> DatastoreMethodSpec {
    DatastoreMethodSpec {
        name,
        action: None,
        internal: false,
    }
}

/// `DBActions.GENERAL.FIND` in `src/constants.js`: a full read keeps
/// upstream's action, so its name alone is not a valid action.
const FIND_ACTION: i64 = 1;

const fn find_method() -> DatastoreMethodSpec {
    DatastoreMethodSpec {
        name: "find",
        action: Some(FIND_ACTION),
        internal: false,
    }
}

/// The methods OpenTubeX added to one datastore. Datastores without an
/// entry here (`recommendations`, `tabSession`, and the rest) only have
/// upstream's generic methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreApiSpec {
    /// The export key, matching [`DatastoreSpec::key`].
    pub key: &'static str,
    /// The name `defineDatastoreApi` was given, used in error messages.
    pub name: &'static str,
    pub methods: &'static [DatastoreMethodSpec],
}

/// Every datastore API table, in `api.js` order.
pub static DATASTORE_APIS: &[DatastoreApiSpec] = &[
    DatastoreApiSpec {
        key: "settings",
        name: "settings",
        methods: &[
            method("mergeSeenVideos"),
            method("mergeSeenPosts"),
            method("mergeSeenRssItems"),
            method("findValue"),
            method("delete"),
        ],
    },
    DatastoreApiSpec {
        key: "history",
        name: "history",
        methods: &[
            method("updateSubscriptionState"),
            method("removeDuplicates"),
            method("mergeBackup"),
            method("importRecords"),
            method("applySyncChanges"),
            method("deleteOlderThan"),
        ],
    },
    DatastoreApiSpec {
        key: "watchStats",
        name: "watch stats",
        methods: &[
            method("find"),
            method("mergeBackup"),
            method("addWatchTime"),
            method("migrateHistory"),
            method("getHistoricalAdjustment"),
            method("adjustHistoricalWatchTime"),
            method("deleteAll"),
        ],
    },
    DatastoreApiSpec {
        key: "profiles",
        name: "profile",
        methods: &[
            method("updateDetails"),
            method("updateChannelSettings"),
            method("batchUpdateChannelSettings"),
            method("updateSubscriptionDetails"),
            method("saveFromSyncIfUnchanged"),
            method("updateSubscriptionsIfUnchanged"),
            method("updatePlaylistBookmarks"),
            method("mergeBackup"),
            method("mergeImported"),
        ],
    },
    DatastoreApiSpec {
        key: "playlists",
        name: "playlist",
        methods: &[
            method("upsertIfUnchanged"),
            method("updateSortOrder"),
            method("repairMetadata"),
            method("update"),
            method("reorderVideos"),
            method("mergeBackup"),
        ],
    },
    DatastoreApiSpec {
        key: "searchHistory",
        name: "search history",
        methods: &[
            method("mergeImported"),
            method("mergeSynced"),
            method("deleteOlderThan"),
        ],
    },
    DatastoreApiSpec {
        key: "commentPins",
        name: "comment pins",
        methods: &[
            method("find"),
            method("findOne"),
            method("upsert"),
            method("mergeImported"),
            method("removeProfile"),
            method("deleteAll"),
        ],
    },
    DatastoreApiSpec {
        key: "subscriptionCache",
        name: "subscriptionCache",
        methods: &[
            method("markEntriesAsSeen"),
            method("markEntriesAsSeenMany"),
            DatastoreMethodSpec {
                internal: true,
                ..method("updateFeeds")
            },
        ],
    },
    DatastoreApiSpec {
        key: "feedCache",
        name: "feed cache",
        methods: &[find_method(), method("write"), method("deleteAll")],
    },
    DatastoreApiSpec {
        key: "channelIndex",
        name: "channel index",
        methods: &[
            method("saveChannel"),
            method("saveTab"),
            method("savePlaylist"),
            method("setCrawled"),
            method("getChannel"),
            method("getChannels"),
            method("getPlaylistCounts"),
            method("findVideos"),
            method("getStats"),
            method("deleteAll"),
        ],
    },
    DatastoreApiSpec {
        key: "accountRatings",
        name: "account ratings",
        methods: &[
            find_method(),
            method("save"),
            method("delete"),
            method("deleteSignIn"),
        ],
    },
];

/// The API table for an export key, if that datastore has one.
pub fn datastore_api(key: &str) -> Option<&'static DatastoreApiSpec> {
    DATASTORE_APIS.iter().find(|api| api.key == key)
}

/// What a request carries as its action: a method name, or a numeric
/// `DBActions` code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatastoreAction<'a> {
    Name(&'a str),
    Code(i64),
}

impl DatastoreApiSpec {
    /// The method a request's action names, as `dispatchDatastoreAction`
    /// in `protocol.js` resolves it: an unknown action is refused before
    /// anything runs, with the source's `TypeError` message.
    pub fn resolve_action(
        &self,
        action: DatastoreAction<'_>,
    ) -> Result<&'static DatastoreMethodSpec, String> {
        self.methods
            .iter()
            .find(|method| match (method.action, action) {
                (Some(code), DatastoreAction::Code(action)) => code == action,
                (None, DatastoreAction::Name(action)) => method.name == action,
                _ => false,
            })
            .ok_or_else(|| format!("invalid {} db action", self.name))
    }

    /// A request's data is its arguments as an array, or nothing for no
    /// arguments; anything else is refused as in `protocol.js`.
    pub fn check_arguments(&self, data_is_array_or_absent: bool) -> Result<(), String> {
        if data_is_array_or_absent {
            Ok(())
        } else {
            Err(format!("invalid {} db arguments", self.name))
        }
    }
}

/// The files one datastore occupies in the data directory: the SQLite
/// file, its write-ahead log and shared-memory sidecars, and the
/// legacy NeDB file, which stays until the start after its import and
/// which an older version can create again.
pub fn datastore_file_names(name: &str) -> [String; 4] {
    [
        format!("{name}.sqlite"),
        format!("{name}.sqlite-wal"),
        format!("{name}.sqlite-shm"),
        format!("{name}.db"),
    ]
}

/// Where a datastore and its legacy NeDB file live on desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatastorePaths {
    /// The SQLite file to open.
    pub filename: PathBuf,
    /// The legacy NeDB file it replaces.
    pub legacy: PathBuf,
}

/// Desktop paths for `name` in `directory`. A legacy file that is a
/// symbolic link, for example to another drive, keeps the library at
/// its target: the SQLite file then sits beside the target, named
/// after it. A dangling link points to where its target was; that
/// location simply has nothing to import.
pub fn desktop_datastore_paths(directory: &Path, name: &str) -> DatastorePaths {
    let legacy = directory.join(format!("{name}.db"));
    if let Ok(metadata) = std::fs::symlink_metadata(&legacy) {
        if metadata.file_type().is_symlink() {
            let legacy = match std::fs::canonicalize(&legacy) {
                Ok(target) => target,
                Err(_) => match std::fs::read_link(&legacy) {
                    Ok(target) if target.is_absolute() => normalize(&target),
                    Ok(target) => normalize(&directory.join(target)),
                    Err(_) => legacy,
                },
            };
            let stem = legacy
                .file_name()
                .map(|file| file.to_string_lossy().into_owned())
                .unwrap_or_default();
            let stem = stem.strip_suffix(".db").unwrap_or(&stem);
            let filename = legacy
                .parent()
                .map(|parent| parent.join(format!("{stem}.sqlite")))
                .unwrap_or_else(|| PathBuf::from(format!("{stem}.sqlite")));
            return DatastorePaths { filename, legacy };
        }
    }
    DatastorePaths {
        filename: directory.join(format!("{name}.sqlite")),
        legacy,
    }
}

/// Lexical `.`/`..` resolution, like the source's `path.resolve` for a
/// dangling link target that cannot be canonicalized.
fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Whether a profile ID can name a separate profile's datastores and
/// sync collections. Their names hold the ID's UTF-8 bytes as hex,
/// which the sync server and file systems limit. The source also caps
/// the ID at 64 UTF-16 code units, but its 64-byte cap is always at
/// least as tight, so the byte count decides.
pub fn is_valid_separate_profile_id(profile_id: &str) -> bool {
    !profile_id.is_empty() && profile_id.len() <= 64
}

/// The file-name prefix of a separate profile's datastores:
/// `profile-<hex>`, the ID's UTF-8 bytes as hex. Profile IDs come
/// from other devices through sync, while the apps only accept
/// lowercase letters, digits and hyphens in database names; hex keeps
/// every ID distinct and every name valid.
pub fn profile_datastore_prefix(profile_id: &str) -> Result<String, DatastoresError> {
    if !is_valid_separate_profile_id(profile_id) {
        return Err(DatastoresError::InvalidProfileId);
    }
    let mut prefix = String::with_capacity("profile-".len() + profile_id.len() * 2);
    prefix.push_str("profile-");
    for byte in profile_id.bytes() {
        prefix.push_str(&format!("{byte:02x}"));
    }
    Ok(prefix)
}

/// The SQLite file of one of a separate profile's datastores:
/// `<directory>/profile-<hex>-<kind>.sqlite`. Profile datastores are
/// new files with no legacy NeDB file to import.
pub fn profile_datastore_path(
    directory: &Path,
    profile_id: &str,
    kind: &str,
) -> Result<PathBuf, DatastoresError> {
    if !PROFILE_DATASTORE_NAMES.contains(&kind) {
        return Err(DatastoresError::UnknownDatastore(kind.to_owned()));
    }
    let prefix = profile_datastore_prefix(profile_id)?;
    Ok(directory.join(format!("{prefix}-{kind}.sqlite")))
}

/// Errors opening a datastore from the catalog.
#[derive(Debug)]
pub enum DatastoresError {
    Store(StoreError),
    /// The legacy NeDB file could not be imported.
    Migrate(MigrateError),
    /// The legacy NeDB file could not be read.
    Io(std::io::Error),
    /// The name is not in the catalog (or not a profile datastore).
    UnknownDatastore(String),
    /// The profile ID cannot name a separate profile's datastores.
    InvalidProfileId,
    /// A backup beside the database could not be cleaned; the legacy
    /// file was still cleaned, and the cleanup retries next start.
    CleanBackups(String),
}

impl std::fmt::Display for DatastoresError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DatastoresError::Store(error) => write!(f, "{error}"),
            DatastoresError::Migrate(error) => write!(f, "{error}"),
            DatastoresError::Io(error) => write!(f, "{error}"),
            DatastoresError::UnknownDatastore(name) => write!(f, "unknown datastore: {name}"),
            DatastoresError::InvalidProfileId => write!(f, "Invalid profile ID"),
            DatastoresError::CleanBackups(error) => {
                write!(f, "Unable to clean every backup: {error}")
            }
        }
    }
}

impl std::error::Error for DatastoresError {}

impl From<StoreError> for DatastoresError {
    fn from(error: StoreError) -> Self {
        DatastoresError::Store(error)
    }
}

impl From<MigrateError> for DatastoresError {
    fn from(error: MigrateError) -> Self {
        DatastoresError::Migrate(error)
    }
}

impl From<std::io::Error> for DatastoresError {
    fn from(error: std::io::Error) -> Self {
        DatastoresError::Io(error)
    }
}

/// One opened datastore: its catalog entry, the file it opened, where
/// its legacy NeDB file would be (`None` for datastores that never
/// had one, including every profile datastore), and the store.
pub struct OpenedDatastore {
    pub spec: &'static DatastoreSpec,
    pub path: PathBuf,
    pub legacy_path: Option<PathBuf>,
    pub store: DocStore,
}

/// Opens one catalog datastore from the data directory, creating its
/// SQLite file if needed.
pub fn open_datastore(directory: &Path, name: &str) -> Result<OpenedDatastore, DatastoresError> {
    let spec = spec(name).ok_or_else(|| DatastoresError::UnknownDatastore(name.to_owned()))?;
    if spec.legacy {
        let paths = desktop_datastore_paths(directory, name);
        let mut store = DocStore::open(&paths.filename)?;
        prepare(
            spec,
            directory,
            &paths.filename,
            Some(&paths.legacy),
            &mut store,
        )?;
        Ok(OpenedDatastore {
            spec,
            path: paths.filename,
            legacy_path: Some(paths.legacy),
            store,
        })
    } else {
        let path = directory.join(format!("{name}.sqlite"));
        let mut store = DocStore::open(&path)?;
        prepare(spec, directory, &path, None, &mut store)?;
        Ok(OpenedDatastore {
            spec,
            path,
            legacy_path: None,
            store,
        })
    }
}

/// Opens the whole desktop catalog from the data directory, in
/// catalog order. Stops at the first failure; datastores already
/// opened are dropped (their files stay created).
pub fn open_datastores(directory: &Path) -> Result<Vec<OpenedDatastore>, DatastoresError> {
    DATASTORES
        .iter()
        .map(|spec| open_datastore(directory, spec.name))
        .collect()
}

/// Opens a separate profile's datastores from the data directory, in
/// [`PROFILE_DATASTORE_NAMES`] order, creating their prefixed SQLite
/// files if needed.
pub fn open_profile_datastores(
    directory: &Path,
    profile_id: &str,
) -> Result<Vec<OpenedDatastore>, DatastoresError> {
    // Validate before opening anything, so a bad ID creates no files.
    profile_datastore_prefix(profile_id)?;
    PROFILE_DATASTORE_NAMES
        .iter()
        .map(|kind| {
            let path = profile_datastore_path(directory, profile_id, kind)?;
            let spec = spec(kind).expect("profile kinds are in the catalog");
            let mut store = DocStore::open(&path)?;
            prepare(spec, directory, &path, None, &mut store)?;
            Ok(OpenedDatastore {
                spec,
                path,
                legacy_path: None,
                store,
            })
        })
        .collect()
}

impl OpenedDatastore {
    /// Removes documents from the copies kept for older versions and
    /// recovery: the legacy datastore an older version opens, until
    /// it is deleted, and the `<file>.backup-*` backups in
    /// `backup_directory` made before applying its changes. The
    /// source's `removeOlderCopiesAsync`, for secrets this database
    /// now keeps encrypted: an older version then starts without
    /// them, and this one does not apply their absence as a
    /// deletion. `condition` is an SQL expression on a document's
    /// serialized `data`, with `params` for its placeholders, so the
    /// legacy datastore and the backups follow the same rule.
    ///
    /// Skipped while neither the rule nor the legacy data changed
    /// since the last cleanup (`olderCopiesCleaned`). A backup that
    /// cannot be cleaned does not stop the legacy cleanup; the error
    /// is reported after it and the marker is left unset, so the
    /// next start retries.
    pub fn remove_older_copies(
        &mut self,
        backup_directory: &Path,
        condition: &str,
        params: &[&str],
    ) -> Result<(), DatastoresError> {
        let target = self.older_copies_key(condition, params);
        if self.store.get_meta("olderCopiesCleaned")?.as_deref() == Some(target.as_str()) {
            return Ok(());
        }
        let backup_failure = self
            .clean_backups(backup_directory, condition, params)
            .err();
        if let Some(legacy) = self.legacy_path.clone() {
            self.remove_legacy_copies(&legacy, condition, params)?;
            // A retired legacy datastore that could not be deleted
            // still holds them.
            let retired = appended(&legacy, ".retired");
            if retired.exists() {
                std::fs::remove_file(retired)?;
            }
        }
        if let Some(error) = backup_failure {
            return Err(error);
        }
        let cleaned = self.older_copies_key(condition, params);
        self.store.set_meta("olderCopiesCleaned", &cleaned)?;
        Ok(())
    }

    /// What `olderCopiesCleaned` holds once a cleanup with this rule
    /// covered the legacy data as it is now. A retired legacy
    /// datastore that is left makes it differ, as it may still hold
    /// what the cleanup removes.
    fn older_copies_key(&self, condition: &str, params: &[&str]) -> String {
        let fingerprint = self.legacy_path.as_deref().and_then(legacy_fingerprint);
        let mut key = serde_json::json!([condition, params, fingerprint]);
        if self
            .legacy_path
            .as_deref()
            .is_some_and(|legacy| appended(legacy, ".retired").exists())
        {
            key.as_array_mut().unwrap().push("retired".into());
        }
        key.to_string()
    }

    /// The driver's `cleanBackups`: the delete statements run in
    /// every backup, overwriting the deleted rows even if the
    /// rebuild fails; one that cannot be changed does not stop the
    /// others.
    fn clean_backups(
        &self,
        backup_directory: &Path,
        condition: &str,
        params: &[&str],
    ) -> Result<(), DatastoresError> {
        let file_name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let prefix = format!("{file_name}.backup-");
        let names: Vec<String> = match std::fs::read_dir(backup_directory) {
            Ok(entries) => entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(&prefix))
                .collect(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        let mut failure = None;
        for name in names {
            let cleaned = (|| -> Result<(), StoreError> {
                let conn = rusqlite::Connection::open(backup_directory.join(&name))?;
                conn.execute_batch("PRAGMA secure_delete = ON")?;
                conn.execute(
                    &format!(
                        "DELETE FROM children WHERE parent IN (SELECT id FROM docs WHERE {condition})"
                    ),
                    rusqlite::params_from_iter(params.iter()),
                )?;
                conn.execute(
                    &format!("DELETE FROM docs WHERE {condition}"),
                    rusqlite::params_from_iter(params.iter()),
                )?;
                let freelist: i64 =
                    conn.query_row("PRAGMA freelist_count", [], |row| row.get(0))?;
                if freelist > 0 {
                    conn.execute_batch("VACUUM")?;
                }
                Ok(())
            })();
            if let Err(error) = cleaned {
                failure.get_or_insert(error.to_string());
            }
        }
        match failure {
            Some(error) => Err(DatastoresError::CleanBackups(error)),
            None => Ok(()),
        }
    }

    /// The source's `_removeLegacyCopies`: every version of a
    /// matching document leaves the legacy datafile, replaced
    /// versions included, since they can still hold a secret.
    fn remove_legacy_copies(
        &mut self,
        legacy: &Path,
        condition: &str,
        params: &[&str],
    ) -> Result<(), DatastoresError> {
        let Some(source) = legacy_source(legacy) else {
            return Ok(());
        };
        let text = String::from_utf8_lossy(&std::fs::read(&source)?).into_owned();
        // Every record line, as the source's `records`: superseded
        // and deleted versions count, not only the live documents.
        let records: Vec<serde_json::Value> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|record| {
                record
                    .as_object()
                    .is_some_and(|doc| doc.contains_key("_id"))
            })
            .collect();
        let mut ids: Vec<serde_json::Value> = Vec::new();
        {
            let mut stmt = self
                .store
                .conn
                .prepare(&format!(
                    "SELECT json_extract(data, '$._id') FROM (SELECT value AS data FROM json_each(?)) WHERE {condition}"
                ))
                .map_err(StoreError::from)?;
            let bound: Vec<String> = std::iter::once(serde_json::to_string(&records).unwrap())
                .chain(params.iter().map(|param| (*param).to_owned()))
                .collect();
            let rows = stmt
                .query_map(rusqlite::params_from_iter(bound.iter()), |row| {
                    row.get::<_, rusqlite::types::Value>(0)
                })
                .map_err(StoreError::from)?;
            for row in rows {
                let id = match row.map_err(StoreError::from)? {
                    rusqlite::types::Value::Text(text) => serde_json::Value::String(text),
                    rusqlite::types::Value::Integer(number) => number.into(),
                    rusqlite::types::Value::Real(number) => serde_json::Number::from_f64(number)
                        .map_or(serde_json::Value::Null, Into::into),
                    _ => serde_json::Value::Null,
                };
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        if ids.is_empty() {
            return Ok(());
        }
        let fingerprint = legacy_fingerprint(legacy);
        let applied =
            fingerprint.as_deref() == self.store.get_meta("legacyFingerprint")?.as_deref();
        // First, so an interrupted rewrite cannot look like an older
        // version deleted them.
        for id in &ids {
            self.store.remove_legacy_base(&key_of(id)?)?;
        }
        let string_ids: Vec<String> = ids
            .iter()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect();
        let Some(lines) = legacy_lines_without(Some(&text), &string_ids) else {
            return Ok(());
        };
        // NeDB's crash-safe rewrite: the temporary file, then a
        // rename over the datafile.
        let temporary = appended(legacy, "~");
        let mut rewritten = lines.join("\n");
        if !rewritten.is_empty() {
            rewritten.push('\n');
        }
        std::fs::write(&temporary, rewritten)?;
        std::fs::rename(&temporary, legacy)?;
        // Changes an older version made before still get applied on
        // the next start.
        if applied {
            match legacy_fingerprint(legacy) {
                Some(value) => self.store.set_meta("legacyFingerprint", &value)?,
                None => self.store.remove_meta("legacyFingerprint")?,
            }
        }
        Ok(())
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// The legacy file to read: the datafile, or NeDB's temporary file
/// when only it survives (`createNedbFileSource`'s `source`).
fn legacy_source(legacy: &Path) -> Option<PathBuf> {
    let temporary = appended(legacy, "~");
    [legacy.to_path_buf(), temporary]
        .into_iter()
        .find(|path| path.exists())
}

fn appended(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The source's fingerprint: size and modification time show when an
/// older version has written to the legacy file since it was read.
fn legacy_fingerprint(legacy: &Path) -> Option<String> {
    let source = legacy_source(legacy)?;
    let metadata = std::fs::metadata(&source).ok()?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    let kind = if source == legacy { "db" } else { "db~" };
    Some(serde_json::json!([kind, metadata.len(), modified_ms]).to_string())
}

/// The legacy datafile's text, `None` when there is none. Invalid
/// UTF-8 becomes replacement characters, as the source's UTF-8
/// stream read does; the parser then skips those lines as corrupt.
fn read_legacy(legacy: &Path) -> Result<Option<String>, DatastoresError> {
    match legacy_source(legacy) {
        Some(source) => Ok(Some(
            String::from_utf8_lossy(&std::fs::read(source)?).into_owned(),
        )),
        None => Ok(None),
    }
}

/// SHA-256 of the serialized document, base64: the desktop hash.
fn legacy_hash(text: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digest = sha256(text.as_bytes());
    let mut encoded = String::with_capacity(44);
    for chunk in digest.chunks(3) {
        let bytes = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let value = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for shift in [18, 12, 6, 0] {
            encoded.push(ALPHABET[(value >> shift) as usize & 63] as char);
        }
    }
    encoded.truncate(43);
    encoded.push('=');
    encoded
}

/// SHA-256, as in `opentubex-core`'s `sha256_hex`; storage does not
/// depend on core, and the digest is only a change fingerprint here.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut digest = [0u8; 32];
    for (slot, word) in digest.chunks_exact_mut(4).zip(state) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Applies an older version's legacy writes, backing the database up
/// first. Returns the legacy index fields and whether documents
/// changed (which reruns the one-time updates, as the source does).
fn apply_legacy(
    spec: &DatastoreSpec,
    directory: &Path,
    path: &Path,
    legacy: &Path,
    store: &mut DocStore,
) -> Result<(Vec<String>, bool), DatastoresError> {
    let fingerprint = legacy_fingerprint(legacy);
    if fingerprint.as_deref() == store.get_meta("legacyFingerprint")?.as_deref() {
        return Ok((Vec::new(), false));
    }
    let text = read_legacy(legacy)?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let backup_target = directory.join(format!("{file_name}.backup-{}", now_ms()));
    let mut backup = || {
        rusqlite::Connection::open(path)
            .and_then(|conn| {
                conn.execute("VACUUM INTO ?1", [backup_target.to_string_lossy().as_ref()])
            })
            .is_ok()
    };
    match store.apply_legacy_changes(
        text.as_deref(),
        fingerprint.as_deref(),
        spec.child_field,
        &legacy_hash,
        &mut backup,
    )? {
        LegacyChanges::Applied {
            changed, indexes, ..
        } => Ok((indexes, changed > 0)),
        LegacyChanges::Aborted { changed, deleted } => {
            eprintln!(
                "Unable to back up the {} library before applying changes from an older version ({changed} changed, {deleted} deleted)",
                spec.name
            );
            Ok((Vec::new(), false))
        }
        LegacyChanges::Unchanged => Ok((Vec::new(), false)),
    }
}

/// Retires and deletes the legacy file once its changes are applied,
/// `_removeLegacy` with the retiring desktop source. A failure is
/// logged and retried on the next open, as in the source.
fn remove_legacy(spec: &DatastoreSpec, legacy: &Path, store: &mut DocStore) {
    let fingerprint = legacy_fingerprint(legacy);
    let due = store.legacy_removal_due(match fingerprint.as_deref() {
        Some(value) => LegacyFingerprint::Present(value),
        None => LegacyFingerprint::Missing,
    });
    let result = due.map_err(DatastoresError::from).and_then(|due| {
        if !due {
            return Ok(());
        }
        // The temporary file first, unless it is the one read: it
        // holds an older state. A rename is one step, so the
        // datafile is either complete or retired.
        if let Some(source) = legacy_source(legacy) {
            if source == legacy {
                let _ = std::fs::remove_file(appended(legacy, "~"));
            }
            std::fs::rename(&source, appended(legacy, ".retired"))?;
        }
        store.finish_legacy_removal()?;
        let _ = std::fs::remove_file(appended(legacy, ".retired"));
        Ok(())
    });
    if let Err(error) = result {
        eprintln!(
            "Unable to delete the {} library copy of older versions: {error}",
            spec.name
        );
    }
}

/// The source's `FIELD_NAME`: index fields the SQL can name directly.
fn is_field_name(field: &str) -> bool {
    let mut chars = field.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|char| char.is_ascii_alphanumeric() || char == '_')
}

/// Creates the catalog's (and the legacy file's) indexes and runs
/// the one-time updates that have not run, in one commit, as the
/// source's missing-index and update statements do. `force_updates`
/// reruns every update after an older version's writes were applied.
fn create_indexes_and_updates(
    spec: &DatastoreSpec,
    path: &Path,
    store: &DocStore,
    legacy_indexes: &[String],
    force_updates: bool,
) -> Result<(), DatastoresError> {
    let mut fields: Vec<&str> = spec.indexes.to_vec();
    for field in legacy_indexes {
        if field != "_id" && is_field_name(field) && !fields.contains(&field.as_str()) {
            fields.push(field);
        }
    }
    let mut statements = Vec::new();
    for field in fields {
        statements.push(format!(
            "CREATE INDEX IF NOT EXISTS \"docs_{field}\" ON docs (json_extract(data, '$.{field}'))"
        ));
        statements.push(format!(
            "CREATE INDEX IF NOT EXISTS \"docs_{field}_arrays\" ON docs (json_type(data, '$.{field}')) WHERE json_type(data, '$.{field}') = 'array'"
        ));
    }
    for field in spec.child_indexes {
        statements.push(format!(
            "CREATE INDEX IF NOT EXISTS \"docs_child_{field}\" ON children (parent, json_extract(data, '$.{field}'))"
        ));
    }
    for composite in spec.composite_indexes {
        let expressions = composite
            .iter()
            .map(|field| format!("json_extract(data, '$.{field}')"))
            .collect::<Vec<_>>()
            .join(", ");
        statements.push(format!(
            "CREATE INDEX IF NOT EXISTS \"docs_{}\" ON docs ({expressions})",
            composite.join("_")
        ));
    }
    for update in spec.updates {
        if force_updates || store.get_meta(&format!("update:{}", update.key))?.is_none() {
            statements.push(update.sql.to_owned());
            statements.push(format!(
                "INSERT INTO meta (key, value) VALUES ('update:{}', {}) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                update.key,
                now_ms()
            ));
        }
    }
    if statements.is_empty() {
        return Ok(());
    }
    // DocStore keeps its connection private; a second connection to
    // the same file runs the statements the source runs at open.
    let conn = rusqlite::Connection::open(path).map_err(StoreError::from)?;
    conn.execute_batch(&format!("BEGIN; {}; COMMIT;", statements.join("; ")))
        .map_err(StoreError::from)?;
    Ok(())
}

/// The desktop open sequence for one catalog datastore, `_open` in
/// the source. `legacy` is `None` for datastores that never had a
/// NeDB file, including every profile datastore.
fn prepare(
    spec: &DatastoreSpec,
    directory: &Path,
    path: &Path,
    legacy: Option<&Path>,
    store: &mut DocStore,
) -> Result<(), DatastoresError> {
    let mut legacy_indexes = Vec::new();
    let mut force_updates = false;
    match legacy {
        Some(legacy) if store.legacy_ready()? => {
            // A removal stopped after retiring the legacy datastore:
            // the base describes that one, not one an older version
            // created since.
            if appended(legacy, ".retired").exists() {
                store.finish_legacy_removal()?;
                let _ = std::fs::remove_file(appended(legacy, ".retired"));
            }
            // Applying an older version's changes is optional: an
            // unreadable legacy file must not lock the library, and
            // the unchanged fingerprint makes the next start retry.
            match apply_legacy(spec, directory, path, legacy, store) {
                Ok((indexes, changed)) => {
                    legacy_indexes = indexes;
                    force_updates = changed;
                }
                Err(error) => eprintln!(
                    "Unable to apply {} library changes from an older version: {error}",
                    spec.name
                ),
            }
            create_indexes_and_updates(spec, path, store, &legacy_indexes, force_updates)?;
            remove_legacy(spec, legacy, store);
        }
        Some(legacy) if store.count()? == 0 => {
            let text = read_legacy(legacy)?;
            let fingerprint = legacy_fingerprint(legacy);
            let imported = store.import_legacy(
                text.as_deref(),
                match fingerprint.as_deref() {
                    Some(value) => LegacyFingerprint::Present(value),
                    None => LegacyFingerprint::Missing,
                },
                spec.child_field,
                Some(&legacy_hash),
            )?;
            legacy_indexes = imported.indexes;
            create_indexes_and_updates(spec, path, store, &legacy_indexes, false)?;
            // The legacy file is removed on a later start, once the
            // import marker has been read back, as in the source.
        }
        Some(legacy) => {
            // Documents without the ready marker: written by this
            // crate before the open sequence existed. Merge the
            // legacy file's documents in instead of wiping, then
            // mark ready; removal waits for the next start.
            match apply_legacy(spec, directory, path, legacy, store) {
                Ok((indexes, changed)) => {
                    legacy_indexes = indexes;
                    force_updates = changed;
                }
                Err(error) => eprintln!(
                    "Unable to apply {} library changes from an older version: {error}",
                    spec.name
                ),
            }
            store.set_meta("state", "ready")?;
            create_indexes_and_updates(spec, path, store, &legacy_indexes, force_updates)?;
        }
        None => {
            if !store.legacy_ready()? {
                if store.count()? == 0 {
                    store.import_legacy(
                        None,
                        LegacyFingerprint::Missing,
                        spec.child_field,
                        None,
                    )?;
                } else {
                    store.set_meta("state", "ready")?;
                }
            }
            create_indexes_and_updates(spec, path, store, &[], false)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Doc;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-datastores-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn catalog_matches_the_source() {
        let names: Vec<&str> = DATASTORES.iter().map(|spec| spec.name).collect();
        assert_eq!(
            names,
            [
                "settings",
                "profiles",
                "playlists",
                "history",
                "watch-stats",
                "recommendations",
                "search-history",
                "subscription-cache",
                "tab-session",
                "live-reminders",
                "video-metadata-cache",
                "feed-cache",
                "channel-index",
                "comment-pins",
                "sync-snapshot",
                "account-ratings",
            ]
        );
        let legacy: Vec<&str> = DATASTORES
            .iter()
            .filter(|spec| spec.legacy)
            .map(|spec| spec.name)
            .collect();
        assert_eq!(legacy.len(), 12);
        assert!(!spec("channel-index").unwrap().legacy);
        assert!(spec("subscription-cache").unwrap().desktop_only);
        assert_eq!(DATASTORES.iter().filter(|spec| spec.eager_load).count(), 10);
        assert!(spec("nope").is_none());

        let playlists = spec("playlists").unwrap();
        assert_eq!(playlists.child_field, Some("videos"));
        assert_eq!(playlists.child_indexes, ["videoId", "playlistItemId"]);
        let history = spec("history").unwrap();
        assert_eq!(
            history.indexes,
            ["videoId", "lastViewedPlaylistId", "timeWatched"]
        );
        assert_eq!(history.updates.len(), 1);
        assert_eq!(history.updates[0].key, "historyDescriptions500");
        assert!(history.updates[0].sql.contains("substr("));
        let channel_index = spec("channel-index").unwrap();
        assert_eq!(channel_index.indexes, ["channelId", "kind"]);
        assert_eq!(
            channel_index.composite_indexes,
            [&["channelId", "kind", "tab"][..]]
        );
        // Datastores the options file does not mention have no options.
        let settings = spec("settings").unwrap();
        assert_eq!(settings.child_field, None);
        assert!(settings.indexes.is_empty() && settings.updates.is_empty());
    }

    #[test]
    fn api_tables_match_the_recorded_parity_cases() {
        // The keys and method names recorded in
        // tests/unit/datastore-api-parity.test.mjs, in api.js order.
        let recorded: &[(&str, &[&str])] = &[
            (
                "settings",
                &[
                    "mergeSeenVideos",
                    "mergeSeenPosts",
                    "mergeSeenRssItems",
                    "findValue",
                    "delete",
                ],
            ),
            (
                "history",
                &[
                    "updateSubscriptionState",
                    "removeDuplicates",
                    "mergeBackup",
                    "importRecords",
                    "applySyncChanges",
                    "deleteOlderThan",
                ],
            ),
            (
                "watchStats",
                &[
                    "find",
                    "mergeBackup",
                    "addWatchTime",
                    "migrateHistory",
                    "getHistoricalAdjustment",
                    "adjustHistoricalWatchTime",
                    "deleteAll",
                ],
            ),
            (
                "profiles",
                &[
                    "updateDetails",
                    "updateChannelSettings",
                    "batchUpdateChannelSettings",
                    "updateSubscriptionDetails",
                    "saveFromSyncIfUnchanged",
                    "updateSubscriptionsIfUnchanged",
                    "updatePlaylistBookmarks",
                    "mergeBackup",
                    "mergeImported",
                ],
            ),
            (
                "playlists",
                &[
                    "upsertIfUnchanged",
                    "updateSortOrder",
                    "repairMetadata",
                    "update",
                    "reorderVideos",
                    "mergeBackup",
                ],
            ),
            (
                "searchHistory",
                &["mergeImported", "mergeSynced", "deleteOlderThan"],
            ),
            (
                "commentPins",
                &[
                    "find",
                    "findOne",
                    "upsert",
                    "mergeImported",
                    "removeProfile",
                    "deleteAll",
                ],
            ),
            (
                "subscriptionCache",
                &["markEntriesAsSeen", "markEntriesAsSeenMany", "updateFeeds"],
            ),
            ("feedCache", &["find", "write", "deleteAll"]),
            (
                "channelIndex",
                &[
                    "saveChannel",
                    "saveTab",
                    "savePlaylist",
                    "setCrawled",
                    "getChannel",
                    "getChannels",
                    "getPlaylistCounts",
                    "findVideos",
                    "getStats",
                    "deleteAll",
                ],
            ),
            (
                "accountRatings",
                &["find", "save", "delete", "deleteSignIn"],
            ),
        ];
        assert_eq!(DATASTORE_APIS.len(), recorded.len());
        for (api, (key, methods)) in DATASTORE_APIS.iter().zip(recorded) {
            assert_eq!(api.key, *key);
            let names: Vec<&str> = api.methods.iter().map(|method| method.name).collect();
            assert_eq!(names, *methods, "{key} methods");
            // Every table belongs to a catalog datastore, found by key.
            assert_eq!(spec_by_key(key).unwrap().key, *key);
            assert!(std::ptr::eq(datastore_api(key).unwrap(), api));
        }
        // Datastores with only upstream's generic methods have no table.
        for key in [
            "recommendations",
            "tabSession",
            "liveReminders",
            "videoMetadataCache",
            "syncSnapshot",
        ] {
            assert!(datastore_api(key).is_none(), "{key}");
            assert!(spec_by_key(key).is_some(), "{key}");
        }
        assert!(spec_by_key("watch-stats").is_none());
        assert!(datastore_api("nope").is_none());

        // Only updateFeeds is internal, and only the two full reads
        // carry a numeric action.
        let internal: Vec<&str> = DATASTORE_APIS
            .iter()
            .flat_map(|api| api.methods)
            .filter(|method| method.internal)
            .map(|method| method.name)
            .collect();
        assert_eq!(internal, ["updateFeeds"]);
        let coded: Vec<(&str, i64)> = DATASTORE_APIS
            .iter()
            .flat_map(|api| api.methods.iter().map(move |method| (api.key, method)))
            .filter_map(|(key, method)| method.action.map(|code| (key, code)))
            .collect();
        assert_eq!(coded, [("feedCache", 1), ("accountRatings", 1)]);
    }

    #[test]
    fn actions_resolve_as_the_dispatcher_refuses_them() {
        let history = datastore_api("history").unwrap();
        assert_eq!(
            history
                .resolve_action(DatastoreAction::Name("deleteOlderThan"))
                .unwrap()
                .name,
            "deleteOlderThan"
        );
        // Unknown names and upstream's FIND code are both refused for
        // history, as in the parity test's typed-errors case.
        for action in [
            DatastoreAction::Name("constructor"),
            DatastoreAction::Code(1),
        ] {
            assert_eq!(
                history.resolve_action(action).unwrap_err(),
                "invalid history db action"
            );
        }
        assert!(history.check_arguments(true).is_ok());
        assert_eq!(
            history.check_arguments(false).unwrap_err(),
            "invalid history db arguments"
        );

        // A full read answers to FIND, not to its name; the error uses
        // the table's display name, not its key.
        let feed_cache = datastore_api("feedCache").unwrap();
        assert_eq!(
            feed_cache
                .resolve_action(DatastoreAction::Code(1))
                .unwrap()
                .name,
            "find"
        );
        assert_eq!(
            feed_cache
                .resolve_action(DatastoreAction::Name("find"))
                .unwrap_err(),
            "invalid feed cache db action"
        );
        let playlists = datastore_api("playlists").unwrap();
        assert_eq!(
            playlists.check_arguments(false).unwrap_err(),
            "invalid playlist db arguments"
        );
    }

    #[test]
    fn file_names_cover_sqlite_sidecars_and_legacy() {
        assert_eq!(
            datastore_file_names("history"),
            [
                "history.sqlite",
                "history.sqlite-wal",
                "history.sqlite-shm",
                "history.db"
            ]
        );
    }

    #[test]
    fn profile_prefix_is_hex_of_utf8_bytes() {
        assert_eq!(profile_datastore_prefix("abc").unwrap(), "profile-616263");
        // Multi-byte IDs hex-encode byte by byte.
        assert_eq!(profile_datastore_prefix("é").unwrap(), "profile-c3a9");
        assert!(is_valid_separate_profile_id(&"a".repeat(64)));
        assert!(!is_valid_separate_profile_id(""));
        assert!(!is_valid_separate_profile_id(&"a".repeat(65)));
        // 33 two-byte characters pass a character count but not bytes.
        assert!(!is_valid_separate_profile_id(&"é".repeat(33)));
        assert!(matches!(
            profile_datastore_prefix(""),
            Err(DatastoresError::InvalidProfileId)
        ));
    }

    #[test]
    fn profile_paths_are_prefixed_and_limited_to_profile_kinds() {
        let dir = Path::new("/data");
        assert_eq!(
            profile_datastore_path(dir, "abc", "history").unwrap(),
            dir.join("profile-616263-history.sqlite")
        );
        assert!(matches!(
            profile_datastore_path(dir, "abc", "settings"),
            Err(DatastoresError::UnknownDatastore(_))
        ));
    }

    #[test]
    fn open_one_set_and_profile_in_a_temp_directory() {
        let dir = temp_dir("open");

        let opened = open_datastore(&dir, "history").unwrap();
        assert_eq!(opened.path, dir.join("history.sqlite"));
        assert_eq!(opened.legacy_path, Some(dir.join("history.db")));
        opened
            .store
            .upsert(
                &"v1".into(),
                &Doc {
                    data: "{}".to_owned(),
                    has_children: false,
                },
            )
            .unwrap();
        drop(opened);

        let opened = open_datastore(&dir, "comment-pins").unwrap();
        assert_eq!(opened.path, dir.join("comment-pins.sqlite"));
        assert_eq!(opened.legacy_path, None);
        drop(opened);

        assert!(matches!(
            open_datastore(&dir, "nope"),
            Err(DatastoresError::UnknownDatastore(_))
        ));

        let all = open_datastores(&dir).unwrap();
        assert_eq!(all.len(), DATASTORES.len());
        for opened in &all {
            assert!(opened.path.is_file(), "{}", opened.path.display());
            assert_eq!(opened.legacy_path.is_some(), opened.spec.legacy);
        }
        // The document written before reopening the set is still there.
        let history = all.iter().find(|o| o.spec.name == "history").unwrap();
        assert_eq!(history.store.count().unwrap(), 1);
        drop(all);

        let profile = open_profile_datastores(&dir, "abc").unwrap();
        let names: Vec<&str> = profile.iter().map(|o| o.spec.name).collect();
        assert_eq!(names, PROFILE_DATASTORE_NAMES);
        for opened in &profile {
            let file = opened.path.file_name().unwrap().to_string_lossy();
            assert!(file.starts_with("profile-616263-"), "{file}");
            assert!(file.ends_with(".sqlite"), "{file}");
            assert_eq!(opened.legacy_path, None);
            assert!(opened.path.is_file());
        }
        drop(profile);

        assert!(matches!(
            open_profile_datastores(&dir, ""),
            Err(DatastoresError::InvalidProfileId)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn legacy_symlink_keeps_the_library_at_its_target() {
        let dir = temp_dir("symlink");
        let elsewhere = temp_dir("symlink-target");
        let target = elsewhere.join("moved-history.db");
        std::fs::write(&target, "").unwrap();
        std::os::unix::fs::symlink(&target, dir.join("history.db")).unwrap();

        let paths = desktop_datastore_paths(&dir, "history");
        assert_eq!(paths.legacy, std::fs::canonicalize(&target).unwrap());
        assert_eq!(
            paths.filename,
            paths.legacy.parent().unwrap().join("moved-history.sqlite")
        );

        // A dangling link resolves lexically to where its target was.
        std::os::unix::fs::symlink("../gone/settings.db", dir.join("settings.db")).unwrap();
        let paths = desktop_datastore_paths(&dir, "settings");
        assert_eq!(paths.legacy, normalize(&dir.join("../gone/settings.db")));
        assert_eq!(
            paths.filename,
            paths.legacy.parent().unwrap().join("settings.sqlite")
        );

        // A plain legacy file, or none, stays in the data directory.
        let paths = desktop_datastore_paths(&dir, "profiles");
        assert_eq!(paths.filename, dir.join("profiles.sqlite"));
        assert_eq!(paths.legacy, dir.join("profiles.db"));

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    fn index_names(path: &Path) -> Vec<String> {
        let conn = rusqlite::Connection::open(path).unwrap();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' ORDER BY name")
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<String>, _>>()
            .unwrap()
    }

    fn doc_json(store: &DocStore, id: &str) -> serde_json::Value {
        serde_json::from_str(&store.get(&id.into()).unwrap().unwrap().data).unwrap()
    }

    #[test]
    fn legacy_hash_is_sha256_base64() {
        // createHash('sha256').update('').digest('base64') in the source.
        assert_eq!(
            legacy_hash(""),
            "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU="
        );
    }

    #[test]
    fn first_open_imports_legacy_then_a_later_open_removes_it() {
        let dir = temp_dir("legacy-import");
        let description = "x".repeat(600);
        std::fs::write(
            dir.join("history.db"),
            format!(
                "{{\"_id\":\"v1\",\"videoId\":\"v1\",\"description\":\"{description}\"}}\n\
                 {{\"_id\":\"v2\",\"videoId\":\"v2\"}}\n\
                 {{\"$$indexCreated\":{{\"fieldName\":\"videoId\"}}}}\n"
            ),
        )
        .unwrap();

        let opened = open_datastore(&dir, "history").unwrap();
        assert_eq!(opened.store.count().unwrap(), 2);
        // The one-time update shortened the description at import.
        assert_eq!(
            doc_json(&opened.store, "v1")["description"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            500
        );
        assert_eq!(
            opened.store.get_meta("state").unwrap().as_deref(),
            Some("ready")
        );
        assert!(opened
            .store
            .get_meta("update:historyDescriptions500")
            .unwrap()
            .is_some());
        let indexes = index_names(&opened.path);
        for expected in [
            "docs_videoId",
            "docs_videoId_arrays",
            "docs_lastViewedPlaylistId",
            "docs_timeWatched",
        ] {
            assert!(indexes.iter().any(|name| name == expected), "{indexes:?}");
        }
        // Removal waits for a later start, as in the source.
        assert!(dir.join("history.db").exists());
        drop(opened);

        let opened = open_datastore(&dir, "history").unwrap();
        assert_eq!(opened.store.count().unwrap(), 2);
        assert!(!dir.join("history.db").exists());
        assert!(!dir.join("history.db.retired").exists());
        assert!(opened.store.get_meta("legacyRemoved").unwrap().is_some());
        drop(opened);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn older_version_writes_are_applied_with_a_backup() {
        let dir = temp_dir("legacy-changes");
        std::fs::write(
            dir.join("settings.db"),
            "{\"_id\":\"a\",\"value\":1}\n{\"_id\":\"b\",\"value\":2}\n",
        )
        .unwrap();
        drop(open_datastore(&dir, "settings").unwrap());

        // An older version edits a, deletes b, and adds c.
        std::fs::write(
            dir.join("settings.db"),
            "{\"_id\":\"a\",\"value\":10}\n{\"_id\":\"c\",\"value\":3}\n",
        )
        .unwrap();
        let opened = open_datastore(&dir, "settings").unwrap();
        assert_eq!(doc_json(&opened.store, "a")["value"], 10);
        assert!(opened.store.get(&"b".into()).unwrap().is_none());
        assert_eq!(doc_json(&opened.store, "c")["value"], 3);
        // The pre-apply backup sits in the data directory, and the
        // legacy file is gone now that its changes are applied.
        let backups: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("settings.sqlite.backup-"))
            .collect();
        assert_eq!(backups.len(), 1, "{backups:?}");
        assert!(!dir.join("settings.db").exists());
        drop(opened);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn documents_written_without_the_ready_marker_are_not_wiped() {
        let dir = temp_dir("legacy-merge");
        // Written by this crate before the open sequence existed:
        // documents, but no state marker.
        let store = DocStore::open(&dir.join("settings.sqlite")).unwrap();
        store
            .upsert(
                &"mine".into(),
                &Doc {
                    data: "{\"_id\":\"mine\",\"value\":1}".to_owned(),
                    has_children: false,
                },
            )
            .unwrap();
        drop(store);
        std::fs::write(
            dir.join("settings.db"),
            "{\"_id\":\"mine\",\"value\":99}\n{\"_id\":\"legacy\",\"value\":2}\n",
        )
        .unwrap();

        let opened = open_datastore(&dir, "settings").unwrap();
        // The written document wins; the legacy-only one is merged in.
        assert_eq!(doc_json(&opened.store, "mine")["value"], 1);
        assert_eq!(doc_json(&opened.store, "legacy")["value"], 2);
        assert_eq!(
            opened.store.get_meta("state").unwrap().as_deref(),
            Some("ready")
        );
        drop(opened);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_playlist_videos_become_child_rows_with_indexes() {
        let dir = temp_dir("legacy-playlists");
        std::fs::write(
            dir.join("playlists.db"),
            "{\"_id\":\"p1\",\"videos\":[{\"videoId\":\"x\",\"playlistItemId\":\"i1\"},{\"videoId\":\"y\",\"playlistItemId\":\"i2\"}]}\n",
        )
        .unwrap();

        let opened = open_datastore(&dir, "playlists").unwrap();
        assert_eq!(
            doc_json(&opened.store, "p1")["videos"],
            serde_json::json!([])
        );
        assert_eq!(opened.store.children(&"p1".into()).unwrap().len(), 2);
        let indexes = index_names(&opened.path);
        for expected in ["docs_child_videoId", "docs_child_playlistItemId"] {
            assert!(indexes.iter().any(|name| name == expected), "{indexes:?}");
        }
        drop(opened);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secrets_removed_from_older_copies_are_not_applied_as_deletions() {
        // The JS test of the same name in sqlite-datastore.test.mjs.
        const BY_IDS: &str = "json_extract(data, '$._id') IN (SELECT value FROM json_each(?))";
        let secrets = [r#"["proxyPassword","syncServerToken"]"#];
        let dir = temp_dir("older-copies");
        let legacy = dir.join("settings.db");
        std::fs::write(
            &legacy,
            "{\"_id\":\"proxyPassword\",\"value\":\"first-secret\"}\n\
             {\"_id\":\"theme\",\"value\":\"dark\"}\n\
             {\"_id\":\"proxyPassword\",\"value\":\"second-secret\"}\n\
             {\"_id\":\"syncServerToken\",\"value\":\"deleted-secret\"}\n\
             {\"$$deleted\":true,\"_id\":\"syncServerToken\"}\n",
        )
        .unwrap();

        // The session that imports the legacy file keeps it for
        // older versions; the cleanup strips every secret version.
        let mut opened = open_datastore(&dir, "settings").unwrap();
        opened.remove_older_copies(&dir, BY_IDS, &secrets).unwrap();
        let text = std::fs::read_to_string(&legacy).unwrap();
        assert!(!text.contains("secret"), "{text}");
        assert_eq!(text, "{\"_id\":\"theme\",\"value\":\"dark\"}\n");
        // The database itself keeps the imported secret document.
        assert_eq!(
            doc_json(&opened.store, "proxyPassword")["value"],
            "second-secret"
        );
        drop(opened);

        // An older version edits the theme; applying that must not
        // delete the secret document the cleanup took out.
        std::fs::write(&legacy, "{\"_id\":\"theme\",\"value\":\"older\"}\n").unwrap();
        let mut opened = open_datastore(&dir, "settings").unwrap();
        assert_eq!(doc_json(&opened.store, "theme")["value"], "older");
        assert_eq!(
            doc_json(&opened.store, "proxyPassword")["value"],
            "second-secret"
        );
        assert!(!legacy.exists(), "applied legacy file is removed");
        // The pre-apply backup holds the secret; a corrupt backup
        // beside it fails the cleanup without stopping the real one.
        let backup = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("settings.sqlite.backup-")
            })
            .unwrap();
        assert!(String::from_utf8_lossy(&std::fs::read(&backup).unwrap()).contains("secret"));
        let corrupt = dir.join("settings.sqlite.backup-0");
        std::fs::write(&corrupt, "not a database").unwrap();
        assert!(matches!(
            opened.remove_older_copies(&dir, BY_IDS, &secrets),
            Err(DatastoresError::CleanBackups(_))
        ));
        assert!(
            !String::from_utf8_lossy(&std::fs::read(&backup).unwrap()).contains("secret"),
            "the cleanable backup was cleaned despite the corrupt one"
        );
        // The marker still holds the first cleanup's key, which no
        // longer matches, so the next cleanup retries.
        let marker = opened.store.get_meta("olderCopiesCleaned").unwrap();
        assert!(marker.is_some());
        assert_ne!(
            marker.as_deref(),
            Some(opened.older_copies_key(BY_IDS, &secrets).as_str())
        );

        // Once every copy is clean the marker is set, and a later
        // cleanup with the same rule skips the work entirely.
        std::fs::remove_file(&corrupt).unwrap();
        opened.remove_older_copies(&dir, BY_IDS, &secrets).unwrap();
        assert!(opened
            .store
            .get_meta("olderCopiesCleaned")
            .unwrap()
            .is_some());
        std::fs::write(&corrupt, "not a database").unwrap();
        opened.remove_older_copies(&dir, BY_IDS, &secrets).unwrap();
        drop(opened);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
