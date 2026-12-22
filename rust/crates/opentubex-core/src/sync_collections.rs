//! Sync server collections, ported from
//! `src/renderer/helpers/sync-collections.js`.
//!
//! Caller boundary: the caller reads its settings store and passes a
//! lookup that reports each setting's truthiness, and it merges the
//! collections this module selects. Activity entries reach this module
//! as the fields the naming reads. No JavaScript unit test covers this
//! table directly, so the tests below are derived from the branches of
//! the source.

/// Where a sync runs, for the collections that only some platforms
/// sync.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncPlatform {
    /// The Android or iOS app.
    pub native: bool,
    /// The renderer that syncs while the Android app is closed.
    pub background_renderer: bool,
}

/// Whether the sync options and the platform sync a collection, as the
/// `settingGate` functions decide it from the settings they read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingGate {
    /// One setting decides.
    Setting(&'static str),
    /// Every listed setting must hold.
    All(&'static [&'static str]),
    /// Any listed setting suffices.
    Any(&'static [&'static str]),
    /// Only the native app syncs it, when the setting holds.
    Native(&'static str),
    /// Only the native app's own renderer syncs it, when the setting
    /// holds.
    NativeForeground(&'static str),
}

impl SettingGate {
    pub fn allows(&self, setting: &dyn Fn(&str) -> bool, platform: SyncPlatform) -> bool {
        match self {
            SettingGate::Setting(name) => setting(name),
            SettingGate::All(names) => names.iter().all(|name| setting(name)),
            SettingGate::Any(names) => names.iter().any(|name| setting(name)),
            SettingGate::Native(name) => platform.native && setting(name),
            SettingGate::NativeForeground(name) => {
                platform.native && !platform.background_renderer && setting(name)
            }
        }
    }
}

/// How the sync activity names a collection's items: which nested
/// object carries the `id` and title fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncActivityNaming {
    /// The entry itself: `entry.id`, `entry.name`.
    Entry,
    /// `entry.playlist.id`, `entry.playlist.title`.
    Playlist,
    /// `entry.group.id`, `entry.group.title`.
    Group,
}

/// The naming fields of one activity entry, as the caller reads them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncActivityEntry<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub playlist_id: Option<&'a str>,
    pub playlist_title: Option<&'a str>,
    pub group_id: Option<&'a str>,
    pub group_title: Option<&'a str>,
}

impl SyncActivityNaming {
    pub fn id_and_title<'a>(
        &self,
        entry: &SyncActivityEntry<'a>,
    ) -> (Option<&'a str>, Option<&'a str>) {
        match self {
            SyncActivityNaming::Entry => (entry.id, entry.name),
            SyncActivityNaming::Playlist => (entry.playlist_id, entry.playlist_title),
            SyncActivityNaming::Group => (entry.group_id, entry.group_title),
        }
    }
}

/// One collection of the sync server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncCollection {
    /// The name a sync merges it under, which is also its name on the
    /// server unless it is `scoped`.
    pub name: &'static str,
    pub setting_gate: SettingGate,
    /// A separate profile keeps its own, which the server stores as
    /// `<name>.<scope key>`. A separate profile's data only syncs with
    /// encryption.
    pub scoped: bool,
    /// Syncs only with enhanced privacy.
    pub encrypted_only: bool,
    /// Merges right after the history, once the server's capabilities
    /// show that it keeps the collection.
    pub after_history: bool,
    /// The stage the progress shows while it merges.
    pub progress_stage: Option<&'static str>,
    /// Its name in the data of the legacy sync, which migrates into
    /// it.
    pub legacy_name: Option<&'static str>,
    /// The collection part of the keys of its deletion lists.
    pub deletion_lists: &'static [&'static str],
    /// Its items, and the lists nested in them, have the IDs a legacy
    /// sync server assigned. Devices that synced through it can know
    /// them by other IDs, which the baselines' `remoteId` maps.
    pub server_ids: bool,
    /// How the sync activity names its items.
    pub activity: Option<SyncActivityNaming>,
}

const fn collection(name: &'static str, setting_gate: SettingGate) -> SyncCollection {
    SyncCollection {
        name,
        setting_gate,
        scoped: false,
        encrypted_only: false,
        after_history: false,
        progress_stage: None,
        legacy_name: None,
        deletion_lists: &[],
        server_ids: false,
        activity: None,
    }
}

/// The collections of the sync server, in the order a sync merges
/// them. Each sync merges them with its own functions.
pub const SYNC_COLLECTIONS: &[SyncCollection] = &[
    SyncCollection {
        scoped: true,
        legacy_name: Some("subscriptions"),
        deletion_lists: &["subscriptions"],
        activity: Some(SyncActivityNaming::Entry),
        ..collection(
            "subscriptions",
            SettingGate::Setting("syncServerSyncSubscriptions"),
        )
    },
    SyncCollection {
        scoped: true,
        legacy_name: Some("playlists"),
        deletion_lists: &["playlists", "playlistVideos"],
        server_ids: true,
        activity: Some(SyncActivityNaming::Playlist),
        ..collection("playlists", SettingGate::Setting("syncServerSyncPlaylists"))
    },
    SyncCollection {
        scoped: true,
        legacy_name: Some("playlistBookmarks"),
        deletion_lists: &["playlistBookmarks"],
        activity: Some(SyncActivityNaming::Playlist),
        ..collection(
            "playlistBookmarks",
            SettingGate::Setting("syncServerSyncPlaylists"),
        )
    },
    SyncCollection {
        scoped: true,
        legacy_name: Some("history"),
        deletion_lists: &["history"],
        ..collection("history", SettingGate::Setting("syncServerSyncHistory"))
    },
    // Seen marks sync with the history.
    SyncCollection {
        encrypted_only: true,
        after_history: true,
        progress_stage: Some("history"),
        ..collection(
            "seenRssItems",
            SettingGate::Setting("syncServerSyncHistory"),
        )
    },
    SyncCollection {
        scoped: true,
        encrypted_only: true,
        after_history: true,
        progress_stage: Some("history"),
        ..collection("seenPosts", SettingGate::Setting("syncServerSyncHistory"))
    },
    SyncCollection {
        scoped: true,
        encrypted_only: true,
        after_history: true,
        progress_stage: Some("history"),
        ..collection("seenVideos", SettingGate::Setting("syncServerSyncHistory"))
    },
    SyncCollection {
        scoped: true,
        encrypted_only: true,
        ..collection(
            "watchStats",
            SettingGate::Setting("syncServerSyncWatchStats"),
        )
    },
    SyncCollection {
        scoped: true,
        encrypted_only: true,
        // Searches stay on a device that does not remember them.
        ..collection(
            "searchHistory",
            SettingGate::All(&["syncServerSyncSearchHistory", "rememberSearchHistory"]),
        )
    },
    SyncCollection {
        encrypted_only: true,
        // The notification plugin that schedules them belongs to the
        // app's renderer.
        ..collection(
            "liveReminders",
            SettingGate::NativeForeground("syncServerSyncLiveReminders"),
        )
    },
    SyncCollection {
        encrypted_only: true,
        ..collection(
            "notificationDismissals",
            SettingGate::Native("syncServerSyncNotifications"),
        )
    },
    SyncCollection {
        scoped: true,
        encrypted_only: true,
        ..collection(
            "commentPins",
            SettingGate::Setting("syncServerSyncCommentPins"),
        )
    },
    SyncCollection {
        // Older versions named the profiles subscription groups.
        legacy_name: Some("subscriptionGroups"),
        deletion_lists: &["profiles", "profileChannels"],
        server_ids: true,
        activity: Some(SyncActivityNaming::Group),
        ..collection("profiles", SettingGate::Setting("syncServerSyncProfiles"))
    },
    SyncCollection {
        encrypted_only: true,
        progress_stage: Some("profiles"),
        deletion_lists: &["separateProfiles"],
        ..collection(
            "separateProfiles",
            SettingGate::Setting("syncServerSyncProfiles"),
        )
    },
    SyncCollection {
        encrypted_only: true,
        ..collection("sessionsV2", SettingGate::Native("syncServerSyncSessions"))
    },
    SyncCollection {
        encrypted_only: true,
        // It also holds the settings of channels and playlists, which
        // sync with them.
        ..collection(
            "settings",
            SettingGate::Any(&[
                "syncServerSyncSettings",
                "syncServerSyncSubscriptions",
                "syncServerSyncPlaylists",
            ]),
        )
    },
];

pub fn sync_collection(name: &str) -> Option<&'static SyncCollection> {
    SYNC_COLLECTIONS
        .iter()
        .find(|collection| collection.name == name)
}

/// The collections a sync starts with, in their order. The ones that
/// merge after the history join once the server's capabilities are
/// known.
pub fn enabled_sync_collections(
    setting: &dyn Fn(&str) -> bool,
    encrypted: bool,
    data_scope: Option<&str>,
    platform: SyncPlatform,
) -> Vec<&'static str> {
    // Separate profiles only sync with encryption.
    let syncs_scope = data_scope.is_none() || encrypted;
    SYNC_COLLECTIONS
        .iter()
        .filter(|collection| {
            !collection.after_history
                && (!collection.encrypted_only || encrypted)
                && (!collection.scoped || syncs_scope)
                && collection.setting_gate.allows(setting, platform)
        })
        .map(|collection| collection.name)
        .collect()
}

/// Collections a separate profile keeps for itself.
pub fn scoped_sync_collections() -> Vec<&'static str> {
    SYNC_COLLECTIONS
        .iter()
        .filter(|collection| collection.scoped)
        .map(|collection| collection.name)
        .collect()
}

/// The collections of the legacy sync, which migrate to the encrypted
/// ones.
pub fn legacy_sync_collections() -> Vec<&'static str> {
    SYNC_COLLECTIONS
        .iter()
        .filter(|collection| collection.legacy_name.is_some())
        .map(|collection| collection.name)
        .collect()
}

/// The collections of the single document that the original encrypted
/// format held. Legacy speeds migrate into the settings.
pub fn legacy_document_collections() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = SYNC_COLLECTIONS
        .iter()
        .filter_map(|collection| collection.legacy_name)
        .collect();
    names.push("playbackSpeeds");
    names
}

/// The collection whose items a deletion list holds. Nested lists,
/// such as the videos of a playlist, belong to their parent's
/// collection.
pub fn sync_collection_of_deletion_list(list: &str) -> Option<&'static SyncCollection> {
    SYNC_COLLECTIONS
        .iter()
        .find(|collection| collection.deletion_lists.contains(&list))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_on(_: &str) -> bool {
        true
    }

    fn all_off(_: &str) -> bool {
        false
    }

    #[test]
    fn collections_merge_in_table_order() {
        let names: Vec<&str> = SYNC_COLLECTIONS.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            vec![
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "seenRssItems",
                "seenPosts",
                "seenVideos",
                "watchStats",
                "searchHistory",
                "liveReminders",
                "notificationDismissals",
                "commentPins",
                "profiles",
                "separateProfiles",
                "sessionsV2",
                "settings",
            ]
        );
        assert_eq!(sync_collection("history").unwrap().name, "history");
        assert!(sync_collection("nope").is_none());
    }

    #[test]
    fn everything_enabled_on_native_encrypted() {
        let enabled = enabled_sync_collections(
            &all_on,
            true,
            None,
            SyncPlatform {
                native: true,
                background_renderer: false,
            },
        );
        // The after-history collections join later, not at the start.
        assert_eq!(
            enabled,
            vec![
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "watchStats",
                "searchHistory",
                "liveReminders",
                "notificationDismissals",
                "commentPins",
                "profiles",
                "separateProfiles",
                "sessionsV2",
                "settings",
            ]
        );
    }

    #[test]
    fn unencrypted_syncs_skip_encrypted_only() {
        let enabled = enabled_sync_collections(
            &all_on,
            false,
            None,
            SyncPlatform {
                native: true,
                background_renderer: false,
            },
        );
        assert_eq!(
            enabled,
            vec![
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "profiles"
            ]
        );
    }

    #[test]
    fn separate_profiles_need_encryption_for_scoped() {
        let desktop = SyncPlatform::default();
        let enabled = enabled_sync_collections(&all_on, false, Some("profile-1"), desktop);
        assert_eq!(enabled, vec!["profiles"]);
        let enabled = enabled_sync_collections(&all_on, true, Some("profile-1"), desktop);
        assert!(enabled.contains(&"subscriptions"));
        assert!(enabled.contains(&"commentPins"));
    }

    #[test]
    fn platform_gates() {
        let desktop = SyncPlatform::default();
        let enabled = enabled_sync_collections(&all_on, true, None, desktop);
        assert!(!enabled.contains(&"liveReminders"));
        assert!(!enabled.contains(&"notificationDismissals"));
        assert!(!enabled.contains(&"sessionsV2"));
        // The background renderer schedules no live reminders, but the
        // other native collections still sync there.
        let background = SyncPlatform {
            native: true,
            background_renderer: true,
        };
        let enabled = enabled_sync_collections(&all_on, true, None, background);
        assert!(!enabled.contains(&"liveReminders"));
        assert!(enabled.contains(&"notificationDismissals"));
        assert!(enabled.contains(&"sessionsV2"));
    }

    #[test]
    fn setting_gates() {
        let native = SyncPlatform {
            native: true,
            background_renderer: false,
        };
        assert!(enabled_sync_collections(&all_off, true, None, native).is_empty());
        // Playlists bring their bookmarks and the settings along.
        let only_playlists = |name: &str| name == "syncServerSyncPlaylists";
        assert_eq!(
            enabled_sync_collections(&only_playlists, true, None, native),
            vec!["playlists", "playlistBookmarks", "settings"]
        );
        // Search history also needs remembering searches.
        let search_without_remember = |name: &str| name == "syncServerSyncSearchHistory";
        assert!(
            !enabled_sync_collections(&search_without_remember, true, None, native)
                .contains(&"searchHistory")
        );
        let search_with_remember = |name: &str| {
            matches!(
                name,
                "syncServerSyncSearchHistory" | "rememberSearchHistory"
            )
        };
        assert!(
            enabled_sync_collections(&search_with_remember, true, None, native)
                .contains(&"searchHistory")
        );
        // Subscriptions alone also bring the settings.
        let only_subscriptions = |name: &str| name == "syncServerSyncSubscriptions";
        assert_eq!(
            enabled_sync_collections(&only_subscriptions, true, None, native),
            vec!["subscriptions", "settings"]
        );
    }

    #[test]
    fn derived_collection_lists() {
        assert_eq!(
            scoped_sync_collections(),
            vec![
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "seenPosts",
                "seenVideos",
                "watchStats",
                "searchHistory",
                "commentPins",
            ]
        );
        assert_eq!(
            legacy_sync_collections(),
            vec![
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "profiles",
            ]
        );
        assert_eq!(
            legacy_document_collections(),
            vec![
                "subscriptions",
                "playlists",
                "playlistBookmarks",
                "history",
                "subscriptionGroups",
                "playbackSpeeds",
            ]
        );
    }

    #[test]
    fn deletion_lists_belong_to_their_collection() {
        for (list, owner) in [
            ("subscriptions", "subscriptions"),
            ("playlistVideos", "playlists"),
            ("playlistBookmarks", "playlistBookmarks"),
            ("history", "history"),
            ("profileChannels", "profiles"),
            ("separateProfiles", "separateProfiles"),
        ] {
            assert_eq!(
                sync_collection_of_deletion_list(list).unwrap().name,
                owner,
                "{list}"
            );
        }
        assert!(sync_collection_of_deletion_list("watchStats").is_none());
    }

    #[test]
    fn activity_naming_reads_the_nested_entry() {
        let entry = SyncActivityEntry {
            id: Some("channel"),
            name: Some("Channel"),
            playlist_id: Some("playlist"),
            playlist_title: Some("Playlist"),
            group_id: Some("group"),
            group_title: Some("Group"),
        };
        assert_eq!(
            SyncActivityNaming::Entry.id_and_title(&entry),
            (Some("channel"), Some("Channel"))
        );
        assert_eq!(
            SyncActivityNaming::Playlist.id_and_title(&entry),
            (Some("playlist"), Some("Playlist"))
        );
        assert_eq!(
            SyncActivityNaming::Group.id_and_title(&entry),
            (Some("group"), Some("Group"))
        );
        assert_eq!(
            sync_collection("subscriptions").unwrap().activity,
            Some(SyncActivityNaming::Entry)
        );
        assert_eq!(sync_collection("history").unwrap().activity, None);
    }
}
