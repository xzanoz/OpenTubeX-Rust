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
//! `tab_session_save` shape (one `url` route per tab, plus the
//! `closedTabs` reopen stack) and runs through the one core
//! sanitizer both sides call
//! (`opentubex_core::tab_session_store`): at most
//! [`MAX_TABS`] tabs and the newest [`MAX_CLOSED_TABS`] closed
//! tabs, duplicate open ids keep the first (closed ids the
//! newest), a stale `activeTabId` falls back to the first tab,
//! and incognito tabs, open or closed, are dropped before
//! anything reaches storage, so they never touch disk. The web
//! state holds playlist summaries only, so a playlist's `videos`
//! items are kept verbatim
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
//! text, re-checked before every write attempt and verified
//! after it, since `localStorage` has no atomic CAS), so a stale
//! tab cannot erase a newer tab's state. The debounced save
//! runs that check-write-verify inside a Web Lock
//! (`navigator.locks`, exclusive, named for [`STORAGE_KEY`])
//! when the browser offers one, so two tabs' normal saves
//! cannot interleave at all; the page-hide flush deliberately
//! bypasses the lock, because a lock grant is asynchronous and
//! the page may be gone before the callback runs, while the
//! synchronous write in the handler is what survives closing.
//! That flush, and browsers without Web Locks (insecure
//! context, older engines), keep the re-check + verify guard.
//! Loading deliberately stays outside the lock: a lock grant
//! is an asynchronous callback, while [`load`] is synchronous
//! startup state the first render already needs, so holding
//! the lock would mean rendering defaults and swapping state
//! in later (with edits made in between to reconcile). Instead
//! [`load`] re-reads the document after decoding it and, when
//! another tab wrote during the decode, adopts that newer
//! document (bounded retries) rather than starting stale and
//! meeting it as a save Conflict; a document deleted during
//! the decode is adopted as a first run. Side effects (clearing
//! or preserving the corrupt copy) run only for a document
//! still current at the re-read, and the save CAS remains the
//! guard for anything that changes after load returns.
//! Saves are queued
//! through [`queue_save`], which coalesces a burst of changes
//! into one encode and write and flushes on page-hide, instead
//! of encoding the whole document on every change. Decode caps
//! every slice that survives the minimal trim (profiles,
//! subscriptions, playlists, settings), so a runaway document
//! cannot quota-block every later save. Storage
//! access itself can throw (blocked cookies, private mode), so every
//! call goes through `Reflect` and treats errors as "no storage",
//! like the rest of the shell, because the `web-sys` `Storage`
//! feature is not enabled. On the host both entry points are no-ops.

use opentubex_core::tab_session_store::{
    sanitize_closed_tabs, sanitize_persisted_tab_state, sanitize_tab_session, RawPersistedTab,
};
use serde_json::{json, Value};

use crate::data::AppData;

/// Closed tabs kept for reopen, the core sanitizer's cap. The
/// newest entries win: reopen pops from the end.
pub use opentubex_core::tab_session_store::MAX_CLOSED_TABS;
/// Tabs kept in the persisted session, the core sanitizer's cap.
pub use opentubex_core::tab_session_store::MAX_SESSION_TABS as MAX_TABS;
/// One tab in the persisted session, as the core sanitizer
/// returns it; `is_incognito` tabs exist only as sanitizer input
/// and are dropped before anything reaches storage.
pub use opentubex_core::tab_session_store::{PersistedTab, PersistedTabState};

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
/// Profiles kept on decode. Settings and profiles survive
/// every trim level, so an unbounded profile list (a corrupt
/// or runaway document can hold tens of thousands of tiny
/// ones) would make even the minimal save quota-fail forever
/// and no settings change would ever persist again. Far
/// above any real profile count.
pub const MAX_PROFILES: usize = 256;
/// Subscriptions kept per profile on decode, for the same
/// reason as [`MAX_PROFILES`]; far above any real channel
/// count a person follows.
pub const MAX_SUBSCRIPTIONS_PER_PROFILE: usize = 20_000;
/// Playlists kept on decode; summaries survive the minimal
/// trim, so the count needs the same runaway bound.
pub const MAX_PLAYLISTS: usize = 10_000;
/// Settings keys kept on decode. The settings import already
/// caps at 4 MiB and knows ~558 keys; this only bounds a
/// runaway document.
pub const MAX_SETTINGS_KEYS: usize = 4_096;
/// Serialized size cap for one setting value on decode,
/// matching the settings import cap: a larger value cannot
/// have arrived through import and alone can exceed the
/// whole storage quota, blocking every save at every trim
/// level.
pub const MAX_SETTING_BYTES: usize = 4 * 1024 * 1024;
/// Serialized size cap for one profile or subscription field
/// kept verbatim on decode (icon, bookmarks, thumbnail, …).
/// Generous, like [`MAX_SETTING_BYTES`]: only a blob that
/// quota-blocks every save is dropped.
pub const MAX_PROFILE_FIELD_BYTES: usize = 1024 * 1024;
/// Decode attempts [`load`] makes while another tab keeps
/// writing under it. Bounded so a contended startup still
/// renders; the last attempt's state is accepted and the
/// save CAS reports any further change as a Conflict.
pub const MAX_LOAD_ATTEMPTS: usize = 3;
/// How long [`queue_save`] coalesces a burst of changes
/// before encoding and writing once. Long enough to fold a
/// tab switch plus its route/title updates, short enough
/// that the data-loss window stays under a second; a
/// page-hide flushes immediately regardless.
pub const SAVE_DEBOUNCE_MS: u32 = 500;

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
/// held in the persistence slice at all; the rest goes through
/// the core sanitizer (see the module docs). The closed stack is
/// re-filtered against the new open list, so a tab reopened
/// since the stack was recorded leaves it here too.
pub fn set_tab_state(state: PersistedTabState) {
    let sanitized = sanitize_persisted_tab_state(
        state.tabs.iter().map(PersistedTab::raw),
        state.active_tab_id.as_deref(),
    );
    CLOSED_TABS.with(|slot| {
        let closed = slot.borrow().clone();
        *slot.borrow_mut() =
            sanitize_closed_tabs(closed.iter().rev().map(PersistedTab::raw), &sanitized.tabs);
    });
    TAB_STATE.with(|slot| *slot.borrow_mut() = sanitized);
}

thread_local! {
    /// Closed-tab stack from the last decoded document, replaced
    /// by [`set_closed_tab_state`] as tabs close and reopen. Kept
    /// beside [`TAB_STATE`] rather than inside it so the open-tab
    /// state the renderer already builds keeps its shape.
    static CLOSED_TABS: std::cell::RefCell<Vec<PersistedTab>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The closed-tab stack to restore at startup, oldest first, so
/// reopening pops the last entry. Never contains incognito tabs
/// or a tab that is also open.
pub fn closed_tab_state() -> Vec<PersistedTab> {
    CLOSED_TABS.with(|state| state.borrow().clone())
}

/// Records the current closed-tab stack for the next save.
/// Incognito entries drop here, like open tabs in
/// [`set_tab_state`], so a closed incognito tab can never be
/// reopened after a reload; the core sanitizer filters ids that
/// are open again before capping at the newest
/// [`MAX_CLOSED_TABS`], so they never eat a stack slot, and a
/// repeated id keeps its newest entry.
pub fn set_closed_tab_state(tabs: Vec<PersistedTab>) {
    let open = tab_state();
    CLOSED_TABS.with(|slot| {
        *slot.borrow_mut() =
            sanitize_closed_tabs(tabs.iter().rev().map(PersistedTab::raw), &open.tabs);
    });
}

/// Hash route for the `landingPage` setting, consumed at startup
/// when `startupBehavior` is `loadLandingPage` (and for the
/// default-route landing). An allowlist, not a pass-through: the
/// setting can arrive through import or sync, and anything
/// outside the pages the settings UI offers (a watch route, an
/// external hash, junk) falls back to Home instead of becoming
/// the startup destination.
pub fn landing_page_hash(setting: Option<&str>) -> &'static str {
    match setting {
        Some("subscriptions") => "#/subscriptions",
        Some("userplaylists") => "#/userplaylists",
        Some("history") => "#/history",
        Some("subscribedchannels") => "#/subscribedchannels",
        Some("trending") => "#/trending",
        Some("popular") => "#/popular",
        Some("stats") => "#/stats",
        Some("notes") => "#/notes",
        _ => "#/home",
    }
}

/// Tab entries from a stored session list, borrowed for the
/// core sanitizer; entries without a string id and url are not
/// tabs and drop here, the rest are sanitized by the caller.
fn parse_tabs(entries: &[Value]) -> Vec<RawPersistedTab<'_>> {
    entries
        .iter()
        .filter_map(|entry| {
            Some(RawPersistedTab {
                id: entry.get("id")?.as_str()?,
                url: entry.get("url")?.as_str()?,
                title: entry
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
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
        .collect()
}

fn tab_value(tab: &PersistedTab) -> Value {
    json!({
        "id": tab.id,
        "url": tab.url,
        "title": tab.title,
        "isPinned": tab.is_pinned,
    })
}

fn tab_session_value() -> Value {
    let state = tab_state();
    // A closed entry whose id is open again (reopened, or a
    // crafted document) must not be written back: reopening it
    // later would duplicate the open tab under the same id.
    // Filtering here, at encode time, covers whichever order the
    // renderer recorded the open and closed lists in.
    let closed: Vec<Value> = closed_tab_state()
        .iter()
        .filter(|tab| !state.tabs.iter().any(|open| open.id == tab.id))
        .map(tab_value)
        .collect();
    json!({
        "tabs": state.tabs.iter().map(tab_value).collect::<Vec<_>>(),
        "activeTabId": state.active_tab_id,
        "closedTabs": closed,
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

/// Drops fields over `limit` serialized bytes from one
/// document, in place. `keep` names a field exempt from the
/// cap (a profile's `subscriptions`, capped by count instead).
fn drop_oversized_fields(doc: &mut Value, limit: usize, keep: Option<&str>) {
    if let Some(object) = doc.as_object_mut() {
        object.retain(|key, value| Some(key.as_str()) == keep || value.to_string().len() <= limit);
    }
}

/// Bounds the profile list on decode: duplicate IDs keep the
/// first (matching the playlist/history stashes; a duplicate
/// profile's subscriptions were unreachable anyway, since
/// every lookup finds the first), the count caps at
/// [`MAX_PROFILES`], subscriptions dedupe by channel ID and
/// cap per profile, and blob fields drop. Without this a
/// runaway document loads whole and every later save,
/// minimal included, re-encodes and quota-fails on it.
fn cap_profiles(profiles: Vec<Value>) -> Vec<Value> {
    let mut kept: Vec<Value> = Vec::new();
    let mut kept_ids: std::collections::HashSet<String> = Default::default();
    for mut profile in profiles {
        if kept.len() >= MAX_PROFILES {
            break;
        }
        let id = profile
            .get("_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if !id.is_empty() && !kept_ids.insert(id) {
            continue;
        }
        drop_oversized_fields(&mut profile, MAX_PROFILE_FIELD_BYTES, Some("subscriptions"));
        if let Some(subscriptions) = profile
            .get_mut("subscriptions")
            .and_then(Value::as_array_mut)
        {
            let mut seen: std::collections::HashSet<String> = Default::default();
            subscriptions.retain(|channel| {
                let id = channel
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                id.is_empty() || seen.insert(id.to_owned())
            });
            subscriptions.truncate(MAX_SUBSCRIPTIONS_PER_PROFILE);
            for channel in subscriptions.iter_mut() {
                drop_oversized_fields(channel, MAX_PROFILE_FIELD_BYTES, None);
            }
        }
        kept.push(profile);
    }
    kept
}

/// Bounds the settings map on decode: first
/// [`MAX_SETTINGS_KEYS`] keys whose value fits
/// [`MAX_SETTING_BYTES`]. Settings survive every trim level,
/// so this is the only bound that keeps a runaway settings
/// map from quota-blocking every save forever.
fn cap_settings(settings: Value) -> Value {
    match settings {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, value)| value.to_string().len() <= MAX_SETTING_BYTES)
                .take(MAX_SETTINGS_KEYS)
                .collect(),
        ),
        other => other,
    }
}

/// Decodes a stored document. Missing fields fall back to defaults
/// (a partial document still holds real user data), but a field
/// present with the wrong type is corruption, not a default:
/// silently emptying it would let the next save erase the original.
/// Drops every ride-along stash a decode filled, so defaults
/// never write a previous document's slices back.
fn clear_stashes() {
    TAB_STATE.with(|slot| *slot.borrow_mut() = PersistedTabState::default());
    CLOSED_TABS.with(|slot| slot.borrow_mut().clear());
    FEED_CACHE.with(|slot| slot.borrow_mut().clear());
    PLAYLIST_VIDEOS.with(|slot| slot.borrow_mut().clear());
    PLAYLIST_EXTRAS.with(|slot| slot.borrow_mut().clear());
    HISTORY_EXTRAS.with(|slot| slot.borrow_mut().clear());
}

pub fn decode(raw: &str) -> LoadOutcome {
    // A failed decode must not leave a previous session behind
    // for the defaults' first save to write back.
    clear_stashes();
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
    let profiles = cap_profiles(profiles);
    playlists.truncate(MAX_PLAYLISTS);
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
        Some(settings @ Value::Object(_)) => cap_settings(settings.clone()),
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
    let (tabs, closed) = match doc.get("tabSession") {
        None => (PersistedTabState::default(), Vec::new()),
        Some(Value::Object(session)) => {
            let entries = match session.get("tabs") {
                None => Vec::new(),
                Some(Value::Array(entries)) => entries.clone(),
                Some(_) => return LoadOutcome::Corrupt,
            };
            let closed_entries = match session.get("closedTabs") {
                None => Vec::new(),
                Some(Value::Array(entries)) => entries.clone(),
                Some(_) => return LoadOutcome::Corrupt,
            };
            let active = match session.get("activeTabId") {
                None | Some(Value::Null) => None,
                Some(Value::String(id)) => Some(id.as_str()),
                Some(_) => return LoadOutcome::Corrupt,
            };
            // The core sanitizer filters closed entries naming
            // an open tab (stale, or crafted: restoring one
            // would let reopen duplicate the open tab) before
            // capping the stack, so they eat no slot.
            sanitize_tab_session(
                parse_tabs(&entries),
                active,
                parse_tabs(&closed_entries).into_iter().rev(),
            )
        }
        Some(_) => return LoadOutcome::Corrupt,
    };
    TAB_STATE.with(|slot| *slot.borrow_mut() = tabs);
    CLOSED_TABS.with(|slot| *slot.borrow_mut() = closed);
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

/// Something [`load`] could not do that the caller should
/// tell the user about, instead of losing state silently.
/// Reported through [`take_load_notice`] (and the console)
/// because [`load`]'s return shape is the synchronous
/// startup contract; reading the notice after `load` is
/// the only wiring a caller needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadNotice {
    /// The stored document was corrupt and preserving a copy
    /// under [`CORRUPT_KEY`] failed (quota, or blocked
    /// storage), so the first save of the defaults will
    /// overwrite the only copy. Saving still proceeds:
    /// refusing to save would strand every later change to
    /// protect a document that cannot be read anyway.
    CorruptPreserveFailed,
}

thread_local! {
    static LOAD_NOTICE: std::cell::Cell<Option<LoadNotice>> =
        const { std::cell::Cell::new(None) };
}

/// Takes the notice the last [`load`] raised, if any. Each
/// notice is reported once; a later load replaces an unread
/// one rather than queueing stale warnings.
pub fn take_load_notice() -> Option<LoadNotice> {
    LOAD_NOTICE.with(std::cell::Cell::take)
}

/// Records a load notice and logs it, so the failure is not
/// silent even before a caller wires [`take_load_notice`]
/// into its banner. Fixed text only, never document content.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn report_load_notice(notice: LoadNotice) {
    LOAD_NOTICE.with(|slot| slot.set(Some(notice)));
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::web_sys::js_sys::{Function, Reflect};
        use wasm_bindgen::{JsCast, JsValue};
        if let Some(console) = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| Reflect::get(&window, &JsValue::from_str("console")).ok())
        {
            if let Ok(warn) = Reflect::get(&console, &JsValue::from_str("warn"))
                .and_then(|warn| warn.dyn_into::<Function>().map_err(|_| JsValue::NULL))
            {
                let _ = warn.call1(
                    &console,
                    &JsValue::from_str(
                        "opentubex: corrupt saved state could not be preserved \
                         (storage quota or blocked storage); defaults will replace it",
                    ),
                );
            }
        }
    }
}

/// What the re-read after a decode says about the document
/// just decoded. Another tab runs in parallel, so it can
/// write or delete while this tab decodes a large document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadCheck {
    /// Still the stored document: act on it, side effects too.
    Current,
    /// Another tab wrote a newer document during the decode.
    Changed,
    /// The document was deleted during the decode.
    Deleted,
    /// The re-read was blocked; the decoded document is all
    /// this tab has, and the save path reports the blockage.
    Unverifiable,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn load_check(raw: &str, current: Result<Option<&str>, ()>) -> LoadCheck {
    match current {
        Ok(Some(current)) if current == raw => LoadCheck::Current,
        Ok(Some(_)) => LoadCheck::Changed,
        Ok(None) => LoadCheck::Deleted,
        Err(()) => LoadCheck::Unverifiable,
    }
}

/// Whether a corrupt copy ends up preserved: an earlier copy
/// already kept (first copy wins), or this tab's write is
/// readable back (whoever's copy landed, one exists). A
/// failed write (quota) or a blocked read-back preserves
/// nothing this tab can vouch for.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn preserve_verdict(already_kept: bool, set_ok: bool, readback: Result<Option<&str>, ()>) -> bool {
    already_kept || (set_ok && matches!(readback, Ok(Some(_))))
}

/// Preserves the first corrupt copy only; later ones are
/// most likely this session's own defaults gone wrong.
/// Returns whether a copy is preserved. A blocked read of
/// the copy slot never overwrites a copy this tab cannot
/// see, and a quota-failed write is verified by read-back
/// instead of trusted.
#[cfg(target_arch = "wasm32")]
fn preserve_corrupt(raw: &str) -> bool {
    match storage_read(CORRUPT_KEY) {
        Ok(Some(_)) => preserve_verdict(true, false, Err(())),
        Ok(None) => {
            let set_ok = storage_set(CORRUPT_KEY, raw);
            let readback = storage_read(CORRUPT_KEY);
            preserve_verdict(
                false,
                set_ok,
                readback
                    .as_ref()
                    .map(|value| value.as_deref())
                    .map_err(|()| ()),
            )
        }
        Err(()) => false,
    }
}

/// Loads persisted state at startup. Returns the state (if any) and
/// whether saving is allowed: `false` only for a newer-schema
/// document, which this build must not overwrite. Synchronous
/// by contract (see the module docs for why the Web Lock the
/// debounced save uses cannot wrap this); the decode is
/// verified by a re-read instead, adopting a document another
/// tab wrote or deleted mid-decode, up to [`MAX_LOAD_ATTEMPTS`].
#[cfg(target_arch = "wasm32")]
pub fn load() -> (Option<AppData>, bool) {
    // Blocked storage reads as no document; the first save
    // then reports Failed instead of pretending a conflict.
    let Ok(Some(mut raw)) = storage_read(STORAGE_KEY) else {
        return (None, true);
    };
    for attempt in 0..MAX_LOAD_ATTEMPTS {
        let outcome = decode(&raw);
        let current = storage_read(STORAGE_KEY);
        let check = load_check(
            &raw,
            current
                .as_ref()
                .map(|value| value.as_deref())
                .map_err(|()| ()),
        );
        match check {
            LoadCheck::Changed if attempt + 1 < MAX_LOAD_ATTEMPTS => {
                // Adopt the newer document instead of starting
                // stale: its decode replaces every stash, and
                // the CAS baseline below is set from it.
                if let Ok(Some(newer)) = current {
                    raw = newer;
                    continue;
                }
                unreachable!("Changed means a newer document was read");
            }
            LoadCheck::Deleted => {
                // Deleted under the decode (another tab reset
                // the state): adopt the deletion as a first
                // run, stashes and CAS baseline included, so
                // the first save writes instead of conflicting
                // with a document that no longer exists.
                clear_stashes();
                LAST_SAVED.with(|slot| *slot.borrow_mut() = None);
                return (None, true);
            }
            _ => {}
        }
        // Even a corrupt document counts as "seen": replacing it
        // with defaults is this tab's job, not a conflict. A
        // future-schema document disables saving anyway.
        LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(raw.clone()));
        // Side effects only for a document still current (or
        // unverifiable, where they fail harmlessly): clearing
        // or preserving the corrupt copy for a document another
        // tab already replaced could delete the copy that tab
        // just preserved, or preserve a superseded text.
        let act = check != LoadCheck::Changed;
        return match outcome {
            LoadOutcome::Loaded(data) => {
                if act {
                    // The main document is good again, so a preserved
                    // corrupt copy from an earlier episode is obsolete:
                    // clear it instead of letting it eat quota forever.
                    storage_remove(CORRUPT_KEY);
                }
                (Some(*data), true)
            }
            LoadOutcome::Corrupt => {
                if act && !preserve_corrupt(&raw) {
                    report_load_notice(LoadNotice::CorruptPreserveFailed);
                }
                (None, true)
            }
            LoadOutcome::Future(_) => (None, false),
        };
    }
    unreachable!("the last attempt always returns");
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

/// Verdict on the read-back after a write that reported
/// success. Only the exact text counts as stored: another
/// document (or none, deleted under us) is a Conflict, and a
/// blocked read-back is Failed, never a silent Saved — the
/// write may have landed, but unverified is not saved.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn verify_write(stored: Result<Option<&str>, ()>, text: &str) -> Result<bool, SaveOutcome> {
    match stored {
        Ok(Some(stored)) if stored == text => Ok(true),
        Ok(_) => Err(SaveOutcome::Conflict),
        Err(()) => Err(SaveOutcome::Failed),
    }
}

/// One write attempt with the two-tab guard re-checked
/// immediately before the write and verified after it.
/// `localStorage` has no atomic compare-and-swap, so the
/// guard cannot be perfect on the paths that bypass the Web
/// Lock (page-hide, no `navigator.locks`): another tab can
/// still write between the re-check and the write.
/// Re-checking before every attempt (instead of once before
/// the quota retries, whose re-encodes widen the window to
/// milliseconds) and verifying after shrink the window to
/// the gap between two adjacent calls and, when a write does
/// land over ours, report Conflict instead of a silent
/// Saved. A blocked read is Failed, not Conflict: private
/// mode must not tell the user another tab changed their
/// state. `Ok(true)` stored (or already stored verbatim),
/// `Ok(false)` the write itself failed (quota), `Err` the
/// outcome to report without trying further trim levels.
#[cfg(target_arch = "wasm32")]
fn try_write(text: &str, last_saved: Option<&str>) -> Result<bool, SaveOutcome> {
    let existing = storage_read(STORAGE_KEY).map_err(|()| SaveOutcome::Failed)?;
    if !can_write(last_saved, existing.as_deref(), text) {
        return Err(SaveOutcome::Conflict);
    }
    if existing.as_deref() == Some(text) {
        return Ok(true);
    }
    if !storage_set(STORAGE_KEY, text) {
        return Ok(false);
    }
    let stored = storage_read(STORAGE_KEY);
    let verdict = verify_write(
        stored
            .as_ref()
            .map(|value| value.as_deref())
            .map_err(|()| ()),
        text,
    );
    if verdict == Err(SaveOutcome::Failed) {
        // The write itself succeeded; only the read-back was
        // blocked. Adopt the written text as the CAS baseline
        // so the next save does not meet our own document as
        // a stranger and report a spurious Conflict, while
        // this save still reports Failed (unverified).
        LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(text.to_owned()));
    }
    verdict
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
    let existing = match storage_read(STORAGE_KEY) {
        Ok(existing) => existing,
        Err(()) => return SaveOutcome::Failed,
    };
    let last_saved = LAST_SAVED.with(|slot| slot.borrow().clone());
    if !can_write(last_saved.as_deref(), existing.as_deref(), encoded) {
        return SaveOutcome::Conflict;
    }
    // Already stored verbatim (an unchanged state re-saved,
    // or another tab wrote exactly this document): no write,
    // and the full document fitting again ends sticky trim.
    if existing.as_deref() == Some(encoded) {
        TRIM_LEVEL.with(|slot| slot.set(Trim::Full));
        LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(encoded.to_owned()));
        return SaveOutcome::Saved;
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
        match try_write(&text, last_saved.as_deref()) {
            Ok(true) => {
                TRIM_LEVEL.with(|slot| slot.set(level));
                LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(text));
                return match level {
                    Trim::Full => SaveOutcome::Saved,
                    Trim::Quota => SaveOutcome::SavedTrimmed,
                    Trim::Minimal => SaveOutcome::SavedMinimal,
                };
            }
            Ok(false) => {
                if level == Trim::Minimal {
                    minimal = Some(text);
                }
            }
            Err(outcome) => return outcome,
        }
    }
    // Nothing fit. A preserved corrupt document can hold as
    // much quota as the state itself; current settings matter
    // more than the diagnostic copy, so drop it and retry the
    // minimal document once. The guard is checked before the
    // drop too, so a conflict does not cost the copy.
    if let Some(minimal) = minimal {
        match storage_read(STORAGE_KEY) {
            // Another tab wrote during the retries: that is a
            // Conflict to report, not a quota Failed, and the
            // corrupt copy stays (the guard is checked before
            // the drop, so a conflict does not cost it).
            Ok(existing) if !can_write(last_saved.as_deref(), existing.as_deref(), &minimal) => {
                return SaveOutcome::Conflict;
            }
            Ok(_) => {
                storage_remove(CORRUPT_KEY);
                match try_write(&minimal, last_saved.as_deref()) {
                    Ok(true) => {
                        TRIM_LEVEL.with(|slot| slot.set(Trim::Minimal));
                        LAST_SAVED.with(|slot| *slot.borrow_mut() = Some(minimal));
                        return SaveOutcome::SavedMinimal;
                    }
                    Ok(false) => {}
                    Err(outcome) => return outcome,
                }
            }
            Err(()) => {}
        }
    }
    SaveOutcome::Failed
}

/// Host stub: nothing to save to, and no banner to raise.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_encoded(_encoded: &str, _data: &AppData) -> SaveOutcome {
    SaveOutcome::Saved
}

/// One queued save: how to read the latest state, and
/// where to report the outcome.
type PendingSave = (Box<dyn FnOnce() -> AppData>, Box<dyn FnOnce(SaveOutcome)>);

thread_local! {
    /// The coalesced save waiting out [`SAVE_DEBOUNCE_MS`]:
    /// how to read the latest state and where to report the
    /// outcome. A newer [`queue_save`] replaces both, so a
    /// burst of changes encodes and writes once, from the
    /// newest state, instead of encoding the whole document
    /// (profiles, history, feed cache, playlist items) and
    /// synchronously writing `localStorage` on every change.
    static PENDING_SAVE: std::cell::RefCell<Option<PendingSave>> =
        const { std::cell::RefCell::new(None) };
    /// Whether the debounce timer is already running for the
    /// current burst; the save lands at most
    /// [`SAVE_DEBOUNCE_MS`] after the burst's first change,
    /// so continuous changes still persist twice a second
    /// rather than being postponed indefinitely.
    static SAVE_TIMER_SCHEDULED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether the page-hide flush hooks are installed.
    static FLUSH_HOOKS_INSTALLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Bumped by every [`queue_save`] and every flush that
    /// takes a pending save. A Web Lock callback captures the
    /// generation it was requested for; if it changed while
    /// the lock was queued, a newer save is already queued or
    /// already flushed synchronously (page-hide), so the
    /// stale callback must not save or report over it.
    static SAVE_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Queues a save of the state `read` returns when the
/// debounce fires, reporting the outcome to `on_outcome`.
/// Reading lazily means queueing itself is O(1): no clone,
/// no encode, no write per change. The tab session and feed
/// cache ride along from their thread-locals at flush time,
/// so they are the newest too. On the host there is no
/// timer; the pending save waits for [`flush_pending_save`].
pub fn queue_save(
    read: impl FnOnce() -> AppData + 'static,
    on_outcome: impl FnOnce(SaveOutcome) + 'static,
) {
    SAVE_GENERATION.with(|slot| slot.set(slot.get().wrapping_add(1)));
    PENDING_SAVE.with(|slot| *slot.borrow_mut() = Some((Box::new(read), Box::new(on_outcome))));
    #[cfg(target_arch = "wasm32")]
    {
        install_flush_hooks();
        schedule_save_timer();
    }
}

/// Saves the queued state now, if any, synchronously.
/// Called by the page-hide hooks, so closing or
/// backgrounding the tab inside the debounce window (or
/// while a Web Lock grant is still queued) does not lose
/// the burst, and from inside the lock by
/// `flush_pending_save_locked`. Safe to call with nothing
/// queued.
pub fn flush_pending_save() {
    SAVE_TIMER_SCHEDULED.with(|slot| slot.set(false));
    let pending = PENDING_SAVE.with(|slot| slot.borrow_mut().take());
    if let Some((read, on_outcome)) = pending {
        SAVE_GENERATION.with(|slot| slot.set(slot.get().wrapping_add(1)));
        let data = read();
        let outcome = save_encoded(&encode(&data), &data);
        on_outcome(outcome);
    }
}

/// The debounce timer's flush: the same synchronous save,
/// but inside an exclusive Web Lock named for
/// [`STORAGE_KEY`], so the CAS check, write, and verify
/// cannot interleave with another tab's debounced save.
/// The pending save stays queued until the lock is granted,
/// so a page-hide in the meantime still flushes it
/// synchronously (and bumps the generation, making this
/// callback a no-op). Without `navigator.locks` (insecure
/// context, older engine), or if requesting the lock
/// throws or rejects, falls back to the synchronous flush
/// with its re-check + verify guard instead of stranding
/// the save.
#[cfg(target_arch = "wasm32")]
fn flush_pending_save_locked() {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    SAVE_TIMER_SCHEDULED.with(|slot| slot.set(false));
    if PENDING_SAVE.with(|slot| slot.borrow().is_none()) {
        return;
    }
    let generation = SAVE_GENERATION.with(std::cell::Cell::get);
    let requested = (|| {
        let window = leptos::web_sys::window().map(JsValue::from)?;
        let navigator = Reflect::get(&window, &JsValue::from_str("navigator")).ok()?;
        let locks = Reflect::get(&navigator, &JsValue::from_str("locks")).ok()?;
        if locks.is_null() || locks.is_undefined() {
            return None;
        }
        let request = Reflect::get(&locks, &JsValue::from_str("request"))
            .ok()?
            .dyn_into::<Function>()
            .ok()?;
        let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
            if SAVE_GENERATION.with(std::cell::Cell::get) == generation {
                flush_pending_save();
            }
            JsValue::UNDEFINED
        });
        request
            .call2(&locks, &JsValue::from_str(STORAGE_KEY), &callback)
            .ok()
    })();
    let Some(promise) = requested else {
        flush_pending_save();
        return;
    };
    // A rejection before the grant (or a throwing callback)
    // must not strand the queued save: flush it the
    // synchronous way, unless a newer save superseded it or
    // the callback already took it.
    if let Ok(catch) = Reflect::get(&promise, &JsValue::from_str("catch"))
        .and_then(|function| function.dyn_into::<Function>().map_err(|_| JsValue::NULL))
    {
        let fallback = wasm_bindgen::closure::Closure::once_into_js(move || {
            if SAVE_GENERATION.with(std::cell::Cell::get) == generation {
                flush_pending_save();
            }
            JsValue::UNDEFINED
        });
        let _ = catch.call1(&promise, &fallback);
    }
}

/// Starts the debounce timer unless one is already running
/// for this burst. If scheduling is impossible (no window),
/// flushes immediately rather than stranding the save.
#[cfg(target_arch = "wasm32")]
fn schedule_save_timer() {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    if SAVE_TIMER_SCHEDULED.with(std::cell::Cell::get) {
        return;
    }
    SAVE_TIMER_SCHEDULED.with(|slot| slot.set(true));
    let scheduled = (|| {
        let window = leptos::web_sys::window().map(JsValue::from)?;
        let set_timeout = Reflect::get(&window, &JsValue::from_str("setTimeout"))
            .ok()?
            .dyn_into::<Function>()
            .ok()?;
        let callback = wasm_bindgen::closure::Closure::once_into_js(|| {
            flush_pending_save_locked();
            JsValue::UNDEFINED
        });
        set_timeout
            .call2(
                &window,
                &callback,
                &JsValue::from_f64(f64::from(SAVE_DEBOUNCE_MS)),
            )
            .ok()
    })();
    if scheduled.is_none() {
        flush_pending_save();
    }
}

/// Installs the flush hooks once: `pagehide` (tab close,
/// navigation, mobile Safari) and `visibilitychange` to
/// hidden (backgrounding, where the OS may kill the tab
/// without a pagehide). Both flush synchronously, which
/// `localStorage` allows in these handlers.
#[cfg(target_arch = "wasm32")]
fn install_flush_hooks() {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    if FLUSH_HOOKS_INSTALLED.with(std::cell::Cell::get) {
        return;
    }
    let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
        return;
    };
    let add_listener = |target: &JsValue, event: &str, callback: JsValue| {
        Reflect::get(target, &JsValue::from_str("addEventListener"))
            .and_then(|function| function.dyn_into::<Function>().map_err(|_| JsValue::NULL))
            .is_ok_and(|add| {
                add.call2(target, &JsValue::from_str(event), &callback)
                    .is_ok()
            })
    };
    let on_page_hide = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(flush_pending_save);
    if !add_listener(
        &window,
        "pagehide",
        on_page_hide.as_ref().unchecked_ref::<JsValue>().clone(),
    ) {
        // Not installed: leave the flag clear so the next
        // queued save retries, instead of silently never
        // flushing on page-hide for the whole session.
        return;
    }
    FLUSH_HOOKS_INSTALLED.with(|slot| slot.set(true));
    // The listeners live as long as the app.
    on_page_hide.forget();
    if let Ok(document) = Reflect::get(&window, &JsValue::from_str("document")) {
        if !document.is_null() && !document.is_undefined() {
            let document_for_check = document.clone();
            let on_visibility = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                let hidden =
                    Reflect::get(&document_for_check, &JsValue::from_str("visibilityState"))
                        .ok()
                        .and_then(|state| state.as_string())
                        .is_some_and(|state| state == "hidden");
                if hidden {
                    flush_pending_save();
                }
            });
            let _ = add_listener(
                &document,
                "visibilitychange",
                on_visibility.as_ref().unchecked_ref::<JsValue>().clone(),
            );
            on_visibility.forget();
        }
    }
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

/// Reads one key: `Ok(None)` absent, `Err(())` storage
/// blocked or throwing. The two must not merge: absent is a
/// first run, blocked is a save that will fail.
#[cfg(target_arch = "wasm32")]
fn storage_read(key: &str) -> Result<Option<String>, ()> {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    let storage = storage().ok_or(())?;
    let get_item = Reflect::get(&storage, &JsValue::from_str("getItem"))
        .map_err(|_| ())?
        .dyn_into::<Function>()
        .map_err(|_| ())?;
    let value = get_item
        .call1(&storage, &JsValue::from_str(key))
        .map_err(|_| ())?;
    if value.is_null() || value.is_undefined() {
        Ok(None)
    } else {
        value.as_string().map(Some).ok_or(())
    }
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
            r#"{"tabSession":{"tabs":[],"closedTabs":"oops"}}"#,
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
    fn closed_tabs_persist_without_incognito_or_open_ids() {
        let mut pinned = tab("old", "#/history");
        pinned.is_pinned = true;
        let mut secret = tab("secret", "#/watch/private-video");
        secret.is_incognito = true;
        set_tab_state(PersistedTabState {
            tabs: vec![tab("a", "#/")],
            active_tab_id: Some("a".into()),
        });
        // "a" is open again: its stale closed entry must not be
        // written back, or reopen would duplicate the open tab.
        set_closed_tab_state(vec![pinned, secret, tab("a", "#/trending")]);
        let encoded = encode(&sample());
        assert!(!encoded.contains("secret"), "{encoded}");
        assert!(!encoded.contains("private-video"), "{encoded}");
        let LoadOutcome::Loaded(_) = decode(&encoded) else {
            panic!("own document must decode");
        };
        let closed = closed_tab_state();
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].id, "old");
        assert_eq!(closed[0].title, "Tab old");
        assert!(closed[0].is_pinned);
        // A crafted document gets the same treatment on load.
        let raw = json!({
            "version": SCHEMA_VERSION,
            "tabSession": {
                "tabs": [{"id": "a", "url": "#/"}],
                "activeTabId": "a",
                "closedTabs": [
                    {"id": "a", "url": "#/trending"},
                    {"id": "x", "url": "#/watch/hidden", "isIncognito": true},
                    {"id": "y", "url": "#/popular"},
                ],
            },
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("document must decode");
        };
        assert_eq!(
            closed_tab_state()
                .iter()
                .map(|tab| tab.id.as_str())
                .collect::<Vec<_>>(),
            vec!["y"]
        );
        assert!(!encode(&loaded).contains("hidden"));
    }

    #[test]
    fn closed_cap_filters_open_ids_before_capping() {
        // The newest closed entries name tabs open again. Capping
        // first and filtering after (the old web order) kept
        // only 45 of the stack; the shell filtered first and
        // kept the full 50.
        set_tab_state(PersistedTabState {
            tabs: (0..5).map(|index| tab(&index.to_string(), "#/")).collect(),
            active_tab_id: Some("0".into()),
        });
        let mut closed: Vec<PersistedTab> = (0..MAX_CLOSED_TABS + 5)
            .map(|index| tab(&format!("c{index}"), "#/"))
            .collect();
        closed.extend((0..5).map(|index| tab(&index.to_string(), "#/trending")));
        set_closed_tab_state(closed);
        let kept = closed_tab_state();
        assert_eq!(kept.len(), MAX_CLOSED_TABS);
        assert_eq!(kept.first().map(|tab| tab.id.as_str()), Some("c5"));
        assert_eq!(
            kept.last().map(|tab| tab.id.as_str()),
            Some(format!("c{}", MAX_CLOSED_TABS + 4).as_str())
        );
        // A stored document gets the same order on load.
        let raw = json!({
            "version": SCHEMA_VERSION,
            "tabSession": {
                "tabs": (0..5).map(|index| json!({"id": index.to_string(), "url": "#/"})).collect::<Vec<_>>(),
                "activeTabId": "0",
                "closedTabs": (0..MAX_CLOSED_TABS + 5)
                    .map(|index| json!({"id": format!("c{index}"), "url": "#/"}))
                    .chain((0..5).map(|index| json!({"id": index.to_string(), "url": "#/trending"})))
                    .collect::<Vec<_>>(),
            },
        })
        .to_string();
        let LoadOutcome::Loaded(_) = decode(&raw) else {
            panic!("document must decode");
        };
        assert_eq!(closed_tab_state().len(), MAX_CLOSED_TABS);
        assert_eq!(closed_tab_state()[0].id, "c5");
    }

    #[test]
    fn closed_stack_keeps_newest_and_active_survives_the_cap() {
        // Over the closed cap the oldest closes go, and a repeated
        // id keeps its newest entry at the end (reopen pops there).
        let mut closed: Vec<PersistedTab> = (0..MAX_CLOSED_TABS + 5)
            .map(|index| tab(&format!("c{index}"), "#/"))
            .collect();
        closed.push(tab("c10", "#/trending"));
        set_closed_tab_state(closed);
        let kept = closed_tab_state();
        assert_eq!(kept.len(), MAX_CLOSED_TABS);
        assert_eq!(kept.last().map(|tab| tab.url.as_str()), Some("#/trending"));
        assert!(!kept.iter().any(|tab| tab.id == "c0"));
        // An active tab past the open cap is kept, not truncated
        // into a silent restore of the first tab.
        set_tab_state(PersistedTabState {
            tabs: (0..MAX_TABS + 5)
                .map(|index| tab(&format!("t{index}"), "#/"))
                .collect(),
            active_tab_id: Some(format!("t{}", MAX_TABS + 4)),
        });
        let state = tab_state();
        assert_eq!(state.tabs.len(), MAX_TABS);
        assert_eq!(
            state.active_tab_id.as_deref(),
            Some(format!("t{}", MAX_TABS + 4).as_str())
        );
        // Control characters cannot ride a stored title or id.
        let mut spoofed = tab("ok", "#/");
        spoofed.title = "Home\n\u{1b}[31m".into();
        set_tab_state(PersistedTabState {
            tabs: vec![spoofed, tab("bad id", "#/")],
            active_tab_id: None,
        });
        assert_eq!(tab_state().tabs.len(), 1);
        assert_eq!(tab_state().tabs[0].title, "Home[31m");
    }

    #[test]
    fn landing_page_hash_is_an_allowlist() {
        assert_eq!(landing_page_hash(Some("subscriptions")), "#/subscriptions");
        assert_eq!(landing_page_hash(Some("notes")), "#/notes");
        assert_eq!(landing_page_hash(Some("home")), "#/home");
        // Imported or synced junk never becomes the startup route.
        assert_eq!(landing_page_hash(Some("watch/abc")), "#/home");
        assert_eq!(landing_page_hash(Some("../../etc")), "#/home");
        assert_eq!(landing_page_hash(None), "#/home");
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
    fn write_verification_never_reports_unverified_as_saved() {
        // Read-back is exactly what was written: stored.
        assert_eq!(verify_write(Ok(Some("b")), "b"), Ok(true));
        // Another tab's document landed over ours, or ours was
        // deleted under us: Conflict, not a silent Saved.
        assert_eq!(verify_write(Ok(Some("c")), "b"), Err(SaveOutcome::Conflict));
        assert_eq!(verify_write(Ok(None), "b"), Err(SaveOutcome::Conflict));
        // Blocked read-back: Failed, not a silent Saved.
        assert_eq!(verify_write(Err(()), "b"), Err(SaveOutcome::Failed));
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
    fn decode_caps_profiles_subscriptions_playlists_and_settings() {
        // A runaway document: more profiles, subscriptions,
        // playlists, and settings keys than any real state,
        // plus duplicate profile/subscription IDs and blob
        // fields. Settings and profiles survive every trim
        // level, so uncapped this would quota-fail even the
        // minimal save forever.
        let profiles: Vec<Value> = (0..MAX_PROFILES + 5)
            .map(|index| {
                json!({
                    "_id": format!("p{index}"), "name": "P",
                    // Blob fields only on the first profile:
                    // one per profile would make the fixture
                    // itself hundreds of megabytes.
                    "blob": if index == 0 {
                        "x".repeat(MAX_PROFILE_FIELD_BYTES + 1)
                    } else {
                        String::new()
                    },
                    "subscriptions": [
                        {"id": "UC1", "name": "First"},
                        {"id": "UC1", "name": "Duplicate"},
                        {"id": "UC2", "thumbnail": if index == 0 {
                            "x".repeat(MAX_PROFILE_FIELD_BYTES + 1)
                        } else {
                            String::new()
                        }},
                    ],
                })
            })
            .chain([json!({"_id": "p0", "name": "Duplicate profile"})])
            .collect();
        let mut settings = serde_json::Map::new();
        for index in 0..MAX_SETTINGS_KEYS + 5 {
            settings.insert(format!("key{index}"), json!(index));
        }
        settings.insert("blob".into(), json!("x".repeat(MAX_SETTING_BYTES + 1)));
        let playlists: Vec<Value> = (0..MAX_PLAYLISTS + 5)
            .map(|index| json!({"_id": format!("pl{index}"), "playlistName": "L"}))
            .collect();
        let raw = json!({
            "version": SCHEMA_VERSION,
            "activeProfileId": "p0",
            "profiles": profiles,
            "settings": Value::Object(settings),
            "playlists": playlists,
        })
        .to_string();
        let LoadOutcome::Loaded(loaded) = decode(&raw) else {
            panic!("capped document must decode");
        };
        assert_eq!(loaded.profiles.len(), MAX_PROFILES);
        // Duplicate profile ID kept the first, not the last.
        assert_eq!(loaded.profiles[0].name, "P");
        // Duplicate subscription kept the first; blob fields
        // dropped from profile and subscription alike.
        let subscriptions = &loaded.profiles[0].subscriptions;
        assert_eq!(subscriptions.len(), 2);
        assert_eq!(subscriptions[0]["name"], json!("First"));
        assert!(subscriptions[1].get("thumbnail").is_none());
        assert!(loaded.profiles[0].extras.get("blob").is_none());
        assert_eq!(loaded.playlists.len(), MAX_PLAYLISTS);
        assert_eq!(loaded.settings.len(), MAX_SETTINGS_KEYS);
        assert!(loaded.setting("blob").is_none());
        // The capped state re-encodes far smaller than the
        // runaway document it came from.
        assert!(encode(&loaded).len() < raw.len() / 2);
    }

    #[test]
    fn queued_saves_coalesce_to_the_newest_state() {
        use std::cell::Cell;
        use std::rc::Rc;
        let first_reads = Rc::new(Cell::new(0));
        let second_reads = Rc::new(Cell::new(0));
        let outcomes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let counter = Rc::clone(&first_reads);
        queue_save(
            move || {
                counter.set(counter.get() + 1);
                sample()
            },
            |_| panic!("a replaced queue must not report"),
        );
        let counter = Rc::clone(&second_reads);
        let sink = Rc::clone(&outcomes);
        queue_save(
            move || {
                counter.set(counter.get() + 1);
                sample()
            },
            move |outcome| sink.borrow_mut().push(outcome),
        );
        // Nothing encoded or read until the flush.
        assert_eq!(first_reads.get(), 0);
        assert_eq!(second_reads.get(), 0);
        flush_pending_save();
        assert_eq!(first_reads.get(), 0, "the stale queue never reads");
        assert_eq!(second_reads.get(), 1);
        assert_eq!(*outcomes.borrow(), vec![SaveOutcome::Saved]);
        // A second flush with nothing queued is a no-op.
        flush_pending_save();
        assert_eq!(second_reads.get(), 1);
        assert_eq!(outcomes.borrow().len(), 1);
    }

    #[test]
    fn load_recheck_adopts_only_a_still_current_document() {
        // Unchanged during the decode: act on it.
        assert_eq!(load_check("a", Ok(Some("a"))), LoadCheck::Current);
        // Another tab wrote during the decode: adopt theirs,
        // do not start stale or run side effects for "a".
        assert_eq!(load_check("a", Ok(Some("b"))), LoadCheck::Changed);
        // Deleted during the decode: a first run, not a
        // conflict with a document that no longer exists.
        assert_eq!(load_check("a", Ok(None)), LoadCheck::Deleted);
        // Blocked re-read: keep the decoded document; the
        // save path reports the blockage as Failed.
        assert_eq!(load_check("a", Err(())), LoadCheck::Unverifiable);
    }

    #[test]
    fn corrupt_preserve_failure_is_reported_not_silent() {
        // First copy already kept: preserved, no notice.
        assert!(preserve_verdict(true, false, Err(())));
        // Write landed and reads back: preserved.
        assert!(preserve_verdict(false, true, Ok(Some("raw"))));
        // Quota-failed write: nothing preserved, report it
        // instead of letting defaults overwrite the only copy
        // silently.
        assert!(!preserve_verdict(false, false, Ok(None)));
        // Write claimed success but reads back absent or
        // blocked: unverified is not preserved.
        assert!(!preserve_verdict(false, true, Ok(None)));
        assert!(!preserve_verdict(false, true, Err(())));
        // The notice channel reports once, then clears.
        assert_eq!(take_load_notice(), None);
        report_load_notice(LoadNotice::CorruptPreserveFailed);
        assert_eq!(take_load_notice(), Some(LoadNotice::CorruptPreserveFailed));
        assert_eq!(take_load_notice(), None);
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
