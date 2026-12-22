//! Settings performance impact, ported from
//! `src/renderer/helpers/settingsPerformanceImpact.js`: settings that
//! noticeably add work when they are enabled, so that the UI can warn
//! about the cost before someone turns them on. Settings that are not
//! listed here are treated as having no impact worth mentioning,
//! keeping the badges rare enough to still mean something.
//!
//! `moderate` is for extra requests or timers that most machines will
//! not feel, `high` is for continuous work that is noticeable on weaker
//! hardware. Entries are keyed by setting key; switches that are not
//! backed by a setting pass their own key instead. The caller owns the
//! settings and the badge; this is only the lookup. There is no
//! JavaScript unit test for this module, so the tests below cover the
//! lookup branches.

/// How much work a setting adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformanceImpactLevel {
    Moderate,
    High,
}

/// What a setting spends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformanceImpactResource {
    Cpu,
    Gpu,
    Memory,
    Network,
    Disk,
}

/// The impact of one listed setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceImpact {
    pub level: PerformanceImpactLevel,
    pub resources: &'static [PerformanceImpactResource],
}

const fn impact(
    level: PerformanceImpactLevel,
    resources: &'static [PerformanceImpactResource],
) -> Option<PerformanceImpact> {
    Some(PerformanceImpact { level, resources })
}

/// The impact of a setting, or `None` when it has none worth
/// mentioning.
pub fn get_setting_performance_impact(setting_key: &str) -> Option<PerformanceImpact> {
    use PerformanceImpactLevel::{High, Moderate};
    use PerformanceImpactResource::{Cpu, Disk, Gpu, Memory, Network};
    match setting_key {
        "ambientMode" => impact(High, &[Gpu, Cpu]),
        "useDeArrowThumbnails" => impact(High, &[Network]),
        "disableHardwareAcceleration" => impact(High, &[Cpu]),
        "thumbnailPreviewMode" => impact(Moderate, &[Network, Cpu]),
        "expandedAmbientMode" => impact(Moderate, &[Gpu]),
        "useDeArrowTitles" => impact(Moderate, &[Network]),
        "useSponsorBlock" => impact(Moderate, &[Network]),
        "useReturnYouTubeDislikes" => impact(Moderate, &[Network]),
        "enableSearchSuggestions" => impact(Moderate, &[Network]),
        "fetchSubscriptionsAutomatically" => impact(Moderate, &[Network]),
        "generalAutoLoadMorePaginatedItemsEnabled" => impact(Moderate, &[Memory, Network]),
        "autoLoadComments" => impact(Moderate, &[Memory, Network]),
        "showTabPreviews" => impact(Moderate, &[Cpu, Memory, Disk]),
        "enableVideoMetadataCache" => impact(Moderate, &[Disk, Network]),
        "trackRemovedVideos" => impact(Moderate, &[Network]),
        "indexSubscribedChannels" => impact(Moderate, &[Network, Disk]),
        "enableClosedAppSubscriptionRefresh" => impact(Moderate, &[Network, Memory]),
        "syncServerAutoSync" => impact(Moderate, &[Network]),
        "replaceHttpCache" => impact(Moderate, &[Memory, Network]),
        "subscriptionFeedAutoRefreshInterval" => impact(Moderate, &[Network]),
        "subscriptionShortsAutoRefreshInterval" => impact(Moderate, &[Network]),
        "subscriptionLiveAutoRefreshInterval" => impact(Moderate, &[Network]),
        "subscriptionPostsAutoRefreshInterval" => impact(Moderate, &[Network]),
        "rssFeedsAutoRefreshInterval" => impact(Moderate, &[Network]),
        "removedVideoCheckIntervalHours" => impact(Moderate, &[Network]),
        "platformFeedAutoRefreshInterval" => impact(Moderate, &[Network]),
        "twitchLiveNotifications" => impact(Moderate, &[Network]),
        "defaultQuality" => impact(Moderate, &[Network, Cpu]),
        "preferredVideoCodec" => impact(Moderate, &[Cpu]),
        "videoPlaybackEngine" => impact(Moderate, &[Cpu]),
        "ytDlpPreloadCount" => impact(Moderate, &[Cpu, Network]),
        "segmentPrefetchLimit" => impact(Moderate, &[Network, Memory]),
        "bufferAhead" => impact(Moderate, &[Network, Memory]),
        "enableSkipSilenceByDefault" => impact(Moderate, &[Cpu, Memory]),
        "musicVisualizer" => impact(Moderate, &[Cpu]),
        "useFrostedGlassPlayerUi" => impact(Moderate, &[Gpu]),
        "voiceOverTranslationPrepareInBackground" => impact(Moderate, &[Network]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::PerformanceImpactLevel::{High, Moderate};
    use super::PerformanceImpactResource::{Cpu, Disk, Gpu, Memory, Network};
    use super::*;

    #[test]
    fn high_impact_settings() {
        assert_eq!(
            get_setting_performance_impact("ambientMode"),
            Some(PerformanceImpact {
                level: High,
                resources: &[Gpu, Cpu]
            })
        );
        assert_eq!(
            get_setting_performance_impact("useDeArrowThumbnails"),
            Some(PerformanceImpact {
                level: High,
                resources: &[Network]
            })
        );
        assert_eq!(
            get_setting_performance_impact("disableHardwareAcceleration"),
            Some(PerformanceImpact {
                level: High,
                resources: &[Cpu]
            })
        );
    }

    #[test]
    fn moderate_impact_settings_keep_their_resources_in_order() {
        assert_eq!(
            get_setting_performance_impact("showTabPreviews"),
            Some(PerformanceImpact {
                level: Moderate,
                resources: &[Cpu, Memory, Disk]
            })
        );
        assert_eq!(
            get_setting_performance_impact("voiceOverTranslationPrepareInBackground"),
            Some(PerformanceImpact {
                level: Moderate,
                resources: &[Network]
            })
        );
    }

    #[test]
    fn unlisted_settings_have_no_impact() {
        assert_eq!(get_setting_performance_impact(""), None);
        assert_eq!(get_setting_performance_impact("ambientmode"), None);
        assert_eq!(get_setting_performance_impact("someOtherSetting"), None);
    }
}
