//! Application data wiring: the Rust shape of the Vuex store state
//! (`src/renderer/store/modules/{profiles,settings,history,playlists}.js`),
//! route parsing mirroring `src/renderer/router/index.js`, and the
//! [`DataSource`] trait the shell implements (Tauri commands on
//! desktop/mobile, fetch on web). Screens consume plain models; the
//! shell owns storage and networking, so this module has no I/O;
//! pure logic already ported to `opentubex-core` is reused from
//! there instead of duplicated here.

use serde_json::{json, Map, Value};

use crate::screens::library::{
    channels_from_values, history_from_values, playlists_from_values, ChannelSummary, HistoryEntry,
    PlaylistSummary,
};

/// `MAIN_PROFILE_ID` in `src/constants.js`: the built-in profile
/// holding every subscription unless a profile is `separate`.
pub use opentubex_core::profile_switching::MAIN_PROFILE_ID;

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
    /// External/Twitch page with its query target
    /// ([`ExternalTarget`]); the query is the route.
    External(ExternalTarget),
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
/// Static segments match case-insensitively and one trailing slash
/// is allowed (vue-router's `sensitive: false`, `strict: false`
/// defaults, which `router/index.js` does not override); parameters
/// keep their case, so a channel tab keeps the spelling the URL
/// used. `&` stays inside a parameter (only `?` starts the query
/// and `#` the fragment). Returns `None` for unknown paths,
/// missing parameters, empty segments, and extra segments, where
/// Vue would match nothing.
pub fn parse_route(path: &str) -> Option<Route> {
    // External/Twitch routes carry their target in the query
    // (`?platform=…&id=…`, `?url=…`), so they parse whole.
    let bare = path.strip_prefix('#').unwrap_or(path);
    let head = bare
        .split(['?', '#'])
        .next()
        .unwrap_or(bare)
        .trim_matches('/')
        .to_ascii_lowercase();
    if matches!(
        head.as_str(),
        "external-home"
            | "external-media"
            | "external-channel"
            | "external-playlist"
            | "external-category"
            | "twitch"
    ) {
        return parse_external_target(path).map(Route::External);
    }
    let path = bare;
    let path = path.split(['?', '#']).next().unwrap_or(path);
    if path.contains("//") {
        return None;
    }
    let trimmed = path.strip_prefix('/').unwrap_or(path);
    let trimmed = trimmed.strip_suffix('/').unwrap_or(trimmed);
    let segments: Vec<String> = if trimmed.is_empty() {
        Vec::new()
    } else {
        trimmed.split('/').map(percent_decode).collect()
    };
    if segments.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    let head = segments.first().map(|segment| segment.to_ascii_lowercase());
    let param = |index: usize| segments[index].clone();
    Some(match (head.as_deref(), segments.len()) {
        (None, 0) => Route::Default,
        (Some("home"), 1) => Route::Home,
        (Some("subscriptions"), 1) => Route::Subscriptions,
        (Some("subscribedchannels"), 1) => Route::SubscribedChannels,
        (Some("trending"), 1) => Route::Trending,
        (Some("popular"), 1) => Route::Popular,
        (Some("userplaylists"), 1) => Route::UserPlaylists,
        (Some("history"), 1) => Route::History,
        (Some("stats"), 1) => Route::Stats,
        (Some("notes"), 1) => Route::Notes,
        (Some("removed-videos"), 1) => Route::RemovedVideos,
        (Some("settings"), 1) | (Some("downloads"), 1) | (Some("about"), 1) => Route::RedirectRoot,
        (Some("settings"), 2) if segments[1].eq_ignore_ascii_case("profile") => Route::RedirectRoot,
        (Some("search"), 2) => Route::Search { query: param(1) },
        (Some("playlist"), 2) => Route::Playlist { id: param(1) },
        (Some("channel"), 2) => Route::Channel {
            id: param(1),
            tab: None,
        },
        (Some("channel"), 3) => Route::Channel {
            id: param(1),
            tab: Some(param(2)),
        },
        (Some("watch"), 2) => Route::Watch { id: param(1) },
        (Some("hashtag"), 2) => Route::Hashtag { tag: param(1) },
        (Some("post"), 2) => Route::Post { id: param(1) },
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
            Route::External(target) => target.to_path(),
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
/// settings the screens do not read) and unmodeled profile fields
/// (`icon`, `playlistBookmarks`, anything a newer JS build adds)
/// stay in [`Profile::extras`], so saving a profile back does not
/// drop fields this layer does not model.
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
    /// Every other field of the storage document, verbatim.
    pub extras: Map<String, Value>,
}

impl Profile {
    pub fn from_value(doc: &Value) -> Self {
        let text = |key: &str| {
            doc.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let mut extras: Map<String, Value> = doc
            .as_object()
            .map(|object| {
                object
                    .iter()
                    .filter(|(key, _)| {
                        !matches!(
                            key.as_str(),
                            "_id" | "name" | "bgColor" | "textColor" | "separate" | "subscriptions"
                        )
                    })
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        // `withDefaultProfileIcon`: only the main profile gains
        // the default icon when it has none.
        if text("_id") == MAIN_PROFILE_ID && extras.get("icon").is_none_or(Value::is_null) {
            extras.insert(
                "icon".to_owned(),
                serde_json::json!({ "type": "icon", "value": "circle-user" }),
            );
        }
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
            extras,
        }
    }

    /// The storage document, preserving unmodeled profile and
    /// subscription fields. Modeled fields win over a stale copy
    /// in `extras`.
    pub fn to_value(&self) -> Value {
        let mut doc = self.extras.clone();
        doc.insert("_id".to_owned(), Value::String(self.id.clone()));
        doc.insert("name".to_owned(), Value::String(self.name.clone()));
        doc.insert("bgColor".to_owned(), Value::String(self.bg_color.clone()));
        doc.insert(
            "textColor".to_owned(),
            Value::String(self.text_color.clone()),
        );
        doc.insert("separate".to_owned(), Value::Bool(self.separate));
        doc.insert(
            "subscriptions".to_owned(),
            Value::Array(self.subscriptions.clone()),
        );
        Value::Object(doc)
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
                extras: Map::from_iter([(
                    "icon".to_owned(),
                    serde_json::json!({ "type": "icon", "value": "circle-user" }),
                )]),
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

    /// The synced channel-settings entry of one profile
    /// (`getSubscriptionSettingsForSync`): channel id to
    /// `{value, updatedAt}`, untouched defaults omitted. A caller
    /// merging sync state snapshots this before the merge and hands
    /// it back to [`Self::apply_subscription_settings_sync`], so an
    /// edit made while merging is caught instead of overwritten.
    pub fn subscription_settings_for_sync(&self, profile_id: &str) -> Value {
        let Some(profile) = self.profiles.iter().find(|p| p.id == profile_id) else {
            return Value::Object(Map::new());
        };
        let mut entries = Map::new();
        for channel in &profile.subscriptions {
            let Some(id) = channel.get("id").and_then(Value::as_str) else {
                continue;
            };
            if let Some(entry) = channel_settings_sync_entry(channel) {
                entries.insert(id.to_owned(), entry);
            }
        }
        Value::Object(entries)
    }

    /// Applies one synced `subscriptionChannelSettings` value to a
    /// profile (`applySubscriptionSettingsSync`): every changed
    /// channel is collected through the core
    /// `synced_batch_updates` decision and written in one batch to
    /// every profile sharing the root's subscriptions (a separate
    /// root keeps its own), each keeping its synced edit time.
    /// Nothing is written when the value is not a plain object,
    /// nothing changed, or any entry is invalid or raced a local
    /// edit. Returns how many channels changed; persisting the
    /// profiles afterwards stays with the caller, like every other
    /// mutation here.
    pub fn apply_subscription_settings_sync(
        &mut self,
        profile_id: &str,
        value: &Value,
        merged: Option<&Value>,
    ) -> Result<usize, String> {
        use opentubex_core::subscription_settings_sync::{
            applied_settings_updated_at, remote_fallbacks, should_apply_settings_field,
            should_apply_sync_value, synced_batch_updates, BatchApplyError, SyncValueKind,
            SyncedChannelInput,
        };
        let kind = match value {
            Value::Null => SyncValueKind::Null,
            Value::Array(_) => SyncValueKind::Array,
            Value::Object(_) => SyncValueKind::Object,
            _ => SyncValueKind::NonObject,
        };
        if !should_apply_sync_value(kind) {
            return Ok(0);
        }
        let Some(root) = self.profiles.iter().find(|p| p.id == profile_id) else {
            return Ok(0);
        };
        let root_separate = root.separate;
        let merged = match merged {
            Some(merged) => merged.clone(),
            None => self.subscription_settings_for_sync(profile_id),
        };
        let mut inputs = Vec::new();
        for channel in &root.subscriptions {
            let Some(id) = channel.get("id").and_then(Value::as_str) else {
                continue;
            };
            let entry = value.get(id);
            let remote = entry
                .and_then(|entry| entry.get("value"))
                .filter(|remote| remote.is_object());
            // Older clients omit these choices; keep this device's.
            let fallbacks = remote_fallbacks(
                remote
                    .and_then(|remote| remote.get("notificationFeedTypes"))
                    .is_some_and(Value::is_array),
                remote
                    .and_then(|remote| remote.get("showRefreshErrors"))
                    .is_some_and(Value::is_boolean),
                remote
                    .and_then(|remote| remote.get("trackRemovedVideos"))
                    .is_some_and(Value::is_boolean),
            );
            let mut settings = remote.cloned().unwrap_or_else(|| json!({}));
            if fallbacks.keep_local_notification_feed_types {
                copy_channel_field(channel, &mut settings, "notificationFeedTypes");
            }
            if fallbacks.keep_local_show_refresh_errors {
                copy_channel_field(channel, &mut settings, "showRefreshErrors");
            }
            if fallbacks.keep_local_track_removed_videos {
                copy_channel_field(channel, &mut settings, "trackRemovedVideos");
            }
            let normalized = normalize_channel_settings(&settings);
            let updated_at = entry
                .and_then(|entry| entry.get("updatedAt"))
                .and_then(Value::as_i64);
            inputs.push(SyncedChannelInput {
                channel_id: id.to_owned(),
                has_entry: entry.is_some(),
                updated_at,
                same_timestamp_and_settings: channel
                    .get("subscriptionSettingsUpdatedAt")
                    .and_then(Value::as_i64)
                    == updated_at
                    && updated_at.is_some()
                    && normalize_channel_settings(channel) == normalized,
                entry_matches_merged: channel_settings_sync_entry(channel).as_ref()
                    == merged.get(id),
                normalized_settings: normalized,
            });
        }
        let updates = synced_batch_updates(inputs).map_err(|error| match error {
            BatchApplyError::InvalidTimestamp => {
                "Invalid subscription settings timestamp".to_owned()
            }
            BatchApplyError::ChangedDuringMerge => {
                "Subscription settings changed during sync. Try again.".to_owned()
            }
        })?;
        let Some(updates) = updates else {
            return Ok(0);
        };
        // One batch write: every profile in scope, every changed
        // channel, synced settings replacing saved ones as they are
        // (`from_sync`), edit times never raised.
        for profile in self
            .profiles
            .iter_mut()
            .filter(|profile| !root_separate && !profile.separate || profile.id == profile_id)
        {
            for channel in profile.subscriptions.iter_mut() {
                let Some(update) = updates.iter().find(|update| {
                    channel.get("id").and_then(Value::as_str) == Some(update.channel_id.as_str())
                }) else {
                    continue;
                };
                let Some(object) = channel.as_object_mut() else {
                    continue;
                };
                let mut field_updated_at = Map::new();
                for key in CHANNEL_SETTING_KEYS {
                    let saved = object
                        .get("subscriptionSettingsUpdatedAtByField")
                        .and_then(|fields| fields.get(key))
                        .and_then(Value::as_i64)
                        .or_else(|| {
                            object
                                .get("subscriptionSettingsUpdatedAt")
                                .and_then(Value::as_i64)
                        })
                        .unwrap_or_default();
                    if should_apply_settings_field(update.from_sync, saved, update.updated_at) {
                        match update.settings.get(key) {
                            Some(value) => {
                                object.insert(key.to_owned(), value.clone());
                            }
                            // Only `dailyVideoLimit` is ever absent:
                            // omission means the global limit.
                            None => {
                                object.remove(key);
                            }
                        }
                        field_updated_at.insert(key.to_owned(), json!(update.updated_at));
                    } else {
                        field_updated_at.insert(key.to_owned(), json!(saved));
                    }
                }
                let saved_updated_at = object
                    .get("subscriptionSettingsUpdatedAt")
                    .and_then(Value::as_i64);
                object.insert(
                    "subscriptionSettingsUpdatedAtByField".to_owned(),
                    Value::Object(field_updated_at),
                );
                object.insert(
                    "subscriptionSettingsUpdatedAt".to_owned(),
                    json!(applied_settings_updated_at(
                        update.from_sync,
                        update.updated_at,
                        saved_updated_at,
                    )),
                );
            }
        }
        Ok(updates.len())
    }

    /// Profile documents for the shell to persist after a change.
    pub fn profiles_to_values(&self) -> Vec<Value> {
        self.profiles.iter().map(Profile::to_value).collect()
    }
}

/// The per-channel settings sync carries, in upstream order.
const CHANNEL_SETTING_KEYS: [&str; 6] = [
    "feedTypes",
    "notificationFeedTypes",
    "dailyVideoLimit",
    "showMembersOnly",
    "showRefreshErrors",
    "trackRemovedVideos",
];

fn copy_channel_field(channel: &Value, settings: &mut Value, key: &str) {
    if let (Some(value), Some(object)) = (channel.get(key), settings.as_object_mut()) {
        object.insert(key.to_owned(), value.clone());
    }
}

/// `normalizeSubscriptionChannelSettings`: feed types filtered to
/// the known four in canonical order, a daily limit only when null
/// (unlimited) or a positive integer, members-only opt-in, refresh
/// errors and removed-video tracking opt-out. An absent
/// `dailyVideoLimit` means the global limit.
fn normalize_channel_settings(channel: &Value) -> Value {
    let feed_types = |key: &str, fallback: &[&str]| -> Value {
        match channel.get(key).and_then(Value::as_array) {
            Some(types) => Value::Array(
                opentubex_core::home::SUBSCRIPTION_FEED_TYPES
                    .iter()
                    .filter(|known| types.iter().any(|t| t.as_str() == Some(known)))
                    .map(|known| json!(known))
                    .collect(),
            ),
            None => Value::Array(fallback.iter().map(|known| json!(known)).collect()),
        }
    };
    let mut settings = Map::new();
    settings.insert(
        "feedTypes".to_owned(),
        feed_types("feedTypes", &opentubex_core::home::SUBSCRIPTION_FEED_TYPES),
    );
    settings.insert(
        "notificationFeedTypes".to_owned(),
        feed_types("notificationFeedTypes", &[]),
    );
    match channel.get("dailyVideoLimit") {
        Some(Value::Null) => {
            settings.insert("dailyVideoLimit".to_owned(), Value::Null);
        }
        Some(limit) if limit.as_i64().is_some_and(|limit| limit > 0) => {
            settings.insert("dailyVideoLimit".to_owned(), limit.clone());
        }
        _ => {}
    }
    settings.insert(
        "showMembersOnly".to_owned(),
        json!(channel.get("showMembersOnly") == Some(&json!(true))),
    );
    settings.insert(
        "showRefreshErrors".to_owned(),
        json!(channel.get("showRefreshErrors") != Some(&json!(false))),
    );
    settings.insert(
        "trackRemovedVideos".to_owned(),
        json!(channel.get("trackRemovedVideos") != Some(&json!(false))),
    );
    Value::Object(settings)
}

/// One channel's sync entry, or `None` for an untouched default
/// subscription (`getChannelSettingsEntry`).
fn channel_settings_sync_entry(channel: &Value) -> Option<Value> {
    use opentubex_core::subscription_settings_sync::{
        channel_settings_entry, ChannelSettingsEntryInput,
    };
    let settings = normalize_channel_settings(channel);
    let entry = channel_settings_entry(ChannelSettingsEntryInput {
        has_updated_at: channel.get("subscriptionSettingsUpdatedAt").is_some(),
        equals_defaults: settings == normalize_channel_settings(&json!({})),
        has_daily_video_limit: settings.get("dailyVideoLimit").is_some(),
    })?;
    let mut value = settings;
    if entry.omit_daily_video_limit {
        if let Some(object) = value.as_object_mut() {
            object.remove("dailyVideoLimit");
        }
    }
    let mut doc = Map::new();
    doc.insert("value".to_owned(), value);
    if let Some(updated_at) = channel.get("subscriptionSettingsUpdatedAt") {
        doc.insert("updatedAt".to_owned(), updated_at.clone());
    }
    Some(Value::Object(doc))
}

// ---- shell boundary ----

/// The configured Invidious instance (`defaultInvidiousInstance`
/// setting), normalized like `normalizeInvidiousInstanceUrl` in
/// `src/apiBackends.js` (the JS `URL` parser lowercases scheme and
/// host and drops the default port): credentials stripped (they
/// live in their own setting), trailing slashes removed, and any
/// query/fragment dropped like `normalizeYatteeServerUrl`, since
/// either would corrupt every `{instance}/api/v1/...` URL built
/// from it. Unset falls back to the bundled CORS instance, like
/// the JavaScript store picking a random current instance when
/// no default is configured (`setRandomCurrentInvidiousInstance`
/// in `src/renderer/App.vue`); the bundled list
/// (`static/invidious-instances.json`) currently holds this one
/// CORS-enabled entry. An explicitly set but invalid value is
/// `None`, a configuration error instead of a guess.
pub const BUNDLED_INVIDIOUS_INSTANCE: &str = "https://yt.chocolatemoo53.com";

pub fn invidious_instance(data: &AppData) -> Option<String> {
    let raw = data.setting_str("defaultInvidiousInstance", "").trim();
    if raw.is_empty() {
        return Some(BUNDLED_INVIDIOUS_INSTANCE.to_owned());
    }
    if raw.chars().any(|c| c.is_whitespace() || c == '\\') {
        return None;
    }
    let raw = raw.split(['?', '#']).next().unwrap_or(raw);
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path.trim_end_matches('/')),
        None => (rest, ""),
    };
    // Strip any userinfo: `user:password@host` keeps only the host.
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = split_authority(authority)?;
    if host.is_empty() {
        return None;
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let authority = match port {
        Some(port) if port != default_port => format!("{}:{port}", host.to_ascii_lowercase()),
        _ => host.to_ascii_lowercase(),
    };
    Some(if path.is_empty() {
        format!("{scheme}://{authority}")
    } else {
        format!("{scheme}://{authority}/{path}")
    })
}

/// Splits an authority into host and port, rejecting a port that
/// is not a number in range (the JS `URL` parser throws on those).
/// Bracketed IPv6 hosts keep their brackets.
fn split_authority(authority: &str) -> Option<(&str, Option<u16>)> {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        let port = match rest {
            "" => None,
            _ => Some(rest.strip_prefix(':')?),
        };
        // Rebuild the bracketed host from the original slice.
        (&authority[..host.len() + 2], port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port = match port {
        // `host:` with an empty port is the default port to `URL`.
        Some("") | None => None,
        Some(port) => Some(port.parse::<u16>().ok()?),
    };
    Some((host, port))
}

/// The Invidious endpoint for a channel tab the screens use
/// (`SUPPORTED_CHANNEL_TABS` in `Channel.vue`), or `None` for
/// home/about/search and unknown tabs, which fetch no tab
/// document. The API calls the live tab `streams`
/// (`getInvidiousChannelLive`); releases, shows, podcasts and
/// courses answer `{playlists: [...]}` like the playlists tab.
fn channel_tab_endpoint(tab: Option<&str>) -> Option<&'static str> {
    Some(match tab? {
        "videos" => "videos",
        "shorts" => "shorts",
        "live" | "streams" => "streams",
        "playlists" => "playlists",
        "community" | "posts" => "community",
        "releases" => "releases",
        "shows" => "shows",
        "podcasts" => "podcasts",
        "courses" => "courses",
        _ => return None,
    })
}

/// Invidious API URLs a parameterized route fetches, mirroring
/// `invidiousAPICall`'s `{instance}/api/v1/{resource}/{id}` shape in
/// `opentubex-net`. Channel tabs with their own endpoint fetch the
/// channel document first (header) and the tab document second
/// (`invidiousGetCommunityPosts` for the community tab);
/// home/about read everything from the channel document. The
/// hashtag route fetches page 1 of `getHashtagInvidious`, with the
/// tag lowercased like `Hashtag.vue` (hashtag pages only exist in
/// lowercase). The post route fetches `getInvidiousCommunityPost`
/// without a `ucid`, which instances resolve from the post ID
/// themselves. Empty for routes that need no fetch. Channel search
/// is not a route (its query is not in [`Route`]); see
/// [`channel_search_url`].
pub fn route_api_urls(instance: &str, route: &Route) -> Vec<String> {
    let base = format!("{instance}/api/v1");
    match route {
        Route::Search { query } => {
            vec![format!("{base}/search/?q={}&page=1", percent_encode(query))]
        }
        Route::Watch { id } => vec![format!("{base}/videos/{}", percent_encode(id))],
        // `getInvidiousPopularFeed`: resource `popular`, no ID.
        // Home/Subscriptions fetch per subscribed channel, so
        // they have no one route URL; see
        // `subscription_feed_urls`. Trending's Invidious
        // fallback is the gaming tab the local path opens with,
        // at the instance's default region; a caller holding
        // settings builds the regional URL with
        // `invidious_trending_url` instead.
        Route::Popular => vec![format!("{base}/popular")],
        Route::Trending => vec![invidious_trending_url(instance, "", "gaming")],
        Route::Playlist { id } => vec![format!("{base}/playlists/{}", percent_encode(id))],
        Route::Post { id } => vec![format!("{base}/post/{}", percent_encode(id))],
        Route::Hashtag { tag } => {
            vec![format!(
                "{base}/hashtag/{}?page=1",
                percent_encode(&tag.to_lowercase())
            )]
        }
        Route::Channel { id, tab } => {
            let channel = format!("{base}/channels/{}", percent_encode(id));
            match channel_tab_endpoint(tab.as_deref()) {
                Some(endpoint) => vec![channel.clone(), format!("{channel}/{endpoint}")],
                None => vec![channel],
            }
        }
        _ => Vec::new(),
    }
}

/// One fetched document's `error` field as an error, like
/// `invidiousAPICall` deciding on the body even for error statuses.
/// A `null` or `false` error is the no-error spelling some
/// answers carry beside their rows, never the message "null";
/// an empty message still fails, with words instead of a blank
/// error state. The message is capped: it is shown to the user,
/// and an instance's error body is not.
fn document_error(doc: &Value) -> Option<String> {
    let message = match doc.get("error") {
        Some(Value::String(message)) if !message.trim().is_empty() => message.clone(),
        Some(Value::String(_)) => "the instance returned an empty error".to_owned(),
        Some(Value::Null | Value::Bool(false)) | None => return None,
        Some(other) => other.to_string(),
    };
    Some(message.chars().take(1024).collect())
}

/// An image URL a row may carry into an `<img>` and, for a
/// channel avatar, into the persisted subscription: http(s) or
/// relative (instances serve some thumbnails relatively), never
/// userinfo (`https://user:pass@host/…` would be fetched and
/// stored with the credential in it), never another scheme, and
/// bounded. Protocol-relative URLs keep their shape; the screen
/// absolutizes them like the JS does.
fn image_url_ok(url: &str) -> bool {
    if url.is_empty()
        || url.len() > 4096
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let authority = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("//"))
    {
        rest.split(['/', '?', '#']).next().unwrap_or_default()
    } else if url.contains(':') {
        // Any other scheme (`javascript:`, `data:`, …), or a
        // colon in a relative path's first segment, which a
        // browser would read as a scheme anyway.
        return false;
    } else {
        return true;
    };
    !authority.is_empty() && !authority.contains('@')
}

/// The widest usable image URL from an Invidious
/// thumbnail/banner array (`[{url, width, height}]`), or the
/// value itself when a document already carries a plain string.
/// Unusable URLs (see [`image_url_ok`]) never win, however wide.
fn widest_image_url(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(url)) if image_url_ok(url) => url.clone(),
        Some(Value::Array(images)) => images
            .iter()
            .filter(|image| {
                image
                    .get("url")
                    .and_then(Value::as_str)
                    .is_some_and(image_url_ok)
            })
            .max_by(|a, b| {
                let width =
                    |image: &Value| image.get("width").and_then(Value::as_f64).unwrap_or(0.0);
                width(a).total_cmp(&width(b))
            })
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
/// rows (or `latestVideos` on home) under `tabItems`, deduplicated
/// by ID, with releases/shows/podcasts/courses rows flagged
/// `isAlbum`/`isShow`/`isPodcast`/`isCourse` like their JS
/// getters; `continuation` on the merged document is the tab page's
/// token, or absent on the last page. A hashtag document keeps its
/// raw `results` and gains `hashtag`, the same rows deduplicated
/// under `videos` (the key `HashtagInfo::from_value` reads), and
/// `hasMore` (the JS view pages while a page comes back non-empty).
/// A playlist document is normalized like `invidiousGetPlaylistInfo`
/// (see [`playlist_document`]). An `error` field in any document
/// fails the whole route, except
/// the community tab's "hasn't posted yet", which
/// `invidiousAPICall` resolves as an empty post list.
pub fn merge_route_documents(route: &Route, mut docs: Vec<Value>) -> Result<Value, String> {
    for doc in &mut docs {
        if let Some(error) = document_error(doc) {
            if error == "This channel hasn't posted yet" {
                *doc = serde_json::json!({ "comments": [] });
            } else {
                return Err(error);
            }
        }
    }
    if docs.is_empty() {
        return Err("no document fetched for this route".to_owned());
    }
    if matches!(route, Route::Popular) {
        // No clock here, so a live row keeps its reported
        // `published`; callers with a clock use
        // `popular_feed_document` directly for the JS
        // live-means-now timestamp.
        return popular_feed_document(&docs[0], 0);
    }
    if matches!(route, Route::Trending) {
        return invidious_trending_document(&docs[0], 0);
    }
    if let Route::Hashtag { tag } = route {
        let mut doc = docs.remove(0);
        let Some(object) = doc.as_object_mut() else {
            return Err("hashtag document is not an object".to_owned());
        };
        let results = object
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let has_more = !results.is_empty();
        let mut videos = Vec::new();
        merge_page_items(&mut videos, &results);
        object
            .entry("hashtag".to_owned())
            .or_insert_with(|| Value::String(tag.to_lowercase()));
        object.insert("videos".to_owned(), Value::Array(videos));
        object.insert("hasMore".to_owned(), Value::Bool(has_more));
        return Ok(doc);
    }
    if matches!(route, Route::Playlist { .. }) {
        return Ok(playlist_document(docs.remove(0)));
    }
    if matches!(route, Route::Search { .. }) {
        // The bare Invidious answer is the first page the screen
        // lists as-is, so it gets the same dedupe and bound a
        // merged later page gets instead of showing an instance's
        // repeated rows (or an unbounded list) verbatim.
        let doc = docs.remove(0);
        let mut rows = Vec::new();
        merge_page_items(&mut rows, page_items(&doc));
        return Ok(Value::Array(rows));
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
    let mut rows = match &tab_doc {
        // Tab endpoints answer `{videos: [...]}`,
        // `{playlists: [...]}` or, for community,
        // `{comments: [...]}`; channel search answers a bare
        // array (wrapped in `videos` by Yattee servers).
        Some(doc) => page_items(doc).to_vec(),
        None => object
            .get("latestVideos")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    };
    // `getInvidiousChannelReleases` and its siblings flag every
    // playlist row with the tab's kind.
    let flag = match route {
        Route::Channel { tab, .. } => match tab.as_deref() {
            Some("releases") => Some("isAlbum"),
            Some("shows") => Some("isShow"),
            Some("podcasts") => Some("isPodcast"),
            Some("courses") => Some("isCourse"),
            _ => None,
        },
        _ => None,
    };
    if let Some(flag) = flag {
        for row in &mut rows {
            if let Some(row) = row.as_object_mut() {
                row.insert(flag.to_owned(), Value::Bool(true));
            }
        }
    }
    let mut items = Vec::new();
    merge_page_items(&mut items, &rows);
    object.insert("tabItems".to_owned(), Value::Array(items));
    // Keep the tab's continuation token on the merged document so
    // the screen can ask for the next page (see
    // [`continuation_from_document`]); without this the first
    // page's token would be lost in the merge. A missing or null
    // token (last page, channel search, home) removes any stale
    // one instead of paging from it.
    match tab_doc.as_ref().and_then(continuation_from_document) {
        Some(token) => {
            object.insert("continuation".to_owned(), Value::String(token));
        }
        None => {
            object.remove("continuation");
        }
    }
    Ok(channel)
}

/// One Invidious playlist document as `invidiousGetPlaylistInfo`
/// hands it to the playlist page: `pageVideoCount` is the row
/// count before unavailable rows (empty title and author, no
/// author ID) drop out, so paging can tell a short page from the
/// last one, and an RD mix answer (`{title, mixId, videos}` only)
/// gains the playlist fields the screen reads, with the filtered
/// row count as its `videoCount`. Rows normalize like feed rows;
/// with no clock here a live row keeps its reported `published`.
/// A document without a `videos` array reads as an empty playlist
/// instead of failing the route. The net crate's
/// `parse_playlist_info` is the same normalization for its path.
pub fn playlist_document(mut doc: Value) -> Value {
    let Some(object) = doc.as_object_mut() else {
        return doc;
    };
    let rows = object
        .get("videos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let page_video_count = rows.len();
    let mut videos: Vec<Value> = rows
        .into_iter()
        .filter(|row| {
            !(row.get("title").and_then(Value::as_str) == Some("")
                && row.get("author").and_then(Value::as_str) == Some("")
                && row.get("authorId").is_none_or(Value::is_null))
        })
        .collect();
    // One page is ~100 rows; an instance answering far more is
    // not paging, and the screen lists the first page as-is.
    videos.truncate(MAX_PAGE_ROWS);
    for row in &mut videos {
        normalize_feed_row(row, None, "videos", 0);
        if let Some(thumbnails) = row.get_mut("videoThumbnails").and_then(Value::as_array_mut) {
            thumbnails.retain(|image| {
                image
                    .get("url")
                    .and_then(Value::as_str)
                    .is_some_and(image_url_ok)
            });
            thumbnails.truncate(MAX_THUMBNAILS);
        }
    }
    if let Some(mix_id) = object.get("mixId").filter(|id| !id.is_null()).cloned() {
        object.insert("playlistId".to_owned(), mix_id);
        object.insert("author".to_owned(), Value::String(String::new()));
        object.insert("authorId".to_owned(), Value::String(String::new()));
        object.insert("authorThumbnails".to_owned(), Value::Array(Vec::new()));
        object.insert("description".to_owned(), Value::String(String::new()));
        object.insert("descriptionHtml".to_owned(), Value::String(String::new()));
        object.insert("videoCount".to_owned(), Value::from(videos.len() as u64));
        object.insert("viewCount".to_owned(), Value::from(-1));
        object.insert("updated".to_owned(), Value::Null);
    }
    object.insert(
        "pageVideoCount".to_owned(),
        Value::from(page_video_count as u64),
    );
    object.insert("videos".to_owned(), Value::Array(videos));
    doc
}

// ---- pagination ----

/// Longest continuation token a page may hand back. Real
/// Innertube/Invidious tokens are a few hundred bytes to a few
/// KiB; past this the token is not one either minted, and
/// percent-encoding it into a next-page URL (or echoing it in a
/// request body) only amplifies a hostile answer.
const MAX_CONTINUATION_TOKEN_LEN: usize = 16 * 1024;

/// Rows one fetched page may contribute. A page is tens of
/// rows (a playlist page ~100); this bounds a hostile or broken
/// answer before the screen lists it.
const MAX_PAGE_ROWS: usize = 2000;

/// Rows [`merge_page_items`] accumulates across pages. Above
/// the largest real list it serves (a YouTube playlist caps at
/// 5000 videos) and far below an unbounded paging loop.
const MAX_MERGED_ROWS: usize = 10_000;

/// Thumbnail variants one row keeps; renderers send a handful.
const MAX_THUMBNAILS: usize = 16;

fn valid_continuation(token: &str) -> bool {
    // A whitespace-only or control-bearing token is not one an
    // instance minted; sending it only earns a failed page the
    // caller then retries from the same marker.
    !token.trim().is_empty()
        && token.len() <= MAX_CONTINUATION_TOKEN_LEN
        && !token.chars().any(char::is_control)
}

/// The continuation token of a fetched page document, mirroring
/// the `continuation` field Invidious returns beside `videos`,
/// `playlists` or `comments` (`getInvidiousChannelTab`,
/// `invidiousGetComments`, `invidiousGetCommunityPosts` in
/// `invidious.js`). `None` when the field is missing, `null` or
/// empty: the last page, or a page-numbered endpoint (search,
/// playlist, hashtag) that carries no token at all. Also reads
/// the token [`merge_route_documents`] preserves on a merged
/// channel document.
pub fn continuation_from_document(doc: &Value) -> Option<String> {
    doc.get("continuation")
        .and_then(Value::as_str)
        .filter(|token| valid_continuation(token))
        .map(str::to_owned)
}

/// The next-page URL for a route whose endpoint paginates by
/// continuation token: every channel tab with its own endpoint
/// (see [`channel_tab_endpoint`]). `None` for an empty token and
/// for every other route: search, playlist and hashtag paginate
/// by page number instead (see [`paged_route_url`]), watch
/// comments need a sort order (see [`comments_next_page_url`]),
/// and the rest fetch one document. The channel `sort_by` the JS
/// API can pass is not part of [`Route`], so a sorted tab cannot
/// page through this yet.
pub fn next_page_url(instance: &str, route: &Route, continuation: &str) -> Option<String> {
    if !valid_continuation(continuation) {
        return None;
    }
    let Route::Channel { id, tab } = route else {
        return None;
    };
    let endpoint = channel_tab_endpoint(tab.as_deref())?;
    Some(format!(
        "{instance}/api/v1/channels/{}/{endpoint}?continuation={}",
        percent_encode(id),
        percent_encode(continuation)
    ))
}

/// The first comments page for a video, mirroring
/// `invidiousGetComments` with no token yet: the JS always sends
/// `continuation` (empty on the first page) beside `sort_by`, so
/// this URL does too. Page on with [`comments_next_page_url`]
/// using the document's token ([`continuation_from_document`]);
/// its rows are [`page_items`]' `comments`.
pub fn comments_first_page_url(instance: &str, video_id: &str, sort_newest: bool) -> String {
    format!(
        "{instance}/api/v1/comments/{}?continuation=&sort_by={}",
        percent_encode(video_id),
        if sort_newest { "new" } else { "top" }
    )
}

/// One page of searching inside a channel, mirroring
/// `searchInvidiousChannel`: `channels/{id}/search?q=&page=`,
/// answering a bare array of video/playlist rows (Yattee servers
/// wrap it in `videos`; [`page_items`] reads both). Pages count
/// from 1 and there is no continuation token: the JS view stops
/// at the first empty page. `None` for page 0 and an empty query,
/// which the JS view clears instead of searching. Merge a page
/// into the channel document by passing it as the second document
/// to [`merge_route_documents`] with a `search` tab, or append
/// further pages with [`merge_page_items`].
pub fn channel_search_url(
    instance: &str,
    channel_id: &str,
    query: &str,
    page: u32,
) -> Option<String> {
    let query = query.trim();
    if page == 0 || query.is_empty() {
        return None;
    }
    Some(format!(
        "{instance}/api/v1/channels/{}/search?q={}&page={page}",
        percent_encode(channel_id),
        percent_encode(query)
    ))
}

/// The next comments page for a video, mirroring
/// `invidiousGetComments`: `sort_by=new` or `top` must match the
/// order the token was issued for. `None` for an empty token or
/// video ID, which would fetch a page for no video at all.
pub fn comments_next_page_url(
    instance: &str,
    video_id: &str,
    continuation: &str,
    sort_newest: bool,
) -> Option<String> {
    if video_id.trim().is_empty() || !valid_continuation(continuation) {
        return None;
    }
    Some(format!(
        "{instance}/api/v1/comments/{}?continuation={}&sort_by={}",
        percent_encode(video_id),
        percent_encode(continuation),
        if sort_newest { "new" } else { "top" }
    ))
}

/// A comment's replies page, mirroring `invidiousGetCommentReplies`:
/// the reply token from the comment's `replies.continuation`
/// goes to the same comments endpoint, without a sort order.
/// `None` for an empty token or video ID.
pub fn comment_replies_url(instance: &str, video_id: &str, reply_token: &str) -> Option<String> {
    if video_id.trim().is_empty() || !valid_continuation(reply_token) {
        return None;
    }
    Some(format!(
        "{instance}/api/v1/comments/{}?continuation={}",
        percent_encode(video_id),
        percent_encode(reply_token)
    ))
}

/// The token a comments (or replies) page hands on, given the
/// token that fetched it (`None` for the first page): the
/// document's capped continuation, unless it repeats the
/// previous one. A repeated token pages the same rows forever,
/// so it ends the list instead, like the shell's route paging;
/// the replies fetch, which has no route page of its own, pages
/// through this.
pub fn comments_next_continuation(previous: Option<&str>, doc: &Value) -> Option<String> {
    continuation_from_document(doc).filter(|token| Some(token.as_str()) != previous)
}

/// The URL of one page of a page-numbered route, mirroring
/// `getInvidiousSearchResults`, `invidiousGetPlaylistInfo` and
/// `getHashtagInvidious`, which take `page` instead of a
/// continuation token. Pages count from 1; the caller stops when
/// a page comes back empty or short, as the JS views do. `None`
/// for page 0 and for routes that do not paginate this way.
/// Search filters (sort, date, duration, type, features) are not
/// part of [`Route`], matching the first page `route_api_urls`
/// already builds.
pub fn paged_route_url(instance: &str, route: &Route, page: u32) -> Option<String> {
    if page == 0 {
        return None;
    }
    let base = format!("{instance}/api/v1");
    Some(match route {
        Route::Search { query } => {
            format!("{base}/search/?q={}&page={page}", percent_encode(query))
        }
        Route::Playlist { id } => format!("{base}/playlists/{}?page={page}", percent_encode(id)),
        Route::Hashtag { tag } => format!(
            "{base}/hashtag/{}?page={page}",
            percent_encode(&tag.to_lowercase())
        ),
        _ => return None,
    })
}

/// The item rows of a fetched page document, whichever key the
/// endpoint used: `videos` (channel tabs, playlist), `playlists`,
/// `comments` (video comments, raw community posts), `posts`
/// (parsed community posts), `results` (hashtag), or the document
/// itself when it is a bare array (search, channel search). An
/// empty array under an earlier key does not shadow rows under a
/// later one. Empty when none of those is an array.
pub fn page_items(doc: &Value) -> &[Value] {
    let mut empty: &[Value] = &[];
    for key in ["videos", "playlists", "comments", "posts", "results"] {
        if let Some(items) = doc.get(key).and_then(Value::as_array) {
            if !items.is_empty() {
                return items;
            }
            empty = items;
        }
    }
    if let Some(items) = doc.as_array() {
        return items;
    }
    empty
}

/// The identity an item deduplicates by, tagged with its kind so
/// a video and a playlist sharing an ID string stay distinct.
/// A playlist row's position is part of its identity
/// (`mergeInvidiousPlaylistVideos`): a playlist can intentionally
/// contain the same video more than once, so only an overlapping
/// page repeating the same position is a duplicate.
/// The row's `type` decides which field is its ID: a video row
/// also carries `authorId`, and keying an ID-less video on it
/// would collapse every video from that channel into one.
/// Untyped rows (comments, channel tab rows) fall back to field
/// order, with `authorId` only when no video/playlist ID field
/// is present at all. `None` when the row carries no known ID;
/// such rows are never treated as duplicates.
fn page_item_id(item: &Value) -> Option<String> {
    // Real IDs are tens of bytes; a giant one is not an
    // identity worth copying into the dedupe set, and the row
    // falls back to ID-less (bounded by the merge cap).
    let field = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && id.len() <= 512)
    };
    if item.get("videoId").is_some() {
        if let Some(index) = item
            .get("index")
            .and_then(Value::as_i64)
            .filter(|index| *index >= 0)
        {
            return Some(format!(
                "index:{index}:video:{}",
                field("videoId").unwrap_or("")
            ));
        }
    }
    // A community post's raw ID is `commentId` and its parsed ID
    // (`parseInvidiousCommunityData`, type `community`) is
    // `postId`, same value: canonicalize both so a post dedupes
    // across the two shapes.
    let comment = || {
        field("commentId")
            .or_else(|| field("postId"))
            .map(|id| format!("comment:{id}"))
    };
    match item.get("type").and_then(Value::as_str) {
        Some("video" | "shortVideo") => field("videoId").map(|id| format!("videoId:{id}")),
        Some("playlist") => field("playlistId").map(|id| format!("playlistId:{id}")),
        Some("channel") => field("authorId").map(|id| format!("authorId:{id}")),
        Some("hashtag") => field("url")
            .map(|id| format!("url:{id}"))
            .or_else(|| field("title").map(|id| format!("hashtag:{id}"))),
        Some("community") => comment(),
        _ => comment()
            .or_else(|| field("videoId").map(|id| format!("videoId:{id}")))
            .or_else(|| field("playlistId").map(|id| format!("playlistId:{id}")))
            .or_else(|| {
                if item.get("videoId").is_none() && item.get("playlistId").is_none() {
                    field("authorId").map(|id| format!("authorId:{id}"))
                } else {
                    None
                }
            })
            .or_else(|| field("url").map(|id| format!("url:{id}"))),
    }
}

/// Appends one fetched page to the rows already shown, skipping
/// rows whose ID is already present (pages overlap when new
/// uploads shift the list between fetches) and duplicates inside
/// the page itself, up to [`MAX_MERGED_ROWS`] rows in total.
/// Returns how many rows were added; 0 means the page brought
/// nothing new (or the cap is reached), which the caller can
/// treat as the end alongside a missing continuation token.
pub fn merge_page_items(existing: &mut Vec<Value>, next: &[Value]) -> usize {
    let mut seen: std::collections::HashSet<String> =
        existing.iter().filter_map(page_item_id).collect();
    let mut added = 0;
    for item in next {
        if existing.len() >= MAX_MERGED_ROWS {
            break;
        }
        if let Some(id) = page_item_id(item) {
            if !seen.insert(id) {
                continue;
            }
        }
        existing.push(item.clone());
        added += 1;
    }
    added
}

// ---- SponsorBlock / DeArrow fetch ----
//
// The data end of `src/renderer/helpers/sponsorblock.js`: which
// requests the settings allow, the URLs and prefix cache keys the
// shell fetches with, and what a response means. The shell digests
// the video ID (`player::hash_prefix`) and performs the fetch; a
// failed request is an error here, never an empty result, so the
// caller does not cache it as "no data" (the JS caches only a 404
// or a parsed answer).

use opentubex_core::sponsor_block_settings::cleanup_url;
use opentubex_core::sponsorblock::{
    branding_url, encode_uri_component, error_message, prefix_cache_key, thumbnail_url,
    video_labels_url,
};

use crate::player::{
    correction_from_branding, segments_from_skip_response, Chapter, Correction, SponsorSegment,
};

/// `sponsorBlockUrl` default in `src/settingsDefaults.js`; DeArrow
/// branding is served by the same host.
pub const DEFAULT_SPONSOR_BLOCK_URL: &str = "https://sponsor.ajay.app";
/// `deArrowThumbnailGeneratorUrl` default in `settingsDefaults.js`.
pub const DEFAULT_DE_ARROW_THUMBNAIL_URL: &str = "https://dearrow-thumb.ajay.app";

/// One request for the shell to fetch. `cache_key` is the JS prefix
/// cache key (`{base}:{hashPrefix}`): every video sharing the hash
/// prefix shares the response, so the shell caches by it (256
/// entries in the JS) and drops the entry when the fetch fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchRequest {
    pub url: String,
    pub cache_key: String,
}

/// The configured base URL for a SponsorBlock/DeArrow setting,
/// cleaned like the settings page's `cleanupUrl` (trailing slashes
/// and a trailing `/api` removed, so an imported value works too).
/// An absent setting means the shell did not merge defaults, so the
/// default applies; a present but empty or non-http(s) value is a
/// broken configuration and yields `None` instead of a guess.
fn sponsor_base(data: &AppData, key: &str, default: &str) -> Option<String> {
    let raw = match data.setting(key) {
        None => default,
        Some(Value::String(value)) => value.trim(),
        Some(_) => return None,
    };
    let cleaned = cleanup_url(raw);
    let host = cleaned
        .strip_prefix("https://")
        .or_else(|| cleaned.strip_prefix("http://"))?;
    if host.is_empty() || host.chars().any(|c| c.is_whitespace()) {
        return None;
    }
    Some(cleaned.to_owned())
}

/// A lookup prefix is the first two SHA-256 bytes as lowercase hex
/// (`getVideoHash`); anything else is a shell bug, not a request.
fn valid_hash_prefix(hash_prefix: &str) -> bool {
    hash_prefix.len() == 4
        && hash_prefix
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The DeArrow branding request for a video (`fetchDeArrowData`):
/// `{sponsorBlockUrl}/api/branding/{hashPrefix}`. `None` when
/// neither DeArrow titles nor thumbnails are enabled (the list
/// card's watch condition), the base URL is broken, or the prefix
/// is not a hash prefix.
pub fn dearrow_branding_request(data: &AppData, hash_prefix: &str) -> Option<FetchRequest> {
    if !data.setting_bool("useDeArrowTitles", false)
        && !data.setting_bool("useDeArrowThumbnails", false)
    {
        return None;
    }
    if !valid_hash_prefix(hash_prefix) {
        return None;
    }
    let base = sponsor_base(data, "sponsorBlockUrl", DEFAULT_SPONSOR_BLOCK_URL)?;
    Some(FetchRequest {
        url: branding_url(&base, hash_prefix),
        cache_key: prefix_cache_key(&base, hash_prefix),
    })
}

/// The SponsorBlock segments request (`sponsorBlockSkipSegments`):
/// `{sponsorBlockUrl}/api/skipSegments/{hashPrefix}` with the
/// categories and action types as JSON arrays in the query. An
/// empty `action_types` derives them like `getSponsorBlockSegments`
/// in `helpers/player/utils.js` (`poi` joins `skip` when the
/// highlight category is asked for); pass them explicitly for the
/// chapter and info fetches. `None` when SponsorBlock is off, no
/// category is asked for, a category or action type is outside
/// the `SponsorBlockCategory`/`SponsorBlockActionType` unions in
/// `sponsorblock.js` (or repeated past their size, which only
/// bloats the query), the base URL is broken, or the prefix is
/// not a hash prefix. Segments are not prefix-cached in the JS, so
/// the cache key is the URL itself.
pub fn sponsor_segments_request(
    data: &AppData,
    hash_prefix: &str,
    categories: &[&str],
    action_types: &[&str],
) -> Option<FetchRequest> {
    const CATEGORIES: [&str; 12] = [
        "sponsor",
        "selfpromo",
        "interaction",
        "intro",
        "outro",
        "preview",
        "hook",
        "music_offtopic",
        "filler",
        "poi_highlight",
        "exclusive_access",
        "chapter",
    ];
    const ACTION_TYPES: [&str; 5] = ["skip", "mute", "full", "poi", "chapter"];
    if !data.setting_bool("useSponsorBlock", false)
        || categories.is_empty()
        || categories.len() > CATEGORIES.len()
        || !categories.iter().all(|c| CATEGORIES.contains(c))
        || action_types.len() > ACTION_TYPES.len()
        || !action_types.iter().all(|a| ACTION_TYPES.contains(a))
        || !valid_hash_prefix(hash_prefix)
    {
        return None;
    }
    let base = sponsor_base(data, "sponsorBlockUrl", DEFAULT_SPONSOR_BLOCK_URL)?;
    let derived;
    let action_types = if action_types.is_empty() {
        derived = if categories.contains(&"poi_highlight") {
            vec!["skip", "poi"]
        } else {
            vec!["skip"]
        };
        &derived[..]
    } else {
        action_types
    };
    let json_list = |items: &[&str]| encode_uri_component(&serde_json::json!(items).to_string());
    let url = format!(
        "{base}/api/skipSegments/{hash_prefix}?categories={}&actionTypes={}",
        json_list(categories),
        json_list(action_types)
    );
    Some(FetchRequest {
        cache_key: url.clone(),
        url,
    })
}

/// The DeArrow thumbnail request (`deArrowThumbnail`):
/// `{deArrowThumbnailGeneratorUrl}/api/v1/getThumbnail?videoID=...`
/// with `&time=` when a timestamp is known; the video ID goes in
/// unencoded, as in the JS. `None` when DeArrow thumbnails are off
/// or the base URL is broken. Not prefix-cached in the JS, so the
/// cache key is the URL itself.
pub fn dearrow_thumbnail_request(
    data: &AppData,
    video_id: &str,
    timestamp: Option<f64>,
) -> Option<FetchRequest> {
    if !data.setting_bool("useDeArrowThumbnails", false) || video_id.is_empty() {
        return None;
    }
    let base = sponsor_base(
        data,
        "deArrowThumbnailGeneratorUrl",
        DEFAULT_DE_ARROW_THUMBNAIL_URL,
    )?;
    let url = thumbnail_url(&base, video_id, timestamp);
    Some(FetchRequest {
        cache_key: url.clone(),
        url,
    })
}

/// What a branding response means (`fetchDeArrowData` +
/// `loadDeArrowBranding`): 404 is "no branding for this prefix" and
/// parses to an empty correction the caller caches like the JS
/// caches its empty entry; a video missing from a 200 prefix map
/// is the same empty correction. Any other non-2xx is
/// `Err("HTTP {status}")`, exactly the JS error, and a 2xx body
/// that is not JSON is an error too: failures must not be cached
/// as "no data".
pub fn branding_response(status: u16, body: &str, video_id: &str) -> Result<Correction, String> {
    if status == 404 {
        return Ok(Correction::default());
    }
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    let doc: Value = serde_json::from_str(body)
        .map_err(|error| format!("DeArrow branding response is not JSON: {error}"))?;
    Ok(correction_from_branding(&doc, video_id).unwrap_or_default())
}

/// What a skip-segments response means (`sponsorBlockSkipSegments`):
/// 404 is "no segments registered", an empty list. A 2xx body is
/// the prefix list, filtered to this video; a body that is not a
/// JSON array is an error (the JS `flatMap` throws on it). Any
/// other status is an error carrying the server's plain-text
/// reason, or the status line when a proxy answered with an HTML
/// page or an empty body.
pub fn segments_response(
    status: u16,
    status_text: &str,
    body: &str,
    video_id: &str,
) -> Result<Vec<SponsorSegment>, String> {
    if status == 404 {
        return Ok(Vec::new());
    }
    if !(200..300).contains(&status) {
        let message = sponsor_error_message(body, status, status_text);
        return Err(if message.is_empty() {
            format!("HTTP {status} {status_text}").trim().to_owned()
        } else {
            message
        });
    }
    let doc: Value = serde_json::from_str(body)
        .map_err(|error| format!("SponsorBlock segments response is not JSON: {error}"))?;
    if !doc.is_array() {
        return Err("SponsorBlock segments response is not a JSON array".to_owned());
    }
    Ok(segments_from_skip_response(&doc, video_id))
}

/// The SponsorBlock community-chapters request
/// (`getSponsorBlockCommunityChapters` in Watch.js): the
/// `chapter` category with the `chapter` action type, asked only
/// as a fallback. `None` when the watch page already has chapters
/// (document or description timestamps win), chapters are hidden,
/// the video is live, or its length is unknown, mirroring the JS
/// gates; SponsorBlock being off or a broken base/prefix is
/// [`sponsor_segments_request`]'s `None`. Ready for the shell to
/// wire beside its segments fetch: it needs the document first
/// (has-chapters/live/length), unlike the parallel segments fetch.
pub fn sponsor_chapters_request(
    data: &AppData,
    hash_prefix: &str,
    has_chapters: bool,
    is_live: bool,
    hide_chapters: bool,
    length_seconds: i64,
) -> Option<FetchRequest> {
    if has_chapters || is_live || hide_chapters || length_seconds <= 0 {
        return None;
    }
    sponsor_segments_request(data, hash_prefix, &["chapter"], &["chapter"])
}

/// What a community-chapters response means: a stale answer
/// (`requested_video_id` is no longer the video on screen, the JS
/// `isCurrentVideoLoad` check) is dropped as an empty list
/// before the body is even parsed, never applied to the new
/// video. Otherwise 404 is "no chapters registered", any other
/// non-2xx is an error like [`segments_response`]'s, and a 2xx
/// body must be the prefix list: only this video's rows whose
/// category and action type both say `chapter` count (a skip
/// segment relabeled by a hostile server is not a chapter),
/// chapters at or past a known length drop, and the list caps at
/// 512 in source order, the same cap `sanitize_chapters` applies
/// in the watch screen, which the caller still runs (through
/// `WatchInfo::apply_fetched_chapters`) for title cleaning.
pub fn chapters_response(
    status: u16,
    status_text: &str,
    body: &str,
    requested_video_id: &str,
    current_video_id: &str,
    length_seconds: i64,
) -> Result<Vec<Chapter>, String> {
    if requested_video_id.is_empty() || requested_video_id != current_video_id {
        return Ok(Vec::new());
    }
    if status == 404 {
        return Ok(Vec::new());
    }
    if !(200..300).contains(&status) {
        let message = sponsor_error_message(body, status, status_text);
        return Err(if message.is_empty() {
            format!("HTTP {status} {status_text}").trim().to_owned()
        } else {
            message
        });
    }
    let doc: Value = serde_json::from_str(body)
        .map_err(|error| format!("SponsorBlock chapters response is not JSON: {error}"))?;
    let Some(rows) = doc.as_array() else {
        return Err("SponsorBlock chapters response is not a JSON array".to_owned());
    };
    let chapter_row = |row: &Value| {
        (row.get("category").and_then(Value::as_str) == Some("chapter")
            && row.get("actionType").and_then(Value::as_str) == Some("chapter"))
        .then(|| Chapter::from_value(row))
        .flatten()
    };
    let mut chapters = Vec::new();
    for row in rows {
        // Prefix rows carry another video's segments beside ours;
        // a bare row is a segment of the answer itself.
        let segments: &[Value] = match row.get("segments").and_then(Value::as_array) {
            Some(segments)
                if row.get("videoID").and_then(Value::as_str) == Some(requested_video_id) =>
            {
                segments
            }
            Some(_) => continue,
            None => std::slice::from_ref(row),
        };
        for segment in segments {
            if chapters.len() >= 512 {
                return Ok(chapters);
            }
            if let Some(chapter) = chapter_row(segment).filter(|chapter| {
                !chapter.title.is_empty()
                    && (length_seconds <= 0 || chapter.start < length_seconds as f64)
            }) {
                chapters.push(chapter);
            }
        }
    }
    Ok(chapters)
}

/// The SponsorBlock full-video label request
/// (`getSponsorBlockVideoLabel`): `{sponsorBlockUrl}/api/videoLabels/
/// {hashPrefix}`, prefix-cached like branding (256 entries in the
/// JS), so cards sharing a prefix share one response. `None` when
/// SponsorBlock is off (the list card's watch condition), the base
/// URL is broken, or the prefix is not a hash prefix.
pub fn sponsor_video_label_request(data: &AppData, hash_prefix: &str) -> Option<FetchRequest> {
    if !data.setting_bool("useSponsorBlock", false) || !valid_hash_prefix(hash_prefix) {
        return None;
    }
    let base = sponsor_base(data, "sponsorBlockUrl", DEFAULT_SPONSOR_BLOCK_URL)?;
    Some(FetchRequest {
        url: video_labels_url(&base, hash_prefix),
        cache_key: prefix_cache_key(&base, hash_prefix),
    })
}

/// What a video-labels response means (`getSponsorBlockVideoLabel` +
/// `selectSponsorBlockFullVideoLabel`): 404 is "no labels for this
/// prefix" and a video missing from a 200 prefix list has no label;
/// both are `Ok(None)`, which the caller caches like the JS caches
/// its empty entry. The label is the first full-video segment by
/// category priority (sponsor, exclusive_access, selfpromo), where
/// a missing or null `actionType` counts as full, as in the JS. Any
/// other non-2xx is an error carrying the server's reason, and a
/// 2xx body that is not a JSON array is an error too: failures must
/// not be cached as "no label", so the next card retries.
pub fn video_label_response(
    status: u16,
    status_text: &str,
    body: &str,
    video_id: &str,
) -> Result<Option<SponsorSegment>, String> {
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        let message = sponsor_error_message(body, status, status_text);
        return Err(if message.is_empty() {
            format!("HTTP {status} {status_text}").trim().to_owned()
        } else {
            message
        });
    }
    let doc: Value = serde_json::from_str(body)
        .map_err(|error| format!("SponsorBlock video labels response is not JSON: {error}"))?;
    let Some(rows) = doc.as_array() else {
        return Err("SponsorBlock video labels response is not a JSON array".to_owned());
    };
    let segments = rows
        .iter()
        .find(|row| row.get("videoID").and_then(Value::as_str) == Some(video_id))
        .and_then(|row| row.get("segments"))
        .and_then(Value::as_array);
    let Some(segments) = segments else {
        return Ok(None);
    };
    // Selection reads the raw rows: `SponsorSegment::from_value`
    // defaults a missing action type to `skip`, but the JS counts a
    // missing or null one as a full-video label.
    for category in ["sponsor", "exclusive_access", "selfpromo"] {
        let label = segments.iter().find(|segment| {
            segment.get("category").and_then(Value::as_str) == Some(category)
                && match segment.get("actionType") {
                    None | Some(Value::Null) => true,
                    Some(Value::String(action)) => action == "full",
                    Some(_) => false,
                }
        });
        if let Some(label) = label {
            return Ok(Some(SponsorSegment::from_value(label)));
        }
    }
    Ok(None)
}

/// What a thumbnail response means (`deArrowThumbnail`): 204 is
/// "no thumbnail generated", and any other failure status is
/// logged and ignored in the JS, so both are `Ok(None)`; a 2xx
/// answer is the final URL after redirects, which only the shell
/// knows, so it passes `final_url` in.
pub fn thumbnail_response(status: u16, final_url: &str) -> Option<String> {
    if (200..300).contains(&status) && status != 204 && !final_url.is_empty() {
        Some(final_url.to_owned())
    } else {
        None
    }
}

/// `readSponsorBlockErrorMessage` without a DOM parser: SponsorBlock
/// labels its plain-text reasons `text/html`, so the body decides.
/// An HTML page (doctype, comment, or any element markup) reduces
/// to its `<title>` with character references decoded, or to the
/// status line when it has none; plain text, including a stray
/// `<`, stays as it is. An empty body yields no message.
fn sponsor_error_message(body: &str, status: u16, status_text: &str) -> String {
    let body = body.trim();
    let title = html_title(body).unwrap_or_default();
    // Page detection stays local: it is broader than core's
    // `body_has_page_markup` (any element markup counts, not only
    // html/head/body), and narrowing it would change behavior.
    let is_page = body.starts_with("<!") || body.contains("<!--") || {
        let bytes = body.as_bytes();
        bytes.iter().enumerate().any(|(index, byte)| {
            *byte == b'<'
                && match bytes.get(index + 1) {
                    Some(next) if next.is_ascii_alphabetic() => true,
                    Some(b'/') => bytes
                        .get(index + 2)
                        .is_some_and(|next| next.is_ascii_alphabetic()),
                    _ => false,
                }
        })
    };
    error_message(body, &title, is_page, status, status_text)
}

/// The decoded text of the first `<title>` element, if any.
fn html_title(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</title")? + open_end;
    Some(decode_entities(body[open_end..close].trim()))
}

/// Decodes the character references a title can carry: the named
/// five and decimal/hex numeric references. Unknown or malformed
/// references stay literal, as they render in the JS parser.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|decimal| decimal.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ---- Innertube (local API) ----
//
// The renderer end of the local API: which backend answers first
// (`getApiOrder` in `src/apiBackends.js`, `requestWithFallback` in
// `helpers/api/fallback.js`), the POST spec the shell sends (web
// fetch on wasm, the Tauri shell or `opentubex-net`'s ureq transport
// natively; this crate cannot depend on `opentubex-net`, so the wire
// shape is spelled here and there), and raw Innertube answers folded
// into the Invidious-shaped documents the screens already read, so a
// route renders the same whichever backend answered. Session values
// (visitor data, API key, PO token) come from the JS bridge session;
// nothing here invents them. The client version is the one value
// with a pinned fallback ([`innertube_client_version`]), matching
// youtubei.js, which ships a `Constants.CLIENTS.WEB.VERSION` and
// only replaces it when a retrieved session says otherwise.
// Decipher, PO-token minting and SABR stay bridge work: the player
// document reports the route instead of hiding it.

/// One data backend: the local Innertube API, or the
/// Invidious-compatible API of an instance/Yattee server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Local,
    Invidious,
}

/// Backends to try in order, mirroring `getApiOrder`: the
/// `backendPreference` setting first (`local`, or `invidious`/
/// `yattee` for the Invidious-compatible API), the other one second
/// only when `backendFallback` allows it. Builds without the local
/// API use Invidious only. An absent preference means the shell did
/// not merge defaults, so the JS default applies (local where
/// supported). The caller retries a failed first backend once on
/// the second, exactly `requestWithFallback`; a cancelled request
/// never falls back, which stays the caller's signal to honor.
pub fn api_order(data: &AppData, supports_local: bool) -> Vec<Backend> {
    if !supports_local {
        return vec![Backend::Invidious];
    }
    let preference = data.setting_str("backendPreference", "local");
    let order = if preference == "invidious" || preference == "yattee" {
        [Backend::Invidious, Backend::Local]
    } else {
        [Backend::Local, Backend::Invidious]
    };
    if data.setting_bool("backendFallback", false) {
        order.to_vec()
    } else {
        order[..1].to_vec()
    }
}

/// Pinned fallback client version: `Constants.CLIENTS.WEB.VERSION`
/// of youtubei.js 18.3.0, the version `package.json` pins
/// (`^18.3.0`). Bump it with the youtubei.js dependency, the same
/// place the JS side gets its default from.
pub const PINNED_INNERTUBE_CLIENT_VERSION: &str = "2.20260623.01.00";

/// A client version the renderer may put on the wire, or `None`:
/// trimmed, two to five dot-separated numeric segments
/// (`2.20260623.01.00` for WEB, `21.03.36` for ANDROID, `2.0` for
/// the playlist-write client). Anything else is rejected whole, so
/// a carrier value can never smuggle whitespace or a second header
/// into `X-Youtube-Client-Version`.
fn valid_innertube_client_version(value: &str) -> Option<&str> {
    let value = value.trim();
    let segments: Vec<&str> = value.split('.').collect();
    let valid = value.len() <= 32
        && (2..=5).contains(&segments.len())
        && segments.iter().all(|segment| {
            !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit())
        });
    valid.then_some(value)
}

/// The one source of truth for the Innertube client version, in
/// priority order: the `innertubeClientVersion` setting, then the
/// version the shell/bridge injected from its session
/// (`getContext()` in `local.js`), then
/// [`PINNED_INNERTUBE_CLIENT_VERSION`]. Each candidate must pass
/// [`valid_innertube_client_version`]; an absent or invalid one
/// falls through to the next source instead of reaching a request.
pub fn innertube_client_version(setting: Option<&str>, injected: Option<&str>) -> String {
    setting
        .and_then(valid_innertube_client_version)
        .or_else(|| injected.and_then(valid_innertube_client_version))
        .unwrap_or(PINNED_INNERTUBE_CLIENT_VERSION)
        .to_owned()
}

/// Session values from the bridge-created Innertube session
/// (`getContext()` plus `INNERTUBE_API_KEY` in `local.js`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InnertubeContext {
    /// `WEB`, `VISIONOS`, `YTMUSIC`, ...
    pub client_name: String,
    pub client_version: String,
    pub hl: String,
    pub gl: String,
    pub visitor_data: Option<String>,
    pub api_key: Option<String>,
    /// Numeric `X-Youtube-Client-Name` header; only `WEB` (`"1"`)
    /// is known here, other clients leave it to the session.
    pub client_name_id: Option<String>,
}

/// One Innertube POST for the shell to send: full URL, headers, and
/// the JSON body. On wasm the shell extends its existing fetch
/// helper with method/headers/body; natively the same spec feeds
/// `opentubex-net`'s `HttpTransport`.
#[derive(Clone, Debug, PartialEq)]
pub struct InnertubeRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

fn innertube_request(context: &InnertubeContext, endpoint: &str, body: Value) -> InnertubeRequest {
    let mut url =
        format!("https://www.youtube.com/youtubei/v1{endpoint}?prettyPrint=false&alt=json");
    if let Some(api_key) = context.api_key.as_deref().filter(|key| !key.is_empty()) {
        url.push_str("&key=");
        url.push_str(&percent_encode(api_key));
    }
    let mut headers = vec![
        ("Accept".to_owned(), "*/*".to_owned()),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    let name_id = context
        .client_name_id
        .clone()
        .or_else(|| (context.client_name == "WEB").then(|| "1".to_owned()));
    if let Some(name_id) = name_id {
        headers.push(("X-Youtube-Client-Name".to_owned(), name_id));
    }
    // The context field is the injected session value; resolving it
    // here means an empty or invalid carrier still sends the
    // pinned version instead of no header at all.
    headers.push((
        "X-Youtube-Client-Version".to_owned(),
        innertube_client_version(None, Some(&context.client_version)),
    ));
    if let Some(visitor) = &context.visitor_data {
        headers.push(("X-Goog-Visitor-Id".to_owned(), visitor.clone()));
    }
    InnertubeRequest { url, headers, body }
}

fn innertube_context_json(context: &InnertubeContext) -> Value {
    let mut client = Map::new();
    client.insert(
        "clientName".into(),
        Value::String(context.client_name.clone()),
    );
    client.insert(
        "clientVersion".into(),
        Value::String(innertube_client_version(
            None,
            Some(&context.client_version),
        )),
    );
    client.insert("hl".into(), Value::String(context.hl.clone()));
    client.insert("gl".into(), Value::String(context.gl.clone()));
    if let Some(visitor) = &context.visitor_data {
        client.insert("visitorData".into(), Value::String(visitor.clone()));
    }
    serde_json::json!({ "client": client })
}

/// `POST /player` spec. `po_token` and `signature_timestamp` are
/// bridge products; without a PO token the answer may be SABR-only,
/// which [`innertube_player_document`] reports as its route.
pub fn innertube_player_request(
    context: &InnertubeContext,
    video_id: &str,
    po_token: Option<&str>,
    signature_timestamp: Option<u64>,
) -> InnertubeRequest {
    let mut body = Map::new();
    body.insert("context".into(), innertube_context_json(context));
    body.insert("videoId".into(), Value::String(video_id.to_owned()));
    body.insert("racyCheckOk".into(), Value::Bool(true));
    body.insert("contentCheckOk".into(), Value::Bool(true));
    if let Some(timestamp) = signature_timestamp {
        body.insert(
            "playbackContext".into(),
            serde_json::json!({ "contentPlaybackContext": {
                "signatureTimestamp": timestamp
            } }),
        );
    }
    if let Some(po_token) = po_token {
        body.insert(
            "serviceIntegrityDimensions".into(),
            serde_json::json!({ "poToken": po_token }),
        );
    }
    innertube_request(context, "/player", Value::Object(body))
}

/// `POST /search` spec. `params` is the opaque encoded filter
/// string youtubei.js builds; a continuation request carries only
/// the token. `None` for an empty query without a continuation,
/// which the JS view clears instead of searching.
pub fn innertube_search_request(
    context: &InnertubeContext,
    query: &str,
    params: Option<&str>,
    continuation: Option<&str>,
) -> Option<InnertubeRequest> {
    let mut body = Map::new();
    body.insert("context".into(), innertube_context_json(context));
    if let Some(continuation) = continuation {
        // An oversized token was not minted by Innertube; paging
        // from it (or silently restarting at the query) is wrong
        // either way, so there is no request.
        if !valid_continuation(continuation) {
            return None;
        }
        body.insert(
            "continuation".into(),
            Value::String(continuation.to_owned()),
        );
    } else if query.trim().is_empty() {
        return None;
    } else {
        body.insert("query".into(), Value::String(query.to_owned()));
        if let Some(params) = params.filter(|params| !params.is_empty()) {
            if params.len() > 4096 {
                return None;
            }
            body.insert("params".into(), Value::String(params.to_owned()));
        }
    }
    Some(innertube_request(context, "/search", Value::Object(body)))
}

/// The Innertube request a route needs, or `None` for routes the
/// local API does not answer here yet (channel, playlist, hashtag,
/// post keep the Invidious path; static routes fetch nothing).
pub fn innertube_request_for_route(
    context: &InnertubeContext,
    route: &Route,
) -> Option<InnertubeRequest> {
    match route {
        Route::Watch { id } => Some(innertube_player_request(context, id, None, None)),
        Route::Search { query } => innertube_search_request(context, query, None, None),
        _ => None,
    }
}

/// The Innertube session from the settings carrier
/// (`innertubeClientVersion` and friends). Always `Some`: the
/// client version resolves through [`innertube_client_version`]
/// (setting, then the pinned youtubei.js default), so a context
/// can be built even before the shell/bridge injects a session,
/// exactly like youtubei.js starting from its `Constants`;
/// [`route_backend_plan`] still keeps the local backend out of
/// the plan until that injection shows up as a valid
/// `innertubeClientVersion`. A
/// shell/bridge that holds a live session version passes it to
/// [`innertube_client_version`] as the injected source when it
/// builds its context. Client name, `hl`, and `gl` default to
/// the youtubei.js session defaults (`WEB`, `en`, `US`); visitor
/// data and the API key stay absent unless the session supplied
/// them.
pub fn innertube_context_from_settings(data: &AppData) -> Option<InnertubeContext> {
    let optional = |key: &str| {
        let value = data.setting_str(key, "").trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    Some(InnertubeContext {
        client_name: optional("innertubeClientName").unwrap_or_else(|| "WEB".to_owned()),
        client_version: innertube_client_version(
            Some(data.setting_str("innertubeClientVersion", "")),
            None,
        ),
        hl: optional("innertubeHl").unwrap_or_else(|| "en".to_owned()),
        gl: optional("innertubeGl").unwrap_or_else(|| "US".to_owned()),
        visitor_data: optional("innertubeVisitorData"),
        api_key: optional("innertubeApiKey"),
        client_name_id: optional("innertubeClientNameId"),
    })
}

/// Backends to try for one route, in order: [`api_order`] with
/// the local API supported only where it can actually answer —
/// the route is one [`innertube_request_for_route`] builds a
/// request for (watch, search) and a shell/bridge transport is
/// present, which the carrier signals with a valid
/// `innertubeClientVersion`. Without that signal this is a plain
/// browser, where a direct Innertube POST to youtube.com is
/// cross-origin with custom headers and fails CORS, so the plan
/// is Invidious only instead of paying that failure before (or
/// after) the fallback. The feed routes plan by their source:
/// Popular is Invidious-only; Trending prefers the local tabs
/// the JS uses and falls back to the Invidious trending list
/// (`invidious_trending_url`), so a plain browser with no shell
/// transport still fills it from a real source instead of the
/// unsupported-backend state, and a local failure retries
/// Invidious when `backendFallback` allows; Home/Subscriptions
/// follow the preference order per channel, the second backend
/// retrying only the channels that failed on the first. Every
/// other route keeps the Invidious path, whatever the
/// preference says.
pub fn route_backend_plan(data: &AppData, route: &Route) -> Vec<Backend> {
    let shell_transport =
        valid_innertube_client_version(data.setting_str("innertubeClientVersion", "")).is_some();
    match route {
        Route::Popular => vec![Backend::Invidious],
        Route::Trending => {
            if !shell_transport {
                vec![Backend::Invidious]
            } else if matches!(
                data.setting_str("backendPreference", "local"),
                "invidious" | "yattee"
            ) {
                if data.setting_bool("backendFallback", false) {
                    vec![Backend::Invidious, Backend::Local]
                } else {
                    vec![Backend::Invidious]
                }
            } else if data.setting_bool("backendFallback", false) {
                vec![Backend::Local, Backend::Invidious]
            } else {
                vec![Backend::Local]
            }
        }
        Route::Home | Route::Subscriptions => api_order(data, shell_transport),
        _ => {
            let supports_local =
                shell_transport && matches!(route, Route::Watch { .. } | Route::Search { .. });
            api_order(data, supports_local)
        }
    }
}

/// A raw Innertube answer for `route` as the document its screen
/// reads, dispatching to the per-endpoint folder. `bgutils_urls`
/// is the caller's configured bgutils-js builds for the watch
/// document (see [`innertube_player_document`]); other routes
/// ignore it. `Err` for routes the local API does not answer
/// here, so a caller mixing the plan up fails loudly instead of
/// rendering a raw answer.
pub fn innertube_document_for_route(
    route: &Route,
    raw: &Value,
    bgutils_urls: Option<&Value>,
) -> Result<Value, String> {
    match route {
        Route::Watch { .. } => innertube_player_document(raw, bgutils_urls),
        Route::Search { .. } => innertube_search_document(raw),
        _ => Err("the local API does not answer this route yet".to_owned()),
    }
}

fn innertube_error(raw: &Value) -> Option<String> {
    let error = raw.get("error")?;
    Some(
        error
            .get("message")
            .and_then(Value::as_str)
            .filter(|message| !message.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| error.to_string()),
    )
}

/// Innertube text is `{ simpleText }` or `{ runs: [{ text }] }`.
fn innertube_text(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(text) = value.get("simpleText").and_then(Value::as_str) {
        return text.to_owned();
    }
    value
        .get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|run| run.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default()
}

/// Innertube sends most numbers as strings; accept both shapes.
fn innertube_u64(value: &Value, field: &str) -> Option<u64> {
    match value.get(field)? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn innertube_str(value: &Value, field: &str) -> Option<String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn innertube_thumbnails(value: Option<&Value>) -> Value {
    let thumbnails = value
        .and_then(|value| value.get("thumbnails"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.get("url")
                        .and_then(Value::as_str)
                        .is_some_and(image_url_ok)
                })
                .take(MAX_THUMBNAILS)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Value::Array(thumbnails)
}

/// `"3:33"` / `"1:02:03"` to seconds; anything else is not a duration.
fn innertube_duration(text: &str) -> Option<u64> {
    let mut seconds = 0u64;
    for part in text.trim().split(':') {
        seconds = seconds * 60 + part.parse::<u64>().ok()?;
    }
    Some(seconds)
}

/// Count of `"1,234 views"` / `"1.2M views"` / `"No views"`, via
/// the core compact parser the lockup port uses; the leading
/// integer alone would read "1.2M" as 1.
fn innertube_count(text: &str) -> Option<u64> {
    if text.trim().eq_ignore_ascii_case("no views") {
        return Some(0);
    }
    opentubex_core::local_lockup_video::parse_compact_count(text)
        .and_then(|count| u64::try_from(count).ok())
}

/// A raw `/search` answer as the document the search screen reads:
/// `{results: [...], continuation}` with Invidious-shaped rows
/// (`type`, `videoId`/`authorId`/`playlistId`, `lengthSeconds`,
/// `viewCount`, `publishedText`, `liveNow`, `videoThumbnails`), so
/// [`page_items`], [`merge_page_items`] and
/// [`continuation_from_document`] work unchanged and the next page
/// is one [`innertube_search_request`] continuation away. Renderers
/// are collected wherever they sit in the tree, first page or
/// continuation, like the net crate's parser.
pub fn innertube_search_document(raw: &Value) -> Result<Value, String> {
    if let Some(error) = innertube_error(raw) {
        return Err(error);
    }
    let mut rows = Vec::new();
    let mut continuation = None;
    collect_search_rows(raw, &mut rows, &mut continuation);
    let mut doc = Map::new();
    doc.insert("results".into(), Value::Array(rows));
    if let Some(token) = continuation {
        doc.insert("continuation".into(), Value::String(token));
    }
    if let Some(estimated) = innertube_u64(raw, "estimatedResults") {
        doc.insert("estimatedResults".into(), Value::from(estimated));
    }
    Ok(Value::Object(doc))
}

fn collect_search_rows(value: &Value, rows: &mut Vec<Value>, continuation: &mut Option<String>) {
    collect_search_rows_at(value, rows, continuation, 0);
}

/// [`collect_search_rows`] with the walk bounded: a page holds
/// at most [`MAX_PAGE_ROWS`] rows and renderers sit a handful
/// of levels deep, so a hostile answer nesting or listing far
/// past that stops instead of growing the row list (or the
/// stack) without limit. Hitting the row cap also drops any
/// later continuation: that page was not a real page.
fn collect_search_rows_at(
    value: &Value,
    rows: &mut Vec<Value>,
    continuation: &mut Option<String>,
    depth: u32,
) {
    if depth > 64 || rows.len() >= MAX_PAGE_ROWS {
        return;
    }
    match value {
        Value::Object(map) => {
            if let Some(renderer) = map
                .get("videoRenderer")
                .or_else(|| map.get("gridVideoRenderer"))
            {
                if let Some(row) = search_video_row(renderer) {
                    rows.push(row);
                }
                return;
            }
            if let Some(renderer) = map.get("shortsLockupViewModel") {
                if let Some(row) = search_short_lockup_row(renderer) {
                    rows.push(row);
                }
                return;
            }
            if let Some(renderer) = map.get("reelItemRenderer") {
                if let Some(id) = innertube_str(renderer, "videoId") {
                    rows.push(serde_json::json!({
                        "type": "video",
                        "videoId": id,
                        "title": innertube_text(renderer.get("headline")),
                        "viewCount": innertube_count(
                            &innertube_text(renderer.get("viewCountText"))
                        ),
                        "isShort": true,
                        "videoThumbnails": innertube_thumbnails(renderer.get("thumbnail")),
                    }));
                }
                return;
            }
            if let Some(renderer) = map.get("lockupViewModel") {
                if let Some(row) = lockup_video_row(renderer) {
                    rows.push(row);
                }
                return;
            }
            if let Some(renderer) = map.get("playlistVideoRenderer") {
                if let Some(row) = playlist_video_row(renderer) {
                    rows.push(row);
                }
                return;
            }
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                if let Some(row) = music_list_item_row(renderer) {
                    rows.push(row);
                }
                return;
            }
            if let Some(renderer) = map.get("channelRenderer") {
                if let Some(id) = innertube_str(renderer, "channelId") {
                    rows.push(serde_json::json!({
                        "type": "channel",
                        "authorId": id,
                        "author": innertube_text(renderer.get("title")),
                        "subCount": innertube_text(renderer.get("subscriberCountText")),
                        "authorThumbnails": innertube_thumbnails(renderer.get("thumbnail")),
                    }));
                }
                return;
            }
            if let Some(renderer) = map.get("playlistRenderer") {
                if let Some(id) = innertube_str(renderer, "playlistId") {
                    rows.push(serde_json::json!({
                        "type": "playlist",
                        "playlistId": id,
                        "title": innertube_text(renderer.get("title")),
                        "videoCount": innertube_u64(renderer, "videoCount"),
                        "playlistThumbnail": renderer.get("thumbnails")
                            .and_then(Value::as_array)
                            .and_then(|groups| groups.first())
                            .map(|group| innertube_thumbnails(Some(group)))
                            .unwrap_or_else(|| Value::Array(Vec::new())),
                    }));
                }
                return;
            }
            if let Some(renderer) = map.get("hashtagTileRenderer") {
                // `HashtagTile` in youtubei.js, the local search
                // row `parseListItem` maps to the Invidious
                // hashtag shape: title carries the `#`, the tag
                // rides `url`, counts are compact text.
                let title = innertube_text(renderer.get("hashtag"));
                let tag = title.trim().trim_start_matches('#');
                if !tag.is_empty() && tag.len() <= 128 {
                    rows.push(serde_json::json!({
                        "type": "hashtag",
                        "title": format!("#{tag}"),
                        "url": format!("/hashtag/{}", tag.to_lowercase()),
                        "videoCount": innertube_count(
                            &innertube_text(renderer.get("hashtagVideoCount"))
                        ),
                        "channelCount": innertube_count(
                            &innertube_text(renderer.get("hashtagChannelCount"))
                        ),
                    }));
                }
                return;
            }
            if let Some(renderer) = map.get("continuationItemRenderer") {
                *continuation = renderer
                    .get("continuationEndpoint")
                    .and_then(|endpoint| endpoint.get("continuationCommand"))
                    .and_then(|command| innertube_str(command, "token"))
                    .filter(|token| valid_continuation(token))
                    .or_else(|| continuation.take());
                return;
            }
            for child in map.values() {
                collect_search_rows_at(child, rows, continuation, depth + 1);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_search_rows_at(child, rows, continuation, depth + 1);
            }
        }
        _ => {}
    }
}

fn search_video_row(renderer: &Value) -> Option<Value> {
    let live = renderer
        .get("badges")
        .and_then(Value::as_array)
        .is_some_and(|badges| {
            badges.iter().any(|badge| {
                badge
                    .get("metadataBadgeRenderer")
                    .and_then(|badge| innertube_str(badge, "style"))
                    .is_some_and(|style| style.contains("LIVE"))
            })
        });
    let author_id = renderer
        .get("ownerText")
        .and_then(|owner| owner.get("runs"))
        .and_then(Value::as_array)
        .and_then(|runs| runs.first())
        .and_then(|run| run.get("navigationEndpoint"))
        .and_then(|endpoint| endpoint.get("browseEndpoint"))
        .and_then(|browse| innertube_str(browse, "browseId"));
    // Scheduled premiere/live: `upcomingEventData.startTime` is
    // epoch seconds, the Invidious `premiereTimestamp` shape.
    let premiere = renderer
        .get("upcomingEventData")
        .and_then(|event| innertube_u64(event, "startTime"));
    Some(serde_json::json!({
        "type": "video",
        "videoId": innertube_str(renderer, "videoId")?,
        "title": innertube_text(renderer.get("title")),
        "author": innertube_text(renderer.get("ownerText")),
        "authorId": author_id,
        "lengthSeconds": innertube_duration(&innertube_text(renderer.get("lengthText"))),
        "viewCount": innertube_count(&innertube_text(renderer.get("viewCountText"))),
        "publishedText": innertube_text(renderer.get("publishedTimeText")),
        "liveNow": live,
        "isUpcoming": premiere.is_some(),
        "premiereTimestamp": premiere,
        "videoThumbnails": innertube_thumbnails(renderer.get("thumbnail")),
    }))
}

/// A Shorts lockup (`parseShort` in `local-feed-parsers.js`): the
/// ID rides the tap endpoint, the title the overlay's primary
/// text or, on slim lockups, the accessibility text before its
/// last list separator, and views the secondary text.
fn search_short_lockup_row(renderer: &Value) -> Option<Value> {
    let id = renderer
        .get("onTap")
        .and_then(|tap| tap.get("innertubeCommand"))
        .and_then(|command| command.get("reelWatchEndpoint"))
        .and_then(|endpoint| innertube_str(endpoint, "videoId"))?;
    let overlay = renderer.get("overlayMetadata");
    let overlay_text = |key: &str| {
        overlay
            .and_then(|overlay| overlay.get(key))
            .and_then(|text| innertube_str(text, "content"))
            .unwrap_or_default()
    };
    let mut title = overlay_text("primaryText");
    if title.is_empty() {
        let accessible = innertube_str(renderer, "accessibilityText").unwrap_or_default();
        let end = [", ", "、", "، ", "，"]
            .iter()
            .filter_map(|separator| accessible.rfind(separator))
            .max()
            .unwrap_or(accessible.len());
        title = accessible[..end].to_owned();
    }
    let thumbnails = renderer
        .get("thumbnailViewModel")
        .and_then(|model| model.get("thumbnailViewModel"))
        .and_then(|model| model.get("image"))
        .and_then(|image| image.get("sources"))
        .and_then(Value::as_array)
        .map(|sources| {
            sources
                .iter()
                .filter(|source| {
                    source
                        .get("url")
                        .and_then(Value::as_str)
                        .is_some_and(image_url_ok)
                })
                .take(MAX_THUMBNAILS)
                .cloned()
                .collect::<Vec<Value>>()
        })
        .unwrap_or_default();
    Some(serde_json::json!({
        "type": "video",
        "videoId": id,
        "title": title.trim(),
        "viewCount": innertube_count(&overlay_text("secondaryText")),
        "isShort": true,
        "videoThumbnails": thumbnails,
    }))
}

/// Raw attestation data a shell/bridge merge lifted from the watch
/// page's `window.ytAtN(...)`, validated the way the mint reads it
/// (`src/botGuardScript.js`): `R.bgChallenge` must exist, and either
/// it carries an interpreter URL (then `program` and `globalName`
/// run it) or the mint refreshes the challenge through
/// `/youtubei/v1/att/get` with the `T` eacr token. The verbatim
/// value rides along for the mint; nothing here mints or invents a
/// token.
#[derive(Clone, Debug, PartialEq)]
pub struct RawAttestation {
    /// The `initialAttestationData` value, verbatim.
    pub data: Value,
    /// `R.bgChallenge.interpreterUrl` unwrapped, `https:` filled in
    /// for a protocol-relative URL like the mint does; `None` when
    /// the challenge must be refreshed first.
    pub interpreter_url: Option<String>,
}

impl RawAttestation {
    /// Whether the mint must refresh the challenge through
    /// `/att/get` (with `T`) before it can run BotGuard.
    pub fn needs_challenge_refresh(&self) -> bool {
        self.interpreter_url.is_none()
    }
}

/// Validate raw `initialAttestationData`, naming the missing piece
/// instead of letting the mint fail on it later. An empty `R` or a
/// `bgChallenge` with neither an interpreter URL nor a `T` token to
/// refresh it is refused here.
pub fn raw_attestation(value: &Value) -> Result<RawAttestation, String> {
    let challenge = value
        .get("R")
        .filter(|data| data.is_object())
        .and_then(|data| data.get("bgChallenge"))
        .filter(|challenge| challenge.is_object())
        .ok_or("initialAttestationData has no R.bgChallenge object")?;
    let interpreter_url = challenge
        .get("interpreterUrl")
        .and_then(|url| url.get("privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(|url| match url.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => url.to_owned(),
        });
    if interpreter_url.is_some() {
        for field in ["program", "globalName"] {
            if innertube_str(challenge, field).is_none() {
                return Err(format!(
                    "initialAttestationData R.bgChallenge has an interpreterUrl but no {field}"
                ));
            }
        }
    } else if innertube_str(value, "T").is_none() {
        return Err(
            "initialAttestationData R.bgChallenge has no interpreterUrl and no T token to refresh it"
                .to_owned(),
        );
    }
    Ok(RawAttestation {
        data: value.clone(),
        interpreter_url,
    })
}

/// One inclusive byte range of a VOD format (`initRange` /
/// `indexRange` in the raw `/player` answer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VodSegmentRange {
    pub start: u64,
    pub end: u64,
}

impl VodSegmentRange {
    /// Bytes the range covers, both ends included.
    pub fn byte_len(&self) -> u64 {
        self.end - self.start + 1
    }

    fn to_json(self) -> Value {
        serde_json::json!({ "start": self.start, "end": self.end })
    }
}

/// Which segment index a VOD format's index range holds, by
/// container: an MP4 `sidx` box or WebM cues, the two parsers
/// `createVodMediaSegmentIndex` in `SabrManifestParser.js` picks
/// between (ported in core `mp4_segment_index_parser` /
/// `webm_segment_index_parser`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VodSegmentIndexKind {
    Sidx,
    Cues,
}

impl VodSegmentIndexKind {
    /// The `segmentIndexKind` spelling the watch document carries,
    /// so a format without measured `segments` still names the
    /// index its segments are derived from.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sidx => "sidx",
            Self::Cues => "cues",
        }
    }
}

/// A VOD format's segment layout: where its init segment and its
/// segment index sit in the file the SABR init request returns.
/// The player slices both ranges out of that buffer and hands the
/// index bytes to the parser [`VodSegmentIndexKind`] names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VodSegmentLayout {
    pub kind: VodSegmentIndexKind,
    pub init: VodSegmentRange,
    pub index: VodSegmentRange,
}

impl VodSegmentLayout {
    /// The init and index bytes of `buffer`, or an error naming
    /// the range the buffer is too short for. The JS slices
    /// silently truncate, which surfaces later as a parser error
    /// on bytes that were never the index.
    pub fn slice<'a>(&self, buffer: &'a [u8]) -> Result<(&'a [u8], &'a [u8]), String> {
        let cut = |name: &str, range: VodSegmentRange| {
            let (start, end) = (range.start as usize, range.end as usize);
            buffer.get(start..=end).ok_or_else(|| {
                format!(
                    "VOD {name} range {}-{} exceeds the {}-byte init response",
                    range.start,
                    range.end,
                    buffer.len()
                )
            })
        };
        Ok((cut("init", self.init)?, cut("index", self.index)?))
    }
}

fn vod_segment_range(format: &Value, field: &str) -> Result<VodSegmentRange, String> {
    let range = format
        .get(field)
        .ok_or_else(|| format!("VOD format has no {field}"))?;
    let offset = |name: &str| {
        innertube_u64(range, name)
            .ok_or_else(|| format!("VOD format {field}.{name} is not a byte offset"))
    };
    let (start, end) = (offset("start")?, offset("end")?);
    if end < start {
        return Err(format!(
            "VOD format {field} ends at {end} before it starts at {start}"
        ));
    }
    Ok(VodSegmentRange { start, end })
}

/// The segment layout of one raw adaptive format, or an error
/// naming why it cannot be a VOD SABR stream: no usable
/// init/index ranges, or a container whose segment index is
/// neither `sidx` nor cues. Ranges accept the string offsets
/// Innertube sends and the numeric ones the normalized document
/// carries.
pub fn vod_segment_layout(format: &Value) -> Result<VodSegmentLayout, String> {
    let mime = innertube_str(format, "mimeType")
        .or_else(|| innertube_str(format, "type"))
        .unwrap_or_default();
    let container = mime.split(';').next().unwrap_or_default().trim();
    let kind = if container.ends_with("/mp4") {
        VodSegmentIndexKind::Sidx
    } else if container.ends_with("/webm") {
        VodSegmentIndexKind::Cues
    } else {
        return Err(format!(
            "VOD format mimeType {mime:?} has no sidx or cues segment index"
        ));
    };
    Ok(VodSegmentLayout {
        kind,
        init: vod_segment_range(format, "initRange")?,
        index: vod_segment_range(format, "indexRange")?,
    })
}

/// The vendored bgutils-js asset for one module, and only that
/// asset: the bridge's `isLocalBgutilsUrl` spellings, so a remote
/// or swapped-module URL never enters the watch document. The
/// `file:` arm percent-decodes like the bridge's
/// `decodeURIComponent(pathname)`; a malformed escape refuses.
fn is_local_bgutils_url(key: &str, url: &str) -> bool {
    let asset = format!("bgutils/{key}.js");
    if url == asset
        || url == format!("./{asset}")
        || url == format!("/{asset}")
        || url == format!("tauri://localhost/{asset}")
        || url == format!("asset://localhost/{asset}")
        || url == format!("http://tauri.localhost/{asset}")
    {
        return true;
    }
    let Some(path) = url
        .get(..5)
        .filter(|scheme| scheme.eq_ignore_ascii_case("file:"))
        .map(|_| &url[5..])
        .filter(|path| !path.contains(['?', '#']))
    else {
        return false;
    };
    // Remote-share authority and encoded separators are not a
    // local copy (bridge parity); downstream re-checks anyway.
    if let Some(after) = path.strip_prefix("//") {
        let authority = after.split('/').next().unwrap_or_default();
        if !(authority.is_empty() || authority.eq_ignore_ascii_case("localhost")) {
            return false;
        }
    }
    let lower = path.to_ascii_lowercase();
    if ["%2f", "%5c", "%00"].iter().any(|esc| lower.contains(esc)) {
        return false;
    }
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
            let (Some(high), Some(low)) = (
                bytes.get(index + 1).copied().and_then(hex),
                bytes.get(index + 2).copied().and_then(hex),
            ) else {
                return false;
            };
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded)
        .is_ok_and(|path| path == asset || path.ends_with(&format!("/{asset}")))
}

/// A raw `/player` answer as the watch document the screens read:
/// Invidious field names (`authorId`, `lengthSeconds`, `liveNow`,
/// `formatStreams`, `adaptiveFormats` with `type`/`url`/
/// `qualityLabel`, `captions` as label/language/url), plus
/// `playbackRoute` (`direct`, `needsDecipher`, `sabr`, `manifest`,
/// `unplayable`, `noStreams`, mirroring the net crate's
/// classification), `playabilityStatus`/`playabilityReason`,
/// `serverAbrStreamingUrl`, and `cipheredFormatCount`. Only formats
/// with a direct URL enter `formatStreams`; adaptive formats also
/// enter with their SABR manifest fields (init/index ranges,
/// `lastModified`, `xtags`, duration) when they carry both ranges,
/// URL or not, so the watch player can build the SABR manifest
/// from this document instead of the route alone. Ciphered formats
/// keep their count instead of posing as playable. An unplayable answer is a document with its
/// reason, not an error, so the screen can show it; only an
/// Innertube `{error}` payload or a shapeless answer errors.
/// PO-token mint data rides along when the raw answer already
/// carries it (a shell/bridge merge of the watch page's
/// `window.ytAtN(...)` attestation and `ytcfg`, which a bare
/// `/player` answer does not contain): `initialAttestationData`
/// only when [`raw_attestation`] accepts it, plus object
/// `ytConfig` and `context`,
/// under the names `sabr_mint_request` reads. `bgutilsUrls` is
/// the app's own config, never YouTube's: the caller passes the
/// configured bgutils-js builds (`bgutils_urls`, from the
/// settings carrier / host injection in `app.rs`) and each key
/// falls back to a raw-carried value. Only the vendored local
/// spellings survive, trimmed (mirroring the bridge's
/// `isLocalBgutilsUrl`: `bgutils/<key>.js` relative, `./`, `/`,
/// `tauri://localhost/`, `asset://localhost/`, or
/// `http://tauri.localhost/`, or a `file:` URL ending
/// `/bgutils/<key>.js` with no query or hash); a remote or
/// swapped-module value drops per key instead of failing the
/// document. When no local source survives at all, all three
/// keys default to `./bgutils/<key>.js`, which the plain-web
/// dist now bundles; a partial local set stays partial rather
/// than inventing the other keys' base. Absent or malformed
/// mint data stays absent instead of posing as attestation the
/// mint would only refuse later.
pub fn innertube_player_document(
    raw: &Value,
    bgutils_urls: Option<&Value>,
) -> Result<Value, String> {
    if let Some(error) = innertube_error(raw) {
        return Err(error);
    }
    let playability = raw
        .get("playabilityStatus")
        .ok_or("unexpected Innertube response: missing playabilityStatus")?;
    let status = innertube_str(playability, "status").unwrap_or_default();
    let details = raw.get("videoDetails");
    let streaming = raw.get("streamingData");
    let formats = |key: &str| -> Vec<Value> {
        streaming
            .and_then(|data| data.get(key))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (format_streams, adaptive) = (formats("formats"), formats("adaptiveFormats"));
    let ciphered = format_streams
        .iter()
        .chain(&adaptive)
        .filter(|format| {
            innertube_str(format, "url").is_none()
                && innertube_str(format, "signatureCipher").is_some()
        })
        .count();
    let stream_rows = |formats: &[Value]| -> Vec<Value> {
        formats
            .iter()
            .filter_map(|format| {
                Some(serde_json::json!({
                    "itag": innertube_u64(format, "itag"),
                    "type": innertube_str(format, "mimeType").unwrap_or_default(),
                    "url": innertube_str(format, "url")?,
                    "qualityLabel": innertube_str(format, "qualityLabel"),
                    "width": innertube_u64(format, "width"),
                    "height": innertube_u64(format, "height"),
                    "bitrate": innertube_u64(format, "bitrate"),
                }))
            })
            .collect()
    };
    // Adaptive rows also carry the SABR manifest fields
    // (`player::sabr_source_from_innertube` reads them): a format
    // with a valid VOD segment layout but no URL is a SABR stream,
    // not a direct one, so it enters the list without posing as
    // direct (the route below counts only rows with a URL). Ranges
    // are normalized to numeric offsets; a format whose ranges do
    // not validate keeps no ranges instead of junk the manifest
    // builder would only refuse later. A format without measured
    // `segments` keeps its layout's index kind (`sidx`/`cues`), the
    // derivation the bridge runs over the init/index document. Live
    // formats are self-initializing and carry neither ranges nor
    // segments, only `targetDurationSec`; they (and the itag-387
    // live-caption format) enter on that alone instead of dropping
    // out of the document the live manifest is built from.
    let adaptive_rows: Vec<Value> = adaptive
        .iter()
        .filter_map(|format| {
            let url = innertube_str(format, "url");
            let layout = vod_segment_layout(format).ok();
            let target_duration = format
                .get("targetDurationSec")
                .and_then(Value::as_f64)
                .filter(|secs| secs.is_finite() && *secs > 0.0);
            let segments = format
                .get("segments")
                .and_then(Value::as_array)
                .filter(|segments| !segments.is_empty())
                .cloned();
            if url.is_none()
                && layout.is_none()
                && target_duration.is_none()
                && segments.is_none()
                && innertube_u64(format, "itag") != Some(387)
            {
                return None;
            }
            Some(serde_json::json!({
                "itag": innertube_u64(format, "itag"),
                "type": innertube_str(format, "mimeType").unwrap_or_default(),
                "mimeType": innertube_str(format, "mimeType"),
                "url": url,
                "qualityLabel": innertube_str(format, "qualityLabel"),
                "quality": innertube_str(format, "quality"),
                "width": innertube_u64(format, "width"),
                "height": innertube_u64(format, "height"),
                "fps": innertube_u64(format, "fps"),
                "bitrate": innertube_u64(format, "bitrate"),
                "approxDurationMs": innertube_u64(format, "approxDurationMs"),
                "lastModified": innertube_str(format, "lastModified"),
                "xtags": innertube_str(format, "xtags"),
                "initRange": layout.map(|layout| layout.init.to_json()),
                "indexRange": layout.map(|layout| layout.index.to_json()),
                "segmentIndexKind": layout.map(|layout| layout.kind.as_str()),
                "segments": segments,
                "audioSampleRate": innertube_u64(format, "audioSampleRate"),
                "audioChannels": innertube_u64(format, "audioChannels"),
                "language": innertube_str(format, "language"),
                "label": format.get("audioTrack")
                    .and_then(|track| innertube_str(track, "displayName"))
                    .or_else(|| format.get("captionTrack")
                        .and_then(|track| innertube_str(track, "displayName"))),
                "colorInfo": format.get("colorInfo").cloned(),
                "targetDurationSec": target_duration,
            }))
        })
        .collect();
    let format_rows = stream_rows(&format_streams);
    let adaptive_direct = adaptive_rows
        .iter()
        .any(|row| row.get("url").is_some_and(|url| !url.is_null()));
    let server_abr = streaming.and_then(|data| innertube_str(data, "serverAbrStreamingUrl"));
    let route = if status != "OK" {
        "unplayable"
    } else if !format_rows.is_empty() || adaptive_direct {
        "direct"
    } else if ciphered > 0 {
        "needsDecipher"
    } else if server_abr.is_some() {
        "sabr"
    } else if streaming.is_some_and(|data| {
        innertube_str(data, "dashManifestUrl").is_some()
            || innertube_str(data, "hlsManifestUrl").is_some()
    }) {
        "manifest"
    } else {
        "noStreams"
    };
    let captions = raw
        .get("captions")
        .and_then(|captions| captions.get("playerCaptionsTracklistRenderer"))
        .and_then(|renderer| renderer.get("captionTracks"))
        .and_then(Value::as_array)
        .map(|tracks| {
            tracks
                .iter()
                .filter_map(|track| {
                    Some(serde_json::json!({
                        "label": innertube_text(track.get("name")),
                        "languageCode": innertube_str(track, "languageCode").unwrap_or_default(),
                        "url": innertube_str(track, "baseUrl")?,
                    }))
                })
                .collect::<Vec<Value>>()
        })
        .unwrap_or_default();
    let detail = |field: &str| details.and_then(|details| innertube_str(details, field));
    // `getSabrLiveTargetDuration` (Watch.js gates it on an ongoing
    // live stream): the largest positive format target duration,
    // which the player turns into the manifest's
    // `live.targetDurationSec`. A VOD/post-live answer keeps none,
    // however its formats are paced.
    let live_now = details
        .and_then(|d| d.get("isLive"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let live_target_duration = live_now
        .then(|| {
            opentubex_core::sabr_protocol::get_sabr_live_target_duration(
                &adaptive
                    .iter()
                    .map(|format| {
                        format
                            .get("targetDurationSec")
                            .and_then(Value::as_f64)
                            .filter(|secs| secs.is_finite())
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten();
    let mut doc = serde_json::json!({
        "videoId": detail("videoId").unwrap_or_default(),
        "title": detail("title").unwrap_or_default(),
        "author": detail("author").unwrap_or_default(),
        "authorId": detail("channelId").unwrap_or_default(),
        "lengthSeconds": details.and_then(|d| innertube_u64(d, "lengthSeconds")),
        "viewCount": details.and_then(|d| innertube_u64(d, "viewCount")),
        "description": detail("shortDescription").unwrap_or_default(),
        "liveNow": live_now,
        "liveTargetDurationSec": live_target_duration,
        "videoThumbnails": innertube_thumbnails(details.and_then(|d| d.get("thumbnail"))),
        "formatStreams": format_rows,
        "adaptiveFormats": adaptive_rows,
        "captions": captions,
        "dashUrl": streaming.and_then(|data| innertube_str(data, "dashManifestUrl")),
        "hlsUrl": streaming.and_then(|data| innertube_str(data, "hlsManifestUrl")),
        "serverAbrStreamingUrl": server_abr,
        "cipheredFormatCount": ciphered,
        "playabilityStatus": status,
        "playabilityReason": innertube_str(playability, "reason"),
        "playbackRoute": route,
    });
    // Mint data the raw answer already carries, verbatim; the
    // attestation must pass the mint's own shape check
    // ([`raw_attestation`]), not just carry an object `R`.
    if let Some(attestation) = raw
        .get("initialAttestationData")
        .and_then(|data| raw_attestation(data).ok())
    {
        doc["initialAttestationData"] = attestation.data;
    }
    for key in ["ytConfig", "context"] {
        if let Some(value) = raw.get(key).filter(|value| value.is_object()) {
            doc[key] = value.clone();
        }
    }
    // Configured builds win per key over a raw-carried set, like
    // the mint's own source order; junk keys drop, and a remote
    // or swapped-module value drops per key (a local value from
    // the next source still fills it) instead of failing the
    // document. No local source at all defaults to the bundled
    // plain-web dist assets; a partial local set stays partial.
    let mut bgutils = Map::new();
    for key in ["botguard", "utils", "webpo"] {
        let url = [bgutils_urls, raw.get("bgutilsUrls")]
            .iter()
            .find_map(|source| {
                source
                    .and_then(|source| source.get(key))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|url| is_local_bgutils_url(key, url))
            });
        if let Some(url) = url {
            bgutils.insert(key.into(), Value::String(url.to_owned()));
        }
    }
    if bgutils.is_empty() {
        for key in ["botguard", "utils", "webpo"] {
            bgutils.insert(key.into(), Value::String(format!("./bgutils/{key}.js")));
        }
    }
    doc["bgutilsUrls"] = Value::Object(bgutils);
    // SABR session data for `sabr_source_from_innertube`: a
    // raw-carried `sabrData` verbatim, else the ustreamer config
    // the /player answer nests under `playerConfig` (youtubei.js
    // `player_config.media_common_config...` in Watch.js). No
    // token is invented; minting stays the mint request's job.
    if let Some(sabr_data) = raw.get("sabrData").filter(|data| data.is_object()) {
        doc["sabrData"] = sabr_data.clone();
    } else if let Some(config) = raw
        .get("playerConfig")
        .and_then(|config| config.get("mediaCommonConfig"))
        .and_then(|config| config.get("mediaUstreamerRequestConfig"))
        .and_then(|config| innertube_str(config, "videoPlaybackUstreamerConfig"))
    {
        doc["sabrData"] = serde_json::json!({ "ustreamerConfig": config });
    }
    Ok(doc)
}

/// Merges raw attestation produced for one video (the net
/// crate's `produce_raw_attestation`, handed over as
/// `{initialAttestationData, ytConfig, context}` because this
/// crate cannot depend on the net crate) into a player document
/// from [`innertube_player_document`], under the names
/// `sabr_mint_request` reads. Each field fills only when the
/// document's value is missing or unusable and the produced
/// value is usable: `initialAttestationData` must pass
/// [`raw_attestation`] on both sides, `ytConfig` and `context`
/// must be non-empty objects. A field the document already
/// carries validly is never overwritten, and a field with no
/// usable produced value is left untouched. Only the three
/// mint fields are read from `produced`; anything else it
/// carries (`bgutilsUrls`, `sabrData`, a token, junk keys) is
/// dropped, so the document's own `bgutilsUrls` and `sabrData`
/// survive the merge exactly as built. A non-object document
/// or produced value merges nothing. Returns whether the
/// document changed.
pub fn merge_raw_attestation_into_player_document(
    player_document: &mut Value,
    produced: &Value,
) -> bool {
    let (Some(document), Some(produced)) = (player_document.as_object_mut(), produced.as_object())
    else {
        return false;
    };
    let mut changed = false;
    if document
        .get("initialAttestationData")
        .is_none_or(|value| raw_attestation(value).is_err())
    {
        if let Some(attestation) = produced
            .get("initialAttestationData")
            .and_then(|value| raw_attestation(value).ok())
        {
            document.insert("initialAttestationData".to_owned(), attestation.data);
            changed = true;
        }
    }
    let usable_object = |value: &Value| value.as_object().is_some_and(|object| !object.is_empty());
    for key in ["ytConfig", "context"] {
        if document.get(key).is_none_or(|value| !usable_object(value)) {
            if let Some(value) = produced.get(key).filter(|value| usable_object(value)) {
                document.insert(key.to_owned(), value.clone());
                changed = true;
            }
        }
    }
    changed
}

// ---- Home / Subscriptions / Trending / Popular feeds ----
//
// The fetch/parse layer the four feed screens share. Popular is
// Invidious-only (`getInvidiousPopularFeed`); Trending prefers
// the local tabs (`getLocalTrending`, one `/browse` per tab,
// music through the charts playlist) and falls back to the
// Invidious trending list, so plain web fills it too; Home and
// Subscriptions read the
// same per-channel subscription feed (`refreshSubscription*-
// FromRemote` in `helpers/subscriptions.js`: one channel-tab
// request per subscribed channel on either backend, failures
// collected per channel instead of failing the feed). Home's
// shelves/recommendations rank these rows (core
// `home_recommendations`); signed-in YouTube recommendations
// need account auth and are not fetched here. RSS refresh
// (`useRssFeeds`) is a third per-channel source the shell can
// feed into `subscription_feed_document` as Invidious-shaped
// rows; its XML parser is core `feed_rss`.

/// One subscribed channel a feed refresh fetches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedChannel {
    pub id: String,
    pub name: String,
}

/// Channels of the active profile whose `feed` type is enabled
/// (`getSubscriptionsForFeed`): a missing `feedTypes` array
/// enables every feed, an explicit array only its members.
/// Invalid and duplicate channel IDs drop out, first wins.
/// `feed` is `videos`, `shorts`, `live`, or `posts`; anything
/// else enables every channel, like the JS check.
pub fn subscription_channels(data: &AppData, feed: &str) -> Vec<FeedChannel> {
    let mut seen = std::collections::HashSet::new();
    data.active_profile()
        .subscriptions
        .iter()
        .filter_map(|channel| {
            let id = channel.get("id").and_then(Value::as_str)?;
            if id.is_empty() {
                return None;
            }
            let enabled = !matches!(feed, "videos" | "shorts" | "live" | "posts")
                || match channel.get("feedTypes").and_then(Value::as_array) {
                    None => true,
                    Some(types) => types.iter().any(|kind| kind.as_str() == Some(feed)),
                };
            // Dedupe after the feed check: a duplicate entry
            // that opted out of this feed must not shadow a
            // later duplicate that opted in.
            if !enabled || !seen.insert(id.to_owned()) {
                return None;
            }
            Some(FeedChannel {
                id: id.to_owned(),
                name: channel
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            })
        })
        .collect()
}

/// Invidious channel-tab URLs for one subscription feed, paired
/// with the channel each answers for (`getInvidiousChannel-
/// Videos/Shorts/Live`, community posts): `channels/{id}/videos`,
/// `shorts`, `streams`, or `community`. Empty for an unknown
/// feed. Fetch them in any order/concurrency; hand the answers
/// to `subscription_feed_document` with their channel IDs.
pub fn subscription_feed_urls(instance: &str, data: &AppData, feed: &str) -> Vec<(String, String)> {
    let endpoint = match feed {
        "videos" => "videos",
        "shorts" => "shorts",
        "live" => "streams",
        "posts" => "community",
        _ => return Vec::new(),
    };
    subscription_channels(data, feed)
        .into_iter()
        .map(|channel| {
            let url = format!(
                "{instance}/api/v1/channels/{}/{endpoint}",
                percent_encode(&channel.id)
            );
            (channel.id, url)
        })
        .collect()
}

/// Innertube `/browse` requests for one subscription feed,
/// paired with their channel (`getLocalChannelVideos`,
/// `getLocalChannelLiveStreams`, `getLocalChannelCommunity`:
/// the channel's tab protobuf params; shorts browse the
/// channel's shorts uploads playlist, `UUSH…`, like
/// `getChannelShortsLocal`). Empty for an unknown feed.
pub fn innertube_subscription_requests(
    context: &InnertubeContext,
    data: &AppData,
    feed: &str,
) -> Vec<(String, InnertubeRequest)> {
    if !matches!(feed, "videos" | "shorts" | "live" | "posts") {
        return Vec::new();
    }
    subscription_channels(data, feed)
        .into_iter()
        .map(|channel| {
            let request = match feed {
                "shorts" => innertube_playlist_browse_request(
                    context,
                    &channel_playlist_id(&channel.id, "shorts"),
                ),
                _ => {
                    let params = match feed {
                        "live" => "EgdzdHJlYW1z8gYECgJ6AA%3D%3D",
                        "posts" => "EgVwb3N0c_IGBAoCSgA%3D",
                        _ => "EgZ2aWRlb3PyBgQKAjoA",
                    };
                    innertube_browse_request(context, &channel.id, Some(params), None)
                }
            };
            (channel.id, request)
        })
        .collect()
}

/// `getChannelPlaylistId(channelId, type, 'newest')`: the
/// uploads-playlist ID a channel ID maps to (`UC…` prefix swap).
fn channel_playlist_id(channel_id: &str, feed: &str) -> String {
    let prefix = match feed {
        "live" => "UULV",
        "shorts" => "UUSH",
        _ => "UULF",
    };
    match channel_id.strip_prefix("UC") {
        Some(rest) => format!("{prefix}{rest}"),
        None => channel_id.to_owned(),
    }
}

/// One Innertube `POST /browse` spec: `browseId`, optional tab
/// `params`, optional music-charts `formData`.
fn innertube_browse_request(
    context: &InnertubeContext,
    browse_id: &str,
    params: Option<&str>,
    form_data: Option<Value>,
) -> InnertubeRequest {
    let mut body = Map::new();
    body.insert("context".into(), innertube_context_json(context));
    body.insert("browseId".into(), Value::String(browse_id.to_owned()));
    if let Some(params) = params {
        body.insert("params".into(), Value::String(params.to_owned()));
    }
    if let Some(form_data) = form_data {
        body.insert("formData".into(), form_data);
    }
    innertube_request(context, "/browse", Value::Object(body))
}

/// `POST /browse` for a playlist (`innertube.getPlaylist`): the
/// browse ID is `VL{playlistId}`, kept as-is when the ID already
/// carries the prefix (music chart IDs do).
pub fn innertube_playlist_browse_request(
    context: &InnertubeContext,
    playlist_id: &str,
) -> InnertubeRequest {
    let browse_id = if playlist_id.starts_with("VL") {
        playlist_id.to_owned()
    } else {
        format!("VL{playlist_id}")
    };
    innertube_browse_request(context, &browse_id, None, None)
}

/// The trending region: the `region` setting uppercased
/// (`Trending.vue`), `US` when unset (the settings default).
pub fn trending_region(data: &AppData) -> String {
    let region = data.setting_str("region", "US").trim();
    if region.is_empty() {
        "US".to_owned()
    } else {
        region.to_ascii_uppercase()
    }
}

/// The Innertube request one trending tab needs
/// (`getLocalTrending` via core `trending_browse`): gaming,
/// sports, and podcasts browse their destination; music
/// browses `FEmusic_charts` with the region as the selected
/// country, and its answer goes to
/// `innertube_music_chart_playlist_id` before the playlist
/// browse. The session location is the context's `gl`, which
/// the caller sets from `trending_region`. `Err` for an unknown
/// tab, the JS `Unknown trending tab`. The music request names
/// the `YTMUSIC` client the JS `actions.execute` option picks;
/// the shell/bridge session supplies that client's version, as
/// it does the WEB one.
pub fn innertube_trending_request(
    context: &InnertubeContext,
    region: &str,
    tab: &str,
) -> Result<InnertubeRequest, String> {
    use opentubex_core::local_browse_search_requests::{
        trending_browse, trending_tab, TrendingBrowse,
    };
    let tab = trending_tab(tab).map_err(str::to_owned)?;
    Ok(match trending_browse(tab, region) {
        TrendingBrowse::Destination { browse_id, params } => {
            innertube_browse_request(context, browse_id, Some(params), None)
        }
        TrendingBrowse::MusicCharts {
            browse_id,
            selected_values,
            client,
            ..
        } => {
            let mut music = context.clone();
            music.client_name = client.to_owned();
            music.client_name_id = None;
            innertube_browse_request(
                &music,
                browse_id,
                None,
                Some(serde_json::json!({ "selectedValues": selected_values })),
            )
        }
    })
}

/// The chart playlist a raw `FEmusic_charts` answer names
/// (`getLocalMusicChartPlaylistId`, core
/// `local_music_charts`): the auto-generated trending chart
/// when present, else the first video chart. `Err` is the JS
/// `No music chart found`, or the Innertube error payload.
pub fn innertube_music_chart_playlist_id(raw: &Value) -> Result<String, String> {
    if let Some(error) = innertube_error(raw) {
        return Err(error);
    }
    let mut items = Vec::new();
    collect_music_chart_items(raw, &mut items);
    opentubex_core::local_music_charts::get_local_music_chart_playlist_id(&items)
        .map(str::to_owned)
        .ok_or_else(|| "No music chart found".to_owned())
}

fn collect_music_chart_items(
    value: &Value,
    items: &mut Vec<opentubex_core::local_music_charts::ChartItem>,
) {
    match value {
        Value::Object(map) => {
            if let Some(renderer) = map.get("musicTwoRowItemRenderer") {
                let endpoint = renderer
                    .get("navigationEndpoint")
                    .and_then(|endpoint| endpoint.get("browseEndpoint"));
                if let Some(id) = endpoint.and_then(|endpoint| innertube_str(endpoint, "browseId"))
                {
                    let page_type = endpoint
                        .and_then(|endpoint| endpoint.get("browseEndpointContextSupportedConfigs"))
                        .and_then(|configs| configs.get("browseEndpointContextMusicConfig"))
                        .and_then(|config| innertube_str(config, "pageType"))
                        .unwrap_or_default();
                    items.push(opentubex_core::local_music_charts::ChartItem {
                        id,
                        item_type: if page_type == "MUSIC_PAGE_TYPE_PLAYLIST" {
                            "playlist".to_owned()
                        } else {
                            "other".to_owned()
                        },
                    });
                }
                return;
            }
            for child in map.values() {
                collect_music_chart_items(child, items);
            }
        }
        Value::Array(values) => {
            for child in values {
                collect_music_chart_items(child, items);
            }
        }
        _ => {}
    }
}

/// A raw trending `/browse` answer (or the music chart
/// playlist's) as `{videos, continuation?}` of Invidious-shaped
/// rows, deduplicated by video ID, order kept
/// (`feed.videos.map(parseLocalListVideo).filter(Boolean)`).
/// An Innertube `{error}` payload, or a channel alert with no
/// videos, is the error state; an answer with no recognizable
/// rows is an empty feed, not an error.
pub fn innertube_trending_document(raw: &Value) -> Result<Value, String> {
    if let Some(error) = innertube_error(raw) {
        return Err(error);
    }
    let (videos, continuation) = innertube_feed_rows(raw, None);
    if videos.is_empty() {
        if let Some(alert) = innertube_alert(raw) {
            return Err(alert);
        }
    }
    let mut doc = Map::new();
    doc.insert("videos".into(), Value::Array(videos));
    if let Some(token) = continuation {
        doc.insert("continuation".into(), Value::String(token));
    }
    Ok(Value::Object(doc))
}

/// The Invidious trending list (`GET /api/v1/trending`, the
/// fallback backend for the Trending feed): `region` is the ISO
/// country code from `trending_region` (empty leaves the
/// instance default), and the tab maps to the endpoint's
/// `type` values, which only know `gaming`, `livestreams`, and
/// `default`; the music, sports, and podcasts tabs have no
/// Invidious type, so they read the default list rather than
/// failing the feed. An unknown tab also reads the default
/// list here, unlike the local request, whose JS throws.
pub fn invidious_trending_url(instance: &str, region: &str, tab: &str) -> String {
    let kind = match tab {
        "gaming" => "gaming",
        "live" | "livestreams" => "livestreams",
        _ => "default",
    };
    let mut url = format!("{instance}/api/v1/trending?type={kind}");
    let region = region.trim();
    if !region.is_empty() {
        url.push_str("&region=");
        url.push_str(&percent_encode(&region.to_ascii_uppercase()));
    }
    url
}

/// An Invidious trending answer (a bare video list) as the
/// `{videos}` document the Trending screen reads, the same
/// shape `innertube_trending_document` returns for the local
/// backend: rows normalized like feed rows with `now_ms` as
/// the live timestamp, deduplicated by video ID, answer order
/// kept. An `{error}` payload or a non-list answer is the
/// error state, never an empty feed.
pub fn invidious_trending_document(doc: &Value, now_ms: i64) -> Result<Value, String> {
    if let Some(error) = document_error(doc) {
        return Err(error);
    }
    let Some(rows) = doc.as_array() else {
        return Err("trending feed answer is not a list".to_owned());
    };
    let mut listed = Vec::new();
    for row in rows {
        if row.get("type").and_then(Value::as_str) != Some("video")
            || row
                .get("videoId")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
        {
            continue;
        }
        let mut row = row.clone();
        normalize_feed_row(&mut row, None, "videos", now_ms);
        listed.push(row);
    }
    // One merge for the whole list: merging row by row
    // rebuilds the seen-ID set each time (quadratic).
    let mut videos = Vec::new();
    merge_page_items(&mut videos, &listed);
    Ok(serde_json::json!({ "videos": videos }))
}

/// Video rows of a raw Innertube browse answer, deduplicated,
/// with the channel filled in when the renderer omits it
/// (channel tabs), plus the continuation token if one rides
/// along.
fn innertube_feed_rows(raw: &Value, channel: Option<&FeedChannel>) -> (Vec<Value>, Option<String>) {
    let mut rows = Vec::new();
    let mut continuation = None;
    collect_search_rows(raw, &mut rows, &mut continuation);
    let mut listed = Vec::new();
    for mut row in rows {
        if row.get("type").and_then(Value::as_str) != Some("video") {
            continue;
        }
        if let Some(channel) = channel {
            if let Some(object) = row.as_object_mut() {
                for (key, value) in [("authorId", &channel.id), ("author", &channel.name)] {
                    if object
                        .get(key)
                        .and_then(Value::as_str)
                        .is_none_or(str::is_empty)
                        && !value.is_empty()
                    {
                        object.insert(key.to_owned(), Value::String(value.clone()));
                    }
                }
            }
        }
        listed.push(row);
    }
    // One merge for the whole answer, not one per row (each
    // merge rebuilds the seen-ID set: quadratic).
    let mut videos = Vec::new();
    merge_page_items(&mut videos, &listed);
    (videos, continuation)
}

/// A channel alert (`alerts[].alertRenderer.text`), the
/// deleted/terminated channel answer youtubei.js throws as a
/// `ChannelError`.
fn innertube_alert(raw: &Value) -> Option<String> {
    raw.get("alerts")?.as_array()?.iter().find_map(|alert| {
        let text = innertube_text(
            alert
                .get("alertRenderer")
                .and_then(|renderer| renderer.get("text")),
        );
        (!text.is_empty()).then_some(text)
    })
}

/// A lockup video (`lockupViewModel`, the current browse
/// shape): ID from `contentId`/watch endpoint, title and
/// metadata lines from the lockup metadata, thumbnails from
/// the content image. Non-video lockups (playlists, channels)
/// are not feed rows here.
fn lockup_video_row(renderer: &Value) -> Option<Value> {
    let content_type = innertube_str(renderer, "contentType").unwrap_or_default();
    if !content_type.is_empty() && !content_type.contains("VIDEO") {
        return None;
    }
    let id = innertube_str(renderer, "contentId").or_else(|| {
        renderer
            .get("rendererContext")
            .and_then(|context| context.get("commandContext"))
            .and_then(|context| context.get("onTap"))
            .and_then(|tap| tap.get("innertubeCommand"))
            .and_then(|command| command.get("watchEndpoint"))
            .and_then(|endpoint| innertube_str(endpoint, "videoId"))
    })?;
    let metadata = renderer
        .get("metadata")
        .and_then(|metadata| metadata.get("lockupMetadataViewModel"));
    let title = metadata
        .and_then(|metadata| metadata.get("title"))
        .and_then(|title| innertube_str(title, "content"))
        .unwrap_or_default();
    // Metadata rows are text parts: channel name first, then
    // views/age lines, in whatever order the layout chose.
    let mut parts = Vec::new();
    if let Some(rows) = metadata
        .and_then(|metadata| metadata.get("metadata"))
        .and_then(|metadata| metadata.get("contentMetadataViewModel"))
        .and_then(|model| model.get("metadataRows"))
        .and_then(Value::as_array)
    {
        for row in rows {
            if let Some(row_parts) = row.get("metadataParts").and_then(Value::as_array) {
                for part in row_parts {
                    if let Some(text) = part
                        .get("text")
                        .and_then(|text| innertube_str(text, "content"))
                    {
                        parts.push(text);
                    }
                }
            }
        }
    }
    let author = parts.first().cloned().unwrap_or_default();
    let published_text = parts
        .iter()
        .find(|part| part.contains("ago") || part.contains("Streamed"))
        .cloned()
        .unwrap_or_default();
    let view_count = parts
        .iter()
        .find(|part| part.to_ascii_lowercase().contains("view"))
        .and_then(|part| innertube_count(part));
    let thumbnails = renderer
        .get("contentImage")
        .and_then(|image| image.get("thumbnailViewModel"))
        .and_then(|model| model.get("image"))
        .and_then(|image| image.get("sources"))
        .and_then(Value::as_array)
        .map(|sources| {
            sources
                .iter()
                .filter(|source| {
                    source
                        .get("url")
                        .and_then(Value::as_str)
                        .is_some_and(image_url_ok)
                })
                .take(MAX_THUMBNAILS)
                .cloned()
                .collect::<Vec<Value>>()
        })
        .unwrap_or_default();
    let badge = renderer
        .get("contentImage")
        .and_then(|image| image.get("thumbnailViewModel"))
        .and_then(|model| model.get("overlays"))
        .map(Value::to_string)
        .unwrap_or_default();
    Some(serde_json::json!({
        "type": "video",
        "videoId": id,
        "title": title,
        "author": author,
        "lengthSeconds": innertube_duration(&badge_duration(&badge)),
        "viewCount": view_count,
        "publishedText": published_text,
        "liveNow": badge.contains("LIVE"),
        "videoThumbnails": thumbnails,
    }))
}

/// The duration badge text inside a serialized overlays blob
/// (`"3:33"`), or empty. The badge shape varies by layout; the
/// text itself is the stable part.
fn badge_duration(overlays: &str) -> String {
    overlays
        .split('"')
        .find(|text| {
            let parts: Vec<&str> = text.split(':').collect();
            (2..=3).contains(&parts.len())
                && parts
                    .iter()
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        })
        .unwrap_or_default()
        .to_owned()
}

/// A playlist video (`playlistVideoRenderer`, uploads and
/// chart playlists): byline carries author and channel ID.
fn playlist_video_row(renderer: &Value) -> Option<Value> {
    let byline = renderer.get("shortBylineText");
    let author_id = byline
        .and_then(|byline| byline.get("runs"))
        .and_then(Value::as_array)
        .and_then(|runs| runs.first())
        .and_then(|run| run.get("navigationEndpoint"))
        .and_then(|endpoint| endpoint.get("browseEndpoint"))
        .and_then(|browse| innertube_str(browse, "browseId"));
    Some(serde_json::json!({
        "type": "video",
        "videoId": innertube_str(renderer, "videoId")?,
        "title": innertube_text(renderer.get("title")),
        "author": innertube_text(byline),
        "authorId": author_id,
        "lengthSeconds": innertube_duration(&innertube_text(renderer.get("lengthText"))),
        "videoThumbnails": innertube_thumbnails(renderer.get("thumbnail")),
    }))
}

/// A YouTube Music list item (`musicResponsiveListItem-
/// Renderer`, chart playlists): title/author in the flex
/// columns, duration in the fixed column.
fn music_list_item_row(renderer: &Value) -> Option<Value> {
    let id = renderer
        .get("playlistItemData")
        .and_then(|data| innertube_str(data, "videoId"))
        .or_else(|| {
            renderer
                .get("navigationEndpoint")
                .and_then(|endpoint| endpoint.get("watchEndpoint"))
                .and_then(|endpoint| innertube_str(endpoint, "videoId"))
        })?;
    let column_text = |columns: Option<&Value>, index: usize| -> String {
        columns
            .and_then(Value::as_array)
            .and_then(|columns| columns.get(index))
            .and_then(|column| column.get("musicResponsiveListItemFlexColumnRenderer"))
            .map(|column| innertube_text(column.get("text")))
            .unwrap_or_default()
    };
    let duration = renderer
        .get("fixedColumns")
        .and_then(Value::as_array)
        .and_then(|columns| columns.first())
        .and_then(|column| column.get("musicResponsiveListItemFixedColumnRenderer"))
        .map(|column| innertube_text(column.get("text")))
        .unwrap_or_default();
    Some(serde_json::json!({
        "type": "video",
        "videoId": id,
        "title": column_text(renderer.get("flexColumns"), 0),
        "author": column_text(renderer.get("flexColumns"), 1),
        "lengthSeconds": innertube_duration(&duration),
        "videoThumbnails": innertube_thumbnails(
            renderer
                .get("thumbnail")
                .and_then(|thumbnail| thumbnail.get("musicThumbnailRenderer"))
                .and_then(|renderer| renderer.get("thumbnail")),
        ),
    }))
}

/// Normalizes one Invidious feed row in place, the
/// `normalizeOneInvidiousVideoAttributes` +
/// `setPublishedTimestamp` pair: empty `authorId` takes the
/// channel fallback, `isPremiere` marks a live row with a
/// premiere time, and `published` becomes milliseconds (live
/// rows stamp `now_ms` when the caller has a clock, upcoming
/// rows their premiere time). Shorts rows lose their dates
/// and upcoming flag, the Invidious shorts workaround.
fn normalize_feed_row(row: &mut Value, channel_id: Option<&str>, feed: &str, now_ms: i64) {
    let Some(object) = row.as_object_mut() else {
        return;
    };
    if feed == "shorts" {
        object.insert("isUpcoming".into(), Value::Bool(false));
        object.insert("isShort".into(), Value::Bool(true));
        object.remove("published");
        object.remove("premiereTimestamp");
    }
    let author_id_known = object
        .get("authorId")
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty());
    if !author_id_known {
        // `normalizeOneInvidiousVideoAttributes`: an empty author
        // ID takes the fallback, or null when there is none. A
        // missing/null/non-string ID is the same hole, so it
        // takes the known channel too instead of staying blank.
        let author_id = channel_id
            .filter(|id| !id.is_empty())
            .map(|id| Value::String(id.to_owned()))
            .unwrap_or(Value::Null);
        object.insert("authorId".into(), author_id);
    }
    let flag = |object: &Map<String, Value>, key: &str| {
        object.get(key).and_then(Value::as_bool).unwrap_or(false)
    };
    let seconds = |object: &Map<String, Value>, key: &str| {
        object.get(key).and_then(Value::as_f64).filter(|n| *n > 0.0)
    };
    let premiere = seconds(object, "premiereTimestamp");
    let live = flag(object, "liveNow");
    object.insert("isPremiere".into(), Value::Bool(live && premiere.is_some()));
    if feed != "shorts" {
        // Epoch seconds stay below 1e10 until 2286 while
        // milliseconds passed it in 1970, so magnitude tells
        // the two apart (the model's `epoch_ms` rule); an
        // instance already sending milliseconds must not be
        // scaled into the far future.
        let epoch_ms = |time: f64| {
            let ms = if time < 10_000_000_000.0 {
                time * 1000.0
            } else {
                time
            };
            ms.is_finite().then_some(ms)
        };
        let published_ms = if live && now_ms > 0 {
            Some(now_ms as f64)
        } else if flag(object, "isUpcoming") {
            premiere.and_then(epoch_ms)
        } else {
            seconds(object, "published").and_then(epoch_ms)
        };
        if let Some(published_ms) = published_ms {
            object.insert("published".into(), serde_json::json!(published_ms));
        }
    }
}

/// The Popular feed document (`getInvidiousPopularFeed`):
/// `{results, videos}` where `results` keeps the video,
/// short, channel, and playlist rows in answer order,
/// deduplicated, and `videos` is the video/short subset the
/// screen lists. Video rows are normalized with `now_ms` as
/// the live timestamp. An `{error}` payload or a non-array
/// answer is the error state, never an empty feed.
pub fn popular_feed_document(doc: &Value, now_ms: i64) -> Result<Value, String> {
    if let Some(error) = document_error(doc) {
        return Err(error);
    }
    let Some(rows) = doc.as_array() else {
        return Err("popular feed answer is not a list".to_owned());
    };
    let mut listed = Vec::new();
    for row in rows {
        let kind = row.get("type").and_then(Value::as_str).unwrap_or_default();
        if !matches!(kind, "video" | "shortVideo" | "channel" | "playlist") {
            continue;
        }
        // An id-less video row is a blank card that dedupe can
        // never collapse; drop it.
        if matches!(kind, "video" | "shortVideo")
            && row
                .get("videoId")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
        {
            continue;
        }
        let mut row = row.clone();
        if matches!(kind, "video" | "shortVideo") {
            normalize_feed_row(&mut row, None, "videos", now_ms);
        }
        listed.push(row);
    }
    let mut results = Vec::new();
    merge_page_items(&mut results, &listed);
    let videos: Vec<Value> = results
        .iter()
        .filter(|row| {
            matches!(
                row.get("type").and_then(Value::as_str),
                Some("video" | "shortVideo")
            )
        })
        .cloned()
        .collect();
    Ok(serde_json::json!({ "results": results, "videos": videos }))
}

/// The merged Home/Subscriptions feed from per-channel answers:
/// `{videos, errors, channelCount, failedCount}`. Each answer
/// is `(channel, result)` where the document is an Invidious
/// channel-tab answer (`{videos: [...]}` / `{comments: [...]}`
/// for posts), a bare row list (RSS rows), or a raw Innertube
/// browse answer; all three fold to the same rows. A failed
/// channel (transport error, `{error}` payload, channel alert)
/// lands in `errors` as `{channelId, error}` and never takes
/// the other channels down, like `SubscriptionChannelErrors`;
/// the caller shows the error state when `videos` is empty and
/// `errors` is not, and retries failed channels on the other
/// backend when `route_backend_plan` allows a second one.
/// Videos deduplicate by ID (collaborations keep the first
/// channel's row) and sort newest first by `published`
/// milliseconds, undated rows last in answer order. Posts keep
/// answer order under `videos` too, deduplicated by post ID.
pub fn subscription_feed_document(
    answers: Vec<(FeedChannel, Result<Value, String>)>,
    feed: &str,
    now_ms: i64,
) -> Value {
    let channel_count = answers.len();
    let mut listed: Vec<Value> = Vec::new();
    let mut errors = Vec::new();
    for (channel, answer) in answers {
        let rows = answer.and_then(|doc| channel_feed_rows(&doc, &channel, feed, now_ms));
        match rows {
            Ok(rows) => listed.extend(rows),
            Err(error) => errors.push(serde_json::json!({
                "channelId": channel.id,
                "error": error,
            })),
        }
    }
    // One merge for every channel's rows: merging per channel
    // rebuilds the seen-ID set from the whole feed each time,
    // quadratic in channels x videos on a large subscription
    // list. Answer order (and so dedupe's first-wins) is kept.
    let mut videos: Vec<Value> = Vec::new();
    merge_page_items(&mut videos, &listed);
    if feed != "posts" {
        // Stable: equal/undated rows keep answer order.
        videos.sort_by(|a, b| {
            let published = |row: &Value| {
                row.get("published")
                    .and_then(Value::as_f64)
                    .filter(|time| *time > 0.0)
            };
            match (published(a), published(b)) {
                (Some(a), Some(b)) => b.total_cmp(&a),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
        });
    }
    serde_json::json!({
        "videos": videos,
        "failedCount": errors.len(),
        "channelCount": channel_count,
        "errors": errors,
    })
}

/// One channel's rows from whichever backend answered.
fn channel_feed_rows(
    doc: &Value,
    channel: &FeedChannel,
    feed: &str,
    now_ms: i64,
) -> Result<Vec<Value>, String> {
    if let Some(error) = document_error(doc).or_else(|| innertube_error(doc)) {
        return Err(error);
    }
    // Invidious tab answers and bare row lists carry their rows
    // under a known key; a raw Innertube browse answer does not.
    let listed = doc.as_array().map(|rows| rows.as_slice()).or_else(|| {
        ["videos", "comments", "posts", "results"]
            .iter()
            .find_map(|key| doc.get(key).and_then(Value::as_array).map(|r| r.as_slice()))
    });
    if let Some(rows) = listed {
        return Ok(rows
            .iter()
            .filter(|row| {
                // A non-object row, or a video row without an
                // ID, renders as a blank card and counts as a
                // successful answer, suppressing the backend
                // retry; drop it like the Innertube parser,
                // which never emits an id-less row.
                row.is_object()
                    && (feed == "posts"
                        || (matches!(
                            row.get("type").and_then(Value::as_str),
                            Some("video" | "shortVideo") | None
                        ) && row
                            .get("videoId")
                            .and_then(Value::as_str)
                            .is_some_and(|id| !id.is_empty())))
            })
            .map(|row| {
                let mut row = row.clone();
                if feed != "posts" {
                    normalize_feed_row(&mut row, Some(&channel.id), feed, now_ms);
                    if let Some(object) = row.as_object_mut() {
                        if object
                            .get("author")
                            .and_then(Value::as_str)
                            .is_none_or(str::is_empty)
                            && !channel.name.is_empty()
                        {
                            object.insert("author".into(), Value::String(channel.name.clone()));
                        }
                    }
                }
                row
            })
            .collect());
    }
    let (mut rows, _) = innertube_feed_rows(doc, Some(channel));
    if rows.is_empty() {
        if let Some(alert) = innertube_alert(doc) {
            return Err(alert);
        }
    }
    if feed == "shorts" {
        for row in &mut rows {
            normalize_feed_row(row, Some(&channel.id), feed, now_ms);
        }
    }
    Ok(rows)
}

/// The outcome of one feed attempt, for the caller's backend
/// fallback: a document whose channels all failed (or which
/// has no channels at all) is an `Err` naming the first
/// failure, so `requestWithFallback` retries the next backend
/// instead of showing an empty feed; a document with any rows,
/// or with channels that answered empty, stands. This is the
/// check `subscription_feed_document`'s caller applies before
/// accepting a Home/Subscriptions answer from one backend.
pub fn feed_document_outcome(doc: Value) -> Result<Value, String> {
    let videos = doc
        .get("videos")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let failed = doc.get("failedCount").and_then(Value::as_u64).unwrap_or(0);
    let channels = doc.get("channelCount").and_then(Value::as_u64).unwrap_or(0);
    if videos == 0 && channels > 0 && failed >= channels {
        let first = doc
            .get("errors")
            .and_then(Value::as_array)
            .and_then(|errors| errors.first())
            .and_then(|error| error.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("every channel failed");
        return Err(format!("feed failed on every channel: {first}"));
    }
    Ok(doc)
}

/// The next backend to retry on after `attempted` failed, or
/// `None` to stop: `plan` order is [`route_backend_plan`]'s
/// (preferred first, the other second only when fallback is
/// allowed), each backend is tried at most once, a cancelled
/// refresh never falls back, and `can_fall_back` is false for
/// failures the other backend would repeat — exactly
/// `requestWithFallback` in `helpers/api/fallback.js`. An
/// `attempted` backend outside the plan also stops, so a stale
/// attempt cannot restart the order from the top.
pub fn backend_retry(
    plan: &[Backend],
    attempted: Backend,
    cancelled: bool,
    can_fall_back: bool,
) -> Option<Backend> {
    if cancelled || !can_fall_back {
        return None;
    }
    let position = plan.iter().position(|backend| *backend == attempted)?;
    plan[position + 1..]
        .iter()
        .copied()
        .find(|backend| *backend != attempted)
}

/// One Home/Subscriptions retry: the backend to try next and
/// only the channels that failed on the attempted one, in
/// error order, deduplicated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedRetry {
    pub backend: Backend,
    pub channel_ids: Vec<String>,
}

/// Whether a Home/Subscriptions (or RSS) feed document should
/// retry, and where: any failed channel retries on the next
/// backend in `plan` — even when other channels answered, so
/// their rows stand while the failures get a second source —
/// and the refresh stops when no channel failed, the plan is
/// exhausted, or the caller cancelled. This is the decision
/// the shell applies after `subscription_feed_document`
/// instead of accepting an all-failed document as an empty
/// feed; merge the retry's answer with
/// [`merge_feed_documents`].
pub fn feed_retry_plan(
    plan: &[Backend],
    attempted: Backend,
    doc: &Value,
    cancelled: bool,
) -> Option<FeedRetry> {
    let backend = backend_retry(plan, attempted, cancelled, true)?;
    let mut channel_ids: Vec<String> = Vec::new();
    for error in doc
        .get("errors")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        if let Some(id) = error
            .get("channelId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        {
            if !channel_ids.iter().any(|seen| seen == id) {
                channel_ids.push(id.to_owned());
            }
        }
    }
    (!channel_ids.is_empty()).then_some(FeedRetry {
        backend,
        channel_ids,
    })
}

/// Recommendation/RSS rows deduplicated by video ID
/// (`mergeRecommendationCandidates`): the first row's non-null
/// fields win, later rows fill the fields it left null or
/// absent (an RSS row's `isRSS`, a richer backend's title),
/// and `recommendationSources` union across rows,
/// deduplicated by `type:id`. Rows without a video ID drop
/// out; first-appearance order is kept.
pub fn merge_recommendation_candidates(rows: &[Value]) -> Vec<Value> {
    let mut merged: Vec<Value> = Vec::new();
    // Index by video ID: candidates run to hundreds of rows
    // and a linear scan per row is quadratic.
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for row in rows {
        let Some(id) = row
            .get("videoId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let Some(&slot) = index.get(id) else {
            let mut row = row.clone();
            if let Some(object) = row.as_object_mut() {
                let sources = dedupe_recommendation_sources(object.get("recommendationSources"));
                object.insert("recommendationSources".into(), Value::Array(sources));
            }
            index.insert(id.to_owned(), merged.len());
            merged.push(row);
            continue;
        };
        let existing = &mut merged[slot];
        let (Some(target), Some(source)) = (existing.as_object_mut(), row.as_object()) else {
            continue;
        };
        for (key, value) in source {
            if key != "recommendationSources"
                && target.get(key).is_none_or(Value::is_null)
                && !value.is_null()
            {
                target.insert(key.clone(), value.clone());
            }
        }
        let mut sources = dedupe_recommendation_sources(target.get("recommendationSources"));
        sources.extend(dedupe_recommendation_sources(
            source.get("recommendationSources"),
        ));
        let sources = dedupe_recommendation_sources(Some(&Value::Array(sources)));
        target.insert("recommendationSources".into(), Value::Array(sources));
    }
    merged
}

fn dedupe_recommendation_sources(value: Option<&Value>) -> Vec<Value> {
    let mut sources: Vec<Value> = Vec::new();
    for source in value
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        let key = (
            source
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            source.get("id").and_then(Value::as_str).unwrap_or_default(),
        );
        let seen = sources.iter().any(|seen: &Value| {
            (
                seen.get("type").and_then(Value::as_str).unwrap_or_default(),
                seen.get("id").and_then(Value::as_str).unwrap_or_default(),
            ) == key
        });
        if !seen {
            sources.push(source.clone());
        }
    }
    sources
}

/// What a finished Home recommendation refresh means for the
/// banner and the candidate cache (`useHomeRecommendations`):
/// any failed source shows the error, and the feed is cached
/// only when nothing failed or ranked rows survive — an
/// all-failed refresh retries on the next visit instead of
/// caching the empty result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecommendationRefresh {
    pub has_error: bool,
    pub cacheable: bool,
}

pub fn recommendation_refresh_outcome(
    failed_sources: usize,
    ranked_len: usize,
) -> RecommendationRefresh {
    let has_error = failed_sources > 0;
    RecommendationRefresh {
        has_error,
        cacheable: !has_error || ranked_len > 0,
    }
}

/// Two feed documents from two backends merged into one: the
/// fallback attempt's rows join the primary's, deduplicated by
/// video ID (primary row wins), newest first like
/// `subscription_feed_document`. The caller retries only the
/// failed channels on the second backend and merges that
/// answer here, so the banner follows the retry: a channel
/// the fallback answered (no error for it) drops its primary
/// error, a channel that failed again keeps one entry with
/// the latest error, and `failedCount` counts the merged
/// banner, not both attempts.
pub fn merge_feed_documents(primary: &Value, fallback: &Value) -> Value {
    let rows = |doc: &Value| {
        doc.get("videos")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut videos = Vec::new();
    merge_page_items(&mut videos, &rows(primary));
    merge_page_items(&mut videos, &rows(fallback));
    videos.sort_by(|a, b| {
        let published = |row: &Value| {
            row.get("published")
                .and_then(Value::as_f64)
                .filter(|time| *time > 0.0)
        };
        match (published(a), published(b)) {
            (Some(a), Some(b)) => b.total_cmp(&a),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
    });
    // The fallback retried the primary's failed channels, so
    // its error list is the banner for those channels: keep
    // one entry per channel, latest error wins, and drop the
    // primary error of every channel the fallback answered.
    let fallback_errors = fallback
        .get("errors")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut errors: Vec<Value> = Vec::new();
    for error in fallback_errors {
        let id = error.get("channelId").and_then(Value::as_str);
        // Unnamed errors dedupe by whole value, like the
        // primary side below, instead of stacking repeats.
        if id.is_none() && errors.contains(error) {
            continue;
        }
        match errors
            .iter_mut()
            .find(|seen| seen.get("channelId").and_then(Value::as_str) == id && id.is_some())
        {
            Some(seen) => *seen = error.clone(),
            None => errors.push(error.clone()),
        }
    }
    // A primary error with no channel ID names no channel
    // the retry could have cleared; keep it.
    for error in primary
        .get("errors")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        if error.get("channelId").and_then(Value::as_str).is_none() && !errors.contains(error) {
            errors.push(error.clone());
        }
    }
    let count = |doc: &Value, key: &str| doc.get(key).and_then(Value::as_u64).unwrap_or(0);
    serde_json::json!({
        "videos": videos,
        "failedCount": errors.len(),
        "channelCount": count(primary, "channelCount").max(count(fallback, "channelCount")),
        "errors": errors,
    })
}

// ---- external platforms and Twitch ----
//
// The model layer for `src/platforms/` (Bilibili, Dailymotion,
// media.ccc, Odysee, PeerTube, Rumble, SoundCloud, Twitch):
// the shapes of `types.js`, the route queries of
// `routes.js` and the External*/TwitchPage views, and parsers
// for the documents platform modules answer with, validated
// the way `normalize.js` validates them (trimmed text, finite
// non-negative counts, credential-free https addresses). The
// platform scrapers themselves stay with the shell/bridge,
// which hands their answers here as JSON; screens read these
// models, and `ExternalItem::to_video_value` flattens an item
// to the row shape list screens already consume. Twitch is
// one platform among them (`platform: "twitch"`); its account
// flows (rewards, follow, chat send) are planned and parsed
// below, while the shell owns the token, the socket, and every
// actual send.

/// What `routes.js` knows about one platform without its
/// scraper module (core `find_platform_by_host`).
pub use opentubex_core::find_platform_by_host::PlatformMetadata;

/// Every platform, in the usual order (`PLATFORM_METADATA`).
pub fn external_platforms() -> &'static [PlatformMetadata] {
    &opentubex_core::find_platform_by_host::PLATFORM_METADATA
}

/// The metadata of the platform with this ID, or `None` for an
/// unknown one (`findPlatformMetadata`).
pub fn external_platform(id: &str) -> Option<&'static PlatformMetadata> {
    opentubex_core::find_platform_by_host::find_platform_metadata(id)
}

/// The platform a web address belongs to, by host
/// (`findPlatformByHost` over the address's hostname): Twitch,
/// SoundCloud, and the other domained platforms classify;
/// PeerTube has no fixed domain, so its addresses return
/// `None` here and need the channel-path check the shell owns.
pub fn external_platform_for_url(url: &str) -> Option<&'static PlatformMetadata> {
    let rest = url.trim().split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, _) = split_authority(authority)?;
    opentubex_core::find_platform_by_host::find_platform_by_host(&host.to_ascii_lowercase())
}

fn external_text(doc: &Value, key: &str) -> String {
    opentubex_core::platform_normalize::text(doc.get(key).and_then(Value::as_str))
}

fn external_count(doc: &Value, key: &str) -> Option<f64> {
    opentubex_core::platform_normalize::count(doc.get(key).and_then(Value::as_f64))
}

fn external_https(doc: &Value, key: &str) -> String {
    opentubex_core::platform_normalize::https_url(doc.get(key).and_then(Value::as_str))
}

fn external_flag(doc: &Value, key: &str) -> bool {
    doc.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// A known platform ID plus a non-empty ID, the pair every
/// platform shape carries; `None` rejects the row whole, like
/// the platform modules dropping answers they cannot name.
fn external_identity(doc: &Value) -> Option<(String, String)> {
    let platform = external_text(doc, "platform");
    let id = external_text(doc, "id");
    (external_platform(&platform).is_some() && !id.is_empty()).then_some((platform, id))
}

/// One platform channel (`PlatformChannel` in `types.js`).
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalChannel {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: String,
    pub banner: String,
    pub description: String,
    pub follower_count: Option<f64>,
}

impl ExternalChannel {
    /// Parses one channel document; `None` for an unknown
    /// platform, an empty ID, or a page address that is not a
    /// credential-free https URL.
    pub fn from_value(doc: &Value) -> Option<Self> {
        let (platform, id) = external_identity(doc)?;
        let url = external_https(doc, "url");
        if url.is_empty() {
            return None;
        }
        Some(Self {
            platform,
            id,
            name: external_text(doc, "name"),
            url,
            avatar: external_https(doc, "avatar"),
            banner: external_https(doc, "banner"),
            description: external_text(doc, "description"),
            follower_count: external_count(doc, "followerCount"),
        })
    }

    /// The followed-channel key (`getPlatformChannelKey`).
    pub fn key(&self) -> String {
        opentubex_core::find_platform_by_host::platform_channel_key(&self.platform, &self.id)
    }

    /// The in-app route of this channel's page.
    pub fn route_path(&self) -> String {
        ExternalTarget::Channel {
            platform: self.platform.clone(),
            id: self.id.clone(),
            tab: None,
        }
        .to_path()
    }
}

/// One platform item (`PlatformItem`): a video, track, clip,
/// or live stream. `published_ms` is milliseconds since 1970,
/// `duration_seconds` seconds; both `None` when the answer
/// does not carry them.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalItem {
    pub platform: String,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub author_avatar: String,
    pub thumbnail: String,
    pub published_ms: Option<i64>,
    pub duration_seconds: Option<f64>,
    pub view_count: Option<f64>,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub is_audio: bool,
    pub is_new: bool,
    pub category: String,
    pub category_id: String,
}

impl ExternalItem {
    /// Parses one item document. `published` accepts the
    /// milliseconds number `types.js` specifies, epoch
    /// seconds from a carrier that stored them raw, or an ISO
    /// date string; anything else is undated, not an error.
    pub fn from_value(doc: &Value) -> Option<Self> {
        let (platform, id) = external_identity(doc)?;
        let url = external_https(doc, "url");
        if url.is_empty() {
            return None;
        }
        let published_ms = match doc.get("published") {
            Some(Value::Number(number)) => number.as_f64().filter(|n| *n > 0.0).map(|n| {
                if n < 10_000_000_000.0 {
                    (n * 1000.0) as i64
                } else {
                    n as i64
                }
            }),
            Some(Value::String(text)) => {
                opentubex_core::platform_normalize::date_timestamp(Some(text))
            }
            _ => None,
        };
        // As in the screens model: `liveNow` is the video
        // row's spelling, and a Twitch channel-page or
        // embed-channel address is the live stream itself
        // even when the document carries no flag.
        let is_live = external_flag(doc, "isLive")
            || external_flag(doc, "liveNow")
            || (platform == "twitch"
                && crate::screens::external::twitch_live_login(&url).is_some());
        Some(Self {
            platform,
            id,
            url,
            title: external_text(doc, "title"),
            author: external_text(doc, "author"),
            channel_id: external_text(doc, "channelId"),
            author_avatar: external_https(doc, "authorAvatar"),
            thumbnail: external_https(doc, "thumbnail"),
            published_ms,
            duration_seconds: external_count(doc, "duration"),
            view_count: external_count(doc, "viewCount"),
            is_live,
            is_upcoming: external_flag(doc, "isUpcoming"),
            is_audio: external_flag(doc, "isAudio"),
            is_new: external_flag(doc, "isNew"),
            category: external_text(doc, "category"),
            category_id: external_text(doc, "categoryId"),
        })
    }

    /// The seen-mark key (`getPlatformItemKey`).
    pub fn key(&self) -> String {
        opentubex_core::find_platform_by_host::platform_item_key(
            &self.platform,
            &self.channel_id,
            &self.id,
        )
    }

    /// The in-app route that plays this item.
    pub fn route_path(&self) -> String {
        ExternalTarget::Media {
            url: self.url.clone(),
            timestamp_ms: None,
        }
        .to_path()
    }

    /// This item as the video row list screens consume
    /// (`VideoItem::from_value` fields), keeping `platform`
    /// and `externalUrl` so the screen routes playback to the
    /// external player instead of the YouTube watch page.
    pub fn to_video_value(&self) -> Value {
        serde_json::json!({
            "type": "video",
            "platform": self.platform,
            "videoId": self.id,
            "externalUrl": self.url,
            "title": self.title,
            "author": self.author,
            "authorId": self.channel_id,
            "authorThumbnailUrl": self.author_avatar,
            "thumbnailUrl": self.thumbnail,
            "published": self.published_ms,
            "lengthSeconds": self.duration_seconds.map(|seconds| seconds as i64),
            "viewCount": self.view_count.map(|count| count as i64),
            "liveNow": self.is_live,
            "isUpcoming": self.is_upcoming,
            "isAudio": self.is_audio,
            "isNew": self.is_new,
        })
    }
}

/// One platform playlist (`PlatformPlaylist`).
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalPlaylist {
    pub platform: String,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub author_avatar: String,
    pub thumbnail: String,
    pub item_count: Option<f64>,
}

impl ExternalPlaylist {
    pub fn from_value(doc: &Value) -> Option<Self> {
        let (platform, id) = external_identity(doc)?;
        let url = external_https(doc, "url");
        if url.is_empty() {
            return None;
        }
        Some(Self {
            platform,
            id,
            url,
            title: external_text(doc, "title"),
            author: external_text(doc, "author"),
            channel_id: external_text(doc, "channelId"),
            author_avatar: external_https(doc, "authorAvatar"),
            thumbnail: external_https(doc, "thumbnail"),
            item_count: external_count(doc, "itemCount"),
        })
    }

    pub fn route_path(&self) -> String {
        ExternalTarget::Playlist {
            platform: self.platform.clone(),
            id: self.id.clone(),
        }
        .to_path()
    }
}

/// One platform category (`PlatformCategory`), a game or
/// topic live streams belong to.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalCategory {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub thumbnail: String,
    pub viewer_count: Option<f64>,
    pub follower_count: Option<f64>,
    pub description: String,
    pub tags: Vec<String>,
}

impl ExternalCategory {
    pub fn from_value(doc: &Value) -> Option<Self> {
        let (platform, id) = external_identity(doc)?;
        let url = external_https(doc, "url");
        if url.is_empty() {
            return None;
        }
        Some(Self {
            platform,
            id,
            name: external_text(doc, "name"),
            url,
            thumbnail: external_https(doc, "thumbnail"),
            viewer_count: external_count(doc, "viewerCount"),
            follower_count: external_count(doc, "followerCount"),
            description: external_text(doc, "description"),
            tags: doc
                .get("tags")
                .and_then(Value::as_array)
                .map(|tags| {
                    tags.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|tag| !tag.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    pub fn route_path(&self) -> String {
        ExternalTarget::Category {
            platform: self.platform.clone(),
            id: self.id.clone(),
            tab: None,
        }
        .to_path()
    }
}

/// One search/list result (`PlatformResult`).
#[derive(Clone, Debug, PartialEq)]
pub enum ExternalResult {
    Item(ExternalItem),
    Channel(ExternalChannel),
    Playlist(ExternalPlaylist),
    Category(ExternalCategory),
}

impl ExternalResult {
    /// Parses `{kind, item|channel|playlist|category}`; an
    /// unknown kind or an invalid member drops the result.
    pub fn from_value(doc: &Value) -> Option<Self> {
        match doc.get("kind").and_then(Value::as_str)? {
            "item" => ExternalItem::from_value(doc.get("item")?).map(Self::Item),
            "channel" => ExternalChannel::from_value(doc.get("channel")?).map(Self::Channel),
            "playlist" => ExternalPlaylist::from_value(doc.get("playlist")?).map(Self::Playlist),
            "category" => ExternalCategory::from_value(doc.get("category")?).map(Self::Category),
            _ => None,
        }
    }

    /// The deduplication key: kind plus the member's own key,
    /// so a channel and a playlist sharing an ID both stand.
    pub fn key(&self) -> String {
        match self {
            Self::Item(item) => format!("item:{}", item.key()),
            Self::Channel(channel) => format!("channel:{}", channel.key()),
            Self::Playlist(playlist) => {
                format!("playlist:{}:{}", playlist.platform, playlist.id)
            }
            Self::Category(category) => {
                format!("category:{}:{}", category.platform, category.id)
            }
        }
    }
}

/// One page of platform results (`PlatformPage`):
/// `continuation` loads the next page, `None` at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalPage {
    pub results: Vec<ExternalResult>,
    pub continuation: Option<String>,
}

impl ExternalPage {
    /// Parses `{results, continuation}`; invalid results drop
    /// out and repeats within the page keep the first, since
    /// later pages can repeat items that moved between
    /// requests (`types.js`).
    pub fn from_value(doc: &Value) -> Self {
        let mut page = Self::default();
        if let Some(results) = doc.get("results").and_then(Value::as_array) {
            for result in results.iter().filter_map(ExternalResult::from_value) {
                if !page.results.iter().any(|kept| kept.key() == result.key()) {
                    page.results.push(result);
                }
            }
        }
        page.continuation = doc
            .get("continuation")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(str::to_owned);
        page
    }

    /// Appends the next page: new results join in order,
    /// repeats of ones already shown drop, and the
    /// continuation becomes the next page's. Returns how many
    /// results were added.
    pub fn merge_next(&mut self, next: ExternalPage) -> usize {
        let mut added = 0;
        for result in next.results {
            if !self.results.iter().any(|kept| kept.key() == result.key()) {
                self.results.push(result);
                added += 1;
            }
        }
        self.continuation = next.continuation;
        added
    }
}

/// Which platform shape a card came from, so a screen can pick
/// its meta line (duration/views, item count, viewers) without
/// re-matching the result it was built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalCardKind {
    Item,
    Channel,
    Playlist,
    Category,
}

/// One external card, the display shape list screens render:
/// title, thumbnail, duration, channel, and the hash route the
/// card opens, flattened from any [`ExternalResult`] so item,
/// channel, playlist, and category rows share one component.
/// `href`/`channel_href`/`category_href` carry the `#` prefix
/// the screens' anchors use; the underlying route is the
/// member's `route_path`. An empty title stays empty (the
/// screen owns the localized "Untitled"), an empty thumbnail
/// renders no image, and `duration_seconds` is `None` for
/// kinds without one and for items the platform did not time;
/// a live item keeps its reported duration beside `is_live`,
/// leaving the screen to hide it like `ExternalItemCard` does.
/// Counts truncate to whole numbers, the way the screens'
/// `format_count`/`format_duration` inputs already do.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalCard {
    pub kind: ExternalCardKind,
    pub platform: String,
    pub id: String,
    /// Deduplication key, the result's own ([`ExternalResult::key`]).
    pub key: String,
    pub title: String,
    pub thumbnail: String,
    pub duration_seconds: Option<i64>,
    /// Author name for items/playlists, the channel's own name
    /// for a channel card, empty for a category.
    pub channel_name: String,
    pub channel_id: String,
    /// Hash route of the channel page; `None` without a
    /// channel ID, where the name renders inert.
    pub channel_href: Option<String>,
    pub category: String,
    pub category_href: Option<String>,
    /// Hash route this card opens: media, channel, playlist,
    /// or category page.
    pub href: String,
    /// The original page on the platform.
    pub url: String,
    pub view_count: Option<i64>,
    pub item_count: Option<i64>,
    pub viewer_count: Option<i64>,
    pub is_live: bool,
}

impl ExternalCard {
    pub fn from_result(result: &ExternalResult) -> Self {
        let channel_href = |platform: &str, channel_id: &str| {
            (!channel_id.is_empty()).then(|| {
                format!(
                    "#{}",
                    ExternalTarget::Channel {
                        platform: platform.to_owned(),
                        id: channel_id.to_owned(),
                        tab: None,
                    }
                    .to_path()
                )
            })
        };
        let whole = |count: Option<f64>| count.map(|count| count as i64);
        let mut card = Self {
            kind: ExternalCardKind::Item,
            platform: String::new(),
            id: String::new(),
            key: result.key(),
            title: String::new(),
            thumbnail: String::new(),
            duration_seconds: None,
            channel_name: String::new(),
            channel_id: String::new(),
            channel_href: None,
            category: String::new(),
            category_href: None,
            href: String::new(),
            url: String::new(),
            view_count: None,
            item_count: None,
            viewer_count: None,
            is_live: false,
        };
        match result {
            ExternalResult::Item(item) => {
                card.platform = item.platform.clone();
                card.id = item.id.clone();
                card.title = item.title.clone();
                card.thumbnail = item.thumbnail.clone();
                card.duration_seconds = whole(item.duration_seconds);
                card.channel_name = item.author.clone();
                card.channel_id = item.channel_id.clone();
                card.channel_href = channel_href(&item.platform, &item.channel_id);
                card.category = item.category.clone();
                card.category_href = (!item.category_id.is_empty()).then(|| {
                    format!(
                        "#{}",
                        ExternalTarget::Category {
                            platform: item.platform.clone(),
                            id: item.category_id.clone(),
                            tab: None,
                        }
                        .to_path()
                    )
                });
                card.href = format!("#{}", item.route_path());
                card.url = item.url.clone();
                card.view_count = whole(item.view_count);
                card.is_live = item.is_live;
            }
            ExternalResult::Channel(channel) => {
                card.kind = ExternalCardKind::Channel;
                card.platform = channel.platform.clone();
                card.id = channel.id.clone();
                card.title = channel.name.clone();
                card.thumbnail = channel.avatar.clone();
                card.channel_name = channel.name.clone();
                card.channel_id = channel.id.clone();
                card.href = format!("#{}", channel.route_path());
                card.channel_href = Some(card.href.clone());
                card.url = channel.url.clone();
            }
            ExternalResult::Playlist(playlist) => {
                card.kind = ExternalCardKind::Playlist;
                card.platform = playlist.platform.clone();
                card.id = playlist.id.clone();
                card.title = playlist.title.clone();
                card.thumbnail = playlist.thumbnail.clone();
                card.channel_name = playlist.author.clone();
                card.channel_id = playlist.channel_id.clone();
                card.channel_href = channel_href(&playlist.platform, &playlist.channel_id);
                card.href = format!("#{}", playlist.route_path());
                card.url = playlist.url.clone();
                card.item_count = whole(playlist.item_count);
            }
            ExternalResult::Category(category) => {
                card.kind = ExternalCardKind::Category;
                card.platform = category.platform.clone();
                card.id = category.id.clone();
                card.title = category.name.clone();
                card.thumbnail = category.thumbnail.clone();
                card.href = format!("#{}", category.route_path());
                card.url = category.url.clone();
                card.viewer_count = whole(category.viewer_count);
            }
        }
        card
    }
}

impl ExternalPage {
    /// This page as cards, in page order.
    pub fn cards(&self) -> Vec<ExternalCard> {
        self.results.iter().map(ExternalCard::from_result).collect()
    }
}

/// Cards for one fetched external document, whichever shape
/// [`external_document`] answered with: a search page's
/// `results` (parsed and deduplicated as an [`ExternalPage`]),
/// or a channel/playlist/category/Twitch page's `items` plus
/// its `categories`. Rows the platform models reject (unknown
/// platform, empty ID, non-https page address) drop out, and
/// repeats keep the first, like a page. The header document
/// (`channel`/`playlist`/`category`) is not a card.
pub fn external_cards_from_document(doc: &Value) -> Vec<ExternalCard> {
    if doc.get("results").is_some_and(Value::is_array) {
        return ExternalPage::from_value(doc).cards();
    }
    let mut cards: Vec<ExternalCard> = Vec::new();
    let mut push = |result: ExternalResult| {
        let card = ExternalCard::from_result(&result);
        if !cards.iter().any(|kept| kept.key == card.key) {
            cards.push(card);
        }
    };
    if let Some(items) = doc.get("items").and_then(Value::as_array) {
        for item in items.iter().filter_map(ExternalItem::from_value) {
            push(ExternalResult::Item(item));
        }
    }
    if let Some(categories) = doc.get("categories").and_then(Value::as_array) {
        for category in categories.iter().filter_map(ExternalCategory::from_value) {
            push(ExternalResult::Category(category));
        }
    }
    cards
}

/// Where an external route points, with the query values the
/// views read (`route.query.platform`/`id`/`tab`/`url`/
/// `timestamp`, and TwitchPage's `tab`/`query`), which
/// [`Route`] itself does not carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalTarget {
    Media {
        url: String,
        /// Start position in milliseconds (`timestamp` query, in
        /// seconds in the URL); integral so routes stay `Eq`.
        timestamp_ms: Option<u64>,
    },
    Channel {
        platform: String,
        id: String,
        tab: Option<String>,
    },
    Playlist {
        platform: String,
        id: String,
    },
    Category {
        platform: String,
        id: String,
        tab: Option<String>,
    },
    Twitch {
        tab: Option<String>,
        query: String,
    },
    /// One non-Twitch platform's anonymous home/search page
    /// (empty query is its home list), reached from the
    /// "Platform lain" menu. Watching needs no account.
    Home {
        platform: String,
        query: String,
    },
}

impl ExternalTarget {
    /// The canonical hash path for this target, percent-encoding
    /// query values so an ID or media address with `&`/`=`
    /// survives the round trip through [`parse_external_target`].
    pub fn to_path(&self) -> String {
        let encode = percent_encode;
        match self {
            Self::Media { url, timestamp_ms } => {
                let mut path = format!("/external-media?url={}", encode(url));
                if let Some(ms) = timestamp_ms {
                    path.push_str(&format!("&timestamp={}", *ms as f64 / 1000.0));
                }
                path
            }
            Self::Channel { platform, id, tab } => {
                let mut path = format!(
                    "/external-channel?platform={}&id={}",
                    encode(platform),
                    encode(id)
                );
                if let Some(tab) = tab {
                    path.push_str(&format!("&tab={}", encode(tab)));
                }
                path
            }
            Self::Playlist { platform, id } => format!(
                "/external-playlist?platform={}&id={}",
                encode(platform),
                encode(id)
            ),
            Self::Category { platform, id, tab } => {
                let mut path = format!(
                    "/external-category?platform={}&id={}",
                    encode(platform),
                    encode(id)
                );
                if let Some(tab) = tab {
                    path.push_str(&format!("&tab={}", encode(tab)));
                }
                path
            }
            Self::Twitch { tab, query } => {
                let mut parts = Vec::new();
                if let Some(tab) = tab {
                    parts.push(format!("tab={}", encode(tab)));
                }
                if !query.is_empty() {
                    parts.push(format!("query={}", encode(query)));
                }
                if parts.is_empty() {
                    "/twitch".to_owned()
                } else {
                    format!("/twitch?{}", parts.join("&"))
                }
            }
            Self::Home { platform, query } => {
                let mut path = format!("/external-home?platform={}", encode(platform));
                if !query.is_empty() {
                    path.push_str(&format!("&query={}", encode(query)));
                }
                path
            }
        }
    }
}

/// Parses an external route path with its query
/// (`#/external-channel?platform=twitch&id=name&tab=clips`)
/// into the target its view loads. `None` for other routes,
/// an unknown platform, a missing ID, or a media address that
/// is not a credential-free http(s) URL or a device file this
/// page holds (`local:<id>`, core `device_files`: the ID only,
/// never a name or path). A tab the platform
/// (or category/Twitch page) does not have falls back to
/// `None`, the view's first tab, like the views' own checks.
pub fn parse_external_target(path: &str) -> Option<ExternalTarget> {
    let path = path.strip_prefix('#').unwrap_or(path);
    let (route, query) = match path.split_once('?') {
        Some((route, query)) => (route, query),
        None => (path, ""),
    };
    let query = query.split('#').next().unwrap_or(query);
    let param = |key: &str| -> Option<String> {
        query.split('&').find_map(|pair| {
            let (name, value) = pair.split_once('=')?;
            (percent_decode(name) == key).then(|| percent_decode(&value.replace('+', " ")))
        })
    };
    let platform_id = || -> Option<(String, String)> {
        let platform = param("platform")?;
        let id = param("id")?;
        (external_platform(&platform).is_some() && !id.trim().is_empty()).then_some((platform, id))
    };
    match route.trim_end_matches('/').to_ascii_lowercase().as_str() {
        "/external-media" => {
            let url = param("url")?;
            let url = url.trim();
            let https = opentubex_core::platform_normalize::https_url(Some(url));
            let url = if opentubex_core::device_files::device_file_id(url).is_some() {
                // A device file this page holds, named by its
                // random ID only. Anything else `local:`-shaped
                // (a path, credentials, a junk ID) falls through
                // to the http(s) checks and rejects.
                url.to_owned()
            } else if !https.is_empty() {
                https
            } else if let Some(rest) = url.strip_prefix("http://") {
                // Plain http media keeps its scheme; the
                // credential check still applies.
                let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
                if authority.contains('@') || authority.is_empty() {
                    return None;
                }
                url.to_owned()
            } else {
                return None;
            };
            Some(ExternalTarget::Media {
                url,
                timestamp_ms: param("timestamp")
                    .and_then(|value| value.parse::<f64>().ok())
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                    .map(|seconds| (seconds * 1000.0).round() as u64),
            })
        }
        "/external-channel" => {
            let (platform, id) = platform_id()?;
            let tab = param("tab").filter(|tab| {
                external_platform(&platform)
                    .is_some_and(|meta| meta.channel_tabs.contains(&tab.as_str()))
            });
            Some(ExternalTarget::Channel { platform, id, tab })
        }
        "/external-playlist" => {
            let (platform, id) = platform_id()?;
            Some(ExternalTarget::Playlist { platform, id })
        }
        "/external-category" => {
            let (platform, id) = platform_id()?;
            let tab =
                param("tab").filter(|tab| matches!(tab.as_str(), "live" | "videos" | "clips"));
            Some(ExternalTarget::Category { platform, id, tab })
        }
        "/external-home" => {
            let platform = param("platform")?;
            (external_platform(&platform).is_some() && platform != "twitch").then(|| {
                ExternalTarget::Home {
                    platform,
                    query: param("query").unwrap_or_default().trim().to_owned(),
                }
            })
        }
        "/twitch" => Some(ExternalTarget::Twitch {
            tab: param("tab")
                .filter(|tab| matches!(tab.as_str(), "categories" | "channels" | "following")),
            query: param("query").unwrap_or_default().trim().to_owned(),
        }),
        _ => None,
    }
}

/// One request an external route needs: a plain GET of a public
/// platform API, or a POST spec (Twitch GraphQL, reusing the
/// Innertube request shape: URL, headers, JSON body).
#[derive(Clone, Debug, PartialEq)]
pub enum ExternalRequest {
    Get(String),
    Post(InnertubeRequest),
}

fn platform_display_name(id: &str) -> &str {
    external_platform(id).map_or(id, |meta| meta.name)
}

fn not_wired(platform: &str, what: &str) -> String {
    format!(
        "{} {what} are not wired in this build yet; the platform \
         scraper still lives with the shell.",
        platform_display_name(platform)
    )
}

/// Twitch GraphQL POST (`twitchGql` in `src/twitchGql.js`): the
/// website client reads signed-out data, the TV client the lists
/// that need no integrity token. No account token here.
fn twitch_gql_request(query: &str, variables: Value, tv_client: bool) -> ExternalRequest {
    ExternalRequest::Post(InnertubeRequest {
        url: "https://gql.twitch.tv/gql".to_owned(),
        headers: vec![
            (
                "Client-ID".to_owned(),
                if tv_client {
                    "ue6666qo983tsx6so1t0vnawi233wa"
                } else {
                    "kimne78kx3ncx6brgo4mv6wki5h1ko"
                }
                .to_owned(),
            ),
            ("Content-Type".to_owned(), "application/json".to_owned()),
        ],
        body: serde_json::json!({ "query": query, "variables": variables }),
    })
}

/// Whether a value looks like a Twitch access token
/// (`isTwitchAccessToken` in `src/twitchAccount.js`).
pub fn is_twitch_access_token(token: &str) -> bool {
    (20..=64).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// One Twitch account GraphQL request, planned without the token:
/// the shell that owns the sign-in adds it through
/// [`TwitchAccountRequest::to_external_request`], so a plan can be
/// logged or compared without carrying the secret. The TV client
/// is the one whose tokens work here (`postGql`).
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchAccountRequest {
    pub query: String,
    pub variables: Value,
}

impl TwitchAccountRequest {
    /// The POST spec to send, or an error when the token does not
    /// look like one Twitch issued; nothing is sent either way.
    pub fn to_external_request(&self, access_token: &str) -> Result<ExternalRequest, String> {
        if !is_twitch_access_token(access_token) {
            return Err("The Twitch sign-in is no longer valid".to_owned());
        }
        Ok(ExternalRequest::Post(InnertubeRequest {
            url: "https://gql.twitch.tv/gql".to_owned(),
            headers: vec![
                (
                    "Client-ID".to_owned(),
                    "ue6666qo983tsx6so1t0vnawi233wa".to_owned(),
                ),
                ("Authorization".to_owned(), format!("OAuth {access_token}")),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ],
            body: serde_json::json!({ "query": self.query, "variables": self.variables }),
        }))
    }
}

/// GraphQL answers can carry errors beside data; the first
/// message, when Twitch sent one.
fn twitch_gql_error(doc: &Value) -> Option<String> {
    let errors = doc.get("errors")?.as_array()?;
    if errors.is_empty() {
        return None;
    }
    Some(
        errors[0]
            .get("message")
            .and_then(Value::as_str)
            .filter(|message| !message.is_empty())
            .map_or_else(
                || "Twitch returned an error".to_owned(),
                |message| format!("Twitch returned an error: {message}"),
            ),
    )
}

fn twitch_numeric_id(channel_id: &str) -> Result<(), String> {
    if opentubex_core::twitch_urls::is_twitch_id(channel_id) {
        Ok(())
    } else {
        Err(format!("\"{channel_id}\" is not a Twitch channel ID."))
    }
}

/// The channel-points rewards request of
/// `fetchTwitchChannelRewards`; parse its answer with
/// [`parse_twitch_rewards_response`].
pub fn twitch_rewards_request(login: &str) -> Result<TwitchAccountRequest, String> {
    if !opentubex_core::twitch_urls::is_twitch_login(login) {
        return Err(format!("\"{login}\" is not a Twitch channel."));
    }
    Ok(TwitchAccountRequest {
        query: "query($login: String!) { user(login: $login) { id self { subscriptionBenefit { id } } channel { \
            self { communityPoints { balance } } \
            communityPointsSettings { isEnabled name image { url url2x } \
            emoteVariants { isUnlockable emote { id token } modifications { emote { id token } modifier { id } } } \
            automaticRewards { id type cost isEnabled isHiddenForSubs backgroundColor image { url url2x } defaultImage { url url2x } } \
            customRewards { id title prompt cost isEnabled isPaused isInStock isSubOnly isUserInputRequired pricingType cooldownExpiresAt backgroundColor image { url url2x } defaultImage { url url2x } } } } } }"
            .to_owned(),
        variables: serde_json::json!({ "login": login }),
    })
}

/// The rewards answer: `Ok(None)` only when the channel truly has
/// no channel points; a GraphQL error or a missing document is an
/// error, not an empty panel.
pub fn parse_twitch_rewards_response(
    doc: &Value,
) -> Result<Option<crate::screens::external::TwitchChannelRewards>, String> {
    if let Some(error) = twitch_gql_error(doc) {
        return Err(error);
    }
    if !doc.get("data").is_some_and(Value::is_object) {
        return Err("Twitch returned no data".to_owned());
    }
    Ok(crate::screens::external::twitch_channel_rewards_from_value(
        doc,
    ))
}

/// A planned reward redemption (`redeemTwitchReward`): the request
/// plus what its answer must confirm.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchRedeemRequest {
    pub request: TwitchAccountRequest,
    pub field: &'static str,
    pub custom: bool,
}

/// Plans redeeming `reward` on `channel_id`. `transaction_id` is
/// the caller's UUID without hyphens, as Twitch's website sends;
/// it keeps a retry from spending twice, so it is required, not
/// invented here.
pub fn twitch_redeem_request(
    channel_id: &str,
    reward: &crate::screens::external::TwitchReward,
    text: &str,
    emote_id: &str,
    transaction_id: &str,
) -> Result<TwitchRedeemRequest, String> {
    twitch_numeric_id(channel_id)?;
    if transaction_id.len() != 32 || !transaction_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The redemption needs a transaction ID".to_owned());
    }
    let plan = crate::screens::external::twitch_redeem_plan(
        channel_id,
        reward,
        text,
        emote_id,
        transaction_id,
    )
    .map_err(str::to_owned)?;
    let custom = reward.kind == "custom";
    let query = if custom {
        format!(
            "mutation($input: RedeemCommunityPointsCustomRewardInput!) {{ {}(input: $input) {{ error {{ code }} redemption {{ id }} }} }}",
            plan.field
        )
    } else {
        let mut input_type = plan.field.to_owned();
        input_type[..1].make_ascii_uppercase();
        let emote = if reward.kind == "RANDOM_SUB_EMOTE_UNLOCK" {
            "emote { token }"
        } else {
            ""
        };
        format!(
            "mutation($input: {input_type}Input!) {{ {}(input: $input) {{ error {{ code }} {emote} }} }}",
            plan.field
        )
    };
    Ok(TwitchRedeemRequest {
        request: TwitchAccountRequest {
            query,
            variables: serde_json::json!({ "input": plan.input }),
        },
        field: plan.field,
        custom,
    })
}

impl TwitchRedeemRequest {
    /// The redemption answer: the random emote it unlocked, if
    /// any. A refusal keeps Twitch's code (`TwitchRewardError`);
    /// anything unconfirmed is an error, never a spent-points
    /// success.
    pub fn parse_response(&self, doc: &Value) -> Result<Option<String>, String> {
        let result = doc.get("data").and_then(|data| data.get(self.field));
        let code = result
            .and_then(|result| result.get("error"))
            .and_then(|error| error.get("code"))
            .and_then(Value::as_str)
            .filter(|code| !code.is_empty());
        if let Some(code) = code {
            return Err(format!("Twitch refused the redemption: {code}"));
        }
        let confirmed = result.is_some_and(|result| {
            !self.custom
                || result
                    .get("redemption")
                    .is_some_and(|redemption| !redemption.is_null())
        });
        if twitch_gql_error(doc).is_some() || !confirmed {
            return Err("Twitch did not confirm the redemption".to_owned());
        }
        Ok(result
            .and_then(|result| result.get("emote"))
            .and_then(|emote| emote.get("token"))
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .map(str::to_owned))
    }
}

/// A planned follow or unfollow (`setTwitchFollow`); Helix can
/// only read follows, so this is the apps' GraphQL mutation.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchFollowRequest {
    pub request: TwitchAccountRequest,
    pub follow: bool,
}

pub fn twitch_follow_request(
    channel_id: &str,
    follow: bool,
) -> Result<TwitchFollowRequest, String> {
    twitch_numeric_id(channel_id)?;
    Ok(TwitchFollowRequest {
        request: TwitchAccountRequest {
            query: if follow {
                "mutation($id: ID!) { followUser(input: { targetID: $id, disableNotifications: false }) { error { code } follow { followedAt } } }"
            } else {
                "mutation($id: ID!) { unfollowUser(input: { targetID: $id }) { follow { followedAt } } }"
            }
            .to_owned(),
            variables: serde_json::json!({ "id": channel_id }),
        },
        follow,
    })
}

impl TwitchFollowRequest {
    /// The follow answer. Without an error, a follow Twitch did
    /// not make has no `follow` either, so that is unconfirmed,
    /// not success; an unfollow only needs its result.
    pub fn parse_response(&self, doc: &Value) -> Result<(), String> {
        let result = doc.get("data").and_then(|data| {
            data.get(if self.follow {
                "followUser"
            } else {
                "unfollowUser"
            })
        });
        let code = result
            .and_then(|result| result.get("error"))
            .and_then(|error| error.get("code"))
            .and_then(Value::as_str)
            .filter(|code| !code.is_empty());
        let confirmed = result.is_some_and(|result| {
            !result.is_null()
                && (!self.follow || result.get("follow").is_some_and(|follow| !follow.is_null()))
        });
        if twitch_gql_error(doc).is_some() || !confirmed {
            return Err(match code {
                Some(code) => format!("Twitch refused it: {code}"),
                None => "Twitch did not confirm it".to_owned(),
            });
        }
        Ok(())
    }
}

/// One chat message ready for the IRC socket (`sendMessage` in
/// `TwitchChat.vue`): the exact line to send, and the text and
/// action flag Twitch will show once it confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChatSendPlan {
    pub line: String,
    pub text: String,
    pub action: bool,
}

/// Plans sending `text` to `login`'s chat, optionally as a reply.
/// Line breaks flatten and the text caps at 500 characters
/// (`toChatMessage`); `/me` becomes a CTCP action; a reply gains
/// its mention unless it already starts with one or would push
/// past the cap. `/color` is a command the app runs itself, not
/// a message, so it is refused here instead of sent.
pub fn twitch_chat_send_plan(
    login: &str,
    text: &str,
    reply: Option<&opentubex_core::external_media_twitch_chat::ChatReply>,
) -> Result<TwitchChatSendPlan, String> {
    if !opentubex_core::twitch_urls::is_twitch_login(login) {
        return Err(format!("\"{login}\" is not a Twitch channel."));
    }
    let typed = crate::screens::external::twitch_chat_draft(text)
        .ok_or_else(|| "The message is empty".to_owned())?;
    let lower = typed.to_ascii_lowercase();
    if lower == "/color" || lower.starts_with("/color ") {
        return Err("Changing the chat color is not a chat message".to_owned());
    }
    let (body, action) = opentubex_core::external_media_twitch_chat::parse_action(&typed);
    let mut message = body;
    let mut tag = String::new();
    if let Some(reply) = reply {
        let id_ok = (1..=64).contains(&reply.id.len())
            && reply
                .id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
        if !id_ok || !opentubex_core::twitch_urls::is_twitch_login(&reply.login) {
            return Err("The message being answered is not known".to_owned());
        }
        tag = format!("@reply-parent-msg-id={} ", reply.id);
        let mentioned = opentubex_core::external_media_twitch_chat::reply_mention_length(
            &message,
            &reply.login,
            &reply.name,
        ) > 0;
        if !mentioned {
            let handle = if reply.name.to_lowercase() == reply.login {
                &reply.name
            } else {
                &reply.login
            };
            let with_mention = format!("@{handle} {message}");
            if with_mention.chars().count() <= 500 {
                message = with_mention;
            }
        }
    }
    let wire = if action {
        format!("\u{1}ACTION {message}\u{1}")
    } else {
        message.clone()
    };
    Ok(TwitchChatSendPlan {
        line: format!("{tag}PRIVMSG #{login} :{wire}\r\n"),
        text: message,
        action,
    })
}

/// What one IRC line says about a message on its way
/// (`handleChatCommand`): Twitch confirms with a `USERSTATE`
/// carrying the message ID, refuses with a `NOTICE` whose
/// `msg-id` names the reason, and ends a dead sign-in on the
/// `*` channel. Anything else settles nothing yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwitchChatSendOutcome {
    Confirmed(String),
    Refused(String),
    AuthFailed,
    Pending,
}

pub fn parse_twitch_chat_send_outcome(line: &str) -> TwitchChatSendOutcome {
    use opentubex_core::external_media_twitch_chat::{parse_irc_command, tag_value};
    let Some(command) = parse_irc_command(line) else {
        return TwitchChatSendOutcome::Pending;
    };
    if command.command == "USERSTATE" {
        return match tag_value(&command.tags, "id").filter(|id| !id.is_empty()) {
            Some(id) => TwitchChatSendOutcome::Confirmed(id.to_owned()),
            None => TwitchChatSendOutcome::Pending,
        };
    }
    if command.channel == "*" {
        let text = command.text.to_ascii_lowercase();
        if text.contains("authentication failed") || text.contains("improperly formatted auth") {
            return TwitchChatSendOutcome::AuthFailed;
        }
        return TwitchChatSendOutcome::Pending;
    }
    let notice_id = tag_value(&command.tags, "msg-id").unwrap_or_default();
    if notice_id.starts_with("msg_") || notice_id == "unrecognized_cmd" {
        return TwitchChatSendOutcome::Refused(if command.text.is_empty() {
            notice_id.to_owned()
        } else {
            command.text
        });
    }
    TwitchChatSendOutcome::Pending
}

const TWITCH_CHANNEL_FIELDS: &str =
    "id login displayName profileImageURL(width: 300) bannerImageURL description followers { totalCount }";
const TWITCH_VIDEO_FIELDS: &str = "id title publishedAt createdAt lengthSeconds viewCount previewThumbnailURL(width: 640, height: 360) game { displayName slug }";
const TWITCH_CLIP_FIELDS: &str = "slug title createdAt durationSeconds viewCount thumbnailURL(width: 480, height: 272) game { displayName slug }";
const TWITCH_STREAM_FIELDS: &str = "id title createdAt viewersCount previewImageURL(width: 640, height: 360) game { displayName slug } archiveVideo { id }";
const TWITCH_CATEGORY_FIELDS: &str =
    "slug displayName viewersCount boxArtURL(width: 285, height: 380)";

/// `CURSOR_PATTERN` in twitch.js: the only cursor shape a
/// Twitch list mints, so anything else was not minted by one
/// and plans no next page.
fn twitch_cursor_valid(cursor: &str) -> bool {
    !cursor.is_empty()
        && cursor.len() <= 300
        && cursor
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_|:=+/.-".contains(&byte))
}

/// `nextCursor` in twitch.js: the last edge's cursor, only
/// while the connection says a next page exists. A page can
/// hold fewer items than asked for and still continue.
fn twitch_next_cursor(connection: Option<&Value>) -> Option<String> {
    let connection = connection?;
    if connection
        .get("pageInfo")
        .and_then(|page| page.get("hasNextPage"))
        != Some(&Value::Bool(true))
    {
        return None;
    }
    connection
        .get("edges")
        .and_then(Value::as_array)
        .and_then(|edges| edges.last())
        .and_then(|edge| edge.get("cursor"))
        .and_then(Value::as_str)
        .filter(|cursor| twitch_cursor_valid(cursor))
        .map(str::to_owned)
}

/// The Twitch home/search requests for one page, first
/// (`continuation` is `None`) or next, mirroring
/// `getLiveStreams`/`getTopCategories`/`search` in twitch.js:
/// home is the live streams (30, cursor-paged) plus, on the
/// first page only, the top categories (100, one list with
/// no next page); search is VODs (20) whose section carries
/// its own cursor. No account token: the TV client reads
/// both signed out. A cursor Twitch did not mint is an
/// error, never a replanned first page.
fn twitch_page_requests(
    query: &str,
    continuation: Option<&str>,
) -> Result<Vec<ExternalRequest>, String> {
    if continuation.is_some_and(|cursor| !twitch_cursor_valid(cursor)) {
        return Err("Twitch continuation was rejected".to_owned());
    }
    let query = query.trim();
    if !query.is_empty() {
        return Ok(vec![twitch_gql_request(
            &format!(
                "query($query: String!, $cursor: String) {{ searchFor(userQuery: $query, \
                 platform: \"web\", target: {{ index: VOD, cursor: $cursor, limit: 20 }}) \
                 {{ videos {{ cursor items {{ {TWITCH_VIDEO_FIELDS} \
                 owner {{ id login displayName profileImageURL(width: 70) }} }} }} }} }}"
            ),
            serde_json::json!({ "query": query, "cursor": continuation }),
            true,
        )]);
    }
    let mut requests = vec![twitch_gql_request(
        &format!(
            "query($cursor: Cursor) {{ streams(first: 30, after: $cursor) \
             {{ pageInfo {{ hasNextPage }} edges {{ cursor node \
             {{ {TWITCH_STREAM_FIELDS} broadcaster \
             {{ id login displayName profileImageURL(width: 70) }} }} }} }} }}"
        ),
        serde_json::json!({ "cursor": continuation }),
        true,
    )];
    if continuation.is_none() {
        requests.push(twitch_gql_request(
            &format!(
                "query {{ games(first: 100) {{ edges {{ node \
                 {{ {TWITCH_CATEGORY_FIELDS} }} }} }} }}"
            ),
            serde_json::json!({}),
            false,
        ));
    }
    Ok(requests)
}

/// PeerTube `name@host` split, other platforms' hosts excluded
/// like `peerTubeHost` in peertube.js.
fn peertube_split(id: &str, media: bool) -> Option<(String, String)> {
    let hosts: Vec<&str> = external_platforms()
        .iter()
        .flat_map(|meta| meta.domains.iter().copied())
        .collect();
    opentubex_core::peertube::split_id(
        id,
        if media {
            opentubex_core::peertube::is_media_id
        } else {
            opentubex_core::peertube::is_name
        },
        &hosts,
    )
}

/// One screens card as the `{kind, item|channel|playlist}`
/// document `cards_from_value` reads back.
fn screen_card_value(card: &crate::screens::external::ExternalCard) -> Value {
    use crate::screens::external::ExternalCard as Card;
    match card {
        Card::Item(item) => serde_json::json!({ "kind": "item", "item": {
            "platform": item.platform, "id": item.id, "url": item.url,
            "title": item.title, "author": item.author,
            "channelId": item.channel_id, "thumbnail": item.thumbnail,
            "published": item.published, "duration": item.duration,
            "viewCount": item.view_count, "isLive": item.is_live,
            "category": item.category, "categoryId": item.category_id,
        }}),
        Card::Channel(channel) => serde_json::json!({ "kind": "channel", "channel": {
            "platform": channel.platform, "id": channel.id,
            "name": channel.name, "url": channel.url,
            "avatar": channel.avatar, "description": channel.description,
            "followerCount": channel.follower_count,
        }}),
        Card::Playlist(playlist) => serde_json::json!({ "kind": "playlist", "playlist": {
            "platform": playlist.platform, "id": playlist.id,
            "url": playlist.url, "title": playlist.title,
            "author": playlist.author, "channelId": playlist.channel_id,
            "thumbnail": playlist.thumbnail, "itemCount": playlist.item_count,
        }}),
    }
}

/// One data-layer card in the same document shape.
fn data_card_value(card: &ExternalCard) -> Value {
    match card.kind {
        ExternalCardKind::Channel => serde_json::json!({ "kind": "channel", "channel": {
            "platform": card.platform, "id": card.id, "name": card.title,
            "url": card.url, "avatar": card.thumbnail,
        }}),
        ExternalCardKind::Playlist => serde_json::json!({ "kind": "playlist", "playlist": {
            "platform": card.platform, "id": card.id, "url": card.url,
            "title": card.title, "author": card.channel_name,
            "channelId": card.channel_id, "thumbnail": card.thumbnail,
            "itemCount": card.item_count,
        }}),
        _ => serde_json::json!({ "kind": "item", "item": {
            "platform": card.platform, "id": card.id, "url": card.url,
            "title": card.title, "author": card.channel_name,
            "channelId": card.channel_id, "thumbnail": card.thumbnail,
            "duration": card.duration_seconds, "viewCount": card.view_count,
            "isLive": card.is_live, "category": card.category,
        }}),
    }
}

/// One request for one platform's anonymous home/search page:
/// the per-platform plan modules under `screens::external_home_*`
/// name it, this only routes. Empty query is the home list;
/// `continuation` is the previous page's token (`None` starts
/// at the first page). A token the platform did not mint plans
/// nothing and is an error here, never a silent first page:
/// the planners already reject their own foreign tokens, and
/// the two that do not (PeerTube's offset, the media.ccc.de
/// conference list, which is one page) are checked below.
fn external_home_requests(
    platform: &str,
    query: &str,
    continuation: Option<&str>,
) -> Result<Vec<ExternalRequest>, String> {
    use crate::screens::{
        external_home_bilibili as bili, external_home_ccc as ccc, external_home_dailymotion as dm,
        external_home_odysee as od, external_home_peertube as pt, external_home_rumble as rum,
        external_home_soundcloud as sc,
    };
    let get = |url: String| vec![ExternalRequest::Get(url)];
    let query = query.trim();
    let bad = |what: &str| format!("{} {what}", platform_display_name(platform));
    match platform {
        "soundcloud" => {
            let plan = if query.is_empty() {
                sc::soundcloud_trending_plan(continuation)?
            } else {
                sc::soundcloud_search_plan(query, "tracks", continuation)?
                    .ok_or_else(|| bad("search needs a query"))?
            };
            Ok(get(plan.url))
        }
        "bilibili" => {
            let plan = if query.is_empty() {
                bili::bilibili_home_request(bili::BilibiliHomeFeed::Popular, continuation)
            } else {
                bili::bilibili_search_request(query, bili::BilibiliSearchKind::Videos, continuation)
            }
            .ok_or_else(|| bad("home/search could not be planned"))?;
            Ok(get(plan.url))
        }
        "dailymotion" => {
            let url = if query.is_empty() {
                dm::dailymotion_home_request(continuation)
            } else {
                dm::dailymotion_search_request(query, continuation)
            }
            .ok_or_else(|| bad("home/search could not be planned"))?;
            Ok(get(url))
        }
        "peertube" => {
            // The PeerTube planners read a foreign token as
            // offset 0; a continuation is only ever the next
            // offset string its page minted, so anything else
            // is rejected instead of replanning the first page.
            if continuation.is_some_and(|token| {
                token.is_empty()
                    || token.len() > 7
                    || !token.bytes().all(|byte| byte.is_ascii_digit())
            }) {
                return Err(bad("continuation was rejected"));
            }
            if query.is_empty() {
                Ok(get(pt::peertube_trending_url(None, continuation)))
            } else {
                pt::peertube_search_url(None, query, "videos", continuation)
                    .map(get)
                    .ok_or_else(|| bad("search query was rejected"))
            }
        }
        "mediaccc" => {
            // The home list is every conference in one answer;
            // it mints no continuation, so a next page for it
            // does not exist. Talk search pages by number.
            if query.is_empty() && continuation.is_some() {
                return Err(bad("home has no next page"));
            }
            let request = if query.is_empty() {
                ccc::ccc_home_request()
            } else {
                ccc::ccc_search_request(query, ccc::CccSearchKind::Talks, continuation)
            };
            match request {
                ccc::CccRequest::Conferences { url } => Ok(get(url)),
                ccc::CccRequest::Talks { url, .. } => Ok(get(url)),
                ccc::CccRequest::None => Err(bad("search query was rejected")),
            }
        }
        "odysee" => {
            let request = if query.is_empty() {
                od::odysee_home_request(continuation)
            } else {
                od::odysee_search_request(query, "videos", continuation)
            }
            .ok_or_else(|| bad("home/search could not be planned"))?;
            Ok(vec![request])
        }
        "rumble" => {
            let plan = if query.is_empty() {
                rum::rumble_home_plan(continuation)
            } else {
                rum::rumble_search_plan(query, rum::RumbleListKind::Videos, continuation)
            }
            .ok_or_else(|| bad("home/search could not be planned"))?;
            Ok(get(plan.url))
        }
        _ => Err(not_wired(platform, "home/search pages")),
    }
}

/// Whether a text answer is a browser-check page instead of a
/// list: the same three Cloudflare markers `browserCheck.js`
/// reads in a failed page's head. Only the start is read, where
/// the markers live.
fn is_challenge_text(doc: &Value) -> bool {
    let Some(text) = doc.as_str() else {
        return false;
    };
    let mut end = 64_000.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = text[..end].to_ascii_lowercase();
    prefix.contains("challenges.cloudflare.com")
        || prefix.contains("_cf_chl_opt")
        || prefix.contains("<title>just a moment...</title>")
}

/// One anonymous trending answer (SoundCloud mixed selections, PeerTube
/// `-trending`, Rumble front page) validated into the
/// `{cards, continuation}` document `ExternalHomeScreen` reads,
/// reusing the per-platform parsers under `screens::external_home_*`.
/// Nothing here fetches. The parsers alone fold a rejected or
/// malformed answer into an empty page, so this layer names the
/// outcome first: a browser-check page, an error answer
/// (SoundCloud's `errors`, PeerTube's `error`/`detail`, Rumble's
/// shell `challenge` envelope), a missing list, and a list whose
/// entries none parse are errors, never "no results". A list
/// that is present and empty is a genuine empty page; Rumble's
/// 404 `null` front page is an error, as its parser names it.
/// The upstream error
/// text is not echoed, matching the JS modules, which throw the
/// status or the browser-check error, not the body.
pub fn external_trending_document(platform: &str, doc: &Value) -> Result<Value, String> {
    external_trending_document_page(platform, doc, None)
}

/// The SoundCloud continuation to hand back, or `None` when it
/// would plan the page just folded again: `current` is that
/// page's planned URL (`None` on the first page, which no
/// continuation repeats), and `planned` re-plans `next` through
/// the same planner, so both sides carry the planner's own
/// normalization (client ID stripped, page size and linked
/// partitioning re-applied) before they are compared. A repeat
/// ends paging instead of looping load-more on one page, the
/// same repeated-cursor guard `parse_followed_page` in core's
/// `external_twitch_models` applies, minus its error: the cards
/// already folded stay usable.
fn soundcloud_next_continuation(
    current: Option<&str>,
    next: Option<String>,
    planned: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    next.filter(|next| {
        current.is_none_or(|current| planned(next).is_some_and(|url| url != current))
    })
}

/// [`external_trending_document`] for the page `continuation`
/// planned (`None` is the first page): the parsers count the
/// next token from that page, and a foreign token is the
/// planner's error, not a first page.
fn external_trending_document_page(
    platform: &str,
    doc: &Value,
    continuation: Option<&str>,
) -> Result<Value, String> {
    use crate::screens::{
        external_home_peertube as pt, external_home_rumble as rum, external_home_soundcloud as sc,
    };
    let name = platform_display_name(platform);
    // Rumble's parser names its own challenge; the JSON platforms
    // get the browser-check error when a challenge page arrives
    // where their list should be.
    if platform != "rumble" && is_challenge_text(doc) {
        return Err(format!("{name} asked for a browser check"));
    }
    let no_list = || format!("{name} returned no trending list");
    let rejected = || format!("{name} rejected the trending request");
    let unreadable = || format!("{name} returned a trending list with no readable entries");
    match platform {
        "soundcloud" => {
            if doc
                .get("errors")
                .and_then(Value::as_array)
                .is_some_and(|errors| !errors.is_empty())
            {
                return Err(rejected());
            }
            let collection = doc
                .get("collection")
                .and_then(Value::as_array)
                .ok_or_else(no_list)?;
            let plan = sc::soundcloud_trending_plan(continuation)?;
            let page = sc::soundcloud_cards_page(doc, plan.pathname);
            if !collection.is_empty() && page.cards.is_empty() {
                return Err(unreadable());
            }
            let next = soundcloud_next_continuation(
                continuation.map(|_| plan.url.as_str()),
                page.continuation,
                |next| {
                    sc::soundcloud_trending_plan(Some(next))
                        .ok()
                        .map(|plan| plan.url)
                },
            );
            Ok(serde_json::json!({
                "cards": page.cards.iter().map(screen_card_value).collect::<Vec<_>>(),
                "continuation": next,
            }))
        }
        "peertube" => {
            let Some(entries) = doc.get("data").and_then(Value::as_array) else {
                let named_error = ["error", "detail"].iter().any(|key| {
                    doc.get(key)
                        .and_then(Value::as_str)
                        .is_some_and(|text| !text.trim().is_empty())
                });
                return Err(if named_error { rejected() } else { no_list() });
            };
            if doc
                .get("total")
                .is_some_and(|total| total.as_u64().is_none())
            {
                return Err(no_list());
            }
            let page = pt::peertube_trending_page(doc, None, continuation);
            if !entries.is_empty() && page.cards.is_empty() {
                return Err(unreadable());
            }
            Ok(serde_json::json!({
                "cards": page.cards.iter().map(screen_card_value).collect::<Vec<_>>(),
                "continuation": page.continuation,
            }))
        }
        "rumble" => {
            let plan = rum::rumble_home_plan(continuation)
                .ok_or_else(|| "Rumble home could not be planned".to_owned())?;
            // A shell answer envelope keeps its challenge outcome;
            // page text and the 404 `null` fold as documents.
            let page = if doc.is_object() {
                rum::rumble_list_page_from_shell_answer(&plan, doc)?
            } else {
                rum::rumble_list_page_from_document(&plan, doc)?
            };
            Ok(serde_json::json!({
                "cards": page.cards.iter().map(|card| match card {
                    rum::RumbleCard::Item(item) => screen_card_value(
                        &crate::screens::external::ExternalCard::Item(item.clone()),
                    ),
                    rum::RumbleCard::Channel(channel) => screen_card_value(
                        &crate::screens::external::ExternalCard::Channel(channel.clone()),
                    ),
                }).collect::<Vec<_>>(),
                "continuation": page.continuation,
            }))
        }
        _ => Err(format!("{name} has no trending list in this layer")),
    }
}

/// Fold one platform home/search answer into
/// `{cards, continuation}` for `ExternalHomeScreen`, for the
/// page `continuation` planned (`None` is the first page).
/// Every platform keeps its next-page token (`null` at the
/// end, the trending shape), parsed with the page or token
/// the request used, so load-more can plan from it with
/// [`external_home_next_requests`]. Odysee search answers
/// arrive as the lighthouse hits plus the follow-up claim
/// lookup, on every page alike.
fn external_home_document(
    platform: &str,
    query: &str,
    docs: &[Value],
    now_ms: i64,
    continuation: Option<&str>,
) -> Result<Value, String> {
    use crate::screens::{
        external_home_bilibili as bili, external_home_ccc as ccc, external_home_dailymotion as dm,
        external_home_odysee as od, external_home_peertube as pt, external_home_rumble as rum,
        external_home_soundcloud as sc,
    };
    let doc = docs.first().cloned().unwrap_or(Value::Null);
    let query = query.trim();
    // Trending answers are validated, so a challenge or a
    // rejected request is its error, not an empty home page.
    if query.is_empty() && matches!(platform, "soundcloud" | "peertube" | "rumble") {
        return external_trending_document_page(platform, &doc, continuation);
    }
    // Page-numbered platforms name the loaded page in the
    // continuation itself; the first page has no token.
    let page_number = |platform: &str| -> Result<u32, String> {
        match continuation {
            None => Ok(1),
            Some(token) => token.parse().map_err(|_| {
                format!(
                    "{} continuation was rejected",
                    platform_display_name(platform)
                )
            }),
        }
    };
    let (cards, next): (Vec<Value>, Option<String>) = match platform {
        "soundcloud" => {
            let plan = if query.is_empty() {
                sc::soundcloud_trending_plan(continuation)?
            } else {
                sc::soundcloud_search_plan(query, "tracks", continuation)?
                    .ok_or_else(|| "SoundCloud search needs a query".to_owned())?
            };
            let page = sc::soundcloud_cards_page(&doc, plan.pathname);
            let next = soundcloud_next_continuation(
                continuation.map(|_| plan.url.as_str()),
                page.continuation,
                |next| {
                    if query.is_empty() {
                        sc::soundcloud_trending_plan(Some(next)).ok()
                    } else {
                        sc::soundcloud_search_plan(query, "tracks", Some(next))
                            .ok()
                            .flatten()
                    }
                    .map(|plan| plan.url)
                },
            );
            (page.cards.iter().map(screen_card_value).collect(), next)
        }
        "bilibili" => {
            let page = if query.is_empty() {
                bili::parse_bilibili_home(
                    &doc,
                    bili::BilibiliHomeFeed::Popular,
                    page_number(platform)?,
                )?
            } else {
                bili::parse_bilibili_search(
                    &doc,
                    bili::BilibiliSearchKind::Videos,
                    page_number(platform)?,
                )?
            };
            (
                page.cards().iter().map(data_card_value).collect(),
                page.continuation,
            )
        }
        "dailymotion" => {
            let (cards, next) = dm::dailymotion_video_cards(&doc, continuation, now_ms);
            (cards.iter().map(data_card_value).collect(), next)
        }
        "peertube" => {
            let page = if query.is_empty() {
                pt::peertube_trending_page(&doc, None, continuation)
            } else {
                pt::peertube_search_page(&doc, "videos", continuation)
            };
            (
                page.cards.iter().map(screen_card_value).collect(),
                page.continuation,
            )
        }
        "mediaccc" => {
            if query.is_empty() {
                // One conference list, no next page.
                (
                    ccc::ccc_recent_conference_cards(&doc, 20)
                        .iter()
                        .map(data_card_value)
                        .collect(),
                    None,
                )
            } else {
                let (cards, next) =
                    ccc::ccc_talk_search_cards(&doc, None, None, page_number(platform)? as i64);
                (cards.iter().map(data_card_value).collect(), next)
            }
        }
        "odysee" => {
            let page = if query.is_empty() {
                od::odysee_home_page(&doc, continuation, now_ms)?
            } else {
                let ids = od::odysee_search_ids(&doc)?;
                let claims = docs.get(1).cloned().unwrap_or(Value::Null);
                // A full hit page continues, counted on the hits
                // themselves, not the IDs that survived filtering.
                let hits = doc.as_array().map_or(ids.len(), Vec::len);
                od::odysee_search_page(&ids, &claims, "videos", hits, continuation, now_ms)?
            };
            (
                page.cards().iter().map(data_card_value).collect(),
                page.continuation,
            )
        }
        "rumble" => {
            let plan = if query.is_empty() {
                rum::rumble_home_plan(continuation)
            } else {
                rum::rumble_search_plan(query, rum::RumbleListKind::Videos, continuation)
            }
            .ok_or_else(|| "Rumble home/search could not be planned".to_owned())?;
            let page = rum::rumble_list_page_from_document(&plan, &doc)?;
            (
                page.cards
                    .iter()
                    .map(|card| match card {
                        rum::RumbleCard::Item(item) => screen_card_value(
                            &crate::screens::external::ExternalCard::Item(item.clone()),
                        ),
                        rum::RumbleCard::Channel(channel) => screen_card_value(
                            &crate::screens::external::ExternalCard::Channel(channel.clone()),
                        ),
                    })
                    .collect(),
                page.continuation,
            )
        }
        _ => return Err(not_wired(platform, "home/search pages")),
    };
    Ok(serde_json::json!({ "cards": cards, "continuation": next }))
}

/// The load-more requests for an external home/search page:
/// the next page `continuation` (the token the shown
/// document carried) plans, through the same per-platform
/// planners as the first page. [`ExternalTarget::Home`] and
/// the Twitch home/search page ([`ExternalTarget::Twitch`],
/// whose cursor pages its streams or its search VODs) page
/// this way; any other target, an empty token, a platform
/// with no next page, and a token the platform did not mint
/// are errors, never a replanned first page. Odysee search
/// keeps its second round: hand the answer to
/// [`external_followup_requests`] with this same target, as
/// on the first page, then fold both answers with
/// [`external_home_next_document`].
pub fn external_home_next_requests(
    target: &ExternalTarget,
    continuation: &str,
) -> Result<Vec<ExternalRequest>, String> {
    let continuation = continuation.trim();
    match target {
        ExternalTarget::Home { platform, query } => {
            if continuation.is_empty() {
                return Err(format!(
                    "{} has no next page to load",
                    platform_display_name(platform)
                ));
            }
            external_home_requests(platform, query, Some(continuation))
        }
        ExternalTarget::Twitch { query, .. } => {
            if continuation.is_empty() {
                return Err("Twitch has no next page to load".to_owned());
            }
            twitch_page_requests(query, Some(continuation))
        }
        _ => Err("Only an external home/search page loads more this way".to_owned()),
    }
}

/// Fold a load-more answer (plus its follow-up round, for
/// Odysee search) into the document
/// [`merge_external_home_documents`] appends: `{cards,
/// continuation}` for a home page, `{items, categories,
/// continuation}` for Twitch. `continuation` is the token
/// the page was planned with; it is validated against the
/// platform planner first, so a foreign token is an error
/// instead of a page counted from the wrong place.
pub fn external_home_next_document(
    target: &ExternalTarget,
    docs: &[Value],
    now_ms: i64,
    continuation: &str,
) -> Result<Value, String> {
    // Planning validates the token; the request itself was
    // already fetched by the caller.
    external_home_next_requests(target, continuation)?;
    match target {
        ExternalTarget::Home { platform, query } => {
            external_home_document(platform, query, docs, now_ms, Some(continuation.trim()))
        }
        ExternalTarget::Twitch { query, .. } => twitch_home_search_document(query, docs, true),
        _ => Err("Only an external home/search page loads more this way".to_owned()),
    }
}

/// Append a load-more document to the one on screen: each
/// list it carries (`cards`, or Twitch's `items` and
/// `categories`) joins in order with repeats dropped (same
/// list, kind, platform, and ID; a row with no ID
/// deduplicates by its address, and one with neither is
/// never a repeat), the continuation becomes `next`'s
/// (absent when `next` has none, so load-more ends), and
/// every other key of `existing` is kept as it was.
pub fn merge_external_home_documents(existing: &Value, next: &Value) -> Value {
    fn card_key(list: &str, card: &Value) -> Option<String> {
        let kind = card.get("kind").and_then(Value::as_str).unwrap_or_default();
        let body = card
            .get(kind)
            .filter(|body| body.is_object())
            .unwrap_or(card);
        let field = |key: &str| {
            body.get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .or_else(|| {
                    card.get(key)
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                })
                .unwrap_or_default()
        };
        let (platform, id, url) = (field("platform"), field("id"), field("url"));
        if !id.is_empty() {
            Some(format!("{list}\u{1}{kind}\u{1}{platform}\u{1}id\u{1}{id}"))
        } else if !url.is_empty() {
            Some(format!(
                "{list}\u{1}{kind}\u{1}{platform}\u{1}url\u{1}{url}"
            ))
        } else {
            None
        }
    }
    let mut merged = existing.as_object().cloned().unwrap_or_default();
    for list in ["cards", "items", "categories"] {
        if [existing, next]
            .iter()
            .all(|doc| doc.get(list).and_then(Value::as_array).is_none())
        {
            continue;
        }
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut rows: Vec<Value> = Vec::new();
        for card in [existing, next]
            .iter()
            .filter_map(|doc| doc.get(list).and_then(Value::as_array))
            .flatten()
        {
            if let Some(key) = card_key(list, card) {
                if !seen.insert(key) {
                    continue;
                }
            }
            rows.push(card.clone());
        }
        merged.insert(list.to_owned(), Value::Array(rows));
    }
    match next
        .get("continuation")
        .and_then(Value::as_str)
        .filter(|token| !token.trim().is_empty())
    {
        Some(token) => {
            merged.insert("continuation".to_owned(), Value::String(token.to_owned()));
        }
        None => {
            merged.remove("continuation");
        }
    }
    Value::Object(merged)
}

/// The first requests that load one external target, in answer
/// order for [`external_document`]. Media needs none: its page
/// renders from the URL until the shell supplies playback. A
/// SoundCloud channel named by permalink, a Bilibili series,
/// an Odysee channel named by reference, and an Odysee
/// playlist name what their page needs only in their first
/// answer, so this plan is that answer alone and
/// [`external_followup_requests`] names the second round from
/// it. SoundCloud's api-v2
/// also requires the web app's `client_id`, which the JS scraper
/// reads from its scripts before calling; the plan names the
/// api-v2 addresses and the shell/transport must append that ID
/// (no account token), or SoundCloud answers HTTP 401. Rumble
/// has no public API: its plan is the channel page itself, whose
/// HTML the shell must hand over as text (see
/// [`external_document`]); a JSON-only fetch cannot read it, and
/// its Cloudflare front may ask for the browser check the JS
/// module surfaces.
pub fn external_fetch_requests(target: &ExternalTarget) -> Result<Vec<ExternalRequest>, String> {
    use opentubex_core::dailymotion as dm;
    let get = |url: String| ExternalRequest::Get(url);
    match target {
        ExternalTarget::Media { .. } => Ok(Vec::new()),
        ExternalTarget::Channel { platform, id, tab } => {
            let tab = tab.as_deref().unwrap_or(match platform.as_str() {
                "soundcloud" => "tracks",
                _ => "videos",
            });
            match platform.as_str() {
                "mediaccc" => crate::screens::external::mediaccc_conference_url(id)
                    .map(|url| vec![get(url)])
                    .ok_or_else(|| format!("\"{id}\" is not a media.ccc.de conference.")),
                "dailymotion" => {
                    let channel = dm::channel_request(id);
                    let page = dm::user_page_request(id, tab, None);
                    match (channel, page) {
                        (Some(channel), Some(page)) => {
                            Ok(vec![get(channel.url()), get(page.url())])
                        }
                        _ => Err(format!("\"{id}\" is not a Dailymotion user.")),
                    }
                }
                "peertube" => {
                    let (name, host) = peertube_split(id, false)
                        .ok_or_else(|| format!("\"{id}\" is not a PeerTube channel."))?;
                    let base = format!(
                        "https://{host}/api/v1/video-channels/{}",
                        percent_encode(&name)
                    );
                    let page = match tab {
                        "playlists" => format!("{base}/video-playlists?start=0&count=20"),
                        _ => format!("{base}/videos?start=0&count=20&sort=-publishedAt"),
                    };
                    Ok(vec![get(base), get(page)])
                }
                "twitch" => {
                    // `userVariables` in twitch.js: numeric IDs by
                    // id, `@login`/logins by login.
                    let variables = if !id.starts_with('@')
                        && !id.is_empty()
                        && id.bytes().all(|b| b.is_ascii_digit())
                    {
                        serde_json::json!({ "id": id })
                    } else if let Some(login) = crate::screens::external::twitch_channel_login(id) {
                        serde_json::json!({ "login": login })
                    } else {
                        return Err(format!("\"{id}\" is not a Twitch channel."));
                    };
                    let fields = if tab == "clips" {
                        format!(
                            "clips(first: 30, criteria: {{ period: ALL_TIME, sort: VIEWS_DESC }}) \
                             {{ edges {{ node {{ {TWITCH_CLIP_FIELDS} }} }} }}"
                        )
                    } else {
                        format!(
                            "stream {{ {TWITCH_STREAM_FIELDS} }} \
                             videos(first: 30, sort: TIME) \
                             {{ edges {{ node {{ {TWITCH_VIDEO_FIELDS} }} }} }}"
                        )
                    };
                    Ok(vec![twitch_gql_request(
                        &format!(
                            "query($id: ID, $login: String) {{ user(id: $id, login: $login) \
                             {{ {TWITCH_CHANNEL_FIELDS} {fields} }} }}"
                        ),
                        variables,
                        true,
                    )])
                }
                "odysee" => {
                    use opentubex_core::odysee as od;
                    if !od::is_claim_id(id) {
                        // `getChannel` in odysee.js: a reference
                        // resolves first, and its page is the
                        // follow-up round once the claim ID is
                        // known.
                        let Some(reference) = od::parse_channel_reference(id) else {
                            return Err(format!("\"{id}\" is not an Odysee channel."));
                        };
                        return Ok(vec![odysee_rpc_request(
                            "resolve",
                            serde_json::json!({
                                "urls": [od::reference_resolve_url(&reference)],
                            }),
                        )]);
                    }
                    // `getChannelWithPage` in odysee.js: a claim ID
                    // loads the channel and its first page alongside.
                    Ok(vec![
                        odysee_rpc_request(
                            "claim_search",
                            serde_json::json!({
                                "claim_ids": [id],
                                "claim_type": ["channel"],
                                "page_size": 1,
                                "no_totals": true,
                            }),
                        ),
                        odysee_channel_page_request(id, tab),
                    ])
                }
                "soundcloud" => {
                    use opentubex_core::soundcloud_path as sc;
                    // `getChannelWithPage` in soundcloud.js: a user
                    // ID loads its page alongside the channel; a
                    // permalink resolves first (`getChannel`), and
                    // its page is the follow-up round.
                    let path = sc::channel_tab_path(tab, id)
                        .ok_or_else(|| format!("SoundCloud channels have no {tab} tab"))?;
                    match sc::channel_lookup(id) {
                        sc::ChannelLookup::ById(user) => Ok(vec![
                            get(format!("{}{user}", sc::API_ORIGIN)),
                            get(format!(
                                "{}{path}?limit={}&linked_partitioning=1",
                                sc::API_ORIGIN,
                                sc::PAGE_SIZE
                            )),
                        ]),
                        sc::ChannelLookup::ByPermalink(permalink) => Ok(vec![get(format!(
                            "{}/resolve?url={}",
                            sc::API_ORIGIN,
                            percent_encode(&format!(
                                "{}/{}",
                                sc::WEB_URL,
                                percent_encode(&permalink)
                            ))
                        ))]),
                        sc::ChannelLookup::Invalid => {
                            Err(format!("\"{id}\" is not a SoundCloud channel."))
                        }
                    }
                }
                "rumble" => {
                    // `getChannelWithPage` in rumble.js: the channel
                    // page carries the header and its first videos.
                    if tab != "videos" {
                        return Err(format!("Rumble channels have no {tab} tab"));
                    }
                    if !opentubex_core::rumble_parse_helpers::is_channel_id(id) {
                        return Err(format!("\"{id}\" is not a Rumble channel."));
                    }
                    Ok(vec![get(format!(
                        "{}/{id}",
                        opentubex_core::rumble_parse_helpers::ORIGIN
                    ))])
                }
                "bilibili" => {
                    use opentubex_core::bilibili as bili;
                    if !bili::is_mid(id) {
                        return Err(format!("\"{id}\" is not a Bilibili channel."));
                    }
                    // `getChannelWithPage` in bilibili.js: the app
                    // API's space answer carries the card and the
                    // first uploads; the playlists tab and the live
                    // room load alongside it.
                    let space = get(bilibili_space_url(id));
                    match tab {
                        "playlists" => Ok(vec![
                            space,
                            get(bili::api_url(
                                bili::WEB_API_URL,
                                "/x/polymer/web-space/seasons_series_list",
                                &[
                                    ("mid", id),
                                    ("page_num", "1"),
                                    ("page_size", &bili::PAGE_SIZE.to_string()),
                                ],
                            )),
                        ]),
                        "videos" => Ok(vec![
                            space,
                            get(format!(
                                "{}/room/v1/Room/get_status_info_by_uids?uids%5B%5D={id}",
                                bili::LIVE_API_URL
                            )),
                        ]),
                        _ => Err(format!("Bilibili channels have no {tab} tab")),
                    }
                }
                other => Err(not_wired(other, "channels")),
            }
        }
        ExternalTarget::Playlist { platform, id } => match platform.as_str() {
            "dailymotion" => dm::playlist_requests(id, None)
                .and_then(|(playlist, page)| page.map(|page| (playlist, page)))
                .map(|(playlist, page)| vec![get(playlist.url()), get(page.url())])
                .ok_or_else(|| format!("\"{id}\" is not a Dailymotion playlist.")),
            "peertube" => {
                let (key, host) = peertube_split(id, true)
                    .ok_or_else(|| format!("\"{id}\" is not a PeerTube playlist."))?;
                let base = format!(
                    "https://{host}/api/v1/video-playlists/{}",
                    percent_encode(&key)
                );
                Ok(vec![
                    get(base.clone()),
                    get(format!("{base}/videos?start=0&count=20")),
                ])
            }
            "soundcloud" => {
                use opentubex_core::soundcloud_path as sc;
                // `getPlaylist` in soundcloud.js, first page: the
                // set answer carries its first tracks in full and
                // the rest as bare IDs, whose lookup is a second
                // round this plan cannot do.
                if sc::is_id(id) {
                    Ok(vec![get(format!("{}/playlists/{id}", sc::API_ORIGIN))])
                } else if sc::is_playlist_path(&id.to_ascii_lowercase()) {
                    let path = id
                        .to_ascii_lowercase()
                        .split('/')
                        .map(percent_encode)
                        .collect::<Vec<_>>()
                        .join("/");
                    Ok(vec![get(format!(
                        "{}/resolve?url={}",
                        sc::API_ORIGIN,
                        percent_encode(&format!("{}/{path}", sc::WEB_URL))
                    ))])
                } else {
                    Err(format!("\"{id}\" is not a SoundCloud playlist."))
                }
            }
            "bilibili" => {
                use opentubex_core::bilibili as bili;
                // `getPlaylist` in bilibili.js: a collection lists
                // its videos at once; a series names its channel
                // only in its own answer (`loadSeries`), so its
                // videos and the channel card are the follow-up
                // round.
                match bili::parse_playlist_id(id) {
                    Some((bili::PlaylistKind::Season, season_id)) => Ok(vec![get(bili::api_url(
                        bili::WEB_API_URL,
                        "/x/space/fav/season/list",
                        &[("season_id", season_id)],
                    ))]),
                    Some((bili::PlaylistKind::Series, series_id)) => Ok(vec![get(bili::api_url(
                        bili::WEB_API_URL,
                        "/x/series/series",
                        &[("series_id", series_id)],
                    ))]),
                    None => Err(format!("\"{id}\" is not a Bilibili playlist.")),
                }
            }
            "odysee" => {
                use opentubex_core::odysee as od;
                // `getPlaylist` in odysee.js: the collection
                // claim names its member claim IDs, whose lookup
                // is the follow-up round.
                if !od::is_claim_id(id) {
                    return Err(format!("\"{id}\" is not an Odysee playlist."));
                }
                Ok(vec![odysee_rpc_request(
                    "claim_search",
                    serde_json::json!({
                        "claim_ids": [id],
                        "claim_type": ["collection"],
                        "page_size": 1,
                        "no_totals": true,
                    }),
                )])
            }
            "twitch" | "mediaccc" | "rumble" => Err(format!(
                "{} has no playlists.",
                platform_display_name(platform)
            )),
            other => Err(not_wired(other, "playlists")),
        },
        ExternalTarget::Category { platform, id, tab } => {
            if platform != "twitch" {
                return Err(not_wired(platform, "categories"));
            }
            let tab = tab.as_deref().unwrap_or("live");
            let list = match tab {
                "videos" => format!(
                    "videos(first: 30, sort: TIME) {{ edges {{ node \
                     {{ {TWITCH_VIDEO_FIELDS} owner {{ id login displayName profileImageURL(width: 70) }} }} }} }}"
                ),
                "clips" => format!(
                    "clips(first: 30, criteria: {{ period: ALL_TIME, sort: VIEWS_DESC }}) \
                     {{ edges {{ node {{ {TWITCH_CLIP_FIELDS} \
                     broadcaster {{ id login displayName profileImageURL(width: 70) }} }} }} }}"
                ),
                _ => format!(
                    "streams(first: 30) {{ edges {{ node {{ {TWITCH_STREAM_FIELDS} \
                     broadcaster {{ id login displayName profileImageURL(width: 70) }} }} }} }}"
                ),
            };
            Ok(vec![twitch_gql_request(
                &format!(
                    "query($slug: String!) {{ game(slug: $slug) \
                     {{ {TWITCH_CATEGORY_FIELDS} description followersCount {list} }} }}"
                ),
                serde_json::json!({ "slug": id }),
                true,
            )])
        }
        ExternalTarget::Twitch { query, .. } => twitch_page_requests(query, None),
        ExternalTarget::Home { platform, query } => external_home_requests(platform, query, None),
    }
}

/// The second round for the targets whose first answer names
/// what their page needs, given that answer as `docs[0]`: a
/// SoundCloud permalink's resolved user ID names its tab page
/// (`getChannelPage` in soundcloud.js), a Bilibili series'
/// channel names its archives and card (`loadSeries` in
/// bilibili.js, archives first, card second; the card is
/// best-effort there, so its document may be `Value::Null`),
/// an Odysee reference's resolved claim ID names its tab page
/// (`getChannelWithPage` in odysee.js), and an Odysee
/// collection's member claim IDs name their lookup
/// (`getPlaylist` there, no claim type so reposts are found
/// too; an empty collection needs no second round). Every
/// other target loads in the first round and answers an
/// empty vec. Append the follow-up answers after the first
/// round's and hand the whole list to [`external_document`].
/// A first answer that names no user, series, channel, or
/// playlist is the same error that layer would give, never
/// an empty page.
pub fn external_followup_requests(
    target: &ExternalTarget,
    docs: &[Value],
) -> Result<Vec<ExternalRequest>, String> {
    let first = docs.first().cloned().unwrap_or(Value::Null);
    match target {
        ExternalTarget::Channel { platform, id, tab } if platform == "soundcloud" => {
            use opentubex_core::soundcloud_path as sc;
            if !matches!(sc::channel_lookup(id), sc::ChannelLookup::ByPermalink(_)) {
                return Ok(Vec::new());
            }
            let tab = tab.as_deref().unwrap_or("tracks");
            let channel = soundcloud_user(&first)
                .ok_or_else(|| format!("SoundCloud returned no user \"{id}\"."))?;
            let user_id = external_text(&channel, "id");
            let path = sc::channel_tab_path(tab, &user_id)
                .ok_or_else(|| format!("SoundCloud channels have no {tab} tab"))?;
            Ok(vec![ExternalRequest::Get(format!(
                "{}{path}?limit={}&linked_partitioning=1",
                sc::API_ORIGIN,
                sc::PAGE_SIZE
            ))])
        }
        ExternalTarget::Playlist { platform, id } if platform == "bilibili" => {
            use opentubex_core::bilibili as bili;
            let Some((bili::PlaylistKind::Series, series_id)) = bili::parse_playlist_id(id) else {
                return Ok(Vec::new());
            };
            let data = bilibili_data(&first)?
                .ok_or_else(|| format!("Bilibili returned no playlist \"{id}\"."))?;
            let channel_id = data
                .get("meta")
                .map(|meta| bilibili_mid(meta.get("mid")))
                .unwrap_or_default();
            if channel_id.is_empty() {
                return Err(format!("Bilibili returned no playlist \"{id}\"."));
            }
            Ok(vec![
                ExternalRequest::Get(bili::api_url(
                    bili::WEB_API_URL,
                    "/x/series/archives",
                    &[
                        ("mid", &channel_id),
                        ("series_id", series_id),
                        ("pn", "1"),
                        ("ps", &bili::PAGE_SIZE.to_string()),
                        ("sort", "desc"),
                        ("only_normal", "true"),
                    ],
                )),
                ExternalRequest::Get(bili::api_url(
                    bili::WEB_API_URL,
                    "/x/web-interface/card",
                    &[("mid", &channel_id)],
                )),
            ])
        }
        ExternalTarget::Channel { platform, id, tab } if platform == "odysee" => {
            use opentubex_core::odysee as od;
            if od::is_claim_id(id) {
                return Ok(Vec::new());
            }
            let Some(reference) = od::parse_channel_reference(id) else {
                return Err(format!("\"{id}\" is not an Odysee channel."));
            };
            let claim = odysee_resolved_channel(&first, &reference)?
                .ok_or_else(|| format!("Odysee returned no channel \"{id}\"."))?;
            let channel_id = external_text(&claim, "claim_id");
            Ok(vec![odysee_channel_page_request(
                &channel_id,
                tab.as_deref().unwrap_or("videos"),
            )])
        }
        ExternalTarget::Playlist { platform, id } if platform == "odysee" => {
            let claim = odysee_playlist_claim(&first, id)?
                .ok_or_else(|| format!("Odysee returned no playlist \"{id}\"."))?;
            let ids = odysee_playlist_member_ids(&claim);
            let page: Vec<&str> = ids
                .iter()
                .take(opentubex_core::odysee::PAGE_SIZE as usize)
                .map(String::as_str)
                .collect();
            if page.is_empty() {
                return Ok(Vec::new());
            }
            Ok(vec![odysee_rpc_request(
                "claim_search",
                serde_json::json!({
                    "claim_ids": page,
                    "page_size": page.len(),
                    "no_totals": true,
                }),
            )])
        }
        ExternalTarget::Home { platform, query }
            if platform == "odysee" && !query.trim().is_empty() =>
        {
            let ids = crate::screens::external_home_odysee::odysee_search_ids(&first)?;
            Ok(
                crate::screens::external_home_odysee::odysee_search_followup_request(
                    &ids, "videos",
                )
                .into_iter()
                .collect(),
            )
        }
        _ => Ok(Vec::new()),
    }
}

fn ext_value(pairs: Vec<(&str, Value)>) -> Value {
    Value::Object(
        pairs
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn opt_text(value: Option<String>) -> Value {
    value.map_or(Value::Null, Value::String)
}

fn opt_count(value: Option<f64>) -> Value {
    value.map_or(Value::Null, |n| serde_json::json!(n))
}

/// Dailymotion answers through the core parsers, flattened to
/// the platform document shape the screens read.
fn dailymotion_owner(doc: &Value) -> opentubex_core::dailymotion::OwnerData<'_> {
    opentubex_core::dailymotion::OwnerData {
        owner: doc.get("owner").and_then(Value::as_str),
        screenname: doc.get("owner.screenname").and_then(Value::as_str),
        username: doc.get("owner.username").and_then(Value::as_str),
        avatar_80_url: doc.get("owner.avatar_80_url").and_then(Value::as_str),
    }
}

fn dailymotion_item(doc: &Value, now_ms: i64) -> Option<Value> {
    use opentubex_core::dailymotion as dm;
    let item = dm::parse_video(
        Some(&dm::VideoData {
            id: doc.get("id").and_then(Value::as_str),
            title: doc.get("title").and_then(Value::as_str),
            owner: dailymotion_owner(doc),
            thumbnail_360_url: doc.get("thumbnail_360_url").and_then(Value::as_str),
            created_time: doc.get("created_time").and_then(Value::as_f64),
            start_time: doc.get("start_time").and_then(Value::as_f64),
            duration: doc.get("duration").and_then(Value::as_f64),
            views_total: doc.get("views_total").and_then(Value::as_f64),
            mode: doc.get("mode").and_then(Value::as_str),
            onair: doc.get("onair").and_then(Value::as_bool),
            private: doc.get("private").and_then(Value::as_bool),
            published: doc.get("published").and_then(Value::as_bool),
        }),
        now_ms as f64,
    )?;
    Some(ext_value(vec![
        ("platform", Value::String("dailymotion".into())),
        ("id", Value::String(item.id)),
        ("url", Value::String(item.url)),
        ("title", Value::String(item.title)),
        ("author", Value::String(item.author)),
        ("channelId", Value::String(item.channel_id)),
        ("authorAvatar", opt_text(item.author_avatar)),
        ("thumbnail", Value::String(item.thumbnail)),
        ("published", opt_count(item.published)),
        ("duration", opt_count(item.duration)),
        ("viewCount", opt_count(item.view_count)),
        ("isLive", Value::Bool(item.is_live)),
    ]))
}

fn dailymotion_playlist_item(doc: &Value) -> Option<Value> {
    let playlist = dailymotion_playlist(doc)?;
    Some(ext_value(vec![
        ("platform", Value::String("dailymotion".into())),
        ("id", playlist.get("id").cloned().unwrap_or(Value::Null)),
        ("url", playlist.get("url").cloned().unwrap_or(Value::Null)),
        (
            "title",
            playlist.get("title").cloned().unwrap_or(Value::Null),
        ),
        (
            "author",
            playlist.get("author").cloned().unwrap_or(Value::Null),
        ),
        (
            "channelId",
            playlist.get("channelId").cloned().unwrap_or(Value::Null),
        ),
        (
            "thumbnail",
            playlist.get("thumbnail").cloned().unwrap_or(Value::Null),
        ),
    ]))
}

fn dailymotion_playlist(doc: &Value) -> Option<Value> {
    use opentubex_core::dailymotion as dm;
    let playlist = dm::parse_playlist(Some(&dm::PlaylistData {
        id: doc.get("id").and_then(Value::as_str),
        name: doc.get("name").and_then(Value::as_str),
        owner: dailymotion_owner(doc),
        thumbnail_360_url: doc.get("thumbnail_360_url").and_then(Value::as_str),
        videos_total: doc.get("videos_total").and_then(Value::as_f64),
        private: doc.get("private").and_then(Value::as_bool),
    }))?;
    Some(ext_value(vec![
        ("platform", Value::String("dailymotion".into())),
        ("id", Value::String(playlist.id)),
        ("url", Value::String(playlist.url)),
        ("title", Value::String(playlist.title)),
        ("author", Value::String(playlist.author)),
        ("channelId", Value::String(playlist.channel_id)),
        ("authorAvatar", opt_text(playlist.author_avatar)),
        ("thumbnail", Value::String(playlist.thumbnail)),
        ("itemCount", opt_count(playlist.item_count)),
    ]))
}

fn dailymotion_list(doc: &Value) -> Vec<Value> {
    doc.get("list")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// PeerTube answers (`parseChannel`/`parseVideo`/`parsePlaylist`
/// in peertube.js, reduced to the fields the screens show).
fn peertube_image(doc: &Value, host: &str) -> String {
    let pick = |value: Option<&Value>| -> String {
        let Some(value) = value else {
            return String::new();
        };
        for key in ["fileUrl", "url"] {
            let url = external_https(value, key);
            if !url.is_empty() {
                return url;
            }
        }
        match value.get("path").and_then(Value::as_str) {
            Some(path) if path.starts_with('/') => format!("https://{host}{path}"),
            _ => String::new(),
        }
    };
    for key in ["avatars", "banners", "thumbnails"] {
        if let Some(first) = doc
            .get(key)
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        {
            let url = pick(Some(first));
            if !url.is_empty() {
                return url;
            }
        }
    }
    for key in ["avatar", "banner", "previewUrl", "thumbnailUrl"] {
        let url = external_https(doc, key);
        if !url.is_empty() {
            return url;
        }
        if let Some(path) = doc
            .get(format!("{}Path", key.trim_end_matches("Url")))
            .and_then(Value::as_str)
            .filter(|path| path.starts_with('/'))
        {
            return format!("https://{host}{path}");
        }
    }
    String::new()
}

fn peertube_channel_id(doc: &Value) -> String {
    match (
        doc.get("name").and_then(Value::as_str),
        doc.get("host").and_then(Value::as_str),
    ) {
        (Some(name), Some(host)) => peertube_split(&format!("{name}@{host}"), false)
            .map(|(name, host)| format!("{name}@{host}"))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn peertube_item(doc: &Value, host: &str) -> Option<Value> {
    if doc
        .get("privacy")
        .and_then(|privacy| privacy.get("id"))
        .and_then(Value::as_i64)
        .is_some_and(|id| id != 1)
    {
        return None;
    }
    let uuid = external_text(doc, "uuid");
    let short = external_text(doc, "shortUUID");
    let id = if opentubex_core::peertube::is_uuid(&uuid) {
        uuid.clone()
    } else if opentubex_core::peertube::is_short_uuid(&short) {
        short.clone()
    } else {
        return None;
    };
    let channel = doc.get("channel").cloned().unwrap_or(Value::Null);
    let author = {
        let name = external_text(&channel, "displayName");
        if name.is_empty() {
            doc.get("account")
                .map(|account| external_text(account, "displayName"))
                .unwrap_or_default()
        } else {
            name
        }
    };
    let url = {
        let url = external_https(doc, "url");
        if url.is_empty() {
            format!(
                "https://{host}/w/{}",
                if short.is_empty() { &uuid } else { &short }
            )
        } else {
            url
        }
    };
    let published = ["originallyPublishedAt", "publishedAt"]
        .iter()
        .find_map(|key| {
            opentubex_core::platform_normalize::date_timestamp(doc.get(key).and_then(Value::as_str))
        });
    Some(ext_value(vec![
        ("platform", Value::String("peertube".into())),
        ("id", Value::String(id)),
        ("url", Value::String(url)),
        (
            "title",
            Value::String({
                let title = external_text(doc, "name");
                if title.is_empty() {
                    author.clone()
                } else {
                    title
                }
            }),
        ),
        ("author", Value::String(author)),
        ("channelId", Value::String(peertube_channel_id(&channel))),
        ("thumbnail", Value::String(peertube_image(doc, host))),
        (
            "published",
            published.map_or(Value::Null, |ms| serde_json::json!(ms)),
        ),
        (
            "duration",
            if external_flag(doc, "isLive") {
                Value::Null
            } else {
                opt_count(external_count(doc, "duration"))
            },
        ),
        ("viewCount", opt_count(external_count(doc, "views"))),
        ("isLive", Value::Bool(external_flag(doc, "isLive"))),
    ]))
}

fn peertube_playlist_value(doc: &Value, host: &str, opened_id: &str) -> Option<Value> {
    let uuid = external_text(doc, "uuid");
    let short = external_text(doc, "shortUUID");
    if !opentubex_core::peertube::is_uuid(&uuid) && !opentubex_core::peertube::is_short_uuid(&short)
    {
        return None;
    }
    let channel = doc.get("videoChannel").cloned().unwrap_or(Value::Null);
    let author = {
        let name = external_text(&channel, "displayName");
        if name.is_empty() {
            doc.get("ownerAccount")
                .map(|account| external_text(account, "displayName"))
                .unwrap_or_default()
        } else {
            name
        }
    };
    let url = {
        let url = external_https(doc, "url");
        if url.is_empty() {
            format!(
                "https://{host}/w/p/{}",
                if short.is_empty() { &uuid } else { &short }
            )
        } else {
            url
        }
    };
    Some(ext_value(vec![
        ("platform", Value::String("peertube".into())),
        ("id", Value::String(opened_id.to_owned())),
        ("url", Value::String(url)),
        ("title", Value::String(external_text(doc, "displayName"))),
        ("author", Value::String(author)),
        ("channelId", Value::String(peertube_channel_id(&channel))),
        ("thumbnail", Value::String(peertube_image(doc, host))),
        ("itemCount", opt_count(external_count(doc, "videosLength"))),
    ]))
}

fn peertube_list(doc: &Value) -> Vec<Value> {
    doc.get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Twitch GraphQL answers (`toPlatformChannel`/`parseTwitchUser`
/// and friends in twitch.js/twitchFollows.js).
fn twitch_data(doc: &Value) -> Result<&Value, String> {
    if let Some(data) = doc.get("data").filter(|data| !data.is_null()) {
        return Ok(data);
    }
    let message = doc
        .get("errors")
        .and_then(Value::as_array)
        .and_then(|errors| errors.first())
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("Twitch returned no data");
    Err(message.to_owned())
}

fn twitch_login(user: &Value) -> Option<String> {
    let login = external_text(user, "login").to_ascii_lowercase();
    (!login.is_empty()
        && login.len() <= 25
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    .then_some(login)
}

fn twitch_channel_value(user: &Value) -> Option<Value> {
    let id = external_text(user, "id");
    let login = twitch_login(user)?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let name = {
        let name = external_text(user, "displayName");
        if name.is_empty() {
            login.clone()
        } else {
            name
        }
    };
    Some(ext_value(vec![
        ("platform", Value::String("twitch".into())),
        ("id", Value::String(id)),
        ("name", Value::String(name)),
        (
            "url",
            Value::String(format!("https://www.twitch.tv/{login}")),
        ),
        (
            "avatar",
            Value::String(external_https(user, "profileImageURL")),
        ),
        (
            "banner",
            Value::String(external_https(user, "bannerImageURL")),
        ),
        (
            "description",
            Value::String(external_text(user, "description")),
        ),
        (
            "followerCount",
            opt_count(
                user.get("followers")
                    .and_then(|followers| followers.get("totalCount"))
                    .and_then(Value::as_f64)
                    .filter(|n| n.is_finite() && *n >= 0.0),
            ),
        ),
    ]))
}

fn twitch_game(doc: &Value) -> (String, String) {
    match doc.get("game") {
        Some(game) => (
            external_text(game, "displayName"),
            external_text(game, "slug"),
        ),
        None => (String::new(), String::new()),
    }
}

fn twitch_date(doc: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .find_map(|key| {
            opentubex_core::platform_normalize::date_timestamp(doc.get(key).and_then(Value::as_str))
        })
        .map_or(Value::Null, |ms| serde_json::json!(ms))
}

fn twitch_stream_item(node: &Value, channel: &Value) -> Option<Value> {
    let login = twitch_login(channel)?;
    let (category, category_id) = twitch_game(node);
    Some(ext_value(vec![
        ("platform", Value::String("twitch".into())),
        ("id", Value::String(external_text(node, "id"))),
        (
            "url",
            Value::String(format!("https://www.twitch.tv/{login}")),
        ),
        (
            "title",
            Value::String({
                let title = external_text(node, "title");
                if title.is_empty() {
                    external_text(channel, "displayName")
                } else {
                    title
                }
            }),
        ),
        (
            "author",
            Value::String(external_text(channel, "displayName")),
        ),
        ("channelId", Value::String(external_text(channel, "id"))),
        (
            "authorAvatar",
            Value::String(external_https(channel, "profileImageURL")),
        ),
        (
            "thumbnail",
            Value::String(external_https(node, "previewImageURL")),
        ),
        ("published", twitch_date(node, &["createdAt"])),
        ("viewCount", opt_count(external_count(node, "viewersCount"))),
        ("isLive", Value::Bool(true)),
        ("category", Value::String(category)),
        ("categoryId", Value::String(category_id)),
    ]))
}

fn twitch_video_item(node: &Value, channel: &Value) -> Option<Value> {
    let id = external_text(node, "id");
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (category, category_id) = twitch_game(node);
    Some(ext_value(vec![
        ("platform", Value::String("twitch".into())),
        ("id", Value::String(id.clone())),
        (
            "url",
            Value::String(format!("https://www.twitch.tv/videos/{id}")),
        ),
        (
            "title",
            Value::String({
                let title = external_text(node, "title");
                if title.is_empty() {
                    external_text(channel, "displayName")
                } else {
                    title
                }
            }),
        ),
        (
            "author",
            Value::String(external_text(channel, "displayName")),
        ),
        ("channelId", Value::String(external_text(channel, "id"))),
        (
            "authorAvatar",
            Value::String(external_https(channel, "profileImageURL")),
        ),
        (
            "thumbnail",
            Value::String(external_https(node, "previewThumbnailURL")),
        ),
        (
            "published",
            twitch_date(node, &["publishedAt", "createdAt"]),
        ),
        ("duration", opt_count(external_count(node, "lengthSeconds"))),
        ("viewCount", opt_count(external_count(node, "viewCount"))),
        ("category", Value::String(category)),
        ("categoryId", Value::String(category_id)),
    ]))
}

fn twitch_clip_item(node: &Value, channel: &Value) -> Option<Value> {
    let slug = external_text(node, "slug");
    let login = twitch_login(channel)?;
    if slug.is_empty() {
        return None;
    }
    let (category, category_id) = twitch_game(node);
    Some(ext_value(vec![
        ("platform", Value::String("twitch".into())),
        ("id", Value::String(slug.clone())),
        (
            "url",
            Value::String(format!("https://www.twitch.tv/{login}/clip/{slug}")),
        ),
        (
            "title",
            Value::String({
                let title = external_text(node, "title");
                if title.is_empty() {
                    external_text(channel, "displayName")
                } else {
                    title
                }
            }),
        ),
        (
            "author",
            Value::String(external_text(channel, "displayName")),
        ),
        ("channelId", Value::String(external_text(channel, "id"))),
        (
            "authorAvatar",
            Value::String(external_https(channel, "profileImageURL")),
        ),
        (
            "thumbnail",
            Value::String(external_https(node, "thumbnailURL")),
        ),
        ("published", twitch_date(node, &["createdAt"])),
        (
            "duration",
            opt_count(external_count(node, "durationSeconds")),
        ),
        ("viewCount", opt_count(external_count(node, "viewCount"))),
        ("category", Value::String(category)),
        ("categoryId", Value::String(category_id)),
    ]))
}

fn twitch_category_value(game: &Value) -> Option<Value> {
    let slug = external_text(game, "slug");
    if slug.is_empty() {
        return None;
    }
    Some(ext_value(vec![
        ("platform", Value::String("twitch".into())),
        ("id", Value::String(slug.clone())),
        (
            "name",
            Value::String({
                let name = external_text(game, "displayName");
                if name.is_empty() {
                    slug.clone()
                } else {
                    name
                }
            }),
        ),
        (
            "url",
            Value::String(format!("https://www.twitch.tv/directory/category/{slug}")),
        ),
        (
            "thumbnail",
            Value::String(external_https(game, "boxArtURL")),
        ),
        (
            "viewerCount",
            opt_count(external_count(game, "viewersCount")),
        ),
        (
            "followerCount",
            opt_count(external_count(game, "followersCount")),
        ),
        (
            "description",
            Value::String(external_text(game, "description")),
        ),
    ]))
}

fn gql_nodes(connection: Option<&Value>) -> Vec<Value> {
    connection
        .and_then(|connection| connection.get("edges"))
        .and_then(Value::as_array)
        .map(|edges| {
            edges
                .iter()
                .filter_map(|edge| edge.get("node").cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// Odysee JSON-RPC POST (`call` in `src/platforms/odysee.js`):
/// the public proxy needs no account token.
fn odysee_rpc_request(method: &str, params: Value) -> ExternalRequest {
    ExternalRequest::Post(InnertubeRequest {
        url: format!("{}?m={method}", opentubex_core::odysee::API_URL),
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body: serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }),
    })
}

/// The `result` of an Odysee answer; an RPC error or a missing
/// result is an error, like `call` in odysee.js.
fn odysee_result(doc: &Value) -> Result<&Value, String> {
    if let Some(error) = doc.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .map(|message| opentubex_core::platform_normalize::text(Some(message)))
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        return Err(format!("Odysee returned an error: {message}"));
    }
    doc.get("result")
        .filter(|result| result.is_object())
        .ok_or_else(|| "Odysee returned no result".to_owned())
}

fn odysee_claims(doc: &Value) -> Result<Vec<Value>, String> {
    Ok(odysee_result(doc)?
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// One channel tab's first page (`getChannelClaims` in
/// odysee.js), shared by the claim-ID plan and the reference
/// follow-up.
fn odysee_channel_page_request(channel_id: &str, tab: &str) -> ExternalRequest {
    use opentubex_core::odysee as od;
    let claim_type = od::channel_tab_claim_type(tab).unwrap_or("stream");
    let mut page = serde_json::json!({
        "channel_ids": [channel_id],
        "claim_type": [claim_type],
        "order_by": ["release_time"],
        "page": 1,
        "page_size": od::PAGE_SIZE,
    });
    if claim_type == "stream" {
        page["stream_types"] = serde_json::json!(od::STREAM_TYPES);
        page["has_source"] = serde_json::json!(true);
    }
    page["not_tags"] = serde_json::json!(od::excluded_tags(claim_type));
    odysee_rpc_request("claim_search", page)
}

/// The channel claim a `resolve` answer carries for one
/// reference (`getChannel` in odysee.js): unknown channels
/// have an error in place of the claim, and a claim that is
/// not a listable channel is no channel.
fn odysee_resolved_channel(doc: &Value, reference: &str) -> Result<Option<Value>, String> {
    let url = opentubex_core::odysee::reference_resolve_url(reference);
    let Some(claim) = odysee_result(doc)?.get(&url).cloned() else {
        return Ok(None);
    };
    Ok(odysee_channel_value(&claim).map(|_| claim))
}

/// The collection claim a playlist answer carries, when it is
/// a listable playlist (`parsePlaylist` in odysee.js).
fn odysee_playlist_claim(doc: &Value, id: &str) -> Result<Option<Value>, String> {
    let Some(claim) = odysee_claims(doc)?
        .into_iter()
        .find(|claim| external_text(claim, "claim_id") == id)
    else {
        return Ok(None);
    };
    Ok(odysee_playlist_value(&claim).map(|_| claim))
}

/// A collection's member claim IDs, in playlist order
/// (`claim.value.claims` filtered by `isClaimId` in
/// odysee.js).
fn odysee_playlist_member_ids(claim: &Value) -> Vec<String> {
    claim
        .get("value")
        .and_then(|value| value.get("claims"))
        .and_then(Value::as_array)
        .map(|claims| {
            claims
                .iter()
                .filter_map(Value::as_str)
                .filter(|id| opentubex_core::odysee::is_claim_id(id))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn odysee_tags(claim: &Value) -> Vec<String> {
    claim
        .get("value")
        .and_then(|value| value.get("tags"))
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn odysee_nested_https(claim: &Value, keys: &[&str]) -> String {
    let mut current = claim;
    for key in keys {
        match current.get(key) {
            Some(next) => current = next,
            None => return String::new(),
        }
    }
    opentubex_core::platform_normalize::https_url(current.as_str())
}

/// The signing channel of a claim (`author` in odysee.js): an
/// unnamed channel when it has no valid claim ID.
fn odysee_author(claim: &Value) -> (String, String, Option<String>) {
    let channel = claim.get("signing_channel").cloned().unwrap_or(Value::Null);
    let channel_id = external_text(&channel, "claim_id");
    if !opentubex_core::odysee::is_claim_id(&channel_id) {
        return (String::new(), String::new(), None);
    }
    let title = channel
        .get("value")
        .map(|value| external_text(value, "title"))
        .unwrap_or_default();
    let author =
        opentubex_core::odysee::author_name(&title, channel.get("name").and_then(Value::as_str));
    let avatar = odysee_nested_https(&channel, &["value", "thumbnail", "url"]);
    (author, channel_id, (!avatar.is_empty()).then_some(avatar))
}

fn odysee_channel_value(claim: &Value) -> Option<Value> {
    use opentubex_core::odysee as od;
    let name = claim.get("name").and_then(Value::as_str)?;
    if !od::is_channel_claim(
        claim.get("value_type").and_then(Value::as_str),
        claim.get("claim_id").and_then(Value::as_str),
        Some(name),
    ) {
        return None;
    }
    let url = od::web_url(
        claim.get("canonical_url").and_then(Value::as_str),
        Some(name),
        claim.get("claim_id").and_then(Value::as_str),
    );
    if url.is_empty() {
        return None;
    }
    let value = claim.get("value").cloned().unwrap_or(Value::Null);
    let avatar = odysee_nested_https(claim, &["value", "thumbnail", "url"]);
    let banner = odysee_nested_https(claim, &["value", "cover", "url"]);
    let description = external_text(&value, "description");
    let title = external_text(&value, "title");
    Some(ext_value(vec![
        ("platform", Value::String("odysee".into())),
        ("id", Value::String(external_text(claim, "claim_id"))),
        (
            "name",
            Value::String(if title.is_empty() {
                name[1..].to_owned()
            } else {
                title
            }),
        ),
        ("url", Value::String(url)),
        ("avatar", opt_text((!avatar.is_empty()).then_some(avatar))),
        ("banner", opt_text((!banner.is_empty()).then_some(banner))),
        (
            "description",
            opt_text((!description.is_empty()).then_some(description)),
        ),
    ]))
}

/// Release seconds from a claim field (`seconds` in odysee.js):
/// a digit string or a positive number.
fn odysee_seconds(value: Option<&Value>) -> Option<f64> {
    use opentubex_core::odysee as od;
    match value {
        Some(Value::String(text)) => od::seconds_from_string(text),
        Some(Value::Number(number)) => number.as_f64().and_then(od::seconds_from_number),
        _ => None,
    }
}

fn odysee_item_value(claim: &Value, now_ms: i64) -> Option<Value> {
    use opentubex_core::odysee as od;
    let content = if claim.get("value_type").and_then(Value::as_str) == Some("repost") {
        claim.get("reposted_claim")?
    } else {
        claim
    };
    let value = content.get("value")?;
    let tags = odysee_tags(content);
    let tag_refs: Vec<&str> = tags.iter().map(String::as_str).collect();
    let released = odysee_seconds(value.get("release_time"))
        .or_else(|| odysee_seconds(content.get("timestamp")));
    // `Number(value.fee?.amount) > 0`: a missing amount is NaN.
    let fee_amount = value
        .get("fee")
        .and_then(|fee| fee.get("amount"))
        .and_then(|amount| match amount {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        })
        .unwrap_or(f64::NAN);
    let upcoming = od::item_upcoming(
        od::ItemClaim {
            value_type: content.get("value_type").and_then(Value::as_str),
            claim_id: content.get("claim_id").and_then(Value::as_str),
            has_source: value.get("source").is_some_and(|source| !source.is_null()),
            stream_type: value.get("stream_type").and_then(Value::as_str),
            fee_amount,
            tags: &tag_refs,
            released_seconds: released,
        },
        now_ms as f64 / 1000.0,
    )?;
    let url = od::web_url(
        content.get("canonical_url").and_then(Value::as_str),
        content.get("name").and_then(Value::as_str),
        content.get("claim_id").and_then(Value::as_str),
    );
    if url.is_empty() {
        return None;
    }
    let (author, channel_id, author_avatar) = odysee_author(content);
    let duration = ["video", "audio"].iter().find_map(|kind| {
        value
            .get(kind)
            .and_then(|media| external_count(media, "duration"))
    });
    let title = external_text(value, "title");
    let is_audio = value.get("stream_type").and_then(Value::as_str) == Some("audio");
    Some(ext_value(vec![
        ("platform", Value::String("odysee".into())),
        ("id", Value::String(external_text(content, "claim_id"))),
        ("url", Value::String(url)),
        (
            "title",
            Value::String(if title.is_empty() {
                content
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            } else {
                title
            }),
        ),
        ("author", Value::String(author)),
        ("channelId", Value::String(channel_id)),
        ("authorAvatar", opt_text(author_avatar)),
        (
            "thumbnail",
            Value::String(odysee_nested_https(content, &["value", "thumbnail", "url"])),
        ),
        (
            "published",
            opt_count(released.map(|seconds| seconds * 1000.0)),
        ),
        ("duration", opt_count(duration)),
        (
            "isUpcoming",
            if upcoming {
                Value::Bool(true)
            } else {
                Value::Null
            },
        ),
        (
            "isAudio",
            if is_audio {
                Value::Bool(true)
            } else {
                Value::Null
            },
        ),
    ]))
}

fn odysee_playlist_value(claim: &Value) -> Option<Value> {
    use opentubex_core::odysee as od;
    let tags = odysee_tags(claim);
    let tag_refs: Vec<&str> = tags.iter().map(String::as_str).collect();
    if !od::is_playlist_claim(
        claim.get("value_type").and_then(Value::as_str),
        claim.get("claim_id").and_then(Value::as_str),
        &tag_refs,
    ) {
        return None;
    }
    let claim_id = external_text(claim, "claim_id");
    let value = claim.get("value").cloned().unwrap_or(Value::Null);
    let (author, channel_id, author_avatar) = odysee_author(claim);
    let title = external_text(&value, "title");
    Some(ext_value(vec![
        ("platform", Value::String("odysee".into())),
        ("id", Value::String(claim_id.clone())),
        ("url", Value::String(od::playlist_url(&claim_id))),
        (
            "title",
            Value::String(if title.is_empty() {
                external_text(claim, "name")
            } else {
                title
            }),
        ),
        ("author", Value::String(author)),
        ("channelId", Value::String(channel_id)),
        ("authorAvatar", opt_text(author_avatar)),
        (
            "thumbnail",
            Value::String(odysee_nested_https(claim, &["value", "thumbnail", "url"])),
        ),
        (
            "itemCount",
            serde_json::json!(value
                .get("claims")
                .and_then(Value::as_array)
                .map_or(0, Vec::len)),
        ),
    ]))
}

/// SoundCloud api-v2 answers (`parseUser`/`parseTrack`/
/// `parsePlaylist` in soundcloud.js). IDs are numbers in its
/// JSON; page addresses must be SoundCloud's own.
fn soundcloud_id(value: Option<&Value>) -> String {
    use opentubex_core::soundcloud_path as sc;
    match value {
        Some(Value::Number(number)) => number
            .as_f64()
            .map_or_else(String::new, sc::id_string_number),
        Some(Value::String(text)) => sc::id_string(text).to_owned(),
        _ => String::new(),
    }
}

fn soundcloud_url(doc: &Value, key: &str) -> String {
    let url = external_https(doc, key);
    if url == "https://soundcloud.com" || url.starts_with("https://soundcloud.com/") {
        url
    } else {
        String::new()
    }
}

fn soundcloud_image(doc: &Value, key: &str) -> String {
    opentubex_core::soundcloud_path::image(&external_https(doc, key))
}

fn soundcloud_private(doc: &Value) -> bool {
    opentubex_core::soundcloud_path::is_private(
        doc.get("public").and_then(Value::as_bool),
        doc.get("sharing").and_then(Value::as_str),
    )
}

fn soundcloud_user(doc: &Value) -> Option<Value> {
    let id = soundcloud_id(doc.get("id"));
    let url = soundcloud_url(doc, "permalink_url");
    if external_text(doc, "kind") != "user" || id.is_empty() || url.is_empty() {
        return None;
    }
    let banner = doc
        .get("visuals")
        .and_then(|visuals| visuals.get("visuals"))
        .and_then(Value::as_array)
        .and_then(|visuals| visuals.first())
        .map(|visual| external_https(visual, "visual_url"))
        .unwrap_or_default();
    let name = {
        let name = external_text(doc, "username");
        if name.is_empty() {
            let permalink = external_text(doc, "permalink");
            if permalink.is_empty() {
                id.clone()
            } else {
                permalink
            }
        } else {
            name
        }
    };
    Some(ext_value(vec![
        ("platform", Value::String("soundcloud".into())),
        ("id", Value::String(id)),
        ("name", Value::String(name)),
        ("url", Value::String(url)),
        ("avatar", Value::String(soundcloud_image(doc, "avatar_url"))),
        ("banner", Value::String(banner)),
        (
            "description",
            Value::String(external_text(doc, "description")),
        ),
        (
            "followerCount",
            opt_count(external_count(doc, "followers_count")),
        ),
    ]))
}

fn soundcloud_track(doc: &Value) -> Option<Value> {
    let id = soundcloud_id(doc.get("id"));
    let url = soundcloud_url(doc, "permalink_url");
    if external_text(doc, "kind") != "track"
        || id.is_empty()
        || url.is_empty()
        || soundcloud_private(doc)
    {
        return None;
    }
    let user = doc.get("user").cloned().unwrap_or(Value::Null);
    let author = external_text(&user, "username");
    let avatar = soundcloud_image(&user, "avatar_url");
    let thumbnail = {
        let artwork = soundcloud_image(doc, "artwork_url");
        if artwork.is_empty() {
            avatar.clone()
        } else {
            artwork
        }
    };
    let published = ["display_date", "created_at"].iter().find_map(|key| {
        opentubex_core::platform_normalize::date_timestamp(doc.get(key).and_then(Value::as_str))
    });
    Some(ext_value(vec![
        ("platform", Value::String("soundcloud".into())),
        ("id", Value::String(id)),
        ("url", Value::String(url)),
        (
            "title",
            Value::String({
                let title = external_text(doc, "title");
                if title.is_empty() {
                    author.clone()
                } else {
                    title
                }
            }),
        ),
        ("author", Value::String(author)),
        (
            "channelId",
            Value::String({
                let channel = soundcloud_id(user.get("id"));
                if channel.is_empty() {
                    soundcloud_id(doc.get("user_id"))
                } else {
                    channel
                }
            }),
        ),
        ("authorAvatar", Value::String(avatar)),
        ("thumbnail", Value::String(thumbnail)),
        (
            "published",
            published.map_or(Value::Null, |ms| serde_json::json!(ms)),
        ),
        (
            "duration",
            opt_count(external_count(doc, "duration").map(|ms| (ms / 1000.0).round())),
        ),
        (
            "viewCount",
            opt_count(external_count(doc, "playback_count")),
        ),
        ("isAudio", Value::Bool(true)),
    ]))
}

fn soundcloud_playlist(doc: &Value) -> Option<Value> {
    let id = soundcloud_id(doc.get("id"));
    let url = soundcloud_url(doc, "permalink_url");
    if external_text(doc, "kind") != "playlist"
        || id.is_empty()
        || url.is_empty()
        || soundcloud_private(doc)
    {
        return None;
    }
    let user = doc.get("user").cloned().unwrap_or(Value::Null);
    let avatar = soundcloud_image(&user, "avatar_url");
    let thumbnail = {
        let artwork = soundcloud_image(doc, "artwork_url");
        if !artwork.is_empty() {
            artwork
        } else {
            // Like SoundCloud, sets without artwork show the
            // artwork of their first track that has one.
            let track_artwork = doc
                .get("tracks")
                .and_then(Value::as_array)
                .and_then(|tracks| {
                    tracks
                        .iter()
                        .map(|track| soundcloud_image(track, "artwork_url"))
                        .find(|artwork| !artwork.is_empty())
                })
                .unwrap_or_default();
            if track_artwork.is_empty() {
                avatar.clone()
            } else {
                track_artwork
            }
        }
    };
    Some(ext_value(vec![
        ("platform", Value::String("soundcloud".into())),
        ("id", Value::String(id.clone())),
        ("url", Value::String(url)),
        (
            "title",
            Value::String({
                let title = external_text(doc, "title");
                if title.is_empty() {
                    let permalink = external_text(doc, "permalink");
                    if permalink.is_empty() {
                        id
                    } else {
                        permalink
                    }
                } else {
                    title
                }
            }),
        ),
        ("author", Value::String(external_text(&user, "username"))),
        (
            "channelId",
            Value::String({
                let channel = soundcloud_id(user.get("id"));
                if channel.is_empty() {
                    soundcloud_id(doc.get("user_id"))
                } else {
                    channel
                }
            }),
        ),
        ("authorAvatar", Value::String(avatar)),
        ("thumbnail", Value::String(thumbnail)),
        ("itemCount", opt_count(external_count(doc, "track_count"))),
    ]))
}

/// One page of a SoundCloud list (`listPage`'s collection):
/// tracks as items, playlists flattened to the row shape the
/// channel screen lists, like Dailymotion's.
fn soundcloud_collection(doc: &Value) -> Vec<Value> {
    doc.get("collection")
        .and_then(Value::as_array)
        .map(|collection| {
            collection
                .iter()
                .filter_map(|entry| match external_text(entry, "kind").as_str() {
                    "track" => soundcloud_track(entry),
                    "playlist" => soundcloud_playlist(entry).map(|playlist| {
                        ext_value(vec![
                            ("platform", Value::String("soundcloud".into())),
                            ("id", playlist["id"].clone()),
                            ("url", playlist["url"].clone()),
                            ("title", playlist["title"].clone()),
                            ("author", playlist["author"].clone()),
                            ("channelId", playlist["channelId"].clone()),
                            ("thumbnail", playlist["thumbnail"].clone()),
                        ])
                    }),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Rumble channel pages (`parseChannelPage`/`parseChannelVideos`
/// in rumble.js): the header is HTML, the video list is JSON in
/// `rum-videos-grid` scripts. The page arrives as a JSON string
/// document, which is how a shell text fetch hands it over.
fn rumble_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find(name) {
        let at = search_from + found;
        search_from = at + name.len();
        if at == 0 || !tag.as_bytes()[at - 1].is_ascii_whitespace() {
            continue;
        }
        let rest = tag[at + name.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let value = if let Some(stripped) = rest.strip_prefix('"') {
            stripped.split('"').next().unwrap_or("")
        } else if let Some(stripped) = rest.strip_prefix('\'') {
            stripped.split('\'').next().unwrap_or("")
        } else {
            rest.split(|ch: char| ch.is_whitespace() || "\"'=<>`".contains(ch))
                .next()
                .unwrap_or("")
        };
        return Some(opentubex_core::platform_normalize::decode_entities(value));
    }
    None
}

/// The opening tags of one element kind in a fragment, in order.
fn rumble_tags<'a>(html: &'a str, tag_name: &str) -> Vec<&'a str> {
    let lower = html.to_ascii_lowercase();
    let needle = format!("<{tag_name}");
    let mut tags = Vec::new();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find(&needle) {
        let at = search_from + found;
        let after = at + needle.len();
        search_from = after;
        if html[after..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
        {
            continue;
        }
        if let Some(end) = html[at..].find('>') {
            tags.push(&html[at..at + end + 1]);
            search_from = at + end + 1;
        }
    }
    tags
}

fn rumble_class_tag<'a>(html: &'a str, tag_name: &str, class: &str) -> Option<&'a str> {
    rumble_tags(html, tag_name).into_iter().find(|tag| {
        opentubex_core::rumble_parse_helpers::has_class(rumble_attr(tag, "class").as_deref(), class)
    })
}

/// The text of an HTML fragment: icons and scripts go first,
/// since their titles aren't part of names (`text` in rumble.js).
fn rumble_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut kept = String::new();
    let mut rest = html;
    let mut rest_lower = lower.as_str();
    loop {
        let skip = ["<svg", "<script", "<style"]
            .iter()
            .filter_map(|open| rest_lower.find(open).map(|at| (at, &open[1..])))
            .min_by_key(|(at, _)| *at);
        let Some((at, name)) = skip else {
            kept.push_str(rest);
            break;
        };
        kept.push_str(&rest[..at]);
        let close = format!("</{name}");
        match rest_lower[at..].find(&close) {
            Some(end) => {
                let after = at + end + close.len();
                let after = rest[after..]
                    .find('>')
                    .map_or(rest.len(), |gt| after + gt + 1);
                rest = &rest[after..];
                rest_lower = &rest_lower[after..];
            }
            None => break,
        }
    }
    let mut text = String::new();
    let mut in_tag = false;
    for ch in kept.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    opentubex_core::platform_normalize::decode_entities(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn rumble_image(value: Option<&str>) -> String {
    let url = opentubex_core::platform_normalize::https_url(value);
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .unwrap_or("");
    if opentubex_core::rumble_parse_helpers::is_image_host(host) {
        url
    } else {
        String::new()
    }
}

/// One listed video (`parseListedVideo` in rumble.js).
fn rumble_listed_video(
    video: &Value,
    channel_id: &str,
    channel_name: &str,
    now_ms: i64,
) -> Option<Value> {
    use opentubex_core::rumble_parse_helpers as rum;
    if video
        .get("object_type")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind != "video")
    {
        return None;
    }
    let (id, url) = rum::parse_video_link(video.get("url").and_then(Value::as_str))
        .or_else(|| rum::parse_video_link(video.get("relative_url").and_then(Value::as_str)))?;
    let by = video.get("by").cloned().unwrap_or(Value::Null);
    let by_id = rum::channel_id_from_link(
        rum::non_empty(by.get("url").and_then(Value::as_str))
            .or_else(|| rum::non_empty(by.get("relative_url").and_then(Value::as_str))),
    );
    let own = by_id
        .as_deref()
        .is_none_or(|by_id| by_id.eq_ignore_ascii_case(channel_id));
    let status = video.get("livestream_status").and_then(Value::as_i64);
    let is_live = status == Some(rum::LIVE_STATUS_LIVE);
    let scheduled = ["live_datetime", "upload_date"].iter().find_map(|key| {
        opentubex_core::platform_normalize::date_timestamp(video.get(key).and_then(Value::as_str))
    });
    let is_upcoming = !is_live
        && status == Some(rum::LIVE_STATUS_UPCOMING)
        && scheduled.is_some_and(|at| at > now_ms);
    let published = if is_upcoming {
        scheduled
    } else {
        opentubex_core::platform_normalize::date_timestamp(
            video.get("upload_date").and_then(Value::as_str),
        )
    };
    let by_name = rum::non_empty(by.get("name").and_then(Value::as_str))
        .unwrap_or("")
        .to_owned();
    Some(ext_value(vec![
        ("platform", Value::String("rumble".into())),
        ("id", Value::String(id.clone())),
        ("url", Value::String(url)),
        (
            "title",
            Value::String(
                rum::non_empty(video.get("title").and_then(Value::as_str))
                    .map_or(id, str::to_owned),
            ),
        ),
        (
            "author",
            Value::String(if own && !channel_name.is_empty() {
                channel_name.to_owned()
            } else {
                by_name
            }),
        ),
        (
            "channelId",
            Value::String(if own {
                channel_id.to_owned()
            } else {
                by_id.unwrap_or_default()
            }),
        ),
        (
            "thumbnail",
            Value::String(rumble_image(video.get("thumb").and_then(Value::as_str))),
        ),
        (
            "published",
            published.map_or(Value::Null, |ms| serde_json::json!(ms)),
        ),
        (
            "duration",
            if is_live || is_upcoming {
                Value::Null
            } else {
                opt_count(external_count(video, "duration").filter(|seconds| *seconds > 0.0))
            },
        ),
        (
            "viewCount",
            opt_count(external_count(
                video,
                if is_live { "watching_now" } else { "views" },
            )),
        ),
        (
            "isLive",
            if is_live {
                Value::Bool(true)
            } else {
                Value::Null
            },
        ),
        (
            "isUpcoming",
            if is_upcoming {
                Value::Bool(true)
            } else {
                Value::Null
            },
        ),
    ]))
}

fn rumble_channel_document(html: &str, id: &str, now_ms: i64) -> Result<Value, String> {
    use opentubex_core::rumble_parse_helpers as rum;
    // Rumble redirects channel addresses in other letter case to
    // the canonical one, so the ID takes its case.
    let canonical = rumble_tags(html, "link")
        .into_iter()
        .find(|tag| {
            rumble_attr(tag, "rel").is_some_and(|rel| rel.eq_ignore_ascii_case("canonical"))
        })
        .and_then(|tag| rum::channel_id_from_link(rumble_attr(tag, "href").as_deref()));
    let channel_id = match canonical {
        Some(canonical) if canonical.eq_ignore_ascii_case(id) => canonical,
        _ => id.to_owned(),
    };
    let lower = html.to_ascii_lowercase();
    let header = match lower.find("channel-header--container") {
        Some(at) => {
            let start = html[..at].rfind('<').unwrap_or(at);
            let end = lower[start..]
                .find("<section")
                .map_or(html.len().min(start + 30_000), |end| start + end);
            &html[start..end]
        }
        None => "",
    };
    let name = {
        let heading = rumble_tags(header, "h1").first().and_then(|tag| {
            let start = header.find(tag)? + tag.len();
            let end = header[start..].to_ascii_lowercase().find("</h1")? + start;
            Some(rumble_text(&header[start..end]))
        });
        match heading {
            Some(name) if !name.is_empty() => name,
            _ => channel_id
                .split('/')
                .nth(1)
                .unwrap_or(&channel_id)
                .to_owned(),
        }
    };
    let avatar = rumble_class_tag(header, "img", "channel-header--img")
        .and_then(|tag| rumble_attr(tag, "src"))
        .map(|src| rumble_image(Some(&src)))
        .unwrap_or_default();
    let banner = rumble_class_tag(header, "img", "channel-header--backsplash-img")
        .and_then(|tag| rumble_attr(tag, "src"))
        .map(|src| rumble_image(Some(&src)))
        .unwrap_or_default();
    let follower_count = {
        let text = rumble_text(header).to_ascii_lowercase();
        text.find("follower").and_then(|at| {
            text[..at]
                .split_whitespace()
                .next_back()
                .and_then(|count| rum::parse_count(Some(count)))
        })
    };
    let channel = ext_value(vec![
        ("platform", Value::String("rumble".into())),
        ("id", Value::String(channel_id.clone())),
        ("name", Value::String(name.clone())),
        (
            "url",
            Value::String(format!("{}/{channel_id}", rum::ORIGIN)),
        ),
        ("avatar", Value::String(avatar)),
        ("banner", Value::String(banner)),
        (
            "followerCount",
            follower_count.map_or(Value::Null, |count| serde_json::json!(count)),
        ),
    ]);

    // The videos are in JSON for the page's video grids; a page
    // without a readable grid is an error, unless it shows an
    // empty channel, so a changed page doesn't empty channels.
    let mut items: Vec<Value> = Vec::new();
    let mut read_grids = 0;
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find("<rum-videos-grid") {
        let at = search_from + found;
        search_from = at + 1;
        // The grid's JSON script follows its opening tag, as in
        // the JS module's pattern; other scripts aren't grids.
        let Some(tag_end) = html[at..].find('>') else {
            break;
        };
        let script = at + tag_end + 1;
        let script = script + (html[script..].len() - html[script..].trim_start().len());
        if !lower[script..].starts_with("<script") {
            continue;
        }
        let Some(open_end) = html[script..].find('>') else {
            break;
        };
        let start = script + open_end + 1;
        let Some(end) = lower[start..].find("</script") else {
            break;
        };
        search_from = start + end;
        let Ok(grid) = serde_json::from_str::<Value>(html[start..start + end].trim()) else {
            continue;
        };
        let Some(videos) = grid.get("items").and_then(Value::as_array) else {
            continue;
        };
        read_grids += 1;
        for video in videos {
            if let Some(item) = rumble_listed_video(video, &channel_id, &name, now_ms) {
                if !items.iter().any(|kept| kept["id"] == item["id"]) {
                    items.push(item);
                }
            }
        }
    }
    if read_grids == 0 {
        let empty = lower
            .find("channel-listing__container")
            .and_then(|at| {
                let start = html[at..].find('>')? + at + 1;
                let end = lower[start..].find("</section")? + start;
                Some(rumble_text(&html[start..end]))
            })
            .is_some_and(|notice| {
                matches!(
                    notice.as_str(),
                    "No videos found"
                        | "Keine Videos gefunden"
                        | "No se han encontrado vídeos"
                        | "Aucune vidéo trouvée"
                        | "Nenhum vídeo encontrado"
                )
            });
        if !empty {
            return Err("The Rumble channel page has no videos it can read".to_owned());
        }
    }
    Ok(serde_json::json!({ "channel": channel, "items": items }))
}

/// MD5 hex digest, for Bilibili's app API signing (`appUrl` in
/// bilibili.js signs with the app's public key and secret; no
/// account token). The plan has no clock, so `ts` is fixed: the
/// app API accepts old timestamps (verified live 23 Dec 2026
/// with this value), and a rejection would surface as its error
/// code instead of an empty page.
fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut message = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in message.chunks_exact(64) {
        let word = |index: usize| {
            u32::from_le_bytes([
                chunk[index * 4],
                chunk[index * 4 + 1],
                chunk[index * 4 + 2],
                chunk[index * 4 + 3],
            ])
        };
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(word(g));
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(sum.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .fold(String::new(), |mut hex, byte| {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn bilibili_space_url(id: &str) -> String {
    // Sorted parameters, signed with the app secret, exactly as
    // `appUrl('/x/v2/space', ...)` in bilibili.js builds them.
    let query = format!(
        "appkey=1d8b6e7d45233436&build=7000000&mobi_app=android&platform=android&ps={}&ts=1700000000&vmid={id}",
        opentubex_core::bilibili::PAGE_SIZE
    );
    let sign = md5_hex(format!("{query}560c52ccd288fed045859ed18bffd973").as_bytes());
    format!(
        "{}/x/v2/space?{query}&sign={sign}",
        opentubex_core::bilibili::APP_API_URL
    )
}

/// The `data` of a Bilibili answer (`request` in bilibili.js,
/// without its retries): not-found codes are `None`, risk
/// control and other codes are errors, never an empty page.
fn bilibili_data(doc: &Value) -> Result<Option<Value>, String> {
    let Some(code) = doc.get("code").and_then(Value::as_i64) else {
        return Ok(None);
    };
    match code {
        0 => Ok(doc.get("data").filter(|data| !data.is_null()).cloned()),
        -404 | 147002 => Ok(None),
        -352 | -412 => Err("Bilibili's risk control rejected the request".to_owned()),
        other => Err(format!("Bilibili returned code {other}")),
    }
}

fn bilibili_mid(value: Option<&Value>) -> String {
    use opentubex_core::bilibili as bili;
    match value {
        Some(Value::Number(number)) => bili::mid_from_number(number.as_f64()),
        Some(Value::String(text)) => bili::mid_from_str(Some(text)).to_owned(),
        _ => String::new(),
    }
}

/// A channel from the app API's space answer (`parseSpace`).
fn bilibili_channel(data: &Value, id: &str) -> Option<Value> {
    use opentubex_core::bilibili as bili;
    let card = data.get("card")?;
    if bilibili_mid(card.get("mid")) != id {
        return None;
    }
    let name = external_text(card, "name");
    Some(ext_value(vec![
        ("platform", Value::String("bilibili".into())),
        ("id", Value::String(id.to_owned())),
        (
            "name",
            Value::String(if name.is_empty() { id.to_owned() } else { name }),
        ),
        ("url", Value::String(bili::channel_url(id))),
        (
            "avatar",
            Value::String(bili::image_url(
                card.get("face").and_then(Value::as_str),
                bili::AVATAR_SIZE,
            )),
        ),
        ("description", Value::String(external_text(card, "sign"))),
        ("followerCount", opt_count(external_count(card, "fans"))),
    ]))
}

fn bilibili_video_value(item: opentubex_core::bilibili::VideoItem) -> Value {
    ext_value(vec![
        ("platform", Value::String("bilibili".into())),
        ("id", Value::String(item.id)),
        ("url", Value::String(item.url)),
        ("title", Value::String(item.title)),
        ("author", Value::String(item.author)),
        ("channelId", Value::String(item.channel_id)),
        ("authorAvatar", opt_text(item.author_avatar)),
        ("thumbnail", Value::String(item.thumbnail)),
        ("published", opt_count(item.published_ms)),
        ("duration", opt_count(item.duration_seconds)),
        ("viewCount", opt_count(item.view_count)),
    ])
}

/// The live stream in a live-status answer, while it is live
/// (`liveItem` in bilibili.js). A failed lookup is no stream,
/// like `channelLive`, and doesn't fail the channel page.
fn bilibili_live(doc: &Value, id: &str) -> Option<Value> {
    use opentubex_core::bilibili as bili;
    let data = bilibili_data(doc).ok()??;
    let room = data
        .as_object()?
        .values()
        .find(|room| bilibili_mid(room.get("uid")) == id)?;
    let item = bili::live_item(&bili::LiveFields {
        live_status: room.get("live_status").and_then(Value::as_f64),
        room_id: room.get("room_id").and_then(Value::as_f64),
        uid_text: room.get("uid").and_then(Value::as_str),
        uid_number: room.get("uid").and_then(Value::as_f64),
        uname: room.get("uname").and_then(Value::as_str),
        title: room.get("title").and_then(Value::as_str),
        live_time: room.get("live_time").and_then(Value::as_f64),
        cover_from_user: room.get("cover_from_user").and_then(Value::as_str),
        keyframe: room.get("keyframe").and_then(Value::as_str),
        face: room.get("face").and_then(Value::as_str),
        area_name: room.get("area_v2_name").and_then(Value::as_str),
    })?;
    Some(ext_value(vec![
        ("platform", Value::String("bilibili".into())),
        ("id", Value::String(item.id)),
        ("url", Value::String(item.url)),
        ("title", Value::String(item.title)),
        ("author", Value::String(item.author)),
        ("channelId", Value::String(item.channel_id)),
        ("authorAvatar", opt_text(item.author_avatar)),
        ("thumbnail", Value::String(item.thumbnail)),
        ("published", opt_count(item.published_ms)),
        ("isLive", Value::Bool(true)),
        ("category", opt_text(item.category)),
    ]))
}

/// One collection or series in a channel's list (`playlistResult`
/// in bilibili.js), flattened to the row shape like Dailymotion's.
fn bilibili_playlist_row(
    meta: &Value,
    kind: &str,
    channel: &Value,
    cover: Option<&str>,
) -> Option<Value> {
    use opentubex_core::bilibili as bili;
    let id = bilibili_mid(meta.get(if kind == "season" {
        "season_id"
    } else {
        "series_id"
    }));
    if id.is_empty() {
        return None;
    }
    let channel_id = external_text(channel, "id");
    let title = {
        let title = external_text(meta, "title");
        if title.is_empty() {
            external_text(meta, "name")
        } else {
            title
        }
    };
    Some(ext_value(vec![
        ("platform", Value::String("bilibili".into())),
        ("id", Value::String(format!("{kind}:{id}"))),
        (
            "url",
            Value::String(format!(
                "{}/{channel_id}/lists/{id}?type={kind}",
                bili::SPACE_URL
            )),
        ),
        ("title", Value::String(title)),
        ("author", Value::String(external_text(channel, "name"))),
        ("channelId", Value::String(channel_id)),
        (
            "thumbnail",
            Value::String(bili::image_url(
                meta.get("cover").and_then(Value::as_str).or(cover),
                bili::THUMBNAIL_SIZE,
            )),
        ),
    ]))
}

/// Fold Twitch home/search answers into `{items, categories,
/// continuation}`: home streams page by their connection
/// cursor (`nextCursor` in twitch.js) and carry the top
/// categories on the first page only, so a next page
/// (`next_page`) folds the streams answer alone and answers
/// no categories; search VODs page by their section cursor,
/// which keeps coming at the end, so only a full page (20)
/// mints a continuation, like `search` in twitch.js. A list
/// that failed inside the answer is an error, never an
/// empty page.
fn twitch_home_search_document(
    query: &str,
    docs: &[Value],
    next_page: bool,
) -> Result<Value, String> {
    let doc = |index: usize| docs.get(index).cloned().unwrap_or(Value::Null);
    if !query.trim().is_empty() {
        let data = twitch_data(&doc(0))?.clone();
        let section = data
            .get("searchFor")
            .and_then(|search| search.get("videos"))
            .cloned()
            .unwrap_or(Value::Null);
        let found = section
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| "Twitch returned no search results".to_owned())?;
        let items: Vec<Value> = found
            .iter()
            .filter_map(|node| {
                let owner = node.get("owner").cloned().unwrap_or(Value::Null);
                twitch_video_item(node, &owner)
            })
            .collect();
        let continuation = section
            .get("cursor")
            .and_then(Value::as_str)
            .filter(|cursor| found.len() >= 20 && twitch_cursor_valid(cursor))
            .map(str::to_owned);
        return Ok(serde_json::json!({
            "items": items, "categories": [], "continuation": continuation,
        }));
    }
    let streams = twitch_data(&doc(0))?.clone();
    if streams
        .get("streams")
        .and_then(|list| list.get("edges"))
        .is_none()
    {
        return Err("Twitch returned no streams".to_owned());
    }
    let items: Vec<Value> = gql_nodes(streams.get("streams"))
        .iter()
        .filter_map(|node| {
            let owner = node.get("broadcaster").cloned().unwrap_or(Value::Null);
            twitch_stream_item(node, &owner)
        })
        .collect();
    let continuation = twitch_next_cursor(streams.get("streams"));
    let categories: Vec<Value> = if next_page {
        Vec::new()
    } else {
        let games = twitch_data(&doc(1))?.clone();
        if games
            .get("games")
            .and_then(|list| list.get("edges"))
            .is_none()
        {
            return Err("Twitch returned no categories".to_owned());
        }
        gql_nodes(games.get("games"))
            .iter()
            .filter_map(twitch_category_value)
            .collect()
    };
    Ok(serde_json::json!({
        "items": items, "categories": categories, "continuation": continuation,
    }))
}

/// Folds the answers of [`external_fetch_requests`] into one
/// platform document (`{channel|playlist|category, items,
/// categories}`) the external screens render. A missing channel,
/// playlist, or category is an error naming it, never an empty
/// page; a list that failed inside Twitch's answer errors too,
/// like twitch.js, so Retry can load it again.
pub fn external_document(
    target: &ExternalTarget,
    docs: &[Value],
    now_ms: i64,
) -> Result<Value, String> {
    let doc = |index: usize| docs.get(index).cloned().unwrap_or(Value::Null);
    match target {
        ExternalTarget::Media { .. } => Ok(serde_json::json!({ "items": [] })),
        ExternalTarget::Channel { platform, id, tab } => {
            let tab = tab.as_deref().unwrap_or(match platform.as_str() {
                "soundcloud" => "tracks",
                _ => "videos",
            });
            match platform.as_str() {
                "mediaccc" => {
                    let (channel, items) =
                        crate::screens::external::mediaccc_conference_from_value(&doc(0))
                            .ok_or_else(|| {
                                format!("media.ccc.de returned no conference \"{id}\".")
                            })?;
                    Ok(serde_json::json!({
                        "channel": {
                            "platform": channel.platform, "id": channel.id,
                            "name": channel.name, "url": channel.url,
                            "avatar": channel.avatar,
                            "description": channel.description,
                        },
                        "items": items.iter().map(|item| serde_json::json!({
                            "platform": item.platform, "id": item.id, "url": item.url,
                            "title": item.title, "author": item.author,
                            "channelId": item.channel_id, "thumbnail": item.thumbnail,
                            "published": item.published, "duration": item.duration,
                            "viewCount": item.view_count, "isLive": item.is_live,
                        })).collect::<Vec<_>>(),
                    }))
                }
                "dailymotion" => {
                    use opentubex_core::dailymotion as dm;
                    let user = doc(0);
                    let channel = dm::parse_user(Some(&dm::UserData {
                        id: user.get("id").and_then(Value::as_str),
                        username: user.get("username").and_then(Value::as_str),
                        screenname: user.get("screenname").and_then(Value::as_str),
                        avatar_360_url: user.get("avatar_360_url").and_then(Value::as_str),
                        cover_url: user.get("cover_url").and_then(Value::as_str),
                        description: user.get("description").and_then(Value::as_str),
                        followers_total: user.get("followers_total").and_then(Value::as_f64),
                        status: match user.get("status") {
                            None => None,
                            Some(value) => Some(value.as_str().unwrap_or("")),
                        },
                    }))
                    .ok_or_else(|| format!("Dailymotion returned no user \"{id}\"."))?;
                    let items: Vec<Value> = dailymotion_list(&doc(1))
                        .iter()
                        .filter_map(|entry| {
                            if tab == "playlists" {
                                dailymotion_playlist_item(entry)
                            } else {
                                dailymotion_item(entry, now_ms)
                            }
                        })
                        .collect();
                    Ok(serde_json::json!({
                        "channel": ext_value(vec![
                            ("platform", Value::String("dailymotion".into())),
                            ("id", Value::String(channel.id)),
                            ("name", Value::String(channel.name)),
                            ("url", Value::String(channel.url)),
                            ("avatar", opt_text(channel.avatar)),
                            ("banner", opt_text(channel.banner)),
                            ("description", opt_text(channel.description)),
                            ("followerCount", opt_count(channel.follower_count)),
                        ]),
                        "items": items,
                    }))
                }
                "peertube" => {
                    let (name, host) = peertube_split(id, false)
                        .ok_or_else(|| format!("\"{id}\" is not a PeerTube channel."))?;
                    let channel_doc = doc(0);
                    if !channel_doc.is_object() {
                        return Err(format!("PeerTube returned no channel \"{id}\"."));
                    }
                    let channel = ext_value(vec![
                        ("platform", Value::String("peertube".into())),
                        ("id", Value::String(id.clone())),
                        (
                            "name",
                            Value::String({
                                let name_text = external_text(&channel_doc, "displayName");
                                if name_text.is_empty() {
                                    name
                                } else {
                                    name_text
                                }
                            }),
                        ),
                        (
                            "url",
                            Value::String({
                                let url = external_https(&channel_doc, "url");
                                if url.is_empty() {
                                    format!(
                                        "https://{host}/c/{}",
                                        percent_encode(id.split('@').next().unwrap_or(id))
                                    )
                                } else {
                                    url
                                }
                            }),
                        ),
                        ("avatar", Value::String(peertube_image(&channel_doc, &host))),
                        (
                            "description",
                            Value::String(external_text(&channel_doc, "description")),
                        ),
                        (
                            "followerCount",
                            opt_count(external_count(&channel_doc, "followersCount")),
                        ),
                    ]);
                    let items: Vec<Value> = peertube_list(&doc(1))
                        .iter()
                        .filter_map(|entry| {
                            if tab == "playlists" {
                                let opened =
                                    format!("{}@{host}", external_text(entry, "shortUUID"));
                                peertube_playlist_value(entry, &host, &opened).map(|playlist| {
                                    ext_value(vec![
                                        ("platform", Value::String("peertube".into())),
                                        ("id", playlist["id"].clone()),
                                        ("url", playlist["url"].clone()),
                                        ("title", playlist["title"].clone()),
                                        ("author", playlist["author"].clone()),
                                        ("channelId", playlist["channelId"].clone()),
                                        ("thumbnail", playlist["thumbnail"].clone()),
                                    ])
                                })
                            } else {
                                peertube_item(entry, &host)
                            }
                        })
                        .collect();
                    Ok(serde_json::json!({ "channel": channel, "items": items }))
                }
                "twitch" => {
                    let data = twitch_data(&doc(0))?.clone();
                    let user = data.get("user").cloned().unwrap_or(Value::Null);
                    let channel = twitch_channel_value(&user)
                        .ok_or_else(|| format!("Twitch returned no channel \"{id}\"."))?;
                    let field = if tab == "clips" { "clips" } else { "videos" };
                    if user.get(field).and_then(|list| list.get("edges")).is_none() {
                        return Err(format!("Twitch returned no {field}"));
                    }
                    let mut items = Vec::new();
                    if tab != "clips" {
                        if let Some(stream) = user.get("stream").filter(|s| !s.is_null()) {
                            let archive = stream
                                .get("archiveVideo")
                                .and_then(|video| video.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            if let Some(item) = twitch_stream_item(stream, &user) {
                                items.push(item);
                            }
                            items.extend(
                                gql_nodes(user.get("videos"))
                                    .iter()
                                    .filter(|node| external_text(node, "id") != archive)
                                    .filter_map(|node| twitch_video_item(node, &user)),
                            );
                        } else {
                            items.extend(
                                gql_nodes(user.get("videos"))
                                    .iter()
                                    .filter_map(|node| twitch_video_item(node, &user)),
                            );
                        }
                    } else {
                        items.extend(
                            gql_nodes(user.get("clips"))
                                .iter()
                                .filter_map(|node| twitch_clip_item(node, &user)),
                        );
                    }
                    Ok(serde_json::json!({ "channel": channel, "items": items }))
                }
                "odysee" => {
                    // A claim ID's first answer is its
                    // claim_search; a reference's is the resolve
                    // answer, with the page as the follow-up.
                    let channel = if opentubex_core::odysee::is_claim_id(id) {
                        odysee_claims(&doc(0))?
                            .iter()
                            .find(|claim| external_text(claim, "claim_id") == *id)
                            .and_then(odysee_channel_value)
                    } else if let Some(reference) =
                        opentubex_core::odysee::parse_channel_reference(id)
                    {
                        odysee_resolved_channel(&doc(0), &reference)?
                            .as_ref()
                            .and_then(odysee_channel_value)
                    } else {
                        None
                    }
                    .ok_or_else(|| format!("Odysee returned no channel \"{id}\"."))?;
                    let items: Vec<Value> = odysee_claims(&doc(1))?
                        .iter()
                        .filter_map(|claim| {
                            if tab == "playlists" {
                                odysee_playlist_value(claim)
                            } else {
                                odysee_item_value(claim, now_ms)
                            }
                        })
                        .collect();
                    Ok(serde_json::json!({ "channel": channel, "items": items }))
                }
                "soundcloud" => {
                    let channel = soundcloud_user(&doc(0))
                        .ok_or_else(|| format!("SoundCloud returned no user \"{id}\"."))?;
                    if doc(1).get("collection").and_then(Value::as_array).is_none() {
                        return Err(format!("SoundCloud returned no {tab}"));
                    }
                    Ok(serde_json::json!({
                        "channel": channel,
                        "items": soundcloud_collection(&doc(1)),
                    }))
                }
                "rumble" => {
                    // A 404 page is `null` from the fetch layer, as
                    // `getChannelWithPage` in rumble.js answers
                    // null for a channel Rumble does not know.
                    let html = doc(0);
                    if html.is_null() {
                        return Err(format!("Rumble returned no channel \"{id}\"."));
                    }
                    let html = html
                        .as_str()
                        .ok_or_else(|| "Rumble returned no channel page it can read".to_owned())?;
                    rumble_channel_document(html, id, now_ms)
                }
                "bilibili" => {
                    use opentubex_core::bilibili as bili;
                    let data = bilibili_data(&doc(0))?
                        .ok_or_else(|| format!("Bilibili returned no user \"{id}\"."))?;
                    let channel = bilibili_channel(&data, id)
                        .ok_or_else(|| format!("Bilibili returned no user \"{id}\"."))?;
                    let items: Vec<Value> = if tab == "playlists" {
                        let lists = bilibili_data(&doc(1))?
                            .and_then(|data| data.get("items_lists").cloned())
                            .ok_or_else(|| "Bilibili returned no playlists".to_owned())?;
                        let seasons = lists
                            .get("seasons_list")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let series = lists
                            .get("series_list")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        seasons
                            .iter()
                            .filter_map(|entry| {
                                bilibili_playlist_row(entry.get("meta")?, "season", &channel, None)
                            })
                            .chain(series.iter().filter_map(|entry| {
                                let cover = entry
                                    .get("archives")
                                    .and_then(Value::as_array)
                                    .and_then(|archives| archives.first())
                                    .and_then(|archive| archive.get("pic"))
                                    .and_then(Value::as_str);
                                bilibili_playlist_row(entry.get("meta")?, "series", &channel, cover)
                            }))
                            .collect()
                    } else {
                        let author = external_text(&channel, "name");
                        let avatar = external_text(&channel, "avatar");
                        let mut items = Vec::new();
                        if let Some(live) = bilibili_live(&doc(1), id) {
                            items.push(live);
                        }
                        items.extend(
                            data.get("archive")
                                .and_then(|archive| archive.get("item"))
                                .and_then(Value::as_array)
                                .map(|entries| {
                                    entries
                                        .iter()
                                        .filter(|entry| {
                                            bili::is_upload_entry(
                                                entry.get("goto").and_then(Value::as_str),
                                                entry
                                                    .get("is_ugcpay")
                                                    .and_then(Value::as_bool)
                                                    .unwrap_or(false),
                                                entry.get("ugc_pay").and_then(Value::as_f64),
                                            )
                                        })
                                        .filter_map(|entry| {
                                            bili::video_item(&bili::VideoFields {
                                                bvid: entry.get("bvid").and_then(Value::as_str),
                                                title: entry.get("title").and_then(Value::as_str),
                                                cover: entry.get("cover").and_then(Value::as_str),
                                                published: entry
                                                    .get("ctime")
                                                    .and_then(Value::as_f64),
                                                duration_text: entry
                                                    .get("duration")
                                                    .and_then(Value::as_str),
                                                duration_number: entry
                                                    .get("duration")
                                                    .and_then(Value::as_f64),
                                                views: entry.get("play").and_then(Value::as_f64),
                                                author: &author,
                                                channel_id: id,
                                                author_avatar: Some(&avatar),
                                            })
                                            .map(bilibili_video_value)
                                        })
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default(),
                        );
                        items
                    };
                    Ok(serde_json::json!({ "channel": channel, "items": items }))
                }
                other => Err(not_wired(other, "channels")),
            }
        }
        ExternalTarget::Playlist { platform, id } => match platform.as_str() {
            "dailymotion" => {
                let playlist = dailymotion_playlist(&doc(0))
                    .ok_or_else(|| format!("Dailymotion returned no playlist \"{id}\"."))?;
                let items: Vec<Value> = dailymotion_list(&doc(1))
                    .iter()
                    .filter_map(|entry| dailymotion_item(entry, now_ms))
                    .collect();
                Ok(serde_json::json!({ "playlist": playlist, "items": items }))
            }
            "peertube" => {
                let (_, host) = peertube_split(id, true)
                    .ok_or_else(|| format!("\"{id}\" is not a PeerTube playlist."))?;
                let playlist = peertube_playlist_value(&doc(0), &host, id)
                    .ok_or_else(|| format!("PeerTube returned no playlist \"{id}\"."))?;
                let items: Vec<Value> = peertube_list(&doc(1))
                    .iter()
                    .filter_map(|entry| {
                        entry
                            .get("video")
                            .and_then(|video| peertube_item(video, &host))
                    })
                    .collect();
                Ok(serde_json::json!({ "playlist": playlist, "items": items }))
            }
            "soundcloud" => {
                let answer = doc(0);
                let playlist = soundcloud_playlist(&answer)
                    .ok_or_else(|| format!("SoundCloud returned no playlist \"{id}\"."))?;
                // Bare-ID tracks need the dependent lookup; the
                // full ones the answer carries stand on their own.
                let items: Vec<Value> = answer
                    .get("tracks")
                    .and_then(Value::as_array)
                    .map(|tracks| tracks.iter().filter_map(soundcloud_track).collect())
                    .unwrap_or_default();
                Ok(serde_json::json!({ "playlist": playlist, "items": items }))
            }
            "odysee" => {
                // `getPlaylist` in odysee.js: the collection,
                // then its first page of members in playlist
                // order (claim_search does not keep it; a
                // repost member parses through its reposted
                // claim). An empty collection has no follow-up
                // answer and no items.
                let claim = odysee_playlist_claim(&doc(0), id)?
                    .ok_or_else(|| format!("Odysee returned no playlist \"{id}\"."))?;
                let playlist = odysee_playlist_value(&claim)
                    .ok_or_else(|| format!("Odysee returned no playlist \"{id}\"."))?;
                let ids = odysee_playlist_member_ids(&claim);
                let items: Vec<Value> = if ids.is_empty() {
                    Vec::new()
                } else {
                    let members = odysee_claims(&doc(1))?;
                    ids.iter()
                        .take(opentubex_core::odysee::PAGE_SIZE as usize)
                        .filter_map(|member_id| {
                            members
                                .iter()
                                .find(|member| external_text(member, "claim_id") == *member_id)
                        })
                        .filter_map(|member| odysee_item_value(member, now_ms))
                        .collect()
                };
                Ok(serde_json::json!({ "playlist": playlist, "items": items }))
            }
            "bilibili" => {
                use opentubex_core::bilibili as bili;
                let (kind, season_id) = bili::parse_playlist_id(id)
                    .ok_or_else(|| format!("\"{id}\" is not a Bilibili playlist."))?;
                if kind == bili::PlaylistKind::Series {
                    // `loadSeries` in bilibili.js: the series
                    // answer, then its archives and the channel
                    // card (best-effort; a failed card is no
                    // author, not a failed page). A not-found
                    // archives answer is an empty page there.
                    let data = bilibili_data(&doc(0))?
                        .ok_or_else(|| format!("Bilibili returned no playlist \"{id}\"."))?;
                    let meta = data.get("meta").cloned().unwrap_or(Value::Null);
                    let channel_id = bilibili_mid(meta.get("mid"));
                    if channel_id.is_empty() {
                        return Err(format!("Bilibili returned no playlist \"{id}\"."));
                    }
                    let card = bilibili_data(&doc(2))
                        .ok()
                        .flatten()
                        .and_then(|data| data.get("card").cloned())
                        .unwrap_or(Value::Null);
                    let author = external_text(&card, "name");
                    let author_avatar = bili::image_url(
                        card.get("face").and_then(Value::as_str),
                        bili::AVATAR_SIZE,
                    );
                    let archives = bilibili_data(&doc(1))?.unwrap_or(Value::Null);
                    let entries: Vec<Value> = archives
                        .get("archives")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let items: Vec<Value> = entries
                        .iter()
                        .filter_map(|entry| {
                            bili::video_item(&bili::VideoFields {
                                bvid: entry.get("bvid").and_then(Value::as_str),
                                title: entry.get("title").and_then(Value::as_str),
                                cover: entry.get("pic").and_then(Value::as_str),
                                published: entry.get("pubdate").and_then(Value::as_f64),
                                duration_text: entry.get("duration").and_then(Value::as_str),
                                duration_number: entry.get("duration").and_then(Value::as_f64),
                                views: entry
                                    .get("stat")
                                    .and_then(|stat| stat.get("view"))
                                    .and_then(Value::as_f64),
                                author: &author,
                                channel_id: &channel_id,
                                author_avatar: Some(&author_avatar),
                            })
                            .map(bilibili_video_value)
                        })
                        .collect();
                    let playlist = ext_value(vec![
                        ("platform", Value::String("bilibili".into())),
                        ("id", Value::String(format!("series:{season_id}"))),
                        (
                            "url",
                            Value::String(format!(
                                "{}/{channel_id}/lists/{season_id}?type=series",
                                bili::SPACE_URL
                            )),
                        ),
                        ("title", Value::String(external_text(&meta, "name"))),
                        ("author", Value::String(author)),
                        ("channelId", Value::String(channel_id)),
                        (
                            "authorAvatar",
                            if author_avatar.is_empty() {
                                Value::Null
                            } else {
                                Value::String(author_avatar)
                            },
                        ),
                        (
                            "thumbnail",
                            Value::String(bili::image_url(
                                entries
                                    .first()
                                    .and_then(|entry| entry.get("pic"))
                                    .and_then(Value::as_str),
                                bili::THUMBNAIL_SIZE,
                            )),
                        ),
                        ("itemCount", opt_count(external_count(&meta, "total"))),
                    ]);
                    return Ok(serde_json::json!({ "playlist": playlist, "items": items }));
                }
                // `loadSeason` in bilibili.js.
                let data = bilibili_data(&doc(0))?
                    .ok_or_else(|| format!("Bilibili returned no playlist \"{id}\"."))?;
                let info = data
                    .get("info")
                    .cloned()
                    .ok_or_else(|| format!("Bilibili returned no playlist \"{id}\"."))?;
                let upper = info.get("upper").cloned().unwrap_or(Value::Null);
                let channel_id = bilibili_mid(upper.get("mid"));
                if channel_id.is_empty() {
                    return Err(format!("Bilibili returned no playlist \"{id}\"."));
                }
                let author = external_text(&upper, "name");
                let playlist = ext_value(vec![
                    ("platform", Value::String("bilibili".into())),
                    ("id", Value::String(format!("season:{season_id}"))),
                    (
                        "url",
                        Value::String(format!(
                            "{}/{channel_id}/lists/{season_id}?type=season",
                            bili::SPACE_URL
                        )),
                    ),
                    ("title", Value::String(external_text(&info, "title"))),
                    ("author", Value::String(author.clone())),
                    ("channelId", Value::String(channel_id.clone())),
                    (
                        "thumbnail",
                        Value::String(bili::image_url(
                            info.get("cover").and_then(Value::as_str),
                            bili::THUMBNAIL_SIZE,
                        )),
                    ),
                    ("itemCount", opt_count(external_count(&info, "media_count"))),
                ]);
                let items: Vec<Value> = data
                    .get("medias")
                    .and_then(Value::as_array)
                    .map(|medias| {
                        medias
                            .iter()
                            .filter_map(|media| {
                                let media_upper =
                                    media.get("upper").cloned().unwrap_or(Value::Null);
                                let media_author = {
                                    let name = external_text(&media_upper, "name");
                                    if name.is_empty() {
                                        author.clone()
                                    } else {
                                        name
                                    }
                                };
                                let media_channel = {
                                    let mid = bilibili_mid(media_upper.get("mid"));
                                    if mid.is_empty() {
                                        channel_id.clone()
                                    } else {
                                        mid
                                    }
                                };
                                bili::video_item(&bili::VideoFields {
                                    bvid: media.get("bvid").and_then(Value::as_str),
                                    title: media.get("title").and_then(Value::as_str),
                                    cover: media.get("cover").and_then(Value::as_str),
                                    published: media.get("pubtime").and_then(Value::as_f64),
                                    duration_text: media.get("duration").and_then(Value::as_str),
                                    duration_number: media.get("duration").and_then(Value::as_f64),
                                    views: media
                                        .get("cnt_info")
                                        .and_then(|cnt| cnt.get("play"))
                                        .and_then(Value::as_f64),
                                    author: &media_author,
                                    channel_id: &media_channel,
                                    author_avatar: None,
                                })
                                .map(bilibili_video_value)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(serde_json::json!({ "playlist": playlist, "items": items }))
            }
            other => Err(not_wired(other, "playlists")),
        },
        ExternalTarget::Category { platform, id, tab } => {
            if platform != "twitch" {
                return Err(not_wired(platform, "categories"));
            }
            let data = twitch_data(&doc(0))?.clone();
            let game = data.get("game").cloned().unwrap_or(Value::Null);
            let category = twitch_category_value(&game)
                .ok_or_else(|| format!("Twitch returned no category \"{id}\"."))?;
            let tab = tab.as_deref().unwrap_or("live");
            let (field, owner_key) = match tab {
                "videos" => ("videos", "owner"),
                "clips" => ("clips", "broadcaster"),
                _ => ("streams", "broadcaster"),
            };
            if game.get(field).and_then(|list| list.get("edges")).is_none() {
                return Err(format!("Twitch returned no {field}"));
            }
            let items: Vec<Value> = gql_nodes(game.get(field))
                .iter()
                .filter_map(|node| {
                    let owner = node.get(owner_key).cloned().unwrap_or(Value::Null);
                    match tab {
                        "videos" => twitch_video_item(node, &owner),
                        "clips" => twitch_clip_item(node, &owner),
                        _ => twitch_stream_item(node, &owner),
                    }
                })
                .collect();
            Ok(serde_json::json!({ "category": category, "items": items }))
        }
        ExternalTarget::Twitch { query, .. } => twitch_home_search_document(query, docs, false),
        ExternalTarget::Home { platform, query } => {
            external_home_document(platform, query, docs, now_ms, None)
        }
    }
}

// ---- SoundCloud / Bilibili shell command results ----
//
// The two platform answers only the shell can produce (see
// `rust/shell/src/soundcloud.rs` and `bilibili_proxy.rs`):
// `soundcloud_client_id` resolves the web app's client ID as a
// bare string, and `bilibili_fetch` resolves `{status, body}`
// with the upstream status unjudged. This layer validates both
// before anything trusts them, applies the JS retry rules
// (`api` in soundcloud.js, `request` in bilibili.js), and hands
// back documents in the shape [`external_document`] already
// parses into the external models, so a command answer and a
// fetched answer take the same path from here. A rejected
// invoke arrives as `Err(String)` from the shell and stays the
// caller's error; nothing here turns a failure into an empty
// page.

/// What one SoundCloud/Bilibili command round means. `Document`
/// is ready for the matching slot of [`external_document`]'s
/// documents; `Value::Null` is the JS `null` for a thing that
/// does not exist, which that layer names as an error for a
/// channel/playlist and as no live stream for the live slot.
/// The retry variants are the one repeat each JS module allows
/// itself; the caller performs it (a fresh
/// `soundcloud_client_id` invoke with `rejected`, or the same
/// `bilibili_fetch` again) and judges the new answer with
/// `retried`/`attempt` advanced, so the repeat cannot loop.
#[derive(Clone, Debug, PartialEq)]
pub enum ExternalCommandOutcome {
    Document(Value),
    RetrySoundCloudClientId { rejected: String },
    RetryBilibiliRiskControl,
}

/// The client ID a `soundcloud_client_id` invoke resolved,
/// validated to the scraped shape (32 alphanumerics, the JS
/// `CLIENT_ID_PATTERN`) before it is appended to an api-v2
/// address. Anything else is the JS scrape failure, and the
/// value itself is never echoed: it does not belong in an
/// error or a log.
pub fn soundcloud_client_id_from_command(value: &Value) -> Result<String, String> {
    let id = value.as_str().unwrap_or_default();
    if id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        Ok(id.to_owned())
    } else {
        Err("SoundCloud client ID not found".to_owned())
    }
}

/// One api-v2 address from [`external_fetch_requests`] with the
/// command's client ID set as its `client_id` parameter, like
/// the JS `api` helper's `searchParams.set`: an existing
/// `client_id` is replaced, other parameters keep their exact
/// spelling. Only the api-v2 origin may carry the ID, so a
/// plan or continuation address naming another host, a
/// fragment, or whitespace is refused instead of leaking the
/// ID there; an ID of the wrong shape is refused the same way
/// as in [`soundcloud_client_id_from_command`].
pub fn soundcloud_api_url(url: &str, client_id: &str) -> Result<String, String> {
    let client_id = soundcloud_client_id_from_command(&Value::String(client_id.to_owned()))?;
    let origin = opentubex_core::soundcloud_path::API_ORIGIN;
    let rest = url
        .strip_prefix(origin)
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', '?']))
        .filter(|_| !url.contains(['#', '\\']) && !url.chars().any(char::is_whitespace))
        .ok_or_else(|| "SoundCloud API address is not allowed".to_owned())?;
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, query),
        None => (rest, ""),
    };
    let mut pairs: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            !pair.is_empty()
                && percent_decode(pair.split('=').next().unwrap_or_default()) != "client_id"
        })
        .collect();
    let client_pair = format!("client_id={client_id}");
    pairs.push(&client_pair);
    Ok(format!("{origin}{path}?{}", pairs.join("&")))
}

/// What one api-v2 answer means (`api` in soundcloud.js): a
/// 401/403 on the first attempt asks for one retry with a
/// fresh client ID, naming the rejected one for the command's
/// `rejected` argument; the same answer after that retry, and
/// every other non-2xx but 404, is the JS
/// `SoundCloud returned HTTP {status}`. A 404 is the JS `null`
/// document. A 2xx body must be JSON, as `response.json()`
/// required; which shape it must have is
/// [`external_document`]'s call, like the JS parsers'.
pub fn soundcloud_response_outcome(
    status: u16,
    body: &str,
    client_id: &str,
    retried: bool,
) -> Result<ExternalCommandOutcome, String> {
    if matches!(status, 401 | 403) && !retried {
        // The rejected ID goes back to the command, so it must
        // be one the command could have produced.
        let rejected = soundcloud_client_id_from_command(&Value::String(client_id.to_owned()))?;
        return Ok(ExternalCommandOutcome::RetrySoundCloudClientId { rejected });
    }
    if status == 404 {
        return Ok(ExternalCommandOutcome::Document(Value::Null));
    }
    if !(200..300).contains(&status) {
        return Err(format!("SoundCloud returned HTTP {status}"));
    }
    let doc: Value = serde_json::from_str(body)
        .map_err(|error| format!("SoundCloud response is not JSON: {error}"))?;
    Ok(ExternalCommandOutcome::Document(doc))
}

/// What one `bilibili_fetch` answer means (`request` in
/// bilibili.js over `readPlatformResponse`): the envelope must
/// be `{status, body}` with a real HTTP status and a text
/// body, or the command itself is broken and says so. A 412,
/// or a risk-control code (`-352`/`-412`) in a 2xx answer,
/// asks for a repeat while `attempt` (counting from 1) is
/// under the JS three attempts, then is the JS risk-control
/// error. A 404 and the not-found codes (`-404`, `147002`) are
/// the JS `null` document; other non-2xx answers are
/// `Bilibili returned HTTP {status}` with the body unread, as
/// in the JS. A 2xx body that is not a JSON object carrying an
/// integer `code` is `Bilibili returned no data`, never a
/// not-found; a remaining non-zero code is the JS
/// `Bilibili returned code {code}`. Code 0 hands the whole
/// answer over, `data` included, for [`external_document`].
/// The live-status slot is the caller's to soften: the JS
/// catches a failed live lookup into no stream, so a caller
/// filling that slot maps an `Err` here to a `Null` document
/// instead of failing the channel page.
pub fn bilibili_command_outcome(
    value: &Value,
    attempt: u32,
) -> Result<ExternalCommandOutcome, String> {
    let malformed = || "Bilibili command response is not {status, body}".to_owned();
    let status = value
        .get("status")
        .and_then(Value::as_u64)
        .filter(|status| (100..=599).contains(status))
        .ok_or_else(malformed)? as u16;
    let body = value
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(malformed)?;
    if status == 412 {
        return if attempt < 3 {
            Ok(ExternalCommandOutcome::RetryBilibiliRiskControl)
        } else {
            Err("Bilibili's risk control rejected the request".to_owned())
        };
    }
    if status == 404 {
        return Ok(ExternalCommandOutcome::Document(Value::Null));
    }
    if !(200..300).contains(&status) {
        return Err(format!("Bilibili returned HTTP {status}"));
    }
    let answer: Value =
        serde_json::from_str(body).map_err(|_| "Bilibili returned no data".to_owned())?;
    let code = answer
        .as_object()
        .and_then(|_| answer.get("code"))
        .and_then(Value::as_i64)
        .ok_or_else(|| "Bilibili returned no data".to_owned())?;
    match code {
        0 => Ok(ExternalCommandOutcome::Document(answer)),
        -404 | 147002 => Ok(ExternalCommandOutcome::Document(Value::Null)),
        -352 | -412 if attempt < 3 => Ok(ExternalCommandOutcome::RetryBilibiliRiskControl),
        -352 | -412 => Err("Bilibili's risk control rejected the request".to_owned()),
        other => Err(format!("Bilibili returned code {other}")),
    }
}

/// What the shell (Tauri commands or web fetch) supplies. Methods
/// are synchronous at this layer: an async shell resolves its
/// futures before handing state over, keeping screens testable on
/// the host. Errors are the shell's own type.
/// One followed feed's cached answer: its last items and seen
/// IDs (the original `feedCache` document, `rss:<feedUrl>` or
/// `platform:<…>`), the response validators for a conditional
/// refresh, and when the answer was fetched. This is the data
/// side only: [`crate::persist::FeedCacheEntry`] is the stored
/// shape, and the shell owns the actual request. Validator rules match
/// `opentubex-net`'s `FeedValidators` and persist's sanitizer:
/// blank, overlong, or control-character values drop rather
/// than being sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedCache {
    pub id: String,
    pub items: Vec<Value>,
    pub seen: Vec<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Fetch time of `items`, epoch milliseconds; 0 = unknown
    /// (a document stored before timestamps existed), which is
    /// never fresh.
    pub fetched_at_ms: i64,
}

/// What a refresh should do with a cached feed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedRevalidation {
    /// Inside the caller's TTL: serve the cached items, no
    /// request at all.
    Fresh,
    /// Stale, but validators exist: request with these
    /// `If-None-Match` / `If-Modified-Since` headers and let a
    /// 304 keep the cached items.
    Conditional(Vec<(String, String)>),
    /// Nothing cached, or stale with no validators: request
    /// unconditionally.
    Full,
}

/// Why a refresh response produced no new cache entry. The
/// caller keeps the entry it already has, as it keeps the
/// cached items on any failed refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedCacheError {
    /// A non-2xx, non-304 status; never an empty feed.
    Http(u16),
    /// 304 with no matching cached entry to keep.
    NotModifiedWithoutCache,
    /// A 2xx whose parsed items the caller did not supply.
    MissingItems,
    /// Not a `rss:` / `platform:` feed-cache id.
    InvalidId,
}

fn feed_cache_id_valid(id: &str) -> bool {
    // An `rss:` id embeds the feed URL and is persisted, so a
    // URL carrying userinfo (`https://user:pass@host/…`) must
    // never become a cache id: the credential would be stored
    // with the cache entry. Such a feed simply does not cache.
    let credentialed = id
        .strip_prefix("rss:")
        .and_then(|url| url.split_once("://"))
        .is_some_and(|(_, rest)| {
            rest.split(['/', '?', '#'])
                .next()
                .is_some_and(|authority| authority.contains('@'))
        });
    !credentialed
        && ["rss:", "platform:"]
            .iter()
            .any(|prefix| id.starts_with(prefix) && id.len() > prefix.len())
        && id.len() <= 4096
        && !id.chars().any(char::is_control)
}

fn feed_validator(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    (!value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}

/// First usable `ETag` / `Last-Modified` in response headers,
/// name case-insensitively, like `FeedValidators` in
/// `opentubex-net`.
fn feed_validators_from_headers(headers: &[(String, String)]) -> (Option<String>, Option<String>) {
    let pick = |name: &str| {
        headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .find_map(|(_, value)| feed_validator(Some(value)))
    };
    (pick("etag"), pick("last-modified"))
}

impl FeedCache {
    /// A cache entry with sanitized validators and a
    /// non-negative fetch time.
    pub fn new(
        id: String,
        items: Vec<Value>,
        seen: Vec<String>,
        etag: Option<String>,
        last_modified: Option<String>,
        fetched_at_ms: i64,
    ) -> Self {
        Self {
            id,
            items,
            seen,
            etag: feed_validator(etag.as_deref()),
            last_modified: feed_validator(last_modified.as_deref()),
            fetched_at_ms: fetched_at_ms.max(0),
        }
    }

    /// Inside `ttl_ms` of the fetch. A non-positive TTL means
    /// no freshness window (the JS source refetches on every
    /// refresh; its auto-refresh interval defaults to 0), an
    /// unknown or future fetch time is stale, and an entry
    /// whose items were dropped (persist's quota trim) is
    /// stale so the conditional request can refill it.
    pub fn is_fresh(&self, now_ms: i64, ttl_ms: i64) -> bool {
        ttl_ms > 0
            && !self.items.is_empty()
            && self.fetched_at_ms > 0
            && now_ms >= self.fetched_at_ms
            && now_ms - self.fetched_at_ms < ttl_ms
    }

    /// `If-None-Match` / `If-Modified-Since` headers for the
    /// validators present, in request-header shape.
    pub fn conditional_headers(&self) -> Vec<(String, String)> {
        let mut headers = Vec::new();
        if let Some(etag) = feed_validator(self.etag.as_deref()) {
            headers.push(("If-None-Match".to_string(), etag));
        }
        if let Some(modified) = feed_validator(self.last_modified.as_deref()) {
            headers.push(("If-Modified-Since".to_string(), modified));
        }
        headers
    }

    /// The persist document: `{_id, items, seen}` plus
    /// `etag` / `lastModified` / `fetchedAt` only when known,
    /// so an entry without them keeps the shape persist
    /// already stores.
    pub fn to_value(&self) -> Value {
        let mut doc = serde_json::json!({
            "_id": self.id,
            "items": self.items,
            "seen": self.seen,
        });
        if let Some(etag) = feed_validator(self.etag.as_deref()) {
            doc["etag"] = Value::String(etag);
        }
        if let Some(modified) = feed_validator(self.last_modified.as_deref()) {
            doc["lastModified"] = Value::String(modified);
        }
        if self.fetched_at_ms > 0 {
            doc["fetchedAt"] = serde_json::json!(self.fetched_at_ms);
        }
        doc
    }

    /// A persist document back into an entry; `None` for a
    /// document whose `_id` is not a feed-cache id. Missing
    /// `items` / `seen` / `fetchedAt` start empty / unknown,
    /// like persist's decode.
    pub fn from_value(doc: &Value) -> Option<Self> {
        let id = doc.get("_id")?.as_str()?;
        if !feed_cache_id_valid(id) {
            return None;
        }
        Some(Self::new(
            id.to_owned(),
            doc.get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            doc.get("seen")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(|id| id.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            doc.get("etag").and_then(Value::as_str).map(str::to_owned),
            doc.get("lastModified")
                .and_then(Value::as_str)
                .map(str::to_owned),
            doc.get("fetchedAt").and_then(Value::as_i64).unwrap_or(0),
        ))
    }

    /// The stored shape persist writes.
    pub fn to_persist_entry(&self) -> crate::persist::FeedCacheEntry {
        crate::persist::FeedCacheEntry {
            id: self.id.clone(),
            items: self.items.clone(),
            seen: self.seen.clone(),
            etag: self.etag.clone(),
            last_modified: self.last_modified.clone(),
            fetched_at_ms: self.fetched_at_ms,
        }
    }

    /// An entry restored from persist, fetch time included.
    pub fn from_persist_entry(entry: crate::persist::FeedCacheEntry) -> Self {
        Self::new(
            entry.id,
            entry.items,
            entry.seen,
            entry.etag,
            entry.last_modified,
            entry.fetched_at_ms,
        )
    }
}

/// Whether a refresh may serve `cached`, must revalidate it
/// conditionally, or must fetch in full. `ttl_ms` is the
/// caller's freshness window (the auto-refresh interval when
/// one is set); non-positive always revalidates. Validators
/// go out only with cached rows to serve on a 304: a
/// quota-trimmed entry keeps its validators but no rows, so
/// it refetches in full instead of answering an empty feed.
pub fn feed_cache_revalidation(
    cached: Option<&FeedCache>,
    now_ms: i64,
    ttl_ms: i64,
) -> FeedRevalidation {
    let Some(cached) =
        cached.filter(|entry| feed_cache_id_valid(&entry.id) && !entry.items.is_empty())
    else {
        return FeedRevalidation::Full;
    };
    if cached.is_fresh(now_ms, ttl_ms) {
        return FeedRevalidation::Fresh;
    }
    let headers = cached.conditional_headers();
    if headers.is_empty() {
        FeedRevalidation::Full
    } else {
        FeedRevalidation::Conditional(headers)
    }
}

/// Fold one refresh response into the cache entry to keep:
/// a 304 keeps the cached items and seen IDs, folds any
/// validators it repeats into the sent pair, and restamps the
/// fetch time; a 2xx takes the caller's parsed `fresh`
/// `(items, seen)` and replaces the validators wholesale (a
/// server that stops sending them clears them, rather than
/// leaving a stale `ETag` on a new body). Anything else is an
/// error and the caller keeps its old entry.
pub fn feed_cache_after_response(
    cached: Option<&FeedCache>,
    id: &str,
    status: u16,
    headers: &[(String, String)],
    fresh: Option<(Vec<Value>, Vec<String>)>,
    now_ms: i64,
) -> Result<FeedCache, FeedCacheError> {
    if !feed_cache_id_valid(id) {
        return Err(FeedCacheError::InvalidId);
    }
    match status {
        304 => {
            let cached = cached
                .filter(|entry| entry.id == id && !entry.items.is_empty())
                .ok_or(FeedCacheError::NotModifiedWithoutCache)?;
            let (etag, last_modified) = feed_validators_from_headers(headers);
            Ok(FeedCache::new(
                id.to_owned(),
                cached.items.clone(),
                cached.seen.clone(),
                etag.or_else(|| cached.etag.clone()),
                last_modified.or_else(|| cached.last_modified.clone()),
                now_ms,
            ))
        }
        200..=299 => {
            let (items, seen) = fresh.ok_or(FeedCacheError::MissingItems)?;
            let (etag, last_modified) = feed_validators_from_headers(headers);
            Ok(FeedCache::new(
                id.to_owned(),
                items,
                seen,
                etag,
                last_modified,
                now_ms,
            ))
        }
        status => Err(FeedCacheError::Http(status)),
    }
}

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

    #[test]
    fn synced_channel_settings_apply_in_one_batch() {
        let mut data = AppData::from_values(
            &[
                json!({"_id": "allChannels", "subscriptions": [
                    {"id": "UC1", "name": "One", "dailyVideoLimit": 3,
                     "subscriptionSettingsUpdatedAt": 500},
                    {"id": "UC2", "name": "Two", "showRefreshErrors": false}
                ]}),
                json!({"_id": "shared", "subscriptions": [
                    {"id": "UC1", "name": "One"}
                ]}),
                json!({"_id": "own", "separate": true, "subscriptions": [
                    {"id": "UC1", "name": "One"}
                ]}),
            ],
            "allChannels",
            json!({}),
            &[],
            &[],
        );
        // UC1 changes (older sync time still replaces, daily limit
        // omission clears it), UC2 is absent from the value.
        let changed = data
            .apply_subscription_settings_sync(
                "allChannels",
                &json!({"UC1": {"updatedAt": 400, "value": {
                    "feedTypes": ["shorts", "bogus"],
                    "showMembersOnly": true
                }}}),
                None,
            )
            .expect("valid sync value");
        assert_eq!(changed, 1);
        let channel = &data.profiles[0].subscriptions[0];
        assert_eq!(channel["feedTypes"], json!(["shorts"]));
        assert_eq!(channel["showMembersOnly"], json!(true));
        assert!(channel.get("dailyVideoLimit").is_none());
        // The synced edit time is recorded as-is, never raised.
        assert_eq!(channel["subscriptionSettingsUpdatedAt"], json!(400));
        assert_eq!(
            channel["subscriptionSettingsUpdatedAtByField"]["feedTypes"],
            json!(400)
        );
        // Shared profiles get the same batch; separate ones do not.
        assert_eq!(
            data.profiles[1].subscriptions[0]["feedTypes"],
            json!(["shorts"])
        );
        assert!(data.profiles[2].subscriptions[0].get("feedTypes").is_none());
        // Reapplying the same value changes nothing.
        assert_eq!(
            data.apply_subscription_settings_sync(
                "allChannels",
                &json!({"UC1": {"updatedAt": 400, "value": {
                    "feedTypes": ["shorts"],
                    "showMembersOnly": true
                }}}),
                None,
            ),
            Ok(0)
        );
        // One bad timestamp fails the whole apply, writing nothing.
        let before = data.profiles[0].subscriptions.clone();
        assert!(data
            .apply_subscription_settings_sync(
                "allChannels",
                &json!({
                    "UC1": {"updatedAt": 600, "value": {"feedTypes": ["live"]}},
                    "UC2": {"updatedAt": -1, "value": {}}
                }),
                None,
            )
            .is_err());
        assert_eq!(data.profiles[0].subscriptions, before);
        // Non-object values are ignored, like upstream.
        assert_eq!(
            data.apply_subscription_settings_sync("allChannels", &json!([]), None),
            Ok(0)
        );
        // An edit after the merge snapshot is caught, not overwritten.
        let merged = data.subscription_settings_for_sync("allChannels");
        data.profiles[0].subscriptions[0]["feedTypes"] = json!(["posts"]);
        assert!(data
            .apply_subscription_settings_sync(
                "allChannels",
                &json!({"UC1": {"updatedAt": 700, "value": {"feedTypes": ["live"]}}}),
                Some(&merged),
            )
            .is_err());
        assert_eq!(
            data.profiles[0].subscriptions[0]["feedTypes"],
            json!(["posts"])
        );
    }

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
        assert_eq!(
            parse_route("/twitch?query=hi"),
            Some(Route::External(ExternalTarget::Twitch {
                tab: None,
                query: "hi".into()
            }))
        );
        assert_eq!(parse_route("/external-channel"), None);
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
                       "icon": {"type": "emoji", "value": "🎵"},
                       "playlistBookmarks": [{"playlistId": "PL1"}],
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
        // So do unmodeled profile fields (icon, bookmarks), and
        // the main profile gains the JS default icon.
        assert_eq!(saved[1]["icon"], json!({"type": "emoji", "value": "🎵"}));
        assert_eq!(
            saved[1]["playlistBookmarks"],
            json!([{"playlistId": "PL1"}])
        );
        assert_eq!(
            saved[0]["icon"],
            json!({"type": "icon", "value": "circle-user"})
        );
    }

    #[test]
    fn invidious_instance_normalizes_and_rejects() {
        let mut data = AppData::default();
        // Unset picks the bundled instance, like the JS store's
        // random current instance.
        assert_eq!(
            invidious_instance(&data).as_deref(),
            Some(BUNDLED_INVIDIOUS_INSTANCE)
        );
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
        assert_eq!(
            route_api_urls(
                instance,
                &Route::Channel {
                    id: "UC1".into(),
                    tab: Some("community".into())
                }
            ),
            [
                "https://inv.example/api/v1/channels/UC1",
                "https://inv.example/api/v1/channels/UC1/community"
            ]
        );
        // Hashtag tags lowercase before fetching, like Hashtag.vue.
        assert_eq!(
            route_api_urls(
                instance,
                &Route::Hashtag {
                    tag: "ShiorinSketch".into()
                }
            ),
            ["https://inv.example/api/v1/hashtag/shiorinsketch?page=1"]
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

    #[test]
    fn continuation_comes_from_page_documents() {
        // Channel tab, comments and community pages all carry the
        // token beside their rows; the last page sends null.
        let videos = json!({"videos": [{"videoId": "v1"}], "continuation": "tok/1+2="});
        assert_eq!(
            continuation_from_document(&videos).as_deref(),
            Some("tok/1+2=")
        );
        let comments = json!({"commentCount": 2, "videoId": "v1",
                              "continuation": null, "comments": []});
        assert_eq!(continuation_from_document(&comments), None);
        assert_eq!(continuation_from_document(&json!({"videos": []})), None);
        assert_eq!(
            continuation_from_document(&json!({"continuation": ""})),
            None
        );
        // Whitespace-only and control-bearing tokens fetch no page.
        assert_eq!(
            continuation_from_document(&json!({"continuation": "  "})),
            None
        );
        assert_eq!(
            continuation_from_document(&json!({"continuation": "tok\n1"})),
            None
        );
        // The next token must move: a repeat ends the list
        // instead of paging the same comments forever.
        let page = json!({"comments": [], "continuation": "tok2"});
        assert_eq!(
            comments_next_continuation(Some("tok1"), &page).as_deref(),
            Some("tok2")
        );
        assert_eq!(comments_next_continuation(Some("tok2"), &page), None);
        assert_eq!(
            comments_next_continuation(None, &page).as_deref(),
            Some("tok2")
        );
        assert_eq!(comments_next_continuation(Some("tok1"), &comments), None);
        // A comments answer carrying the no-error spellings is
        // its rows, not Err("null") or a blank error; an empty
        // error message still fails, with words.
        let watch = Route::Watch { id: "v1".into() };
        for doc in [
            json!({"error": null, "comments": [{"commentId": "c1"}]}),
            json!({"error": false, "comments": [{"commentId": "c1"}]}),
        ] {
            let merged = merge_route_documents(&watch, vec![doc]).unwrap();
            assert_eq!(merged["comments"][0]["commentId"], json!("c1"));
        }
        let error = merge_route_documents(&watch, vec![json!({"error": ""})]).unwrap_err();
        assert!(!error.is_empty());
        // Search answers a bare array with no token at all.
        assert_eq!(
            continuation_from_document(&json!([{"videoId": "v1"}])),
            None
        );

        // The merged channel document keeps the tab token, and
        // community rows land in tabItems like video rows do.
        let route = Route::Channel {
            id: "UC1".into(),
            tab: Some("community".into()),
        };
        let merged = merge_route_documents(
            &route,
            vec![
                json!({"authorId": "UC1", "tabs": ["posts"]}),
                json!({"comments": [{"commentId": "post1", "contentHtml": "hi"}],
                       "continuation": "next-posts"}),
            ],
        )
        .unwrap();
        assert_eq!(merged["tabItems"][0]["commentId"], json!("post1"));
        assert_eq!(
            continuation_from_document(&merged).as_deref(),
            Some("next-posts")
        );
    }

    #[test]
    fn next_page_url_covers_continuation_routes_only() {
        let instance = "https://inv.example";
        let channel = |tab: &str| Route::Channel {
            id: "UC1".into(),
            tab: Some(tab.into()),
        };
        // The token is percent-encoded: real ones carry +, / and =.
        assert_eq!(
            next_page_url(instance, &channel("videos"), "tok/1+2=").as_deref(),
            Some("https://inv.example/api/v1/channels/UC1/videos?continuation=tok%2F1%2B2%3D")
        );
        assert_eq!(
            next_page_url(instance, &channel("live"), "t").as_deref(),
            Some("https://inv.example/api/v1/channels/UC1/streams?continuation=t")
        );
        assert_eq!(
            next_page_url(instance, &channel("playlists"), "t").as_deref(),
            Some("https://inv.example/api/v1/channels/UC1/playlists?continuation=t")
        );
        assert_eq!(
            next_page_url(instance, &channel("community"), "t").as_deref(),
            Some("https://inv.example/api/v1/channels/UC1/community?continuation=t")
        );
        // Home/about have no tab endpoint; page-numbered and
        // single-document routes take no token.
        assert_eq!(next_page_url(instance, &channel("about"), "t"), None);
        assert_eq!(
            next_page_url(
                instance,
                &Route::Channel {
                    id: "UC1".into(),
                    tab: None
                },
                "t"
            ),
            None
        );
        assert_eq!(
            next_page_url(instance, &Route::Search { query: "x".into() }, "t"),
            None
        );
        assert_eq!(
            next_page_url(instance, &Route::Watch { id: "v1".into() }, "t"),
            None
        );
        assert_eq!(next_page_url(instance, &channel("videos"), ""), None);

        assert_eq!(
            comments_next_page_url(instance, "v1", "t", true).as_deref(),
            Some("https://inv.example/api/v1/comments/v1?continuation=t&sort_by=new")
        );
        assert_eq!(
            comments_next_page_url(instance, "v1", "t", false).as_deref(),
            Some("https://inv.example/api/v1/comments/v1?continuation=t&sort_by=top")
        );
        assert_eq!(comments_next_page_url(instance, "v1", "", true), None);
        assert_eq!(comments_next_page_url(instance, "", "t", true), None);
        assert_eq!(
            comment_replies_url(instance, "v1", "reply-tok").as_deref(),
            Some("https://inv.example/api/v1/comments/v1?continuation=reply-tok")
        );
        assert_eq!(comment_replies_url(instance, "v1", ""), None);
        assert_eq!(comment_replies_url(instance, "", "reply-tok"), None);
    }

    #[test]
    fn paged_route_url_covers_page_numbered_routes() {
        let instance = "https://inv.example";
        assert_eq!(
            paged_route_url(
                instance,
                &Route::Search {
                    query: "lofi beats".into()
                },
                2
            )
            .as_deref(),
            Some("https://inv.example/api/v1/search/?q=lofi%20beats&page=2")
        );
        assert_eq!(
            paged_route_url(instance, &Route::Playlist { id: "PL1".into() }, 3).as_deref(),
            Some("https://inv.example/api/v1/playlists/PL1?page=3")
        );
        assert_eq!(
            paged_route_url(
                instance,
                &Route::Hashtag {
                    tag: "RustLang".into()
                },
                2
            )
            .as_deref(),
            Some("https://inv.example/api/v1/hashtag/rustlang?page=2")
        );
        assert_eq!(
            paged_route_url(instance, &Route::Search { query: "x".into() }, 0),
            None
        );
        assert_eq!(
            paged_route_url(
                instance,
                &Route::Channel {
                    id: "UC1".into(),
                    tab: Some("videos".into())
                },
                2
            ),
            None
        );
    }

    #[test]
    fn merge_page_items_dedupes_by_id() {
        // Overlapping channel-videos pages: v2 repeats.
        let mut rows = page_items(&json!({"videos": [
            {"type": "video", "videoId": "v1", "authorId": "UC1"},
            {"type": "video", "videoId": "v2", "authorId": "UC1"}
        ], "continuation": "t"}))
        .to_vec();
        let next = json!({"videos": [
            {"type": "video", "videoId": "v2", "authorId": "UC1"},
            {"type": "video", "videoId": "v3", "authorId": "UC1"},
            {"type": "video", "videoId": "v3", "authorId": "UC1"}
        ], "continuation": null});
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 1);
        let ids: Vec<&str> = rows
            .iter()
            .filter_map(|row| row["videoId"].as_str())
            .collect();
        assert_eq!(ids, ["v1", "v2", "v3"]);

        // Mixed search rows dedupe per kind: a playlist and a
        // video may share an ID string, channels key on authorId,
        // hashtags on url, ID-less rows always append.
        let mut rows = vec![
            json!({"type": "video", "videoId": "same"}),
            json!({"type": "channel", "authorId": "UC9"}),
        ];
        let next = json!([
            {"type": "playlist", "playlistId": "same"},
            {"type": "channel", "authorId": "UC9"},
            {"type": "hashtag", "title": "rust", "url": "/hashtag/rust"},
            {"type": "hashtag", "title": "rust", "url": "/hashtag/rust"},
            {"type": "video", "title": "no id"}
        ]);
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 3);
        assert_eq!(rows.len(), 5);

        // Comments and community posts key on commentId.
        let mut rows = page_items(&json!({"comments": [{"commentId": "c1"}]})).to_vec();
        let next = json!({"comments": [{"commentId": "c1"}, {"commentId": "c2"}]});
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 1);

        // Hashtag pages wrap rows in results; unknown shapes are empty.
        assert_eq!(
            page_items(&json!({"results": [{"videoId": "v1"}]})).len(),
            1
        );
        assert!(page_items(&json!({"error": "nope"})).is_empty());
        assert!(page_items(&json!(null)).is_empty());
    }

    #[test]
    fn channel_search_and_comments_first_page_urls() {
        let instance = "https://inv.example";
        assert_eq!(
            channel_search_url(instance, "UC1", "lofi beats", 1).as_deref(),
            Some("https://inv.example/api/v1/channels/UC1/search?q=lofi%20beats&page=1")
        );
        assert_eq!(
            channel_search_url(instance, "UC1", "a&b", 3).as_deref(),
            Some("https://inv.example/api/v1/channels/UC1/search?q=a%26b&page=3")
        );
        assert_eq!(channel_search_url(instance, "UC1", "x", 0), None);
        assert_eq!(channel_search_url(instance, "UC1", "", 1), None);

        // First page sends the empty continuation the JS sends;
        // the next page swaps in the issued token, same sort.
        assert_eq!(
            comments_first_page_url(instance, "v1", true),
            "https://inv.example/api/v1/comments/v1?continuation=&sort_by=new"
        );
        assert_eq!(
            comments_first_page_url(instance, "v1", false),
            "https://inv.example/api/v1/comments/v1?continuation=&sort_by=top"
        );
    }

    #[test]
    fn merge_hashtag_community_and_channel_search_documents() {
        // Hashtag: raw results stay, rows dedupe under videos,
        // hasMore follows the raw page being non-empty.
        let route = Route::Hashtag {
            tag: "RustLang".into(),
        };
        let merged = merge_route_documents(
            &route,
            vec![json!({"results": [
                {"type": "video", "videoId": "v1"},
                {"type": "video", "videoId": "v1"},
                {"type": "video", "videoId": "v2"}
            ]})],
        )
        .unwrap();
        assert_eq!(merged["hashtag"], json!("rustlang"));
        assert_eq!(merged["videos"].as_array().unwrap().len(), 2);
        assert_eq!(merged["results"].as_array().unwrap().len(), 3);
        assert_eq!(merged["hasMore"], json!(true));
        assert_eq!(page_items(&merged).len(), 2);
        let merged = merge_route_documents(&route, vec![json!({"results": []})]).unwrap();
        assert_eq!(merged["hasMore"], json!(false));
        assert!(merge_route_documents(&route, vec![json!({"error": "nope"})]).is_err());

        // Community: "hasn't posted yet" is an empty tab, not an
        // error; duplicate posts collapse and no token remains.
        let route = Route::Channel {
            id: "UC1".into(),
            tab: Some("community".into()),
        };
        let merged = merge_route_documents(
            &route,
            vec![
                json!({"authorId": "UC1", "tabs": ["posts"], "continuation": "stale"}),
                json!({"error": "This channel hasn't posted yet"}),
            ],
        )
        .unwrap();
        assert_eq!(merged["tabItems"], json!([]));
        assert_eq!(continuation_from_document(&merged), None);

        // Channel search: bare array (and Yattee's videos wrap)
        // lands in tabItems deduplicated, with no continuation.
        let route = Route::Channel {
            id: "UC1".into(),
            tab: Some("search".into()),
        };
        for tab_doc in [
            json!([
                {"type": "video", "videoId": "v1", "authorId": "UC1"},
                {"type": "video", "videoId": "v1", "authorId": "UC1"},
                {"type": "playlist", "playlistId": "PL1"}
            ]),
            json!({"videos": [{"type": "video", "videoId": "v1"}]}),
        ] {
            let merged = merge_route_documents(
                &route,
                vec![json!({"authorId": "UC1", "continuation": "stale"}), tab_doc],
            )
            .unwrap();
            assert_eq!(merged["tabItems"][0]["videoId"], json!("v1"));
            assert_eq!(continuation_from_document(&merged), None);
        }
        let merged = merge_route_documents(
            &route,
            vec![
                json!({"authorId": "UC1"}),
                json!([{"videoId": "v1"}, {"videoId": "v1"}]),
            ],
        )
        .unwrap();
        assert_eq!(merged["tabItems"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn merge_page_items_dedupes_community_post_shapes() {
        // Raw commentId and parsed postId are the same post.
        let mut rows = page_items(&json!({"comments": [{"commentId": "p1"}]})).to_vec();
        let next = json!({"posts": [{"postId": "p1"}, {"postId": "p2"}]});
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 1);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn pagination_caps_hashtag_tile_and_credential_thumbnails() {
        // An oversized token is not a continuation anywhere:
        // document, next-page URL, or Innertube request.
        let huge = "t".repeat(MAX_CONTINUATION_TOKEN_LEN + 1);
        assert_eq!(
            continuation_from_document(&json!({ "continuation": huge })),
            None
        );
        let channel = Route::Channel {
            id: "UC1".into(),
            tab: Some("videos".into()),
        };
        assert_eq!(next_page_url("https://inv.example", &channel, &huge), None);
        assert_eq!(
            comments_next_page_url("https://inv.example", "v1", &huge, true),
            None
        );
        assert_eq!(
            comment_replies_url("https://inv.example", "v1", &huge),
            None
        );
        assert_eq!(
            comments_next_continuation(None, &json!({ "continuation": huge })),
            None
        );
        // A token exactly at the cap still pages.
        let at_cap = "t".repeat(MAX_CONTINUATION_TOKEN_LEN);
        assert!(comments_next_page_url("https://inv.example", "v1", &at_cap, true).is_some());
        assert!(comment_replies_url("https://inv.example", "v1", &at_cap).is_some());

        // Merging stops at the cap instead of growing per page.
        let mut rows: Vec<Value> = (0..MAX_MERGED_ROWS)
            .map(|index| json!({ "type": "video", "videoId": format!("v{index}") }))
            .collect();
        let next = json!([{ "type": "video", "videoId": "one-more" }]);
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 0);
        assert_eq!(rows.len(), MAX_MERGED_ROWS);

        // The Invidious search first page dedupes like later pages.
        let merged = merge_route_documents(
            &Route::Search {
                query: "rust".into(),
            },
            vec![json!([
                { "type": "video", "videoId": "v1" },
                { "type": "video", "videoId": "v1" },
                { "type": "hashtag", "title": "#rust", "url": "/hashtag/rust" }
            ])],
        )
        .unwrap();
        assert_eq!(merged.as_array().unwrap().len(), 2);

        // A hashtag tile becomes the Invidious hashtag row, and
        // a credentialed thumbnail never reaches a search row.
        let raw = json!({ "contents": [
            { "hashtagTileRenderer": {
                "hashtag": { "simpleText": "#RustLang" },
                "hashtagVideoCount": { "simpleText": "1.2M videos" },
                "hashtagChannelCount": { "simpleText": "34 channels" }
            } },
            { "videoRenderer": {
                "videoId": "v1",
                "title": { "simpleText": "One" },
                "thumbnail": { "thumbnails": [
                    { "url": "https://user:pass@evil.example/x.jpg", "width": 999 },
                    { "url": "https://i.ytimg.com/vi/v1/default.jpg", "width": 120 }
                ] }
            } },
            { "continuationItemRenderer": {
                "continuationEndpoint": { "continuationCommand": { "token": huge } }
            } }
        ] });
        let doc = innertube_search_document(&raw).unwrap();
        let items = page_items(&doc);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["type"], "hashtag");
        assert_eq!(items[0]["title"], "#RustLang");
        assert_eq!(items[0]["url"], "/hashtag/rustlang");
        assert_eq!(items[0]["videoCount"], 1_200_000);
        assert_eq!(items[0]["channelCount"], 34);
        assert_eq!(items[1]["videoThumbnails"].as_array().unwrap().len(), 1);
        assert_eq!(continuation_from_document(&doc), None);

        // A credentialed channel avatar does not win widest, and
        // a plain-string one is dropped instead of persisted.
        let merged = merge_route_documents(
            &channel,
            vec![
                json!({
                    "authorId": "UC1",
                    "authorThumbnails": [
                        { "url": "https://user:pass@evil.example/a.jpg", "width": 999 },
                        { "url": "//yt3.example/a.jpg", "width": 88 }
                    ],
                    "authorBanners": "javascript:alert(1)"
                }),
                json!({ "videos": [] }),
            ],
        )
        .unwrap();
        assert_eq!(merged["authorThumbnails"], "//yt3.example/a.jpg");
        assert_eq!(merged["authorBanners"], "");
    }

    #[test]
    fn route_parsing_matches_vue_router_defaults() {
        // Case-insensitive static segments, parameters keep case.
        assert_eq!(parse_route("/HOME/"), Some(Route::Home));
        assert_eq!(
            parse_route("/Watch/AbC"),
            Some(Route::Watch { id: "AbC".into() })
        );
        assert_eq!(parse_route("/Settings/Profile"), Some(Route::RedirectRoot));
        assert_eq!(
            parse_route("/channel/UC1/VIDEOS"),
            Some(Route::Channel {
                id: "UC1".into(),
                tab: Some("VIDEOS".into())
            })
        );
        // `&` is part of the parameter; `?` and `#` end the path.
        assert_eq!(
            parse_route("/search/a&b"),
            Some(Route::Search {
                query: "a&b".into()
            })
        );
        assert_eq!(
            parse_route("/watch/abc#t=1"),
            Some(Route::Watch { id: "abc".into() })
        );
        // Empty segments match nothing in Vue.
        assert_eq!(parse_route("//home"), None);
        assert_eq!(parse_route("/channel//videos"), None);
        assert_eq!(parse_route("/home//"), None);
    }

    #[test]
    fn invidious_instance_rejects_broken_authorities() {
        let mut data = AppData::default();
        let set = |data: &mut AppData, value: &str| {
            data.settings
                .insert("defaultInvidiousInstance".into(), json!(value));
            invidious_instance(data)
        };
        // URL normalization: scheme/host lowercase, default port
        // dropped, query/fragment dropped, path case kept.
        assert_eq!(
            set(&mut data, "HTTPS://User:secret@INV.Example:443/Path/?x=1#y").as_deref(),
            Some("https://inv.example/Path")
        );
        assert_eq!(
            set(&mut data, "http://[::1]:3000/").as_deref(),
            Some("http://[::1]:3000")
        );
        for bad in [
            "https://:3000",
            "https://inv.example:abc",
            "https://inv.example:99999",
            "https://inv.example\\@evil.example",
        ] {
            assert_eq!(set(&mut data, bad), None, "{bad}");
        }
    }

    #[test]
    fn playlist_kind_tabs_and_post_route_fetch() {
        let instance = "https://inv.example";
        for (tab, flag) in [
            ("releases", "isAlbum"),
            ("shows", "isShow"),
            ("podcasts", "isPodcast"),
            ("courses", "isCourse"),
        ] {
            let route = Route::Channel {
                id: "UC1".into(),
                tab: Some(tab.into()),
            };
            assert_eq!(
                route_api_urls(instance, &route),
                [
                    "https://inv.example/api/v1/channels/UC1".to_owned(),
                    format!("https://inv.example/api/v1/channels/UC1/{tab}"),
                ]
            );
            assert_eq!(
                next_page_url(instance, &route, "t").as_deref(),
                Some(
                    format!("https://inv.example/api/v1/channels/UC1/{tab}?continuation=t")
                        .as_str()
                )
            );
            let merged = merge_route_documents(
                &route,
                vec![
                    json!({"authorId": "UC1"}),
                    json!({"playlists": [{"playlistId": "PL1"}], "continuation": "next"}),
                ],
            )
            .unwrap();
            assert_eq!(merged["tabItems"][0][flag], json!(true), "{tab}");
            assert_eq!(continuation_from_document(&merged).as_deref(), Some("next"));
        }
        assert_eq!(
            route_api_urls(instance, &Route::Post { id: "Ugkx1".into() }),
            ["https://inv.example/api/v1/post/Ugkx1"]
        );
    }

    #[test]
    fn dedupe_never_keys_on_the_wrong_id_field() {
        // ID-less videos from one channel are distinct rows, not
        // duplicates of each other via authorId.
        let mut rows = vec![json!({"type": "video", "videoId": "", "authorId": "UC1"})];
        let next = json!([
            {"type": "video", "videoId": "", "authorId": "UC1"},
            {"type": "channel", "authorId": "UC1"},
            {"type": "channel", "authorId": "UC1"}
        ]);
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 2);

        // An empty earlier key does not shadow later rows.
        assert_eq!(
            page_items(&json!({"videos": [], "playlists": [{"playlistId": "PL1"}]})).len(),
            1
        );
        assert!(page_items(&json!({"videos": []})).is_empty());
    }

    #[test]
    fn merge_playlist_documents_and_dedupes_by_position() {
        // `invidiousGetPlaylistInfo`: unavailable rows drop out,
        // `pageVideoCount` counts them anyway, an intentional
        // repeat at another position stays, and rows normalize.
        let route = Route::Playlist { id: "PL1".into() };
        let merged = merge_route_documents(
            &route,
            vec![json!({
                "playlistId": "PL1", "title": "List", "videoCount": 4,
                "videos": [
                    {"videoId": "v1", "index": 0, "title": "One",
                     "author": "Chan", "authorId": "UC1",
                     "published": 1_700_000_000},
                    {"videoId": "gone", "index": 1, "title": "",
                     "author": "", "authorId": null},
                    {"videoId": "v1", "index": 2, "title": "One again",
                     "author": "Chan", "authorId": "UC1"},
                    {"videoId": "v2", "index": 3, "title": "Two",
                     "author": "Other", "authorId": "",
                     "liveNow": true, "premiereTimestamp": 1_800_000_000}
                ]
            })],
        )
        .unwrap();
        assert_eq!(merged["pageVideoCount"], json!(4));
        let ids: Vec<&str> = merged["videos"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["videoId"].as_str())
            .collect();
        assert_eq!(ids, ["v1", "v1", "v2"]);
        assert_eq!(merged["videos"][0]["published"], json!(1_700_000_000_000.0));
        assert_eq!(merged["videos"][2]["authorId"], Value::Null);
        assert_eq!(merged["videos"][2]["isPremiere"], json!(true));

        // An RD mix answer gains the playlist fields, counted
        // after unavailable rows drop out.
        let merged = merge_route_documents(
            &route,
            vec![json!({
                "title": "Mix", "mixId": "RDx",
                "videos": [
                    {"videoId": "v1", "index": 0, "title": "One",
                     "author": "Chan", "authorId": "UC1"},
                    {"videoId": "gone", "index": 1, "title": "",
                     "author": "", "authorId": null}
                ]
            })],
        )
        .unwrap();
        assert_eq!(merged["playlistId"], json!("RDx"));
        assert_eq!(merged["videoCount"], json!(1));
        assert_eq!(merged["pageVideoCount"], json!(2));
        assert_eq!(merged["viewCount"], json!(-1));
        assert_eq!(merged["author"], json!(""));

        // Paging: an overlapping position dedupes, the same video
        // at a new position is a repeat the playlist meant, and
        // rows without a position still dedupe by video ID.
        let mut rows = vec![json!({"videoId": "v1", "index": 0})];
        let next = json!([
            {"videoId": "v1", "index": 0},
            {"videoId": "v1", "index": 5},
            {"videoId": "v2"},
            {"videoId": "v2"}
        ]);
        assert_eq!(merge_page_items(&mut rows, page_items(&next)), 2);
        assert_eq!(rows.len(), 3);
    }

    fn sponsor_data(settings: Value) -> AppData {
        AppData::from_values(&[], MAIN_PROFILE_ID, settings, &[], &[])
    }

    #[test]
    fn dearrow_branding_request_gates_on_settings() {
        // Both toggles off (the defaults): no request.
        let data = sponsor_data(json!({}));
        assert_eq!(dearrow_branding_request(&data, "ab12"), None);

        let data = sponsor_data(json!({"useDeArrowTitles": true}));
        let request = dearrow_branding_request(&data, "ab12").unwrap();
        assert_eq!(request.url, "https://sponsor.ajay.app/api/branding/ab12");
        assert_eq!(request.cache_key, "https://sponsor.ajay.app:ab12");

        // A custom base is cleaned like the settings page does.
        let data = sponsor_data(json!({
            "useDeArrowThumbnails": true,
            "sponsorBlockUrl": "https://sb.example/api/"
        }));
        assert_eq!(
            dearrow_branding_request(&data, "00ff").unwrap().url,
            "https://sb.example/api/branding/00ff"
        );

        // Broken base or prefix: no guess, no request.
        for settings in [
            json!({"useDeArrowTitles": true, "sponsorBlockUrl": ""}),
            json!({"useDeArrowTitles": true, "sponsorBlockUrl": "sb.example"}),
            json!({"useDeArrowTitles": true, "sponsorBlockUrl": 42}),
        ] {
            assert_eq!(
                dearrow_branding_request(&sponsor_data(settings), "ab12"),
                None
            );
        }
        let data = sponsor_data(json!({"useDeArrowTitles": true}));
        for prefix in ["", "ab1", "ab123", "AB12", "zz12"] {
            assert_eq!(dearrow_branding_request(&data, prefix), None, "{prefix}");
        }
    }

    #[test]
    fn sponsor_segments_request_builds_query() {
        let data = sponsor_data(json!({}));
        assert_eq!(
            sponsor_segments_request(&data, "ab12", &["sponsor"], &[]),
            None
        );

        let data = sponsor_data(json!({"useSponsorBlock": true}));
        let request = sponsor_segments_request(&data, "ab12", &["sponsor", "intro"], &[]).unwrap();
        assert_eq!(
            request.url,
            "https://sponsor.ajay.app/api/skipSegments/ab12\
             ?categories=%5B%22sponsor%22%2C%22intro%22%5D&actionTypes=%5B%22skip%22%5D"
        );
        assert_eq!(request.cache_key, request.url);

        // The highlight category adds the poi action type; explicit
        // action types (chapter fetch) pass through.
        let request = sponsor_segments_request(&data, "ab12", &["poi_highlight"], &[]).unwrap();
        assert!(request
            .url
            .contains("actionTypes=%5B%22skip%22%2C%22poi%22%5D"));
        let request = sponsor_segments_request(&data, "ab12", &["chapter"], &["chapter"]).unwrap();
        assert!(request.url.contains("categories=%5B%22chapter%22%5D"));
        assert!(request.url.contains("actionTypes=%5B%22chapter%22%5D"));

        assert_eq!(sponsor_segments_request(&data, "ab12", &[], &[]), None);

        // Unknown or over-repeated categories/action types never
        // reach the query.
        assert_eq!(
            sponsor_segments_request(&data, "ab12", &["chapter/../x"], &[]),
            None
        );
        assert_eq!(
            sponsor_segments_request(&data, "ab12", &["sponsor"], &["skip", "bogus"]),
            None
        );
        assert_eq!(
            sponsor_segments_request(&data, "ab12", &["sponsor"; 13], &[]),
            None
        );
    }

    #[test]
    fn sponsor_chapters_request_and_response_guard() {
        let off = sponsor_data(json!({}));
        assert_eq!(
            sponsor_chapters_request(&off, "ab12", false, false, false, 100),
            None
        );
        let data = sponsor_data(json!({"useSponsorBlock": true}));
        let request = sponsor_chapters_request(&data, "ab12", false, false, false, 100).unwrap();
        assert!(request.url.contains("categories=%5B%22chapter%22%5D"));
        assert!(request.url.contains("actionTypes=%5B%22chapter%22%5D"));
        // Fallback only: existing chapters, live, hidden, or an
        // unknown length each stop the fetch before it starts.
        for (has, live, hide, length) in [
            (true, false, false, 100),
            (false, true, false, 100),
            (false, false, true, 100),
            (false, false, false, 0),
        ] {
            assert_eq!(
                sponsor_chapters_request(&data, "ab12", has, live, hide, length),
                None
            );
        }

        let body = r#"[
            {"videoID": "other", "segments": [
                {"category": "chapter", "actionType": "chapter",
                 "description": "Wrong video", "segment": [0.0, 10.0]}]},
            {"videoID": "v1", "segments": [
                {"category": "sponsor", "actionType": "chapter",
                 "description": "Relabeled skip", "segment": [0.0, 5.0]},
                {"category": "chapter", "actionType": "skip",
                 "description": "Skip action", "segment": [5.0, 9.0]},
                {"category": "chapter", "actionType": "chapter",
                 "description": "Intro", "segment": [0.0, 30.0]},
                {"category": "chapter", "actionType": "chapter",
                 "description": "Past the end", "segment": [100.0, 110.0]},
                {"category": "chapter", "actionType": "chapter",
                 "description": "  ", "segment": [30.0, 40.0]}]}
        ]"#;
        let chapters = chapters_response(200, "OK", body, "v1", "v1", 100).unwrap();
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "Intro");

        // A stale answer for the previous video drops unparsed,
        // even an error status; a current failure stays an error.
        assert_eq!(
            chapters_response(500, "Error", "down", "v1", "v2", 100).unwrap(),
            vec![]
        );
        assert_eq!(
            chapters_response(200, "OK", "not json", "v1", "v2", 100).unwrap(),
            vec![]
        );
        assert_eq!(
            chapters_response(404, "Not Found", "", "v1", "v1", 100).unwrap(),
            vec![]
        );
        assert!(chapters_response(500, "Error", "down", "v1", "v1", 100).is_err());
        assert!(chapters_response(200, "OK", "{}", "v1", "v1", 100).is_err());

        // The cap stops collection at 512 however long the list.
        let segments: Vec<Value> = (0..600)
            .map(|i| {
                json!({"category": "chapter", "actionType": "chapter",
                       "description": format!("C{i}"), "segment": [i as f64, i as f64 + 0.5]})
            })
            .collect();
        let body = json!([{"videoID": "v1", "segments": segments}]).to_string();
        assert_eq!(
            chapters_response(200, "OK", &body, "v1", "v1", 10_000)
                .unwrap()
                .len(),
            512
        );
    }

    #[test]
    fn dearrow_thumbnail_request_and_response() {
        let data = sponsor_data(json!({"useDeArrowTitles": true}));
        assert_eq!(dearrow_thumbnail_request(&data, "v1", None), None);

        let data = sponsor_data(json!({"useDeArrowThumbnails": true}));
        assert_eq!(
            dearrow_thumbnail_request(&data, "v1", Some(12.0))
                .unwrap()
                .url,
            "https://dearrow-thumb.ajay.app/api/v1/getThumbnail?videoID=v1&time=12"
        );
        assert_eq!(
            dearrow_thumbnail_request(&data, "v1", Some(12.5))
                .unwrap()
                .url,
            "https://dearrow-thumb.ajay.app/api/v1/getThumbnail?videoID=v1&time=12.5"
        );
        assert_eq!(
            dearrow_thumbnail_request(&data, "v1", None).unwrap().url,
            "https://dearrow-thumb.ajay.app/api/v1/getThumbnail?videoID=v1"
        );

        assert_eq!(thumbnail_response(204, "https://x/t.jpg"), None);
        assert_eq!(thumbnail_response(404, ""), None);
        assert_eq!(
            thumbnail_response(200, "https://x/t.jpg").as_deref(),
            Some("https://x/t.jpg")
        );
    }

    #[test]
    fn branding_response_404_is_empty_failure_is_error() {
        assert_eq!(
            branding_response(404, "", "v1").unwrap(),
            Correction::default()
        );
        assert_eq!(branding_response(500, "down", "v1"), Err("HTTP 500".into()));
        assert!(branding_response(200, "not json", "v1").is_err());

        // Prefix map: only this video's entry counts, a missing
        // entry is the empty correction the JS caches.
        let body = r#"{"other": {"titles": [{"title": "Nope", "locked": true}]},
                       "v1": {"titles": [{"title": ">Hello  >World", "votes": 2}],
                              "videoDuration": 61.9, "randomTime": 0.5}}"#;
        let correction = branding_response(200, body, "v1").unwrap();
        assert_eq!(correction.title.as_deref(), Some("Hello  World"));
        assert_eq!(correction.video_duration, Some(61));
        assert_eq!(
            branding_response(200, body, "missing").unwrap(),
            Correction::default()
        );
    }

    #[test]
    fn segments_response_filters_and_reports_errors() {
        assert_eq!(
            segments_response(404, "Not Found", "", "v1").unwrap(),
            vec![]
        );

        let body = r#"[
            {"videoID": "other", "segments": [{"UUID": "a", "category": "sponsor",
             "actionType": "skip", "segment": [0, 5]}]},
            {"videoID": "v1", "segments": [{"UUID": "b", "category": "intro",
             "actionType": "skip", "segment": [5, 9]}]}
        ]"#;
        let segments = segments_response(200, "OK", body, "v1").unwrap();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].uuid, "b");
        assert_eq!((segments[0].start, segments[0].end), (5.0, 9.0));

        assert!(segments_response(200, "OK", "{}", "v1").is_err());
        assert!(segments_response(200, "OK", "nope", "v1").is_err());

        // Plain-text reason stays; an HTML page reduces to its
        // title or the status line; empty body falls back to it.
        assert_eq!(
            segments_response(400, "Bad Request", "  Invalid category  ", "v1"),
            Err("Invalid category".into())
        );
        assert_eq!(
            segments_response(
                502,
                "Bad Gateway",
                "<html><head><title>Down &amp; out</title></head><body>x</body></html>",
                "v1"
            ),
            Err("Down & out".into())
        );
        assert_eq!(
            segments_response(502, "Bad Gateway", "<html><body>proxy</body></html>", "v1"),
            Err("HTTP 502 Bad Gateway".into())
        );
        assert_eq!(
            segments_response(503, "Service Unavailable", "", "v1"),
            Err("HTTP 503 Service Unavailable".into())
        );
        // A stray `<` alone is still plain text.
        assert_eq!(
            segments_response(400, "Bad Request", "start < end required", "v1"),
            Err("start < end required".into())
        );
    }

    #[test]
    fn video_label_request_and_response() {
        let data = sponsor_data(json!({}));
        assert_eq!(sponsor_video_label_request(&data, "6161"), None);

        let data = sponsor_data(json!({"useSponsorBlock": true}));
        let request = sponsor_video_label_request(&data, "6161").unwrap();
        assert_eq!(request.url, "https://sponsor.ajay.app/api/videoLabels/6161");
        assert_eq!(request.cache_key, "https://sponsor.ajay.app:6161");
        assert_eq!(sponsor_video_label_request(&data, "nope"), None);

        // The JS test's prefix list: only this video's row counts,
        // and a row with no segments has no label.
        let body = r#"[
            {"videoID": "aa-1", "segments": [{"UUID": "sponsor-1",
             "category": "sponsor", "actionType": "full", "segment": [0, 0]}]},
            {"videoID": "aa-2", "segments": []}
        ]"#;
        let label = video_label_response(200, "OK", body, "aa-1")
            .unwrap()
            .unwrap();
        assert_eq!(label.uuid, "sponsor-1");
        assert_eq!(label.category, "sponsor");
        assert_eq!(video_label_response(200, "OK", body, "aa-2").unwrap(), None);
        assert_eq!(video_label_response(200, "OK", body, "bb-1").unwrap(), None);
        assert_eq!(
            video_label_response(404, "Not Found", "", "aa-1").unwrap(),
            None
        );

        // Priority beats list order; a missing or null action type
        // counts as full, a skip segment never labels the video.
        let body = r#"[{"videoID": "v1", "segments": [
            {"UUID": "a", "category": "selfpromo", "segment": [0, 0]},
            {"UUID": "b", "category": "sponsor", "actionType": "skip", "segment": [0, 5]},
            {"UUID": "c", "category": "exclusive_access", "actionType": null, "segment": [0, 0]}
        ]}]"#;
        assert_eq!(
            video_label_response(200, "OK", body, "v1")
                .unwrap()
                .unwrap()
                .uuid,
            "c"
        );

        // Failures are errors, never a cached "no label".
        assert_eq!(
            video_label_response(500, "Internal Server Error", "unavailable", "v1"),
            Err("unavailable".into())
        );
        assert!(video_label_response(200, "OK", "{}", "v1").is_err());
        assert!(video_label_response(200, "OK", "nope", "v1").is_err());
    }

    fn innertube_context() -> InnertubeContext {
        InnertubeContext {
            client_name: "WEB".into(),
            client_version: "2.20261223.00.00".into(),
            hl: "en".into(),
            gl: "US".into(),
            visitor_data: Some("visitor-1".into()),
            api_key: Some("key/1".into()),
            client_name_id: None,
        }
    }

    #[test]
    fn api_order_mirrors_get_api_order() {
        let mut data = AppData::default();
        // No preference merged: JS default is local where supported,
        // Invidious only where not; no fallback unless allowed.
        assert_eq!(api_order(&data, true), [Backend::Local]);
        assert_eq!(api_order(&data, false), [Backend::Invidious]);
        data.settings.insert("backendFallback".into(), json!(true));
        assert_eq!(api_order(&data, true), [Backend::Local, Backend::Invidious]);
        // Invidious/Yattee preference flips the order; the local API
        // is then the fallback, still only with permission.
        data.settings
            .insert("backendPreference".into(), json!("yattee"));
        assert_eq!(api_order(&data, true), [Backend::Invidious, Backend::Local]);
        data.settings.insert("backendFallback".into(), json!(false));
        assert_eq!(api_order(&data, true), [Backend::Invidious]);
        assert_eq!(api_order(&data, false), [Backend::Invidious]);
    }

    #[test]
    fn innertube_client_version_resolves_setting_then_injected_then_pinned() {
        // Setting beats injection beats the pinned default.
        assert_eq!(
            innertube_client_version(Some("2.20261223.01.00"), Some("2.20261222.00.00")),
            "2.20261223.01.00"
        );
        assert_eq!(
            innertube_client_version(None, Some("2.20261222.00.00")),
            "2.20261222.00.00"
        );
        assert_eq!(
            innertube_client_version(None, None),
            PINNED_INNERTUBE_CLIENT_VERSION
        );
        // Surrounding whitespace from a carrier is trimmed; other
        // clients' shapes pass too.
        assert_eq!(
            innertube_client_version(Some(" 21.03.36 "), None),
            "21.03.36"
        );
        assert_eq!(innertube_client_version(Some("2.0"), None), "2.0");
        // Invalid candidates fall through instead of reaching a
        // request: empty, non-numeric, header injection, and
        // segment counts outside the client shapes.
        for invalid in [
            "",
            "   ",
            "latest",
            "2.20261223.01.00\r\nX-Injected: 1",
            "2",
            "2.2026.12.23.01.00",
            "2..00",
            "v2.20261223",
        ] {
            assert_eq!(
                innertube_client_version(Some(invalid), None),
                PINNED_INNERTUBE_CLIENT_VERSION,
                "{invalid:?}"
            );
        }
        // An invalid setting does not block a valid injection.
        assert_eq!(
            innertube_client_version(Some("latest"), Some("1.20250219.01.00")),
            "1.20250219.01.00"
        );
    }

    #[test]
    fn innertube_context_and_plan_use_the_pinned_version_without_a_session() {
        let watch = Route::Watch { id: "v1".into() };
        let search = Route::Search {
            query: "lofi".into(),
        };
        let mut data = AppData::default();
        // No session injected: the pinned youtubei.js version
        // still builds a context, but watch/search plan Invidious
        // only, because a plain browser cannot reach Innertube
        // cross-origin (see the dedicated plan test below).
        let context = innertube_context_from_settings(&data).unwrap();
        assert_eq!(context.client_version, PINNED_INNERTUBE_CLIENT_VERSION);
        assert_eq!(context.visitor_data, None);
        assert_eq!(route_backend_plan(&data, &watch), [Backend::Invidious]);
        assert_eq!(route_backend_plan(&data, &search), [Backend::Invidious]);
        // An invalid carrier value resolves to the pinned version
        // instead of reaching a request, and is not a shell
        // transport signal either.
        data.settings
            .insert("innertubeClientVersion".into(), json!("latest"));
        let context = innertube_context_from_settings(&data).unwrap();
        assert_eq!(context.client_version, PINNED_INNERTUBE_CLIENT_VERSION);
        assert_eq!(route_backend_plan(&data, &watch), [Backend::Invidious]);

        data.settings
            .insert("innertubeClientVersion".into(), json!("2.20261223.01.00"));
        data.settings
            .insert("innertubeVisitorData".into(), json!("visitor-1"));
        let context = innertube_context_from_settings(&data).unwrap();
        assert_eq!(context.client_name, "WEB");
        assert_eq!(context.client_version, "2.20261223.01.00");
        assert_eq!(context.hl, "en");
        assert_eq!(context.visitor_data.as_deref(), Some("visitor-1"));
        assert_eq!(context.api_key, None);
        // Local first by default, Invidious joins only with
        // fallback permission; routes the local API cannot answer
        // never plan it.
        assert_eq!(route_backend_plan(&data, &watch), [Backend::Local]);
        data.settings.insert("backendFallback".into(), json!(true));
        assert_eq!(
            route_backend_plan(&data, &search),
            [Backend::Local, Backend::Invidious]
        );
        assert_eq!(
            route_backend_plan(&data, &Route::History),
            [Backend::Invidious]
        );
        data.settings
            .insert("backendPreference".into(), json!("invidious"));
        assert_eq!(
            route_backend_plan(&data, &watch),
            [Backend::Invidious, Backend::Local]
        );

        // The document dispatch refuses routes without a folder.
        assert!(innertube_document_for_route(&Route::History, &json!({}), None).is_err());
        assert!(innertube_document_for_route(&search, &json!({}), None).is_ok());
    }

    #[test]
    fn route_plan_skips_innertube_without_a_shell_transport() {
        let watch = Route::Watch { id: "v1".into() };
        let search = Route::Search {
            query: "lofi".into(),
        };
        // Plain browser: no shell/bridge `innertubeClientVersion`,
        // so even a local preference with fallback allowed plans
        // Invidious only. Innertube never gets tried first (or as
        // the fallback) just to fail CORS against youtube.com.
        let mut data = AppData::default();
        data.settings
            .insert("backendPreference".into(), json!("local"));
        data.settings.insert("backendFallback".into(), json!(true));
        assert_eq!(route_backend_plan(&data, &watch), [Backend::Invidious]);
        assert_eq!(route_backend_plan(&data, &search), [Backend::Invidious]);
        // An invalid carrier value is no transport signal either.
        data.settings
            .insert("innertubeClientVersion".into(), json!("latest"));
        assert_eq!(route_backend_plan(&data, &watch), [Backend::Invidious]);

        // Shell/bridge present: the preference order applies
        // again, local first by default and Invidious first when
        // preferred, the other side only with fallback allowed.
        data.settings
            .insert("innertubeClientVersion".into(), json!("2.20261223.01.00"));
        assert_eq!(
            route_backend_plan(&data, &watch),
            [Backend::Local, Backend::Invidious]
        );
        data.settings
            .insert("backendPreference".into(), json!("invidious"));
        assert_eq!(
            route_backend_plan(&data, &search),
            [Backend::Invidious, Backend::Local]
        );
        data.settings.insert("backendFallback".into(), json!(false));
        assert_eq!(route_backend_plan(&data, &watch), [Backend::Invidious]);
    }

    #[test]
    fn innertube_requests_carry_session_and_bridge_values() {
        let context = innertube_context();
        let player = innertube_player_request(&context, "v1", Some("token-1"), Some(20000));
        assert_eq!(
            player.url,
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false&alt=json&key=key%2F1"
        );
        assert!(player
            .headers
            .contains(&("X-Youtube-Client-Name".into(), "1".into())));
        assert!(player
            .headers
            .contains(&("X-Goog-Visitor-Id".into(), "visitor-1".into())));
        assert!(player
            .headers
            .contains(&("X-Youtube-Client-Version".into(), "2.20261223.00.00".into())));
        assert_eq!(player.body["videoId"], "v1");
        assert_eq!(player.body["context"]["client"]["clientName"], "WEB");
        assert_eq!(
            player.body["context"]["client"]["clientVersion"],
            "2.20261223.00.00"
        );

        // A context whose carrier never filled the version (or
        // filled it with junk) sends the pinned version in both
        // the header and the body, on player and search alike.
        for carrier in ["", "latest"] {
            let mut bare = innertube_context();
            bare.client_version = carrier.into();
            let player = innertube_player_request(&bare, "v1", None, None);
            assert!(player.headers.contains(&(
                "X-Youtube-Client-Version".into(),
                PINNED_INNERTUBE_CLIENT_VERSION.into()
            )));
            assert_eq!(
                player.body["context"]["client"]["clientVersion"],
                PINNED_INNERTUBE_CLIENT_VERSION
            );
            let search = innertube_search_request(&bare, "lofi", None, None).unwrap();
            assert_eq!(
                search.body["context"]["client"]["clientVersion"],
                PINNED_INNERTUBE_CLIENT_VERSION
            );
        }
        assert_eq!(
            player.body["serviceIntegrityDimensions"]["poToken"],
            "token-1"
        );
        assert_eq!(
            player.body["playbackContext"]["contentPlaybackContext"]["signatureTimestamp"],
            20000
        );

        let search = innertube_search_request(&context, "lofi", Some("EgIQAQ=="), None).unwrap();
        assert!(search.url.contains("/youtubei/v1/search?"));
        assert_eq!(search.body["query"], "lofi");
        assert_eq!(search.body["params"], "EgIQAQ==");
        let next = innertube_search_request(&context, "", None, Some("tok-2")).unwrap();
        assert_eq!(next.body["continuation"], "tok-2");
        assert!(next.body.get("query").is_none());
        assert!(innertube_search_request(&context, "  ", None, None).is_none());

        // Only watch/search routes answer locally yet.
        assert!(innertube_request_for_route(&context, &Route::Watch { id: "v1".into() }).is_some());
        assert!(innertube_request_for_route(
            &context,
            &Route::Search {
                query: "lofi".into()
            }
        )
        .is_some());
        assert!(innertube_request_for_route(&context, &Route::History).is_none());
        assert!(innertube_request_for_route(
            &context,
            &Route::Channel {
                id: "UC1".into(),
                tab: None
            }
        )
        .is_none());
    }

    #[test]
    fn innertube_search_document_feeds_the_search_screen() {
        // Same fixture shape as the net crate's parser test.
        let raw = json!({
            "estimatedResults": "12345",
            "contents": { "twoColumnSearchResultsRenderer": {
                "primaryContents": { "sectionListRenderer": { "contents": [
                    { "itemSectionRenderer": { "contents": [
                        { "videoRenderer": {
                            "videoId": "aqz-KE-bpKQ",
                            "title": { "runs": [{ "text": "Big Buck Bunny" }] },
                            "ownerText": { "runs": [{
                                "text": "Blender",
                                "navigationEndpoint": { "browseEndpoint": {
                                    "browseId": "UCSMOQeBJ2RAnuFungnQOxLg"
                                } }
                            }] },
                            "lengthText": { "simpleText": "10:34" },
                            "viewCountText": { "simpleText": "1,234,567 views" },
                            "publishedTimeText": { "simpleText": "16 years ago" },
                            "thumbnail": { "thumbnails": [
                                { "url": "https://i.ytimg.com/vi/aqz-KE-bpKQ/default.jpg",
                                  "width": 120, "height": 90 }
                            ] }
                        } },
                        { "channelRenderer": {
                            "channelId": "UCSMOQeBJ2RAnuFungnQOxLg",
                            "title": { "simpleText": "Blender" },
                            "subscriberCountText": { "simpleText": "1.2M subscribers" }
                        } }
                    ] } },
                    { "continuationItemRenderer": {
                        "continuationEndpoint": { "continuationCommand": {
                            "token": "continuation-1"
                        } }
                    } }
                ] } }
            } }
        });
        let doc = innertube_search_document(&raw).unwrap();
        let items = page_items(&doc);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["type"], "video");
        assert_eq!(items[0]["videoId"], "aqz-KE-bpKQ");
        assert_eq!(items[0]["authorId"], "UCSMOQeBJ2RAnuFungnQOxLg");
        assert_eq!(items[0]["lengthSeconds"], 634);
        assert_eq!(items[0]["viewCount"], 1_234_567);
        assert_eq!(items[1]["type"], "channel");
        assert_eq!(
            continuation_from_document(&doc).as_deref(),
            Some("continuation-1")
        );
        // Rows dedupe by the same IDs Invidious rows use.
        let mut shown = items.to_vec();
        assert_eq!(merge_page_items(&mut shown, items), 0);

        let error = json!({ "error": { "code": 400, "message": "bad" } });
        assert_eq!(innertube_search_document(&error), Err("bad".into()));
    }

    #[test]
    fn innertube_search_document_keeps_shorts_and_compact_counts() {
        let raw = json!({ "contents": [
            { "videoRenderer": {
                "videoId": "premiere1",
                "title": { "simpleText": "Soon" },
                "viewCountText": { "simpleText": "1.2M views" },
                "upcomingEventData": { "startTime": "1800000000" }
            } },
            { "shortsLockupViewModel": {
                "accessibilityText": "A short, 1.2 thousand views - play Short",
                "onTap": { "innertubeCommand": {
                    "reelWatchEndpoint": { "videoId": "short1" }
                } },
                "overlayMetadata": {
                    "secondaryText": { "content": "1.2K views" }
                }
            } },
            { "reelItemRenderer": {
                "videoId": "short2",
                "headline": { "simpleText": "Reel" },
                "viewCountText": { "simpleText": "No views" }
            } }
        ] });
        let doc = innertube_search_document(&raw).unwrap();
        let items = page_items(&doc);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["viewCount"], 1_200_000);
        assert_eq!(items[0]["isUpcoming"], true);
        assert_eq!(items[0]["premiereTimestamp"], 1_800_000_000u64);
        assert_eq!(items[1]["videoId"], "short1");
        assert_eq!(items[1]["title"], "A short");
        assert_eq!(items[1]["viewCount"], 1200);
        assert_eq!(items[1]["isShort"], true);
        assert_eq!(items[2]["videoId"], "short2");
        assert_eq!(items[2]["viewCount"], 0);
        assert_eq!(items[2]["isShort"], true);
    }

    #[test]
    fn innertube_player_document_reports_its_route() {
        // The bundled plain-web dist assets: the document's
        // bgutils default when no local source survives.
        let bundled_bgutils = json!({
            "botguard": "./bgutils/botguard.js",
            "utils": "./bgutils/utils.js",
            "webpo": "./bgutils/webpo.js",
        });
        // The 2026-12-23 harness shape: OK, adaptive formats with no
        // URLs, one server-ABR URL. SABR is reported, not playable.
        let adaptive: Vec<Value> = (0..14)
            .map(|index| json!({ "itag": 140 + index, "mimeType": "audio/mp4", "bitrate": 128000 }))
            .collect();
        let mut raw = json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": {
                "videoId": "jNQXAC9IVRw", "title": "Me at the zoo",
                "author": "jawed", "channelId": "UC4QobU6STFB0P71PMvOGN5A",
                "lengthSeconds": "19", "viewCount": "400000000", "isLive": false,
                "shortDescription": "first video",
                "thumbnail": { "thumbnails": [{ "url": "https://i.ytimg.com/x.jpg" }] }
            },
            "streamingData": {
                "adaptiveFormats": adaptive,
                "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1"
            },
            "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
                { "baseUrl": "https://www.youtube.com/api/timedtext?v=jNQXAC9IVRw",
                  "name": { "simpleText": "English" }, "languageCode": "en" }
            ] } }
        });
        let doc = innertube_player_document(&raw, None).unwrap();
        assert_eq!(doc["playbackRoute"], "sabr");
        assert_eq!(doc["authorId"], "UC4QobU6STFB0P71PMvOGN5A");
        assert_eq!(doc["lengthSeconds"], 19);
        assert_eq!(doc["adaptiveFormats"], json!([]));
        assert_eq!(doc["captions"][0]["languageCode"], "en");
        assert_eq!(
            doc["serverAbrStreamingUrl"],
            "https://rr.example/videoplayback?sabr=1"
        );
        // A bare /player answer carries no mint data, so none is
        // invented for the document; bgutils alone defaults to
        // the bundled dist assets.
        assert!(doc.get("initialAttestationData").is_none());
        assert!(doc.get("ytConfig").is_none());
        assert_eq!(doc["bgutilsUrls"], bundled_bgutils);

        // Adaptive formats with init/index ranges are SABR
        // streams: their manifest fields survive into the
        // document (still no URL, still route `sabr`, never
        // `direct`), and the ustreamer config rides as sabrData,
        // so the watch player can build the SABR manifest from
        // this document alone.
        raw["streamingData"]["adaptiveFormats"] = json!([
            { "itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"",
              "bitrate": 4000000, "width": 1920, "height": 1080, "fps": 30,
              "qualityLabel": "1080p", "approxDurationMs": "100500",
              "lastModified": "1700000000000",
              "initRange": { "start": "0", "end": "740" },
              "indexRange": { "start": "741", "end": "2000" } },
            { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
              "bitrate": 128000, "audioSampleRate": "44100", "audioChannels": 2,
              "approxDurationMs": "100000",
              "audioTrack": { "displayName": "English" },
              "initRange": { "start": "0", "end": "600" },
              "indexRange": { "start": "601", "end": "1500" } }
        ]);
        raw["playerConfig"] = json!({ "mediaCommonConfig": {
            "mediaUstreamerRequestConfig": {
                "videoPlaybackUstreamerConfig": "config-1" } } });
        let doc = innertube_player_document(&raw, None).unwrap();
        assert_eq!(doc["playbackRoute"], "sabr");
        let rows = doc["adaptiveFormats"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0]["url"].is_null());
        // String offsets normalize to numbers the manifest reads.
        assert_eq!(rows[0]["initRange"], json!({ "start": 0, "end": 740 }));
        assert_eq!(rows[0]["indexRange"], json!({ "start": 741, "end": 2000 }));
        assert_eq!(rows[0]["lastModified"], "1700000000000");
        assert_eq!(rows[0]["approxDurationMs"], 100500);
        assert_eq!(rows[1]["audioSampleRate"], 44100);
        assert_eq!(rows[1]["label"], "English");
        assert_eq!(doc["sabrData"]["ustreamerConfig"], "config-1");

        // Mint data a shell/bridge merge already put on the raw
        // answer rides into the document verbatim, under the
        // names `sabr_mint_request` reads.
        raw["initialAttestationData"] =
            json!({ "R": { "bgChallenge": { "program": "p" } }, "T": "eacr" });
        raw["ytConfig"] = json!({ "EVENT_ID": "e1" });
        raw["context"] = json!({ "client": { "clientName": "WEB" } });
        // A remote bgutils URL is not the vendored asset: it
        // drops, and with no local source left the bundled
        // defaults fill all three keys.
        raw["bgutilsUrls"] = json!({ "botguard": "https://example.invalid/botguard.js" });
        let doc = innertube_player_document(&raw, None).unwrap();
        assert_eq!(doc["initialAttestationData"], raw["initialAttestationData"]);
        assert_eq!(doc["ytConfig"], raw["ytConfig"]);
        assert_eq!(doc["context"], raw["context"]);
        assert_eq!(doc["bgutilsUrls"], bundled_bgutils);

        // Malformed mint data drops out instead of reaching the
        // mint: no object `R`, no attestation.
        raw["initialAttestationData"] = json!({ "R": "challenge" });
        raw["ytConfig"] = json!("config");
        let doc = innertube_player_document(&raw, None).unwrap();
        assert!(doc.get("initialAttestationData").is_none());
        assert!(doc.get("ytConfig").is_none());

        // Direct and ciphered formats route apart; only direct URLs
        // enter the stream lists screens play from.
        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4", "height": 360,
              "qualityLabel": "360p", "url": "https://rr.example/v18" }
        ]);
        let doc = innertube_player_document(&raw, None).unwrap();
        assert_eq!(doc["playbackRoute"], "direct");
        assert_eq!(doc["formatStreams"][0]["url"], "https://rr.example/v18");
        assert_eq!(doc["formatStreams"][0]["type"], "video/mp4");

        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4",
              "signatureCipher": "s=abc&sp=sig&url=https://rr.example/v18" }
        ]);
        let doc = innertube_player_document(&raw, None).unwrap();
        assert_eq!(doc["playbackRoute"], "needsDecipher");
        assert_eq!(doc["cipheredFormatCount"], 1);
        assert_eq!(doc["formatStreams"], json!([]));

        // A PO token on the raw answer never enters the
        // document, and empty attestation/bgutils shapes stay
        // unusable: no object `R` drops the attestation, a
        // non-object or empty `bgutilsUrls` leaves no local
        // source, so the bundled defaults fill it.
        let mut enriched = raw.clone();
        enriched["poToken"] = json!("token-secret");
        enriched["initialAttestationData"] = json!({});
        enriched["bgutilsUrls"] = json!("https://example.invalid/b.js");
        let doc = innertube_player_document(&enriched, None).unwrap();
        assert!(doc.get("poToken").is_none());
        assert!(!doc.to_string().contains("token-secret"), "{doc}");
        assert!(doc.get("initialAttestationData").is_none());
        assert_eq!(doc["bgutilsUrls"], bundled_bgutils);
        enriched["initialAttestationData"] = json!({ "R": null });
        enriched["bgutilsUrls"] = json!({});
        let doc = innertube_player_document(&enriched, None).unwrap();
        assert!(doc.get("initialAttestationData").is_none());
        assert_eq!(doc["bgutilsUrls"], bundled_bgutils);

        // Configured local bgutils builds fill the document per
        // key, trimmed, winning over a raw-carried set; junk keys
        // drop, and a key the config lacks (or leaves blank)
        // falls back to the raw set.
        raw["bgutilsUrls"] = json!({
            "botguard": "/bgutils/botguard.js",
            "webpo": "bgutils/webpo.js",
        });
        let configured = json!({
            "botguard": " ./bgutils/botguard.js ",
            "utils": "tauri://localhost/bgutils/utils.js",
            "webpo": "  ",
            "extra": "./bgutils/extra.js",
        });
        let doc = innertube_player_document(&raw, Some(&configured)).unwrap();
        assert_eq!(
            doc["bgutilsUrls"],
            json!({
                "botguard": "./bgutils/botguard.js",
                "utils": "tauri://localhost/bgutils/utils.js",
                "webpo": "bgutils/webpo.js",
            })
        );
        // The shell's other local spellings enter as supplied.
        let configured = json!({
            "botguard": "asset://localhost/bgutils/botguard.js",
            "utils": "http://tauri.localhost/bgutils/utils.js",
            "webpo": "file:///opt/app/bgutils/webpo.js",
        });
        let doc = innertube_player_document(&raw, Some(&configured)).unwrap();
        assert_eq!(doc["bgutilsUrls"], configured);
        // Remote and swapped-module values drop per key without
        // failing the document: a remote configured botguard
        // falls back to the raw local one, a `file:` utils with a
        // query drops, and the partial local set that remains is
        // not padded with defaults.
        raw["bgutilsUrls"] = json!({
            "botguard": "/bgutils/botguard.js",
            "utils": "https://example.invalid/bgutils/utils.js",
        });
        let configured = json!({
            "botguard": "https://example.invalid/bgutils/botguard.js",
            "utils": "file:///opt/app/bgutils/utils.js?v=1",
            "webpo": "./bgutils/webpo.js",
        });
        let doc = innertube_player_document(&raw, Some(&configured)).unwrap();
        assert_eq!(
            doc["bgutilsUrls"],
            json!({
                "botguard": "/bgutils/botguard.js",
                "webpo": "./bgutils/webpo.js",
            })
        );
        // Every value remote, swapped, or carrying a hash: no
        // local source survives, so the bundled defaults fill
        // all three keys.
        raw.as_object_mut().unwrap().remove("bgutilsUrls");
        let configured = json!({
            "botguard": "https://example.invalid/bgutils/botguard.js",
            "utils": "./bgutils/botguard.js",
            "webpo": "file:///opt/app/bgutils/webpo.js#frag",
        });
        let doc = innertube_player_document(&raw, Some(&configured)).unwrap();
        assert_eq!(doc["bgutilsUrls"], bundled_bgutils);
        // No config and no raw set: the bundled defaults, even
        // when the config carries only junk values.
        let doc = innertube_player_document(&raw, Some(&json!({ "utils": 7 }))).unwrap();
        assert_eq!(doc["bgutilsUrls"], bundled_bgutils);

        // Unplayable is a document with its reason; an Innertube
        // error payload and a shapeless answer are errors.
        let doc = innertube_player_document(
            &json!({
                "playabilityStatus": {
                    "status": "LOGIN_REQUIRED",
                    "reason": "Sign in to confirm you're not a bot"
                }
            }),
            None,
        )
        .unwrap();
        assert_eq!(doc["playbackRoute"], "unplayable");
        assert_eq!(
            doc["playabilityReason"],
            "Sign in to confirm you're not a bot"
        );
        assert!(innertube_player_document(&json!({}), None).is_err());
        assert_eq!(
            innertube_player_document(&json!({ "error": { "message": "bad" } }), None),
            Err("bad".into())
        );
    }

    #[test]
    fn raw_attestation_matches_what_the_mint_reads() {
        // Direct challenge: interpreter URL unwrapped, protocol
        // filled in, program and globalName present.
        let direct = json!({ "R": { "bgChallenge": {
            "interpreterUrl": {
                "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                    "//www.youtube.com/js/bg.js" },
            "program": "p", "globalName": "g" } }, "T": "eacr" });
        let attestation = raw_attestation(&direct).unwrap();
        assert_eq!(
            attestation.interpreter_url.as_deref(),
            Some("https://www.youtube.com/js/bg.js")
        );
        assert!(!attestation.needs_challenge_refresh());
        assert_eq!(attestation.data, direct);

        // No interpreter URL yet: refreshable through /att/get
        // with the T token, the shape the watch page ships.
        let refreshable = json!({ "R": { "bgChallenge": { "program": "p" } }, "T": "eacr" });
        let attestation = raw_attestation(&refreshable).unwrap();
        assert!(attestation.needs_challenge_refresh());

        // Everything the mint would refuse is refused here, named.
        for (value, missing) in [
            (json!({}), "R.bgChallenge"),
            (json!({ "R": {} }), "R.bgChallenge"),
            (json!({ "R": { "bgChallenge": {} } }), "no T token"),
            (
                json!({ "R": { "bgChallenge": {
                    "interpreterUrl": {
                        "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                            "https://example.invalid/bg.js" },
                    "globalName": "g" } } }),
                "no program",
            ),
            (
                json!({ "R": { "bgChallenge": {
                    "interpreterUrl": {
                        "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                            "https://example.invalid/bg.js" },
                    "program": "p" } } }),
                "no globalName",
            ),
        ] {
            let error = raw_attestation(&value).unwrap_err();
            assert!(error.contains(missing), "{error}");
        }
    }

    #[test]
    fn merge_raw_attestation_fills_only_missing_or_unusable_fields() {
        let attestation =
            |token: &str| json!({ "R": { "bgChallenge": { "program": "p" } }, "T": token });
        let produced = json!({
            "initialAttestationData": attestation("produced"),
            "ytConfig": { "EVENT_ID": "produced" },
            "context": { "client": { "clientName": "WEB" } },
            // Not mint fields the merge may carry: the document's
            // own bgutils/SABR data wins by never being touched,
            // and a token or junk key never enters the document.
            "bgutilsUrls": { "botguard": "https://example.invalid/botguard.js" },
            "sabrData": { "ustreamerConfig": "produced" },
            "poToken": "token-secret",
            "challengeFromAttGet": true,
        });

        // A bare player document gains exactly the three mint
        // fields; merging the same result again changes nothing.
        let mut doc = json!({ "videoId": "jNQXAC9IVRw", "playbackRoute": "sabr" });
        assert!(merge_raw_attestation_into_player_document(
            &mut doc, &produced
        ));
        assert_eq!(doc["initialAttestationData"], attestation("produced"));
        assert_eq!(doc["ytConfig"], json!({ "EVENT_ID": "produced" }));
        assert_eq!(doc["context"], json!({ "client": { "clientName": "WEB" } }));
        assert!(doc.get("bgutilsUrls").is_none());
        assert!(doc.get("sabrData").is_none());
        assert!(!doc.to_string().contains("token-secret"), "{doc}");
        assert!(!merge_raw_attestation_into_player_document(
            &mut doc, &produced
        ));

        // Valid fields already on the document are kept, even
        // when the produced values differ, and the document's
        // bgutilsUrls/sabrData survive byte for byte.
        let mut doc = json!({
            "initialAttestationData": attestation("existing"),
            "ytConfig": { "EVENT_ID": "existing" },
            "context": { "client": { "clientName": "MWEB" } },
            "bgutilsUrls": { "botguard": "./bgutils/botguard.js" },
            "sabrData": { "ustreamerConfig": "existing" },
        });
        let before = doc.clone();
        assert!(!merge_raw_attestation_into_player_document(
            &mut doc, &produced
        ));
        assert_eq!(doc, before);

        // Unusable fields are replaced per field: an attestation
        // `raw_attestation` refuses, an empty ytConfig, and a
        // non-object context do not block the produced values,
        // while bgutilsUrls/sabrData stay the document's own.
        let mut doc = json!({
            "initialAttestationData": { "R": { "bgChallenge": {} } },
            "ytConfig": {},
            "context": "junk",
            "bgutilsUrls": { "botguard": "./bgutils/botguard.js" },
            "sabrData": { "ustreamerConfig": "existing" },
        });
        assert!(merge_raw_attestation_into_player_document(
            &mut doc, &produced
        ));
        assert_eq!(doc["initialAttestationData"], attestation("produced"));
        assert_eq!(doc["ytConfig"], json!({ "EVENT_ID": "produced" }));
        assert_eq!(doc["context"], json!({ "client": { "clientName": "WEB" } }));
        assert_eq!(
            doc["bgutilsUrls"],
            json!({ "botguard": "./bgutils/botguard.js" })
        );
        assert_eq!(doc["sabrData"], json!({ "ustreamerConfig": "existing" }));

        // Fields merge independently: a valid ytConfig is kept
        // while a missing attestation fills and a junk produced
        // context stays absent.
        let mut doc = json!({ "ytConfig": { "EVENT_ID": "existing" } });
        let partial = json!({
            "initialAttestationData": attestation("produced"),
            "ytConfig": { "EVENT_ID": "produced" },
            "context": [],
        });
        assert!(merge_raw_attestation_into_player_document(
            &mut doc, &partial
        ));
        assert_eq!(doc["initialAttestationData"], attestation("produced"));
        assert_eq!(doc["ytConfig"], json!({ "EVENT_ID": "existing" }));
        assert!(doc.get("context").is_none());
    }

    #[test]
    fn merge_raw_attestation_drops_junk_and_never_invents_fields() {
        // Every produced field unusable: nothing fills, nothing
        // is removed, and produced bgutilsUrls/sabrData do not
        // replace the document's own.
        let mut doc = json!({
            "initialAttestationData": { "R": "challenge" },
            "bgutilsUrls": { "botguard": "./bgutils/botguard.js" },
            "sabrData": { "ustreamerConfig": "existing" },
        });
        let before = doc.clone();
        let junk = json!({
            "initialAttestationData": { "R": { "bgChallenge": {} } },
            "ytConfig": "config",
            "context": null,
            "bgutilsUrls": { "botguard": "https://example.invalid/botguard.js" },
            "sabrData": { "ustreamerConfig": "produced" },
        });
        assert!(!merge_raw_attestation_into_player_document(&mut doc, &junk));
        assert_eq!(doc, before);

        // Empty objects are not a config or a context, on either
        // side of the merge.
        let mut doc = json!({ "ytConfig": {}, "context": {} });
        let empty = json!({ "ytConfig": {}, "context": {} });
        assert!(!merge_raw_attestation_into_player_document(
            &mut doc, &empty
        ));
        assert_eq!(doc, json!({ "ytConfig": {}, "context": {} }));

        // A non-object produced value merges nothing, and a
        // non-object document is left exactly as it was instead
        // of being replaced by a mint-fields object.
        let produced = json!({
            "initialAttestationData":
                { "R": { "bgChallenge": { "program": "p" } }, "T": "eacr" },
            "ytConfig": { "EVENT_ID": "e1" },
            "context": { "client": { "clientName": "WEB" } },
        });
        for junk in [json!(null), json!([]), json!("attestation"), json!(7)] {
            let mut doc = json!({ "videoId": "jNQXAC9IVRw" });
            assert!(!merge_raw_attestation_into_player_document(&mut doc, &junk));
            assert_eq!(doc, json!({ "videoId": "jNQXAC9IVRw" }));
        }
        for mut doc in [json!(null), json!([]), json!("document")] {
            let before = doc.clone();
            assert!(!merge_raw_attestation_into_player_document(
                &mut doc, &produced
            ));
            assert_eq!(doc, before);
        }
    }

    #[test]
    fn vod_segment_layout_validates_ranges_and_index_kind() {
        let mp4 = json!({
            "mimeType": "video/mp4; codecs=\"avc1.640028\"",
            "initRange": { "start": "0", "end": "740" },
            "indexRange": { "start": 741, "end": 2000 }
        });
        let layout = vod_segment_layout(&mp4).unwrap();
        assert_eq!(layout.kind, VodSegmentIndexKind::Sidx);
        assert_eq!(layout.init.byte_len(), 741);
        assert_eq!(layout.index.byte_len(), 1260);

        let webm = json!({
            "mimeType": "audio/webm; codecs=\"opus\"",
            "initRange": { "start": 0, "end": 99 },
            "indexRange": { "start": 100, "end": 199 }
        });
        assert_eq!(
            vod_segment_layout(&webm).unwrap().kind,
            VodSegmentIndexKind::Cues
        );

        // Slicing names the range a short buffer cannot cover.
        let buffer = vec![0u8; 1000];
        let error = layout.slice(&buffer).unwrap_err();
        assert!(error.contains("index range 741-2000"), "{error}");
        let buffer = vec![0u8; 2001];
        let (init, index) = layout.slice(&buffer).unwrap();
        assert_eq!((init.len(), index.len()), (741, 1260));

        for (format, missing) in [
            (
                json!({ "mimeType": "video/mp4",
                        "indexRange": { "start": 0, "end": 1 } }),
                "no initRange",
            ),
            (
                json!({ "mimeType": "video/mp4",
                        "initRange": { "start": 10, "end": 9 },
                        "indexRange": { "start": 0, "end": 1 } }),
                "before it starts",
            ),
            (
                json!({ "mimeType": "video/mp4",
                        "initRange": { "start": "x", "end": 9 },
                        "indexRange": { "start": 0, "end": 1 } }),
                "not a byte offset",
            ),
            (
                json!({ "mimeType": "application/x-mpegURL",
                        "initRange": { "start": 0, "end": 9 },
                        "indexRange": { "start": 10, "end": 19 } }),
                "no sidx or cues",
            ),
        ] {
            let error = vod_segment_layout(&format).unwrap_err();
            assert!(error.contains(missing), "{error}");
        }
    }

    #[test]
    fn innertube_player_document_live_and_segment_index_parity() {
        // Offline parity fixture, live arm: self-initializing
        // formats with no URL, ranges, or segments, paced only by
        // `targetDurationSec`, plus the itag-387 caption format.
        // None of them may drop out of the watch document, and the
        // live target is the largest format pacing
        // (`getSabrLiveTargetDuration`).
        let raw = json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": {
                "videoId": "live1", "title": "Live", "author": "a",
                "channelId": "UC1", "lengthSeconds": "0", "isLive": true
            },
            "streamingData": {
                "serverAbrStreamingUrl":
                    "https://rr.example/videoplayback?source=yt_live_broadcast",
                "adaptiveFormats": [
                    { "itag": 248, "mimeType": "video/webm; codecs=\"vp9\"",
                      "bitrate": 2500000, "width": 1280, "height": 720,
                      "targetDurationSec": 4 },
                    { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"",
                      "bitrate": 160000, "audioSampleRate": "48000",
                      "targetDurationSec": 5 },
                    { "itag": 387, "mimeType": "text/vtt", "language": "en",
                      "captionTrack": { "displayName": "English" } }
                ]
            }
        });
        let doc = innertube_player_document(&raw, None).unwrap();
        assert_eq!(doc["playbackRoute"], "sabr");
        assert_eq!(doc["liveNow"], true);
        assert_eq!(doc["liveTargetDurationSec"], 5.0);
        let rows = doc["adaptiveFormats"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["targetDurationSec"], 4.0);
        assert!(rows[0]["initRange"].is_null());
        assert!(rows[0]["indexRange"].is_null());
        assert!(rows[0]["segments"].is_null());
        assert!(rows[0]["segmentIndexKind"].is_null());
        assert_eq!(rows[2]["label"], "English");

        // VOD arm: a format without measured segments names the
        // index they are derived from (`sidx` for MP4, cues for
        // WebM); a measured format keeps its segments verbatim and
        // needs no ranges; no live target is invented off-live.
        let raw = json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": {
                "videoId": "vod1", "title": "VOD", "author": "a",
                "channelId": "UC1", "lengthSeconds": "100", "isLive": false
            },
            "streamingData": {
                "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
                "adaptiveFormats": [
                    { "itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                      "initRange": { "start": "0", "end": "740" },
                      "indexRange": { "start": "741", "end": "2000" } },
                    { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"",
                      "initRange": { "start": 0, "end": 99 },
                      "indexRange": { "start": 100, "end": 199 } },
                    { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                      "targetDurationSec": 10,
                      "segments": [{ "startTime": 0, "endTime": 10 }] }
                ]
            }
        });
        let doc = innertube_player_document(&raw, None).unwrap();
        assert!(doc["liveTargetDurationSec"].is_null());
        let rows = doc["adaptiveFormats"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["segmentIndexKind"], "sidx");
        assert_eq!(rows[1]["segmentIndexKind"], "cues");
        assert_eq!(
            rows[2]["segments"],
            json!([{ "startTime": 0, "endTime": 10 }])
        );
        assert!(rows[2]["segmentIndexKind"].is_null());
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
    fn popular_feed_filters_normalizes_and_dedupes() {
        let doc = popular_feed_document(
            &json!([
                { "type": "video", "videoId": "v1", "title": "One", "authorId": "",
                  "published": 1_700_000_000, "liveNow": false },
                { "type": "video", "videoId": "v1", "title": "Dupe" },
                { "type": "shortVideo", "videoId": "s1", "published": 1_700_000_100 },
                { "type": "channel", "authorId": "UC1", "author": "Chan" },
                { "type": "hashtag", "title": "#x" },
                { "type": "video", "videoId": "live1", "liveNow": true,
                  "premiereTimestamp": 1_700_000_200, "published": 1_600_000_000 },
            ]),
            1_800_000_000_000,
        )
        .unwrap();
        let results = doc["results"].as_array().unwrap();
        assert_eq!(results.len(), 4);
        assert_eq!(results[0]["published"], json!(1_700_000_000_000.0));
        assert_eq!(results[0]["isPremiere"], json!(false));
        // Live rows stamp now and flag the premiere.
        assert_eq!(results[3]["published"], json!(1_800_000_000_000.0));
        assert_eq!(results[3]["isPremiere"], json!(true));
        assert_eq!(doc["videos"].as_array().unwrap().len(), 3);
        assert_eq!(
            popular_feed_document(&json!({ "error": "Instance down" }), 0),
            Err("Instance down".into())
        );
        assert!(popular_feed_document(&json!({ "videos": [] }), 0).is_err());
        assert_eq!(
            route_api_urls("https://inv.example", &Route::Popular),
            ["https://inv.example/api/v1/popular"]
        );
        let merged = merge_route_documents(
            &Route::Popular,
            vec![json!([{ "type": "video", "videoId": "v9" }])],
        )
        .unwrap();
        assert_eq!(merged["videos"][0]["videoId"], "v9");
    }

    #[test]
    fn trending_requests_and_document_mirror_get_local_trending() {
        let context = innertube_context();
        let gaming = innertube_trending_request(&context, "MY", "gaming").unwrap();
        assert!(gaming.url.contains("/youtubei/v1/browse"));
        assert_eq!(gaming.body["browseId"], "UCOpNcN46UbXVtpKMrmU4Abg");
        assert_eq!(gaming.body["params"], "Egh0cmVuZGluZ7gBAJIDAPIGBAoCMgA");
        let music = innertube_trending_request(&context, "MY", "music").unwrap();
        assert_eq!(music.body["browseId"], "FEmusic_charts");
        assert_eq!(music.body["formData"]["selectedValues"], json!(["MY"]));
        assert_eq!(music.body["context"]["client"]["clientName"], "YTMUSIC");
        assert_eq!(
            innertube_trending_request(&context, "MY", "news"),
            Err("Unknown trending tab".into())
        );

        let chart_item = |id: &str, page_type: &str| {
            json!({ "musicTwoRowItemRenderer": {
                "navigationEndpoint": { "browseEndpoint": {
                    "browseId": id,
                    "browseEndpointContextSupportedConfigs": {
                        "browseEndpointContextMusicConfig": { "pageType": page_type }
                    }
                } }
            } })
        };
        let charts = json!({ "contents": [
            chart_item("VLPLdaily", "MUSIC_PAGE_TYPE_PLAYLIST"),
            chart_item("VLOLAK5uy_trending", "MUSIC_PAGE_TYPE_PLAYLIST"),
            chart_item("UCartist", "MUSIC_PAGE_TYPE_ARTIST"),
        ] });
        assert_eq!(
            innertube_music_chart_playlist_id(&charts).unwrap(),
            "VLOLAK5uy_trending"
        );
        assert_eq!(
            innertube_music_chart_playlist_id(&json!({ "contents": [] })),
            Err("No music chart found".into())
        );
        assert_eq!(
            innertube_playlist_browse_request(&context, "VLOLAK5uy_trending").body["browseId"],
            "VLOLAK5uy_trending"
        );
        assert_eq!(
            innertube_playlist_browse_request(&context, "PL1").body["browseId"],
            "VLPL1"
        );

        let raw = json!({ "contents": [
            { "videoRenderer": { "videoId": "v1", "title": { "simpleText": "One" },
                "lengthText": { "simpleText": "3:33" },
                "viewCountText": { "simpleText": "1.2M views" } } },
            { "lockupViewModel": {
                "contentId": "v2", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                "metadata": { "lockupMetadataViewModel": {
                    "title": { "content": "Two" },
                    "metadata": { "contentMetadataViewModel": { "metadataRows": [
                        { "metadataParts": [{ "text": { "content": "Chan" } }] },
                        { "metadataParts": [
                            { "text": { "content": "3K views" } },
                            { "text": { "content": "2 days ago" } }
                        ] }
                    ] } }
                } },
                "contentImage": { "thumbnailViewModel": {
                    "image": { "sources": [{ "url": "https://img/v2" }] },
                    "overlays": [{ "thumbnailOverlayBadgeViewModel": {
                        "thumbnailBadges": [{ "thumbnailBadgeViewModel": { "text": "4:05" } }]
                    } }]
                } }
            } },
            { "playlistVideoRenderer": { "videoId": "v1", "title": { "simpleText": "Dupe" } } },
            { "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "v3" },
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{ "text": "Three" }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{ "text": "Artist" }] } } }
                ],
                "fixedColumns": [
                    { "musicResponsiveListItemFixedColumnRenderer": {
                        "text": { "runs": [{ "text": "2:10" }] } } }
                ]
            } },
            { "continuationItemRenderer": { "continuationEndpoint": {
                "continuationCommand": { "token": "next-1" } } } },
        ] });
        let doc = innertube_trending_document(&raw).unwrap();
        let videos = doc["videos"].as_array().unwrap();
        assert_eq!(videos.len(), 3);
        assert_eq!(videos[1]["title"], "Two");
        assert_eq!(videos[1]["author"], "Chan");
        assert_eq!(videos[1]["lengthSeconds"], json!(245));
        assert_eq!(videos[1]["viewCount"], json!(3000));
        assert_eq!(videos[2]["author"], "Artist");
        assert_eq!(doc["continuation"], "next-1");
        assert_eq!(
            innertube_trending_document(&json!({
                "alerts": [{ "alertRenderer": { "text": { "simpleText": "Channel gone" } } }]
            })),
            Err("Channel gone".into())
        );
    }

    #[test]
    fn subscription_feed_merges_backends_and_collects_errors() {
        let mut data = AppData::default();
        data.profiles[0].subscriptions = vec![
            json!({ "id": "UCaaa", "name": "A" }),
            json!({ "id": "UCbbb", "name": "B", "feedTypes": ["shorts"] }),
            json!({ "id": "UCaaa", "name": "A again" }),
            json!({ "id": "", "name": "No id" }),
        ];
        // B opted out of videos; the duplicate and id-less drop.
        assert_eq!(
            subscription_channels(&data, "videos"),
            [FeedChannel {
                id: "UCaaa".into(),
                name: "A".into()
            }]
        );
        assert_eq!(subscription_channels(&data, "shorts").len(), 2);
        assert_eq!(
            subscription_feed_urls("https://inv.example", &data, "live"),
            [(
                "UCaaa".to_owned(),
                "https://inv.example/api/v1/channels/UCaaa/streams".to_owned()
            )]
        );
        let context = innertube_context();
        let requests = innertube_subscription_requests(&context, &data, "videos");
        assert_eq!(requests[0].1.body["browseId"], "UCaaa");
        assert_eq!(requests[0].1.body["params"], "EgZ2aWRlb3PyBgQKAjoA");
        let shorts = innertube_subscription_requests(&context, &data, "shorts");
        assert_eq!(shorts[1].1.body["browseId"], "VLUUSHbbb");

        let channel = |id: &str, name: &str| FeedChannel {
            id: id.into(),
            name: name.into(),
        };
        let doc = subscription_feed_document(
            vec![
                (
                    channel("UCaaa", "A"),
                    Ok(json!({ "videos": [
                        { "type": "video", "videoId": "old", "authorId": "",
                          "published": 1_700_000_000 },
                        { "type": "video", "videoId": "shared", "authorId": "UCaaa",
                          "published": 1_700_100_000 },
                    ] })),
                ),
                (
                    channel("UCbbb", "B"),
                    Ok(json!({ "contents": [
                        { "videoRenderer": { "videoId": "shared",
                            "title": { "simpleText": "Collab dupe" } } },
                        { "videoRenderer": { "videoId": "new",
                            "title": { "simpleText": "Newest" },
                            "publishedTimeText": { "simpleText": "1 hour ago" } } },
                    ] })),
                ),
                (channel("UCccc", "C"), Err("HTTP 500".into())),
                (
                    channel("UCddd", "D"),
                    Ok(json!({ "error": "Channel not found" })),
                ),
            ],
            "videos",
            1_800_000_000_000,
        );
        let videos = doc["videos"].as_array().unwrap();
        // Newest dated first, undated Innertube row last, the
        // collaboration dupe keeps the first channel's row.
        let ids: Vec<&str> = videos
            .iter()
            .map(|video| video["videoId"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["shared", "old", "new"]);
        assert_eq!(videos[1]["authorId"], "UCaaa");
        assert_eq!(videos[1]["author"], "A");
        assert_eq!(videos[1]["published"], json!(1_700_000_000_000.0));
        assert_eq!(videos[2]["authorId"], "UCbbb");
        assert_eq!(doc["channelCount"], json!(4));
        assert_eq!(doc["failedCount"], json!(2));
        assert_eq!(doc["errors"][0]["channelId"], "UCccc");
        assert_eq!(doc["errors"][1]["error"], "Channel not found");
    }

    #[test]
    fn feed_rows_drop_malformed_and_fill_missing_author() {
        // A duplicate subscription entry that opted out of
        // videos must not shadow a later duplicate that opted
        // in.
        let mut data = AppData::default();
        data.profiles[0].subscriptions = vec![
            json!({ "id": "UCdup", "name": "Off", "feedTypes": ["shorts"] }),
            json!({ "id": "UCdup", "name": "On" }),
        ];
        assert_eq!(
            subscription_channels(&data, "videos"),
            [FeedChannel {
                id: "UCdup".into(),
                name: "On".into()
            }]
        );

        let channel = FeedChannel {
            id: "UCaaa".into(),
            name: "A".into(),
        };
        let doc = subscription_feed_document(
            vec![(
                channel,
                Ok(json!({ "videos": [
                    null,
                    "junk",
                    { "type": "video", "title": "No id" },
                    { "type": "video", "videoId": "", "title": "Empty id" },
                    { "type": "video", "videoId": "ok", "authorId": null,
                      "published": 1_700_000_000 },
                    { "type": "video", "videoId": "premiere", "isUpcoming": true,
                      "premiereTimestamp": 1_800_000_000_000_i64 },
                ] })),
            )],
            "videos",
            1_700_100_000_000,
        );
        let videos = doc["videos"].as_array().unwrap();
        let ids: Vec<&str> = videos
            .iter()
            .map(|video| video["videoId"].as_str().unwrap())
            .collect();
        // Malformed rows are gone, so they cannot pose as a
        // successful answer; the premiere sorts by its real
        // (already-milliseconds) time, not scaled again.
        assert_eq!(ids, ["premiere", "ok"]);
        assert_eq!(videos[0]["published"], json!(1_800_000_000_000.0));
        // A null authorId takes the known channel.
        assert_eq!(videos[1]["authorId"], "UCaaa");

        // Id-less rows drop from trending/popular too.
        let trending = invidious_trending_document(
            &json!([
                { "type": "video", "title": "No id" },
                { "type": "video", "videoId": "t1" },
            ]),
            0,
        )
        .unwrap();
        assert_eq!(trending["videos"].as_array().unwrap().len(), 1);
        let popular = popular_feed_document(
            &json!([
                { "type": "video", "title": "No id" },
                { "type": "shortVideo", "videoId": "" },
                { "type": "video", "videoId": "p1" },
            ]),
            0,
        )
        .unwrap();
        assert_eq!(popular["videos"].as_array().unwrap().len(), 1);

        // Duplicate unnamed fallback errors banner once.
        let merged = merge_feed_documents(
            &json!({ "videos": [], "channelCount": 1, "errors": [] }),
            &json!({
                "videos": [], "channelCount": 1,
                "errors": [{ "error": "down" }, { "error": "down" }]
            }),
        );
        assert_eq!(merged["failedCount"], json!(1));
    }

    #[test]
    fn feed_backend_plans_mirror_the_js_sources() {
        let mut data = AppData::default();
        // Plain browser: Popular, the subscription feed, and
        // Trending all plan Invidious, so Trending fills from
        // the real trending list instead of an empty state.
        assert_eq!(
            route_backend_plan(&data, &Route::Popular),
            [Backend::Invidious]
        );
        assert_eq!(
            route_backend_plan(&data, &Route::Home),
            [Backend::Invidious]
        );
        assert_eq!(
            route_backend_plan(&data, &Route::Trending),
            [Backend::Invidious]
        );
        data.settings
            .insert("innertubeClientVersion".into(), json!("2.20261223.01.00"));
        assert_eq!(
            route_backend_plan(&data, &Route::Trending),
            [Backend::Local]
        );
        assert_eq!(
            route_backend_plan(&data, &Route::Subscriptions),
            [Backend::Local]
        );
        // Local preference with fallback retries Trending on
        // Invidious; Invidious preference plans it first and
        // only adds the local tabs as the fallback.
        data.settings.insert("backendFallback".into(), json!(true));
        assert_eq!(
            route_backend_plan(&data, &Route::Trending),
            [Backend::Local, Backend::Invidious]
        );
        data.settings
            .insert("backendPreference".into(), json!("invidious"));
        assert_eq!(
            route_backend_plan(&data, &Route::Trending),
            [Backend::Invidious, Backend::Local]
        );
        assert_eq!(
            route_backend_plan(&data, &Route::Home),
            [Backend::Invidious, Backend::Local]
        );
        assert_eq!(trending_region(&data), "US");
        data.settings.insert("region".into(), json!("my"));
        assert_eq!(trending_region(&data), "MY");
    }

    #[test]
    fn invidious_trending_fallback_url_and_document() {
        assert_eq!(
            invidious_trending_url("https://inv.example", "my", "gaming"),
            "https://inv.example/api/v1/trending?type=gaming&region=MY"
        );
        // Tabs Invidious has no type for read the default list;
        // no region leaves the instance default.
        assert_eq!(
            invidious_trending_url("https://inv.example", "", "music"),
            "https://inv.example/api/v1/trending?type=default"
        );
        assert_eq!(
            route_api_urls("https://inv.example", &Route::Trending),
            ["https://inv.example/api/v1/trending?type=gaming"]
        );
        let doc = merge_route_documents(
            &Route::Trending,
            vec![json!([
                {"type": "video", "videoId": "a", "title": "A", "published": 1_700_000_000},
                {"type": "video", "videoId": "a", "title": "dup"},
                {"type": "channel", "authorId": "UC1"}
            ])],
        )
        .unwrap();
        assert_eq!(doc["videos"].as_array().unwrap().len(), 1);
        assert_eq!(doc["videos"][0]["published"], json!(1_700_000_000_000.0));
        assert!(invidious_trending_document(&json!({"error": "down"}), 0).is_err());
        assert!(invidious_trending_document(&json!({"videos": []}), 0).is_err());
    }

    #[test]
    fn feed_outcome_and_merge_drive_backend_fallback() {
        // Every channel failed: an error, so the caller retries
        // the next backend; any row or an answered-empty feed
        // stands.
        let failed = json!({
            "videos": [], "failedCount": 2, "channelCount": 2,
            "errors": [{"channelId": "UC1", "error": "boom"}]
        });
        assert!(feed_document_outcome(failed).is_err());
        let empty = json!({"videos": [], "failedCount": 0, "channelCount": 2, "errors": []});
        assert!(feed_document_outcome(empty).is_ok());
        let primary = json!({
            "videos": [{"videoId": "a", "published": 1000.0}],
            "failedCount": 1, "channelCount": 2,
            "errors": [{"channelId": "UC2", "error": "boom"}]
        });
        let fallback = json!({
            "videos": [
                {"videoId": "a", "published": 1000.0, "title": "dup"},
                {"videoId": "b", "published": 2000.0}
            ],
            "failedCount": 0, "channelCount": 1, "errors": []
        });
        let merged = merge_feed_documents(&primary, &fallback);
        let ids: Vec<&str> = merged["videos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["videoId"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(merged["channelCount"], json!(2));
        // UC2 answered on the fallback, so its primary error
        // leaves the banner instead of counting twice.
        assert_eq!(merged["failedCount"], json!(0));
        assert_eq!(merged["errors"], json!([]));
    }

    #[test]
    fn feed_retry_plan_orders_backends_and_stops() {
        let doc = json!({
            "videos": [{"videoId": "a"}],
            "errors": [
                {"channelId": "UC2", "error": "boom"},
                {"channelId": "UC2", "error": "boom again"},
                {"channelId": "UC3", "error": "down"},
                {"error": "no channel"}
            ]
        });
        // Partial failure still retries, only the failed
        // channels, on the plan's second backend.
        assert_eq!(
            feed_retry_plan(
                &[Backend::Local, Backend::Invidious],
                Backend::Local,
                &doc,
                false
            ),
            Some(FeedRetry {
                backend: Backend::Invidious,
                channel_ids: vec!["UC2".into(), "UC3".into()],
            })
        );
        assert_eq!(
            feed_retry_plan(
                &[Backend::Invidious, Backend::Local],
                Backend::Invidious,
                &doc,
                false
            )
            .map(|retry| retry.backend),
            Some(Backend::Local)
        );
        // Stop: plan exhausted, cancelled, nothing failed, or
        // the attempted backend is not in the plan.
        assert_eq!(
            feed_retry_plan(&[Backend::Local], Backend::Local, &doc, false),
            None
        );
        assert_eq!(
            feed_retry_plan(
                &[Backend::Local, Backend::Invidious],
                Backend::Invidious,
                &doc,
                false
            ),
            None
        );
        assert_eq!(
            feed_retry_plan(
                &[Backend::Local, Backend::Invidious],
                Backend::Local,
                &doc,
                true
            ),
            None
        );
        let clean = json!({"videos": [], "errors": []});
        assert_eq!(
            feed_retry_plan(
                &[Backend::Local, Backend::Invidious],
                Backend::Local,
                &clean,
                false
            ),
            None
        );
        // `canFallBack` false stops a single-request retry too.
        assert_eq!(
            backend_retry(
                &[Backend::Local, Backend::Invidious],
                Backend::Local,
                false,
                false
            ),
            None
        );
    }

    #[test]
    fn merged_banner_keeps_latest_error_per_channel() {
        let primary = json!({
            "videos": [], "channelCount": 3,
            "errors": [
                {"channelId": "UC1", "error": "old"},
                {"channelId": "UC2", "error": "recovered"},
                {"error": "unnamed"}
            ]
        });
        let fallback = json!({
            "videos": [{"videoId": "b", "published": 2000.0}],
            "channelCount": 2,
            "errors": [
                {"channelId": "UC1", "error": "still down"},
                {"channelId": "UC1", "error": "latest"}
            ]
        });
        let merged = merge_feed_documents(&primary, &fallback);
        assert_eq!(
            merged["errors"],
            json!([
                {"channelId": "UC1", "error": "latest"},
                {"error": "unnamed"}
            ])
        );
        assert_eq!(merged["failedCount"], json!(2));
    }

    #[test]
    fn recommendation_and_rss_rows_dedupe_like_the_js() {
        let rows = vec![
            json!({"videoId": "a", "title": null, "isRSS": true,
                   "recommendationSources": [{"type": "channel", "id": "UC1"}]}),
            json!({"videoId": "b", "title": "B"}),
            json!({"videoId": "a", "title": "A", "viewCount": 7,
            "recommendationSources": [
                {"type": "channel", "id": "UC1"},
                {"type": "search", "id": "q"}
            ]}),
            json!({"title": "no id"}),
        ];
        let merged = merge_recommendation_candidates(&rows);
        assert_eq!(merged.len(), 2);
        // First non-null fields win, later rows fill the gaps,
        // sources union without repeats.
        assert_eq!(merged[0]["title"], "A");
        assert_eq!(merged[0]["isRSS"], json!(true));
        assert_eq!(merged[0]["viewCount"], json!(7));
        assert_eq!(
            merged[0]["recommendationSources"],
            json!([
                {"type": "channel", "id": "UC1"},
                {"type": "search", "id": "q"}
            ])
        );
        assert_eq!(merged[1]["recommendationSources"], json!([]));
        // Banner/cache outcome: partial failure caches with
        // rows, all-failed does not cache the empty feed.
        assert_eq!(
            recommendation_refresh_outcome(1, 3),
            RecommendationRefresh {
                has_error: true,
                cacheable: true
            }
        );
        assert_eq!(
            recommendation_refresh_outcome(2, 0),
            RecommendationRefresh {
                has_error: true,
                cacheable: false
            }
        );
        assert_eq!(
            recommendation_refresh_outcome(0, 0),
            RecommendationRefresh {
                has_error: false,
                cacheable: true
            }
        );
    }

    #[test]
    fn external_models_validate_like_normalize_js() {
        let item = ExternalItem::from_value(&json!({
            "platform": "twitch", "id": "123", "url": "https://www.twitch.tv/videos/123",
            "title": "  Stream  ", "author": "Chan", "channelId": "chan",
            "thumbnail": "https://img.example/t.jpg", "published": "2026-12-23T00:00:00Z",
            "duration": 3600, "viewCount": -1, "isLive": true, "category": "Game"
        }))
        .unwrap();
        assert_eq!(item.title, "Stream");
        assert_eq!(item.view_count, None);
        assert!(item.published_ms.is_some());
        assert_eq!(item.key(), "twitch:chan\n123");
        let row = item.to_video_value();
        assert_eq!(row["externalUrl"], "https://www.twitch.tv/videos/123");
        assert_eq!(row["liveNow"], json!(true));
        assert_eq!(crate::model::VideoItem::from_value(&row).video_id, "123");
        // Unknown platform, credentialed address, and empty ID
        // reject the row whole.
        assert!(ExternalItem::from_value(&json!({
            "platform": "nope", "id": "1", "url": "https://x.example/v"
        }))
        .is_none());
        assert!(ExternalChannel::from_value(&json!({
            "platform": "twitch", "id": "chan",
            "url": "https://user:pass@www.twitch.tv/chan"
        }))
        .is_none());
        assert!(ExternalCategory::from_value(&json!({
            "platform": "twitch", "id": "", "url": "https://www.twitch.tv/directory"
        }))
        .is_none());
        assert_eq!(
            external_platform_for_url("https://www.twitch.tv/chan").map(|meta| meta.id),
            Some("twitch")
        );
        assert_eq!(external_platform_for_url("https://youtube.com/watch"), None);
        assert_eq!(external_platforms().len(), 8);
    }

    #[test]
    fn external_page_and_targets_round_trip() {
        let page = ExternalPage::from_value(&json!({
            "results": [
                {"kind": "item", "item": {
                    "platform": "odysee", "id": "a", "channelId": "c1",
                    "url": "https://odysee.com/@c/a"
                }},
                {"kind": "item", "item": {
                    "platform": "odysee", "id": "a", "channelId": "c1",
                    "url": "https://odysee.com/@c/a"
                }},
                {"kind": "bogus", "item": {}}
            ],
            "continuation": " next "
        }));
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.continuation.as_deref(), Some("next"));
        let mut page = page;
        let added = page.merge_next(ExternalPage::from_value(&json!({
            "results": [{"kind": "channel", "channel": {
                "platform": "odysee", "id": "c1", "name": "C",
                "url": "https://odysee.com/@c"
            }}],
            "continuation": null
        })));
        assert_eq!(added, 1);
        assert_eq!(page.continuation, None);

        let target =
            parse_external_target("#/external-channel?platform=twitch&id=some%20chan&tab=clips")
                .unwrap();
        assert_eq!(
            target,
            ExternalTarget::Channel {
                platform: "twitch".into(),
                id: "some chan".into(),
                tab: Some("clips".into()),
            }
        );
        assert_eq!(parse_external_target(&target.to_path()), Some(target));
        // A tab the platform does not have falls back to none;
        // unknown platforms and credentialed media reject.
        assert_eq!(
            parse_external_target("/external-channel?platform=twitch&id=c&tab=tracks"),
            Some(ExternalTarget::Channel {
                platform: "twitch".into(),
                id: "c".into(),
                tab: None,
            })
        );
        assert!(parse_external_target("/external-playlist?platform=nope&id=x").is_none());
        assert!(
            parse_external_target("/external-media?url=https%3A%2F%2Fu%3Ap%40x.example%2Fv")
                .is_none()
        );
        // A device file is its random ID only, plain or
        // percent-encoded (`%3A`); paths, `file:` addresses,
        // credentials, and junk IDs never parse as one.
        let device = ExternalTarget::Media {
            url: "local:abc-123_X".into(),
            timestamp_ms: None,
        };
        assert_eq!(
            parse_external_target("/external-media?url=local:abc-123_X"),
            Some(device.clone())
        );
        assert_eq!(
            parse_external_target("/external-media?url=local%3Aabc-123_X"),
            Some(device.clone())
        );
        assert_eq!(parse_external_target(&device.to_path()), Some(device));
        for junk in [
            "/external-media?url=local:/home/user/movie.mkv",
            "/external-media?url=local:..%2Fmovie.mkv",
            "/external-media?url=file:///home/user/movie.mkv",
            "/external-media?url=local:u%40x.example",
            "/external-media?url=local:",
        ] {
            assert!(parse_external_target(junk).is_none(), "{junk}");
        }
        assert_eq!(
            parse_external_target("/twitch?tab=channels&query=hello+world"),
            Some(ExternalTarget::Twitch {
                tab: Some("channels".into()),
                query: "hello world".into(),
            })
        );
        assert!(parse_external_target("/home").is_none());
    }

    #[test]
    fn external_cards_flatten_every_result_kind() {
        let item = ExternalCard::from_result(
            &ExternalResult::from_value(&json!({
                "kind": "item", "item": {
                    "platform": "twitch", "id": "123", "url": "https://www.twitch.tv/videos/123",
                    "title": "Stream", "author": "Chan", "channelId": "some chan",
                    "thumbnail": "https://img.example/t.jpg", "duration": 3661.9,
                    "viewCount": 42.7, "isLive": true,
                    "category": "Game", "categoryId": "game one"
                }
            }))
            .unwrap(),
        );
        assert_eq!(item.kind, ExternalCardKind::Item);
        assert_eq!(item.title, "Stream");
        assert_eq!(item.thumbnail, "https://img.example/t.jpg");
        // Whole seconds/views; a live item keeps both facts.
        assert_eq!(item.duration_seconds, Some(3661));
        assert_eq!(item.view_count, Some(42));
        assert!(item.is_live);
        assert_eq!(item.channel_name, "Chan");
        assert_eq!(
            item.channel_href.as_deref(),
            Some("#/external-channel?platform=twitch&id=some%20chan")
        );
        assert_eq!(
            item.category_href.as_deref(),
            Some("#/external-category?platform=twitch&id=game%20one")
        );
        assert_eq!(
            item.href,
            "#/external-media?url=https%3A%2F%2Fwww.twitch.tv%2Fvideos%2F123"
        );
        assert_eq!(item.url, "https://www.twitch.tv/videos/123");

        let channel = ExternalCard::from_result(
            &ExternalResult::from_value(&json!({
                "kind": "channel", "channel": {
                    "platform": "odysee", "id": "c1", "name": "Chan",
                    "url": "https://odysee.com/@c", "avatar": "https://img.example/a.jpg"
                }
            }))
            .unwrap(),
        );
        assert_eq!(channel.kind, ExternalCardKind::Channel);
        assert_eq!(channel.title, "Chan");
        assert_eq!(channel.thumbnail, "https://img.example/a.jpg");
        assert_eq!(channel.duration_seconds, None);
        assert_eq!(channel.href, "#/external-channel?platform=odysee&id=c1");
        assert_eq!(channel.channel_href.as_deref(), Some(channel.href.as_str()));

        // No channel ID: the author name has nowhere to link.
        let playlist = ExternalCard::from_result(
            &ExternalResult::from_value(&json!({
                "kind": "playlist", "playlist": {
                    "platform": "soundcloud", "id": "p1", "title": "Set",
                    "url": "https://soundcloud.com/c/sets/p1", "author": "Chan",
                    "thumbnail": "http://img.example/p.jpg", "itemCount": 9
                }
            }))
            .unwrap(),
        );
        assert_eq!(playlist.kind, ExternalCardKind::Playlist);
        assert_eq!(playlist.item_count, Some(9));
        assert_eq!(playlist.channel_href, None);
        // A non-https thumbnail drops to empty, not a broken image.
        assert_eq!(playlist.thumbnail, "");
        assert_eq!(
            playlist.href,
            "#/external-playlist?platform=soundcloud&id=p1"
        );

        let category = ExternalCard::from_result(
            &ExternalResult::from_value(&json!({
                "kind": "category", "category": {
                    "platform": "twitch", "id": "game", "name": "Game",
                    "url": "https://www.twitch.tv/directory/game",
                    "thumbnail": "https://img.example/g.jpg", "viewerCount": 100
                }
            }))
            .unwrap(),
        );
        assert_eq!(category.kind, ExternalCardKind::Category);
        assert_eq!(category.title, "Game");
        assert_eq!(category.viewer_count, Some(100));
        assert_eq!(category.channel_name, "");
        assert_eq!(category.href, "#/external-category?platform=twitch&id=game");
        // Kinds sharing an ID string keep distinct keys.
        assert_ne!(channel.key, category.key);
    }

    #[test]
    fn external_cards_from_fetched_documents() {
        // Channel/Twitch shape: header is not a card, invalid
        // and repeated rows drop, categories follow items.
        let cards = external_cards_from_document(&json!({
            "channel": {"platform": "twitch", "id": "chan", "name": "Chan",
                        "url": "https://www.twitch.tv/chan"},
            "items": [
                {"platform": "twitch", "id": "1", "title": "One",
                 "url": "https://www.twitch.tv/videos/1", "duration": 60},
                {"platform": "twitch", "id": "1", "title": "Repeat",
                 "url": "https://www.twitch.tv/videos/1"},
                {"platform": "nope", "id": "2", "url": "https://x.example/v"},
                {"platform": "twitch", "id": "3", "url": "http://www.twitch.tv/videos/3"}
            ],
            "categories": [
                {"platform": "twitch", "id": "game", "name": "Game",
                 "url": "https://www.twitch.tv/directory/game"}
            ]
        }));
        assert_eq!(
            cards
                .iter()
                .map(|card| card.title.as_str())
                .collect::<Vec<_>>(),
            ["One", "Game"]
        );
        assert_eq!(cards[0].duration_seconds, Some(60));

        // Search shape goes through the page parser/dedup.
        let cards = external_cards_from_document(&json!({
            "results": [
                {"kind": "channel", "channel": {
                    "platform": "odysee", "id": "c1", "name": "C",
                    "url": "https://odysee.com/@c"}},
                {"kind": "channel", "channel": {
                    "platform": "odysee", "id": "c1", "name": "C again",
                    "url": "https://odysee.com/@c"}}
            ],
            "continuation": "next"
        }));
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].kind, ExternalCardKind::Channel);
        assert!(external_cards_from_document(&json!({})).is_empty());
        assert!(external_cards_from_document(&Value::Null).is_empty());
    }

    #[test]
    fn external_fetch_plan_and_document() {
        // media.ccc.de channel: one conference document.
        let target = parse_external_target("/external-channel?platform=mediaccc&id=38c3").unwrap();
        let requests = external_fetch_requests(&target).unwrap();
        assert_eq!(
            requests,
            vec![ExternalRequest::Get(
                "https://api.media.ccc.de/public/conferences/38c3".into()
            )]
        );
        let document = external_document(
            &target,
            &[json!({
                "acronym": "38c3", "title": "38C3",
                "events": [{
                    "guid": "g1", "title": "Talk",
                    "frontend_link": "https://media.ccc.de/v/talk-1",
                    "release_date": "2024-12-27", "length": 3600
                }]
            })],
            0,
        )
        .unwrap();
        assert_eq!(document["channel"]["name"], "38C3");
        assert_eq!(document["items"][0]["title"], "Talk");

        // Twitch page: streams + categories POSTs; a failed list
        // is an error, not an empty page.
        let target = parse_external_target("/twitch").unwrap();
        let requests = external_fetch_requests(&target).unwrap();
        assert_eq!(requests.len(), 2);
        assert!(matches!(requests[0], ExternalRequest::Post(_)));
        let document = external_document(
            &target,
            &[
                json!({"data": {"streams": {"edges": [{"node": {
                    "id": "1", "title": "Live", "viewersCount": 5,
                    "previewImageURL": "https://img.example/x.jpg",
                    "game": {"displayName": "Chess", "slug": "chess"},
                    "broadcaster": {"id": "9", "login": "chan", "displayName": "Chan"}
                }}]}}}),
                json!({"data": {"games": {"edges": [{"node": {
                    "slug": "chess", "displayName": "Chess", "viewersCount": 7
                }}]}}}),
            ],
            0,
        )
        .unwrap();
        assert_eq!(document["items"][0]["author"], "Chan");
        assert_eq!(document["items"][0]["isLive"], true);
        assert_eq!(document["categories"][0]["id"], "chess");
        assert!(external_document(&target, &[json!({"data": {"streams": null}})], 0).is_err());

        // Twitch channel route while live, signed out: the
        // stream leads, its archive recording is not listed
        // beside it, and the parsed item/card stay live even
        // though only the stream carries the flag.
        let target = parse_external_target("/external-channel?platform=twitch&id=chan").unwrap();
        let document = external_document(
            &target,
            &[json!({"data": {"user": {
                "id": "9", "login": "chan", "displayName": "Chan",
                "stream": {"id": "s1", "title": "Live now", "viewersCount": 5,
                           "previewImageURL": "https://img.example/x.jpg",
                           "game": {"displayName": "Chess", "slug": "chess"},
                           "archiveVideo": {"id": "42"}},
                "videos": {"edges": [
                    {"node": {"id": "42", "title": "Live now", "lengthSeconds": 60}},
                    {"node": {"id": "41", "title": "Earlier", "lengthSeconds": 60}}
                ]}
            }}})],
            0,
        )
        .unwrap();
        assert_eq!(document["items"][0]["isLive"], true);
        assert_eq!(document["items"][0]["url"], "https://www.twitch.tv/chan");
        assert_eq!(document["items"].as_array().unwrap().len(), 2);
        assert_eq!(document["items"][1]["id"], "41");
        let cards = external_cards_from_document(&document);
        assert!(cards[0].is_live);
        assert!(!cards[1].is_live);
        // The same item without its flag (a round-tripped row)
        // still parses live from its channel-page address.
        let mut bare = document["items"][0].clone();
        bare.as_object_mut().unwrap().remove("isLive");
        assert!(ExternalItem::from_value(&bare).unwrap().is_live);

        // Twitch category live tab: stream items are live,
        // their VOD tab counterparts are not.
        let target = parse_external_target("/external-category?platform=twitch&id=chess").unwrap();
        let document = external_document(
            &target,
            &[json!({"data": {"game": {
                "slug": "chess", "displayName": "Chess", "viewersCount": 7,
                "streams": {"edges": [{"node": {
                    "id": "s1", "title": "Live now", "viewersCount": 5,
                    "broadcaster": {"id": "9", "login": "chan", "displayName": "Chan"}
                }}]}
            }}})],
            0,
        )
        .unwrap();
        assert_eq!(document["items"][0]["isLive"], true);
        assert!(external_cards_from_document(&document)[0].is_live);

        // Dailymotion playlist and PeerTube channel plans.
        let target =
            parse_external_target("/external-playlist?platform=dailymotion&id=x123").unwrap();
        assert_eq!(external_fetch_requests(&target).unwrap().len(), 2);
        let target =
            parse_external_target("/external-channel?platform=peertube&id=chan@videos.example")
                .unwrap();
        match &external_fetch_requests(&target).unwrap()[0] {
            ExternalRequest::Get(url) => {
                assert_eq!(url, "https://videos.example/api/v1/video-channels/chan")
            }
            other => panic!("expected GET, got {other:?}"),
        }

        // Unwired platforms and playlist-less ones say so.
        let target = parse_external_target("/external-channel?platform=rumble&id=chan").unwrap();
        assert!(external_fetch_requests(&target)
            .unwrap_err()
            .contains("Rumble"));
        let target = parse_external_target("/external-playlist?platform=twitch&id=x").unwrap();
        assert!(external_fetch_requests(&target)
            .unwrap_err()
            .contains("no playlists"));
        // Media needs no fetch.
        let target =
            parse_external_target("/external-media?url=https%3A%2F%2Fwww.twitch.tv%2Fchan")
                .unwrap();
        assert!(external_fetch_requests(&target).unwrap().is_empty());
    }

    #[test]
    fn twitch_rewards_follow_and_chat_send_plans() {
        use crate::screens::external::TwitchReward;
        let reward = |kind: &str, needs_text: bool, needs_emote: bool| TwitchReward {
            kind: kind.to_owned(),
            id: if kind == "custom" {
                "reward-1".to_owned()
            } else {
                kind.to_owned()
            },
            title: "Hydrate".to_owned(),
            prompt: String::new(),
            cost: 500,
            needs_text,
            needs_emote,
            image: None,
            color: None,
            paused: false,
            sold_out: false,
            cooldown_until: None,
            sub_only: false,
        };
        let tx = "0123456789abcdef0123456789abcdef";

        // Rewards: the plan carries no token; adding one validates
        // it and names the TV client, as `postGql` does.
        let plan = twitch_rewards_request("some_chan").unwrap();
        assert!(plan.query.contains("communityPointsSettings"));
        assert_eq!(plan.variables["login"], "some_chan");
        assert!(twitch_rewards_request("some chan").is_err());
        assert!(plan.to_external_request("short").is_err());
        match plan.to_external_request(&"a".repeat(30)).unwrap() {
            ExternalRequest::Post(request) => {
                assert_eq!(request.url, "https://gql.twitch.tv/gql");
                assert!(request
                    .headers
                    .iter()
                    .any(|(name, value)| name == "Authorization"
                        && value == &format!("OAuth {}", "a".repeat(30))));
            }
            other => panic!("expected POST, got {other:?}"),
        }
        // No channel points is `None`; an error document is not.
        assert_eq!(
            parse_twitch_rewards_response(&json!({ "data": { "user": null } })).unwrap(),
            None
        );
        assert!(parse_twitch_rewards_response(
            &json!({ "errors": [{ "message": "service unavailable" }] })
        )
        .unwrap_err()
        .contains("service unavailable"));
        assert!(parse_twitch_rewards_response(&json!({})).is_err());

        // Redeem: custom and automatic mutations as
        // `redeemTwitchReward` builds them, refusals keep the code.
        let custom =
            twitch_redeem_request("7", &reward("custom", true, false), " hi ", "", tx).unwrap();
        assert!(custom
            .request
            .query
            .contains("RedeemCommunityPointsCustomRewardInput!"));
        assert_eq!(custom.request.variables["input"]["textInput"], "hi");
        assert_eq!(custom.request.variables["input"]["transactionID"], tx);
        assert_eq!(
            custom
                .parse_response(&json!({ "data": { "redeemCommunityPointsCustomReward": {
                    "error": null, "redemption": { "id": "r1" } } } }))
                .unwrap(),
            None
        );
        assert_eq!(
            custom
                .parse_response(&json!({ "data": { "redeemCommunityPointsCustomReward": {
                    "error": { "code": "NOT_ENOUGH_POINTS" }, "redemption": null } } }))
                .unwrap_err(),
            "Twitch refused the redemption: NOT_ENOUGH_POINTS"
        );
        assert!(custom
            .parse_response(&json!({ "data": { "redeemCommunityPointsCustomReward": {
                "error": null, "redemption": null } } }))
            .is_err());
        let random = twitch_redeem_request(
            "7",
            &reward("RANDOM_SUB_EMOTE_UNLOCK", false, false),
            "",
            "",
            tx,
        )
        .unwrap();
        assert!(random
            .request
            .query
            .contains("UnlockRandomSubscriberEmoteInput!"));
        assert_eq!(
            random
                .parse_response(&json!({ "data": { "unlockRandomSubscriberEmote": {
                    "error": null, "emote": { "token": "Kappa" } } } }))
                .unwrap()
                .as_deref(),
            Some("Kappa")
        );
        assert!(
            twitch_redeem_request("chan", &reward("custom", false, false), "", "", tx).is_err()
        );
        assert!(
            twitch_redeem_request("7", &reward("custom", false, false), "", "", "tx1").is_err()
        );

        // Follow: a follow without its `follow` is unconfirmed,
        // an unfollow needs only its result, codes stay named.
        let follow = twitch_follow_request("7", true).unwrap();
        assert!(follow.request.query.contains("disableNotifications: false"));
        assert_eq!(follow.request.variables["id"], "7");
        assert!(follow
            .parse_response(&json!({ "data": { "followUser": {
                "error": null, "follow": { "followedAt": "2026-12-24T00:00:00Z" } } } }))
            .is_ok());
        assert_eq!(
            follow
                .parse_response(&json!({ "data": { "followUser": {
                    "error": { "code": "FOLLOW_LIMIT" }, "follow": null } } }))
                .unwrap_err(),
            "Twitch refused it: FOLLOW_LIMIT"
        );
        assert!(follow
            .parse_response(&json!({ "data": { "followUser": {
                "error": null, "follow": null } } }))
            .is_err());
        let unfollow = twitch_follow_request("7", false).unwrap();
        assert!(unfollow
            .parse_response(&json!({ "data": { "unfollowUser": { "follow": null } } }))
            .is_ok());
        assert!(twitch_follow_request("some_chan", true).is_err());

        // Chat send: flattening, `/me`, reply mention and tag,
        // and the outcomes Twitch answers with.
        let plan = twitch_chat_send_plan("some_chan", "  hi\r\nthere  ", None).unwrap();
        assert_eq!(plan.line, "PRIVMSG #some_chan :hi there\r\n");
        assert!(!plan.action);
        let plan = twitch_chat_send_plan("some_chan", "/me waves", None).unwrap();
        assert_eq!(plan.line, "PRIVMSG #some_chan :\u{1}ACTION waves\u{1}\r\n");
        assert!(plan.action && plan.text == "waves");
        let reply = opentubex_core::external_media_twitch_chat::ChatReply {
            id: "msg-1".to_owned(),
            login: "viewer".to_owned(),
            name: "Viewer".to_owned(),
            text: "hello".to_owned(),
            thread_id: "msg-1".to_owned(),
        };
        let plan = twitch_chat_send_plan("some_chan", "agreed", Some(&reply)).unwrap();
        assert_eq!(
            plan.line,
            "@reply-parent-msg-id=msg-1 PRIVMSG #some_chan :@Viewer agreed\r\n"
        );
        let plan = twitch_chat_send_plan("some_chan", "@viewer agreed", Some(&reply)).unwrap();
        assert_eq!(plan.text, "@viewer agreed");
        assert!(twitch_chat_send_plan("some_chan", " \r\n ", None).is_err());
        assert!(twitch_chat_send_plan("some_chan", "/color red", None).is_err());
        assert!(twitch_chat_send_plan("some chan", "hi", None).is_err());
        assert_eq!(
            parse_twitch_chat_send_outcome("@id=msg-2 :tmi.twitch.tv USERSTATE #some_chan"),
            TwitchChatSendOutcome::Confirmed("msg-2".to_owned())
        );
        assert_eq!(
            parse_twitch_chat_send_outcome(":tmi.twitch.tv USERSTATE #some_chan"),
            TwitchChatSendOutcome::Pending
        );
        assert_eq!(
            parse_twitch_chat_send_outcome(
                "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #some_chan :Slow down"
            ),
            TwitchChatSendOutcome::Refused("Slow down".to_owned())
        );
        assert_eq!(
            parse_twitch_chat_send_outcome(":tmi.twitch.tv NOTICE * :Login authentication failed"),
            TwitchChatSendOutcome::AuthFailed
        );
        assert_eq!(
            parse_twitch_chat_send_outcome(
                "@msg-id=slow_on :tmi.twitch.tv NOTICE #some_chan :Slow mode on"
            ),
            TwitchChatSendOutcome::Pending
        );
    }

    #[test]
    fn external_odysee_channel_plan_and_document() {
        let channel_id = "a".repeat(40);
        let claim_id = |index: u32| format!("{index:040x}");
        let channel_claim = json!({
            "value_type": "channel", "claim_id": channel_id, "name": "@Creator",
            "canonical_url": "lbry://@Creator#a",
            "value": {
                "title": "The Creator", "description": " About the channel ",
                "thumbnail": { "url": "https://thumbs.example.test/avatar.webp" },
                "cover": { "url": "http://thumbs.example.test/cover.webp" }
            }
        });
        let stream_claim = |index: u32, value: Value| {
            let mut merged = json!({
                "title": format!("Video {index:02}"), "stream_type": "video",
                "source": { "media_type": "video/mp4" },
                "release_time": "1700000000", "video": { "duration": 60 },
                "thumbnail": { "url": "https://thumbs.example.test/video.webp" }
            });
            for (key, field) in value.as_object().unwrap() {
                merged[key] = field.clone();
            }
            json!({
                "value_type": "stream", "claim_id": claim_id(index),
                "name": format!("video-{index:02}"),
                "canonical_url": format!("lbry://@Creator#a/video-{index:02}#{index:02x}"),
                "timestamp": 1700000100,
                "signing_channel": channel_claim,
                "value": merged
            })
        };

        // Claim ID: channel and first page load alongside, like
        // getChannelWithPage in odysee.js.
        let target = parse_external_target(&format!(
            "/external-channel?platform=odysee&id={channel_id}"
        ))
        .unwrap();
        let requests = external_fetch_requests(&target).unwrap();
        assert_eq!(requests.len(), 2);
        match &requests[0] {
            ExternalRequest::Post(request) => {
                assert_eq!(
                    request.url,
                    "https://api.na-backend.odysee.com/api/v1/proxy?m=claim_search"
                );
                assert_eq!(request.body["method"], "claim_search");
                assert_eq!(request.body["params"]["claim_ids"], json!([channel_id]));
                assert_eq!(request.body["params"]["claim_type"], json!(["channel"]));
            }
            other => panic!("expected POST, got {other:?}"),
        }
        match &requests[1] {
            ExternalRequest::Post(request) => {
                let params = &request.body["params"];
                assert_eq!(params["channel_ids"], json!([channel_id]));
                assert_eq!(params["claim_type"], json!(["stream"]));
                assert_eq!(params["stream_types"], json!(["video", "audio"]));
                assert_eq!(params["has_source"], true);
                assert_eq!(params["page"], 1);
                assert_eq!(params["page_size"], 20);
            }
            other => panic!("expected POST, got {other:?}"),
        }

        // Paid, members-only, document, and hidden scheduled
        // claims drop; audio and shown scheduled claims stay.
        let future = 1_700_000_000 + 3600;
        let items = json!([
            stream_claim(1, json!({})),
            stream_claim(2, json!({ "fee": { "amount": "1", "currency": "LBC" } })),
            stream_claim(3, json!({ "tags": ["c:members-only"] })),
            stream_claim(4, json!({ "stream_type": "document" })),
            stream_claim(
                5,
                json!({
                    "stream_type": "audio", "release_time": null,
                    "video": null, "audio": { "duration": 30 }
                })
            ),
            stream_claim(
                6,
                json!({
                    "release_time": future.to_string(), "tags": ["c:scheduled:hide"]
                })
            ),
            stream_claim(
                7,
                json!({
                    "release_time": future.to_string(), "tags": ["c:scheduled:show"]
                })
            )
        ]);
        let document = external_document(
            &target,
            &[
                json!({ "result": { "items": [channel_claim] } }),
                json!({ "result": { "items": items, "total_pages": 3 } }),
            ],
            1_700_000_000_000,
        )
        .unwrap();
        assert_eq!(document["channel"]["name"], "The Creator");
        assert_eq!(document["channel"]["url"], "https://odysee.com/@Creator:a");
        assert_eq!(document["channel"]["description"], "About the channel");
        assert!(document["channel"].get("banner").is_none());
        let kept: Vec<&str> = document["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(kept, [claim_id(1), claim_id(5), claim_id(7)]);
        assert_eq!(
            document["items"][0]["url"],
            "https://odysee.com/@Creator:a/video-01:01"
        );
        assert_eq!(document["items"][0]["published"], 1_700_000_000_000.0);
        assert_eq!(document["items"][0]["duration"], 60.0);
        assert_eq!(document["items"][1]["isAudio"], true);
        assert_eq!(document["items"][1]["published"], 1_700_000_100_000.0);
        assert_eq!(document["items"][2]["isUpcoming"], true);

        // Playlists tab: collections, featured-channels excluded.
        let target = parse_external_target(&format!(
            "/external-channel?platform=odysee&id={channel_id}&tab=playlists"
        ))
        .unwrap();
        match &external_fetch_requests(&target).unwrap()[1] {
            ExternalRequest::Post(request) => {
                assert_eq!(request.body["params"]["claim_type"], json!(["collection"]));
                assert_eq!(
                    request.body["params"]["not_tags"],
                    json!(["__section__featured__"])
                );
            }
            other => panic!("expected POST, got {other:?}"),
        }
        let playlist_id = "c".repeat(40);
        let document = external_document(
            &target,
            &[
                json!({ "result": { "items": [channel_claim] } }),
                json!({ "result": { "items": [
                    {
                        "value_type": "collection", "claim_id": playlist_id,
                        "name": "favorites", "signing_channel": channel_claim,
                        "value": { "title": "Favorites", "claims": [claim_id(1), claim_id(2)] }
                    },
                    {
                        "value_type": "collection", "claim_id": "d".repeat(40),
                        "name": "featured",
                        "value": { "tags": ["__section__featured__"], "claims": [] }
                    }
                ] } }),
            ],
            0,
        )
        .unwrap();
        assert_eq!(document["items"].as_array().unwrap().len(), 1);
        assert_eq!(
            document["items"][0]["url"],
            format!("https://odysee.com/$/playlist/{playlist_id}")
        );
        assert_eq!(document["items"][0]["itemCount"], 2);

        // A reference resolves first (`getChannel` in
        // odysee.js), then its page loads by the resolved
        // claim ID; an unknown reference errors in place of
        // the claim and names no channel.
        let target =
            parse_external_target("/external-channel?platform=odysee&id=%40Creator%3Aa").unwrap();
        let requests = external_fetch_requests(&target).unwrap();
        assert_eq!(requests.len(), 1);
        match &requests[0] {
            ExternalRequest::Post(request) => {
                assert_eq!(
                    request.url,
                    "https://api.na-backend.odysee.com/api/v1/proxy?m=resolve"
                );
                assert_eq!(request.body["method"], "resolve");
                assert_eq!(request.body["params"]["urls"], json!(["lbry://@Creator#a"]));
            }
            other => panic!("expected POST, got {other:?}"),
        }
        let resolved = json!({ "result": { "lbry://@Creator#a": channel_claim } });
        let followups = external_followup_requests(&target, &[resolved.clone()]).unwrap();
        assert_eq!(followups.len(), 1);
        match &followups[0] {
            ExternalRequest::Post(request) => {
                assert_eq!(request.body["params"]["channel_ids"], json!([channel_id]));
                assert_eq!(request.body["params"]["claim_type"], json!(["stream"]));
            }
            other => panic!("expected POST, got {other:?}"),
        }
        let document = external_document(
            &target,
            &[
                resolved,
                json!({ "result": { "items": [stream_claim(1, json!({}))] } }),
            ],
            1_700_000_000_000,
        )
        .unwrap();
        assert_eq!(document["channel"]["id"], channel_id);
        assert_eq!(document["items"][0]["id"], claim_id(1));
        let unknown = json!({ "result": {
            "lbry://@Creator#a": { "error": { "name": "NOT_FOUND" } }
        } });
        assert!(external_followup_requests(&target, &[unknown])
            .unwrap_err()
            .contains("returned no channel"));

        // Playlist: the collection names its members, the
        // follow-up looks the first page up without a claim
        // type (reposts included), and the document keeps
        // playlist order over claim_search order.
        let target = parse_external_target(&format!(
            "/external-playlist?platform=odysee&id={playlist_id}"
        ))
        .unwrap();
        let requests = external_fetch_requests(&target).unwrap();
        assert_eq!(requests.len(), 1);
        match &requests[0] {
            ExternalRequest::Post(request) => {
                assert_eq!(request.body["params"]["claim_ids"], json!([playlist_id]));
                assert_eq!(request.body["params"]["claim_type"], json!(["collection"]));
            }
            other => panic!("expected POST, got {other:?}"),
        }
        let collection = json!({ "result": { "items": [{
            "value_type": "collection", "claim_id": playlist_id,
            "name": "favorites", "signing_channel": channel_claim,
            "value": { "title": "Favorites",
                       "claims": [claim_id(2), "not-a-claim", claim_id(1)] }
        }] } });
        let followups = external_followup_requests(&target, &[collection.clone()]).unwrap();
        assert_eq!(followups.len(), 1);
        match &followups[0] {
            ExternalRequest::Post(request) => {
                assert_eq!(
                    request.body["params"]["claim_ids"],
                    json!([claim_id(2), claim_id(1)])
                );
                assert!(request.body["params"].get("claim_type").is_none());
                assert_eq!(request.body["params"]["page_size"], 2);
            }
            other => panic!("expected POST, got {other:?}"),
        }
        let document = external_document(
            &target,
            &[
                collection,
                json!({ "result": { "items": [
                    stream_claim(1, json!({})), stream_claim(2, json!({}))
                ] } }),
            ],
            1_700_000_000_000,
        )
        .unwrap();
        assert_eq!(document["playlist"]["title"], "Favorites");
        let kept: Vec<&str> = document["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(kept, [claim_id(2), claim_id(1)]);
        // An empty collection needs no follow-up and no items;
        // a missing one is an error, never an empty page.
        let empty = json!({ "result": { "items": [{
            "value_type": "collection", "claim_id": playlist_id,
            "name": "favorites",
            "value": { "title": "Favorites", "claims": [] }
        }] } });
        assert!(external_followup_requests(&target, &[empty.clone()])
            .unwrap()
            .is_empty());
        let document = external_document(&target, &[empty], 0).unwrap();
        assert!(document["items"].as_array().unwrap().is_empty());
        assert!(
            external_followup_requests(&target, &[json!({ "result": { "items": [] } })])
                .unwrap_err()
                .contains("returned no playlist")
        );
        let target = parse_external_target("/external-playlist?platform=odysee&id=nope").unwrap();
        assert!(external_fetch_requests(&target)
            .unwrap_err()
            .contains("is not an Odysee playlist"));
        let target = parse_external_target("/external-channel?platform=odysee&id=nope").unwrap();
        assert!(external_fetch_requests(&target)
            .unwrap_err()
            .contains("is not an Odysee channel"));
        let target = parse_external_target(&format!(
            "/external-channel?platform=odysee&id={channel_id}"
        ))
        .unwrap();
        assert!(external_document(
            &target,
            &[json!({ "error": { "code": -32080, "message": "authentication token missing" } })],
            0
        )
        .unwrap_err()
        .contains("authentication token missing"));
        assert!(external_document(
            &target,
            &[
                json!({ "result": { "items": [] } }),
                json!({ "result": { "items": [] } })
            ],
            0
        )
        .unwrap_err()
        .contains("returned no channel"));
    }

    #[test]
    fn external_soundcloud_rumble_bilibili_plans_and_documents() {
        // SoundCloud by user ID: channel and tracks alongside,
        // private and off-site tracks dropped.
        let target = parse_external_target("/external-channel?platform=soundcloud&id=183").unwrap();
        assert_eq!(
            external_fetch_requests(&target).unwrap(),
            vec![
                ExternalRequest::Get("https://api-v2.soundcloud.com/users/183".into()),
                ExternalRequest::Get(
                    "https://api-v2.soundcloud.com/users/183/tracks?limit=20&linked_partitioning=1"
                        .into()
                ),
            ]
        );
        let user = json!({
            "kind": "user", "id": 183, "username": "Artist", "permalink": "artist",
            "permalink_url": "https://soundcloud.com/artist",
            "avatar_url": "https://i1.sndcdn.com/avatars-183-large.jpg",
            "description": " About ", "followers_count": 1200,
            "visuals": { "visuals": [{ "visual_url": "https://i1.sndcdn.com/visuals-183-original.jpg" }] }
        });
        let track = |id: u32, extra: Value| {
            let mut track = json!({
                "kind": "track", "id": id, "title": format!("Track {id}"),
                "permalink_url": format!("https://soundcloud.com/artist/track-{id}"),
                "artwork_url": format!("https://i1.sndcdn.com/artworks-{id}-large.jpg"),
                "duration": 185400, "playback_count": 12,
                "display_date": "2026-01-02T10:00:00Z", "sharing": "public", "public": true,
                "user": { "kind": "user", "id": 183, "username": "Artist",
                          "avatar_url": "https://i1.sndcdn.com/avatars-183-large.jpg" }
            });
            for (key, field) in extra.as_object().unwrap() {
                track[key] = field.clone();
            }
            track
        };
        let document = external_document(
            &target,
            &[
                user.clone(),
                json!({ "collection": [
                    track(1, json!({ "artwork_url": null })),
                    track(2, json!({ "sharing": "private" })),
                    track(3, json!({ "permalink_url": "https://example.test/track-3" }))
                ], "next_href": null }),
            ],
            0,
        )
        .unwrap();
        assert_eq!(document["channel"]["name"], "Artist");
        assert_eq!(
            document["channel"]["avatar"],
            "https://i1.sndcdn.com/avatars-183-t500x500.jpg"
        );
        assert_eq!(document["channel"]["followerCount"], 1200.0);
        assert_eq!(document["items"].as_array().unwrap().len(), 1);
        assert_eq!(document["items"][0]["duration"], 185.0);
        assert_eq!(document["items"][0]["isAudio"], true);
        assert_eq!(
            document["items"][0]["thumbnail"],
            "https://i1.sndcdn.com/avatars-183-t500x500.jpg"
        );
        // A permalink resolves first, then its page loads by the
        // resolved ID; a set resolves in one round.
        let target =
            parse_external_target("/external-channel?platform=soundcloud&id=artist").unwrap();
        assert_eq!(
            external_fetch_requests(&target).unwrap(),
            vec![ExternalRequest::Get(
                "https://api-v2.soundcloud.com/resolve?url=https%3A%2F%2Fsoundcloud.com%2Fartist"
                    .into()
            )]
        );
        assert_eq!(
            external_followup_requests(&target, &[user.clone()]).unwrap(),
            vec![ExternalRequest::Get(
                "https://api-v2.soundcloud.com/users/183/tracks?limit=20&linked_partitioning=1"
                    .into()
            )]
        );
        let document = external_document(
            &target,
            &[user.clone(), json!({ "collection": [track(1, json!({}))] })],
            0,
        )
        .unwrap();
        assert_eq!(document["channel"]["id"], "183");
        assert_eq!(document["items"][0]["id"], "1");
        // A resolve that names no user, and an all-digit
        // permalink on the playlists tab.
        assert!(external_followup_requests(&target, &[Value::Null])
            .unwrap_err()
            .contains("returned no user"));
        let target =
            parse_external_target("/external-channel?platform=soundcloud&id=%40123&tab=playlists")
                .unwrap();
        assert_eq!(
            external_fetch_requests(&target).unwrap(),
            vec![ExternalRequest::Get(
                "https://api-v2.soundcloud.com/resolve?url=https%3A%2F%2Fsoundcloud.com%2F123"
                    .into()
            )]
        );
        assert_eq!(
            external_followup_requests(&target, &[user.clone()]).unwrap(),
            vec![ExternalRequest::Get(
                "https://api-v2.soundcloud.com/users/183/playlists?limit=20&linked_partitioning=1"
                    .into()
            )]
        );
        // Targets that load in one round have no follow-up.
        let target = parse_external_target("/external-channel?platform=soundcloud&id=183").unwrap();
        assert_eq!(
            external_followup_requests(&target, &[user]).unwrap(),
            Vec::new()
        );
        let target = parse_external_target(
            "/external-playlist?platform=soundcloud&id=artist%2Fsets%2Fnight-mix",
        )
        .unwrap();
        match &external_fetch_requests(&target).unwrap()[0] {
            ExternalRequest::Get(url) => assert_eq!(
                url,
                "https://api-v2.soundcloud.com/resolve?url=https%3A%2F%2Fsoundcloud.com%2Fartist%2Fsets%2Fnight-mix"
            ),
            other => panic!("expected GET, got {other:?}"),
        }
        let document = external_document(
            &target,
            &[json!({
                "kind": "playlist", "id": 777, "title": "Night Mix",
                "permalink_url": "https://soundcloud.com/artist/sets/night-mix",
                "artwork_url": null, "track_count": 3, "sharing": "public",
                "user": { "id": 183, "username": "Artist" },
                "tracks": [track(1, json!({})), { "kind": "track", "id": 2 }]
            })],
            0,
        )
        .unwrap();
        assert_eq!(document["playlist"]["id"], "777");
        assert_eq!(
            document["playlist"]["thumbnail"],
            "https://i1.sndcdn.com/artworks-1-t500x500.jpg"
        );
        assert_eq!(document["items"].as_array().unwrap().len(), 1);

        // Rumble: the channel page itself, header plus grid JSON.
        let target =
            parse_external_target("/external-channel?platform=rumble&id=c%2FExampleChannel")
                .unwrap();
        assert_eq!(
            external_fetch_requests(&target).unwrap(),
            vec![ExternalRequest::Get(
                "https://rumble.com/c/ExampleChannel".into()
            )]
        );
        let listed = |extra: Value| {
            let mut video = json!({
                "object_type": "video",
                "url": "https://rumble.com/v1abc11-example-video.html",
                "by": { "url": "https://rumble.com/c/ExampleChannel", "name": "Example Channel" },
                "title": "Example video", "duration": 486,
                "thumb": "https://cdn.rumble.cloud/video.jpg",
                "upload_date": "2026-11-12T00:30:00+00:00",
                "livestream_status": null, "views": 2997
            });
            for (key, field) in extra.as_object().unwrap() {
                video[key] = field.clone();
            }
            video
        };
        let grid = json!({ "items": [
            listed(json!({
                "url": "https://rumble.com/v1live1-example-radio.html?e9s=x",
                "title": "Example radio", "duration": 0, "livestream_status": 2,
                "watching_now": 40
            })),
            listed(json!({})),
            listed(json!({
                "url": "https://rumble.com/v1repo1-example-repost.html",
                "title": "Example repost",
                "by": { "url": "https://rumble.com/user/OtherUser", "name": "Other User" }
            })),
            { "object_type": "ad", "url": "https://ads.example.test/" }
        ]});
        let page = format!(
            "<html><head><link rel=canonical href=https://rumble.com/c/ExampleChannel></head>\
             <body><div class=\"channel-header--container\">\
             <img class=\"channel-header--backsplash-img\" src=\"https://cdn.rumble.cloud/banner.jpeg\">\
             <img class=\"channel-header--img\" src=\"https://cdn.rumble.cloud/avatar.jpeg\">\
             <h1>Example &amp; Friends</h1><span>1.2K Followers</span></div>\
             <section class=\"channel-listing__container\">\
             <rum-videos-grid><script type=\"application/json\">{grid}</script></rum-videos-grid>\
             </section></body></html>"
        );
        let document = external_document(&target, &[Value::String(page)], 0).unwrap();
        assert_eq!(document["channel"]["name"], "Example & Friends");
        assert_eq!(document["channel"]["followerCount"], 1200);
        assert_eq!(
            document["channel"]["avatar"],
            "https://cdn.rumble.cloud/avatar.jpeg"
        );
        let ids: Vec<&str> = document["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["v1live1", "v1abc11", "v1repo1"]);
        assert_eq!(document["items"][0]["isLive"], true);
        assert_eq!(document["items"][0]["viewCount"], 40.0);
        assert!(document["items"][0].get("duration").is_none());
        assert_eq!(document["items"][2]["channelId"], "user/OtherUser");
        assert!(
            external_document(&target, &[Value::String("<html></html>".into())], 0)
                .unwrap_err()
                .contains("no videos it can read")
        );
        let target = parse_external_target("/external-playlist?platform=rumble&id=x").unwrap();
        assert!(external_fetch_requests(&target)
            .unwrap_err()
            .contains("no playlists"));

        // Bilibili: signed app space plus live room; the sign is
        // the JS fixture's for this channel.
        let target =
            parse_external_target("/external-channel?platform=bilibili&id=123456").unwrap();
        let requests = external_fetch_requests(&target).unwrap();
        match &requests[0] {
            ExternalRequest::Get(url) => assert_eq!(
                url,
                "https://app.bilibili.com/x/v2/space?appkey=1d8b6e7d45233436&build=7000000&mobi_app=android&platform=android&ps=20&ts=1700000000&vmid=123456&sign=34a1449d82583465d7403d0bd2ef7873"
            ),
            other => panic!("expected GET, got {other:?}"),
        }
        let upload = |index: u32, extra: Value| {
            let mut entry = json!({
                "goto": "av", "param": (1000 + index).to_string(),
                "bvid": format!("BV1xx411c{}", ["AAA", "AAB", "AAC"][index as usize]),
                "title": format!(" Video {index} "),
                "cover": format!("http://i0.hdslb.com/bfs/archive/{index}.jpg"),
                "ctime": 1700000000 + index, "duration": 60 + index, "play": 10 * index
            });
            for (key, field) in extra.as_object().unwrap() {
                entry[key] = field.clone();
            }
            entry
        };
        let space = json!({ "code": 0, "data": {
            "card": { "mid": "123456", "name": "Example User",
                      "face": "http://i0.hdslb.com/bfs/face/a.jpg",
                      "sign": "About", "fans": 42 },
            "archive": { "count": 30, "item": [
                upload(0, json!({})),
                upload(1, json!({ "goto": "cheese", "bvid": "" })),
                upload(2, json!({ "title": "<em class=\"keyword\">A</em> &amp; B" }))
            ]}
        }});
        let live = json!({ "code": 0, "data": { "123456": {
            "uid": 123456, "room_id": 1000, "live_status": 1,
            "live_time": 1700000500, "title": "Live now", "uname": "Example User",
            "face": "https://i0.hdslb.com/bfs/face/a.jpg",
            "cover_from_user": "https://i0.hdslb.com/bfs/live/cover.jpg?v=1",
            "area_v2_name": "Music"
        }}});
        let document = external_document(&target, &[space.clone(), live], 0).unwrap();
        assert_eq!(document["channel"]["name"], "Example User");
        assert_eq!(document["channel"]["followerCount"], 42.0);
        let ids: Vec<&str> = document["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            ["live1000_1700000500000", "BV1xx411cAAA", "BV1xx411cAAC"]
        );
        assert_eq!(document["items"][2]["title"], "A & B");
        assert_eq!(
            document["items"][1]["thumbnail"],
            "https://i0.hdslb.com/bfs/archive/0.jpg@480w_270h_1c.webp"
        );
        // Risk control is an error, not an empty channel.
        assert!(external_document(
            &target,
            &[json!({ "code": -352, "message": "Risk control" })],
            0
        )
        .unwrap_err()
        .contains("risk control"));

        // Playlists tab, a collection, and a series.
        let target =
            parse_external_target("/external-channel?platform=bilibili&id=123456&tab=playlists")
                .unwrap();
        let document = external_document(
            &target,
            &[
                space,
                json!({ "code": 0, "data": { "items_lists": {
                    "page": { "total": 2 },
                    "seasons_list": [{ "meta": { "season_id": 11, "name": "Collection",
                        "cover": "https://i0.hdslb.com/bfs/archive/s.jpg", "total": 60 } }],
                    "series_list": [{ "meta": { "series_id": 22, "name": "Series", "total": 3 },
                        "archives": [{ "pic": "http://i0.hdslb.com/bfs/archive/r.jpg" }] }]
                }}}),
            ],
            0,
        )
        .unwrap();
        assert_eq!(document["items"][0]["id"], "season:11");
        assert_eq!(document["items"][1]["id"], "series:22");
        assert_eq!(
            document["items"][1]["thumbnail"],
            "https://i0.hdslb.com/bfs/archive/r.jpg@480w_270h_1c.webp"
        );
        let target =
            parse_external_target("/external-playlist?platform=bilibili&id=season%3A11").unwrap();
        let document = external_document(
            &target,
            &[json!({ "code": 0, "data": {
                "info": { "title": "Collection",
                          "cover": "https://i0.hdslb.com/bfs/archive/s.jpg",
                          "media_count": 1,
                          "upper": { "mid": 123456, "name": "Example User" } },
                "medias": [{ "bvid": "BV1xx411cAAA", "title": "Video 0",
                             "cover": "https://i0.hdslb.com/bfs/archive/0.jpg",
                             "duration": 10, "pubtime": 1700000000,
                             "upper": { "mid": 123456, "name": "Example User" },
                             "cnt_info": { "play": 1 } }]
            }})],
            0,
        )
        .unwrap();
        assert_eq!(document["playlist"]["id"], "season:11");
        assert_eq!(document["items"][0]["viewCount"], 1.0);
        // A series loads first, then its archives and the
        // channel card it doesn't name.
        let target =
            parse_external_target("/external-playlist?platform=bilibili&id=series%3A22").unwrap();
        assert_eq!(
            external_fetch_requests(&target).unwrap(),
            vec![ExternalRequest::Get(
                "https://api.bilibili.com/x/series/series?series_id=22".into()
            )]
        );
        let series = json!({ "code": 0, "data": {
            "meta": { "series_id": 22, "mid": 123456, "name": "Series", "total": 21 }
        }});
        assert_eq!(
            external_followup_requests(&target, &[series.clone()]).unwrap(),
            vec![
                ExternalRequest::Get(
                    "https://api.bilibili.com/x/series/archives?mid=123456&series_id=22&pn=1&ps=20&sort=desc&only_normal=true"
                        .into()
                ),
                ExternalRequest::Get(
                    "https://api.bilibili.com/x/web-interface/card?mid=123456".into()
                ),
            ]
        );
        let archives = json!({ "code": 0, "data": {
            "page": { "num": 1, "size": 20, "total": 21 },
            "archives": [{ "bvid": "BV1xx411cAAA", "title": "Video",
                           "pic": "https://i0.hdslb.com/bfs/archive/0.jpg",
                           "pubdate": 1700000000, "duration": 5,
                           "stat": { "view": 3 } }]
        }});
        let card = json!({ "code": 0, "data": { "card": {
            "name": "Example User", "face": "https://i0.hdslb.com/bfs/face/a.jpg"
        }}});
        let document =
            external_document(&target, &[series.clone(), archives.clone(), card], 0).unwrap();
        assert_eq!(document["playlist"]["id"], "series:22");
        assert_eq!(
            document["playlist"]["url"],
            "https://space.bilibili.com/123456/lists/22?type=series"
        );
        assert_eq!(document["playlist"]["title"], "Series");
        assert_eq!(document["playlist"]["author"], "Example User");
        assert_eq!(document["playlist"]["channelId"], "123456");
        assert_eq!(
            document["playlist"]["authorAvatar"],
            "https://i0.hdslb.com/bfs/face/a.jpg@176w_176h_1c.webp"
        );
        assert_eq!(
            document["playlist"]["thumbnail"],
            "https://i0.hdslb.com/bfs/archive/0.jpg@480w_270h_1c.webp"
        );
        assert_eq!(document["playlist"]["itemCount"], 21.0);
        assert_eq!(document["items"][0]["id"], "BV1xx411cAAA");
        assert_eq!(document["items"][0]["author"], "Example User");
        assert_eq!(document["items"][0]["viewCount"], 3.0);
        // A failed card is no author, not a failed page; a
        // series that doesn't exist is an error naming it.
        let document = external_document(&target, &[series, archives, Value::Null], 0).unwrap();
        assert_eq!(document["playlist"]["author"], "");
        assert!(document["playlist"].get("authorAvatar").is_none());
        let gone = json!({ "code": 147002, "message": "Gone" });
        assert!(external_followup_requests(&target, &[gone.clone()])
            .unwrap_err()
            .contains("returned no playlist"));
        assert!(external_document(&target, &[gone], 0)
            .unwrap_err()
            .contains("returned no playlist"));
    }

    #[test]
    fn soundcloud_bilibili_command_outcomes_follow_the_js_rules() {
        let client_id = "a".repeat(32);
        // The command's bare string, validated and never echoed.
        assert_eq!(
            soundcloud_client_id_from_command(&json!(client_id)),
            Ok(client_id.clone())
        );
        for value in [
            json!("short"),
            json!("a".repeat(31) + "!"),
            json!(42),
            Value::Null,
        ] {
            let error = soundcloud_client_id_from_command(&value).unwrap_err();
            assert_eq!(error, "SoundCloud client ID not found");
        }
        // The ID is set on api-v2 addresses only, replacing a
        // stale one and keeping the rest verbatim.
        assert_eq!(
            soundcloud_api_url(
                "https://api-v2.soundcloud.com/users/183/tracks?limit=20&linked_partitioning=1",
                &client_id
            )
            .unwrap(),
            format!(
                "https://api-v2.soundcloud.com/users/183/tracks?limit=20&linked_partitioning=1&client_id={client_id}"
            )
        );
        assert_eq!(
            soundcloud_api_url(
                "https://api-v2.soundcloud.com/users/183?client_id=stale&x=1",
                &client_id
            )
            .unwrap(),
            format!("https://api-v2.soundcloud.com/users/183?x=1&client_id={client_id}")
        );
        for url in [
            "https://soundcloud.com/artist",
            "https://api-v2.soundcloud.com.evil.example/users/183",
            "https://api-v2.soundcloud.com@evil.example/users/183",
            "https://api-v2.soundcloud.com/users/183#frag",
            "http://api-v2.soundcloud.com/users/183",
        ] {
            assert!(soundcloud_api_url(url, &client_id).is_err(), "{url}");
        }
        assert!(soundcloud_api_url("https://api-v2.soundcloud.com/users/183", "short").is_err());

        // api() in soundcloud.js: one fresh-ID retry on 401/403,
        // then the status is the error; 404 is null.
        assert_eq!(
            soundcloud_response_outcome(401, "", &client_id, false),
            Ok(ExternalCommandOutcome::RetrySoundCloudClientId {
                rejected: client_id.clone()
            })
        );
        assert_eq!(
            soundcloud_response_outcome(403, "", &client_id, true),
            Err("SoundCloud returned HTTP 403".to_owned())
        );
        assert_eq!(
            soundcloud_response_outcome(404, "<html>", &client_id, false),
            Ok(ExternalCommandOutcome::Document(Value::Null))
        );
        assert_eq!(
            soundcloud_response_outcome(500, "{}", &client_id, false),
            Err("SoundCloud returned HTTP 500".to_owned())
        );
        assert!(
            soundcloud_response_outcome(200, "<html>", &client_id, false)
                .unwrap_err()
                .contains("not JSON")
        );
        // A judged answer feeds the existing external models.
        let user = json!({
            "kind": "user", "id": 183, "username": "Artist",
            "permalink_url": "https://soundcloud.com/artist"
        });
        let ExternalCommandOutcome::Document(user_doc) =
            soundcloud_response_outcome(200, &user.to_string(), &client_id, false).unwrap()
        else {
            panic!("expected a document");
        };
        let target = parse_external_target("/external-channel?platform=soundcloud&id=183").unwrap();
        let document =
            external_document(&target, &[user_doc, json!({ "collection": [] })], 0).unwrap();
        let channel = ExternalChannel::from_value(&document["channel"]).unwrap();
        assert_eq!(channel.platform, "soundcloud");
        assert_eq!(channel.name, "Artist");

        // request() in bilibili.js over the {status, body}
        // envelope: risk control repeats twice, then errors.
        let envelope = |status: u64, body: &str| json!({ "status": status, "body": body });
        for attempt in [1, 2] {
            assert_eq!(
                bilibili_command_outcome(&envelope(412, "<html>"), attempt),
                Ok(ExternalCommandOutcome::RetryBilibiliRiskControl)
            );
            assert_eq!(
                bilibili_command_outcome(&envelope(200, r#"{"code":-352}"#), attempt),
                Ok(ExternalCommandOutcome::RetryBilibiliRiskControl)
            );
        }
        for value in [envelope(412, ""), envelope(200, r#"{"code":-412}"#)] {
            assert_eq!(
                bilibili_command_outcome(&value, 3),
                Err("Bilibili's risk control rejected the request".to_owned())
            );
        }
        assert_eq!(
            bilibili_command_outcome(&envelope(404, "<html>"), 1),
            Ok(ExternalCommandOutcome::Document(Value::Null))
        );
        for body in [r#"{"code":-404}"#, r#"{"code":147002}"#] {
            assert_eq!(
                bilibili_command_outcome(&envelope(200, body), 1),
                Ok(ExternalCommandOutcome::Document(Value::Null))
            );
        }
        assert_eq!(
            bilibili_command_outcome(&envelope(503, r#"{"code":0}"#), 1),
            Err("Bilibili returned HTTP 503".to_owned())
        );
        assert_eq!(
            bilibili_command_outcome(&envelope(200, r#"{"code":-101,"message":"x"}"#), 1),
            Err("Bilibili returned code -101".to_owned())
        );
        // Broken answers are errors, never a not-found page.
        for body in ["<html>", "null", "[1]", r#"{"data":{}}"#, r#"{"code":"0"}"#] {
            assert_eq!(
                bilibili_command_outcome(&envelope(200, body), 1),
                Err("Bilibili returned no data".to_owned()),
                "{body}"
            );
        }
        for value in [
            json!(null),
            json!({ "body": "{}" }),
            json!({ "status": "200", "body": "{}" }),
            json!({ "status": 99, "body": "{}" }),
            json!({ "status": 200 }),
            json!({ "status": 200, "body": { "code": 0 } }),
        ] {
            assert_eq!(
                bilibili_command_outcome(&value, 1),
                Err("Bilibili command response is not {status, body}".to_owned()),
                "{value}"
            );
        }
        // Code 0 hands the answer to the existing models.
        let space = json!({ "code": 0, "data": {
            "card": { "mid": "123456", "name": "Example User" },
            "archive": { "item": [] }
        }});
        let ExternalCommandOutcome::Document(space_doc) =
            bilibili_command_outcome(&envelope(200, &space.to_string()), 1).unwrap()
        else {
            panic!("expected a document");
        };
        let target =
            parse_external_target("/external-channel?platform=bilibili&id=123456").unwrap();
        let document = external_document(&target, &[space_doc, Value::Null], 0).unwrap();
        let channel = ExternalChannel::from_value(&document["channel"]).unwrap();
        assert_eq!(channel.platform, "bilibili");
        assert_eq!(channel.name, "Example User");
        assert!(document["items"].as_array().unwrap().is_empty());
    }

    fn cached_feed() -> FeedCache {
        FeedCache::new(
            "rss:https://example.com/feed".into(),
            vec![json!({ "videoId": "a" })],
            vec!["a".into()],
            Some(" \"v1\" ".into()),
            Some("Wed, 23 Dec 2026 00:00:00 GMT".into()),
            1_000,
        )
    }

    #[test]
    fn feed_cache_revalidation_follows_ttl_and_validators() {
        let cached = cached_feed();
        assert_eq!(cached.etag.as_deref(), Some("\"v1\""));
        // Inside the TTL the cached items stand; at the TTL
        // boundary and with no TTL window it revalidates.
        assert_eq!(
            feed_cache_revalidation(Some(&cached), 1_500, 1_000),
            FeedRevalidation::Fresh
        );
        let conditional = FeedRevalidation::Conditional(vec![
            ("If-None-Match".into(), "\"v1\"".into()),
            (
                "If-Modified-Since".into(),
                "Wed, 23 Dec 2026 00:00:00 GMT".into(),
            ),
        ]);
        assert_eq!(
            feed_cache_revalidation(Some(&cached), 2_000, 1_000),
            conditional
        );
        assert_eq!(
            feed_cache_revalidation(Some(&cached), 1_500, 0),
            conditional
        );
        // No cache, no validators, an unknown or future fetch
        // time, and trimmed-away items never serve as fresh.
        assert_eq!(
            feed_cache_revalidation(None, 1_500, 1_000),
            FeedRevalidation::Full
        );
        let bare = FeedCache::new(
            "platform:peertube:chan".into(),
            vec![json!({ "videoId": "a" })],
            vec![],
            Some("  ".into()),
            Some("bad\u{7}date".into()),
            1_000,
        );
        assert_eq!(bare.etag, None);
        assert_eq!(bare.last_modified, None);
        assert_eq!(
            feed_cache_revalidation(Some(&bare), 9_999, 1_000),
            FeedRevalidation::Full
        );
        let mut unknown_age = cached.clone();
        unknown_age.fetched_at_ms = 0;
        assert!(!unknown_age.is_fresh(1_500, 1_000));
        assert!(!cached.is_fresh(500, 1_000));
        let mut trimmed = cached.clone();
        trimmed.items.clear();
        assert!(!trimmed.is_fresh(1_500, 1_000));
        // Trimmed rows refetch in full: sending the kept
        // validators would answer a 304 with nothing to serve.
        assert_eq!(
            feed_cache_revalidation(Some(&trimmed), 9_999, 0),
            FeedRevalidation::Full
        );
    }

    #[test]
    fn feed_cache_response_folds_304_and_replaces_on_2xx() {
        let cached = cached_feed();
        // 304 keeps items/seen, restamps, and folds repeated
        // validators over the sent pair.
        let kept = feed_cache_after_response(
            Some(&cached),
            &cached.id,
            304,
            &[("ETag".into(), "\"v2\"".into())],
            None,
            5_000,
        )
        .unwrap();
        assert_eq!(kept.items, cached.items);
        assert_eq!(kept.seen, cached.seen);
        assert_eq!(kept.etag.as_deref(), Some("\"v2\""));
        assert_eq!(kept.last_modified, cached.last_modified);
        assert_eq!(kept.fetched_at_ms, 5_000);
        // 304 with nothing (or another feed) cached is an error,
        // never an empty feed.
        assert_eq!(
            feed_cache_after_response(None, &cached.id, 304, &[], None, 5_000),
            Err(FeedCacheError::NotModifiedWithoutCache)
        );
        assert_eq!(
            feed_cache_after_response(
                Some(&cached),
                "rss:https://example.com/other",
                304,
                &[],
                None,
                5_000
            ),
            Err(FeedCacheError::NotModifiedWithoutCache)
        );
        // A 304 against trimmed-away rows is the same error:
        // there is nothing cached to serve.
        let mut trimmed = cached.clone();
        trimmed.items.clear();
        assert_eq!(
            feed_cache_after_response(Some(&trimmed), &cached.id, 304, &[], None, 5_000),
            Err(FeedCacheError::NotModifiedWithoutCache)
        );
        // 2xx replaces items and validators wholesale: a server
        // that stops sending them clears the old pair.
        let fresh = feed_cache_after_response(
            Some(&cached),
            &cached.id,
            200,
            &[],
            Some((vec![json!({ "videoId": "b" })], vec!["b".into()])),
            6_000,
        )
        .unwrap();
        assert_eq!(fresh.items, vec![json!({ "videoId": "b" })]);
        assert_eq!(fresh.etag, None);
        assert_eq!(fresh.last_modified, None);
        assert_eq!(fresh.fetched_at_ms, 6_000);
        assert_eq!(
            feed_cache_after_response(Some(&cached), &cached.id, 200, &[], None, 6_000),
            Err(FeedCacheError::MissingItems)
        );
        assert_eq!(
            feed_cache_after_response(Some(&cached), &cached.id, 429, &[], None, 6_000),
            Err(FeedCacheError::Http(429))
        );
        assert_eq!(
            feed_cache_after_response(None, "history:1", 200, &[], None, 6_000),
            Err(FeedCacheError::InvalidId)
        );
    }

    #[test]
    fn feed_cache_value_round_trips_persist_shape() {
        let cached = cached_feed();
        let doc = cached.to_value();
        assert_eq!(doc["_id"], json!("rss:https://example.com/feed"));
        assert_eq!(doc["etag"], json!("\"v1\""));
        assert_eq!(doc["lastModified"], json!("Wed, 23 Dec 2026 00:00:00 GMT"));
        assert_eq!(doc["fetchedAt"], json!(1_000));
        assert_eq!(FeedCache::from_value(&doc), Some(cached.clone()));
        // A pre-timestamp document loads with unknown age, and
        // unknown fields ride past the parser untouched.
        let old = json!({
            "_id": "rss:https://example.com/feed",
            "items": [],
            "seen": ["a", 7],
            "etag": "  ",
        });
        let loaded = FeedCache::from_value(&old).unwrap();
        assert_eq!(loaded.fetched_at_ms, 0);
        assert_eq!(loaded.seen, vec!["a".to_string()]);
        assert_eq!(loaded.etag, None);
        assert!(loaded.to_value().get("fetchedAt").is_none());
        assert!(loaded.to_value().get("etag").is_none());
        // Non-feed documents are not cache entries.
        assert_eq!(FeedCache::from_value(&json!({ "_id": "rss:" })), None);
        assert_eq!(FeedCache::from_value(&json!({ "_id": "profiles:1" })), None);
        // A feed URL carrying credentials never becomes a
        // persisted cache id.
        assert_eq!(
            FeedCache::from_value(&json!({
                "_id": "rss:https://user:pass@example.com/feed",
                "items": [{ "videoId": "a" }],
            })),
            None
        );
        assert_eq!(
            feed_cache_after_response(
                None,
                "rss:https://user:pass@example.com/feed",
                200,
                &[],
                Some((vec![], vec![])),
                1_000,
            ),
            Err(FeedCacheError::InvalidId)
        );
        // The persist entry shape carries everything, timestamp
        // included.
        let entry = cached.to_persist_entry();
        assert_eq!(entry.id, cached.id);
        assert_eq!(entry.etag, cached.etag);
        assert_eq!(
            FeedCache::from_persist_entry(entry).fetched_at_ms,
            cached.fetched_at_ms
        );
    }

    #[test]
    fn soundcloud_trending_fixture_validates_and_errors_stay_honest() {
        // The live mixed-selections shape: selection rows holding
        // their cards under `items.collection`.
        let chart = json!({
            "collection": [{
                "kind": "selection", "id": "soundcloud:selections:curated",
                "items": { "collection": [{
                    "kind": "track", "id": 123456789,
                    "permalink_url": "https://soundcloud.com/artist-one/first-track",
                    "title": "First Track", "duration": 213_499,
                    "playback_count": 4200, "public": true, "sharing": "public",
                    "user": { "id": 98765, "username": "Artist One" }
                }]}
            }],
            "next_href":
                "https://api-v2.soundcloud.com/mixed-selections?offset=20&client_id=secret-id"
        });
        let doc = external_trending_document("soundcloud", &chart).unwrap();
        assert_eq!(doc["cards"][0]["kind"], json!("item"));
        assert_eq!(doc["cards"][0]["item"]["platform"], json!("soundcloud"));
        assert_eq!(doc["cards"][0]["item"]["title"], json!("First Track"));
        // The continuation is kept, the client ID is not.
        assert_eq!(
            doc["continuation"],
            json!("https://api-v2.soundcloud.com/mixed-selections?offset=20")
        );
        // A present, empty chart is a genuine empty page.
        let empty = external_trending_document("soundcloud", &json!({ "collection": [] })).unwrap();
        assert_eq!(empty["cards"], json!([]));
        // Rejected, malformed, unreadable, and challenged answers
        // are errors, never an empty trending page.
        for (answer, message) in [
            (
                json!({ "errors": [{ "error_message": "unauthorized" }] }),
                "SoundCloud rejected the trending request",
            ),
            (Value::Null, "SoundCloud returned no trending list"),
            (
                json!({ "collection": "nope" }),
                "SoundCloud returned no trending list",
            ),
            (
                json!({ "collection": [{ "kind": "track" }] }),
                "SoundCloud returned a trending list with no readable entries",
            ),
            (
                json!("<html><head><title>Just a moment...</title></head></html>"),
                "SoundCloud asked for a browser check",
            ),
        ] {
            assert_eq!(
                external_trending_document("soundcloud", &answer),
                Err(message.to_owned()),
                "{answer}"
            );
        }
    }

    #[test]
    fn soundcloud_repeated_cursor_ends_paging() {
        // The answer's next_href names the page just folded,
        // spelled with the client ID and page size the planner
        // normalizes away: paging ends instead of looping, on
        // the trending fold and the search fold alike.
        let home = |query: &str| ExternalTarget::Home {
            platform: "soundcloud".to_owned(),
            query: query.to_owned(),
        };
        let repeated = external_home_next_document(
            &home(""),
            &[json!({
                "collection": [],
                "next_href": "https://api-v2.soundcloud.com/mixed-selections?offset=20&client_id=secret-id&limit=99",
            })],
            0,
            "https://api-v2.soundcloud.com/mixed-selections?offset=20",
        )
        .unwrap();
        assert_eq!(repeated["continuation"], Value::Null);
        let repeated = external_home_next_document(
            &home("lofi"),
            &[json!({
                "collection": [],
                "next_href": "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20&client_id=secret-id&limit=99",
            })],
            0,
            "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20",
        )
        .unwrap();
        assert_eq!(repeated["continuation"], Value::Null);
        // A cursor that advances still pages on.
        let advancing = external_home_next_document(
            &home("lofi"),
            &[json!({
                "collection": [],
                "next_href": "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=40",
            })],
            0,
            "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20",
        )
        .unwrap();
        assert_eq!(
            advancing["continuation"],
            json!("https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=40")
        );
    }

    #[test]
    fn peertube_trending_fixture_validates_and_errors_stay_honest() {
        let trending = json!({
            "total": 1,
            "data": [{
                "uuid": "123e4567-e89b-12d3-a456-426614174000",
                "shortUUID": "aB3dEf7HiJkLmNoPqRsTuV",
                "name": "Morning ride",
                "url": "https://videos.example.org/w/aB3dEf7HiJkLmNoPqRsTuV",
                "duration": 372, "views": 1204, "isLive": false,
                "privacy": { "id": 1 },
                "channel": {
                    "name": "rider", "host": "videos.example.org",
                    "displayName": "Rider"
                }
            }]
        });
        let doc = external_trending_document("peertube", &trending).unwrap();
        assert_eq!(doc["cards"][0]["item"]["platform"], json!("peertube"));
        assert_eq!(
            doc["cards"][0]["item"]["id"],
            json!("123e4567-e89b-12d3-a456-426614174000")
        );
        assert_eq!(doc["cards"][0]["item"]["title"], json!("Morning ride"));
        assert_eq!(
            doc["cards"][0]["item"]["channelId"],
            json!("rider@videos.example.org")
        );
        let empty =
            external_trending_document("peertube", &json!({ "total": 0, "data": [] })).unwrap();
        assert_eq!(empty["cards"], json!([]));
        for (answer, message) in [
            (
                json!({ "detail": "instance unavailable" }),
                "PeerTube rejected the trending request",
            ),
            (Value::Null, "PeerTube returned no trending list"),
            (
                json!({ "total": "many", "data": [] }),
                "PeerTube returned no trending list",
            ),
            (
                json!({ "total": 1, "data": [{ "name": "no id" }] }),
                "PeerTube returned a trending list with no readable entries",
            ),
            (
                json!("<html>challenges.cloudflare.com</html>"),
                "PeerTube asked for a browser check",
            ),
        ] {
            assert_eq!(
                external_trending_document("peertube", &answer),
                Err(message.to_owned()),
                "{answer}"
            );
        }
    }

    #[test]
    fn rumble_trending_fixture_validates_and_challenge_stays_an_error() {
        let home = "<html><body><ol><li><article class=\"video-item \">\
            <a href=\"/v1home1-example-video.html\"><h3 class=video-item--title>\
            Example video</h3></a>\
            <a class=\"video-item--by-a\" href=\"/user/ExampleUser\">\
            <div>Example User</div></a></article></li></ol></body></html>";
        let doc = external_trending_document("rumble", &json!(home)).unwrap();
        assert_eq!(doc["cards"][0]["item"]["platform"], json!("rumble"));
        assert_eq!(doc["cards"][0]["item"]["title"], json!("Example video"));
        // A 404 front page is an error, not an empty trending list.
        assert_eq!(
            external_trending_document("rumble", &Value::Null),
            Err("Rumble returned HTTP 404".to_owned())
        );
        // A challenge page and a challenged shell envelope are
        // errors with the parser's own message, not empty lists.
        let challenge = "<html><head><title>Just a moment...</title></head>\
                         <body>challenges.cloudflare.com</body></html>";
        for answer in [
            json!(challenge),
            json!({ "status": 403, "text": "", "challenge": true }),
        ] {
            assert_eq!(
                external_trending_document("rumble", &answer),
                Err("Rumble presented a challenge the shell session has not passed yet".to_owned()),
                "{answer}"
            );
        }
        assert_eq!(
            external_trending_document("rumble", &json!({ "status": 500, "text": "" })),
            Err("Rumble returned HTTP 500".to_owned())
        );
        // The home fold routes trending through the validator.
        assert_eq!(
            external_home_document("rumble", "", &[json!(challenge)], 0, None),
            Err("Rumble presented a challenge the shell session has not passed yet".to_owned())
        );
        assert!(external_trending_document("twitch", &Value::Null).is_err());
    }

    #[test]
    fn external_home_next_requests_plan_each_platform() {
        let home = |platform: &str, query: &str| ExternalTarget::Home {
            platform: platform.to_owned(),
            query: query.to_owned(),
        };
        let url = |target: &ExternalTarget, continuation: &str| match &external_home_next_requests(
            target,
            continuation,
        )
        .unwrap()[0]
        {
            ExternalRequest::Get(url) => url.clone(),
            other => panic!("expected a GET plan, got {other:?}"),
        };
        // Each platform pages through its own planner's token.
        assert!(url(
            &home("soundcloud", "lofi"),
            "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20"
        )
        .contains("offset=20"));
        assert!(url(&home("bilibili", ""), "2").contains("pn=2"));
        assert!(url(&home("bilibili", "lofi"), "3").contains("pn=3"));
        assert!(url(&home("dailymotion", "lofi"), "2").contains("page=2"));
        assert!(url(&home("peertube", "lofi"), "20").contains("start=20"));
        assert!(url(&home("peertube", ""), "20").contains("start=20"));
        assert!(url(&home("mediaccc", "rust"), "2").contains("page=2"));
        assert!(url(&home("rumble", "lofi"), "2").contains("page=2"));
        // Odysee home is a claim_search POST for that page.
        let odysee = external_home_next_requests(&home("odysee", ""), "2").unwrap();
        let ExternalRequest::Post(request) = &odysee[0] else {
            panic!("odysee home plans a POST");
        };
        assert_eq!(request.body["params"]["page"], json!(2));
        // Odysee search still goes through the follow-up claim
        // lookup on the next page, with the same target.
        let search = home("odysee", "lofi");
        assert!(url(&search, "20").contains("from=20"));
        let hits = json!([{ "claimId": "0123456789abcdef0123456789abcdef01234567" }]);
        let followups = external_followup_requests(&search, &[hits]).unwrap();
        assert_eq!(followups.len(), 1);
        // Anything that is not a next page is an honest error.
        assert!(external_home_next_requests(&home("bilibili", ""), "").is_err());
        assert!(external_home_next_requests(&home("bilibili", ""), "x").is_err());
        assert!(external_home_next_requests(&home("peertube", ""), "x").is_err());
        assert!(external_home_next_requests(&home("mediaccc", ""), "2").is_err());
        assert!(external_home_next_requests(&home("twitch", ""), "2").is_err());
        assert!(external_home_next_document(&home("bilibili", ""), &[], 0, "").is_err());
    }

    #[test]
    fn external_home_first_page_keeps_continuation_and_next_page_counts_on() {
        // Non-trending first pages carry their token too.
        let daily = external_home_document(
            "dailymotion",
            "lofi",
            &[json!({ "list": [{}], "has_more": true })],
            0,
            None,
        )
        .unwrap();
        assert_eq!(daily["continuation"], json!("2"));
        let bili_doc = json!({
            "code": 0,
            "data": { "list": [{}], "no_more": false },
        });
        let first = external_home_document("bilibili", "", &[bili_doc.clone()], 0, None).unwrap();
        assert_eq!(first["continuation"], json!("2"));
        // The next page counts from the token it was planned
        // with, for page-numbered platforms alike.
        let target = ExternalTarget::Home {
            platform: "bilibili".to_owned(),
            query: String::new(),
        };
        let next = external_home_next_document(&target, &[bili_doc], 0, "2").unwrap();
        assert_eq!(next["continuation"], json!("3"));
        let ccc_target = ExternalTarget::Home {
            platform: "mediaccc".to_owned(),
            query: "rust".to_owned(),
        };
        let talks = json!({ "events": vec![json!({}); 25] });
        let ccc_next = external_home_next_document(&ccc_target, &[talks], 0, "2").unwrap();
        assert_eq!(ccc_next["continuation"], json!("3"));
        // The media.ccc.de home list is one page: no token.
        let ccc_home =
            external_home_document("mediaccc", "", &[json!({ "conferences": [] })], 0, None)
                .unwrap();
        assert_eq!(ccc_home["continuation"], Value::Null);
    }

    #[test]
    fn merge_external_home_documents_dedupes_and_ends() {
        let card = |kind: &str, platform: &str, id: &str, url: &str| {
            json!({ "kind": kind, kind: {
                "platform": platform, "id": id, "url": url, "title": id,
            }})
        };
        let existing = json!({
            "cards": [
                card("item", "bilibili", "BV1", "https://example.test/1"),
                card("item", "bilibili", "", "https://example.test/2"),
                card("channel", "bilibili", "BV1", "https://example.test/c1"),
            ],
            "continuation": "2",
            "heading": "kept",
        });
        let next = json!({
            "cards": [
                // Same kind, platform, and ID: a repeat.
                card("item", "bilibili", "BV1", "https://example.test/1"),
                // Same ID on another platform: a different card.
                card("item", "odysee", "BV1", "https://example.test/o1"),
                // No ID: the address is the identity.
                card("item", "bilibili", "", "https://example.test/2"),
                card("item", "bilibili", "BV2", "https://example.test/3"),
            ],
            "continuation": "3",
        });
        let merged = merge_external_home_documents(&existing, &next);
        let ids: Vec<&str> = merged["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| {
                let kind = card["kind"].as_str().unwrap();
                card[kind]["url"].as_str().unwrap()
            })
            .collect();
        assert_eq!(
            ids,
            [
                "https://example.test/1",
                "https://example.test/2",
                "https://example.test/c1",
                "https://example.test/o1",
                "https://example.test/3",
            ]
        );
        assert_eq!(merged["continuation"], json!("3"));
        assert_eq!(merged["heading"], json!("kept"));
        // A next page with no token ends load-more: the key
        // goes, it does not keep the stale token.
        let ended = merge_external_home_documents(
            &merged,
            &json!({ "cards": [], "continuation": Value::Null }),
        );
        assert!(ended.get("continuation").is_none());
        assert_eq!(ended["cards"], merged["cards"]);
    }

    #[test]
    fn twitch_home_and_search_load_more_by_cursor() {
        let home = ExternalTarget::Twitch {
            tab: None,
            query: String::new(),
        };
        let stream = |id: &str, cursor: &str| {
            json!({ "cursor": cursor, "node": {
                "id": id, "title": "Live", "viewersCount": 5,
                "broadcaster": { "id": "9", "login": "chan", "displayName": "Chan" },
            }})
        };
        let streams_page = |edges: Vec<Value>, has_next: bool| {
            json!({ "data": { "streams": {
                "pageInfo": { "hasNextPage": has_next }, "edges": edges,
            }}})
        };
        let games = json!({ "data": { "games": { "edges": [{ "node": {
            "slug": "chess", "displayName": "Chess", "viewersCount": 7,
        }}]}}});
        // First page: streams ask for their cursor, categories
        // ride along once; the document mints the last edge's
        // cursor only while a next page exists.
        let first_requests = external_fetch_requests(&home).unwrap();
        assert_eq!(first_requests.len(), 2);
        let ExternalRequest::Post(request) = &first_requests[0] else {
            panic!("twitch home plans a POST");
        };
        assert!(request.body["query"].as_str().unwrap().contains("pageInfo"));
        assert_eq!(request.body["variables"]["cursor"], Value::Null);
        let first = external_document(
            &home,
            &[
                streams_page(vec![stream("1", "c0"), stream("2", "c1")], true),
                games,
            ],
            0,
        )
        .unwrap();
        assert_eq!(first["continuation"], json!("c1"));
        assert_eq!(first["categories"][0]["id"], json!("chess"));
        let last = external_document(
            &home,
            &[
                streams_page(vec![stream("1", "c0")], false),
                json!({"data": {"games": {"edges": []}}}),
            ],
            0,
        )
        .unwrap();
        assert_eq!(last["continuation"], Value::Null);
        // Next page: one streams request at the cursor, no
        // categories refetch; a foreign cursor plans nothing.
        let next_requests = external_home_next_requests(&home, "c1").unwrap();
        assert_eq!(next_requests.len(), 1);
        let ExternalRequest::Post(request) = &next_requests[0] else {
            panic!("twitch next page plans a POST");
        };
        assert_eq!(request.body["variables"]["cursor"], json!("c1"));
        assert!(external_home_next_requests(&home, "").is_err());
        assert!(external_home_next_requests(&home, "bad cursor!").is_err());
        let next = external_home_next_document(
            &home,
            &[streams_page(
                vec![stream("2", "c1"), stream("3", "c2")],
                true,
            )],
            0,
            "c1",
        )
        .unwrap();
        assert_eq!(next["continuation"], json!("c2"));
        assert_eq!(next["categories"], json!([]));
        // Merge dedupes items, keeps first-page categories,
        // and a page with no cursor ends load-more.
        let merged = merge_external_home_documents(&first, &next);
        let ids: Vec<&str> = merged["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["1", "2", "3"]);
        assert_eq!(merged["categories"], first["categories"]);
        assert_eq!(merged["continuation"], json!("c2"));
        let ended = external_home_next_document(
            &home,
            &[streams_page(vec![stream("4", "c3")], false)],
            0,
            "c2",
        )
        .unwrap();
        let merged = merge_external_home_documents(&merged, &ended);
        assert!(merged.get("continuation").is_none());
        assert_eq!(merged["items"].as_array().unwrap().len(), 4);

        // Search: the section cursor continues only a full
        // page of 20, and the next request carries it.
        let search = ExternalTarget::Twitch {
            tab: None,
            query: "chess".to_owned(),
        };
        let video = |id: u32| {
            json!({ "id": id.to_string(), "title": "VOD",
                    "owner": { "id": "9", "login": "chan", "displayName": "Chan" } })
        };
        let search_page = |count: u32, cursor: &str| {
            json!({ "data": { "searchFor": { "videos": {
                "cursor": cursor,
                "items": (1..=count).map(video).collect::<Vec<_>>(),
            }}}})
        };
        let first = external_document(&search, &[search_page(20, "s1")], 0).unwrap();
        assert_eq!(first["continuation"], json!("s1"));
        let short = external_document(&search, &[search_page(3, "s1")], 0).unwrap();
        assert_eq!(short["continuation"], Value::Null);
        let next_requests = external_home_next_requests(&search, "s1").unwrap();
        let ExternalRequest::Post(request) = &next_requests[0] else {
            panic!("twitch search next page plans a POST");
        };
        assert_eq!(request.body["variables"]["query"], json!("chess"));
        assert_eq!(request.body["variables"]["cursor"], json!("s1"));
        assert!(request.body["query"]
            .as_str()
            .unwrap()
            .contains("cursor: $cursor"));
        let next = external_home_next_document(&search, &[search_page(20, "s2")], 0, "s1").unwrap();
        assert_eq!(next["continuation"], json!("s2"));
        // Same VODs again: merge adds nothing and keeps order.
        let merged = merge_external_home_documents(&first, &next);
        assert_eq!(merged["items"].as_array().unwrap().len(), 20);
        assert_eq!(merged["continuation"], json!("s2"));
        assert!(
            external_home_next_document(&search, &[search_page(20, "s2")], 0, "bad cursor!")
                .is_err()
        );
    }

    #[test]
    fn data_source_defaults_to_no_route_fetch() {
        let shell = FakeShell;
        assert_eq!(shell.load_app_data().unwrap().profiles.len(), 2);
        assert_eq!(shell.load_route(&Route::History).unwrap(), Value::Null);
        assert!(shell.save_setting("theme", &json!("dark")).is_ok());
    }
}
