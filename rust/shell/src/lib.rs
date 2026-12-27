//! Library entry point for the Tauri 2 shell. Desktop binary and
//! Android/iOS both call `run()` (standard Tauri 2 template shape).

/// Platform-independent core logic, re-exported for the shell.
pub use opentubex_core as core;

use std::collections::{HashMap, HashSet};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::io::{Read, Write};
use std::net::UdpSocket;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use opentubex_core::subscription_seen_mark_settings::SCOPED_SEEN_MARK_SETTINGS;
use opentubex_core::subscription_seen_posts::{
    merge_subscription_seen_posts, RawSeenPost, MAX_SUBSCRIPTION_SEEN_POSTS,
};
use opentubex_core::subscription_seen_videos::{
    merge_subscription_seen_videos, RawSeenVideo, MAX_SUBSCRIPTION_SEEN_VIDEOS,
};
use opentubex_core::tab_session_store::{
    sanitize_tab_session as sanitize_core_tab_session, PersistedTab, RawPersistedTab,
};
use opentubex_net::http::{Transport as HttpTransport, UreqTransport};
use opentubex_net::innertube::{
    ClientContext, ClientKind, HttpTransport as InnertubeHttpTransport, PlayerRequest,
    SearchRequest, Transport as InnertubeTransport,
};
use opentubex_net::invidious::{InvidiousClient, SearchSettings};
use opentubex_net::sabr::{BytesResponse, BytesTransport, Error as SabrError};
use opentubex_net::ump::{UmpHost, UmpHostRequest};
use opentubex_storage::datastores::{open_datastore, OpenedDatastore};
use opentubex_storage::{Doc, DocId};
use serde_json::Value;

mod attestation_command;
mod bilibili_proxy;
mod cast_discovery;
mod invidious_route;
pub mod native_media;
pub mod pairing;
pub mod parity_audit;
mod po_token;
mod rss_refresh;
mod rumble_challenge;
mod rumble_session;
mod soundcloud;
mod tray;
mod twitch_account;
mod ytdlp;
use invidious_route::{check_instance, parse_route, Route, Tab};
use native_media::{CastMediaProxy, CastStream, DlnaDevice};

/// Renderer gate for Tauri commands: only shell renderer windows
/// (`main` / canonical `window-<n>`, see
/// `cast_discovery::renderer_window`) may invoke them. The
/// isolated `po-token` mint window loads an app-local page, so
/// Tauri's ACL lets it reach custom commands; BotGuard code
/// running there must not reach the datastore, the network
/// proxies, or window control. The `rumble-challenge` window is
/// refused the same way. Error text never echoes the label.
/// Every command in `generate_handler!` gates through this or
/// an equivalent check; `command_gate_inventory` below fails
/// when a new command does not.
pub(crate) fn require_renderer(window: &tauri::WebviewWindow) -> Result<(), String> {
    if cast_discovery::renderer_window(window.label()) {
        Ok(())
    } else {
        Err("unknown window".to_string())
    }
}

struct AppState {
    data_dir: PathBuf,
    opened: Arc<Mutex<Vec<OpenedDatastore>>>,
    downloads: Arc<Mutex<Vec<Arc<DownloadJob>>>>,
    next_download_id: AtomicU64,
    cast_devices: Arc<Mutex<HashMap<String, DlnaDevice>>>,
    selected_cast_device: Arc<Mutex<Option<String>>>,
    active_cast: Arc<Mutex<Option<CastSlot>>>,
    /// The one Innertube client version for this run: injected by the
    /// bridge session (or the env override at startup), read by the
    /// renderer into its `innertubeClientVersion` setting, and stamped
    /// onto proxied requests. `None` until injected; never invented.
    innertube_client_version: Arc<Mutex<Option<String>>>,
    /// Menu zoom factor for the main window (1.0 = actual size).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    zoom: Mutex<f64>,
    /// Labels for windows opened from the menu (`window-1`, ...).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    next_window_id: AtomicU64,
    /// Normalized deep link waiting for each window's renderer,
    /// keyed by window label. The `deep-link` event covers a
    /// running renderer; `deep_link_take` covers one that had
    /// not registered its listener yet (first launch, new window).
    /// The window-event handler drops the entry when its window
    /// is destroyed, like `pending_sync_deletions`, so a later
    /// window reusing the label inherits no link.
    pending_deep_links: Mutex<HashMap<String, String>>,
    /// Sanitized sync-deletion review waiting for each window's
    /// decision, keyed by window label like `pending_deep_links`.
    /// `deliver_sync_deletion` fills it and emits `sync-deletion`;
    /// `sync_deletion_reemit` re-emits the calling window's
    /// waiting prompt once its listener is registered, for a
    /// delivery that emitted before that (or before a reload);
    /// `sync_deletion_resolve` takes the calling window's entry,
    /// so a choice can only bind to a prompt this shell raised
    /// for that window, never to a later merge. Each queued
    /// prompt carries a shell-side generation (see
    /// `PendingSyncDeletions`), so a later prompt with identical
    /// contents is still a different review. The window-event
    /// handler drops the entry when its window is destroyed, so
    /// a later window reusing the label inherits no prompt.
    pending_sync_deletions: Mutex<PendingSyncDeletions>,
    /// Window labels whose tab session this process owns (saved,
    /// cleared, or already loaded once). A non-`main` label's
    /// first load in a process discards the previous process's
    /// file: labels restart at `window-1` every launch, so a new
    /// window must not resurrect a closed window's tabs. The
    /// window-event handler drops the claim when its window is
    /// destroyed and removes a destroyed `window-<n>`'s session
    /// file with it, so neither the set nor the data directory
    /// accumulates one entry per window ever opened, and a
    /// label ever reused in this process likewise discards the
    /// destroyed window's file on first load instead of
    /// resurrecting it; `main` is exempt from discarding either
    /// way, so its restore survives.
    claimed_tab_sessions: Mutex<HashSet<String>>,
    /// The one open native context menu's parameters and window,
    /// replaced on every right-click like Electron's per-webContents
    /// context-menu session; `on_menu_event` reads it for `ctx-*`
    /// item ids. Desktop only, where menus exist.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pending_context_menu: Mutex<Option<ContextMenuPending>>,
    /// Native window state `presentation_apply` applied per window
    /// label, with the geometry to restore when a shrunk or
    /// maximized presentation leaves. Desktop only; mobile has
    /// the one window and no always-on-top or resize to apply.
    /// The window-event handler drops the entry when its window
    /// is destroyed: only that window's own `presentation_apply`
    /// reads it, so a stale entry would only accumulate, and a
    /// label ever reused would inherit the dead window's mode
    /// and saved geometry instead of capturing its own.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    presentation: Mutex<HashMap<String, PresentationWindowState>>,
    /// The one SABR UMP session (`sabr_ump_request`): host state
    /// plus the stream URL it belongs to, so a new video never
    /// pairs formats or session state from the previous one.
    ump: Arc<Mutex<UmpState>>,
}

/// SABR UMP host plus its stream URL; see `AppState::ump`.
struct UmpState {
    host: UmpHost,
    url: Option<String>,
}

impl UmpState {
    fn new() -> Self {
        let mut host = UmpHost::new(None, None);
        host.timeout = Some(Duration::from_secs(30));
        Self { host, url: None }
    }
}

/// The one cast slot. `Starting` reserves it while the proxy starts
/// and the SOAP actions run, so a second start cannot interleave
/// with a half-started cast; a stop during `Starting` sets the
/// cancel flag instead, and the start checks it between SOAP
/// actions (sending Stop itself if the device already holds the
/// URI) before it may become `Active`. `Active` owns the media
/// proxy, which stops with the cast. The slot carries the whole
/// device, not just its id: `cast_stop` must reach the exact host
/// Play went to even after a discovery round dropped the device
/// from the remembered map.
enum CastSlot {
    Starting {
        device: DlnaDevice,
        cancel: Arc<AtomicBool>,
    },
    Active {
        device: DlnaDevice,
        proxy: CastMediaProxy,
    },
}

/// Locks cast state, recovering a poisoned lock instead of
/// honoring it: the guarded values are plain data with no
/// invariant a panic could leave half-applied, and honoring the
/// poison would strand a `Starting`/`Active` slot no later
/// start or stop could ever clear.
fn cast_lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One native download. The worker thread updates the atomics and
/// the locked fields; `download_list` snapshots them for the
/// renderer. Status is `active`, `paused`, `done`, `error`, or
/// `cancelled`.
struct DownloadJob {
    id: u64,
    url: String,
    file_name: String,
    path: Mutex<Option<String>>,
    status: Mutex<String>,
    error: Mutex<Option<String>>,
    bytes: AtomicU64,
    total: Mutex<Option<u64>>,
    cancel: AtomicBool,
    pause: AtomicBool,
}

impl DownloadJob {
    fn snapshot(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "url": self.url,
            "fileName": self.file_name,
            "path": self.path.lock().ok().and_then(|path| path.clone()),
            "status": self.status.lock().map(|s| s.clone()).unwrap_or_default(),
            "error": self.error.lock().ok().and_then(|error| error.clone()),
            "bytes": self.bytes.load(Ordering::Relaxed),
            "total": self.total.lock().ok().and_then(|total| *total),
        })
    }

    /// Paused counts as active: the worker thread, socket, and
    /// partial file are all still held.
    fn is_active(&self) -> bool {
        self.status
            .lock()
            .is_ok_and(|status| *status == "active" || *status == "paused")
    }

    fn status(&self) -> String {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

struct SettingsFollowStore {
    data_dir: PathBuf,
    opened: Arc<Mutex<Vec<OpenedDatastore>>>,
}

impl twitch_account::FollowedChannelsStore for SettingsFollowStore {
    fn persist_twitch_follow(
        &self,
        channel_id: &str,
        login: &str,
        name: &str,
        follow: bool,
        sign_in_id: &str,
    ) -> Result<(), String> {
        with_datastore(&self.data_dir, &self.opened, "settings", |entry| {
            // A stored document that no longer parses is an
            // error, not an empty value: treating it as empty
            // would silently overwrite the saved follows and
            // sync state with just this one change.
            let current = |entry: &OpenedDatastore, key: &str| -> Result<Value, String> {
                match entry
                    .store
                    .get(&DocId::Text(key.into()))
                    .map_err(|e| e.to_string())?
                {
                    None => Ok(Value::Null),
                    // A document without a `value` is corrupt the
                    // same way: reading it as empty would silently
                    // overwrite whatever it held.
                    Some(doc) => match serde_json::from_str::<Value>(&doc.data) {
                        Ok(parsed) => parsed
                            .get("value")
                            .cloned()
                            .ok_or_else(|| format!("stored {key} is corrupt: no value")),
                        Err(e) => Err(format!("stored {key} is corrupt: {e}")),
                    },
                }
            };
            for (key, next) in [
                (
                    "followedChannels",
                    twitch_account::followed_channels_after(
                        &current(entry, "followedChannels")?,
                        channel_id,
                        login,
                        name,
                        follow,
                    ),
                ),
                (
                    "twitchAccountSyncState",
                    twitch_account::twitch_sync_state_after(
                        &current(entry, "twitchAccountSyncState")?,
                        sign_in_id,
                        channel_id,
                        follow,
                    ),
                ),
            ] {
                let id = DocId::Text(key.into());
                let has_children = entry
                    .store
                    .get(&id)
                    .map_err(|e| e.to_string())?
                    .map(|d| d.has_children)
                    .unwrap_or(false);
                entry
                    .store
                    .upsert(
                        &id,
                        &Doc {
                            data: serde_json::json!({"_id":key,"value":next}).to_string(),
                            has_children,
                        },
                    )
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }
}

/// Runs `f` on the named catalog datastore, opening it on first use.
/// Unknown names are rejected by the storage catalog.
fn with_datastore<T>(
    data_dir: &Path,
    opened: &Mutex<Vec<OpenedDatastore>>,
    name: &str,
    f: impl FnOnce(&mut OpenedDatastore) -> Result<T, String>,
) -> Result<T, String> {
    let mut opened = opened.lock().map_err(|e| e.to_string())?;
    if !opened.iter().any(|entry| entry.spec.name == name) {
        let entry = open_datastore(data_dir, name).map_err(|e| e.to_string())?;
        opened.push(entry);
    }
    let entry = opened
        .iter_mut()
        .find(|entry| entry.spec.name == name)
        .expect("just opened");
    f(entry)
}

/// Document ids keep text and numbers distinct, like the store does:
/// `"5"` and `5` are different documents.
fn doc_id(value: &Value) -> Result<DocId, String> {
    match value {
        Value::String(text) => Ok(DocId::Text(text.clone())),
        Value::Number(number) => number
            .as_f64()
            .filter(|n| n.is_finite())
            .map(DocId::Number)
            .ok_or_else(|| "_id must be a string or a finite number".to_string()),
        _ => Err("_id must be a string or a finite number".to_string()),
    }
}

/// One seen mark's ID cap in bytes, matching the shell's
/// Innertube `videoId` bound. Real video IDs are 11 bytes and
/// post IDs a few dozen, so this only drops IDs no feed issued.
const MAX_SEEN_MARK_ID_BYTES: usize = 256;
/// Serialized cap for one seen-marks setting value, matching
/// the web settings cap (`MAX_SETTING_BYTES` in
/// `rust/crates/opentubex-web/src/persist.rs`). A full core list
/// of 10,000 real marks serializes to well under 1 MiB, so this
/// only bounds a runaway or corrupt value; the count and ID
/// caps bound what normalization can hand back.
const MAX_SEEN_MARKS_BYTES: usize = 4 * 1024 * 1024;

/// Whether a mark ID may stay when a list normalizes: within
/// the byte cap and free of characters JSON must escape, so a
/// normalized list's bytes stay bounded by the count and ID
/// caps together. Real IDs are plain ASCII tokens.
fn seen_mark_id_fits(id: &str) -> bool {
    id.len() <= MAX_SEEN_MARK_ID_BYTES
        && !id
            .bytes()
            .any(|byte| byte == b'"' || byte == b'\\' || byte < 0x20)
}

/// Whether `value` serializes past [`MAX_SEEN_MARKS_BYTES`],
/// accumulating an escaped-length estimate in `total` and
/// stopping as soon as it crosses, so checking a giant value
/// allocates nothing.
fn json_over_bytes(value: &Value, total: &mut usize) -> bool {
    fn escaped_len(text: &str) -> usize {
        text.bytes()
            .map(|byte| match byte {
                b'"' | b'\\' | 0x08 | 0x09 | 0x0a | 0x0c | 0x0d => 2,
                0x00..=0x1f => 6,
                _ => 1,
            })
            .sum()
    }
    match value {
        Value::Array(items) => {
            *total = total.saturating_add(2);
            items.iter().any(|item| json_over_bytes(item, total)) || *total > MAX_SEEN_MARKS_BYTES
        }
        Value::Object(map) => {
            *total = total.saturating_add(2);
            map.iter().any(|(key, item)| {
                *total = total.saturating_add(escaped_len(key) + 4);
                json_over_bytes(item, total)
            }) || *total > MAX_SEEN_MARKS_BYTES
        }
        Value::String(text) => {
            *total = total.saturating_add(escaped_len(text) + 2);
            *total > MAX_SEEN_MARKS_BYTES
        }
        _ => {
            *total = total.saturating_add(32);
            *total > MAX_SEEN_MARKS_BYTES
        }
    }
}

/// Caps one settings document's seen marks at the core merge's
/// limit (newest kept), for the shared and per-profile scoped
/// `subscriptionSeenVideos`/`subscriptionSeenPosts` settings.
/// The renderer merges through the same core functions, but a
/// direct `datastore_upsert` (or a document stored before the
/// cap) could otherwise grow the list without bound and every
/// load would hand it all back. The count cap alone does not
/// bound the bytes: one mark with a giant ID, extra fields, or
/// a giant malformed string under the count would be stored
/// and handed back whole, so those normalize through the core
/// merge too (giant IDs dropped, extra fields shed). At or
/// under every cap the stored value is left byte-for-byte
/// alone; over one, the core merge also drops invalid and
/// duplicate marks, exactly as a renderer merge would. A small
/// value that is not a JSON array is left alone: the renderer
/// already reads it as no marks. A giant one becomes `[]`,
/// which it reads the same way.
fn cap_seen_marks_doc(name: &str, doc: &mut Value) {
    if name != "settings" {
        return;
    }
    let Some(id) = doc.get("_id").and_then(Value::as_str) else {
        return;
    };
    let Some(kind) = SCOPED_SEEN_MARK_SETTINGS.iter().position(|setting| {
        id == *setting
            || id
                .strip_prefix(setting)
                .is_some_and(|rest| rest.starts_with('.'))
    }) else {
        return;
    };
    let Some(value) = doc.get_mut("value") else {
        return;
    };
    let (entries, was_string): (std::borrow::Cow<'_, [Value]>, bool) = match &*value {
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Array(entries)) => (entries.into(), true),
            _ => {
                if text.len() > MAX_SEEN_MARKS_BYTES {
                    *value = Value::String("[]".to_string());
                }
                return;
            }
        },
        Value::Array(entries) => (entries.as_slice().into(), false),
        other => {
            if json_over_bytes(other, &mut 0) {
                *value = Value::String("[]".to_string());
            }
            return;
        }
    };
    let (cap, id_key) = if kind == 0 {
        (MAX_SUBSCRIPTION_SEEN_VIDEOS, "videoId")
    } else {
        (MAX_SUBSCRIPTION_SEEN_POSTS, "postId")
    };
    let oversize = entries.len() > cap
        || entries.iter().any(|entry| {
            entry
                .get(id_key)
                .and_then(Value::as_str)
                .is_some_and(|id| id.len() > MAX_SEEN_MARK_ID_BYTES)
        })
        || {
            let mut total = 2;
            entries
                .iter()
                .any(|entry| json_over_bytes(entry, &mut total))
                || total > MAX_SEEN_MARKS_BYTES
        };
    if !oversize {
        return;
    }
    let capped: Vec<Value> = if kind == 0 {
        let raw: Vec<RawSeenVideo> = entries
            .iter()
            .map(|entry| RawSeenVideo {
                video_id: entry
                    .get("videoId")
                    .and_then(Value::as_str)
                    .filter(|id| seen_mark_id_fits(id))
                    .map(str::to_string),
                seen_at: entry.get("seenAt").and_then(Value::as_f64),
                unseen_at: entry.get("unseenAt").and_then(Value::as_f64),
                is_members_only: entry.get("isMembersOnly").and_then(Value::as_bool),
            })
            .collect();
        merge_subscription_seen_videos(&raw, &[], &HashSet::new())
            .into_iter()
            .map(|mark| {
                let mut object = serde_json::json!({
                    "videoId": mark.video_id,
                    "seenAt": mark.seen_at,
                    "isMembersOnly": mark.is_members_only,
                });
                if let Some(unseen_at) = mark.unseen_at {
                    object["unseenAt"] = serde_json::json!(unseen_at);
                }
                object
            })
            .collect()
    } else {
        let raw: Vec<RawSeenPost> = entries
            .iter()
            .map(|entry| RawSeenPost {
                post_id: entry
                    .get("postId")
                    .and_then(Value::as_str)
                    .filter(|id| seen_mark_id_fits(id))
                    .map(str::to_string),
                seen_at: entry.get("seenAt").and_then(Value::as_f64),
            })
            .collect();
        merge_subscription_seen_posts(&raw, &[])
            .into_iter()
            .map(|mark| {
                serde_json::json!({
                    "postId": mark.post_id,
                    "seenAt": mark.seen_at,
                })
            })
            .collect()
    };
    *value = if was_string {
        Value::String(Value::Array(capped).to_string())
    } else {
        Value::Array(capped)
    };
}

// Datastore commands are async with the SQLite work on
// `spawn_blocking`: a synchronous command runs on the main thread,
// where a find-all or a write would stall the window.
#[tauri::command]
async fn datastore_documents(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<Vec<Value>, String> {
    require_renderer(&window)?;
    let data_dir = state.data_dir.clone();
    let opened = Arc::clone(&state.opened);
    tauri::async_runtime::spawn_blocking(move || {
        with_datastore(&data_dir, &opened, &name, |entry| {
            let mut docs = entry
                .store
                .find(&serde_json::json!({}))
                .map_err(|e| e.to_string())?;
            for doc in &mut docs {
                cap_seen_marks_doc(&name, doc);
            }
            Ok(docs)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Inserts or replaces one document, returning the stored document.
/// A missing or `null` `_id` gets a generated id, like `insertAsync`.
/// Child rows are not split out here, matching the storage CRUD layer:
/// an existing document's `has_children` flag and child rows are kept.
#[tauri::command]
async fn datastore_upsert(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    name: String,
    mut doc: Value,
) -> Result<Value, String> {
    require_renderer(&window)?;
    cap_seen_marks_doc(&name, &mut doc);
    // A tray preference written to the settings datastore applies
    // at once, like Electron's settings IPC calling
    // `tray.configure` + `updateEnabled` on change. A non-boolean
    // value is not a preference and changes nothing.
    let tray_update = (name == "settings")
        .then(|| {
            let id = doc.get("_id")?.as_str()?;
            let value = doc.get("value")?.as_bool()?;
            tray_preference_update(id, Some(value))
        })
        .flatten();
    let data_dir = state.data_dir.clone();
    let opened = Arc::clone(&state.opened);
    let result = tauri::async_runtime::spawn_blocking(move || {
        with_datastore(&data_dir, &opened, &name, |entry| {
            let object = doc
                .as_object()
                .ok_or_else(|| "Documents must be objects".to_string())?;
            match object.get("_id") {
                None | Some(Value::Null) => entry.store.insert(&doc).map_err(|e| e.to_string()),
                Some(value) => {
                    let id = doc_id(value)?;
                    let has_children = entry
                        .store
                        .get(&id)
                        .map_err(|e| e.to_string())?
                        .map(|existing| existing.has_children)
                        .unwrap_or(false);
                    entry
                        .store
                        .upsert(
                            &id,
                            &Doc {
                                data: doc.to_string(),
                                has_children,
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    Ok(doc)
                }
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    if result.is_ok() {
        if let Some(update) = tray_update {
            apply_tray_preferences(&app, update);
        }
    }
    result
}

/// Removes one document and its child rows. Returns whether it existed.
/// `id` is a string or a number; the two stay distinct. Removing a
/// tray preference from the settings datastore restores its
/// Electron default in the tray.
#[tauri::command]
async fn datastore_remove(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    name: String,
    id: Value,
) -> Result<bool, String> {
    require_renderer(&window)?;
    let tray_update = (name == "settings")
        .then(|| tray_preference_update(id.as_str()?, None))
        .flatten();
    let id = doc_id(&id)?;
    let data_dir = state.data_dir.clone();
    let opened = Arc::clone(&state.opened);
    let result = tauri::async_runtime::spawn_blocking(move || {
        with_datastore(&data_dir, &opened, &name, |entry| {
            entry.store.remove(&id).map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    if result == Ok(true) {
        if let Some(update) = tray_update {
            apply_tray_preferences(&app, update);
        }
    }
    result
}

/// Read-only Invidious calls for the renderer, allowlisted by `path`:
/// `"popular"` (the default), `"search?q=..."` and
/// `"search/suggestions"` (search text in `q` or the `query`
/// argument), `"videos/<videoId>"`, `"channels/<channelId>"` with an
/// optional `videos`/`shorts`/`streams`/`playlists`/`community`
/// tab or `search`, `"comments/<videoId>"`, `"hashtag/<tag>"`, and
/// `"playlists/<playlistId>"`. Anything else is rejected instead of
/// being forwarded to the instance; see `invidious_route`. The
/// blocking transport runs off the main thread.
#[tauri::command]
async fn invidious_get(
    window: tauri::WebviewWindow,
    instance: String,
    path: Option<String>,
    query: Option<String>,
) -> Result<Value, String> {
    require_renderer(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        invidious_get_blocking(&instance, path.as_deref(), query.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn invidious_get_blocking(
    instance: &str,
    path: Option<&str>,
    query: Option<&str>,
) -> Result<Value, String> {
    let instance = check_instance(instance)?;
    let route = parse_route(path, query)?;
    let client = InvidiousClient::new(UreqTransport::new(), &instance);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0);
    let result = match route {
        Route::Popular => client.get_popular_feed(now_ms).map(Value::Array),
        Route::Suggestions { query } => client.get_search_suggestions(&query),
        Route::Search {
            query,
            page,
            prioritize,
            time,
            duration,
            result_type,
            features,
        } => {
            let settings = SearchSettings {
                prioritize,
                time,
                duration,
                result_type,
                features,
            };
            client
                .get_search_results(&query, page, &settings, now_ms)
                .map(|results| Value::Array(results.results.unwrap_or_default()))
        }
        Route::Video { id } => client.get_video_information(&id),
        Route::Channel { id } => client.get_channel_info(&id),
        Route::ChannelTab {
            id,
            tab,
            continuation,
            sort_by,
        } => match tab {
            Tab::Videos => client.get_channel_videos(
                &id,
                sort_by.as_deref(),
                continuation.as_deref(),
                false,
                now_ms,
            ),
            Tab::Shorts => {
                client.get_channel_shorts(&id, sort_by.as_deref(), continuation.as_deref())
            }
            Tab::Streams => {
                client.get_channel_live(&id, sort_by.as_deref(), continuation.as_deref(), now_ms)
            }
            Tab::Playlists => {
                client.get_channel_playlists(&id, sort_by.as_deref(), continuation.as_deref())
            }
            Tab::Community => client
                .get_community_posts(&id, continuation.as_deref(), now_ms)
                .map(|(posts, continuation)| {
                    serde_json::json!({"comments": posts, "continuation": continuation})
                }),
        },
        Route::Playlist { id, page } => client.get_playlist_info(&id, page, now_ms),
        Route::ChannelSearch { id, query, page } => {
            client.search_channel(&id, &query, page, now_ms)
        }
        Route::Comments {
            id,
            continuation,
            sort_newest,
        } => client
            .get_comments(&id, continuation.as_deref(), sort_newest, now_ms)
            .map(|(response, _)| response),
        Route::Hashtag { tag, page } => client
            .get_hashtag(&tag, page, now_ms)
            .map(|results| serde_json::json!({"results": results})),
    };
    result.map_err(|e| e.to_string())
}

/// Innertube client versions are dotted numerics (`2.20261223.01.00`
/// for WEB, `5.20260707` and `2.0` for other clients in `local.js`).
/// Anything else (letters, spaces, header-breaking characters) is not
/// a session version and is rejected instead of forwarded.
fn validate_client_version(value: &str) -> Result<String, String> {
    let value = value.trim();
    let segments: Vec<&str> = value.split('.').collect();
    let valid = value.len() <= 32
        && (2..=5).contains(&segments.len())
        && segments.iter().all(|segment| {
            !segment.is_empty() && segment.len() <= 8 && segment.bytes().all(|b| b.is_ascii_digit())
        });
    if valid {
        Ok(value.to_owned())
    } else {
        // Never echo the value: it is renderer-supplied and the
        // error crosses back over IPC and into logs.
        Err("invalid Innertube client version".to_string())
    }
}

/// The injected client version, or `null` when the bridge session has
/// not supplied one yet. The renderer copies this into its
/// `innertubeClientVersion` setting; without it the local backend
/// stays off and the Invidious fallback applies, as in `data.rs`.
#[tauri::command]
fn innertube_client_version(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Option<String>, String> {
    require_renderer(&window)?;
    state
        .innertube_client_version
        .lock()
        .map(|slot| slot.clone())
        .map_err(|e| e.to_string())
}

/// Script that publishes the version to one renderer as
/// `window.innertubeClientVersion` (the setting name the web crate
/// resolves) and announces it as an `innertube-client-version`
/// `CustomEvent` for a renderer that loaded before injection. The
/// value goes through JSON quoting, never raw interpolation, and
/// `null` means no session version yet, never an invented one.
fn innertube_injection_script(version: Option<&str>) -> String {
    let value = serde_json::to_string(&version).unwrap_or_else(|_| "null".to_string());
    format!(
        "Object.defineProperty(window,\"innertubeClientVersion\",\
         {{value:{value},configurable:true}});\
         window.dispatchEvent(new CustomEvent(\"innertube-client-version\",\
         {{detail:{value}}}));"
    )
}

/// Script that exposes the shell's vendored bgutils-js asset URLs
/// as `window.OpenTubeXHost.bgutilsUrls` (the renderer half of
/// the mint request; `validate_bgutils_urls` in `po_token.rs`
/// re-checks them) and `window.OpenTubeXHost.sabrUmpRequest`, the
/// hook the player bridge resolves at segment-request time. It only
/// forwards the plain-data request to the shell's `sabr_ump_request`
/// command and returns the raw UMP bytes as a `Uint8Array`; the
/// shell owns the POST, the host allowlist, and the size caps. An
/// already-injected hook wins, and `window.__TAURI__` is resolved
/// at call time because it may not exist when this script runs.
fn ump_host_injection_script() -> &'static str {
    "window.OpenTubeXHost=window.OpenTubeXHost||{};\
     if(!window.OpenTubeXHost.bgutilsUrls){\
     window.OpenTubeXHost.bgutilsUrls=Object.freeze({\
     botguard:'tauri://localhost/bgutils/botguard.js',\
     utils:'tauri://localhost/bgutils/utils.js',\
     webpo:'tauri://localhost/bgutils/webpo.js'});}\
     if(!window.OpenTubeXHost.sabrUmpRequest){\
     window.OpenTubeXHost.sabrUmpRequest=async(request)=>{\
     const invoke=window.__TAURI__?.core?.invoke;\
     if(!invoke)throw new Error('SABR UMP host needs the Tauri shell');\
     const data=await invoke('sabr_ump_request',{request});\
     return data instanceof ArrayBuffer?new Uint8Array(data):Array.isArray(data)?Uint8Array.from(data):data;};}"
}

/// Right-click hook: gathers the same parameters Electron's
/// `FtContextMenu.getContextParameters` sends to the main process
/// and hands them to `context_menu_open`, which pops the native
/// Tauri menu. A renderer menu that already claimed the event
/// (`defaultPrevented`, the card menus) wins, Shift+right-click
/// keeps the webview's own menu, and a plain right-click with no
/// link, selection, editable, or image is left alone. Password
/// selections are never sent, as in the Electron renderer.
fn context_menu_injection_script() -> &'static str {
    r#"if(!window.__opentubexContextMenu){window.__opentubexContextMenu=true;
document.addEventListener('contextmenu',async(event)=>{
if(event.defaultPrevented||event.shiftKey)return;
const target=event.target instanceof Element?event.target:null;
if(!target||target.closest('.contextMenu'))return;
const editable=target.closest('input,textarea,[contenteditable="true"]');
const link=target.closest('a[href]');
const media=target.closest('img,video');
let selection='';
if(editable instanceof HTMLInputElement||editable instanceof HTMLTextAreaElement){
const start=editable.selectionStart??0;selection=editable.value.slice(start,editable.selectionEnd??start);
}else{const sel=window.getSelection();selection=sel&&sel.containsNode(target,true)?sel.toString():'';}
if(editable instanceof HTMLInputElement&&editable.type==='password')selection='';
const isEditable=editable!=null&&!editable.matches(':disabled,[readonly]');
if(!link&&!selection&&!editable&&!(media instanceof HTMLImageElement))return;
const invoke=window.__TAURI__?.core?.invoke;if(!invoke)return;
event.preventDefault();
try{await invoke('context_menu_open',{parameters:{
x:event.clientX,y:event.clientY,pageURL:window.location.href,
linkURL:link?link.href:'',linkText:link?link.textContent.trim():'',
linkTitle:link?(link.title||'').trim():'',
srcURL:media?(media.currentSrc||media.src||''):'',
mediaType:media instanceof HTMLImageElement?'image':media instanceof HTMLVideoElement?'video':'none',
selectionText:selection,isEditable,
editFlags:{canCut:isEditable&&selection.length>0,canCopy:selection.length>0,
canPaste:isEditable,canSelectAll:editable!=null}}});}catch(_){}});}"#
}

/// Everything injected into a renderer: the Innertube client
/// version, the SABR UMP host hook, and the context-menu hook.
fn renderer_injection_script(version: Option<&str>) -> String {
    format!(
        "{}{}{}",
        innertube_injection_script(version),
        ump_host_injection_script(),
        context_menu_injection_script()
    )
}

/// Pushes the version into every open renderer window by `eval`
/// (no capability entry needed, so nothing is widened to
/// accept-all) and as a targeted `innertube-client-version`
/// event per label. Non-renderer windows (the `po-token` mint
/// window, `rumble-challenge`) never get the renderer script:
/// it would hand BotGuard code the SABR host hook and the
/// context-menu hook.
fn inject_innertube_client_version(app: &tauri::AppHandle, version: Option<&str>) {
    use tauri::{Emitter, Manager};
    let script = renderer_injection_script(version);
    for (label, window) in app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| cast_discovery::renderer_window(label))
    {
        let _ = window.eval(script.clone());
        let _ = app.emit_to(label, "innertube-client-version", version);
    }
}

/// Bridge injection point: the session that created the Innertube
/// context (`getContext().client.clientVersion`) stores its version
/// here once, validated, so renderer and proxy read the same value
/// instead of each carrying their own copy. Every open window is
/// injected immediately; windows opened later get it from their
/// initialization script and the page-load hook. Returns the
/// stored value.
#[tauri::command]
fn innertube_set_client_version(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    version: String,
) -> Result<String, String> {
    require_renderer(&window)?;
    let version = validate_client_version(&version)?;
    {
        let mut slot = state
            .innertube_client_version
            .lock()
            .map_err(|e| e.to_string())?;
        *slot = Some(version.clone());
    }
    inject_innertube_client_version(&app, Some(&version));
    Ok(version)
}

/// The only host the Innertube proxy may reach. The renderer never
/// supplies a URL, only an allowlisted endpoint name, so this is not
/// a general-purpose fetch/SSRF surface.
const INNERTUBE_HOST: &str = "youtubei.googleapis.com";
const INNERTUBE_BASE_URL: &str = "https://youtubei.googleapis.com/youtubei/v1";
const MAX_INNERTUBE_REQUEST_BYTES: usize = 256 * 1024;
const MAX_INNERTUBE_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// The allowlisted endpoints, with or without the single leading
/// slash the net crate spells them with. Everything else is
/// rejected, including padded or multi-slash spellings a caller
/// bug would produce; the error never echoes the input back.
fn innertube_endpoint(endpoint: &str) -> Result<&'static str, String> {
    match endpoint {
        "player" | "/player" => Ok("/player"),
        "search" | "/search" => Ok("/search"),
        "browse" | "/browse" => Ok("/browse"),
        "next" | "/next" => Ok("/next"),
        "live_chat/get_live_chat" | "/live_chat/get_live_chat" => Ok("/live_chat/get_live_chat"),
        "live_chat/get_live_chat_replay" | "/live_chat/get_live_chat_replay" => {
            Ok("/live_chat/get_live_chat_replay")
        }
        _ => Err("unsupported Innertube endpoint".to_string()),
    }
}

/// Defense in depth on the constructed URL: https, exactly the
/// allowlisted host (no userinfo, port, suffix lookalike, or
/// fragment), and only the allowlisted endpoint paths under `/youtubei/v1`.
fn validate_innertube_url(url: &str) -> Result<(), String> {
    // Errors never echo the URL: its query carries the session key.
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Innertube URL must be https".to_string())?;
    let (authority, path) = rest
        .split_once('/')
        .ok_or_else(|| "Innertube URL has no path".to_string())?;
    if authority != INNERTUBE_HOST {
        return Err("Innertube host not allowed".to_string());
    }
    let path = path.split(['?', '#']).next().unwrap_or_default();
    if matches!(
        path,
        "youtubei/v1/player"
            | "youtubei/v1/search"
            | "youtubei/v1/browse"
            | "youtubei/v1/next"
            | "youtubei/v1/live_chat/get_live_chat"
            | "youtubei/v1/live_chat/get_live_chat_replay"
    ) {
        Ok(())
    } else {
        Err("Innertube path not allowed".to_string())
    }
}

/// A continuation token worth forwarding: the web crate's live-chat
/// bound (16 KiB, no whitespace or controls an oversized or
/// smuggled token would carry). Real Innertube tokens are opaque
/// base64-style strings and never contain either.
fn valid_innertube_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 16 * 1024
        && !token.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// An optional opaque field (`browseId`, `params`, `visitorData`,
/// `poToken`, `clientName`) worth forwarding: absent is fine, but a
/// present one must be a non-empty string within `max` bytes with
/// no whitespace or controls, the shape the web/net builders emit
/// (net `clean_token` caps tokens at 16 KiB, web caps search
/// `params` at 4096, net caps a client name at 64, and IDs follow
/// the shell's 256-byte `videoId` bound). The error names the
/// field, never echoes its value.
fn validate_innertube_field(value: Option<&Value>, field: &str, max: usize) -> Result<(), String> {
    match value {
        None => Ok(()),
        Some(Value::String(text))
            if !text.is_empty()
                && text.len() <= max
                && !text.chars().any(|c| c.is_whitespace() || c.is_control()) =>
        {
            Ok(())
        }
        Some(_) => Err(format!("invalid Innertube {field}")),
    }
}

/// Per-endpoint body fields, checked before anything is sent so a
/// malformed request fails here instead of upstream: a
/// `continuation` on any endpoint must be a valid token, `/next`
/// needs a usable `videoId` or `continuation` (the live-chat
/// opener sends the former), and the live-chat poll and replay
/// endpoints poll only a valid `continuation`. `/player` and
/// `/search` go through the net crate's own request `validate`
/// (the shell posts the renderer's body directly, so without
/// this it would bypass the checks `Client::player`/`search`
/// run); `/browse` has no net request type, so its `browseId`
/// and `params` are bounded here, as are `/search` `params` and
/// the player attestation fields (`poToken`,
/// `signatureTimestamp`) wherever they ride. Errors name the
/// field, never echo its value.
fn validate_innertube_body(endpoint: &str, body: &Value) -> Result<(), String> {
    let continuation = match body.get("continuation") {
        None => None,
        Some(Value::String(token)) if valid_innertube_token(token) => Some(token),
        Some(_) => return Err("invalid Innertube continuation token".to_string()),
    };
    // Attestation fields are optional, but a present container
    // must carry a usable value: net/web omit an empty PO token
    // or zero timestamp rather than claim attestation the
    // request does not have.
    if let Some(dimensions) = body.get("serviceIntegrityDimensions") {
        match dimensions.get("poToken") {
            Some(po_token) => validate_innertube_field(Some(po_token), "poToken", 16 * 1024)?,
            None => return Err("invalid Innertube poToken".to_string()),
        }
    }
    if let Some(playback) = body.get("playbackContext") {
        let content = playback
            .get("contentPlaybackContext")
            .ok_or_else(|| "invalid Innertube signatureTimestamp".to_string())?;
        if let Some(timestamp) = content.get("signatureTimestamp") {
            if !timestamp.as_u64().is_some_and(|stamp| stamp > 0) {
                return Err("invalid Innertube signatureTimestamp".to_string());
            }
        }
    }
    match endpoint {
        "/next" => {
            let video_id_ok = match body.get("videoId") {
                None => false,
                Some(Value::String(id))
                    if !id.is_empty()
                        && id.len() <= 256
                        && !id.chars().any(|c| c.is_whitespace() || c.is_control()) =>
                {
                    true
                }
                Some(_) => return Err("invalid Innertube videoId".to_string()),
            };
            if video_id_ok || continuation.is_some() {
                Ok(())
            } else {
                Err("Innertube next body needs videoId or continuation".to_string())
            }
        }
        "/live_chat/get_live_chat" | "/live_chat/get_live_chat_replay"
            if continuation.is_none() =>
        {
            Err("Innertube live chat body needs a continuation token".to_string())
        }
        "/player" => match body.get("videoId") {
            Some(Value::String(id)) => PlayerRequest::new(id.clone())
                .validate()
                .map_err(|e| e.to_string()),
            _ => Err("invalid Innertube videoId".to_string()),
        },
        "/browse" => {
            validate_innertube_field(body.get("browseId"), "browseId", 256)?;
            validate_innertube_field(body.get("params"), "params", 4096)?;
            // A continuation page carries only the token, like
            // `/next`; a first page must name its destination.
            if body.get("browseId").is_some() || continuation.is_some() {
                Ok(())
            } else {
                Err("Innertube browse body needs browseId or continuation".to_string())
            }
        }
        "/search" => {
            validate_innertube_field(body.get("params"), "params", 4096)?;
            let query = match body.get("query") {
                None => "",
                Some(Value::String(query)) => query,
                Some(_) => return Err("invalid Innertube query".to_string()),
            };
            // No continuation is passed on purpose: the shell
            // forwards the body as built, so a `query` beside a
            // continuation is still sent (unlike the net body
            // builder, which drops it) and stays capped.
            SearchRequest {
                query: query.to_owned(),
                params: None,
                continuation: None,
            }
            .validate()
            .map_err(|e| e.to_string())
        }
        _ => Ok(()),
    }
}

/// Session API keys are opaque `[A-Za-z0-9_-]`; anything else would
/// break out of the `key` query parameter the net crate builds.
fn validate_api_key(api_key: Option<String>) -> Result<Option<String>, String> {
    match api_key {
        None => Ok(None),
        Some(key) if key.trim().is_empty() => Ok(None),
        Some(key)
            if key.len() <= 128
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
        {
            Ok(Some(key))
        }
        Some(_) => Err("invalid Innertube API key".to_string()),
    }
}

/// Stamps the shell's client version into the request body (the net
/// transport derives the `X-Youtube-Client-Version` header from the
/// same field, so body and header cannot disagree). Without an
/// injected version the body's own version must at least be
/// well-formed; a request with no version at all is rejected rather
/// than sent to fail upstream.
fn stamp_client_version(body: &mut Value, injected: Option<&str>) -> Result<(), String> {
    let client = body
        .get_mut("context")
        .and_then(|context| context.get_mut("client"))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "Innertube body needs context.client".to_string())?;
    match injected {
        Some(version) => {
            client.insert(
                "clientVersion".to_string(),
                Value::String(version.to_owned()),
            );
            Ok(())
        }
        None => match client.get("clientVersion").and_then(Value::as_str) {
            // Write the validated (trimmed) version back: a padded
            // body version would pass validation here, then the net
            // transport would silently drop it as a header token
            // while the body kept the padding.
            Some(version) => {
                let version = validate_client_version(version)?;
                client.insert("clientVersion".to_string(), Value::String(version));
                Ok(())
            }
            None => Err("no Innertube client version injected and body carries none".to_string()),
        },
    }
}

/// The net crate's context check on the stamped body, run right
/// before `post_json`: the shell posts the renderer's body
/// directly, so this is what bounds `hl`/`gl` (and re-checks the
/// stamped `clientVersion`) the way `Client::player`/`search`
/// would. Every body the web crate builds carries string
/// `hl`/`gl`; a missing or non-string one fails as missing.
/// `clientName` rides as sent (names past the net enum, e.g.
/// `WEB_REMIX`, stay allowed) within the net crate's 64-byte
/// client-name bound and token charset, and `visitorData`
/// within its 16 KiB token bound, so the kind here is a
/// placeholder `validate` does not read. The error names the
/// field only.
fn validate_innertube_context(body: &Value) -> Result<(), String> {
    let client = body
        .get("context")
        .and_then(|context| context.get("client"));
    validate_innertube_field(
        client.and_then(|client| client.get("visitorData")),
        "visitorData",
        16 * 1024,
    )?;
    validate_innertube_field(
        client.and_then(|client| client.get("clientName")),
        "clientName",
        64,
    )?;
    if let Some(name) = client
        .and_then(|client| client.get("clientName"))
        .and_then(Value::as_str)
    {
        if !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err("invalid Innertube clientName".to_string());
        }
    }
    let field = |name: &str| {
        client
            .and_then(|client| client.get(name))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    ClientContext {
        client: ClientKind::Web,
        client_version: field("clientVersion"),
        hl: field("hl"),
        gl: field("gl"),
        visitor_data: None,
    }
    .validate()
    .map_err(|e| e.to_string())
}

/// Bounds the response before the net transport parses it as JSON.
/// The inner ureq transport still reads the body into memory first;
/// this caps what is parsed and handed to the renderer.
struct LimitedTransport(UreqTransport);

impl HttpTransport for LimitedTransport {
    fn send(
        &self,
        request: &opentubex_net::http::Request,
    ) -> Result<opentubex_net::http::Response, opentubex_net::http::Error> {
        validate_innertube_url(&request.url).map_err(opentubex_net::http::Error::Network)?;
        let response = self.0.send(request)?;
        if response.body.len() > MAX_INNERTUBE_RESPONSE_BYTES {
            return Err(opentubex_net::http::Error::Network(format!(
                "Innertube response over {MAX_INNERTUBE_RESPONSE_BYTES} bytes"
            )));
        }
        Ok(response)
    }
}

/// CORS-free Innertube POST for the renderer: `endpoint` is one of
/// the allowlisted names (`player`, `search`, `browse`, `next`,
/// `live_chat/get_live_chat`, `live_chat/get_live_chat_replay`),
/// `body` the JSON the web crate built
/// (`innertube_player_request`/`innertube_search_request` and
/// the live-chat planner), and the
/// raw Innertube JSON comes back for the same crate to fold. The
/// shell owns the host, the client version stamp, and the size caps;
/// decipher, PO token, and SABR stay bridge work.
#[tauri::command]
async fn innertube_fetch(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    endpoint: String,
    body: Value,
    api_key: Option<String>,
) -> Result<Value, String> {
    require_renderer(&window)?;
    let endpoint = innertube_endpoint(&endpoint)?;
    let api_key = validate_api_key(api_key)?;
    if !body.is_object() {
        return Err("Innertube body must be a JSON object".to_string());
    }
    if body.to_string().len() > MAX_INNERTUBE_REQUEST_BYTES {
        return Err(format!(
            "Innertube request over {MAX_INNERTUBE_REQUEST_BYTES} bytes"
        ));
    }
    validate_innertube_body(endpoint, &body)?;
    validate_innertube_url(&format!("{INNERTUBE_BASE_URL}{endpoint}"))?;
    let injected = state
        .innertube_client_version
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut body = body;
        stamp_client_version(&mut body, injected.as_deref())?;
        validate_innertube_context(&body)?;
        let transport = InnertubeHttpTransport::new(LimitedTransport(UreqTransport::new()))
            .base_url(INNERTUBE_BASE_URL)
            .api_key(api_key)
            .timeout(Some(Duration::from_secs(30)));
        transport
            .post_json(endpoint, &body)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Caps for one SABR UMP exchange. The request JSON carries the
/// session inputs (PO token, ustreamer config) and nothing large;
/// one UMP answer carries one wanted segment (plus any the server
/// sends ahead), so it is capped well under the net crate's
/// 128 MiB protocol budget before it crosses IPC as an ArrayBuffer.
const MAX_SABR_REQUEST_JSON_BYTES: usize = 1024 * 1024;
const MAX_SABR_REQUEST_BYTES: usize = 256 * 1024;
const MAX_SABR_RESPONSE_BYTES: usize = 64 * 1024 * 1024;

/// The only hosts a SABR POST may reach: the Innertube host under
/// `/youtubei/`, or a `googlevideo.com` host (the
/// `serverAbrStreamingUrl` and SABR redirect targets) at
/// `/videoplayback`. Https only, no userinfo or port, no suffix
/// lookalike. Errors never echo the URL: its query carries session
/// material.
fn validate_sabr_url(url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "SABR URL must be https".to_string())?;
    let (authority, path) = rest
        .split_once('/')
        .ok_or_else(|| "SABR URL has no path".to_string())?;
    if authority.contains(['@', ':']) {
        return Err("SABR URL authority is not allowed".to_string());
    }
    let host = authority.to_ascii_lowercase();
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let allowed = (host == INNERTUBE_HOST && path.starts_with("youtubei/"))
        || ((host == "googlevideo.com" || host.ends_with(".googlevideo.com"))
            && path == "videoplayback");
    if allowed {
        Ok(())
    } else {
        Err("SABR URL host or path is not allowed".to_string())
    }
}

/// Allowlisted, size-capped SABR transport. Every POST the UMP host
/// makes passes here, the first `serverAbrStreamingUrl` and each
/// SABR redirect target alike, so a redirect answer cannot aim the
/// shell at another host. `UreqTransport` keeps no cookies and the
/// UMP host sends only its fixed protobuf headers, so the POST is
/// anonymous: no account, no cookie, no renderer-supplied header.
struct SabrTransport(UreqTransport);

impl BytesTransport for SabrTransport {
    fn post_bytes(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        timeout: Option<Duration>,
    ) -> Result<BytesResponse, SabrError> {
        validate_sabr_url(url).map_err(SabrError::Protocol)?;
        if body.len() > MAX_SABR_REQUEST_BYTES {
            return Err(SabrError::Protocol(format!(
                "SABR request over {MAX_SABR_REQUEST_BYTES} bytes"
            )));
        }
        self.0
            .post_bytes_capped(url, headers, body, timeout, MAX_SABR_RESPONSE_BYTES)
    }
}

/// Error text safe to hand the renderer: no session URL, no token,
/// and no transport detail that could echo either.
fn sabr_error_text(error: &SabrError) -> String {
    match error {
        SabrError::Network(_) => "SABR network error".to_string(),
        SabrError::Sabr { code, .. } => format!("SABR error code {code}"),
        other => other.to_string(),
    }
}

/// Learns the selected audio/video pair from the segment requests
/// themselves (a bridge request names only the wanted format, plus
/// the fake video an audio-only stream names) and resets the host
/// when the stream URL changes, so formats and session state never
/// leak across videos. A video request that arrives before any
/// audio request still errors in the UMP host naming the missing
/// pair, rather than inventing a format.
fn prepare_ump_host(state: &mut UmpState, request: &UmpHostRequest) {
    if state.url.as_deref() != Some(request.url.as_str()) {
        *state = UmpState::new();
        state.url = Some(request.url.clone());
    }
    match request.stream_kind.as_deref() {
        Some("audio") => {
            state.host.audio_format = Some(request.format.clone());
            if let Some(video) = &request.video_format {
                state.host.video_format = Some(video.clone());
            }
        }
        Some(kind) if kind.contains("caption") => {
            state.host.caption_format = Some(request.format.clone());
        }
        _ => {
            state.host.video_format = Some(request.format.clone());
        }
    }
}

/// One bridge `sabrUmpRequest` call: POST the UMP request the net
/// crate builds from the plain-data bridge request and return the
/// raw UMP answer as an ArrayBuffer for the bridge to extract the
/// wanted segment from. The host lock serializes segment requests,
/// which keeps the session request number ordered; the blocking
/// POST (handshake retries and backoff included) runs off the main
/// thread.
#[tauri::command]
async fn sabr_ump_request(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    request: Value,
) -> Result<tauri::ipc::Response, String> {
    require_renderer(&window)?;
    if !request.is_object() {
        return Err("SABR UMP request must be a JSON object".to_string());
    }
    if request.to_string().len() > MAX_SABR_REQUEST_JSON_BYTES {
        return Err(format!(
            "SABR UMP request over {MAX_SABR_REQUEST_JSON_BYTES} bytes"
        ));
    }
    let parsed = UmpHostRequest::from_bridge_json(&request).map_err(|e| sabr_error_text(&e))?;
    validate_sabr_url(&parsed.url)?;
    let ump = Arc::clone(&state.ump);
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = ump.lock().map_err(|e| e.to_string())?;
        prepare_ump_host(&mut state, &parsed);
        let transport = SabrTransport(UreqTransport::new());
        state
            .host
            .handle(&transport, &request)
            .map(|response| tauri::ipc::Response::new(response.ump))
            .map_err(|e| sabr_error_text(&e))
    })
    .await
    .map_err(|e| e.to_string())?
}

const MAX_ACTIVE_DOWNLOADS: usize = 4;
const MAX_REMEMBERED_DOWNLOADS: usize = 50;

/// Starts downloading `url` into the user's Downloads folder under a
/// sanitized variant of `file_name` (or the URL's last path segment),
/// never overwriting an existing file. Returns the job snapshot;
/// poll `download_list` for progress. Http and https URLs both run;
/// see `native_media`.
#[tauri::command]
fn download_start(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    file_name: Option<String>,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    download_start_inner(app, state, url, file_name)
}

/// The download itself, for the renderer command above and the
/// native context menu (already trusted, no window to gate).
fn download_start_inner(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    file_name: Option<String>,
) -> Result<Value, String> {
    use tauri::Manager;
    // Bound the strings the job remembers and echoes back in
    // every snapshot; signed media URLs fit far under this.
    if url.chars().count() > 16_384
        || file_name
            .as_deref()
            .is_some_and(|name| name.chars().count() > 4_096)
    {
        return Err("download request is too large".to_string());
    }
    let parsed = native_media::parse_http_url(&url)?;
    let dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("cannot find the Downloads folder: {e}"))?;
    let file_name = native_media::sanitize_file_name(file_name.as_deref(), &parsed);
    let job = Arc::new(DownloadJob {
        id: state.next_download_id.fetch_add(1, Ordering::Relaxed) + 1,
        url,
        file_name: file_name.clone(),
        path: Mutex::new(None),
        status: Mutex::new("active".to_string()),
        error: Mutex::new(None),
        bytes: AtomicU64::new(0),
        total: Mutex::new(None),
        cancel: AtomicBool::new(false),
        pause: AtomicBool::new(false),
    });
    {
        let mut downloads = state.downloads.lock().map_err(|e| e.to_string())?;
        if downloads.iter().filter(|job| job.is_active()).count() >= MAX_ACTIVE_DOWNLOADS {
            return Err(format!(
                "too many active downloads (limit {MAX_ACTIVE_DOWNLOADS})"
            ));
        }
        downloads.push(Arc::clone(&job));
        while downloads.len() > MAX_REMEMBERED_DOWNLOADS {
            match downloads.iter().position(|job| !job.is_active()) {
                Some(index) => {
                    downloads.remove(index);
                }
                None => break,
            }
        }
    }
    let snapshot = job.snapshot();
    let worker = Arc::clone(&job);
    let notify_app = app.clone();
    // Builder::spawn reports an OS spawn failure instead of
    // panicking like thread::spawn: the job is already in the
    // remembered list as active, so a panic here would leave
    // a phantom active download holding a slot forever.
    let spawned = std::thread::Builder::new().spawn(move || {
        let progress_job = Arc::clone(&worker);
        let mut progress = move |bytes: u64, total: Option<u64>| {
            // Pausing blocks here, between chunks: the socket is
            // not read, so TCP backpressure holds the sender and
            // the partial file stays as-is until resume. Cancel
            // breaks the wait; the stream loop then reports it.
            while progress_job.pause.load(Ordering::Relaxed)
                && !progress_job.cancel.load(Ordering::Relaxed)
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            progress_job.bytes.store(bytes, Ordering::Relaxed);
            if let Ok(mut slot) = progress_job.total.lock() {
                *slot = total;
            }
        };
        let result = native_media::download_http(
            &worker.url,
            &dir,
            &file_name,
            &worker.cancel,
            &mut progress,
        );
        let (status, error) = match result {
            Ok(downloaded) => {
                worker.bytes.store(downloaded.bytes, Ordering::Relaxed);
                if let Ok(mut path) = worker.path.lock() {
                    *path = Some(downloaded.path.display().to_string());
                }
                ("done", None)
            }
            Err(error) if error == "cancelled" => ("cancelled", None),
            Err(error) => ("error", Some(error)),
        };
        worker.pause.store(false, Ordering::Relaxed);
        if let Ok(mut slot) = worker.error.lock() {
            *slot = error;
        }
        if let Ok(mut slot) = worker.status.lock() {
            *slot = status.to_string();
        }
        if should_notify_download(status) {
            notify_download_finished(&notify_app, &worker);
        }
    });
    if let Err(error) = spawned {
        // No worker will ever settle this job: mark it error
        // (so it stops counting as active even if the list
        // lock is poisoned) and drop it from the list.
        if let Ok(mut slot) = job.error.lock() {
            *slot = Some(format!("cannot start download thread: {error}"));
        }
        if let Ok(mut slot) = job.status.lock() {
            *slot = "error".to_string();
        }
        if let Ok(mut downloads) = state.downloads.lock() {
            downloads.retain(|remembered| remembered.id != job.id);
        }
        return Err(format!("cannot start download thread: {error}"));
    }
    Ok(snapshot)
}

/// Snapshots of remembered downloads, oldest first.
#[tauri::command]
fn download_list(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Value>, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let downloads = state.downloads.lock().map_err(|e| e.to_string())?;
    Ok(downloads.iter().map(|job| job.snapshot()).collect())
}

/// Asks an active download to stop; its partial file is removed.
/// Returns whether a running download was found.
#[tauri::command]
fn download_cancel(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    id: u64,
) -> Result<bool, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let downloads = state.downloads.lock().map_err(|e| e.to_string())?;
    match downloads.iter().find(|job| job.id == id && job.is_active()) {
        Some(job) => {
            job.cancel.store(true, Ordering::Relaxed);
            // Wake a paused worker blocked in the progress hook so
            // the cancel lands now, not on the next chunk.
            job.pause.store(false, Ordering::Relaxed);
            Ok(true)
        }
        None => Ok(false),
    }
}

fn find_download(state: &AppState, id: u64) -> Result<Arc<DownloadJob>, String> {
    if id == 0 {
        return Err("download id must be a positive integer".to_string());
    }
    let downloads = state.downloads.lock().map_err(|e| e.to_string())?;
    downloads
        .iter()
        .find(|job| job.id == id)
        .cloned()
        .ok_or_else(|| format!("unknown download id {id}"))
}

/// Pauses an active download between chunks; the partial file and
/// connection are held, so `download_resume` continues the same
/// transfer. Unknown ids and downloads that are not active are
/// errors, never pretend successes. Returns the job snapshot.
#[tauri::command]
fn download_pause(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    id: u64,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let job = find_download(&state, id)?;
    let mut status = job.status.lock().map_err(|e| e.to_string())?;
    if *status != "active" {
        return Err(format!("cannot pause a download with status {status}"));
    }
    job.pause.store(true, Ordering::Relaxed);
    *status = "paused".to_string();
    drop(status);
    Ok(job.snapshot())
}

/// Resumes a paused download. Unknown ids and downloads that are
/// not paused are errors. Returns the job snapshot.
#[tauri::command]
fn download_resume(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    id: u64,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let job = find_download(&state, id)?;
    let mut status = job.status.lock().map_err(|e| e.to_string())?;
    if *status != "paused" {
        return Err(format!("cannot resume a download with status {status}"));
    }
    *status = "active".to_string();
    job.pause.store(false, Ordering::Relaxed);
    drop(status);
    Ok(job.snapshot())
}

/// Removes a finished, failed, or cancelled download from the
/// remembered list and returns its last snapshot. An active or
/// paused download must be cancelled first. The downloaded file
/// is kept unless `delete_file` is true; a cancelled or failed
/// download has no file, so deleting is already satisfied and
/// the entry is still removed (the renderer always sends
/// `deleteFile: true`).
#[tauri::command]
fn download_remove(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    id: u64,
    delete_file: Option<bool>,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    if id == 0 {
        return Err("download id must be a positive integer".to_string());
    }
    let mut downloads = state.downloads.lock().map_err(|e| e.to_string())?;
    let index = downloads
        .iter()
        .position(|job| job.id == id)
        .ok_or_else(|| format!("unknown download id {id}"))?;
    let job = Arc::clone(&downloads[index]);
    if job.is_active() {
        return Err(format!(
            "cannot remove a download with status {}; cancel it first",
            job.status()
        ));
    }
    if delete_file.unwrap_or(false) {
        let path = job.path.lock().map_err(|e| e.to_string())?.clone();
        if let Some(path) = path {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("cannot delete {path}: {error}")),
            }
        }
    }
    downloads.remove(index);
    Ok(job.snapshot())
}

/// Discovers DLNA MediaRenderer devices on the local network (SSDP,
/// about 2.5 seconds) and remembers them for `cast_start`. Returns
/// `[{id, name, address}]`; an empty list means nothing answered,
/// which is reported as-is.
#[tauri::command]
async fn cast_discover(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Value>, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".into());
    }
    let cast_devices = Arc::clone(&state.cast_devices);
    let selected_cast_device = Arc::clone(&state.selected_cast_device);
    let active_cast = Arc::clone(&state.active_cast);
    // One discovery round at a time, like the mDNS browse in
    // `cast_discovery`: each round sends an SSDP search and
    // fetches up to 32 device descriptions, so overlapping
    // rounds multiply LAN traffic and description fetches for
    // the same picker list. The guard rides into the blocking
    // thread, so it is held until the round really ends.
    let Some(guard) = DlnaDiscoveryGuard::try_acquire() else {
        return Err("cast discovery already in progress".to_string());
    };
    let devices = tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        discover_dlna_devices()
    })
    .await
    .map_err(|e| e.to_string())??;
    let list = devices
        .iter()
        .map(|device| {
            serde_json::json!({
                "id": device.id,
                "name": device.name,
                "address": device.address,
            })
        })
        .collect();
    // Replace, never accumulate: a device seen once keeps its
    // address in the map otherwise, and after DHCP reassigns that
    // address `cast_start` would trust (and the proxy would allow)
    // whatever host now holds it. The starting/active cast's device
    // entry is kept as-is, overriding this round's sighting, so
    // `cast_stop` reaches the exact host `cast_start` sent Play to
    // even if it missed this round or its address moved since.
    // The device comes from the slot itself, not the map: a
    // poisoned lock or a map entry already dropped by an
    // earlier round must not lose it here.
    let active_device = match &*cast_lock(&active_cast) {
        Some(CastSlot::Starting { device, .. }) | Some(CastSlot::Active { device, .. }) => {
            Some(device.clone())
        }
        None => None,
    };
    let mut known = cast_lock(&cast_devices);
    *known = devices
        .into_iter()
        .map(|device| (device.id.clone(), device))
        .collect();
    if let Some(device) = active_device {
        known.insert(device.id.clone(), device);
    }
    // A selection that vanished this round is cleared, so a later
    // cast_start cannot aim at a device that is gone.
    {
        let mut selected = cast_lock(&selected_cast_device);
        if selected.as_ref().is_some_and(|id| !known.contains_key(id)) {
            *selected = None;
        }
    }
    Ok(list)
}

/// The one running DLNA discovery round; see `cast_discover`.
struct DlnaDiscoveryGuard(&'static AtomicBool);

impl DlnaDiscoveryGuard {
    fn try_acquire() -> Option<Self> {
        static RUNNING: AtomicBool = AtomicBool::new(false);
        RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(&RUNNING))
    }
}

impl Drop for DlnaDiscoveryGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn discover_dlna_devices() -> Result<Vec<DlnaDevice>, String> {
    let socket =
        UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("cannot open a discovery socket: {e}"))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|e| e.to_string())?;
    socket
        .send_to(
            native_media::msearch_request().as_bytes(),
            "239.255.255.250:1900",
        )
        .map_err(|e| format!("cannot send the discovery search: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(2500);
    let mut locations: HashMap<String, String> = HashMap::new();
    let mut buffer = [0u8; 8192];
    while Instant::now() < deadline {
        match socket.recv_from(&mut buffer) {
            Ok((read, sender)) => {
                let message = String::from_utf8_lossy(&buffer[..read]);
                let sender_ip = sender.ip().to_string();
                if let Some(location) = native_media::parse_ssdp_location(&message, &sender_ip) {
                    // Each location costs a description fetch below,
                    // so a LAN flood of replies must not queue an
                    // unbounded number of them.
                    if locations.len() < 32 {
                        locations.entry(location).or_insert(sender_ip);
                    }
                }
            }
            // Read timeouts just mean no reply yet; other errors end
            // discovery with whatever was found.
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
    // Fetch the descriptions in parallel under one short
    // budget each: sequentially, 32 locations that accept and
    // then trickle (or never answer) held discovery for the
    // generic 60-second read timeout apiece. Parallel with a
    // 3-second whole-exchange budget, the fetch phase costs
    // about one budget however many locations answered.
    let locations: Vec<(String, String)> = locations.into_iter().collect();
    let mut devices = native_media::fetch_dlna_devices(&locations)?;
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(devices)
}

/// Selects a discovered device as the cast target, or clears the
/// selection when `device_id` is `null`. An empty id or a device
/// `cast_discover` has not seen is an error. Returns
/// `{deviceId, deviceName}`, both `null` after clearing. A later
/// `cast_start` with an empty `device_id` uses this selection.
#[tauri::command]
fn cast_select_device(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    device_id: Option<String>,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let Some(device_id) = device_id else {
        *cast_lock(&state.selected_cast_device) = None;
        return Ok(serde_json::json!({"deviceId": null, "deviceName": null}));
    };
    let device_id = device_id.trim().to_string();
    if device_id.is_empty() {
        return Err("device_id must not be empty; pass null to clear the selection".to_string());
    }
    let device = {
        let known = cast_lock(&state.cast_devices);
        known.get(&device_id).cloned().ok_or_else(|| {
            "casting device is not discovered or no longer connected; \
             run cast_discover first"
                .to_string()
        })?
    };
    *cast_lock(&state.selected_cast_device) = Some(device.id.clone());
    Ok(serde_json::json!({
        "deviceId": device.id,
        "deviceName": device.name,
    }))
}

/// Starts casting `media_url` to a device found by `cast_discover`,
/// or to the `cast_select_device` selection when `device_id` is
/// empty. An unknown device is an error, never a pretend success. The media
/// is served to the device through the local proxy in `native_media`
/// (token path, device address only, GET/HEAD/Range forwarded to
/// `media_url`). Split video/audio streams (`audio_url` plus the
/// two MIME types) are muxed through FFmpeg when one is on `PATH`;
/// without it the start is rejected rather than casting silent
/// video. A failed start stops the proxy and frees the slot.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn cast_start(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    device_id: String,
    media_url: String,
    title: String,
    audio_url: Option<String>,
    media_mime: Option<String>,
    audio_mime: Option<String>,
    start_seconds: Option<f64>,
    duration_seconds: Option<f64>,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".into());
    }
    let cast_devices = Arc::clone(&state.cast_devices);
    let active_cast = Arc::clone(&state.active_cast);
    if media_url.chars().count() > 16_384
        || audio_url
            .as_deref()
            .is_some_and(|url| url.chars().count() > 16_384)
    {
        return Err("cast media URL is too long".to_string());
    }
    native_media::parse_http_url(&media_url)?;
    if let Some(audio_url) = &audio_url {
        native_media::parse_http_url(audio_url)?;
    }
    if title.chars().count() > 500 || title.chars().any(char::is_control) {
        return Err("title is too long".to_string());
    }
    // The MIME strings are split and lowercased by the mux
    // planner; a real type with codecs fits far under this.
    if media_mime
        .as_deref()
        .is_some_and(|mime| mime.chars().count() > 256)
        || audio_mime
            .as_deref()
            .is_some_and(|mime| mime.chars().count() > 256)
    {
        return Err("cast media type is too long".to_string());
    }
    let device_id = device_id.trim().to_string();
    let device_id = if device_id.is_empty() {
        cast_lock(&state.selected_cast_device)
            .clone()
            .ok_or_else(|| {
                "no casting device selected; run cast_discover and \
                 cast_select_device first, or pass a device_id"
                    .to_string()
            })?
    } else {
        device_id
    };
    let device = {
        let known = cast_lock(&cast_devices);
        known.get(&device_id).cloned().ok_or_else(|| {
            "casting device is not discovered or no longer connected; \
             run cast_discover first"
                .to_string()
        })?
    };
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut active = cast_lock(&active_cast);
        if active.is_some() {
            return Err("already casting; stop the current cast first".to_string());
        }
        *active = Some(CastSlot::Starting {
            device: device.clone(),
            cancel: Arc::clone(&cancel),
        });
    }
    let started = start_cast(
        &device,
        &media_url,
        media_mime.as_deref().unwrap_or("video/mp4"),
        audio_url.as_deref(),
        audio_mime.as_deref().unwrap_or("audio/mp4"),
        start_seconds.unwrap_or(0.0),
        duration_seconds.unwrap_or(0.0),
        &title,
        &cancel,
    )
    .await;
    match started {
        Ok(proxy) if cancel.load(Ordering::Relaxed) => {
            // A stop landed after the last in-start check but
            // before the slot could become Active. The slot
            // stays Starting while Stop runs, so the waiting
            // stop (and any new start) cannot race it; then
            // the slot frees and this start reports cancelled.
            proxy.stop();
            let stop_device = device.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                avtransport(&stop_device, "Stop", &[("InstanceID", "0")])
            })
            .await;
            *cast_lock(&active_cast) = None;
            let _ = tray::cast_power_save_sync(&app, tray::DLNA_CAST_POWER_SAVE_HOLDER, false);
            Err("cast start cancelled".to_string())
        }
        Ok(proxy) => {
            let mut active = cast_lock(&active_cast);
            *active = Some(CastSlot::Active {
                device: device.clone(),
                proxy,
            });
            drop(active);
            let _ = tray::cast_power_save_sync(&app, tray::DLNA_CAST_POWER_SAVE_HOLDER, true);
            Ok(serde_json::json!({
                "deviceId": device.id,
                "deviceName": device.name,
            }))
        }
        Err(error) => {
            *cast_lock(&active_cast) = None;
            let _ = tray::cast_power_save_sync(&app, tray::DLNA_CAST_POWER_SAVE_HOLDER, false);
            Err(error)
        }
    }
}

/// Starts the media proxy, then SetAVTransportURI and Play against
/// the proxy URL. Any failure stops the proxy; a Play failure also
/// sends Stop, since the device already holds the URI.
#[allow(clippy::too_many_arguments)]
async fn start_cast(
    device: &DlnaDevice,
    media_url: &str,
    media_mime: &str,
    audio_url: Option<&str>,
    audio_mime: &str,
    start_seconds: f64,
    duration_seconds: f64,
    title: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<CastMediaProxy, String> {
    let proxy = native_media::start_cast_media_proxy(
        Some(CastStream {
            url: media_url,
            mime_type: media_mime,
        }),
        audio_url.map(|url| CastStream {
            url,
            mime_type: audio_mime,
        }),
        &device.address,
        Some(std::path::Path::new("ffmpeg")),
        start_seconds,
        duration_seconds,
    )?;
    let proxy_url = proxy.url.clone();
    let cast_device = device.clone();
    let title = title.to_string();
    // Share the caller's flag, not a snapshot of it: a stop
    // during the SOAP actions must be seen between them.
    let cancel = Arc::clone(cancel);
    let result = tauri::async_runtime::spawn_blocking(move || {
        if cancel.load(Ordering::Relaxed) {
            return Err("cast start cancelled".to_string());
        }
        let metadata = native_media::dlna_metadata(&title, &proxy_url);
        avtransport(
            &cast_device,
            "SetAVTransportURI",
            &[
                ("InstanceID", "0"),
                ("CurrentURI", &proxy_url),
                ("CurrentURIMetaData", &metadata),
            ],
        )?;
        // From here the device holds the URI, so a cancelled
        // start sends Stop itself instead of leaving the
        // device pointed at a proxy that is about to die.
        if cancel.load(Ordering::Relaxed) {
            let _ = avtransport(&cast_device, "Stop", &[("InstanceID", "0")]);
            return Err("cast start cancelled".to_string());
        }
        if let Err(error) =
            avtransport(&cast_device, "Play", &[("InstanceID", "0"), ("Speed", "1")])
        {
            let _ = avtransport(&cast_device, "Stop", &[("InstanceID", "0")]);
            return Err(error);
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = avtransport(&cast_device, "Stop", &[("InstanceID", "0")]);
            return Err("cast start cancelled".to_string());
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| e.to_string())?;
    match result {
        Ok(()) => Ok(proxy),
        Err(error) => {
            proxy.stop();
            Err(error)
        }
    }
}

/// Stops the active cast and its media proxy. With no active cast
/// this is an error, not a pretend success. The proxy stops first
/// (like the Electron shell), so the slot is freed even when the
/// device does not answer Stop; that failure is still reported.
#[tauri::command]
async fn cast_stop(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    if !cast_discovery::renderer_window(window.label()) {
        return Err("unknown window".into());
    }
    let active_cast = Arc::clone(&state.active_cast);
    // A stop during Starting cancels the start and waits for
    // it to unwind (its SOAP actions are budget-bounded, so
    // this ends): the start sends Stop itself once the device
    // holds the URI, then frees the slot. If the start wins
    // the race and becomes Active first, fall through to the
    // normal stop below.
    loop {
        let starting = {
            let active = cast_lock(&active_cast);
            match &*active {
                Some(CastSlot::Starting { device, cancel }) => {
                    cancel.store(true, Ordering::Relaxed);
                    Some(device.clone())
                }
                _ => None,
            }
        };
        let Some(device) = starting else { break };
        let wait_cast = Arc::clone(&active_cast);
        let settled = tauri::async_runtime::spawn_blocking(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                if !matches!(&*cast_lock(&wait_cast), Some(CastSlot::Starting { .. })) {
                    return true;
                }
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        })
        .await
        .map_err(|e| e.to_string())?;
        if !settled {
            return Err(
                "cast is still starting; the stop was recorded and takes effect as it unwinds"
                    .to_string(),
            );
        }
        let still_active = {
            let active = cast_lock(&active_cast);
            // Only this start becoming Active falls through;
            // a different cast that somehow started since is
            // not this stop's to kill.
            matches!(
                &*active,
                Some(CastSlot::Active { device: active_device, .. })
                    if active_device.id == device.id
            )
        };
        if !still_active {
            let _ = tray::cast_power_save_sync(&app, tray::DLNA_CAST_POWER_SAVE_HOLDER, false);
            return Ok(serde_json::json!({
                "deviceId": device.id,
                "deviceName": device.name,
            }));
        }
    }
    let slot = {
        let mut active = cast_lock(&active_cast);
        match &*active {
            None => {
                drop(active);
                let _ = tray::cast_power_save_sync(&app, tray::DLNA_CAST_POWER_SAVE_HOLDER, false);
                return Err("no active cast to stop".to_string());
            }
            Some(CastSlot::Starting { .. }) => {
                return Err("cast is still starting; try again in a moment".to_string())
            }
            Some(CastSlot::Active { .. }) => active.take(),
        }
    };
    // The device rides in the slot, so Stop is sent to the
    // exact host Play went to even if discovery has since
    // dropped its map entry; a missing entry no longer
    // strands the device playing after the proxy stopped.
    let Some(CastSlot::Active { device, proxy }) = slot else {
        return Err("no active cast to stop".to_string());
    };
    proxy.stop();
    let _ = tray::cast_power_save_sync(&app, tray::DLNA_CAST_POWER_SAVE_HOLDER, false);
    let stop_device = device.clone();
    tauri::async_runtime::spawn_blocking(move || {
        avtransport(&stop_device, "Stop", &[("InstanceID", "0")])
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(serde_json::json!({
        "deviceId": device.id,
        "deviceName": device.name,
    }))
}

fn avtransport(device: &DlnaDevice, action: &str, fields: &[(&str, &str)]) -> Result<(), String> {
    let body = native_media::avtransport_body(&device.service_type, action, fields);
    let soap_action = format!("\"{}#{action}\"", device.service_type);
    // One SOAP action, one short whole-exchange budget: a
    // device that accepts and trickles must not hold a start
    // or stop for the generic 60-second read timeout.
    let (status, _) = native_media::http_request_timeout(
        "POST",
        &device.control_url,
        &[
            ("Content-Type", "text/xml; charset=\"utf-8\""),
            ("SOAPACTION", &soap_action),
        ],
        Some(body.as_bytes()),
        256_000,
        Duration::from_secs(5),
    )?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("{action} failed with HTTP {status}"))
    }
}

// Desktop shell integration, audited against the Electron main
// process (`src/main/index.js`, `tray.js`, `notifications.js`,
// `windowState.js`):
//
// - Window geometry (bounds + maximized, off-screen fallback when a
//   monitor was disconnected) is persisted and restored below.
//   The tab list is renderer-owned and persisted through the
//   `tab_session_*` commands further down.
// - Single instance with second-launch focus and argument handoff
//   runs over a loopback socket below, so no plugin dependency is
//   needed. The official `tauri-plugin-single-instance` (and
//   `tauri-plugin-window-state`) would replace both, but adding
//   them means editing `Cargo.toml`.
// - A finished download emits `download-finished` and requests
//   user attention when the window is unfocused. A system
//   notification needs `tauri-plugin-notification` in
//   `Cargo.toml`; the Electron shell records finished downloads
//   in its notification history instead of only toasting.
// - Tray (Show/Hide/Quit) is wired in `tray.rs` from `setup`
//   below; `useTrayIcon`/`hideToTrayOnClose`/
//   `hideToTrayOnMinimize` are read from the settings datastore
//   at startup and applied on every settings write, so closing
//   hides only when the user chose it (Electron default false).

/// Persisted main-window geometry, in physical pixels. The Electron
/// shell stores DIP bounds; physical pixels keep the save/restore
/// pair consistent without scale-factor conversion, at the cost of
/// a different logical size if the display scale changes between
/// runs.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowState {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

/// Smallest window the Electron shell allows (`minWidth`/`minHeight`
/// in `createWindow`); anything smaller in the file is corrupt or
/// from a minimized window and is rejected, not restored.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MIN_WINDOW_WIDTH: u32 = 340;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MIN_WINDOW_HEIGHT: u32 = 380;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn parse_window_state(value: &Value) -> Option<WindowState> {
    let x = value.get("x")?.as_i64()?;
    let y = value.get("y")?.as_i64()?;
    let width = value.get("width")?.as_u64()?;
    let height = value.get("height")?.as_u64()?;
    if !(-32768..=32768).contains(&x) || !(-32768..=32768).contains(&y) {
        return None;
    }
    if !(u64::from(MIN_WINDOW_WIDTH)..=32768).contains(&width)
        || !(u64::from(MIN_WINDOW_HEIGHT)..=32768).contains(&height)
    {
        return None;
    }
    Some(WindowState {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
        maximized: value
            .get("maximized")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn window_state_json(state: &WindowState) -> Value {
    serde_json::json!({
        "x": state.x,
        "y": state.y,
        "width": state.width,
        "height": state.height,
        "maximized": state.maximized,
    })
}

/// Same test as the Electron `boundsOnVisibleDisplay`: the bounds
/// must not lie strictly outside every connected display, so a
/// window saved on a since-disconnected monitor falls back to the
/// default position instead of opening off-screen. Monitors are
/// `(x, y, width, height)` in physical pixels.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn window_state_on_visible_display(state: &WindowState, monitors: &[(i32, i32, u32, u32)]) -> bool {
    let (x, y) = (i64::from(state.x), i64::from(state.y));
    let (width, height) = (i64::from(state.width), i64::from(state.height));
    monitors.iter().any(|&(mx, my, mw, mh)| {
        let (mx, my) = (i64::from(mx), i64::from(my));
        let (mw, mh) = (i64::from(mw), i64::from(mh));
        !(x > mx + mw || x + width < mx || y > my + mh || y + height < my)
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn window_state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("window-state.json")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn load_window_state(data_dir: &Path) -> Option<WindowState> {
    let text = std::fs::read_to_string(window_state_path(data_dir)).ok()?;
    parse_window_state(&serde_json::from_str(&text).ok()?)
}

/// Best-effort save, throttled for move/resize storms and forced on
/// close. Minimized and fullscreen geometry is never saved (the
/// Electron shell likewise keeps normal bounds and drops HTML
/// fullscreen); a maximized window keeps its last normal bounds
/// and only flips the flag.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn save_window_state(
    window: &tauri::Window,
    data_dir: &Path,
    force: bool,
    last_save: &Mutex<Option<Instant>>,
) {
    if !force {
        let Ok(mut last) = last_save.lock() else {
            return;
        };
        if last.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            return;
        }
        *last = Some(Instant::now());
    }
    if window.is_minimized().unwrap_or(true) || window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let Ok(position) = window.inner_position() else {
        return;
    };
    let Ok(size) = window.inner_size() else {
        return;
    };
    let current = WindowState {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: window.is_maximized().unwrap_or(false),
    };
    let state = if current.maximized {
        match load_window_state(data_dir) {
            Some(previous) => WindowState {
                maximized: true,
                ..previous
            },
            None => current,
        }
    } else {
        current
    };
    if parse_window_state(&window_state_json(&state)).is_none() {
        return;
    }
    // Write-then-rename so a crash mid-write cannot leave a torn
    // file; a failed save only loses geometry, never the session.
    let path = window_state_path(data_dir);
    let tmp = data_dir.join("window-state.json.tmp");
    if std::fs::write(&tmp, window_state_json(&state).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// Applies saved geometry in `setup`, while the main window is
/// still hidden (see `build_main_window`), so the default size
/// never flashes. Bounds that no longer intersect a display are
/// skipped, but a saved maximized flag still applies, like the
/// Electron shell.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn restore_window_state(window: &tauri::WebviewWindow, data_dir: &Path) {
    let Some(state) = load_window_state(data_dir) else {
        return;
    };
    let monitors: Vec<(i32, i32, u32, u32)> = window
        .available_monitors()
        .map(|monitors| {
            monitors
                .iter()
                .map(|monitor| {
                    (
                        monitor.position().x,
                        monitor.position().y,
                        monitor.size().width,
                        monitor.size().height,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if window_state_on_visible_display(&state, &monitors) {
        let _ = window.set_size(tauri::PhysicalSize::new(state.width, state.height));
        let _ = window.set_position(tauri::PhysicalPosition::new(state.x, state.y));
    }
    if state.maximized {
        let _ = window.maximize();
    }
}

/// Loopback address the first instance listens on. A fixed port is
/// the price of doing this without the single-instance plugin; the
/// handshake magic below keeps a foreign service on the port from
/// being mistaken for this app.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SINGLE_INSTANCE_ADDR: &str = "127.0.0.1:47821";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SINGLE_INSTANCE_MAGIC: &str = "OPENTUBEX/1";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_SECOND_INSTANCE_LINE: usize = 16_384;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_SECOND_INSTANCE_ARGS: usize = 64;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_SECOND_INSTANCE_ARG_LEN: usize = 4096;
/// Bounds on local-process abuse of the listener: at most this
/// many handoff connections are read at once, and at most this
/// many handoffs wait for setup to finish. Excess connections
/// are dropped and excess queued handoffs are discarded; the
/// sender still gets its OK, since spawning a duplicate app
/// would be worse than dropping a launch argument.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_SECOND_INSTANCE_CONNECTIONS: usize = 16;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_QUEUED_SECOND_INSTANCE: usize = 16;
/// Total budget for reading one handoff line, not per read: a
/// peer trickling one byte at a time must not hold a connection
/// (or, before thread-per-connection, the whole listener) open.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SECOND_INSTANCE_READ_DEADLINE: Duration = Duration::from_secs(2);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn encode_second_instance(args: &[String]) -> String {
    format!(
        "{SINGLE_INSTANCE_MAGIC} {}\n",
        serde_json::to_string(args).unwrap_or_else(|_| "[]".to_string())
    )
}

/// Launch arguments in the shape the handoff protocol accepts.
/// `args_os` plus lossy conversion: `std::env::args` panics on a
/// non-UTF-8 argument, which a file manager or shell can pass.
/// An overlong argument is dropped rather than truncated, so a
/// mangled link never opens; the count and encoded-line caps
/// keep a launch this process accepts from being one the first
/// instance would reject (which would run a duplicate app). A
/// dropped argument spends neither cap and does not end the
/// scan: a small deep link after overlong or line-filling
/// arguments still hands off instead of vanishing silently.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn capped_launch_args(args: impl IntoIterator<Item = std::ffi::OsString>) -> Vec<String> {
    let mut capped = Vec::new();
    // Encoded length so far, tracked per accepted argument so
    // scanning past dropped ones never re-encodes the line.
    let mut line_len = encode_second_instance(&[]).len();
    for arg in args {
        if capped.len() >= MAX_SECOND_INSTANCE_ARGS {
            break;
        }
        let arg = arg.to_string_lossy().into_owned();
        if arg.len() > MAX_SECOND_INSTANCE_ARG_LEN {
            continue;
        }
        // The argument's JSON spelling, plus its separating
        // comma once the list is non-empty: exactly what
        // `encode_second_instance` would add for it.
        let added = serde_json::to_string(&arg)
            .map(|encoded| encoded.len())
            .unwrap_or(usize::MAX)
            .saturating_add(usize::from(!capped.is_empty()));
        if line_len.saturating_add(added) > MAX_SECOND_INSTANCE_LINE {
            continue;
        }
        line_len += added;
        capped.push(arg);
    }
    capped
}

/// Parses one handoff line. Anything without the magic, or with
/// more than 64 arguments, is not this app and is dropped; the
/// renderer must still treat the arguments as untrusted input,
/// like a deep link, since any local process can send them.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn decode_second_instance(line: &str) -> Option<Vec<String>> {
    let rest = line.trim_end().strip_prefix(SINGLE_INSTANCE_MAGIC)?;
    let args: Vec<String> = serde_json::from_str(rest.trim()).ok()?;
    if args.len() > MAX_SECOND_INSTANCE_ARGS
        || args
            .iter()
            .any(|arg| arg.len() > MAX_SECOND_INSTANCE_ARG_LEN)
    {
        return None;
    }
    Some(args)
}

/// Reads one line of at most `MAX_SECOND_INSTANCE_LINE` bytes
/// within a total deadline. The per-read timeout is reset to
/// the time left, so a trickling peer cannot stretch the read
/// past `deadline` one byte at a time.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn read_capped_line(stream: &mut TcpStream, deadline: Instant) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        if remaining.is_zero() {
            return None;
        }
        stream.set_read_timeout(Some(remaining)).ok()?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if buffer.len() > MAX_SECOND_INSTANCE_LINE {
                    return None;
                }
                if buffer.contains(&b'\n') {
                    break;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    String::from_utf8(buffer).ok()
}

/// Hands `args` to a running instance and reports whether it
/// acknowledged. A refused connection or a reply without the
/// magic means no instance of this app is listening.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn notify_existing_instance(addr: SocketAddr, args: &[String]) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    if stream
        .write_all(encode_second_instance(args).as_bytes())
        .is_err()
    {
        return false;
    }
    read_capped_line(&mut stream, Instant::now() + SECOND_INSTANCE_READ_DEADLINE)
        .is_some_and(|reply| reply.trim_end() == format!("{SINGLE_INSTANCE_MAGIC} OK"))
}

/// Routes one handoff: handled now when setup has published a
/// handle, queued (bounded, in arrival order) until then. The
/// check and the queue push share one lock with
/// `mark_second_instance_ready`, so a handoff cannot slip
/// between setup publishing the handle and draining the queue
/// and be lost after its sender was told OK.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn route_second_instance<H: Clone>(
    slot: &Mutex<(Option<H>, Vec<Vec<String>>)>,
    args: Vec<String>,
) -> Option<(H, Vec<String>)> {
    let mut slot = slot.lock().unwrap_or_else(|error| error.into_inner());
    match &slot.0 {
        Some(handle) => Some((handle.clone(), args)),
        None => {
            if slot.1.len() < MAX_QUEUED_SECOND_INSTANCE {
                slot.1.push(args);
            }
            None
        }
    }
}

/// Publishes the handle setup finished with and takes the
/// handoffs queued before it, oldest first.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn mark_second_instance_ready<H>(
    slot: &Mutex<(Option<H>, Vec<Vec<String>>)>,
    handle: H,
) -> Vec<Vec<String>> {
    let mut slot = slot.lock().unwrap_or_else(|error| error.into_inner());
    slot.0 = Some(handle);
    std::mem::take(&mut slot.1)
}

/// Claims the single-instance slot, serving later launches on a
/// thread. Returns `false` when a running instance took the
/// handoff and this process should exit. If the port is held by
/// something that does not speak the protocol, this instance runs
/// unlocked rather than exiting: the Electron lock cannot be
/// squatted, a fixed port can.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn claim_single_instance_at(
    addr: SocketAddr,
    args: &[String],
    on_second_instance: impl Fn(Vec<String>) + Send + Sync + 'static,
) -> bool {
    if notify_existing_instance(addr, args) {
        return false;
    }
    match TcpListener::bind(addr) {
        Ok(listener) => {
            // One thread per connection: a slow or stuck peer
            // must not delay later handoffs, and a panicking
            // callback must not kill the listener. The count
            // bounds how many such threads local processes can
            // pin at once; handoffs may then run out of order,
            // which two racing launches already could.
            let on_second_instance = Arc::new(on_second_instance);
            let active = Arc::new(AtomicUsize::new(0));
            struct ConnectionGuard(Arc<AtomicUsize>);
            impl Drop for ConnectionGuard {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::SeqCst);
                }
            }
            // Builder::spawn reports an OS spawn failure
            // instead of panicking like thread::spawn: a
            // failed listener thread means running unlocked,
            // as with a squatted port, not crashing at
            // startup, and a failed connection thread must
            // not kill the listener (freeing the port for a
            // duplicate) either.
            let spawned = std::thread::Builder::new().spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = match stream {
                        Ok(stream) => stream,
                        Err(_) => {
                            // A persistent accept failure (file
                            // descriptors exhausted) must not
                            // spin this thread at full CPU.
                            std::thread::sleep(Duration::from_millis(100));
                            continue;
                        }
                    };
                    if active.fetch_add(1, Ordering::SeqCst) >= MAX_SECOND_INSTANCE_CONNECTIONS {
                        active.fetch_sub(1, Ordering::SeqCst);
                        // Answer OK without reading the line,
                        // as the queued-handoff cap does: a
                        // sender dropped unanswered would take
                        // this instance for absent, fail to
                        // bind, and run as a duplicate.
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        let _ =
                            stream.write_all(format!("{SINGLE_INSTANCE_MAGIC} OK\n").as_bytes());
                        continue;
                    }
                    let guard = ConnectionGuard(Arc::clone(&active));
                    let on_second_instance = Arc::clone(&on_second_instance);
                    // Kept so a spawn failure can still answer
                    // OK on the same socket; the closure owns
                    // the original stream either way.
                    let fallback = stream.try_clone().ok();
                    let spawned = std::thread::Builder::new().spawn(move || {
                        let _guard = guard;
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        let deadline = Instant::now() + SECOND_INSTANCE_READ_DEADLINE;
                        let Some(line) = read_capped_line(&mut stream, deadline) else {
                            return;
                        };
                        if let Some(args) = decode_second_instance(&line) {
                            let _ = stream
                                .write_all(format!("{SINGLE_INSTANCE_MAGIC} OK\n").as_bytes());
                            on_second_instance(args);
                        }
                    });
                    if spawned.is_err() {
                        if let Some(mut fallback) = fallback {
                            let _ = fallback.set_write_timeout(Some(Duration::from_secs(2)));
                            let _ = fallback
                                .write_all(format!("{SINGLE_INSTANCE_MAGIC} OK\n").as_bytes());
                        }
                    }
                }
            });
            let _ = spawned;
            true
        }
        // Lost a startup race: the winner may be listening by now.
        Err(_) => !notify_existing_instance(addr, args),
    }
}

/// Completed and failed downloads are announced; a cancelled one
/// is the user's own action, matching the Electron finished
/// listener, which only records completed/failed.
fn should_notify_download(status: &str) -> bool {
    matches!(status, "done" | "error")
}

/// Emits the job snapshot as `download-finished` for the renderer
/// (toast/history) and flashes the taskbar/dock when unfocused.
fn notify_download_finished(app: &tauri::AppHandle, job: &DownloadJob) {
    use tauri::Emitter;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    use tauri::Manager;
    let _ = app.emit("download-finished", job.snapshot());
    let status = job.status.lock().map(|s| s.clone()).unwrap_or_default();
    let title = if status == "error" {
        "Download failed"
    } else {
        "Download finished"
    };
    let _ = tray::notify(app, title, &job.file_name);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(window) = app.get_webview_window("main") {
        if !window.is_focused().unwrap_or(false) {
            let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
        }
    }
}

// Tab session restore and the application menu, audited against
// `src/main/tabs/TabSessionStore.js` and `setMenu` in
// `src/main/index.js` (see `parity_audit`):
//
// - Tabs live in the renderer (routes as tabs); the shell persists
//   each window's tab list separately (`tab-session.json` for
//   `main`, `tab-session-window-<n>.json` after that) so real
//   multi-window use cannot clobber another window's session, and
//   a relaunch restores it like TabSessionStore. Incognito tabs
//   are never written to disk. Startup behavior (load all / last
//   active / landing page) stays a renderer decision on the
//   loaded list. `window_open`/`window_list`/`window_focus`/
//   `window_close` are the shell side of multi-tab: one real
//   webview window per tab host, app hash routes only.
// - The menu is built from `parity_audit::menu_spec()` with the
//   default shortcut accelerators. Window actions (minimize,
//   close, fullscreen, zoom, new window, devtools in debug) run
//   in the shell; tab/navigation actions are emitted as
//   `app-menu` events with the item id for the renderer, which
//   owns the tab strip. Labels are the English locale keys'
//   last segment until the shell reads locale files.

/// One renderer tab entry as core sanitizer input, borrowed so
/// a list far past the caps costs no string copies for entries
/// the sanitizer drops or never reaches. Entries without a
/// string id and url are not tabs; the core sanitizer decides
/// the rest (incognito, malformed, duplicates, caps).
fn raw_session_tab(value: &Value) -> Option<RawPersistedTab<'_>> {
    Some(RawPersistedTab {
        id: value.get("id")?.as_str()?,
        url: value.get("url")?.as_str()?,
        title: value
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        is_pinned: value
            .get("isPinned")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_incognito: value
            .get("isIncognito")
            .or_else(|| value.get("incognito"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn session_tab_value(tab: &PersistedTab) -> Value {
    serde_json::json!({
        "id": tab.id,
        "url": tab.url,
        "title": tab.title,
        "isPinned": tab.is_pinned,
    })
}

/// Normalizes a renderer tab session (`{tabs, activeTabId,
/// closedTabs}`) for persistence or restore through the one core
/// sanitizer the web persist layer also calls. `None` when no
/// restorable tab remains; a stale `activeTabId` falls back to
/// the first tab instead of pointing at a dropped incognito tab.
fn sanitize_tab_session(value: &Value) -> Option<Value> {
    let object = value.as_object()?;
    let entries = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let (state, closed) = sanitize_core_tab_session(
        entries("tabs").iter().filter_map(raw_session_tab),
        object.get("activeTabId").and_then(Value::as_str),
        entries("closedTabs")
            .iter()
            .rev()
            .filter_map(raw_session_tab),
    );
    if state.tabs.is_empty() {
        return None;
    }
    Some(serde_json::json!({
        "tabs": state.tabs.iter().map(session_tab_value).collect::<Vec<_>>(),
        "activeTabId": state.active_tab_id.unwrap_or_default(),
        "closedTabs": closed.iter().map(session_tab_value).collect::<Vec<_>>(),
    }))
}

/// Window labels the shell itself creates: `main` (built in
/// `setup` on desktop) plus `window-<n>` from the menu and
/// `window_open`. Anything
/// else is not a shell window and is rejected, so a label can
/// never become a path or an arbitrary event target.
fn valid_window_label(label: &str) -> bool {
    // Canonical form only, like the renderer gate: `window-01`
    // must not alias `window-1`'s tab-session file or pass as a
    // `window_focus`/`window_close` target.
    cast_discovery::renderer_window(label)
}

/// One session file per window; `main` keeps the original name so
/// sessions saved before multi-window still restore.
fn tab_session_path(data_dir: &Path, label: &str) -> Option<PathBuf> {
    if !valid_window_label(label) {
        return None;
    }
    Some(data_dir.join(if label == "main" {
        "tab-session.json".to_string()
    } else {
        format!("tab-session-{label}.json")
    }))
}

/// Whether this load must discard a stale session file: first
/// touch of a non-`main` label in this process. Peeking only;
/// the caller claims the label once the stale file is gone, so
/// a failed removal is retried on the next load instead of
/// resurrecting the previous process's tabs.
fn stale_window_session(claimed: &HashSet<String>, label: &str) -> bool {
    label != "main" && !claimed.contains(label)
}

/// Locks the claimed-session set, recovering a poisoned lock
/// like [`cast_lock`]: the set is plain data, and honoring the
/// poison would silently discard a session this process saved.
fn claimed_sessions(state: &AppState) -> std::sync::MutexGuard<'_, HashSet<String>> {
    state
        .claimed_tab_sessions
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Removes a destroyed `window-<n>`'s session file, so a large
/// label from an earlier run of windows does not leave its file
/// behind for good: labels only grow in a process, so nothing
/// would ever load (and stale-discard) that file again. Only
/// that label's own file goes; `main` keeps its file for
/// restore, and a non-renderer label has no session file to
/// remove. A missing file is already the wanted state; any
/// other failure is logged, never a panic in the window-event
/// handler, and the stale-discard on a later load of the label
/// remains the backstop.
fn remove_destroyed_window_tab_session(data_dir: &Path, label: &str) {
    if label == "main" {
        return;
    }
    let Some(path) = tab_session_path(data_dir, label) else {
        return;
    };
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            eprintln!("OpenTubeX: destroyed window tab session not removed: {error}");
        }
    }
}

/// Saves the calling window's tab session for restore on relaunch.
/// Returns whether a session was stored; a session with no
/// restorable tab clears the saved one instead of keeping a
/// stale list. The renderer calls this as tabs change. A save
/// queued before its `window-<n>` was destroyed and running
/// after is refused instead of recreating the session file and
/// claim the destroy cleanup just removed; `main` still saves,
/// so its restore survives its own destruction.
#[tauri::command]
fn tab_session_save(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    session: Value,
) -> Result<bool, String> {
    use tauri::Manager as _;
    require_renderer(&window)?;
    let label = window.label();
    let path = tab_session_path(&state.data_dir, label)
        .ok_or_else(|| format!("unknown window label {label:?}"))?;
    let session = sanitize_tab_session(&session);
    // Hold the claim lock across the live check and the write:
    // the destroy cleanup takes the same lock before removing
    // the file, so either this save finishes first and the
    // cleanup removes what it wrote, or the cleanup already
    // ran and the label is gone from Tauri's window registry
    // (removed before the `Destroyed` handlers run), which is
    // what refuses the queued save. Checking without the lock
    // would let the cleanup slip between check and write.
    let mut claimed = claimed_sessions(&state);
    if label != "main" && app.get_webview_window(label).is_none() {
        return Err("unknown window".to_string());
    }
    claimed.insert(label.to_owned());
    match session {
        Some(session) => {
            // Write-then-rename, like window state: a crash
            // mid-write keeps the previous session. The tmp name
            // is per window, so two windows saving at once do not
            // rename each other's file.
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, session.to_string()).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            Ok(true)
        }
        None => {
            // A session with nothing restorable must not leave
            // the previous list on disk to resurrect at the
            // next launch; a failed removal is an error the
            // renderer hears about, not a silent `false`.
            match std::fs::remove_file(&path) {
                Ok(()) => Ok(false),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(error.to_string()),
            }
        }
    }
}

/// Loads one window's saved tab session from `data_dir`.
/// `Ok(None)` means there is genuinely nothing to restore: no
/// session file, or a stale previous-process file for an
/// unclaimed non-`main` label that was just discarded. A
/// corrupt file, a read failure, a failed stale discard, and
/// an unknown label are errors, never `Ok(None)`: the renderer
/// must be able to tell "nothing saved" from "saved tabs could
/// not be restored" instead of silently starting empty. An
/// unknown label errors like `require_renderer` (and
/// save/clear) rather than reading as no session, so a
/// non-renderer caller is never mistaken for an empty restore;
/// the label is not echoed. A load queued before its
/// `window-<n>` was destroyed and running after is refused the
/// same way, like `tab_session_save`, instead of reinserting
/// the claim the destroy cleanup just dropped (the stale
/// discard below claims the label); `main` still loads, so its
/// restore survives its own destruction. `registered` reports
/// whether the label is still in Tauri's window registry and
/// is only called under the claim lock, like the save guard:
/// either this load finishes its claim first and the cleanup
/// drops it, or the cleanup already ran and the label is gone
/// from the registry (removed before the `Destroyed` handlers
/// run), which is what refuses the queued load.
fn load_tab_session(
    data_dir: &Path,
    claimed: &Mutex<HashSet<String>>,
    label: &str,
    registered: impl FnOnce() -> bool,
) -> Result<Option<Value>, String> {
    let path = tab_session_path(data_dir, label).ok_or_else(|| "unknown window".to_string())?;
    {
        // Hold the claim lock across the live check and the
        // removal so a second load cannot slip in and read the
        // stale file first, and the destroy cleanup cannot slip
        // between check and claim. Recover a poisoned lock like
        // `claimed_sessions`.
        let mut claimed = claimed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if label != "main" && !registered() {
            return Err("unknown window".to_string());
        }
        if stale_window_session(&claimed, label) {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                // Leave the label unclaimed so the next load
                // retries the removal instead of resurrecting
                // the previous process's tabs.
                Err(error) => {
                    return Err(format!("could not discard stale tab session: {error}"));
                }
            }
            claimed.insert(label.to_owned());
            return Ok(None);
        }
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read saved tab session: {error}")),
    };
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|error| format!("saved tab session is corrupt: {error}"))?;
    // Save never writes a session with nothing restorable (it
    // clears the file instead), so one on disk is corrupt, not
    // an empty restore.
    sanitize_tab_session(&parsed)
        .map(Some)
        .ok_or_else(|| "saved tab session is corrupt: no restorable tabs".to_string())
}

/// The calling window's saved tab session for startup restore,
/// `null` only when none was saved (or a stale one was just
/// discarded), and an error when a saved session cannot be
/// read or restored. The renderer applies its
/// startup-behavior setting to the list.
#[tauri::command]
fn tab_session_load(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<Value>, String> {
    use tauri::Manager as _;
    require_renderer(&window)?;
    let label = window.label();
    load_tab_session(&state.data_dir, &state.claimed_tab_sessions, label, || {
        app.get_webview_window(label).is_some()
    })
}

/// Drops one window's saved tab session and claims the label
/// for this process, so a later load restores what it saved or
/// cleared instead of discarding it as stale. Returns whether
/// one existed. A clear queued before its `window-<n>` was
/// destroyed and running after is refused, like
/// `tab_session_save`, instead of reinserting the claim the
/// destroy cleanup just dropped; `main` still clears, so its
/// restore can be dropped after its own destruction.
/// `registered` is only called under the claim lock, which is
/// held across the check, the claim, and the removal for the
/// same reason as in `load_tab_session`.
fn clear_tab_session(
    data_dir: &Path,
    claimed: &Mutex<HashSet<String>>,
    label: &str,
    registered: impl FnOnce() -> bool,
) -> Result<bool, String> {
    let path = tab_session_path(data_dir, label)
        .ok_or_else(|| format!("unknown window label {label:?}"))?;
    let mut claimed = claimed
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if label != "main" && !registered() {
        return Err("unknown window".to_string());
    }
    claimed.insert(label.to_owned());
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

/// Drops the calling window's saved tab session. Returns whether
/// one existed.
#[tauri::command]
fn tab_session_clear(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    use tauri::Manager as _;
    require_renderer(&window)?;
    let label = window.label();
    clear_tab_session(&state.data_dir, &state.claimed_tab_sessions, label, || {
        app.get_webview_window(label).is_some()
    })
}

/// Most windows (tab hosts) at once; past this `window_open`
/// refuses instead of piling up webviews.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_WINDOWS: usize = 20;

/// The app page a new window may open: the landing page, or one
/// hash route (`#/watch?v=...`, the renderer's own tab urls).
/// External URLs, schemes, and path escapes are rejected; this is
/// not a general-purpose browser window.
fn validate_window_route(url: Option<&str>) -> Result<String, String> {
    let Some(url) = url.map(str::trim).filter(|url| !url.is_empty()) else {
        return Ok("index.html".to_string());
    };
    let allowed = url.len() <= 4096
        && url.starts_with("#/")
        && !url.contains("..")
        && url.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'#' | b'/' | b'?' | b'=' | b'&' | b'%' | b'.' | b'_' | b'~' | b'+' | b'-'
                )
        });
    if allowed {
        Ok(format!("index.html{url}"))
    } else {
        Err(format!("window route must be an app hash route: {url:?}"))
    }
}

/// Opens one real webview window on an app route, injected with
/// the current Innertube client version before its page loads.
/// Returns the new window's label.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn open_app_window(app: &tauri::AppHandle, route: &str) -> Result<String, String> {
    use tauri::Manager;
    let renderer_windows = app
        .webview_windows()
        .keys()
        .filter(|label| cast_discovery::renderer_window(label.as_str()))
        .count();
    if renderer_windows >= MAX_WINDOWS {
        return Err(format!("too many open windows (limit {MAX_WINDOWS})"));
    }
    let state = app.state::<AppState>();
    let label = format!(
        "window-{}",
        state.next_window_id.fetch_add(1, Ordering::Relaxed) + 1
    );
    let version = state
        .innertube_client_version
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default();
    let mut builder =
        tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App(route.into()))
            .title("OpenTubeX")
            .inner_size(1280.0, 800.0)
            .min_inner_size(f64::from(MIN_WINDOW_WIDTH), f64::from(MIN_WINDOW_HEIGHT))
            .initialization_script(renderer_injection_script(version.as_deref()));
    if let Some(proxy) = validated_proxy_url(tray::session_proxy_url(app)) {
        if po_token::proxy_url_supported() {
            builder = builder.proxy_url(proxy);
        } else {
            eprintln!(
                "OpenTubeX: proxy is configured but not applied on this \
                 macOS (webview proxy needs macOS 14+); \
                 opening the window without a proxy"
            );
        }
    }
    let window = builder.build().map_err(|e| e.to_string())?;
    // Hide-to-tray preferences follow every shell window, not
    // just `main` (Electron's `attachWindow` per window).
    tray::attach_window(app, &window);
    let _ = window.set_focus();
    Ok(label)
}

/// The proxy URL a window may be built with, or `None` for no
/// proxy. `tray::ProxySettings::proxy_url` already builds this
/// URL from the stored settings; this re-checks the shape Tauri's
/// `proxy_url` can apply (`http`/`socks5`, a host, a port, no
/// path/query/fragment) so an invalid value falls back to a
/// direct connection instead of reaching the webview builder.
/// The fallback is logged, never silent, and the URL itself
/// (which may carry credentials) is never logged.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn validated_proxy_url(proxy: Option<tauri::Url>) -> Option<tauri::Url> {
    let proxy = proxy?;
    let valid = matches!(proxy.scheme(), "http" | "socks5")
        && proxy.host_str().is_some_and(|host| !host.is_empty())
        && proxy.port_or_known_default().is_some_and(|port| port > 0)
        && matches!(proxy.path(), "" | "/")
        && proxy.query().is_none()
        && proxy.fragment().is_none();
    if valid {
        Some(proxy)
    } else {
        eprintln!(
            "OpenTubeX: stored proxy settings are not a usable http/socks5 \
             proxy URL; starting without a proxy"
        );
        None
    }
}

/// Builds the desktop `main` window from its `tauri.conf.json`
/// entry (title, size, URL) instead of letting Tauri create it
/// from the config, so the session proxy from the stored
/// settings can be applied at creation like every later window
/// (`open_app_window`). `run` flips the config entry's `create`
/// flag off on desktop; mobile keeps the config-created window
/// and has no session proxy. The window starts hidden so
/// `setup` can restore saved geometry before showing it, and it
/// carries the same initialization script as later windows. An
/// invalid proxy falls back to no proxy (see
/// `validated_proxy_url`); on a Mac where `proxy_url` cannot
/// run (pre-14, see `po_token::proxy_url_supported`) the proxy
/// is reported as not applied instead of pretended.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_main_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    use tauri::Manager;
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .ok_or_else(|| "tauri.conf.json has no main window".to_string())?;
    let version = app
        .state::<AppState>()
        .innertube_client_version
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default();
    let mut builder = tauri::WebviewWindowBuilder::from_config(app, config)
        .map_err(|e| e.to_string())?
        .min_inner_size(f64::from(MIN_WINDOW_WIDTH), f64::from(MIN_WINDOW_HEIGHT))
        .visible(false)
        .initialization_script(renderer_injection_script(version.as_deref()));
    if let Some(proxy) = validated_proxy_url(tray::session_proxy_url(app)) {
        if po_token::proxy_url_supported() {
            builder = builder.proxy_url(proxy);
        } else {
            eprintln!(
                "OpenTubeX: proxy is configured but not applied on this \
                 macOS (webview proxy needs macOS 14+); \
                 starting without a proxy"
            );
        }
    }
    builder.build().map_err(|e| e.to_string())
}

/// Opens a new tab-host window, optionally on a hash route such
/// as `#/watch?v=...`. Desktop only; mobile has the one window.
#[tauri::command]
fn window_open(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    url: Option<String>,
) -> Result<Value, String> {
    require_renderer(&window)?;
    let route = validate_window_route(url.as_deref())?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let label = open_app_window(&app, &route)?;
        Ok(serde_json::json!({"label": label}))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (&app, &route);
        Err("multiple windows are desktop-only".to_string())
    }
}

/// Every open window as `{label, title, focused}`, label order.
#[tauri::command]
fn window_list(window: tauri::WebviewWindow, app: tauri::AppHandle) -> Vec<Value> {
    use tauri::Manager;
    if require_renderer(&window).is_err() {
        return Vec::new();
    }
    // Renderer windows only: the mint and challenge windows are
    // shell internals, not entries in the renderer's list.
    let mut windows: Vec<Value> = app
        .webview_windows()
        .values()
        .filter(|window| cast_discovery::renderer_window(window.label()))
        .map(|window| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let focused = window.is_focused().unwrap_or(false);
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let focused = false;
            serde_json::json!({
                "label": window.label(),
                "title": window.title().unwrap_or_default(),
                "focused": focused,
            })
        })
        .collect();
    windows.sort_by(|a, b| a["label"].as_str().cmp(&b["label"].as_str()));
    windows
}

fn shell_window(app: &tauri::AppHandle, label: &str) -> Result<tauri::WebviewWindow, String> {
    use tauri::Manager;
    if !valid_window_label(label) {
        return Err(format!("unknown window label {label:?}"));
    }
    app.get_webview_window(label)
        .ok_or_else(|| format!("no open window {label:?}"))
}

/// Brings one open window to the front. Unknown labels are an
/// error, never a pretend success.
#[tauri::command]
fn window_focus(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    label: String,
) -> Result<bool, String> {
    require_renderer(&window)?;
    let window = shell_window(&app, &label)?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = window.unminimize();
        let _ = window.show();
        window.set_focus().map_err(|e| e.to_string())?;
        Ok(true)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = window;
        Err("multiple windows are desktop-only".to_string())
    }
}

/// Closes one open window. A destroyed `window-<n>`'s saved
/// tab session is removed with it; `main`'s stays for restore.
/// Unknown labels are an error.
#[tauri::command]
fn window_close(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    label: String,
) -> Result<bool, String> {
    require_renderer(&window)?;
    let window = shell_window(&app, &label)?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        window.close().map_err(|e| e.to_string())?;
        Ok(true)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = window;
        Err("multiple windows are desktop-only".to_string())
    }
}

/// How the player is presented, the mutually exclusive layouts
/// `PresentationMode` in the web player (`player.rs`) switches
/// between. The renderer owns the layout inside the window
/// (theatre width, full-window chrome, the miniplayer dock);
/// `presentation_apply` owns only the native window state each
/// mode needs, so entering one mode always undoes the native
/// state of the previous instead of stacking flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PresentationMode {
    Default,
    Theatre,
    FullWindow,
    Fullscreen,
    PictureInPicture,
    MiniPlayer,
}

impl PresentationMode {
    /// The `defaultViewingMode` setting vocabulary from the web
    /// player (`theatre`, `fullwindow`, `pip`, ...), plus
    /// `default` and `miniplayer`. Unknown modes are an error,
    /// never a silent default the renderer would misread as the
    /// mode it asked for.
    fn parse(mode: &str) -> Result<Self, String> {
        match mode.trim() {
            "default" => Ok(Self::Default),
            "theatre" => Ok(Self::Theatre),
            "fullwindow" => Ok(Self::FullWindow),
            "fullscreen" => Ok(Self::Fullscreen),
            "pip" => Ok(Self::PictureInPicture),
            "miniplayer" => Ok(Self::MiniPlayer),
            other => Err(format!(
                "unknown presentation mode {other:?}; expected default, theatre, \
                 fullwindow, fullscreen, pip, or miniplayer"
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Theatre => "theatre",
            Self::FullWindow => "fullwindow",
            Self::Fullscreen => "fullscreen",
            Self::PictureInPicture => "pip",
            Self::MiniPlayer => "miniplayer",
        }
    }
}

/// Window geometry from before `presentation_apply` shrank or
/// maximized the window, restored when the presentation leaves.
/// Captured only from a normal (non-fullscreen) window: while
/// fullscreen the bounds are the display's, and the window
/// manager restores its own normal bounds on exit.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Clone, Copy)]
struct SavedGeometry {
    position: tauri::PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
    maximized: bool,
    always_on_top: bool,
}

/// The presentation last applied to one window and the geometry
/// to return to. `saved` survives fullscreen and full-window
/// entered from PiP/miniplayer, so leaving those back to an
/// inline layout still restores the pre-shrink window.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Clone, Copy)]
struct PresentationWindowState {
    mode: PresentationMode,
    saved: Option<SavedGeometry>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Default for PresentationWindowState {
    fn default() -> Self {
        Self {
            mode: PresentationMode::Default,
            saved: None,
        }
    }
}

/// Logical size of the always-on-top PiP window (16:9). Tauri 2
/// has no native picture-in-picture for a webview window, so PiP
/// is this small always-on-top window and nothing more; the
/// readback says so through `alwaysOnTop` instead of claiming a
/// native PiP surface.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PIP_SIZE: (f64, f64) = (480.0, 270.0);
/// Logical size of the miniplayer window (16:9), smaller than PiP
/// and not always on top: it docks like the scroll miniplayer,
/// it does not float over other applications.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MINI_PLAYER_SIZE: (f64, f64) = (400.0, 225.0);
/// Smallest size while shrunk to PiP/miniplayer, below the normal
/// `MIN_WINDOW_WIDTH`/`MIN_WINDOW_HEIGHT` floor the restored
/// window gets back.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PRESENTATION_MIN_SIZE: (f64, f64) = (320.0, 180.0);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn presentation_error(action: &str, error: tauri::Error) -> String {
    format!("presentation {action} failed: {error}")
}

/// The window's current geometry, or `None` while fullscreen
/// (see `SavedGeometry`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn capture_geometry(window: &tauri::WebviewWindow) -> Result<Option<SavedGeometry>, String> {
    if window
        .is_fullscreen()
        .map_err(|e| presentation_error("fullscreen check", e))?
    {
        return Ok(None);
    }
    Ok(Some(SavedGeometry {
        position: window
            .inner_position()
            .map_err(|e| presentation_error("position read", e))?,
        size: window
            .inner_size()
            .map_err(|e| presentation_error("size read", e))?,
        maximized: window
            .is_maximized()
            .map_err(|e| presentation_error("maximized check", e))?,
        always_on_top: window
            .is_always_on_top()
            .map_err(|e| presentation_error("always-on-top check", e))?,
    }))
}

/// Puts back geometry `capture_geometry` saved, including the
/// maximized and always-on-top flags it found.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn restore_geometry(window: &tauri::WebviewWindow, saved: SavedGeometry) -> Result<(), String> {
    if window
        .is_maximized()
        .map_err(|e| presentation_error("maximized check", e))?
    {
        window
            .unmaximize()
            .map_err(|e| presentation_error("unmaximize", e))?;
    }
    window
        .set_size(saved.size)
        .map_err(|e| presentation_error("size restore", e))?;
    window
        .set_position(saved.position)
        .map_err(|e| presentation_error("position restore", e))?;
    if saved.maximized {
        window
            .maximize()
            .map_err(|e| presentation_error("maximize restore", e))?;
    }
    window
        .set_always_on_top(saved.always_on_top)
        .map_err(|e| presentation_error("always-on-top restore", e))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn set_presentation_min_size(window: &tauri::WebviewWindow, shrunk: bool) -> Result<(), String> {
    let size = if shrunk {
        tauri::LogicalSize::new(PRESENTATION_MIN_SIZE.0, PRESENTATION_MIN_SIZE.1)
    } else {
        tauri::LogicalSize::new(f64::from(MIN_WINDOW_WIDTH), f64::from(MIN_WINDOW_HEIGHT))
    };
    window
        .set_min_size(Some(size))
        .map_err(|e| presentation_error("minimum size", e))
}

/// Applies one presentation mode's native window state to the
/// calling window and returns the state read back from the
/// window (`{mode, label, fullscreen, alwaysOnTop, maximized,
/// innerWidth, innerHeight}`, physical pixels), so the renderer
/// sees what the window manager actually did, not what was
/// asked. Theatre and default are renderer layouts: natively
/// they only undo fullscreen, always-on-top, and any shrink or
/// maximize an earlier presentation applied. Full-window
/// maximizes without fullscreen; fullscreen is the native
/// `set_fullscreen`; PiP is a small always-on-top window and
/// miniplayer a small docked one (Tauri 2 has no native PiP
/// surface to offer instead). Every window call's error is
/// returned with the step that failed; a mode is only recorded
/// once all its steps succeeded, and geometry captured before a
/// failed shrink stays saved for the next leave. An apply
/// queued before its window was destroyed and running after is
/// refused instead of recreating the presentation entry the
/// destroy cleanup just dropped. Mobile applies
/// fullscreen and its exit only; the other modes are an error
/// there rather than a pretend success, and their readback
/// fields are `null`.
#[tauri::command]
fn presentation_apply(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    mode: String,
) -> Result<Value, String> {
    require_renderer(&window)?;
    let mode = PresentationMode::parse(&mode)?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri::Manager as _;
        let label = window.label().to_string();
        let mut presentations = state
            .presentation
            .lock()
            .map_err(|e| format!("presentation state lock failed: {e}"))?;
        // The live check runs under the presentation lock the
        // destroy cleanup also takes, like `tab_session_save`:
        // either this apply finishes first and the cleanup drops
        // its entry, or the cleanup already ran and the label is
        // gone from Tauri's window registry, which refuses the
        // queued apply instead of reinserting a dead label.
        if app.get_webview_window(&label).is_none() {
            return Err("unknown window".to_string());
        }
        let entry = presentations.entry(label.clone()).or_default();
        // Capture before the first shrink/maximize this
        // presentation run applies; switching between PiP,
        // miniplayer, full-window, and fullscreen keeps the
        // original geometry instead of capturing a shrunk one.
        if matches!(
            mode,
            PresentationMode::FullWindow
                | PresentationMode::PictureInPicture
                | PresentationMode::MiniPlayer
        ) && entry.saved.is_none()
            && !matches!(
                entry.mode,
                PresentationMode::FullWindow
                    | PresentationMode::PictureInPicture
                    | PresentationMode::MiniPlayer
            )
        {
            entry.saved = capture_geometry(&window)?;
        }
        match mode {
            PresentationMode::Default | PresentationMode::Theatre => {
                window
                    .set_fullscreen(false)
                    .map_err(|e| presentation_error("fullscreen exit", e))?;
                // Restore before raising the minimum size back,
                // so the shrunk window is not resized to the
                // normal floor first; the saved geometry is only
                // dropped once the restore succeeded.
                match entry.saved {
                    Some(saved) => {
                        restore_geometry(&window, saved)?;
                        entry.saved = None;
                    }
                    None => window
                        .set_always_on_top(false)
                        .map_err(|e| presentation_error("always-on-top clear", e))?,
                }
                set_presentation_min_size(&window, false)?;
            }
            PresentationMode::Fullscreen => {
                window
                    .set_always_on_top(false)
                    .map_err(|e| presentation_error("always-on-top clear", e))?;
                // The shrunk minimum size stays until an inline
                // or full-window leave restores it; raising it
                // here would resize a PiP-sized window taller
                // than the size fullscreen should return to.
                window
                    .set_fullscreen(true)
                    .map_err(|e| presentation_error("fullscreen enter", e))?;
            }
            PresentationMode::FullWindow => {
                window
                    .set_fullscreen(false)
                    .map_err(|e| presentation_error("fullscreen exit", e))?;
                // Unshrink first so unmaximizing later lands on
                // the saved window, not the PiP/miniplayer size,
                // and before the minimum size rises again.
                if matches!(
                    entry.mode,
                    PresentationMode::PictureInPicture | PresentationMode::MiniPlayer
                ) {
                    if let Some(saved) = entry.saved {
                        restore_geometry(&window, saved)?;
                    }
                }
                set_presentation_min_size(&window, false)?;
                window
                    .set_always_on_top(false)
                    .map_err(|e| presentation_error("always-on-top clear", e))?;
                window
                    .maximize()
                    .map_err(|e| presentation_error("maximize", e))?;
            }
            PresentationMode::PictureInPicture | PresentationMode::MiniPlayer => {
                window
                    .set_fullscreen(false)
                    .map_err(|e| presentation_error("fullscreen exit", e))?;
                if window
                    .is_maximized()
                    .map_err(|e| presentation_error("maximized check", e))?
                {
                    window
                        .unmaximize()
                        .map_err(|e| presentation_error("unmaximize", e))?;
                }
                set_presentation_min_size(&window, true)?;
                let (width, height) = if mode == PresentationMode::PictureInPicture {
                    PIP_SIZE
                } else {
                    MINI_PLAYER_SIZE
                };
                window
                    .set_size(tauri::LogicalSize::new(width, height))
                    .map_err(|e| presentation_error("shrink", e))?;
                let always_on_top = mode == PresentationMode::PictureInPicture
                    || entry.saved.is_some_and(|saved| saved.always_on_top);
                window
                    .set_always_on_top(always_on_top)
                    .map_err(|e| presentation_error("always-on-top", e))?;
            }
        }
        entry.mode = mode;
        let size = window
            .inner_size()
            .map_err(|e| presentation_error("size readback", e))?;
        Ok(serde_json::json!({
            "mode": mode.as_str(),
            "label": label,
            "fullscreen": window.is_fullscreen()
                .map_err(|e| presentation_error("fullscreen readback", e))?,
            "alwaysOnTop": window.is_always_on_top()
                .map_err(|e| presentation_error("always-on-top readback", e))?,
            "maximized": window.is_maximized()
                .map_err(|e| presentation_error("maximized readback", e))?,
            "innerWidth": size.width,
            "innerHeight": size.height,
        }))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        // Tauri mobile webview windows have no fullscreen API;
        // report that honestly instead of pretending.
        let _ = (&app, &state, &window);
        Err(format!(
            "presentation mode {} needs desktop window state; \
             mobile has no Tauri fullscreen API",
            mode.as_str()
        ))
    }
}

/// Menu label for a locale key: its last segment (`Home
/// Page.Home` shows as `Home`), until the shell reads locales.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn menu_label(label_key: &str) -> &str {
    label_key.rsplit('.').next().unwrap_or(label_key)
}

/// Zoom factor after a zoom menu action, clamped to the range
/// the Electron menu allows; `None` for other menu ids.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn next_zoom(current: f64, menu_id: &str) -> Option<f64> {
    let zoom = match menu_id {
        "zoom-in" => current + 0.1,
        "zoom-out" => current - 0.1,
        "zoom-reset" => 1.0,
        _ => return None,
    };
    Some(((zoom * 10.0).round() / 10.0).clamp(0.25, 3.0))
}

/// Builds the application menu from the audited Electron spec:
/// File/Edit/View/Navigate/Tabs/Window, default accelerators,
/// predefined Edit items and Quit so text editing and quitting
/// keep native behavior on every platform.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_app_menu(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    let handle = app.handle();
    let defaults = opentubex_core::keyboard_shortcuts::default_keyboard_shortcuts();
    let mut submenus = Vec::new();
    for name in ["File", "Edit", "View", "Navigate", "Tabs", "Window"] {
        let mut items: Vec<MenuItem<tauri::Wry>> = Vec::new();
        for spec in parity_audit::menu_spec()
            .iter()
            .filter(|spec| spec.submenu == name)
        {
            let accelerator = spec.shortcut_path.and_then(|path| {
                let parts: Vec<&str> = path.split('.').collect();
                defaults
                    .get(&parts)
                    .and_then(parity_audit::tauri_accelerator)
            });
            items.push(MenuItem::with_id(
                handle,
                spec.id,
                menu_label(spec.label_key),
                true,
                accelerator.as_deref(),
            )?);
        }
        let refs: Vec<&dyn tauri::menu::IsMenuItem<_>> =
            items.iter().map(|item| item as _).collect();
        let submenu = match name {
            "File" => {
                let separator = PredefinedMenuItem::separator(handle)?;
                let quit = PredefinedMenuItem::quit(handle, None)?;
                let mut all = refs;
                all.push(&separator);
                all.push(&quit);
                Submenu::with_items(handle, name, true, &all)?
            }
            "Edit" => {
                let undo = PredefinedMenuItem::undo(handle, None)?;
                let redo = PredefinedMenuItem::redo(handle, None)?;
                let separator = PredefinedMenuItem::separator(handle)?;
                let cut = PredefinedMenuItem::cut(handle, None)?;
                let copy = PredefinedMenuItem::copy(handle, None)?;
                let paste = PredefinedMenuItem::paste(handle, None)?;
                let select_all = PredefinedMenuItem::select_all(handle, None)?;
                Submenu::with_items(
                    handle,
                    name,
                    true,
                    &[&undo, &redo, &separator, &cut, &copy, &paste, &select_all],
                )?
            }
            _ => Submenu::with_items(handle, name, true, &refs)?,
        };
        submenus.push(submenu);
    }
    let refs: Vec<&dyn tauri::menu::IsMenuItem<_>> =
        submenus.iter().map(|submenu| submenu as _).collect();
    app.set_menu(Menu::with_items(handle, &refs)?)?;
    Ok(())
}

/// Routes one application-menu click. Foreign ids (tray items,
/// predefined items) are ignored; renderer-owned actions are
/// emitted as `app-menu` with the item id.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn handle_menu_event(app: &tauri::AppHandle, id: &str) {
    use tauri::{Emitter, Manager};
    if !parity_audit::menu_spec().iter().any(|spec| spec.id == id) {
        return;
    }
    // Menu actions belong to the focused window (its tab strip),
    // falling back to `main`; never broadcast to every window.
    let window = app
        .webview_windows()
        .into_values()
        .find(|window| window.is_focused().unwrap_or(false))
        .or_else(|| app.get_webview_window("main"));
    match id {
        "new-window" => {
            let _ = open_app_window(app, "index.html");
        }
        "minimize" => {
            if let Some(window) = window {
                let _ = window.minimize();
            }
        }
        "close-window" => {
            if let Some(window) = window {
                let _ = window.close();
            }
        }
        "toggle-fullscreen" => {
            if let Some(window) = window {
                let fullscreen = window.is_fullscreen().unwrap_or(false);
                let _ = window.set_fullscreen(!fullscreen);
            }
        }
        "toggle-devtools" => {
            #[cfg(debug_assertions)]
            if let Some(window) = window {
                if window.is_devtools_open() {
                    window.close_devtools();
                } else {
                    window.open_devtools();
                }
            }
            #[cfg(not(debug_assertions))]
            let _ = window;
        }
        "zoom-in" | "zoom-out" | "zoom-reset" => {
            let state = app.state::<AppState>();
            let zoom = state.zoom.lock().ok().and_then(|mut zoom| {
                let next = next_zoom(*zoom, id)?;
                *zoom = next;
                Some(next)
            });
            if let (Some(next), Some(window)) = (zoom, window) {
                let _ = window.set_zoom(next);
            }
        }
        _ => {
            if let Some(window) = window {
                let _ = app.emit_to(window.label(), "app-menu", id);
            }
        }
    }
}

// Native context menu, audited against `src/main/contextMenu.js`
// and the `contextMenuOptions` prepend/append in
// `src/main/index.js`. Electron builds the item list in the main
// process and the renderer draws it; here the shell pops a native
// Tauri menu (`WebviewWindow::popup_menu_at`) and routes `ctx-*`
// clicks through the same `on_menu_event` as the app menu. Tab
// actions are emitted as `context-menu` events for the renderer,
// which owns the tab strip (like `app-menu`); window, download,
// and clipboard actions run in the shell. Not ported: tab-strip
// items (pin/move/group/close, they need the renderer's tab
// model), external search engines, and the Invidious copy link
// (the shell does not know the renderer's backend preference).
// Labels are English until the shell reads locale files, like the
// application menu.

/// Electron's `SEARCH_CHAR_LIMIT` (`src/constants.js`): longer
/// selections get a disabled search item.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
const CONTEXT_MENU_SEARCH_CHAR_LIMIT: usize = 100;

/// Sanitized right-click parameters, mirroring the
/// `CONTEXT_MENU_OPEN` handler's normalization in
/// `src/main/contextMenu.js` (finite coordinates, string fields,
/// link title trimmed and capped at 1000 chars, media type
/// allowlist, boolean edit flags), plus length caps so a renderer
/// cannot hand the shell unbounded strings.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Clone, Debug, Default, PartialEq)]
struct ContextMenuParams {
    x: f64,
    y: f64,
    link_url: String,
    link_title: String,
    /// The in-app hash route (`#/watch?v=...`) when the link points
    /// into this app, as Electron's `isInAppUrl` decides.
    link_route: Option<String>,
    src_url: String,
    is_image: bool,
    selection: String,
    is_editable: bool,
    can_cut: bool,
    can_copy: bool,
    can_paste: bool,
    can_select_all: bool,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct ContextMenuPending {
    window_label: String,
    params: ContextMenuParams,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn context_menu_text(value: Option<&Value>, cap: usize) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .take(cap)
        .collect()
}

/// The in-app route of a clicked link, or `None` for external
/// links. In-app means the link is a bare hash route or shares
/// the page's base (the Tauri asset origin / `index.html`), like
/// Electron comparing the parts before `#`; the route must also
/// pass `validate_window_route`, so a crafted hash cannot smuggle
/// a path escape into a new window.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn context_menu_route(link_url: &str, page_url: &str) -> Option<String> {
    let hash = link_url.find("#/")?;
    let (base, route) = link_url.split_at(hash);
    let page_base = page_url.split('#').next().unwrap_or_default();
    let in_app = base.is_empty()
        || base == page_base
        || base.ends_with("index.html")
        || base.starts_with("tauri://")
        || base.starts_with("http://tauri.localhost")
        || base.starts_with("https://tauri.localhost");
    (in_app && validate_window_route(Some(route)).is_ok()).then(|| route.to_string())
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn sanitize_context_menu_params(raw: &Value) -> ContextMenuParams {
    let coordinate = |key: &str| {
        raw.get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
            .clamp(-10_000.0, 10_000.0)
    };
    let flag = |key: &str| {
        raw.get("editFlags")
            .and_then(|flags| flags.get(key))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    let link_url = context_menu_text(raw.get("linkURL"), 4096);
    let page_url = context_menu_text(raw.get("pageURL"), 4096);
    ContextMenuParams {
        x: coordinate("x"),
        y: coordinate("y"),
        link_route: context_menu_route(&link_url, &page_url),
        link_url,
        link_title: context_menu_text(raw.get("linkTitle"), 1000)
            .trim()
            .to_string(),
        src_url: context_menu_text(raw.get("srcURL"), 4096),
        is_image: raw.get("mediaType").and_then(Value::as_str) == Some("image"),
        selection: context_menu_text(raw.get("selectionText"), 100_000),
        is_editable: raw
            .get("isEditable")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        can_cut: flag("canCut"),
        can_copy: flag("canCopy"),
        can_paste: flag("canPaste"),
        can_select_all: flag("canSelectAll"),
    }
}

/// One menu row. `Predefined` rows are Tauri's native edit items
/// (they act on the focused widget and cannot be disabled, so
/// they only appear when the edit flag allows them, where
/// Electron shows them disabled); `Action` rows carry a `ctx-*`
/// id routed by `handle_context_menu_event`.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Clone, Debug, PartialEq)]
enum ContextMenuItem {
    Action {
        id: &'static str,
        label: String,
        enabled: bool,
    },
    Predefined(&'static str),
    Separator,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn context_menu_action(id: &'static str, label: &str) -> ContextMenuItem {
    ContextMenuItem::Action {
        id,
        label: label.to_string(),
        enabled: true,
    }
}

/// Whether a link may be copied as-is: http(s) only, no
/// whitespace or control characters (Electron copies any external
/// `linkURL`; the shell does not put `javascript:` and friends on
/// the clipboard).
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn copyable_link(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// Selection label text, truncated like
/// `truncateSelectionForLabel` (30 graphemes in Electron; chars
/// here, the shell has no grapheme segmenter).
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn selection_label(selection: &str) -> String {
    let mut label: String = selection.chars().take(30).collect();
    if selection.chars().count() > 30 {
        label = format!("{}…", label.trim_end());
    }
    label
}

/// The item list for one right-click, in Electron's order:
/// prepend (open link in tab/incognito/window, select all in
/// text fields), defaults (cut/copy/paste, image items), append
/// (copy link, search selection). Empty groups and their
/// separators are dropped, like `removeUnusedContextMenuItems`.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn context_menu_spec(params: &ContextMenuParams) -> Vec<ContextMenuItem> {
    let has_selection = !params.selection.is_empty();
    let mut groups: Vec<Vec<ContextMenuItem>> = Vec::new();
    let mut prepend = Vec::new();
    if params.link_route.is_some() {
        prepend.push(context_menu_action("ctx-open-tab", "Open in a New Tab"));
        prepend.push(context_menu_action(
            "ctx-open-incognito-tab",
            "Open in an Incognito Tab",
        ));
        prepend.push(context_menu_action(
            "ctx-open-window",
            "Open in a New Window",
        ));
    }
    if params.is_editable && params.can_select_all {
        prepend.push(ContextMenuItem::Predefined("select-all"));
    }
    groups.push(prepend);

    let mut edit = Vec::new();
    if params.is_editable && params.can_cut && has_selection {
        edit.push(ContextMenuItem::Predefined("cut"));
    }
    if (params.is_editable || has_selection) && params.can_copy && has_selection {
        edit.push(ContextMenuItem::Predefined("copy"));
    }
    if params.is_editable && params.can_paste {
        edit.push(ContextMenuItem::Predefined("paste"));
    }
    groups.push(edit);

    let mut image = Vec::new();
    if params.is_image && copyable_link(&params.src_url) {
        image.push(context_menu_action("ctx-save-image", "Save Image As…"));
        image.push(context_menu_action("ctx-copy-image", "Copy Image"));
        image.push(context_menu_action(
            "ctx-copy-image-address",
            "Copy Image Address",
        ));
    }
    groups.push(image);

    let mut append = Vec::new();
    if let Some(route) = &params.link_route {
        if youtube_link_for_route(route).is_some() {
            append.push(context_menu_action(
                "ctx-copy-youtube-link",
                "Copy YouTube Link",
            ));
        }
    } else if copyable_link(&params.link_url) {
        append.push(context_menu_action("ctx-copy-link", "Copy Link"));
    }
    let selection = params.selection.trim();
    if !selection.is_empty() && !params.is_editable && params.link_route.is_none() {
        let label = selection_label(selection);
        let short_enough = selection.chars().count() <= CONTEXT_MENU_SEARCH_CHAR_LIMIT;
        for (id, verb) in [
            ("ctx-search-tab", "in a New Tab"),
            ("ctx-search-window", "in a New Window"),
        ] {
            append.push(ContextMenuItem::Action {
                id,
                label: if short_enough {
                    format!("Search \"{label}\" {verb}")
                } else {
                    format!(
                        "\"{label}\" is too long for search (> {CONTEXT_MENU_SEARCH_CHAR_LIMIT} chars)"
                    )
                },
                enabled: short_enough,
            });
        }
    }
    groups.push(append);

    let mut items = Vec::new();
    for group in groups.into_iter().filter(|group| !group.is_empty()) {
        if !items.is_empty() {
            items.push(ContextMenuItem::Separator);
        }
        items.extend(group);
    }
    items
}

/// The YouTube address of a shareable in-app route, mirroring
/// `transformOpenTubeXRouteUrl(route, true)` for the routes
/// `isShareableOpenTubeXRoute` accepts; `None` for the rest
/// (user playlists, other platforms' searches, plain pages).
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn youtube_link_for_route(route: &str) -> Option<String> {
    let route = route.strip_prefix('#').unwrap_or(route);
    let (path, query) = route.split_once('?').unwrap_or((route, ""));
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let param = |key: &str| {
        query.split('&').find_map(|pair| {
            let (name, value) = pair.split_once('=')?;
            (name == key).then(|| value.to_string())
        })
    };
    // Route ids are already URL-safe (validate_window_route); a
    // segment with anything else is not a shareable id.
    let id = segments.get(1).copied().filter(|id| {
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'%'))
    })?;
    match segments.first().copied() {
        Some("watch") => {
            let mut url = format!("https://youtu.be/{id}");
            let mut extra = Vec::new();
            if let Some(playlist) = param("playlistId") {
                if param("playlistType").as_deref() != Some("user") {
                    extra.push(format!("list={playlist}"));
                }
            }
            if let Some(timestamp) = param("timestamp") {
                extra.push(format!("t={timestamp}"));
            }
            if !extra.is_empty() {
                url = format!("{url}?{}", extra.join("&"));
            }
            Some(url)
        }
        Some("channel") => {
            let section = segments.get(2).and_then(|tab| match *tab {
                "videos" => Some("videos"),
                "shorts" => Some("shorts"),
                "live" => Some("streams"),
                "playlists" => Some("playlists"),
                "podcasts" => Some("podcasts"),
                "courses" => Some("courses"),
                "releases" => Some("releases"),
                "community" => Some("community"),
                "about" => Some("about"),
                _ => None,
            });
            Some(match section {
                Some(section) => format!("https://www.youtube.com/channel/{id}/{section}"),
                None => format!("https://www.youtube.com/channel/{id}"),
            })
        }
        Some("playlist") if param("playlistType").as_deref() != Some("user") => {
            Some(format!("https://www.youtube.com/playlist?list={id}"))
        }
        Some("hashtag") => Some(format!("https://www.youtube.com/hashtag/{id}")),
        Some("post") => Some(format!("https://www.youtube.com/post/{id}")),
        Some("search") if param("platform").as_deref() == Some("youtube") => {
            Some(format!("https://www.youtube.com/results?search_query={id}"))
        }
        _ => None,
    }
}

/// Percent-encodes a search selection for the `#/search/...`
/// route, leaving only unreserved characters, so the result
/// always passes `validate_window_route`.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn percent_encode_component(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Windows that may open the native context menu and whose
/// pending click may execute: renderers only, not the `po-token`
/// mint window. The pending slot is global, so an ungated open
/// could overwrite a real right-click's parameters and turn the
/// user's menu click into an attacker-chosen download.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn context_menu_window_allowed(label: &str) -> bool {
    cast_discovery::renderer_window(label)
}

/// Pops the native context menu for one right-click and stores
/// its parameters for the click that follows. Returns whether a
/// menu was shown; an empty item list shows nothing, like
/// Electron's renderer dropping an empty menu. Desktop only.
#[tauri::command]
fn context_menu_open(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    parameters: Value,
) -> Result<bool, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
        if !context_menu_window_allowed(window.label()) {
            return Err("unknown window".to_string());
        }
        let params = sanitize_context_menu_params(&parameters);
        let spec = context_menu_spec(&params);
        if spec.is_empty() {
            return Ok(false);
        }
        // Keep the built items alive until the popup returns;
        // the refs handed to Menu::with_items borrow them.
        let mut actions: Vec<MenuItem<tauri::Wry>> = Vec::new();
        let mut predefined: Vec<PredefinedMenuItem<tauri::Wry>> = Vec::new();
        for item in &spec {
            match item {
                ContextMenuItem::Action { id, label, enabled } => actions.push(
                    MenuItem::with_id(&app, *id, label, *enabled, None::<&str>)
                        .map_err(|e| e.to_string())?,
                ),
                ContextMenuItem::Predefined(kind) => predefined.push(
                    match *kind {
                        "cut" => PredefinedMenuItem::cut(&app, None),
                        "copy" => PredefinedMenuItem::copy(&app, None),
                        "paste" => PredefinedMenuItem::paste(&app, None),
                        "select-all" => PredefinedMenuItem::select_all(&app, None),
                        _ => PredefinedMenuItem::separator(&app),
                    }
                    .map_err(|e| e.to_string())?,
                ),
                ContextMenuItem::Separator => {
                    predefined.push(PredefinedMenuItem::separator(&app).map_err(|e| e.to_string())?)
                }
            }
        }
        let mut action_iter = actions.iter();
        let mut predefined_iter = predefined.iter();
        let refs: Vec<&dyn tauri::menu::IsMenuItem<_>> =
            spec.iter()
                .map(|item| match item {
                    ContextMenuItem::Action { .. } => {
                        action_iter.next().expect("built above") as &dyn tauri::menu::IsMenuItem<_>
                    }
                    _ => predefined_iter.next().expect("built above")
                        as &dyn tauri::menu::IsMenuItem<_>,
                })
                .collect();
        let menu = Menu::with_items(&app, &refs).map_err(|e| e.to_string())?;
        {
            let mut pending = state
                .pending_context_menu
                .lock()
                .map_err(|e| e.to_string())?;
            *pending = Some(ContextMenuPending {
                window_label: window.label().to_string(),
                params: params.clone(),
            });
        }
        window
            .popup_menu_at(&menu, tauri::LogicalPosition::new(params.x, params.y))
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (&app, &window, &state, &parameters);
        Err("context menus are desktop-only".to_string())
    }
}

/// Clipboard write through the renderer (the shell has no
/// clipboard plugin; adding one is a Cargo change outside this
/// file). The text goes through JSON quoting, never raw
/// interpolation. Best-effort: a webview that denies clipboard
/// access drops it, where Electron's main-process clipboard
/// always lands.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn copy_text_via_renderer(window: &tauri::WebviewWindow, text: &str) {
    let quoted = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let _ = window.eval(format!(
        "navigator.clipboard?.writeText({quoted}).catch(()=>{{}});"
    ));
}

/// Routes one `ctx-*` context-menu click against the stored
/// right-click parameters. Unknown ids and clicks with no stored
/// menu are ignored, like Electron's execute handler dropping a
/// stale session.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn handle_context_menu_event(app: &tauri::AppHandle, id: &str) {
    use tauri::{Emitter, Manager};
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let pending = state
        .pending_context_menu
        .lock()
        .ok()
        .and_then(|mut pending| pending.take());
    let Some(pending) = pending else {
        return;
    };
    if !context_menu_window_allowed(&pending.window_label) {
        return;
    }
    let params = &pending.params;
    let window = app.get_webview_window(&pending.window_label);
    let emit_tab = |action: &str, route: &str, incognito: bool| {
        let _ = app.emit_to(
            &pending.window_label,
            "context-menu",
            serde_json::json!({
                "action": action,
                "route": route,
                "title": params.link_title,
                "incognito": incognito,
            }),
        );
    };
    match id {
        "ctx-open-tab" => {
            if let Some(route) = &params.link_route {
                emit_tab("open-in-new-tab", route, false);
            }
        }
        "ctx-open-incognito-tab" => {
            if let Some(route) = &params.link_route {
                emit_tab("open-in-new-tab", route, true);
            }
        }
        "ctx-open-window" => {
            if let Some(route) = &params.link_route {
                if let Ok(app_route) = validate_window_route(Some(route)) {
                    let _ = open_app_window(app, &app_route);
                }
            }
        }
        "ctx-save-image" => {
            // Same download path as the renderer's download
            // command: Downloads folder, sanitized name, job
            // listed in download_list. Errors (non-http image)
            // drop silently; the item only shows for http(s).
            let _ = download_start_inner(
                app.clone(),
                app.state::<AppState>(),
                params.src_url.clone(),
                None,
            );
        }
        "ctx-copy-image" => {
            if let Some(window) = &window {
                let quoted =
                    serde_json::to_string(&params.src_url).unwrap_or_else(|_| "\"\"".to_string());
                let _ = window.eval(format!(
                    "fetch({quoted}).then(r=>r.blob()).then(b=>navigator.clipboard.write(\
                     [new ClipboardItem({{[b.type]:b}})])).catch(()=>{{}});"
                ));
            }
        }
        "ctx-copy-image-address" => {
            if let Some(window) = &window {
                copy_text_via_renderer(window, &params.src_url);
            }
        }
        "ctx-copy-link" => {
            if let Some(window) = &window {
                copy_text_via_renderer(window, &params.link_url);
            }
        }
        "ctx-copy-youtube-link" => {
            if let (Some(window), Some(url)) = (
                &window,
                params
                    .link_route
                    .as_deref()
                    .and_then(youtube_link_for_route),
            ) {
                copy_text_via_renderer(window, &url);
            }
        }
        "ctx-search-tab" => {
            let route = format!(
                "#/search/{}",
                percent_encode_component(params.selection.trim())
            );
            emit_tab("open-in-new-tab", &route, false);
        }
        "ctx-search-window" => {
            let route = format!(
                "#/search/{}",
                percent_encode_component(params.selection.trim())
            );
            if let Ok(app_route) = validate_window_route(Some(&route)) {
                let _ = open_app_window(app, &app_route);
            }
        }
        _ => {}
    }
}

/// The link a first launch opens in the main window, if any.
/// `--new-window` alone opens nothing extra: the main window is
/// the new window. Only normalized http(s) links survive, as in
/// Electron's `getLinkUrl` startup handling.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn first_launch_link(args: &[String]) -> Option<String> {
    match parity_audit::classify_launch_args(args, false) {
        parity_audit::LaunchAction::OpenInExisting(url)
        | parity_audit::LaunchAction::OpenInNewWindow(url) => Some(url),
        parity_audit::LaunchAction::FocusExisting | parity_audit::LaunchAction::NewWindow => None,
    }
}

/// A boolean setting document's value (`{_id, value}` in the
/// settings datastore), or `None` when absent or not a boolean,
/// so the caller falls back to the Electron default.
fn bool_setting_value(doc_data: Option<&str>) -> Option<bool> {
    serde_json::from_str::<Value>(doc_data?)
        .ok()?
        .get("value")?
        .as_bool()
}

/// One boolean setting from the settings datastore, like
/// Electron's `readSetting`. Any read failure is `None`, so the
/// caller falls back to the Electron default; never a launch
/// failure.
fn bool_setting(app: &tauri::AppHandle, key: &str) -> Option<bool> {
    use tauri::Manager;
    let state = app.try_state::<AppState>()?;
    with_datastore(&state.data_dir, &state.opened, "settings", |entry| {
        Ok(entry
            .store
            .get(&DocId::Text(key.to_string()))
            .map_err(|e| e.to_string())?
            .and_then(|doc| bool_setting_value(Some(&doc.data))))
    })
    .ok()
    .flatten()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn string_setting(app: &tauri::AppHandle, key: &str) -> Option<String> {
    use tauri::Manager;
    let state = app.try_state::<AppState>()?;
    with_datastore(&state.data_dir, &state.opened, "settings", |entry| {
        Ok(entry
            .store
            .get(&DocId::Text(key.to_string()))
            .map_err(|e| e.to_string())?
            .and_then(|doc| {
                serde_json::from_str::<Value>(&doc.data)
                    .ok()?
                    .get("value")?
                    .as_str()
                    .map(str::to_string)
            }))
    })
    .ok()
    .flatten()
}

/// Whether deep links open in a new window
/// (`openDeepLinksInNewWindow`, default false).
fn open_deep_links_in_new_window(app: &tauri::AppHandle) -> bool {
    bool_setting(app, "openDeepLinksInNewWindow").unwrap_or(false)
}

/// The tray preference one settings document names, or `None`
/// for any other setting. `value: None` (the document was
/// removed) restores that preference's Electron default from
/// `settingsDefaults.js`: tray on, hide-to-tray off.
fn tray_preference_update(id: &str, value: Option<bool>) -> Option<tray::TrayPreferences> {
    let update = tray::TrayPreferences::default();
    match id {
        "useTrayIcon" => Some(tray::TrayPreferences {
            use_tray_icon: Some(value.unwrap_or(true)),
            ..update
        }),
        "hideToTrayOnClose" => Some(tray::TrayPreferences {
            hide_to_tray_on_close: Some(value.unwrap_or(false)),
            ..update
        }),
        "hideToTrayOnMinimize" => Some(tray::TrayPreferences {
            hide_to_tray_on_minimize: Some(value.unwrap_or(false)),
            ..update
        }),
        _ => None,
    }
}

/// The tray preferences stored at startup, Electron's
/// `startupSetting` reads before `tray.configure`. An absent or
/// unreadable setting stays `None`, which keeps the tray's
/// Electron default for it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn startup_tray_preferences(app: &tauri::AppHandle) -> tray::TrayPreferences {
    tray::TrayPreferences {
        use_tray_icon: bool_setting(app, "useTrayIcon"),
        hide_to_tray_on_close: bool_setting(app, "hideToTrayOnClose"),
        hide_to_tray_on_minimize: bool_setting(app, "hideToTrayOnMinimize"),
    }
}

/// Applies a tray preference change on the main thread, where
/// tray and menu handles belong; the datastore commands that
/// call this run off it. A no-op on mobile, where there is no
/// tray.
fn apply_tray_preferences(app: &tauri::AppHandle, update: tray::TrayPreferences) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let handle = app.clone();
        // The document is already stored, so a failed dispatch
        // cannot fail the command; report it instead of letting
        // the tray silently keep the old preference.
        if let Err(error) = app.run_on_main_thread(move || tray::configure(&handle, update)) {
            eprintln!("OpenTubeX: tray preference not applied: {error}");
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = (app, update);
}

/// Queues one pending entry for `label`, refusing a label no
/// longer in Tauri's window registry. `registered` is only
/// called under the pending lock, like the `tab_session_save`
/// guard: the destroy cleanup takes the same lock before
/// dropping the entry, and the label leaves the registry
/// before the `Destroyed` handlers run, so either this queue
/// finishes first and the cleanup removes what it queued, or
/// the cleanup already ran and the registry check refuses
/// queueing for the dead label. Checking without the lock
/// would let the cleanup slip between check and insert and
/// strand the entry where no renderer can take it. With
/// `overwrite` false an entry already queued wins; with it
/// true the new entry replaces the queued one, like a later
/// deep link. Returns whether the entry was queued; a
/// poisoned lock queues nothing.
fn queue_pending<T>(
    pending: &Mutex<HashMap<String, T>>,
    label: &str,
    value: T,
    overwrite: bool,
    registered: impl FnOnce() -> bool,
) -> bool {
    let Ok(mut pending) = pending.lock() else {
        return false;
    };
    if !registered() || (!overwrite && pending.contains_key(label)) {
        return false;
    }
    pending.insert(label.to_string(), value);
    true
}

/// Queues a normalized deep link for one window and emits it as
/// `deep-link` for a renderer that is already listening. Raw
/// launch arguments never reach the renderer. A window
/// destroyed after the caller picked its label queues
/// nothing (see `queue_pending`); the emit to its dead label
/// reaches no renderer either way.
fn deliver_deep_link(app: &tauri::AppHandle, label: &str, url: String) {
    use tauri::{Emitter, Manager};
    if let Some(state) = app.try_state::<AppState>() {
        queue_pending(&state.pending_deep_links, label, url.clone(), true, || {
            app.get_webview_window(label).is_some()
        });
    }
    let _ = app.emit_to(label, "deep-link", url);
}

/// Drops one destroyed window's queued deep link, sync-deletion
/// prompt, and tab-session claim, so none outlives the window
/// it belongs to. The other windows' entries stay. The claim
/// lock recovers from poison like `claimed_sessions`: honoring
/// the poison would keep a dead window's claim and let a reused
/// label resurrect its session file.
fn drop_destroyed_window_pending(
    pending_deep_links: &Mutex<HashMap<String, String>>,
    pending_sync_deletions: &Mutex<PendingSyncDeletions>,
    claimed_tab_sessions: &Mutex<HashSet<String>>,
    label: &str,
) {
    if let Ok(mut pending) = pending_deep_links.lock() {
        pending.remove(label);
    }
    if let Ok(mut pending) = pending_sync_deletions.lock() {
        pending.slots.remove(label);
    }
    claimed_tab_sessions
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(label);
}

/// Drops one destroyed window's presentation state, so its mode
/// and saved geometry neither accumulate nor pass to a later
/// window reusing the label. A poisoned lock is skipped like
/// the pending maps above: `presentation_apply` already errors
/// on it, so the entry is unreachable either way.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn drop_destroyed_window_presentation(
    presentation: &Mutex<HashMap<String, PresentationWindowState>>,
    label: &str,
) {
    if let Ok(mut presentations) = presentation.lock() {
        presentations.remove(label);
    }
}

/// The renderer window a handoff (second-instance, or an
/// OS-delivered deep link on macOS) goes to:
/// `main` while it lives (the behavior before this fallback),
/// else the oldest surviving `window-<n>`. `main` can be
/// destroyed while other windows live: `window_close` and the
/// menu's close-window close any renderer window, nothing in
/// `on_window_event` prevents the close (hide-to-tray aside,
/// which hides instead of destroying), and nothing exits or
/// recreates `main` when it is destroyed, so a handoff to `main`
/// alone would focus nothing and queue its deep link where no
/// renderer can take it. Non-renderer windows (the `po-token`
/// mint window, `rumble-challenge`) are never targets, the
/// same label rule `require_renderer` applies. Ids only grow,
/// so the smallest `n` is the oldest window; canonical digits
/// compare by length, then lexically, so no parse can overflow.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn second_instance_target_label<'a>(labels: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    labels
        .into_iter()
        .filter(|label| cast_discovery::renderer_window(label))
        .min_by_key(|label| match label.strip_prefix("window-") {
            Some(number) => (1, number.len(), number),
            None => (0, 0, ""),
        })
}

/// Focuses the handoff target and returns its label, or logs
/// and returns `None` when no renderer window is open, so a
/// dropped focus or deep link is never silent.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn focus_existing_window(app: &tauri::AppHandle) -> Option<String> {
    use tauri::Manager;
    let mut windows = app.webview_windows();
    let Some(label) =
        second_instance_target_label(windows.keys().map(String::as_str)).map(str::to_owned)
    else {
        eprintln!("OpenTubeX: handoff dropped: no renderer window is open");
        return None;
    };
    // The label came from this map, so the window is in it.
    let window = windows.remove(&label)?;
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    Some(label)
}

/// Runs one second-instance handoff like Electron's
/// `second-instance` handler: classify first, so `--new-window`
/// keeps its link, the new-window setting is honored, and flags
/// or file paths open nothing.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn handle_second_instance(app: &tauri::AppHandle, args: &[String]) {
    use parity_audit::LaunchAction;
    match parity_audit::classify_launch_args(args, open_deep_links_in_new_window(app)) {
        LaunchAction::FocusExisting => {
            let _ = focus_existing_window(app);
        }
        LaunchAction::OpenInExisting(url) => {
            if let Some(label) = focus_existing_window(app) {
                deliver_deep_link(app, &label, url);
            }
        }
        LaunchAction::NewWindow => {
            if open_app_window(app, "index.html").is_err() {
                let _ = focus_existing_window(app);
            }
        }
        LaunchAction::OpenInNewWindow(url) => match open_app_window(app, "index.html") {
            Ok(label) => deliver_deep_link(app, &label, url),
            // At the window limit the link still opens, in the
            // existing window the handoff would have focused.
            Err(_) => {
                if let Some(label) = focus_existing_window(app) {
                    deliver_deep_link(app, &label, url);
                }
            }
        },
    }
}

/// OS-delivered deep link (macOS/mobile): the new-window
/// setting opens a window on macOS like second-instance does;
/// mobile has the one window and stays in main. On macOS the
/// existing-window target (and the fallback when opening a
/// new window fails) is the same handoff target second-instance
/// uses: `main` while it lives, else the oldest surviving
/// renderer, focused. With no renderer open the link is
/// dropped and logged instead of queued for a destroyed `main`
/// no renderer can take it from.
#[cfg(any(target_os = "macos", target_os = "android", target_os = "ios"))]
fn deliver_os_deep_link(app: &tauri::AppHandle, action: parity_audit::LaunchAction) {
    use parity_audit::LaunchAction;
    match action {
        LaunchAction::OpenInExisting(url) => {
            #[cfg(target_os = "macos")]
            if let Some(label) = focus_existing_window(app) {
                deliver_deep_link(app, &label, url);
            }
            #[cfg(not(target_os = "macos"))]
            deliver_deep_link(app, "main", url);
        }
        LaunchAction::OpenInNewWindow(url) => {
            #[cfg(target_os = "macos")]
            match open_app_window(app, "index.html") {
                Ok(label) => deliver_deep_link(app, &label, url),
                Err(_) => {
                    if let Some(label) = focus_existing_window(app) {
                        deliver_deep_link(app, &label, url);
                    }
                }
            }
            #[cfg(not(target_os = "macos"))]
            deliver_deep_link(app, "main", url);
        }
        _ => {}
    }
}

/// Takes the calling window's queued deep link, if any. The
/// renderer calls this once on startup; later links arrive as
/// `deep-link` events. Taking clears the queue entry.
#[tauri::command]
fn deep_link_take(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Option<String> {
    if require_renderer(&window).is_err() {
        return None;
    }
    state.pending_deep_links.lock().ok()?.remove(window.label())
}

/// One display label from a sync-deletion prompt, cleaned like
/// the renderer's `clean_display_text`: control and bidi
/// characters dropped before the cap, trimmed, `None` when
/// nothing is left. The shell cleans before emitting so the
/// pending copy it records a decision against is the same text
/// the user was shown.
fn clean_sync_deletion_text(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{202a}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{feff}'
                )
        })
        .take(max_chars)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Normalizes a sync-deletion review (`{collection, scopeName?,
/// deleted, previous, items: [{id, name}]}`) for the renderer,
/// mirroring its `sync_deletion_prompt_from_value` caps: counts
/// capped, `previous` clamped up to `deleted`, at most 50 items
/// deduplicated by id. `None` when the document names no
/// collection or deletes nothing, so no empty review is raised.
fn sanitize_sync_deletion_prompt(value: &Value) -> Option<Value> {
    let collection = clean_sync_deletion_text(value.get("collection")?.as_str()?, 80)?;
    let count = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .map(|count| count.min(10_000_000))
    };
    let deleted = count("deleted").filter(|deleted| *deleted > 0)?;
    let previous = count("previous").unwrap_or(deleted).max(deleted);
    let mut items: Vec<Value> = Vec::new();
    if let Some(rows) = value.get("items").and_then(Value::as_array) {
        for row in rows.iter().take(200) {
            if items.len() >= 50 {
                break;
            }
            let Some(id) = row
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| clean_sync_deletion_text(id, 200))
            else {
                continue;
            };
            if items.iter().any(|item| item["id"].as_str() == Some(&id)) {
                continue;
            }
            let name = row
                .get("name")
                .and_then(Value::as_str)
                .and_then(|name| clean_sync_deletion_text(name, 200))
                .unwrap_or_else(|| id.clone());
            items.push(serde_json::json!({ "id": id, "name": name }));
        }
    }
    let mut prompt = serde_json::json!({
        "collection": collection,
        "deleted": deleted,
        "previous": previous,
        "items": items,
    });
    if let Some(scope_name) = value
        .get("scopeName")
        .and_then(Value::as_str)
        .and_then(|name| clean_sync_deletion_text(name, 120))
    {
        prompt["scopeName"] = Value::String(scope_name);
    }
    Some(prompt)
}

/// One queued sync-deletion prompt plus the generation that
/// identifies this raising of it. Two prompts can sanitize to
/// identical contents (the same collection losing the same
/// items twice), so contents alone cannot tell a caller which
/// prompt is its own; the generation can. It stays shell-side:
/// the renderer and the persisted decision keep seeing only
/// the prompt itself.
#[derive(Clone, Debug)]
struct PendingSyncDeletion {
    generation: u64,
    prompt: Value,
}

/// One window's sync-deletion slot: the latest generation
/// queued for the label, and its prompt while it still waits
/// for a decision. The slot outlives the prompt being taken
/// (`prompt: None`) until the window is destroyed or a newer
/// prompt takes the slot, so a stale caller holding an older
/// generation can tell its prompt was superseded even when
/// the newer one has already been resolved and the slot
/// looks empty again.
struct SyncDeletionSlot {
    generation: u64,
    prompt: Option<Value>,
}

/// Every window's sync-deletion slot, plus the generation
/// source. Generations only grow and are never reused, also
/// across a label being destroyed and reused, so a generation
/// names one prompt for the whole process. A poisoned lock
/// queues, takes, and removes nothing, like `queue_pending`.
#[derive(Default)]
struct PendingSyncDeletions {
    next_generation: u64,
    slots: HashMap<String, SyncDeletionSlot>,
}

impl PendingSyncDeletions {
    /// Queues `prompt` for `label` under a fresh generation,
    /// refusing a label no longer in the window registry or a
    /// window already deciding a prompt, so the items under
    /// review cannot swap mid-choice. `registered` is called
    /// with the pending lock held, like `queue_pending`'s, so a
    /// destroy interleaving with the queue cannot strand the
    /// review where no decision can ever reach it. Returns the
    /// queued prompt's generation, or `None` when refused; a
    /// refused queue consumes no generation, so it cannot
    /// supersede the prompt already there.
    fn queue(
        &mut self,
        label: &str,
        prompt: Value,
        registered: impl FnOnce() -> bool,
    ) -> Option<u64> {
        if !registered() || matches!(self.slots.get(label), Some(slot) if slot.prompt.is_some()) {
            return None;
        }
        // Refuse rather than wrap onto a generation some stale
        // caller might still hold.
        let generation = self.next_generation.checked_add(1)?;
        self.next_generation = generation;
        self.slots.insert(
            label.to_string(),
            SyncDeletionSlot {
                generation,
                prompt: Some(prompt),
            },
        );
        Some(generation)
    }

    /// Takes `label`'s waiting prompt, leaving its generation
    /// behind in the slot (see `SyncDeletionSlot`). `None`
    /// when no prompt waits: never raised, already taken, or
    /// the window destroyed.
    fn take(&mut self, label: &str) -> Option<PendingSyncDeletion> {
        let slot = self.slots.get_mut(label)?;
        let prompt = slot.prompt.take()?;
        Some(PendingSyncDeletion {
            generation: slot.generation,
            prompt,
        })
    }

    /// A clone of `label`'s waiting prompt, for re-emitting
    /// it to a renderer whose `sync-deletion` listener was
    /// not registered yet when `deliver_sync_deletion`
    /// emitted (first launch, reload): that emit reports
    /// success and reaches nobody, and without this the
    /// prompt would wait unseen, blocking every later
    /// review for the window until it is destroyed. The
    /// prompt stays queued under its generation; only
    /// `take` (through a resolve) ends the review, so
    /// re-emitting can never decide or supersede it.
    /// `None` when no prompt waits, like `take`.
    fn waiting_prompt(&self, label: &str) -> Option<Value> {
        self.slots.get(label)?.prompt.clone()
    }

    /// Drops `label`'s slot only while it still queues the
    /// prompt of `generation`: the failed-emit cleanup. A
    /// newer prompt that took the slot meanwhile, identical
    /// contents or not, is not the caller's to delete, and
    /// neither is the tombstone of a prompt already taken,
    /// whose resolve may still requeue it after a failed
    /// decision write.
    fn remove_queued(&mut self, label: &str, generation: u64) {
        if matches!(
            self.slots.get(label),
            Some(slot) if slot.generation == generation && slot.prompt.is_some()
        ) {
            self.slots.remove(label);
        }
    }

    /// Confirms an emitted prompt is still this generation's
    /// waiting (or already taken) review in a live window.
    /// `deliver_sync_deletion` emits outside the pending lock,
    /// so the window can be destroyed while the emit runs:
    /// the cleanup then removes the slot, or the label leaves
    /// the registry before the cleanup gets the lock, and an
    /// emit that still reported success reached no renderer
    /// that can decide it. Reporting that delivery as raised
    /// would leave the merge waiting on a review that no
    /// longer exists; instead the prompt is dropped (only
    /// this generation, like `remove_queued`) and the caller
    /// hears the delivery failed, so it can raise the review
    /// again elsewhere. A prompt already taken confirms
    /// without the registry check: the renderer plainly
    /// received it and its resolve is what took it.
    /// `registered` is called with the pending lock held,
    /// like `queue`'s.
    fn confirm_delivered(
        &mut self,
        label: &str,
        generation: u64,
        registered: impl FnOnce() -> bool,
    ) -> bool {
        let confirmed = match self.slots.get(label) {
            Some(slot) if slot.generation == generation => slot.prompt.is_none() || registered(),
            _ => false,
        };
        if !confirmed {
            self.remove_queued(label, generation);
        }
        confirmed
    }

    /// Puts a taken prompt back after its decision failed to
    /// persist, under its original generation, but only into
    /// its own still-empty slot: a newer prompt delivered
    /// while the write ran keeps the slot whether it still
    /// waits or was already resolved, and a destroyed window's
    /// slot is gone, so the prompt cannot strand under a dead
    /// label or resurrect under a reused one. `registered` is
    /// called with the pending lock held, like `queue`'s.
    /// Returns whether the prompt waits again.
    fn requeue(
        &mut self,
        label: &str,
        taken: PendingSyncDeletion,
        registered: impl FnOnce() -> bool,
    ) -> bool {
        if !registered() {
            return false;
        }
        let Some(slot) = self.slots.get_mut(label) else {
            return false;
        };
        if slot.generation != taken.generation || slot.prompt.is_some() {
            return false;
        }
        slot.prompt = Some(taken.prompt);
        true
    }
}

/// Raises one sync-deletion review in one window: queues the
/// sanitized prompt as that window's pending review and emits
/// it as `sync-deletion`, the `app-menu`/`deep-link` convention
/// of `emit_to` the owning label. The emitted prompt keeps its
/// established shape; the generation identifying this raising
/// stays in the shell. Refuses (and emits nothing) for a
/// non-renderer label, a label no longer in the window
/// registry, an invalid prompt, or a window already deciding
/// one, so the items under review cannot swap mid-choice; the
/// renderer applies the same rule. The registry check runs
/// under the pending lock (see `PendingSyncDeletions::queue`),
/// so a destroy interleaving with the queue cannot strand the
/// review where no decision can ever reach it. There is no
/// sync merge in the shell yet, so nothing calls this: it is
/// the seam that merge raises reviews through, and until then
/// no prompt is ever shown and no decision can be recorded.
#[allow(dead_code)] // no sync engine yet; the merge raises reviews through this
fn deliver_sync_deletion(app: &tauri::AppHandle, label: &str, prompt: &Value) -> bool {
    use tauri::{Emitter, Manager};
    if !valid_window_label(label) {
        return false;
    }
    let Some(prompt) = sanitize_sync_deletion_prompt(prompt) else {
        return false;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let generation = {
        let Ok(mut pending) = state.pending_sync_deletions.lock() else {
            return false;
        };
        let Some(generation) = pending.queue(label, prompt.clone(), || {
            app.get_webview_window(label).is_some()
        }) else {
            return false;
        };
        generation
    };
    if app.emit_to(label, "sync-deletion", prompt).is_err() {
        // The window went away between the check above and
        // the emit: no renderer saw the prompt, so the
        // pending entry must not wait for a later window
        // reusing the label to resolve it. Remove only this
        // generation, though: it may already have been
        // resolved, or the label reused and a new prompt
        // queued, while the emit ran, and that newer review
        // is not ours to delete, even when its contents are
        // identical to this one's.
        if let Ok(mut pending) = state.pending_sync_deletions.lock() {
            pending.remove_queued(label, generation);
        }
        return false;
    }
    // A successful emit is not yet a raised review: the
    // window may have been destroyed while the emit ran, in
    // which case the cleanup removed the pending entry (or
    // the label left the registry ahead of it) and no
    // renderer can decide this prompt. Confirm this
    // generation still waits in a live window before
    // reporting the delivery, so the merge re-raises the
    // review instead of waiting on one that is gone.
    let confirmed = match state.pending_sync_deletions.lock() {
        Ok(mut pending) => pending.confirm_delivered(label, generation, || {
            app.get_webview_window(label).is_some()
        }),
        Err(_) => false,
    };
    confirmed
}

/// The persisted record of one deletion-review decision, or
/// `None` for a choice outside `keep`/`delete`/`dismiss` (the
/// renderer's spellings). The prompt rides along so the sync
/// merge, once it exists, can check the decision still names
/// the deletion it is about to apply before acting on it.
fn sync_deletion_decision(choice: &str, prompt: Value, decided_at: u64) -> Option<Value> {
    if !matches!(choice, "keep" | "delete" | "dismiss") {
        return None;
    }
    Some(serde_json::json!({
        "choice": choice,
        "decidedAt": decided_at,
        "prompt": prompt,
    }))
}

/// Takes `label`'s pending review and persists its decision
/// through `write`; see `sync_deletion_resolve`.
fn resolve_sync_deletion(
    pending: &Mutex<PendingSyncDeletions>,
    label: &str,
    choice: &str,
    decided_at: u64,
    write: impl FnOnce(&Value) -> std::io::Result<()>,
    registered: impl FnOnce() -> bool,
) -> Result<bool, String> {
    // Validate before taking the pending review, so a malformed
    // choice cannot consume the prompt the user is deciding.
    if !matches!(choice, "keep" | "delete" | "dismiss") {
        return Err("unknown sync deletion choice".to_string());
    }
    // Hold the pending lock across the take and the decision
    // write, like `tab_session_save` holds the claim lock
    // across its write: the decision file is one global
    // record, so releasing the lock between take and rename
    // would let a newer prompt queue (the taken slot looks
    // empty), be decided, and land its decision first, only
    // for this older write to rename over it and resurrect a
    // superseded choice. The same hold keeps another
    // window's resolve and the destroy cleanup behind this
    // write, so decisions land in take order and the slot
    // this resolve requeues into on failure is still its
    // own. A window destroyed while the write runs is told
    // apart by the registry check in `requeue`, called under
    // the same lock: the label leaves the registry before
    // the `Destroyed` handlers run, so the cleanup waiting
    // on this lock removes the tombstone afterwards and the
    // prompt neither strands under the dead label nor
    // resurrects under a reused one. The write error is
    // returned either way, so the caller still learns this
    // decision never landed.
    let mut pending = pending
        .lock()
        .map_err(|_| "sync deletion state unavailable".to_string())?;
    let taken = pending
        .take(label)
        .ok_or_else(|| "no sync deletion review pending".to_string())?;
    let decision = sync_deletion_decision(choice, taken.prompt.clone(), decided_at)
        .ok_or_else(|| "unknown sync deletion choice".to_string())?;
    if let Err(error) = write(&decision) {
        pending.requeue(label, taken, registered);
        return Err(error.to_string());
    }
    Ok(true)
}

/// Records the calling window's deletion-review choice
/// (`keep`/`delete`/`dismiss`). The choice must name the
/// pending review this shell raised for that window: with none
/// pending (never raised, already resolved, or raised before a
/// restart) it refuses rather than recording a bare choice a
/// later merge could mistake for consent to its own deletion.
/// The last decision is kept at `sync-deletion-decision.json`
/// in the data dir, write-then-rename like the tab session;
/// nothing consumes it yet, because the shell has no sync
/// merge to keep, delete, or stay paused. A dismiss clears the
/// pending review the same way, so it may be raised again.
#[tauri::command]
fn sync_deletion_resolve(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    choice: String,
) -> Result<bool, String> {
    use tauri::Manager as _;
    require_renderer(&window)?;
    let decided_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let path = state.data_dir.join("sync-deletion-decision.json");
    // Per-window tmp name, like the tab session: two windows
    // resolving at once do not rename each other's file.
    let tmp = state.data_dir.join(format!(
        "sync-deletion-decision-{}.json.tmp",
        window.label()
    ));
    resolve_sync_deletion(
        &state.pending_sync_deletions,
        window.label(),
        &choice,
        decided_at,
        |decision| {
            std::fs::write(&tmp, decision.to_string()).and_then(|()| std::fs::rename(&tmp, &path))
        },
        || app.get_webview_window(window.label()).is_some(),
    )
}

/// Re-emits the calling window's waiting sync-deletion
/// prompt as `sync-deletion`, in its established shape, and
/// reports whether one was waiting. The renderer calls this
/// once its `sync-deletion` listener is registered, like
/// `deep_link_take` on startup: a prompt delivered before
/// that registration (or before a reload) emitted to no
/// listener and would otherwise wait unseen, blocking every
/// later review for the window. The prompt stays pending
/// under its generation; `sync_deletion_resolve` remains
/// the only way a decision lands. A prompt already taken
/// by a resolve re-emits nothing, so a late call cannot
/// resurrect a decided review, and the renderer ignores a
/// re-emit of the prompt it already shows.
#[tauri::command]
fn sync_deletion_reemit(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    use tauri::Emitter as _;
    require_renderer(&window)?;
    let prompt = state
        .pending_sync_deletions
        .lock()
        .map_err(|_| "sync deletion state unavailable".to_string())?
        .waiting_prompt(window.label());
    let Some(prompt) = prompt else {
        return Ok(false);
    };
    app.emit_to(window.label(), "sync-deletion", prompt)
        .map_err(|error| error.to_string())?;
    Ok(true)
}

/// The published app handle plus handoffs queued before setup
/// finished; one lock so publish and drain cannot race.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
type SecondInstanceSlot = Arc<Mutex<(Option<tauri::AppHandle>, Vec<Vec<String>>)>>;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Filled in during setup: the data dir for window-state saves
    // from the window-event handler, and the app handle the
    // single-instance listener uses to focus the main window.
    // The handle is published only once setup has built the
    // state and main window a handoff needs; until then the
    // listener queues handoffs beside it instead of answering
    // OK and dropping them.
    let state_dir: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let app_handle_slot: SecondInstanceSlot = Arc::new(Mutex::new((None, Vec::new())));
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let app_handle_slot: Arc<Mutex<Option<tauri::AppHandle>>> = Arc::new(Mutex::new(None));
    // Like the Electron shell, development runs skip the lock so a
    // dev build can sit beside the installed app.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let launch_args: Vec<String> = capped_launch_args(std::env::args_os().skip(1));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if !cfg!(debug_assertions) {
        let slot = Arc::clone(&app_handle_slot);
        let addr: SocketAddr = SINGLE_INSTANCE_ADDR.parse().expect("loopback address");
        let proceed = claim_single_instance_at(addr, &launch_args, move |args| {
            if let Some((handle, args)) = route_second_instance(&slot, args) {
                handle_second_instance(&handle, &args);
            }
        });
        if !proceed {
            return;
        }
    }
    let event_state_dir = Arc::clone(&state_dir);
    let last_window_save: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    // On desktop the `main` window is built in `setup` (see
    // `build_main_window`) so the stored proxy setting reaches
    // it; Tauri must not also create it from the config first,
    // which would collide on the label and load without the
    // proxy. Mobile keeps the config-created window.
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    for window in &mut context.config_mut().app.windows {
        if window.label == "main" {
            window.create = false;
        }
    }
    // Every page load is injected with the current client
    // version; `innertube_set_client_version` re-injects live
    // windows when the session value arrives.
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_deep_link::init())
        .on_permission_request(tray::permission_handler)
        .on_page_load(|webview, _payload| {
            use tauri::Manager;
            // Renderer windows only: the `po-token` mint window
            // and the Rumble challenge window never get the
            // renderer injection script (SABR host hook,
            // context-menu hook, client version).
            if !cast_discovery::renderer_window(webview.label()) {
                return;
            }
            if let Some(state) = webview.app_handle().try_state::<AppState>() {
                let version = state
                    .innertube_client_version
                    .lock()
                    .map(|slot| slot.clone())
                    .unwrap_or_default();
                let _ = webview.eval(renderer_injection_script(version.as_deref()));
            }
        });
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.on_menu_event(|app, event| {
        let id: &str = event.id().as_ref();
        if id.starts_with("ctx-") {
            handle_context_menu_event(app, id);
        } else {
            handle_menu_event(app, id);
        }
    });
    builder
        .on_window_event(move |_window, _event| {
            let _ = (&event_state_dir, &last_window_save);
            // A destroyed window's label can be reused by a
            // later window, which must not inherit (or be
            // able to resolve) the sync-deletion prompt the
            // closed window was deciding, take a deep link
            // queued for the closed window, resurrect its tab
            // session through a kept claim, or inherit its
            // presentation mode and saved geometry. Labels in
            // fact only grow in a process (`next_window_id`),
            // so the entries would otherwise just accumulate
            // one per window ever opened, as would a destroyed
            // `window-<n>`'s tab-session file, which is removed
            // here too (`main`'s file stays for restore).
            // `Destroyed`, not `CloseRequested`: a close request
            // can still be prevented, and clearing then would
            // strand the prompt the user is still looking at.
            if matches!(_event, tauri::WindowEvent::Destroyed) {
                use tauri::Manager as _;
                if let Some(state) = _window.app_handle().try_state::<AppState>() {
                    drop_destroyed_window_pending(
                        &state.pending_deep_links,
                        &state.pending_sync_deletions,
                        &state.claimed_tab_sessions,
                        _window.label(),
                    );
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    drop_destroyed_window_presentation(&state.presentation, _window.label());
                    remove_destroyed_window_tab_session(&state.data_dir, _window.label());
                }
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                // Only renderer geometry is saved: the mint
                // window (1920x1080, hidden) and the challenge
                // window would otherwise overwrite the main
                // window's saved state on close.
                if !cast_discovery::renderer_window(_window.label()) {
                    return;
                }
                let force = matches!(_event, tauri::WindowEvent::CloseRequested { .. });
                if force
                    || matches!(
                        _event,
                        tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
                    )
                {
                    if let Ok(dir) = event_state_dir.lock() {
                        if let Some(dir) = dir.as_deref() {
                            save_window_state(_window, dir, force, &last_window_save);
                        }
                    }
                }
            }
        })
        .setup(move |app| {
            use tauri::Manager;
            let _ = (&state_dir, &app_handle_slot);
            let data_dir = app.path().app_data_dir().expect("app data dir");
            std::fs::create_dir_all(&data_dir).expect("create app data dir");
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                if let Ok(mut dir) = state_dir.lock() {
                    *dir = Some(data_dir.clone());
                }
            }
            app.manage(po_token::PoTokenState::new());
            app.manage(soundcloud::SoundCloudState::new());
            app.manage(pairing::PairingFlowState::default());
            app.manage(rumble_session::RumbleState::new());
            app.manage(rumble_challenge::RumbleChallengeState::new());
            let opened = Arc::new(Mutex::new(Vec::new()));
            app.manage(
                twitch_account::TwitchAccountState::new(&data_dir).with_follow_store(Arc::new(
                    SettingsFollowStore {
                        data_dir: data_dir.clone(),
                        opened: Arc::clone(&opened),
                    },
                )),
            );
            // Restore the persisted yt-dlp queue before the main
            // window can list or start downloads; the lazy restore
            // in the ytdlp commands is then a no-op.
            {
                let notify_app = app.handle().clone();
                ytdlp::restore_persisted_queue(
                    &data_dir,
                    std::sync::Arc::new(move |snapshot| {
                        use tauri::Emitter;
                        let _ = notify_app.emit("yt-dlp-download", snapshot);
                    }),
                );
            }
            app.manage(AppState {
                data_dir,
                opened,
                downloads: Arc::new(Mutex::new(Vec::new())),
                next_download_id: AtomicU64::new(0),
                cast_devices: Arc::new(Mutex::new(HashMap::new())),
                selected_cast_device: Arc::new(Mutex::new(None)),
                active_cast: Arc::new(Mutex::new(None)),
                innertube_client_version: Arc::new(Mutex::new(
                    std::env::var("OPENTUBEX_INNERTUBE_CLIENT_VERSION")
                        .ok()
                        .and_then(|value| validate_client_version(&value).ok()),
                )),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                zoom: Mutex::new(1.0),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                next_window_id: AtomicU64::new(0),
                pending_deep_links: Mutex::new(HashMap::new()),
                pending_sync_deletions: Mutex::new(PendingSyncDeletions::default()),
                claimed_tab_sessions: Mutex::new(HashSet::new()),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                pending_context_menu: Mutex::new(None),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                presentation: Mutex::new(HashMap::new()),
                ump: Arc::new(Mutex::new(UmpState::new())),
            });
            // Session proxy from stored settings before the main
            // window is built, so `main` takes the same
            // `proxy_url` as every later window
            // (`open_app_window`). An invalid stored setting is
            // reported and the shell starts without a proxy,
            // never silently direct; the error names the setting,
            // never the credentials.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let settings = tray::ProxySettings {
                    use_proxy: bool_setting(app.handle(), "useProxy").unwrap_or(false),
                    protocol: string_setting(app.handle(), "proxyProtocol"),
                    hostname: string_setting(app.handle(), "proxyHostname"),
                    port: string_setting(app.handle(), "proxyPort"),
                    username: string_setting(app.handle(), "proxyUsername"),
                    password: string_setting(app.handle(), "proxyPassword"),
                };
                if let Err(error) = tray::configure_proxy(app.handle(), settings) {
                    eprintln!("OpenTubeX: {error}; starting without a proxy");
                }
                let window = build_main_window(app.handle())?;
                restore_window_state(&window, &app.state::<AppState>().data_dir);
                let _ = window.show();
                let _ = window.set_focus();
            }
            // OS-delivered deep links (macOS/mobile; Windows and
            // Linux arrive as second-instance arguments instead).
            #[cfg(any(target_os = "macos", target_os = "android", target_os = "ios"))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() {
                        let args = vec![url.to_string()];
                        deliver_os_deep_link(
                            &handle,
                            parity_audit::classify_launch_args(
                                &args,
                                open_deep_links_in_new_window(&handle),
                            ),
                        );
                    }
                });
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for url in urls {
                        let args = vec![url.to_string()];
                        deliver_os_deep_link(
                            app.handle(),
                            parity_audit::classify_launch_args(
                                &args,
                                open_deep_links_in_new_window(app.handle()),
                            ),
                        );
                    }
                }
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Some(url) = first_launch_link(&launch_args) {
                deliver_deep_link(app.handle(), "main", url);
            }
            // State and the main window exist now: publish the
            // handle and run handoffs that arrived during setup,
            // after the first launch's own link so a later
            // launch wins the pending-link slot.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            for args in mark_second_instance_ready(&app_handle_slot, app.handle().clone()) {
                handle_second_instance(app.handle(), &args);
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            build_app_menu(app)?;
            // Stored tray preferences land before the icon is
            // built, so `useTrayIcon: false` never flashes one
            // and hide-to-tray is in force from the first close.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            tray::configure(app.handle(), startup_tray_preferences(app.handle()));
            tray::setup(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            datastore_documents,
            datastore_upsert,
            datastore_remove,
            invidious_get,
            innertube_client_version,
            innertube_set_client_version,
            innertube_fetch,
            sabr_ump_request,
            download_start,
            download_list,
            download_cancel,
            download_pause,
            download_resume,
            download_remove,
            cast_discover,
            cast_select_device,
            cast_start,
            cast_stop,
            cast_discovery::remote_cast_discover,
            cast_discovery::remote_cast_start,
            cast_discovery::remote_cast_status,
            cast_discovery::remote_cast_control,
            cast_discovery::remote_cast_stop,
            tab_session_save,
            tab_session_load,
            tab_session_clear,
            window_open,
            window_list,
            window_focus,
            window_close,
            presentation_apply,
            deep_link_take,
            sync_deletion_resolve,
            sync_deletion_reemit,
            context_menu_open,
            ytdlp::ytdlp_download_start,
            ytdlp::ytdlp_download_list,
            ytdlp::ytdlp_download_cancel,
            ytdlp::ytdlp_download_pause,
            ytdlp::ytdlp_download_resume,
            ytdlp::ytdlp_download_move,
            ytdlp::ytdlp_download_log,
            ytdlp::ytdlp_download_open,
            ytdlp::ytdlp_download_remove_file,
            po_token::po_token_status,
            po_token::po_token_generate,
            po_token::po_token_mint_from_attestation,
            po_token::po_token_discard_attestation,
            po_token::po_token_fetch,
            tray::tray_state,
            tray::tray_set_visible,
            tray::tray_toggle,
            tray::power_save_blocker_start,
            tray::power_save_blocker_stop,
            tray::power_save_blocker_state,
            tray::tray_set_background_refresh,
            tray::tray_cancel_closing,
            tray::proxy_enable,
            tray::proxy_disable,
            tray::proxy_state,
            soundcloud::soundcloud_client_id,
            soundcloud::soundcloud_resolve_permalink,
            bilibili_proxy::bilibili_fetch,
            bilibili_proxy::bilibili_playlist,
            rumble_session::rumble_fetch,
            rumble_challenge::pass_rumble_challenge,
            rss_refresh::rss_refresh_feed,
            twitch_account::twitch_account_status,
            twitch_account::twitch_account_sign_in_start,
            twitch_account::twitch_account_sign_in_poll,
            twitch_account::twitch_account_sign_in_cancel,
            twitch_account::twitch_account_validate,
            twitch_account::twitch_account_sign_out,
            twitch_account::twitch_channel_rewards,
            twitch_account::twitch_send_chat_message,
            twitch_account::twitch_redeem_reward,
            twitch_account::twitch_set_follow,
            twitch_account::twitch_account_follows,
            attestation_command::attestation_produce,
            pairing::pairing_action,
            pairing::pairing_status,
        ])
        .build(context)
        .expect("error while building OpenTubeX shell")
        .run(|app, event| {
            // Every exit path, not just tray Quit, releases
            // the power-save inhibitor; see
            // `tray::cleanup_on_exit`.
            if matches!(event, tauri::RunEvent::Exit) {
                tray::cleanup_on_exit(app);
            }
        });
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;
    use opentubex_core::tab_session_store::{MAX_CLOSED_TABS, MAX_SESSION_TABS};

    #[test]
    fn cast_lock_recovers_a_poisoned_lock() {
        let mutex = Arc::new(Mutex::new(1));
        let poisoner = Arc::clone(&mutex);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.lock().unwrap();
            panic!("poison the cast lock");
        })
        .join();
        assert!(mutex.lock().is_err());
        *cast_lock(&mutex) = 2;
        assert_eq!(*cast_lock(&mutex), 2);
    }

    fn state(x: i32, y: i32) -> WindowState {
        WindowState {
            x,
            y,
            width: 1280,
            height: 800,
            maximized: false,
        }
    }

    #[test]
    fn window_state_round_trips_and_rejects_corrupt_geometry() {
        let saved = WindowState {
            maximized: true,
            ..state(-100, 50)
        };
        assert_eq!(parse_window_state(&window_state_json(&saved)), Some(saved));
        // Minimized-window and undersized geometry never restores.
        assert_eq!(
            parse_window_state(
                &serde_json::json!({"x": -32000, "y": -32000, "width": 160, "height": 28})
            ),
            None
        );
        assert_eq!(
            parse_window_state(
                &serde_json::json!({"x": 0, "y": 0, "width": "1280", "height": 800})
            ),
            None
        );
        assert_eq!(parse_window_state(&serde_json::json!({})), None);
        // A missing maximized flag is a normal window, not corrupt.
        assert_eq!(
            parse_window_state(&serde_json::json!({"x": 1, "y": 2, "width": 800, "height": 600}))
                .map(|parsed| parsed.maximized),
            Some(false)
        );
    }

    #[test]
    fn presentation_mode_parses_the_player_vocabulary() {
        for (text, mode) in [
            ("default", PresentationMode::Default),
            ("theatre", PresentationMode::Theatre),
            ("fullwindow", PresentationMode::FullWindow),
            ("fullscreen", PresentationMode::Fullscreen),
            ("pip", PresentationMode::PictureInPicture),
            ("miniplayer", PresentationMode::MiniPlayer),
        ] {
            assert_eq!(PresentationMode::parse(text), Ok(mode));
            assert_eq!(mode.as_str(), text);
        }
        // Unknown modes error instead of silently applying the
        // inline default the renderer did not ask for.
        assert!(PresentationMode::parse("picture-in-picture").is_err());
        assert!(PresentationMode::parse("").is_err());
    }

    #[test]
    fn window_state_must_intersect_a_connected_display() {
        let monitors = [(0, 0, 1920, 1080), (-1280, 0, 1280, 1024)];
        assert!(window_state_on_visible_display(&state(100, 100), &monitors));
        assert!(window_state_on_visible_display(&state(-1200, 0), &monitors));
        // Saved on a disconnected monitor: no intersection.
        assert!(!window_state_on_visible_display(&state(4000, 0), &monitors));
        assert!(!window_state_on_visible_display(&state(0, 4000), &monitors));
        assert!(!window_state_on_visible_display(&state(0, 0), &[]));
    }

    #[test]
    fn second_instance_protocol_rejects_foreign_lines() {
        let args = vec![
            "--new-window".to_string(),
            "https://example.com".to_string(),
        ];
        assert_eq!(
            decode_second_instance(&encode_second_instance(&args)),
            Some(args)
        );
        assert_eq!(decode_second_instance("GET / HTTP/1.1\n"), None);
        assert_eq!(decode_second_instance("OPENTUBEX/1 not-json\n"), None);
        assert_eq!(decode_second_instance("OPENTUBEX/1 [1, 2]\n"), None);
    }

    #[test]
    fn second_instance_hands_off_to_the_first() {
        // Reserve then release an ephemeral port for the claim.
        let addr = TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr");
        let (sender, receiver) = std::sync::mpsc::channel();
        assert!(claim_single_instance_at(addr, &[], move |args| {
            let _ = sender.send(args);
        }));
        let args = vec!["--new-window".to_string()];
        assert!(!claim_single_instance_at(addr, &args, |_| {}));
        assert_eq!(
            receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("handoff"),
            args
        );
    }

    #[test]
    fn launch_args_are_lossy_and_capped() {
        use std::ffi::OsString;
        // Only the unix block below pushes; on Windows the
        // binding is never mutated.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut raw: Vec<OsString> = vec![
            OsString::from("--new-window"),
            OsString::from("x".repeat(MAX_SECOND_INSTANCE_ARG_LEN + 1)),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            raw.push(OsString::from_vec(vec![b'/', 0xff, b'a']));
        }
        let capped = capped_launch_args(raw);
        assert_eq!(capped[0], "--new-window");
        assert!(capped
            .iter()
            .all(|arg| arg.len() <= MAX_SECOND_INSTANCE_ARG_LEN));
        #[cfg(unix)]
        assert_eq!(capped[1], "/\u{fffd}a");
        // Count and encoded-line caps: what this process would
        // hand off is always a line the first instance accepts.
        let many = capped_launch_args(
            (0..200).map(|_| OsString::from("y".repeat(MAX_SECOND_INSTANCE_ARG_LEN))),
        );
        assert!(many.len() <= MAX_SECOND_INSTANCE_ARGS);
        assert!(encode_second_instance(&many).len() <= MAX_SECOND_INSTANCE_LINE);
        assert_eq!(
            decode_second_instance(&encode_second_instance(&many)),
            Some(many)
        );
        // Dropped arguments spend no slot: a deep link after a
        // full count's worth of overlong arguments still hands
        // off, and one after line-filling arguments is not lost
        // to the first argument that no longer fits the line.
        let mut raw = vec![
            OsString::from("x".repeat(MAX_SECOND_INSTANCE_ARG_LEN + 1));
            MAX_SECOND_INSTANCE_ARGS
        ];
        raw.push(OsString::from("https://example.com/watch?v=abc"));
        assert_eq!(
            capped_launch_args(raw),
            vec!["https://example.com/watch?v=abc".to_string()]
        );
        let mut raw: Vec<OsString> = (0..4)
            .map(|_| OsString::from("y".repeat(MAX_SECOND_INSTANCE_ARG_LEN)))
            .collect();
        raw.push(OsString::from("--new-window"));
        let capped = capped_launch_args(raw);
        assert_eq!(capped.len(), 4);
        assert_eq!(capped[3], "--new-window");
        assert!(encode_second_instance(&capped).len() <= MAX_SECOND_INSTANCE_LINE);
        // The count cap still binds accepted arguments, in order.
        let capped = capped_launch_args((0..200).map(|index| OsString::from(index.to_string())));
        assert_eq!(capped.len(), MAX_SECOND_INSTANCE_ARGS);
        assert_eq!(capped[MAX_SECOND_INSTANCE_ARGS - 1], "63");
    }

    #[test]
    fn second_instance_target_prefers_main_then_oldest_renderer() {
        // Main alive: unchanged, whatever else is open.
        assert_eq!(
            second_instance_target_label(["window-2", "main", "window-1"]),
            Some("main")
        );
        // Main destroyed: the oldest surviving renderer wins,
        // numerically, not lexically (`window-10` is newer).
        assert_eq!(
            second_instance_target_label(["window-10", "window-2"]),
            Some("window-2")
        );
        // Shell-internal windows are never handoff targets, and
        // non-canonical labels do not pass the renderer gate.
        assert_eq!(
            second_instance_target_label(["po-token", "rumble-challenge", "window-01"]),
            None
        );
        assert_eq!(second_instance_target_label([]), None);
    }

    #[test]
    fn destroyed_window_pending_entries_are_dropped() {
        let deep_links = Mutex::new(HashMap::from([
            ("main".to_string(), "https://example.com/a".to_string()),
            ("window-1".to_string(), "https://example.com/b".to_string()),
        ]));
        let mut sync_deletions = PendingSyncDeletions::default();
        assert!(sync_deletions
            .queue("main", serde_json::json!({"deleted": 1}), || true)
            .is_some());
        assert!(sync_deletions
            .queue("window-1", serde_json::json!({"deleted": 2}), || true)
            .is_some());
        let sync_deletions = Mutex::new(sync_deletions);
        let claimed = Mutex::new(HashSet::from(["main".to_string(), "window-1".to_string()]));
        // Only the destroyed label's entries go; the surviving
        // window keeps its queued link, prompt, and claim, so
        // its reload still restores what it saved.
        drop_destroyed_window_pending(&deep_links, &sync_deletions, &claimed, "main");
        assert_eq!(
            deep_links
                .lock()
                .unwrap()
                .get("window-1")
                .map(String::as_str),
            Some("https://example.com/b")
        );
        assert!(!deep_links.lock().unwrap().contains_key("main"));
        assert!(sync_deletions
            .lock()
            .unwrap()
            .slots
            .contains_key("window-1"));
        assert!(!sync_deletions.lock().unwrap().slots.contains_key("main"));
        assert!(claimed.lock().unwrap().contains("window-1"));
        assert!(!claimed.lock().unwrap().contains("main"));
        // A label with nothing queued is a no-op.
        drop_destroyed_window_pending(&deep_links, &sync_deletions, &claimed, "window-9");
        assert_eq!(deep_links.lock().unwrap().len(), 1);
        assert_eq!(sync_deletions.lock().unwrap().slots.len(), 1);
        assert_eq!(claimed.lock().unwrap().len(), 1);
        // The destroyed window's claim is gone, so a reused
        // non-`main` label's first load discards the dead
        // window's session file instead of resurrecting it,
        // while `main` never discards.
        drop_destroyed_window_pending(&deep_links, &sync_deletions, &claimed, "window-1");
        assert!(stale_window_session(&claimed.lock().unwrap(), "window-1"));
        assert!(!stale_window_session(&claimed.lock().unwrap(), "main"));
    }

    #[test]
    fn pending_queue_after_destroy_is_refused() {
        // A label already out of the registry queues nothing,
        // whichever pending map and overwrite mode the caller
        // uses, so a destroy that interleaved before the queue
        // leaves no dead-label entry behind.
        let deep_links: Mutex<HashMap<String, String>> = Mutex::new(HashMap::new());
        assert!(!queue_pending(
            &deep_links,
            "window-1",
            "https://example.com/a".to_string(),
            true,
            || false
        ));
        assert!(deep_links.lock().unwrap().is_empty());
        let mut sync_deletions = PendingSyncDeletions::default();
        assert_eq!(
            sync_deletions.queue("window-1", serde_json::json!({"deleted": 1}), || false),
            None
        );
        assert!(sync_deletions.slots.is_empty());

        // A live window queues as before: a later deep link
        // replaces the queued one, while a second sync review
        // is refused and the one under decision stays.
        assert!(queue_pending(
            &deep_links,
            "window-1",
            "https://example.com/a".to_string(),
            true,
            || true
        ));
        assert!(queue_pending(
            &deep_links,
            "window-1",
            "https://example.com/b".to_string(),
            true,
            || true
        ));
        assert_eq!(
            deep_links
                .lock()
                .unwrap()
                .get("window-1")
                .map(String::as_str),
            Some("https://example.com/b")
        );
        let generation = sync_deletions
            .queue("window-1", serde_json::json!({"deleted": 1}), || true)
            .expect("queued prompt");
        assert_eq!(
            sync_deletions.queue("window-1", serde_json::json!({"deleted": 2}), || true),
            None
        );
        assert_eq!(
            sync_deletions
                .slots
                .get("window-1")
                .and_then(|slot| slot.prompt.as_ref()),
            Some(&serde_json::json!({"deleted": 1}))
        );

        // The resolve requeue after a failed write puts the
        // taken prompt back under its own generation: refused
        // for the destroyed window, so the taken prompt is not
        // stranded, and queued again for the live one.
        let taken = sync_deletions.take("window-1").expect("queued prompt");
        assert_eq!(taken.generation, generation);
        assert!(!sync_deletions.requeue("window-1", taken.clone(), || false));
        assert_eq!(
            sync_deletions
                .slots
                .get("window-1")
                .and_then(|slot| slot.prompt.as_ref()),
            None
        );
        assert!(sync_deletions.requeue("window-1", taken, || true));
        let retaken = sync_deletions.take("window-1").expect("requeued prompt");
        assert_eq!(retaken.generation, generation);
        assert_eq!(retaken.prompt, serde_json::json!({"deleted": 1}));
    }

    #[test]
    fn pending_sync_deletion_cleanup_keeps_newer_identical_prompt() {
        let mut sync_deletions = PendingSyncDeletions::default();
        // The newer prompt sanitizes to exactly the old one's
        // contents, so only the generation tells them apart.
        let prompt = serde_json::json!({"collection": "history", "deleted": 1});
        let old_generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        // The old prompt is resolved while its emit still
        // runs, and an identical new one takes the slot.
        let taken = sync_deletions.take("window-1").expect("queued prompt");
        assert_eq!(taken.generation, old_generation);
        let new_generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        assert_ne!(new_generation, old_generation);

        // The old emit then fails: its cleanup removes only
        // its own generation, so the identical newer prompt
        // the renderer is deciding survives it.
        sync_deletions.remove_queued("window-1", old_generation);
        assert_eq!(
            sync_deletions
                .slots
                .get("window-1")
                .and_then(|slot| slot.prompt.as_ref()),
            Some(&prompt)
        );
        // The newer prompt's own cleanup still removes it,
        // and repeating a cleanup is a no-op.
        sync_deletions.remove_queued("window-1", new_generation);
        assert!(sync_deletions.slots.is_empty());
        sync_deletions.remove_queued("window-1", new_generation);
        assert!(sync_deletions.slots.is_empty());

        // A cleanup that lands after its prompt was taken
        // leaves the slot behind, so the resolve can still
        // requeue that prompt after a failed decision write.
        let generation = sync_deletions
            .queue("window-1", prompt, || true)
            .expect("queued prompt");
        let taken = sync_deletions.take("window-1").expect("queued prompt");
        sync_deletions.remove_queued("window-1", generation);
        assert!(sync_deletions.requeue("window-1", taken, || true));
    }

    #[test]
    fn pending_sync_deletion_requeue_keeps_newer_identical_prompt() {
        let mut sync_deletions = PendingSyncDeletions::default();
        let prompt = serde_json::json!({"collection": "history", "deleted": 1});
        let old_generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        // The old prompt is taken for a decision whose write
        // runs long; an identical new prompt is delivered and
        // decided meanwhile.
        let old_taken = sync_deletions.take("window-1").expect("queued prompt");
        let new_generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        assert_ne!(new_generation, old_generation);

        // The old write fails while the newer prompt still
        // waits: requeueing the old one would swap the review
        // under decision, identical contents or not.
        assert!(!sync_deletions.requeue("window-1", old_taken.clone(), || true));
        assert_eq!(
            sync_deletions
                .slots
                .get("window-1")
                .and_then(|slot| slot.prompt.as_ref()),
            Some(&prompt)
        );

        // The newer prompt is then resolved too, leaving the
        // slot looking empty. The old requeue is still
        // refused: it must not resurrect a superseded review
        // and block the next delivery, while the newer
        // prompt's own requeue still puts it back.
        let new_taken = sync_deletions.take("window-1").expect("queued prompt");
        assert!(!sync_deletions.requeue("window-1", old_taken, || true));
        assert!(sync_deletions.requeue("window-1", new_taken, || true));
        let retaken = sync_deletions.take("window-1").expect("requeued prompt");
        assert_eq!(retaken.generation, new_generation);

        // A destroyed window's slot is gone, so its taken
        // prompt cannot requeue even if the label is already
        // registered again by a later window.
        sync_deletions.slots.remove("window-1");
        assert!(!sync_deletions.requeue("window-1", retaken, || true));
        assert!(sync_deletions.slots.is_empty());
    }

    #[test]
    fn pending_sync_deletion_waiting_prompt_reemits_without_taking() {
        let mut sync_deletions = PendingSyncDeletions::default();
        let prompt = serde_json::json!({"collection": "history", "deleted": 1});
        // Nothing queued, and another window's prompt is not
        // this window's to re-emit.
        assert_eq!(sync_deletions.waiting_prompt("window-1"), None);
        let generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        assert_eq!(sync_deletions.waiting_prompt("window-2"), None);
        // The re-emit copy is the prompt itself, and reading
        // it neither takes it nor spends its generation: a
        // second re-emit (another reload) sees the same
        // review, and the resolve still takes that
        // generation.
        assert_eq!(
            sync_deletions.waiting_prompt("window-1"),
            Some(prompt.clone())
        );
        assert_eq!(
            sync_deletions.waiting_prompt("window-1"),
            Some(prompt.clone())
        );
        let taken = sync_deletions.take("window-1").expect("queued prompt");
        assert_eq!(taken.generation, generation);
        assert_eq!(taken.prompt, prompt);
        // Taken by a resolve: nothing left to re-emit, so a
        // late re-emit cannot resurrect the decided review.
        assert_eq!(sync_deletions.waiting_prompt("window-1"), None);
        // Destroyed while waiting: the slot is gone, so a
        // reused label inherits no prompt to re-emit.
        sync_deletions
            .queue("window-1", prompt, || true)
            .expect("queued prompt");
        sync_deletions.slots.remove("window-1");
        assert_eq!(sync_deletions.waiting_prompt("window-1"), None);
    }

    #[test]
    fn pending_sync_deletion_delivery_confirm_needs_live_slot() {
        let mut sync_deletions = PendingSyncDeletions::default();
        let prompt = serde_json::json!({"collection": "history", "deleted": 1});
        let generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        // Still waiting in a live window: the delivery stands.
        assert!(sync_deletions.confirm_delivered("window-1", generation, || true));
        // Destroyed while the emit ran, cleanup not yet run:
        // the label is out of the registry, so the delivery
        // fails and its prompt goes with it instead of
        // blocking the next review for the label.
        assert!(!sync_deletions.confirm_delivered("window-1", generation, || false));
        assert!(sync_deletions.slots.is_empty());
        let generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt after failed delivery");

        // Already taken by a resolve: the renderer received
        // it, so the delivery stands even if the window has
        // since left the registry.
        let taken = sync_deletions.take("window-1").expect("queued prompt");
        assert_eq!(taken.generation, generation);
        assert!(sync_deletions.confirm_delivered("window-1", generation, || false));

        // Destroyed while the emit ran, cleanup already run:
        // the slot is gone and the delivery fails, so the
        // review is re-raised instead of waited on forever.
        let generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        sync_deletions.slots.remove("window-1");
        assert!(!sync_deletions.confirm_delivered("window-1", generation, || true));

        // A newer identical prompt took the slot meanwhile:
        // confirming the old generation fails and leaves the
        // newer review waiting.
        let old_generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        sync_deletions.take("window-1").expect("queued prompt");
        let new_generation = sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        assert!(!sync_deletions.confirm_delivered("window-1", old_generation, || true));
        assert!(sync_deletions.confirm_delivered("window-1", new_generation, || true));
        assert_eq!(
            sync_deletions
                .slots
                .get("window-1")
                .and_then(|slot| slot.prompt.as_ref()),
            Some(&prompt)
        );
    }

    #[test]
    fn sync_deletion_resolve_holds_pending_lock_across_write() {
        let mut sync_deletions = PendingSyncDeletions::default();
        let prompt = serde_json::json!({"collection": "history", "deleted": 1});
        sync_deletions
            .queue("window-1", prompt.clone(), || true)
            .expect("queued prompt");
        let pending = Mutex::new(sync_deletions);

        // A malformed choice does not consume the prompt, and
        // a window with nothing pending cannot resolve.
        assert!(
            resolve_sync_deletion(&pending, "window-1", "Keep", 42, |_| Ok(()), || true).is_err()
        );
        assert!(
            resolve_sync_deletion(&pending, "window-2", "keep", 42, |_| Ok(()), || true).is_err()
        );

        // During the decision write the pending lock is held,
        // so no newer prompt can queue into the taken slot,
        // no other resolve can take, and no destroy cleanup
        // can slip in: a newer decision cannot land first
        // and then be renamed over by this older one.
        let written = resolve_sync_deletion(
            &pending,
            "window-1",
            "delete",
            42,
            |decision| {
                assert!(pending.try_lock().is_err());
                assert_eq!(decision["choice"], "delete");
                assert_eq!(decision["prompt"], prompt);
                Ok(())
            },
            || true,
        );
        assert_eq!(written, Ok(true));
        // The slot is free for the next review afterwards.
        assert!(pending
            .lock()
            .unwrap()
            .queue("window-1", prompt.clone(), || true)
            .is_some());

        // A failed write requeues the same generation while
        // the window lives, and drops the prompt when the
        // window was destroyed during the write, leaving the
        // label free for a fresh review either way.
        let failed = resolve_sync_deletion(
            &pending,
            "window-1",
            "keep",
            43,
            |_| Err(std::io::Error::other("disk full")),
            || true,
        );
        assert!(failed.is_err());
        assert!(pending
            .lock()
            .unwrap()
            .slots
            .get("window-1")
            .is_some_and(|slot| slot.prompt.is_some()));
        let failed = resolve_sync_deletion(
            &pending,
            "window-1",
            "keep",
            44,
            |_| Err(std::io::Error::other("disk full")),
            || false,
        );
        assert!(failed.is_err());
        assert!(pending
            .lock()
            .unwrap()
            .queue("window-1", prompt, || true)
            .is_some());
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn destroyed_window_presentation_entry_is_dropped() {
        let presentation = Mutex::new(HashMap::from([
            (
                "main".to_string(),
                PresentationWindowState {
                    mode: PresentationMode::PictureInPicture,
                    saved: None,
                },
            ),
            ("window-1".to_string(), PresentationWindowState::default()),
        ]));
        // Only the destroyed label's entry goes; the surviving
        // window keeps its applied presentation.
        drop_destroyed_window_presentation(&presentation, "main");
        assert!(!presentation.lock().unwrap().contains_key("main"));
        assert!(presentation.lock().unwrap().contains_key("window-1"));
        // A label with no entry is a no-op.
        drop_destroyed_window_presentation(&presentation, "window-9");
        assert_eq!(presentation.lock().unwrap().len(), 1);
    }

    #[test]
    fn second_instance_queues_until_ready() {
        let slot: Mutex<(Option<&str>, Vec<Vec<String>>)> = Mutex::new((None, Vec::new()));
        for index in 0..MAX_QUEUED_SECOND_INSTANCE + 4 {
            assert_eq!(route_second_instance(&slot, vec![index.to_string()]), None);
        }
        let queued = mark_second_instance_ready(&slot, "app");
        assert_eq!(queued.len(), MAX_QUEUED_SECOND_INSTANCE);
        assert_eq!(queued[0], vec!["0".to_string()]);
        assert_eq!(
            route_second_instance(&slot, vec!["--new-window".to_string()]),
            Some(("app", vec!["--new-window".to_string()]))
        );
        assert!(mark_second_instance_ready(&slot, "app").is_empty());
    }

    #[test]
    fn slow_second_instance_does_not_block_handoff() {
        let addr = TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr");
        let (sender, receiver) = std::sync::mpsc::channel();
        assert!(claim_single_instance_at(addr, &[], move |args| {
            let _ = sender.send(args);
        }));
        // A peer that connects and never finishes its line.
        let mut slow = TcpStream::connect(addr).expect("connect");
        slow.write_all(b"OPENTUBEX/1 [\"--new").expect("write");
        let args = vec!["--new-window".to_string()];
        assert!(!claim_single_instance_at(addr, &args, |_| {}));
        assert_eq!(
            receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("handoff behind slow peer"),
            args
        );
        drop(slow);
    }

    #[test]
    fn excess_second_instance_connections_still_answer_ok() {
        let addr = TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr");
        assert!(claim_single_instance_at(addr, &[], |_| {}));
        // Pin every connection slot with peers that never
        // finish their line. A launch arriving now must
        // still be told the first instance exists; dropped
        // unanswered, it would run as a duplicate.
        let mut slow = Vec::new();
        for _ in 0..MAX_SECOND_INSTANCE_CONNECTIONS {
            let mut stream = TcpStream::connect(addr).expect("connect");
            stream.write_all(b"OPENTUBEX/1 [\"--new").expect("write");
            slow.push(stream);
        }
        std::thread::sleep(Duration::from_millis(200));
        let args = vec!["--new-window".to_string()];
        assert!(!claim_single_instance_at(addr, &args, |_| {}));
        drop(slow);
    }

    #[test]
    fn second_instance_read_has_a_total_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let mut peer = TcpStream::connect(addr).expect("connect");
        let (mut stream, _) = listener.accept().expect("accept");
        peer.write_all(b"OPENTUBEX/1 [").expect("write");
        // The peer stays open and silent; only the deadline ends
        // the read.
        assert_eq!(
            read_capped_line(&mut stream, Instant::now() + Duration::from_millis(100)),
            None
        );
        drop(peer);
    }

    #[test]
    fn only_finished_downloads_notify() {
        assert!(should_notify_download("done"));
        assert!(should_notify_download("error"));
        assert!(!should_notify_download("cancelled"));
        assert!(!should_notify_download("active"));
        assert!(!should_notify_download("paused"));
    }

    #[test]
    fn tab_session_never_persists_incognito_or_corrupt_tabs() {
        let session = sanitize_tab_session(&serde_json::json!({
            "tabs": [
                {"id": "a", "url": "/watch?v=1", "title": "One", "isPinned": true},
                {"id": "b", "url": "/watch?v=2", "isIncognito": true},
                {"id": "a", "url": "/duplicate"},
                {"id": "", "url": "/no-id"},
                {"id": "c", "url": ""},
                {"id": "d", "url": "/ok"},
                "not-a-tab"
            ],
            "activeTabId": "b",
            "closedTabs": [
                {"id": "x", "url": "/closed"},
                {"id": "y", "url": "/secret", "incognito": true}
            ]
        }))
        .expect("restorable session");
        let ids: Vec<&str> = session["tabs"]
            .as_array()
            .expect("tabs")
            .iter()
            .filter_map(|tab| tab["id"].as_str())
            .collect();
        assert_eq!(ids, ["a", "d"]);
        // Active pointed at the dropped incognito tab: first tab.
        assert_eq!(session["activeTabId"], "a");
        assert_eq!(session["tabs"][0]["isPinned"], true);
        assert_eq!(session["closedTabs"].as_array().map(Vec::len), Some(1));
        // Nothing restorable means no session, not an empty one.
        assert_eq!(
            sanitize_tab_session(&serde_json::json!({
                "tabs": [{"id": "b", "url": "/x", "isIncognito": true}]
            })),
            None
        );
        assert_eq!(sanitize_tab_session(&serde_json::json!({})), None);
        assert_eq!(sanitize_tab_session(&serde_json::json!([])), None);
    }

    #[test]
    fn tab_session_caps_tab_counts() {
        let tabs: Vec<Value> = (0..MAX_SESSION_TABS + 5)
            .map(|n| serde_json::json!({"id": n.to_string(), "url": "/x"}))
            .collect();
        let session = sanitize_tab_session(&serde_json::json!({"tabs": tabs})).expect("session");
        assert_eq!(
            session["tabs"].as_array().map(Vec::len),
            Some(MAX_SESSION_TABS)
        );
    }

    #[test]
    fn tab_session_cap_keeps_active_and_newest_closed() {
        // Active tab past the open cap survives instead of the
        // session silently restoring the first tab.
        let tabs: Vec<Value> = (0..MAX_SESSION_TABS + 5)
            .map(|n| serde_json::json!({"id": n.to_string(), "url": "/x"}))
            .collect();
        let active = (MAX_SESSION_TABS + 4).to_string();
        let session = sanitize_tab_session(&serde_json::json!({
            "tabs": tabs,
            "activeTabId": active,
        }))
        .expect("session");
        assert_eq!(session["activeTabId"], active);
        assert!(session["tabs"]
            .as_array()
            .expect("tabs")
            .iter()
            .any(|tab| tab["id"].as_str() == Some(active.as_str())));

        // Closed cap keeps the newest closes, a repeated id
        // keeps its last entry, an id open again drops out,
        // control characters leave the title, and an id with
        // whitespace is not a tab.
        let mut closed: Vec<Value> = (0..MAX_CLOSED_TABS + 5)
            .map(|n| serde_json::json!({"id": format!("c{n}"), "url": "/x"}))
            .collect();
        closed.push(serde_json::json!({"id": "c10", "url": "/newest"}));
        closed.push(serde_json::json!({"id": "open", "url": "/dup"}));
        let session = sanitize_tab_session(&serde_json::json!({
            "tabs": [
                {"id": "open", "url": "/x", "title": "a\nb\u{1b}[31mc"},
                {"id": "has space", "url": "/x"}
            ],
            "activeTabId": "open",
            "closedTabs": closed,
        }))
        .expect("session");
        assert_eq!(session["tabs"].as_array().map(Vec::len), Some(1));
        assert_eq!(session["tabs"][0]["title"], "ab[31mc");
        let closed = session["closedTabs"].as_array().expect("closed");
        assert_eq!(closed.len(), MAX_CLOSED_TABS);
        assert_eq!(closed[0]["id"], "c5");
        assert_eq!(closed[MAX_CLOSED_TABS - 1]["id"], "c10");
        assert_eq!(closed[MAX_CLOSED_TABS - 1]["url"], "/newest");
        assert!(closed.iter().all(|tab| tab["id"] != "open"));
    }

    #[test]
    fn sync_deletion_prompt_is_capped_and_decision_validated() {
        // Counts cap and clamp like the renderer, items dedupe
        // by id, control/bidi text is cleaned, and a nameless
        // item falls back to its id.
        let prompt = sanitize_sync_deletion_prompt(&serde_json::json!({
            "collection": "history",
            "scopeName": "Main\u{202e} profile",
            "deleted": 20_000_000u64,
            "previous": 3,
            "items": [
                {"id": "a", "name": "First"},
                {"id": "a", "name": "Duplicate"},
                {"id": "b"},
                {"name": "No id"},
            ],
        }))
        .expect("prompt");
        assert_eq!(prompt["deleted"], 10_000_000);
        assert_eq!(prompt["previous"], 10_000_000);
        assert_eq!(prompt["scopeName"], "Main profile");
        let items = prompt["items"].as_array().expect("items");
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["name"], "b");

        // Nothing to review raises nothing.
        assert_eq!(
            sanitize_sync_deletion_prompt(&serde_json::json!({
                "collection": "history", "deleted": 0
            })),
            None
        );
        assert_eq!(
            sanitize_sync_deletion_prompt(&serde_json::json!({ "deleted": 2 })),
            None
        );

        // Only the renderer's three choices record a decision,
        // and the prompt rides along for the merge to check.
        for choice in ["keep", "delete", "dismiss"] {
            let decision = sync_deletion_decision(choice, prompt.clone(), 42).expect("decision");
            assert_eq!(decision["choice"], choice);
            assert_eq!(decision["decidedAt"], 42);
            assert_eq!(decision["prompt"], prompt);
        }
        assert_eq!(sync_deletion_decision("Keep", prompt, 42), None);
    }

    #[test]
    fn innertube_injection_is_quoted_and_null_when_unset() {
        let script = innertube_injection_script(Some("2.20261223.01.00"));
        assert!(script.contains("window,\"innertubeClientVersion\""));
        assert!(script.contains("value:\"2.20261223.01.00\""));
        assert!(innertube_injection_script(None).contains("value:null"));
    }

    #[test]
    fn new_window_discards_previous_process_session_once() {
        let mut claimed = HashSet::new();
        assert!(stale_window_session(&claimed, "window-1"));
        // Peeking does not claim: a failed stale-file removal
        // leaves the label stale for the next load to retry.
        assert!(stale_window_session(&claimed, "window-1"));
        claimed.insert("window-1".to_string());
        // Reload in the same process restores what it saved.
        assert!(!stale_window_session(&claimed, "window-1"));
        assert!(stale_window_session(&claimed, "window-2"));
        // Main always restores across launches.
        assert!(!stale_window_session(&claimed, "main"));
    }

    #[test]
    fn seen_marks_cap_at_the_core_limit_newest_kept() {
        let marks: Vec<Value> = (0..MAX_SUBSCRIPTION_SEEN_VIDEOS + 2)
            .map(|n| {
                serde_json::json!({
                    "videoId": format!("v{n}"),
                    "seenAt": n + 1,
                    "isMembersOnly": false,
                })
            })
            .collect();
        let mut doc = serde_json::json!({
            "_id": "subscriptionSeenVideos.profile-7365706172617465",
            "value": Value::Array(marks).to_string(),
        });
        cap_seen_marks_doc("settings", &mut doc);
        let kept: Vec<Value> =
            serde_json::from_str(doc["value"].as_str().expect("string value")).expect("array");
        assert_eq!(kept.len(), MAX_SUBSCRIPTION_SEEN_VIDEOS);
        // The two oldest marks are the ones evicted.
        assert!(kept
            .iter()
            .all(|mark| mark["videoId"] != "v0" && mark["videoId"] != "v1"));
        assert!(kept
            .iter()
            .any(|mark| mark["videoId"] == format!("v{}", MAX_SUBSCRIPTION_SEEN_VIDEOS + 1)));

        // At the cap, outside settings, and malformed values
        // are left byte-for-byte alone.
        let untouched = serde_json::json!({
            "_id": "subscriptionSeenPosts",
            "value": "[{\"postId\":\"p\",\"seenAt\":1}]",
        });
        let mut doc = untouched.clone();
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(doc, untouched);
        let mut doc = untouched.clone();
        cap_seen_marks_doc("history", &mut doc);
        assert_eq!(doc, untouched);
        let mut doc = serde_json::json!({
            "_id": "subscriptionSeenVideos",
            "value": "not json",
        });
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(doc["value"], "not json");

        // Under the count cap, a giant mark ID still does not
        // pass: it drops out, the valid mark stays. An ID at
        // the byte cap is left byte-for-byte alone.
        let mut doc = serde_json::json!({
            "_id": "subscriptionSeenPosts",
            "value": [
                {"postId": "x".repeat(MAX_SEEN_MARK_ID_BYTES + 1), "seenAt": 2},
                {"postId": "p", "seenAt": 1},
            ],
        });
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(
            doc["value"],
            serde_json::json!([{"postId": "p", "seenAt": 1.0}])
        );
        let at_cap = serde_json::json!({
            "_id": "subscriptionSeenPosts",
            "value": [{"postId": "x".repeat(MAX_SEEN_MARK_ID_BYTES), "seenAt": 1}],
        });
        let mut doc = at_cap.clone();
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(doc, at_cap);

        // A giant malformed string, a giant non-array value,
        // and a giant extra field do not pass either; the
        // first two read as no marks, the mark itself stays.
        let giant = "x".repeat(MAX_SEEN_MARKS_BYTES + 1);
        let mut doc = serde_json::json!({
            "_id": "subscriptionSeenVideos",
            "value": giant.clone(),
        });
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(doc["value"], "[]");
        let mut doc = serde_json::json!({
            "_id": "subscriptionSeenVideos",
            "value": {"junk": giant.clone()},
        });
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(doc["value"], "[]");
        let mut doc = serde_json::json!({
            "_id": "subscriptionSeenVideos",
            "value": [
                {"videoId": "v", "seenAt": 1, "junk": giant},
                {"videoId": "a\"b", "seenAt": 2},
            ],
        });
        cap_seen_marks_doc("settings", &mut doc);
        assert_eq!(
            doc["value"],
            serde_json::json!([{"videoId": "v", "seenAt": 1.0, "isMembersOnly": false}])
        );
    }

    #[test]
    fn tab_sessions_are_per_window() {
        let dir = Path::new("/data");
        assert_eq!(
            tab_session_path(dir, "main"),
            Some(dir.join("tab-session.json"))
        );
        assert_eq!(
            tab_session_path(dir, "window-3"),
            Some(dir.join("tab-session-window-3.json"))
        );
        for bad in [
            "",
            "window-",
            "window-x",
            "window-01",
            "po-token",
            "rumble-challenge",
            "../etc",
            "main-1",
        ] {
            assert_eq!(tab_session_path(dir, bad), None, "{bad}");
            assert!(!valid_window_label(bad), "{bad}");
        }
    }

    #[test]
    fn tab_session_load_distinguishes_missing_from_corrupt() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-tab-session-load-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let claimed = Mutex::new(HashSet::new());
        let main_path = dir.join("tab-session.json");
        let valid = r#"{"tabs":[{"id":"a","url":"/watch?v=1"}],"activeTabId":"a"}"#;

        // Nothing saved is the only quiet empty restore, and an
        // unknown label is an error, not an empty restore.
        assert_eq!(load_tab_session(&dir, &claimed, "main", || true), Ok(None));
        assert!(load_tab_session(&dir, &claimed, "po-token", || true).is_err());
        assert!(load_tab_session(&dir, &claimed, "../etc", || true).is_err());

        // A saved session loads unchanged in shape.
        std::fs::write(&main_path, valid).expect("write session");
        let loaded = load_tab_session(&dir, &claimed, "main", || true)
            .expect("load")
            .expect("session");
        assert_eq!(loaded["tabs"][0]["id"], "a");
        assert_eq!(loaded["activeTabId"], "a");

        // Corrupt JSON and a file with nothing restorable (save
        // clears instead of writing one) are errors.
        std::fs::write(&main_path, "{not json").expect("write corrupt");
        assert!(load_tab_session(&dir, &claimed, "main", || true)
            .expect_err("corrupt")
            .contains("corrupt"));
        std::fs::write(&main_path, "{}").expect("write empty");
        assert!(load_tab_session(&dir, &claimed, "main", || true).is_err());

        // A read failure other than not-found is an error.
        std::fs::remove_file(&main_path).expect("remove session");
        std::fs::create_dir(&main_path).expect("session as dir");
        assert!(load_tab_session(&dir, &claimed, "main", || true).is_err());
        std::fs::remove_dir(&main_path).expect("remove session dir");

        // A stale previous-process file is discarded once and
        // restores nothing; after claiming, this process's own
        // saved file loads. A missing stale file is the same.
        let window_path = dir.join("tab-session-window-1.json");
        std::fs::write(&window_path, valid).expect("write stale");
        assert_eq!(
            load_tab_session(&dir, &claimed, "window-1", || true),
            Ok(None)
        );
        assert!(!window_path.exists());
        std::fs::write(&window_path, valid).expect("write own");
        assert!(load_tab_session(&dir, &claimed, "window-1", || true)
            .expect("load own")
            .is_some());
        assert_eq!(
            load_tab_session(&dir, &claimed, "window-3", || true),
            Ok(None)
        );

        // A failed stale discard errors and stays unclaimed, so
        // the next load retries instead of restoring stale tabs.
        let blocked_path = dir.join("tab-session-window-2.json");
        std::fs::create_dir(&blocked_path).expect("stale as dir");
        assert!(load_tab_session(&dir, &claimed, "window-2", || true).is_err());
        assert!(!claimed.lock().expect("claimed").contains("window-2"));
        std::fs::remove_dir(&blocked_path).expect("remove stale dir");
        assert_eq!(
            load_tab_session(&dir, &claimed, "window-2", || true),
            Ok(None)
        );
        assert!(claimed.lock().expect("claimed").contains("window-2"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destroyed_window_tab_session_file_is_removed() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-tab-session-destroyed-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let main_path = dir.join("tab-session.json");
        let window_path = dir.join("tab-session-window-7.json");
        let other_path = dir.join("tab-session-window-8.json");
        let mint_path = dir.join("tab-session-po-token.json");
        for path in [&main_path, &window_path, &other_path, &mint_path] {
            std::fs::write(path, "{}").expect("write session");
        }

        // Only the destroyed label's own file goes; the other
        // window's session stays.
        remove_destroyed_window_tab_session(&dir, "window-7");
        assert!(!window_path.exists());
        assert!(other_path.exists());

        // `main` keeps its file for restore, a non-renderer
        // label removes nothing, and a missing file is fine.
        remove_destroyed_window_tab_session(&dir, "main");
        assert!(main_path.exists());
        remove_destroyed_window_tab_session(&dir, "po-token");
        assert!(mint_path.exists());
        remove_destroyed_window_tab_session(&dir, "window-9");

        // A removal failure (a directory where the file should
        // be) is logged, not a panic, and removes nothing else.
        let blocked_path = dir.join("tab-session-window-10.json");
        std::fs::create_dir(&blocked_path).expect("session as dir");
        remove_destroyed_window_tab_session(&dir, "window-10");
        assert!(blocked_path.is_dir());
        assert!(other_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn queued_tab_session_load_and_clear_after_destroy_are_refused() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-tab-session-queued-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let claimed = Mutex::new(HashSet::new());
        let valid = r#"{"tabs":[{"id":"a","url":"/watch?v=1"}],"activeTabId":"a"}"#;
        let window_path = dir.join("tab-session-window-4.json");
        std::fs::write(&window_path, valid).expect("write session");

        // Destroyed `window-<n>`: neither queued command
        // reinserts the dropped claim nor touches the file the
        // destroy cleanup owns.
        assert!(load_tab_session(&dir, &claimed, "window-4", || false).is_err());
        assert!(clear_tab_session(&dir, &claimed, "window-4", || false).is_err());
        assert!(window_path.exists());
        assert!(!claimed.lock().expect("claimed").contains("window-4"));

        // The same clear from the live window claims and drops
        // the file; a second one reports nothing existed.
        assert_eq!(
            clear_tab_session(&dir, &claimed, "window-4", || true),
            Ok(true)
        );
        assert!(!window_path.exists());
        assert!(claimed.lock().expect("claimed").contains("window-4"));
        assert_eq!(
            clear_tab_session(&dir, &claimed, "window-4", || true),
            Ok(false)
        );

        // `main` is exempt from the registry guard, so its
        // restore still loads and clears after its destruction.
        let main_path = dir.join("tab-session.json");
        std::fs::write(&main_path, valid).expect("write main session");
        assert!(load_tab_session(&dir, &claimed, "main", || false)
            .expect("load main")
            .is_some());
        assert_eq!(
            clear_tab_session(&dir, &claimed, "main", || false),
            Ok(true)
        );
        assert!(!main_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_open_only_takes_app_hash_routes() {
        assert_eq!(validate_window_route(None).unwrap(), "index.html");
        assert_eq!(validate_window_route(Some("")).unwrap(), "index.html");
        assert_eq!(
            validate_window_route(Some("#/watch?v=abc-1_2")).unwrap(),
            "index.html#/watch?v=abc-1_2"
        );
        for bad in [
            "https://example.com",
            "//example.com",
            "javascript:alert(1)",
            "#/../secret",
            "#/watch v=1",
            "index.html",
        ] {
            assert!(validate_window_route(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn menu_labels_and_zoom_steps() {
        assert_eq!(menu_label("Home Page.Home"), "Home");
        assert_eq!(menu_label("New Tab"), "New Tab");
        assert_eq!(next_zoom(1.0, "zoom-in"), Some(1.1));
        assert_eq!(next_zoom(1.0, "zoom-out"), Some(0.9));
        assert_eq!(next_zoom(2.0, "zoom-reset"), Some(1.0));
        assert_eq!(next_zoom(3.0, "zoom-in"), Some(3.0));
        assert_eq!(next_zoom(0.25, "zoom-out"), Some(0.25));
        assert_eq!(next_zoom(1.0, "new-tab"), None);
    }

    fn context_ids(params: &ContextMenuParams) -> Vec<String> {
        context_menu_spec(params)
            .iter()
            .map(|item| match item {
                ContextMenuItem::Action { id, enabled, .. } => {
                    format!("{id}{}", if *enabled { "" } else { " (disabled)" })
                }
                ContextMenuItem::Predefined(kind) => kind.to_string(),
                ContextMenuItem::Separator => "|".to_string(),
            })
            .collect()
    }

    #[test]
    fn context_menu_link_items_follow_electron() {
        // In-app watch link: open in tab/incognito/window, then
        // copy the YouTube link; no plain copy-link.
        let params = sanitize_context_menu_params(&serde_json::json!({
            "x": 10, "y": 20,
            "pageURL": "tauri://localhost/index.html#/subscriptions",
            "linkURL": "tauri://localhost/index.html#/watch/abc-123?playlistId=PL1",
            "linkTitle": "  A video  ",
        }));
        assert_eq!(
            params.link_route.as_deref(),
            Some("#/watch/abc-123?playlistId=PL1")
        );
        assert_eq!(params.link_title, "A video");
        assert_eq!(
            context_ids(&params),
            [
                "ctx-open-tab",
                "ctx-open-incognito-tab",
                "ctx-open-window",
                "|",
                "ctx-copy-youtube-link"
            ]
        );
        // External link: copy link only, never open-in-tab.
        let params = sanitize_context_menu_params(&serde_json::json!({
            "pageURL": "tauri://localhost/index.html#/",
            "linkURL": "https://example.com/page#/watch/abc",
        }));
        assert_eq!(params.link_route, None);
        assert_eq!(context_ids(&params), ["ctx-copy-link"]);
        // A non-http link gets no copy item at all.
        let params = sanitize_context_menu_params(&serde_json::json!({
            "linkURL": "javascript:alert(1)",
        }));
        assert!(context_menu_spec(&params).is_empty());
    }

    #[test]
    fn context_menu_edit_image_and_search_items() {
        // Editable with a selection: select all, cut, copy, paste.
        let params = sanitize_context_menu_params(&serde_json::json!({
            "selectionText": "hello",
            "isEditable": true,
            "editFlags": {"canCut": true, "canCopy": true, "canPaste": true, "canSelectAll": true},
        }));
        assert_eq!(
            context_ids(&params),
            ["select-all", "|", "cut", "copy", "paste"]
        );
        // Image: save, copy image, copy address.
        let params = sanitize_context_menu_params(&serde_json::json!({
            "srcURL": "https://i.ytimg.com/vi/abc/hq.jpg",
            "mediaType": "image",
        }));
        assert_eq!(
            context_ids(&params),
            ["ctx-save-image", "ctx-copy-image", "ctx-copy-image-address"]
        );
        // Plain selection: copy plus search in tab/window; over
        // the 100-char limit the search items disable.
        let params = sanitize_context_menu_params(&serde_json::json!({
            "selectionText": "lofi beats",
            "editFlags": {"canCopy": true},
        }));
        assert_eq!(
            context_ids(&params),
            ["copy", "|", "ctx-search-tab", "ctx-search-window"]
        );
        let long = "x".repeat(CONTEXT_MENU_SEARCH_CHAR_LIMIT + 1);
        let params = sanitize_context_menu_params(&serde_json::json!({
            "selectionText": long,
            "editFlags": {"canCopy": true},
        }));
        assert_eq!(
            context_ids(&params),
            [
                "copy",
                "|",
                "ctx-search-tab (disabled)",
                "ctx-search-window (disabled)"
            ]
        );
        // Nothing under the pointer: no menu.
        let params = sanitize_context_menu_params(&serde_json::json!({}));
        assert!(context_menu_spec(&params).is_empty());
    }

    #[test]
    fn context_menu_youtube_links_and_search_encoding() {
        assert_eq!(
            youtube_link_for_route("#/watch/abc?playlistId=PL1&timestamp=42").as_deref(),
            Some("https://youtu.be/abc?list=PL1&t=42")
        );
        assert_eq!(
            youtube_link_for_route("#/watch/abc?playlistId=PL1&playlistType=user").as_deref(),
            Some("https://youtu.be/abc")
        );
        assert_eq!(
            youtube_link_for_route("#/channel/UC123/live").as_deref(),
            Some("https://www.youtube.com/channel/UC123/streams")
        );
        assert_eq!(
            youtube_link_for_route("#/playlist/PL1").as_deref(),
            Some("https://www.youtube.com/playlist?list=PL1")
        );
        assert_eq!(
            youtube_link_for_route("#/playlist/PL1?playlistType=user"),
            None
        );
        assert_eq!(youtube_link_for_route("#/subscriptions"), None);
        assert_eq!(
            youtube_link_for_route("#/search/lofi?platform=youtube").as_deref(),
            Some("https://www.youtube.com/results?search_query=lofi")
        );
        assert_eq!(youtube_link_for_route("#/search/lofi"), None);
        // Encoded selections always pass the window-route gate.
        let route = format!("#/search/{}", percent_encode_component("a/b?c d&e"));
        assert_eq!(route, "#/search/a%2Fb%3Fc%20d%26e");
        assert!(validate_window_route(Some(&route)).is_ok());
        // The injected hook names the command and respects a
        // renderer menu that claimed the event first.
        let script = renderer_injection_script(None);
        assert!(script.contains("invoke('context_menu_open'"));
        assert!(script.contains("event.defaultPrevented"));
    }
    #[test]
    fn client_version_format() {
        for good in [
            "2.20261223.01.00",
            "5.20260707",
            "2.0",
            " 2.20261223.01.00 ",
        ] {
            assert!(validate_client_version(good).is_ok(), "{good}");
        }
        assert_eq!(
            validate_client_version(" 2.20261223.01.00 ").unwrap(),
            "2.20261223.01.00"
        );
        for bad in [
            "",
            "mock",
            "2",
            "2..1",
            "2.20261223.01.00.1.2",
            "2.202612230.01.00",
            "2.20261223.01.00\r\nX-Evil: 1",
            "2.2026a223.01.00",
        ] {
            assert!(validate_client_version(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn innertube_proxy_allowlists_endpoint_and_host() {
        assert_eq!(innertube_endpoint("player").unwrap(), "/player");
        assert_eq!(innertube_endpoint("/search").unwrap(), "/search");
        assert_eq!(innertube_endpoint("browse").unwrap(), "/browse");
        assert_eq!(innertube_endpoint("next").unwrap(), "/next");
        assert_eq!(
            innertube_endpoint("/live_chat/get_live_chat").unwrap(),
            "/live_chat/get_live_chat"
        );
        assert_eq!(
            innertube_endpoint("live_chat/get_live_chat").unwrap(),
            "/live_chat/get_live_chat"
        );
        assert_eq!(
            innertube_endpoint("/live_chat/get_live_chat_replay").unwrap(),
            "/live_chat/get_live_chat_replay"
        );
        assert_eq!(
            innertube_endpoint("live_chat/get_live_chat_replay").unwrap(),
            "/live_chat/get_live_chat_replay"
        );
        for bad in [
            "",
            "player/../search",
            "https://youtubei.googleapis.com/youtubei/v1/player",
            // Padded/multi-slash spellings are caller bugs.
            " player",
            "//player",
            "next/",
            "live_chat",
            "/live_chat//get_live_chat",
            "/live_chat//get_live_chat_replay",
            "live_chat/get_live_chat_replay/extra",
        ] {
            assert!(innertube_endpoint(bad).is_err(), "{bad}");
        }
        for good in [
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false&alt=json",
            "https://youtubei.googleapis.com/youtubei/v1/next?prettyPrint=false&alt=json",
            "https://youtubei.googleapis.com/youtubei/v1/live_chat/get_live_chat?alt=json",
            "https://youtubei.googleapis.com/youtubei/v1/live_chat/get_live_chat_replay?alt=json",
        ] {
            assert!(validate_innertube_url(good).is_ok(), "{good}");
        }
        for bad in [
            "http://youtubei.googleapis.com/youtubei/v1/player",
            "https://youtubei.googleapis.com.evil.example/youtubei/v1/player",
            "https://youtubei.googleapis.com@evil.example/youtubei/v1/player",
            "https://youtubei.googleapis.com:8443/youtubei/v1/player",
            "https://www.youtube.com/youtubei/v1/player",
            "https://youtubei.googleapis.com/youtubei/v1/player/extra",
            "https://youtubei.googleapis.com/youtubei/v1/live_chat/get_live_chat/extra",
            "https://youtubei.googleapis.com/youtubei/v1/live_chat/get_live_chat_replay/extra",
        ] {
            assert!(validate_innertube_url(bad).is_err(), "{bad}");
        }
        // Body/token fields: next opens by video or continuation,
        // live chat and its replay poll only a bounded token, and a malformed
        // continuation is rejected on every endpoint.
        assert!(
            validate_innertube_body("/next", &serde_json::json!({"videoId": "abc123"})).is_ok()
        );
        assert!(
            validate_innertube_body("/next", &serde_json::json!({"continuation": "tok"})).is_ok()
        );
        assert!(validate_innertube_body("/next", &serde_json::json!({})).is_err());
        assert!(validate_innertube_body("/next", &serde_json::json!({"videoId": "a b"})).is_err());
        assert!(validate_innertube_body("/next", &serde_json::json!({"videoId": 7})).is_err());
        assert!(validate_innertube_body(
            "/live_chat/get_live_chat",
            &serde_json::json!({"continuation": "tok-1_2"})
        )
        .is_ok());
        assert!(validate_innertube_body(
            "/live_chat/get_live_chat_replay",
            &serde_json::json!({"continuation": "tok-1_2"})
        )
        .is_ok());
        for bad in [
            serde_json::json!({}),
            serde_json::json!({"continuation": ""}),
            serde_json::json!({"continuation": "a b"}),
            serde_json::json!({"continuation": "x".repeat(16 * 1024 + 1)}),
            serde_json::json!({"continuation": 7}),
        ] {
            assert!(
                validate_innertube_body("/live_chat/get_live_chat", &bad).is_err(),
                "{bad}"
            );
            assert!(
                validate_innertube_body("/live_chat/get_live_chat_replay", &bad).is_err(),
                "{bad}"
            );
        }
        assert!(validate_innertube_body("/search", &serde_json::json!({"query": "lofi"})).is_ok());
        assert!(
            validate_innertube_body("/search", &serde_json::json!({"continuation": "a b"}))
                .is_err()
        );
        // Player/search fields go through the net request
        // validate: a usable videoId is required, the query is
        // capped even beside a continuation (the shell forwards
        // both), and errors never echo the value.
        assert!(
            validate_innertube_body("/player", &serde_json::json!({"videoId": "abc123"})).is_ok()
        );
        for bad in [
            serde_json::json!({}),
            serde_json::json!({"videoId": ""}),
            serde_json::json!({"videoId": "a b"}),
            serde_json::json!({"videoId": "x".repeat(257)}),
            serde_json::json!({"videoId": 7}),
        ] {
            assert!(validate_innertube_body("/player", &bad).is_err(), "{bad}");
        }
        let error =
            validate_innertube_body("/player", &serde_json::json!({"videoId": "sekret id"}))
                .unwrap_err();
        assert!(!error.contains("sekret"), "{error}");
        assert!(validate_innertube_body(
            "/search",
            &serde_json::json!({"query": "x".repeat(4096)})
        )
        .is_ok());
        assert!(validate_innertube_body(
            "/search",
            &serde_json::json!({"query": "x".repeat(4097)})
        )
        .is_err());
        assert!(validate_innertube_body(
            "/search",
            &serde_json::json!({"query": "x".repeat(4097), "continuation": "tok"})
        )
        .is_err());
        assert!(
            validate_innertube_body("/search", &serde_json::json!({"continuation": "tok"})).is_ok()
        );
        assert!(validate_innertube_body("/search", &serde_json::json!({"query": 7})).is_err());
        // Browse/search opaque fields and the player attestation
        // fields are capped per field (browseId 256 like videoId,
        // params 4096 like web search, poToken 16 KiB like net
        // tokens), a browse first page needs browseId or a
        // continuation, and signatureTimestamp is a positive
        // integer. Errors name the field, never echo its value.
        assert!(validate_innertube_body(
            "/browse",
            &serde_json::json!({"browseId": "UCSMOQeBJ2RAnuFungnQOxLg", "params": "EgZ2aWRlb3PyBgQKAjoA"})
        )
        .is_ok());
        assert!(validate_innertube_body(
            "/browse",
            &serde_json::json!({"browseId": "x".repeat(256), "params": "p".repeat(4096)})
        )
        .is_ok());
        assert!(
            validate_innertube_body("/browse", &serde_json::json!({"continuation": "tok"})).is_ok()
        );
        assert!(validate_innertube_body("/browse", &serde_json::json!({})).is_err());
        for bad in [
            serde_json::json!({"browseId": ""}),
            serde_json::json!({"browseId": "a b"}),
            serde_json::json!({"browseId": "x".repeat(257)}),
            serde_json::json!({"browseId": 7}),
            serde_json::json!({"browseId": "UCabc", "params": ""}),
            serde_json::json!({"browseId": "UCabc", "params": "a b"}),
            serde_json::json!({"browseId": "UCabc", "params": "p".repeat(4097)}),
            serde_json::json!({"browseId": "UCabc", "params": 7}),
        ] {
            assert!(validate_innertube_body("/browse", &bad).is_err(), "{bad}");
        }
        assert!(validate_innertube_body(
            "/search",
            &serde_json::json!({"query": "lofi", "params": "EgIQAQ=="})
        )
        .is_ok());
        for bad in [
            serde_json::json!({"query": "lofi", "params": ""}),
            serde_json::json!({"query": "lofi", "params": "p".repeat(4097)}),
            serde_json::json!({"continuation": "tok", "params": "a b"}),
        ] {
            assert!(validate_innertube_body("/search", &bad).is_err(), "{bad}");
        }
        let attested = |po_token: Value, timestamp: Value| {
            serde_json::json!({
                "videoId": "abc123",
                "serviceIntegrityDimensions": {"poToken": po_token},
                "playbackContext": {"contentPlaybackContext": {
                    "signatureTimestamp": timestamp
                }},
            })
        };
        assert!(validate_innertube_body(
            "/player",
            &attested(
                serde_json::json!("t".repeat(16 * 1024)),
                serde_json::json!(19900)
            )
        )
        .is_ok());
        for bad in [
            attested(serde_json::json!(""), serde_json::json!(19900)),
            attested(serde_json::json!("a b"), serde_json::json!(19900)),
            attested(
                serde_json::json!("t".repeat(16 * 1024 + 1)),
                serde_json::json!(19900),
            ),
            attested(serde_json::json!(7), serde_json::json!(19900)),
            attested(serde_json::json!("tok"), serde_json::json!(0)),
            attested(serde_json::json!("tok"), serde_json::json!(-1)),
            attested(serde_json::json!("tok"), serde_json::json!(19900.5)),
            attested(serde_json::json!("tok"), serde_json::json!("19900")),
            serde_json::json!({"videoId": "abc123", "serviceIntegrityDimensions": {}}),
            serde_json::json!({"videoId": "abc123", "serviceIntegrityDimensions": "tok"}),
            serde_json::json!({"videoId": "abc123", "playbackContext": {}}),
        ] {
            assert!(validate_innertube_body("/player", &bad).is_err(), "{bad}");
        }
        let error =
            validate_innertube_body("/browse", &serde_json::json!({"browseId": "sekret id"}))
                .unwrap_err();
        assert!(!error.contains("sekret"), "{error}");
        let error = validate_innertube_body(
            "/player",
            &attested(serde_json::json!("sekret token"), serde_json::json!(19900)),
        )
        .unwrap_err();
        assert!(!error.contains("sekret"), "{error}");
        assert_eq!(validate_api_key(None).unwrap(), None);
        assert_eq!(validate_api_key(Some("  ".into())).unwrap(), None);
        assert!(validate_api_key(Some("AIzaSyA-1_2".into())).is_ok());
        assert!(validate_api_key(Some("key&admin=1".into())).is_err());
    }

    #[test]
    fn first_launch_opens_only_normalized_web_links() {
        let args = |values: &[&str]| {
            values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(first_launch_link(&[]), None);
        assert_eq!(first_launch_link(&args(&["--new-window"])), None);
        assert_eq!(
            first_launch_link(&args(&["opentubex://https://www.youtube.com/watch?v=abc"])),
            Some("https://www.youtube.com/watch?v=abc".to_string())
        );
        // --new-window keeps its link on first launch too.
        assert_eq!(
            first_launch_link(&args(&["--new-window", "https://example.com"])),
            Some("https://example.com".to_string())
        );
        assert_eq!(first_launch_link(&args(&["file:///etc/passwd"])), None);
        assert_eq!(first_launch_link(&args(&["opentubex://watch?v=abc"])), None);
    }

    #[test]
    fn bool_setting_reads_only_boolean_values() {
        assert_eq!(
            bool_setting_value(Some(r#"{"_id":"openDeepLinksInNewWindow","value":true}"#)),
            Some(true)
        );
        assert_eq!(bool_setting_value(Some(r#"{"value":false}"#)), Some(false));
        assert_eq!(bool_setting_value(Some(r#"{"value":"yes"}"#)), None);
        assert_eq!(bool_setting_value(Some("not json")), None);
        assert_eq!(bool_setting_value(None), None);
    }

    #[test]
    fn tray_preference_update_maps_settings_and_defaults() {
        // Each tray setting touches only its own preference.
        assert_eq!(
            tray_preference_update("hideToTrayOnClose", Some(true)),
            Some(tray::TrayPreferences {
                hide_to_tray_on_close: Some(true),
                ..Default::default()
            })
        );
        assert_eq!(
            tray_preference_update("useTrayIcon", Some(false)),
            Some(tray::TrayPreferences {
                use_tray_icon: Some(false),
                ..Default::default()
            })
        );
        // A removed setting restores the Electron default.
        assert_eq!(
            tray_preference_update("useTrayIcon", None).and_then(|update| update.use_tray_icon),
            Some(true)
        );
        assert_eq!(
            tray_preference_update("hideToTrayOnMinimize", None)
                .and_then(|update| update.hide_to_tray_on_minimize),
            Some(false)
        );
        // Other settings are not tray preferences.
        assert_eq!(
            tray_preference_update("openDeepLinksInNewWindow", Some(true)),
            None
        );
        assert_eq!(tray_preference_update("", Some(true)), None);
    }

    #[test]
    fn innertube_stamp_uses_injected_version() {
        let mut body = serde_json::json!({
            "context": {"client": {"clientName": "WEB", "clientVersion": "9.9"}}
        });
        stamp_client_version(&mut body, Some("2.20261223.01.00")).unwrap();
        assert_eq!(
            body["context"]["client"]["clientVersion"],
            "2.20261223.01.00"
        );
        // No injection: a well-formed body version passes, a missing
        // or malformed one does not.
        stamp_client_version(&mut body, None).unwrap();
        let mut missing = serde_json::json!({"context": {"client": {"clientName": "WEB"}}});
        assert!(stamp_client_version(&mut missing, None).is_err());
        let mut malformed = serde_json::json!({"context": {"client": {"clientVersion": "mock"}}});
        assert!(stamp_client_version(&mut malformed, None).is_err());
        // A padded body version is normalized, not forwarded padded
        // for the transport to drop as a header token.
        let mut padded =
            serde_json::json!({"context": {"client": {"clientVersion": " 2.20261223.01.00 "}}});
        stamp_client_version(&mut padded, None).unwrap();
        assert_eq!(
            padded["context"]["client"]["clientVersion"],
            "2.20261223.01.00"
        );
        assert!(stamp_client_version(&mut serde_json::json!({}), Some("2.0")).is_err());
        // The stamped context goes through the net validate:
        // hl/gl are bounded locale tokens, and no error echoes
        // the offending value.
        let context_body = |hl: Value, gl: Value| {
            serde_json::json!({"context": {"client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "2.20261223.01.00",
                "hl": hl,
                "gl": gl,
            }}})
        };
        assert!(validate_innertube_context(&context_body(
            serde_json::json!("en-US"),
            serde_json::json!("US")
        ))
        .is_ok());
        for bad in [
            context_body(serde_json::json!(""), serde_json::json!("US")),
            context_body(serde_json::json!("en US"), serde_json::json!("US")),
            context_body(serde_json::json!("x".repeat(33)), serde_json::json!("US")),
            context_body(serde_json::json!(7), serde_json::json!("US")),
            context_body(serde_json::json!("en"), serde_json::json!("U/S")),
            serde_json::json!({"context": {"client": {"clientVersion": "2.0"}}}),
        ] {
            assert!(validate_innertube_context(&bad).is_err(), "{bad}");
        }
        let error = validate_innertube_context(&context_body(
            serde_json::json!("sekret hl"),
            serde_json::json!("US"),
        ))
        .unwrap_err();
        assert!(!error.contains("sekret"), "{error}");
        // clientName stays open past the net enum but bounded
        // (64-byte token charset); visitorData is an optional
        // 16 KiB token. Neither error echoes the value.
        let named_body = |client_name: Value, visitor_data: Value| {
            serde_json::json!({"context": {"client": {
                "clientName": client_name,
                "clientVersion": "2.20261223.01.00",
                "hl": "en",
                "gl": "US",
                "visitorData": visitor_data,
            }}})
        };
        assert!(validate_innertube_context(&named_body(
            serde_json::json!("TVHTML5_SIMPLY_EMBEDDED_PLAYER"),
            serde_json::json!("v".repeat(16 * 1024)),
        ))
        .is_ok());
        for bad in [
            named_body(serde_json::json!(""), serde_json::json!("visitor")),
            named_body(serde_json::json!("WEB REMIX"), serde_json::json!("visitor")),
            named_body(serde_json::json!("WEB;evil"), serde_json::json!("visitor")),
            named_body(
                serde_json::json!("c".repeat(65)),
                serde_json::json!("visitor"),
            ),
            named_body(serde_json::json!(7), serde_json::json!("visitor")),
            named_body(serde_json::json!("WEB"), serde_json::json!("")),
            named_body(serde_json::json!("WEB"), serde_json::json!("a b")),
            named_body(
                serde_json::json!("WEB"),
                serde_json::json!("v".repeat(16 * 1024 + 1)),
            ),
            named_body(serde_json::json!("WEB"), serde_json::json!(7)),
        ] {
            assert!(validate_innertube_context(&bad).is_err(), "{bad}");
        }
        let error = validate_innertube_context(&named_body(
            serde_json::json!("WEB"),
            serde_json::json!("sekret visitor"),
        ))
        .unwrap_err();
        assert!(!error.contains("sekret"), "{error}");
        let error = validate_client_version("sekret").unwrap_err();
        assert!(!error.contains("sekret"), "{error}");
    }

    #[test]
    fn sabr_url_allowlist_is_youtubei_and_googlevideo_only() {
        for good in [
            "https://rr1---sn-example.googlevideo.com/videoplayback?sabr=1&rn=0",
            "https://googlevideo.com/videoplayback",
            "https://youtubei.googleapis.com/youtubei/v1/player",
        ] {
            assert!(validate_sabr_url(good).is_ok(), "{good}");
        }
        for bad in [
            "http://rr1.googlevideo.com/videoplayback",
            "https://googlevideo.com.evil.example/videoplayback",
            "https://evilgooglevideo.com/videoplayback",
            "https://rr1.googlevideo.com@evil.example/videoplayback",
            "https://rr1.googlevideo.com:8443/videoplayback",
            "https://rr1.googlevideo.com/other",
            "https://www.youtube.com/videoplayback",
            "https://youtubei.googleapis.com/other",
            "https://example.invalid/videoplayback",
        ] {
            let error = validate_sabr_url(bad).unwrap_err();
            assert!(!error.contains("evil"), "{bad}: {error}");
        }
    }

    #[test]
    fn ump_host_learns_pair_and_resets_per_stream() {
        let request = |kind: &str, itag: i64, url: &str| {
            UmpHostRequest::from_bridge_json(&serde_json::json!({
                "url": url,
                "format": {"itag": itag, "lastModified": "1700000000000"},
                "streamKind": kind,
                "videoFormatId": "137-1700000000000-",
            }))
            .unwrap()
        };
        let mut state = UmpState::new();
        prepare_ump_host(
            &mut state,
            &request(
                "audio",
                140,
                "https://rr1.googlevideo.com/videoplayback?a=1",
            ),
        );
        assert_eq!(state.host.audio_format.as_ref().unwrap().itag, 140);
        assert_eq!(state.host.video_format.as_ref().unwrap().itag, 137);
        prepare_ump_host(
            &mut state,
            &request(
                "video",
                248,
                "https://rr1.googlevideo.com/videoplayback?a=1",
            ),
        );
        assert_eq!(state.host.video_format.as_ref().unwrap().itag, 248);
        // A new stream URL drops the learned pair with the session.
        prepare_ump_host(
            &mut state,
            &request(
                "video",
                136,
                "https://rr2.googlevideo.com/videoplayback?b=2",
            ),
        );
        assert!(state.host.audio_format.is_none());
        assert_eq!(state.host.video_format.as_ref().unwrap().itag, 136);
        assert!(state.host.session().is_none());
    }

    #[test]
    fn proxy_url_validation_falls_back_to_no_proxy() {
        let url = |text: &str| tauri::Url::parse(text).unwrap();
        assert_eq!(validated_proxy_url(None), None);
        for good in [
            "http://127.0.0.1:3128/",
            "socks5://127.0.0.1:9050/",
            "http://user:pass@proxy.example:8080/",
            "socks5://[::1]:9050/",
        ] {
            assert_eq!(
                validated_proxy_url(Some(url(good))).map(|url| url.to_string()),
                Some(good.to_string()),
                "{good}"
            );
        }
        // Anything Tauri cannot apply as a proxy is no proxy,
        // never a builder value the webview would mishandle.
        for bad in [
            "https://proxy.example:8443/",
            "socks4://127.0.0.1:9050/",
            "socks5://127.0.0.1/",
            "http://proxy.example:8080/path",
            "http://proxy.example:8080/?x=1",
            "http://proxy.example:8080/#frag",
        ] {
            assert_eq!(validated_proxy_url(Some(url(bad))), None, "{bad}");
        }
    }

    #[test]
    fn ump_host_injection_names_the_command_and_keeps_existing_hook() {
        let script = renderer_injection_script(None);
        assert!(script.contains("window.OpenTubeXHost.sabrUmpRequest"));
        assert!(script.contains("invoke('sabr_ump_request',{request})"));
        assert!(script.contains("if(!window.OpenTubeXHost.sabrUmpRequest)"));
        assert!(script.contains("if(!window.OpenTubeXHost.bgutilsUrls)"));
        for key in ["botguard", "utils", "webpo"] {
            assert!(
                script.contains(&format!("{key}:'tauri://localhost/bgutils/{key}.js'")),
                "{key}"
            );
        }
        assert!(script.contains("value:null"));
    }
}

#[cfg(test)]
mod command_gate_inventory {
    //! Every registered Tauri command must gate on the calling
    //! window before doing work: renderer commands refuse the
    //! isolated `po-token` mint window (and any other
    //! non-renderer window), and `po_token_fetch` is the one
    //! inverse gate, mint window only. This reads the shell
    //! sources so a new command without a gate fails here
    //! instead of shipping reachable from BotGuard code in the
    //! mint window. It is a source inventory, not a proof: the
    //! gate call must appear in the first 800 bytes of the
    //! command body, which also keeps it ahead of argument
    //! validation and state. A command defined in a file not
    //! listed here still fails the registered/defined set
    //! comparison below.

    const SOURCES: &[&str] = &[
        include_str!("lib.rs"),
        include_str!("attestation_command.rs"),
        include_str!("bilibili_proxy.rs"),
        include_str!("cast_discovery.rs"),
        include_str!("pairing.rs"),
        include_str!("po_token.rs"),
        include_str!("rss_refresh.rs"),
        include_str!("rumble_challenge.rs"),
        include_str!("rumble_session.rs"),
        include_str!("soundcloud.rs"),
        include_str!("tray.rs"),
        include_str!("twitch_account.rs"),
        include_str!("ytdlp.rs"),
    ];

    const GATE_CALLS: &[&str] = &[
        "require_renderer",
        "renderer_window(",
        "check_renderer_window(",
        "owner_id(",
        "set_visible(",
        "renderer_power_save_holder(",
        "context_menu_window_allowed(",
        "window.label() != WINDOW_LABEL",
    ];

    fn command_bodies(source: &str) -> Vec<(&str, &str)> {
        let needle = concat!("#[tauri::", "command]");
        let mut found = Vec::new();
        let mut rest = source;
        while let Some(at) = rest.find(needle) {
            rest = &rest[at + needle.len()..];
            let Some(fn_at) = rest.find("fn ") else {
                break;
            };
            let after_fn = &rest[fn_at + 3..];
            let name_len = after_fn
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                .count();
            let name = &after_fn[..name_len];
            let Some(brace) = after_fn.find('{') else {
                break;
            };
            let body = &after_fn[brace..];
            let head = body.get(..body.len().min(800)).unwrap_or(body);
            found.push((name, head));
            rest = body;
        }
        found
    }

    #[test]
    fn every_registered_command_gates_on_its_window() {
        let mut commands = Vec::new();
        for source in SOURCES {
            commands.extend(command_bodies(source));
        }
        assert_eq!(
            commands.len(),
            81,
            "command count changed; gate the new command on its window, then update this inventory"
        );
        for (name, body) in &commands {
            assert!(
                GATE_CALLS.iter().any(|call| body.contains(call)),
                "{name} has no window gate in the first 800 bytes of its body"
            );
        }
        let handler = SOURCES[0]
            .split(concat!("generate_handler", "!["))
            .nth(1)
            .expect("generate_handler registration in lib.rs");
        let handler = handler.split("])").next().unwrap_or_default();
        let mut registered: Vec<&str> = handler
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                line.trim_end_matches(',')
                    .rsplit("::")
                    .next()
                    .unwrap_or(line)
            })
            .collect();
        let mut defined: Vec<&str> = commands.iter().map(|(name, _)| *name).collect();
        registered.sort_unstable();
        defined.sort_unstable();
        assert_eq!(
            registered, defined,
            "registered commands and gated command definitions differ"
        );
    }
}
