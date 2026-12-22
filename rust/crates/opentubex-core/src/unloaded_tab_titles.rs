//! Titles for unloaded tabs, ported from
//! `src/renderer/helpers/unloadedTabTitles.js`: a tab opened unloaded
//! without a title gets the title its page would show, from saved data
//! first and only then from the backend, instead of showing its route
//! until it loads.
//!
//! Caller boundary: the store's saved data arrives as [`SavedTitles`],
//! the backend requests as the [`TitleLookup`] the caller carries out,
//! and applying a title to a tab (Electron's `tabs.updateTitle`) and
//! watching the store (Vue's `watch`) stay with the caller, which feeds
//! each change through [`titles_from_saved_data`]. No JavaScript unit
//! test covers this file, so the tests below follow the branches of the
//! source.

use std::collections::HashSet;

/// Saved videos by ID, with their titles where they have one.
pub type SavedVideoTitles = Vec<(String, Option<String>)>;

/// The saved data titles are found in, in the order the source searches
/// it. A `None` title is a saved entry without one, which the search
/// passes over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedTitles {
    /// History entries by video ID, for watched titles.
    pub history_titles: SavedVideoTitles,
    /// The video, shorts, and live feed caches: each cache's entries,
    /// each entry's videos by ID.
    pub feed_caches: Vec<Vec<SavedVideoTitles>>,
    /// Every playlist's videos by ID.
    pub playlist_videos: Vec<SavedVideoTitles>,
    /// Subscribed channels by ID, with their names.
    pub subscribed_channels: Vec<(String, Option<String>)>,
    /// History entries newest first: author ID and author name.
    pub history_authors: Vec<(String, Option<String>)>,
    /// The user's own playlists by ID, with their names.
    pub user_playlists: Vec<(String, Option<String>)>,
}

/// The query of a tab's route, as far as titles read it. `platform_name`
/// is what the caller resolved the `platform` query value to, and `url`
/// is the external-media address already stringified, as the source
/// stringifies it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabTitleQuery {
    pub url: Option<String>,
    pub platform_name: Option<String>,
    pub playlist_type: Option<String>,
    pub author_id: Option<String>,
}

/// Decodes a route segment the way `decodeURIComponent` does, keeping the
/// value itself when it does not decode.
fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3).unwrap_or("");
            match u8::from_str_radix(hex, 16) {
                Ok(byte) if hex.len() == 2 => {
                    decoded.push(byte);
                    index += 3;
                    continue;
                }
                _ => return value.to_string(),
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(decoded).unwrap_or_else(|_| value.to_string())
}

/// The route's kind and decoded ID: `/watch/…`, `/playlist/…`,
/// `/channel/…`, or `/post/…`, with more path allowed after the ID.
fn route_id(path: &str) -> Option<(&str, String)> {
    for kind in ["watch", "playlist", "channel", "post"] {
        if let Some(rest) = path
            .strip_prefix('/')
            .and_then(|path| path.strip_prefix(kind))
            .and_then(|path| path.strip_prefix('/'))
        {
            let encoded = rest.split('/').next().unwrap_or_default();
            if !encoded.is_empty() {
                return Some((kind, decode(encoded)));
            }
        }
    }
    None
}

fn find_saved_video_title(saved: &SavedTitles, video_id: &str) -> Option<String> {
    if let Some(title) = saved
        .history_titles
        .iter()
        .find(|(id, _)| id == video_id)
        .and_then(|(_, title)| title.clone())
        .filter(|title| !title.is_empty())
    {
        return Some(title);
    }
    for cache in &saved.feed_caches {
        for entry in cache {
            if let Some(title) = entry
                .iter()
                .find(|(id, _)| id == video_id)
                .and_then(|(_, title)| title.clone())
                .filter(|title| !title.is_empty())
            {
                return Some(title);
            }
        }
    }
    for playlist in &saved.playlist_videos {
        if let Some(title) = playlist
            .iter()
            .find(|(id, _)| id == video_id)
            .and_then(|(_, title)| title.clone())
            .filter(|title| !title.is_empty())
        {
            return Some(title);
        }
    }
    None
}

fn find_saved_channel_name(saved: &SavedTitles, channel_id: Option<&str>) -> Option<String> {
    let channel_id = channel_id.filter(|id| !id.is_empty())?;
    if let Some(name) = saved
        .subscribed_channels
        .iter()
        .find(|(id, _)| id == channel_id)
        .and_then(|(_, name)| name.clone())
        .filter(|name| !name.is_empty())
    {
        return Some(name);
    }
    // Links to handles keep them in the route until the channel page
    // resolves them.
    if channel_id.starts_with('@') {
        return Some(channel_id.to_string());
    }
    saved
        .history_authors
        .iter()
        .find(|(author_id, author)| author_id == channel_id && author.is_some())
        .and_then(|(_, author)| author.clone())
        .filter(|author| !author.is_empty())
}

/// The title a post page shows, with its author when known.
pub fn post_tab_title(author: Option<&str>) -> String {
    match author.filter(|author| !author.is_empty()) {
        Some(author) => format!("Community Post | {author}"),
        None => "Community Post".to_string(),
    }
}

/// The host name of an external-media address, as `URL` reads it: `None`
/// when the address does not parse or has no host.
fn hostname_of(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    (!host.is_empty()).then(|| host.to_lowercase())
}

/// Finds the title the route's page would show in saved data, without
/// contacting a backend.
pub fn find_saved_title(path: &str, query: &TabTitleQuery, saved: &SavedTitles) -> Option<String> {
    if path == "/external-media" {
        // Like the page before its media loads
        return hostname_of(query.url.as_deref().unwrap_or_default());
    }
    if matches!(
        path,
        "/external-channel" | "/external-playlist" | "/external-category"
    ) {
        return query.platform_name.clone().filter(|name| !name.is_empty());
    }

    let (kind, id) = route_id(path)?;
    match kind {
        "watch" => find_saved_video_title(saved, &id),
        "playlist" => {
            if query.playlist_type.as_deref() == Some("user") {
                saved
                    .user_playlists
                    .iter()
                    .find(|(playlist_id, _)| playlist_id == &id)
                    .and_then(|(_, name)| name.clone())
            } else {
                None
            }
        }
        "channel" => find_saved_channel_name(saved, Some(&id)),
        "post" => find_saved_channel_name(saved, query.author_id.as_deref())
            .map(|author| post_tab_title(Some(&author))),
        _ => None,
    }
}

/// Whether a channel ID is one a backend can resolve. Other IDs, such as
/// custom URL names, only resolve through the channel page.
pub fn is_resolvable_channel_id(channel_id: &str) -> bool {
    channel_id.len() == 24
        && channel_id.starts_with("UC")
        && channel_id[2..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// What looking a title up asks the caller to do. The caller carries the
/// fetch out and answers with the title it found, if any; a playlist's
/// answer joins its title and channel with [`playlist_tab_title`], and a
/// post author's answer goes through [`post_tab_title`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleLookup {
    /// Saved data already has the title; no backend is contacted.
    Saved(String),
    /// Fetch the video's repair metadata and take its title.
    FetchWatch { video_id: String },
    /// Fetch the playlist's title and channel name.
    FetchPlaylist {
        playlist_id: String,
        uses_invidious: bool,
    },
    /// Fetch the channel's name.
    FetchChannel {
        channel_id: String,
        uses_invidious: bool,
    },
    /// Fetch the post author's name. Without an author, the caller checks
    /// saved data again and then uses the fallback.
    FetchPostAuthor {
        author_id: String,
        uses_invidious: bool,
    },
    /// Nothing to look up; the fallback title, if the route has one.
    Fallback(Option<String>),
}

/// The title of a page that the route alone gives, short of the one it
/// shows once loaded.
pub fn fallback_title(path: &str) -> Option<String> {
    // Without its author, like the post page
    path.starts_with("/post/").then(|| post_tab_title(None))
}

/// Plans looking up the title the route's page would show. Saved data is
/// preferred and only then is the selected backend asked. The caller says
/// whether the local API is supported and whether the backend preference
/// uses Invidious, which together pick the backend as the source does.
pub fn plan_title_lookup(
    path: &str,
    query: &TabTitleQuery,
    saved: &SavedTitles,
    supports_local_api: bool,
    backend_uses_invidious: bool,
) -> TitleLookup {
    if let Some(title) = find_saved_title(path, query, saved).filter(|title| !title.is_empty()) {
        return TitleLookup::Saved(title);
    }
    let uses_invidious = !supports_local_api || backend_uses_invidious;
    let Some((kind, id)) = route_id(path) else {
        return TitleLookup::Fallback(fallback_title(path));
    };
    match kind {
        "watch" => TitleLookup::FetchWatch { video_id: id },
        "playlist" => {
            if query.playlist_type.as_deref() == Some("user") {
                TitleLookup::Fallback(fallback_title(path))
            } else {
                TitleLookup::FetchPlaylist {
                    playlist_id: id,
                    uses_invidious,
                }
            }
        }
        "channel" => {
            if is_resolvable_channel_id(&id) {
                TitleLookup::FetchChannel {
                    channel_id: id,
                    uses_invidious,
                }
            } else {
                TitleLookup::Fallback(fallback_title(path))
            }
        }
        "post" => match query
            .author_id
            .as_deref()
            .filter(|author| is_resolvable_channel_id(author))
        {
            Some(author_id) => TitleLookup::FetchPostAuthor {
                author_id: author_id.to_string(),
                uses_invidious,
            },
            None => TitleLookup::Fallback(fallback_title(path)),
        },
        _ => TitleLookup::Fallback(fallback_title(path)),
    }
}

/// Matches the playlist page's title: its title and channel, whichever
/// the backend gave, joined. `None` when it gave neither, which the
/// source's empty string also counts as.
pub fn playlist_tab_title(title: Option<&str>, channel_name: Option<&str>) -> Option<String> {
    let parts: Vec<&str> = [title, channel_name]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" | "))
}

/// A tab, as far as titling it reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct UnloadedTab {
    pub id: String,
    pub is_unloaded: bool,
    pub title: Option<String>,
    pub route_path: String,
    pub route_full_path: String,
    pub query: TabTitleQuery,
}

/// Whether an unloaded tab shows its route or the fallback title, which a
/// lookup can still replace.
pub fn shows_placeholder(tab: &UnloadedTab) -> bool {
    tab.is_unloaded
        && (tab.title.as_deref() == Some(tab.route_full_path.as_str())
            || tab.title == fallback_title(&tab.route_path))
}

/// The title to give a tab whose lookup finished, or `None` to leave it
/// alone. Saved data can have loaded while the backend failed to answer,
/// so it is checked again, and then the fallback. A tab that has loaded
/// and set its own title in the meantime is left alone; a tab the store
/// does not list yet has not loaded either.
pub fn resolved_unloaded_tab_title(
    tab: Option<&UnloadedTab>,
    path: &str,
    looked_up: Option<String>,
    saved_title: Option<String>,
) -> Option<String> {
    let title = looked_up
        .filter(|title| !title.is_empty())
        .or_else(|| saved_title.filter(|title| !title.is_empty()))
        .or_else(|| fallback_title(path))?;
    if let Some(tab) = tab {
        if !shows_placeholder(tab) {
            return None;
        }
    }
    Some(title)
}

/// Tabs whose title is being looked up since they opened, which also asks
/// the backend.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingTabTitles {
    tab_ids: HashSet<String>,
}

impl PendingTabTitles {
    pub fn new() -> Self {
        PendingTabTitles::default()
    }

    pub fn begin(&mut self, tab_id: &str) {
        self.tab_ids.insert(tab_id.to_string());
    }

    pub fn finish(&mut self, tab_id: &str) {
        self.tab_ids.remove(tab_id);
    }

    pub fn contains(&self, tab_id: &str) -> bool {
        self.tab_ids.contains(tab_id)
    }
}

/// Titles unloaded tabs that still show their route or fallback title,
/// such as restored tabs whose title lookup failed or that came from
/// another device, from saved data as it loads. Never contacts a backend,
/// so restoring many tabs sends no requests. The caller runs this
/// whenever the saved data changes and applies the titles it returns;
/// tabs whose lookup is pending are covered too, so data loading after
/// that lookup failed still titles them, once the lookup is done.
pub fn titles_from_saved_data(
    tabs: &[UnloadedTab],
    saved: &SavedTitles,
    pending: &PendingTabTitles,
) -> Vec<(String, String)> {
    tabs.iter()
        .filter(|tab| shows_placeholder(tab))
        .filter_map(|tab| {
            let title = find_saved_title(&tab.route_path, &tab.query, saved)
                .or_else(|| fallback_title(&tab.route_path))?;
            if title.is_empty()
                || tab.title.as_deref() == Some(title.as_str())
                || pending.contains(&tab.id)
            {
                return None;
            }
            Some((tab.id.clone(), title))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> SavedTitles {
        SavedTitles {
            history_titles: vec![("watched".to_string(), Some("Watched Title".to_string()))],
            feed_caches: vec![
                vec![vec![(
                    "cached".to_string(),
                    Some("Cached Title".to_string()),
                )]],
                Vec::new(),
                Vec::new(),
            ],
            playlist_videos: vec![vec![(
                "in-playlist".to_string(),
                Some("Playlist Title".to_string()),
            )]],
            subscribed_channels: vec![("UCsubscribed".to_string(), Some("Subscribed".to_string()))],
            history_authors: vec![("UChistory".to_string(), Some("From History".to_string()))],
            user_playlists: vec![("mine".to_string(), Some("My Playlist".to_string()))],
        }
    }

    fn query() -> TabTitleQuery {
        TabTitleQuery::default()
    }

    #[test]
    fn saved_titles_come_from_history_caches_and_playlists() {
        let saved = saved();
        assert_eq!(
            find_saved_title("/watch/watched", &query(), &saved).as_deref(),
            Some("Watched Title")
        );
        assert_eq!(
            find_saved_title("/watch/cached", &query(), &saved).as_deref(),
            Some("Cached Title")
        );
        assert_eq!(
            find_saved_title("/watch/in-playlist", &query(), &saved).as_deref(),
            Some("Playlist Title")
        );
        assert_eq!(find_saved_title("/watch/unknown", &query(), &saved), None);
        // The route's ID is decoded, and more path may follow it.
        assert_eq!(
            find_saved_title("/watch/watched/extra", &query(), &saved).as_deref(),
            Some("Watched Title")
        );
    }

    #[test]
    fn channel_and_post_titles_come_from_subscriptions_and_history() {
        let saved = saved();
        assert_eq!(
            find_saved_title("/channel/UCsubscribed", &query(), &saved).as_deref(),
            Some("Subscribed")
        );
        // Links to handles keep them in the route.
        assert_eq!(
            find_saved_title("/channel/@handle", &query(), &saved).as_deref(),
            Some("@handle")
        );
        assert_eq!(
            find_saved_title("/channel/UChistory", &query(), &saved).as_deref(),
            Some("From History")
        );
        let post_query = TabTitleQuery {
            author_id: Some("UCsubscribed".to_string()),
            ..TabTitleQuery::default()
        };
        assert_eq!(
            find_saved_title("/post/abc", &post_query, &saved).as_deref(),
            Some("Community Post | Subscribed")
        );
        assert_eq!(find_saved_title("/post/abc", &query(), &saved), None);
        assert_eq!(
            fallback_title("/post/abc").as_deref(),
            Some("Community Post")
        );
        assert_eq!(fallback_title("/watch/abc"), None);
    }

    #[test]
    fn playlist_and_external_titles() {
        let saved = saved();
        let user_playlist = TabTitleQuery {
            playlist_type: Some("user".to_string()),
            ..TabTitleQuery::default()
        };
        assert_eq!(
            find_saved_title("/playlist/mine", &user_playlist, &saved).as_deref(),
            Some("My Playlist")
        );
        // A YouTube playlist's title is not in saved data.
        assert_eq!(find_saved_title("/playlist/mine", &query(), &saved), None);

        let external = TabTitleQuery {
            url: Some("https://www.example.com/watch?v=1".to_string()),
            ..TabTitleQuery::default()
        };
        assert_eq!(
            find_saved_title("/external-media", &external, &saved).as_deref(),
            Some("www.example.com")
        );
        assert_eq!(find_saved_title("/external-media", &query(), &saved), None);
        let platform = TabTitleQuery {
            platform_name: Some("Twitch".to_string()),
            ..TabTitleQuery::default()
        };
        assert_eq!(
            find_saved_title("/external-channel", &platform, &saved).as_deref(),
            Some("Twitch")
        );
    }

    #[test]
    fn lookups_prefer_saved_data_and_pick_the_backend() {
        let saved = saved();
        assert_eq!(
            plan_title_lookup("/watch/watched", &query(), &saved, true, false),
            TitleLookup::Saved("Watched Title".to_string())
        );
        assert_eq!(
            plan_title_lookup("/watch/unknown", &query(), &saved, true, false),
            TitleLookup::FetchWatch {
                video_id: "unknown".to_string()
            }
        );
        // Without the local API, Invidious answers.
        assert_eq!(
            plan_title_lookup("/playlist/PLexample", &query(), &saved, false, false),
            TitleLookup::FetchPlaylist {
                playlist_id: "PLexample".to_string(),
                uses_invidious: true,
            }
        );
        let channel_id = format!("UC{}", "a".repeat(22));
        assert_eq!(
            plan_title_lookup(
                &format!("/channel/{channel_id}"),
                &query(),
                &saved,
                true,
                true
            ),
            TitleLookup::FetchChannel {
                channel_id,
                uses_invidious: true,
            }
        );
        // Custom URL names only resolve through the channel page.
        assert_eq!(
            plan_title_lookup("/channel/CustomName", &query(), &saved, true, false),
            TitleLookup::Fallback(None)
        );
        assert_eq!(
            playlist_tab_title(Some("Title"), Some("Channel")).as_deref(),
            Some("Title | Channel")
        );
        assert_eq!(
            playlist_tab_title(Some("Title"), None).as_deref(),
            Some("Title")
        );
        assert_eq!(playlist_tab_title(None, None), None);
    }

    fn tab(id: &str, title: &str, path: &str) -> UnloadedTab {
        UnloadedTab {
            id: id.to_string(),
            is_unloaded: true,
            title: Some(title.to_string()),
            route_path: path.to_string(),
            route_full_path: path.to_string(),
            query: TabTitleQuery::default(),
        }
    }

    #[test]
    fn only_placeholder_tabs_are_retitled() {
        let placeholder = tab("1", "/watch/watched", "/watch/watched");
        assert!(shows_placeholder(&placeholder));
        let loaded = UnloadedTab {
            is_unloaded: false,
            ..placeholder.clone()
        };
        assert!(!shows_placeholder(&loaded));
        let own_title = tab("1", "Its Own Title", "/watch/watched");
        assert!(!shows_placeholder(&own_title));

        // The lookup's answer wins, then saved data, then the fallback.
        assert_eq!(
            resolved_unloaded_tab_title(
                Some(&placeholder),
                "/watch/watched",
                Some("Looked Up".to_string()),
                Some("Saved".to_string()),
            )
            .as_deref(),
            Some("Looked Up")
        );
        assert_eq!(
            resolved_unloaded_tab_title(
                Some(&placeholder),
                "/watch/watched",
                None,
                Some("Saved".to_string()),
            )
            .as_deref(),
            Some("Saved")
        );
        assert_eq!(
            resolved_unloaded_tab_title(
                Some(&own_title),
                "/watch/watched",
                None,
                Some("Saved".to_string())
            ),
            None
        );
        // A tab the store does not list yet has not loaded either.
        assert_eq!(
            resolved_unloaded_tab_title(None, "/post/abc", None, None).as_deref(),
            Some("Community Post")
        );
    }

    #[test]
    fn saved_data_titles_restored_tabs_without_a_backend() {
        let saved = saved();
        let mut pending = PendingTabTitles::new();
        pending.begin("pending");
        let tabs = vec![
            tab("1", "/watch/watched", "/watch/watched"),
            tab("pending", "/watch/cached", "/watch/cached"),
            tab("2", "/post/abc", "/post/abc"),
            tab("3", "Already Titled", "/watch/watched"),
        ];
        assert_eq!(
            titles_from_saved_data(&tabs, &saved, &pending),
            vec![
                ("1".to_string(), "Watched Title".to_string()),
                ("2".to_string(), "Community Post".to_string()),
            ]
        );
        pending.finish("pending");
        assert_eq!(titles_from_saved_data(&tabs, &saved, &pending).len(), 3);
    }
}
