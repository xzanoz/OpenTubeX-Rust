//! Leptos/WASM renderer, phase 6 of the Rust migration.
//!
//! Screen by screen replacement of the Vue renderer
//! (`src/renderer/views/`, `src/renderer/components/`). Data comes
//! through plain model types so screens stay testable on the host;
//! the shell (Tauri or web) supplies storage/networking. The player
//! stays in the thin JS bridge (phase 7).

pub mod app;
pub mod components;
pub mod controller;
pub mod data;
pub mod device_files;
pub mod i18n;
pub mod model;
pub mod persist;
pub mod player;
pub mod refresh_errors;
pub mod screens;
pub mod seek_history_store;
