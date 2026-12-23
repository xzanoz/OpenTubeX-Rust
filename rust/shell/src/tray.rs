//! System tray and system notifications for the desktop shell.
//!
//! Parity source: the Electron main process `src/main/tray.js`
//! and `src/main/notifications.js` (system notifications with
//! title/body caps of 200/500 chars). Wired in `lib.rs`: the
//! notification plugin is registered, `setup` runs in the builder
//! setup hook, and finished downloads call `notify`.
//!
//! The context menu mirrors Electron's `defaultMenu()` for the
//! shell's single window (`main`): a submenu named after the
//! window title holding Show/Hide and Close, a separator, Show
//! All Windows / Hide All Windows, and Quit. Left click toggles
//! the window; the menu stays on right click.
//!
//! Show/Hide All act on every shell window (tab hosts included),
//! only on windows that are not shown / are shown, like Electron.
//! Not ported, because there is no media session yet and Linux
//! tray menus cannot be replaced once set: per-window submenus
//! beyond `main`, the media items, the new-window item (needs
//! lib.rs window creation), selectable/monochrome tray icons,
//! and the hide-on-close/minimize preferences. Closing the window
//! still quits, matching the Electron default
//! `hideToTrayOnClose = false`. Show/Hide All are always present
//! but enabled only when they would do something; Electron adds
//! them conditionally instead, which would mean rebuilding the
//! menu on every state change (Linux tray menus cannot be
//! replaced once set). Labels are English until the shell reads
//! the locale setting; Electron translates them.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};
use tauri_plugin_notification::{NotificationExt, PermissionState};

/// Menu item ids, also the pure-logic keys below.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const TOGGLE_ID: &str = "tray-toggle";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const CLOSE_ID: &str = "tray-close";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SHOW_ALL_ID: &str = "tray-show-all";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const HIDE_ALL_ID: &str = "tray-hide-all";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const QUIT_ID: &str = "tray-quit";

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// What a tray interaction asks for. Kept pure so the mapping is
/// testable without a running tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrayAction {
    Show,
    Hide,
    ShowAll,
    HideAll,
    Toggle,
    CloseWindow,
    Quit,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Menu id to action; foreign ids (other menus) do nothing.
fn action_for_menu_id(id: &str) -> Option<TrayAction> {
    match id {
        "tray-toggle" => Some(TrayAction::Toggle),
        "tray-close" => Some(TrayAction::CloseWindow),
        "tray-show-all" => Some(TrayAction::ShowAll),
        "tray-hide-all" => Some(TrayAction::HideAll),
        "tray-quit" => Some(TrayAction::Quit),
        _ => None,
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Electron's `isShown`: visible and not minimized. (Electron
/// also excludes windows it hid to the tray; here hiding is just
/// invisibility, so the same check covers it.)
fn is_shown(visible: bool, minimized: bool) -> bool {
    visible && !minimized
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Electron adds Show All only when some window is not shown and
/// Hide All only when some window is shown; here both items stay
/// present and their enabled state follows the same rule over
/// every window, not just `main`.
fn show_all_enabled(states: &[(bool, bool)]) -> bool {
    states
        .iter()
        .any(|&(visible, minimized)| !is_shown(visible, minimized))
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn hide_all_enabled(states: &[(bool, bool)]) -> bool {
    states
        .iter()
        .any(|&(visible, minimized)| is_shown(visible, minimized))
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Left click and the submenu item toggle like Electron's
/// `toggleWindow`: a shown window hides, anything else shows.
fn resolve_toggle(visible: bool, minimized: bool) -> TrayAction {
    if is_shown(visible, minimized) {
        TrayAction::Hide
    } else {
        TrayAction::Show
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// The submenu toggle label, Electron's Show/Hide choice.
fn toggle_label(visible: bool, minimized: bool) -> &'static str {
    if is_shown(visible, minimized) {
        "Hide"
    } else {
        "Show"
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// The window submenu label: Electron strips the invisible
/// tab-sync suffix (`\u{2063}` plus zero-width chars) and the
/// trailing ` - OpenTubeX` from the window title.
fn window_menu_label(title: &str) -> &str {
    let title = title.strip_suffix(" - OpenTubeX").unwrap_or(title);
    let title = match title.rfind('\u{2063}') {
        Some(index)
            if title[index + '\u{2063}'.len_utf8()..]
                .chars()
                .all(|c| matches!(c, '\u{200b}' | '\u{200c}')) =>
        {
            &title[..index]
        }
        _ => title,
    };
    if title.is_empty() {
        "OpenTubeX"
    } else {
        title
    }
}

/// Electron caps notification text before showing it
/// (`title.slice(0, 200)`, `body.slice(0, 500)` in
/// `notifications.js`); count chars, not bytes, so multibyte
/// titles are not cut mid-character.
fn cap_text(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Menu handles kept so labels and enabled state can follow the
/// window without rebuilding the menu.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct TrayMenu {
    window_submenu: Submenu<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    show_all: MenuItem<tauri::Wry>,
    hide_all: MenuItem<tauri::Wry>,
}

/// Builds the tray icon and context menu. Call from the builder
/// `setup` hook. A no-op on mobile, where there is no tray.
pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let handle = app.handle();
        let (visible, minimized, title) = window_state(handle);
        let toggle = MenuItem::with_id(
            handle,
            TOGGLE_ID,
            toggle_label(visible, minimized),
            true,
            None::<&str>,
        )?;
        let close = MenuItem::with_id(handle, CLOSE_ID, "Close", true, None::<&str>)?;
        let window_submenu = Submenu::with_id_and_items(
            handle,
            "tray-window-main",
            window_menu_label(&title),
            true,
            &[&toggle, &close],
        )?;
        let separator = PredefinedMenuItem::separator(handle)?;
        let states = all_window_states(handle);
        let show_all = MenuItem::with_id(
            handle,
            SHOW_ALL_ID,
            "Show All Windows",
            show_all_enabled(&states),
            None::<&str>,
        )?;
        let hide_all = MenuItem::with_id(
            handle,
            HIDE_ALL_ID,
            "Hide All Windows",
            hide_all_enabled(&states),
            None::<&str>,
        )?;
        let quit = MenuItem::with_id(handle, QUIT_ID, "Quit", true, None::<&str>)?;
        let menu = Menu::with_items(
            handle,
            &[&window_submenu, &separator, &show_all, &hide_all, &quit],
        )?;
        app.manage(TrayMenu {
            window_submenu,
            toggle,
            show_all,
            hide_all,
        });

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
                    button,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    match button {
                        MouseButton::Left => apply(tray.app_handle(), TrayAction::Toggle),
                        // Refresh before the context menu is read;
                        // state may have changed outside the tray.
                        MouseButton::Right => refresh(tray.app_handle()),
                        _ => {}
                    }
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
fn window_state(app: &tauri::AppHandle) -> (bool, bool, String) {
    match app.get_webview_window("main") {
        Some(window) => (
            window.is_visible().unwrap_or(false),
            window.is_minimized().unwrap_or(false),
            window.title().unwrap_or_default(),
        ),
        None => (false, false, String::new()),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn all_window_states(app: &tauri::AppHandle) -> Vec<(bool, bool)> {
    app.webview_windows()
        .values()
        .map(|window| {
            (
                window.is_visible().unwrap_or(false),
                window.is_minimized().unwrap_or(false),
            )
        })
        .collect()
}

/// Syncs the submenu title, toggle label, and Show/Hide All
/// enabled state with the window, like Electron's `refreshMenu`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn refresh(app: &tauri::AppHandle) {
    let Some(menu) = app.try_state::<TrayMenu>() else {
        return;
    };
    let (visible, minimized, title) = window_state(app);
    let states = all_window_states(app);
    let _ = menu.window_submenu.set_text(window_menu_label(&title));
    let _ = menu.toggle.set_text(toggle_label(visible, minimized));
    let _ = menu.show_all.set_enabled(show_all_enabled(&states));
    let _ = menu.hide_all.set_enabled(hide_all_enabled(&states));
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply(app: &tauri::AppHandle, action: TrayAction) {
    if action == TrayAction::Quit {
        app.exit(0);
        return;
    }
    // Electron's Show/Hide All iterate every window and skip the
    // ones already in the target state.
    if matches!(action, TrayAction::ShowAll | TrayAction::HideAll) {
        for window in app.webview_windows().values() {
            let shown = is_shown(
                window.is_visible().unwrap_or(false),
                window.is_minimized().unwrap_or(false),
            );
            match action {
                TrayAction::ShowAll if !shown => {
                    let _ = window.unminimize();
                    let _ = window.show();
                }
                TrayAction::HideAll if shown => {
                    let _ = window.hide();
                }
                _ => {}
            }
        }
        refresh(app);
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
        // Electron shows the window first, then closes it so the
        // close confirmation can appear; with one window the
        // close quits the app.
        TrayAction::CloseWindow => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.close();
        }
        TrayAction::Toggle | TrayAction::Quit | TrayAction::ShowAll | TrayAction::HideAll => {}
    }
    refresh(app);
}

/// Sends a system notification through the official plugin.
/// Requires the coordinator to register
/// `tauri_plugin_notification::init()` on the builder first
/// (`lib.rs` does). Desktop permission is always granted;
/// mobile prompts once.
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
        assert_eq!(action_for_menu_id("tray-toggle"), Some(TrayAction::Toggle));
        assert_eq!(
            action_for_menu_id("tray-close"),
            Some(TrayAction::CloseWindow)
        );
        assert_eq!(
            action_for_menu_id("tray-show-all"),
            Some(TrayAction::ShowAll)
        );
        assert_eq!(
            action_for_menu_id("tray-hide-all"),
            Some(TrayAction::HideAll)
        );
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
        assert_eq!(toggle_label(true, false), "Hide");
        assert_eq!(toggle_label(true, true), "Show");
        assert_eq!(toggle_label(false, false), "Show");
    }

    #[test]
    fn show_hide_all_enablement_covers_every_window() {
        // Main shown, a tab host hidden: both actions do something.
        let mixed = [(true, false), (false, false)];
        assert!(show_all_enabled(&mixed));
        assert!(hide_all_enabled(&mixed));
        assert!(!show_all_enabled(&[(true, false)]));
        assert!(!hide_all_enabled(&[(false, false), (true, true)]));
        assert!(!show_all_enabled(&[]));
        assert!(!hide_all_enabled(&[]));
    }

    #[test]
    fn window_label_strips_electron_suffixes() {
        assert_eq!(window_menu_label("Some Video - OpenTubeX"), "Some Video");
        assert_eq!(
            window_menu_label("Some Video\u{2063}\u{200b}\u{200c}"),
            "Some Video"
        );
        assert_eq!(window_menu_label("OpenTubeX"), "OpenTubeX");
        assert_eq!(window_menu_label(""), "OpenTubeX");
        // A separator inside the real title is not a suffix.
        assert_eq!(window_menu_label("A\u{2063}B - OpenTubeX"), "A\u{2063}B");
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
