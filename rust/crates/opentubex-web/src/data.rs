//! Application data wiring: the Rust shape of the Vuex store state
//! (`src/renderer/store/modules/{profiles,settings,history,playlists}.js`),
//! route parsing mirroring `src/renderer/router/index.js`, and the
//! [`DataSource`] trait the shell implements (Tauri commands on
//! desktop/mobile, fetch on web). Screens consume plain models; the
//! shell owns storage and networking, so this module has no I/O and
//! no dependencies beyond `serde_json`.

use serde_json::{Map, Value};

use crate::screens::library::{
    channels_from_values, history_from_values, playlists_from_values, ChannelSummary, HistoryEntry,
    PlaylistSummary,
};

/// `MAIN_PROFILE_ID` in `src/constants.js`: the built-in profile
/// holding every subscription unless a profile is `separate`.
pub const MAIN_PROFILE_ID: &str = "allChannels";

// ---- routing ----

/// One route from `src/renderer/router/index.js`. Conditional routes
/// (`Trending` needs the local API, `RemovedVideos` Electron, the
/// external/Twitch routes yt-dlp) parse unconditionally; the shell
/// redirects to `/` when its build lacks the feature, like the Vue
/// router's redirect entries. `/settings`, `/settings/profile`,
/// `/downloads`, and `/about` open in the settings window in Vue and
/// redirect to `/` in the main window, hence [`Route::RedirectRoot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// `/`, the landing page placeholder replaced at startup.
    Default,
    Home,
    Subscriptions,
    SubscribedChannels,
    Trending,
    Popular,
    UserPlaylists,
    History,
    Stats,
    Notes,
    RemovedVideos,
    Search {
        query: String,
    },
    Playlist {
        id: String,
    },
    Channel {
        id: String,
        tab: Option<String>,
    },
    Watch {
        id: String,
    },
    ExternalMedia,
    ExternalChannel,
    ExternalPlaylist,
    ExternalCategory,
    Twitch,
    Hashtag {
        tag: String,
    },
    Post {
        id: String,
    },
    RedirectRoot,
}

/// Parses a hash-history path (`#/watch/abc`, `/watch/abc?t=1`) into
/// a route, percent-decoding parameters like vue-router does.
/// Returns `None` for unknown paths, missing parameters, and extra
/// segments, where Vue would match nothing.
pub fn parse_route(path: &str) -> Option<Route> {
    let path = path.strip_prefix('#').unwrap_or(path);
    let path = path.split(['?', '&']).next().unwrap_or(path);
    let segments: Vec<String> = path
        .trim_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(percent_decode)
        .collect();
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    Some(match segments.as_slice() {
        [] => Route::Default,
        ["home"] => Route::Home,
        ["subscriptions"] => Route::Subscriptions,
        ["subscribedchannels"] => Route::SubscribedChannels,
        ["trending"] => Route::Trending,
        ["popular"] => Route::Popular,
        ["userplaylists"] => Route::UserPlaylists,
        ["history"] => Route::History,
        ["stats"] => Route::Stats,
        ["notes"] => Route::Notes,
        ["removed-videos"] => Route::RemovedVideos,
        ["settings"] | ["settings", "profile"] | ["downloads"] | ["about"] => Route::RedirectRoot,
        ["external-media"] => Route::ExternalMedia,
        ["external-channel"] => Route::ExternalChannel,
        ["external-playlist"] => Route::ExternalPlaylist,
        ["external-category"] => Route::ExternalCategory,
        ["twitch"] => Route::Twitch,
        ["search", query] => Route::Search {
            query: (*query).to_owned(),
        },
        ["playlist", id] => Route::Playlist {
            id: (*id).to_owned(),
        },
        ["channel", id] => Route::Channel {
            id: (*id).to_owned(),
            tab: None,
        },
        ["channel", id, tab] => Route::Channel {
            id: (*id).to_owned(),
            tab: Some((*tab).to_owned()),
        },
        ["watch", id] => Route::Watch {
            id: (*id).to_owned(),
        },
        ["hashtag", tag] => Route::Hashtag {
            tag: (*tag).to_owned(),
        },
        ["post", id] => Route::Post {
            id: (*id).to_owned(),
        },
        _ => return None,
    })
}

impl Route {
    /// The canonical path for this route, percent-encoding
    /// parameters. `RedirectRoot` maps to `/`, its Vue target.
    pub fn to_path(&self) -> String {
        let encode = percent_encode;
        match self {
            Route::Default | Route::RedirectRoot => "/".to_owned(),
            Route::Home => "/home".to_owned(),
            Route::Subscriptions => "/subscriptions".to_owned(),
            Route::SubscribedChannels => "/subscribedchannels".to_owned(),
            Route::Trending => "/trending".to_owned(),
            Route::Popular => "/popular".to_owned(),
            Route::UserPlaylists => "/userplaylists".to_owned(),
            Route::History => "/history".to_owned(),
            Route::Stats => "/stats".to_owned(),
            Route::Notes => "/notes".to_owned(),
            Route::RemovedVideos => "/removed-videos".to_owned(),
            Route::ExternalMedia => "/external-media".to_owned(),
            Route::ExternalChannel => "/external-channel".to_owned(),
            Route::ExternalPlaylist => "/external-playlist".to_owned(),
            Route::ExternalCategory => "/external-category".to_owned(),
            Route::Twitch => "/twitch".to_owned(),
            Route::Search { query } => format!("/search/{}", encode(query)),
            Route::Playlist { id } => format!("/playlist/{}", encode(id)),
            Route::Channel { id, tab: None } => format!("/channel/{}", encode(id)),
            Route::Channel { id, tab: Some(tab) } => {
                format!("/channel/{}/{}", encode(id), encode(tab))
            }
            Route::Watch { id } => format!("/watch/{}", encode(id)),
            Route::Hashtag { tag } => format!("/hashtag/{}", encode(tag)),
            Route::Post { id } => format!("/post/{}", encode(id)),
        }
    }
}

/// Decodes `%XX` escapes as UTF-8, leaving invalid escapes literal
/// instead of throwing like `decodeURIComponent`. `+` stays literal:
/// in a path segment it is not a space.
fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |at: usize| (bytes.get(at).copied().unwrap_or(0) as char).to_digit(16);
        if bytes[index] == b'%' {
            if let (Some(high), Some(low)) = (hex(index + 1), hex(index + 2)) {
                decoded.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Encodes everything outside the unreserved set, matching what
/// vue-router accepts back through [`parse_route`].
fn percent_encode(segment: &str) -> String {
    let mut encoded = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

// ---- state ----

/// One profile from `store/modules/profiles.js`. Subscriptions stay
/// as raw documents (`{id, name, thumbnail, ...}` plus per-channel
/// settings the screens do not read) so saving a profile back does
/// not drop fields this layer does not model.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub bg_color: String,
    pub text_color: String,
    /// Keeps its own subscriptions instead of sharing the main
    /// profile's (`separate` in the Vue store).
    pub separate: bool,
    pub subscriptions: Vec<Value>,
}

impl Profile {
    pub fn from_value(doc: &Value) -> Self {
        let text = |key: &str| {
            doc.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            id: text("_id"),
            name: text("name"),
            bg_color: text("bgColor"),
            text_color: text("textColor"),
            separate: doc
                .get("separate")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            subscriptions: doc
                .get("subscriptions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// The storage document, preserving unmodeled subscription
    /// fields. Profile-level extras (icon, settings) are the
    /// shell's to merge back if it rewrites whole documents.
    pub fn to_value(&self) -> Value {
        serde_json::json!({
            "_id": self.id,
            "name": self.name,
            "bgColor": self.bg_color,
            "textColor": self.text_color,
            "separate": self.separate,
            "subscriptions": self.subscriptions,
        })
    }
}

/// The application state screens read, mirroring the Vuex modules:
/// profiles with the active one, the settings map (defaults merged
/// by the shell, like `createDefaultSettings`), watch history, and
/// user playlists.
#[derive(Clone, Debug, PartialEq)]
pub struct AppData {
    pub profiles: Vec<Profile>,
    pub active_profile_id: String,
    pub settings: Map<String, Value>,
    pub history: Vec<HistoryEntry>,
    pub playlists: Vec<PlaylistSummary>,
}

impl Default for AppData {
    /// The Vue store's initial state: only the main profile.
    fn default() -> Self {
        Self {
            profiles: vec![Profile {
                id: MAIN_PROFILE_ID.to_owned(),
                name: "All Channels".to_owned(),
                bg_color: String::new(),
                text_color: String::new(),
                separate: false,
                subscriptions: Vec::new(),
            }],
            active_profile_id: MAIN_PROFILE_ID.to_owned(),
            settings: Map::new(),
            history: Vec::new(),
            playlists: Vec::new(),
        }
    }
}

impl AppData {
    /// Builds state from storage documents. Profiles without an ID
    /// are dropped; an unknown `active_profile_id` falls back to
    /// the main profile, then the first profile, like the Vue
    /// getters resolving a deleted active profile.
    pub fn from_values(
        profiles: &[Value],
        active_profile_id: &str,
        settings: Value,
        history: &[Value],
        playlists: &[Value],
    ) -> Self {
        let profiles: Vec<Profile> = profiles
            .iter()
            .map(Profile::from_value)
            .filter(|profile| !profile.id.is_empty())
            .collect();
        let mut data = Self {
            profiles,
            active_profile_id: active_profile_id.to_owned(),
            settings: match settings {
                Value::Object(map) => map,
                _ => Map::new(),
            },
            history: history_from_values(history),
            playlists: playlists_from_values(playlists),
        };
        if data.profiles.is_empty() {
            data = Self {
                settings: data.settings,
                history: data.history,
                playlists: data.playlists,
                ..Self::default()
            };
        }
        if !data
            .profiles
            .iter()
            .any(|profile| profile.id == data.active_profile_id)
        {
            data.active_profile_id = data
                .profiles
                .iter()
                .find(|profile| profile.id == MAIN_PROFILE_ID)
                .unwrap_or(&data.profiles[0])
                .id
                .clone();
        }
        data
    }

    pub fn active_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|profile| profile.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    /// Switches the active profile; `false` if no such profile.
    pub fn set_active_profile(&mut self, id: &str) -> bool {
        if self.profiles.iter().any(|profile| profile.id == id) {
            self.active_profile_id = id.to_owned();
            true
        } else {
            false
        }
    }

    /// The active profile's subscriptions as the channel grid
    /// shows them, in name order.
    pub fn subscriptions(&self) -> Vec<ChannelSummary> {
        channels_from_values(&self.active_profile().subscriptions)
    }

    pub fn is_subscribed(&self, channel_id: &str) -> bool {
        self.active_profile()
            .subscriptions
            .iter()
            .any(|channel| channel.get("id").and_then(Value::as_str) == Some(channel_id))
    }

    /// Adds a subscription document to the active profile;
    /// `false` when it has no ID or is already subscribed.
    pub fn add_subscription(&mut self, channel: Value) -> bool {
        let Some(id) = channel.get("id").and_then(Value::as_str) else {
            return false;
        };
        if id.is_empty() || self.is_subscribed(id) {
            return false;
        }
        let active = self.active_profile_id.clone();
        if let Some(profile) = self.profiles.iter_mut().find(|p| p.id == active) {
            profile.subscriptions.push(channel);
            return true;
        }
        false
    }

    /// Removes a subscription from the active profile; `false`
    /// when it was not subscribed.
    pub fn remove_subscription(&mut self, channel_id: &str) -> bool {
        let active = self.active_profile_id.clone();
        let Some(profile) = self.profiles.iter_mut().find(|p| p.id == active) else {
            return false;
        };
        let before = profile.subscriptions.len();
        profile
            .subscriptions
            .retain(|channel| channel.get("id").and_then(Value::as_str) != Some(channel_id));
        profile.subscriptions.len() != before
    }

    pub fn setting(&self, key: &str) -> Option<&Value> {
        self.settings.get(key)
    }

    pub fn setting_bool(&self, key: &str, fallback: bool) -> bool {
        self.setting(key)
            .and_then(Value::as_bool)
            .unwrap_or(fallback)
    }

    pub fn setting_str<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.setting(key)
            .and_then(Value::as_str)
            .unwrap_or(fallback)
    }

    pub fn playlist(&self, id: &str) -> Option<&PlaylistSummary> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    /// Profile documents for the shell to persist after a change.
    pub fn profiles_to_values(&self) -> Vec<Value> {
        self.profiles.iter().map(Profile::to_value).collect()
    }
}

// ---- shell boundary ----

/// The configured Invidious instance (`defaultInvidiousInstance`
/// setting), normalized like `normalizeInvidiousInstanceUrl` in
/// `src/apiBackends.js`: credentials stripped (they live in their
/// own setting), trailing slashes removed. `None` when unset or not
/// an http(s) URL, which the shell shows as a configuration error
/// instead of guessing an instance.
pub fn invidious_instance(data: &AppData) -> Option<String> {
    let raw = data.setting_str("defaultInvidiousInstance", "").trim();
    let (scheme, rest) = raw.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    // Strip any userinfo: `user:password@host` keeps only the host.
    let rest = match rest.split_once('/') {
        Some((authority, path)) => {
            let host = authority.rsplit('@').next().unwrap_or(authority);
            format!("{host}/{path}")
        }
        None => rest.rsplit('@').next().unwrap_or(rest).to_owned(),
    };
    let instance = format!("{scheme}://{}", rest.trim_end_matches('/'));
    let host = instance
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_default();
    if host.is_empty() || instance.chars().any(char::is_whitespace) {
        return None;
    }
    Some(instance)
}

/// Invidious API URLs a parameterized route fetches, mirroring
/// `invidiousAPICall`'s `{instance}/api/v1/{resource}/{id}` shape in
/// `opentubex-net`. Channel tabs with their own endpoint fetch the
/// channel document first (header) and the tab document second;
/// home/about read everything from the channel document. Empty for
/// routes that need no fetch.
pub fn route_api_urls(instance: &str, route: &Route) -> Vec<String> {
    let base = format!("{instance}/api/v1");
    match route {
        Route::Search { query } => {
            vec![format!("{base}/search/?q={}&page=1", percent_encode(query))]
        }
        Route::Watch { id } => vec![format!("{base}/videos/{}", percent_encode(id))],
        Route::Playlist { id } => vec![format!("{base}/playlists/{}", percent_encode(id))],
        Route::Channel { id, tab } => {
            let channel = format!("{base}/channels/{}", percent_encode(id));
            // Tab names as the screens use them; the API calls the
            // live tab `streams` (see `get_channel_info` in net).
            let tab_endpoint = match tab.as_deref() {
                Some("videos") => Some("videos"),
                Some("shorts") => Some("shorts"),
                Some("live") => Some("streams"),
                Some("playlists") => Some("playlists"),
                _ => None,
            };
            match tab_endpoint {
                Some(endpoint) => vec![channel.clone(), format!("{channel}/{endpoint}")],
                None => vec![channel],
            }
        }
        _ => Vec::new(),
    }
}

/// One fetched document's `error` field as an error, like
/// `invidiousAPICall` deciding on the body even for error statuses.
fn document_error(doc: &Value) -> Option<String> {
    match doc.get("error") {
        Some(Value::String(message)) => Some(message.clone()),
        Some(other) => Some(other.to_string()),
        None => None,
    }
}

/// The widest image URL from an Invidious thumbnail/banner array
/// (`[{url, width, height}]`), or the value itself when a document
/// already carries a plain string.
fn widest_image_url(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(url)) => url.clone(),
        Some(Value::Array(images)) => images
            .iter()
            .max_by_key(|image| image.get("width").and_then(Value::as_i64).unwrap_or(0))
            .and_then(|image| image.get("url"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}

/// Merges the documents [`route_api_urls`] fetched into the one
/// document the screen reads. Channel documents get their image
/// arrays flattened to the strings `ChannelInfo::from_value`
/// expects, tab names mapped back to screen names, and the tab
/// rows (or `latestVideos` on home) under `tabItems`. An `error`
/// field in any document fails the whole route.
pub fn merge_route_documents(route: &Route, mut docs: Vec<Value>) -> Result<Value, String> {
    for doc in &docs {
        if let Some(error) = document_error(doc) {
            return Err(error);
        }
    }
    if docs.is_empty() {
        return Err("no document fetched for this route".to_owned());
    }
    if !matches!(route, Route::Channel { .. }) {
        return Ok(docs.remove(0));
    }
    let tab_doc = if docs.len() > 1 {
        Some(docs.remove(1))
    } else {
        None
    };
    let mut channel = docs.remove(0);
    let Some(object) = channel.as_object_mut() else {
        return Err("channel document is not an object".to_owned());
    };
    for key in ["authorThumbnails", "authorBanners"] {
        let url = widest_image_url(object.get(key));
        object.insert(key.to_owned(), Value::String(url));
    }
    if let Some(tabs) = object.get_mut("tabs").and_then(Value::as_array_mut) {
        for tab in tabs.iter_mut() {
            match tab.as_str() {
                Some("streams") => *tab = Value::String("live".to_owned()),
                Some("posts") => *tab = Value::String("community".to_owned()),
                _ => {}
            }
        }
    }
    let items = match &tab_doc {
        // Tab endpoints answer `{videos: [...]}` or
        // `{playlists: [...]}`; a bare array is kept as is.
        Some(doc) => doc
            .get("videos")
            .or_else(|| doc.get("playlists"))
            .cloned()
            .unwrap_or_else(|| doc.clone()),
        None => object
            .get("latestVideos")
            .cloned()
            .unwrap_or(Value::Array(Vec::new())),
    };
    object.insert("tabItems".to_owned(), items);
    Ok(channel)
}

/// What the shell (Tauri commands or web fetch) supplies. Methods
/// are synchronous at this layer: an async shell resolves its
/// futures before handing state over, keeping screens testable on
/// the host. Errors are the shell's own type.
pub trait DataSource {
    type Error;

    /// Loads the full application state at startup.
    fn load_app_data(&self) -> Result<AppData, Self::Error>;

    /// Persists one changed setting (`updateSetting` in Vue).
    fn save_setting(&self, key: &str, value: &Value) -> Result<(), Self::Error>;

    /// Persists profiles and the active profile after a change.
    fn save_profiles(&self, data: &AppData) -> Result<(), Self::Error>;

    /// Fetches the document a parameterized route needs (watch,
    /// channel, playlist, search, hashtag, post). Static routes
    /// read from [`AppData`] and need no fetch, hence the default.
    fn load_route(&self, _route: &Route) -> Result<Value, Self::Error> {
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_static_and_default_routes() {
        assert_eq!(parse_route("/"), Some(Route::Default));
        assert_eq!(parse_route(""), Some(Route::Default));
        assert_eq!(parse_route("#/home"), Some(Route::Home));
        assert_eq!(parse_route("/subscriptions/"), Some(Route::Subscriptions));
        assert_eq!(
            parse_route("/subscribedchannels"),
            Some(Route::SubscribedChannels)
        );
        assert_eq!(parse_route("/userplaylists"), Some(Route::UserPlaylists));
        assert_eq!(parse_route("/history"), Some(Route::History));
        assert_eq!(parse_route("/stats"), Some(Route::Stats));
        assert_eq!(parse_route("/notes"), Some(Route::Notes));
        assert_eq!(parse_route("/twitch"), Some(Route::Twitch));
        assert_eq!(parse_route("/settings"), Some(Route::RedirectRoot));
        assert_eq!(parse_route("/settings/profile"), Some(Route::RedirectRoot));
        assert_eq!(parse_route("/about"), Some(Route::RedirectRoot));
        assert_eq!(parse_route("/nope"), None);
        assert_eq!(parse_route("/home/extra"), None);
    }

    #[test]
    fn parses_parameterized_routes() {
        assert_eq!(
            parse_route("/watch/dQw4w9WgXcQ?t=42"),
            Some(Route::Watch {
                id: "dQw4w9WgXcQ".to_owned()
            })
        );
        assert_eq!(
            parse_route("/channel/UC123"),
            Some(Route::Channel {
                id: "UC123".to_owned(),
                tab: None
            })
        );
        assert_eq!(
            parse_route("/channel/UC123/videos"),
            Some(Route::Channel {
                id: "UC123".to_owned(),
                tab: Some("videos".to_owned())
            })
        );
        assert_eq!(
            parse_route("/search/lofi%20beats"),
            Some(Route::Search {
                query: "lofi beats".to_owned()
            })
        );
        assert_eq!(
            parse_route("/playlist/PL123"),
            Some(Route::Playlist {
                id: "PL123".to_owned()
            })
        );
        assert_eq!(
            parse_route("/hashtag/rust"),
            Some(Route::Hashtag {
                tag: "rust".to_owned()
            })
        );
        assert_eq!(
            parse_route("/post/Ugkx123"),
            Some(Route::Post {
                id: "Ugkx123".to_owned()
            })
        );
        assert_eq!(parse_route("/watch"), None);
        assert_eq!(parse_route("/watch/a/b"), None);
        assert_eq!(parse_route("/channel/UC123/videos/extra"), None);
    }

    #[test]
    fn route_paths_round_trip() {
        for route in [
            Route::Default,
            Route::Home,
            Route::History,
            Route::Search {
                query: "a/b c+d".to_owned(),
            },
            Route::Channel {
                id: "UC 1".to_owned(),
                tab: Some("live".to_owned()),
            },
            Route::Watch { id: "x".to_owned() },
            Route::Hashtag {
                tag: "c++".to_owned(),
            },
        ] {
            assert_eq!(parse_route(&route.to_path()), Some(route));
        }
        assert_eq!(Route::RedirectRoot.to_path(), "/");
    }

    fn sample() -> AppData {
        AppData::from_values(
            &[
                json!({"_id": "allChannels", "name": "All Channels",
                "subscriptions": [
                    {"id": "UC2", "name": "Beta", "feedTypes": ["videos"]},
                    {"id": "UC1", "name": "alpha", "thumbnail": "t.png"}
                ]}),
                json!({"_id": "p2", "name": "Music", "separate": true,
                       "subscriptions": [{"id": "UC9", "name": "Nine"}]}),
                json!({"name": "no id"}),
            ],
            "p2",
            json!({"theme": "dark", "autoplay": true}),
            &[json!({"videoId": "v1", "title": "One", "timeWatched": 1000})],
            &[json!({"_id": "pl1", "playlistName": "Later",
                     "videos": [{"videoId": "v1"}]})],
        )
    }

    #[test]
    fn state_from_values() {
        let data = sample();
        assert_eq!(data.profiles.len(), 2);
        assert_eq!(data.active_profile().name, "Music");
        assert!(data.active_profile().separate);
        assert_eq!(data.subscriptions()[0].id, "UC9");
        assert_eq!(data.setting_str("theme", "light"), "dark");
        assert!(data.setting_bool("autoplay", false));
        assert_eq!(data.setting_str("missing", "light"), "light");
        assert_eq!(data.history[0].video_id, "v1");
        assert_eq!(data.playlist("pl1").map(|p| p.video_count), Some(1));
        assert_eq!(data.playlist("nope"), None);
    }

    #[test]
    fn unknown_active_profile_falls_back_to_main() {
        let mut data = sample();
        assert!(!data.set_active_profile("ghost"));
        assert!(data.set_active_profile(MAIN_PROFILE_ID));
        let names: Vec<String> = data.subscriptions().into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["alpha", "Beta"]);

        let rebuilt = AppData::from_values(&[], "ghost", json!(null), &[], &[]);
        assert_eq!(rebuilt.active_profile_id, MAIN_PROFILE_ID);
        assert_eq!(rebuilt.active_profile().name, "All Channels");
    }

    #[test]
    fn subscription_changes_stay_in_active_profile() {
        let mut data = sample();
        assert!(data.is_subscribed("UC9"));
        assert!(!data.add_subscription(json!({"id": "UC9", "name": "Dupe"})));
        assert!(!data.add_subscription(json!({"name": "No ID"})));
        assert!(data.add_subscription(json!({"id": "UC7", "name": "Seven"})));
        assert!(data.remove_subscription("UC9"));
        assert!(!data.remove_subscription("UC9"));
        assert!(data.set_active_profile(MAIN_PROFILE_ID));
        assert!(!data.is_subscribed("UC7"));
        // Unmodeled subscription fields survive a save round trip.
        let saved = data.profiles_to_values();
        assert_eq!(saved[0]["subscriptions"][0]["feedTypes"], json!(["videos"]));
    }

    #[test]
    fn invidious_instance_normalizes_and_rejects() {
        let mut data = AppData::default();
        assert_eq!(invidious_instance(&data), None);
        data.settings.insert(
            "defaultInvidiousInstance".into(),
            json!("https://user:secret@inv.example///"),
        );
        assert_eq!(
            invidious_instance(&data).as_deref(),
            Some("https://inv.example")
        );
        data.settings.insert(
            "defaultInvidiousInstance".into(),
            json!("http://localhost:3000/invidious/"),
        );
        assert_eq!(
            invidious_instance(&data).as_deref(),
            Some("http://localhost:3000/invidious")
        );
        for bad in [
            "",
            "inv.example",
            "ftp://inv.example",
            "https://",
            "https://a b",
        ] {
            data.settings
                .insert("defaultInvidiousInstance".into(), json!(bad));
            assert_eq!(invidious_instance(&data), None, "{bad}");
        }
    }

    #[test]
    fn route_api_urls_cover_parameterized_routes() {
        let instance = "https://inv.example";
        assert_eq!(
            route_api_urls(
                instance,
                &Route::Search {
                    query: "lofi beats".into()
                }
            ),
            ["https://inv.example/api/v1/search/?q=lofi%20beats&page=1"]
        );
        assert_eq!(
            route_api_urls(instance, &Route::Watch { id: "v1".into() }),
            ["https://inv.example/api/v1/videos/v1"]
        );
        assert_eq!(
            route_api_urls(instance, &Route::Playlist { id: "PL1".into() }),
            ["https://inv.example/api/v1/playlists/PL1"]
        );
        assert_eq!(
            route_api_urls(
                instance,
                &Route::Channel {
                    id: "UC1".into(),
                    tab: Some("live".into())
                }
            ),
            [
                "https://inv.example/api/v1/channels/UC1",
                "https://inv.example/api/v1/channels/UC1/streams"
            ]
        );
        assert_eq!(
            route_api_urls(
                instance,
                &Route::Channel {
                    id: "UC1".into(),
                    tab: None
                }
            ),
            ["https://inv.example/api/v1/channels/UC1"]
        );
        assert!(route_api_urls(instance, &Route::History).is_empty());
    }

    #[test]
    fn merge_channel_documents_flattens_images_and_tab_rows() {
        let route = Route::Channel {
            id: "UC1".into(),
            tab: Some("videos".into()),
        };
        let merged = merge_route_documents(
            &route,
            vec![
                json!({
                    "authorId": "UC1", "author": "Chan",
                    "authorThumbnails": [
                        {"url": "small.png", "width": 48},
                        {"url": "big.png", "width": 176}
                    ],
                    "authorBanners": [{"url": "banner.png", "width": 1280}],
                    "tabs": ["videos", "streams", "posts"],
                    "latestVideos": [{"videoId": "old"}]
                }),
                json!({"videos": [{"videoId": "v1", "title": "One"}]}),
            ],
        )
        .unwrap();
        assert_eq!(merged["authorThumbnails"], json!("big.png"));
        assert_eq!(merged["authorBanners"], json!("banner.png"));
        assert_eq!(merged["tabs"], json!(["videos", "live", "community"]));
        assert_eq!(merged["tabItems"][0]["videoId"], json!("v1"));

        // Home reads latestVideos; an error field fails the route.
        let home = Route::Channel {
            id: "UC1".into(),
            tab: None,
        };
        let merged = merge_route_documents(
            &home,
            vec![json!({"authorId": "UC1", "latestVideos": [{"videoId": "v9"}]})],
        )
        .unwrap();
        assert_eq!(merged["tabItems"][0]["videoId"], json!("v9"));
        assert_eq!(
            merge_route_documents(&home, vec![json!({"error": "Channel not found"})]),
            Err("Channel not found".to_owned())
        );
        assert!(merge_route_documents(&home, Vec::new()).is_err());
    }

    struct FakeShell;

    impl DataSource for FakeShell {
        type Error = String;

        fn load_app_data(&self) -> Result<AppData, String> {
            Ok(sample())
        }

        fn save_setting(&self, _key: &str, _value: &Value) -> Result<(), String> {
            Ok(())
        }

        fn save_profiles(&self, _data: &AppData) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn data_source_defaults_to_no_route_fetch() {
        let shell = FakeShell;
        assert_eq!(shell.load_app_data().unwrap().profiles.len(), 2);
        assert_eq!(shell.load_route(&Route::History).unwrap(), Value::Null);
        assert!(shell.save_setting("theme", &json!("dark")).is_ok());
    }
}
