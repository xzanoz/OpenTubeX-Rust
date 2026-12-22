//! Progress presentation choices, ported from
//! `src/renderer/helpers/progressPresentation.js`.
//!
//! Caller boundary: the JavaScript defaults `isCapacitor` from
//! `process.env.IS_CAPACITOR`; the caller passes that platform fact in.
//! Showing the toast or the native progress itself stays with the caller.
//! No JavaScript unit test covers this module, so the tests below are
//! derived from the branches of the source.

/// Capacitor shows native progress while a subscription refresh runs in
/// the background and keeps the global bottom progress bar visible in the
/// app, so the progress toast is only for non-Capacitor builds with the
/// persistent notification turned on.
pub fn should_use_progress_toast(show_as_notification: bool, is_capacitor: bool) -> bool {
    !is_capacitor && show_as_notification
}

/// Desktop shows a short start toast when the persistent notification is
/// turned off. Capacitor keeps the view clear because it has native and
/// in-app progress.
pub fn should_show_progress_start_toast(show_as_notification: bool, is_capacitor: bool) -> bool {
    !is_capacitor && !show_as_notification
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_toast_needs_desktop_and_notification() {
        assert!(should_use_progress_toast(true, false));
        assert!(!should_use_progress_toast(false, false));
        assert!(!should_use_progress_toast(true, true));
        assert!(!should_use_progress_toast(false, true));
    }

    #[test]
    fn start_toast_needs_desktop_without_notification() {
        assert!(should_show_progress_start_toast(false, false));
        assert!(!should_show_progress_start_toast(true, false));
        assert!(!should_show_progress_start_toast(false, true));
        assert!(!should_show_progress_start_toast(true, true));
    }
}
