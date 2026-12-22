//! Port of `src/renderer/composables/useBrowsingSuspension.js`.
//! There is no JS unit test for this module; the tests below cover
//! the branches of the source.
//!
//! Caller boundary: Vue provides the injected suspended flag and its
//! watcher, and the caller owns `requestAnimationFrame` and the
//! suspend/resume handlers. On every action other than
//! [`BrowsingSuspensionAction::None`] the caller first cancels any
//! pending animation frame (the source cancels unconditionally when
//! the flag changes), then suspends at once or schedules the resume
//! for the next frame and reports it through
//! [`BrowsingSuspension::frame_fired`]. On unmount the caller cancels
//! the pending frame and reports [`BrowsingSuspension::unmounted`].

/// What the caller should do when the suspended flag changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowsingSuspensionAction {
    /// No browsing context was injected: nothing ever happens.
    None,
    /// Cancel any pending frame, then suspend now.
    Suspend,
    /// Cancel any pending frame, then resume on the next frame, once
    /// the page has its own scroll position back.
    ResumeNextFrame,
}

/// Follows whether the browsing page is kept hidden behind Watch,
/// which owns the window's scroll position meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowsingSuspension {
    present: bool,
    suspended: bool,
    frame_pending: bool,
}

impl BrowsingSuspension {
    /// `present` is whether a suspended flag was injected at all;
    /// `suspended` is its initial value, which the source's watcher
    /// does not fire for.
    pub fn new(present: bool, suspended: bool) -> Self {
        Self {
            present,
            suspended,
            frame_pending: false,
        }
    }

    /// The injected flag changed to `value`.
    pub fn suspended_changed(&mut self, value: bool) -> BrowsingSuspensionAction {
        if !self.present {
            return BrowsingSuspensionAction::None;
        }
        self.suspended = value;
        self.frame_pending = !value;
        if value {
            BrowsingSuspensionAction::Suspend
        } else {
            BrowsingSuspensionAction::ResumeNextFrame
        }
    }

    /// The scheduled frame fired: resume now. Returns `false` when
    /// no resume was pending, as after a cancellation.
    pub fn frame_fired(&mut self) -> bool {
        let pending = self.frame_pending;
        self.frame_pending = false;
        pending
    }

    /// The component is unmounting: the pending frame is cancelled
    /// and no resume follows.
    pub fn unmounted(&mut self) {
        self.frame_pending = false;
    }

    /// Whether the page is suspended or about to resume. Without an
    /// injected flag this is always `false`.
    pub fn is_suspended_or_resuming(&self) -> bool {
        self.present && (self.suspended || self.frame_pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_context_nothing_is_ever_suspended() {
        let mut suspension = BrowsingSuspension::new(false, true);
        assert!(!suspension.is_suspended_or_resuming());
        assert_eq!(
            suspension.suspended_changed(true),
            BrowsingSuspensionAction::None
        );
        assert_eq!(
            suspension.suspended_changed(false),
            BrowsingSuspensionAction::None
        );
        assert!(!suspension.is_suspended_or_resuming());
        assert!(!suspension.frame_fired());
    }

    #[test]
    fn the_initial_value_counts_without_firing_a_handler() {
        let suspension = BrowsingSuspension::new(true, true);
        assert!(suspension.is_suspended_or_resuming());
        let suspension = BrowsingSuspension::new(true, false);
        assert!(!suspension.is_suspended_or_resuming());
    }

    #[test]
    fn suspending_acts_at_once() {
        let mut suspension = BrowsingSuspension::new(true, false);
        assert_eq!(
            suspension.suspended_changed(true),
            BrowsingSuspensionAction::Suspend
        );
        assert!(suspension.is_suspended_or_resuming());
        assert!(!suspension.frame_fired());
    }

    #[test]
    fn resuming_waits_a_frame() {
        let mut suspension = BrowsingSuspension::new(true, true);
        assert_eq!(
            suspension.suspended_changed(false),
            BrowsingSuspensionAction::ResumeNextFrame
        );
        // About to resume still counts as suspended.
        assert!(suspension.is_suspended_or_resuming());
        assert!(suspension.frame_fired());
        assert!(!suspension.is_suspended_or_resuming());
        assert!(!suspension.frame_fired());
    }

    #[test]
    fn suspending_again_cancels_the_pending_resume() {
        let mut suspension = BrowsingSuspension::new(true, true);
        suspension.suspended_changed(false);
        assert_eq!(
            suspension.suspended_changed(true),
            BrowsingSuspensionAction::Suspend
        );
        assert!(!suspension.frame_fired());
        assert!(suspension.is_suspended_or_resuming());
    }

    #[test]
    fn unmounting_cancels_the_pending_resume() {
        let mut suspension = BrowsingSuspension::new(true, true);
        suspension.suspended_changed(false);
        suspension.unmounted();
        assert!(!suspension.frame_fired());
        assert!(!suspension.is_suspended_or_resuming());
    }
}
