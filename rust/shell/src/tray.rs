//! System tray, tray preferences, power save blocker, and system
//! notifications for the desktop shell.
//!
//! Parity source: the Electron main process `src/main/tray.js`,
//! `src/main/powerSaveBlockerIpc.js`, and
//! `src/main/notifications.js` (system notifications with
//! title/body caps of 200/500 chars). Wired in `lib.rs`: the
//! notification plugin is registered, `setup` runs in the builder
//! setup hook, and finished downloads call `notify`.
//!
//! The context menu mirrors Electron's `defaultMenu()` for the
//! shell's single window (`main`): a submenu named after the
//! window title holding Show/Hide and Close, a separator, Show
//! All Windows / Hide All Windows, and Quit. Left click toggles
//! the window; the menu stays on right click. Show/Hide All act
//! on every shell window (tab hosts included), only on windows
//! that are not shown / are shown, like Electron.
//!
//! Preferences (`useTrayIcon`, `hideToTrayOnClose`,
//! `hideToTrayOnMinimize`, defaults true/false/false from
//! `src/settingsDefaults.js`) live here and are honored for
//! every shell window: `setup` attaches `main`, `lib.rs`
//! attaches tab-host windows it creates, reads the three
//! settings at startup, and calls `configure` on every settings
//! write (Electron's `tray.configure` + `updateEnabled` sites
//! in `src/main/index.js`). Closing hides instead of quitting
//! when chosen, minimizing hides when chosen, and disabling the
//! tray restores hidden windows before the icon goes away, like
//! Electron's `updateEnabled`. An explicit tray Close still
//! closes (`closingWindowIds` in Electron), and a window hidden
//! while maximized is maximized again when shown. The renderer
//! tray commands (`tray_state`, `tray_set_visible`,
//! `tray_toggle`) are registered in `lib.rs`;
//! `power_save_blocker_start` / `power_save_blocker_stop`,
//! `tray_set_background_refresh`, and `tray_cancel_closing`
//! below still need the same four `generate_handler!` lines
//! before a renderer can reach them (sync commands, so they
//! run on the main thread the Windows inhibitor needs).
//!
//! The power save blocker is one OS inhibitor held while at
//! least one window asks for it (Electron starts one
//! `prevent-display-sleep` blocker per window; the observable
//! effect is the same). Linux spawns `systemd-inhibit
//! --what=idle`, Windows calls `SetThreadExecutionState`,
//! macOS takes an IOKit display-sleep assertion. Other
//! platforms return an error instead of faking it. A window
//! that is destroyed releases its hold, like Electron's
//! `stopPowerSaveBlockerForWindow` on close.
//!
//! Not ported, because there is no media session yet and Linux
//! tray menus cannot be replaced once set: per-window submenus
//! beyond `main`, the media items, the new-window item (needs
//! lib.rs window creation), selectable/monochrome tray icons,
//! and translated labels (English until the shell reads the
//! locale setting). Quit exits immediately; Electron routes it
//! through the renderer's quit confirmation. Show/Hide All are
//! always present but enabled only when they would do
//! something; Electron adds them conditionally instead, which
//! would mean rebuilding the menu on every state change.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::collections::HashSet;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::Mutex;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewWindow, WindowEvent,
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
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const TRAY_ID: &str = "main-tray";

/// A partial tray preference update, Electron's `configure`
/// argument: `None` leaves that preference as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrayPreferences {
    pub use_tray_icon: Option<bool>,
    pub hide_to_tray_on_close: Option<bool>,
    pub hide_to_tray_on_minimize: Option<bool>,
}

/// The preferences in force. Defaults are Electron's
/// `settingsDefaults.js` values, which `tray.js` also starts
/// from before `configure` runs.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ResolvedPreferences {
    use_tray_icon: bool,
    hide_on_close: bool,
    hide_on_minimize: bool,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
impl Default for ResolvedPreferences {
    fn default() -> Self {
        Self {
            use_tray_icon: true,
            hide_on_close: false,
            hide_on_minimize: false,
        }
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
impl ResolvedPreferences {
    fn configure(&mut self, update: TrayPreferences) {
        if let Some(value) = update.use_tray_icon {
            self.use_tray_icon = value;
        }
        if let Some(value) = update.hide_to_tray_on_close {
            self.hide_on_close = value;
        }
        if let Some(value) = update.hide_to_tray_on_minimize {
            self.hide_on_minimize = value;
        }
    }

    /// Electron's `isEnabled`: the tray also stays while
    /// subscriptions refresh in the background, so the app can
    /// be reopened.
    fn tray_enabled(&self, refreshing_in_background: bool) -> bool {
        self.use_tray_icon || refreshing_in_background
    }

    /// Electron's `hideOnCloseIfEnabled`, minus the tab check
    /// the shell has no equivalent of: an explicit tray Close
    /// still closes.
    fn should_hide_on_close(
        &self,
        refreshing_in_background: bool,
        closing_from_tray: bool,
    ) -> bool {
        self.hide_on_close && self.tray_enabled(refreshing_in_background) && !closing_from_tray
    }

    /// Electron's `minimizeToTray` guard, minus the
    /// minimize-supported probe (KDE Wayland window state the
    /// shell does not have).
    fn should_hide_on_minimize(
        &self,
        refreshing_in_background: bool,
        already_hidden: bool,
    ) -> bool {
        self.hide_on_minimize && self.tray_enabled(refreshing_in_background) && !already_hidden
    }
}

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
/// Electron's `isShown`: visible, not minimized, and not hidden
/// to the tray.
fn is_shown(visible: bool, minimized: bool, hidden_to_tray: bool) -> bool {
    visible && !minimized && !hidden_to_tray
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Electron adds Show All only when some window is not shown and
/// Hide All only when some window is shown; here both items stay
/// present and their enabled state follows the same rule over
/// every window, not just `main`. States are
/// (visible, minimized, hidden_to_tray).
fn show_all_enabled(states: &[(bool, bool, bool)]) -> bool {
    states
        .iter()
        .any(|&(visible, minimized, hidden)| !is_shown(visible, minimized, hidden))
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn hide_all_enabled(states: &[(bool, bool, bool)]) -> bool {
    states
        .iter()
        .any(|&(visible, minimized, hidden)| is_shown(visible, minimized, hidden))
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Left click and the submenu item toggle like Electron's
/// `toggleWindow`: a shown window hides, anything else shows.
fn resolve_toggle(visible: bool, minimized: bool, hidden_to_tray: bool) -> TrayAction {
    if is_shown(visible, minimized, hidden_to_tray) {
        TrayAction::Hide
    } else {
        TrayAction::Show
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// The submenu toggle label, Electron's Show/Hide choice.
fn toggle_label(visible: bool, minimized: bool, hidden_to_tray: bool) -> &'static str {
    if is_shown(visible, minimized, hidden_to_tray) {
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

/// Which windows hold the power save blocker, by label.
/// Electron keys by window id; shell windows are labeled.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Default)]
struct PowerSaveHolders {
    labels: HashSet<String>,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
impl PowerSaveHolders {
    /// Whether this start must take the OS inhibitor: the first
    /// holder does, later holders and repeats do not.
    fn needs_inhibitor(&self, label: &str) -> bool {
        self.labels.is_empty() && !self.labels.contains(label)
    }

    fn hold(&mut self, label: &str) {
        self.labels.insert(label.to_string());
    }

    /// Releases one hold; true when that was the last holder and
    /// the OS inhibitor must go.
    fn release(&mut self, label: &str) -> bool {
        self.labels.remove(label) && self.labels.is_empty()
    }
}

/// Electron caps notification text before showing it
/// (`title.slice(0, 200)`, `body.slice(0, 500)` in
/// `notifications.js`); count chars, not bytes, so multibyte
/// titles are not cut mid-character.
fn cap_text(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Shell windows a renderer command may come from: `main` plus
/// `window-<n>` tab hosts, mirroring `valid_window_label` in
/// `lib.rs`. The isolated `po-token` window (and anything else)
/// must not drive the tray.
fn renderer_window(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("window-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Which window a tray toggle acts on, Electron's
/// `toggleWindow`: the main window, else the first tab host
/// (lowest `window-<n>`), never an isolated window such as
/// `po-token`. `None` when no shell window exists; Electron
/// creates one there, which needs `lib.rs` window creation.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn toggle_target<'a>(labels: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut first_host: Option<(u64, &str)> = None;
    for label in labels {
        if label == "main" {
            return Some(label);
        }
        if let Some(number) = label
            .strip_prefix("window-")
            .and_then(|n| n.parse::<u64>().ok())
        {
            if first_host.is_none_or(|(best, _)| number < best) {
                first_host = Some((number, label));
            }
        }
    }
    first_host.map(|(_, label)| label)
}

/// The tray state the renderer reads back: the preferences in
/// force plus whether the icon should be showing. `enabled`
/// can stay true with `useTrayIcon` false while subscriptions
/// refresh in the background, like Electron's `isEnabled`.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn tray_state_value(
    preferences: ResolvedPreferences,
    refreshing_in_background: bool,
    icon_present: bool,
) -> serde_json::Value {
    serde_json::json!({
        "supported": true,
        "useTrayIcon": preferences.use_tray_icon,
        "hideToTrayOnClose": preferences.hide_on_close,
        "hideToTrayOnMinimize": preferences.hide_on_minimize,
        "refreshingInBackground": refreshing_in_background,
        "enabled": preferences.tray_enabled(refreshing_in_background),
        "iconPresent": icon_present,
    })
}

/// What `tray_set_visible` / `tray_toggle` set `useTrayIcon`
/// to: the requested value, or the opposite of the current
/// preference when toggling.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn next_use_tray_icon(current: bool, requested: Option<bool>) -> bool {
    requested.unwrap_or(!current)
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

/// The OS inhibitor behind the power save blocker. Linux keeps
/// the `systemd-inhibit` child, macOS the IOKit assertion id,
/// Windows nothing (the execution state is the hold).
#[cfg(target_os = "linux")]
type Inhibitor = std::process::Child;
#[cfg(target_os = "macos")]
type Inhibitor = u32;
#[cfg(not(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
)))]
type Inhibitor = ();

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Default)]
struct TrayInner {
    preferences: ResolvedPreferences,
    refreshing_in_background: bool,
    /// Labels hidden to the tray (`hiddenWindows`).
    hidden: HashSet<String>,
    /// Labels that were maximized when hidden, to restore on
    /// show (`maximizedWindows`).
    maximized: HashSet<String>,
    /// Labels closing from the tray menu, which hide-on-close
    /// must not intercept (`closingWindowIds`).
    closing: HashSet<String>,
    power_holders: PowerSaveHolders,
    inhibitor: Option<Inhibitor>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Default)]
struct TrayState {
    inner: Mutex<TrayInner>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn ensure_state(app: &tauri::AppHandle) {
    if app.try_state::<TrayState>().is_none() {
        app.manage(TrayState::default());
    }
}

/// Runs `f` on the tray state, or returns `fallback` when the
/// state was never managed or its lock is poisoned. Tray work
/// must never take the app down with it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn with_inner<T>(app: &tauri::AppHandle, fallback: T, f: impl FnOnce(&mut TrayInner) -> T) -> T {
    let Some(state) = app.try_state::<TrayState>() else {
        return fallback;
    };
    let result = match state.inner.lock() {
        Ok(mut inner) => f(&mut inner),
        Err(_) => fallback,
    };
    result
}

/// Applies a preference update and the tray visibility that
/// follows from it, Electron's `configure` + `updateEnabled`.
/// `lib.rs` calls this with the startup settings and on every
/// settings write; a no-op on mobile, where there is no tray
/// (and no caller, hence the allow).
#[allow(dead_code)]
pub fn configure(app: &tauri::AppHandle, update: TrayPreferences) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        with_inner(app, (), |inner| inner.preferences.configure(update));
        update_enabled(app);
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = (app, update);
}

/// Keeps the tray while subscriptions refresh without windows,
/// Electron's `isRefreshingInBackground` half of `isEnabled`.
#[allow(dead_code)]
pub fn set_background_refresh(app: &tauri::AppHandle, refreshing: bool) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        with_inner(app, (), |inner| {
            inner.refreshing_in_background = refreshing;
        });
        update_enabled(app);
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = (app, refreshing);
}

/// Forgets a tray Close the renderer aborted, so the next close
/// is judged on the preferences again (Electron's
/// `cancelClosing`).
#[allow(dead_code)]
pub fn cancel_closing(app: &tauri::AppHandle, label: &str) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    with_inner(app, (), |inner| {
        inner.closing.remove(label);
    });
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = (app, label);
}

/// The current tray state for the renderer. Sync command, so
/// it runs on the main thread with the tray handles.
#[tauri::command]
pub fn tray_state(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(&app);
        let (preferences, refreshing) =
            with_inner(&app, (ResolvedPreferences::default(), false), |inner| {
                (inner.preferences, inner.refreshing_in_background)
            });
        Ok(tray_state_value(
            preferences,
            refreshing,
            app.tray_by_id(TRAY_ID).is_some(),
        ))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = &app;
        Ok(serde_json::json!({
            "supported": false,
            "useTrayIcon": false,
            "hideToTrayOnClose": false,
            "hideToTrayOnMinimize": false,
            "refreshingInBackground": false,
            "enabled": false,
            "iconPresent": false,
        }))
    }
}

/// Shows or hides the tray icon at the renderer's request and
/// returns the state in force. This is the same preference the
/// settings datastore persists as `useTrayIcon` (applied in
/// `lib.rs` on every write and read back at startup), so a
/// renderer that wants the choice to survive a restart writes
/// that setting too; the command alone only changes the live
/// tray. Hiding restores hidden windows first, through
/// `configure` / `update_enabled`, so no window is stranded.
#[tauri::command]
pub fn tray_set_visible(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    visible: bool,
) -> Result<serde_json::Value, String> {
    set_visible(&app, &window, Some(visible))
}

/// Flips the tray icon at the renderer's request; same
/// persistence note as `tray_set_visible`.
#[tauri::command]
pub fn tray_toggle(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    set_visible(&app, &window, None)
}

/// Starts holding the display awake for the calling window,
/// Electron's `start-power-save-blocker` IPC. The window label
/// is the holder key, so one window cannot release another's
/// hold, and repeats do nothing.
#[tauri::command]
pub fn power_save_blocker_start(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    power_save_start(&app, window.label())
}

/// Releases the calling window's power-save hold, Electron's
/// `stop-power-save-blocker` IPC; the OS inhibitor goes with
/// the last holder. A destroyed window releases its hold in
/// `attach_window` even if the renderer never sends this.
#[tauri::command]
pub fn power_save_blocker_stop(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    power_save_stop(&app, window.label())
}

/// Tells the tray subscriptions keep refreshing without
/// windows, so the icon stays as the way back in (Electron's
/// `keepRefreshingInBackground`, set by the renderer's
/// background-subscription configure). Returns the tray state
/// in force, like `tray_set_visible`.
#[tauri::command]
pub fn tray_set_background_refresh(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    refreshing: bool,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    set_background_refresh(&app, refreshing);
    tray_state(app, window)
}

/// Forgets a tray Close the calling window's renderer aborted,
/// so its next close is judged on the preferences again
/// (Electron's `cancelClosing`).
#[tauri::command]
pub fn tray_cancel_closing(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    cancel_closing(&app, window.label());
    Ok(())
}

fn set_visible(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
    requested: Option<bool>,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        let current = with_inner(app, true, |inner| inner.preferences.use_tray_icon);
        configure(
            app,
            TrayPreferences {
                use_tray_icon: Some(next_use_tray_icon(current, requested)),
                ..Default::default()
            },
        );
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = requested;
    tray_state(app.clone(), window.clone())
}

/// Electron's `updateEnabled`: show the tray when enabled;
/// otherwise restore every hidden window before removing its
/// way back into the app, then hide the icon. The icon itself
/// is built once in `setup` and only toggled visible, because
/// a Linux tray menu cannot be replaced once set.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn update_enabled(app: &tauri::AppHandle) {
    let enabled = with_inner(app, true, |inner| {
        inner
            .preferences
            .tray_enabled(inner.refreshing_in_background)
    });
    if !enabled {
        let hidden: Vec<String> = with_inner(app, Vec::new(), |inner| {
            inner.hidden.iter().cloned().collect()
        });
        for label in hidden {
            if let Some(window) = app.get_webview_window(&label) {
                show_window(app, &window);
            }
        }
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_visible(enabled);
    }
    refresh(app);
}

/// Builds the tray icon and context menu. Call from the builder
/// `setup` hook. A no-op on mobile, where there is no tray.
pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let handle = app.handle();
        ensure_state(handle);
        let (visible, minimized, hidden, title) = window_state(handle);
        let toggle = MenuItem::with_id(
            handle,
            TOGGLE_ID,
            toggle_label(visible, minimized, hidden),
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
        let mut builder = TrayIconBuilder::with_id(TRAY_ID)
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
        if let Some(window) = handle.get_webview_window("main") {
            attach_window(handle, &window);
        }
        // Preferences configured before setup still decide
        // whether the icon shows.
        update_enabled(handle);
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    Ok(())
}

/// Follows one window for hide-on-close and hide-on-minimize,
/// Electron's `attachWindow`. `setup` attaches `main`; `lib.rs`
/// attaches tab-host windows it creates later.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn attach_window(app: &tauri::AppHandle, window: &WebviewWindow) {
    ensure_state(app);
    let handle = app.clone();
    let label = window.label().to_string();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            let hide = with_inner(&handle, false, |inner| {
                inner.preferences.should_hide_on_close(
                    inner.refreshing_in_background,
                    inner.closing.contains(&label),
                )
            });
            if hide {
                api.prevent_close();
                if let Some(window) = handle.get_webview_window(&label) {
                    hide_window(&handle, &window);
                }
            }
        }
        // Tauri has no minimized event; a minimize surfaces as a
        // resize and a focus loss, so check the state on both.
        WindowEvent::Resized(_) | WindowEvent::Focused(false) => {
            let Some(window) = handle.get_webview_window(&label) else {
                return;
            };
            if !window.is_minimized().unwrap_or(false) {
                return;
            }
            let hide = with_inner(&handle, false, |inner| {
                inner.preferences.should_hide_on_minimize(
                    inner.refreshing_in_background,
                    inner.hidden.contains(&label),
                )
            });
            if hide {
                // Restore before hiding on Linux to avoid a stuck
                // minimized state, as Electron does (after a
                // delay there; Tauri has no timer to borrow).
                #[cfg(target_os = "linux")]
                let _ = window.unminimize();
                hide_window(&handle, &window);
            }
        }
        WindowEvent::Destroyed => {
            with_inner(&handle, (), |inner| {
                inner.hidden.remove(&label);
                inner.maximized.remove(&label);
                inner.closing.remove(&label);
            });
            let _ = power_save_stop(&handle, &label);
            refresh(&handle);
        }
        _ => {}
    });
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn window_state(app: &tauri::AppHandle) -> (bool, bool, bool, String) {
    match app.get_webview_window("main") {
        Some(window) => (
            window.is_visible().unwrap_or(false),
            window.is_minimized().unwrap_or(false),
            with_inner(app, false, |inner| inner.hidden.contains("main")),
            window.title().unwrap_or_default(),
        ),
        None => (false, false, false, String::new()),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn all_window_states(app: &tauri::AppHandle) -> Vec<(bool, bool, bool)> {
    let hidden: HashSet<String> = with_inner(app, HashSet::new(), |inner| inner.hidden.clone());
    app.webview_windows()
        .values()
        // Electron iterates TabManager windows only; the
        // isolated `po-token` window is not shown or hidden.
        .filter(|window| renderer_window(window.label()))
        .map(|window| {
            (
                window.is_visible().unwrap_or(false),
                window.is_minimized().unwrap_or(false),
                hidden.contains(window.label()),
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
    let (visible, minimized, hidden, title) = window_state(app);
    let states = all_window_states(app);
    let _ = menu.window_submenu.set_text(window_menu_label(&title));
    let _ = menu
        .toggle
        .set_text(toggle_label(visible, minimized, hidden));
    let _ = menu.show_all.set_enabled(show_all_enabled(&states));
    let _ = menu.hide_all.set_enabled(hide_all_enabled(&states));
}

/// Electron's `hideWindow`: only while the tray is enabled, so
/// a window is never hidden with no way back. The label is
/// marked before hiding, so the focus loss the hide causes is
/// not mistaken for a minimize.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn hide_window(app: &tauri::AppHandle, window: &WebviewWindow) {
    let label = window.label().to_string();
    let maximized = window.is_maximized().unwrap_or(false);
    let marked = with_inner(app, false, |inner| {
        if !inner
            .preferences
            .tray_enabled(inner.refreshing_in_background)
        {
            return false;
        }
        if maximized {
            inner.maximized.insert(label.clone());
        }
        inner.hidden.insert(label);
        true
    });
    if marked {
        let _ = window.hide();
        refresh(app);
    }
}

/// Electron's `showWindow`: restore minimized and maximized
/// state, show, and focus. (Electron also makes it the main
/// window; the shell has no such notion to update.)
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn show_window(app: &tauri::AppHandle, window: &WebviewWindow) {
    let label = window.label();
    let maximized = with_inner(app, false, |inner| {
        inner.hidden.remove(label);
        inner.maximized.remove(label)
    });
    let _ = window.unminimize();
    let _ = window.show();
    if maximized {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
    refresh(app);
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
        let hidden: HashSet<String> = with_inner(app, HashSet::new(), |inner| inner.hidden.clone());
        for window in app
            .webview_windows()
            .values()
            .filter(|window| renderer_window(window.label()))
        {
            let shown = is_shown(
                window.is_visible().unwrap_or(false),
                window.is_minimized().unwrap_or(false),
                hidden.contains(window.label()),
            );
            match action {
                TrayAction::ShowAll if !shown => show_window(app, window),
                TrayAction::HideAll if shown => hide_window(app, window),
                _ => {}
            }
        }
        refresh(app);
        return;
    }
    // Close acts on `main` (its submenu); Toggle falls back to
    // the first tab host when `main` is gone, like Electron.
    let labels: Vec<String> = app.webview_windows().keys().cloned().collect();
    let target = if action == TrayAction::Toggle {
        toggle_target(labels.iter().map(String::as_str))
    } else {
        Some("main")
    };
    let Some(window) = target.and_then(|label| app.get_webview_window(label)) else {
        return;
    };
    let action = if action == TrayAction::Toggle {
        let label = window.label().to_string();
        resolve_toggle(
            window.is_visible().unwrap_or(false),
            window.is_minimized().unwrap_or(false),
            with_inner(app, false, |inner| inner.hidden.contains(&label)),
        )
    } else {
        action
    };
    match action {
        TrayAction::Show => show_window(app, &window),
        TrayAction::Hide => hide_window(app, &window),
        // Electron shows the window first, then closes it so the
        // close confirmation can appear, and marks it closing so
        // hide-on-close does not intercept the explicit Close.
        TrayAction::CloseWindow => {
            with_inner(app, (), |inner| {
                inner.closing.insert("main".to_string());
            });
            show_window(app, &window);
            let _ = window.close();
        }
        TrayAction::Toggle | TrayAction::Quit | TrayAction::ShowAll | TrayAction::HideAll => {}
    }
    refresh(app);
}

/// Starts holding the display awake for one window, Electron's
/// `start-power-save-blocker`. Repeats from the same window do
/// nothing. The coordinator forwards the renderer request from
/// a sync command, so this runs on the main thread.
#[allow(dead_code)]
pub fn power_save_start(app: &tauri::AppHandle, label: &str) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        let needs = with_inner(app, false, |inner| {
            inner.power_holders.needs_inhibitor(label)
        });
        if needs {
            // Take the inhibitor before recording the hold, so a
            // failed start leaves no holder behind.
            #[allow(clippy::let_unit_value)]
            let inhibitor = start_inhibitor()?;
            with_inner(app, (), |inner| {
                inner.inhibitor = Some(inhibitor);
            });
        }
        with_inner(app, (), |inner| inner.power_holders.hold(label));
        Ok(())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, label);
        Err("power save blocker is desktop only".to_string())
    }
}

/// Releases one window's hold, Electron's
/// `stop-power-save-blocker`; the OS inhibitor goes with the
/// last holder.
#[allow(dead_code)]
pub fn power_save_stop(app: &tauri::AppHandle, label: &str) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let inhibitor = with_inner(app, None, |inner| {
            if inner.power_holders.release(label) {
                inner.inhibitor.take()
            } else {
                None
            }
        });
        if let Some(inhibitor) = inhibitor {
            stop_inhibitor(inhibitor);
        }
        Ok(())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, label);
        Err("power save blocker is desktop only".to_string())
    }
}

#[cfg(target_os = "linux")]
fn start_inhibitor() -> Result<Inhibitor, String> {
    use std::process::{Command, Stdio};
    let mut child = Command::new("systemd-inhibit")
        .args([
            "--what=idle",
            "--who=OpenTubeX",
            "--why=Playing video",
            "--mode=block",
            "sleep",
            "infinity",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("systemd-inhibit: {e}"))?;
    // No logind session means the inhibitor exits at once;
    // report that instead of holding nothing.
    match child.try_wait() {
        Ok(Some(status)) => Err(format!("systemd-inhibit exited with {status}")),
        _ => Ok(child),
    }
}

#[cfg(target_os = "linux")]
fn stop_inhibitor(mut child: Inhibitor) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(target_os = "windows")]
fn start_inhibitor() -> Result<Inhibitor, String> {
    // ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
    // Chromium's prevent-display-sleep. The state is per
    // thread, which is why the caller must be the main thread.
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    let previous = unsafe { SetThreadExecutionState(0x8000_0000 | 0x0000_0001 | 0x0000_0002) };
    if previous == 0 {
        Err("SetThreadExecutionState failed".to_string())
    } else {
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn stop_inhibitor(_inhibitor: Inhibitor) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    // ES_CONTINUOUS alone clears the display/system holds.
    unsafe { SetThreadExecutionState(0x8000_0000) };
}

#[cfg(target_os = "macos")]
fn start_inhibitor() -> Result<Inhibitor, String> {
    use std::ffi::{c_char, c_void};
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionCreateWithName(
            assertion_type: *const c_void,
            level: u32,
            name: *const c_void,
            assertion_id: *mut u32,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }
    // kCFStringEncodingUTF8, kIOPMAssertionLevelOn, and the
    // kIOPMAssertionTypePreventUserIdleDisplaySleep value.
    unsafe {
        let assertion_type = CFStringCreateWithCString(
            std::ptr::null(),
            c"PreventUserIdleDisplaySleep".as_ptr(),
            0x0800_0100,
        );
        let name = CFStringCreateWithCString(
            std::ptr::null(),
            c"OpenTubeX playing video".as_ptr(),
            0x0800_0100,
        );
        if assertion_type.is_null() || name.is_null() {
            if !assertion_type.is_null() {
                CFRelease(assertion_type);
            }
            if !name.is_null() {
                CFRelease(name);
            }
            return Err("CFStringCreateWithCString failed".to_string());
        }
        let mut assertion_id: u32 = 0;
        let result = IOPMAssertionCreateWithName(assertion_type, 255, name, &mut assertion_id);
        CFRelease(assertion_type);
        CFRelease(name);
        if result == 0 {
            Ok(assertion_id)
        } else {
            Err(format!("IOPMAssertionCreateWithName failed: {result}"))
        }
    }
}

#[cfg(target_os = "macos")]
fn stop_inhibitor(assertion_id: Inhibitor) {
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionRelease(assertion_id: u32) -> i32;
    }
    unsafe { IOPMAssertionRelease(assertion_id) };
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
)))]
fn start_inhibitor() -> Result<Inhibitor, String> {
    Err("no power save inhibitor on this platform".to_string())
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
)))]
fn stop_inhibitor(_inhibitor: Inhibitor) {}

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
        assert_eq!(resolve_toggle(true, false, false), TrayAction::Hide);
        assert_eq!(resolve_toggle(true, true, false), TrayAction::Show);
        assert_eq!(resolve_toggle(false, false, false), TrayAction::Show);
        assert_eq!(resolve_toggle(false, true, false), TrayAction::Show);
        // Hidden to the tray shows again even if a stale visible
        // flag says otherwise, like Electron's hiddenWindows.
        assert_eq!(resolve_toggle(true, false, true), TrayAction::Show);
        assert_eq!(toggle_label(true, false, false), "Hide");
        assert_eq!(toggle_label(true, true, false), "Show");
        assert_eq!(toggle_label(false, false, false), "Show");
        assert_eq!(toggle_label(true, false, true), "Show");
    }

    #[test]
    fn show_hide_all_enablement_covers_every_window() {
        // Main shown, a tab host hidden: both actions do something.
        let mixed = [(true, false, false), (false, false, false)];
        assert!(show_all_enabled(&mixed));
        assert!(hide_all_enabled(&mixed));
        assert!(!show_all_enabled(&[(true, false, false)]));
        assert!(!hide_all_enabled(&[
            (false, false, false),
            (true, true, false)
        ]));
        // A tray-hidden window counts as not shown.
        assert!(show_all_enabled(&[(true, false, true)]));
        assert!(!hide_all_enabled(&[(true, false, true)]));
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
    fn preferences_default_to_electron_and_merge_partially() {
        let mut preferences = ResolvedPreferences::default();
        assert!(preferences.use_tray_icon);
        assert!(!preferences.hide_on_close);
        assert!(!preferences.hide_on_minimize);
        // A partial update touches only the named preference,
        // like Electron's `configure`.
        preferences.configure(TrayPreferences {
            hide_to_tray_on_close: Some(true),
            ..Default::default()
        });
        assert!(preferences.use_tray_icon);
        assert!(preferences.hide_on_close);
        assert!(!preferences.hide_on_minimize);
        preferences.configure(TrayPreferences {
            use_tray_icon: Some(false),
            hide_to_tray_on_minimize: Some(true),
            ..Default::default()
        });
        assert!(!preferences.use_tray_icon);
        assert!(preferences.hide_on_close);
        assert!(preferences.hide_on_minimize);
    }

    #[test]
    fn hide_on_close_and_minimize_follow_preferences_and_tray_state() {
        let mut preferences = ResolvedPreferences::default();
        // Defaults: closing and minimizing behave normally.
        assert!(!preferences.should_hide_on_close(false, false));
        assert!(!preferences.should_hide_on_minimize(false, false));
        preferences.configure(TrayPreferences {
            hide_to_tray_on_close: Some(true),
            hide_to_tray_on_minimize: Some(true),
            ..Default::default()
        });
        assert!(preferences.should_hide_on_close(false, false));
        assert!(preferences.should_hide_on_minimize(false, false));
        // An explicit tray Close still closes, and an already
        // hidden window is not hidden again.
        assert!(!preferences.should_hide_on_close(false, true));
        assert!(!preferences.should_hide_on_minimize(false, true));
        // Tray off: nothing hides, there would be no way back.
        preferences.configure(TrayPreferences {
            use_tray_icon: Some(false),
            ..Default::default()
        });
        assert!(!preferences.should_hide_on_close(false, false));
        assert!(!preferences.should_hide_on_minimize(false, false));
        // Background refresh keeps the tray, and hiding, alive.
        assert!(preferences.should_hide_on_close(true, false));
        assert!(preferences.should_hide_on_minimize(true, false));
        assert!(preferences.tray_enabled(true));
        assert!(!preferences.tray_enabled(false));
    }

    #[test]
    fn power_save_inhibitor_follows_the_last_holder() {
        let mut holders = PowerSaveHolders::default();
        assert!(holders.needs_inhibitor("main"));
        holders.hold("main");
        // A repeat and a second window take no new inhibitor.
        assert!(!holders.needs_inhibitor("main"));
        assert!(!holders.needs_inhibitor("window-1"));
        holders.hold("window-1");
        // Releasing one of two keeps the inhibitor; releasing a
        // window that holds nothing changes nothing.
        assert!(!holders.release("main"));
        assert!(!holders.release("main"));
        assert!(holders.release("window-1"));
        // The next holder starts a fresh inhibitor.
        assert!(holders.needs_inhibitor("main"));
    }

    #[test]
    fn renderer_commands_only_come_from_shell_windows() {
        assert!(renderer_window("main"));
        assert!(renderer_window("window-1"));
        assert!(renderer_window("window-12"));
        // The isolated PO-token window must not drive the tray.
        assert!(!renderer_window("po-token"));
        assert!(!renderer_window("window-"));
        assert!(!renderer_window("window-x"));
        assert!(!renderer_window(""));
    }

    #[test]
    fn toggle_targets_main_then_first_tab_host_never_isolated() {
        assert_eq!(
            toggle_target(["window-2", "main"].into_iter()),
            Some("main")
        );
        // Main closed: the lowest tab host toggles, like
        // Electron's first TabManager window.
        assert_eq!(
            toggle_target(["window-10", "po-token", "window-2"].into_iter()),
            Some("window-2")
        );
        assert_eq!(toggle_target(["po-token"].into_iter()), None);
        assert_eq!(toggle_target([].into_iter()), None);
    }

    #[test]
    fn tray_state_reports_preferences_and_effective_visibility() {
        let mut preferences = ResolvedPreferences::default();
        let state = tray_state_value(preferences, false, true);
        assert_eq!(state["supported"], true);
        assert_eq!(state["useTrayIcon"], true);
        assert_eq!(state["enabled"], true);
        assert_eq!(state["iconPresent"], true);
        // Tray preference off but background refresh keeps the
        // icon enabled; the renderer sees both facts.
        preferences.configure(TrayPreferences {
            use_tray_icon: Some(false),
            hide_to_tray_on_close: Some(true),
            ..Default::default()
        });
        let state = tray_state_value(preferences, true, true);
        assert_eq!(state["useTrayIcon"], false);
        assert_eq!(state["hideToTrayOnClose"], true);
        assert_eq!(state["refreshingInBackground"], true);
        assert_eq!(state["enabled"], true);
        assert_eq!(
            tray_state_value(preferences, false, false)["enabled"],
            false
        );
        // Set is explicit, toggle flips.
        assert!(next_use_tray_icon(false, Some(true)));
        assert!(!next_use_tray_icon(true, Some(false)));
        assert!(!next_use_tray_icon(true, None));
        assert!(next_use_tray_icon(false, None));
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
