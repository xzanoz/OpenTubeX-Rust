//! Pure decisions of `src/renderer/components/Settings/Data/StorageSettings.vue`.
//!
//! Caller boundary: Vue reactivity, store getters, usage measurement,
//! cleanup execution, toasts, i18n and byte formatting stay with the
//! caller. It hands in measured sizes (`None` for unmeasured/non-finite).

pub const FINISHED_DOWNLOAD_STATUSES: [&str; 4] = ["completed", "failed", "cancelled", "skipped"];
pub const PLAYBACK_CACHE_KEYS: [&str; 2] = ["ytDlpPlayback", "playerCache"];
pub const MOBILE_APP_CACHE_KEYS: [&str; 3] = ["tabPreviews", "channelIndex", "feedCache"];
pub const MOBILE_APP_DATA_KEYS: [&str; 11] = [
    "videoMetadata",
    "searchHistory",
    "commentPins",
    "history",
    "watchStats",
    "recommendations",
    "playlists",
    "profiles",
    "settings",
    "tabSessions",
    "liveReminders",
];
pub const MOBILE_CATEGORIZED_EXTRA_KEYS: [&str; 3] =
    ["unfinishedDownloads", "downloadTools", "webViewData"];
pub const DESKTOP_APP_CACHE_KEYS: [&str; 5] = [
    "subscriptionCache",
    "channelIndex",
    "tabPreviews",
    "ytDlpPlayback",
    "playerCache",
];
pub const DESKTOP_BROWSER_CACHE_KEYS: [&str; 2] = ["httpCache", "browserCacheData"];
pub const DESKTOP_APP_DATA_KEYS: [&str; 12] = [
    "downloadRecords",
    "videoMetadata",
    "searchHistory",
    "commentPins",
    "history",
    "watchStats",
    "recommendations",
    "playlists",
    "profiles",
    "settings",
    "tabSessions",
    "liveReminders",
];
pub const CHART_CATEGORY_KEYS: [&str; 8] = [
    "downloads",
    "browser-caches",
    "app-caches",
    "app-data",
    "language-models",
    "download-tools",
    "browser-runtime",
    "other-profile-files",
];
pub const CLEANUP_ACTIONS: [&str; 15] = [
    "download-records",
    "subscription-cache",
    "channel-index",
    "session-search",
    "http-cache",
    "android-cache",
    "partial-downloads",
    "tab-previews",
    "language-models",
    "playback-caches",
    "video-metadata",
    "watch-history",
    "watch-statistics",
    "search-history",
    "subscriptions-profiles",
];
/// Shares below this print as `<0.1%` (locale-formatted by the caller).
pub const MIN_CHART_SHARE: f64 = 0.001;

pub fn supports_storage_usage(electron: bool, capacitor: bool) -> bool {
    electron || capacitor
}
pub fn is_finished_download(status: &str) -> bool {
    FINISHED_DOWNLOAD_STATUSES.contains(&status)
}
pub fn downloaded_media_bytes(sizes: &[Option<f64>]) -> f64 {
    sizes.iter().map(|size| size.unwrap_or(0.0)).sum()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SizeText {
    Calculating,
    NotAvailable,
    IncludedInAppData,
    Bytes(f64),
}

/// Sum of measured sizes; any unmeasured key makes the sum unavailable.
pub fn sum_size_text(loaded: bool, values: &[Option<f64>]) -> SizeText {
    if !loaded {
        return SizeText::Calculating;
    }
    if values.iter().any(Option::is_none) {
        return SizeText::NotAvailable;
    }
    SizeText::Bytes(values.iter().map(|value| value.unwrap_or(0.0)).sum())
}
/// On mobile, unmeasured stored data is part of the app data total.
pub fn stored_data_size_text(capacitor: bool, loaded: bool, values: &[Option<f64>]) -> SizeText {
    if capacitor && loaded && values.iter().any(Option::is_none) {
        SizeText::IncludedInAppData
    } else {
        sum_size_text(loaded, values)
    }
}
pub fn stored_data_location(electron: bool, electron_location: &str) -> &str {
    if electron {
        electron_location
    } else {
        ""
    }
}
pub fn is_usage_empty(loaded: bool, values: &[Option<f64>]) -> bool {
    loaded
        && values.iter().all(Option::is_some)
        && values.iter().map(|value| value.unwrap_or(0.0)).sum::<f64>() == 0.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartUsage {
    pub bytes: f64,
    pub exact: bool,
}

/// Unmeasured keys count as zero bytes but make the category inexact.
pub fn chart_usage(values: &[Option<f64>]) -> ChartUsage {
    ChartUsage {
        bytes: values.iter().map(|value| value.unwrap_or(0.0)).sum(),
        exact: values.iter().all(Option::is_some),
    }
}
/// Browser storage without the language models it holds; unlisted models
/// stay in, and the size stays exact.
pub fn without_language_models(usage: ChartUsage, models: ChartUsage) -> ChartUsage {
    ChartUsage {
        bytes: (usage.bytes - models.bytes).max(0.0),
        exact: usage.exact,
    }
}
/// App data no other category shows; unmeasured parts make it unknowable.
pub fn other_mobile_app_data(total: Option<f64>, categorized: ChartUsage) -> ChartUsage {
    match total {
        Some(total) if categorized.exact => ChartUsage {
            bytes: (total - categorized.bytes).max(0.0),
            exact: true,
        },
        _ => ChartUsage {
            bytes: 0.0,
            exact: false,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartPercentage {
    Zero,
    BelowMinimum,
    Share(f64),
}
pub fn chart_percentage(bytes: f64, total: f64) -> ChartPercentage {
    if bytes == 0.0 {
        return ChartPercentage::Zero;
    }
    let share = bytes / total;
    if share < MIN_CHART_SHARE {
        ChartPercentage::BelowMinimum
    } else {
        ChartPercentage::Share(share)
    }
}
pub fn show_chart_percentage(bytes: f64, total: f64) -> bool {
    bytes > 0.0 && total > 0.0
}
/// Exact zero categories hide once loaded; inexact ones stay visible.
pub fn chart_item_visible(loaded: bool, bytes: f64, exact: bool) -> bool {
    !loaded || bytes > 0.0 || !exact
}
pub fn chart_segment_visible(bytes: f64) -> bool {
    bytes > 0.0
}
pub fn active_chart_key<'a>(hovered: Option<&'a str>, focused: Option<&'a str>) -> Option<&'a str> {
    hovered.or(focused)
}
pub fn chart_total_exact(categories: &[ChartUsage]) -> bool {
    categories.iter().all(|category| category.exact)
}
pub fn chart_total_bytes(categories: &[ChartUsage]) -> f64 {
    categories.iter().map(|category| category.bytes).sum()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartSizeText {
    Calculating,
    Exact(f64),
    AtLeast(f64),
    NotAvailable,
}
pub fn chart_size_text(loaded: bool, exact: bool, bytes: f64) -> ChartSizeText {
    if !loaded {
        ChartSizeText::Calculating
    } else if exact {
        ChartSizeText::Exact(bytes)
    } else if bytes > 0.0 {
        ChartSizeText::AtLeast(bytes)
    } else {
        ChartSizeText::NotAvailable
    }
}
pub fn chart_total_text(loaded: bool, exact: bool, bytes: f64) -> ChartSizeText {
    if !loaded {
        ChartSizeText::Calculating
    } else if exact {
        ChartSizeText::Exact(bytes)
    } else {
        ChartSizeText::AtLeast(bytes)
    }
}
/// Aria label parts: label, size and percentage when present.
pub fn chart_aria_label(label: &str, size: &str, percentage: &str) -> String {
    [label, size, percentage]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}
pub fn is_cleanup_action(action: &str) -> bool {
    CLEANUP_ACTIONS.contains(&action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_and_support() {
        assert!(supports_storage_usage(true, false));
        assert!(supports_storage_usage(false, true));
        assert!(!supports_storage_usage(false, false));
        assert!(is_finished_download("skipped"));
        assert!(!is_finished_download("downloading"));
        assert_eq!(downloaded_media_bytes(&[Some(10.0), None, Some(5.0)]), 15.0);
    }

    #[test]
    fn size_texts() {
        assert_eq!(sum_size_text(false, &[Some(1.0)]), SizeText::Calculating);
        assert_eq!(
            sum_size_text(true, &[Some(1.0), None]),
            SizeText::NotAvailable
        );
        assert_eq!(
            sum_size_text(true, &[Some(1.0), Some(2.0)]),
            SizeText::Bytes(3.0)
        );
        assert_eq!(
            stored_data_size_text(true, true, &[None]),
            SizeText::IncludedInAppData
        );
        assert_eq!(
            stored_data_size_text(false, true, &[None]),
            SizeText::NotAvailable
        );
        assert_eq!(stored_data_location(true, "/data"), "/data");
        assert_eq!(stored_data_location(false, "/data"), "");
        assert!(is_usage_empty(true, &[Some(0.0), Some(0.0)]));
        assert!(!is_usage_empty(true, &[Some(0.0), None]));
        assert!(!is_usage_empty(false, &[Some(0.0)]));
    }

    #[test]
    fn chart_categories() {
        let usage = chart_usage(&[Some(10.0), None]);
        assert_eq!(
            usage,
            ChartUsage {
                bytes: 10.0,
                exact: false
            }
        );
        let models = chart_usage(&[Some(4.0)]);
        assert_eq!(
            without_language_models(chart_usage(&[Some(10.0)]), models),
            ChartUsage {
                bytes: 6.0,
                exact: true
            }
        );
        assert_eq!(
            without_language_models(chart_usage(&[Some(2.0)]), models).bytes,
            0.0
        );
        assert_eq!(
            other_mobile_app_data(Some(100.0), chart_usage(&[Some(70.0)])),
            ChartUsage {
                bytes: 30.0,
                exact: true
            }
        );
        assert!(!other_mobile_app_data(None, models).exact);
        assert_eq!(
            other_mobile_app_data(Some(100.0), usage),
            ChartUsage {
                bytes: 0.0,
                exact: false
            }
        );
        assert_eq!(chart_percentage(0.0, 100.0), ChartPercentage::Zero);
        assert_eq!(
            chart_percentage(1.0, 100_000.0),
            ChartPercentage::BelowMinimum
        );
        assert_eq!(chart_percentage(25.0, 100.0), ChartPercentage::Share(0.25));
        assert!(show_chart_percentage(1.0, 100.0));
        assert!(!chart_item_visible(true, 0.0, true));
        assert!(chart_item_visible(true, 0.0, false));
        assert!(chart_item_visible(false, 0.0, true));
        assert_eq!(active_chart_key(None, Some("app-data")), Some("app-data"));
        assert_eq!(
            active_chart_key(Some("downloads"), Some("app-data")),
            Some("downloads")
        );
        assert_eq!(chart_total_bytes(&[models, usage]), 14.0);
        assert!(!chart_total_exact(&[models, usage]));
    }

    #[test]
    fn chart_texts() {
        assert_eq!(
            chart_size_text(false, true, 5.0),
            ChartSizeText::Calculating
        );
        assert_eq!(chart_size_text(true, true, 5.0), ChartSizeText::Exact(5.0));
        assert_eq!(
            chart_size_text(true, false, 5.0),
            ChartSizeText::AtLeast(5.0)
        );
        assert_eq!(
            chart_size_text(true, false, 0.0),
            ChartSizeText::NotAvailable
        );
        assert_eq!(
            chart_total_text(true, false, 0.0),
            ChartSizeText::AtLeast(0.0)
        );
        assert_eq!(chart_aria_label("App data", "1 MB", ""), "App data, 1 MB");
        assert_eq!(
            chart_aria_label("App data", "1 MB", "10%"),
            "App data, 1 MB, 10%"
        );
        assert!(is_cleanup_action("watch-history"));
        assert!(!is_cleanup_action("everything"));
    }
}
