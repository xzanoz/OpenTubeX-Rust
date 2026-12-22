//! Pure rules of
//! `src/renderer/components/Settings/Subscriptions/SubscriptionAdvancedSettings.vue`:
//! RSS toggle side effect, channel-index progress visibility,
//! removed-video rows and option values, and the
//! refresh-together feed list.
//!
//! Caller boundary: Vue rendering, i18n and locale number
//! formatting, the store, channel-index reads/subscriptions, and
//! hidden/unavailable feed lookups stay with the caller.

/// Turning RSS feeds on caps the per-channel limit at 15 (RSS
/// lists fewer videos); turning it off raises the cap to 30. A
/// stored limit above the new cap is clamped down to it.
pub fn latest_cap(use_rss_feeds: bool) -> u32 {
    if use_rss_feeds {
        15
    } else {
        30
    }
}

pub fn clamped_latest(use_rss_feeds: bool, current: u32) -> Option<u32> {
    let max = latest_cap(use_rss_feeds);
    (current > max).then_some(max)
}

/// Faster refresh row needs the local API; the index row needs
/// channel data saving on.
pub fn fast_refresh_shown(supports_local_api: bool) -> bool {
    supports_local_api
}

pub fn index_row_shown(save_channel_data: bool) -> bool {
    save_channel_data
}

/// Index progress is read/shown only while saving and indexing
/// are on and the settings window is open and not minimized (the
/// component stays mounted while closed). The progress line
/// itself also waits for the first read (`None` until read).
pub fn index_progress_active(
    save_channel_data: bool,
    index_channels: bool,
    settings_open: bool,
    settings_minimized: bool,
) -> bool {
    save_channel_data && index_channels && settings_open && !settings_minimized
}

pub fn index_progress_line_shown(index_channels: bool, complete: Option<usize>) -> bool {
    index_channels && complete.is_some()
}

/// Complete-channel counting for the progress line: a saved doc
/// with all videos adds its channel, any other doc removes it.
/// Only subscribed channels are tracked by the caller.
pub fn apply_index_docs(
    complete: &mut std::collections::HashSet<String>,
    docs: &[(String, bool)],
) -> usize {
    for (channel_id, has_all_videos) in docs {
        if *has_all_videos {
            complete.insert(channel_id.clone());
        } else {
            complete.remove(channel_id);
        }
    }
    complete.len()
}

/// Removed-video tracking needs the metadata history, which keeps
/// what removed videos looked like: the effective toggle is both
/// settings on, and turning tracking on also enables the cache.
pub fn track_removed_effective(track_setting: bool, metadata_cache: bool) -> bool {
    track_setting && metadata_cache
}

pub fn enabling_track_also_enables_cache(turning_on: bool, metadata_cache: bool) -> bool {
    turning_on && !metadata_cache
}

/// Removed-video rows are Electron-only; retention/interval rows
/// additionally need tracking on, notifications also need the
/// notification mode not off. The show-removed button appears in
/// the tracking row's details while tracking is on.
pub fn removed_rows_shown(is_electron: bool) -> bool {
    is_electron
}

pub fn removed_detail_rows_shown(is_electron: bool, track_effective: bool) -> bool {
    is_electron && track_effective
}

pub fn removed_notifications_shown(
    is_electron: bool,
    track_effective: bool,
    notification_mode: &str,
) -> bool {
    is_electron && track_effective && notification_mode != "off"
}

pub const REMOVED_VIDEOS_ROUTE: &str = "/removed-videos";

/// Retention options in days; `0` is keep-forever. Names are the
/// day counts except the last, which uses the keep-forever label.
pub const RETENTION_VALUES: [&str; 4] = ["30", "90", "365", "0"];
pub const KEEP_FOREVER_LABEL_KEY: &str = "Settings.Privacy Settings.Keep Forever Placeholder";

pub fn retention_is_forever(value: &str) -> bool {
    value == "0"
}

/// Check-older-videos options in hours; `0` is disabled, under a
/// day formats as hours, otherwise as whole days.
pub const CHECK_INTERVAL_VALUES: [&str; 6] = ["0", "6", "12", "24", "72", "168"];
pub const DISABLED_LABEL_KEY: &str = "Settings.General Settings.Avoid translation.Disabled";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalUnit {
    Disabled,
    Hours(u32),
    Days(u32),
}

pub fn check_interval_unit(hours: u32) -> IntervalUnit {
    if hours == 0 {
        IntervalUnit::Disabled
    } else if hours < 24 {
        IntervalUnit::Hours(hours)
    } else {
        IntervalUnit::Days(hours / 24)
    }
}

/// Select values are strings in the UI, numbers in the store.
pub fn parse_option_value(value: &str) -> Option<i64> {
    value.parse().ok()
}

/// Refresh-together list: the four feed categories, then other
/// sources in tab order (`platforms` only with platform follows,
/// `feeds` only with yt-dlp support; neither without yt-dlp).
pub const FEED_CATEGORIES: [&str; 4] = ["videos", "shorts", "live", "posts"];

pub fn other_feeds(supports_yt_dlp: bool, supports_platform_follows: bool) -> Vec<&'static str> {
    if !supports_yt_dlp {
        return Vec::new();
    }
    let mut feeds = Vec::new();
    if supports_platform_follows {
        feeds.push("platforms");
    }
    feeds.push("feeds");
    feeds
}

pub fn refresh_together_values(
    supports_yt_dlp: bool,
    supports_platform_follows: bool,
) -> Vec<&'static str> {
    let mut values: Vec<&'static str> = FEED_CATEGORIES.to_vec();
    values.extend(other_feeds(supports_yt_dlp, supports_platform_follows));
    values
}

/// Label key per refresh-together value.
pub fn refresh_together_label_key(feed: &str) -> Option<&'static str> {
    Some(match feed {
        "videos" => "Global.Videos",
        "shorts" => "Global.Shorts",
        "live" => "Global.Live",
        "posts" => "Global.Posts",
        "platforms" => "Subscriptions.Platforms.Tab",
        "feeds" => "Subscriptions.RSS Feeds.Tab",
        _ => return None,
    })
}

/// Disabled values combine hidden subscription feeds with
/// unavailable other feeds (no followed feeds/channels, or off).
pub fn disabled_refresh_values<'a>(hidden: &[&'a str], unavailable: &[&'a str]) -> Vec<&'a str> {
    hidden.iter().chain(unavailable).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn rss_cap_and_index() {
        assert_eq!(clamped_latest(true, 30), Some(15));
        assert_eq!(clamped_latest(true, 10), None);
        assert_eq!(clamped_latest(false, 30), None);
        assert!(fast_refresh_shown(true));
        assert!(index_row_shown(true));
        assert!(index_progress_active(true, true, true, false));
        assert!(!index_progress_active(true, true, true, true));
        assert!(!index_progress_active(true, true, false, false));
        assert!(index_progress_line_shown(true, Some(0)));
        assert!(!index_progress_line_shown(true, None));
        let mut complete = HashSet::new();
        let docs = vec![("a".to_string(), true), ("b".to_string(), true)];
        assert_eq!(apply_index_docs(&mut complete, &docs), 2);
        assert_eq!(
            apply_index_docs(&mut complete, &[("a".to_string(), false)]),
            1
        );
    }

    #[test]
    fn removed_videos() {
        assert!(track_removed_effective(true, true));
        assert!(!track_removed_effective(true, false));
        assert!(enabling_track_also_enables_cache(true, false));
        assert!(!enabling_track_also_enables_cache(true, true));
        assert!(!enabling_track_also_enables_cache(false, false));
        assert!(removed_rows_shown(true));
        assert!(removed_detail_rows_shown(true, true));
        assert!(!removed_detail_rows_shown(true, false));
        assert!(removed_notifications_shown(true, true, "all"));
        assert!(!removed_notifications_shown(true, true, "off"));
        assert!(retention_is_forever("0"));
        assert!(!retention_is_forever("365"));
        assert_eq!(check_interval_unit(0), IntervalUnit::Disabled);
        assert_eq!(check_interval_unit(12), IntervalUnit::Hours(12));
        assert_eq!(check_interval_unit(72), IntervalUnit::Days(3));
        assert_eq!(check_interval_unit(168), IntervalUnit::Days(7));
        assert_eq!(parse_option_value("90"), Some(90));
        assert_eq!(parse_option_value("x"), None);
    }

    #[test]
    fn refresh_together() {
        assert_eq!(
            refresh_together_values(false, true),
            FEED_CATEGORIES.to_vec()
        );
        assert_eq!(
            refresh_together_values(true, true),
            vec!["videos", "shorts", "live", "posts", "platforms", "feeds"]
        );
        assert_eq!(
            refresh_together_values(true, false),
            vec!["videos", "shorts", "live", "posts", "feeds"]
        );
        assert_eq!(
            refresh_together_label_key("platforms"),
            Some("Subscriptions.Platforms.Tab")
        );
        assert_eq!(refresh_together_label_key("nope"), None);
        assert_eq!(
            disabled_refresh_values(&["live"], &["feeds"]),
            vec!["live", "feeds"]
        );
    }
}
