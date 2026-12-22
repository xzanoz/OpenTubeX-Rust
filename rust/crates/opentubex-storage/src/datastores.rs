//! The application's datastore catalog and where each datastore lives,
//! ported from `src/datastores/index.js` (which datastores exist, which
//! have a legacy NeDB file, and which `waitForDatastores` waits for),
//! `src/datastores/datastoreOptions.js` (child field and indexes),
//! `src/datastores/profileDatastoreNames.js` (a separate profile's
//! datastores and their `profile-<hex>-` file prefix),
//! `desktopDatastorePaths` in `src/datastores/sqliteNode.js` (desktop
//! file paths, including a legacy file that is a symbolic link), and
//! the file names in `src/main/storage.js`.
//!
//! Caller boundaries, where this port stops short of the source:
//!
//! - [`DocStore::open`] applies only the base schema. The catalog's
//!   `child_field`, indexes, and one-time `updates` are data for the
//!   caller to apply; nothing here creates those indexes or runs the
//!   history description update, and no legacy `.db` file is imported,
//!   retired, or deleted. [`OpenedDatastore::legacy_path`] only says
//!   where that file would be, for the caller's migration.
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
    /// The name is not in the catalog (or not a profile datastore).
    UnknownDatastore(String),
    /// The profile ID cannot name a separate profile's datastores.
    InvalidProfileId,
}

impl std::fmt::Display for DatastoresError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DatastoresError::Store(error) => write!(f, "{error}"),
            DatastoresError::UnknownDatastore(name) => write!(f, "unknown datastore: {name}"),
            DatastoresError::InvalidProfileId => write!(f, "Invalid profile ID"),
        }
    }
}

impl std::error::Error for DatastoresError {}

impl From<StoreError> for DatastoresError {
    fn from(error: StoreError) -> Self {
        DatastoresError::Store(error)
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
        let store = DocStore::open(&paths.filename)?;
        Ok(OpenedDatastore {
            spec,
            path: paths.filename,
            legacy_path: Some(paths.legacy),
            store,
        })
    } else {
        let path = directory.join(format!("{name}.sqlite"));
        let store = DocStore::open(&path)?;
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
            let store = DocStore::open(&path)?;
            Ok(OpenedDatastore {
                spec: spec(kind).expect("profile kinds are in the catalog"),
                path,
                legacy_path: None,
                store,
            })
        })
        .collect()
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
}
