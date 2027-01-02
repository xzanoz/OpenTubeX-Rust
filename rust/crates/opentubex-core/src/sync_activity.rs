//! Port of `src/renderer/components/Settings/Sync/SyncActivity.vue`.
//!
//! Caller boundary: Vue rendering, the store, i18n translation,
//! `Intl.DisplayNames`, relative-time formatting, header
//! measurement, and the refresh/clear dispatches stay with the
//! caller; this module captures the layout choice, the label
//! tables, the value-display decisions, and the entry
//! message/icon/setting derivation as pure functions over the
//! keys the caller resolves.

/// Entries shown before the disclosure expands the list; the
/// disclosure itself appears only past this many.
pub const VISIBLE_ENTRY_COUNT: usize = 3;
/// Refresh icon button padding and size.
pub const REFRESH_BUTTON_PADDING_PX: f64 = 11.0;
pub const REFRESH_BUTTON_SIZE_PX: f64 = 20.0;

/// Header action layout: full clear label, short label, or the
/// button stacked below the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionLayout {
    Full,
    Compact,
    Stacked,
}

impl ActionLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            ActionLayout::Full => "full",
            ActionLayout::Compact => "compact",
            ActionLayout::Stacked => "stacked",
        }
    }
}

/// Chooses the layout from measured widths: the full label when
/// it fits the space left after title and controls, else the
/// short label, else stacked. The caller measures in
/// untransformed CSS pixels (dividing client rects by the
/// header's transform scale) and skips the update when the
/// scale is zero.
pub fn action_layout(
    available_width: f64,
    full_label_width: f64,
    short_label_width: f64,
) -> ActionLayout {
    if full_label_width <= available_width {
        ActionLayout::Full
    } else if short_label_width <= available_width {
        ActionLayout::Compact
    } else {
        ActionLayout::Stacked
    }
}

/// Space left for the clear label: header width minus the title
/// (text plus icon and gap) and the controls (refresh button,
/// clear icon, gaps, padding, and borders).
pub fn available_label_width(header_width: f64, title_width: f64, controls_width: f64) -> f64 {
    header_width - title_width - controls_width
}

/// Clear button label key for a layout: only the compact layout
/// shortens it.
pub fn clear_label_key(layout: ActionLayout) -> &'static str {
    match layout {
        ActionLayout::Compact => "Tab Organizer.Clear",
        _ => "Settings.Sync Settings.Clear Activity",
    }
}

/// Whether the clear button is disabled, and whether the
/// refresh button is: refresh only waits on loading.
pub fn clear_disabled(loading: bool, entry_count: usize) -> bool {
    loading || entry_count == 0
}
pub fn refresh_disabled(loading: bool) -> bool {
    loading
}

/// Which body state shows: loader, error, empty note, or list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityBody {
    Loading,
    Error,
    Empty,
    List,
}

pub fn activity_body(loading: bool, has_error: bool, entry_count: usize) -> ActivityBody {
    if loading {
        ActivityBody::Loading
    } else if has_error {
        ActivityBody::Error
    } else if entry_count == 0 {
        ActivityBody::Empty
    } else {
        ActivityBody::List
    }
}

/// Whether entries are hidden behind the disclosure, and
/// whether the disclosure button shows at all.
pub fn has_hidden_entries(show_all: bool, entry_count: usize) -> bool {
    !show_all && entry_count > VISIBLE_ENTRY_COUNT
}
pub fn disclosure_visible(loading: bool, entry_count: usize) -> bool {
    !loading && entry_count > VISIBLE_ENTRY_COUNT
}

/// How many entries render: all when expanded, else the first
/// few.
pub fn visible_entry_count(show_all: bool, entry_count: usize) -> usize {
    if show_all {
        entry_count
    } else {
        entry_count.min(VISIBLE_ENTRY_COUNT)
    }
}

/// Disclosure label key by expanded state.
pub fn disclosure_label_key(show_all: bool) -> &'static str {
    if show_all {
        "Description.Collapse Description"
    } else {
        "Settings.Sync Settings.Show More"
    }
}

/// Collection label keys for entries without a setting key.
pub const COLLECTION_LABELS: [(&str, &str); 5] = [
    ("subscriptions", "Subscriptions.Subscriptions"),
    ("playlists", "Playlists"),
    ("profiles", "Settings.Sync Settings.Profiles"),
    (
        "playlistBookmarks",
        "Settings.Sync Settings.Saved Playlists",
    ),
    ("settings", "Settings.Settings"),
];

pub fn collection_label_key(collection: &str) -> Option<&'static str> {
    COLLECTION_LABELS
        .iter()
        .find(|(name, _)| *name == collection)
        .map(|(_, key)| *key)
}

/// Detail label keys for subscription-channel and
/// playlist-preference entries.
pub const DETAIL_LABELS: [(&str, &str); 12] = [
    ("feedTypes", "Channel.Show in subscription feed"),
    ("notificationFeedTypes", "Channel.Notify about new uploads"),
    ("dailyVideoLimit", "Channel.Videos per day"),
    ("showMembersOnly", "Search Listing.Label.Members Only"),
    ("showRefreshErrors", "Channel.Show refresh errors"),
    ("trackRemovedVideos", "Channel.Track removed videos"),
    (
        "addVideosToTop",
        "User Playlists.Add new videos to the top (custom order)",
    ),
    (
        "shuffleByDefault",
        "User Playlists.Shuffle videos by default",
    ),
    (
        "removeWatchedVideos",
        "User Playlists.Remove videos once watched",
    ),
    (
        "removeWatchedVideosElsewhere",
        "User Playlists.Also remove videos watched elsewhere",
    ),
    (
        "removeWatchedVideosThreshold",
        "User Playlists.Removal threshold",
    ),
    ("audioOnly", "User Playlists.Play audio only"),
];

pub fn detail_label_key(detail: &str) -> Option<&'static str> {
    DETAIL_LABELS
        .iter()
        .find(|(name, _)| *name == detail)
        .map(|(_, key)| *key)
}

/// Feed-type label keys inside feed-type value lists.
pub const FEED_TYPE_LABELS: [(&str, &str); 4] = [
    ("videos", "Global.Videos"),
    ("shorts", "Global.Shorts"),
    ("live", "Global.Live"),
    ("posts", "Global.Posts"),
];

pub fn feed_type_label_key(feed_type: &str) -> Option<&'static str> {
    FEED_TYPE_LABELS
        .iter()
        .find(|(name, _)| *name == feed_type)
        .map(|(_, key)| *key)
}

/// Setting keys whose entries carry a detail label from
/// `DETAIL_LABELS`: subscription channel settings plus the
/// playlist-preference keys (the caller passes membership for
/// the latter, which another helper owns).
pub fn detail_label_applies(key: Option<&str>, is_playlist_preference_key: bool) -> bool {
    key == Some("subscriptionChannelSettings") || is_playlist_preference_key
}

/// Caption detail labels nest under the caption appearance
/// keys.
pub fn caption_detail_label_key(detail: &str) -> String {
    format!("Settings.Player Settings.Caption Appearance.{detail}")
}

/// Whether an entry shows a value: a setting key (keyboard
/// shortcuts also need their detail) with a string, number, or
/// boolean value, plus the nulls that mean "default" for
/// caption settings and "global" for the removal threshold.
pub fn entry_has_value(
    key: Option<&str>,
    detail: Option<&str>,
    value_is_string_number_or_bool: bool,
    value_is_null: bool,
) -> bool {
    let Some(key) = key else {
        return false;
    };
    if key == "keyboardShortcuts" && detail.is_none() {
        return false;
    }
    value_is_string_number_or_bool
        || (value_is_null
            && (key == "defaultCaptionSettings" || detail == Some("removeWatchedVideosThreshold")))
}

/// Message key for an entry by its action, falling back to
/// setting-changed when it carries a value, else item-updated.
pub fn entry_message_key(action: Option<&str>, has_value: bool) -> &'static str {
    match action {
        Some("added") => "Settings.Sync Settings.Item Added",
        Some("removed") => "Settings.Sync Settings.Item Removed",
        Some("renamed") => "Settings.Sync Settings.Item Renamed",
        _ if has_value => "Settings.Sync Settings.Setting Changed",
        _ => "Settings.Sync Settings.Item Updated",
    }
}

/// Entry icon name (Font Awesome solid) by action and value.
pub fn entry_icon(action: Option<&str>, has_value: bool) -> &'static str {
    match action {
        Some("added") => "plus",
        Some("removed") => "minus",
        Some("renamed") => "pencil",
        _ if has_value => "sliders",
        _ => "arrows-rotate",
    }
}

/// Whether the entry's item name joins its setting labels:
/// always for keyed entries except custom-theme adds/removes/
/// renames, whose name already reads as the item.
pub fn item_joins_labels(key: Option<&str>, action: Option<&str>, has_item: bool) -> bool {
    has_item && key.is_some() && (key != Some("customThemes") || action == Some("updated"))
}

/// The setting text: the parent name wins; otherwise the joined
/// labels plus the item for unkeyed updates; otherwise the raw
/// key or collection name.
pub fn entry_setting(
    parent: Option<&str>,
    joined_labels: &str,
    action: Option<&str>,
    key: Option<&str>,
    item: Option<&str>,
    collection: Option<&str>,
) -> String {
    if let Some(parent) = parent.filter(|parent| !parent.is_empty()) {
        return parent.to_string();
    }
    let mut parts: Vec<&str> = Vec::new();
    if !joined_labels.is_empty() {
        parts.push(joined_labels);
    }
    if action == Some("updated") && key.is_none() {
        if let Some(item) = item.filter(|item| !item.is_empty()) {
            parts.push(item);
        }
    }
    let setting = parts.join(" · ");
    if !setting.is_empty() {
        setting
    } else {
        key.or(collection).unwrap_or_default().to_string()
    }
}

/// How a value displays, decided before translation: the caller
/// translates the returned key or formats the raw value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueDisplay {
    /// A localized keyboard shortcut (empty means unassigned).
    Shortcut,
    /// A comma-joined feed-type list (empty means no feed types).
    FeedTypes,
    /// Removal threshold: null is the global setting, else a
    /// percentage.
    Threshold,
    /// Daily limit: `global`/`unlimited` labels, else the number.
    DailyLimit,
    /// Caption fraction shown as a rounded percentage.
    CaptionPercent,
    /// Caption color name.
    CaptionColor,
    /// Caption edge style name.
    CaptionEdgeStyle,
    /// Caption anchor name.
    CaptionAnchor,
    /// Caption font family name.
    CaptionFontFamily,
    /// Weekday name for `statsWeekStartsOn` values 0-6.
    Weekday,
    /// Auto-refresh interval label, when it is a known interval.
    RefreshInterval,
    /// Screenshot format name.
    ScreenshotFormat,
    /// Language display name.
    LanguageName,
    /// Region display name.
    RegionName,
    /// Custom theme name for `custom:` theme values.
    CustomThemeName,
    /// Yes/No for booleans, else the value as a string (after
    /// the caller's setting-value label lookup).
    Plain,
}

/// Caption details whose numeric values are fractions.
pub const CAPTION_PERCENT_DETAILS: [&str; 4] = [
    "Background Opacity",
    "Text Opacity",
    "Font Size",
    "Vertical Position",
];

/// Setting keys holding auto-refresh intervals in milliseconds.
pub const REFRESH_INTERVAL_KEYS: [&str; 6] = [
    "subscriptionFeedAutoRefreshInterval",
    "subscriptionShortsAutoRefreshInterval",
    "subscriptionLiveAutoRefreshInterval",
    "subscriptionPostsAutoRefreshInterval",
    "rssFeedsAutoRefreshInterval",
    "platformFeedAutoRefreshInterval",
];

/// Decides the display kind in the source's order. `value` is
/// the string form when the value is a string.
pub fn value_display(key: Option<&str>, detail: Option<&str>, value: Option<&str>) -> ValueDisplay {
    if key == Some("keyboardShortcuts") && detail.is_some() && value.is_some() {
        return ValueDisplay::Shortcut;
    }
    if matches!(detail, Some("feedTypes") | Some("notificationFeedTypes")) {
        return ValueDisplay::FeedTypes;
    }
    if detail == Some("removeWatchedVideosThreshold") {
        return ValueDisplay::Threshold;
    }
    if detail == Some("dailyVideoLimit") {
        return ValueDisplay::DailyLimit;
    }
    if key == Some("defaultCaptionSettings") {
        match detail {
            Some(detail) if CAPTION_PERCENT_DETAILS.contains(&detail) => {
                return ValueDisplay::CaptionPercent;
            }
            Some("Text Color") | Some("Background Color") if value.is_some() => {
                return ValueDisplay::CaptionColor;
            }
            Some("Edge Style.Edge Style") => return ValueDisplay::CaptionEdgeStyle,
            Some("Anchor.Anchor") => return ValueDisplay::CaptionAnchor,
            Some("Font Family.Font Family") => return ValueDisplay::CaptionFontFamily,
            _ => {}
        }
    }
    if let Some(value) = value {
        if key == Some("statsWeekStartsOn")
            && value.len() == 1
            && value.bytes().all(|byte| (b'0'..=b'6').contains(&byte))
        {
            return ValueDisplay::Weekday;
        }
        if key.is_some_and(|key| REFRESH_INTERVAL_KEYS.contains(&key)) {
            return ValueDisplay::RefreshInterval;
        }
        if key == Some("screenshotFormat") {
            return ValueDisplay::ScreenshotFormat;
        }
        if key == Some("currentLocale") && !value.is_empty() {
            return ValueDisplay::LanguageName;
        }
        if key == Some("region") && !value.is_empty() {
            return ValueDisplay::RegionName;
        }
        if matches!(
            key,
            Some("baseTheme") | Some("systemLightTheme") | Some("systemDarkTheme")
        ) && value.starts_with("custom:")
        {
            return ValueDisplay::CustomThemeName;
        }
    }
    ValueDisplay::Plain
}

/// A caption fraction as a rounded percentage number:
/// `Math.round(value * 100)` (half away from zero here, as
/// fractions are non-negative).
pub fn caption_percent(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

/// Screenshot format display names; unknown values stand.
pub fn screenshot_format_name(value: &str) -> &str {
    match value {
        "png" => "PNG",
        "jpeg" => "JPEG",
        "webp" => "WebP",
        "jxl" => "JPEG XL",
        other => other,
    }
}

/// Auto-refresh interval label parts: `0` is disabled; known
/// minute counts show as minutes at 30 and hours above; other
/// values fall through to the plain display (`None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshIntervalLabel {
    Disabled,
    Minutes(i64),
    Hours(i64),
}

pub fn refresh_interval_label(value: &str) -> Option<RefreshIntervalLabel> {
    if value == "0" {
        return Some(RefreshIntervalLabel::Disabled);
    }
    let minutes = value.parse::<f64>().ok()? / 60000.0;
    if [30.0, 60.0, 120.0, 240.0, 360.0, 480.0].contains(&minutes) {
        if minutes == 30.0 {
            Some(RefreshIntervalLabel::Minutes(30))
        } else {
            Some(RefreshIntervalLabel::Hours((minutes / 60.0) as i64))
        }
    } else {
        None
    }
}

/// Clear-prompt handling: only the `clear` option clears, and a
/// second choice while clearing is ignored (a null dismissal
/// still closes). Returns whether to start clearing.
pub fn should_start_clearing(clearing: bool, option: Option<&str>) -> bool {
    !(clearing && option.is_some()) && option == Some("clear")
}

/// Whether the prompt closes without clearing.
pub fn clear_prompt_closes(clearing: bool, option: Option<&str>) -> bool {
    !(clearing && option.is_some()) && option != Some("clear")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_picks_the_widest_label_that_fits() {
        assert_eq!(action_layout(200.0, 180.0, 60.0), ActionLayout::Full);
        assert_eq!(action_layout(180.0, 180.0, 60.0), ActionLayout::Full);
        assert_eq!(action_layout(100.0, 180.0, 60.0), ActionLayout::Compact);
        assert_eq!(action_layout(50.0, 180.0, 60.0), ActionLayout::Stacked);
        assert_eq!(available_label_width(600.0, 200.0, 150.0), 250.0);
        assert_eq!(
            clear_label_key(ActionLayout::Compact),
            "Tab Organizer.Clear"
        );
        assert_eq!(
            clear_label_key(ActionLayout::Stacked),
            "Settings.Sync Settings.Clear Activity"
        );
    }

    #[test]
    fn body_and_disclosure_states() {
        assert_eq!(activity_body(true, true, 5), ActivityBody::Loading);
        assert_eq!(activity_body(false, true, 5), ActivityBody::Error);
        assert_eq!(activity_body(false, false, 0), ActivityBody::Empty);
        assert_eq!(activity_body(false, false, 2), ActivityBody::List);
        assert!(has_hidden_entries(false, 4));
        assert!(!has_hidden_entries(true, 4));
        assert!(!has_hidden_entries(false, 3));
        assert!(disclosure_visible(false, 4));
        assert!(!disclosure_visible(true, 4));
        assert_eq!(visible_entry_count(false, 10), 3);
        assert_eq!(visible_entry_count(true, 10), 10);
        assert_eq!(visible_entry_count(false, 2), 2);
        assert!(clear_disabled(false, 0));
        assert!(clear_disabled(true, 5));
        assert!(!clear_disabled(false, 5));
        assert!(refresh_disabled(true));
        assert!(!refresh_disabled(false));
    }

    #[test]
    fn label_tables_resolve() {
        assert_eq!(
            collection_label_key("profiles"),
            Some("Settings.Sync Settings.Profiles")
        );
        assert_eq!(collection_label_key("history"), None);
        assert_eq!(
            detail_label_key("dailyVideoLimit"),
            Some("Channel.Videos per day")
        );
        assert_eq!(detail_label_key("unknown"), None);
        assert_eq!(feed_type_label_key("shorts"), Some("Global.Shorts"));
        assert_eq!(feed_type_label_key("clips"), None);
        assert!(detail_label_applies(
            Some("subscriptionChannelSettings"),
            false
        ));
        assert!(detail_label_applies(Some("playlistPreferences"), true));
        assert!(!detail_label_applies(Some("volume"), false));
        assert_eq!(
            caption_detail_label_key("Text Color"),
            "Settings.Player Settings.Caption Appearance.Text Color"
        );
    }

    #[test]
    fn entry_value_message_and_icon() {
        assert!(entry_has_value(Some("volume"), None, true, false));
        assert!(!entry_has_value(None, None, true, false));
        // Keyboard shortcuts need their detail to show a value.
        assert!(!entry_has_value(
            Some("keyboardShortcuts"),
            None,
            true,
            false
        ));
        assert!(entry_has_value(
            Some("keyboardShortcuts"),
            Some("play"),
            true,
            false
        ));
        // Null caption values and thresholds still count.
        assert!(entry_has_value(
            Some("defaultCaptionSettings"),
            Some("Text Opacity"),
            false,
            true
        ));
        assert!(entry_has_value(
            Some("playlistPreferences"),
            Some("removeWatchedVideosThreshold"),
            false,
            true
        ));
        assert!(!entry_has_value(Some("volume"), None, false, true));
        assert_eq!(
            entry_message_key(Some("added"), false),
            "Settings.Sync Settings.Item Added"
        );
        assert_eq!(
            entry_message_key(None, true),
            "Settings.Sync Settings.Setting Changed"
        );
        assert_eq!(
            entry_message_key(Some("updated"), false),
            "Settings.Sync Settings.Item Updated"
        );
        assert_eq!(entry_icon(Some("removed"), false), "minus");
        assert_eq!(entry_icon(Some("renamed"), true), "pencil");
        assert_eq!(entry_icon(None, true), "sliders");
        assert_eq!(entry_icon(None, false), "arrows-rotate");
    }

    #[test]
    fn setting_text_and_item_joining() {
        assert!(item_joins_labels(Some("volume"), None, true));
        assert!(!item_joins_labels(
            Some("customThemes"),
            Some("added"),
            true
        ));
        assert!(item_joins_labels(
            Some("customThemes"),
            Some("updated"),
            true
        ));
        assert!(!item_joins_labels(None, Some("added"), true));
        assert_eq!(
            entry_setting(Some("Playlist"), "Labels", None, Some("k"), None, None),
            "Playlist"
        );
        assert_eq!(
            entry_setting(None, "Volume", None, Some("volume"), None, None),
            "Volume"
        );
        // Unkeyed updates append the item to the labels.
        assert_eq!(
            entry_setting(
                None,
                "Playlists",
                Some("updated"),
                None,
                Some("Mix"),
                Some("playlists")
            ),
            "Playlists · Mix"
        );
        // No labels at all falls back to the raw key or collection.
        assert_eq!(
            entry_setting(None, "", None, Some("volume"), None, None),
            "volume"
        );
        assert_eq!(
            entry_setting(None, "", None, None, None, Some("history")),
            "history"
        );
    }

    #[test]
    fn value_display_decisions_follow_source_order() {
        assert_eq!(
            value_display(Some("keyboardShortcuts"), Some("play"), Some("Space")),
            ValueDisplay::Shortcut
        );
        assert_eq!(
            value_display(
                Some("subscriptionChannelSettings"),
                Some("feedTypes"),
                Some("videos")
            ),
            ValueDisplay::FeedTypes
        );
        assert_eq!(
            value_display(None, Some("removeWatchedVideosThreshold"), None),
            ValueDisplay::Threshold
        );
        assert_eq!(
            value_display(Some("defaultCaptionSettings"), Some("Font Size"), None),
            ValueDisplay::CaptionPercent
        );
        assert_eq!(
            value_display(
                Some("defaultCaptionSettings"),
                Some("Text Color"),
                Some("#fff")
            ),
            ValueDisplay::CaptionColor
        );
        assert_eq!(
            value_display(Some("statsWeekStartsOn"), None, Some("1")),
            ValueDisplay::Weekday
        );
        assert_eq!(
            value_display(Some("statsWeekStartsOn"), None, Some("7")),
            ValueDisplay::Plain
        );
        assert_eq!(
            value_display(Some("screenshotFormat"), None, Some("png")),
            ValueDisplay::ScreenshotFormat
        );
        assert_eq!(
            value_display(Some("baseTheme"), None, Some("custom:abc")),
            ValueDisplay::CustomThemeName
        );
        assert_eq!(
            value_display(Some("baseTheme"), None, Some("dark")),
            ValueDisplay::Plain
        );
        assert_eq!(caption_percent(0.75), 75);
        assert_eq!(screenshot_format_name("jxl"), "JPEG XL");
        assert_eq!(screenshot_format_name("gif"), "gif");
    }

    #[test]
    fn refresh_interval_and_clear_rules() {
        assert_eq!(
            refresh_interval_label("0"),
            Some(RefreshIntervalLabel::Disabled)
        );
        assert_eq!(
            refresh_interval_label("1800000"),
            Some(RefreshIntervalLabel::Minutes(30))
        );
        assert_eq!(
            refresh_interval_label("7200000"),
            Some(RefreshIntervalLabel::Hours(2))
        );
        assert_eq!(refresh_interval_label("900000"), None);
        assert!(should_start_clearing(false, Some("clear")));
        assert!(!should_start_clearing(true, Some("clear")));
        assert!(!should_start_clearing(false, Some("cancel")));
        assert!(clear_prompt_closes(false, Some("cancel")));
        assert!(clear_prompt_closes(false, None));
        assert!(!clear_prompt_closes(true, Some("cancel")));
    }
}
