//! Port of
//! `src/renderer/components/Settings/Appearance/VideoListSettings.vue`
//! (pure logic).
//!
//! Caller boundary: rendering, translating label keys, the store and
//! setting bindings, thumbnail-size sliders, and the imported view
//! type and thumbnail preview label tables stay with the caller.
//! There is no JS unit test for this component; the tests below
//! follow the source branches.

pub const TITLE_LABEL_KEY: &str = "Settings.Categories.Content appearance";
pub const TITLE_ICON_NAME: &str = "photo-film";
pub const GRID_COLUMNS_ICON_NAME: &str = "table-columns";
pub const THUMBNAIL_SIZE_ICON_NAME: &str = "expand";
pub const THUMBNAIL_SIZE_UNIT: &str = "%";

/// Grid column choices; 0 lets the window width and thumbnail size
/// decide. One column is not offered (that is Full Width).
pub const GRID_COLUMN_VALUES: [u32; 10] = [0, 2, 3, 4, 5, 6, 7, 8, 9, 10];

/// A select option name: a translation key, or the number itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionName {
    LabelKey(&'static str),
    Number(u32),
}

pub fn grid_column_name(columns: u32) -> OptionName {
    if columns == 0 {
        OptionName::LabelKey("Settings.General Settings.Grid Columns.Auto")
    } else {
        OptionName::Number(columns)
    }
}

/// The grid-columns row shows only for the grid view type.
pub fn grid_columns_row_visible(view_type: &str) -> bool {
    view_type == "grid"
}

/// Title line choices; 0 shows titles in full.
pub const TITLE_LINE_LIMIT_VALUES: [u32; 4] = [1, 2, 3, 0];

pub fn title_line_limit_name(lines: u32) -> OptionName {
    if lines == 0 {
        OptionName::LabelKey("Settings.General Settings.Title Lines.Unlimited")
    } else {
        OptionName::Number(lines)
    }
}

/// Thumbnail preference choices, in source order.
pub const THUMBNAIL_TYPE_VALUES: [&str; 6] = ["", "start", "middle", "end", "hidden", "blur"];

pub const THUMBNAIL_TYPE_NAME_KEYS: [&str; 6] = [
    "Settings.General Settings.Thumbnail Preference.Default",
    "Settings.General Settings.Thumbnail Preference.Beginning",
    "Settings.General Settings.Thumbnail Preference.Middle",
    "Settings.General Settings.Thumbnail Preference.End",
    "Settings.General Settings.Thumbnail Preference.Hidden",
    "Settings.General Settings.Thumbnail Preference.Blur",
];

/// The shown thumbnail preference: blurring wins, and a stored
/// `blur` preference without blurring shows as the default, since
/// quick settings can turn blurring off independently.
pub fn thumbnail_preference(blur_thumbnails: bool, stored: &str) -> &str {
    if blur_thumbnails {
        "blur"
    } else if stored == "blur" {
        ""
    } else {
        stored
    }
}

/// The preference counts as changed when either synced setting
/// differs from its default.
pub fn thumbnail_preference_changed(
    blur_thumbnails: bool,
    default_blur_thumbnails: bool,
    stored: &str,
    default_stored: &str,
) -> bool {
    blur_thumbnails != default_blur_thumbnails || stored != default_stored
}

/// Changing the preference dispatches both settings: blurring only
/// for the `blur` choice, and the choice itself as the preference.
pub fn thumbnail_preference_change(value: &str) -> (bool, &str) {
    (value == "blur", value)
}

/// Data saver thumbnail modes, in source order.
pub const THUMBNAIL_DATA_SAVER_MODE_VALUES: [&str; 3] = ["off", "metered", "always"];

pub const THUMBNAIL_DATA_SAVER_MODE_NAME_KEYS: [&str; 3] = [
    "Settings.General Settings.Data Saver Thumbnail Modes.Off",
    "Settings.General Settings.Data Saver Thumbnail Modes.On Metered Networks",
    "Settings.General Settings.Data Saver Thumbnail Modes.Always",
];

/// Without metered-network detection (only Android reports it), a
/// switch toggles Always instead of the three-way select.
pub fn data_saver_switch_checked(mode: &str) -> bool {
    mode == "always"
}

pub fn data_saver_mode_from_switch(checked: bool) -> &'static str {
    if checked {
        "always"
    } else {
        "off"
    }
}

/// One extra thumbnail action or swipe action choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionChoice {
    pub value: &'static str,
    pub label_key: &'static str,
    pub icon: Option<(&'static str, &'static str)>,
}

const fn choice(
    value: &'static str,
    label_key: &'static str,
    icon: (&'static str, &'static str),
) -> ActionChoice {
    ActionChoice {
        value,
        label_key,
        icon: Some(icon),
    }
}

/// The extra thumbnail action choices; the background-tab choice
/// needs Electron with tabs, the download choice yt-dlp downloads.
pub fn extra_thumbnail_actions(
    using_electron: bool,
    tabs_enabled: bool,
    supports_yt_dlp: bool,
    downloads_enabled: bool,
) -> Vec<ActionChoice> {
    let mut actions = vec![
        choice(
            "",
            "Settings.General Settings.Extra Thumbnail Action Button.None",
            ("fas", "xmark"),
        ),
        choice(
            "history",
            "Settings.General Settings.Extra Thumbnail Action Button.Mark as Watched",
            ("fas", "eye"),
        ),
        choice(
            "markAsFullySeen",
            "Video.Mark As Fully Watched",
            ("fas", "flag-checkered"),
        ),
        choice("markAsSeen", "Subscriptions.Mark As Seen", ("fas", "check")),
        choice("playNext", "Video.Play Next", ("fas", "play-next")),
        choice("addToQueue", "Video.Add to Queue", ("fas", "add-to-queue")),
    ];
    if using_electron && tabs_enabled {
        actions.push(choice(
            "openBackgroundTab",
            "Context Menu.Open in a Background Tab",
            ("fas", "clone"),
        ));
    }
    actions.push(choice(
        "copyYoutube",
        "Settings.General Settings.Extra Thumbnail Action Button.Copy YouTube Link",
        ("fas", "link"),
    ));
    actions.push(choice(
        "openYoutube",
        "Settings.General Settings.Extra Thumbnail Action Button.Open in YouTube",
        ("fab", "youtube"),
    ));
    if supports_yt_dlp && downloads_enabled {
        actions.push(choice(
            "download",
            "Downloads.Download",
            ("fas", "download"),
        ));
    }
    actions
}

/// A stored extra action that is no longer offered shows as None.
pub fn effective_extra_thumbnail_action<'a>(actions: &[ActionChoice], stored: &'a str) -> &'a str {
    if actions.iter().any(|action| action.value == stored) {
        stored
    } else {
        ""
    }
}

/// The extra-action row shows on desktop; Capacitor and phone
/// layouts get the thumbnail swipe gesture rows instead.
pub fn extra_action_row_visible(is_capacitor: bool, phone_layout: bool) -> bool {
    !is_capacitor && !phone_layout
}

/// One thumbnail swipe side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwipeSide {
    pub label_key: &'static str,
    pub setting_key: &'static str,
    pub getter: &'static str,
    pub updater: &'static str,
}

pub const THUMBNAIL_SWIPE_SIDES: [SwipeSide; 2] = [
    SwipeSide {
        label_key: "Settings.General Settings.Thumbnail Swipe Gestures.Left",
        setting_key: "thumbnailLeftSwipeAction",
        getter: "getThumbnailLeftSwipeAction",
        updater: "updateThumbnailLeftSwipeAction",
    },
    SwipeSide {
        label_key: "Settings.General Settings.Thumbnail Swipe Gestures.Right",
        setting_key: "thumbnailRightSwipeAction",
        getter: "getThumbnailRightSwipeAction",
        updater: "updateThumbnailRightSwipeAction",
    },
];

/// The thumbnail swipe action choices; share needs Capacitor, the
/// download choice yt-dlp downloads.
pub fn thumbnail_swipe_actions(
    is_capacitor: bool,
    supports_yt_dlp: bool,
    downloads_enabled: bool,
) -> Vec<ActionChoice> {
    let mut actions = vec![
        ActionChoice {
            value: "disabled",
            label_key: "Settings.Player Settings.Swipe Gestures.Disabled",
            icon: None,
        },
        ActionChoice {
            value: "addToPlaylist",
            label_key: "User Playlists.Add to Playlist",
            icon: None,
        },
        ActionChoice {
            value: "history",
            label_key: "Video.Mark As Watched",
            icon: None,
        },
        ActionChoice {
            value: "markAsFullySeen",
            label_key: "Video.Mark As Fully Watched",
            icon: None,
        },
        ActionChoice {
            value: "quickBookmark",
            label_key: "Tab Organizer.Icon Labels.Bookmark",
            icon: None,
        },
        ActionChoice {
            value: "addToQueue",
            label_key: "Video.Add to Queue",
            icon: None,
        },
        ActionChoice {
            value: "playNext",
            label_key: "Video.Play Next",
            icon: None,
        },
        ActionChoice {
            value: "copyYoutube",
            label_key: "Video.Copy YouTube Link",
            icon: None,
        },
    ];
    if is_capacitor {
        actions.push(ActionChoice {
            value: "share",
            label_key: "Share.Share Link",
            icon: None,
        });
    }
    if supports_yt_dlp && downloads_enabled {
        actions.push(ActionChoice {
            value: "download",
            label_key: "Downloads.Download",
            icon: None,
        });
    }
    actions
}

/// A stored swipe action that is no longer offered shows as disabled.
pub fn thumbnail_swipe_value<'a>(actions: &[ActionChoice], stored: &'a str) -> &'a str {
    if actions.iter().any(|action| action.value == stored) {
        stored
    } else {
        "disabled"
    }
}

/// The icon of a swipe action, by its effective value; disabled and
/// unknown actions get the x mark.
pub fn thumbnail_swipe_icon(effective_value: &str) -> (&'static str, &'static str) {
    match effective_value {
        "addToPlaylist" => ("fac", "playlist-add"),
        "history" => ("fas", "eye"),
        "markAsFullySeen" => ("fas", "flag-checkered"),
        "quickBookmark" => ("far", "bookmark"),
        "addToQueue" => ("fas", "add-to-queue"),
        "playNext" => ("fas", "play-next"),
        "copyYoutube" => ("fas", "link"),
        "share" => ("fas", "share-nodes"),
        "download" => ("fas", "download"),
        _ => ("fas", "xmark"),
    }
}

/// The switch rows in source order: setting, title key, icon.
pub const SWITCH_ROWS: [(&str, &str, &str); 6] = [
    (
        "showDistractionFreeTitles",
        "Settings.Distraction Free Settings.Display Titles Without Excessive Capitalisation",
        "font",
    ),
    (
        "shortenViewCounts",
        "Settings.Distraction Free Settings.Shorten View Counts",
        "hashtag",
    ),
    (
        "showWatchDates",
        "Settings.Distraction Free Settings.Show Watch Dates",
        "clock-rotate-left",
    ),
    (
        "showVideoMenuButton",
        "Settings.General Settings.Show Video Menu Button",
        "ellipsis-vertical",
    ),
    (
        "showQueueMenuButtons",
        "Settings.General Settings.Show Queue Menu Buttons",
        "queue",
    ),
    (
        "showWatchPlaylistMenuButtons",
        "Settings.General Settings.Show Watch Playlist Menu Buttons",
        "list-ol",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_and_title_line_names() {
        assert_eq!(GRID_COLUMN_VALUES, [0, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(
            grid_column_name(0),
            OptionName::LabelKey("Settings.General Settings.Grid Columns.Auto")
        );
        assert_eq!(grid_column_name(4), OptionName::Number(4));
        assert!(grid_columns_row_visible("grid"));
        assert!(!grid_columns_row_visible("list"));
        assert_eq!(TITLE_LINE_LIMIT_VALUES, [1, 2, 3, 0]);
        assert_eq!(title_line_limit_name(2), OptionName::Number(2));
        assert_eq!(
            title_line_limit_name(0),
            OptionName::LabelKey("Settings.General Settings.Title Lines.Unlimited")
        );
    }

    #[test]
    fn thumbnail_preference_branches() {
        assert_eq!(thumbnail_preference(true, "start"), "blur");
        assert_eq!(thumbnail_preference(false, "blur"), "");
        assert_eq!(thumbnail_preference(false, "middle"), "middle");
        assert_eq!(thumbnail_preference(false, ""), "");
        assert!(!thumbnail_preference_changed(false, false, "", ""));
        assert!(thumbnail_preference_changed(true, false, "", ""));
        assert!(thumbnail_preference_changed(false, false, "end", ""));
        assert_eq!(thumbnail_preference_change("blur"), (true, "blur"));
        assert_eq!(thumbnail_preference_change("start"), (false, "start"));
        assert_eq!(THUMBNAIL_TYPE_VALUES.len(), THUMBNAIL_TYPE_NAME_KEYS.len());
    }

    #[test]
    fn data_saver_switch_fallback() {
        assert_eq!(
            THUMBNAIL_DATA_SAVER_MODE_VALUES,
            ["off", "metered", "always"]
        );
        assert!(data_saver_switch_checked("always"));
        assert!(!data_saver_switch_checked("metered"));
        assert!(!data_saver_switch_checked("off"));
        assert_eq!(data_saver_mode_from_switch(true), "always");
        assert_eq!(data_saver_mode_from_switch(false), "off");
    }

    #[test]
    fn extra_thumbnail_actions_depend_on_platform() {
        let base = extra_thumbnail_actions(false, false, false, false);
        assert_eq!(base.len(), 8);
        assert_eq!(base[0].value, "");
        assert_eq!(base[7].value, "openYoutube");
        assert_eq!(base[7].icon, Some(("fab", "youtube")));
        // Background tab needs both Electron and tabs.
        assert_eq!(extra_thumbnail_actions(true, false, false, false).len(), 8);
        let electron = extra_thumbnail_actions(true, true, false, false);
        assert_eq!(electron.len(), 9);
        assert_eq!(electron[6].value, "openBackgroundTab");
        // Download needs both yt-dlp and downloads enabled.
        assert_eq!(extra_thumbnail_actions(false, false, true, false).len(), 8);
        let full = extra_thumbnail_actions(true, true, true, true);
        assert_eq!(full.len(), 10);
        assert_eq!(full[9].value, "download");
        assert_eq!(
            effective_extra_thumbnail_action(&base, "playNext"),
            "playNext"
        );
        assert_eq!(effective_extra_thumbnail_action(&base, "download"), "");
        assert!(extra_action_row_visible(false, false));
        assert!(!extra_action_row_visible(true, false));
        assert!(!extra_action_row_visible(false, true));
    }

    #[test]
    fn thumbnail_swipe_actions_and_icons() {
        let base = thumbnail_swipe_actions(false, false, false);
        assert_eq!(base.len(), 8);
        assert_eq!(thumbnail_swipe_actions(true, false, false).len(), 9);
        let full = thumbnail_swipe_actions(true, true, true);
        assert_eq!(full.len(), 10);
        assert_eq!(full[8].value, "share");
        assert_eq!(full[9].value, "download");
        assert_eq!(thumbnail_swipe_value(&base, "history"), "history");
        assert_eq!(thumbnail_swipe_value(&base, "share"), "disabled");
        assert_eq!(
            thumbnail_swipe_icon("addToPlaylist"),
            ("fac", "playlist-add")
        );
        assert_eq!(thumbnail_swipe_icon("quickBookmark"), ("far", "bookmark"));
        assert_eq!(thumbnail_swipe_icon("disabled"), ("fas", "xmark"));
        assert_eq!(thumbnail_swipe_icon("unknown"), ("fas", "xmark"));
        assert_eq!(
            THUMBNAIL_SWIPE_SIDES[0].setting_key,
            "thumbnailLeftSwipeAction"
        );
        assert_eq!(
            THUMBNAIL_SWIPE_SIDES[1].updater,
            "updateThumbnailRightSwipeAction"
        );
    }
}
