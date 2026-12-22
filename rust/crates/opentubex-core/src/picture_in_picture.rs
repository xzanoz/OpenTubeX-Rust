//! Pure rules of `src/main/pictureInPicture.js`, which integrates
//! Chromium's video Picture-in-Picture window with the desktop: it
//! reopens where the user left it and shows the app icon.
//!
//! Caller boundary: Electron windows and screen, native module
//! loading, the KWin script, X11 calls, IPC registration, file
//! storage of the bounds, and logging stay with the caller. This
//! module only decides which backend applies on which platform,
//! when IPC listeners are worth registering, and the fallback
//! values the source uses.

/// File under the user data path holding the saved bounds.
pub const BOUNDS_FILE_NAME: &str = "picture-in-picture-bounds.json";
/// Logged when restoring bounds for a shown window fails.
pub const RESTORE_BOUNDS_ERROR: &str = "Failed to restore the Picture-in-Picture bounds";
/// Logged when the native bounds integration cannot load.
pub const LOAD_INTEGRATION_ERROR: &str = "Failed to load the Picture-in-Picture window integration";
/// Logged when the icon integration cannot load.
pub const LOAD_ICON_ERROR: &str = "Failed to load the Picture-in-Picture window icon integration";
/// Raised when Windows refuses the icon.
pub const ICON_REJECTED_ERROR: &str = "Windows did not accept the icon";

/// The desktop platforms the source branches on (`process.platform`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
    MacOs,
    Other,
}

/// How the PiP window's bounds are restored and saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundsBackend {
    /// A KWin script places the window, as Wayland clients cannot
    /// place their own windows.
    KwinScript,
    /// The shared Windows native module.
    WindowsNative,
    /// The macOS native module.
    MacOsNative,
    /// No integration (for example plain Linux without KDE).
    None,
}

/// How the PiP window gets the app icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconBackend {
    WindowsNative,
    /// X11 only: Wayland offers no way to set another client's
    /// icon, and taskbars show the desktop entry's icon there.
    X11,
    None,
}

/// Whether the KWin bounds script is used: Linux under KDE Plasma.
pub fn uses_kwin_bounds(platform: Platform, is_kde_plasma: bool) -> bool {
    platform == Platform::Linux && is_kde_plasma
}

/// The bounds backend: KWin wins outright, otherwise Windows and
/// macOS load their native module and other platforms get none.
pub fn bounds_backend(platform: Platform, is_kde_plasma: bool) -> BoundsBackend {
    if uses_kwin_bounds(platform, is_kde_plasma) {
        BoundsBackend::KwinScript
    } else {
        match platform {
            Platform::Windows => BoundsBackend::WindowsNative,
            Platform::MacOs => BoundsBackend::MacOsNative,
            Platform::Linux | Platform::Other => BoundsBackend::None,
        }
    }
}

/// Whether bounds cross the native boundary in physical pixels and
/// need DIP conversion both ways: only Windows reports those.
pub fn converts_dip(platform: Platform) -> bool {
    platform == Platform::Windows
}

/// The icon backend, independent of the bounds backend: Windows
/// always, Linux only off Wayland, macOS never.
pub fn icon_backend(platform: Platform, is_wayland: bool) -> IconBackend {
    match platform {
        Platform::Windows => IconBackend::WindowsNative,
        Platform::Linux if !is_wayland => IconBackend::X11,
        _ => IconBackend::None,
    }
}

/// The icon path handed to Windows: the app icon's `.ico`, falling
/// back to the executable itself (`?? process.execPath`).
pub fn windows_icon_path<'a>(ico_path: Option<&'a str>, exec_path: &'a str) -> &'a str {
    ico_path.unwrap_or(exec_path)
}

/// Whether the shown/hidden IPC listeners are registered at all:
/// only when at least one integration (bounds or icon) exists.
pub fn registers_ipc(integration_count: usize) -> bool {
    integration_count > 0
}

/// Whether a sender needs its destroyed/render-process-gone watch
/// installed: once per sender, because a crashed or closed page
/// never reports that its window hid.
pub fn needs_sender_watch(already_watched: bool) -> bool {
    !already_watched
}

/// Whether closing has a KWin script to stop. A script left in
/// KWin would act on a later process with the same ID; either way
/// the bounds store is settled afterwards.
pub fn close_stops_kwin(backend: BoundsBackend) -> bool {
    backend == BoundsBackend::KwinScript
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kwin_only_on_linux_kde() {
        assert!(uses_kwin_bounds(Platform::Linux, true));
        assert!(!uses_kwin_bounds(Platform::Linux, false));
        assert!(!uses_kwin_bounds(Platform::Windows, true));
        assert!(!uses_kwin_bounds(Platform::MacOs, true));
    }

    #[test]
    fn bounds_backend_selection() {
        assert_eq!(
            bounds_backend(Platform::Linux, true),
            BoundsBackend::KwinScript
        );
        assert_eq!(
            bounds_backend(Platform::Windows, false),
            BoundsBackend::WindowsNative
        );
        assert_eq!(
            bounds_backend(Platform::MacOs, false),
            BoundsBackend::MacOsNative
        );
        assert_eq!(bounds_backend(Platform::Linux, false), BoundsBackend::None);
        assert_eq!(bounds_backend(Platform::Other, true), BoundsBackend::None);
    }

    #[test]
    fn dip_conversion_is_windows_only() {
        assert!(converts_dip(Platform::Windows));
        assert!(!converts_dip(Platform::MacOs));
        assert!(!converts_dip(Platform::Linux));
    }

    #[test]
    fn icon_backend_selection() {
        assert_eq!(
            icon_backend(Platform::Windows, true),
            IconBackend::WindowsNative
        );
        assert_eq!(icon_backend(Platform::Linux, false), IconBackend::X11);
        assert_eq!(icon_backend(Platform::Linux, true), IconBackend::None);
        assert_eq!(icon_backend(Platform::MacOs, false), IconBackend::None);
    }

    #[test]
    fn icon_path_falls_back_to_executable() {
        assert_eq!(windows_icon_path(Some("app.ico"), "app.exe"), "app.ico");
        assert_eq!(windows_icon_path(None, "app.exe"), "app.exe");
    }

    #[test]
    fn ipc_and_watch_and_close_rules() {
        assert!(!registers_ipc(0));
        assert!(registers_ipc(1));
        assert!(registers_ipc(2));
        assert!(needs_sender_watch(false));
        assert!(!needs_sender_watch(true));
        assert!(close_stops_kwin(BoundsBackend::KwinScript));
        assert!(!close_stops_kwin(BoundsBackend::WindowsNative));
        assert!(!close_stops_kwin(BoundsBackend::None));
    }
}
