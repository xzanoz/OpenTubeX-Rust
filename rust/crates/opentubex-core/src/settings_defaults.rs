//! Port of `src/settingsDefaults.js`: the default value of every setting.
//!
//! The table is generated with a Node script importing
//! `createDefaultSettings({ supportsLocalApi: true, isElectron: true })`
//! from that file, in the JavaScript object's key order; regenerate it
//! rather than hand-editing rows. The other option variants differ only in
//! the four settings [`create_default_settings`] patches over the table.
//!
//! The JavaScript `isTelevision` option is not ported, so the television
//! defaults (`tvLayout`, `showTabPreviews`, `modalBackdrop`,
//! `useFrostedGlassPlayerUi`) hold their non-television values here.
//!
//! Values that are objects, `null`, or a list of objects in JavaScript
//! (for example `sponsorBlockSponsor`, `youTubeAccount` and
//! `homeSectionLayout`) are stored as JSON text in
//! [`SettingValue::String`], the same shape settings such as
//! `keyboardShortcuts` already use. Lists of strings stay lists, but
//! unlike the fresh arrays JavaScript returns they are shared and
//! immutable; copy one before mutating it.

/// One default setting value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingValue {
    String(&'static str),
    Bool(bool),
    Number(f64),
    List(&'static [&'static str]),
}

/// Every setting and its default for an Electron build with the local API,
/// in the key order of `createDefaultSettings` in `src/settingsDefaults.js`.
pub static DEFAULT_SETTINGS: &[(&str, SettingValue)] = &[
    ("scheduledBackupEnabled", SettingValue::Bool(false)),
    ("scheduledBackupFolderPath", SettingValue::String("")),
    ("scheduledBackupInterval", SettingValue::Number(7.0)),
    ("scheduledBackupKeepCount", SettingValue::Number(5.0)),
    ("scheduledBackupStatus", SettingValue::String("{}")),
    ("alwaysShowScrollbars", SettingValue::Bool(false)),
    ("autoOpenChapters", SettingValue::Bool(false)),
    ("autoplayPlaylists", SettingValue::Bool(true)),
    ("skipUnavailablePlaylistVideos", SettingValue::Bool(true)),
    ("showUpNextPrompt", SettingValue::Bool(false)),
    ("autoplayVideos", SettingValue::Bool(true)),
    ("pauseOnStreamRecovery", SettingValue::Bool(false)),
    ("pauseWhenMuted", SettingValue::Bool(false)),
    ("autoPictureInPictureTriggers", SettingValue::List(&[])),
    ("mobileAutoPictureInPicture", SettingValue::Bool(true)),
    ("keepPlayerVisibleOnScroll", SettingValue::Bool(true)),
    ("floatingMiniPlayerControls", SettingValue::List(&["volume", "previous", "playPause", "next"])),
    ("phoneMiniPlayerControls", SettingValue::List(&["title", "previous", "rewind", "playPause", "forward", "next"])),
    ("keepPlayingOnNavigation", SettingValue::Bool(true)),
    ("scrollMiniPlayerSavedRect", SettingValue::String("")),
    ("crossTabMiniPlayerSavedRect", SettingValue::String("")),
    ("scrollbarThumbWidth", SettingValue::Number(6.0)),
    ("scrollbarTrackClicks", SettingValue::Bool(false)),
    ("scrollSpeed", SettingValue::Number(100.0)),
    ("visibleSearchSuggestions", SettingValue::Number(10.0)),
    ("avoidTranslation", SettingValue::String("disabled")),
    ("avoidTranslationLanguages", SettingValue::String("all")),
    ("backendFallback", SettingValue::Bool(false)),
    ("diagnosticLogging", SettingValue::Bool(false)),
    ("backendPreference", SettingValue::String("local")),
    ("yatteeServerUrl", SettingValue::String("")),
    ("yatteeUsername", SettingValue::String("")),
    ("yatteePassword", SettingValue::String("")),
    ("yatteeProxyVideos", SettingValue::Bool(true)),
    ("checkForUpdates", SettingValue::Bool(true)),
    ("internetConnectivityChecks", SettingValue::Bool(true)),
    ("capacitorLayoutMode", SettingValue::String("auto")),
    ("tvLayout", SettingValue::Bool(false)),
    ("alwaysShowMobileSearchBar", SettingValue::Bool(false)),
    ("commentTranslationIgnoredLanguages", SettingValue::List(&[])),
    ("confirmCloseApp", SettingValue::Bool(true)),
    ("confirmCloseMultipleTabs", SettingValue::Bool(true)),
    ("confirmCloseWindowWithMultipleTabs", SettingValue::Bool(true)),
    ("confirmQuitWithRunningDownloads", SettingValue::Bool(true)),
    ("confirmLoadMultipleTabs", SettingValue::Bool(true)),
    ("confirmUnloadMultipleTabs", SettingValue::Bool(true)),
    ("confirmRefreshAllFeeds", SettingValue::Bool(true)),
    ("autoUnloadTabs", SettingValue::Bool(true)),
    ("autoUnloadMemoryThreshold", SettingValue::Number(50.0)),
    ("autoUnloadTabPercentage", SettingValue::Number(50.0)),
    ("appFont", SettingValue::String("Geist Variable")),
    ("baseTheme", SettingValue::String("system")),
    ("materialSeedColor", SettingValue::String("#6750a4")),
    ("signalAccentColor", SettingValue::String("#f34132")),
    ("systemLightTheme", SettingValue::String("openTubeXLight")),
    ("systemDarkTheme", SettingValue::String("openTubeXDark")),
    ("iconPack", SettingValue::String("material")),
    ("mainColor", SettingValue::String("Red")),
    ("secColor", SettingValue::String("Blue")),
    ("defaultAutoplayInterruptionIntervalHours", SettingValue::Number(3.0)),
    ("defaultCaptionSettings", SettingValue::String("{}")),
    ("enableCommentTranslations", SettingValue::Bool(true)),
    ("enableDescriptionTranslations", SettingValue::Bool(true)),
    ("enablePostTranslations", SettingValue::Bool(true)),
    ("enableLiveChatTranslations", SettingValue::Bool(true)),
    ("autoTranslateComments", SettingValue::Bool(false)),
    ("autoTranslateDescriptions", SettingValue::Bool(false)),
    ("autoTranslatePosts", SettingValue::Bool(false)),
    ("translationService", SettingValue::String("youtube")),
    ("translationModelDownloads", SettingValue::String("always")),
    ("translationModelsKeptLoaded", SettingValue::List(&[])),
    ("enableCaptionTranslations", SettingValue::Bool(false)),
    ("preferredCaptionLocale", SettingValue::String("")),
    ("autoTranslatedCaptionLocale", SettingValue::String("")),
    ("secondaryCaptionLocale", SettingValue::String("")),
    ("defaultInterval", SettingValue::Number(5.0)),
    ("defaultPlayback", SettingValue::Number(1.0)),
    ("defaultProfile", SettingValue::String("allChannels")),
    ("preferredVideoCodec", SettingValue::String("auto")),
    ("defaultQuality", SettingValue::String("1080")),
    ("meteredNetworkQualityLimit", SettingValue::String("none")),
    ("defaultSkipInterval", SettingValue::Number(5.0)),
    ("defaultRewindInterval", SettingValue::Number(5.0)),
    ("videoVolumeInterval", SettingValue::Number(5.0)),
    ("rewindOnResume", SettingValue::Number(0.0)),
    ("rewindOnResumeMinimumPause", SettingValue::Number(0.0)),
    ("seekIntervalMultiplyByPlaybackRate", SettingValue::Bool(false)),
    ("segmentPrefetchLimit", SettingValue::Number(1.0)),
    ("bufferAhead", SettingValue::Number(180.0)),
    ("bufferBehind", SettingValue::Number(300.0)),
    ("bufferBeforePlaying", SettingValue::Number(0.0)),
    ("showPlaybackRateAdjustedTimestamp", SettingValue::Bool(false)),
    ("useCustomShortsPlayer", SettingValue::Bool(true)),
    ("loopShorts", SettingValue::Bool(true)),
    ("autoplayNextShort", SettingValue::Bool(false)),
    ("defaultViewingMode", SettingValue::String("default")),
    ("defaultVideoFormat", SettingValue::String("dash")),
    ("disableSmoothScrolling", SettingValue::Bool(false)),
    ("disableChannelLinks", SettingValue::Bool(false)),
    ("displayVideoPlayButton", SettingValue::Bool(false)),
    ("ambientMode", SettingValue::Bool(false)),
    ("ambientModeStrength", SettingValue::Number(50.0)),
    ("expandedAmbientMode", SettingValue::Bool(false)),
    ("musicVisualizer", SettingValue::Bool(true)),
    ("showMusicModeToggle", SettingValue::Bool(false)),
    ("enableVideoMetadataCache", SettingValue::Bool(false)),
    ("trackRemovedVideos", SettingValue::Bool(false)),
    ("removedVideoNotifications", SettingValue::Bool(true)),
    ("removedVideoRetentionDays", SettingValue::Number(90.0)),
    ("removedVideoCheckIntervalHours", SettingValue::Number(24.0)),
    ("enableWatchStats", SettingValue::Bool(true)),
    ("statsWeekStartsOn", SettingValue::String("1")),
    ("enableSearchSuggestions", SettingValue::Bool(true)),
    ("contextMenuSearchEngines", SettingValue::String("[{\"id\":\"duckduckgo\",\"name\":\"DuckDuckGo\",\"url\":\"https://duckduckgo.com/?q=%s\",\"enabled\":false},{\"id\":\"startpage\",\"name\":\"Startpage\",\"url\":\"https://www.startpage.com/sp/search?query=%s\",\"enabled\":false},{\"id\":\"qwant\",\"name\":\"Qwant\",\"url\":\"https://www.qwant.com/?q=%s\",\"enabled\":false},{\"id\":\"brave\",\"name\":\"Brave Search\",\"url\":\"https://search.brave.com/search?q=%s\",\"enabled\":false}]")),
    ("enableSubtitlesByDefault", SettingValue::Bool(false)),
    ("enterFullscreenOnDisplayRotate", SettingValue::Bool(true)),
    ("fullscreenRotationIgnoresSystemLock", SettingValue::Bool(false)),
    ("keepStatusBarHiddenInFullscreen", SettingValue::Bool(false)),
    ("rotateFullscreenToLandscape", SettingValue::Bool(true)),
    ("enableMobileFullscreenSwipe", SettingValue::Bool(true)),
    ("enableMobileFullscreenSeek", SettingValue::Bool(false)),
    ("enableDoubleTapSeek", SettingValue::Bool(true)),
    ("showMobileSeekPreview", SettingValue::Bool(true)),
    ("enableMobileChapterTaps", SettingValue::Bool(true)),
    ("showSeekBarFilmstrip", SettingValue::Bool(true)),
    ("mobileLeftSwipeAction", SettingValue::String("disabled")),
    ("mobileRightSwipeAction", SettingValue::String("disabled")),
    ("mobileFullscreenBrightness", SettingValue::Bool(false)),
    ("continuePlaybackWhenScreenIsLocked", SettingValue::Bool(true)),
    ("switchToAudioInBackground", SettingValue::Bool(false)),
    ("ignoreHeadphoneControls", SettingValue::Bool(false)),
    ("externalLinkHandling", SettingValue::String("")),
    ("externalPlayer", SettingValue::String("")),
    ("externalPlayerExecutable", SettingValue::String("")),
    ("externalPlayerIgnoreWarnings", SettingValue::Bool(false)),
    ("externalPlayerIgnoreDefaultArgs", SettingValue::Bool(false)),
    ("externalPlayerCustomArgs", SettingValue::String("[]")),
    ("showAddedExternalPlayerCustomArgs", SettingValue::Bool(true)),
    ("videoPlaybackEngine", SettingValue::String("built-in")),
    ("playbackEngineFallback", SettingValue::Bool(true)),
    ("builtInStreams", SettingValue::String("auto")),
    ("alwaysUseBackupMediaServer", SettingValue::Bool(false)),
    ("ytDlpSource", SettingValue::String("system")),
    ("ytDlpChannel", SettingValue::String("stable")),
    ("ytDlpPath", SettingValue::String("")),
    ("youTubeAccount", SettingValue::String("null")),
    ("youTubeAccountSyncSubscriptions", SettingValue::Bool(false)),
    ("youTubeAccountSyncPlaylists", SettingValue::Bool(false)),
    ("youTubeAccountSyncState", SettingValue::String("null")),
    ("youTubeAccountWatchHistory", SettingValue::Bool(false)),
    ("youTubeAccountLoadRatings", SettingValue::Bool(false)),
    ("youTubeAccountReplyNotifications", SettingValue::Bool(true)),
    ("youTubeAccountPlayback", SettingValue::Bool(false)),
    ("twitchAccount", SettingValue::String("null")),
    ("twitchAccountSyncFollows", SettingValue::Bool(false)),
    ("twitchAccountEarnChannelPoints", SettingValue::Bool(false)),
    ("twitchAccountSyncState", SettingValue::String("null")),
    ("ytDlpPlaybackAuthMode", SettingValue::String("none")),
    ("ytDlpPlaybackCookiesPath", SettingValue::String("")),
    ("ytDlpPlaybackCookiesBrowser", SettingValue::String("")),
    ("ytDlpPlaybackCookiesBrowserProfile", SettingValue::String("")),
    ("ytDlpCookieUses", SettingValue::List(&["downloads"])),
    ("ytDlpPlaybackCacheMaxEntrySize", SettingValue::Number(5.0)),
    ("ytDlpPreloadCount", SettingValue::Number(0.0)),
    ("ytDlpPreloadConcurrency", SettingValue::Number(2.0)),
    ("confirmLargePlaylistPreload", SettingValue::Bool(true)),
    ("ytDlpFfmpegSource", SettingValue::String("system")),
    ("ytDlpFfmpegPath", SettingValue::String("")),
    ("externalSoftwareUpdateMode", SettingValue::String("automatic")),
    ("enableDownloads", SettingValue::Bool(true)),
    ("moveDownloadsToAppHeader", SettingValue::Bool(false)),
    ("moveSettingsToAppHeader", SettingValue::Bool(false)),
    ("ytDlpDownloadFolderPath", SettingValue::String("")),
    ("ytDlpDownloadCustomArgs", SettingValue::String("")),
    ("ytDlpMaxConcurrentDownloads", SettingValue::Number(2.0)),
    ("ytDlpDownloadBandwidthLimit", SettingValue::String("0")),
    ("deleteListenedEpisodeDownloads", SettingValue::Bool(false)),
    ("deleteWatchedVideoDownloads", SettingValue::Bool(false)),
    ("ytDlpDownloadTemplates", SettingValue::String("[]")),
    ("ytDlpSelectedTemplate", SettingValue::String("video:best")),
    ("ytDlpAutomaticDownloadRules", SettingValue::String("{}")),
    ("ytDlpAutomaticDownloadConditions", SettingValue::List(&[])),
    ("enableThumbnailSaving", SettingValue::Bool(false)),
    ("thumbnailFolderPath", SettingValue::String("")),
    ("thumbnailFilenamePattern", SettingValue::String("%c - %v [%i]")),
    ("disableAbRepeat", SettingValue::Bool(false)),
    ("hideRepeatStats", SettingValue::Bool(false)),
    ("expandSideBar", SettingValue::Bool(false)),
    ("hideActiveSubscriptions", SettingValue::Bool(false)),
    ("hideChannelAvatars", SettingValue::Bool(false)),
    ("hideChannelCommunity", SettingValue::Bool(false)),
    ("hideChannelHome", SettingValue::Bool(false)),
    ("hideChannelPlaylists", SettingValue::Bool(false)),
    ("hideChannelReleases", SettingValue::Bool(false)),
    ("hideChannelPodcasts", SettingValue::Bool(false)),
    ("hideChannelCourses", SettingValue::Bool(false)),
    ("hideChannelShows", SettingValue::Bool(false)),
    ("hideChannelShorts", SettingValue::Bool(false)),
    ("hideChannelSubscriptions", SettingValue::Bool(false)),
    ("hideCommentLikes", SettingValue::Bool(false)),
    ("hideCommentPhotos", SettingValue::Bool(false)),
    ("hideComments", SettingValue::Bool(false)),
    ("hideEndScreenAnnotations", SettingValue::Bool(false)),
    ("hideEndScreenRecommendations", SettingValue::Bool(false)),
    ("hidePaidPromotion", SettingValue::Bool(false)),
    ("hidePlaylistStats", SettingValue::Bool(false)),
    ("hideRecommendationDetails", SettingValue::Bool(false)),
    ("hideFeaturedChannels", SettingValue::Bool(false)),
    ("channelsHidden", SettingValue::String("[]")),
    ("videosHidden", SettingValue::String("[]")),
    ("forbiddenTitles", SettingValue::String("[]")),
    ("blockedItemsMode", SettingValue::String("hide")),
    ("showAddedChannelsHidden", SettingValue::Bool(true)),
    ("showAddedVideosHidden", SettingValue::Bool(true)),
    ("showAddedForbiddenTitles", SettingValue::Bool(true)),
    ("videoDescriptionMode", SettingValue::String("collapsed")),
    ("aiVideoSummaryMode", SettingValue::String("hide")),
    ("videoCardAiSummaries", SettingValue::List(&[])),
    ("hideLiveChat", SettingValue::Bool(false)),
    ("hideLiveChatReplay", SettingValue::Bool(false)),
    ("hideLiveStreams", SettingValue::Bool(false)),
    ("hideHeaderLogo", SettingValue::Bool(false)),
    ("hideHeaderSyncIndicator", SettingValue::Bool(false)),
    ("hideStartupSplash", SettingValue::Bool(false)),
    ("grayscaleMode", SettingValue::String("off")),
    ("grayscaleScope", SettingValue::String("app")),
    ("dailyWatchTimeLimit", SettingValue::Number(0.0)),
    ("dailyWatchTimeLimitDevices", SettingValue::String("all")),
    ("dailyShortsLimit", SettingValue::Number(0.0)),
    ("dailyLimitAction", SettingValue::String("pause")),
    ("breakReminderInterval", SettingValue::Number(0.0)),
    ("breakReminderAction", SettingValue::String("pause")),
    ("bedtimeReminder", SettingValue::Bool(false)),
    ("bedtimeStart", SettingValue::String("22:00")),
    ("bedtimeEnd", SettingValue::String("06:00")),
    ("bedtimeWaitForVideoEnd", SettingValue::Bool(true)),
    ("bedtimeSilenceNotifications", SettingValue::Bool(false)),
    ("stopAutoplayAtBedtimeAndLimit", SettingValue::Bool(false)),
    ("hidePlaylists", SettingValue::Bool(false)),
    ("hideRecommendedVideos", SettingValue::Bool(false)),
    ("hideSearchBar", SettingValue::Bool(false)),
    ("hideSideBarOnWatchPages", SettingValue::Bool(true)),
    ("hideSharingActions", SettingValue::Bool(false)),
    ("hideSubscriptionsVideos", SettingValue::Bool(false)),
    ("hideSubscriptionsShorts", SettingValue::Bool(false)),
    ("hideSubscriptionsLive", SettingValue::Bool(false)),
    ("hideSubscriptionsCommunity", SettingValue::Bool(false)),
    ("subscriptionTabs", SettingValue::List(&["videos", "shorts", "live", "community", "new", "platforms", "feeds"])),
    ("hideUnsubscribeButton", SettingValue::Bool(false)),
    ("hideUpcomingPremieres", SettingValue::Bool(false)),
    ("hideVideoLikesAndDislikes", SettingValue::Bool(false)),
    ("hideVideoViews", SettingValue::Bool(false)),
    ("shortenViewCounts", SettingValue::Bool(true)),
    ("showWatchDates", SettingValue::Bool(false)),
    ("hideWatchedSubs", SettingValue::Bool(false)),
    ("hideWatchedInSearchAndRecommendations", SettingValue::Bool(false)),
    ("hideSubscribedInUpNext", SettingValue::Bool(false)),
    ("hideSavedInUpNext", SettingValue::String("off")),
    ("searchMinimumViews", SettingValue::Number(0.0)),
    ("recommendationMinimumViews", SettingValue::Number(0.0)),
    ("hideUploader", SettingValue::Bool(false)),
    ("unsubscriptionPopupStatus", SettingValue::Bool(false)),
    ("hideLabelsSideBar", SettingValue::Bool(false)),
    ("uiDensity", SettingValue::String("default")),
    ("alwaysShowNavigationBar", SettingValue::Bool(false)),
    ("navigationBarLabels", SettingValue::String("all")),
    ("floatingNavigationBar", SettingValue::Bool(false)),
    ("phoneHistoryButtons", SettingValue::String("none")),
    ("hideChapters", SettingValue::Bool(false)),
    ("hidePopularityGraph", SettingValue::Bool(false)),
    ("homeSectionLayout", SettingValue::String("[{\"id\":\"continueWatching\",\"visible\":true},{\"id\":\"recommendations\",\"visible\":true},{\"id\":\"youtubeRecommendations\",\"visible\":true},{\"id\":\"newSinceLastVisit\",\"visible\":true},{\"id\":\"watchQueue\",\"visible\":true},{\"id\":\"playlists\",\"visible\":true},{\"id\":\"recentDownloads\",\"visible\":true},{\"id\":\"reminders\",\"visible\":true},{\"id\":\"watchStats\",\"visible\":true}]")),
    ("enableHomeRecommendations", SettingValue::Bool(false)),
    ("recommendationExploration", SettingValue::Number(0.2)),
    ("hideSavedRecommendations", SettingValue::String("off")),
    ("hideMusicInRecommendations", SettingValue::Bool(false)),
    ("hideMusicInYouTubeRecommendations", SettingValue::Bool(false)),
    ("hideSubscribedInRecommendations", SettingValue::Bool(false)),
    ("hideSubscribedInYouTubeRecommendations", SettingValue::Bool(false)),
    ("showDistractionFreeTitles", SettingValue::Bool(false)),
    ("showPlayerControlsWhenPaused", SettingValue::Bool(true)),
    ("showVideoTitleWhenPaused", SettingValue::Bool(true)),
    ("hideFullscreenVideoTitle", SettingValue::Bool(false)),
    ("showFullscreenActionsWhenPaused", SettingValue::Bool(true)),
    ("pausedInterfaceHideDelay", SettingValue::Number(2.5)),
    ("playingInterfaceHideDelay", SettingValue::Number(2.5)),
    ("showLiveChatTimestamps", SettingValue::Bool(false)),
    ("autoTranslateLiveChat", SettingValue::Bool(false)),
    ("showTwitchChatEmotes", SettingValue::Bool(false)),
    ("showBttvChatEmotes", SettingValue::Bool(false)),
    ("showFfzChatEmotes", SettingValue::Bool(false)),
    ("show7tvChatEmotes", SettingValue::Bool(false)),
    ("showTwitchChatBadges", SettingValue::Bool(false)),
    ("liveChatFilter", SettingValue::String("TOP_CHAT")),
    ("landingPage", SettingValue::String("home")),
    ("enableMobileTabs", SettingValue::Bool(true)),
    ("newTabPosition", SettingValue::String("afterCurrentInOrder")),
    ("switchToNewTabs", SettingValue::Bool(false)),
    ("tabCloseFocus", SettingValue::String("lastActiveTab")),
    ("closeWindowWithLastTab", SettingValue::Bool(true)),
    ("startupBehavior", SettingValue::String("loadLastActiveTab")),
    ("showTabIcons", SettingValue::Bool(true)),
    ("showTabPreviews", SettingValue::Bool(true)),
    ("toggleTabPlaybackWithIcon", SettingValue::Bool(false)),
    ("switchTabsOnMouseRelease", SettingValue::Bool(false)),
    ("newTabButtonNextToTabs", SettingValue::Bool(true)),
    ("tabLoadingIndicator", SettingValue::String("bar")),
    ("tabBarPosition", SettingValue::String("top")),
    ("customTitleBar", SettingValue::Bool(false)),
    ("verticalTabBarWidth", SettingValue::Number(220.0)),
    ("verticalTabHeight", SettingValue::Number(30.0)),
    ("fixedTabWidth", SettingValue::Number(0.0)),
    ("listType", SettingValue::String("grid")),
    ("homeListType", SettingValue::String("")),
    ("subscriptionsListType", SettingValue::String("")),
    ("userPlaylistsListType", SettingValue::String("")),
    ("historyListType", SettingValue::String("")),
    ("trendingListType", SettingValue::String("")),
    ("popularListType", SettingValue::String("")),
    ("twitchListType", SettingValue::String("")),
    ("searchListType", SettingValue::String("")),
    ("playlistViewType", SettingValue::String("grid")),
    ("gridColumns", SettingValue::Number(0.0)),
    ("playlistGridColumns", SettingValue::Number(0.0)),
    ("openProfileListFirst", SettingValue::Bool(false)),
    ("quickSettings", SettingValue::List(&["baseTheme", "uiScale", "defaultQuality", "defaultPlayback", "playNextVideo", "enableSubtitlesByDefault", "listType", "playlistViewType", "hideRecommendedVideos", "hideComments", "rememberHistory"])),
    ("fullscreenActions", SettingValue::List(&["queue", "playlist", "liveChat", "comments", "sponsorBlock", "transcript", "share", "addToPlaylist", "quickBookmark"])),
    ("fullscreenDockWidth", SettingValue::Number(0.0)),
    ("controlBarButtons", SettingValue::List(&["chapters", "screenshot", "autoplay", "captions", "menu", "pictureInPicture", "theatreMode", "fullWindow", "fullscreen"])),
    ("playerMenuControls", SettingValue::List(&["audioTracks", "captions", "playbackRate", "quality", "sleepTimer", "autoplay", "seekHistory", "chapters", "skipSilence", "voiceOverTranslation", "musicVisualizer", "musicMode", "ambientMode", "lightsOff", "hideVideo", "videoZoom", "mirrorVideo", "rotateVideo", "volumeBoost", "monoAudio", "loop", "abRepeat", "screenshot", "timestampNote", "timestampMarker", "lockControls", "pictureInPicture", "theatreMode", "fullWindow"])),
    ("hiddenPlayerMenuControls", SettingValue::List(&[])),
    ("navigationItems", SettingValue::List(&["home", "subscriptions", "userplaylists", "history", "subscribedchannels", "trending", "popular", "stats", "twitch", "notes"])),
    ("maxVideoPlaybackRate", SettingValue::Number(3.0)),
    ("onlyShowLatestFromChannel", SettingValue::Bool(false)),
    ("onlyShowLatestFromChannelNumber", SettingValue::Number(1.0)),
    ("openDeepLinksInNewWindow", SettingValue::Bool(false)),
    ("playNextVideo", SettingValue::Bool(false)),
    ("playlistReverseStates", SettingValue::String("{}")),
    ("proxyHostname", SettingValue::String("127.0.0.1")),
    ("proxyPort", SettingValue::String("9050")),
    ("proxyUsername", SettingValue::String("")),
    ("proxyPassword", SettingValue::String("")),
    ("proxyProtocol", SettingValue::String("socks5")),
    ("videoIpBlockScriptPath", SettingValue::String("")),
    ("proxyVideos", SettingValue::Bool(false)),
    ("region", SettingValue::String("US")),
    ("contentLanguage", SettingValue::String("app")),
    ("rememberHistory", SettingValue::Bool(true)),
    ("historyRetentionDays", SettingValue::String("")),
    ("rememberSearchHistory", SettingValue::Bool(true)),
    ("searchHistoryRetentionDays", SettingValue::String("")),
    ("rememberTabNavigationHistory", SettingValue::Bool(false)),
    ("watchedProgressSavingMode", SettingValue::String("auto")),
    ("watchedPercentageThreshold", SettingValue::Number(90.0)),
    ("saveVideoHistoryWithLastViewedPlaylist", SettingValue::Bool(true)),
    ("showFamilyFriendlyOnly", SettingValue::Bool(false)),
    ("sponsorBlockShowSkippedToast", SettingValue::Bool(true)),
    ("sponsorBlockSkippedToastDuration", SettingValue::Number(6.0)),
    ("sponsorBlockEnableSubmission", SettingValue::Bool(false)),
    ("sponsorBlockUserId", SettingValue::String("")),
    ("sponsorBlockGeneratedUserId", SettingValue::String("")),
    ("sponsorBlockDraftSegmentsByVideoId", SettingValue::String("{}")),
    ("sponsorBlockChannelWhitelist", SettingValue::List(&[])),
    ("sponsorBlockUrl", SettingValue::String("https://sponsor.ajay.app")),
    ("sponsorBlockSponsor", SettingValue::String("{\"color\":\"Green\",\"skip\":\"autoSkip\"}")),
    ("sponsorBlockSelfPromo", SettingValue::String("{\"color\":\"Yellow\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockInteraction", SettingValue::String("{\"color\":\"Pink\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockIntro", SettingValue::String("{\"color\":\"Cyan\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockOutro", SettingValue::String("{\"color\":\"Blue\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockRecap", SettingValue::String("{\"color\":\"Indigo\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockHook", SettingValue::String("{\"color\":\"Blue\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockMusicOffTopic", SettingValue::String("{\"color\":\"Orange\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockFiller", SettingValue::String("{\"color\":\"Purple\",\"skip\":\"promptToSkip\"}")),
    ("sponsorBlockHighlight", SettingValue::String("{\"color\":\"Red\",\"skip\":\"promptToSkip\"}")),
    ("thumbnailPreference", SettingValue::String("")),
    ("thumbnailDataSaverMode", SettingValue::String("off")),
    ("titleLineLimit", SettingValue::Number(2.0)),
    ("linkUnderline", SettingValue::String("hover")),
    ("modalBackdrop", SettingValue::String("blur")),
    ("thumbnailPreviewMode", SettingValue::String("animated")),
    ("showVideoMenuButton", SettingValue::Bool(false)),
    ("showQueueMenuButtons", SettingValue::Bool(true)),
    ("showWatchPlaylistMenuButtons", SettingValue::Bool(true)),
    ("thumbnailSize", SettingValue::Number(100.0)),
    ("playlistThumbnailSize", SettingValue::Number(100.0)),
    ("uiRoundness", SettingValue::Number(100.0)),
    ("fontSize", SettingValue::Number(100.0)),
    ("animationSpeed", SettingValue::Number(100.0)),
    ("showToastTimeoutIndicator", SettingValue::Bool(true)),
    ("onlyShowImportantToasts", SettingValue::Bool(false)),
    ("usePlayerMenuGrid", SettingValue::Bool(true)),
    ("useFrostedGlassPlayerUi", SettingValue::Bool(true)),
    ("toastPosition", SettingValue::String("bottom-center")),
    ("extraThumbnailAction", SettingValue::String("")),
    ("thumbnailLeftSwipeAction", SettingValue::String("disabled")),
    ("thumbnailRightSwipeAction", SettingValue::String("disabled")),
    ("blurThumbnails", SettingValue::Bool(false)),
    ("syncServerEnabled", SettingValue::Bool(false)),
    ("syncServerUrl", SettingValue::String("https://sync.opentubex.org")),
    ("syncServerUsername", SettingValue::String("")),
    ("syncServerToken", SettingValue::String("")),
    ("syncServerDeviceId", SettingValue::String("")),
    ("syncServerDeviceName", SettingValue::String("")),
    ("syncServerWatchStatsReset", SettingValue::String("null")),
    ("syncServerScopedWatchStatsResets", SettingValue::String("{}")),
    ("syncServerPrivacyMode", SettingValue::String("unknown")),
    ("syncServerPrivacyKey", SettingValue::String("")),
    ("syncServerPrivacySalt", SettingValue::String("")),
    ("syncServerAutoSync", SettingValue::Bool(true)),
    ("syncServerResumeAutoSync", SettingValue::Bool(false)),
    ("syncServerSyncSubscriptions", SettingValue::Bool(true)),
    ("syncServerSyncPlaylists", SettingValue::Bool(true)),
    ("syncServerSyncHistory", SettingValue::Bool(true)),
    ("syncServerSyncWatchStats", SettingValue::Bool(true)),
    ("syncServerSyncLiveReminders", SettingValue::Bool(true)),
    ("syncServerSyncNotifications", SettingValue::Bool(true)),
    ("syncServerSyncSearchHistory", SettingValue::Bool(false)),
    ("syncServerSyncCommentPins", SettingValue::Bool(true)),
    ("syncServerSyncProfiles", SettingValue::Bool(true)),
    ("syncServerSyncSessions", SettingValue::Bool(true)),
    ("syncServerSharedTabs", SettingValue::Bool(false)),
    ("syncServerSyncSettings", SettingValue::Bool(true)),
    ("syncServerSettingsExcluded", SettingValue::List(&[])),
    ("syncServerSettingUpdatedAt", SettingValue::String("{}")),
    ("syncServerLastSyncAt", SettingValue::Number(0.0)),
    ("syncServerSnapshot", SettingValue::String("{}")),
    ("syncServerActivityClearedThrough", SettingValue::String("{}")),
    ("subscriptionSeenVideos", SettingValue::String("[]")),
    ("subscriptionSeenPosts", SettingValue::String("[]")),
    ("rssFeedSeenItems", SettingValue::String("[]")),
    ("playlistBookmarks", SettingValue::List(&[])),
    ("useProxy", SettingValue::Bool(false)),
    ("userPlaylistSortOrder", SettingValue::String("date_added_descending")),
    ("useRssFeeds", SettingValue::Bool(false)),
    ("fastSubscriptionRefresh", SettingValue::Bool(false)),
    ("saveChannelData", SettingValue::Bool(false)),
    ("indexSubscribedChannels", SettingValue::Bool(false)),
    ("inactiveChannelNotificationDays", SettingValue::Number(0.0)),
    ("includeSubscriptionCollaborations", SettingValue::Bool(true)),
    ("useReturnYouTubeDislikes", SettingValue::Bool(false)),
    ("returnYouTubeDislikesUrl", SettingValue::String("https://ryd-proxy.kavin.rocks")),
    ("useAiSlopList", SettingValue::Bool(false)),
    ("useSponsorBlock", SettingValue::Bool(false)),
    ("videoVolumeMouseScroll", SettingValue::Bool(false)),
    ("videoPlaybackRateMouseScroll", SettingValue::Bool(false)),
    ("videoSkipMouseScroll", SettingValue::Bool(false)),
    ("navigationKeysFollowFocus", SettingValue::Bool(false)),
    ("videoPlaybackRateInterval", SettingValue::Number(0.25)),
    ("rememberVolume", SettingValue::Bool(true)),
    ("enableVideoZoom", SettingValue::Bool(true)),
    ("enableSeekHistory", SettingValue::Bool(false)),
    ("showLightsOffToggle", SettingValue::Bool(false)),
    ("showHideVideoToggle", SettingValue::Bool(false)),
    ("showVolumeBoostToggle", SettingValue::Bool(false)),
    ("normalizeLoudness", SettingValue::Bool(true)),
    ("autoSelectDubs", SettingValue::Bool(false)),
    ("showMonoAudioToggle", SettingValue::Bool(false)),
    ("showMirrorVideoToggle", SettingValue::Bool(false)),
    ("showRotateVideoMenu", SettingValue::Bool(false)),
    ("showSkipSilenceButton", SettingValue::Bool(false)),
    ("castProtocols", SettingValue::List(&[])),
    ("enableSkipSilenceByDefault", SettingValue::Bool(false)),
    ("useVoiceOverTranslation", SettingValue::Bool(false)),
    ("voiceOverTranslationPrepareInBackground", SettingValue::Bool(false)),
    ("voiceOverTranslationLanguage", SettingValue::String("en")),
    ("voiceOverTranslationVolume", SettingValue::Number(100.0)),
    ("voiceOverTranslationOriginalVolume", SettingValue::Number(10.0)),
    ("holdPlaybackRateMultiplier", SettingValue::Number(2.0)),
    ("keyboardShortcuts", SettingValue::String("{}")),
    ("enableChannelSettings", SettingValue::Bool(true)),
    ("autoUpdateChannelPlaybackSpeeds", SettingValue::Bool(false)),
    ("channelPlaybackSpeeds", SettingValue::String("{}")),
    ("useQuickPlaybackSpeedBar", SettingValue::Bool(false)),
    ("quickPlaybackSpeedBarOptions", SettingValue::String("[{\"speed\":0.5,\"name\":\"\"},{\"speed\":1,\"name\":\"\"},{\"speed\":1.25,\"name\":\"\"},{\"speed\":1.5,\"name\":\"\"},{\"speed\":1.75,\"name\":\"\"},{\"speed\":2,\"name\":\"\"},{\"speed\":2.25,\"name\":\"\"},{\"speed\":2.5,\"name\":\"\"},{\"speed\":3,\"name\":\"\"}]")),
    ("autoUpdateChannelVideoQualities", SettingValue::Bool(false)),
    ("channelVideoQualities", SettingValue::String("{}")),
    ("autoUpdateChannelSubtitlesStates", SettingValue::Bool(false)),
    ("channelSubtitlesStates", SettingValue::String("{}")),
    ("autoUpdateChannelVolumes", SettingValue::Bool(false)),
    ("channelVolumes", SettingValue::String("{}")),
    ("enableScreenshot", SettingValue::Bool(false)),
    ("screenshotMode", SettingValue::String("prompt_folder")),
    ("screenshotFormat", SettingValue::String("png")),
    ("screenshotQuality", SettingValue::Number(95.0)),
    ("screenshotFolderPath", SettingValue::String("")),
    ("screenshotFilenamePattern", SettingValue::String("%Y%M%D-%H%N%S")),
    ("enableTimestampNotes", SettingValue::Bool(false)),
    ("timestampNotes", SettingValue::List(&[])),
    ("obsidianVault", SettingValue::String("")),
    ("highlightChangedSettings", SettingValue::Bool(true)),
    ("showPerformanceImpactIndicators", SettingValue::Bool(false)),
    ("fetchSubscriptionsAutomatically", SettingValue::Bool(true)),
    ("showScheduledLiveStreamsFirst", SettingValue::Bool(true)),
    ("showNewSubscriptionFeed", SettingValue::Bool(true)),
    ("enableRssFeeds", SettingValue::Bool(false)),
    ("followedRssFeeds", SettingValue::List(&[])),
    ("followedChannels", SettingValue::List(&[])),
    ("disabledPlatforms", SettingValue::List(&[])),
    ("twitchLiveNotifications", SettingValue::Bool(true)),
    ("twitchAutoplayLiveChannels", SettingValue::List(&[])),
    ("enableTwitchPage", SettingValue::Bool(true)),
    ("peerTubeSearchServer", SettingValue::String("")),
    ("rssHubInstance", SettingValue::String("")),
    ("showNewSubscriptionFeedIndicators", SettingValue::Bool(false)),
    ("pinSubscriptionsHeader", SettingValue::Bool(true)),
    ("newSubscriptionFeedView", SettingValue::String("tabbed")),
    ("newSubscriptionFeedSortBy", SettingValue::String("newest")),
    ("newSubscriptionFeedExcludedTypes", SettingValue::List(&[])),
    ("subscriptionFeedAutoRefreshInterval", SettingValue::String("0")),
    ("subscriptionShortsAutoRefreshInterval", SettingValue::String("0")),
    ("subscriptionLiveAutoRefreshInterval", SettingValue::String("0")),
    ("subscriptionPostsAutoRefreshInterval", SettingValue::String("0")),
    ("subscriptionFeedsRefreshedTogether", SettingValue::List(&[])),
    ("rssFeedsAutoRefreshInterval", SettingValue::String("0")),
    ("rssFeedsSortBy", SettingValue::String("custom")),
    ("platformFeedAutoRefreshInterval", SettingValue::String("0")),
    ("platformFeedView", SettingValue::String("tabbed")),
    ("enableClosedAppSubscriptionRefresh", SettingValue::Bool(false)),
    ("enableUploadNotifications", SettingValue::Bool(true)),
    ("notificationMode", SettingValue::String("both")),
    ("showProgressBarToast", SettingValue::Bool(true)),
    ("settingsPassword", SettingValue::String("")),
    ("useDeArrowTitles", SettingValue::Bool(false)),
    ("useDeArrowThumbnails", SettingValue::Bool(false)),
    ("showDeArrowBadge", SettingValue::Bool(false)),
    ("deArrowThumbnailGeneratorUrl", SettingValue::String("https://dearrow-thumb.ajay.app")),
    ("quickBookmarkTargetPlaylistId", SettingValue::String("favorites")),
    ("sharePlaylistId", SettingValue::String("watchLater")),
    ("pinnedPlaylistIds", SettingValue::List(&[])),
    ("pinnedChannels", SettingValue::List(&[])),
    ("pinnedChannelMetadata", SettingValue::String("{}")),
    ("subscriptionGroups", SettingValue::List(&[])),
    ("subscribedChannelsSortBy", SettingValue::String("name_ascending")),
    ("subscribedChannelsCustomOrder", SettingValue::List(&[])),
    ("generalAutoLoadMorePaginatedItemsEnabled", SettingValue::Bool(true)),
    ("autoLoadComments", SettingValue::Bool(true)),
    ("autoplayCommentAnimations", SettingValue::Bool(false)),
    ("commentReplyNotifications", SettingValue::Bool(true)),
    ("enablePullToRefresh", SettingValue::Bool(true)),
    ("hapticFeedback", SettingValue::Bool(true)),
    ("hapticFeedbackIgnoresSystemSetting", SettingValue::Bool(false)),
    ("useTrayIcon", SettingValue::Bool(true)),
    ("trayIconPreset", SettingValue::String("default")),
    ("appIconPreset", SettingValue::String("default")),
    ("hideToTrayOnClose", SettingValue::Bool(false)),
    ("hideToTrayOnMinimize", SettingValue::Bool(false)),
    ("showTaskbarMediaButtons", SettingValue::Bool(true)),
    ("dateFormat", SettingValue::String("locale")),
    ("timeFormat", SettingValue::String("locale")),
    ("useAITranslationCompletions", SettingValue::Bool(true)),
    ("currentLocale", SettingValue::String("system")),
    ("reducedMotion", SettingValue::String("system")),
    ("defaultInvidiousInstance", SettingValue::String("")),
    ("invidiousInstanceCredentials", SettingValue::String("null")),
    ("defaultVolume", SettingValue::Number(1.0)),
    ("uiScale", SettingValue::Number(100.0)),
    ("userPlaylistsSortBy", SettingValue::String("latest_played_first")),
    ("userPlaylistsCustomOrder", SettingValue::List(&[])),
    ("userPlaylistsPinnedIds", SettingValue::List(&[])),
    ("playlistGroups", SettingValue::List(&[])),
    ("userHistorySortBy", SettingValue::String("latest_played_first")),
];

/// The defaults for this platform, mirroring `createDefaultSettings`.
/// Each call returns a fresh vector the caller may mutate.
pub fn create_default_settings(
    supports_local_api: bool,
    is_electron: bool,
) -> Vec<(&'static str, SettingValue)> {
    DEFAULT_SETTINGS
        .iter()
        .map(|&(key, value)| {
            let value = match key {
                "backendPreference" => SettingValue::String(if supports_local_api {
                    "local"
                } else {
                    "invidious"
                }),
                "proxyVideos" => SettingValue::Bool(!supports_local_api),
                "externalSoftwareUpdateMode" => {
                    SettingValue::String(if is_electron { "automatic" } else { "ask" })
                }
                "enableClosedAppSubscriptionRefresh" => SettingValue::Bool(!is_electron),
                _ => value,
            };
            (key, value)
        })
        .collect()
}

/// Preserve the landing-page default used before Home was introduced.
/// Mirrors `resolveDefaultLandingPage`; the values are
/// `DEFAULT_LANDING_PAGE` and `LEGACY_DEFAULT_LANDING_PAGE` from
/// `src/constants.js`.
pub fn resolve_default_landing_page(is_fresh_installation: bool) -> &'static str {
    if is_fresh_installation {
        "home"
    } else {
        "subscriptions"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(settings: &[(&str, SettingValue)], key: &str) -> SettingValue {
        settings
            .iter()
            .find(|(id, _)| *id == key)
            .unwrap_or_else(|| panic!("no default for {key}"))
            .1
    }

    #[test]
    fn main_variant_matches_the_javascript_defaults() {
        let settings = create_default_settings(true, true);
        assert_eq!(settings.len(), 560);
        for (index, (key, _)) in settings.iter().enumerate() {
            assert!(
                !settings[..index].iter().any(|(id, _)| id == key),
                "duplicate {key}"
            );
        }
        // Key order follows the JavaScript object.
        assert_eq!(settings.first().unwrap().0, "scheduledBackupEnabled");
        assert_eq!(settings.last().unwrap().0, "userHistorySortBy");
        // One value of each kind, plus the JSON-text encodings.
        assert_eq!(get(&settings, "landingPage"), SettingValue::String("home"));
        assert_eq!(
            get(&settings, "autoplayPlaylists"),
            SettingValue::Bool(true)
        );
        assert_eq!(
            get(&settings, "autoPictureInPictureTriggers"),
            SettingValue::List(&[])
        );
        assert_eq!(
            get(&settings, "defaultSkipInterval"),
            SettingValue::Number(5.0)
        );
        assert_eq!(
            get(&settings, "defaultRewindInterval"),
            SettingValue::Number(5.0)
        );
        assert_eq!(
            get(&settings, "recommendationExploration"),
            SettingValue::Number(0.2)
        );
        assert_eq!(
            get(&settings, "navigationItems"),
            SettingValue::List(&[
                "home",
                "subscriptions",
                "userplaylists",
                "history",
                "subscribedchannels",
                "trending",
                "popular",
                "stats",
                "twitch",
                "notes"
            ])
        );
        assert_eq!(
            get(&settings, "sponsorBlockSponsor"),
            SettingValue::String(r#"{"color":"Green","skip":"autoSkip"}"#)
        );
        assert_eq!(
            get(&settings, "scheduledBackupStatus"),
            SettingValue::String("{}")
        );
        assert_eq!(
            get(&settings, "youTubeAccount"),
            SettingValue::String("null")
        );
        assert_eq!(
            get(&settings, "homeSectionLayout"),
            SettingValue::String(
                r#"[{"id":"continueWatching","visible":true},{"id":"recommendations","visible":true},{"id":"youtubeRecommendations","visible":true},{"id":"newSinceLastVisit","visible":true},{"id":"watchQueue","visible":true},{"id":"playlists","visible":true},{"id":"recentDownloads","visible":true},{"id":"reminders","visible":true},{"id":"watchStats","visible":true}]"#
            )
        );
    }

    // The four option combinations differ only in their own settings.
    #[test]
    fn option_variants_only_change_their_own_settings() {
        let base = create_default_settings(true, true);
        for (supports_local_api, is_electron) in [(false, true), (true, false), (false, false)] {
            let variant = create_default_settings(supports_local_api, is_electron);
            assert_eq!(variant.len(), base.len());
            let changed: Vec<&str> = base
                .iter()
                .zip(&variant)
                .filter(|((_, a), (_, b))| a != b)
                .map(|((key, _), _)| *key)
                .collect();
            // In table order.
            let mut expected = Vec::new();
            if !supports_local_api {
                expected.push("backendPreference");
            }
            if !is_electron {
                expected.push("externalSoftwareUpdateMode");
            }
            if !supports_local_api {
                expected.push("proxyVideos");
            }
            if !is_electron {
                expected.push("enableClosedAppSubscriptionRefresh");
            }
            assert_eq!(changed, expected, "{supports_local_api} {is_electron}");
        }
        let web = create_default_settings(false, false);
        assert_eq!(
            get(&web, "backendPreference"),
            SettingValue::String("invidious")
        );
        assert_eq!(get(&web, "proxyVideos"), SettingValue::Bool(true));
        assert_eq!(
            get(&web, "externalSoftwareUpdateMode"),
            SettingValue::String("ask")
        );
        assert_eq!(
            get(&web, "enableClosedAppSubscriptionRefresh"),
            SettingValue::Bool(true)
        );
    }

    // Mirrors the core of tests/unit/setting-traits.test.mjs ('setting
    // traits name settings'): settings the traits table in
    // setting_traits.rs names, including the sync options other settings
    // require, have defaults here. The full cross-check needs both tables
    // in one crate, which lib.rs wiring will provide.
    #[test]
    fn trait_named_settings_have_defaults() {
        let settings = create_default_settings(true, true);
        for key in [
            // Secrets.
            "youTubeAccount",
            "twitchAccount",
            "proxyPassword",
            "syncServerToken",
            "syncServerPrivacyKey",
            "yatteePassword",
            "invidiousInstanceCredentials",
            // Shared-only, device-local and sync-gating settings.
            "defaultProfile",
            "uiScale",
            "tvLayout",
            "syncServerSyncProfiles",
            "syncServerSyncPlaylists",
            "syncServerSyncSubscriptions",
        ] {
            get(&settings, key);
        }
        assert_eq!(get(&settings, "syncServerToken"), SettingValue::String(""));
        assert_eq!(
            get(&settings, "defaultProfile"),
            SettingValue::String("allChannels")
        );
        assert_eq!(get(&settings, "uiScale"), SettingValue::Number(100.0));
        assert_eq!(get(&settings, "tvLayout"), SettingValue::Bool(false));
    }

    #[test]
    fn landing_page_default_depends_on_fresh_installation() {
        assert_eq!(resolve_default_landing_page(true), "home");
        assert_eq!(resolve_default_landing_page(false), "subscriptions");
    }

    // JavaScript returns independent objects; mutating one result must not
    // leak into the next call or the shared table.
    #[test]
    fn each_call_returns_independent_settings() {
        let mut settings = create_default_settings(true, true);
        settings[0].1 = SettingValue::Bool(true);
        settings.clear();
        let fresh = create_default_settings(true, true);
        assert_eq!(
            get(&fresh, "scheduledBackupEnabled"),
            SettingValue::Bool(false)
        );
        assert_eq!(fresh.len(), DEFAULT_SETTINGS.len());
    }
}
