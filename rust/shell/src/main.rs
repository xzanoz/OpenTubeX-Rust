//! Tauri 2 shell, phase 5 of the Rust migration.
//!
//! Hosts the Leptos/WASM renderer first (the existing renderer until
//! parity), proving packaging and platform integration before the UI
//! rewrite finishes. Commands expose the Rust storage and networking
//! crates to the renderer; the player/extractor/PO-token JS bridge
//! (phase 7) runs in the webview.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use opentubex_net::http::UreqTransport;
use opentubex_net::invidious::{InvidiousClient, SearchSettings};
use opentubex_storage::datastores::{open_datastore, OpenedDatastore};
use opentubex_storage::{Doc, DocId};
use serde_json::Value;

mod invidious_route;
use invidious_route::{check_instance, parse_route, Route, Tab};

struct AppState {
    data_dir: PathBuf,
    opened: Mutex<Vec<OpenedDatastore>>,
}

/// Runs `f` on the named catalog datastore, opening it on first use.
/// Unknown names are rejected by the storage catalog.
fn with_datastore<T>(
    state: &AppState,
    name: &str,
    f: impl FnOnce(&mut OpenedDatastore) -> Result<T, String>,
) -> Result<T, String> {
    let mut opened = state.opened.lock().map_err(|e| e.to_string())?;
    if !opened.iter().any(|entry| entry.spec.name == name) {
        let entry = open_datastore(&state.data_dir, name).map_err(|e| e.to_string())?;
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

#[tauri::command]
fn datastore_documents(
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<Vec<Value>, String> {
    with_datastore(&state, &name, |entry| {
        entry
            .store
            .find(&serde_json::json!({}))
            .map_err(|e| e.to_string())
    })
}

/// Inserts or replaces one document, returning the stored document.
/// A missing or `null` `_id` gets a generated id, like `insertAsync`.
/// Child rows are not split out here, matching the storage CRUD layer:
/// an existing document's `has_children` flag and child rows are kept.
#[tauri::command]
fn datastore_upsert(
    state: tauri::State<'_, AppState>,
    name: String,
    doc: Value,
) -> Result<Value, String> {
    with_datastore(&state, &name, |entry| {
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
}

/// Removes one document and its child rows. Returns whether it existed.
/// `id` is a string or a number; the two stay distinct.
#[tauri::command]
fn datastore_remove(
    state: tauri::State<'_, AppState>,
    name: String,
    id: Value,
) -> Result<bool, String> {
    let id = doc_id(&id)?;
    with_datastore(&state, &name, |entry| {
        entry.store.remove(&id).map_err(|e| e.to_string())
    })
}

/// Read-only Invidious calls for the renderer, allowlisted by `path`:
/// `"popular"` (the default), `"search?q=..."` and
/// `"search/suggestions"` (search text in `q` or the `query`
/// argument), `"videos/<videoId>"`, `"channels/<channelId>"` with an
/// optional `videos`/`shorts`/`streams`/`playlists` tab, and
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
    let client = InvidiousClient::new(UreqTransport::new(), instance);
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
        },
        Route::Playlist { id, page } => client.get_playlist_info(&id, page, now_ms),
    };
    result.map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            let data_dir = app.path().app_data_dir().expect("app data dir");
            std::fs::create_dir_all(&data_dir).expect("create app data dir");
            app.manage(AppState {
                data_dir,
                opened: Mutex::new(Vec::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            datastore_documents,
            datastore_upsert,
            datastore_remove,
            invidious_get
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenTubeX shell");
}
