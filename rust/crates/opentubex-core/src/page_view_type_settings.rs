//! Port of the pure logic of
//! `src/renderer/components/Settings/Appearance/PageViewTypeSettings.vue`:
//! the per-page video view type selects and which pages get one.
//!
//! Caller boundary: the caller owns Vue, the store and i18n. It computes
//! the available navigation ids with `filterAvailableNavigationItems`
//! (from the local-API support, backend preference and fallback, yt-dlp
//! support, and the Twitch and timestamp-notes settings; watch stats are
//! forced off for this list), localizes page labels and view type names,
//! reads each page's current setting value, and dispatches the setting
//! update on change. The page table mirrors `LIST_TYPE_PAGES` in
//! `src/pageListTypes.js`.

/// `data-settings-subpage` value of the button that opens the subpage.
pub const SUBPAGE_ID: &str = "page-view-types";

/// i18n key of the button label, subpage title and section title.
pub const TITLE_KEY: &str = "Settings.General Settings.Video View Type.Per-Page View Types";

/// Icon of the button and the subpage.
pub const ICON: [&str; 2] = ["fas", "sliders"];

/// The section title is hidden; the subpage already shows it.
pub const SECTION_HIDE_TITLE: bool = true;

/// Select values: an empty value follows the global view type, then
/// `VIEW_TYPE_VALUES` from `src/pageListTypes.js`.
pub const PAGE_VIEW_TYPE_VALUES: [&str; 4] = ["", "grid", "fullWidth", "list"];

/// Whether a page's stored value means it follows the global view type.
/// A missing value (`undefined` in the original) does not: only the empty
/// string the select writes does.
pub fn follows_global(value: Option<&str>) -> bool {
    value == Some("")
}

/// A page with its own video view type setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub setting_id: &'static str,
}

/// `LIST_TYPE_PAGES`: the pages that can replace the global view type, in
/// navigation order with Search appended. Channels and Stats list no
/// videos, so they have none.
pub const LIST_TYPE_PAGES: [Page; 8] = [
    Page {
        id: "home",
        label_key: "Home Page.Home",
        icon: ["fas", "house"],
        setting_id: "homeListType",
    },
    Page {
        id: "subscriptions",
        label_key: "Subscriptions.Subscriptions",
        icon: ["fas", "subscriptions"],
        setting_id: "subscriptionsListType",
    },
    Page {
        id: "userplaylists",
        label_key: "Playlists",
        icon: ["far", "bookmark"],
        setting_id: "userPlaylistsListType",
    },
    Page {
        id: "history",
        label_key: "History.History",
        icon: ["fas", "clock-rotate-left"],
        setting_id: "historyListType",
    },
    Page {
        id: "trending",
        label_key: "Trending.Trending",
        icon: ["fas", "fire"],
        setting_id: "trendingListType",
    },
    Page {
        id: "popular",
        label_key: "Most Popular",
        icon: ["fas", "users"],
        setting_id: "popularListType",
    },
    Page {
        id: "twitch",
        label_key: "Twitch Page.Twitch",
        icon: ["fab", "twitch"],
        setting_id: "twitchListType",
    },
    Page {
        id: "search",
        label_key: "Search Bar.Search",
        icon: ["fas", "magnifying-glass"],
        setting_id: "searchListType",
    },
];

/// The `pages` computed: pages that can open, including those left out of
/// the navigation. The available ids form a set in the original, so their
/// order and duplicates do not matter; rows keep `LIST_TYPE_PAGES` order
/// and unknown ids are ignored.
pub fn visible_pages(available_ids: &[&str]) -> Vec<Page> {
    LIST_TYPE_PAGES
        .iter()
        .filter(|page| available_ids.contains(&page.id))
        .copied()
        .collect()
}

/// The subpage `open` ref, starting closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageViewTypeSettings {
    open: bool,
}

impl PageViewTypeSettings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The button click: `open = true`.
    pub fn on_button_click(&mut self) {
        self.open = true;
    }

    /// The subpage `close` event: `open = false`.
    pub fn on_subpage_close(&mut self) {
        self.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_start_with_empty_follows_global() {
        assert_eq!(PAGE_VIEW_TYPE_VALUES, ["", "grid", "fullWidth", "list"]);
        assert!(follows_global(Some("")));
        assert!(!follows_global(Some("grid")));
        assert!(!follows_global(None));
    }

    #[test]
    fn visible_pages_keep_page_order_not_available_order() {
        let pages = visible_pages(&["search", "home", "history"]);
        let ids: Vec<&str> = pages.iter().map(|page| page.id).collect();
        assert_eq!(ids, ["home", "history", "search"]);
        assert_eq!(pages[0].setting_id, "homeListType");
        assert_eq!(pages[2].label_key, "Search Bar.Search");
    }

    #[test]
    fn duplicate_and_unknown_available_ids_do_not_duplicate_rows() {
        let pages = visible_pages(&["home", "home", "channels", "stats", ""]);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].id, "home");
    }

    #[test]
    fn no_available_pages_means_no_rows() {
        assert!(visible_pages(&[]).is_empty());
    }

    #[test]
    fn all_pages_available_lists_every_page() {
        let ids: Vec<&str> = LIST_TYPE_PAGES.iter().map(|page| page.id).collect();
        assert_eq!(visible_pages(&ids).len(), LIST_TYPE_PAGES.len());
    }

    #[test]
    fn subpage_opens_and_closes() {
        let mut settings = PageViewTypeSettings::new();
        assert!(!settings.is_open());
        settings.on_button_click();
        assert!(settings.is_open());
        // Clicking again while open changes nothing.
        settings.on_button_click();
        assert!(settings.is_open());
        settings.on_subpage_close();
        assert!(!settings.is_open());
        settings.on_subpage_close();
        assert!(!settings.is_open());
    }
}
