//! Port of `src/renderer/helpers/appVisibility.js`.
//!
//! Caller bounds: the caller owns the DOM and the native bridges. It
//! feeds in `document.hidden` (or `None` where there is no document),
//! dispatches `opentubex:android-app-active-change` when
//! [`AppVisibility::set_android_app_active`] reports a change and
//! `visibilitychange` when
//! [`AppVisibility::set_android_app_visible`] reports one, forwards
//! the iOS enter-background/foreground window events to
//! [`AppVisibility::set_ios_in_background`], and implements the
//! waiting itself: [`AppVisibility::wait_for_android_app_state`]
//! only decides whether the wait is already settled, and a caller
//! that gets [`WaitOutcome::Pending`] re-checks it on each
//! activity-change event and on abort, which is where the original
//! removes its listeners.

/// Whether a `waitForAndroidAppState` call is settled, and with what.
/// `Resolved(None)` mirrors the JavaScript promise resolving `null`
/// on cancellation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitOutcome {
    Resolved(Option<bool>),
    Pending,
}

// Android may keep Chromium active for a subscription refresh while
// its window is hidden. UI and playback must still follow the real
// activity visibility. Starting a new playback service requires the
// immediate native activity state, without the UI's PiP/launcher
// visibility grace period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppVisibility {
    android_visible: Option<bool>,
    android_active: Option<bool>,
    // iOS also resigns activity, which hides the app here, for
    // Control Center, Notification Center, the app switcher and
    // system alerts. The native scene reports when the app really
    // leaves the screen.
    ios_in_background: bool,
    is_ios: bool,
}

impl AppVisibility {
    /// `is_ios` mirrors the build-time `process.env.IS_IOS` check
    /// that registers the iOS scene listeners.
    pub fn new(is_ios: bool) -> Self {
        Self {
            android_visible: None,
            android_active: None,
            ios_in_background: false,
            is_ios,
        }
    }

    /// Native activity state, or `None` before its initial snapshot.
    pub fn get_android_app_active(&self) -> Option<bool> {
        self.android_active
    }

    /// Returns whether the state changed; the caller dispatches
    /// `opentubex:android-app-active-change` only then.
    pub fn set_android_app_active(&mut self, active: Option<bool>) -> bool {
        if self.android_active == active {
            return false;
        }
        self.android_active = active;
        true
    }

    pub fn is_app_hidden(&self, document_hidden: Option<bool>) -> bool {
        match self.android_visible {
            None => document_hidden.unwrap_or(false),
            Some(visible) => !visible,
        }
    }

    /// The settled-or-pending decision of `waitForAndroidAppState`.
    /// `previous_state` is the state the caller is waiting to leave.
    pub fn wait_for_android_app_state(
        &self,
        aborted: bool,
        previous_state: Option<bool>,
    ) -> WaitOutcome {
        if aborted {
            return WaitOutcome::Resolved(None);
        }
        if self.android_active != previous_state {
            return WaitOutcome::Resolved(self.android_active);
        }
        WaitOutcome::Pending
    }

    /// Unlike [`AppVisibility::is_app_hidden`], excludes iOS overlays
    /// that leave the app on screen.
    pub fn is_app_in_background(&self, document_hidden: Option<bool>) -> bool {
        if self.is_ios {
            self.ios_in_background
        } else {
            self.is_app_hidden(document_hidden)
        }
    }

    /// Returns whether hidden-ness changed; the caller dispatches
    /// `visibilitychange` only then. `None` releases the Android
    /// override back to document visibility.
    pub fn set_android_app_visible(
        &mut self,
        visible: Option<bool>,
        document_hidden: Option<bool>,
    ) -> bool {
        let was_hidden = self.is_app_hidden(document_hidden);
        self.android_visible = visible;
        was_hidden != self.is_app_hidden(document_hidden)
    }

    /// The iOS scene events; ignored off iOS, where the original
    /// registers no listener for them.
    pub fn set_ios_in_background(&mut self, in_background: bool) {
        if self.is_ios {
            self.ios_in_background = in_background;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parity with tests/unit/app-visibility.test.mjs, with events
    // and promises replaced by the change flags and wait decisions
    // the caller acts on.
    #[test]
    fn android_activity_readiness_remains_unknown_then_false_through_ui_grace() {
        let mut visibility = AppVisibility::new(false);
        visibility.set_android_app_visible(Some(true), Some(false));
        assert!(!visibility.set_android_app_active(None));
        assert_eq!(visibility.get_android_app_active(), None);
        assert!(visibility.set_android_app_active(Some(false)));
        assert!(!visibility.is_app_hidden(Some(false)));
        // Waiting to leave `false` stays pending through UI
        // visibility changes, which must not unblock native loading.
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(false)),
            WaitOutcome::Pending
        );
        visibility.set_android_app_visible(Some(false), Some(false));
        visibility.set_android_app_visible(Some(true), Some(false));
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(false)),
            WaitOutcome::Pending
        );
        assert!(visibility.set_android_app_active(Some(true)));
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(false)),
            WaitOutcome::Resolved(Some(true))
        );
    }

    #[test]
    fn foreground_activity_wait_handles_visible_abort_and_already_settled() {
        // Already visible: settles at once with the current state.
        let mut visibility = AppVisibility::new(false);
        visibility.set_android_app_active(Some(true));
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(false)),
            WaitOutcome::Resolved(Some(true))
        );
        // Already aborted, and abort while pending: settles `null`,
        // even when the state has also moved.
        assert_eq!(
            visibility.wait_for_android_app_state(true, Some(false)),
            WaitOutcome::Resolved(None)
        );
        visibility.set_android_app_active(Some(false));
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(false)),
            WaitOutcome::Pending
        );
        assert_eq!(
            visibility.wait_for_android_app_state(true, Some(false)),
            WaitOutcome::Resolved(None)
        );
        // Becoming visible settles with `true`; falling back to
        // unknown settles with `None` as a state, not a cancellation.
        visibility.set_android_app_active(Some(true));
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(false)),
            WaitOutcome::Resolved(Some(true))
        );
        visibility.set_android_app_active(None);
        assert_eq!(
            visibility.wait_for_android_app_state(false, Some(true)),
            WaitOutcome::Resolved(None)
        );
    }

    #[test]
    fn android_background_follows_home_even_when_chromium_stays_visible() {
        let mut visibility = AppVisibility::new(false);
        let mut changes = Vec::new();
        let mut record = |visibility: &AppVisibility, changed: bool| {
            if changed {
                changes.push(visibility.is_app_hidden(Some(false)));
            }
        };
        let changed = visibility.set_android_app_visible(Some(true), Some(false));
        record(&visibility, changed);
        let changed = visibility.set_android_app_visible(Some(false), Some(false));
        record(&visibility, changed);
        assert!(visibility.is_app_hidden(Some(false)));

        // Releasing the refresh changes Chromium visibility too, but
        // the activity remains hidden. Returning to the app must
        // still publish a resume event.
        assert!(visibility.is_app_hidden(Some(true)));
        let changed = visibility.set_android_app_visible(Some(true), Some(false));
        record(&visibility, changed);
        assert!(!visibility.is_app_hidden(Some(false)));
        assert_eq!(changes, vec![true, false]);

        // Other platforms use document visibility, and no document
        // at all is not hidden.
        visibility.set_android_app_visible(None, Some(false));
        assert!(visibility.is_app_hidden(Some(true)));
        assert!(!visibility.is_app_hidden(None));
    }

    #[test]
    fn ios_overlays_that_only_resign_activity_do_not_count_as_background() {
        let mut visibility = AppVisibility::new(true);
        // Control Center, alerts and the app switcher make the app
        // inactive.
        visibility.set_android_app_visible(Some(false), Some(false));
        assert!(visibility.is_app_hidden(Some(false)));
        assert!(!visibility.is_app_in_background(Some(false)));
        visibility.set_ios_in_background(true);
        assert!(visibility.is_app_in_background(Some(false)));
        visibility.set_ios_in_background(false);
        assert!(!visibility.is_app_in_background(Some(false)));

        // Off iOS the scene events are not listened to, and
        // background is plain hidden-ness.
        let mut visibility = AppVisibility::new(false);
        visibility.set_ios_in_background(true);
        assert!(!visibility.is_app_in_background(Some(false)));
        assert!(visibility.is_app_in_background(Some(true)));
    }
}
