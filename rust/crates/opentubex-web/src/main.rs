//! Web entry point: mounts the Leptos app. Built with Trunk for the
//! browser and for the Tauri shell's frontendDist.

#[cfg(target_arch = "wasm32")]
fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(opentubex_web::app::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}
