//! System tray and system notifications for the desktop shell.
//!
//! Parity source: the Electron main process `src/main/tray.js`
//! (tray icon, tooltip `OpenTubeX`, left click toggles the main
//! window, menu with show/hide/quit) and `src/main/notifications.js`
//! (system notifications with title/body caps of 200/500 chars).
//! The shell has one window (`main`), so the Electron per-window
//! submenus, media items, new-window item, selectable tray icons,
//! and hide-on-close/minimize preferences are not ported here;
//! closing the window still quits, matching the Electron default
//! `hideToTrayOnClose = false`.
//!
//! Coordinator wiring in `lib.rs` (this module is not wired yet):
//!
//! ```ignore
//! mod tray;
//! tauri::Builder::default()
//!     .plugin(tauri_plugin_notification::init())
//!     .setup(|app| {
//!         tray::setup(app)?;
//!         Ok(())
//!     })
//! ```
//!
//! `notify` then sends a system notification from Rust, e.g. for a
//! finished download. The JS guest bindings additionally need a
//! `notification:default` capability entry; the Rust path does not.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};
use tauri_plugin_notification::{NotificationExt, PermissionState};

/// Menu item ids, also the pure-logic keys below.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SHOW_ID: &str = "tray-show";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const HIDE_ID: &str = "tray-hide";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const QUIT_ID: &str = "tray-quit";

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// What a tray interaction asks for. Kept pure so the mapping is
/// testable without a running tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrayAction {
    Show,
    Hide,
    Toggle,
    Quit,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Menu id to action; foreign ids (other menus) do nothing.
fn action_for_menu_id(id: &str) -> Option<TrayAction> {
    match id {
        "tray-show" => Some(TrayAction::Show),
        "tray-hide" => Some(TrayAction::Hide),
        "tray-quit" => Some(TrayAction::Quit),
        _ => None,
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Left click toggles like Electron's `toggleWindow`: a visible,
/// non-minimized window hides, anything else shows. The click
/// itself is `Toggle`; this resolves it against window state.
fn resolve_toggle(visible: bool, minimized: bool) -> TrayAction {
    if visible && !minimized {
        TrayAction::Hide
    } else {
        TrayAction::Show
    }
}

/// Electron caps notification text before showing it
/// (`title.slice(0, 200)`, `body.slice(0, 500)` in
/// `notifications.js`); count chars, not bytes, so multibyte
/// titles are not cut mid-character.
fn cap_text(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Builds the tray icon and menu. Call from the builder `setup`
/// hook. A no-op on mobile, where there is no tray.
pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let handle = app.handle();
        let show = MenuItem::with_id(handle, SHOW_ID, "Show", true, None::<&str>)?;
        let hide = MenuItem::with_id(handle, HIDE_ID, "Hide", true, None::<&str>)?;
        let quit = MenuItem::with_id(handle, QUIT_ID, "Quit", true, None::<&str>)?;
        let menu = Menu::with_items(handle, &[&show, &hide, &quit])?;

        // Linux may not show the icon at all without a menu, so
        // the menu above is load-bearing there, not decoration.
        let mut builder = TrayIconBuilder::with_id("main-tray")
            .tooltip("OpenTubeX")
            .menu(&menu)
            // Left click toggles the window (Electron behavior);
            // the menu stays on right click.
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| {
                if let Some(action) = action_for_menu_id(event.id().as_ref()) {
                    apply(app, action);
                }
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    apply(tray.app_handle(), TrayAction::Toggle);
                }
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        // The app owns the tray for its lifetime once built.
        let _tray = builder.build(app)?;
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply(app: &tauri::AppHandle, action: TrayAction) {
    if action == TrayAction::Quit {
        app.exit(0);
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let action = if action == TrayAction::Toggle {
        resolve_toggle(
            window.is_visible().unwrap_or(false),
            window.is_minimized().unwrap_or(false),
        )
    } else {
        action
    };
    match action {
        TrayAction::Show => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        TrayAction::Hide => {
            let _ = window.hide();
        }
        TrayAction::Toggle | TrayAction::Quit => {}
    }
}

/// Sends a system notification through the official plugin.
/// Requires the coordinator to register
/// `tauri_plugin_notification::init()` on the builder first.
/// Desktop permission is always granted; mobile prompts once.
pub fn notify(app: &tauri::AppHandle, title: &str, body: &str) -> Result<(), String> {
    let notification = app.notification();
    if notification.permission_state().map_err(|e| e.to_string())? != PermissionState::Granted
        && notification
            .request_permission()
            .map_err(|e| e.to_string())?
            != PermissionState::Granted
    {
        return Err("notification permission not granted".to_string());
    }
    notification
        .builder()
        .title(cap_text(title, 200))
        .body(cap_text(body, 500))
        .show()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_actions_and_foreign_ids_do_nothing() {
        assert_eq!(action_for_menu_id("tray-show"), Some(TrayAction::Show));
        assert_eq!(action_for_menu_id("tray-hide"), Some(TrayAction::Hide));
        assert_eq!(action_for_menu_id("tray-quit"), Some(TrayAction::Quit));
        assert_eq!(action_for_menu_id("window-1"), None);
        assert_eq!(action_for_menu_id(""), None);
    }

    #[test]
    fn toggle_hides_only_a_visible_unminimized_window() {
        assert_eq!(resolve_toggle(true, false), TrayAction::Hide);
        assert_eq!(resolve_toggle(true, true), TrayAction::Show);
        assert_eq!(resolve_toggle(false, false), TrayAction::Show);
        assert_eq!(resolve_toggle(false, true), TrayAction::Show);
    }

    #[test]
    fn notification_text_is_capped_by_chars_not_bytes() {
        assert_eq!(cap_text("hello", 200), "hello");
        assert_eq!(cap_text(&"a".repeat(250), 200).chars().count(), 200);
        // Multibyte chars survive whole at the cap boundary.
        let capped = cap_text(&"é".repeat(600), 500);
        assert_eq!(capped.chars().count(), 500);
        assert_eq!(capped.len(), 1000);
        assert_eq!(cap_text("", 200), "");
    }
}
