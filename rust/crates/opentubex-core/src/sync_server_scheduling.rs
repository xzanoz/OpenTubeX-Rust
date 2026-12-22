//! Which local changes schedule a sync, and for which collection,
//! ported from `src/renderer/helpers/sync-server-scheduling.js`.
//!
//! The caller owns Vuex (dispatching, subscribing to actions and
//! mutations) and the clock; this module ports the pure parts: the
//! remote-dispatch depth marker, the action/mutation/option reason
//! tables, `isSyncReasonEnabled`, and `isRecentSync`. Settings the
//! source reads as possibly-undefined are plain booleans here,
//! defaulting to false. The tests below mirror the
//! `isSyncReasonEnabled` and remote-dispatch cases of
//! `tests/unit/sync-server-scheduling.test.mjs`; the rest of that
//! file exercises the scheduler and store plugin, which live
//! elsewhere.

/// Depth of nested remote-sync dispatches. Vuex calls action
/// subscribers synchronously when dispatch starts, so the marker is
/// scoped to that call, not its promise: concurrent user actions
/// stay local.
#[derive(Debug, Default)]
pub struct RemoteSyncDispatch {
    depth: usize,
}

impl RemoteSyncDispatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_remote(&self) -> bool {
        self.depth > 0
    }

    /// `dispatchRemoteSyncAction`: runs `dispatch` with the marker
    /// raised, restoring it afterwards even when the dispatch
    /// throws (here, panics are caught and re-raised after the
    /// depth is restored, matching the JavaScript `finally`).
    pub fn dispatch<T>(&mut self, dispatch: impl FnOnce(&Self) -> T) -> T {
        self.depth += 1;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dispatch(self)));
        self.depth -= 1;
        match result {
            Ok(value) => value,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }
}

pub const AUTO_SYNC_INTERVAL_MS: f64 = 5.0 * 60.0 * 1000.0;

/// The reason to schedule a sync with for an edit of a setting, by
/// the sync option it syncs with.
pub const SYNC_OPTION_REASONS: &[(&str, &str)] = &[
    ("syncServerSyncSettings", "settings"),
    ("syncServerSyncSubscriptions", "subscriptionSettings"),
    ("syncServerSyncPlaylists", "playlists"),
];

pub fn sync_option_reason(option: &str) -> Option<&'static str> {
    lookup(SYNC_OPTION_REASONS, option)
}

pub fn sync_action_reason(action: &str) -> Option<&'static str> {
    lookup(SYNC_ACTION_REASONS, action)
}

pub fn sync_mutation_reason(mutation: &str) -> Option<&'static str> {
    lookup(SYNC_MUTATION_REASONS, mutation)
}

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, reason)| *reason)
}

pub const SYNC_ACTION_REASONS: &[(&str, &str)] = &[
    ("addChannelToProfiles", "profilesOrSubscriptions"),
    ("addPlaylist", "playlists"),
    ("addPlaylists", "playlists"),
    ("importPlaylist", "playlists"),
    ("mergePlaylistBackup", "playlists"),
    ("repairPlaylistMetadata", "playlists"),
    ("addVideo", "playlists"),
    ("addVideos", "playlists"),
    ("createProfile", "profiles"),
    ("mergeImportedProfile", "profilesOrSubscriptions"),
    ("markAllHistoryAsWatched", "history"),
    ("mergeSubscriptionSeenVideos", "history"),
    ("mergeSubscriptionSeenPosts", "history"),
    ("mergeRssFeedSeenItems", "history"),
    ("overwriteHistory", "history"),
    ("importHistory", "history"),
    ("mergeHistoryBackup", "history"),
    ("removeAllHistory", "history"),
    ("removeAllPlaylists", "playlists"),
    ("removeAllVideos", "playlists"),
    ("removeChannelFromProfiles", "profilesOrSubscriptions"),
    ("removeFromHistory", "history"),
    ("removeHistoryOlderThan", "history"),
    ("removePlaylist", "playlists"),
    ("removePlaylistBookmark", "playlists"),
    ("removePlaylists", "playlists"),
    ("removeProfile", "profiles"),
    ("removeVideo", "playlists"),
    ("removeVideos", "playlists"),
    ("updateHistory", "history"),
    ("updateSubscriptionHistory", "history"),
    ("updateCustomThemes", "settings"),
    ("updateChannelSettings", "subscriptionSettings"),
    ("batchUpdateChannelSettings", "subscriptionSettings"),
    ("setProfileOwnSettingsEnabled", "settings"),
    ("useSharedSettingValue", "settings"),
    ("restoreProfileSettings", "settings"),
    ("updatePlaylist", "playlists"),
    ("updatePlaylistSortOrder", "playlists"),
    ("reorderPlaylistVideos", "playlists"),
    ("savePlaylistBookmark", "playlists"),
    ("updateProfile", "profilesOrSubscriptions"),
    ("updateProfileDetails", "profiles"),
    ("updateWatchProgress", "history"),
    ("updatePlaybackWatchProgress", "playbackHistory"),
    ("recordWatchTime", "watchStats"),
    ("adjustHistoricalWatchTime", "watchStats"),
    ("clearWatchStats", "watchStats"),
    ("updateSearchHistoryEntry", "searchHistory"),
    ("importSearchHistory", "searchHistory"),
    ("removeSearchHistoryEntry", "searchHistory"),
    ("removeAllSearchHistoryEntries", "searchHistory"),
];

pub const SYNC_MUTATION_REASONS: &[(&str, &str)] = &[
    ("setHistoryEntryScroll", "sessions"),
    ("setPresentedTab", "sessions"),
    ("setTabContentTitle", "sessions"),
    ("setTabNavigation", "sessions"),
    ("setTabsState", "sessions"),
    ("setCustomThemes", "settings"),
    ("setProfileOwnSettings", "settings"),
    ("setProfileSettingValue", "settings"),
    ("updateChannelSettings", "subscriptionSettings"),
    ("addProfileToList", "profiles"),
    ("addChannelToProfiles", "profilesOrSubscriptions"),
    ("removeChannelFromProfiles", "profilesOrSubscriptions"),
    ("removeProfileFromList", "profiles"),
    ("upsertProfileToList", "profilesOrSubscriptions"),
    ("updateProfileDetails", "profiles"),
    ("addPlaylist", "playlists"),
    ("addPlaylists", "playlists"),
    ("addVideo", "playlists"),
    ("addVideos", "playlists"),
    ("removeAllPlaylists", "playlists"),
    ("removeAllVideos", "playlists"),
    ("removePlaylist", "playlists"),
    ("removePlaylists", "playlists"),
    ("removeVideo", "playlists"),
    ("removeVideos", "playlists"),
    ("setPlaylistBookmarks", "playlists"),
    ("setProfilePlaylistBookmarks", "playlists"),
    ("upsertPlaylistToList", "playlists"),
    ("applyPlaylistMetadataRepairs", "playlists"),
    ("upsertToHistoryCache", "history"),
    ("applyHistorySyncChanges", "history"),
    ("setHistoryCacheSorted", "history"),
    ("setHistoryCacheById", "history"),
    ("setSubscriptionSeenVideos", "history"),
    ("applySeenMarkChanges", "history"),
    ("setSubscriptionSeenPosts", "history"),
    ("setRssFeedSeenItems", "history"),
    ("removeFromHistoryCacheById", "history"),
    ("removeMultipleFromHistoryCache", "history"),
    ("updateRecordWatchProgressInHistoryCache", "history"),
    ("addWatchTime", "watchStats"),
    ("setWatchStats", "watchStats"),
    ("resetWatchStats", "watchStats"),
    ("upsertSearchHistoryEntryToList", "searchHistory"),
    ("removeSearchHistoryEntryFromList", "searchHistory"),
    ("setSearchHistoryEntries", "searchHistory"),
];

/// The settings `isSyncReasonEnabled` reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncSettings {
    /// `syncServerPrivacyMode === 'enhanced'`.
    pub enhanced_privacy: bool,
    pub sync_subscriptions: bool,
    pub sync_playlists: bool,
    pub sync_history: bool,
    pub sync_watch_stats: bool,
    pub sync_live_reminders: bool,
    pub sync_notifications: bool,
    pub sync_search_history: bool,
    pub remember_search_history: bool,
    pub sync_comment_pins: bool,
    pub sync_profiles: bool,
    pub sync_sessions: bool,
    pub sync_settings: bool,
}

pub fn is_sync_reason_enabled(settings: &SyncSettings, reason: &str) -> bool {
    let enhanced = settings.enhanced_privacy;
    match reason {
        "subscriptions" => settings.sync_subscriptions,
        "playlists" => settings.sync_playlists,
        "history" | "playbackHistory" => settings.sync_history,
        "watchStats" => enhanced && settings.sync_watch_stats,
        "liveReminders" => enhanced && settings.sync_live_reminders,
        "notificationDismissals" => enhanced && settings.sync_notifications,
        "searchHistory" => {
            enhanced && settings.sync_search_history && settings.remember_search_history
        }
        "commentPins" => enhanced && settings.sync_comment_pins,
        "profiles" => settings.sync_profiles,
        "profilesOrSubscriptions" => settings.sync_profiles || settings.sync_subscriptions,
        "sessions" => enhanced && settings.sync_sessions,
        "settings" => enhanced && settings.sync_settings,
        // Channel settings sync in the settings collection.
        "subscriptionSettings" => enhanced && settings.sync_subscriptions,
        "data" | "automatic" => {
            settings.sync_subscriptions
                || settings.sync_playlists
                || settings.sync_history
                || (enhanced && settings.sync_watch_stats)
                || (enhanced && settings.sync_live_reminders)
                || (enhanced && settings.sync_notifications)
                || (enhanced && settings.sync_search_history && settings.remember_search_history)
                || (enhanced && settings.sync_comment_pins)
                || settings.sync_profiles
                || (enhanced && (settings.sync_sessions || settings.sync_settings))
        }
        _ => false,
    }
}

/// Whether the last sync is recent enough to skip an automatic one.
/// The caller supplies `now` (`Date.now()` by default in the source).
pub fn is_recent_sync(last_sync_at: f64, now: f64) -> bool {
    let age = now - last_sync_at;
    last_sync_at.is_finite() && last_sync_at > 0.0 && (0.0..AUTO_SYNC_INTERVAL_MS).contains(&age)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> SyncSettings {
        SyncSettings {
            enhanced_privacy: true,
            ..SyncSettings::default()
        }
    }

    #[test]
    fn only_schedules_changes_for_enabled_collections() {
        assert!(!is_sync_reason_enabled(&settings(), "history"));
        let mut s = settings();
        s.sync_history = true;
        assert!(is_sync_reason_enabled(&s, "history"));
        let mut s = settings();
        s.sync_profiles = true;
        assert!(is_sync_reason_enabled(&s, "profilesOrSubscriptions"));
        let mut s = settings();
        s.sync_subscriptions = true;
        assert!(is_sync_reason_enabled(&s, "profilesOrSubscriptions"));
        assert!(!is_sync_reason_enabled(&settings(), "automatic"));
        let mut s = settings();
        s.sync_playlists = true;
        assert!(is_sync_reason_enabled(&s, "automatic"));
        assert!(!is_sync_reason_enabled(&s, "unknownReason"));
    }

    #[test]
    fn private_collections_require_enhanced_privacy() {
        let mut s = settings();
        s.sync_live_reminders = true;
        assert!(is_sync_reason_enabled(&s, "liveReminders"));
        assert!(is_sync_reason_enabled(&s, "automatic"));

        let mut s = settings();
        s.sync_notifications = true;
        assert!(is_sync_reason_enabled(&s, "notificationDismissals"));
        assert!(is_sync_reason_enabled(&s, "automatic"));
        s.enhanced_privacy = false;
        assert!(!is_sync_reason_enabled(&s, "notificationDismissals"));

        let mut s = settings();
        s.sync_settings = true;
        assert!(is_sync_reason_enabled(&s, "settings"));

        let mut s = settings();
        s.sync_subscriptions = true;
        assert!(is_sync_reason_enabled(&s, "subscriptionSettings"));
        s.enhanced_privacy = false;
        assert!(!is_sync_reason_enabled(&s, "subscriptionSettings"));

        let mut s = settings();
        s.sync_sessions = true;
        assert!(is_sync_reason_enabled(&s, "sessions"));

        let mut s = settings();
        s.enhanced_privacy = false;
        s.sync_settings = true;
        s.sync_sessions = true;
        s.sync_live_reminders = true;
        s.sync_notifications = true;
        assert!(!is_sync_reason_enabled(&s, "automatic"));
    }

    #[test]
    fn search_history_also_needs_remembering() {
        let mut s = settings();
        s.sync_search_history = true;
        assert!(!is_sync_reason_enabled(&s, "searchHistory"));
        s.remember_search_history = true;
        assert!(is_sync_reason_enabled(&s, "searchHistory"));
        assert!(is_sync_reason_enabled(&s, "data"));
    }

    #[test]
    fn nested_remote_dispatches_restore_their_scope() {
        let mut dispatch = RemoteSyncDispatch::new();
        assert!(!dispatch.is_remote());
        dispatch.dispatch(|outer| {
            assert!(outer.is_remote());
        });
        assert!(!dispatch.is_remote());

        // A thrown dispatch restores the depth, like the finally.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            dispatch.dispatch(|_| panic!("Dispatch failed"));
        }));
        assert!(result.is_err());
        assert!(!dispatch.is_remote());
    }

    #[test]
    fn reason_tables() {
        assert_eq!(
            sync_option_reason("syncServerSyncSettings"),
            Some("settings")
        );
        assert_eq!(sync_option_reason("syncServerSyncHistory"), None);
        assert_eq!(sync_action_reason("addPlaylist"), Some("playlists"));
        assert_eq!(sync_action_reason("recordWatchTime"), Some("watchStats"));
        assert_eq!(
            sync_action_reason("updatePlaybackWatchProgress"),
            Some("playbackHistory")
        );
        assert_eq!(sync_action_reason("noSuchAction"), None);
        assert_eq!(sync_mutation_reason("setTabsState"), Some("sessions"));
        assert_eq!(
            sync_mutation_reason("applySeenMarkChanges"),
            Some("history")
        );
        assert_eq!(sync_mutation_reason("noSuchMutation"), None);
        assert_eq!(SYNC_ACTION_REASONS.len(), 52);
        assert_eq!(SYNC_MUTATION_REASONS.len(), 46);
    }

    #[test]
    fn recent_sync_window() {
        let now = 1_000_000.0;
        assert!(is_recent_sync(now - 1.0, now));
        assert!(is_recent_sync(now - AUTO_SYNC_INTERVAL_MS + 1.0, now));
        assert!(!is_recent_sync(now - AUTO_SYNC_INTERVAL_MS, now));
        assert!(!is_recent_sync(now + 1.0, now));
        assert!(!is_recent_sync(0.0, now));
        assert!(!is_recent_sync(f64::NAN, now));
        assert!(!is_recent_sync(f64::INFINITY, now));
    }
}
