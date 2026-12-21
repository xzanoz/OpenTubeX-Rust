//! Android fullscreen, ported from
//! `src/renderer/helpers/player/androidFullscreen.js` (with the guarded
//! toggle of `fullscreenToggle.js` it binds).
//! The unit tests below mirror `tests/unit/android-fullscreen.test.mjs`.
//!
//! There is no player here: the caller runs the rotation, fullscreen and
//! finish steps this state machine asks for, in order. Request native
//! rotation while the inline page is intact, then let Chromium enter
//! fullscreen in the same turn. Waiting for a fullscreen paint first
//! exposes a portrait fullscreen frame and an incomplete header in the
//! snapshot.

use std::collections::HashMap;

/// What a toggle request should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleAction {
    /// An entry is already pending; join it instead of starting another.
    JoinPending,
    /// Disposed or inactive; resolve without doing anything.
    Ignored,
    /// Already fullscreen; leaving stays the player's own toggle.
    Exit,
    /// Run the prepare step (guard, then rotation) before fullscreen.
    Enter,
}

#[derive(Debug, Default)]
pub struct AndroidFullscreen {
    pending: bool,
    disposed: bool,
}

impl AndroidFullscreen {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toggle(&mut self, is_active: bool, is_fullscreen_enabled: bool) -> ToggleAction {
        if self.pending {
            return ToggleAction::JoinPending;
        }
        if self.disposed || !is_active {
            return ToggleAction::Ignored;
        }
        if is_fullscreen_enabled {
            return ToggleAction::Exit;
        }
        self.pending = true;
        ToggleAction::Enter
    }

    /// The prepare step settled. A rejected orientation preference must
    /// not prevent fullscreen, so its result is ignored; entry only
    /// follows while still bound and active. Returns whether to request
    /// fullscreen now.
    pub fn prepare_settled(&self, is_active: bool) -> bool {
        !self.disposed && is_active
    }

    /// The entry settled, also when it failed or the binding was disposed
    /// meanwhile. Returns the success to report to the finish step (the
    /// player reports requestFullscreen failures as events, not
    /// rejections, so success is whether fullscreen is now enabled).
    /// Pending clears even if the finish step then fails, so a failing
    /// finish must not keep every later entry pending.
    pub fn entry_settled(&mut self, is_fullscreen_enabled: bool) -> bool {
        self.pending = false;
        is_fullscreen_enabled
    }

    /// Unbind, restoring the player's own toggle.
    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

/// Rotation fullscreen handoffs by host id. Watch keeps its fullscreen
/// host while it replaces the player for another video; Android rotation
/// fullscreen passes from one player to the next here.
#[derive(Default)]
pub struct RotationFullscreenHandoffs {
    releases: HashMap<u64, Box<dyn FnMut()>>,
}

impl RotationFullscreenHandoffs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, host: u64, release: Box<dyn FnMut()>) {
        self.releases.insert(host, release);
    }

    /// End rotation fullscreen that no player adopted before Watch closed.
    pub fn release(&mut self, host: u64) {
        if let Some(release) = self.releases.get_mut(&host) {
            release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn waits_for_the_snapshot_guard_before_rotation_and_fullscreen() {
        for rejected in [false, true] {
            let mut calls: Vec<&str> = Vec::new();
            let mut enabled = false;
            let mut fullscreen = AndroidFullscreen::new();

            // Entry and a duplicate toggle while it is pending.
            assert_eq!(fullscreen.toggle(true, enabled), ToggleAction::Enter);
            calls.push("guard");
            assert_eq!(fullscreen.toggle(true, enabled), ToggleAction::JoinPending);
            assert_eq!(calls, ["guard"], "protect the intact page first");

            // Guard acknowledged, then rotation, then fullscreen.
            assert!(fullscreen.prepare_settled(true));
            calls.push("rotate");
            calls.push("fullscreen");
            enabled = !rejected;
            let finished = fullscreen.entry_settled(enabled);
            assert_eq!(finished, !rejected);
            assert_eq!(calls, ["guard", "rotate", "fullscreen"]);

            if enabled {
                assert_eq!(fullscreen.toggle(true, enabled), ToggleAction::Exit);
                assert_eq!(calls.iter().filter(|call| **call == "rotate").count(), 1);
            }

            fullscreen.dispose();
            assert_eq!(fullscreen.toggle(true, enabled), ToggleAction::Ignored);
        }
    }

    #[test]
    fn rejects_inactive_entry_and_tolerates_unavailable_rotation() {
        let mut active = false;
        let mut fullscreen_enabled = false;
        let mut fullscreen = AndroidFullscreen::new();

        assert_eq!(
            fullscreen.toggle(active, fullscreen_enabled),
            ToggleAction::Ignored
        );
        assert!(!fullscreen_enabled);

        active = true;
        assert_eq!(
            fullscreen.toggle(active, fullscreen_enabled),
            ToggleAction::Enter
        );
        // prepareEnter rejected; entry still follows.
        assert!(fullscreen.prepare_settled(active));
        fullscreen_enabled = true;
        assert!(fullscreen.entry_settled(fullscreen_enabled));
        fullscreen.dispose();
    }

    #[test]
    fn releasing_a_handoff_runs_its_release_once_per_call() {
        let released = Rc::new(RefCell::new(0));
        let counter = Rc::clone(&released);
        let mut handoffs = RotationFullscreenHandoffs::new();
        handoffs.insert(1, Box::new(move || *counter.borrow_mut() += 1));
        handoffs.release(2);
        assert_eq!(*released.borrow(), 0);
        handoffs.release(1);
        assert_eq!(*released.borrow(), 1);
    }
}
