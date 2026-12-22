//! Port of `src/renderer/helpers/commandPaletteRegistry.js`.
//! Store access, i18n, navigation, and command actions stay with the
//! caller; this module holds the command tables and availability rules.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackCommand {
    pub id: &'static str,
    pub section: &'static str,
    pub code: &'static str,
    pub label_key: &'static str,
    pub icon: (&'static str, &'static str),
    pub aliases: &'static [&'static str],
}

pub const PLAYBACK_COMMANDS: [PlaybackCommand; 16] = [
    PlaybackCommand {
        id: "playback.play",
        section: "PLAYBACK",
        code: "PLAY",
        label_key: "KeyboardShortcutPrompt.Play",
        icon: ("fas", "play"),
        aliases: &["pause", "resume"],
    },
    PlaybackCommand {
        id: "playback.mute",
        section: "GENERAL",
        code: "MUTE",
        label_key: "KeyboardShortcutPrompt.Mute",
        icon: ("fas", "volume-high"),
        aliases: &["audio", "sound"],
    },
    PlaybackCommand {
        id: "playback.captions",
        section: "GENERAL",
        code: "CAPTIONS",
        label_key: "KeyboardShortcutPrompt.Captions",
        icon: ("fas", "closed-captioning"),
        aliases: &["subtitles", "cc"],
    },
    PlaybackCommand {
        id: "playback.fullscreen",
        section: "GENERAL",
        code: "FULLSCREEN",
        label_key: "KeyboardShortcutPrompt.Fullscreen",
        icon: ("fas", "expand"),
        aliases: &["full screen"],
    },
    PlaybackCommand {
        id: "playback.theatre",
        section: "GENERAL",
        code: "THEATRE_MODE",
        label_key: "KeyboardShortcutPrompt.Theatre Mode",
        icon: ("fas", "display"),
        aliases: &["theater"],
    },
    PlaybackCommand {
        id: "playback.fullwindow",
        section: "GENERAL",
        code: "FULLWINDOW",
        label_key: "KeyboardShortcutPrompt.Full Window",
        icon: ("fas", "expand"),
        aliases: &["full window"],
    },
    PlaybackCommand {
        id: "playback.pip",
        section: "GENERAL",
        code: "PICTURE_IN_PICTURE",
        label_key: "KeyboardShortcutPrompt.Picture in Picture",
        icon: ("fas", "clone"),
        aliases: &["pip", "picture-in-picture"],
    },
    PlaybackCommand {
        id: "playback.rewind",
        section: "PLAYBACK",
        code: "LARGE_REWIND",
        label_key: "KeyboardShortcutPrompt.Large Rewind",
        icon: ("fas", "backward-step"),
        aliases: &["back", "10 seconds"],
    },
    PlaybackCommand {
        id: "playback.forward",
        section: "PLAYBACK",
        code: "LARGE_FAST_FORWARD",
        label_key: "KeyboardShortcutPrompt.Large Fast Forward",
        icon: ("fas", "forward"),
        aliases: &["skip", "10 seconds"],
    },
    PlaybackCommand {
        id: "playback.previous",
        section: "PLAYBACK",
        code: "SKIP_TO_PREV",
        label_key: "KeyboardShortcutPrompt.Skip to Previous Video",
        icon: ("fas", "backward-step"),
        aliases: &["previous video"],
    },
    PlaybackCommand {
        id: "playback.next",
        section: "PLAYBACK",
        code: "SKIP_TO_NEXT",
        label_key: "KeyboardShortcutPrompt.Skip to Next Video",
        icon: ("fas", "forward-step"),
        aliases: &["next video"],
    },
    PlaybackCommand {
        id: "playback.screenshot",
        section: "GENERAL",
        code: "TAKE_SCREENSHOT",
        label_key: "KeyboardShortcutPrompt.Take Screenshot",
        icon: ("fas", "file-image"),
        aliases: &["capture"],
    },
    PlaybackCommand {
        id: "playback.timestamp-note",
        section: "GENERAL",
        code: "TAKE_TIMESTAMP_NOTE",
        label_key: "Video.Player.Timestamp Notes.Take Note",
        icon: ("fas", "note-sticky"),
        aliases: &["markdown", "obsidian", "bookmark"],
    },
    PlaybackCommand {
        id: "playback.timestamp-marker",
        section: "GENERAL",
        code: "ADD_TIMESTAMP_MARKER",
        label_key: "Video.Player.Timestamp Notes.Add Marker",
        icon: ("fas", "flag"),
        aliases: &["mark", "moment", "pin"],
    },
    PlaybackCommand {
        id: "playback.quick-bookmark",
        section: "GENERAL",
        code: "TOGGLE_QUICK_BOOKMARK",
        label_key: "KeyboardShortcutPrompt.Toggle Quick Bookmark",
        icon: ("far", "bookmark"),
        aliases: &["bookmarked", "favorite"],
    },
    PlaybackCommand {
        id: "playback.add-to-playlist",
        section: "GENERAL",
        code: "OPEN_ADD_TO_PLAYLIST",
        label_key: "User Playlists.Add to Playlist",
        icon: ("fac", "playlist-add"),
        aliases: &["save"],
    },
];

/// Media of other sites has no next video, playlists, or bookmarks.
pub const YOUTUBE_PLAYBACK_CODES: [&str; 4] = [
    "SKIP_TO_PREV",
    "SKIP_TO_NEXT",
    "TOGGLE_QUICK_BOOKMARK",
    "OPEN_ADD_TO_PLAYLIST",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct PlaybackContext {
    pub is_capacitor: bool,
    pub on_external_media: bool,
    pub playlists_hidden: bool,
    pub quick_bookmark_available: bool,
    pub timestamp_notes_enabled: bool,
}

pub fn playback_command_visible(code: &str, context: &PlaybackContext) -> bool {
    if context.is_capacitor && code == "FULLWINDOW" {
        return false;
    }
    if context.on_external_media && YOUTUBE_PLAYBACK_CODES.contains(&code) {
        return false;
    }
    if context.playlists_hidden
        && (code == "TOGGLE_QUICK_BOOKMARK" || code == "OPEN_ADD_TO_PLAYLIST")
    {
        return false;
    }
    if !context.quick_bookmark_available && code == "TOGGLE_QUICK_BOOKMARK" {
        return false;
    }
    if !context.timestamp_notes_enabled
        && (code == "TAKE_TIMESTAMP_NOTE" || code == "ADD_TIMESTAMP_MARKER")
    {
        return false;
    }
    true
}

/// The shortcut that runs: the configured one, else the default.
pub fn execution_shortcut<'a>(configured: &'a str, default: &'a str) -> &'a str {
    if configured.is_empty() {
        default
    } else {
        configured
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationCommand {
    pub id: &'static str,
    pub path: &'static str,
    pub label_key: &'static str,
    pub aliases: &'static [&'static str],
    pub icon: (&'static str, &'static str),
}

pub const NAVIGATION_COMMANDS: [NavigationCommand; 10] = [
    NavigationCommand {
        id: "subscriptions",
        path: "/subscriptions",
        label_key: "Subscriptions.Subscriptions",
        aliases: &["home", "feed"],
        icon: ("fas", "subscriptions"),
    },
    NavigationCommand {
        id: "channels",
        path: "/subscribedchannels",
        label_key: "Channels.Channels",
        aliases: &["subscriptions", "channel list"],
        icon: ("fas", "user-check"),
    },
    NavigationCommand {
        id: "trending",
        path: "/trending",
        label_key: "Trending.Trending",
        aliases: &["discover"],
        icon: ("fas", "fire"),
    },
    NavigationCommand {
        id: "popular",
        path: "/popular",
        label_key: "Most Popular",
        aliases: &["popular videos"],
        icon: ("fas", "users"),
    },
    NavigationCommand {
        id: "playlists",
        path: "/userplaylists",
        label_key: "Playlists",
        aliases: &["saved videos"],
        icon: ("far", "bookmark"),
    },
    NavigationCommand {
        id: "history",
        path: "/history",
        label_key: "History.History",
        aliases: &["watched videos"],
        icon: ("fas", "clock-rotate-left"),
    },
    NavigationCommand {
        id: "stats",
        path: "/stats",
        label_key: "Stats.Stats",
        aliases: &["watch statistics"],
        icon: ("fas", "chart-line"),
    },
    NavigationCommand {
        id: "removedVideos",
        path: "/removed-videos",
        label_key: "Removed Videos.Removed Videos",
        aliases: &["deleted videos", "private videos", "unlisted videos"],
        icon: ("fas", "link-slash"),
    },
    NavigationCommand {
        id: "twitch",
        path: "/twitch",
        label_key: "Twitch Page.Twitch",
        aliases: &["live streams", "categories"],
        icon: ("fab", "twitch"),
    },
    NavigationCommand {
        id: "notes",
        path: "/notes",
        label_key: "Timestamp Notes.Notes",
        aliases: &["timestamp notes", "markdown", "obsidian"],
        icon: ("fas", "note-sticky"),
    },
];

#[derive(Clone, Copy, Debug, Default)]
pub struct NavigationContext {
    pub trending_available: bool,
    pub most_popular_available: bool,
    pub is_electron: bool,
    pub is_capacitor: bool,
    pub is_lite_build: bool,
    pub twitch_page_enabled: bool,
    pub timestamp_notes_enabled: bool,
}

/// Provider-gated navigation entries are skipped entirely when unavailable.
pub fn navigation_command_available(id: &str, context: &NavigationContext) -> bool {
    match id {
        "trending" => context.trending_available,
        "popular" => context.most_popular_available,
        // Without yt-dlp, its route only redirects.
        "twitch" => {
            (context.is_electron || context.is_capacitor)
                && !context.is_lite_build
                && context.twitch_page_enabled
        }
        // Only the desktop app tracks them.
        "removedVideos" => context.is_electron,
        "notes" => context.timestamp_notes_enabled,
        _ => true,
    }
}

/// The new-window command exists everywhere except Capacitor.
pub fn new_window_command_visible(is_capacitor: bool) -> bool {
    !is_capacitor
}

/// Downloads settings are listed on the web too, disabled as desktop-only.
pub fn settings_category_desktop_only(
    category_type: &str,
    is_electron: bool,
    is_capacitor: bool,
) -> bool {
    category_type == "download" && !is_electron && !is_capacitor
}

/// The downloads command is absent from lite builds, disabled on the web.
pub fn downloads_command_visible(is_lite_build: bool) -> bool {
    !is_lite_build
}

pub fn downloads_command_desktop_only(is_electron: bool, is_capacitor: bool) -> bool {
    !is_electron && !is_capacitor
}

/// Tab commands are absent on Capacitor without tabs enabled.
pub fn tab_commands_visible(is_capacitor: bool, tabs_enabled: bool) -> bool {
    !is_capacitor || tabs_enabled
}

/// Tab commands need the desktop/mobile app; on the web they are disabled.
pub fn tab_command_desktop_only(is_electron: bool, is_capacitor: bool) -> bool {
    !is_electron && !is_capacitor
}

/// Hardware keyboards use the same tab shortcuts in the mobile apps; the
/// web shows no shortcut.
pub fn tab_shortcut_shown(is_electron: bool, is_capacitor: bool) -> bool {
    is_electron || is_capacitor
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabSwitchDisabled {
    Enabled,
    DesktopOnly,
    OneTab,
}

pub fn next_previous_tab_disabled(
    is_electron: bool,
    is_capacitor: bool,
    tab_count: usize,
) -> TabSwitchDisabled {
    if tab_command_desktop_only(is_electron, is_capacitor) {
        TabSwitchDisabled::DesktopOnly
    } else if tab_count < 2 {
        TabSwitchDisabled::OneTab
    } else {
        TabSwitchDisabled::Enabled
    }
}

/// Switch-to-tab shortcut for tab `index`: the `1..9`/`1-9` suffix of the
/// configured shortcut becomes the tab number; only the first nine tabs
/// get one.
pub fn switch_tab_shortcut(configured: &str, index: usize) -> String {
    if index >= 9 {
        return String::new();
    }
    for suffix in ["1..9", "1-9"] {
        if let Some(prefix) = configured.strip_suffix(suffix) {
            return format!("{prefix}{}", index + 1);
        }
    }
    configured.to_string()
}

pub fn switch_tab_alias(index: usize) -> String {
    format!("tab {}", index + 1)
}

/// Cancel-download commands exist only in the apps, for active downloads.
pub fn cancel_download_visible(is_electron: bool, is_capacitor: bool, status: &str) -> bool {
    (is_electron || is_capacitor) && ["preparing", "downloading", "processing"].contains(&status)
}

pub fn download_command_title<'a>(title: &'a str, id: &'a str) -> &'a str {
    if title.is_empty() {
        id
    } else {
        title
    }
}

/// Playlist route path with the id percent-encoded like encodeURIComponent.
pub fn playlist_path(playlist_id: &str) -> String {
    let mut path = String::from("/playlist/");
    for byte in playlist_id.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => path.push(byte as char),
            _ => path.push_str(&format!("%{byte:02X}")),
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_visibility() {
        let plain = PlaybackContext {
            quick_bookmark_available: true,
            timestamp_notes_enabled: true,
            ..PlaybackContext::default()
        };
        assert!(playback_command_visible("FULLWINDOW", &plain));
        assert!(playback_command_visible("TOGGLE_QUICK_BOOKMARK", &plain));
        let capacitor = PlaybackContext {
            is_capacitor: true,
            ..plain
        };
        assert!(!playback_command_visible("FULLWINDOW", &capacitor));
        let external = PlaybackContext {
            on_external_media: true,
            ..plain
        };
        assert!(!playback_command_visible("SKIP_TO_NEXT", &external));
        assert!(playback_command_visible("PLAY", &external));
        let hidden = PlaybackContext {
            playlists_hidden: true,
            ..plain
        };
        assert!(!playback_command_visible("OPEN_ADD_TO_PLAYLIST", &hidden));
        let no_bookmark = PlaybackContext {
            quick_bookmark_available: false,
            ..plain
        };
        assert!(!playback_command_visible(
            "TOGGLE_QUICK_BOOKMARK",
            &no_bookmark
        ));
        let no_notes = PlaybackContext {
            timestamp_notes_enabled: false,
            ..plain
        };
        assert!(!playback_command_visible("ADD_TIMESTAMP_MARKER", &no_notes));
        assert_eq!(execution_shortcut("", "Space"), "Space");
        assert_eq!(execution_shortcut("k", "Space"), "k");
        assert_eq!(PLAYBACK_COMMANDS.len(), 16);
    }

    #[test]
    fn navigation_availability() {
        let web = NavigationContext::default();
        assert!(navigation_command_available("subscriptions", &web));
        assert!(!navigation_command_available("trending", &web));
        assert!(!navigation_command_available("removedVideos", &web));
        let desktop = NavigationContext {
            trending_available: true,
            is_electron: true,
            twitch_page_enabled: true,
            timestamp_notes_enabled: true,
            ..NavigationContext::default()
        };
        assert!(navigation_command_available("trending", &desktop));
        assert!(navigation_command_available("twitch", &desktop));
        assert!(navigation_command_available("notes", &desktop));
        let lite = NavigationContext {
            is_lite_build: true,
            ..desktop
        };
        assert!(!navigation_command_available("twitch", &lite));
        assert_eq!(NAVIGATION_COMMANDS.len(), 10);
    }

    #[test]
    fn app_and_download_gates() {
        assert!(new_window_command_visible(false));
        assert!(!new_window_command_visible(true));
        assert!(settings_category_desktop_only("download", false, false));
        assert!(!settings_category_desktop_only("general", false, false));
        assert!(!settings_category_desktop_only("download", true, false));
        assert!(downloads_command_visible(false));
        assert!(!downloads_command_visible(true));
        assert!(downloads_command_desktop_only(false, false));
        assert!(cancel_download_visible(true, false, "downloading"));
        assert!(!cancel_download_visible(false, false, "downloading"));
        assert!(!cancel_download_visible(true, false, "paused"));
        assert_eq!(download_command_title("", "42"), "42");
        assert_eq!(playlist_path("PL a/b"), "/playlist/PL%20a%2Fb");
    }

    #[test]
    fn tab_rules() {
        assert!(!tab_commands_visible(true, false));
        assert!(tab_commands_visible(true, true));
        assert!(tab_commands_visible(false, false));
        assert!(tab_command_desktop_only(false, false));
        assert!(tab_shortcut_shown(false, true));
        assert!(!tab_shortcut_shown(false, false));
        assert_eq!(
            next_previous_tab_disabled(false, false, 5),
            TabSwitchDisabled::DesktopOnly
        );
        assert_eq!(
            next_previous_tab_disabled(true, false, 1),
            TabSwitchDisabled::OneTab
        );
        assert_eq!(
            next_previous_tab_disabled(true, false, 2),
            TabSwitchDisabled::Enabled
        );
        assert_eq!(switch_tab_shortcut("Ctrl+1..9", 2), "Ctrl+3");
        assert_eq!(switch_tab_shortcut("Ctrl+1-9", 0), "Ctrl+1");
        assert_eq!(switch_tab_shortcut("Ctrl+1..9", 9), "");
        assert_eq!(switch_tab_alias(0), "tab 1");
    }
}
