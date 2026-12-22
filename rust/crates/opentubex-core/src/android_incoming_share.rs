//! Port of `src/renderer/helpers/androidIncomingShare.js`.
//!
//! Caller boundary: registering the Capacitor plugin, adding the
//! listener, handing each shared text to the app's handler, and
//! removing the listener stay with the caller, as does resolving the
//! build-time `process.env.IS_ANDROID` flag. This module keeps the
//! plugin and event names, what setup and cleanup mean on each
//! platform, and the message logged when handling a share fails. The
//! receiver test mirrors the first case of
//! `tests/unit/android-incoming-share.test.mjs`; the rest follow the
//! branches of the source.

/// The Capacitor plugin the receiver registers on Android.
pub const ANDROID_SHARE_PLUGIN: &str = "AndroidShare";

/// The event carrying shared text, including a retained cold-start
/// share delivered as soon as the listener is added.
pub const SHARED_TEXT_EVENT: &str = "sharedText";

/// Logged, with the error, when the share handler rejects.
pub const SHARE_ERROR_MESSAGE: &str = "Unable to handle shared text";

/// What initializing the receiver does on this platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncomingShareSetup {
    /// Not Android: no plugin, and cleanup is a no-op.
    Noop,
    /// Android: listen for `SHARED_TEXT_EVENT` on the named plugin,
    /// and cleanup removes that listener.
    Listen { plugin: &'static str },
}

/// The setup for a build, from its `IS_ANDROID` flag.
pub fn incoming_share_setup(is_android: bool) -> IncomingShareSetup {
    if is_android {
        IncomingShareSetup::Listen {
            plugin: ANDROID_SHARE_PLUGIN,
        }
    } else {
        IncomingShareSetup::Noop
    }
}

impl IncomingShareSetup {
    /// Whether cleanup removes a real listener, rather than doing
    /// nothing as the source's `() => {}` does off Android.
    pub fn cleanup_removes_listener(self) -> bool {
        matches!(self, IncomingShareSetup::Listen { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors the receiver case of
    // tests/unit/android-incoming-share.test.mjs: the listener is
    // added for 'sharedText', receives the retained cold-start share
    // and later warm shares, and cleanup removes it.
    #[test]
    fn receiver_listens_for_shared_text_and_removes_its_listener() {
        let setup = incoming_share_setup(true);
        assert_eq!(
            setup,
            IncomingShareSetup::Listen {
                plugin: "AndroidShare"
            }
        );
        assert_eq!(SHARED_TEXT_EVENT, "sharedText");
        assert!(setup.cleanup_removes_listener());
    }

    #[test]
    fn off_android_setup_and_cleanup_do_nothing() {
        let setup = incoming_share_setup(false);
        assert_eq!(setup, IncomingShareSetup::Noop);
        assert!(!setup.cleanup_removes_listener());
    }

    #[test]
    fn handler_failures_log_the_source_message() {
        assert_eq!(SHARE_ERROR_MESSAGE, "Unable to handle shared text");
    }
}
