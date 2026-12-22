//! Pure rules of `src/renderer/views/TwitchPage/TwitchPage.vue`:
//! the tab and search state kept in the address, which panel a
//! state shows, browse and pagination guards, and how followed
//! channels split into live and offline lists.
//!
//! Caller boundary: Vue rendering, routing, i18n text, platform
//! fetching, abort controllers, and locale collation stay with the
//! caller; this module decides what the page would show, request,
//! or reload. Preserved quirks: a search started from the followed
//! tab switches to channels, the following tab drops the query,
//! unfollowed channels stay listed until the tab reloads, and
//! channels Twitch no longer knows stay listed so they can be
//! unfollowed.

/// Search input length limit.
pub const SEARCH_MAX_LENGTH: usize = 200;

/// Without a search, these tabs list the most watched categories,
/// live streams of every category, and the followed channels,
/// which a search does not cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchTab {
    Categories,
    Channels,
    Following,
}

pub const TABS: [TwitchTab; 3] = [
    TwitchTab::Categories,
    TwitchTab::Channels,
    TwitchTab::Following,
];

impl TwitchTab {
    pub fn as_str(self) -> &'static str {
        match self {
            TwitchTab::Categories => "categories",
            TwitchTab::Channels => "channels",
            TwitchTab::Following => "following",
        }
    }

    /// The tab named in the address, or the first tab.
    pub fn from_route(tab: Option<&str>) -> TwitchTab {
        TABS.into_iter()
            .find(|candidate| Some(candidate.as_str()) == tab)
            .unwrap_or(TABS[0])
    }

    pub fn icon(self) -> (&'static str, &'static str) {
        match self {
            TwitchTab::Categories => ("fas", "gamepad"),
            TwitchTab::Channels => ("fas", "circle-user"),
            TwitchTab::Following => ("fas", "heart"),
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            TwitchTab::Categories => "Platforms.Categories",
            TwitchTab::Channels => "Search Filters.Type.Channels",
            TwitchTab::Following => "Twitch Page.Following",
        }
    }
}

/// The search text in the address, trimmed; a non-string query
/// parameter counts as no search.
pub fn route_query(query: Option<&str>) -> &str {
    query.map_or("", str::trim)
}

/// A route update the page asks for; `None` removes the parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteUpdate {
    pub query: Option<Option<String>>,
    pub tab: Option<TwitchTab>,
}

/// Searching: the trimmed text, removed when blank. Searches cover
/// all of Twitch, so one started from the followed channels shows
/// matching channels.
pub fn search_update(current: TwitchTab, text: &str) -> RouteUpdate {
    let trimmed = text.trim();
    RouteUpdate {
        query: Some((!trimmed.is_empty()).then(|| trimmed.to_owned())),
        tab: (current == TwitchTab::Following && !trimmed.is_empty())
            .then_some(TwitchTab::Channels),
    }
}

/// Clearing the search box as soon as its text goes blank.
pub fn input_clears_search(text: &str) -> bool {
    text.trim().is_empty()
}

/// Changing tab: nothing when already there, and the following tab
/// drops the search it does not cover.
pub fn change_tab_update(current: TwitchTab, tab: TwitchTab) -> Option<RouteUpdate> {
    if tab == current {
        return None;
    }
    Some(RouteUpdate {
        query: (tab == TwitchTab::Following).then_some(None),
        tab: Some(tab),
    })
}

/// Arrow-key tab movement, wrapping at both ends; any key other
/// than ArrowLeft moves right, as the handler only binds arrows.
pub fn focus_next_tab(tab: TwitchTab, arrow_left: bool) -> TwitchTab {
    let index = TABS.iter().position(|candidate| *candidate == tab).unwrap();
    let next = if arrow_left {
        (index + TABS.len() - 1) % TABS.len()
    } else {
        (index + 1) % TABS.len()
    };
    TABS[next]
}

/// What the panel below the tabs shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// Platform search results for the query and tab type.
    SearchResults,
    /// Live-stream filters above the browse list (channels tab).
    FiltersAndBrowse,
    Browse,
    Following,
}

pub fn panel(query: &str, tab: TwitchTab) -> Panel {
    if !query.is_empty() && tab != TwitchTab::Following {
        Panel::SearchResults
    } else if tab == TwitchTab::Following {
        Panel::Following
    } else if tab == TwitchTab::Channels {
        Panel::FiltersAndBrowse
    } else {
        Panel::Browse
    }
}

/// Whether loading the browse list fetches anything: a search
/// shows search results instead.
pub fn browse_fetches(query: &str, tab: TwitchTab) -> bool {
    query.is_empty() || tab == TwitchTab::Following
}

/// The watch key for the query: blank while following, so typing
/// a search there does not reload the followed list.
pub fn watched_query(query: &str, tab: TwitchTab) -> &str {
    if tab == TwitchTab::Following {
        ""
    } else {
        query
    }
}

/// The watch key for filters: only the channels tab has them.
pub fn watched_filters_key(filters_key: &str, tab: TwitchTab) -> &str {
    if tab == TwitchTab::Channels {
        filters_key
    } else {
        ""
    }
}

/// A finished load applies only while it is still the latest.
pub fn load_applies(generation: u64, current_generation: u64) -> bool {
    generation == current_generation
}

/// Whether the next page can load: not while one is loading and
/// not after the last page.
pub fn can_load_more(more_loading: bool, has_continuation: bool) -> bool {
    !more_loading && has_continuation
}

/// The auto-load wrapper and result list remount per tab and
/// filter set, so each enters like a channel tab.
pub fn list_key(tab: TwitchTab, filters_key: &str) -> String {
    format!("{}:{filters_key}", tab.as_str())
}

pub fn auto_load_key(tab: TwitchTab, filters_key: &str, revision: u64) -> String {
    format!("{}:{filters_key}:{revision}", tab.as_str())
}

/// Channels followed meanwhile load in; unfollowed ones stay, so
/// that they can be followed again.
pub fn following_reloads(tab: TwitchTab, followed_ids: &[&str], loaded_ids: &[&str]) -> bool {
    tab == TwitchTab::Following && followed_ids.iter().any(|id| !loaded_ids.contains(id))
}

/// A followed channel as the page lists it, refreshed from Twitch
/// when Twitch still knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowedChannel {
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: Option<String>,
}

/// The refreshed listing of a followed channel: current name,
/// channel URL from the login, and avatar win over the stored
/// ones; a channel Twitch does not know keeps its stored listing.
/// The avatar key is present only when there is one.
pub fn refreshed_channel(
    stored: &FollowedChannel,
    current: Option<(&str, &str, Option<&str>)>,
    channel_url: impl Fn(&str) -> String,
) -> FollowedChannel {
    match current {
        Some((name, login, avatar)) => FollowedChannel {
            id: stored.id.clone(),
            name: name.to_owned(),
            url: channel_url(login),
            avatar: avatar.map(str::to_owned).or_else(|| stored.avatar.clone()),
        },
        None => stored.clone(),
    }
}

/// Offline followed channels: those not live, sorted by name.
/// The caller supplies locale collation; ties keep list order,
/// as a stable sort does.
pub fn offline_channels<'a>(
    channels: &[&'a FollowedChannel],
    live_ids: &[&str],
    mut compare_names: impl FnMut(&str, &str) -> std::cmp::Ordering,
) -> Vec<&'a FollowedChannel> {
    let mut offline: Vec<&FollowedChannel> = channels
        .iter()
        .copied()
        .filter(|channel| !live_ids.contains(&channel.id.as_str()))
        .collect();
    offline.sort_by(|a, b| compare_names(&a.name, &b.name));
    offline
}

/// Which empty-state message the following tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowingEmpty {
    /// No followed channels at all.
    NoFollowedChannels,
    /// Followed channels exist, none live.
    NoneLive,
    /// The live section has entries.
    NotEmpty,
}

pub fn following_empty(live_count: usize, offline_count: usize) -> FollowingEmpty {
    if live_count == 0 && offline_count == 0 {
        FollowingEmpty::NoFollowedChannels
    } else if live_count == 0 {
        FollowingEmpty::NoneLive
    } else {
        FollowingEmpty::NotEmpty
    }
}

/// The offline section shows only when it has channels.
pub fn offline_section_shows(offline_count: usize) -> bool {
    offline_count > 0
}

pub const SEARCH_LABEL_KEY: &str = "Twitch Page.Search";
pub const SEARCH_PLACEHOLDER_KEY: &str = "Twitch Page.Search Placeholder";
pub const LOAD_ERROR_KEY: &str = "Platforms.Load Error";
pub const EMPTY_TAB_KEY: &str = "Platforms.Empty Tab";
pub const NO_FOLLOWED_KEY: &str = "Twitch Page.No Followed Channels";
pub const NONE_LIVE_KEY: &str = "Twitch Page.No Followed Channels Live";
pub const OFFLINE_KEY: &str = "Twitch Page.Offline";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_and_query_from_route() {
        assert_eq!(TwitchTab::from_route(Some("channels")), TwitchTab::Channels);
        assert_eq!(TwitchTab::from_route(Some("bogus")), TwitchTab::Categories);
        assert_eq!(TwitchTab::from_route(None), TwitchTab::Categories);
        assert_eq!(route_query(Some("  cats ")), "cats");
        assert_eq!(route_query(None), "");
    }

    #[test]
    fn search_and_tab_updates() {
        assert_eq!(
            search_update(TwitchTab::Following, " cats "),
            RouteUpdate {
                query: Some(Some("cats".into())),
                tab: Some(TwitchTab::Channels)
            }
        );
        assert_eq!(
            search_update(TwitchTab::Categories, "  "),
            RouteUpdate {
                query: Some(None),
                tab: None
            }
        );
        assert!(input_clears_search(" "));
        assert_eq!(
            change_tab_update(TwitchTab::Channels, TwitchTab::Channels),
            None
        );
        assert_eq!(
            change_tab_update(TwitchTab::Channels, TwitchTab::Following),
            Some(RouteUpdate {
                query: Some(None),
                tab: Some(TwitchTab::Following)
            })
        );
        assert_eq!(
            focus_next_tab(TwitchTab::Categories, true),
            TwitchTab::Following
        );
        assert_eq!(
            focus_next_tab(TwitchTab::Following, false),
            TwitchTab::Categories
        );
    }

    #[test]
    fn panel_and_load_guards() {
        assert_eq!(panel("cats", TwitchTab::Channels), Panel::SearchResults);
        assert_eq!(panel("cats", TwitchTab::Following), Panel::Following);
        assert_eq!(panel("", TwitchTab::Channels), Panel::FiltersAndBrowse);
        assert_eq!(panel("", TwitchTab::Categories), Panel::Browse);
        assert!(!browse_fetches("cats", TwitchTab::Categories));
        assert!(browse_fetches("cats", TwitchTab::Following));
        assert_eq!(watched_query("cats", TwitchTab::Following), "");
        assert_eq!(watched_filters_key("k", TwitchTab::Categories), "");
        assert!(load_applies(2, 2) && !load_applies(1, 2));
        assert!(can_load_more(false, true) && !can_load_more(true, true));
        assert!(!can_load_more(false, false));
    }

    #[test]
    fn following_list_rules() {
        assert!(following_reloads(TwitchTab::Following, &["a", "b"], &["a"]));
        assert!(!following_reloads(
            TwitchTab::Following,
            &["a"],
            &["a", "b"]
        ));
        assert!(!following_reloads(TwitchTab::Channels, &["b"], &["a"]));
        assert_eq!(following_empty(0, 0), FollowingEmpty::NoFollowedChannels);
        assert_eq!(following_empty(0, 2), FollowingEmpty::NoneLive);
        assert_eq!(following_empty(1, 0), FollowingEmpty::NotEmpty);
        assert!(!offline_section_shows(0) && offline_section_shows(1));
    }

    #[test]
    fn refreshed_and_offline_channels() {
        let stored = FollowedChannel {
            id: "1".into(),
            name: "Old".into(),
            url: "old-url".into(),
            avatar: Some("old.png".into()),
        };
        let refreshed = refreshed_channel(&stored, Some(("New", "newlogin", None)), |login| {
            format!("https://twitch.tv/{login}")
        });
        assert_eq!(refreshed.name, "New");
        assert_eq!(refreshed.url, "https://twitch.tv/newlogin");
        assert_eq!(refreshed.avatar.as_deref(), Some("old.png"));
        assert_eq!(refreshed_channel(&stored, None, |_| String::new()), stored);

        let other = FollowedChannel {
            id: "2".into(),
            name: "alpha".into(),
            ..stored.clone()
        };
        let offline = offline_channels(&[&stored, &other], &["1"], |a, b| {
            a.to_lowercase().cmp(&b.to_lowercase())
        });
        assert_eq!(offline.len(), 1);
        assert_eq!(offline[0].id, "2");
    }
}
