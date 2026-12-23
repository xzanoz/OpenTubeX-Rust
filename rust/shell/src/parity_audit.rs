//! Desktop-shell parity audit: Electron `src/main` versus this Tauri
//! shell, first audited at HEAD `67ad864`, refreshed at `b363f29`
//! (web tabs, SABR ranges/segments, data shell) and `94ccaa8`
//! (tray preferences, context menu, session/permission/proxy,
//! power save), and `2a1bb36` (external routes, PO remint timers,
//! RSS ETag validators, presentation state, and registration of
//! the power-save/background-refresh/cancel-closing commands).
//!
//! This module is documentation plus the pure decisions the wiring
//! uses (`menu_spec`, `tauri_accelerator`, `classify_launch_args`).
//! Nothing here calls Tauri, the OS, or the network.
//!
//! Headline finding, refreshed: the shell now wires the application
//! menu, multi-window tab hosts with per-window tab-session
//! persistence, the tray with its preferences (settings read at
//! startup and on every write, hide-on-close/minimize honored,
//! `tray_state`/`tray_set_visible`/`tray_toggle` registered),
//! system notifications, and classified
//! deep links (first launch and second instance, honoring
//! `openDeepLinksInNewWindow`). At `2a1bb36` the power-save,
//! background-refresh, and cancel-closing commands are registered
//! (`lib.rs` generate_handler!), external routes fetch and render
//! (`opentubex-web` app.rs `external_view`, screens/external.rs),
//! PO remint timers arm in `po_token.rs`, RSS conditional-request
//! validators live in `opentubex-net` rss.rs, and presentation
//! state (theatre/fullscreen/PiP return layout) lives in
//! `opentubex-web` player.rs. What remains, ranked in
//! `NEXT_GAPS`: the renderer never invokes the newly registered
//! commands, external media playback is not wired, the deep-link
//! scheme is declared in tauri.conf.json but its plugin is neither
//! a dependency nor initialized, RSS validators have no caller,
//! and the long tail (context menu, tray media controls and
//! selectable icons, custom schemes, session/permission/proxy). The renderer listens for
//! `app-menu` and `deep-link`, calls `deep_link_take` on
//! startup, and persists tab sessions, so a delivered link
//! navigates the active tab; live Tauri delivery is unproven. SABR ranges/segments and the data shell landed in the
//! web/net crates and shell commands; their shell-side limits
//! are audited below, playback itself is not shell parity.
//!
//! Tauri facts checked against Context7 (`/tauri-apps/tauri`,
//! 2026-12-23): menus are built in `setup` (`MenuBuilder`,
//! `app.set_menu`), a webview proxy is creation-time only
//! (`WebviewWindowBuilder::proxy_url` / static `WindowConfig`
//! `proxy_url`, `http://` or `socks5://` only, no bypass list,
//! macOS needs the `macos-proxy` feature, macOS 14+), custom schemes use
//! `Builder::register_uri_scheme_protocol` (handler gets an
//! `http::Request`, returns an `http::Response`; origin differs per
//! platform), and global shortcuts live in the separate
//! `tauri-plugin-global-shortcut` plugin, not in Tauri core.
//! Accelerator strings follow muda's parser (the menu backend):
//! `CmdOrCtrl`, `Cmd`, `Ctrl`, `Alt`, `Shift` modifiers and named
//! keys such as `Tab`, `Enter`, `Left`, `F11`, `Comma`, or a literal
//! `+` for the plus key.

use opentubex_core::deep_links::get_link_url;
use opentubex_core::keyboard_shortcuts::get_electron_accelerator;

/// How far the Rust shell is from the Electron behavior in one area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParityStatus {
    /// Present and wired in the shell.
    Wired,
    /// A working subset is wired; named Electron behavior is absent.
    Partial,
    /// Pure logic exists in `opentubex-core`; the shell never calls it.
    CoreOnly,
    /// No equivalent in the shell or core wiring.
    Missing,
    /// Electron does not do this either; do not add it for parity.
    NotApplicable,
    /// Needs a platform decision or dependency before it can be wired.
    Blocked,
}

/// One audited area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParityItem {
    pub area: &'static str,
    /// What Electron does, with the source file.
    pub electron: &'static str,
    /// What the Rust shell does today.
    pub shell_rust: &'static str,
    pub status: ParityStatus,
    /// The next concrete step, or the honest limit.
    pub next_step: &'static str,
}

/// The audit. Line counts are from the Electron sources at audit time.
pub const PARITY_AUDIT: &[ParityItem] = &[
    ParityItem {
        area: "Tabs and windows",
        electron: "Per-window tab strips with incognito tabs, previews, \
                   closed-tab/window restore, multi-select, and tab \
                   sync (src/main/tabs/, TabManager.js alone is 3,120 \
                   lines; menu entries in setMenu, src/main/index.js).",
        shell_rust: "Tabs live in the renderer; the shell opens real \
                     tab-host windows (window_open/list/focus/close, \
                     app hash routes only, capped) and routes menu \
                     tab actions to the focused window. No incognito \
                     window, tab previews, multi-select, or tab sync.",
        status: ParityStatus::Partial,
        next_step: "Incognito windows and closed-window restore are \
                    the next shell pieces; previews/multi-select/\
                    sync are renderer tab-strip work.",
    },
    ParityItem {
        area: "Tab session restore and startup behavior",
        electron: "TabSessionStore persists per-window sessions; \
                   startupBehavior picks loadAllTabs, \
                   restoreTabLoadState, loadLastActiveTab, \
                   loadLandingPage, or emptySession; closed windows \
                   reopen with their session (ClosedWindowHistory.js).",
        shell_rust: "Per-window tab sessions persist through \
                     tab_session_save/load/clear (incognito tabs \
                     never reach disk, stale active id repaired); \
                     startup behavior stays a renderer decision on \
                     the loaded list. Closed windows do not reopen \
                     with their session.",
        status: ParityStatus::Partial,
        next_step: "Closed-window history: remember a closed \
                    window's session file and offer reopen from \
                    the File menu, like ClosedWindowHistory.js.",
    },
    ParityItem {
        area: "Application menu",
        electron: "setMenu builds File/Edit/View/Navigate/Tabs/Window \
                   (plus the macOS app menu), labels from the main \
                   translator, accelerators from the configured \
                   keyboardShortcuts setting, most actions suppressed \
                   for shortcut-blocked windows (src/main/index.js).",
        shell_rust: "Menu built in setup from menu_spec() with \
                     default accelerators; window actions run in \
                     the shell, tab/navigation actions emit \
                     `app-menu` to the focused window. Labels are \
                     English, user shortcut overrides are not read, \
                     and there is no macOS app menu or \
                     shortcut-blocked-window rule.",
        status: ParityStatus::Partial,
        next_step: "Read locale + keyboardShortcuts setting for \
                    labels/accelerators; add the blocked-window \
                    set and conditional Trending/Popular entries.",
    },
    ParityItem {
        area: "Context menu",
        electron: "Custom context menu with tab items, open-in-new-tab/\
                   incognito/window for in-app links, save/copy image, \
                   external search, and shareable-URL rewriting \
                   (src/main/contextMenu.js, 946 lines).",
        shell_rust: "No desktop context-menu handling in the shell; \
                     the webview's native menu shows uncustomized. \
                     The renderer only handles the mobile link \
                     context menu (App.vue).",
        status: ParityStatus::Missing,
        next_step: "Tauri has no Electron-style context-menu hook for \
                    arbitrary page content; parity means a renderer-\
                    drawn menu (core context_menu modules) plus \
                    suppressing the native one where the platform \
                    allows. That is renderer work, not tray.rs; \
                    exact native parity is not reachable.",
    },
    ParityItem {
        area: "Tray, dock, and taskbar media controls",
        electron: "Tray icon/menu with hide-to-tray, dock and Windows \
                   thumbnail-toolbar media buttons (src/main/tray.js, \
                   dockMedia.js).",
        shell_rust: "Tray icon with tooltip, left-click toggle \
                     (main, else first tab host), and a context menu \
                     (main-window submenu with Show/Hide and Close, \
                     Show/Hide All Windows over shell windows only, \
                     Quit) wired in tray.rs. Preferences are wired: \
                     useTrayIcon/hideToTrayOnClose/Minimize read at \
                     startup and on every settings write, hide-on-\
                     close/minimize honored per window, disabling \
                     restores hidden windows, and tray_state/\
                     tray_set_visible/tray_toggle are registered. \
                     Labels are English only. No per-window submenus \
                     for tab hosts, new-window item, selectable/\
                     monochrome icons (SET_TRAY_ICON), media items, \
                     dock, thumbnail toolbar, or quit confirmation; \
                     tray_set_background_refresh and \
                     tray_cancel_closing are registered in lib.rs \
                     (2a1bb36) but nothing in opentubex-web invokes \
                     them yet.",
        status: ParityStatus::Partial,
        next_step: "P0: call tray_set_background_refresh and \
                    tray_cancel_closing from the renderer; \
                    registration alone changes no behavior. Per-window submenus need \
                    menu rebuilds Linux tray cannot replace; \
                    media/dock/thumbnail need the media-session \
                    state the renderer owns; selectable icons need \
                    the SET_TRAY_ICON command plus icon cache.",
    },
    ParityItem {
        area: "System notifications",
        electron: "notifications.js shows system notifications with \
                   title/body capped at 200/500 chars.",
        shell_rust: "tauri-plugin-notification registered in lib.rs; \
                     tray::notify applies the same caps and is called \
                     when a download finishes.",
        status: ParityStatus::Wired,
        next_step: "Call notify from the other Electron notification \
                    sites (subscription refresh, etc.) as those flows \
                    land in the renderer.",
    },
    ParityItem {
        area: "Keyboard shortcuts (in-app)",
        electron: "Menu accelerators plus renderer shortcuts from \
                   DefaultKeyboardShortcuts with user overrides \
                   (src/constants.js); no shortcut fires in a \
                   shortcut-blocked window.",
        shell_rust: "Menu accelerators come from the default \
                     shortcuts through tauri_accelerator(); user \
                     overrides in the keyboardShortcuts setting \
                     are not read, and no window is shortcut-\
                     blocked.",
        status: ParityStatus::Partial,
        next_step: "Merge configured overrides over the defaults \
                    when building the menu; keep the blocked-\
                    window rule as a shell-side set.",
    },
    ParityItem {
        area: "Global shortcuts",
        electron: "None. globalShortcut is never registered in \
                   src/main (it appears only in the test mock list); \
                   every shortcut is a menu accelerator or renderer \
                   key handling.",
        shell_rust: "None, matching Electron.",
        status: ParityStatus::NotApplicable,
        next_step: "Do not add tauri-plugin-global-shortcut for \
                    parity; it would be new behavior, and on Wayland \
                    it cannot work the same way anyway.",
    },
    ParityItem {
        area: "Power save blocker",
        electron: "Renderer IPC starts one prevent-display-sleep \
                   blocker per window during playback; DLNA cast \
                   holds prevent-app-suspension (powerSaveBlockerIpc.js, \
                   castIpc.js).",
        shell_rust: "One shared OS inhibitor in tray.rs (Linux \
                     systemd-inhibit, Windows SetThreadExecutionState, \
                     macOS IOKit assertion; other platforms error), \
                     held per window label and released when a \
                     window is destroyed. power_save_blocker_start/\
                     stop are registered in lib.rs (2a1bb36), but \
                     no opentubex-web code invokes them, so \
                     playback still never holds the inhibitor; \
                     no cast \
                     prevent-app-suspension hold.",
        status: ParityStatus::Partial,
        next_step: "P0: call the registered commands from the \
                    renderer's media coordinator on play/pause/\
                    end; add the cast hold separately. Until the \
                    renderer calls them this is not wired, however \
                    complete the inhibitor is.",
    },
    ParityItem {
        area: "Custom protocol handlers",
        electron: "Privileged app:// (bundle files, allowlist + CSP), \
                   downloadmedia:// (streaming), and imagecache:// \
                   (cached images with auth) schemes \
                   (protocol.registerSchemesAsPrivileged/handle in \
                   src/main/index.js).",
        shell_rust: "No scheme is registered; Tauri serves the \
                     frontend itself, and downloads/cast use plain \
                     commands and a local media proxy.",
        status: ParityStatus::Missing,
        next_step: "app:// needs no port (Tauri asset serving covers \
                    it, with its own CSP in tauri.conf.json). \
                    downloadmedia:// and imagecache:// only matter \
                    if the renderer starts requesting those URLs; \
                    register them then via register_uri_scheme_protocol, \
                    noting the per-platform origin difference.",
    },
    ParityItem {
        area: "Deep links (opentubex://)",
        electron: "registerProtocolClient claims opentubex:// after \
                   the first window shows (skipped for portable \
                   builds); links normalize to http(s) web links only, \
                   freetube:// included, Qt-style https// repaired; \
                   second-instance honors --new-window and \
                   openDeepLinksInNewWindow (deepLinks.js, index.js).",
        shell_rust: "First-launch and second-instance args are \
                     classified with classify_launch_args(): only \
                     normalized http(s) links survive, --new-window \
                     keeps its link, openDeepLinksInNewWindow is \
                     read from the settings datastore, and the link \
                     is queued per window (`deep-link` event plus \
                     deep_link_take). tauri.conf.json declares the \
                     opentubex scheme for desktop and mobile, but \
                     tauri-plugin-deep-link is absent from \
                     rust/shell/Cargo.toml and lib.rs initializes \
                     only the notification plugin, so the claim is \
                     inert and macOS open-url is not handled; the \
                     renderer listens for `deep-link` and calls \
                     deep_link_take on startup.",
        status: ParityStatus::Partial,
        next_step: "P0: add and initialize tauri-plugin-deep-link \
                    (or claim the scheme in packaging per \
                    platform) and handle macOS open-url; verify \
                    an OS-delivered link reaches deep_link_take.",
    },
    ParityItem {
        area: "Session, permissions, proxy, and request hooks",
        electron: "Default session with permission allowlist \
                   (fullscreen, clipboard write, video-only media, \
                   file system), proxy settings, fixed user agent, \
                   webRequest header/CORS/error hooks, spellchecker \
                   disabled, and an isolated potoken partition \
                   (src/main/index.js, poTokenGenerator.js).",
        shell_rust: "Permission handler wired (tray.rs \
                     permission_handler via Builder::\
                     on_permission_request) and proxy settings, \
                     validation, and proxy_enable/disable/state \
                     exist in tray.rs, registered in lib.rs. But \
                     nothing reads the stored proxy settings at \
                     startup (configure_proxy/session_proxy_url \
                     have no lib.rs caller), open_app_window does \
                     not pass proxy_url, and `main` is created \
                     from tauri.conf.json before setup, so no \
                     window actually gets the proxy. No fixed \
                     user agent, request hooks, or spellchecker \
                     switch; the isolated po-token window exists, \
                     without Electron's partition session. \
                     main_window_proxy_plan() below is the pure \
                     startup decision for applying it to `main`.",
        status: ParityStatus::Blocked,
        next_step: "P1 proxy: lib.rs must read useProxy/\
                    proxyProtocol/proxyHostname/proxyPort/\
                    proxyUsername/proxyPassword at startup, call \
                    tray::configure_proxy, build `main` itself in \
                    setup with WebviewWindowBuilder::proxy_url \
                    per main_window_proxy_plan (removing the \
                    tauri.conf.json window), and pass \
                    session_proxy_url to tab-host windows. Tauri \
                    takes the proxy only at window creation, so \
                    unlike Electron's session.setProxy a change \
                    never retargets open windows, there is no \
                    bypass list, and macOS needs the macos-proxy \
                    feature. The rest stays per-item; do not \
                    claim Electron's permission model carries over.",
    },
    ParityItem {
        area: "Datastore and settings data",
        electron: "NeDB datastores with IPC CRUD, sync, backup, and \
                   import/export (datastoreIpc.js, datastoreSync.js, \
                   backupArchive.js).",
        shell_rust: "datastore_documents/upsert/remove commands over \
                     the Rust datastore; the shell reads individual \
                     settings (openDeepLinksInNewWindow). No sync, \
                     backup archive, or import/export wiring.",
        status: ParityStatus::Partial,
        next_step: "Renderer data screens decide what is missing; \
                    sync/backup need their own design, not a shell \
                    command copy.",
    },
    ParityItem {
        area: "Downloads and yt-dlp",
        electron: "Download queue with pause/resume/cancel and \
                   downloadmedia:// streaming (downloadQueue.js).",
        shell_rust: "download_start/list/cancel/pause/resume/remove \
                     plus ytdlp_* commands; finished downloads \
                     notify. No downloadmedia:// scheme.",
        status: ParityStatus::Partial,
        next_step: "Verify queue persistence and resume across \
                    restarts on a real desktop; scheme only if the \
                    renderer requests those URLs.",
    },
    ParityItem {
        area: "Cast and external playback",
        electron: "DLNA, Chromecast, and FCast senders with media \
                   servers and power-save hold (castIpc.js, \
                   dlnaCast.js, chromecast.js, fcast.js).",
        shell_rust: "cast_discover/select_device/start/stop commands \
                     over the Rust cast code; no power-save hold \
                     (see blocker item).",
        status: ParityStatus::Partial,
        next_step: "Needs physical DLNA/Chromecast/FCast receivers \
                    to claim parity; CI cannot prove discovery or \
                    playback on a LAN.",
    },
    ParityItem {
        area: "Innertube and SABR data path",
        electron: "Renderer youtubei.js with PO token generation in \
                   an isolated partition (poTokenGenerator.js).",
        shell_rust: "innertube_fetch/client-version commands and a \
                     page-load injection; SABR init/index/ranges/\
                     segments in opentubex-net. PO remint timers \
                     landed at 2a1bb36 (po_token.rs arm_remint/\
                     remint_retry, wake loop remints before expiry \
                     with capped retries), but a real mint is still \
                     not proven in the shell and there is no \
                     isolated partition.",
        status: ParityStatus::Partial,
        next_step: "P1: real mint + playback proof needs the browser gate and \
                    a desktop build; do not claim SABR parity from \
                    segment unit tests alone.",
    },
    ParityItem {
        area: "External routes (Twitch and friends)",
        electron: "External platform routes browse and play media \
                   from other platforms in the renderer.",
        shell_rust: "Routes landed at 2a1bb36: external_view in \
                     opentubex-web app.rs fetches channel/playlist/\
                     category/search through external_fetch and \
                     screens/external.rs renders them, but the \
                     media route renders ExternalMediaScreen plus \
                     a not-wired playback notice (app.rs \
                     external_view).",
        status: ParityStatus::Partial,
        next_step: "P0: wire external media playback (shell-owned \
                    player or bridge) or the routes are browse-only.",
    },
    ParityItem {
        area: "RSS conditional refresh",
        electron: "Subscription RSS feeds refresh with conditional \
                   requests so unchanged feeds cost no body.",
        shell_rust: "Validators landed at 2a1bb36 in opentubex-net \
                     rss.rs (ETag/Last-Modified captured, \
                     If-None-Match/If-Modified-Since sent, 304 \
                     classified, stale validators cleared), but \
                     refresh_rss_feed has no caller outside rss.rs \
                     in the web or shell crates.",
        status: ParityStatus::CoreOnly,
        next_step: "P1: call refresh_rss_feed from the subscription \
                    refresh flow and persist validators per feed; \
                    until then ETag support changes no traffic.",
    },
    ParityItem {
        area: "Player presentation state",
        electron: "Theatre/fullscreen/PiP/miniplayer layouts with \
                   defaultViewingMode applied on first load.",
        shell_rust: "State machine landed at 2a1bb36 in \
                     opentubex-web player.rs (enter/leave_\
                     presentation remember the inline return \
                     layout, apply_default_viewing_mode arms \
                     transient layouts for first load). Native \
                     fullscreen/PiP requests from the host are not \
                     proven in a real browser or desktop build.",
        status: ParityStatus::Partial,
        next_step: "Prove theatre/fullscreen/PiP transitions in \
                    the browser gate and a desktop build; the \
                    state machine alone is not presentation parity.",
    },
];

/// The biggest remaining gaps at HEAD `2a1bb36`, ranked. Each entry
/// is (priority, area in `PARITY_AUDIT`, file evidence). Closed at
/// this HEAD and therefore absent: registering the power-save /
/// background-refresh / cancel-closing commands (lib.rs), external
/// route fetching/rendering (app.rs `external_view`), PO remint
/// timers (po_token.rs), RSS ETag validators (rss.rs), and the
/// presentation state machine (player.rs). What is left of each is
/// the caller/proof gap named below, not the mechanism.
pub const NEXT_GAPS: &[(&str, &str, &str)] = &[
    ("P0", "Power save blocker",
     "Registered in rust/shell/src/lib.rs generate_handler! but no invoke in rust/crates/opentubex-web/src; playback never holds the inhibitor in rust/shell/src/tray.rs."),
    ("P0", "External routes (Twitch and friends)",
     "rust/crates/opentubex-web/src/app.rs external_view: media route says playback is not wired in this build yet."),
    ("P0", "Deep links (opentubex://)",
     "Scheme declared in rust/shell/tauri.conf.json plugins.deep-link, but no tauri-plugin-deep-link in rust/shell/Cargo.toml and lib.rs initializes only tauri_plugin_notification; OS delivery unproven."),
    ("P1", "Session, permissions, proxy, and request hooks",
     "tray.rs ProxySettings/configure_proxy/session_proxy_url and proxy_enable/disable/state exist, but lib.rs never reads the stored proxy settings at startup, open_app_window passes no proxy_url, and `main` comes from tauri.conf.json, so no window gets the proxy; main_window_proxy_plan in parity_audit.rs is the startup decision lib.rs must wire."),
    ("P1", "Context menu",
     "No desktop context-menu handling in rust/shell/src; Electron src/main/contextMenu.js is 946 lines."),
    ("P1", "RSS conditional refresh",
     "refresh_rss_feed in rust/crates/opentubex-net/src/rss.rs has no caller in opentubex-web or the shell."),
    ("P1", "Innertube and SABR data path",
     "Remint timers in rust/shell/src/po_token.rs, but no proven real mint or SABR playback in a desktop build."),
    ("P1", "Tabs and windows",
     "No incognito window, closed-window restore, previews, multi-select, or tab sync in rust/shell/src."),
];

/// What a launch or second-instance handoff should do, mirroring the
/// `second-instance` handler in `src/main/index.js`. The quitting/
/// relaunch branch and tray show/hide choice stay with the caller,
/// which owns window state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchAction {
    /// No link: bring the existing window forward.
    FocusExisting,
    /// Open the web link in the existing window.
    OpenInExisting(String),
    /// Open the web link in a new window (`--new-window`, or a deep
    /// link while `openDeepLinksInNewWindow` is on).
    OpenInNewWindow(String),
    /// `--new-window` without a link.
    NewWindow,
}

/// Classifies launch arguments (without the program name, matching
/// what the shell's single-instance handoff forwards). Only http(s)
/// web links survive normalization, so internal routes and flags
/// other than `--new-window` never open anything, as in Electron.
pub fn classify_launch_args(args: &[String], open_deep_links_in_new_window: bool) -> LaunchAction {
    // Core get_link_url skips argv[0] like the JS original.
    let argv: Vec<Option<&str>> = std::iter::once(None)
        .chain(args.iter().map(|arg| Some(arg.as_str())))
        .collect();
    let link = get_link_url(&argv);
    let new_window = args.iter().any(|arg| arg == "--new-window");
    match (new_window, link) {
        (true, Some(url)) => LaunchAction::OpenInNewWindow(url),
        (true, None) => LaunchAction::NewWindow,
        (false, Some(url)) if open_deep_links_in_new_window => LaunchAction::OpenInNewWindow(url),
        (false, Some(url)) => LaunchAction::OpenInExisting(url),
        (false, None) => LaunchAction::FocusExisting,
    }
}

/// Converts a portable shortcut (`ctrl+shift+T`, as stored in the
/// keyboardShortcuts setting) to a Tauri/muda menu accelerator.
/// Returns `None` for empty and range shortcuts (via core's Electron
/// conversion) and for keys muda's parser does not name, so a menu
/// item ends up without an accelerator instead of failing to build.
pub fn tauri_accelerator(shortcut: &str) -> Option<String> {
    let electron = get_electron_accelerator(shortcut)?;
    let mut parts: Vec<&str> = electron.split('+').collect();
    let key = parts.pop()?;
    // Electron spells the plus key "Plus"; muda wants the literal.
    let key = if key == "Plus" { "+" } else { key };
    if !is_muda_key(key) {
        return None;
    }
    let mut accelerator = parts.join("+");
    if !accelerator.is_empty() {
        accelerator.push('+');
    }
    accelerator.push_str(key);
    Some(accelerator)
}

/// Whether muda's accelerator parser names this key: single letters
/// and digits, the punctuation it lists, and the named keys the
/// default shortcuts use. Anything else (for example `?`, which is
/// shift+slash on most layouts) is rejected rather than guessed.
fn is_muda_key(key: &str) -> bool {
    if key.len() == 1 {
        let byte = key.as_bytes()[0];
        return byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'+' | b'-' | b',' | b'.' | b'/' | b';' | b'\'' | b'[' | b']' | b'\\' | b'`' | b'='
            );
    }
    matches!(
        key.to_ascii_uppercase().as_str(),
        "TAB"
            | "ENTER"
            | "SPACE"
            | "ESCAPE"
            | "ESC"
            | "BACKSPACE"
            | "DELETE"
            | "HOME"
            | "END"
            | "PAGEUP"
            | "PAGEDOWN"
            | "LEFT"
            | "RIGHT"
            | "UP"
            | "DOWN"
            | "ARROWLEFT"
            | "ARROWRIGHT"
            | "ARROWUP"
            | "ARROWDOWN"
            | "COMMA"
            | "PERIOD"
            | "MINUS"
            | "SLASH"
            | "SEMICOLON"
            | "QUOTE"
            | "BRACKETLEFT"
            | "BRACKETRIGHT"
            | "BACKSLASH"
            | "BACKQUOTE"
            | "EQUAL"
    ) || (key.len() >= 2
        && key.as_bytes()[0].eq_ignore_ascii_case(&b'F')
        && key[1..].parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)))
}

/// One application-menu entry, as data for the wiring batch. `id` is
/// the stable event id, `label_key` the locale key Electron passes to
/// its translator, and `shortcut_path` the keyboardShortcuts setting
/// path whose configured value becomes the accelerator, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItemSpec {
    pub submenu: &'static str,
    pub id: &'static str,
    pub label_key: &'static str,
    pub shortcut_path: Option<&'static str>,
}

/// The Electron application menu (`setMenu` in `src/main/index.js`),
/// flattened. Separators, the macOS app menu, role items
/// (cut/copy/paste/quit and friends), the conditional Trending/Most
/// Popular entries, and hidden duplicate accelerators (reload alt,
/// macOS history alt) are wiring details the builder adds around
/// these entries; every action Electron exposes is listed once.
pub fn menu_spec() -> &'static [MenuItemSpec] {
    use MenuItemSpec as Item;
    &[
        Item {
            submenu: "File",
            id: "new-window",
            label_key: "New Window",
            shortcut_path: Some("APP.GENERAL.NEW_WINDOW"),
        },
        Item {
            submenu: "File",
            id: "reopen-closed-window",
            label_key: "App Menu.Reopen Closed Window",
            shortcut_path: Some("APP.GENERAL.RESTORE_CLOSED_WINDOW"),
        },
        Item {
            submenu: "File",
            id: "preferences",
            label_key: "Preferences",
            shortcut_path: Some("APP.GENERAL.NAVIGATE_TO_SETTINGS"),
        },
        Item {
            submenu: "View",
            id: "toggle-devtools",
            label_key: "Toggle Developer Tools",
            shortcut_path: Some("APP.GENERAL.TOGGLE_DEVTOOLS"),
        },
        Item {
            submenu: "View",
            id: "inspect-element",
            label_key: "App Menu.Enter Inspect Element Mode",
            shortcut_path: None,
        },
        Item {
            submenu: "View",
            id: "gpu-internals",
            label_key: "App Menu.GPU Internals",
            shortcut_path: None,
        },
        Item {
            submenu: "View",
            id: "zoom-reset",
            label_key: "Actual size",
            shortcut_path: Some("APP.GENERAL.RESET_ZOOM"),
        },
        Item {
            submenu: "View",
            id: "zoom-in",
            label_key: "Zoom in",
            shortcut_path: Some("APP.GENERAL.ZOOM_IN"),
        },
        Item {
            submenu: "View",
            id: "zoom-out",
            label_key: "Zoom out",
            shortcut_path: Some("APP.GENERAL.ZOOM_OUT"),
        },
        Item {
            submenu: "View",
            id: "toggle-fullscreen",
            label_key: "Toggle fullscreen",
            shortcut_path: Some("APP.GENERAL.FULLSCREEN"),
        },
        Item {
            submenu: "View",
            id: "history-back",
            label_key: "Back",
            shortcut_path: Some("APP.GENERAL.HISTORY_BACKWARD"),
        },
        Item {
            submenu: "View",
            id: "history-forward",
            label_key: "Forward",
            shortcut_path: Some("APP.GENERAL.HISTORY_FORWARD"),
        },
        Item {
            submenu: "Navigate",
            id: "navigate-home",
            label_key: "Home Page.Home",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-subscriptions",
            label_key: "Subscriptions.Subscriptions",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-channels",
            label_key: "Channels.Channels",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-trending",
            label_key: "Trending.Trending",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-popular",
            label_key: "Most Popular",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-playlists",
            label_key: "Playlists",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-downloads",
            label_key: "Settings.Download Settings.Download Settings",
            shortcut_path: Some("APP.GENERAL.NAVIGATE_TO_DOWNLOADS"),
        },
        Item {
            submenu: "Navigate",
            id: "navigate-history",
            label_key: "History.History",
            shortcut_path: Some("APP.GENERAL.NAVIGATE_TO_HISTORY"),
        },
        Item {
            submenu: "Navigate",
            id: "profile-manager",
            label_key: "Profile.Profile Manager",
            shortcut_path: None,
        },
        Item {
            submenu: "Tabs",
            id: "new-tab",
            label_key: "New Tab",
            shortcut_path: Some("APP.GENERAL.NEW_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "new-incognito-tab",
            label_key: "New Incognito Tab",
            shortcut_path: Some("APP.GENERAL.NEW_INCOGNITO_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "close-tab",
            label_key: "Close Tab",
            shortcut_path: Some("APP.GENERAL.CLOSE_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "reload-tab",
            label_key: "Context Menu.Reload Tab",
            shortcut_path: Some("APP.GENERAL.RELOAD_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "reopen-closed-tab",
            label_key: "Context Menu.Reopen Closed Tab",
            shortcut_path: Some("APP.GENERAL.RESTORE_CLOSED_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "next-tab",
            label_key: "App Menu.Next Tab",
            shortcut_path: Some("APP.GENERAL.NEXT_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "previous-tab",
            label_key: "App Menu.Previous Tab",
            shortcut_path: Some("APP.GENERAL.PREV_TAB"),
        },
        Item {
            submenu: "Window",
            id: "minimize",
            label_key: "Minimize",
            shortcut_path: Some("APP.GENERAL.MINIMIZE_WINDOW"),
        },
        Item {
            submenu: "Window",
            id: "close-window",
            label_key: "Close Window Confirmation.Close Window",
            shortcut_path: Some("APP.GENERAL.CLOSE_WINDOW"),
        },
    ]
}

/// The tab index a Next/Previous Tab menu action activates, wrapping
/// at both ends like the Electron menu handlers. `None` when there is
/// nothing to switch to (fewer than two tabs, or a stale active index).
pub fn cycled_tab_index(active: usize, tab_count: usize, forward: bool) -> Option<usize> {
    if tab_count < 2 || active >= tab_count {
        return None;
    }
    Some(if forward {
        (active + 1) % tab_count
    } else {
        (active + tab_count - 1) % tab_count
    })
}

/// Which Electron custom scheme a URL belongs to, for the protocol
/// wiring decision. Anything else is not the shell's to serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomScheme {
    /// `app://bundle/…` renderer files; Tauri asset serving covers it.
    AppBundle,
    /// `downloadmedia://…` streaming downloads.
    DownloadMedia,
    /// `imagecache://…` cached images.
    ImageCache,
}

pub fn custom_scheme(url: &str) -> Option<CustomScheme> {
    let (scheme, _) = url.split_once("://")?;
    match scheme.to_ascii_lowercase().as_str() {
        "app" => Some(CustomScheme::AppBundle),
        "downloadmedia" => Some(CustomScheme::DownloadMedia),
        "imagecache" => Some(CustomScheme::ImageCache),
        _ => None,
    }
}

/// Where the `main` window comes from, which decides whether a
/// startup proxy can reach it at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainWindowOrigin {
    /// Declared in `tauri.conf.json`: Tauri creates it before
    /// `setup`, with at most a static `proxyUrl` from the config
    /// file, never the user's stored setting.
    Config,
    /// Built by `lib.rs` in `setup` with `WebviewWindowBuilder`,
    /// so `proxy_url` can be set from the stored setting.
    Builder,
}

/// What applying the stored proxy setting to `main` at startup
/// should do. `Blocked` is an error to surface, never a silent
/// direct connection: a user who turned a proxy on must not
/// leak traffic around it because the shell could not apply it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MainProxyPlan {
    /// Proxy off: Electron's `disable-proxy` system mode. The
    /// config-created `main` is fine as it is.
    System,
    /// Build `main` in `setup` and pass this normalized URL to
    /// `WebviewWindowBuilder::proxy_url`.
    ApplyAtCreation(String),
    /// The setting cannot be honored for `main`; the reason
    /// names what lib.rs/Cargo.toml must change, or what is
    /// invalid in the setting itself.
    Blocked(String),
}

/// Validates one proxy URL the way Tauri's `proxy_url` accepts
/// it (Context7 `/tauri-apps/tauri`, 2026-12-23): `http://` or
/// `socks5://` only, for all network requests of that webview.
/// Electron also allows `https`/`socks4`; those are refused
/// here, matching `ProxySettings::proxy_url` in tray.rs, which
/// builds this URL from the settings. A host and an explicit
/// port are required (Electron's `buildProxyUrl` always emits
/// both), credentials may ride in the userinfo, and a path,
/// query, or fragment is refused instead of ignored. Returns
/// the URL with scheme and host lowercased and any trailing
/// slash dropped; userinfo case is preserved.
pub fn validate_proxy_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("proxy URL needs a scheme: {url:?}"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "socks5" {
        return Err(format!(
            "proxy scheme {scheme:?} is not supported by the shell webview \
             (only http and socks5); the proxy was not applied"
        ));
    }
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.is_empty()
        || authority
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '?' | '#'))
    {
        return Err(format!("invalid proxy URL {url:?}"));
    }
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) if !userinfo.is_empty() => (Some(userinfo), host_port),
        Some(_) => return Err(format!("invalid proxy URL {url:?}")),
        None => (None, authority),
    };
    let (host, port) = if let Some(rest) = host_port.strip_prefix('[') {
        let (host, port) = rest
            .split_once("]:")
            .ok_or_else(|| format!("proxy URL needs a host and port: {url:?}"))?;
        (format!("[{host}]"), port)
    } else {
        let (host, port) = host_port
            .rsplit_once(':')
            .ok_or_else(|| format!("proxy URL needs a host and port: {url:?}"))?;
        (host.to_string(), port)
    };
    let host_ok = !host.is_empty()
        && host
            .trim_matches(|c| c == '[' || c == ']')
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    let port_ok = !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port > 0);
    if !host_ok || !port_ok {
        return Err(format!("invalid proxy host or port in {url:?}"));
    }
    let credentials = userinfo.map_or(String::new(), |userinfo| format!("{userinfo}@"));
    Ok(format!(
        "{scheme}://{credentials}{}:{port}",
        host.to_ascii_lowercase()
    ))
}

/// Normalizes a proxy bypass list (Chromium `proxyBypassRules`
/// shape): trims, lowercases, drops a trailing dot and
/// duplicates, and refuses entries that are not a host,
/// `*.host`, `host:port`, or `<local>`. Electron never sets
/// bypass rules (`session.setProxy({ proxyRules })` only, no
/// `proxyBypassRules` in src/main) and Tauri's `proxy_url`
/// takes no bypass list, so today this only proves a list is
/// well-formed before `main_window_proxy_plan` refuses to
/// pretend it can honor one.
pub fn normalize_proxy_bypass(entries: &[&str]) -> Result<Vec<String>, String> {
    let mut bypass: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.trim().to_ascii_lowercase();
        let entry = entry.strip_suffix('.').unwrap_or(&entry).to_string();
        if entry == "<local>" {
            if !bypass.contains(&entry) {
                bypass.push(entry);
            }
            continue;
        }
        let host = entry.strip_prefix("*.").unwrap_or(&entry);
        let (host, port_ok) = match host.rsplit_once(':') {
            Some((host, port)) => (
                host,
                !port.is_empty()
                    && port.bytes().all(|b| b.is_ascii_digit())
                    && port.parse::<u16>().is_ok_and(|port| port > 0),
            ),
            None => (host, true),
        };
        let host_ok = !host.is_empty()
            && host.split('.').all(|label| {
                !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !host_ok || !port_ok {
            return Err(format!("invalid proxy bypass entry {entry:?}"));
        }
        if !bypass.contains(&entry) {
            bypass.push(entry);
        }
    }
    Ok(bypass)
}

/// The startup decision for the stored proxy setting and the
/// `main` window. `proxy_url` is what tray.rs builds from the
/// settings (`configure_proxy`/`session_proxy_url`), `None`
/// when `useProxy` is off. Tauri applies a proxy per webview
/// at creation time only (builder or static config); there is
/// no session-wide retarget like Electron's
/// `session.setProxy` + `closeAllConnections`, and no bypass
/// list. So a config-created `main`, a non-empty bypass list,
/// or macOS without the `macos-proxy` feature each block
/// applying the setting to `main`, honestly, instead of the
/// window quietly going direct. Later windows (tab hosts) can
/// still take the same URL at their own creation.
pub fn main_window_proxy_plan(
    proxy_url: Option<&str>,
    bypass: &[&str],
    main_origin: MainWindowOrigin,
    macos_without_proxy_feature: bool,
) -> MainProxyPlan {
    let Some(proxy_url) = proxy_url.map(str::trim).filter(|url| !url.is_empty()) else {
        return MainProxyPlan::System;
    };
    let proxy_url = match validate_proxy_url(proxy_url) {
        Ok(url) => url,
        Err(reason) => return MainProxyPlan::Blocked(reason),
    };
    match normalize_proxy_bypass(bypass) {
        Ok(entries) if entries.is_empty() => {}
        Ok(entries) => {
            return MainProxyPlan::Blocked(format!(
                "proxy bypass list {entries:?} cannot be honored: Tauri's \
                 proxy_url takes one URL and no bypass rules, and Electron \
                 sets none either"
            ));
        }
        Err(reason) => return MainProxyPlan::Blocked(reason),
    }
    if macos_without_proxy_feature {
        return MainProxyPlan::Blocked(
            "proxy on macOS needs Tauri's macos-proxy feature (macOS 14+), \
             which rust/shell/Cargo.toml does not enable"
                .to_string(),
        );
    }
    if main_origin == MainWindowOrigin::Config {
        return MainProxyPlan::Blocked(
            "main window is created from tauri.conf.json before setup, so the \
             stored proxy setting cannot reach it; lib.rs must build main \
             itself with WebviewWindowBuilder::proxy_url"
                .to_string(),
        );
    }
    MainProxyPlan::ApplyAtCreation(proxy_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn audit_covers_every_briefed_area() {
        for area in [
            "Tabs and windows",
            "Application menu",
            "Global shortcuts",
            "Power save blocker",
            "Custom protocol handlers",
            "Deep links (opentubex://)",
        ] {
            assert!(
                PARITY_AUDIT.iter().any(|item| item.area == area),
                "missing audit area {area}"
            );
        }
        // The honest headline: notifications are wired, the tray is
        // partial, and global shortcuts are absent in Electron too.
        let status = |area: &str| {
            PARITY_AUDIT
                .iter()
                .find(|item| item.area == area)
                .unwrap_or_else(|| panic!("{area} audited"))
                .status
        };
        assert_eq!(status("System notifications"), ParityStatus::Wired);
        assert_eq!(
            status("Tray, dock, and taskbar media controls"),
            ParityStatus::Partial
        );
        let global = PARITY_AUDIT
            .iter()
            .find(|item| item.area == "Global shortcuts")
            .expect("global shortcuts audited");
        assert_eq!(global.status, ParityStatus::NotApplicable);
    }

    #[test]
    fn next_gaps_rank_real_areas_and_closed_work_is_gone() {
        for (priority, area, evidence) in NEXT_GAPS {
            assert!(matches!(*priority, "P0" | "P1"), "{area} priority");
            assert!(
                PARITY_AUDIT.iter().any(|item| item.area == *area),
                "NEXT_GAPS area {area} not audited"
            );
            assert!(!evidence.is_empty(), "{area} needs file evidence");
        }
        assert_eq!(NEXT_GAPS[0].0, "P0");
        // Registration landed at 2a1bb36; the audit must not still
        // claim the commands are unregistered.
        for item in PARITY_AUDIT {
            assert!(
                !item.shell_rust.contains("not yet registered")
                    && !item.shell_rust.contains("not yet in lib.rs"),
                "{} still claims unregistered commands",
                item.area
            );
        }
    }

    #[test]
    fn launch_args_mirror_second_instance() {
        assert_eq!(
            classify_launch_args(&[], false),
            LaunchAction::FocusExisting
        );
        assert_eq!(
            classify_launch_args(&args(&["--new-window"]), false),
            LaunchAction::NewWindow
        );
        let link = "opentubex://https://www.youtube.com/watch?v=abc";
        assert_eq!(
            classify_launch_args(&args(&[link]), false),
            LaunchAction::OpenInExisting("https://www.youtube.com/watch?v=abc".into())
        );
        assert_eq!(
            classify_launch_args(&args(&[link]), true),
            LaunchAction::OpenInNewWindow("https://www.youtube.com/watch?v=abc".into())
        );
        assert_eq!(
            classify_launch_args(&args(&["--new-window", link]), false),
            LaunchAction::OpenInNewWindow("https://www.youtube.com/watch?v=abc".into())
        );
        // Internal routes and unknown schemes never open, as in Electron.
        assert_eq!(
            classify_launch_args(&args(&["opentubex://watch?v=abc"]), true),
            LaunchAction::FocusExisting
        );
        assert_eq!(
            classify_launch_args(&args(&["file:///etc/passwd"]), false),
            LaunchAction::FocusExisting
        );
        // The last web link wins.
        assert_eq!(
            classify_launch_args(
                &args(&["https://first.example", "freetube://https://second.example"]),
                false
            ),
            LaunchAction::OpenInExisting("https://second.example".into())
        );
    }

    #[test]
    fn accelerators_convert_to_muda_spelling() {
        assert_eq!(tauri_accelerator("ctrl+T").as_deref(), Some("CmdOrCtrl+T"));
        assert_eq!(
            tauri_accelerator("ctrl+shift+T").as_deref(),
            Some("CmdOrCtrl+Shift+T")
        );
        assert_eq!(
            tauri_accelerator("control+tab").as_deref(),
            Some("Ctrl+tab")
        );
        assert_eq!(
            tauri_accelerator("control+shift+tab").as_deref(),
            Some("Ctrl+Shift+tab")
        );
        assert_eq!(
            tauri_accelerator("alt+arrowleft").as_deref(),
            Some("Alt+Left")
        );
        assert_eq!(tauri_accelerator("cmd+[").as_deref(), Some("Cmd+["));
        assert_eq!(tauri_accelerator("ctrl+,").as_deref(), Some("CmdOrCtrl+,"));
        assert_eq!(
            tauri_accelerator("ctrl+plus").as_deref(),
            Some("CmdOrCtrl++")
        );
        assert_eq!(tauri_accelerator("ctrl+-").as_deref(), Some("CmdOrCtrl+-"));
        assert_eq!(tauri_accelerator("f11").as_deref(), Some("f11"));
        assert_eq!(tauri_accelerator("ctrl+0").as_deref(), Some("CmdOrCtrl+0"));
        // Empty, range, and unnameable keys get no accelerator.
        assert_eq!(tauri_accelerator(""), None);
        assert_eq!(tauri_accelerator("ctrl+1-9"), None);
        assert_eq!(tauri_accelerator("shift+?"), None);
    }

    #[test]
    fn menu_spec_matches_electron_template() {
        let spec = menu_spec();
        assert_eq!(spec.len(), 30);
        let mut ids: Vec<&str> = spec.iter().map(|item| item.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), spec.len(), "menu ids must be unique");
        for submenu in ["File", "View", "Navigate", "Tabs", "Window"] {
            assert!(spec.iter().any(|item| item.submenu == submenu));
        }
        // Every shortcut path resolves in the default shortcut tree,
        // and every default converts or is a known unnameable key.
        let defaults = opentubex_core::keyboard_shortcuts::default_keyboard_shortcuts();
        for item in spec {
            if let Some(path) = item.shortcut_path {
                let parts: Vec<&str> = path.split('.').collect();
                let value = defaults
                    .get(&parts)
                    .unwrap_or_else(|| panic!("{} shortcut path {path} not in defaults", item.id));
                assert!(
                    tauri_accelerator(value).is_some(),
                    "{} default {value} should convert",
                    item.id
                );
            }
        }
    }

    #[test]
    fn tab_cycling_wraps_like_the_menu() {
        assert_eq!(cycled_tab_index(0, 3, true), Some(1));
        assert_eq!(cycled_tab_index(2, 3, true), Some(0));
        assert_eq!(cycled_tab_index(0, 3, false), Some(2));
        assert_eq!(cycled_tab_index(1, 3, false), Some(0));
        assert_eq!(cycled_tab_index(0, 1, true), None);
        assert_eq!(cycled_tab_index(0, 0, true), None);
        assert_eq!(cycled_tab_index(3, 3, true), None);
    }

    #[test]
    fn custom_schemes_are_allowlisted() {
        assert_eq!(
            custom_scheme("app://bundle/index.html"),
            Some(CustomScheme::AppBundle)
        );
        assert_eq!(
            custom_scheme("downloadmedia://file/1"),
            Some(CustomScheme::DownloadMedia)
        );
        assert_eq!(
            custom_scheme("imagecache://https%3A%2F%2Fexample.com%2Fa.jpg"),
            Some(CustomScheme::ImageCache)
        );
        assert_eq!(custom_scheme("https://example.com"), None);
        assert_eq!(custom_scheme("opentubex://https://example.com"), None);
        assert_eq!(custom_scheme("app:bundle"), None);
    }

    #[test]
    fn proxy_url_validation_matches_tauri() {
        assert_eq!(
            validate_proxy_url("socks5://127.0.0.1:9050").as_deref(),
            Ok("socks5://127.0.0.1:9050")
        );
        // Scheme/host lowercased, trailing slash dropped,
        // credentials keep their case.
        assert_eq!(
            validate_proxy_url(" HTTP://User:Pass@Proxy.Example.COM:8080/ ").as_deref(),
            Ok("http://User:Pass@proxy.example.com:8080")
        );
        assert_eq!(
            validate_proxy_url("socks5://[::1]:9050").as_deref(),
            Ok("socks5://[::1]:9050")
        );
        // Electron allows these; Tauri's proxy_url does not.
        for url in [
            "https://127.0.0.1:8080",
            "socks4://127.0.0.1:1080",
            "127.0.0.1:9050",
            "socks5://127.0.0.1",
            "socks5://127.0.0.1:0",
            "socks5://127.0.0.1:99999",
            "socks5://:9050",
            "socks5://127.0.0.1:9050/path",
            "socks5://127.0.0.1:9050?x=1",
            "socks5://user@:9050",
        ] {
            assert!(validate_proxy_url(url).is_err(), "{url} must be refused");
        }
    }

    #[test]
    fn proxy_bypass_normalizes_and_refuses_garbage() {
        assert_eq!(
            normalize_proxy_bypass(&[" LocalHost ", "*.Example.com.", "localhost", "<local>"]),
            Ok(vec![
                "localhost".to_string(),
                "*.example.com".to_string(),
                "<local>".to_string()
            ])
        );
        assert_eq!(normalize_proxy_bypass(&[]), Ok(vec![]));
        for entry in [
            "",
            "*",
            "*.",
            "https://example.com",
            "exa mple.com",
            "host:0",
        ] {
            assert!(
                normalize_proxy_bypass(&[entry]).is_err(),
                "{entry:?} must be refused"
            );
        }
    }

    #[test]
    fn main_proxy_plan_is_honest_about_tauri_limits() {
        use MainProxyPlan::{ApplyAtCreation, Blocked, System};
        // Off is system mode, whatever the window origin, and a
        // bypass list means nothing without a proxy.
        assert_eq!(
            main_window_proxy_plan(None, &["garbage entry"], MainWindowOrigin::Config, true),
            System
        );
        assert_eq!(
            main_window_proxy_plan(Some("  "), &[], MainWindowOrigin::Builder, false),
            System
        );
        // The one applicable shape: builder-created main.
        assert_eq!(
            main_window_proxy_plan(
                Some("socks5://127.0.0.1:9050"),
                &[],
                MainWindowOrigin::Builder,
                false
            ),
            ApplyAtCreation("socks5://127.0.0.1:9050".to_string())
        );
        // Config-created main can never receive the setting.
        let plan = main_window_proxy_plan(
            Some("socks5://127.0.0.1:9050"),
            &[],
            MainWindowOrigin::Config,
            false,
        );
        assert!(
            matches!(&plan, Blocked(reason) if reason.contains("tauri.conf.json")),
            "{plan:?}"
        );
        // No bypass support, no macOS feature, invalid URL:
        // blocked with the reason, never silently direct.
        for (url, bypass, macos, needle) in [
            (
                "socks5://127.0.0.1:9050",
                &["localhost"][..],
                false,
                "bypass",
            ),
            ("socks5://127.0.0.1:9050", &[][..], true, "macos-proxy"),
            (
                "https://127.0.0.1:8080",
                &[][..],
                false,
                "only http and socks5",
            ),
        ] {
            let plan = main_window_proxy_plan(Some(url), bypass, MainWindowOrigin::Builder, macos);
            assert!(
                matches!(&plan, Blocked(reason) if reason.contains(needle)),
                "{url}: {plan:?}"
            );
        }
    }
}
