//! The system's share sheet for public links, ported from
//! `src/renderer/platform/share.js` (not the share menu helpers).
//!
//! Caller boundary: the Capacitor Share plugin, the Electron main
//! process, `navigator.share`, the translated toast, and the build flags
//! stay with the caller. It picks the platform with the flags it was
//! built with, shares the URL through that platform, and classifies a
//! rejection here before deciding on the toast. No JS unit test covers
//! this file, so the tests below follow the branches of the source.

/// Which share sheet a build uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharePlatform {
    Capacitor,
    Electron,
    Browser,
}

/// The platform a build selects: Capacitor first, then Electron, then
/// the browser, matching the original's build-flag ternary.
pub fn share_platform(is_capacitor: bool, is_electron: bool) -> SharePlatform {
    if is_capacitor {
        SharePlatform::Capacitor
    } else if is_electron {
        SharePlatform::Electron
    } else {
        SharePlatform::Browser
    }
}

/// Whether this platform has a share sheet. Capacitor always does; the
/// Electron main process can share only on macOS and Windows
/// (`process_platform` is `process.platform`); a browser needs
/// `navigator.share` to exist (`navigator_share_available`).
pub fn share_is_supported(
    platform: SharePlatform,
    process_platform: Option<&str>,
    navigator_share_available: bool,
) -> bool {
    match platform {
        SharePlatform::Capacitor => true,
        SharePlatform::Electron => matches!(process_platform, Some("darwin" | "win32")),
        SharePlatform::Browser => navigator_share_available,
    }
}

/// What a failed share does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareErrorAction {
    /// The user dismissed the picker: stay silent.
    Ignore,
    /// A real failure: show the "Share failed" toast.
    ShowToast,
}

/// Classifies a share rejection from its `message` and `name`. The
/// Android plugin rejects when the user dismisses the picker, and
/// browsers reject with an `AbortError`; both are silent. Anything
/// else, including a rejection without message or name, is a failure.
pub fn share_error_action(message: Option<&str>, name: Option<&str>) -> ShareErrorAction {
    if message == Some("Share canceled") || name == Some("AbortError") {
        ShareErrorAction::Ignore
    } else {
        ShareErrorAction::ShowToast
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_wins_over_electron_and_browser() {
        assert_eq!(share_platform(true, true), SharePlatform::Capacitor);
        assert_eq!(share_platform(true, false), SharePlatform::Capacitor);
        assert_eq!(share_platform(false, true), SharePlatform::Electron);
        assert_eq!(share_platform(false, false), SharePlatform::Browser);
    }

    #[test]
    fn capacitor_always_has_a_share_sheet() {
        assert!(share_is_supported(SharePlatform::Capacitor, None, false));
        assert!(share_is_supported(
            SharePlatform::Capacitor,
            Some("linux"),
            false
        ));
    }

    #[test]
    fn electron_shares_only_on_macos_and_windows() {
        assert!(share_is_supported(
            SharePlatform::Electron,
            Some("darwin"),
            false
        ));
        assert!(share_is_supported(
            SharePlatform::Electron,
            Some("win32"),
            false
        ));
        assert!(!share_is_supported(
            SharePlatform::Electron,
            Some("linux"),
            true
        ));
        assert!(!share_is_supported(SharePlatform::Electron, None, true));
    }

    #[test]
    fn browser_needs_navigator_share() {
        assert!(share_is_supported(SharePlatform::Browser, None, true));
        assert!(!share_is_supported(SharePlatform::Browser, None, false));
    }

    #[test]
    fn dismissing_the_picker_is_silent() {
        assert_eq!(
            share_error_action(Some("Share canceled"), None),
            ShareErrorAction::Ignore
        );
        assert_eq!(
            share_error_action(Some("The user aborted a request."), Some("AbortError")),
            ShareErrorAction::Ignore
        );
    }

    #[test]
    fn other_failures_show_the_toast() {
        assert_eq!(
            share_error_action(Some("Share failed"), Some("Error")),
            ShareErrorAction::ShowToast
        );
        assert_eq!(share_error_action(None, None), ShareErrorAction::ShowToast);
        // Near misses are failures, not dismissals.
        assert_eq!(
            share_error_action(Some("Share cancelled"), None),
            ShareErrorAction::ShowToast
        );
        assert_eq!(
            share_error_action(None, Some("aborterror")),
            ShareErrorAction::ShowToast
        );
    }
}
