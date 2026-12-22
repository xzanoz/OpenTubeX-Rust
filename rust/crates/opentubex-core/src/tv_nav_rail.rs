//! Port of the pure decisions in
//! `src/renderer/components/TvNavRail/TvNavRail.vue`: the TV
//! navigation rail, its current-section highlight, and its pinned
//! playlists and channels.
//!
//! Caller boundary: Vue rendering and routing, the store, navigation
//! and pinned items, thumbnails, profile name translation, focus and
//! animation frames, and the platform flags stay with the caller.
//! There is no JavaScript unit test for this component, so the tests
//! below follow its rules. Preserved quirks: pages the rail has no
//! item for highlight the section they belong to, the settings button
//! is not active while About or Downloads is the settings view, and
//! closing Settings returns focus to its button only when it was
//! opened from here and focus fell back to the body.

/// Event opening the header search over the page.
pub const OPEN_SEARCH_EVENT: &str = "opentubex:focus-search";
/// Event opening the tab organizer.
pub const OPEN_TAB_ORGANIZER_EVENT: &str = "opentubex:open-tab-organizer";
/// Store dispatch opening Settings from its icon.
pub const OPEN_SETTINGS_DISPATCH: &str = "openSettingsWindowFromIcon";
/// Pinned thumbnail size, width and height.
pub const THUMBNAIL_SIZE_PX: f64 = 24.0;
/// Frames to wait for the settings window to leave before giving up
/// on returning focus.
pub const FOCUS_RETURN_FRAMES: u32 = 120;

/// The rail section a route highlights: search, user playlists, and
/// subscribed channels are remapped, the root shows the landing page,
/// and anything else is its first path segment. A non-user playlist
/// highlights nothing.
pub fn current_section<'a>(
    path: &'a str,
    playlist_type: Option<&str>,
    landing_page: &'a str,
) -> Option<&'a str> {
    let section = path.split('/').nth(1).unwrap_or("");
    match section {
        "search" => Some("search"),
        "playlist" => (playlist_type == Some("user")).then_some("userplaylists"),
        "channel" => Some("subscribedchannels"),
        "" => Some(landing_page),
        other => Some(other),
    }
}

/// Whether the settings button shows active: Settings is open, but
/// not on the About or Downloads view.
pub fn settings_button_active(settings_open: bool, settings_view: &str) -> bool {
    settings_open && !matches!(settings_view, "about" | "downloads")
}

/// Whether the search item shows: unless the search bar is hidden.
pub fn shows_search_item(hide_search_bar: bool) -> bool {
    !hide_search_bar
}

/// Whether the pinned divider and items show: any pinned playlist or
/// shown pinned channel.
pub fn shows_pinned(playlist_count: usize, shown_channel_count: usize) -> bool {
    playlist_count > 0 || shown_channel_count > 0
}

/// How many pinned channels show: none while channel links are
/// disabled, because they would lead nowhere.
pub fn shown_pinned_channel_count(disable_channel_links: bool, pinned_count: usize) -> usize {
    if disable_channel_links {
        0
    } else {
        pinned_count
    }
}

/// Whether the tab organizer item shows: desktop windows keep their
/// tabs, which the TV tab bar cannot show, so Electron with more than
/// one tab.
pub fn shows_tab_organizer(is_electron: bool, tab_count: usize) -> bool {
    is_electron && tab_count > 1
}

/// Whether the notification center item shows.
pub fn shows_notification_item(supports_history: bool, shows_in_app: bool) -> bool {
    supports_history && shows_in_app
}

/// A navigation item's route.
pub fn item_route(id: &str) -> String {
    format!("/{id}")
}

/// A pinned playlist's route path; its query is always
/// `playlistType=user`.
pub fn playlist_route(id: &str) -> String {
    format!("/playlist/{id}")
}

/// The icon shown when a pinned item has no thumbnail: a list for
/// playlists, a circle user for channels.
pub fn fallback_icon(is_playlist: bool) -> &'static str {
    if is_playlist {
        "list"
    } else {
        "circle-user"
    }
}

/// Whether a pinned playlist thumbnail is blurred with the rest.
pub fn thumbnail_blurred(blur_thumbnails: bool) -> bool {
    blur_thumbnails
}

/// What closing Settings does about focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusReturn {
    /// Nothing: Settings opened elsewhere, or is still open.
    Ignore,
    /// The window is still leaving; check again next frame.
    WaitNextFrame,
    /// Focus fell back to the body; return it to the settings button.
    FocusButton,
    /// Focus is somewhere else, or the wait ran out; leave it.
    Leave,
}

/// The focus decision for one frame after Settings closes: only when
/// it was opened from this button, waiting while its window is still
/// in the document, then focusing the button if focus is on the body.
pub fn focus_return(
    settings_open: bool,
    opened_here: bool,
    window_present: bool,
    frames_left: u32,
    focus_on_body: bool,
) -> FocusReturn {
    if settings_open || !opened_here {
        FocusReturn::Ignore
    } else if window_present {
        if frames_left > 0 {
            FocusReturn::WaitNextFrame
        } else {
            FocusReturn::Leave
        }
    } else if focus_on_body {
        FocusReturn::FocusButton
    } else {
        FocusReturn::Leave
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_remap_pages_without_items() {
        assert_eq!(current_section("/search", None, "home"), Some("search"));
        assert_eq!(
            current_section("/playlist/abc", Some("user"), "home"),
            Some("userplaylists")
        );
        assert_eq!(current_section("/playlist/abc", None, "home"), None);
        assert_eq!(
            current_section("/channel/abc", None, "home"),
            Some("subscribedchannels")
        );
        assert_eq!(
            current_section("/", None, "subscriptions"),
            Some("subscriptions")
        );
        assert_eq!(current_section("/history", None, "home"), Some("history"));
    }

    #[test]
    fn settings_button_excludes_about_and_downloads() {
        assert!(settings_button_active(true, "general"));
        assert!(!settings_button_active(true, "about"));
        assert!(!settings_button_active(true, "downloads"));
        assert!(!settings_button_active(false, "general"));
    }

    #[test]
    fn rail_items_follow_their_gates() {
        assert!(shows_search_item(false));
        assert!(!shows_search_item(true));
        assert!(shows_pinned(1, 0));
        assert!(shows_pinned(0, 2));
        assert!(!shows_pinned(0, 0));
        assert_eq!(shown_pinned_channel_count(true, 3), 0);
        assert_eq!(shown_pinned_channel_count(false, 3), 3);
        assert!(shows_tab_organizer(true, 2));
        assert!(!shows_tab_organizer(true, 1));
        assert!(!shows_tab_organizer(false, 3));
        assert!(shows_notification_item(true, true));
        assert!(!shows_notification_item(true, false));
    }

    #[test]
    fn routes_and_fallback_icons() {
        assert_eq!(item_route("subscriptions"), "/subscriptions");
        assert_eq!(playlist_route("PL1"), "/playlist/PL1");
        assert_eq!(fallback_icon(true), "list");
        assert_eq!(fallback_icon(false), "circle-user");
        assert!(thumbnail_blurred(true));
        assert!(!thumbnail_blurred(false));
    }

    #[test]
    fn focus_returns_only_when_opened_here_and_lost() {
        assert_eq!(
            focus_return(true, true, false, 10, true),
            FocusReturn::Ignore
        );
        assert_eq!(
            focus_return(false, false, false, 10, true),
            FocusReturn::Ignore
        );
        assert_eq!(
            focus_return(false, true, true, 10, true),
            FocusReturn::WaitNextFrame
        );
        assert_eq!(focus_return(false, true, true, 0, true), FocusReturn::Leave);
        assert_eq!(
            focus_return(false, true, false, 10, true),
            FocusReturn::FocusButton
        );
        assert_eq!(
            focus_return(false, true, false, 10, false),
            FocusReturn::Leave
        );
    }
}
