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

use opentubex_storage::datastores::{open_datastore, OpenedDatastore};
use serde_json::Value;

struct AppState {
    data_dir: PathBuf,
    opened: Mutex<Vec<OpenedDatastore>>,
}

#[tauri::command]
fn datastore_documents(
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<Vec<Value>, String> {
    let mut opened = state.opened.lock().map_err(|e| e.to_string())?;
    if !opened.iter().any(|entry| entry.spec.name == name) {
        let entry = open_datastore(&state.data_dir, &name).map_err(|e| e.to_string())?;
        opened.push(entry);
    }
    let entry = opened
        .iter()
        .find(|entry| entry.spec.name == name)
        .expect("just opened");
    entry
        .store
        .find(&serde_json::json!({}))
        .map_err(|e| e.to_string())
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
        .invoke_handler(tauri::generate_handler![datastore_documents])
        .run(tauri::generate_context!())
        .expect("error while running OpenTubeX shell");
}
