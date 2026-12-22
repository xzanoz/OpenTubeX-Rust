//! Port of `src/renderer/helpers/external-media-link-context-menu.js`:
//! which commands a link to the external-media page offers, and in
//! which order. There is no JS unit test for this module; the tests
//! below cover the branches of the source.
//!
//! Caller boundary: the caller reads the store getters, the history
//! entry, the platform lookups, and the build flags into
//! `ExternalMediaMenuInput`, resolves the label keys through i18n,
//! and runs the action of the chosen item (opening tabs, loading the
//! media entry, updating history, toasts, clipboard, share). The
//! download item's submenu comes from `templateDownloads.js` as in
//! the source. Live streams play from their channel's address, like
//! Twitch notifications, so the history and playlists don't keep
//! them; the caller reports that as `is_live`.

/// The media from another site that a link to the media page of the
/// app plays, such as a notification of a feed item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalMediaLink {
    /// The address of the media, such as a feed item or episode.
    pub external_url: String,
    /// The media's title, or an empty string if the link doesn't
    /// show it.
    pub title: String,
    /// The creator avatar the link shows, for the tab it opens.
    pub avatar: Option<String>,
    /// The media page's query, with the address and e.g. a
    /// timestamp, in link order. A repeated key keeps its last
    /// value, as `Object.fromEntries` does.
    pub query: Vec<(String, String)>,
}

/// Reads the media a link points at from the part of its address
/// after the `#`, plus the link's `data-tab-title` and
/// `data-tab-avatar`. Returns `None` for other routes and for media
/// addresses the history would not keep (not http/https, or carrying
/// credentials, as `getExternalMediaHistoryId` decides).
pub fn external_media_link_details(
    link_route: &str,
    tab_title: Option<&str>,
    tab_avatar: Option<&str>,
    history_id: Option<&str>,
) -> Option<ExternalMediaLink> {
    let query_string = link_route.strip_prefix("/external-media?")?;
    let mut query: Vec<(String, String)> = Vec::new();
    for pair in query_string.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        let key = percent_decode(key);
        let value = percent_decode(value);
        if let Some(existing) = query.iter_mut().find(|(k, _)| *k == key) {
            existing.1 = value;
        } else {
            query.push((key, value));
        }
    }
    let external_url = query
        .iter()
        .find(|(key, _)| key == "url")
        .map(|(_, value)| value.clone())?;
    // The source checks the address itself; the caller passes the
    // history id it computed for it, `None` when there is none.
    history_id?;
    Some(ExternalMediaLink {
        external_url,
        title: tab_title
            .map(|title| title.trim().to_string())
            .unwrap_or_default(),
        avatar: tab_avatar
            .filter(|avatar| !avatar.is_empty())
            .map(str::to_string),
        query,
    })
}

/// `URLSearchParams` decoding: `+` is a space and `%XX` is a byte;
/// invalid sequences stay as written.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        index += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// What running a menu item does; the caller performs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalMediaMenuAction {
    OpenInNewTab,
    OpenInNewWindow,
    OpenInIncognitoTab,
    PlayNext,
    AddToQueue,
    AddToPlaylist,
    MarkAsWatched,
    UnmarkAsWatched,
    RemoveFromHistory,
    Download,
    CopyLink,
    OpenLink,
    ShareLink,
}

/// One menu entry. Separators carry no label or action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalMediaMenuItem {
    pub action: Option<ExternalMediaMenuAction>,
    /// The i18n key of the label.
    pub label_key: Option<&'static str>,
    /// The i18n key of the short label, where the source sets one.
    pub short_label_key: Option<&'static str>,
    /// Whether the item is also a quick action.
    pub quick_action: bool,
    /// The icon as `[prefix, name]`, as the source writes it.
    pub icon: Option<(&'static str, &'static str)>,
}

impl ExternalMediaMenuItem {
    fn separator() -> Self {
        Self {
            action: None,
            label_key: None,
            short_label_key: None,
            quick_action: false,
            icon: None,
        }
    }

    fn item(
        action: ExternalMediaMenuAction,
        label_key: &'static str,
        short_label_key: Option<&'static str>,
        quick_action: bool,
        icon: (&'static str, &'static str),
    ) -> Self {
        Self {
            action: Some(action),
            label_key: Some(label_key),
            short_label_key,
            quick_action,
            icon: Some(icon),
        }
    }

    pub fn is_separator(&self) -> bool {
        self.action.is_none()
    }
}

/// The settings and state the menu depends on, read by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalMediaMenuInput {
    /// `getTabsEnabled`
    pub tabs_enabled: bool,
    /// The Electron build (`process.env.IS_ELECTRON`).
    pub is_electron: bool,
    /// `getIncognitoTabsEnabled`
    pub incognito_tabs_enabled: bool,
    /// Whether yt-dlp plays media here; the media page only exists
    /// where it does.
    pub supports_yt_dlp: bool,
    /// The media is a live stream from its channel's address.
    pub is_live: bool,
    /// `getHidePlaylists`
    pub hide_playlists: bool,
    /// The media is already in a playlist, which changes the icon.
    pub in_playlist: bool,
    /// The history entry counts as watched.
    pub watched: bool,
    /// A history entry exists.
    pub has_history_entry: bool,
    /// `getEnableDownloads`
    pub downloads_enabled: bool,
    /// The Capacitor build (`process.env.IS_CAPACITOR`), which can
    /// share the link.
    pub is_capacitor: bool,
    /// The supported platform the media's host belongs to, if any;
    /// its name fills the `Platforms.Open Website` label and its
    /// icon replaces the generic one when it has one.
    pub platform: Option<ExternalMediaPlatform>,
}

/// A supported platform, reduced to what the menu shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalMediaPlatform {
    pub name: &'static str,
    pub icon: Option<(&'static str, &'static str)>,
}

/// The commands for linked media from another site, like those of
/// its feed item cards and of video links, in source order. Every
/// non-separator item is enabled, as the source's final map sets.
pub fn external_media_link_menu_items(
    input: &ExternalMediaMenuInput,
) -> Vec<ExternalMediaMenuItem> {
    use ExternalMediaMenuAction::*;
    let mut items = Vec::new();
    if input.tabs_enabled {
        items.push(ExternalMediaMenuItem::item(
            OpenInNewTab,
            "Context Menu.Open in a New Tab",
            Some("New Tab"),
            true,
            ("fas", "arrow-up-right-from-square"),
        ));
    }
    if input.is_electron {
        items.push(ExternalMediaMenuItem::item(
            OpenInNewWindow,
            "Context Menu.Open in a New Window",
            Some("New Window"),
            true,
            ("fas", "up-right-from-square"),
        ));
    }
    if input.incognito_tabs_enabled {
        items.push(ExternalMediaMenuItem::item(
            OpenInIncognitoTab,
            "Context Menu.Open in an Incognito Tab",
            None,
            false,
            ("fas", "user-secret"),
        ));
    }

    if input.supports_yt_dlp {
        items.push(ExternalMediaMenuItem::separator());
        items.push(ExternalMediaMenuItem::item(
            PlayNext,
            "Video.Play Next",
            Some("Video.Play Next"),
            true,
            ("fas", "play-next"),
        ));
        items.push(ExternalMediaMenuItem::item(
            AddToQueue,
            "Video.Add to Queue",
            Some("Video.Queue"),
            true,
            ("fas", "add-to-queue"),
        ));
        if !input.is_live && !input.hide_playlists {
            items.push(ExternalMediaMenuItem::item(
                AddToPlaylist,
                "User Playlists.Add to Playlist",
                None,
                false,
                (
                    "fac",
                    if input.in_playlist {
                        "playlist-check"
                    } else {
                        "playlist-add"
                    },
                ),
            ));
        }
        items.push(ExternalMediaMenuItem::separator());
    }

    if !input.is_live {
        if input.watched {
            items.push(ExternalMediaMenuItem::item(
                UnmarkAsWatched,
                "Video.Unmark As Watched",
                None,
                false,
                ("fas", "eye-slash"),
            ));
        } else {
            items.push(ExternalMediaMenuItem::item(
                MarkAsWatched,
                "Video.Mark As Watched",
                None,
                false,
                ("fas", "eye"),
            ));
        }
        if input.has_history_entry {
            items.push(ExternalMediaMenuItem::item(
                RemoveFromHistory,
                "Video.Remove From History",
                None,
                false,
                ("fas", "trash"),
            ));
        }
    }
    if input.supports_yt_dlp && input.downloads_enabled {
        // `downloadMenuItem` keeps the label and adds this icon; its
        // submenu is the caller's.
        items.push(ExternalMediaMenuItem::item(
            Download,
            "Downloads.Download",
            None,
            false,
            ("fas", "download"),
        ));
    }

    // Media of sites that aren't a supported platform, such as feed
    // items, open any website.
    if !items.is_empty() && !items[items.len() - 1].is_separator() {
        items.push(ExternalMediaMenuItem::separator());
    }
    items.push(ExternalMediaMenuItem::item(
        CopyLink,
        "Share.Copy Link",
        None,
        false,
        ("fas", "link"),
    ));
    items.push(ExternalMediaMenuItem::item(
        OpenLink,
        if input.platform.is_some() {
            "Platforms.Open Website"
        } else {
            "Share.Open Link"
        },
        None,
        false,
        input
            .platform
            .and_then(|platform| platform.icon)
            .unwrap_or(("fas", "up-right-from-square")),
    ));
    if input.is_capacitor {
        items.push(ExternalMediaMenuItem::item(
            ShareLink,
            "Share.Share Link",
            None,
            false,
            ("fas", "share-nodes"),
        ));
    }
    items
}

/// The title the menu and its toasts show: the link's title, else
/// the history entry's, else the address itself.
pub fn external_media_display_title<'a>(
    title: &'a str,
    history_title: Option<&'a str>,
    external_url: &'a str,
) -> &'a str {
    if !title.is_empty() {
        title
    } else if let Some(history_title) = history_title.filter(|title| !title.is_empty()) {
        history_title
    } else {
        external_url
    }
}

/// How unmarking as watched saves, from the watched-percentage
/// threshold: at 0 the entry is removed, otherwise it stays with
/// `isWatched: false`, keeping its progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnmarkWatchedSave {
    RemoveFromHistory,
    UpdateHistoryUnwatched,
}

pub fn unmark_watched_save(watched_percentage_threshold: f64) -> UnmarkWatchedSave {
    if watched_percentage_threshold == 0.0 {
        UnmarkWatchedSave::RemoveFromHistory
    } else {
        UnmarkWatchedSave::UpdateHistoryUnwatched
    }
}

/// The toast after a history update that did not save.
pub const HISTORY_UPDATE_FAILED_LABEL_KEY: &str = "Video.History could not be updated";

/// The toast when the media entry did not load.
pub const MEDIA_LOAD_FAILED_LABEL_KEY: &str = "Share.Video Information Failed";

#[cfg(test)]
mod tests {
    use super::*;
    use ExternalMediaMenuAction::*;

    fn actions(items: &[ExternalMediaMenuItem]) -> Vec<Option<ExternalMediaMenuAction>> {
        items.iter().map(|item| item.action).collect()
    }

    fn input() -> ExternalMediaMenuInput {
        ExternalMediaMenuInput {
            tabs_enabled: true,
            is_electron: true,
            incognito_tabs_enabled: true,
            supports_yt_dlp: true,
            is_live: false,
            hide_playlists: false,
            in_playlist: false,
            watched: false,
            has_history_entry: true,
            downloads_enabled: true,
            is_capacitor: false,
            platform: None,
        }
    }

    #[test]
    fn link_details_parse_the_route_query_and_dataset() {
        let details = external_media_link_details(
            "/external-media?url=https%3A%2F%2Fexample.com%2Fep+1&t=42&url=https%3A%2F%2Fexample.com%2Fep2",
            Some("  Episode  "),
            Some("https://example.com/avatar.png"),
            Some("https://example.com/ep2"),
        )
        .unwrap();
        assert_eq!(details.external_url, "https://example.com/ep2");
        assert_eq!(details.title, "Episode");
        assert_eq!(
            details.avatar.as_deref(),
            Some("https://example.com/avatar.png")
        );
        assert_eq!(
            details.query,
            vec![
                ("url".to_string(), "https://example.com/ep2".to_string()),
                ("t".to_string(), "42".to_string()),
            ]
        );
    }

    #[test]
    fn other_routes_and_unkept_addresses_have_no_details() {
        assert_eq!(
            external_media_link_details("/watch?v=abc", None, None, Some("abc")),
            None
        );
        assert_eq!(
            external_media_link_details(
                "/external-media?url=ftp%3A%2F%2Fexample.com",
                None,
                None,
                None
            ),
            None
        );
        let bare = external_media_link_details(
            "/external-media?url=https%3A%2F%2Fexample.com",
            None,
            Some(""),
            Some("https://example.com"),
        )
        .unwrap();
        assert_eq!(bare.title, "");
        assert_eq!(bare.avatar, None);
    }

    #[test]
    fn full_menu_follows_the_source_order() {
        let items = external_media_link_menu_items(&input());
        assert_eq!(
            actions(&items),
            vec![
                Some(OpenInNewTab),
                Some(OpenInNewWindow),
                Some(OpenInIncognitoTab),
                None,
                Some(PlayNext),
                Some(AddToQueue),
                Some(AddToPlaylist),
                None,
                Some(MarkAsWatched),
                Some(RemoveFromHistory),
                Some(Download),
                None,
                Some(CopyLink),
                Some(OpenLink),
            ]
        );
        assert!(items[0].quick_action);
        assert_eq!(items[6].icon, Some(("fac", "playlist-add")));
        assert_eq!(items[13].label_key, Some("Share.Open Link"));
    }

    #[test]
    fn live_media_skips_playlist_history_and_downloads_stay() {
        let mut live = input();
        live.is_live = true;
        live.watched = true;
        let items = external_media_link_menu_items(&live);
        assert_eq!(
            actions(&items),
            vec![
                Some(OpenInNewTab),
                Some(OpenInNewWindow),
                Some(OpenInIncognitoTab),
                None,
                Some(PlayNext),
                Some(AddToQueue),
                None,
                Some(Download),
                None,
                Some(CopyLink),
                Some(OpenLink),
            ]
        );
    }

    #[test]
    fn without_yt_dlp_only_opening_history_and_link_items_remain() {
        let mut plain = input();
        plain.supports_yt_dlp = false;
        plain.tabs_enabled = false;
        plain.is_electron = false;
        plain.incognito_tabs_enabled = false;
        plain.watched = true;
        plain.in_playlist = true;
        plain.is_capacitor = true;
        plain.platform = Some(ExternalMediaPlatform {
            name: "Twitch",
            icon: Some(("fab", "twitch")),
        });
        let items = external_media_link_menu_items(&plain);
        assert_eq!(
            actions(&items),
            vec![
                Some(UnmarkAsWatched),
                Some(RemoveFromHistory),
                None,
                Some(CopyLink),
                Some(OpenLink),
                Some(ShareLink),
            ]
        );
        assert_eq!(items[4].label_key, Some("Platforms.Open Website"));
        assert_eq!(items[4].icon, Some(("fab", "twitch")));
    }

    #[test]
    fn empty_menu_gets_no_leading_separator() {
        let mut bare = input();
        bare.tabs_enabled = false;
        bare.is_electron = false;
        bare.incognito_tabs_enabled = false;
        bare.supports_yt_dlp = false;
        bare.is_live = true;
        bare.has_history_entry = false;
        let items = external_media_link_menu_items(&bare);
        assert_eq!(actions(&items), vec![Some(CopyLink), Some(OpenLink)]);
    }

    #[test]
    fn playlist_icon_and_display_title_and_unmark_save() {
        let mut in_playlist = input();
        in_playlist.in_playlist = true;
        let items = external_media_link_menu_items(&in_playlist);
        assert_eq!(items[6].icon, Some(("fac", "playlist-check")));

        assert_eq!(
            external_media_display_title("Title", Some("History"), "https://x"),
            "Title"
        );
        assert_eq!(
            external_media_display_title("", Some("History"), "https://x"),
            "History"
        );
        assert_eq!(
            external_media_display_title("", Some(""), "https://x"),
            "https://x"
        );
        assert_eq!(
            unmark_watched_save(0.0),
            UnmarkWatchedSave::RemoveFromHistory
        );
        assert_eq!(
            unmark_watched_save(90.0),
            UnmarkWatchedSave::UpdateHistoryUnwatched
        );
    }
}
