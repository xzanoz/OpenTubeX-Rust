//! Port of `src/renderer/helpers/appShortcuts.js`.
//!
//! Caller boundary: the caller supplies the localized labels (the
//! JavaScript reads them from a labels object keyed by shortcut ID) and
//! registers the shortcuts with the native launcher itself. A missing
//! label is `None` here, mirroring the JavaScript's `undefined` title.
//! Paths stay out of the created shortcuts, as in the original; use
//! [`get_app_shortcut_path`] when a shortcut is tapped.

/// One launcher shortcut, without its navigation path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppShortcut<'a> {
    pub id: &'static str,
    pub title: Option<&'a str>,
    pub android_icon: &'static str,
    pub ios_icon: &'static str,
}

struct Shortcut {
    id: &'static str,
    path: Option<&'static str>,
    android_icon: &'static str,
    ios_icon: &'static str,
}

// Launchers on iOS and Pixel phones show only four shortcuts. Refreshing
// opens Subscriptions too, so it takes the place of the plain
// Subscriptions shortcut.
const SHORTCUTS: [Shortcut; 4] = [
    Shortcut {
        id: "refreshSubscriptions",
        path: Some("/subscriptions"),
        android_icon: "ic_shortcut_refresh",
        ios_icon: "arrow.clockwise",
    },
    Shortcut {
        id: "userplaylists",
        path: Some("/userplaylists"),
        android_icon: "ic_shortcut_playlists",
        ios_icon: "bookmark.fill",
    },
    Shortcut {
        id: "history",
        path: Some("/history"),
        android_icon: "ic_shortcut_history",
        ios_icon: "clock.arrow.circlepath",
    },
    // Downloads opens in the settings window, so it has no path.
    Shortcut {
        id: "downloads",
        path: None,
        android_icon: "ic_shortcut_downloads",
        ios_icon: "arrow.down.to.line",
    },
];

/// Builds the four launcher shortcuts with their localized titles.
/// `labels` maps shortcut IDs to titles, like the JavaScript object.
pub fn create_app_shortcuts<'a>(labels: &[(&str, &'a str)]) -> Vec<AppShortcut<'a>> {
    SHORTCUTS
        .iter()
        .map(|shortcut| AppShortcut {
            id: shortcut.id,
            title: labels
                .iter()
                .find(|(id, _)| *id == shortcut.id)
                .map(|(_, title)| *title),
            android_icon: shortcut.android_icon,
            ios_icon: shortcut.ios_icon,
        })
        .collect()
}

/// The route a tapped shortcut opens, or `None` for an unknown ID (and
/// for Downloads, which the caller opens in the settings window).
pub fn get_app_shortcut_path(shortcut_id: Option<&str>) -> Option<&'static str> {
    // Subscriptions shortcuts pinned to the Android home screen keep working.
    if shortcut_id == Some("subscriptions") {
        return Some("/subscriptions");
    }
    SHORTCUTS
        .iter()
        .find(|shortcut| Some(shortcut.id) == shortcut_id)
        .and_then(|shortcut| shortcut.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parity with tests/unit/app-shortcuts.test.mjs: unknown IDs cannot
    // navigate to arbitrary routes (null/undefined there are `None` here).
    #[test]
    fn unknown_shortcut_ids_cannot_navigate() {
        for id in [
            Some("settings"),
            Some("../history"),
            Some("/history"),
            Some("__proto__"),
            Some(""),
            None,
        ] {
            assert_eq!(get_app_shortcut_path(id), None, "{id:?}");
        }
    }

    // Parity: the retained 'subscriptions' shortcut and each known page
    // resolve as in the JavaScript test's click sequence; Downloads has
    // no path because the caller opens it in the settings window.
    #[test]
    fn known_shortcut_paths() {
        assert_eq!(
            get_app_shortcut_path(Some("subscriptions")),
            Some("/subscriptions")
        );
        assert_eq!(
            get_app_shortcut_path(Some("refreshSubscriptions")),
            Some("/subscriptions")
        );
        assert_eq!(
            get_app_shortcut_path(Some("userplaylists")),
            Some("/userplaylists")
        );
        assert_eq!(get_app_shortcut_path(Some("history")), Some("/history"));
        assert_eq!(get_app_shortcut_path(Some("downloads")), None);
    }

    // Parity: four shortcuts (iOS and Pixel launchers show four), titles
    // come from the labels, and paths stay out of the created list.
    #[test]
    fn creates_four_titled_shortcuts_without_paths() {
        let shortcuts = create_app_shortcuts(&[
            ("refreshSubscriptions", "Refresh"),
            ("userplaylists", "Playlists"),
            ("history", "en-US:History.History"),
            ("downloads", "Downloads"),
        ]);
        assert_eq!(shortcuts.len(), 4);
        assert_eq!(shortcuts[2].title, Some("en-US:History.History"));
        assert_eq!(shortcuts[0].id, "refreshSubscriptions");
        assert_eq!(shortcuts[0].android_icon, "ic_shortcut_refresh");
        assert_eq!(shortcuts[0].ios_icon, "arrow.clockwise");
        assert_eq!(shortcuts[3].id, "downloads");
    }

    // From the source branches: a label the caller did not supply leaves
    // the title unset instead of failing.
    #[test]
    fn missing_label_leaves_title_unset() {
        let shortcuts = create_app_shortcuts(&[("history", "History")]);
        assert_eq!(shortcuts[0].title, None);
        assert_eq!(shortcuts[2].title, Some("History"));
    }
}
