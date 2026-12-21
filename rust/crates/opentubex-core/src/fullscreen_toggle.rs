//! Guarded fullscreen toggle, ported from
//! `src/renderer/helpers/player/fullscreenToggle.js`.
//!
//! Replacing Shaka's toggle and the promises around it stay with the
//! caller; this is the state machine that decides what a toggle does.
//! While an entry is pending, toggling again returns it instead of
//! starting another. Leaving fullscreen stays Shaka's own.
//! The unit tests mirror `tests/unit/mac-fullscreen.test.mjs`.

/// What one call of the guarded toggle should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleAction {
    /// An entry is already pending: return its promise.
    ReturnPending,
    /// Disposed or inactive: resolve without toggling.
    ResolveImmediately,
    /// Already fullscreen: call Shaka's own toggle to leave.
    LeaveFullscreen,
    /// Start an entry: run `before`, then toggle if
    /// [`GuardedFullscreenToggle::entry_should_toggle`] allows, and settle
    /// with [`GuardedFullscreenToggle::finish_entry`] either way.
    StartEntry,
}

/// The pending/disposed state of one guarded fullscreen toggle binding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GuardedFullscreenToggle {
    pending: bool,
    disposed: bool,
}

impl GuardedFullscreenToggle {
    pub fn new() -> Self {
        Self::default()
    }

    /// One toggle call. `is_active` is the binding's activity check and
    /// `is_fullscreen_enabled` is Shaka's.
    pub fn toggle(&mut self, is_active: bool, is_fullscreen_enabled: bool) -> ToggleAction {
        if self.pending {
            return ToggleAction::ReturnPending;
        }
        if self.disposed || !is_active {
            return ToggleAction::ResolveImmediately;
        }
        if is_fullscreen_enabled {
            return ToggleAction::LeaveFullscreen;
        }
        self.pending = true;
        ToggleAction::StartEntry
    }

    /// After `before` settled: the entry only follows when it resolved to a
    /// truthy value and the binding is still live and active.
    pub fn entry_should_toggle(&self, before_truthy: bool, is_active: bool) -> bool {
        before_truthy && !self.disposed && is_active
    }

    /// Settles a started entry, also when it failed or the binding was
    /// disposed meanwhile: runs `after` with whether it was disposed, and
    /// clears the pending entry even when `after` fails, so a failing
    /// settle step does not keep every later entry pending.
    pub fn finish_entry<E>(&mut self, after: impl FnOnce(bool) -> Result<(), E>) -> Result<(), E> {
        let result = after(self.disposed);
        self.pending = false;
        result
    }

    /// Disposes the binding; the caller restores Shaka's toggle.
    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_entry_is_returned_instead_of_starting_another() {
        let mut toggle = GuardedFullscreenToggle::new();
        assert_eq!(toggle.toggle(true, false), ToggleAction::StartEntry);
        assert!(toggle.is_pending());
        assert_eq!(toggle.toggle(true, false), ToggleAction::ReturnPending);
        // Even once fullscreen would report enabled, the pending entry wins.
        assert_eq!(toggle.toggle(true, true), ToggleAction::ReturnPending);
        toggle
            .finish_entry(|disposed| {
                assert!(!disposed);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert!(!toggle.is_pending());
    }

    #[test]
    fn leaving_and_inactive_toggles_do_not_start_an_entry() {
        let mut toggle = GuardedFullscreenToggle::new();
        assert_eq!(toggle.toggle(true, true), ToggleAction::LeaveFullscreen);
        assert_eq!(
            toggle.toggle(false, false),
            ToggleAction::ResolveImmediately
        );
        assert!(!toggle.is_pending());
        toggle.dispose();
        assert_eq!(toggle.toggle(true, false), ToggleAction::ResolveImmediately);
    }

    #[test]
    fn the_entry_only_follows_a_truthy_before_while_live_and_active() {
        let mut toggle = GuardedFullscreenToggle::new();
        assert_eq!(toggle.toggle(true, false), ToggleAction::StartEntry);
        assert!(toggle.entry_should_toggle(true, true));
        assert!(!toggle.entry_should_toggle(false, true));
        assert!(!toggle.entry_should_toggle(true, false));
        toggle.dispose();
        assert!(!toggle.entry_should_toggle(true, true));
        // The settle step still runs, told it was disposed meanwhile.
        let mut settled = None;
        toggle
            .finish_entry(|disposed| {
                settled = Some(disposed);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(settled, Some(true));
    }

    #[test]
    fn a_failing_settle_step_does_not_keep_later_entries_pending() {
        // Mirrors the mac-fullscreen test: the first entry's `after` throws,
        // the second entry still runs.
        let mut toggle = GuardedFullscreenToggle::new();
        let mut entries = 0;
        let mut fail_after = true;
        for _ in 0..2 {
            assert_eq!(toggle.toggle(true, false), ToggleAction::StartEntry);
            entries += 1;
            let result = toggle.finish_entry(|_| {
                if fail_after {
                    Err("settle failed")
                } else {
                    Ok(())
                }
            });
            if fail_after {
                assert_eq!(result, Err("settle failed"));
                fail_after = false;
            } else {
                assert_eq!(result, Ok(()));
            }
            assert!(!toggle.is_pending());
        }
        assert_eq!(entries, 2);
    }
}
