//! Pure decisions of `src/renderer/views/SubscribedChannels/SubscribedChannels.vue`.
//!
//! Caller boundary: Vue rendering, store getters, routing, storage,
//! thumbnail fetching and collation stay with the caller. It hands in
//! platform lists, stored values, queries and entry fields.

pub const YT_BASE_URL: &str = "https://yt3.ggpht.com";
pub const THUMBNAIL_SIZE: u32 = 176;
pub const CHANNELS_PER_PAGE: usize = 50;
pub const CHANNELS_PLATFORM_STORAGE_KEY: &str = "channelsPlatform";
pub const VIEW_STORAGE_KEY: &str = "channelsView";
pub const LAST_UPLOADS_RELOAD_INTERVAL_MS: u64 = 1000;
pub const THUMBNAIL_RETRY_SPACING_MS: u64 = 500;
pub const REFRESHED_CHANNELS_SAVE_DELAY_MS: u64 = 2000;
pub const INACTIVITY_PERIODS: [u32; 5] = [30, 90, 180, 365, 730];
pub const SORT_BY_VALUES: [&str; 6] = [
    "name_ascending",
    "name_descending",
    "custom",
    "last_upload_descending",
    "last_upload_ascending",
    "recently_added",
];
pub const SORT_CUSTOM: &str = "custom";
pub const SORT_RECENTLY_ADDED: &str = "recently_added";
pub const SORT_NAME_ASCENDING: &str = "name_ascending";
pub const SORT_NAME_DESCENDING: &str = "name_descending";
pub const SORT_LAST_UPLOAD_NEWEST: &str = "last_upload_descending";
pub const SORT_LAST_UPLOAD_OLDEST: &str = "last_upload_ascending";

/// Platform values offered: all, YouTube, enabled platforms, RSS if on.
pub fn platform_values(enabled_platforms: &[&str], rss_feeds_enabled: bool) -> Vec<String> {
    let mut values = vec!["all".to_string(), "youtube".to_string()];
    values.extend(enabled_platforms.iter().map(|id| id.to_string()));
    if rss_feeds_enabled {
        values.push("rss".to_string());
    }
    values
}

/// Selected platform: YouTube without other sources, else the requested or
/// stored value when still offered.
pub fn selected_platform(
    has_other_sources: bool,
    requested: Option<&str>,
    stored: Option<&str>,
    values: &[String],
) -> String {
    if !has_other_sources {
        return "youtube".to_string();
    }
    match requested.or(stored) {
        Some(value) if values.iter().any(|offered| offered == value) => value.to_string(),
        _ => "youtube".to_string(),
    }
}

/// Sort orders offered per platform: only YouTube has a custom order, and
/// all-platforms and RSS lists cannot tell which channel came last.
pub fn sort_by_values(platform: &str) -> Vec<&'static str> {
    SORT_BY_VALUES
        .iter()
        .copied()
        .filter(|value| match platform {
            "youtube" => true,
            "all" | "rss" => *value != SORT_CUSTOM && *value != SORT_RECENTLY_ADDED,
            _ => *value != SORT_CUSTOM,
        })
        .collect()
}
pub fn effective_sort_by(stored: &str, offered: &[&str]) -> &'static str {
    SORT_BY_VALUES
        .iter()
        .copied()
        .find(|value| *value == stored && offered.contains(value))
        .unwrap_or(SORT_NAME_ASCENDING)
}
pub fn sorted_by_name(sort_by: &str) -> bool {
    sort_by == SORT_NAME_ASCENDING || sort_by == SORT_NAME_DESCENDING
}
pub fn sorted_by_last_upload(sort_by: &str) -> bool {
    sort_by == SORT_LAST_UPLOAD_NEWEST || sort_by == SORT_LAST_UPLOAD_OLDEST
}
/// Column headers reverse their own order when already sorted by it.
pub fn name_column_sort(sort_by: &str) -> &'static str {
    if sort_by == SORT_NAME_ASCENDING {
        SORT_NAME_DESCENDING
    } else {
        SORT_NAME_ASCENDING
    }
}
pub fn activity_column_sort(sort_by: &str) -> &'static str {
    if sort_by == SORT_LAST_UPLOAD_NEWEST {
        SORT_LAST_UPLOAD_OLDEST
    } else {
        SORT_LAST_UPLOAD_NEWEST
    }
}

pub fn is_list_view(stored: Option<&str>) -> bool {
    stored == Some("list")
}
pub fn stored_view(list_view: bool) -> &'static str {
    if list_view {
        "list"
    } else {
        "grid"
    }
}

/// Inactivity filter in days; 0 shows every channel.
pub fn inactive_for_days(requested: Option<f64>) -> u32 {
    requested
        .filter(|days| {
            INACTIVITY_PERIODS
                .iter()
                .any(|period| f64::from(*period) == *days)
        })
        .map_or(0, |days| days as u32)
}
pub fn show_last_uploads(list_view: bool, inactive_days: u32, sort_by: &str) -> bool {
    list_view || inactive_days > 0 || sorted_by_last_upload(sort_by)
}
/// Last uploads of every channel are needed only for activity work.
pub fn needs_all_last_uploads(inactive_days: u32, sort_by: &str) -> bool {
    inactive_days > 0 || sorted_by_last_upload(sort_by)
}

/// A query that is a channel page address, added instead of searched.
pub fn query_is_address(query: &str) -> bool {
    let trimmed = query.trim().to_ascii_lowercase();
    trimmed.starts_with("http://") || trimmed.starts_with("https://")
}
pub fn show_new_group_button(platform: &str, has_subscriptions: bool, has_groups: bool) -> bool {
    platform == "youtube" && has_subscriptions && !has_groups
}

/// Entries on one page of the channel list.
pub fn page_range(total: usize, page: usize) -> (usize, usize) {
    let start = (page * CHANNELS_PER_PAGE).min(total);
    (start, (start + CHANNELS_PER_PAGE).min(total))
}

/// Protocol-relative thumbnail URLs get an explicit scheme.
pub fn absolute_thumbnail_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        url.to_string()
    }
}
pub fn is_youtube_thumbnail_host(hostname: &str) -> bool {
    hostname == "yt3.ggpht.com" || hostname == "yt3.googleusercontent.com"
}

/// Resize a `=s88-c...` style thumbnail URL to the list size: the digits
/// after the last `=`-led size token become `THUMBNAIL_SIZE`.
pub fn resized_thumbnail_url(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut found = None;
    let mut index = 0;
    while index < bytes.len() {
        // Source regex: `(.+=\w)\d+(.+)`, a word character after `=`,
        // then digits, then more URL.
        if bytes[index] == b'='
            && index + 2 < bytes.len()
            && (bytes[index + 1].is_ascii_alphanumeric() || bytes[index + 1] == b'_')
        {
            let mut end = index + 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > index + 2 && end < bytes.len() {
                // The greedy source regex takes the last such token.
                found = Some((index + 2, end));
            }
        }
        index += 1;
    }
    match found {
        Some((keep, end)) => format!("{}{}{}", &url[..keep], THUMBNAIL_SIZE, &url[end..]),
        None => url.to_string(),
    }
}

/// Delay before retrying a failed thumbnail, spaced by pending retries.
pub fn thumbnail_retry_delay_ms(error_count: u64) -> u64 {
    error_count * THUMBNAIL_RETRY_SPACING_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platforms_and_sorts() {
        let values = platform_values(&["twitch"], true);
        assert_eq!(values, ["all", "youtube", "twitch", "rss"]);
        assert_eq!(
            selected_platform(false, Some("twitch"), None, &values),
            "youtube"
        );
        assert_eq!(selected_platform(true, None, Some("rss"), &values), "rss");
        assert_eq!(
            selected_platform(true, Some("gone"), Some("rss"), &values),
            "youtube"
        );
        assert_eq!(sort_by_values("youtube").len(), 6);
        assert_eq!(sort_by_values("all").len(), 4);
        assert_eq!(sort_by_values("twitch").len(), 5);
        assert_eq!(
            effective_sort_by("custom", &sort_by_values("all")),
            SORT_NAME_ASCENDING
        );
        assert_eq!(name_column_sort(SORT_NAME_ASCENDING), SORT_NAME_DESCENDING);
        assert_eq!(
            activity_column_sort(SORT_LAST_UPLOAD_OLDEST),
            SORT_LAST_UPLOAD_NEWEST
        );
        assert!(sorted_by_last_upload(SORT_LAST_UPLOAD_NEWEST));
    }

    #[test]
    fn view_activity_and_pages() {
        assert!(is_list_view(Some("list")));
        assert_eq!(stored_view(false), "grid");
        assert_eq!(inactive_for_days(Some(90.0)), 90);
        assert_eq!(inactive_for_days(Some(45.0)), 0);
        assert_eq!(inactive_for_days(None), 0);
        assert!(show_last_uploads(false, 0, SORT_LAST_UPLOAD_OLDEST));
        assert!(needs_all_last_uploads(30, SORT_NAME_ASCENDING));
        assert!(query_is_address(" HTTPS://youtube.com/@x "));
        assert!(!query_is_address("some channel"));
        assert!(show_new_group_button("youtube", true, false));
        assert_eq!(page_range(120, 2), (100, 120));
        assert_eq!(page_range(30, 2), (30, 30));
    }

    #[test]
    fn thumbnails() {
        assert_eq!(
            absolute_thumbnail_url("//yt3.ggpht.com/a"),
            "https://yt3.ggpht.com/a"
        );
        assert!(is_youtube_thumbnail_host("yt3.googleusercontent.com"));
        assert!(!is_youtube_thumbnail_host("example.com"));
        assert_eq!(
            resized_thumbnail_url("https://yt3.ggpht.com/abc=s88-c-k-c0x00ffffff-no-rj"),
            "https://yt3.ggpht.com/abc=s176-c-k-c0x00ffffff-no-rj"
        );
        assert_eq!(
            resized_thumbnail_url("https://example.com/a.png"),
            "https://example.com/a.png"
        );
        assert_eq!(thumbnail_retry_delay_ms(3), 1500);
    }
}
