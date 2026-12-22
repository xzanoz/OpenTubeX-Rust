//! Port of the modal-lock logic of
//! `src/renderer/components/TabBar/CapacitorPhoneTabSwitcher.vue`
//! (`releaseModalLock`, the `open && !organizerGesture` watcher and the
//! `onBeforeUnmount` release), as exercised by
//! `tests/unit/organizer-modal-lock.test.mjs`.
//!
//! The caller owns Vue, the store and the body scroll lock: on
//! [`ModalLockAction::Lock`] it calls `lockBodyScroll`, commits
//! `addOpenPrompt` and refreshes synced devices when asked; on
//! [`ModalLockAction::Release`] it commits `removeOpenPrompt` and calls
//! `unlockBodyScroll`. Other prompts keep their own locks: this state only
//! ever releases the organizer's own lock, exactly once.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalLockAction {
    None,
    Lock {
        /// The synced-tabs view is showing, so refresh sync server devices.
        refresh_synced_devices: bool,
    },
    Release,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OrganizerModalLock {
    modal_locked: bool,
    /// Previous value of `open && !organizerGesture`; the Vue watcher only
    /// fires when it changes.
    modal: bool,
    was_modal: bool,
    has_opened: bool,
}

impl OrganizerModalLock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn modal_locked(&self) -> bool {
        self.modal_locked
    }

    pub fn was_modal(&self) -> bool {
        self.was_modal
    }

    pub fn has_opened(&self) -> bool {
        self.has_opened
    }

    /// Feeds the watched `open && !organizerGesture` value. A nonmodal pull
    /// (open during the gesture) cannot acquire a lock; committing the
    /// gesture acquires it.
    pub fn update(
        &mut self,
        open: bool,
        organizer_gesture: bool,
        show_synced_tabs_view: bool,
    ) -> ModalLockAction {
        let modal = open && !organizer_gesture;
        if modal == self.modal {
            return ModalLockAction::None;
        }
        self.modal = modal;
        if modal {
            self.modal_locked = true;
            self.was_modal = true;
            self.has_opened = true;
            ModalLockAction::Lock {
                refresh_synced_devices: show_synced_tabs_view,
            }
        } else if self.release() {
            ModalLockAction::Release
        } else {
            ModalLockAction::None
        }
    }

    /// Releases only the organizer's own lock. Returns whether the caller
    /// should remove the open prompt and unlock body scroll.
    pub fn release(&mut self) -> bool {
        if !self.modal_locked {
            return false;
        }
        self.modal_locked = false;
        true
    }

    /// `onBeforeUnmount`: the caller cancels the swipe and resets tab
    /// swipe/drag, then releases the lock through here. Component watchers
    /// cannot clean up after unmount, so this must happen exactly once.
    pub fn unmount(&mut self) -> bool {
        self.release()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Simulates the body scroll lock count and open-prompt set, with
    /// another prompt already owning a lock, as in the JavaScript test.
    struct Harness {
        lock: OrganizerModalLock,
        locks: i32,
        prompts: HashSet<&'static str>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                lock: OrganizerModalLock::new(),
                locks: 1,
                prompts: HashSet::from(["other"]),
            }
        }

        fn update(&mut self, open: bool, gesture: bool) {
            match self.lock.update(open, gesture, false) {
                ModalLockAction::Lock { .. } => {
                    self.locks += 1;
                    self.prompts.insert("organizer");
                }
                ModalLockAction::Release => self.release(),
                ModalLockAction::None => {}
            }
        }

        fn release(&mut self) {
            self.prompts.remove("organizer");
            self.locks -= 1;
        }

        fn unmount(&mut self) {
            if self.lock.unmount() {
                self.release();
            }
        }
    }

    // Mirrors tests/unit/organizer-modal-lock.test.mjs for every state.
    #[test]
    fn releases_only_its_own_lock_on_unmount() {
        for state in [
            "closed",
            "dragging",
            "settling",
            "open",
            "closed after commit",
        ] {
            let mut harness = Harness::new();
            if state != "closed" {
                // A nonmodal pull cannot acquire a lock.
                harness.update(true, true);
                assert_eq!(harness.locks, 1, "{state}");
                if state != "dragging" {
                    // Committing acquires the organizer lock.
                    harness.update(true, false);
                    assert_eq!(harness.locks, 2, "{state}");
                }
                if state == "settling" || state == "dragging" {
                    // `organizerSwipe.cancel()` on unmount closes it; the
                    // watcher does not run again after unmount.
                    harness.lock.modal = false;
                }
                if state == "closed after commit" {
                    harness.update(false, false);
                    assert_eq!(harness.locks, 1, "{state}");
                }
            }
            harness.unmount();
            assert_eq!(
                harness.locks, 1,
                "{state}: teardown must release its lock exactly once and preserve other owners"
            );
            assert_eq!(harness.prompts, HashSet::from(["other"]), "{state}");
        }
    }

    #[test]
    fn lock_reports_synced_refresh_and_marks_opened() {
        let mut lock = OrganizerModalLock::new();
        assert_eq!(
            lock.update(true, false, true),
            ModalLockAction::Lock {
                refresh_synced_devices: true
            }
        );
        assert!(lock.modal_locked());
        assert!(lock.was_modal());
        assert!(lock.has_opened());
        // No change, no second lock.
        assert_eq!(lock.update(true, false, true), ModalLockAction::None);
        assert_eq!(lock.update(false, false, false), ModalLockAction::Release);
        assert!(!lock.release());
    }
}
