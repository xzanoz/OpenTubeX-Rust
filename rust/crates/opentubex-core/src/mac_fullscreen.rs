//! Port of `src/renderer/helpers/player/macFullscreen.js` with the guarded
//! toggle from `fullscreenToggle.js` it builds on. The async Shaka controls
//! become a state machine: the caller performs the window/element switches
//! the returned actions ask for and reports each step back. Restoring
//! Shaka's own toggle (and its compiled alias) stays with the caller.
//! The unit tests below mirror `tests/unit/mac-fullscreen.test.mjs`.

/// What a toggle request should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleAction {
    /// An entry is already pending; join it instead of starting another.
    JoinPending,
    /// Disposed or inactive: do nothing. (After disposal the macOS wrapper
    /// reports `ToggleElement` instead, as Shaka's toggle is restored.)
    Noop,
    /// Already fullscreen (or disposed): leaving stays Shaka's own toggle.
    ToggleElement,
    /// Run the `before` step; the element entry only follows when it
    /// resolves to a truthy value.
    Enter,
}

/// Replaces Shaka's fullscreen toggle with one that prepares entering
/// fullscreen first. While an entry is pending, toggling again joins it
/// instead of starting another.
#[derive(Debug, Default)]
pub struct GuardedFullscreenToggle {
    pending: bool,
    disposed: bool,
}

impl GuardedFullscreenToggle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    pub fn toggle(&mut self, is_fullscreen_enabled: bool, is_active: bool) -> ToggleAction {
        if self.pending {
            return ToggleAction::JoinPending;
        }
        if self.disposed || !is_active {
            return ToggleAction::Noop;
        }
        if is_fullscreen_enabled {
            return ToggleAction::ToggleElement;
        }
        self.pending = true;
        ToggleAction::Enter
    }

    /// The `before` step settled. Returns whether the element entry should
    /// follow: only when it resolved truthy and the binding is still live.
    pub fn before_settled(&self, before_ok: bool, is_active: bool) -> bool {
        before_ok && !self.disposed && is_active
    }

    /// The entry settled, also when it failed or the binding was disposed
    /// meanwhile. `after` is the settle step's outcome; a failing `after`
    /// must not keep every later entry pending, so the pending flag clears
    /// either way and the error still propagates.
    pub fn entry_settled(&mut self, after: Result<(), String>) -> Result<(), String> {
        self.pending = false;
        after
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

/// When a page element requests fullscreen, Electron starts the window's
/// switch to fullscreen and keeps the page fullscreen until macOS reports
/// that the switch ended. macOS can fail to report it, which leaves the
/// video fullscreen inside a normal window with no way out but the green
/// window button. Switching the window first, as View > Toggle fullscreen
/// does, leaves the element's request no window switch to wait for.
#[derive(Debug, Default)]
pub struct MacFullscreen {
    guarded: GuardedFullscreenToggle,
}

impl MacFullscreen {
    pub fn new() -> Self {
        Self::default()
    }

    /// `Enter` means: switch the window to fullscreen first, then report
    /// back with [`MacFullscreen::window_switch_settled`].
    pub fn toggle(&mut self, is_fullscreen_enabled: bool) -> ToggleAction {
        if self.guarded.is_pending() {
            return ToggleAction::JoinPending;
        }
        if self.guarded.is_disposed() {
            // Cleanup restored Shaka's own toggle.
            return ToggleAction::ToggleElement;
        }
        self.guarded.toggle(is_fullscreen_enabled, true)
    }

    /// The window switch settled; returns whether to request element
    /// fullscreen now. When it returns false the caller still reports
    /// [`MacFullscreen::entry_settled`], as the settle step runs either way.
    pub fn window_switch_settled(&self, switched: bool) -> bool {
        self.guarded.before_settled(switched, true)
    }

    /// The entry settled. Returns whether to leave the window fullscreen
    /// that was entered for a video that didn't follow, because the player
    /// closed or the element request failed. `leave` is that step's outcome
    /// when it was needed; its error propagates without wedging later
    /// entries.
    pub fn entry_settled(
        &mut self,
        is_fullscreen_enabled: bool,
        leave: Result<(), String>,
    ) -> Result<bool, String> {
        let leave_window = self.guarded.is_disposed() || !is_fullscreen_enabled;
        self.guarded
            .entry_settled(if leave_window { leave } else { Ok(()) })?;
        Ok(leave_window)
    }

    pub fn dispose(&mut self) {
        self.guarded.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_requests_element_fullscreen_only_after_the_window_finished_switching() {
        let mut calls: Vec<&str> = Vec::new();
        let mut enabled = false;
        let mut element_fails = false;
        let mut mac = MacFullscreen::new();

        // Entry: the window switch starts; a duplicate toggle joins it.
        assert_eq!(mac.toggle(enabled), ToggleAction::Enter);
        calls.push("window");
        assert_eq!(mac.toggle(enabled), ToggleAction::JoinPending);
        assert_eq!(calls, ["window"]);
        assert!(mac.window_switch_settled(true));
        calls.push("element");
        if !element_fails {
            enabled = !enabled;
        }
        assert_eq!(mac.entry_settled(enabled, Ok(())), Ok(false));
        assert_eq!(calls, ["window", "element"]);

        // Leaving needs no window switch: the main process follows the element.
        assert_eq!(mac.toggle(enabled), ToggleAction::ToggleElement);
        calls.push(if enabled { "exit" } else { "element" });
        enabled = !enabled;
        assert_eq!(calls, ["window", "element", "exit"]);

        // An unfinished window switch would leave the element stuck in fullscreen.
        calls.clear();
        assert_eq!(mac.toggle(enabled), ToggleAction::Enter);
        calls.push("window");
        assert!(!mac.window_switch_settled(false));
        if mac.entry_settled(enabled, Ok(())).unwrap() {
            calls.push("leave window");
        }
        assert_eq!(calls, ["window", "leave window"]);

        // A window that went fullscreen for an element that didn't follow leaves it.
        calls.clear();
        element_fails = true;
        assert_eq!(mac.toggle(enabled), ToggleAction::Enter);
        calls.push("window");
        assert!(mac.window_switch_settled(true));
        calls.push("element");
        if !element_fails {
            enabled = !enabled;
        }
        if mac.entry_settled(enabled, Ok(())).unwrap() {
            calls.push("leave window");
        }
        assert_eq!(calls, ["window", "element", "leave window"]);

        // Cleanup restores Shaka's own toggle.
        mac.dispose();
        assert_eq!(mac.toggle(enabled), ToggleAction::ToggleElement);
    }

    #[test]
    fn a_failing_settle_step_does_not_keep_later_fullscreen_entries_pending() {
        let mut guarded = GuardedFullscreenToggle::new();
        let mut entries = 0;

        assert_eq!(guarded.toggle(false, true), ToggleAction::Enter);
        assert!(guarded.before_settled(true, true));
        entries += 1;
        assert_eq!(
            guarded.entry_settled(Err("settle failed".to_string())),
            Err("settle failed".to_string())
        );

        assert_eq!(guarded.toggle(false, true), ToggleAction::Enter);
        assert!(guarded.before_settled(true, true));
        entries += 1;
        assert_eq!(guarded.entry_settled(Ok(())), Ok(()));
        assert_eq!(entries, 2);
    }
}
