//! Web entry point: mounts the Leptos app. Built with Trunk for the
//! browser and for the Tauri shell's frontendDist.

#[cfg(target_arch = "wasm32")]
fn main() {
    console_error_panic_hook::set_once();
    // Drop the static boot placeholder from index.html; the app
    // renders its own loading states from here on.
    if let Some(placeholder) = leptos::web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(".boot-loading").ok().flatten())
    {
        placeholder.remove();
    }
    opentubex_web::controller::install();
    leptos::mount::mount_to_body(opentubex_web::app::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}
