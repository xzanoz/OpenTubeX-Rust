//! External-link platform dispatch, ported from
//! `src/renderer/platform/externalLinks.js`. There is no direct unit test
//! for that module; the tests below cover every branch of its source.
//!
//! The caller owns the actual opening: `window.open(url, '_blank',
//! 'noreferrer')`, Electron's `openExternalLinkInBackground`, or
//! Capacitor's `Browser.open({ url })`. This module only picks which of
//! those the JS module would have used.

/// The build target, as selected by the `IS_CAPACITOR` / `IS_ELECTRON`
/// compile-time flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalLinksPlatform {
    Browser,
    Electron,
    Capacitor,
}

/// Pick the platform implementation. Capacitor wins over Electron, as in
/// the JS ternary chain.
pub fn select_platform(is_capacitor: bool, is_electron: bool) -> ExternalLinksPlatform {
    if is_capacitor {
        ExternalLinksPlatform::Capacitor
    } else if is_electron {
        ExternalLinksPlatform::Electron
    } else {
        ExternalLinksPlatform::Browser
    }
}

/// How the caller should open the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenAction {
    /// `window.open(url, '_blank', 'noreferrer')`: a new tab in the web
    /// build, or the default browser via the Electron main process.
    WindowOpenBlank,
    /// Electron only: `openExternalLinkInBackground(url)`, keeping the app
    /// in front (desktop middle-click).
    ElectronBackground,
    /// Capacitor's `Browser.open({ url })`.
    CapacitorBrowser,
}

/// The action for `platform`. `background` is honoured only on Electron;
/// the browser and Capacitor implementations ignore it.
pub fn open_action(platform: ExternalLinksPlatform, background: bool) -> OpenAction {
    match platform {
        ExternalLinksPlatform::Capacitor => OpenAction::CapacitorBrowser,
        ExternalLinksPlatform::Electron if background => OpenAction::ElectronBackground,
        ExternalLinksPlatform::Electron | ExternalLinksPlatform::Browser => {
            OpenAction::WindowOpenBlank
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_wins_over_electron() {
        assert_eq!(
            select_platform(true, true),
            ExternalLinksPlatform::Capacitor
        );
        assert_eq!(
            select_platform(true, false),
            ExternalLinksPlatform::Capacitor
        );
        assert_eq!(
            select_platform(false, true),
            ExternalLinksPlatform::Electron
        );
        assert_eq!(
            select_platform(false, false),
            ExternalLinksPlatform::Browser
        );
    }

    #[test]
    fn background_only_matters_on_electron() {
        assert_eq!(
            open_action(ExternalLinksPlatform::Electron, true),
            OpenAction::ElectronBackground
        );
        assert_eq!(
            open_action(ExternalLinksPlatform::Electron, false),
            OpenAction::WindowOpenBlank
        );
        assert_eq!(
            open_action(ExternalLinksPlatform::Browser, true),
            OpenAction::WindowOpenBlank
        );
        assert_eq!(
            open_action(ExternalLinksPlatform::Capacitor, true),
            OpenAction::CapacitorBrowser
        );
        assert_eq!(
            open_action(ExternalLinksPlatform::Capacitor, false),
            OpenAction::CapacitorBrowser
        );
    }
}
