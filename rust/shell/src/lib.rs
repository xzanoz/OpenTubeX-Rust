//! Library entry point for the Tauri 2 shell. Desktop binary and
//! Android/iOS both call `run()` (standard Tauri 2 template shape).

/// Platform-independent core logic, re-exported for the shell.
pub use opentubex_core as core;

use std::collections::HashMap;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::io::{Read, Write};
use std::net::UdpSocket;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use opentubex_net::http::UreqTransport;
use opentubex_net::invidious::{InvidiousClient, SearchSettings};
use opentubex_storage::datastores::{open_datastore, OpenedDatastore};
use opentubex_storage::{Doc, DocId};
use serde_json::Value;

mod invidious_route;
pub mod native_media;
pub mod parity_audit;
mod tray;
mod ytdlp;
use invidious_route::{check_instance, parse_route, Route, Tab};
use native_media::{DlnaDevice, MediaProxy};

struct AppState {
    data_dir: PathBuf,
    opened: Arc<Mutex<Vec<OpenedDatastore>>>,
    downloads: Arc<Mutex<Vec<Arc<DownloadJob>>>>,
    next_download_id: AtomicU64,
    cast_devices: Arc<Mutex<HashMap<String, DlnaDevice>>>,
    selected_cast_device: Arc<Mutex<Option<String>>>,
    active_cast: Arc<Mutex<Option<CastSlot>>>,
}

/// The one cast slot. `Starting` reserves it while the proxy starts
/// and the SOAP actions run, so a second start or a stop cannot
/// interleave with a half-started cast; `Active` owns the media
/// proxy, which stops with the cast.
enum CastSlot {
    Starting {
        device_id: String,
    },
    Active {
        device_id: String,
        proxy: MediaProxy,
    },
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

// Datastore commands are async with the SQLite work on
// `spawn_blocking`: a synchronous command runs on the main thread,
// where a find-all or a write would stall the window.
#[tauri::command]
async fn datastore_documents(
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<Vec<Value>, String> {
    let data_dir = state.data_dir.clone();
    let opened = Arc::clone(&state.opened);
    tauri::async_runtime::spawn_blocking(move || {
        with_datastore(&data_dir, &opened, &name, |entry| {
            entry
                .store
                .find(&serde_json::json!({}))
                .map_err(|e| e.to_string())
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
    state: tauri::State<'_, AppState>,
    name: String,
    doc: Value,
) -> Result<Value, String> {
    let data_dir = state.data_dir.clone();
    let opened = Arc::clone(&state.opened);
    tauri::async_runtime::spawn_blocking(move || {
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
    .map_err(|e| e.to_string())?
}

/// Removes one document and its child rows. Returns whether it existed.
/// `id` is a string or a number; the two stay distinct.
#[tauri::command]
async fn datastore_remove(
    state: tauri::State<'_, AppState>,
    name: String,
    id: Value,
) -> Result<bool, String> {
    let id = doc_id(&id)?;
    let data_dir = state.data_dir.clone();
    let opened = Arc::clone(&state.opened);
    tauri::async_runtime::spawn_blocking(move || {
        with_datastore(&data_dir, &opened, &name, |entry| {
            entry.store.remove(&id).map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(|e| e.to_string())?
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
    instance: String,
    path: Option<String>,
    query: Option<String>,
) -> Result<Value, String> {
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

const MAX_ACTIVE_DOWNLOADS: usize = 4;
const MAX_REMEMBERED_DOWNLOADS: usize = 50;

/// Starts downloading `url` into the user's Downloads folder under a
/// sanitized variant of `file_name` (or the URL's last path segment),
/// never overwriting an existing file. Returns the job snapshot;
/// poll `download_list` for progress. Http and https URLs both run;
/// see `native_media`.
#[tauri::command]
fn download_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    file_name: Option<String>,
) -> Result<Value, String> {
    use tauri::Manager;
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
    std::thread::spawn(move || {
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
    Ok(snapshot)
}

/// Snapshots of remembered downloads, oldest first.
#[tauri::command]
fn download_list(state: tauri::State<'_, AppState>) -> Result<Vec<Value>, String> {
    let downloads = state.downloads.lock().map_err(|e| e.to_string())?;
    Ok(downloads.iter().map(|job| job.snapshot()).collect())
}

/// Asks an active download to stop; its partial file is removed.
/// Returns whether a running download was found.
#[tauri::command]
fn download_cancel(state: tauri::State<'_, AppState>, id: u64) -> Result<bool, String> {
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
fn download_pause(state: tauri::State<'_, AppState>, id: u64) -> Result<Value, String> {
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
fn download_resume(state: tauri::State<'_, AppState>, id: u64) -> Result<Value, String> {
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
    state: tauri::State<'_, AppState>,
    id: u64,
    delete_file: Option<bool>,
) -> Result<Value, String> {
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
async fn cast_discover(state: tauri::State<'_, AppState>) -> Result<Vec<Value>, String> {
    let cast_devices = Arc::clone(&state.cast_devices);
    let selected_cast_device = Arc::clone(&state.selected_cast_device);
    let active_cast = Arc::clone(&state.active_cast);
    let devices = tauri::async_runtime::spawn_blocking(discover_dlna_devices)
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
    let active_id = match active_cast.lock() {
        Ok(active) => match &*active {
            Some(CastSlot::Starting { device_id }) | Some(CastSlot::Active { device_id, .. }) => {
                Some(device_id.clone())
            }
            None => None,
        },
        Err(_) => None,
    };
    let mut known = cast_devices.lock().map_err(|e| e.to_string())?;
    let active_device = active_id.and_then(|id| known.get(&id).cloned());
    *known = devices
        .into_iter()
        .map(|device| (device.id.clone(), device))
        .collect();
    if let Some(device) = active_device {
        known.insert(device.id.clone(), device);
    }
    // A selection that vanished this round is cleared, so a later
    // cast_start cannot aim at a device that is gone.
    if let Ok(mut selected) = selected_cast_device.lock() {
        if selected.as_ref().is_some_and(|id| !known.contains_key(id)) {
            *selected = None;
        }
    }
    Ok(list)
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
    let mut devices = Vec::new();
    for (location, sender_ip) in locations {
        let Ok((status, body)) = native_media::http_request("GET", &location, &[], None, 256_000)
        else {
            continue;
        };
        if !(200..300).contains(&status) {
            continue;
        }
        let description = String::from_utf8_lossy(&body);
        if let Some(device) = native_media::parse_dlna_device(&description, &location, &sender_ip) {
            devices.push(device);
        }
    }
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
    state: tauri::State<'_, AppState>,
    device_id: Option<String>,
) -> Result<Value, String> {
    let Some(device_id) = device_id else {
        *state
            .selected_cast_device
            .lock()
            .map_err(|e| e.to_string())? = None;
        return Ok(serde_json::json!({"deviceId": null, "deviceName": null}));
    };
    let device_id = device_id.trim().to_string();
    if device_id.is_empty() {
        return Err("device_id must not be empty; pass null to clear the selection".to_string());
    }
    let device = {
        let known = state.cast_devices.lock().map_err(|e| e.to_string())?;
        known.get(&device_id).cloned().ok_or_else(|| {
            "casting device is not discovered or no longer connected; \
             run cast_discover first"
                .to_string()
        })?
    };
    *state
        .selected_cast_device
        .lock()
        .map_err(|e| e.to_string())? = Some(device.id.clone());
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
/// `media_url`); there is no audio mux in the Tauri shell yet. A
/// failed start stops the proxy and frees the slot.
#[tauri::command]
async fn cast_start(
    state: tauri::State<'_, AppState>,
    device_id: String,
    media_url: String,
    title: String,
) -> Result<Value, String> {
    let cast_devices = Arc::clone(&state.cast_devices);
    let active_cast = Arc::clone(&state.active_cast);
    native_media::parse_http_url(&media_url)?;
    if title.chars().count() > 500 {
        return Err("title is too long".to_string());
    }
    let device_id = device_id.trim().to_string();
    let device_id = if device_id.is_empty() {
        state
            .selected_cast_device
            .lock()
            .map_err(|e| e.to_string())?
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
        let known = cast_devices.lock().map_err(|e| e.to_string())?;
        known.get(&device_id).cloned().ok_or_else(|| {
            "casting device is not discovered or no longer connected; \
             run cast_discover first"
                .to_string()
        })?
    };
    {
        let mut active = active_cast.lock().map_err(|e| e.to_string())?;
        if active.is_some() {
            return Err("already casting; stop the current cast first".to_string());
        }
        *active = Some(CastSlot::Starting {
            device_id: device.id.clone(),
        });
    }
    let started = start_cast(&device, &media_url, &title).await;
    match started {
        Ok(proxy) => {
            let Ok(mut active) = active_cast.lock() else {
                // Poisoned lock: dropping the proxy stops it rather
                // than leaving a cast nobody can stop.
                drop(proxy);
                return Err("cast state is unavailable".to_string());
            };
            *active = Some(CastSlot::Active {
                device_id: device.id.clone(),
                proxy,
            });
            Ok(serde_json::json!({
                "deviceId": device.id,
                "deviceName": device.name,
            }))
        }
        Err(error) => {
            if let Ok(mut active) = active_cast.lock() {
                *active = None;
            }
            Err(error)
        }
    }
}

/// Starts the media proxy, then SetAVTransportURI and Play against
/// the proxy URL. Any failure stops the proxy; a Play failure also
/// sends Stop, since the device already holds the URI.
async fn start_cast(
    device: &DlnaDevice,
    media_url: &str,
    title: &str,
) -> Result<MediaProxy, String> {
    let proxy = native_media::start_media_proxy(media_url, &device.address)?;
    let proxy_url = proxy.url.clone();
    let cast_device = device.clone();
    let title = title.to_string();
    let result = tauri::async_runtime::spawn_blocking(move || {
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
        if let Err(error) =
            avtransport(&cast_device, "Play", &[("InstanceID", "0"), ("Speed", "1")])
        {
            let _ = avtransport(&cast_device, "Stop", &[("InstanceID", "0")]);
            return Err(error);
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
async fn cast_stop(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let cast_devices = Arc::clone(&state.cast_devices);
    let active_cast = Arc::clone(&state.active_cast);
    let slot = {
        let mut active = active_cast.lock().map_err(|e| e.to_string())?;
        match &*active {
            None => return Err("no active cast to stop".to_string()),
            Some(CastSlot::Starting { .. }) => {
                return Err("cast is still starting; try again in a moment".to_string())
            }
            Some(CastSlot::Active { .. }) => active.take(),
        }
    };
    let Some(CastSlot::Active { device_id, proxy }) = slot else {
        return Err("no active cast to stop".to_string());
    };
    proxy.stop();
    let device = {
        let known = cast_devices.lock().map_err(|e| e.to_string())?;
        known.get(&device_id).cloned()
    };
    let Some(device) = device else {
        return Err("casting device is no longer connected".to_string());
    };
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
    let (status, _) = native_media::http_request(
        "POST",
        &device.control_url,
        &[
            ("Content-Type", "text/xml; charset=\"utf-8\""),
            ("SOAPACTION", &soap_action),
        ],
        Some(body.as_bytes()),
        256_000,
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
//   Tab/session content stays renderer-owned; the shell restores
//   geometry only, like the legacy app-wide `bounds` setting.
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
// - Tray is not wired yet: it needs the `tray-icon` feature on the
//   `tauri` dependency in `Cargo.toml` (menu Show/Hide/Quit,
//   hide-on-close/minimize preferences from `tray.js`). Until
//   then closing the window quits, matching the Electron default
//   `hideToTrayOnClose = false`.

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

/// Applies saved geometry in `setup`. The window already exists
/// from `tauri.conf.json`, so this can flash the default size on
/// slow starts; creating the window in code instead is a larger
/// change. Bounds that no longer intersect a display are skipped,
/// but a saved maximized flag still applies, like the Electron
/// shell.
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
fn encode_second_instance(args: &[String]) -> String {
    format!(
        "{SINGLE_INSTANCE_MAGIC} {}\n",
        serde_json::to_string(args).unwrap_or_else(|_| "[]".to_string())
    )
}

/// Parses one handoff line. Anything without the magic, or with
/// more than 64 arguments, is not this app and is dropped; the
/// renderer must still treat the arguments as untrusted input,
/// like a deep link, since any local process can send them.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn decode_second_instance(line: &str) -> Option<Vec<String>> {
    let rest = line.trim_end().strip_prefix(SINGLE_INSTANCE_MAGIC)?;
    let args: Vec<String> = serde_json::from_str(rest.trim()).ok()?;
    if args.len() > 64 || args.iter().any(|arg| arg.len() > 4096) {
        return None;
    }
    Some(args)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn read_capped_line(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if buffer.len() > MAX_SECOND_INSTANCE_LINE {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if buffer.contains(&b'\n') {
                    break;
                }
            }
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
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    if stream
        .write_all(encode_second_instance(args).as_bytes())
        .is_err()
    {
        return false;
    }
    read_capped_line(&mut stream)
        .is_some_and(|reply| reply.trim_end() == format!("{SINGLE_INSTANCE_MAGIC} OK"))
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
    on_second_instance: impl Fn(Vec<String>) + Send + 'static,
) -> bool {
    if notify_existing_instance(addr, args) {
        return false;
    }
    match TcpListener::bind(addr) {
        Ok(listener) => {
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let Some(line) = read_capped_line(&mut stream) else {
                        continue;
                    };
                    if let Some(args) = decode_second_instance(&line) {
                        let _ =
                            stream.write_all(format!("{SINGLE_INSTANCE_MAGIC} OK\n").as_bytes());
                        on_second_instance(args);
                    }
                }
            });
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
    use tauri::{Emitter, Manager};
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Filled in during setup: the data dir for window-state saves
    // from the window-event handler, and the app handle the
    // single-instance listener uses to focus the main window.
    let state_dir: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let app_handle_slot: Arc<Mutex<Option<tauri::AppHandle>>> = Arc::new(Mutex::new(None));
    // Like the Electron shell, development runs skip the lock so a
    // dev build can sit beside the installed app.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if !cfg!(debug_assertions) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let slot = Arc::clone(&app_handle_slot);
        let addr: SocketAddr = SINGLE_INSTANCE_ADDR.parse().expect("loopback address");
        let proceed = claim_single_instance_at(addr, &args, move |args| {
            use tauri::{Emitter, Manager};
            let handle = slot.lock().ok().and_then(|slot| slot.clone());
            if let Some(handle) = handle {
                if let Some(window) = handle.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                // `--new-window` and deep-link URLs ride along for
                // the renderer; the shell has one window for now.
                let _ = handle.emit("second-instance", args);
            }
        });
        if !proceed {
            return;
        }
    }
    let event_state_dir = Arc::clone(&state_dir);
    let last_window_save: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .on_window_event(move |_window, _event| {
            let _ = (&event_state_dir, &last_window_save);
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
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
                if let Ok(mut slot) = app_handle_slot.lock() {
                    *slot = Some(app.handle().clone());
                }
                if let Some(window) = app.get_webview_window("main") {
                    restore_window_state(&window, &data_dir);
                }
            }
            app.manage(AppState {
                data_dir,
                opened: Arc::new(Mutex::new(Vec::new())),
                downloads: Arc::new(Mutex::new(Vec::new())),
                next_download_id: AtomicU64::new(0),
                cast_devices: Arc::new(Mutex::new(HashMap::new())),
                selected_cast_device: Arc::new(Mutex::new(None)),
                active_cast: Arc::new(Mutex::new(None)),
            });
            tray::setup(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            datastore_documents,
            datastore_upsert,
            datastore_remove,
            invidious_get,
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
            ytdlp::ytdlp_download_start,
            ytdlp::ytdlp_download_list,
            ytdlp::ytdlp_download_cancel
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenTubeX shell");
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;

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
    fn only_finished_downloads_notify() {
        assert!(should_notify_download("done"));
        assert!(should_notify_download("error"));
        assert!(!should_notify_download("cancelled"));
        assert!(!should_notify_download("active"));
        assert!(!should_notify_download("paused"));
    }
}
