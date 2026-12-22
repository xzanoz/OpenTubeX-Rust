//! Pointer holds, ported from `src/renderer/helpers/pointerHold.js`:
//! a press that stays down and still long enough picks up a tab or
//! card, or opens a context menu, and the click of releasing a hold
//! or drag is skipped. There is no JavaScript unit test for this
//! module, so the tests below cover the source branches.
//!
//! Caller boundary: the caller owns the pointer events, the timer
//! (`setTimeout` for the chosen delay), running `onHold`, and the
//! window listeners that suppress the release click. This module only
//! decides whether a hold is still pending, whether a move abandons
//! it, and whether a click is the release's click.

/// How long a press picks up a tab or card to drag it, in milliseconds.
pub const DRAG_HOLD_DELAY_MS: u64 = 400;
/// How long a press opens a context menu or another secondary action,
/// in milliseconds.
pub const MENU_HOLD_DELAY_MS: u64 = 500;
/// How far a held pointer may wander, in CSS pixels, before the hold
/// counts as a scroll or drag instead.
pub const HOLD_TOLERANCE: f64 = 10.0;

/// One press being held. The caller starts its timer for the delay it
/// chose ([`DRAG_HOLD_DELAY_MS`] or [`MENU_HOLD_DELAY_MS`]) when the
/// hold is created, feeds the press's moves to
/// [`PointerHold::move_pointer`], reports the timer through
/// [`PointerHold::timer_fired`], and ends the hold with
/// [`PointerHold::cancel`] when the press is released or cancelled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerHold {
    pointer_id: i64,
    start_x: f64,
    start_y: f64,
    tolerance: f64,
    pending: bool,
}

impl PointerHold {
    /// Starts a hold for the press `pointer_id` at (`client_x`,
    /// `client_y`), with the default [`HOLD_TOLERANCE`].
    pub fn new(pointer_id: i64, client_x: f64, client_y: f64) -> Self {
        Self::with_tolerance(pointer_id, client_x, client_y, HOLD_TOLERANCE)
    }

    /// Starts a hold with a caller-chosen tolerance, in CSS pixels.
    pub fn with_tolerance(pointer_id: i64, client_x: f64, client_y: f64, tolerance: f64) -> Self {
        Self {
            pointer_id,
            start_x: client_x,
            start_y: client_y,
            tolerance,
            pending: true,
        }
    }

    /// Whether the hold has neither run nor been abandoned yet.
    pub fn pending(&self) -> bool {
        self.pending
    }

    /// The caller's timer fired. Returns whether to run `onHold` now:
    /// only a still-pending hold runs, and it stops being pending
    /// before `onHold`, as the JavaScript clears its timer first.
    pub fn timer_fired(&mut self) -> bool {
        if !self.pending {
            return false;
        }
        self.pending = false;
        true
    }

    /// The press moved. Returns true if this move abandoned the
    /// pending hold, which the caller answers by clearing its timer.
    /// Moves of another pointer, moves within the tolerance of where
    /// the press started, and moves after the hold ran or was
    /// abandoned change nothing.
    pub fn move_pointer(&mut self, pointer_id: i64, client_x: f64, client_y: f64) -> bool {
        if !self.pending || pointer_id != self.pointer_id {
            return false;
        }
        let distance = (client_x - self.start_x).hypot(client_y - self.start_y);
        // Written as the JavaScript's `distance <= tolerance` guard, so
        // a NaN distance abandons the hold there and here alike.
        if distance <= self.tolerance {
            return false;
        }
        self.cancel();
        true
    }

    /// Ends the hold without running it; the caller clears its timer.
    /// Cancelling a hold that already ran or was abandoned is a no-op,
    /// as clearing an already-cleared timer is.
    pub fn cancel(&mut self) {
        self.pending = false;
    }
}

/// The window listeners the release-click suppression registers, as
/// (event name, capture). The caller adds them when arming and removes
/// all three when the suppression stops, as the JavaScript does.
pub const RELEASE_CLICK_LISTENERS: [(&str, bool); 3] =
    [("click", true), ("pointerdown", true), ("blur", false)];

/// What a click did while the release click was being suppressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseClick {
    /// Not armed: the click is none of this module's business.
    NotArmed,
    /// A keyboard activation (`detail === 0`) is never the release's
    /// click; it passes and the suppression stays armed.
    PassThrough,
    /// The release's click: the caller calls `preventDefault` and
    /// `stopPropagation` on it, and the suppression stops.
    Suppress,
}

/// Suppressing the click of releasing a hold or a drag, even a
/// cancelled one, which would otherwise click the element it started
/// on. The release's click is skipped until the next press: Android's
/// WebView can dispatch it after timers that the release queued, so
/// this is not a timer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReleaseClickSuppressor {
    armed: bool,
}

impl ReleaseClickSuppressor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Arms the suppression; the caller registers
    /// [`RELEASE_CLICK_LISTENERS`] on the window.
    pub fn arm(&mut self) {
        self.armed = true;
    }

    /// Whether the suppression is armed.
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// A click arrived. `detail` is the click event's `detail`: 0 for
    /// keyboard activations, which are never the release's click.
    pub fn click(&mut self, detail: i64) -> ReleaseClick {
        if !self.armed {
            return ReleaseClick::NotArmed;
        }
        if detail == 0 {
            return ReleaseClick::PassThrough;
        }
        self.armed = false;
        ReleaseClick::Suppress
    }

    /// The next press started. A release without a click, such as one
    /// away from the element or in another window, leaves the next
    /// press's click alone, so the suppression stops here.
    pub fn pointer_down(&mut self) {
        self.armed = false;
    }

    /// The window blurred; the suppression stops.
    pub fn blur(&mut self) {
        self.armed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_press_runs_the_hold_when_the_timer_fires() {
        let mut hold = PointerHold::new(1, 100.0, 100.0);
        assert!(hold.pending());
        assert!(!hold.move_pointer(1, 105.0, 103.0));
        assert!(hold.pending());
        assert!(hold.timer_fired());
        assert!(!hold.pending());
        // The timer runs `onHold` once.
        assert!(!hold.timer_fired());
    }

    #[test]
    fn wandering_beyond_the_tolerance_abandons_the_hold() {
        let mut hold = PointerHold::new(1, 0.0, 0.0);
        // Exactly at the tolerance is still within it.
        assert!(!hold.move_pointer(1, 6.0, 8.0));
        assert!(hold.pending());
        assert!(hold.move_pointer(1, 6.0, 8.1));
        assert!(!hold.pending());
        assert!(!hold.timer_fired());
        // Later moves abandon nothing more.
        assert!(!hold.move_pointer(1, 100.0, 100.0));
    }

    #[test]
    fn another_pointer_neither_moves_nor_abandons_the_hold() {
        let mut hold = PointerHold::new(1, 0.0, 0.0);
        assert!(!hold.move_pointer(2, 100.0, 100.0));
        assert!(hold.pending());
        assert!(hold.timer_fired());
    }

    #[test]
    fn cancelling_before_the_timer_prevents_the_hold() {
        let mut hold = PointerHold::with_tolerance(7, 10.0, 10.0, 4.0);
        assert!(hold.move_pointer(7, 15.0, 10.0));
        let mut hold = PointerHold::new(7, 10.0, 10.0);
        hold.cancel();
        hold.cancel();
        assert!(!hold.pending());
        assert!(!hold.timer_fired());
        assert!(!hold.move_pointer(7, 100.0, 100.0));
    }

    #[test]
    fn a_nan_move_abandons_the_hold_as_in_javascript() {
        let mut hold = PointerHold::new(1, 0.0, 0.0);
        assert!(hold.move_pointer(1, f64::NAN, 0.0));
        assert!(!hold.pending());
    }

    #[test]
    fn the_release_click_is_suppressed_once() {
        let mut suppressor = ReleaseClickSuppressor::new();
        assert_eq!(suppressor.click(1), ReleaseClick::NotArmed);

        suppressor.arm();
        assert!(suppressor.armed());
        assert_eq!(suppressor.click(1), ReleaseClick::Suppress);
        assert!(!suppressor.armed());
        assert_eq!(suppressor.click(1), ReleaseClick::NotArmed);
    }

    #[test]
    fn keyboard_activations_pass_and_stay_armed() {
        let mut suppressor = ReleaseClickSuppressor::new();
        suppressor.arm();
        assert_eq!(suppressor.click(0), ReleaseClick::PassThrough);
        assert!(suppressor.armed());
        assert_eq!(suppressor.click(2), ReleaseClick::Suppress);
    }

    #[test]
    fn the_next_press_or_a_blur_disarms_the_suppression() {
        let mut suppressor = ReleaseClickSuppressor::new();
        suppressor.arm();
        suppressor.pointer_down();
        assert_eq!(suppressor.click(1), ReleaseClick::NotArmed);

        suppressor.arm();
        suppressor.blur();
        assert_eq!(suppressor.click(1), ReleaseClick::NotArmed);
    }
}
