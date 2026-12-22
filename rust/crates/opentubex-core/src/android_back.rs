//! Port of the pure decisions in `src/renderer/helpers/androidBack.js`.
//!
//! Caller boundary: registering the Capacitor plugin, the gesture
//! handler (`android_back_gesture`), `watchEffect`, the
//! `MutationObserver`, DOM listeners, and every plugin call stay with
//! the caller. This module holds when the enabled state is re-sent,
//! how the setup race and its fallback resolve, and the teardown
//! order. There is no JavaScript unit test for this file; the tests
//! below follow the source branches.

/// Plugin registered once, Android builds only; elsewhere the plugin
/// is `null` and initialization returns a no-op cleanup.
pub const PLUGIN_NAME: &str = "AndroidBack";
/// Listener event carrying each back gesture.
pub const BACK_GESTURE_EVENT: &str = "backGesture";
/// Attributes whose mutation can change whether Back is intercepted.
pub const OBSERVED_ATTRIBUTES: [&str; 4] =
    ["open", "class", "aria-expanded", "data-gamepad-active"];
/// Logged when re-sending the enabled state fails.
pub const UPDATE_ERROR: &str = "Unable to update Android back handler";
/// Logged when handling a back gesture fails.
pub const GESTURE_ERROR: &str = "Android back navigation failed";

/// Whether initialization does anything at all: only Android builds
/// register the plugin.
pub fn is_available(is_android: bool) -> bool {
    is_android
}

/// The `MutationObserver` options: the whole body subtree, child
/// additions and removals, and the observed attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObserverOptions {
    pub subtree: bool,
    pub child_list: bool,
    pub attributes: bool,
    pub attribute_filter: [&'static str; 4],
}

pub const OBSERVER_OPTIONS: ObserverOptions = ObserverOptions {
    subtree: true,
    child_list: true,
    attributes: true,
    attribute_filter: OBSERVED_ATTRIBUTES,
};

/// What re-runs the enabled-state update after setup: the reactive
/// effect, a DOM mutation, or a fullscreen change. All three call
/// the same deduplicated update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateTrigger {
    WatchEffect,
    Mutation,
    FullscreenChange,
}

/// Deduplication of the enabled state sent to the plugin. The
/// initial `setEnabled` during setup does not record its value
/// here, so the first update after setup re-sends the same value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnabledTracker {
    last_enabled: Option<bool>,
}

impl EnabledTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The value to send now, or `None` when it matches the last
    /// successfully started send. The value is recorded before the
    /// send resolves, exactly as in the original.
    pub fn update(&mut self, enabled: bool) -> Option<bool> {
        if self.last_enabled == Some(enabled) {
            None
        } else {
            self.last_enabled = Some(enabled);
            Some(enabled)
        }
    }

    /// A failed send forgets the recorded value, so the next update
    /// retries even when the state has not changed since.
    pub fn on_send_failed(&mut self) {
        self.last_enabled = None;
    }
}

/// What to do with the listener handle when `addListener` resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerResolution {
    /// Keep it for teardown.
    Keep,
    /// Setup already failed: remove it at once, swallowing errors.
    RemoveImmediately,
}

/// The setup race between `addListener` and the initial
/// `setEnabled`, which run in parallel. Whichever fails first, the
/// fallback below runs; a listener resolving after the failure is
/// removed instead of kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SetupState {
    failed: bool,
    listener_kept: bool,
}

impl SetupState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_listener_resolved(&mut self) -> ListenerResolution {
        if self.failed {
            ListenerResolution::RemoveImmediately
        } else {
            self.listener_kept = true;
            ListenerResolution::Keep
        }
    }

    /// Marks setup failed and returns the fallback steps in order:
    /// remove the kept listener if there is one (not awaited, errors
    /// swallowed), then, awaited in turn with errors swallowed,
    /// turn this plugin's callback off and Capacitor's own Back
    /// handler back on, and finally rethrow the original error.
    pub fn on_setup_failed(&mut self) -> Vec<SetupFailureStep> {
        self.failed = true;
        let mut steps = Vec::new();
        if self.listener_kept {
            self.listener_kept = false;
            steps.push(SetupFailureStep::RemoveListener);
        }
        steps.push(SetupFailureStep::DisablePlugin);
        steps.push(SetupFailureStep::EnableAppBackHandler);
        steps.push(SetupFailureStep::Rethrow);
        steps
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupFailureStep {
    RemoveListener,
    DisablePlugin,
    EnableAppBackHandler,
    Rethrow,
}

/// One teardown step, in the order the cleanup function runs them.
/// The listener removal is not optional-chained in the original: a
/// successful setup always holds a listener, so cleanup assumes
/// one. The final disable only logs its failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupStep {
    StopWatchEffect,
    DisconnectObserver,
    RemoveFullscreenListener,
    DisposeGestureHandler,
    RemoveListener,
    DisablePlugin,
}

pub fn cleanup_steps() -> [CleanupStep; 6] {
    [
        CleanupStep::StopWatchEffect,
        CleanupStep::DisconnectObserver,
        CleanupStep::RemoveFullscreenListener,
        CleanupStep::DisposeGestureHandler,
        CleanupStep::RemoveListener,
        CleanupStep::DisablePlugin,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_android_registers_the_plugin() {
        assert!(is_available(true));
        assert!(!is_available(false));
        assert_eq!(OBSERVER_OPTIONS.attribute_filter, OBSERVED_ATTRIBUTES);
        assert_eq!(
            (
                OBSERVER_OPTIONS.subtree,
                OBSERVER_OPTIONS.child_list,
                OBSERVER_OPTIONS.attributes
            ),
            (true, true, true)
        );
    }

    #[test]
    fn updates_are_deduplicated_until_a_send_fails() {
        let mut tracker = EnabledTracker::new();
        // Nothing recorded yet, so even `false` is sent first.
        assert_eq!(tracker.update(false), Some(false));
        assert_eq!(tracker.update(false), None);
        assert_eq!(tracker.update(true), Some(true));
        assert_eq!(tracker.update(true), None);
        tracker.on_send_failed();
        assert_eq!(tracker.update(true), Some(true));
        assert_eq!(tracker.update(true), None);
    }

    #[test]
    fn listener_resolving_after_failure_is_removed() {
        let mut setup = SetupState::new();
        assert_eq!(
            setup.on_setup_failed(),
            [
                SetupFailureStep::DisablePlugin,
                SetupFailureStep::EnableAppBackHandler,
                SetupFailureStep::Rethrow,
            ]
        );
        assert_eq!(
            setup.on_listener_resolved(),
            ListenerResolution::RemoveImmediately
        );
    }

    #[test]
    fn kept_listener_is_removed_first_on_failure() {
        let mut setup = SetupState::new();
        assert_eq!(setup.on_listener_resolved(), ListenerResolution::Keep);
        assert_eq!(
            setup.on_setup_failed(),
            [
                SetupFailureStep::RemoveListener,
                SetupFailureStep::DisablePlugin,
                SetupFailureStep::EnableAppBackHandler,
                SetupFailureStep::Rethrow,
            ]
        );
    }

    #[test]
    fn cleanup_runs_in_source_order() {
        assert_eq!(
            cleanup_steps(),
            [
                CleanupStep::StopWatchEffect,
                CleanupStep::DisconnectObserver,
                CleanupStep::RemoveFullscreenListener,
                CleanupStep::DisposeGestureHandler,
                CleanupStep::RemoveListener,
                CleanupStep::DisablePlugin,
            ]
        );
    }
}
