//! Web persistence: settings, subscriptions (inside profiles),
//! watch history, user playlists, the feed cache, and the
//! multi-tab session
//! survive a reload through `localStorage`.
//!
//! One JSON document under [`STORAGE_KEY`], shaped like the storage
//! documents [`AppData::from_values`] already reads:
//! `{"version":2,"activeProfileId":…,"profiles":[…],"settings":{…},
//! "history":[…],"playlists":[…],"feedCache":[…],
//! "tabSession":{"tabs":[…],"activeTabId":…}}`. Fields this layer
//! does not model (a history record's `watchProgress`,
//! `description`, `lengthSeconds`; a playlist's `description`,
//! `customThumbnail`) ride along verbatim from the loaded
//! document, like playlist items, so a save never strips what
//! the summaries cannot hold; modeled fields always win. The
//! feed cache mirrors the original `feedCache` datastore: one
//! document per followed feed (`rss:<feedUrl>` or
//! `platform:<…>`, see `src/feedCache.js`) with its last items
//! and seen IDs, plus the response validators (`etag`,
//! `lastModified`) for a conditional refresh, which the JS
//! source never stored. The tab session mirrors the shell's
//! `tab_session_save` shape (one `url` route per tab) and its
//! sanitizer: at most [`MAX_TABS`] tabs, duplicate ids keep the
//! first, a stale `activeTabId` falls back to the first tab, and
//! incognito tabs are dropped before anything reaches storage, so
//! they never touch disk. The web state holds playlist
//! summaries only, so a playlist's `videos` items are kept verbatim
//! from the loaded document and written back untouched while the
//! summary's count still matches them; a count that changed in the
//! session wins and the stale items are dropped rather than saved
//! contradicting it.
//!
//! Safety rules, in order: a document from a newer schema is left
//! untouched and saving is disabled for the session, so an old build
//! never clobbers newer data; a corrupt document is copied to
//! [`CORRUPT_KEY`] before defaults replace it, and that copy is
//! cleared once a good document loads again (or dropped to
//! free quota for a save that fits no other way); a quota failure on
//! save retries with history trimmed to the newest
//! [`HISTORY_QUOTA_KEEP`] entries, then with a minimal document
//! (no history, feed cache, or playlist items), and the outcome
//! is reported to the caller instead of failing silently. A save
//! also refuses to overwrite a document another tab wrote since
//! this tab last loaded or saved (compare-and-swap on the raw
//! text), so a stale tab cannot erase a newer tab's state. Storage
//! access itself can throw (blocked cookies, private mode), so every
//! call goes through `Reflect` and treats errors as "no storage",
//! like the rest of the shell, because the `web-sys` `Storage`
//! feature is not enabled. On the host both entry points are no-ops.

use serde_json::{json, Value};

use crate::data::AppData;

/// The `localStorage` key holding the persisted web state.
pub const STORAGE_KEY: &str = "opentubex-web-state";
/// Where a corrupt document is preserved before defaults replace it.
pub const CORRUPT_KEY: &str = "opentubex-web-state.corrupt";
/// Current schema version. Version 0 is the same document without
/// the `version` field, version 1 has no `tabSession`, and
/// version 2 has no `feedCache`; all load as-is (the missing
/// slice starts empty) and the next save rewrites the document
/// as the current version. The bump matters: an older build
/// meeting a newer document sees [`LoadOutcome::Future`] and
/// leaves it alone instead of saving over a slice it cannot read.
pub const SCHEMA_VERSION: u64 = 3;
/// History entries kept when a full save hits the storage quota.
pub const HISTORY_QUOTA_KEEP: usize = 200;
/// Tabs kept in the persisted session, matching the shell's cap.
pub const MAX_TABS: usize = 200;
/// Feed-cache documents kept, one per followed feed. The
/// original datastore is unbounded; this only bounds a corrupt
/// or runaway document, far above any real subscription count.
pub const MAX_FEED_CACHE: usize = 5_000;
/// Seen item IDs kept per feed. The original keeps at least
/// 500 (`MAX_SEEN_HISTORY_PER_FEED` in `rssFeeds.js`), more
/// while a feed itself holds more seen items.
pub const MAX_FEED_SEEN: usize = 1_000;
/// History entries kept on decode, matching the cap the watch
/// screen applies when recording (`HISTORY_CAP` in `app.rs`).
/// Without it an imported or runaway document loads unbounded
/// and every later save re-encodes (and quota-fails on) all of it.
pub const MAX_HISTORY: usize = 1_000;
/// Playlist items kept per playlist on decode; items past the
/// cap are dropped (and the summary count follows) instead of
/// riding along forever.
pub const MAX_PLAYLIST_VIDEOS: usize = 5_000;
/// Serialized size cap for one unmodeled history/playlist
/// field kept verbatim. A description is text, not a blob;
/// anything larger is dropped rather than quota-blocking
/// every save.
pub const MAX_EXTRA_BYTES: usize = 4_096;

/// One tab in the persisted session: its route (`url`, a hash route
/// like `#/watch/…` in this shell), title, and pinned flag.
/// `is_incognito` tabs exist only in memory; [`set_tab_state`]
/// drops them, so a stored document never contains one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedTab {
    pub id: String,
    pub url: String,
    pub title: String,
    pub is_pinned: bool,
    pub is_incognito: bool,
}

/// The persisted multi-tab session: the tab list in display order
/// and which tab is active. `active_tab_id` is `None` only when
/// there are no tabs; sanitizing points a stale or incognito
/// active id at the first remaining tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedTabState {
    pub tabs: Vec<PersistedTab>,
    pub active_tab_id: Option<String>,
}

thread_local! {
    /// Tab session from the last decoded document, replaced by
    /// [`set_tab_state`] as the tab strip changes. [`AppData`]
    /// holds no tabs, so like playlist items the session rides
    /// along here between load and save; encoding an untouched
    /// session writes the loaded one back unchanged.
    static TAB_STATE: std::cell::RefCell<PersistedTabState> =
        std::cell::RefCell::new(PersistedTabState::default());
}

/// The tab session to restore at startup: what the last [`decode`]
/// read, or what [`set_tab_state`] last stored. Never contains
/// incognito tabs.
pub fn tab_state() -> PersistedTabState {
    TAB_STATE.with(|state| state.borrow().clone())
}

/// Records the current tab strip for the next save. Incognito
/// tabs are dropped here, not at encode time, so they are never
/// held in the persistence slice at all; the rest is sanitized
/// like the shell's session store (see the module docs).
pub fn set_tab_state(state: PersistedTabState) {
    let sanitized = sanitize_persisted_tab_state(state.tabs, state.active_tab_id.as_deref());
    TAB_STATE.with(|slot| *slot.borrow_mut() = sanitized);
}

/// The shell sanitizer's rules, shared by load and save: incognito
/// and malformed tabs (empty or overlong id/url, control
/// characters in the url) drop out, duplicate ids keep the first,
/// titles truncate, the list caps at [`MAX_TABS`], and a stale
/// active id falls back to the first tab.
fn sanitize_persisted_tab_state(
    tabs: Vec<PersistedTab>,
    active_tab_id: Option<&str>,
) -> PersistedTabState {
    let mut kept: Vec<PersistedTab> = Vec::new();
    for mut tab in tabs {
        if kept.len() >= MAX_TABS {
            break;
        }
        if tab.is_incognito
            || tab.id.is_empty()
            || tab.id.len() > 128
            || tab.url.is_empty()
            || tab.url.len() > 4096
            || tab.url.chars().any(char::is_control)
            || kept.iter().any(|seen| seen.id == tab.id)
        {
            continue;
        }
        tab.title = tab.title.chars().take(500).collect();
        kept.push(tab);
    }
    let active_tab_id = active_tab_id
        .filter(|id| kept.iter().any(|tab| tab.id == *id))
        .map(str::to_owned)
        .or_else(|| kept.first().map(|tab| tab.id.clone()));
    PersistedTabState {
        tabs: kept,
        active_tab_id,
    }
}

fn tab_session_value() -> Value {
    let state = tab_state();
    json!({
        "tabs": state.tabs.iter().map(|tab| json!({
            "id": tab.id,
            "url": tab.url,
            "title": tab.title,
            "isPinned": tab.is_pinned,
        })).collect::<Vec<_>>(),
        "activeTabId": state.active_tab_id,
    })
}

/// One feed-cache document: a followed feed's last items and
/// seen item IDs, as the original `feedCache` datastore holds
/// them (`{items, seen}` under `rss:<feedUrl>` /
/// `platform:<…>`), plus the last response's validators for a
/// conditional refresh (`If-None-Match` / `If-Modified-Since`).
/// Items stay verbatim documents; screens parse them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedCacheEntry {
    /// `rss:<feedUrl>` or `platform:<…>`; anything else is not
    /// a feed-cache document (`isFeedCacheId` in `feedCache.js`).
    pub id: String,
    pub items: Vec<Value>,
    pub seen: Vec<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Fetch time of `items`, epoch ms; 0 = unknown (stored
    /// before timestamps existed), never fresh.
    pub fetched_at_ms: i64,
}

thread_local! {
    /// Feed cache from the last decoded document, replaced by
    /// [`set_feed_cache`] as feeds refresh. [`AppData`] holds no
    /// feed cache, so like the tab session it rides along here
    /// between load and save.
    static FEED_CACHE: std::cell::RefCell<Vec<FeedCacheEntry>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The feed cache to restore at startup: what the last
/// [`decode`] read, or what [`set_feed_cache`] last stored.
pub fn feed_cache() -> Vec<FeedCacheEntry> {
    FEED_CACHE.with(|cache| cache.borrow().clone())
}

/// Records the current feed cache for the next save, sanitized
/// like the load path: non-feed ids and duplicate ids (first
/// wins) drop out, seen IDs dedupe and cap, and blank or
/// control-character validators drop rather than being sent.
pub fn set_feed_cache(entries: Vec<FeedCacheEntry>) {
    FEED_CACHE.with(|slot| *slot.borrow_mut() = sanitize_feed_cache(entries));
}

fn sanitize_validator(value: Option<String>) -> Option<String> {
    let value = value?;
    let value = value.trim();
    (!value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}

fn sanitize_feed_cache(entries: Vec<FeedCacheEntry>) -> Vec<FeedCacheEntry> {
    // Hash sets, not linear scans: this runs over the whole
    // cache on every single-feed refresh, so a quadratic dedupe
    // is paid per feed, not once.
    let mut kept: Vec<FeedCacheEntry> = Vec::new();
    let mut kept_ids: std::collections::HashSet<String> = Default::default();
    for mut entry in entries {
        if kept.len() >= MAX_FEED_CACHE {
            break;
        }
        let valid_id = ["rss:", "platform:"]
            .iter()
            .any(|prefix| entry.id.starts_with(prefix) && entry.id.len() > prefix.len())
            && entry.id.len() <= 4096
            && !entry.id.chars().any(char::is_control);
        if !valid_id || !kept_ids.insert(entry.id.clone()) {
            continue;
        }
        let mut seen: Vec<String> = Vec::new();
        let mut seen_ids: std::collections::HashSet<String> = Default::default();
        for id in entry.seen.drain(..) {
            if seen.len() >= MAX_FEED_SEEN {
                break;
            }
            if !id.is_empty() && id.len() <= 512 && seen_ids.insert(id.clone()) {
                seen.push(id);
            }
        }
        entry.items.truncate(MAX_FEED_SEEN);
        entry.seen = seen;
        entry.etag = sanitize_validator(entry.etag);
        entry.last_modified = sanitize_validator(entry.last_modified);
        entry.fetched_at_ms = entry.fetched_at_ms.max(0);
        kept.push(entry);
    }
    kept
}

fn feed_cache_values(trim_items: bool) -> Vec<Value> {
    feed_cache()
        .iter()
        .map(|entry| {
            let mut doc = json!({
                "_id": entry.id,
                // On a quota retry the items go first: they are
                // refetchable, while the seen IDs and validators
                // are what keep the next refresh cheap and its
                // new-item detection honest.
                "items": if trim_items { Vec::new() } else { entry.items.clone() },
                "seen": entry.seen,
            });
            if let Some(etag) = &entry.etag {
                doc["etag"] = json!(etag);
            }
            if let Some(last_modified) = &entry.last_modified {
                doc["lastModified"] = json!(last_modified);
            }
            if entry.fetched_at_ms > 0 {
                doc["fetchedAt"] = json!(entry.fetched_at_ms);
            }
            doc
        })
        .collect()
}

/// What a stored document turned out to be.
#[derive(Debug, PartialEq)]
pub enum LoadOutcome {
    /// Decoded state, ready to render.
    Loaded(Box<AppData>),
    /// Unparseable, or a field has the wrong type. The caller
    /// preserves the raw text under [`CORRUPT_KEY`] and starts
    /// from defaults.
    Corrupt,
    /// Written by a newer schema. The caller must not save over it.
    Future(u64),
}

/// How much refetchable/rebuildable bulk a save drops to fit
/// the storage quota. Settings, profiles/subscriptions, and
/// playlist summaries survive every level: they are the state
/// the user cannot rebuild by watching again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trim {
    Full,
    /// History to the newest [`HISTORY_QUOTA_KEEP`], feed-cache
    /// items dropped (seen IDs and validators kept).
    Quota,
    /// No history, no feed cache, no playlist items. The last
    /// resort before giving up: a settings change must still
    /// persist even when the bulk around it cannot.
    Minimal,
}

/// Serializes the persisted slice of `data` as a current-version
/// document.
pub fn encode(data: &AppData) -> String {
    document(data, Trim::Full)
}

/// Like [`encode`], trimmed for the first quota retry.
pub fn encode_trimmed(data: &AppData) -> String {
    document(data, Trim::Quota)
}

/// Like [`encode`], trimmed to the last-resort document.
pub fn encode_minimal(data: &AppData) -> String {
    document(data, Trim::Minimal)
}

/// History extras by video ID: the loaded `timeWatched` and
/// the unmodeled fields that belong to that viewing.
type HistoryExtras = std::collections::HashMap<String, (i64, serde_json::Map<String, Value>)>;

thread_local! {
    /// Playlist `videos` items from the last decoded document, by
    /// playlist ID. The summaries in [`AppData`] cannot hold them,
    /// so they ride along here between load and save; see the
    /// module docs for when they are written back.
    static PLAYLIST_VIDEOS: std::cell::RefCell<std::collections::HashMap<String, Vec<Value>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Unmodeled fields of each loaded playlist document, by ID,
    /// and of each loaded history document, by video ID with the
    /// `timeWatched` they were loaded with. Written back under
    /// the modeled fields; history extras only while the entry
    /// is still that same viewing, so rewatching (which moves
    /// `timeWatched`) never resurrects a stale `watchProgress`.
    static PLAYLIST_EXTRAS: std::cell::RefCell<
        std::collections::HashMap<String, serde_json::Map<String, Value>>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
    static HISTORY_EXTRAS: std::cell::RefCell<HistoryExtras> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The fields of `doc` outside `modeled`, verbatim, minus any
/// single field over [`MAX_EXTRA_BYTES`] serialized.
fn extras_of(doc: &Value, modeled: &[&str]) -> serde_json::Map<String, Value> {
    doc.as_object()
        .map(|object| {
            object
                .iter()
                .filter(|(key, _)| !modeled.contains(&key.as_str()))
                .filter(|(_, value)| value.to_string().len() <= MAX_EXTRA_BYTES)
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn playlist_values(data: &AppData, keep_videos: bool) -> Vec<Value> {
    PLAYLIST_VIDEOS.with(|stash| {
        let stash = stash.borrow();
        let extras = PLAYLIST_EXTRAS.with(|extras| extras.borrow().clone());
        data.playlists
            .iter()
            .map(|playlist| {
                let mut doc = Value::Object(extras.get(&playlist.id).cloned().unwrap_or_default());
                doc["_id"] = json!(playlist.id);
                doc["playlistName"] = json!(playlist.name);
                doc["protected"] = json!(playlist.protected);
                doc["videoCount"] = json!(playlist.video_count);
                // Modeled dates the summary does hold; omitting
                // them reset every playlist's sort dates on save.
                for (key, ms) in [
                    ("createdAt", playlist.created_ms),
                    ("lastUpdatedAt", playlist.last_updated_ms),
                    ("lastPlayedAt", playlist.last_played_ms),
                ] {
                    if let Some(ms) = ms {
                        doc[key] = json!(ms);
                    }
                }
                // Only attach items that still match the count:
                // `PlaylistSummary::from_value` reads the count
                // from `videos` when present, so an empty or stale
                // array would erase it on the next load.
                if keep_videos {
                    if let Some(videos) = stash.get(&playlist.id) {
                        if videos.len() == playlist.video_count {
                            doc["videos"] = Value::Array(videos.clone());
                        }
                    }
                }
                doc
            })
            .collect()
    })
}

fn history_values(history: &[&crate::screens::library::HistoryEntry]) -> Vec<Value> {
    HISTORY_EXTRAS.with(|stash| {
        let stash = stash.borrow();
        history
            .iter()
            .map(|entry| {
                let mut doc = match stash.get(&entry.video_id) {
                    Some((time_watched, extras)) if *time_watched == entry.time_watched_ms => {
                        Value::Object(extras.clone())
                    }
                    _ => json!({}),
                };
                doc["videoId"] = json!(entry.video_id);
                doc["title"] = json!(entry.title);
                doc["author"] = json!(entry.author);
                doc["authorId"] = json!(entry.author_id);
                doc["timeWatched"] = json!(entry.time_watched_ms);
                doc["isWatched"] = json!(entry.is_watched);
                doc
            })
            .collect()
    })
}

fn document(data: &AppData, trim: Trim) -> String {
    let mut history: Vec<&crate::screens::library::HistoryEntry> = data.history.iter().collect();
    let history_keep = match trim {
        Trim::Full => None,
        Trim::Quota => Some(HISTORY_QUOTA_KEEP),
        Trim::Minimal => Some(0),
    };
    if let Some(keep) = history_keep {
        if history.len() > keep {
            history.sort_by_key(|entry| std::cmp::Reverse(entry.time_watched_ms));
            history.truncate(keep);
        }
    }
    json!({
        "version": SCHEMA_VERSION,
        "activeProfileId": data.active_profile_id,
        "profiles": data.profiles_to_values(),
        "settings": Value::Object(data.settings.clone()),
        "history": history_values(&history),
        "playlists": playlist_values(data, trim != Trim::Minimal),
        "feedCache": if trim == Trim::Minimal {
            Vec::new()
        } else {
            feed_cache_values(trim == Trim::Quota)
        },
        // Written even when empty, so "all tabs closed" is a
        // recorded state, not a legacy document missing the field.
        // Never trimmed on quota retry, like settings.
        "tabSession": tab_session_value(),
    })
    .to_string()
}

/// Decodes a stored document. Missing fields fall back to defaults
/// (a partial document still holds real user data), but a field
/// present with the wrong type is corruption, not a default:
/// silently emptying it would let the next save erase the original.
pub fn decode(raw: &str) -> LoadOutcome {
    // A failed decode must not leave a previous session behind
    // for the defaults' first save to write back.
    TAB_STATE.with(|slot| *slot.borrow_mut() = PersistedTabState::default());
    FEED_CACHE.with(|slot| slot.borrow_mut().clear());
    PLAYLIST_VIDEOS.with(|slot| slot.borrow_mut().clear());
    PLAYLIST_EXTRAS.with(|slot| slot.borrow_mut().clear());
    HISTORY_EXTRAS.with(|slot| slot.borrow_mut().clear());
    let Ok(doc) = serde_json::from_str::<Value>(raw) else {
        return LoadOutcome::Corrupt;
    };
    let Some(doc) = doc.as_object() else {
        return LoadOutcome::Corrupt;
    };
    match doc.get("version") {
        None => {}
        Some(version) => match version.as_u64() {
            Some(version) if version > SCHEMA_VERSION => return LoadOutcome::Future(version),
            Some(_) => {}
            None => return LoadOutcome::Corrupt,
        },
    }
    let array = |key: &str| match doc.get(key) {
        None => Some(Vec::new()),
        Some(Value::Array(items)) => Some(items.clone()),
        Some(_) => None,
    };
    let (Some(profiles), Some(mut history), Some(mut playlists), Some(feed_cache_docs)) = (
        array("profiles"),
        array("history"),
        array("playlists"),
        array("feedCache"),
    ) else {
        return LoadOutcome::Corrupt;
    };
    // Cap history at decode, newest first, so an imported or
    // runaway document cannot make every later encode/save
    // carry (and quota-fail on) an unbounded list. The extras
    // stash below is built from the capped list too.
    if history.len() > MAX_HISTORY {
        history.sort_by_key(|entry| {
            std::cmp::Reverse(
                entry
                    .get("timeWatched")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
            )
        });
        history.truncate(MAX_HISTORY);
    }
    // Cap playlist items in the document itself, before the
    // summaries and the items stash read them: truncating only
    // the stash would leave its length disagreeing with the
    // summary count, and `playlist_values` would then drop
    // every item instead of just the ones past the cap.
    for playlist in &mut playlists {
        if let Some(videos) = playlist.get_mut("videos").and_then(Value::as_array_mut) {
            videos.truncate(MAX_PLAYLIST_VIDEOS);
        }
    }
    let settings = match doc.get("settings") {
        None => Value::Null,
        Some(settings @ Value::Object(_)) => settings.clone(),
        Some(_) => return LoadOutcome::Corrupt,
    };
    let active_profile_id = match doc.get("activeProfileId") {
        None => "",
        Some(Value::String(id)) => id.as_str(),
        Some(_) => return LoadOutcome::Corrupt,
    };
    // Tab session: absent in version 0/1 documents (empty tabs,
    // migrated on the next save). The container fields follow the
    // wrong-type-is-corruption rule; individual tab entries are
    // sanitized instead, like the shell's store, so one malformed
    // or incognito entry drops without losing the rest.
    let tabs = match doc.get("tabSession") {
        None => PersistedTabState::default(),
        Some(Value::Object(session)) => {
            let entries = match session.get("tabs") {
                None => Vec::new(),
                Some(Value::Array(entries)) => entries.clone(),
                Some(_) => return LoadOutcome::Corrupt,
            };
            let active = match session.get("activeTabId") {
                None | Some(Value::Null) => None,
                Some(Value::String(id)) => Some(id.as_str()),
                Some(_) => return LoadOutcome::Corrupt,
            };
            let parsed = entries
                .iter()
                .filter_map(|entry| {
                    Some(PersistedTab {
                        id: entry.get("id")?.as_str()?.to_owned(),
                        url: entry.get("url")?.as_str()?.to_owned(),
                        title: entry
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        is_pinned: entry
                            .get("isPinned")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        is_incognito: entry
                            .get("isIncognito")
                            .or_else(|| entry.get("incognito"))
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    })
                })
                .collect();
            sanitize_persisted_tab_state(parsed, active)
        }
        Some(_) => return LoadOutcome::Corrupt,
    };
    TAB_STATE.with(|slot| *slot.borrow_mut() = tabs);
    // Keep each playlist's items for the next save; summaries
    // alone would drop them. First document per ID wins, matching
    // `playlists_from_values`.
    PLAYLIST_VIDEOS.with(|stash| {
        let mut stash = stash.borrow_mut();
        stash.clear();
        for playlist in &playlists {
            let id = playlist
                .get("_id")
                .or_else(|| playlist.get("id"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if let Some(videos) = playlist.get("videos").and_then(Value::as_array) {
                if !id.is_empty() {
                    stash.entry(id.to_owned()).or_insert_with(|| videos.clone());
                }
            }
        }
    });
    // Feed cache: absent before version 3. Entries sanitize
    // individually, like tabs, so one malformed document drops
    // without losing the rest; validators ride along per feed.
    FEED_CACHE.with(|slot| {
        *slot.borrow_mut() = sanitize_feed_cache(
            feed_cache_docs
                .iter()
                .filter_map(|doc| {
                    Some(FeedCacheEntry {
                        id: doc.get("_id")?.as_str()?.to_owned(),
                        items: doc
                            .get("items")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                        seen: doc
                            .get("seen")
                            .and_then(Value::as_array)
                            .map(|ids| {
                                ids.iter()
                                    .filter_map(|id| id.as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        etag: doc.get("etag").and_then(Value::as_str).map(str::to_owned),
                        last_modified: doc
                            .get("lastModified")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                        fetched_at_ms: doc.get("fetchedAt").and_then(Value::as_i64).unwrap_or(0),
                    })
                })
                .collect(),
        );
    });
    // Unmodeled playlist/history fields for the next save.
    // First document per ID wins, matching the summary parsers.
    PLAYLIST_EXTRAS.with(|stash| {
        let mut stash = stash.borrow_mut();
        for playlist in &playlists {
            let id = playlist
                .get("_id")
                .or_else(|| playlist.get("id"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !id.is_empty() {
                stash.entry(id.to_owned()).or_insert_with(|| {
                    extras_of(
                        playlist,
                        &[
                            "_id",
                            "id",
                            "playlistName",
                            "name",
                            "title",
                            "protected",
                            "videoCount",
                            "videos",
                            "createdAt",
                            "lastUpdatedAt",
                            "lastPlayedAt",
                        ],
                    )
                });
            }
        }
    });
    HISTORY_EXTRAS.with(|stash| {
        let mut stash = stash.borrow_mut();
        for entry in &history {
            let id = entry
                .get("videoId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !id.is_empty() {
                stash.entry(id.to_owned()).or_insert_with(|| {
                    (
                        entry
                            .get("timeWatched")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        extras_of(
                            entry,
                            &[
                                "videoId",
                                "title",
                                "author",
                                "authorId",
                                "timeWatched",
                                "isWatched",
                            ],
                        ),
                    )
                });
            }
        }
    });
    LoadOutcome::Loaded(Box::new(AppData::from_values(
        &profiles,
        active_profile_id,
        settings,
        &history,
        &playlists,
    )))
}

/// Loads persisted state at startup. Returns the state (if any) and
/// whether saving is allowed: `false` only for a newer-schema
/// document, which this build must not overwrite.
#[cfg(target_arch = "wasm32")]
pub fn load() -> (Option<AppData>, bool) {
    let Some(raw) = storage_get(STORAGE_KEY) else {
        return (None, true);
    };
    // Even a corrupt document counts as "seen": replacing it
    // with defaults is this tab's job, not a conflict. A
    // future-schema document disables saving anyway.
    LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(raw.clone()));
    match decode(&raw) {
        LoadOutcome::Loaded(data) => {
            // The main document is good again, so a preserved
            // corrupt copy from an earlier episode is obsolete:
            // clear it instead of letting it eat quota forever.
            storage_remove(CORRUPT_KEY);
            (Some(*data), true)
        }
        LoadOutcome::Corrupt => {
            // Preserve the first corrupt copy only; later ones are
            // most likely this session's own defaults gone wrong.
            if storage_get(CORRUPT_KEY).is_none() {
                let _ = storage_set(CORRUPT_KEY, &raw);
            }
            (None, true)
        }
        LoadOutcome::Future(_) => (None, false),
    }
}

/// Host stub: no `localStorage`, defaults render, saves are no-ops.
#[cfg(not(target_arch = "wasm32"))]
pub fn load() -> (Option<AppData>, bool) {
    (None, true)
}

/// What a save did, so the caller can tell the user instead
/// of losing state silently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// Stored, but history/feed-cache items were trimmed to fit.
    SavedTrimmed,
    /// Stored, but history, feed cache, and playlist items
    /// were dropped to fit; settings/subscriptions survived.
    SavedMinimal,
    /// Another tab wrote since this tab last loaded/saved;
    /// nothing was overwritten. Reloading adopts that state.
    Conflict,
    /// Nothing stored (quota at every level, or no storage).
    Failed,
}

thread_local! {
    /// Raw document this tab last loaded or successfully saved,
    /// for the two-tab compare-and-swap in [`save_encoded`].
    static LAST_SAVED: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    /// Trim level of the last successful save. Sticky, so once
    /// quota forced a trimmed/minimal document, later saves do
    /// not re-attempt (and re-fail) the full write on every
    /// change; see [`start_trim`] for when full is retried.
    static TRIM_LEVEL: std::cell::Cell<Trim> = const { std::cell::Cell::new(Trim::Full) };
}

/// Trim level a save starts at: the sticky level from the last
/// successful save, unless the full document has shrunk to at
/// most the size that last fit, in which case full is worth
/// one attempt again (the user deleted enough bulk).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn start_trim(sticky: Trim, encoded_len: usize, last_saved_len: Option<usize>) -> Trim {
    match last_saved_len {
        Some(saved) if encoded_len <= saved => Trim::Full,
        _ => sticky,
    }
}

/// Whether writing `encoded` is safe: the stored document is
/// still the one this tab last saw, is already `encoded`, or
/// does not exist yet when this tab also saw none. Anything
/// else is another tab's newer state.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn can_write(last_saved: Option<&str>, existing: Option<&str>, encoded: &str) -> bool {
    existing == last_saved || existing == Some(encoded)
}

/// Saves `encoded` (from [`encode`]). Refuses to overwrite a
/// document another tab wrote in the meantime; on a write
/// failure (quota being the usual cause) retries trimmed,
/// then minimal, each only when actually smaller than the
/// full document. The level that last fit is sticky (see
/// [`start_trim`]), so a quota-bound session does not pay a
/// doomed full write plus two re-encodes per change. As a
/// last resort the preserved corrupt copy is dropped to free
/// quota for the current state. Failure never panics and the
/// in-memory state keeps working.
#[cfg(target_arch = "wasm32")]
pub fn save_encoded(encoded: &str, data: &AppData) -> SaveOutcome {
    let existing = storage_get(STORAGE_KEY);
    let last_saved = LAST_SAVED.with(|slot| slot.borrow().clone());
    if !can_write(last_saved.as_deref(), existing.as_deref(), encoded) {
        return SaveOutcome::Conflict;
    }
    let start = start_trim(
        TRIM_LEVEL.with(std::cell::Cell::get),
        encoded.len(),
        last_saved.as_deref().map(str::len),
    );
    let mut minimal: Option<String> = None;
    for level in [Trim::Full, Trim::Quota, Trim::Minimal] {
        if (level as u8) < (start as u8) {
            continue;
        }
        let text = match level {
            Trim::Full => encoded.to_owned(),
            Trim::Quota => encode_trimmed(data),
            Trim::Minimal => encode_minimal(data),
        };
        // A trimmed document no smaller than the full one
        // cannot fit where the full one did not; skip its
        // write. (When starting sticky at that level the full
        // write was skipped instead, and this text is the
        // smallest known candidate, so still attempt it.)
        if level != Trim::Full && level != start && text.len() >= encoded.len() {
            if level == Trim::Minimal {
                minimal = Some(text);
            }
            continue;
        }
        if storage_set(STORAGE_KEY, &text) {
            TRIM_LEVEL.with(|slot| slot.set(level));
            LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(text));
            return match level {
                Trim::Full => SaveOutcome::Saved,
                Trim::Quota => SaveOutcome::SavedTrimmed,
                Trim::Minimal => SaveOutcome::SavedMinimal,
            };
        }
        if level == Trim::Minimal {
            minimal = Some(text);
        }
    }
    // Nothing fit. A preserved corrupt document can hold as
    // much quota as the state itself; current settings matter
    // more than the diagnostic copy, so drop it and retry the
    // minimal document once.
    if let Some(minimal) = minimal {
        storage_remove(CORRUPT_KEY);
        if storage_set(STORAGE_KEY, &minimal) {
            TRIM_LEVEL.with(|slot| slot.set(Trim::Minimal));
            LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(minimal));
            return SaveOutcome::SavedMinimal;
        }
    }
    SaveOutcome::Failed
}

/// Host stub: nothing to save to, and no banner to raise.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_encoded(_encoded: &str, _data: &AppData) -> SaveOutcome {
    SaveOutcome::Saved
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<wasm_bindgen::JsValue> {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::JsValue;
    let window = leptos::web_sys::window().map(JsValue::from)?;
    // The getter itself throws when storage is blocked.
    let storage = Reflect::get(&window, &JsValue::from_str("localStorage")).ok()?;
    (!storage.is_null() && !storage.is_undefined()).then_some(storage)
}

#[cfg(target_arch = "wasm32")]
fn storage_get(key: &str) -> Option<String> {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    let storage = storage()?;
    let get_item = Reflect::get(&storage, &JsValue::from_str("getItem"))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    get_item
        .call1(&storage, &JsValue::from_str(key))
        .ok()?
        .as_string()
}

#[cfg(target_arch = "wasm32")]
fn storage_set(key: &str, value: &str) -> bool {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    let Some(storage) = storage() else {
        return false;
    };
    let Ok(set_item) = Reflect::get(&storage, &JsValue::from_str("setItem"))
        .and_then(|function| function.dyn_into::<Function>().map_err(|_| JsValue::NULL))
    else {
        return false;
    };
    set_item
        .call2(&storage, &JsValue::from_str(key), &JsValue::from_str(value))
        .is_ok()
}

#[cfg(target_arch = "wasm32")]
fn storage_remove(key: &str) {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    let Some(storage) = storage() else {
        return;
    };
    if let Ok(remove_item) = Reflect::get(&storage, &JsValue::from_str("removeItem"))
        .and_then(|function| function.dyn_into::<Function>().map_err(|_| JsValue::NULL))
    {
        let _ = remove_item.call1(&storage, &JsValue::from_str(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AppData {
        let mut data = AppData::from_values(
            &[json!({
                "_id": "allChannels", "name": "All Channels",
                "subscriptions": [{"id": "UC1", "name": "Chan", "thumbnail": "t.png"}],
            })],
            "allChannels",
            json!({"currentLocale": "id-ID", "autoplay": true, "volume": 80,
                   "timestampNotes": [{"videoId": "v1", "seconds": 42, "text": "note"}]}),
            &[json!({
                "videoId": "v1", "title": "Title", "author": "Chan",
                "authorId": "UC1", "timeWatched": 1_700_000_000_000_i64,
                "isWatched": true,
            })],
            &[json!({
                "_id": "p1", "playlistName": "Favorites",
                "protected": true, "videoCount": 3,
            })],
        );
        data.settings.insert(
            "defaultInvidiousInstance".into(),
            json!("https://inv.example"),
        );
        data
    }

    #[test]
    fn round_trip_keeps_settings_subscriptions_and_history() {
        let data = sample();
        let LoadOutcome::Loaded(loaded) = decode(&encode(&data)) else {
            panic!("own document must decode");
        };
        assert_eq!(*loaded, data);
        assert!(loaded.is_subscribed("UC1"));
        // Unmodeled subscription fields survive the round trip.
        assert_eq!(
            loaded.active_profile().subscriptions[0]["thumbnail"],
            json!("t.png")
        );
    }

    #[test]
    fn legacy_document_without_version_loads_and_migrates_on_save() {
        let raw = json!({
            "activeProfileId": "allChannels",
            "profiles": [{"_id": "allChannels", "subscriptions": [{"id": "UC2"}]}],
            "settings": {"autoplay": false},
            "history": [],
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("legacy document must decode");
        };
        assert!(loaded.is_subscribed("UC2"));
        let rewritten: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert_eq!(rewritten["version"], json!(SCHEMA_VERSION));
    }

    #[test]
    fn newer_schema_is_left_alone() {
        let raw = json!({"version": SCHEMA_VERSION + 1, "settings": {}}).to_string();
        assert_eq!(decode(&raw), LoadOutcome::Future(SCHEMA_VERSION + 1));
    }

    #[test]
    fn corrupt_documents_are_not_defaults() {
        for raw in [
            "not json",
            "[1,2]",
            r#"{"version":"1"}"#,
            r#"{"profiles":"oops"}"#,
            r#"{"settings":[1]}"#,
            r#"{"history":{}}"#,
            r#"{"playlists":"oops"}"#,
            r#"{"activeProfileId":7}"#,
            r#"{"tabSession":[]}"#,
            r#"{"tabSession":{"tabs":"oops"}}"#,
            r#"{"tabSession":{"tabs":[],"activeTabId":7}}"#,
            r#"{"feedCache":{}}"#,
        ] {
            assert_eq!(decode(raw), LoadOutcome::Corrupt, "{raw}");
        }
    }

    #[test]
    fn partial_document_keeps_what_it_has() {
        let LoadOutcome::Loaded(loaded) = decode(r#"{"settings":{"volume":42}}"#) else {
            panic!("partial document must decode");
        };
        assert_eq!(loaded.setting("volume"), Some(&json!(42)));
        assert_eq!(loaded.profiles.len(), 1);
        assert!(loaded.history.is_empty());
    }

    #[test]
    fn playlist_items_survive_a_reload_and_resave() {
        let raw = json!({
            "version": SCHEMA_VERSION,
            "playlists": [{
                "_id": "p9", "playlistName": "Later", "protected": false,
                "videos": [
                    {"videoId": "a", "title": "A"},
                    {"videoId": "b", "title": "B"},
                ],
            }],
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("own document must decode");
        };
        assert_eq!(loaded.playlists.len(), 1);
        assert_eq!(loaded.playlists[0].name, "Later");
        assert_eq!(loaded.playlists[0].video_count, 2);
        // The summary cannot hold the items, but saving must not
        // drop them, and a second reload keeps summary and items.
        let saved: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert_eq!(saved["playlists"][0]["videos"][1]["videoId"], json!("b"));
        let LoadOutcome::Loaded(reloaded) = decode(&saved.to_string()) else {
            panic!("saved document must decode");
        };
        assert_eq!(reloaded.playlists, loaded.playlists);
        // A count changed in the session wins over stale items.
        let mut changed = (*loaded).clone();
        changed.playlists[0].video_count = 5;
        let saved: Value = serde_json::from_str(&encode(&changed)).unwrap();
        assert_eq!(saved["playlists"][0]["videoCount"], json!(5));
        assert!(saved["playlists"][0].get("videos").is_none());
    }

    fn tab(id: &str, url: &str) -> PersistedTab {
        PersistedTab {
            id: id.into(),
            url: url.into(),
            title: format!("Tab {id}"),
            is_pinned: false,
            is_incognito: false,
        }
    }

    #[test]
    fn tab_session_round_trips_list_active_and_routes() {
        let mut pinned = tab("a", "#/subscriptions");
        pinned.is_pinned = true;
        set_tab_state(PersistedTabState {
            tabs: vec![pinned, tab("b", "#/watch/v1"), tab("c", "#/channel/UC1")],
            active_tab_id: Some("b".into()),
        });
        let encoded = encode(&sample());
        // A reload restores the same list, order, routes, active.
        let LoadOutcome::Loaded(_) = decode(&encoded) else {
            panic!("own document must decode");
        };
        let restored = tab_state();
        assert_eq!(restored.active_tab_id.as_deref(), Some("b"));
        assert_eq!(
            restored
                .tabs
                .iter()
                .map(|tab| (tab.id.as_str(), tab.url.as_str(), tab.is_pinned))
                .collect::<Vec<_>>(),
            vec![
                ("a", "#/subscriptions", true),
                ("b", "#/watch/v1", false),
                ("c", "#/channel/UC1", false),
            ]
        );
        // Saving again without touching tabs keeps them.
        let saved: Value = serde_json::from_str(&encode(&sample())).unwrap();
        assert_eq!(saved["tabSession"]["activeTabId"], json!("b"));
        assert_eq!(
            saved["tabSession"]["tabs"][2]["url"],
            json!("#/channel/UC1")
        );
    }

    #[test]
    fn incognito_tabs_never_reach_storage() {
        let mut secret = tab("secret", "#/watch/private-video");
        secret.is_incognito = true;
        set_tab_state(PersistedTabState {
            tabs: vec![tab("a", "#/"), secret],
            // The incognito tab was active; the fallback is the
            // first restorable tab, never the dropped one.
            active_tab_id: Some("secret".into()),
        });
        assert_eq!(tab_state().tabs.len(), 1);
        assert_eq!(tab_state().active_tab_id.as_deref(), Some("a"));
        let encoded = encode(&sample());
        assert!(!encoded.contains("secret"), "{encoded}");
        assert!(!encoded.contains("private-video"), "{encoded}");
        // Even a document written by something else with an
        // incognito tab in it restores without that tab, and the
        // next save does not write it back.
        let raw = json!({
            "version": SCHEMA_VERSION,
            "tabSession": {
                "tabs": [
                    {"id": "x", "url": "#/watch/hidden", "isIncognito": true},
                    {"id": "y", "url": "#/history"},
                ],
                "activeTabId": "x",
            },
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("document must decode");
        };
        assert_eq!(tab_state().tabs.len(), 1);
        assert_eq!(tab_state().active_tab_id.as_deref(), Some("y"));
        assert!(!encode(&loaded).contains("hidden"));
    }

    #[test]
    fn version_1_document_migrates_with_empty_tabs() {
        let raw = json!({
            "version": 1,
            "settings": {"volume": 42},
            "history": [],
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("version 1 document must decode");
        };
        assert_eq!(loaded.setting("volume"), Some(&json!(42)));
        assert_eq!(tab_state(), PersistedTabState::default());
        let rewritten: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert_eq!(rewritten["version"], json!(SCHEMA_VERSION));
        assert_eq!(rewritten["tabSession"]["tabs"], json!([]));
        assert_eq!(rewritten["tabSession"]["activeTabId"], Value::Null);
    }

    #[test]
    fn stored_tab_session_is_sanitized_on_load() {
        let raw = json!({
            "version": SCHEMA_VERSION,
            "tabSession": {
                "tabs": [
                    {"id": "a", "url": "#/", "title": "Home"},
                    {"id": "a", "url": "#/watch/dup"},
                    {"id": "", "url": "#/watch/no-id"},
                    {"id": "b", "url": ""},
                    {"id": "c", "url": "#/watch/\u{7}bell"},
                    "junk",
                    {"id": "d", "url": "#/trending"},
                ],
                "activeTabId": "gone",
            },
        })
        .to_string();
        let LoadOutcome::Loaded(_) = decode(&raw) else {
            panic!("document must decode");
        };
        let restored = tab_state();
        assert_eq!(
            restored
                .tabs
                .iter()
                .map(|tab| tab.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "d"]
        );
        assert_eq!(restored.tabs[0].url, "#/");
        // Stale active id falls back to the first tab.
        assert_eq!(restored.active_tab_id.as_deref(), Some("a"));
        // The cap matches the shell's, on save as on load.
        set_tab_state(PersistedTabState {
            tabs: (0..MAX_TABS + 5)
                .map(|index| tab(&format!("t{index}"), "#/"))
                .collect(),
            active_tab_id: None,
        });
        assert_eq!(tab_state().tabs.len(), MAX_TABS);
        assert_eq!(tab_state().active_tab_id.as_deref(), Some("t0"));
    }

    #[test]
    fn trimmed_save_keeps_newest_history_and_all_settings() {
        set_tab_state(PersistedTabState {
            tabs: vec![tab("a", "#/watch/v1")],
            active_tab_id: Some("a".into()),
        });
        let mut data = sample();
        data.history = (0..HISTORY_QUOTA_KEEP + 50)
            .map(|index| crate::screens::library::HistoryEntry {
                video_id: format!("v{index}"),
                title: String::new(),
                author: String::new(),
                author_id: String::new(),
                time_watched_ms: index as i64,
                is_watched: false,
            })
            .collect();
        let LoadOutcome::Loaded(loaded) = decode(&encode_trimmed(&data)) else {
            panic!("trimmed document must decode");
        };
        assert_eq!(loaded.history.len(), HISTORY_QUOTA_KEEP);
        assert_eq!(
            loaded.history[0].video_id,
            format!("v{}", HISTORY_QUOTA_KEEP + 49)
        );
        assert!(loaded.is_subscribed("UC1"));
        assert_eq!(loaded.setting("volume"), Some(&json!(80)));
        // Tabs are not trimmed either.
        assert_eq!(tab_state().active_tab_id.as_deref(), Some("a"));
    }
    #[test]
    fn unmodeled_history_and_playlist_fields_survive_a_resave() {
        let raw = json!({
            "version": SCHEMA_VERSION,
            "history": [{
                "videoId": "v1", "title": "T", "author": "Chan", "authorId": "UC1",
                "timeWatched": 1_700_000_000_000_i64, "isWatched": false,
                "watchProgress": 123, "lengthSeconds": 600,
                "description": "d", "lastViewedPlaylistId": "p1",
            }],
            "playlists": [{
                "_id": "p1", "playlistName": "Favorites", "protected": false,
                "description": "mine", "customThumbnail": "c.png",
                "createdAt": 100, "lastUpdatedAt": 200, "lastPlayedAt": 300,
                "videos": [{"videoId": "v1"}],
            }],
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("own document must decode");
        };
        let saved: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert_eq!(saved["history"][0]["watchProgress"], json!(123));
        assert_eq!(saved["history"][0]["lastViewedPlaylistId"], json!("p1"));
        assert_eq!(saved["playlists"][0]["description"], json!("mine"));
        assert_eq!(saved["playlists"][0]["customThumbnail"], json!("c.png"));
        // Modeled playlist dates are written, not reset.
        assert_eq!(saved["playlists"][0]["createdAt"], json!(100));
        assert_eq!(saved["playlists"][0]["lastPlayedAt"], json!(300));
        // Rewatching moves timeWatched: stale progress must not
        // resurrect onto the new viewing.
        let mut rewatched = (*loaded).clone();
        rewatched.history[0].time_watched_ms += 1;
        let saved: Value = serde_json::from_str(&encode(&rewatched)).unwrap();
        assert!(saved["history"][0].get("watchProgress").is_none());
    }

    #[test]
    fn feed_cache_round_trips_items_seen_and_validators() {
        set_feed_cache(vec![
            FeedCacheEntry {
                id: "rss:https://example.com/feed.xml".into(),
                items: vec![json!({"id": "a", "feedUrl": "https://example.com/feed.xml"})],
                seen: vec!["a".into(), "a".into(), "b".into()],
                etag: Some("  \"abc\" ".into()),
                last_modified: Some("Wed, 23 Dec 2026 00:00:00 GMT".into()),
                fetched_at_ms: 1_700_000_000_000,
            },
            // Not a feed-cache id, a duplicate, and a blank
            // validator: dropped or cleaned, never stored raw.
            FeedCacheEntry {
                id: "other:x".into(),
                ..Default::default()
            },
            FeedCacheEntry {
                id: "rss:https://example.com/feed.xml".into(),
                etag: Some("  ".into()),
                ..Default::default()
            },
            FeedCacheEntry {
                id: "platform:twitch:chan".into(),
                etag: Some("bad\u{7}etag".into()),
                ..Default::default()
            },
        ]);
        let encoded = encode(&sample());
        let LoadOutcome::Loaded(loaded) = decode(&encoded) else {
            panic!("own document must decode");
        };
        let cache = feed_cache();
        assert_eq!(cache.len(), 2);
        assert_eq!(cache[0].seen, vec!["a", "b"]);
        assert_eq!(cache[0].etag.as_deref(), Some("\"abc\""));
        assert_eq!(
            cache[0].last_modified.as_deref(),
            Some("Wed, 23 Dec 2026 00:00:00 GMT")
        );
        assert_eq!(cache[0].items[0]["id"], json!("a"));
        assert_eq!(cache[0].fetched_at_ms, 1_700_000_000_000);
        assert_eq!(cache[1].etag, None);
        // Quota retry drops refetchable items, keeps seen and
        // validators so the next refresh stays conditional.
        let trimmed: Value = serde_json::from_str(&encode_trimmed(&loaded)).unwrap();
        assert_eq!(trimmed["feedCache"][0]["items"], json!([]));
        assert_eq!(trimmed["feedCache"][0]["seen"], json!(["a", "b"]));
        assert_eq!(trimmed["feedCache"][0]["etag"], json!("\"abc\""));
        assert_eq!(
            trimmed["feedCache"][0]["fetchedAt"],
            json!(1_700_000_000_000i64)
        );
    }

    #[test]
    fn version_2_document_migrates_with_empty_feed_cache() {
        let raw = json!({"version": 2, "settings": {"volume": 42}}).to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("version 2 document must decode");
        };
        assert!(feed_cache().is_empty());
        let rewritten: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert_eq!(rewritten["version"], json!(SCHEMA_VERSION));
        assert_eq!(rewritten["feedCache"], json!([]));
        // A corrupt document clears every stash, not just tabs.
        set_feed_cache(vec![FeedCacheEntry {
            id: "rss:https://example.com/f".into(),
            ..Default::default()
        }]);
        assert_eq!(decode("not json"), LoadOutcome::Corrupt);
        assert!(feed_cache().is_empty());
    }

    #[test]
    fn minimal_save_keeps_settings_and_subscriptions_only() {
        set_feed_cache(vec![FeedCacheEntry {
            id: "rss:https://example.com/f".into(),
            items: vec![json!({"id": "a"})],
            seen: vec!["a".into()],
            ..Default::default()
        }]);
        let raw = json!({
            "version": SCHEMA_VERSION,
            "playlists": [{
                "_id": "p1", "playlistName": "Favorites", "protected": false,
                "videos": [{"videoId": "v1"}],
            }],
        })
        .to_string();
        let LoadOutcome::Loaded(_) = decode(&raw) else {
            panic!("own document must decode");
        };
        set_feed_cache(vec![FeedCacheEntry {
            id: "rss:https://example.com/f".into(),
            items: vec![json!({"id": "a"})],
            seen: vec!["a".into()],
            ..Default::default()
        }]);
        let minimal: Value = serde_json::from_str(&encode_minimal(&sample())).unwrap();
        assert_eq!(minimal["history"], json!([]));
        assert_eq!(minimal["feedCache"], json!([]));
        assert_eq!(minimal["settings"]["volume"], json!(80));
        assert_eq!(
            minimal["profiles"][0]["subscriptions"][0]["id"],
            json!("UC1")
        );
        assert_eq!(minimal["playlists"][0]["playlistName"], json!("Favorites"));
        assert!(minimal["playlists"][0].get("videos").is_none());
        assert!(encode_minimal(&sample()).len() < encode_trimmed(&sample()).len());
    }

    #[test]
    fn decode_caps_history_newest_first_and_drops_huge_extras() {
        let history: Vec<Value> = (0..MAX_HISTORY + 50)
            .map(|index| {
                json!({
                    "videoId": format!("v{index}"), "title": "T",
                    "author": "Chan", "authorId": "UC1",
                    "timeWatched": index as i64, "isWatched": false,
                    "description": "x".repeat(MAX_EXTRA_BYTES + 1),
                })
            })
            .collect();
        let raw = json!({"version": SCHEMA_VERSION, "history": history}).to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("own document must decode");
        };
        assert_eq!(loaded.history.len(), MAX_HISTORY);
        assert_eq!(loaded.history[0].video_id, format!("v{}", MAX_HISTORY + 49));
        // The oversized unmodeled field does not ride along.
        let saved: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert!(saved["history"][0].get("description").is_none());
    }

    #[test]
    fn two_tab_write_guard() {
        // Same document this tab last saw: write.
        assert!(can_write(Some("a"), Some("a"), "b"));
        // No document then, none now: write.
        assert!(can_write(None, None, "b"));
        // Already the target document: write (idempotent).
        assert!(can_write(Some("a"), Some("b"), "b"));
        // Another tab wrote "c" since: refuse, do not clobber.
        assert!(!can_write(Some("a"), Some("c"), "b"));
        // Another tab created the document first: refuse.
        assert!(!can_write(None, Some("c"), "b"));
        // Document deleted under us: refuse rather than
        // resurrecting stale state over the deletion.
        assert!(!can_write(Some("a"), None, "b"));
    }

    #[test]
    fn decode_caps_playlist_videos_and_count_follows() {
        let videos: Vec<Value> = (0..MAX_PLAYLIST_VIDEOS + 10)
            .map(|index| json!({"videoId": format!("v{index}")}))
            .collect();
        let raw = json!({
            "version": SCHEMA_VERSION,
            "playlists": [{
                "_id": "p1", "playlistName": "Big", "protected": false,
                "videos": videos,
            }],
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("own document must decode");
        };
        assert_eq!(loaded.playlists[0].video_count, MAX_PLAYLIST_VIDEOS);
        // The capped items are written back, not dropped whole
        // for disagreeing with the summary count.
        let saved: Value = serde_json::from_str(&encode(&loaded)).unwrap();
        assert_eq!(
            saved["playlists"][0]["videos"].as_array().map(Vec::len),
            Some(MAX_PLAYLIST_VIDEOS)
        );
    }

    #[test]
    fn trim_level_is_sticky_until_full_shrinks_to_fit() {
        // Quota forced minimal last time and the full document
        // is still bigger than what fit: start minimal, do not
        // re-attempt the doomed full write every change.
        assert_eq!(start_trim(Trim::Minimal, 900, Some(500)), Trim::Minimal);
        assert_eq!(start_trim(Trim::Quota, 900, Some(500)), Trim::Quota);
        // Bulk deleted: full is now no bigger than the last
        // document that fit, so try full again.
        assert_eq!(start_trim(Trim::Minimal, 500, Some(500)), Trim::Full);
        assert_eq!(start_trim(Trim::Minimal, 400, Some(500)), Trim::Full);
        // Nothing saved yet: keep the sticky level (Full at
        // startup).
        assert_eq!(start_trim(Trim::Full, 900, None), Trim::Full);
    }
}
