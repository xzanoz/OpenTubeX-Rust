//! Quick-settings selection normalization, ported from
//! `src/renderer/helpers/quickSettings.js` (`normalizeQuickSettings` and
//! `DEFAULT_QUICK_SETTINGS`; the catalog/section builders need labels and
//! platform flags, so they are not ported here). The unit tests below
//! mirror `tests/unit/quick-settings.test.mjs`.

pub const DEFAULT_QUICK_SETTINGS: &[&str] = &[
    "baseTheme",
    "uiScale",
    "defaultQuality",
    "defaultPlayback",
    "playNextVideo",
    "enableSubtitlesByDefault",
    "listType",
    "playlistViewType",
    "hideRecommendedVideos",
    "hideComments",
    "rememberHistory",
];

/// Every known quick setting and the section it belongs to, in
/// `QUICK_SETTING_DEFINITIONS` order.
const QUICK_SETTING_SECTIONS: &[(&str, &str)] = &[
    ("baseTheme", "appearance"),
    ("systemLightTheme", "appearance"),
    ("systemDarkTheme", "appearance"),
    ("mainColor", "appearance"),
    ("secColor", "appearance"),
    ("uiScale", "appearance"),
    ("thumbnailSize", "appearance"),
    ("playlistThumbnailSize", "appearance"),
    ("defaultQuality", "playback"),
    ("defaultPlayback", "playback"),
    ("playNextVideo", "playback"),
    ("enableSubtitlesByDefault", "playback"),
    ("listType", "content"),
    ("playlistViewType", "content"),
    ("hideRecommendedVideos", "content"),
    ("hideComments", "content"),
    ("currentLocale", "language"),
    ("region", "language"),
    ("useProxy", "advanced"),
    ("defaultVideoFormat", "playback"),
    ("iconPack", "appearance"),
    ("fontSize", "appearance"),
    ("uiRoundness", "appearance"),
    ("animationSpeed", "appearance"),
    ("reducedMotion", "appearance"),
    ("toastPosition", "appearance"),
    ("aiVideoSummaryMode", "content"),
    ("blockedItemsMode", "content"),
    ("videoDescriptionMode", "content"),
    ("hideSideBarOnWatchPages", "appearance"),
    ("alwaysShowScrollbars", "appearance"),
    ("showToastTimeoutIndicator", "appearance"),
    ("hideLabelsSideBar", "appearance"),
    ("useFrostedGlassPlayerUi", "appearance"),
    ("useSponsorBlock", "add-ons"),
    ("useReturnYouTubeDislikes", "add-ons"),
    ("rememberHistory", "privacy"),
    ("rememberSearchHistory", "privacy"),
    ("rememberTabNavigationHistory", "privacy"),
    ("autoplayVideos", "playback"),
    ("autoplayPlaylists", "playback"),
    ("skipUnavailablePlaylistVideos", "playback"),
    ("useCustomShortsPlayer", "playback"),
    ("loopShorts", "playback"),
    ("autoplayNextShort", "playback"),
    ("keepPlayerVisibleOnScroll", "playback"),
    ("rememberVolume", "playback"),
    ("pauseWhenMuted", "playback"),
    ("enableSkipSilenceByDefault", "playback"),
    ("holdPlaybackRateMultiplier", "playback"),
    ("useQuickPlaybackSpeedBar", "playback"),
    ("musicVisualizer", "playback"),
    ("useDeArrowTitles", "add-ons"),
    ("useDeArrowThumbnails", "add-ons"),
    ("ambientMode", "appearance"),
    ("expandedAmbientMode", "appearance"),
    ("hideLiveChat", "content"),
    ("hideLiveChatReplay", "content"),
    ("hideWatchedSubs", "content"),
    ("hideWatchedInSearchAndRecommendations", "content"),
    ("hideSubscribedInUpNext", "content"),
    ("hideVideoViews", "content"),
    ("hideVideoLikesAndDislikes", "content"),
    ("hideChannelAvatars", "content"),
    ("hideLiveStreams", "content"),
    ("hideUpcomingPremieres", "content"),
    ("hideChapters", "content"),
    ("showWatchDates", "content"),
    ("showDistractionFreeTitles", "content"),
    ("useAiSlopList", "content"),
    ("showFamilyFriendlyOnly", "content"),
    ("thumbnailPreviewMode", "content"),
    ("thumbnailDataSaverMode", "content"),
    ("enableCaptionTranslations", "language"),
    ("enableCommentTranslations", "language"),
    ("enableDescriptionTranslations", "language"),
    ("enablePostTranslations", "language"),
    ("autoTranslateComments", "language"),
    ("autoTranslateDescriptions", "language"),
    ("autoTranslatePosts", "language"),
    ("enableLiveChatTranslations", "language"),
    ("autoTranslateLiveChat", "language"),
    ("useVoiceOverTranslation", "language"),
    ("hideSubscriptionsShorts", "content"),
    ("hideSubscriptionsLive", "content"),
    ("hideSubscriptionsCommunity", "content"),
    ("fetchSubscriptionsAutomatically", "content"),
    ("blurThumbnails", "content"),
    ("backendFallback", "advanced"),
];

/// Removes unknown and duplicate entries and keeps each category
/// together, preserving first-seen category order and setting order
/// within each category. `None` is a stored value that is not an array
/// (the JavaScript original falls back to the defaults then, but keeps
/// an empty array empty).
pub fn normalize_quick_settings(value: Option<&[&str]>) -> Vec<&'static str> {
    let Some(value) = value else {
        return DEFAULT_QUICK_SETTINGS.to_vec();
    };
    let mut sections: Vec<(&str, Vec<&'static str>)> = Vec::new();
    for id in value {
        let Some(&(known, section)) = QUICK_SETTING_SECTIONS.iter().find(|(known, _)| known == id)
        else {
            continue;
        };
        match sections.iter_mut().find(|(name, _)| *name == section) {
            Some((_, ids)) => {
                if !ids.contains(&known) {
                    ids.push(known);
                }
            }
            None => sections.push((section, vec![known])),
        }
    }
    sections.into_iter().flat_map(|(_, ids)| ids).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_valid_quick_settings_in_the_selected_order() {
        assert_eq!(
            normalize_quick_settings(Some(&["useProxy", "baseTheme", "hideComments"])),
            vec!["useProxy", "baseTheme", "hideComments"]
        );
    }

    #[test]
    fn removes_unknown_setting_identifiers_and_duplicates() {
        assert_eq!(
            normalize_quick_settings(Some(&[
                "useProxy",
                "musicMode",
                "removedSetting",
                "useProxy"
            ])),
            vec!["useProxy"]
        );
    }

    #[test]
    fn falls_back_to_defaults_only_when_the_stored_value_is_invalid() {
        assert_eq!(normalize_quick_settings(None), DEFAULT_QUICK_SETTINGS);
        assert_eq!(normalize_quick_settings(Some(&[])), Vec::<&str>::new());
    }

    #[test]
    fn keeps_each_category_together_in_first_seen_category_order() {
        // hideComments and listType are both content, so they stay
        // together even though a playback setting sits between them.
        assert_eq!(
            normalize_quick_settings(Some(&["hideComments", "defaultQuality", "listType"])),
            vec!["hideComments", "listType", "defaultQuality"]
        );
    }
}
