//! Pure rules of `src/main/tray.js`: tray icon validation and
//! conversion, when the tray exists, window hide/show decisions,
//! and the tray menu's shape.
//!
//! Caller boundary: Electron `Tray`, `Menu`, `nativeImage`, and
//! `BrowserWindow`, file writes for the icon cache, IPC, timers,
//! and translation stay with the caller; this module decides what
//! the JavaScript would accept, show, hide, or put in the menu.
//! Preserved quirks: the tray also stays while subscriptions
//! refresh in the background, hidden windows are restored before
//! the tray is removed, macOS gets its menu on right click only,
//! and Linux restores a minimized window before hiding it after a
//! short delay to avoid Electron's stuck minimized state.

/// macOS status items draw at point size; supply 1x and 2x
/// representations at the standard menu bar height.
pub const MAC_TRAY_ICON_HEIGHT: u32 = 18;
pub const MAC_TRAY_ICON_SCALE_FACTORS: [u32; 2] = [1, 2];
/// Selectable tray icons and the default logo are this square size.
pub const TRAY_ICON_SIZE: u32 = 64;
/// Longest accepted icon data URL.
pub const MAX_ICON_DATA_URL_LENGTH: usize = 65_536;
pub const ICON_DATA_URL_PREFIX: &str = "data:image/png;base64,";
pub const TRAY_TOOLTIP: &str = "OpenTubeX";
/// Delay before hiding a minimized window on Linux.
pub const LINUX_MINIMIZE_HIDE_DELAY_MS: u64 = 100;

pub const ICON_CACHE_FILE: &str = "tray-icon.png";
/// The suffix also makes macOS load the cached monochrome icon as
/// a template image.
pub const MONOCHROME_ICON_CACHE_FILE: &str = "tray-iconTemplate.png";

/// Cache file for the selected icon, and the other one to remove.
pub fn icon_cache_files(monochrome: bool) -> (&'static str, &'static str) {
    if monochrome {
        (MONOCHROME_ICON_CACHE_FILE, ICON_CACHE_FILE)
    } else {
        (ICON_CACHE_FILE, MONOCHROME_ICON_CACHE_FILE)
    }
}

/// Monochrome tray icons arrive as a black glyph. Bitmaps use
/// premultiplied alpha, so white keeps each pixel's alpha in its
/// color channels: every channel of a pixel becomes its alpha.
pub fn white_tray_bitmap(bitmap: &mut [u8]) {
    for pixel in bitmap.chunks_exact_mut(4) {
        let alpha = pixel[3];
        pixel[0] = alpha;
        pixel[1] = alpha;
        pixel[2] = alpha;
    }
}

/// Whether a `SET_TRAY_ICON` payload is accepted: from a tab's web
/// contents, a null or bounded PNG data URL, a boolean monochrome
/// flag, and a decoded image of exactly the tray size.
pub fn icon_payload_accepted(
    from_tab: bool,
    data_url: Option<&str>,
    monochrome_is_boolean: bool,
    decoded: Option<(u32, u32)>,
) -> bool {
    if !from_tab || !monochrome_is_boolean {
        return false;
    }
    match data_url {
        None => true,
        Some(url) => {
            url.len() <= MAX_ICON_DATA_URL_LENGTH
                && url.starts_with(ICON_DATA_URL_PREFIX)
                && decoded == Some((TRAY_ICON_SIZE, TRAY_ICON_SIZE))
        }
    }
}

/// The stored monochrome flag: only a chosen icon can be one.
pub fn stored_monochrome(has_icon: bool, monochrome: bool) -> bool {
    has_icon && monochrome
}

/// The color scheme watcher runs only for a monochrome icon off
/// macOS, where template images recolor themselves.
pub fn watches_color_scheme(monochrome: bool, platform: &str) -> bool {
    monochrome && platform != "darwin"
}

/// Which image the tray shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayImage {
    /// Selected icon at macOS menu bar height, template if monochrome.
    MacSelected {
        template: bool,
    },
    /// Selected monochrome icon whitened for a dark tray.
    WhiteSelected,
    Selected,
    /// Default logo at macOS menu bar height.
    MacDefault,
    /// Default logo resized to the tray size.
    DefaultResized,
}

pub fn tray_image(
    has_selected: bool,
    platform: &str,
    monochrome: bool,
    tray_dark: bool,
) -> TrayImage {
    if has_selected {
        if platform == "darwin" {
            TrayImage::MacSelected {
                template: monochrome,
            }
        } else if monochrome && tray_dark {
            TrayImage::WhiteSelected
        } else {
            TrayImage::Selected
        }
    } else if platform == "darwin" {
        TrayImage::MacDefault
    } else {
        TrayImage::DefaultResized
    }
}

/// The tray exists while the user enables it or subscriptions
/// refresh in the background, so the app can be reopened.
pub fn tray_enabled(use_tray_icon: bool, refreshing_in_background: bool) -> bool {
    use_tray_icon || refreshing_in_background
}

/// Defaults before preferences configure the tray.
pub const DEFAULT_USE_TRAY_ICON: bool = true;
pub const DEFAULT_HIDE_ON_CLOSE: bool = false;
pub const DEFAULT_HIDE_ON_MINIMIZE: bool = false;
pub const DEFAULT_TRAY_DARK: bool = true;

/// Preferences applied only for keys present in the payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayPreferences {
    pub use_tray_icon: bool,
    pub hide_on_close: bool,
    pub hide_on_minimize: bool,
}

impl TrayPreferences {
    pub fn configure(
        mut self,
        use_tray_icon: Option<bool>,
        hide_on_close: Option<bool>,
        hide_on_minimize: Option<bool>,
    ) -> TrayPreferences {
        if let Some(value) = use_tray_icon {
            self.use_tray_icon = value;
        }
        if let Some(value) = hide_on_close {
            self.hide_on_close = value;
        }
        if let Some(value) = hide_on_minimize {
            self.hide_on_minimize = value;
        }
        self
    }
}

/// A window as the tray sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayWindow {
    pub id: u64,
    pub visible: bool,
    pub minimized: bool,
    pub destroyed: bool,
    pub hidden: bool,
}

impl TrayWindow {
    pub fn is_shown(self) -> bool {
        self.visible && !self.minimized && !self.hidden
    }
}

/// Hiding a window to the tray is refused while disabled,
/// quitting, or destroyed.
pub fn can_hide_window(enabled: bool, quitting: bool, window: TrayWindow) -> bool {
    enabled && !quitting && !window.destroyed
}

/// What a tray click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayClick {
    CreateWindow,
    HideWindow,
    ShowWindow,
}

/// The click targets the main window, or the first window when
/// the main one is gone; with no window it creates one.
pub fn tray_click(main: Option<TrayWindow>, first: Option<TrayWindow>) -> TrayClick {
    let window = match main {
        Some(window) if !window.destroyed => Some(window),
        _ => first,
    };
    match window {
        None => TrayClick::CreateWindow,
        Some(window) if window.is_shown() => TrayClick::HideWindow,
        Some(_) => TrayClick::ShowWindow,
    }
}

/// Whether a new window replaces the main one: when there is no
/// usable main window or it is hidden in the tray.
pub fn new_window_replaces_main(main: Option<TrayWindow>) -> bool {
    match main {
        None => true,
        Some(window) => window.destroyed || window.hidden,
    }
}

/// The menu label for a window: its title without the invisible
/// tab marker suffix and the app name suffix.
pub fn window_menu_label(title: &str) -> &str {
    let without_marker = strip_invisible_marker(title);
    without_marker
        .strip_suffix(" - OpenTubeX")
        .unwrap_or(without_marker)
}

fn strip_invisible_marker(title: &str) -> &str {
    // /\u2063[\u200b\u200c]+$/ : word joiner, then zero-width chars.
    let mut end = title.len();
    let mut stripped = false;
    while let Some(ch) = title[..end].chars().next_back() {
        if ch == '\u{200b}' || ch == '\u{200c}' {
            end -= ch.len_utf8();
            stripped = true;
        } else {
            break;
        }
    }
    if stripped && title[..end].ends_with('\u{2063}') {
        &title[..end - '\u{2063}'.len_utf8()]
    } else {
        title
    }
}

/// Menu entries beyond the per-window submenus and media items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayMenuShape {
    pub show_all_windows: bool,
    pub hide_all_windows: bool,
}

pub fn tray_menu_shape(windows: &[TrayWindow]) -> TrayMenuShape {
    TrayMenuShape {
        show_all_windows: windows.iter().any(|window| !window.is_shown()),
        hide_all_windows: windows.iter().any(|window| window.is_shown()),
    }
}

/// The per-window submenu action for a window's state.
pub fn window_toggle_label_key(window: TrayWindow) -> &'static str {
    if window.is_shown() {
        "Video.Player.Hide"
    } else {
        "Video.Player.Show"
    }
}

pub fn window_toggle_icon(window: TrayWindow) -> &'static str {
    if window.is_shown() {
        "eye-slash"
    } else {
        "eye"
    }
}

pub const WINDOW_MENU_ICON: &str = "display";
pub const CLOSE_ICON: &str = "xmark";
pub const NEW_WINDOW_ICON: &str = "clone";
pub const SHOW_ALL_ICON: &str = "eye";
pub const HIDE_ALL_ICON: &str = "eye-slash";
pub const QUIT_ICON: &str = "power-off";
pub const SHOW_ALL_LABEL_KEY: &str = "Tray.Show All Windows";
pub const HIDE_ALL_LABEL_KEY: &str = "Tray.Hide All Windows";
pub const CLOSE_LABEL_KEY: &str = "Close";
pub const QUIT_LABEL_KEY: &str = "Quit";

/// macOS opens an attached context menu on left click, so the
/// menu is attached only elsewhere and shown on right click there.
pub fn attaches_context_menu(platform: &str) -> bool {
    platform != "darwin"
}

pub fn ignores_double_click(platform: &str) -> bool {
    platform == "darwin"
}

/// A menu refresh is skipped when the signature (icon pack plus
/// template) is unchanged, so an open menu is not interrupted.
pub fn menu_refresh_needed(signature: &str, previous: Option<&str>) -> bool {
    previous != Some(signature)
}

/// What minimizing a window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinimizeAction {
    Nothing,
    HideNow,
    /// Restore, then hide after the delay (Linux).
    RestoreThenHideDelayed,
}

pub fn minimize_action(
    minimize_supported: bool,
    hide_on_minimize: bool,
    enabled: bool,
    quitting: bool,
    window: TrayWindow,
    already_scheduled: bool,
    platform: &str,
) -> MinimizeAction {
    if !minimize_supported
        || !hide_on_minimize
        || !enabled
        || quitting
        || window.destroyed
        || window.hidden
        || already_scheduled
    {
        MinimizeAction::Nothing
    } else if platform == "linux" {
        MinimizeAction::RestoreThenHideDelayed
    } else {
        MinimizeAction::HideNow
    }
}

/// Hiding a closed window instead: refused while quitting,
/// disabled, closing from the tray, or without tabs. An explicit
/// tray Close or closing the last tab still closes it.
pub fn hide_on_close(
    quitting: bool,
    hide_on_close: bool,
    enabled: bool,
    closing_from_tray: bool,
    has_tabs: bool,
) -> bool {
    !quitting && hide_on_close && enabled && !closing_from_tray && has_tabs
}

/// Whether new windows open as if from the tray, restoring their
/// maximized state.
pub fn shows_new_windows_from_tray(
    minimize_supported: bool,
    hide_on_minimize: bool,
    hidden_count: usize,
) -> bool {
    minimize_supported && hide_on_minimize && hidden_count > 0
}

/// The tray is destroyed only while it exists and is disabled;
/// hidden windows are restored first by the caller.
pub fn tray_destroyed(has_tray: bool, enabled: bool) -> bool {
    has_tray && !enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, visible: bool, minimized: bool, hidden: bool) -> TrayWindow {
        TrayWindow {
            id,
            visible,
            minimized,
            destroyed: false,
            hidden,
        }
    }

    #[test]
    fn white_bitmap_keeps_alpha() {
        let mut bitmap = [10, 20, 30, 40, 0, 0, 0, 255];
        white_tray_bitmap(&mut bitmap);
        assert_eq!(bitmap, [40, 40, 40, 40, 255, 255, 255, 255]);
    }

    #[test]
    fn icon_payload_validation() {
        let url = "data:image/png;base64,AAAA";
        assert!(icon_payload_accepted(true, Some(url), true, Some((64, 64))));
        assert!(icon_payload_accepted(true, None, true, None));
        assert!(!icon_payload_accepted(
            false,
            Some(url),
            true,
            Some((64, 64))
        ));
        assert!(!icon_payload_accepted(
            true,
            Some(url),
            false,
            Some((64, 64))
        ));
        assert!(!icon_payload_accepted(
            true,
            Some(url),
            true,
            Some((32, 64))
        ));
        assert!(!icon_payload_accepted(
            true,
            Some("data:image/jpeg;base64,AA"),
            true,
            Some((64, 64))
        ));
        assert_eq!(icon_cache_files(true).0, "tray-iconTemplate.png");
        assert!(!stored_monochrome(false, true));
    }

    #[test]
    fn tray_image_choice() {
        assert_eq!(
            tray_image(true, "darwin", true, true),
            TrayImage::MacSelected { template: true }
        );
        assert_eq!(
            tray_image(true, "linux", true, true),
            TrayImage::WhiteSelected
        );
        assert_eq!(tray_image(true, "linux", true, false), TrayImage::Selected);
        assert_eq!(
            tray_image(false, "darwin", false, true),
            TrayImage::MacDefault
        );
        assert_eq!(
            tray_image(false, "win32", false, true),
            TrayImage::DefaultResized
        );
        assert!(watches_color_scheme(true, "linux"));
        assert!(!watches_color_scheme(true, "darwin"));
    }

    #[test]
    fn click_and_menu_rules() {
        let shown = window(1, true, false, false);
        let hidden = window(2, false, false, true);
        assert_eq!(tray_click(Some(shown), None), TrayClick::HideWindow);
        assert_eq!(tray_click(Some(hidden), None), TrayClick::ShowWindow);
        assert_eq!(tray_click(None, None), TrayClick::CreateWindow);
        let destroyed = TrayWindow {
            destroyed: true,
            ..shown
        };
        assert_eq!(
            tray_click(Some(destroyed), Some(hidden)),
            TrayClick::ShowWindow
        );
        assert!(new_window_replaces_main(Some(hidden)));
        assert!(!new_window_replaces_main(Some(shown)));
        assert_eq!(
            tray_menu_shape(&[shown, hidden]),
            TrayMenuShape {
                show_all_windows: true,
                hide_all_windows: true
            }
        );
        assert_eq!(window_toggle_label_key(shown), "Video.Player.Hide");
        assert_eq!(window_menu_label("Cats - OpenTubeX"), "Cats");
        assert_eq!(window_menu_label("Cats\u{2063}\u{200b}\u{200c}"), "Cats");
        assert_eq!(window_menu_label("Cats"), "Cats");
    }

    #[test]
    fn hide_decisions() {
        let shown = window(1, true, false, false);
        assert!(tray_enabled(false, true));
        assert!(can_hide_window(true, false, shown));
        assert!(!can_hide_window(true, true, shown));
        assert_eq!(
            minimize_action(true, true, true, false, shown, false, "linux"),
            MinimizeAction::RestoreThenHideDelayed
        );
        assert_eq!(
            minimize_action(true, true, true, false, shown, false, "win32"),
            MinimizeAction::HideNow
        );
        assert_eq!(
            minimize_action(false, true, true, false, shown, false, "linux"),
            MinimizeAction::Nothing
        );
        assert!(hide_on_close(false, true, true, false, true));
        assert!(!hide_on_close(false, true, true, true, true));
        assert!(!hide_on_close(false, true, true, false, false));
        assert!(shows_new_windows_from_tray(true, true, 1));
        assert!(tray_destroyed(true, false) && !tray_destroyed(true, true));
        assert!(!attaches_context_menu("darwin") && attaches_context_menu("linux"));
        assert!(!menu_refresh_needed("sig", Some("sig")));
    }
}
