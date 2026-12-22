//! Port of `src/renderer/composables/useContextMenuHold.js`. There
//! is no JavaScript unit test for this module; the tests below cover
//! the branches of the source composable.
//!
//! The caller owns the DOM and the hold timer: it reports whether a
//! press target sits inside [`EXCLUDED_SELECTOR`], starts the pointer
//! hold (`startPointerHold` in `src/renderer/helpers/pointerHold.js`)
//! for [`MENU_HOLD_DELAY_MS`] when told to, opens the menu when the
//! hold fires, and installs the capture-phase click, pointerdown, and
//! keydown listeners while click suppression is armed.

/// How long a touch press holds before the menu opens
/// (`MENU_HOLD_DELAY` in `src/renderer/helpers/pointerHold.js`).
pub const MENU_HOLD_DELAY_MS: u64 = 500;

/// Presses starting inside these never hold for the menu; the caller
/// evaluates the source's `closest` check against this selector.
pub const EXCLUDED_SELECTOR: &str =
    "button, .channelName, [role=\"dialog\"], [role=\"menu\"], .iconDropdown";

/// The kind of pointer a press or click came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerType {
    Touch,
    Mouse,
    Pen,
    Other,
}

/// What a press starting on a result card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartOutcome {
    /// A previous hold is always cancelled first.
    pub cancel_previous: bool,
    /// Start a hold that opens the menu after [`MENU_HOLD_DELAY_MS`].
    pub start_hold: bool,
}

/// What a click does while suppression is armed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickOutcome {
    /// Not armed; the click is none of this module's business.
    Ignore,
    /// A click without a pointer, like a gamepad's A in a menu its Y
    /// opened, is a choice in the menu: let it through and disarm.
    AllowAndReset,
    /// A finger's release following a hold: prevent the click, stop
    /// it reaching other handlers, and disarm.
    SuppressAndReset,
}

/// What a drag starting on the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragStartOutcome {
    /// Android starts dragging a held link before the hold opens the
    /// menu, and the drag preview then follows the finger over the
    /// menu: prevent the drag, keeping the hold.
    PreventDefault,
    /// Any other pointer cancels the hold instead.
    CancelHold,
}

/// The shared touch-hold state of one result card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContextMenuHold {
    holding: bool,
    // The last press's pointer type; the source never clears it, so
    // it still decides a drag after the hold was cancelled or reset.
    pointer_type: Option<PointerType>,
    suppressing_click: bool,
}

impl ContextMenuHold {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_holding(&self) -> bool {
        self.holding
    }

    pub fn is_suppressing_click(&self) -> bool {
        self.suppressing_click
    }

    /// A press starts. Only a primary touch outside the excluded
    /// controls holds for the menu.
    pub fn start(
        &mut self,
        pointer_type: PointerType,
        is_primary: bool,
        target_excluded: bool,
    ) -> StartOutcome {
        self.holding = false;
        self.pointer_type = Some(pointer_type);
        let start_hold = pointer_type == PointerType::Touch && is_primary && !target_excluded;
        self.holding = start_hold;
        StartOutcome {
            cancel_previous: true,
            start_hold,
        }
    }

    /// The held pointer moved; `cancelled` is the pointer hold's
    /// verdict that it wandered too far to count as a hold.
    pub fn on_move(&mut self, cancelled: bool) {
        if cancelled {
            self.holding = false;
        }
    }

    /// Cancels the hold, if any.
    pub fn cancel(&mut self) {
        self.holding = false;
    }

    /// The hold opened the menu: cancel it and arm click suppression
    /// for the finger's release.
    pub fn suppress_next_click(&mut self) {
        self.holding = false;
        self.suppressing_click = true;
    }

    /// A capture-phase click while suppression may be armed.
    /// `pointer_type` is `None` for a click without one, and `detail`
    /// is the click count the source reads.
    pub fn on_click(&mut self, detail: u32, pointer_type: Option<PointerType>) -> ClickOutcome {
        if !self.suppressing_click {
            return ClickOutcome::Ignore;
        }
        self.reset();
        if detail == 0 && pointer_type.is_none() {
            ClickOutcome::AllowAndReset
        } else {
            ClickOutcome::SuppressAndReset
        }
    }

    /// A capture-phase pointerdown or keydown, which disarms click
    /// suppression. Returns whether it was armed, so the caller knows
    /// to remove its listeners.
    pub fn on_reset_trigger(&mut self) -> bool {
        let was_suppressing = self.suppressing_click;
        self.reset();
        was_suppressing
    }

    /// A drag starts on the card.
    pub fn on_drag_start(&mut self) -> DragStartOutcome {
        if self.pointer_type == Some(PointerType::Touch) {
            DragStartOutcome::PreventDefault
        } else {
            self.holding = false;
            DragStartOutcome::CancelHold
        }
    }

    /// Unmount, or any full reset: cancel the hold and disarm click
    /// suppression.
    pub fn reset(&mut self) {
        self.holding = false;
        self.suppressing_click = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_primary_touch_outside_excluded_controls_holds() {
        let mut hold = ContextMenuHold::new();
        assert_eq!(
            hold.start(PointerType::Touch, true, false),
            StartOutcome {
                cancel_previous: true,
                start_hold: true,
            }
        );
        assert!(hold.is_holding());
        for (pointer_type, is_primary, excluded) in [
            (PointerType::Mouse, true, false),
            (PointerType::Pen, true, false),
            (PointerType::Touch, false, false),
            (PointerType::Touch, true, true),
        ] {
            let outcome = hold.start(pointer_type, is_primary, excluded);
            assert!(outcome.cancel_previous);
            assert!(!outcome.start_hold);
            assert!(!hold.is_holding());
        }
    }

    #[test]
    fn movement_and_cancel_end_the_hold() {
        let mut hold = ContextMenuHold::new();
        hold.start(PointerType::Touch, true, false);
        hold.on_move(false);
        assert!(hold.is_holding());
        hold.on_move(true);
        assert!(!hold.is_holding());
        hold.start(PointerType::Touch, true, false);
        hold.cancel();
        assert!(!hold.is_holding());
    }

    #[test]
    fn the_release_click_is_suppressed_but_a_pointerless_one_is_not() {
        let mut hold = ContextMenuHold::new();
        // Not armed yet.
        assert_eq!(
            hold.on_click(1, Some(PointerType::Touch)),
            ClickOutcome::Ignore
        );
        hold.start(PointerType::Touch, true, false);
        hold.suppress_next_click();
        assert!(!hold.is_holding());
        assert!(hold.is_suppressing_click());
        assert_eq!(
            hold.on_click(1, Some(PointerType::Touch)),
            ClickOutcome::SuppressAndReset
        );
        assert!(!hold.is_suppressing_click());
        // A gamepad-style click chooses in the menu.
        hold.suppress_next_click();
        assert_eq!(hold.on_click(0, None), ClickOutcome::AllowAndReset);
        // A pointerless click with a count, and a counted-out click
        // with a pointer, are still the release.
        hold.suppress_next_click();
        assert_eq!(hold.on_click(1, None), ClickOutcome::SuppressAndReset);
        hold.suppress_next_click();
        assert_eq!(
            hold.on_click(0, Some(PointerType::Touch)),
            ClickOutcome::SuppressAndReset
        );
    }

    #[test]
    fn pointerdown_or_keydown_disarms_suppression() {
        let mut hold = ContextMenuHold::new();
        assert!(!hold.on_reset_trigger());
        hold.suppress_next_click();
        assert!(hold.on_reset_trigger());
        assert!(!hold.is_suppressing_click());
        assert_eq!(
            hold.on_click(1, Some(PointerType::Touch)),
            ClickOutcome::Ignore
        );
    }

    #[test]
    fn a_touch_drag_is_prevented_and_keeps_the_hold() {
        let mut hold = ContextMenuHold::new();
        hold.start(PointerType::Touch, true, false);
        assert_eq!(hold.on_drag_start(), DragStartOutcome::PreventDefault);
        assert!(hold.is_holding());
        // The last pointer type sticks after a reset, as in the
        // source, so a later drag is still prevented.
        hold.reset();
        assert_eq!(hold.on_drag_start(), DragStartOutcome::PreventDefault);
    }

    #[test]
    fn a_non_touch_drag_cancels_the_hold() {
        let mut hold = ContextMenuHold::new();
        // No press yet.
        assert_eq!(hold.on_drag_start(), DragStartOutcome::CancelHold);
        hold.start(PointerType::Mouse, true, false);
        assert_eq!(hold.on_drag_start(), DragStartOutcome::CancelHold);
        assert!(!hold.is_holding());
    }
}
