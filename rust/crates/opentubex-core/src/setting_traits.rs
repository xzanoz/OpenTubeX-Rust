//! Port of `src/settingTraits.js` and `src/nonTransferableSettings.js`.
//!
//! What sets a setting apart from the others. A setting without traits can
//! differ between profiles, and exports, backups and settings sync include it.
//! The defaults are in `settingsDefaults.js` (not ported yet).

use std::borrow::Cow;

/// The traits of one setting, mirroring the `SettingTraits` typedef in
/// `src/settingTraits.js`. In JavaScript every field is optional and only
/// ever holds one value (`secret: true`, `transferable: false`, ...), so
/// here the booleans default to the absent-field meaning in [`NO_TRAITS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingTraits {
    /// A password, key or account token. It is encrypted at rest where the
    /// system can hold the key, and never transferable.
    pub secret: bool,
    /// False means it never leaves this device: exports, backups and sync
    /// leave it out, and every profile shares it.
    pub transferable: bool,
    /// The same in every profile.
    pub shared_only: bool,
    /// Describes this device, so each device keeps its own value instead of
    /// syncing it. Exports and backups keep it.
    pub device_local: bool,
    /// False means settings sync leaves it out for another reason. Exports
    /// and backups keep it.
    pub sync: bool,
    /// Syncs only while this sync option is on too
    /// (`syncServerSyncProfiles` or `syncServerSyncPlaylists`).
    pub requires: Option<&'static str>,
    /// Syncs with this sync option instead of the Settings option
    /// (`syncServerSyncSubscriptions`).
    pub syncs_with: Option<&'static str>,
}

/// The traits of a setting that is not in [`SETTING_TRAITS`].
pub const NO_TRAITS: SettingTraits = SettingTraits {
    secret: false,
    transferable: true,
    shared_only: false,
    device_local: false,
    sync: true,
    requires: None,
    syncs_with: None,
};

/// Every setting that has traits, in the order of `SETTING_TRAITS` in
/// `src/settingTraits.js`. Generated from that file; keep the two in sync.
pub static SETTING_TRAITS: &[(&str, SettingTraits)] = &[
    (
        "youTubeAccount",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "proxyPassword",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerToken",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerPrivacyKey",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "yatteePassword",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "invidiousInstanceCredentials",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "twitchAccount",
        SettingTraits {
            secret: true,
            ..NO_TRAITS
        },
    ),
    (
        "profileSettingsState",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "historyWatchedStatusMigrated",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "channelSettingsSyncMigration",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "controlBarButtonsMigration",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "navigationTwitchMigration",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "navigationNotesMigration",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "scheduledBackupEnabled",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "scheduledBackupFolderPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "scheduledBackupInterval",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "scheduledBackupKeepCount",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "scheduledBackupStatus",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "translationModelsKeptLoaded",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "appFont",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "diagnosticLogging",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "alwaysUseBackupMediaServer",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "useProxy",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "proxyProtocol",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "proxyHostname",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "proxyPort",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "proxyUsername",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "videoIpBlockScriptPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalPlayer",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalPlayerExecutable",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalPlayerApprovedArgs",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalPlayerIgnoreWarnings",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalPlayerIgnoreDefaultArgs",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalPlayerCustomArgs",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "showAddedExternalPlayerCustomArgs",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "videoPlaybackEngine",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "playbackEngineFallback",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpSource",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpChannel",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpPlaybackAuthMode",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpPlaybackCookiesPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpPlaybackCookiesBrowser",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpPlaybackCookiesBrowserProfile",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpCookieUses",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpPlaybackCacheMaxEntrySize",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpFfmpegSource",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpFfmpegPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "externalSoftwareUpdateMode",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpDownloadFolderPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpDownloadCustomArgs",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpDownloadTemplates",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpSelectedTemplate",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountSyncSubscriptions",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountSyncPlaylists",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountSyncState",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountWatchHistory",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountLoadRatings",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountReplyNotifications",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "youTubeAccountPlayback",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "twitchAccountSyncFollows",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "twitchAccountEarnChannelPoints",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "twitchAccountSyncState",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "disableSmoothScrolling",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "useTrayIcon",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "trayIconPreset",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "appIconPreset",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "hideToTrayOnClose",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "hideToTrayOnMinimize",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "settingsPassword",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "screenshotAskPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "screenshotFolderPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "thumbnailFolderPath",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerEnabled",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerUrl",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerUsername",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerDeviceId",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerDeviceName",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerWatchStatsReset",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerScopedWatchStatsResets",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerPrivacyMode",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerPrivacySalt",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerAutoSync",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerResumeAutoSync",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncSubscriptions",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncPlaylists",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncHistory",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncWatchStats",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncLiveReminders",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncNotifications",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncSearchHistory",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncCommentPins",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncProfiles",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncSessions",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSharedTabs",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSyncSettings",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSettingsExcluded",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSettingUpdatedAt",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerLastSyncAt",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerSnapshot",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "syncServerActivityClearedThrough",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "subscriptionSeenVideos",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "subscriptionSeenPosts",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "rssFeedSeenItems",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "backendFallback",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "backendPreference",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "proxyVideos",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "yatteeServerUrl",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "yatteeUsername",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "yatteeProxyVideos",
        SettingTraits {
            transferable: false,
            ..NO_TRAITS
        },
    ),
    (
        "defaultProfile",
        SettingTraits {
            shared_only: true,
            requires: Some("syncServerSyncProfiles"),
            ..NO_TRAITS
        },
    ),
    (
        "checkForUpdates",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "internetConnectivityChecks",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "startupBehavior",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "customTitleBar",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "confirmCloseApp",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "confirmCloseWindowWithMultipleTabs",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "confirmQuitWithRunningDownloads",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "closeWindowWithLastTab",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "openDeepLinksInNewWindow",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "autoUnloadTabs",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "autoUnloadMemoryThreshold",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "autoUnloadTabPercentage",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "scrollMiniPlayerSavedRect",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "crossTabMiniPlayerSavedRect",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "hideStartupSplash",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "uiScale",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "contextMenuSearchEngines",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "keyboardShortcuts",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "tabCloseFocus",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "newTabPosition",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "switchToNewTabs",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "rememberTabNavigationHistory",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "currentLocale",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "useAITranslationCompletions",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableDownloads",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "showSkipSilenceButton",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableSkipSilenceByDefault",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "showTaskbarMediaButtons",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "notificationMode",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableUploadNotifications",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "inactiveChannelNotificationDays",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "commentReplyNotifications",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "twitchLiveNotifications",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "twitchAutoplayLiveChannels",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "disabledPlatforms",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableClosedAppSubscriptionRefresh",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "indexSubscribedChannels",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "saveChannelData",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpMaxConcurrentDownloads",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpDownloadBandwidthLimit",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpAutomaticDownloadRules",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "ytDlpAutomaticDownloadConditions",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "deleteListenedEpisodeDownloads",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "deleteWatchedVideoDownloads",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "historyRetentionDays",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "searchHistoryRetentionDays",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableVideoMetadataCache",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "trackRemovedVideos",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "removedVideoNotifications",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "removedVideoRetentionDays",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "removedVideoCheckIntervalHours",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "sponsorBlockUserId",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "sponsorBlockGeneratedUserId",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "sponsorBlockDraftSegmentsByVideoId",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "defaultInvidiousInstance",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "channelsHidden",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "videosHidden",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "forbiddenTitles",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "sponsorBlockChannelWhitelist",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "followedRssFeeds",
        SettingTraits {
            shared_only: true,
            syncs_with: Some("syncServerSyncSubscriptions"),
            ..NO_TRAITS
        },
    ),
    (
        "followedChannels",
        SettingTraits {
            shared_only: true,
            syncs_with: Some("syncServerSyncSubscriptions"),
            ..NO_TRAITS
        },
    ),
    (
        "subscriptionGroups",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "timestampNotes",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "subscribedChannelsCustomOrder",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "pinnedChannels",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "pinnedChannelMetadata",
        SettingTraits {
            shared_only: true,
            sync: false,
            ..NO_TRAITS
        },
    ),
    (
        "pinnedPlaylistIds",
        SettingTraits {
            shared_only: true,
            requires: Some("syncServerSyncPlaylists"),
            ..NO_TRAITS
        },
    ),
    (
        "playlistBookmarks",
        SettingTraits {
            shared_only: true,
            sync: false,
            ..NO_TRAITS
        },
    ),
    (
        "playlistReverseStates",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "quickBookmarkTargetPlaylistId",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "sharePlaylistId",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "userPlaylistsCustomOrder",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "userPlaylistsPinnedIds",
        SettingTraits {
            shared_only: true,
            requires: Some("syncServerSyncPlaylists"),
            ..NO_TRAITS
        },
    ),
    (
        "playlistGroups",
        SettingTraits {
            shared_only: true,
            requires: Some("syncServerSyncPlaylists"),
            ..NO_TRAITS
        },
    ),
    (
        "channelPlaybackSpeeds",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "channelVideoQualities",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "channelSubtitlesStates",
        SettingTraits {
            shared_only: true,
            ..NO_TRAITS
        },
    ),
    (
        "channelVolumes",
        SettingTraits {
            shared_only: true,
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "autoPictureInPictureTriggers",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "mobileAutoPictureInPicture",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "capacitorLayoutMode",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "tvLayout",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "alwaysShowMobileSearchBar",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "autoUpdateChannelVolumes",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "continuePlaybackWhenScreenIsLocked",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "controlBarButtons",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "defaultVolume",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "displayVideoPlayButton",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableDoubleTapSeek",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableMobileChapterTaps",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableMobileFullscreenSeek",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableMobileFullscreenSwipe",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enableMobileTabs",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "enablePullToRefresh",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "fontSize",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "fullscreenDockWidth",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "fullscreenRotationIgnoresSystemLock",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "hapticFeedback",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "hapticFeedbackIgnoresSystemSetting",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "hiddenPlayerMenuControls",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "ignoreHeadphoneControls",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "keepStatusBarHiddenInFullscreen",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "useFrostedGlassPlayerUi",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "keepPlayingOnNavigation",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "mobileFullscreenBrightness",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "mobileLeftSwipeAction",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "mobileRightSwipeAction",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "modalBackdrop",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "onlyShowImportantToasts",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "playerMenuControls",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "rememberVolume",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "rotateFullscreenToLandscape",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "showMobileSeekPreview",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "showProgressBarToast",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "showTabPreviews",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "switchToAudioInBackground",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "tabBarPosition",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "tabLoadingIndicator",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "verticalTabBarWidth",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "verticalTabHeight",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "thumbnailLeftSwipeAction",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "thumbnailRightSwipeAction",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
    (
        "videoVolumeMouseScroll",
        SettingTraits {
            device_local: true,
            ..NO_TRAITS
        },
    ),
];

/// The traits of `setting_id`, or [`NO_TRAITS`] when it has none.
pub fn setting_traits(setting_id: &str) -> SettingTraits {
    SETTING_TRAITS
        .iter()
        .find(|(id, _)| *id == setting_id)
        .map_or(NO_TRAITS, |(_, traits)| *traits)
}

fn is_transferable(traits: SettingTraits) -> bool {
    !traits.secret && traits.transferable
}

/// Encrypted at rest, see `secretSettings.js`. Mirrors `SECRET_SETTINGS`.
pub fn is_secret_setting(setting_id: &str) -> bool {
    setting_traits(setting_id).secret
}

/// Left out of exports, backups and sync, see [`get_transferable_settings`].
/// Mirrors `NON_TRANSFERABLE_SETTINGS`.
pub fn is_non_transferable_setting(setting_id: &str) -> bool {
    !is_transferable(setting_traits(setting_id))
}

/// The same in every profile. Mirrors `SHARED_ONLY_SETTINGS`.
pub fn is_shared_only_setting(setting_id: &str) -> bool {
    let traits = setting_traits(setting_id);
    !is_transferable(traits) || traits.shared_only
}

/// Each device keeps its own value. Mirrors `DEVICE_LOCAL_SETTING_KEYS`.
pub fn is_device_local_setting(setting_id: &str) -> bool {
    setting_traits(setting_id).device_local
}

/// Left out of settings sync. Mirrors `NON_SYNCABLE_SETTINGS`.
pub fn is_non_syncable_setting(setting_id: &str) -> bool {
    let traits = setting_traits(setting_id);
    !is_transferable(traits) || traits.device_local || !traits.sync
}

/// Whether a setting holds a separate profile's seen marks, e.g.
/// `subscriptionSeenVideos.<profile>`. Port of
/// `isSeparateProfileSeenMarksSetting` in
/// `src/subscriptionSeenMarkSettings.js`; the shared marks themselves
/// (`subscriptionSeenVideos`, `subscriptionSeenPosts`) are not separate.
pub fn is_separate_profile_seen_marks_setting(setting_id: &str) -> bool {
    ["subscriptionSeenVideos", "subscriptionSeenPosts"]
        .iter()
        .any(|setting| {
            setting_id
                .strip_prefix(setting)
                .is_some_and(|rest| rest.starts_with('.'))
        })
}

/// Whether exports and backups include this setting at all, before the
/// value cleanup in [`get_transferable_settings`].
pub fn is_transferable_setting(setting_id: &str) -> bool {
    !is_non_transferable_setting(setting_id)
        && !is_separate_profile_seen_marks_setting(setting_id)
        && !setting_id.starts_with("profileSettings-")
}

/// The settings that exports and backups include.
///
/// Values are strings here, unlike the JavaScript `Record<string, unknown>`:
/// without a JSON value type in this crate yet, string pairs are what a
/// caller can hand over, and the one value this function rewrites
/// (`defaultInvidiousInstance`) is a string. That value comes back owned
/// because credentials are stripped from it; every other value is borrowed.
pub fn get_transferable_settings<'a>(
    settings: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<(&'a str, Cow<'a, str>)> {
    settings
        .into_iter()
        // Separate profiles' seen marks stay on this device like the shared
        // ones. Profiles' own settings are saved under their profile, see
        // `profileSettingsId`.
        .filter(|(key, _)| is_transferable_setting(key))
        .map(|(key, value)| {
            // Saving splits credentials off, but not off a URL that does not
            // parse, such as one with an invalid port.
            if matches!(
                key,
                "defaultInvidiousInstance"
                    | "sponsorBlockUrl"
                    | "deArrowThumbnailGeneratorUrl"
                    | "returnYouTubeDislikesUrl"
                    | "peerTubeSearchServer"
                    | "rssHubInstance"
            ) {
                (key, Cow::Owned(strip_url_credentials(value)))
            } else {
                (key, Cow::Borrowed(value))
            }
        })
        .collect()
}

/// Port of the cleanup `getTransferableSettings` applies to
/// `defaultInvidiousInstance`: trim, drop tabs and line breaks (URLs ignore
/// them), then remove any `user:password@` credentials after the scheme,
/// matching `/^([a-z][\w+.-]*:[/\\]*)[^/\\?#]*@/i`.
fn strip_url_credentials(value: &str) -> String {
    // URLs ignore tabs and line breaks.
    let cleaned: String = value
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let bytes = cleaned.as_bytes();

    // Scheme: a letter, then word characters, `+`, `.` or `-`, then `:`.
    let mut i = 0;
    if bytes.first().is_some_and(|b| b.is_ascii_alphabetic()) {
        i = 1;
        while bytes
            .get(i)
            .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'.' | b'-'))
        {
            i += 1;
        }
    }
    if bytes.get(i) != Some(&b':') {
        return cleaned;
    }
    i += 1;
    while bytes.get(i).is_some_and(|b| matches!(b, b'/' | b'\\')) {
        i += 1;
    }

    // Credentials run up to the last `@` before the first `/`, `\`, `?` or
    // `#`; the regex's `[^/\\?#]*@` is greedy, so it takes that last one.
    let authority_end = bytes[i..]
        .iter()
        .position(|b| matches!(b, b'/' | b'\\' | b'?' | b'#'))
        .map_or(bytes.len(), |end| i + end);
    match bytes[i..authority_end].iter().rposition(|b| *b == b'@') {
        Some(at) => format!("{}{}", &cleaned[..i], &cleaned[i + at + 1..]),
        None => cleaned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/setting-traits.test.mjs: 'secrets are not exported'.
    // The JavaScript value is the number 110; here values are strings.
    #[test]
    fn secrets_are_not_exported() {
        assert_eq!(
            get_transferable_settings([("syncServerToken", "token"), ("uiScale", "110")]),
            [("uiScale", Cow::Borrowed("110"))]
        );
    }

    // The JavaScript test checks every trait ID names a real setting in the
    // defaults, which are not ported yet. Until then: every ID in the table
    // resolves through setting_traits, none is duplicated, and the settings
    // named by `requires`/`syncs_with` are registered too.
    #[test]
    fn all_trait_ids_are_registered() {
        assert_eq!(SETTING_TRAITS.len(), 234);
        for (index, (setting_id, traits)) in SETTING_TRAITS.iter().enumerate() {
            assert_eq!(setting_traits(setting_id), *traits, "{setting_id}");
            assert!(
                !SETTING_TRAITS[..index]
                    .iter()
                    .any(|(id, _)| id == setting_id),
                "duplicate {setting_id}"
            );
            for named in [traits.requires, traits.syncs_with].into_iter().flatten() {
                assert!(
                    SETTING_TRAITS.iter().any(|(id, _)| *id == named),
                    "{setting_id} names unregistered {named}"
                );
            }
        }
        assert_eq!(setting_traits("noSuchSetting"), NO_TRAITS);
    }

    // The sizes of the sets src/settingTraits.js derives from the table.
    #[test]
    fn derived_sets_match_the_javascript_counts() {
        let count = |predicate: fn(&str) -> bool| {
            SETTING_TRAITS
                .iter()
                .filter(|(id, _)| predicate(id))
                .count()
        };
        assert_eq!(count(is_secret_setting), 7);
        assert_eq!(count(is_non_transferable_setting), 110);
        assert_eq!(count(is_shared_only_setting), 189);
        assert_eq!(count(is_device_local_setting), 65);
        assert_eq!(count(is_non_syncable_setting), 177);
    }

    #[test]
    fn device_and_profile_settings_stay_behind() {
        let exported = get_transferable_settings([
            ("scheduledBackupEnabled", "true"),
            ("profileSettings-abc", "{}"),
            ("subscriptionSeenVideos", "[]"),
            ("subscriptionSeenVideos.abc", "[]"),
            ("subscriptionSeenPosts.abc", "[]"),
            ("currentLocale", "en-US"),
        ]);
        assert_eq!(exported, [("currentLocale", Cow::Borrowed("en-US"))]);
    }

    #[test]
    fn invidious_instance_credentials_are_stripped() {
        let exported = get_transferable_settings([(
            "defaultInvidiousInstance",
            " https://user:pass@inv.example.com/path ",
        )]);
        assert_eq!(
            exported,
            [(
                "defaultInvidiousInstance",
                Cow::Owned("https://inv.example.com/path".to_string())
            )]
        );
        // A URL that does not parse, such as one with an invalid port, still
        // loses its credentials; tabs and line breaks are dropped first.
        assert_eq!(
            strip_url_credentials("https://user:pa\tss@inv.example.com:bad/"),
            "https://inv.example.com:bad/"
        );
        assert_eq!(
            strip_url_credentials("https://inv.example.com"),
            "https://inv.example.com"
        );
        assert_eq!(strip_url_credentials("inv.example.com"), "inv.example.com");
    }
}
