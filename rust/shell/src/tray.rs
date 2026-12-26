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
//! The context menu mirrors Electron's `defaultMenu()`: one
//! submenu per shell window (`main` first, then tab hosts),
//! named after the window title and holding Show/Hide and
//! Close, a separator, Show All Windows / Hide All Windows
//! when they would do something, and Quit. Left click toggles
//! the main window (else the first tab host); the menu stays
//! on right click. The menu is rebuilt when its signature
//! changes (window set, titles, shown state), like Electron's
//! `refreshMenu`: Tauri's `TrayIcon::set_menu` replaces the
//! menu on every platform, Linux included (only removing it
//! with `None` is unsupported there), and the signature check
//! keeps an unchanged menu from interrupting an open
//! StatusNotifier menu on Plasma, Electron's reason for the
//! same check. Tauri has no title-changed window event, so a
//! title reaches the menu at the next refresh (right click,
//! focus, hide/show, window open/close) instead of at once.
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
//! closes (`closingWindowIds` in Electron); when the renderer
//! aborts that close, `tray_cancel_closing` forgets the mark
//! idempotently (Electron's `cancelClosing` on a declined
//! confirmation), so the next close is judged on the
//! preferences again. A window hidden
//! while maximized is maximized again when shown. The renderer
//! tray commands (`tray_state`, `tray_set_visible`,
//! `tray_toggle`, `power_save_blocker_start` /
//! `power_save_blocker_stop`, `tray_set_background_refresh`,
//! `tray_cancel_closing`) are registered in `lib.rs` (sync
//! commands, so they run on the main thread the Windows
//! inhibitor needs). The typed forms behind them are
//! `tray_presentation` and `power_save_acquire` /
//! `power_save_release` / `power_save_status` (idempotent
//! acquire and release, status returned by both); the
//! `power_save_blocker_state` command still needs its
//! `generate_handler!` line in `lib.rs`. Tray preferences persist through the
//! settings datastore in `lib.rs`: startup reads
//! `useTrayIcon` / `hideToTrayOnClose` /
//! `hideToTrayOnMinimize` into `configure`, and every settings
//! write or removal applies at once, so the live tray and the
//! stored preference cannot drift apart.
//!
//! Session proxy and permissions live here too, as far as
//! `tray.rs` can take them. `ProxySettings` mirrors the
//! Electron settings (`useProxy`, `proxyProtocol`,
//! `proxyHostname`, `proxyPort`, `proxyUsername`,
//! `proxyPassword`, defaults in `settingsDefaults.js` /
//! `DEFAULT_PROXY_SETTINGS`) and builds the one proxy URL the
//! shell applies, Electron's `buildProxyUrl` plus its
//! `enable-proxy` / `disable-proxy` IPC (`proxy_enable` /
//! `proxy_disable` / `proxy_state` below, which still need
//! their `generate_handler!` lines in `lib.rs`).
//! `configure_proxy` stores the startup settings and
//! `session_proxy_url` hands the URL back for window
//! creation. That hand-off is the honest limit: Tauri takes
//! `proxy_url` only on `WebviewWindowBuilder`, so a proxy
//! change applies to windows created after it, never to the
//! already-open `main` window from `tauri.conf.json`, where
//! Electron's `session.setProxy` + `closeAllConnections`
//! retargets every live request at once. Applying it at
//! startup therefore needs `lib.rs` to build `main` itself
//! (or accept new-windows-only), and macOS additionally
//! needs Tauri's `macos-proxy` feature (enabled by default)
//! on macOS 14+, gated at runtime by
//! `po_token::proxy_url_supported`. Tauri also accepts only
//! `http://` and `socks5://` proxy URLs, so Electron's
//! `https` and `socks4` protocols are refused with an error
//! instead of being silently dropped, and credentials ride
//! in the URL userinfo because Tauri has no equivalent of
//! Electron's `login` auth-challenge handler; whether each
//! platform webview honors userinfo is unverified.
//! `permission_handler` is the Electron permission allowlist
//! (`setPermissionCheckHandler` /
//! `setPermissionRequestHandler` in `src/main/index.js`)
//! mapped onto Tauri's `PermissionKind`, ready for
//! `Builder::on_permission_request` in `lib.rs`: camera (the
//! video-only `media` Electron allows, for QR scanning) and
//! file-system access are allowed for shell windows only,
//! everything else is denied, including microphone,
//! clipboard read (Electron allows sanitized write only),
//! and web notifications (the native plugin above is the
//! notification path). Two mappings are lossy and noted at
//! `permission_response`: Tauri gives no origin and no
//! directory flag, and autoplay stays platform-default
//! because Electron never gates it and denying it could
//! break playback. The rest of the Electron session
//! (fixed user agent, CONSENT/SOCS cookies, webRequest
//! header/CORS hooks, spellchecker switch, potoken
//! partition) has no `tray.rs` surface and stays unported.
//!
//! The power save blocker is one OS inhibitor held while at
//! least one holder asks for it (Electron starts one
//! `prevent-display-sleep` blocker per window; the observable
//! effect is the same). Linux spawns `systemd-inhibit
//! --what=idle`, Windows calls `SetThreadExecutionState`,
//! macOS takes an IOKit display-sleep assertion. Other
//! platforms return an error instead of faking it. A window
//! that is destroyed releases its hold, like Electron's
//! `stopPowerSaveBlockerForWindow` on close. Casting holds
//! it too, under its own holder labels
//! (`REMOTE_CAST_POWER_SAVE_HOLDER` from `cast_discovery.rs`
//! while a Google Cast/FCast session plays or buffers, and
//! `DLNA_CAST_POWER_SAVE_HOLDER` for the DLNA slot in
//! `lib.rs`), where Electron holds a separate
//! `prevent-app-suspension` blocker per cast; the shared
//! inhibitor also keeps the display awake, which is stronger
//! than Electron's cast hold, never weaker. Releasing one
//! holder never drops the inhibitor while another remains.
//!
//! Not ported: the media items (no media session reaches the
//! shell yet), the new-window item (window creation is
//! `lib.rs`'s private `open_app_window`; the renderer ignores
//! an emitted `new-window` app-menu id, so the item would be
//! dead), selectable/monochrome tray icons (`SET_TRAY_ICON`
//! needs a registered command plus the icon cache), and
//! translated labels (English until the shell reads the
//! locale setting). Quit stops the power-save inhibitor,
//! then exits; Electron routes it through the renderer's
//! quit confirmation.

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
use std::collections::HashSet;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::Mutex;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewWindow, WindowEvent,
};
use tauri_plugin_notification::{NotificationExt, PermissionState};

/// Menu item ids, also the pure-logic keys below. Per-window
/// items carry the window label: `tray-toggle:<label>` and
/// `tray-close:<label>`, Electron's `window-<id>` submenu ids.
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

/// Windows closing from the tray menu, Electron's
/// `closingWindowIds`: hide-on-close must not intercept them.
/// Kept pure so the mark/cancel cycle is testable without a
/// running tray.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Default)]
struct ClosingWindows {
    labels: HashSet<String>,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
impl ClosingWindows {
    /// Marks a window closing from the tray, idempotently:
    /// marking twice is one mark. True when newly marked.
    fn mark(&mut self, label: &str) -> bool {
        self.labels.insert(label.to_string())
    }

    fn is_closing(&self, label: &str) -> bool {
        self.labels.contains(label)
    }

    /// Forgets the mark, Electron's `cancelClosing`, when the
    /// renderer aborts the close (its confirmation was
    /// declined) or the window is destroyed. Idempotent:
    /// cancelling a window that is not closing, or cancelling
    /// twice, changes nothing. True when a mark was removed,
    /// so the caller can tell a real cancellation from a
    /// repeat. Other windows keep their marks.
    fn cancel(&mut self, label: &str) -> bool {
        self.labels.remove(label)
    }
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// What a tray interaction asks for. Kept pure so the mapping is
/// testable without a running tray.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TrayAction {
    ShowAll,
    HideAll,
    /// Left click: toggle `main`, else the first tab host.
    Toggle,
    /// One window submenu's Show/Hide item.
    ToggleWindow(String),
    /// One window submenu's Close item.
    CloseWindow(String),
    Quit,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Menu id to action; foreign ids (other menus) and per-window
/// ids naming a non-shell window do nothing.
fn action_for_menu_id(id: &str) -> Option<TrayAction> {
    if let Some(label) = id.strip_prefix("tray-toggle:") {
        return renderer_window(label).then(|| TrayAction::ToggleWindow(label.to_string()));
    }
    if let Some(label) = id.strip_prefix("tray-close:") {
        return renderer_window(label).then(|| TrayAction::CloseWindow(label.to_string()));
    }
    match id {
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
/// Electron adds Show All only when some window is not shown
/// and Hide All only when some window is shown.
fn show_all_present(entries: &[TrayWindowEntry]) -> bool {
    entries.iter().any(|entry| !entry.shown)
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn hide_all_present(entries: &[TrayWindowEntry]) -> bool {
    entries.iter().any(|entry| entry.shown)
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
/// Left click and the submenu item toggle like Electron's
/// `toggleWindow`: a shown window hides, anything else shows.
fn toggle_hides(visible: bool, minimized: bool, hidden_to_tray: bool) -> bool {
    is_shown(visible, minimized, hidden_to_tray)
}

/// One window's tray submenu, as data: the shell window label,
/// the menu title (Electron's stripped window title), and
/// whether it is shown, which picks the Show/Hide label.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrayWindowEntry {
    label: String,
    title: String,
    shown: bool,
}

/// The tray menu's window entries from raw window state
/// (label, title, visible, minimized, hidden_to_tray):
/// shell windows only (the isolated `po-token` window never
/// appears), `main` first, then tab hosts by number, like
/// Electron's TabManager window order.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn tray_window_entries(
    windows: impl IntoIterator<Item = (String, String, bool, bool, bool)>,
) -> Vec<TrayWindowEntry> {
    let mut entries: Vec<TrayWindowEntry> = windows
        .into_iter()
        .filter(|(label, ..)| renderer_window(label))
        .map(
            |(label, title, visible, minimized, hidden)| TrayWindowEntry {
                title: window_menu_label(&title).to_string(),
                shown: is_shown(visible, minimized, hidden),
                label,
            },
        )
        .collect();
    entries.sort_by_key(|entry| {
        if entry.label == "main" {
            (0, 0)
        } else {
            (
                1,
                entry
                    .label
                    .strip_prefix("window-")
                    .and_then(|n| n.parse::<u64>().ok())
                    .unwrap_or(u64::MAX),
            )
        }
    });
    entries
}

/// What the built menu shows, for Electron's signature check:
/// replacing an identical menu interrupts the open
/// StatusNotifier menu on Plasma, so `refresh` rebuilds only
/// when this changes. Show/Hide All presence follows from the
/// entries, so it needs no separate term.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn tray_menu_signature(entries: &[TrayWindowEntry]) -> String {
    format!("{entries:?}")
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

/// The power save blocker as `lib.rs` and the renderer read
/// it. `active` is the OS inhibitor itself, not just a holder
/// asking: the two can differ for a moment when the inhibitor
/// died (a Linux `systemd-inhibit` child that exited) and the
/// next acquire has not retaken it yet. `holders` is sorted so
/// reports and tests are deterministic. The wire form is
/// `to_value`; a command cannot return this struct directly
/// because the shell has no `serde` derive dependency, and
/// Tauri only sends `Serialize` returns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerSaveStatus {
    pub supported: bool,
    pub active: bool,
    pub held_by_caller: bool,
    pub holders: Vec<String>,
}

impl PowerSaveStatus {
    pub fn holder_count(&self) -> usize {
        self.holders.len()
    }

    /// The renderer wire form, camelCase like the tray state.
    #[allow(clippy::wrong_self_convention)]
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::json!({
            "supported": self.supported,
            "active": self.active,
            "heldByCaller": self.held_by_caller,
            "holderCount": self.holder_count(),
            "holders": self.holders,
        })
    }

    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    fn unsupported() -> Self {
        Self::default()
    }
}

/// A holder label must name something; any non-empty label is
/// a holder key, not just a window (`lib.rs` may hold for a
/// cast session). Renderer commands additionally restrict to
/// shell windows through `renderer_window`.
fn power_save_label(label: &str) -> Result<&str, String> {
    if label.trim().is_empty() {
        Err("power save holder label must not be empty".to_string())
    } else {
        Ok(label)
    }
}

/// Which windows hold the power save blocker, by label.
/// Electron keys by window id; shell windows are labeled.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Default)]
struct PowerSaveHolders {
    labels: HashSet<String>,
}

/// What one acquire changed, so the caller can take the OS
/// inhibitor exactly when needed and roll the hold back if
/// taking it fails.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AcquireOutcome {
    newly_held: bool,
    needs_inhibitor: bool,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
impl PowerSaveHolders {
    /// Records a hold, idempotently: a repeat from the same
    /// holder changes nothing. The inhibitor is needed
    /// whenever none is active, including a repeat acquire
    /// after the previous inhibitor died under its holders.
    fn acquire(&mut self, label: &str, inhibitor_active: bool) -> AcquireOutcome {
        AcquireOutcome {
            newly_held: self.labels.insert(label.to_string()),
            needs_inhibitor: !inhibitor_active,
        }
    }

    /// Undoes a hold recorded by `acquire` whose inhibitor
    /// could not be taken, so a failed start leaves no holder
    /// behind. Only a newly recorded hold is undone; a repeat
    /// acquire that fails to retake keeps its existing hold.
    fn rollback(&mut self, label: &str, outcome: AcquireOutcome) {
        if outcome.newly_held {
            self.labels.remove(label);
        }
    }

    /// Releases one hold, idempotently: releasing a label that
    /// holds nothing changes nothing. True when no holders
    /// remain and the OS inhibitor, if one is somehow still
    /// present, must go.
    fn release(&mut self, label: &str) -> bool {
        self.labels.remove(label);
        self.labels.is_empty()
    }

    fn status(&self, inhibitor_active: bool, caller: Option<&str>) -> PowerSaveStatus {
        let mut holders: Vec<String> = self.labels.iter().cloned().collect();
        holders.sort();
        PowerSaveStatus {
            supported: true,
            active: inhibitor_active,
            held_by_caller: caller.is_some_and(|label| self.labels.contains(label)),
            holders,
        }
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

/// Holder key for one renderer power-save request. Local
/// playback holds under the window label; the watch page's
/// cast hold asks for `cast` and gets its own key under the
/// same window, so a cast stop cannot drop playback's hold
/// and a playback pause cannot drop the cast's (the DLNA
/// session has no shell-side holder yet, so the renderer's
/// is the only one it has). Any other holder name is
/// refused: a renderer must not name another window or a
/// shell cast holder (`cast:remote` / `cast:dlna`).
fn renderer_power_save_holder(window_label: &str, holder: Option<&str>) -> Result<String, String> {
    if !renderer_window(window_label) {
        return Err(format!("unknown window label {window_label:?}"));
    }
    match holder {
        None => Ok(window_label.to_owned()),
        Some("cast") => Ok(format!("{window_label}:cast")),
        Some(other) => Err(format!("unknown power save holder {other:?}")),
    }
}

/// The proxy settings in force, Electron's `useProxy` /
/// `proxyProtocol` / `proxyHostname` / `proxyPort` /
/// `proxyUsername` / `proxyPassword`. Missing or empty fields
/// mean the Electron default is still in use (settings are
/// only stored once changed), exactly like `buildProxyUrl`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxySettings {
    pub use_proxy: bool,
    pub protocol: Option<String>,
    pub hostname: Option<String>,
    pub port: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl ProxySettings {
    /// Protocol, hostname, and port with Electron's defaults
    /// (`socks5`, `127.0.0.1`, `9050`) filled in. Credentials
    /// are never part of this, so it is safe to report.
    fn resolved(&self) -> (String, String, String) {
        let pick = |value: &Option<String>, default: &str| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(default)
                .to_string()
        };
        (
            pick(&self.protocol, "socks5").to_ascii_lowercase(),
            pick(&self.hostname, "127.0.0.1"),
            pick(&self.port, "9050"),
        )
    }

    /// The one proxy URL the shell applies, or `None` when the
    /// proxy is off (Electron's `disable-proxy` system mode).
    /// Tauri's `proxy_url` accepts only `http://` and
    /// `socks5://`, so Electron's `https` / `socks4` settings
    /// are an error here, not a silent no-proxy. Credentials
    /// ride in the userinfo (percent-encoded like
    /// `buildProxyUrl`) because Tauri has no `login`
    /// auth-challenge handler to answer with them later.
    #[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
    pub fn proxy_url(&self) -> Result<Option<tauri::Url>, String> {
        if !self.use_proxy {
            return Ok(None);
        }
        let (protocol, hostname, port) = self.resolved();
        if protocol != "http" && protocol != "socks5" {
            return Err(format!(
                "proxy protocol {protocol:?} is not supported by the shell webview \
                 (only http and socks5); the proxy was not applied"
            ));
        }
        if hostname
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '@' | '?' | '#' | '\\'))
        {
            return Err(format!("invalid proxy hostname {hostname:?}"));
        }
        let port: u16 = port
            .parse()
            .ok()
            .filter(|port| *port > 0)
            .ok_or_else(|| format!("invalid proxy port {port:?}"))?;
        let credentials = match self.username.as_deref().filter(|name| !name.is_empty()) {
            Some(username) => format!(
                "{}:{}@",
                percent_encode(username),
                percent_encode(self.password.as_deref().unwrap_or_default())
            ),
            None => String::new(),
        };
        // IPv6 addresses need brackets to separate them from
        // the port, as in `buildProxyUrl`.
        let host = if hostname.contains(':') && !hostname.starts_with('[') {
            format!("[{hostname}]")
        } else {
            hostname
        };
        let url = tauri::Url::parse(&format!("{protocol}://{credentials}{host}:{port}"))
            .map_err(|_| "invalid proxy settings".to_string())?;
        if url.host_str().is_none() || url.port_or_known_default() != Some(port) {
            return Err("invalid proxy settings".to_string());
        }
        Ok(Some(url))
    }

    /// Parses the URL Electron's `enable-proxy` IPC receives
    /// (`protocol://hostname:port`, built by the settings
    /// page) back into settings, so the renderer path and the
    /// startup-settings path store the same shape.
    #[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
    fn from_url(url: &str) -> Result<Self, String> {
        let parsed =
            tauri::Url::parse(url.trim()).map_err(|_| format!("invalid proxy URL {url:?}"))?;
        let settings = Self {
            use_proxy: true,
            protocol: Some(parsed.scheme().to_string()),
            hostname: parsed.host_str().map(str::to_string),
            port: parsed.port_or_known_default().map(|port| port.to_string()),
            username: (!parsed.username().is_empty()).then(|| percent_decode(parsed.username())),
            password: parsed.password().map(percent_decode),
        };
        if settings.hostname.is_none() || settings.port.is_none() {
            return Err(format!("proxy URL needs a host and port: {url:?}"));
        }
        // Reuse the one validation path; an https/socks4 URL
        // from the renderer is refused the same way.
        settings.proxy_url()?;
        Ok(settings)
    }
}

/// `encodeURIComponent` for proxy credentials: everything but
/// the unreserved set is percent-encoded.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Inverse of `percent_encode` for URL userinfo; a malformed
/// `%` stays literal instead of failing the whole URL.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = (bytes[index] == b'%' && index + 2 < bytes.len())
            .then(|| std::str::from_utf8(&bytes[index + 1..index + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Carries stored proxy credentials into a renderer-sent
/// proxy URL that carries none, but only for the same
/// endpoint they were stored for: a URL naming another host,
/// port, or protocol must not receive them, or the renderer
/// could aim the stored password at a proxy it chose.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn carry_proxy_credentials(settings: &mut ProxySettings, stored: Option<ProxySettings>) {
    if settings.username.is_some() {
        return;
    }
    let Some(stored) = stored else {
        return;
    };
    let (protocol, hostname, port) = settings.resolved();
    let (stored_protocol, stored_hostname, stored_port) = stored.resolved();
    if protocol == stored_protocol
        && hostname.eq_ignore_ascii_case(&stored_hostname)
        && port == stored_port
    {
        settings.username = stored.username;
        settings.password = stored.password;
    }
}

/// The proxy state the renderer reads back. Never carries the
/// username or password, only whether credentials are set.
fn proxy_state_value(settings: Option<&ProxySettings>) -> serde_json::Value {
    let (protocol, hostname, port) = settings
        .map(|settings| settings.resolved())
        .unwrap_or_else(|| ProxySettings::default().resolved());
    serde_json::json!({
        "supported": true,
        "useProxy": settings.is_some_and(|settings| settings.use_proxy),
        "protocol": protocol,
        "hostname": hostname,
        "port": port,
        "hasCredentials": settings.is_some_and(|settings| {
            settings.username.as_deref().is_some_and(|name| !name.is_empty())
        }),
        // Tauri takes the proxy only at window creation, so a
        // change reaches new windows, not the open ones.
        "appliesToNewWindowsOnly": true,
    })
}

/// Electron's permission allowlist mapped onto Tauri's
/// `PermissionKind`. Shell windows only (Electron also checks
/// the requesting origin is an OpenTubeX URL; Tauri's handler
/// receives no origin, so the window label is the closest
/// check and an isolated window such as `po-token` gets
/// nothing). Camera is Electron's video-only `media` (QR
/// scanning); microphone stays denied. File-system access is
/// allowed without Electron's non-directory restriction,
/// which Tauri cannot express. Clipboard read is denied
/// (Electron allows sanitized write only, which needs no
/// request), as are geolocation, notifications, and the
/// rest. Autoplay is the one deliberate divergence:
/// Electron never gates it, and a deny could break playback
/// on Windows, so it stays platform-default.
fn permission_response(
    label: &str,
    kind: tauri::webview::PermissionKind,
) -> tauri::webview::PermissionResponse {
    use tauri::webview::{PermissionKind, PermissionResponse};
    if !renderer_window(label) {
        return PermissionResponse::Deny;
    }
    match kind {
        PermissionKind::Camera | PermissionKind::FileSystemAccess => PermissionResponse::Allow,
        PermissionKind::Autoplay => PermissionResponse::Default,
        _ => PermissionResponse::Deny,
    }
}

/// Ready for `Builder::on_permission_request` in `lib.rs`;
/// the signature is Tauri's handler shape.
pub fn permission_handler(
    webview: tauri::Webview,
    kind: tauri::webview::PermissionKind,
) -> tauri::webview::PermissionResponse {
    permission_response(webview.label(), kind)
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

/// How the tray presents itself, for `lib.rs` and the
/// renderer: the preferences in force plus whether the icon
/// should be showing. `enabled` can stay true with
/// `use_tray_icon` false while subscriptions refresh in the
/// background, like Electron's `isEnabled`; `icon_present` is
/// whether the built icon exists at all, which differs from
/// `enabled` before `setup` runs or after a failed build.
/// The wire form is `to_value` (see `PowerSaveStatus` for why
/// commands return that instead of this struct).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrayPresentation {
    pub supported: bool,
    pub use_tray_icon: bool,
    pub hide_to_tray_on_close: bool,
    pub hide_to_tray_on_minimize: bool,
    pub refreshing_in_background: bool,
    pub enabled: bool,
    pub icon_present: bool,
}

impl TrayPresentation {
    #[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
    fn resolve(
        preferences: ResolvedPreferences,
        refreshing_in_background: bool,
        icon_present: bool,
    ) -> Self {
        Self {
            supported: true,
            use_tray_icon: preferences.use_tray_icon,
            hide_to_tray_on_close: preferences.hide_on_close,
            hide_to_tray_on_minimize: preferences.hide_on_minimize,
            refreshing_in_background,
            enabled: preferences.tray_enabled(refreshing_in_background),
            icon_present,
        }
    }

    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    fn unsupported() -> Self {
        Self::default()
    }

    /// The renderer wire form, unchanged from the JSON the
    /// tray commands have always returned.
    #[allow(clippy::wrong_self_convention)]
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::json!({
            "supported": self.supported,
            "useTrayIcon": self.use_tray_icon,
            "hideToTrayOnClose": self.hide_to_tray_on_close,
            "hideToTrayOnMinimize": self.hide_to_tray_on_minimize,
            "refreshingInBackground": self.refreshing_in_background,
            "enabled": self.enabled,
            "iconPresent": self.icon_present,
        })
    }
}

/// What `tray_set_visible` / `tray_toggle` set `useTrayIcon`
/// to: the requested value, or the opposite of the current
/// preference when toggling.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn next_use_tray_icon(current: bool, requested: Option<bool>) -> bool {
    requested.unwrap_or(!current)
}

/// Signature of the menu currently on the tray, so `refresh`
/// rebuilds only when what it shows changed.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Default)]
struct TrayMenuState {
    signature: Mutex<Option<String>>,
}

/// Locks the menu signature, recovering a poisoned lock like
/// `lock_inner` below: the value is a plain `Option<String>`
/// a panic can only leave stale, never invalid, and honoring
/// the poison would make `refresh` rebuild the menu on every
/// call (interrupting an open menu, the thing the signature
/// exists to prevent) and never store the new signature.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn lock_signature(state: &TrayMenuState) -> std::sync::MutexGuard<'_, Option<String>> {
    state
        .signature
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
    closing: ClosingWindows,
    power_holders: PowerSaveHolders,
    inhibitor: Option<Inhibitor>,
    /// Tray Quit has run its cleanup: a power-save acquire
    /// queued behind it must not retake the inhibitor the
    /// cleanup just stopped.
    quitting: bool,
    /// The session proxy in force, Electron's `proxyUrl`
    /// variable: set at startup from the settings and by the
    /// renderer's enable/disable, read when a window is
    /// created. `None` is system/no proxy.
    proxy: Option<ProxySettings>,
    /// Why the last configured proxy could not be
    /// applied, when the settings asked for one. The
    /// windows keep the previous proxy (or none), but a
    /// caller that must not go direct around a
    /// configured proxy (pairing) reads this through
    /// `session_proxy` and refuses instead.
    proxy_error: Option<String>,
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

/// Locks the tray state, recovering a poisoned lock like the
/// cast locks in `cast_discovery.rs` and `lib.rs` and
/// `cleanup_on_exit` below: honoring the poison would
/// silently drop every later preference update and
/// hide-on-close for the app's lifetime, and the fields the
/// `with_inner` callers touch are plain data a panic can
/// only leave partially updated, never invalid. Recovery
/// does not clear the poison, so `try_with_inner` below
/// still refuses the power save blocker, whose
/// holder/inhibitor pair a panic mid-transition could
/// leave mismatched; and no `with_inner` caller touches the
/// inhibitor, its holders, or `quitting`, so recovering
/// here can neither drop a hold still needed nor keep one
/// already released.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn lock_inner(state: &TrayState) -> std::sync::MutexGuard<'_, TrayInner> {
    state
        .inner
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs `f` on the tray state, or returns `fallback` when the
/// state was never managed. A poisoned lock is recovered by
/// `lock_inner` instead of silently falling back. Tray work
/// must never take the app down with it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn with_inner<T>(app: &tauri::AppHandle, fallback: T, f: impl FnOnce(&mut TrayInner) -> T) -> T {
    let Some(state) = app.try_state::<TrayState>() else {
        return fallback;
    };
    let mut inner = lock_inner(&state);
    f(&mut inner)
}

/// `with_inner` for callers that must not silently do nothing:
/// the power save blocker reports a missing or poisoned state
/// as an error instead of claiming a hold it never recorded.
/// `lock_inner` recovery does not clear the poison, so this
/// still refuses after a panic until the app restarts;
/// `cleanup_on_exit` is what releases an inhibitor such a
/// panic left held.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn try_with_inner<T>(
    app: &tauri::AppHandle,
    f: impl FnOnce(&mut TrayInner) -> T,
) -> Result<T, String> {
    let state = app
        .try_state::<TrayState>()
        .ok_or_else(|| "tray state is not managed".to_string())?;
    let mut inner = state
        .inner
        .lock()
        .map_err(|_| "tray state lock is poisoned".to_string())?;
    Ok(f(&mut inner))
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

/// The tray preferences in force, for a coordinator that
/// persists them back to the settings datastore after a
/// renderer-driven change.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(dead_code)]
pub fn preferences(app: &tauri::AppHandle) -> TrayPreferences {
    ensure_state(app);
    with_inner(app, TrayPreferences::default(), |inner| TrayPreferences {
        use_tray_icon: Some(inner.preferences.use_tray_icon),
        hide_to_tray_on_close: Some(inner.preferences.hide_on_close),
        hide_to_tray_on_minimize: Some(inner.preferences.hide_on_minimize),
    })
}

/// Stores the session proxy from the stored settings,
/// Electron's startup `session.setProxy` read. Returns the
/// URL to hand to `WebviewWindowBuilder::proxy_url` for
/// windows created from now on (`None` when the proxy is
/// off); already-open windows keep the proxy they were built
/// with, which Tauri cannot retarget. An unsupported or
/// invalid setting is an error and leaves the previous proxy
/// in force, never a silent direct connection.
#[allow(dead_code)]
pub fn configure_proxy(
    app: &tauri::AppHandle,
    settings: ProxySettings,
) -> Result<Option<tauri::Url>, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        match settings.proxy_url() {
            Ok(url) => {
                with_inner(app, (), |inner| {
                    inner.proxy = settings.use_proxy.then_some(settings);
                    inner.proxy_error = None;
                });
                Ok(url)
            }
            Err(error) => {
                // Remember the refusal: the previous proxy
                // stays in force for windows, but
                // `session_proxy` must not report "no
                // proxy" for a setting that asked for one.
                with_inner(app, (), |inner| {
                    inner.proxy_error = Some(error.clone());
                });
                Err(error)
            }
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, settings);
        Err("session proxy is desktop only in the shell".to_string())
    }
}

/// The session proxy URL for a window about to be created, or
/// `None` for system/no proxy. `lib.rs` passes this to
/// `WebviewWindowBuilder::proxy_url` (and needs the
/// `macos-proxy` feature for it to take effect on macOS).
#[allow(dead_code)]
pub fn session_proxy_url(app: &tauri::AppHandle) -> Option<tauri::Url> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        with_inner(app, None, |inner| {
            inner
                .proxy
                .as_ref()
                .and_then(|settings| settings.proxy_url().ok().flatten())
        })
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        None
    }
}

/// The session proxy for a shell network hop that must
/// not bypass a configured proxy (pairing): `Ok(None)`
/// only when the proxy is off, `Ok(Some(url))` when one
/// is in force, and `Err` when the stored setting asked
/// for a proxy that cannot be applied (or the tray state
/// is unreadable), so the caller refuses instead of
/// connecting direct around it. Unlike
/// `session_proxy_url`, which windows use and which
/// falls back to no proxy, this never reports a
/// configured-but-unusable proxy as "off". Mobile has
/// no session proxy in the shell, so pairing there runs
/// direct as the windows do.
pub fn session_proxy(app: &tauri::AppHandle) -> Result<Option<String>, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        with_inner(
            app,
            Err("session proxy state is unavailable".to_string()),
            |inner| {
                if let Some(error) = &inner.proxy_error {
                    return Err(error.clone());
                }
                match &inner.proxy {
                    None => Ok(None),
                    Some(settings) => settings
                        .proxy_url()
                        .map(|url| url.map(|url| url.to_string())),
                }
            },
        )
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        Ok(None)
    }
}

/// Forgets a tray Close the renderer aborted, so the next close
/// is judged on the preferences again (Electron's
/// `cancelClosing`, called there when the close confirmation
/// is declined). Idempotent: cancelling a window that is not
/// closing, or cancelling twice, changes nothing and returns
/// false; true means a mark was removed. No tray state yet
/// also means nothing was marked, so that is false too, not
/// an error. A no-op returning false on mobile.
#[allow(dead_code)]
pub fn cancel_closing(app: &tauri::AppHandle, label: &str) -> bool {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        with_inner(app, false, |inner| inner.closing.cancel(label))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, label);
        false
    }
}

/// The tray presentation in force, for `lib.rs` callers that
/// want the typed form instead of the renderer JSON.
#[allow(dead_code)]
pub fn tray_presentation(app: &tauri::AppHandle) -> TrayPresentation {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        let (preferences, refreshing) =
            with_inner(app, (ResolvedPreferences::default(), false), |inner| {
                (inner.preferences, inner.refreshing_in_background)
            });
        TrayPresentation::resolve(preferences, refreshing, app.tray_by_id(TRAY_ID).is_some())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        TrayPresentation::unsupported()
    }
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
    Ok(tray_presentation(&app).to_value())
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
/// Electron's `start-power-save-blocker` IPC. The holder key
/// is the window label, or its `:cast` sibling when the
/// renderer passes `holder: "cast"` (see
/// `renderer_power_save_holder`), so one window cannot
/// release another's hold and playback and cast holds in
/// one window cannot release each other's. Repeats do
/// nothing. Returns the status in force; a renderer that
/// ignores it sees the old behavior.
#[tauri::command]
pub fn power_save_blocker_start(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    holder: Option<String>,
) -> Result<serde_json::Value, String> {
    let holder = renderer_power_save_holder(window.label(), holder.as_deref())?;
    Ok(power_save_acquire(&app, &holder)?.to_value())
}

/// Releases the calling window's power-save hold (the cast
/// sibling with `holder: "cast"`), Electron's
/// `stop-power-save-blocker` IPC; the OS inhibitor goes with
/// the last holder. Releasing a hold that was never taken is
/// a no-op. A destroyed window releases both of its holds
/// in `attach_window` even if the renderer never sends this.
#[tauri::command]
pub fn power_save_blocker_stop(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    holder: Option<String>,
) -> Result<serde_json::Value, String> {
    let holder = renderer_power_save_holder(window.label(), holder.as_deref())?;
    Ok(power_save_release(&app, &holder)?.to_value())
}

/// The power save status for the calling window, without
/// changing any hold. Needs its `generate_handler!` line in
/// `lib.rs`, like the other tray commands.
#[tauri::command]
pub fn power_save_blocker_state(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    Ok(power_save_status(&app, Some(window.label()))?.to_value())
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
/// (Electron's `cancelClosing`). The calling window is the
/// only one it can cancel, so one window cannot clear
/// another's mark. Idempotent: repeats and cancels with no
/// tray Close in flight return false and change nothing;
/// true means a mark was removed. A renderer that ignores
/// the return sees the old behavior.
#[tauri::command]
pub fn tray_cancel_closing(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<bool, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    Ok(cancel_closing(&app, window.label()))
}

/// The session proxy state for the renderer, credentials
/// redacted. Needs its `generate_handler!` line in `lib.rs`,
/// like the other tray commands.
#[tauri::command]
pub fn proxy_state(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(&app);
        Ok(with_inner(&app, proxy_state_value(None), |inner| {
            proxy_state_value(inner.proxy.as_ref())
        }))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = &app;
        let mut state = proxy_state_value(None);
        state["supported"] = serde_json::json!(false);
        Ok(state)
    }
}

/// Electron's `enable-proxy` IPC: the settings page sends
/// `protocol://hostname:port` on every proxy edit while the
/// proxy is on. Stored settings keep their credentials when
/// the URL carries none for the same endpoint, because
/// Electron answers the auth challenge from the datastore
/// separately; here they have
/// to ride in the stored settings to reach new windows.
/// Applies to windows created after the call only; open
/// windows keep their build-time proxy. Returns the state in
/// force. Needs its `generate_handler!` line in `lib.rs`.
#[tauri::command]
pub fn proxy_enable(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    url: String,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let mut settings = ProxySettings::from_url(&url)?;
        ensure_state(&app);
        let stored = with_inner(&app, None, |inner| inner.proxy.clone());
        carry_proxy_credentials(&mut settings, stored);
        configure_proxy(&app, settings)?;
        proxy_state(app, window)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, url);
        Err("session proxy is desktop only in the shell".to_string())
    }
}

/// Electron's `disable-proxy` IPC: back to the system proxy
/// for windows created after the call. Returns the state in
/// force. Needs its `generate_handler!` line in `lib.rs`.
#[tauri::command]
pub fn proxy_disable(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        configure_proxy(&app, ProxySettings::default())?;
        proxy_state(app, window)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = &app;
        Err("session proxy is desktop only in the shell".to_string())
    }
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
/// is built once in `setup` and only toggled visible; the
/// menu on it is replaced by `refresh` when its signature
/// changes.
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
        // No error channel here, but a silent failure would
        // leave the icon opposite the preference (windows
        // hidden to a tray that never showed); leave a trace.
        if let Err(error) = tray.set_visible(enabled) {
            eprintln!("OpenTubeX: tray set_visible({enabled}) failed: {error}");
        }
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
        app.manage(TrayMenuState::default());
        let entries = window_entries(handle);
        let menu = build_tray_menu(handle, &entries)?;
        if let Some(state) = handle.try_state::<TrayMenuState>() {
            *lock_signature(&state) = Some(tray_menu_signature(&entries));
        }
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
                    inner.closing.is_closing(&label),
                )
            });
            if hide {
                api.prevent_close();
                if let Some(window) = handle.get_webview_window(&label) {
                    hide_window(&handle, &window);
                }
            }
        }
        // No title-changed event in Tauri; focus is where a
        // changed title or shown state reaches the menu before
        // the next right click.
        WindowEvent::Focused(true) => refresh(&handle),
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
                inner.closing.cancel(&label);
            });
            let _ = power_save_release(&handle, &label);
            // The window's cast hold goes with it too; the
            // renderer may never get to send its release.
            let _ = power_save_release(&handle, &format!("{label}:cast"));
            refresh(&handle);
        }
        _ => {}
    });
    // A window lib.rs just created joins the menu at once,
    // like Electron's attachWindow + refreshMenu.
    refresh(app);
}

/// Every shell window's tray entry, from live window state.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn window_entries(app: &tauri::AppHandle) -> Vec<TrayWindowEntry> {
    let hidden: HashSet<String> = with_inner(app, HashSet::new(), |inner| inner.hidden.clone());
    tray_window_entries(app.webview_windows().values().map(|window| {
        (
            window.label().to_string(),
            window.title().unwrap_or_default(),
            window.is_visible().unwrap_or(false),
            window.is_minimized().unwrap_or(false),
            hidden.contains(window.label()),
        )
    }))
}

/// Electron's `defaultMenu()` minus the media and new-window
/// items (see the module docs): a submenu per window, a
/// separator, Show/Hide All when they would do something,
/// and Quit.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_tray_menu(
    app: &tauri::AppHandle,
    entries: &[TrayWindowEntry],
) -> tauri::Result<Menu<tauri::Wry>> {
    let mut items: Vec<Box<dyn IsMenuItem<tauri::Wry>>> = Vec::new();
    for entry in entries {
        let toggle = MenuItem::with_id(
            app,
            format!("tray-toggle:{}", entry.label),
            if entry.shown { "Hide" } else { "Show" },
            true,
            None::<&str>,
        )?;
        let close = MenuItem::with_id(
            app,
            format!("tray-close:{}", entry.label),
            "Close",
            true,
            None::<&str>,
        )?;
        items.push(Box::new(Submenu::with_id_and_items(
            app,
            format!("tray-window-{}", entry.label),
            &entry.title,
            true,
            &[&toggle, &close],
        )?));
    }
    if !entries.is_empty() {
        items.push(Box::new(PredefinedMenuItem::separator(app)?));
    }
    if show_all_present(entries) {
        items.push(Box::new(MenuItem::with_id(
            app,
            SHOW_ALL_ID,
            "Show All Windows",
            true,
            None::<&str>,
        )?));
    }
    if hide_all_present(entries) {
        items.push(Box::new(MenuItem::with_id(
            app,
            HIDE_ALL_ID,
            "Hide All Windows",
            true,
            None::<&str>,
        )?));
    }
    items.push(Box::new(MenuItem::with_id(
        app,
        QUIT_ID,
        "Quit",
        true,
        None::<&str>,
    )?));
    let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = items.iter().map(|item| item.as_ref()).collect();
    Menu::with_items(app, &refs)
}

/// Syncs the tray menu with the windows, Electron's
/// `refreshMenu`: rebuild and replace only when the signature
/// changed, so an open menu is not interrupted by a no-op
/// refresh. `set_menu` replaces on Linux too; only removing
/// the menu (`None`) is unsupported there, and this never
/// removes it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn refresh(app: &tauri::AppHandle) {
    let (Some(tray), Some(state)) = (app.tray_by_id(TRAY_ID), app.try_state::<TrayMenuState>())
    else {
        return;
    };
    let entries = window_entries(app);
    let signature = tray_menu_signature(&entries);
    // The lock is not held across `set_menu`, which blocks on
    // the main thread; a racing refresh just rebuilds again.
    let unchanged = lock_signature(&state).as_deref() == Some(signature.as_str());
    if unchanged {
        return;
    }
    if let Ok(menu) = build_tray_menu(app, &entries) {
        if tray.set_menu(Some(menu)).is_ok() {
            *lock_signature(&state) = Some(signature);
        }
    }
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
        inner.hidden.insert(label.clone());
        true
    });
    if marked {
        if window.hide().is_err() {
            // The window is still on screen; a stale hidden
            // mark would make the menu offer Show for it and
            // Hide All skip it.
            with_inner(app, (), |inner| {
                inner.hidden.remove(&label);
            });
        }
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
    if window.show().is_err() {
        // Still hidden: restore the marks cleared above, or
        // the menu calls it shown and the maximized state
        // the hide recorded is lost.
        with_inner(app, (), |inner| {
            inner.hidden.insert(label.to_string());
            if maximized {
                inner.maximized.insert(label.to_string());
            }
        });
        refresh(app);
        return;
    }
    if maximized {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
    refresh(app);
}

/// Releases the power-save inhibitor on the way out. Tray
/// Quit calls this before `app.exit(0)`, and `lib.rs` calls
/// it on `RunEvent::Exit`, so every other exit path (last
/// window closed, OS quit, programmatic exit) releases it
/// too: the Linux `systemd-inhibit` child (and its `sleep
/// infinity`) would otherwise outlive the app and hold the
/// idle inhibitor for good. Holders go with it, and
/// `quitting` keeps a queued acquire from retaking it during
/// shutdown. Idempotent: a second call finds nothing held.
/// A poisoned tray lock is recovered rather than honored,
/// since honoring it here would leak the inhibitor. The
/// Windows inhibitor is per-thread execution state, so this
/// must run on the main thread, as both callers do. A no-op
/// on mobile, where there is no inhibitor.
pub fn cleanup_on_exit(app: &tauri::AppHandle) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let inhibitor = app.try_state::<TrayState>().and_then(|state| {
            let mut inner = state
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.quitting = true;
            inner.power_holders.labels.clear();
            inner.inhibitor.take()
        });
        if let Some(inhibitor) = inhibitor {
            stop_inhibitor(inhibitor);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply(app: &tauri::AppHandle, action: TrayAction) {
    match action {
        TrayAction::Quit => {
            cleanup_on_exit(app);
            app.exit(0)
        }
        // Electron's Show/Hide All iterate every window and
        // skip the ones already in the target state.
        TrayAction::ShowAll | TrayAction::HideAll => {
            let hidden: HashSet<String> =
                with_inner(app, HashSet::new(), |inner| inner.hidden.clone());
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
        }
        // Left click toggles `main`, else the first tab host,
        // like Electron's toggleWindow. With no shell window
        // Electron creates one; that needs lib.rs window
        // creation, so here it does nothing.
        TrayAction::Toggle => {
            let labels: Vec<String> = app.webview_windows().keys().cloned().collect();
            if let Some(window) = toggle_target(labels.iter().map(String::as_str))
                .and_then(|label| app.get_webview_window(label))
            {
                toggle_window(app, &window);
            }
        }
        TrayAction::ToggleWindow(label) => {
            if let Some(window) = app.get_webview_window(&label) {
                toggle_window(app, &window);
            }
        }
        // Electron shows the window first, then marks it
        // closing and closes it so the close confirmation can
        // appear, with hide-on-close not intercepting the
        // explicit Close. If the close itself fails, the mark
        // is cancelled again: a leaked mark would let every
        // later manual close bypass hide-on-close. A close
        // the renderer aborts instead is cancelled through
        // `tray_cancel_closing`, like Electron's declined
        // confirmation calling `cancelClosing`.
        TrayAction::CloseWindow(label) => {
            if let Some(window) = app.get_webview_window(&label) {
                show_window(app, &window);
                with_inner(app, (), |inner| {
                    inner.closing.mark(&label);
                });
                if window.close().is_err() {
                    cancel_closing(app, &label);
                }
            }
        }
    }
    refresh(app);
}

/// Electron's `toggleWindow` for one window: shown hides,
/// anything else shows.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn toggle_window(app: &tauri::AppHandle, window: &WebviewWindow) {
    let label = window.label().to_string();
    let hides = toggle_hides(
        window.is_visible().unwrap_or(false),
        window.is_minimized().unwrap_or(false),
        with_inner(app, false, |inner| inner.hidden.contains(&label)),
    );
    if hides {
        hide_window(app, window);
    } else {
        show_window(app, window);
    }
}

/// Whether the held inhibitor is still doing anything. Only
/// the Linux child can die under its holders; it is reaped
/// and forgotten here so status stays truthful and the next
/// acquire retakes it instead of trusting a dead hold.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn inhibitor_is_active(inhibitor: &mut Option<Inhibitor>) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(child) = inhibitor.as_mut() {
        if !matches!(child.try_wait(), Ok(None)) {
            *inhibitor = None;
        }
    }
    inhibitor.is_some()
}

/// Acquires the power save blocker for one holder, Electron's
/// `start-power-save-blocker`. Idempotent: a repeat from the
/// same holder records no second hold and takes no second
/// inhibitor, and a repeat after the inhibitor died retakes
/// it. The whole transition runs under the tray lock,
/// inhibitor spawn included (a spawn with a brief death
/// grace on Linux, or an FFI call), so concurrent acquires
/// cannot each take an inhibitor and leak the overwritten
/// one. The coordinator
/// forwards the renderer request from a sync command, so
/// this runs on the main thread the Windows inhibitor needs.
#[allow(dead_code)]
pub fn power_save_acquire(app: &tauri::AppHandle, label: &str) -> Result<PowerSaveStatus, String> {
    let label = power_save_label(label)?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        try_with_inner(app, |inner| {
            if inner.quitting {
                return Err("app is quitting".to_string());
            }
            let active = inhibitor_is_active(&mut inner.inhibitor);
            let outcome = inner.power_holders.acquire(label, active);
            if outcome.needs_inhibitor {
                match start_inhibitor() {
                    #[allow(clippy::let_unit_value)]
                    Ok(inhibitor) => inner.inhibitor = Some(inhibitor),
                    Err(error) => {
                        inner.power_holders.rollback(label, outcome);
                        return Err(error);
                    }
                }
            }
            Ok(inner
                .power_holders
                .status(inner.inhibitor.is_some(), Some(label)))
        })?
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, label);
        Err("power save blocker is desktop only".to_string())
    }
}

/// Releases one holder's power save hold, Electron's
/// `stop-power-save-blocker`. Idempotent: releasing a label
/// that holds nothing is a no-op, and an inhibitor left with
/// no holders is stopped rather than leaked. The inhibitor
/// itself is stopped outside the lock, since killing and
/// reaping the Linux child can wait.
#[allow(dead_code)]
pub fn power_save_release(app: &tauri::AppHandle, label: &str) -> Result<PowerSaveStatus, String> {
    let label = power_save_label(label)?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        let (status, inhibitor) = try_with_inner(app, |inner| {
            inhibitor_is_active(&mut inner.inhibitor);
            let inhibitor = if inner.power_holders.release(label) {
                inner.inhibitor.take()
            } else {
                None
            };
            (
                inner
                    .power_holders
                    .status(inner.inhibitor.is_some(), Some(label)),
                inhibitor,
            )
        })?;
        if let Some(inhibitor) = inhibitor {
            stop_inhibitor(inhibitor);
        }
        Ok(status)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        // Nothing can be held on mobile, so releasing is the
        // no-op the idempotent contract promises.
        let _ = (app, label);
        Ok(PowerSaveStatus::unsupported())
    }
}

/// The power save status in force, for `lib.rs` and the
/// `power_save_blocker_state` command. `caller` only fills
/// `held_by_caller`; it takes no hold.
#[allow(dead_code)]
pub fn power_save_status(
    app: &tauri::AppHandle,
    caller: Option<&str>,
) -> Result<PowerSaveStatus, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ensure_state(app);
        try_with_inner(app, |inner| {
            let active = inhibitor_is_active(&mut inner.inhibitor);
            inner.power_holders.status(active, caller)
        })
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, caller);
        Ok(PowerSaveStatus::unsupported())
    }
}

/// Electron-named alias of `power_save_acquire` for callers
/// that do not read the status.
#[allow(dead_code)]
pub fn power_save_start(app: &tauri::AppHandle, label: &str) -> Result<(), String> {
    power_save_acquire(app, label).map(|_| ())
}

/// Electron-named alias of `power_save_release` for callers
/// that do not read the status.
#[allow(dead_code)]
pub fn power_save_stop(app: &tauri::AppHandle, label: &str) -> Result<(), String> {
    power_save_release(app, label).map(|_| ())
}

/// Holder label for the Google Cast/FCast sessions in
/// `cast_discovery.rs`. Not a window label or a window's
/// `:cast` sibling, so no renderer command can take or
/// release the shell's cast hold.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
pub const REMOTE_CAST_POWER_SAVE_HOLDER: &str = "cast:remote";

/// Holder label for the DLNA cast slot in `lib.rs`, kept
/// apart from the remote-cast holder so stopping one cast
/// kind never releases the other's hold. The DLNA commands
/// do not call `cast_power_save_sync` with it yet; that
/// wiring is `lib.rs`'s.
#[allow(dead_code)]
pub const DLNA_CAST_POWER_SAVE_HOLDER: &str = "cast:dlna";

/// One main-thread cast sync against its caller's deadline:
/// still queued, already applying, or cancelled by the
/// deadline before it could apply. The caller and the
/// closure settle this under one lock, so a sync the caller
/// gave up on can never apply afterwards and leave a hold
/// no later sync knows to release.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MainThreadSync {
    Pending,
    Applying,
    Cancelled,
}

impl MainThreadSync {
    /// The closure starting: false when the deadline already
    /// cancelled it, so it must not touch the inhibitor.
    fn begin(&mut self) -> bool {
        if *self == Self::Pending {
            *self = Self::Applying;
            true
        } else {
            false
        }
    }

    /// The deadline firing: true when the closure had not
    /// started and now never will; false when it is already
    /// applying, so the caller waits for its result instead
    /// of recording a transition that did not happen.
    fn cancel(&mut self) -> bool {
        match self {
            Self::Pending => {
                *self = Self::Cancelled;
                true
            }
            Self::Applying => false,
            Self::Cancelled => true,
        }
    }
}

/// Brings one cast holder in line with `wanted`: acquire
/// while the cast plays, release on stop, destroy, or
/// error. Idempotent both ways, like the acquire/release
/// pair under it, so callers sync after every session
/// transition instead of tracking edges themselves.
///
/// Cast commands run off the main thread (async commands
/// and blocking threads), but the Windows inhibitor is
/// per-thread execution state: acquiring on a blocking
/// thread and releasing on another would leave the first
/// thread's state set. The transition therefore runs on
/// the main thread, the same thread the renderer power
/// save commands use. This waits at most five seconds for
/// it to start; a transition still queued then is cancelled
/// so it cannot apply after a later sync, and one already
/// applying is waited out. Never call it from the main
/// thread itself; it would wait for a closure that cannot
/// run.
pub fn cast_power_save_sync(
    app: &tauri::AppHandle,
    holder: &str,
    wanted: bool,
) -> Result<PowerSaveStatus, String> {
    let holder = power_save_label(holder)?.to_string();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let holder_label = holder.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    let gate = std::sync::Arc::new(std::sync::Mutex::new(MainThreadSync::Pending));
    let closure_gate = gate.clone();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let begin = closure_gate
            .lock()
            .map(|mut gate| gate.begin())
            .unwrap_or(false);
        let result = if !begin {
            Err("cast power save sync did not run".to_string())
        } else if wanted {
            power_save_acquire(&handle, &holder)
        } else {
            power_save_release(&handle, &holder)
        };
        let _ = sender.send(result);
    })
    .map_err(|error| error.to_string())?;
    let result = match receiver.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(result) => result,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            let cancelled = gate.lock().map(|mut gate| gate.cancel()).unwrap_or(false);
            if cancelled {
                // The closure will skip the transition when
                // the main thread reaches it, so reporting
                // failure here cannot strand a hold the
                // caller's next sync thinks was never taken.
                Err("cast power save sync did not run".to_string())
            } else {
                // Already applying: a spawn (brief Linux
                // death grace) or an FFI call under the tray
                // lock, so its result is the honest one to
                // record.
                match receiver.recv() {
                    Ok(result) => result,
                    Err(_) => Err("cast power save sync did not run".to_string()),
                }
            }
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err("cast power save sync did not run".to_string())
        }
    };
    // Callers treat this sync as best-effort (a cast must not
    // fail over its inhibitor), so a failure here would
    // otherwise leave no trace of a missing or leaked hold.
    // Desktop only: on mobile the acquire always refuses by
    // design and the DLNA caller still syncs.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Err(error) = &result {
        eprintln!(
            "OpenTubeX: cast power save sync ({holder_label}, wanted={wanted}) failed: {error}"
        );
    }
    result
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
    // No logind session means the inhibitor exits at once,
    // but not always before an immediate try_wait; give it a
    // short grace to die so success is not reported for a
    // hold that is already gone. The caller holds the tray
    // lock, so the grace stays brief.
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(200);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Err(format!("systemd-inhibit exited with {status}"));
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(None) => return Ok(child),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("systemd-inhibit: {error}"));
            }
        }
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
        assert_eq!(
            action_for_menu_id("tray-toggle:main"),
            Some(TrayAction::ToggleWindow("main".to_string()))
        );
        assert_eq!(
            action_for_menu_id("tray-toggle:window-2"),
            Some(TrayAction::ToggleWindow("window-2".to_string()))
        );
        assert_eq!(
            action_for_menu_id("tray-close:window-2"),
            Some(TrayAction::CloseWindow("window-2".to_string()))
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
        // Foreign ids, and per-window ids naming a non-shell
        // window, do nothing.
        assert_eq!(action_for_menu_id("window-1"), None);
        assert_eq!(action_for_menu_id("tray-toggle:po-token"), None);
        assert_eq!(action_for_menu_id("tray-close:"), None);
        assert_eq!(action_for_menu_id(""), None);
    }

    #[test]
    fn toggle_hides_only_a_visible_unminimized_window() {
        assert!(toggle_hides(true, false, false));
        assert!(!toggle_hides(true, true, false));
        assert!(!toggle_hides(false, false, false));
        assert!(!toggle_hides(false, true, false));
        // Hidden to the tray shows again even if a stale visible
        // flag says otherwise, like Electron's hiddenWindows.
        assert!(!toggle_hides(true, false, true));
    }

    fn entry(label: &str, title: &str, shown: bool) -> TrayWindowEntry {
        TrayWindowEntry {
            label: label.to_string(),
            title: title.to_string(),
            shown,
        }
    }

    #[test]
    fn window_entries_cover_every_shell_window_in_order() {
        let entries = tray_window_entries([
            (
                "window-10".into(),
                "Ten - OpenTubeX".into(),
                true,
                false,
                false,
            ),
            ("po-token".into(), "PO".into(), true, false, false),
            ("window-2".into(), "Two".into(), false, false, true),
            ("main".into(), "Home - OpenTubeX".into(), true, true, false),
        ]);
        // Main first, tab hosts by number, po-token absent;
        // titles stripped, minimized/hidden count as not shown.
        assert_eq!(
            entries,
            [
                entry("main", "Home", false),
                entry("window-2", "Two", false),
                entry("window-10", "Ten", true),
            ]
        );
        assert!(tray_window_entries([]).is_empty());
    }

    #[test]
    fn show_hide_all_presence_follows_electron() {
        // One shown, one not: both items appear.
        let mixed = [entry("main", "Home", true), entry("window-1", "Two", false)];
        assert!(show_all_present(&mixed));
        assert!(hide_all_present(&mixed));
        let shown = [entry("main", "Home", true)];
        assert!(!show_all_present(&shown));
        assert!(hide_all_present(&shown));
        let hidden = [entry("main", "Home", false)];
        assert!(show_all_present(&hidden));
        assert!(!hide_all_present(&hidden));
        assert!(!show_all_present(&[]));
        assert!(!hide_all_present(&[]));
    }

    #[test]
    fn menu_signature_changes_only_with_what_the_menu_shows() {
        let base = [entry("main", "Home", true)];
        assert_eq!(tray_menu_signature(&base), tray_menu_signature(&base));
        // Title, shown state, and window set each rebuild.
        assert_ne!(
            tray_menu_signature(&base),
            tray_menu_signature(&[entry("main", "Other", true)])
        );
        assert_ne!(
            tray_menu_signature(&base),
            tray_menu_signature(&[entry("main", "Home", false)])
        );
        assert_ne!(
            tray_menu_signature(&base),
            tray_menu_signature(&[entry("main", "Home", true), entry("window-1", "Two", true)])
        );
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
    fn cancel_closing_forgets_only_that_window_idempotently() {
        let mut preferences = ResolvedPreferences::default();
        preferences.configure(TrayPreferences {
            hide_to_tray_on_close: Some(true),
            ..Default::default()
        });
        let mut closing = ClosingWindows::default();
        // Cancelling with no tray Close in flight is a no-op.
        assert!(!closing.cancel("main"));
        assert!(!closing.is_closing("main"));
        // A tray Close marks the window, so hide-on-close does
        // not intercept it; marking twice is one mark.
        assert!(closing.mark("main"));
        assert!(!closing.mark("main"));
        assert!(closing.mark("window-1"));
        assert!(!preferences.should_hide_on_close(false, closing.is_closing("main")));
        // The renderer aborts (declined confirmation): the mark
        // goes, the next close hides again, and the other
        // window keeps its mark.
        assert!(closing.cancel("main"));
        assert!(!closing.is_closing("main"));
        assert!(preferences.should_hide_on_close(false, closing.is_closing("main")));
        assert!(closing.is_closing("window-1"));
        // Repeating the cancel, or cancelling an unknown
        // window, changes nothing.
        assert!(!closing.cancel("main"));
        assert!(!closing.cancel("window-2"));
        assert!(closing.is_closing("window-1"));
        // A later tray Close marks it again, and destroying
        // the window forgets the mark the same way.
        assert!(closing.mark("main"));
        assert!(closing.cancel("main"));
        assert!(closing.cancel("window-1"));
        assert!(!closing.is_closing("window-1"));
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn tray_lock_recovers_poison_without_touching_power_save() {
        let state = std::sync::Arc::new(TrayState::default());
        {
            let mut inner = lock_inner(&state);
            inner.preferences.configure(TrayPreferences {
                hide_to_tray_on_close: Some(true),
                ..Default::default()
            });
            let _ = inner.power_holders.acquire("main", false);
        }
        // Poison the lock the way a panic under it would.
        let poisoner = std::sync::Arc::clone(&state);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.inner.lock().unwrap();
            panic!("poison the tray lock");
        })
        .join();
        // Preferences read and write again instead of falling
        // back to defaults: hide-on-close still sees the
        // stored preference, and a later update still lands.
        assert!(lock_inner(&state)
            .preferences
            .should_hide_on_close(false, false));
        lock_inner(&state).preferences.configure(TrayPreferences {
            hide_to_tray_on_minimize: Some(true),
            ..Default::default()
        });
        assert!(lock_inner(&state).preferences.hide_on_minimize);
        // Recovery left the power save state exactly as it
        // was: the holder still holds, no inhibitor was
        // taken or dropped, and quit cleanup has not run.
        let inner = lock_inner(&state);
        assert!(
            inner
                .power_holders
                .status(false, Some("main"))
                .held_by_caller
        );
        assert!(inner.inhibitor.is_none());
        assert!(!inner.quitting);
        drop(inner);
        // The poison itself is not cleared, so the power
        // save path (`try_with_inner`) still refuses instead
        // of trusting a possibly mismatched holder/inhibitor
        // pair; only `cleanup_on_exit` releases that hold.
        assert!(state.inner.lock().is_err());
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn menu_signature_lock_recovers_poison_and_still_stores() {
        let state = std::sync::Arc::new(TrayMenuState::default());
        *lock_signature(&state) = Some("before".to_string());
        // Poison the lock the way a panic under it would.
        let poisoner = std::sync::Arc::clone(&state);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.signature.lock().unwrap();
            panic!("poison the menu signature lock");
        })
        .join();
        // The stored signature still reads back, so an
        // unchanged menu is not rebuilt, and a rebuilt
        // menu's signature still stores instead of being
        // dropped on every refresh.
        assert_eq!(lock_signature(&state).as_deref(), Some("before"));
        *lock_signature(&state) = Some("after".to_string());
        assert_eq!(lock_signature(&state).as_deref(), Some("after"));
        // Recovery does not clear the poison; it just keeps
        // working through it, like `lock_inner`.
        assert!(state.signature.lock().is_err());
    }

    #[test]
    fn power_save_inhibitor_follows_the_last_holder() {
        let mut holders = PowerSaveHolders::default();
        // The first holder takes the inhibitor.
        assert_eq!(
            holders.acquire("main", false),
            AcquireOutcome {
                newly_held: true,
                needs_inhibitor: true
            }
        );
        // A repeat and a second window take no new inhibitor
        // while one is active.
        assert_eq!(
            holders.acquire("main", true),
            AcquireOutcome {
                newly_held: false,
                needs_inhibitor: false
            }
        );
        assert_eq!(
            holders.acquire("window-1", true),
            AcquireOutcome {
                newly_held: true,
                needs_inhibitor: false
            }
        );
        // Releasing one of two keeps the inhibitor; releasing a
        // window that holds nothing changes nothing.
        assert!(!holders.release("main"));
        assert!(!holders.release("main"));
        assert!(holders.release("window-1"));
        // No holders left: a repeat release still says the
        // inhibitor must go, so an orphaned one is stopped
        // instead of leaked.
        assert!(holders.release("window-1"));
        // The next holder starts a fresh inhibitor.
        assert!(holders.acquire("main", false).needs_inhibitor);
    }

    #[test]
    fn power_save_acquire_retakes_a_dead_inhibitor_and_rolls_back() {
        let mut holders = PowerSaveHolders::default();
        holders.acquire("main", false);
        // The inhibitor died under its holder: a repeat acquire
        // records no second hold but must retake it.
        let outcome = holders.acquire("main", false);
        assert_eq!(
            outcome,
            AcquireOutcome {
                newly_held: false,
                needs_inhibitor: true
            }
        );
        // A failed retake keeps the existing hold.
        holders.rollback("main", outcome);
        assert!(holders.status(false, Some("main")).held_by_caller);
        // A failed first acquire leaves no holder behind.
        let mut holders = PowerSaveHolders::default();
        let outcome = holders.acquire("main", false);
        holders.rollback("main", outcome);
        assert_eq!(holders.status(false, Some("main")).holder_count(), 0);
    }

    #[test]
    fn power_save_status_is_typed_sorted_and_wire_shaped() {
        let mut holders = PowerSaveHolders::default();
        holders.acquire("window-1", false);
        holders.acquire("main", true);
        let status = holders.status(true, Some("main"));
        assert!(status.supported);
        assert!(status.active);
        assert!(status.held_by_caller);
        assert_eq!(status.holders, ["main", "window-1"]);
        assert_eq!(status.holder_count(), 2);
        // A caller that holds nothing, and no caller at all.
        assert!(!holders.status(true, Some("window-2")).held_by_caller);
        assert!(!holders.status(true, None).held_by_caller);
        // Holders without a live inhibitor are not active.
        assert!(!holders.status(false, None).active);
        let value = status.to_value();
        assert_eq!(value["supported"], true);
        assert_eq!(value["active"], true);
        assert_eq!(value["heldByCaller"], true);
        assert_eq!(value["holderCount"], 2);
        assert_eq!(value["holders"], serde_json::json!(["main", "window-1"]));
        // Mobile reports unsupported, never a fake hold.
        let unsupported = PowerSaveStatus::unsupported();
        assert!(!unsupported.supported);
        assert!(!unsupported.active);
        assert_eq!(unsupported.holder_count(), 0);
        // Holder labels must name something.
        assert!(power_save_label("main").is_ok());
        assert!(power_save_label("").is_err());
        assert!(power_save_label("  ").is_err());
    }

    #[test]
    fn cast_holders_are_not_windows_and_release_independently() {
        // Neither cast holder is a window label, so a
        // renderer holding under its window label can never
        // release a cast hold, and the two cast kinds are
        // distinct holders.
        assert!(!renderer_window(REMOTE_CAST_POWER_SAVE_HOLDER));
        assert!(!renderer_window(DLNA_CAST_POWER_SAVE_HOLDER));
        assert_ne!(REMOTE_CAST_POWER_SAVE_HOLDER, DLNA_CAST_POWER_SAVE_HOLDER);
        // A window, a remote cast, and a DLNA cast share one
        // inhibitor; it goes only when the last one releases,
        // in any order, and a repeat release leaks nothing.
        let mut holders = PowerSaveHolders::default();
        holders.acquire("main", false);
        holders.acquire(REMOTE_CAST_POWER_SAVE_HOLDER, true);
        holders.acquire(DLNA_CAST_POWER_SAVE_HOLDER, true);
        assert!(!holders.release(REMOTE_CAST_POWER_SAVE_HOLDER));
        assert!(!holders.release("main"));
        assert!(holders.release(DLNA_CAST_POWER_SAVE_HOLDER));
        assert!(holders.release(DLNA_CAST_POWER_SAVE_HOLDER));
        assert_eq!(holders.status(false, None).holder_count(), 0);

        // The renderer's cast hold is its own key under the
        // window, apart from playback's: releasing one leaves
        // the other holding. A renderer cannot name another
        // window, a shell cast holder, or anything else.
        assert_eq!(renderer_power_save_holder("main", None).unwrap(), "main");
        assert_eq!(
            renderer_power_save_holder("main", Some("cast")).unwrap(),
            "main:cast"
        );
        assert_eq!(
            renderer_power_save_holder("window-2", Some("cast")).unwrap(),
            "window-2:cast"
        );
        for (window, holder) in [
            ("main", Some("window-2")),
            ("main", Some(REMOTE_CAST_POWER_SAVE_HOLDER)),
            ("main", Some(DLNA_CAST_POWER_SAVE_HOLDER)),
            ("po-token", Some("cast")),
            ("po-token", None),
        ] {
            assert!(
                renderer_power_save_holder(window, holder).is_err(),
                "{window} {holder:?}"
            );
        }
        let mut holders = PowerSaveHolders::default();
        holders.acquire("main", false);
        holders.acquire("main:cast", true);
        assert!(!holders.release("main:cast"));
        assert!(!holders.release("main:cast"));
        assert!(holders.release("main"));
    }

    #[test]
    fn cast_sync_deadline_cancels_only_before_applying() {
        // Deadline first: the queued closure must not apply
        // the transition when the main thread reaches it, or
        // a hold taken after a later stop would leak.
        let mut gate = MainThreadSync::Pending;
        assert!(gate.cancel());
        assert!(!gate.begin());
        // Closure first: the deadline cannot cancel it, so
        // the caller waits and records what really applied.
        let mut gate = MainThreadSync::Pending;
        assert!(gate.begin());
        assert!(!gate.cancel());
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
        let presentation = TrayPresentation::resolve(preferences, false, true);
        assert!(presentation.supported);
        assert!(presentation.use_tray_icon);
        assert!(presentation.enabled);
        assert!(presentation.icon_present);
        // The wire form keeps the keys the renderer reads.
        let state = presentation.to_value();
        assert_eq!(state["supported"], true);
        assert_eq!(state["useTrayIcon"], true);
        assert_eq!(state["hideToTrayOnClose"], false);
        assert_eq!(state["hideToTrayOnMinimize"], false);
        assert_eq!(state["refreshingInBackground"], false);
        assert_eq!(state["enabled"], true);
        assert_eq!(state["iconPresent"], true);
        // Tray preference off but background refresh keeps the
        // icon enabled; the renderer sees both facts.
        preferences.configure(TrayPreferences {
            use_tray_icon: Some(false),
            hide_to_tray_on_close: Some(true),
            ..Default::default()
        });
        let presentation = TrayPresentation::resolve(preferences, true, true);
        assert!(!presentation.use_tray_icon);
        assert!(presentation.hide_to_tray_on_close);
        assert!(presentation.refreshing_in_background);
        assert!(presentation.enabled);
        let state = presentation.to_value();
        assert_eq!(state["useTrayIcon"], false);
        assert_eq!(state["hideToTrayOnClose"], true);
        assert_eq!(state["refreshingInBackground"], true);
        assert_eq!(state["enabled"], true);
        // Enabled and icon presence are separate facts: before
        // setup the tray can be enabled with no icon built.
        let presentation = TrayPresentation::resolve(preferences, false, false);
        assert!(!presentation.enabled);
        assert!(!presentation.icon_present);
        assert_eq!(presentation.to_value()["enabled"], false);
        // Mobile presents as unsupported, all else off.
        let unsupported = TrayPresentation::unsupported();
        assert!(!unsupported.supported);
        assert!(!unsupported.enabled);
        assert_eq!(unsupported.to_value()["supported"], false);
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

    #[test]
    fn proxy_url_follows_electron_defaults_and_off_state() {
        // Off means no proxy URL, whatever else is stored.
        assert_eq!(ProxySettings::default().proxy_url(), Ok(None));
        // On with nothing stored is Electron's Tor default.
        let settings = ProxySettings {
            use_proxy: true,
            ..Default::default()
        };
        assert_eq!(
            settings.proxy_url().unwrap().unwrap().as_str(),
            "socks5://127.0.0.1:9050"
        );
        // Empty strings are defaults too, like buildProxyUrl.
        let settings = ProxySettings {
            use_proxy: true,
            protocol: Some(String::new()),
            hostname: Some("  ".to_string()),
            port: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(
            settings.proxy_url().unwrap().unwrap().as_str(),
            "socks5://127.0.0.1:9050"
        );
    }

    #[test]
    fn proxy_url_refuses_what_tauri_cannot_apply() {
        for protocol in ["https", "socks4", "ftp"] {
            let settings = ProxySettings {
                use_proxy: true,
                protocol: Some(protocol.to_string()),
                ..Default::default()
            };
            assert!(settings.proxy_url().is_err(), "{protocol}");
        }
        for port in ["0", "65536", "abc", "-1"] {
            let settings = ProxySettings {
                use_proxy: true,
                port: Some(port.to_string()),
                ..Default::default()
            };
            assert!(settings.proxy_url().is_err(), "{port}");
        }
        let settings = ProxySettings {
            use_proxy: true,
            hostname: Some("evil.example/path".to_string()),
            ..Default::default()
        };
        assert!(settings.proxy_url().is_err());
    }

    #[test]
    fn proxy_credentials_are_encoded_and_never_reported() {
        let settings = ProxySettings {
            use_proxy: true,
            protocol: Some("http".to_string()),
            hostname: Some("proxy.example".to_string()),
            port: Some("8080".to_string()),
            username: Some("user name".to_string()),
            password: Some("p@ss:word".to_string()),
        };
        assert_eq!(
            settings.proxy_url().unwrap().unwrap().as_str(),
            "http://user%20name:p%40ss%3Aword@proxy.example:8080/"
        );
        let state = proxy_state_value(Some(&settings));
        assert_eq!(state["useProxy"], true);
        assert_eq!(state["hasCredentials"], true);
        assert_eq!(state["appliesToNewWindowsOnly"], true);
        let reported = state.to_string();
        assert!(!reported.contains("user name"));
        assert!(!reported.contains("p@ss"));
        // IPv6 hosts are bracketed like buildProxyUrl.
        let settings = ProxySettings {
            use_proxy: true,
            hostname: Some("::1".to_string()),
            ..Default::default()
        };
        assert_eq!(
            settings.proxy_url().unwrap().unwrap().as_str(),
            "socks5://[::1]:9050"
        );
    }

    #[test]
    fn proxy_enable_url_round_trips_through_settings() {
        let settings = ProxySettings::from_url("http://127.0.0.1:3128").unwrap();
        assert!(settings.use_proxy);
        assert_eq!(
            settings.proxy_url().unwrap().unwrap().as_str(),
            "http://127.0.0.1:3128/"
        );
        let settings =
            ProxySettings::from_url("socks5://user%20name:p%40ss@proxy.example:1080").unwrap();
        assert_eq!(settings.username.as_deref(), Some("user name"));
        assert_eq!(settings.password.as_deref(), Some("p@ss"));
        // The renderer path refuses unsupported protocols and
        // hostless URLs the same way the settings path does.
        assert!(ProxySettings::from_url("https://proxy.example:8443").is_err());
        assert!(ProxySettings::from_url("socks5://").is_err());
        assert!(ProxySettings::from_url("not a url").is_err());
    }

    #[test]
    fn proxy_credentials_carry_only_to_the_same_endpoint() {
        let stored = ProxySettings {
            use_proxy: true,
            protocol: Some("http".to_string()),
            hostname: Some("proxy.example".to_string()),
            port: Some("8080".to_string()),
            username: Some("user".to_string()),
            password: Some("secret".to_string()),
        };
        // Same endpoint, no credentials in the URL: carried,
        // like the settings page re-sending its own proxy.
        let mut settings = ProxySettings::from_url("http://PROXY.example:8080").unwrap();
        carry_proxy_credentials(&mut settings, Some(stored.clone()));
        assert_eq!(settings.username.as_deref(), Some("user"));
        assert_eq!(settings.password.as_deref(), Some("secret"));
        // Another host, port, or protocol gets nothing: the
        // stored password must not follow a renderer-chosen
        // endpoint.
        for url in [
            "http://evil.example:8080",
            "http://proxy.example:3128",
            "socks5://proxy.example:8080",
        ] {
            let mut settings = ProxySettings::from_url(url).unwrap();
            carry_proxy_credentials(&mut settings, Some(stored.clone()));
            assert_eq!(settings.username, None, "{url}");
            assert_eq!(settings.password, None, "{url}");
        }
        // Credentials the URL itself carries are left alone.
        let mut settings = ProxySettings::from_url("http://other:pass@proxy.example:8080").unwrap();
        carry_proxy_credentials(&mut settings, Some(stored));
        assert_eq!(settings.username.as_deref(), Some("other"));
        assert_eq!(settings.password.as_deref(), Some("pass"));
    }

    #[test]
    fn permission_allowlist_matches_electron_for_shell_windows_only() {
        use tauri::webview::{PermissionKind, PermissionResponse};
        // Video-only media and file system, Electron's list.
        assert_eq!(
            permission_response("main", PermissionKind::Camera),
            PermissionResponse::Allow
        );
        assert_eq!(
            permission_response("window-1", PermissionKind::FileSystemAccess),
            PermissionResponse::Allow
        );
        // Microphone, clipboard read, geolocation, and web
        // notifications are not on Electron's list.
        for kind in [
            PermissionKind::Microphone,
            PermissionKind::ClipboardRead,
            PermissionKind::Geolocation,
            PermissionKind::Notifications,
            PermissionKind::DisplayCapture,
            PermissionKind::Other,
        ] {
            assert_eq!(
                permission_response("main", kind),
                PermissionResponse::Deny,
                "{kind}"
            );
        }
        // Autoplay is never gated by Electron.
        assert_eq!(
            permission_response("main", PermissionKind::Autoplay),
            PermissionResponse::Default
        );
        // The isolated PO-token window gets nothing.
        assert_eq!(
            permission_response("po-token", PermissionKind::Camera),
            PermissionResponse::Deny
        );
    }
}
