//! Port of `src/renderer/components/TabBar/useHoldAction.js`.
//!
//! Caller boundary: the pointer-hold timer (`startPointerHold`), the light
//! haptic, DOM events, and running the tap/hold actions stay with the
//! caller. This module keeps the pure state machine: each handler returns
//! whether the caller should start the hold timer, forward a move, run the
//! hold action, prevent the key default, or run the tap.
//!
//! No JS test covers this composable, so the tests below follow the source
//! branches directly.

/// `DRAG_HOLD_DELAY` from `src/renderer/helpers/pointerHold.js`: the tab
/// cards beside the button pick up after this long.
pub const DRAG_HOLD_DELAY_MS: u64 = 400;

/// A button whose tap runs one action and whose hold, context menu, or
/// ContextMenu key runs another, like the tab cards' actions menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoldAction {
    /// A pointer hold timer is running.
    press_active: bool,
    /// The hold action ran for this press, so its ending click is skipped.
    held: bool,
}

impl HoldAction {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn press_active(&self) -> bool {
        self.press_active
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// pointerup / pointercancel / pointerleave: cancel the hold timer.
    pub fn cancel(&mut self) {
        self.press_active = false;
    }

    fn run_hold(&mut self) -> bool {
        self.cancel();
        self.held = true;
        true
    }

    /// pointerdown. Returns whether to start the hold timer
    /// ([`DRAG_HOLD_DELAY_MS`]); only the primary button starts one.
    pub fn start(&mut self, button: i32) -> bool {
        self.held = false;
        self.cancel();
        if button != 0 {
            return false;
        }
        self.press_active = true;
        true
    }

    /// pointermove. A finger that slides off the button scrolls or drags
    /// instead; returns whether to forward the move to the hold timer.
    pub fn move_press(&self) -> bool {
        self.press_active
    }

    /// The hold timer fired: the caller plays the light haptic and runs
    /// the hold action.
    pub fn hold_fired(&mut self) -> bool {
        self.run_hold()
    }

    /// Android also reports a touch hold as a context menu after the timer,
    /// so an already-open hold view is not run again. Returns whether to
    /// run the hold action.
    pub fn context_menu(&mut self, is_hold_open: bool) -> bool {
        if is_hold_open {
            false
        } else {
            self.run_hold()
        }
    }

    /// Returns whether the key is the ContextMenu key or Shift+F10, in
    /// which case the caller prevents the default and runs the hold action.
    pub fn keydown(&mut self, key: &str, shift_key: bool) -> bool {
        if key != "ContextMenu" && !(shift_key && key == "F10") {
            return false;
        }
        self.run_hold()
    }

    /// Skips only the click that ends a pointer hold. Keyboard clicks
    /// (detail 0) always tap, even right after the ContextMenu key.
    /// Returns whether to run the tap action.
    pub fn click(&mut self, detail: i32) -> bool {
        let ends_hold = self.held && detail != 0;
        self.held = false;
        !ends_hold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_press_starts_the_hold_timer() {
        let mut action = HoldAction::new();
        assert!(action.start(0));
        assert!(action.press_active());
        assert!(action.move_press());
        action.cancel();
        assert!(!action.press_active());
        assert!(!action.move_press());
        // Non-primary buttons never start a hold.
        assert!(!action.start(2));
        assert!(!action.press_active());
    }

    #[test]
    fn tap_click_runs_and_clears_held() {
        let mut action = HoldAction::new();
        assert!(action.start(0));
        action.cancel();
        assert!(action.click(1));
        assert!(!action.held());
    }

    #[test]
    fn click_ending_a_hold_is_skipped_once() {
        let mut action = HoldAction::new();
        assert!(action.start(0));
        assert!(action.hold_fired());
        assert!(!action.press_active());
        assert!(action.held());
        assert!(!action.click(1));
        // The next click taps again.
        assert!(action.click(1));
    }

    #[test]
    fn new_press_resets_held() {
        let mut action = HoldAction::new();
        assert!(action.context_menu(false));
        assert!(action.held());
        assert!(action.start(0));
        assert!(!action.held());
    }

    #[test]
    fn context_menu_does_not_rerun_an_open_hold() {
        let mut action = HoldAction::new();
        assert!(!action.context_menu(true));
        assert!(!action.held());
        assert!(action.context_menu(false));
        assert!(action.held());
    }

    #[test]
    fn context_menu_keys_run_hold_others_do_not() {
        let mut action = HoldAction::new();
        assert!(action.keydown("ContextMenu", false));
        assert!(action.keydown("F10", true));
        assert!(!action.keydown("F10", false));
        assert!(!action.keydown("Enter", true));
    }

    #[test]
    fn keyboard_click_always_taps() {
        let mut action = HoldAction::new();
        assert!(action.keydown("ContextMenu", false));
        // detail 0: keyboard click right after the ContextMenu key.
        assert!(action.click(0));
        assert!(!action.held());
    }
}
