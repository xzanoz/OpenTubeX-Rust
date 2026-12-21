//! Desktop share handler, ported from `src/main/desktopShare.js`.
//! The unit tests below mirror `tests/unit/desktop-share.test.mjs`.
//!
//! The caller owns the native pieces: it loads the Windows addon from
//! [`windows_share_addon_path`], opens the macOS share menu for
//! [`ShareAction::MacPopup`], and for [`ShareAction::WindowsShare`] calls
//! the addon's `share` with the window handle, registering its `close`
//! on the window's `closed` event first when `register_close` is set.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// Where the Windows share addon lives: beside the bundled main script,
/// or in `dist` during development. Mirrors the `path.resolve` in
/// `loadWindowsShare`, so a relative `directory` resolves against the
/// current directory and `..` segments are folded away.
pub fn windows_share_addon_path(directory: &Path, development: bool) -> PathBuf {
    let base = if directory.is_absolute() {
        directory.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(directory)
    };
    let joined = if development {
        base.join("../../dist/windows_share.node")
    } else {
        base.join("windows_share.node")
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// The window a share request came from, as the handler sees it. `id`
/// stands in for the window object itself, which the JS handler keeps
/// in a `WeakSet` of windows already registered for close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareWindow {
    pub id: u64,
    pub destroyed: bool,
}

/// What the caller should open for a validated share request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareAction {
    /// `new ShareMenu({ urls: [url] }).popup({ window })` on macOS.
    MacPopup { url: String },
    /// The Windows addon's `share(handle, url)`.
    WindowsShare { url: String, register_close: bool },
}

/// Opens an OS share picker after validating the renderer and public URL.
#[derive(Debug, Clone)]
pub struct DesktopShareHandler {
    platform: String,
    registered_windows: HashSet<u64>,
}

impl DesktopShareHandler {
    pub fn new(platform: &str) -> Self {
        Self {
            platform: platform.to_string(),
            registered_windows: HashSet::new(),
        }
    }

    /// Validate one share request. `url` is `None` when the renderer sent
    /// something that is not a string; `window` is `None` when the event
    /// has no window. Errors carry the JS handler's messages.
    pub fn handle(
        &mut self,
        trusted_sender: bool,
        url: Option<&str>,
        window: Option<ShareWindow>,
    ) -> Result<ShareAction, &'static str> {
        let Some(url) = url.filter(|_| trusted_sender) else {
            return Err("Invalid share request");
        };
        // JS `url.length` counts UTF-16 code units.
        if url.encode_utf16().count() > 8192 {
            return Err("Invalid share request");
        }
        if !is_public_web_url(url) {
            return Err("Invalid share URL");
        }
        let Some(window) = window.filter(|window| !window.destroyed) else {
            return Err("The sharing window is closed");
        };
        match self.platform.as_str() {
            "darwin" => Ok(ShareAction::MacPopup {
                url: url.to_string(),
            }),
            "win32" => Ok(ShareAction::WindowsShare {
                url: url.to_string(),
                register_close: self.registered_windows.insert(window.id),
            }),
            _ => Err("Native sharing is unavailable on this platform"),
        }
    }
}

/// Whether `new URL(url)` succeeds with an `http:`/`https:` protocol and
/// no username or password, for the shapes a renderer can send.
fn is_public_web_url(url: &str) -> bool {
    if url.chars().any(|c| c <= ' ' || c == '\u{7f}') {
        return false;
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    // The URL parser treats `https:example.com` as `https://example.com/`
    // and requires a non-empty host either way.
    let authority = rest.strip_prefix("//").unwrap_or(rest);
    let authority = authority
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or_default();
    if authority.is_empty() {
        return false;
    }
    // Userinfo ends at the last `@`; an empty one (`https://@host`) leaves
    // both username and password empty.
    match authority.rsplit_once('@') {
        Some((userinfo, host)) => !host.is_empty() && userinfo.trim_matches(':').is_empty(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> Option<ShareWindow> {
        Some(ShareWindow {
            id: 1,
            destroyed: false,
        })
    }

    // Mirrors 'Windows shares through the native window and releases its
    // request handler on close': the close handler registers once.
    #[test]
    fn windows_registers_close_once_per_window() {
        let mut handler = DesktopShareHandler::new("win32");
        let first = handler.handle(true, Some("https://youtu.be/one?t=42"), window());
        let second = handler.handle(true, Some("https://youtu.be/two"), window());
        assert_eq!(
            first,
            Ok(ShareAction::WindowsShare {
                url: "https://youtu.be/one?t=42".to_string(),
                register_close: true,
            })
        );
        assert_eq!(
            second,
            Ok(ShareAction::WindowsShare {
                url: "https://youtu.be/two".to_string(),
                register_close: false,
            })
        );
    }

    // Mirrors 'sharing rejects untrusted requests, credentials and
    // non-web URLs before opening any picker'.
    #[test]
    fn rejects_untrusted_credentials_and_non_web_urls() {
        let mut handler = DesktopShareHandler::new("darwin");
        assert!(handler
            .handle(false, Some("https://youtu.be/video"), window())
            .is_err());
        let long = format!("https://example.com/{}", "x".repeat(8192));
        for url in [
            Some("file:///private"),
            Some("javascript:alert(1)"),
            Some("https://user:password@example.com"),
            Some("invalid"),
            None,
            Some(long.as_str()),
        ] {
            assert!(handler.handle(true, url, window()).is_err(), "{url:?}");
        }
        // Nothing was registered or opened along the way.
        assert_eq!(
            handler.handle(true, Some("https://youtu.be/video"), window()),
            Ok(ShareAction::MacPopup {
                url: "https://youtu.be/video".to_string(),
            })
        );
    }

    // Mirrors 'Windows development resolves the addon from dist even with
    // bundler relative filenames' and 'packaged Windows resolves the addon
    // beside main.js'.
    #[test]
    fn addon_path_in_development_and_packaged() {
        let directory = Path::new("/tmp/opentubex-share-abc");
        assert_eq!(
            windows_share_addon_path(&directory.join("src/main"), true),
            directory.join("dist/windows_share.node")
        );
        assert_eq!(
            windows_share_addon_path(directory, false),
            directory.join("windows_share.node")
        );
    }

    #[test]
    fn closed_window_and_other_platforms_are_rejected() {
        let mut handler = DesktopShareHandler::new("linux");
        assert_eq!(
            handler.handle(true, Some("https://youtu.be/video"), None),
            Err("The sharing window is closed")
        );
        assert_eq!(
            handler.handle(true, Some("https://youtu.be/video"), window()),
            Err("Native sharing is unavailable on this platform")
        );
    }
}
