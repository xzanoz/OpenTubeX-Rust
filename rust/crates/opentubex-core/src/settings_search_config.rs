//! Pure configuration of `src/renderer/helpers/settings-search-config.js`.
//!
//! Caller boundary: walking locale messages, matching search text,
//! highlighting controls and opening subpages stay with the caller. This
//! module carries the source/key tables and lookups over them; the
//! select-group label lists stay with the caller for now.

pub const GENERAL_BEHAVIOR_TAB_KEYS: &[&str] = &[
    "Auto Load Comments",
    "Auto Load Next Page",
    "Autoplay Comment Animations",
    "Check for Updates",
    "Confirm Before",
    "Confirmation Options",
    "Default Landing Page",
    "Haptic Feedback",
    "Ignore System Haptics Setting",
    "Open Profile List First",
    "Platforms You Use",
    "Share Menu Playlist",
    "Startup Behavior",
    "Swipe to refresh",
    "System Tray",
    "Taskbar Media Buttons",
];
pub const GENERAL_TABS_TAB_KEYS: &[&str] = &[
    "Close Window With Last Tab",
    "Enable Tabs",
    "New Tab Position",
    "Open Deep Links In New Window",
    "Switch to New Tabs",
    "Tab Close Focus",
];
pub const GENERAL_NOTIFICATIONS_TAB_KEYS: &[&str] =
    &["Notifications", "Reply Notifications", "Watched Comments"];
pub const GENERAL_LANGUAGE_TAB_KEYS: &[&str] = &[
    "Avoid translation",
    "Comment Translation",
    "Content Language",
    "Date Format",
    "Time Format",
    "Locale Preference",
    "Region for Trending",
    "Use AI Translation Completions",
];
pub const GENERAL_APPEARANCE_KEYS: &[&str] = &[
    "Data Saver Thumbnails",
    "Extra Thumbnail Action Button",
    "Grid Columns",
    "Link Underlines",
    "Mobile Layout",
    "Navigation",
    "Playlist View Type",
    "Reduced Motion",
    "Thumbnail Previews",
    "Show Video Menu Button",
    "Show Queue Menu Buttons",
    "Show Watch Playlist Menu Buttons",
    "Thumbnail Preference",
    "Thumbnail Swipe Gestures",
    "Title Lines",
    "Video View Type",
];
pub const GENERAL_PRIVACY_KEYS: &[&str] = &[
    "Enable Search Suggestions",
    "External Link Handling",
    "Remember Tab Navigation History",
];
pub const GENERAL_PROVIDER_KEYS: &[&str] = &[
    "Always Use Backup Media Server",
    "Automatically switch stream extraction methods",
    "Built-in Streams",
    "Clear Default Instance",
    "Current instance will be randomized on startup",
    "Current Invidious Instance",
    "Fallback to Non-Preferred Backend on Failure",
    "No default instance has been set",
    "Preferred API Backend",
    "Set Current Instance as Default",
    "Stream Extraction Method",
    "The currently set default instance is {instance}",
    "View all Invidious instance information",
    "Yattee Server",
];
pub const SCHEDULED_BACKUP_KEYS: &[&str] = &[
    "Scheduled backups",
    "Choose backup folder",
    "Enable scheduled backups",
    "Backup frequency",
    "Backups to keep",
];
pub const PRIVACY_STORAGE_KEYS: &[&str] = &[
    "Cache Video Metadata",
    "Cache Video Metadata Tooltip",
    "Clear Search History and Cache",
    "Clear Video Metadata Cache",
    "Remove Watch History",
    "Remove All Subscriptions / Profiles",
    "Remove All Playlists",
];
pub const DATA_STORAGE_KEYS: &[&str] = &["Profile Directory", "Open Profile Directory"];
pub const THEME_GALLERY_KEYS: &[&str] = &[
    "Base Theme",
    "Light Theme",
    "Dark Theme",
    "Main Color Theme",
    "Secondary Color Theme",
    "Material Accent Color",
    "Tally Accent Color",
    "Material Wallpaper Colors",
    "Material System Accent Color",
    "Custom Theme",
];
pub const THEME_TAB_KEYS: &[&str] = &[
    "Theme Settings",
    "Theme and Colors",
    "Icon Pack",
    "Font",
    "Font Size",
];
pub const NAVIGATION_TAB_THEME_KEYS: &[&str] = &[
    "Expand Side Bar by Default",
    "Hide Side Bar Labels",
    "Hide Side Bar on Watch Pages",
    "Hide OpenTubeX Header Logo",
    "Move Downloads to App Header",
    "Move Settings to App Header",
    "Always Show Mobile Search Bar",
    "Visible Search Suggestions",
];
pub const VIDEO_LISTS_TAB_THEME_KEYS: &[&str] = &["Thumbnail Size", "Playlist Thumbnail Size"];
pub const PLAYER_CONTROLS_TAB_THEME_KEYS: &[&str] =
    &["Use Grid Player Menu", "Frosted Glass Player UI"];
pub const LAYOUT_TAB_GENERAL_KEYS: &[&str] =
    &["Link Underlines", "Mobile Layout", "Reduced Motion"];
pub const GENERAL_TABS_TAB_THEME_KEYS: &[&str] = &[
    "Load Missing Tab Icons",
    "Show New Tab Button Next to Tabs",
    "Show Tab Icons",
    "Show Tab Previews",
    "Switch Tabs on Mouse Release",
    "Tab Layout",
    "Tab Loading Indicator",
    "Tab Width",
    "Toggle Playback With Tab Icon",
    "Vertical Tab Height",
];
pub const GENERAL_NOTIFICATIONS_TAB_THEME_KEYS: &[&str] = &[
    "Only Show Important Notifications",
    "Show Progress as Notification",
    "Show Toast Timeout Indicator",
    "Toast Position",
];
pub const GENERAL_NOTIFICATIONS_TAB_SUBSCRIPTION_PATHS: &[&str] = &[
    "Notify About New Uploads",
    "Notify About Inactive Channels",
    "Platforms.Notify When Live",
];
pub const PLAYER_CONTROLS_TAB_KEYS: &[&str] = &[
    "Display Play Button In Video Player",
    "Double-Tap the Sides to Skip",
    "Double-Tap With Two Fingers to Skip Chapters",
    "Enable DLNA Casting",
    "Enable FCast",
    "Enable Google Cast",
    "Enable Skip Silence by Default",
    "Enable Video Zoom",
    "Lights Off",
    "Mirror Video",
    "Mono Audio",
    "Navigation Keys Follow Focus",
    "Scroll Playback Rate Over Video Player",
    "Scroll Volume Over Video Player",
    "Show Swipe to Seek Preview",
    "Skip by Scrolling Over Video Player",
    "Skip Silence",
    "Swipe Gestures",
    "Swipe Left or Right to Seek in Fullscreen",
    "Swipe Up or Down to Enter or Exit Fullscreen",
];
pub const PLAYER_VIEWING_TAB_KEYS: &[&str] = &[
    "Auto Picture in Picture",
    "Default Viewing Mode",
    "Enter Fullscreen on Display Rotate",
    "Ignore System Rotation Lock for Fullscreen",
    "Keep Player Visible When Scrolling",
    "Keep Player Visible When Scrolling Tooltip",
    "Keep Playing After Leaving Video",
    "Keep Status Bar Hidden in Fullscreen",
    "Rotate Wide Videos to Landscape in Fullscreen",
    "Screenshot",
    "Timestamp Notes",
];
pub const PLAYER_INTERFACE_KEYS: &[&str] = &[
    "Playing Interface Hide Delay",
    "Paused Interface Hide Delay",
    "Show Player Controls",
    "Show Video Title",
    "Show Bottom Right Actions Dock",
];
pub const VIDEO_LISTS_TAB_DISTRACTION_KEYS: &[&str] = &[
    "Display Titles Without Excessive Capitalisation",
    "Shorten View Counts",
    "Show Watch Dates",
];
pub const QUICK_PLAYBACK_SPEED_SUBPAGE_KEYS: &[&str] = &[
    "Quick Playback Speed Bar Manager",
    "Add Playback Speed",
    "Reset Quick Playback Speed Bar",
];
pub const QUICK_PLAYBACK_SPEED_ITEM_KEYS: &[&str] = &[
    "Edit Playback Speed Name",
    "Reorder Playback Speed",
    "Playback Speed",
];
pub const SPONSORBLOCK_CATEGORY_KEYS: &[&str] = &[
    "Segment Categories",
    "Skip Options",
    "Category Color",
    "Custom Color",
    "Color Palette",
    "Color Palettes",
    "Category Descriptions",
];
pub const YT_DLP_STREAMING_KEYS: &[&str] = &[
    "yt-dlp Streaming",
    "Parallel Segment Loading",
    "Upcoming Videos to Preload",
    "Concurrent Preloads",
    "Ask Before Preloading Large Playlists",
];
pub const GENERAL_BEHAVIOR_SECTION_KEYS: &[&str] = &["Startup", "Browsing", "System"];
pub const GENERAL_NOTIFICATIONS_SECTION_KEYS: &[&str] = &[
    "System Notifications",
    "In-App Notifications",
    "Notify About",
];
pub const GENERAL_LANGUAGE_SECTION_KEYS: &[&str] = &["Language and Region"];
pub const GENERAL_SECTION_TABS: &[(&str, &[&str])] = &[
    ("behavior", &["Startup", "Browsing", "System"]),
    (
        "notifications",
        &[
            "System Notifications",
            "In-App Notifications",
            "Notify About",
        ],
    ),
    ("language", &["Language and Region"]),
];
pub const INLINE_INCLUDE_0: &[&str] = &[
    "Automatically unload tabs",
    "Memory threshold",
    "Tabs to unload",
];
pub const INLINE_INCLUDE_1: &[&str] = &["General Settings"];
pub const INLINE_EXCLUDE_2: &[&str] = &["Sections"];
/// Spread into INLINE_EXCLUDE_2 in the source: THEME_GALLERY_KEYS, THEME_TAB_KEYS, NAVIGATION_TAB_THEME_KEYS, VIDEO_LISTS_TAB_THEME_KEYS, PLAYER_CONTROLS_TAB_THEME_KEYS, GENERAL_TABS_TAB_THEME_KEYS, GENERAL_NOTIFICATIONS_TAB_THEME_KEYS.
pub const INLINE_EXCLUDE_2_SPREADS: &[&[&str]] = &[
    THEME_GALLERY_KEYS,
    THEME_TAB_KEYS,
    NAVIGATION_TAB_THEME_KEYS,
    VIDEO_LISTS_TAB_THEME_KEYS,
    PLAYER_CONTROLS_TAB_THEME_KEYS,
    GENERAL_TABS_TAB_THEME_KEYS,
    GENERAL_NOTIFICATIONS_TAB_THEME_KEYS,
];
pub const INLINE_EXCLUDE_3: &[&str] = &["Navigation"];
/// Spread into INLINE_EXCLUDE_3 in the source: LAYOUT_TAB_GENERAL_KEYS.
pub const INLINE_EXCLUDE_3_SPREADS: &[&[&str]] = &[LAYOUT_TAB_GENERAL_KEYS];
pub const INLINE_INCLUDE_4: &[&str] = &["Per-Page View Types"];
pub const INLINE_INCLUDE_5: &[&str] = &[
    "Navigation",
    "Customize Navigation",
    "Show Active Subscriptions",
    "Add Item",
    "Hide Navigation Bar On Scroll",
    "Navigation Bar Labels",
    "Floating Navigation Bar",
    "Phone History Buttons",
];
pub const INLINE_INCLUDE_6: &[&str] =
    &["Quick Settings", "Customize Quick Settings", "Add Setting"];
pub const INLINE_INCLUDE_7: &[&str] = &["Player Controls"];
pub const INLINE_EXCLUDE_8: &[&str] = &[
    "Proxy Videos Through Invidious",
    "Sections",
    "Caption Appearance",
    "Player Controls",
    "Display Play Button In Video Player",
    "Voice-over Translation",
];
/// Spread into INLINE_EXCLUDE_8 in the source: PLAYER_CONTROLS_TAB_KEYS, PLAYER_VIEWING_TAB_KEYS, QUICK_PLAYBACK_SPEED_SUBPAGE_KEYS, QUICK_PLAYBACK_SPEED_ITEM_KEYS, YT_DLP_STREAMING_KEYS.
pub const INLINE_EXCLUDE_8_SPREADS: &[&[&str]] = &[
    PLAYER_CONTROLS_TAB_KEYS,
    PLAYER_VIEWING_TAB_KEYS,
    QUICK_PLAYBACK_SPEED_SUBPAGE_KEYS,
    QUICK_PLAYBACK_SPEED_ITEM_KEYS,
    YT_DLP_STREAMING_KEYS,
];
pub const INLINE_EXCLUDE_9: &[&str] = &["Display Play Button In Video Player"];
pub const INLINE_INCLUDE_10: &[&str] = &["Seek Bar Filmstrip", "Center Play Button"];
pub const INLINE_INCLUDE_11: &[&str] =
    &["Volume Boost", "Music Mode", "Hide Video", "Rotate Video"];
pub const INLINE_INCLUDE_12: &[&str] = &["Customize Player"];
pub const INLINE_INCLUDE_13: &[&str] = &["Title", "Customize"];
pub const INLINE_INCLUDE_14: &[&str] = &["Title", "Customize", "Add Action", "Quick Bookmark"];
pub const INLINE_INCLUDE_15: &[&str] = &["Title", "Customize", "Add Button"];
pub const INLINE_INCLUDE_16: &[&str] = &["Title", "Customize"];
pub const INLINE_INCLUDE_17: &[&str] = &["Import channel playback speeds"];
pub const INLINE_INCLUDE_18: &[&str] = &["Automatic Downloads"];
pub const INLINE_EXCLUDE_19: &[&str] = &[
    "Hide Active Subscriptions",
    "Digital Wellbeing",
    " short names; search lists their switches",
    "Chips",
];
/// Spread into INLINE_EXCLUDE_19 in the source: PLAYER_INTERFACE_KEYS, VIDEO_LISTS_TAB_DISTRACTION_KEYS.
pub const INLINE_EXCLUDE_19_SPREADS: &[&[&str]] =
    &[PLAYER_INTERFACE_KEYS, VIDEO_LISTS_TAB_DISTRACTION_KEYS];
pub const INLINE_INCLUDE_20: &[&str] = &["Digital Wellbeing"];
pub const INLINE_INCLUDE_21: &[&str] = &["Voice-over Translation"];
pub const INLINE_EXCLUDE_22: &[&str] = &[];
/// Spread into INLINE_EXCLUDE_22 in the source: DATA_STORAGE_KEYS, SCHEDULED_BACKUP_KEYS.
pub const INLINE_EXCLUDE_22_SPREADS: &[&[&str]] = &[DATA_STORAGE_KEYS, SCHEDULED_BACKUP_KEYS];
pub const INLINE_INCLUDE_23: &[&str] = &[
    "YouTube Account Settings",
    "Sign In",
    "Sign Out",
    "Sync Subscriptions",
    "Sync Playlists",
    "YouTube Watch History",
    "Add to YouTube Watch History",
    "Import Watch History",
    "Show Ratings From YouTube",
    "Watch Posted Comments",
    "Play With Account",
];
pub const INLINE_INCLUDE_24: &[&str] = &[
    "Twitch Account Settings",
    "Sign In",
    "Sign Out",
    "Sync Follows",
    "Earn Channel Points",
];
pub const INLINE_INCLUDE_25: &[&str] = &["Proxy Videos Through Invidious"];
pub const INLINE_EXCLUDE_26: &[&str] = &["Managed Tool Errors"];
pub const INLINE_INCLUDE_27: &[&str] = &[
    "Diagnostics",
    "Enable Logging",
    "Copy Report",
    "Save Report",
    "Clear Log",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub section: &'static str,
    pub kind: &'static str,
    pub key: &'static str,
    pub tab: Option<&'static str>,
    pub subpage: Option<&'static str>,
    /// Keys shown from this source; `None` means all of them.
    pub include: Option<&'static [&'static str]>,
    pub exclude: Option<&'static [&'static str]>,
    pub electron_only: bool,
    pub capacitor_supported: bool,
}
pub const SECTIONS: [&str; 11] = [
    "general",
    "appearance",
    "playback",
    "subscriptions",
    "download",
    "focus",
    "add-ons",
    "privacy",
    "data",
    "sync",
    "advanced",
];
pub const SOURCES: &[Source] = &[
    Source {
        section: "general",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("behavior"),
        subpage: None,
        include: Some(GENERAL_BEHAVIOR_TAB_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "context-menu-search",
        key: "Settings.Context Menu Search Settings",
        tab: Some("behavior"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("tabs"),
        subpage: None,
        include: Some(GENERAL_TABS_TAB_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("tabs"),
        subpage: None,
        include: Some(GENERAL_TABS_TAB_THEME_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "tab-unloading",
        key: "Settings.Tab Unloading",
        tab: Some("tabs"),
        subpage: None,
        include: Some(INLINE_INCLUDE_0),
        exclude: None,
        electron_only: true,
        capacitor_supported: true,
    },
    Source {
        section: "general",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("notifications"),
        subpage: None,
        include: Some(GENERAL_NOTIFICATIONS_TAB_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("notifications"),
        subpage: None,
        include: Some(GENERAL_NOTIFICATIONS_TAB_THEME_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "subscription",
        key: "Settings.Subscription Settings",
        tab: Some("notifications"),
        subpage: None,
        include: Some(GENERAL_NOTIFICATIONS_TAB_SUBSCRIPTION_PATHS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("language"),
        subpage: None,
        include: Some(GENERAL_LANGUAGE_TAB_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "general",
        key: "Settings.General Settings",
        tab: None,
        subpage: None,
        include: Some(INLINE_INCLUDE_1),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "general-sections",
        key: "Settings.General Settings.Sections",
        tab: Some("behavior"),
        subpage: None,
        include: Some(GENERAL_BEHAVIOR_SECTION_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "general-sections",
        key: "Settings.General Settings.Sections",
        tab: Some("notifications"),
        subpage: None,
        include: Some(GENERAL_NOTIFICATIONS_SECTION_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "general",
        kind: "general-sections",
        key: "Settings.General Settings.Sections",
        tab: Some("language"),
        subpage: None,
        include: Some(GENERAL_LANGUAGE_SECTION_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("theme"),
        subpage: None,
        include: Some(THEME_TAB_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("layout"),
        subpage: None,
        include: None,
        exclude: Some(INLINE_EXCLUDE_2),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("navigation"),
        subpage: None,
        include: Some(NAVIGATION_TAB_THEME_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("video-lists"),
        subpage: None,
        include: Some(VIDEO_LISTS_TAB_THEME_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("theme"),
        subpage: Some("theme"),
        include: Some(THEME_GALLERY_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("layout"),
        subpage: None,
        include: Some(LAYOUT_TAB_GENERAL_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("video-lists"),
        subpage: None,
        include: Some(GENERAL_APPEARANCE_KEYS),
        exclude: Some(INLINE_EXCLUDE_3),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "distraction",
        key: "Settings.Distraction Free Settings",
        tab: Some("video-lists"),
        subpage: None,
        include: Some(VIDEO_LISTS_TAB_DISTRACTION_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "page-view-types",
        key: "Settings.General Settings.Video View Type",
        tab: Some("video-lists"),
        subpage: Some("page-view-types"),
        include: Some(INLINE_INCLUDE_4),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "navigation",
        key: "Settings.General Settings.Navigation",
        tab: Some("navigation"),
        subpage: Some("customize-navigation"),
        include: Some(INLINE_INCLUDE_5),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "appearance",
        kind: "quick-settings",
        key: "Settings.Quick Settings",
        tab: Some("navigation"),
        subpage: Some("customize-quick-settings"),
        include: Some(INLINE_INCLUDE_6),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player-sections",
        key: "Settings.Player Settings.Sections",
        tab: Some("controls"),
        subpage: None,
        include: Some(INLINE_INCLUDE_7),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player",
        key: "Settings.Player Settings",
        tab: Some("playback"),
        subpage: None,
        include: None,
        exclude: Some(INLINE_EXCLUDE_8),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player",
        key: "Settings.Player Settings",
        tab: Some("controls"),
        subpage: None,
        include: Some(PLAYER_CONTROLS_TAB_KEYS),
        exclude: Some(INLINE_EXCLUDE_9),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player",
        key: "Settings.Player Settings",
        tab: Some("viewing"),
        subpage: None,
        include: Some(PLAYER_VIEWING_TAB_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player-controls",
        key: "Settings.Player Settings.Player Controls",
        tab: Some("controls"),
        subpage: None,
        include: Some(INLINE_INCLUDE_10),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player-control-labels",
        key: "Video.Player",
        tab: Some("controls"),
        subpage: None,
        include: Some(INLINE_INCLUDE_11),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "theme",
        key: "Settings.Theme Settings",
        tab: Some("controls"),
        subpage: None,
        include: Some(PLAYER_CONTROLS_TAB_THEME_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "interface-customizer",
        key: "Settings.Interface Customizer",
        tab: Some("controls"),
        subpage: Some("customize-player"),
        include: Some(INLINE_INCLUDE_12),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "control-bar",
        key: "Settings.Control Bar",
        tab: Some("controls"),
        subpage: Some("customize-player"),
        include: Some(INLINE_INCLUDE_13),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "fullscreen-actions",
        key: "Settings.Fullscreen Actions",
        tab: Some("controls"),
        subpage: Some("customize-player"),
        include: Some(INLINE_INCLUDE_14),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "mini-player-controls",
        key: "Settings.Mini Player Controls",
        tab: Some("controls"),
        subpage: Some("customize-player"),
        include: Some(INLINE_INCLUDE_15),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "player",
        key: "Settings.Player Settings",
        tab: Some("playback"),
        subpage: Some("quick-playback-speed"),
        include: Some(QUICK_PLAYBACK_SPEED_SUBPAGE_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "distraction",
        key: "Settings.Distraction Free Settings",
        tab: Some("viewing"),
        subpage: None,
        include: Some(PLAYER_INTERFACE_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "playback",
        kind: "caption-appearance",
        key: "Settings.Player Settings.Caption Appearance",
        tab: Some("captions"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "subscriptions",
        kind: "subscription",
        key: "Settings.Subscription Settings",
        tab: Some("feeds"),
        subpage: None,
        include: None,
        exclude: Some(GENERAL_NOTIFICATIONS_TAB_SUBSCRIPTION_PATHS),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "subscriptions",
        kind: "subscription-tabs",
        key: "Settings.Subscription Tabs",
        tab: Some("feeds"),
        subpage: Some("customize-subscription-tabs"),
        include: Some(INLINE_INCLUDE_16),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "subscriptions",
        kind: "channel",
        key: "Settings.Channel Settings",
        tab: Some("channels"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "subscriptions",
        kind: "channel-speed-import",
        key: "Settings.Data Settings",
        tab: Some("channels"),
        subpage: None,
        include: Some(INLINE_INCLUDE_17),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "download",
        kind: "download",
        key: "Settings.Download Settings",
        tab: None,
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "download",
        kind: "automatic-downloads",
        key: "Settings.Download Settings",
        tab: None,
        subpage: Some("automatic-downloads"),
        include: Some(INLINE_INCLUDE_18),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "download",
        kind: "thumbnail-saving",
        key: "Settings.Thumbnail Saving",
        tab: None,
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "focus",
        kind: "distraction",
        key: "Settings.Distraction Free Settings",
        tab: Some("distraction"),
        subpage: None,
        include: None,
        exclude: Some(INLINE_EXCLUDE_19),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "focus",
        kind: "digital-wellbeing",
        key: "Settings.Distraction Free Settings.Digital Wellbeing",
        tab: Some("wellbeing"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "focus",
        kind: "digital-wellbeing-heading",
        key: "Settings.Distraction Free Settings.Sections",
        tab: Some("wellbeing"),
        subpage: None,
        include: Some(INLINE_INCLUDE_20),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "focus",
        kind: "parental-control",
        key: "Settings.Parental Control Settings",
        tab: Some("parental"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "add-ons",
        kind: "sponsor-block",
        key: "Settings.SponsorBlock Settings",
        tab: None,
        subpage: None,
        include: None,
        exclude: Some(SPONSORBLOCK_CATEGORY_KEYS),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "add-ons",
        kind: "sponsor-block",
        key: "Settings.SponsorBlock Settings",
        tab: None,
        subpage: Some("sponsorblock-categories"),
        include: Some(SPONSORBLOCK_CATEGORY_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "add-ons",
        kind: "return-youtube-dislike",
        key: "Settings.Return YouTube Dislike Settings",
        tab: None,
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "add-ons",
        kind: "ai-slop-list",
        key: "Settings.AiSList Settings",
        tab: None,
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "add-ons",
        kind: "player",
        key: "Settings.Player Settings",
        tab: None,
        subpage: None,
        include: Some(INLINE_INCLUDE_21),
        exclude: None,
        electron_only: true,
        capacitor_supported: true,
    },
    Source {
        section: "privacy",
        kind: "privacy",
        key: "Settings.Privacy Settings",
        tab: None,
        subpage: None,
        include: None,
        exclude: Some(PRIVACY_STORAGE_KEYS),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "privacy",
        kind: "general",
        key: "Settings.General Settings",
        tab: None,
        subpage: None,
        include: Some(GENERAL_PRIVACY_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "data",
        kind: "data",
        key: "Settings.Data Settings",
        tab: Some("data"),
        subpage: None,
        include: None,
        exclude: Some(INLINE_EXCLUDE_22),
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "data",
        kind: "data",
        key: "Settings.Data Settings",
        tab: Some("data"),
        subpage: None,
        include: Some(SCHEDULED_BACKUP_KEYS),
        exclude: None,
        electron_only: true,
        capacitor_supported: false,
    },
    Source {
        section: "data",
        kind: "storage",
        key: "Settings.Storage Settings",
        tab: Some("storage"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "data",
        kind: "privacy",
        key: "Settings.Privacy Settings",
        tab: Some("storage"),
        subpage: None,
        include: Some(PRIVACY_STORAGE_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "data",
        kind: "data",
        key: "Settings.Data Settings",
        tab: Some("storage"),
        subpage: None,
        include: Some(DATA_STORAGE_KEYS),
        exclude: None,
        electron_only: true,
        capacitor_supported: false,
    },
    Source {
        section: "sync",
        kind: "sync",
        key: "Settings.Sync Settings",
        tab: Some("sync"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "sync",
        kind: "youtube-account",
        key: "Settings.YouTube Account Settings",
        tab: Some("youtube-account"),
        subpage: None,
        include: Some(INLINE_INCLUDE_23),
        exclude: None,
        electron_only: true,
        capacitor_supported: true,
    },
    Source {
        section: "sync",
        kind: "twitch-account",
        key: "Settings.Twitch Account Settings",
        tab: Some("twitch-account"),
        subpage: None,
        include: Some(INLINE_INCLUDE_24),
        exclude: None,
        electron_only: true,
        capacitor_supported: true,
    },
    Source {
        section: "advanced",
        kind: "general",
        key: "Settings.General Settings",
        tab: Some("providers"),
        subpage: None,
        include: Some(GENERAL_PROVIDER_KEYS),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "advanced",
        kind: "player",
        key: "Settings.Player Settings",
        tab: Some("providers"),
        subpage: None,
        include: Some(INLINE_INCLUDE_25),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
    Source {
        section: "advanced",
        kind: "external-player",
        key: "Settings.External Player Settings",
        tab: Some("external"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: true,
        capacitor_supported: false,
    },
    Source {
        section: "advanced",
        kind: "external-software",
        key: "Settings.External Software Settings",
        tab: Some("external"),
        subpage: None,
        include: None,
        exclude: Some(INLINE_EXCLUDE_26),
        electron_only: true,
        capacitor_supported: false,
    },
    Source {
        section: "advanced",
        kind: "yt-dlp-streaming",
        key: "Settings.Player Settings",
        tab: Some("providers"),
        subpage: None,
        include: Some(YT_DLP_STREAMING_KEYS),
        exclude: None,
        electron_only: true,
        capacitor_supported: false,
    },
    Source {
        section: "advanced",
        kind: "proxy",
        key: "Settings.Proxy Settings",
        tab: Some("providers"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: true,
        capacitor_supported: true,
    },
    Source {
        section: "advanced",
        kind: "experimental",
        key: "Settings.Experimental Settings",
        tab: Some("troubleshooting"),
        subpage: None,
        include: None,
        exclude: None,
        electron_only: true,
        capacitor_supported: false,
    },
    Source {
        section: "advanced",
        kind: "diagnostics",
        key: "Settings.Diagnostics",
        tab: Some("troubleshooting"),
        subpage: None,
        include: Some(INLINE_INCLUDE_27),
        exclude: None,
        electron_only: false,
        capacitor_supported: false,
    },
];
/// (source kind, message path, setting key) for labels whose control
/// shows a shorter label.
pub const SETTING_KEYS: &[(&str, &str, &str)] = &[
    (
        "navigation",
        "Settings.General Settings.Navigation.Hide Navigation Bar On Scroll",
        "alwaysShowNavigationBar",
    ),
    (
        "subscription",
        "Settings.Subscription Settings.Platforms.Auto Refresh Interval",
        "platformFeedAutoRefreshInterval",
    ),
    (
        "subscription",
        "Settings.Subscription Settings.RSS Feeds Auto Refresh Interval",
        "rssFeedsAutoRefreshInterval",
    ),
    (
        "subscription",
        "Settings.Subscription Settings.Videos Auto Refresh Interval",
        "subscriptionFeedAutoRefreshInterval",
    ),
    (
        "subscription",
        "Settings.Subscription Settings.Shorts Auto Refresh Interval",
        "subscriptionShortsAutoRefreshInterval",
    ),
    (
        "subscription",
        "Settings.Subscription Settings.Live Auto Refresh Interval",
        "subscriptionLiveAutoRefreshInterval",
    ),
    (
        "subscription",
        "Settings.Subscription Settings.Posts Auto Refresh Interval",
        "subscriptionPostsAutoRefreshInterval",
    ),
    (
        "player",
        "Settings.Player Settings.Mono Audio",
        "showMonoAudioToggle",
    ),
    (
        "player",
        "Settings.Player Settings.Skip Silence",
        "showSkipSilenceButton",
    ),
    (
        "player",
        "Settings.Player Settings.Enable Skip Silence by Default",
        "enableSkipSilenceByDefault",
    ),
    (
        "player",
        "Settings.Player Settings.Enable Google Cast",
        "castProtocols",
    ),
    (
        "player",
        "Settings.Player Settings.Enable FCast",
        "castProtocols",
    ),
    (
        "player",
        "Settings.Player Settings.Enable DLNA Casting",
        "castProtocols",
    ),
    (
        "player",
        "Settings.Player Settings.Lights Off",
        "showLightsOffToggle",
    ),
    (
        "player",
        "Settings.Player Settings.Mirror Video",
        "showMirrorVideoToggle",
    ),
    (
        "player-control-labels",
        "Video.Player.Volume Boost.Volume Boost",
        "showVolumeBoostToggle",
    ),
    (
        "player-control-labels",
        "Video.Player.Music Mode",
        "showMusicModeToggle",
    ),
    (
        "player-control-labels",
        "Video.Player.Hide Video",
        "showHideVideoToggle",
    ),
    (
        "player-control-labels",
        "Video.Player.Rotate Video.Rotate Video",
        "showRotateVideoMenu",
    ),
    (
        "player-controls",
        "Settings.Player Settings.Player Controls.Seek Bar Filmstrip",
        "showSeekBarFilmstrip",
    ),
    (
        "player-controls",
        "Settings.Player Settings.Player Controls.Center Play Button",
        "displayVideoPlayButton",
    ),
    (
        "general",
        "Settings.General Settings.System Tray",
        "useTrayIcon",
    ),
    (
        "distraction",
        "Settings.Distraction Free Settings.Hide Recommended Videos",
        "hideRecommendedVideos",
    ),
    (
        "distraction",
        "Settings.Distraction Free Settings.Hide Videos on Watch",
        "hideWatchedSubs",
    ),
    (
        "channel",
        "Settings.Channel Settings.Auto Save Playback Speed",
        "autoUpdateChannelPlaybackSpeeds",
    ),
    (
        "channel",
        "Settings.Channel Settings.Auto Save Video Quality",
        "autoUpdateChannelVideoQualities",
    ),
    (
        "channel",
        "Settings.Channel Settings.Auto Save Subtitles State",
        "autoUpdateChannelSubtitlesStates",
    ),
    (
        "channel",
        "Settings.Channel Settings.Auto Save Volume",
        "autoUpdateChannelVolumes",
    ),
];
pub const EXTRA_DETAILS: &[(&str, &str)] = &[
    (
        "Settings.Data Settings.Import Subscriptions",
        "Settings.Data Settings.Import subscriptions formats",
    ),
    (
        "Settings.Data Settings.Import History",
        "Settings.Data Settings.Import history formats",
    ),
    (
        "Settings.Data Settings.Import Playlists",
        "Settings.Data Settings.Import playlists formats",
    ),
    (
        "Settings.Data Settings.Import search history",
        "Settings.Data Settings.Import search history formats",
    ),
];
pub const SUBPAGE_TITLES: &[(&str, &str)] = &[
    (
        "quick-playback-speed",
        "Settings.Player Settings.Quick Playback Speed Bar Manager",
    ),
    ("theme", "Settings.Theme Settings.Theme and Colors"),
    (
        "page-view-types",
        "Settings.General Settings.Video View Type.Per-Page View Types",
    ),
    (
        "customize-navigation",
        "Settings.General Settings.Navigation.Customize Navigation",
    ),
    (
        "customize-quick-settings",
        "Settings.Quick Settings.Customize Quick Settings",
    ),
    (
        "customize-player",
        "Settings.Interface Customizer.Customize Player",
    ),
    (
        "customize-subscription-tabs",
        "Settings.Subscription Tabs.Customize",
    ),
    (
        "automatic-downloads",
        "Settings.Download Settings.Automatic Downloads",
    ),
    (
        "sponsorblock-categories",
        "Settings.SponsorBlock Settings.Segment Categories",
    ),
];
/// (source kind, message path) pairs search never lists.
pub const EXCLUDED_MESSAGE_PATHS: &[(&str, &str)] = &[
    ("distraction", "Sections.Digital Wellbeing"),
    ("distraction", "Sections.Visible While Paused"),
    ("distraction", "Hide"),
    ("distraction", "Collapsed"),
    ("distraction", "Expanded"),
    ("distraction", "Add"),
    ("distraction", "Remove"),
    ("distraction", "Sections.Side Bar"),
    ("context-menu-search", "Engine Name"),
    ("context-menu-search", "Search URL"),
    ("context-menu-search", "Add Engine"),
    ("password", "Confirm Password"),
    ("storage", "Shown Total"),
    ("storage", "Calculating"),
    ("storage", "Not Available"),
    ("storage", "In Memory"),
    ("storage", "Managed By Electron"),
    ("storage", "Included In App Data"),
    ("storage", "Clear Records"),
    ("storage", "Clear Cache"),
    ("storage", "Storage Breakdown"),
    ("storage", "Cleanup Complete"),
    ("player", "Playback Speed Name"),
    ("player", "Use Automatic Playback Speed Name"),
    (
        "sponsor-block",
        "Generated SponsorBlock User ID Copy Button",
    ),
    ("subscription", "Auto Refresh Interval"),
    ("subscription", "To"),
    ("caption-appearance", "Application Language"),
    ("caption-appearance", "Default"),
    ("external-software", "Download yt-dlp"),
    ("external-software", "Update yt-dlp"),
    ("external-software", "Downloading yt-dlp"),
    ("external-software", "Download FFmpeg"),
    ("external-software", "Update FFmpeg"),
    ("external-software", "Downloading FFmpeg"),
    ("external-software", "Download FFmpeg and FFprobe"),
    ("external-software", "Update FFmpeg and FFprobe"),
    ("external-software", "Downloading FFmpeg and FFprobe"),
    ("external-software", "Select Browser"),
];

pub fn sources_for_section(section: &str) -> Vec<&'static Source> {
    SOURCES
        .iter()
        .filter(|source| source.section == section)
        .collect()
}
/// Electron-only sources hide elsewhere unless Capacitor supports them.
pub fn source_visible(source: &Source, electron: bool, capacitor: bool) -> bool {
    !source.electron_only || electron || (capacitor && source.capacitor_supported)
}
/// Whether a message key passes a source's include/exclude sets. Spread
/// sets named beside an inline set are checked by the caller.
pub fn source_includes(source: &Source, message_key: &str) -> bool {
    source
        .include
        .is_none_or(|keys| keys.contains(&message_key))
        && source
            .exclude
            .is_none_or(|keys| !keys.contains(&message_key))
}
pub fn setting_key(kind: &str, message_path: &str) -> Option<&'static str> {
    SETTING_KEYS
        .iter()
        .find(|(k, path, _)| *k == kind && *path == message_path)
        .map(|(_, _, key)| *key)
}
pub fn extra_detail(message_key: &str) -> Option<&'static str> {
    EXTRA_DETAILS
        .iter()
        .find(|(key, _)| *key == message_key)
        .map(|(_, detail)| *detail)
}
pub fn subpage_title(subpage: &str) -> Option<&'static str> {
    SUBPAGE_TITLES
        .iter()
        .find(|(name, _)| *name == subpage)
        .map(|(_, title)| *title)
}
pub fn is_excluded_message_path(kind: &str, message_path: &str) -> bool {
    EXCLUDED_MESSAGE_PATHS.contains(&(kind, message_path))
}
/// General tab showing a General Settings key, if it is tab-scoped.
pub fn general_tab_for_key(key: &str) -> Option<&'static str> {
    [
        ("behavior", GENERAL_BEHAVIOR_TAB_KEYS),
        ("tabs", GENERAL_TABS_TAB_KEYS),
        ("notifications", GENERAL_NOTIFICATIONS_TAB_KEYS),
        ("language", GENERAL_LANGUAGE_TAB_KEYS),
    ]
    .into_iter()
    .find(|(_, keys)| keys.contains(&key))
    .map(|(tab, _)| tab)
}
/// General tab whose section headings include a heading.
pub fn general_section_tab(heading: &str) -> Option<&'static str> {
    GENERAL_SECTION_TABS
        .iter()
        .find(|(_, headings)| headings.contains(&heading))
        .map(|(tab, _)| *tab)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_table_shape() {
        assert_eq!(SOURCES.len(), 72);
        assert_eq!(sources_for_section("general").len(), 13);
        assert_eq!(sources_for_section("playback").len(), 14);
        assert!(sources_for_section("nope").is_empty());
        let theme_gallery = SOURCES
            .iter()
            .find(|source| source.subpage == Some("theme"))
            .unwrap();
        assert_eq!(theme_gallery.section, "appearance");
        assert!(source_includes(theme_gallery, "Base Theme"));
        assert!(!source_includes(theme_gallery, "Font"));
    }

    #[test]
    fn platform_visibility() {
        let tab_unloading = SOURCES.iter().find(|s| s.kind == "tab-unloading").unwrap();
        assert!(source_visible(tab_unloading, true, false));
        assert!(source_visible(tab_unloading, false, true));
        assert!(!source_visible(tab_unloading, false, false));
        let external = SOURCES
            .iter()
            .find(|s| s.kind == "external-player")
            .unwrap();
        assert!(!source_visible(external, false, true));
        let plain = SOURCES.iter().find(|s| s.kind == "channel").unwrap();
        assert!(source_visible(plain, false, false));
    }

    #[test]
    fn lookups() {
        assert_eq!(
            setting_key("general", "Settings.General Settings.System Tray"),
            Some("useTrayIcon")
        );
        assert_eq!(
            setting_key("general", "Settings.General Settings.Nope"),
            None
        );
        assert_eq!(
            extra_detail("Settings.Data Settings.Import History"),
            Some("Settings.Data Settings.Import history formats")
        );
        assert_eq!(
            subpage_title("theme"),
            Some("Settings.Theme Settings.Theme and Colors")
        );
        assert!(is_excluded_message_path("storage", "Calculating"));
        assert!(!is_excluded_message_path("storage", "Downloads"));
        assert_eq!(general_tab_for_key("Enable Tabs"), Some("tabs"));
        assert_eq!(general_tab_for_key("Locale Preference"), Some("language"));
        assert_eq!(general_tab_for_key("Unrelated"), None);
        assert_eq!(general_section_tab("Browsing"), Some("behavior"));
        assert_eq!(general_section_tab("Language and Region"), Some("language"));
    }
}
