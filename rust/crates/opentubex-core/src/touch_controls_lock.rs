//! Port of the pure state machine in
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useTouchControlsLock.js`.
//!
//! Caller boundary: Vue refs, window capture listeners, timers, the unlock
//! button element, and the `onLock`/`onUnlock` callbacks stay with the
//! caller. It feeds events in, applies the returned outcome (stopping and
//! preventing the event, starting or clearing timers), and calls the
//! `*_timer_fired` methods when its timers expire.

/// Every input a touch or a stray press can produce. Escape covers
/// Android's back button, which the app delivers as an Escape key press.
pub const BLOCKED_EVENTS: [&str; 16] = [
    "pointerdown",
    "pointermove",
    "pointerup",
    "pointercancel",
    "touchstart",
    "touchmove",
    "touchend",
    "touchcancel",
    "mousedown",
    "mousemove",
    "mouseup",
    "click",
    "dblclick",
    "contextmenu",
    "wheel",
    "keydown",
];

pub const UNLOCK_BUTTON_TIMEOUT_MS: u64 = 3000;
pub const HOLD_TO_UNLOCK_MS: u64 = 600;
/// The click that follows a completed hold must not reach the unlocked player.
pub const RELEASE_CLICK_TIMEOUT_MS: u64 = 400;
/// Ends the block even if the browser never reports the release.
pub const RELEASE_TIMEOUT_MS: u64 = 5000;

/// Cancelling these would also cancel the click that reveals the button.
pub fn is_click_producing(event_type: &str) -> bool {
    matches!(event_type, "touchstart" | "touchend")
}

/// Whether a point is over the unlock button; edges count, as in the
/// source's `>=`/`<=` comparisons against the bounding rect.
pub fn is_over_unlock_button(
    client_x: f64,
    client_y: f64,
    rect: Option<(f64, f64, f64, f64)>,
) -> bool {
    match rect {
        Some((left, right, top, bottom)) => {
            client_x >= left && client_x <= right && client_y >= top && client_y <= bottom
        }
        None => false,
    }
}

/// One blocked input event, reduced to what the state machine reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct LockEvent<'a> {
    pub event_type: &'a str,
    /// `Some(key)` for keyboard events, `None` otherwise.
    pub key: Option<&'a str>,
    pub cancelable: bool,
    pub pointer_id: i64,
    pub over_unlock_button: bool,
    pub target_in_unlock_button: bool,
}

/// What the caller must do with an event and its timers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockAction {
    None,
    /// Show the button and restart the hide timer.
    ShowUnlockButton,
    /// Start the hold timer; keep the button up (clear the hide timer).
    StartHold,
    /// Clear the hold timer, then show the button (restart hide timer).
    CancelHold,
    /// Unlock; `restore_interface` goes to the caller's `onUnlock`.
    Unlock {
        restore_interface: bool,
    },
    /// Blocking ended; clear the release timer and remove listeners.
    EndBlocking,
    /// Schedule `end_blocking` after [`RELEASE_CLICK_TIMEOUT_MS`].
    ScheduleReleaseClick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockOutcome {
    pub stop_immediate_propagation: bool,
    pub prevent_default: bool,
    pub action: LockAction,
}

const IGNORED: BlockOutcome = BlockOutcome {
    stop_immediate_propagation: false,
    prevent_default: false,
    action: LockAction::None,
};

#[derive(Clone, Debug, Default)]
pub struct TouchControlsLock {
    pub locked: bool,
    pub unlock_button_shown: bool,
    pub unlock_holding: bool,
    /// Input stays blocked after a hold unlocks, until its pointer releases.
    pub blocking_input: bool,
    hold_pointer_id: Option<i64>,
    awaiting_release: bool,
    /// Whether the next click comes from a pointer, not a key or reader.
    pointer_pressed: bool,
}

impl TouchControlsLock {
    pub fn new() -> Self {
        Self::default()
    }

    fn show_unlock_button(&mut self) -> LockAction {
        self.unlock_button_shown = true;
        LockAction::ShowUnlockButton
    }

    /// Returns `true` when the lock engaged; the caller then shows the
    /// button (hide timer) and runs `onLock`.
    pub fn lock(&mut self, is_available: bool) -> bool {
        if self.locked || !is_available {
            return false;
        }
        self.awaiting_release = false;
        self.hold_pointer_id = None;
        self.pointer_pressed = false;
        self.locked = true;
        self.blocking_input = true;
        self.unlock_button_shown = true;
        true
    }

    /// Returns the `restore_interface` flag for `onUnlock`, or `None` when
    /// not locked. The caller clears the hide and hold timers.
    pub fn unlock(&mut self, restore_interface: bool) -> Option<bool> {
        if !self.locked {
            return None;
        }
        self.locked = false;
        self.unlock_button_shown = false;
        self.unlock_holding = false;
        if !self.awaiting_release {
            self.end_blocking();
        }
        Some(restore_interface)
    }

    pub fn end_blocking(&mut self) {
        self.awaiting_release = false;
        self.hold_pointer_id = None;
        self.blocking_input = false;
    }

    pub fn hide_timer_fired(&mut self) {
        self.unlock_button_shown = false;
    }

    /// The hold completed: unlock, but keep blocking until the pointer is
    /// released. The caller schedules `end_blocking` after
    /// [`RELEASE_TIMEOUT_MS`] in case the release never arrives.
    pub fn hold_timer_fired(&mut self) -> Option<bool> {
        self.awaiting_release = true;
        self.unlock(true)
    }

    fn start_hold(&mut self, pointer_id: i64) -> LockAction {
        self.hold_pointer_id = Some(pointer_id);
        self.unlock_holding = true;
        LockAction::StartHold
    }

    fn cancel_hold(&mut self) -> LockAction {
        self.hold_pointer_id = None;
        self.unlock_holding = false;
        self.unlock_button_shown = true;
        LockAction::CancelHold
    }

    pub fn block_input(&mut self, event: LockEvent<'_>) -> BlockOutcome {
        if let Some(key) = event.key {
            if key != "Escape" {
                return IGNORED;
            }
        }
        let mut outcome = BlockOutcome {
            stop_immediate_propagation: true,
            prevent_default: event.cancelable && !is_click_producing(event.event_type),
            action: LockAction::None,
        };

        if !self.locked {
            if event.event_type == "click" {
                self.end_blocking();
                outcome.action = LockAction::EndBlocking;
            } else if matches!(event.event_type, "pointerup" | "pointercancel")
                && self.hold_pointer_id == Some(event.pointer_id)
            {
                self.hold_pointer_id = None;
                outcome.action = LockAction::ScheduleReleaseClick;
            }
            return outcome;
        }

        outcome.action = match event.event_type {
            "pointerdown" => {
                self.pointer_pressed = true;
                if self.hold_pointer_id.is_none()
                    && self.unlock_button_shown
                    && event.over_unlock_button
                {
                    self.start_hold(event.pointer_id)
                } else {
                    LockAction::None
                }
            }
            "pointermove" => {
                if self.hold_pointer_id == Some(event.pointer_id) && !event.over_unlock_button {
                    self.cancel_hold()
                } else {
                    LockAction::None
                }
            }
            "pointercancel" => {
                self.pointer_pressed = false;
                if self.hold_pointer_id == Some(event.pointer_id) {
                    self.cancel_hold()
                } else {
                    LockAction::None
                }
            }
            "pointerup" => {
                if self.hold_pointer_id == Some(event.pointer_id) {
                    self.cancel_hold()
                } else {
                    LockAction::None
                }
            }
            "click" => {
                // Enter, Space, and screen readers press without a pointer,
                // which a stray touch cannot do, so they unlock at once.
                let from_pointer = self.pointer_pressed;
                self.pointer_pressed = false;
                if !from_pointer && event.target_in_unlock_button {
                    self.unlock(true);
                    LockAction::Unlock {
                        restore_interface: true,
                    }
                } else if self.hold_pointer_id.is_none() {
                    self.show_unlock_button()
                } else {
                    LockAction::None
                }
            }
            "keydown" => {
                if self.hold_pointer_id.is_none() {
                    self.show_unlock_button()
                } else {
                    LockAction::None
                }
            }
            _ => LockAction::None,
        };
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(event_type: &str) -> LockEvent<'_> {
        LockEvent {
            event_type,
            cancelable: true,
            ..LockEvent::default()
        }
    }

    fn locked() -> TouchControlsLock {
        let mut lock = TouchControlsLock::new();
        assert!(lock.lock(true));
        lock
    }

    #[test]
    fn lock_requires_availability_and_does_not_relock() {
        let mut lock = TouchControlsLock::new();
        assert!(!lock.lock(false));
        assert!(!lock.locked && !lock.blocking_input);
        assert!(lock.lock(true));
        assert!(lock.locked && lock.blocking_input && lock.unlock_button_shown);
        assert!(!lock.lock(true));
    }

    #[test]
    fn non_escape_keys_pass_through() {
        let mut lock = locked();
        let mut key = event("keydown");
        key.key = Some("a");
        assert_eq!(lock.block_input(key), IGNORED);
        key.key = Some("Escape");
        let outcome = lock.block_input(key);
        assert!(outcome.stop_immediate_propagation && outcome.prevent_default);
        assert_eq!(outcome.action, LockAction::ShowUnlockButton);
    }

    #[test]
    fn click_producing_events_are_not_prevented() {
        let mut lock = locked();
        for event_type in ["touchstart", "touchend"] {
            let outcome = lock.block_input(event(event_type));
            assert!(outcome.stop_immediate_propagation);
            assert!(!outcome.prevent_default, "{event_type}");
        }
        let mut not_cancelable = event("wheel");
        not_cancelable.cancelable = false;
        assert!(!lock.block_input(not_cancelable).prevent_default);
        assert!(lock.block_input(event("wheel")).prevent_default);
    }

    #[test]
    fn hold_unlocks_but_keeps_blocking_until_click() {
        let mut lock = locked();
        let mut down = event("pointerdown");
        down.pointer_id = 7;
        down.over_unlock_button = true;
        assert_eq!(lock.block_input(down).action, LockAction::StartHold);
        assert!(lock.unlock_holding);
        assert_eq!(lock.hold_timer_fired(), Some(true));
        assert!(!lock.locked && lock.blocking_input && !lock.unlock_button_shown);
        // The release schedules the short click block, the click ends it.
        let mut up = event("pointerup");
        up.pointer_id = 7;
        assert_eq!(
            lock.block_input(up).action,
            LockAction::ScheduleReleaseClick
        );
        assert_eq!(
            lock.block_input(event("click")).action,
            LockAction::EndBlocking
        );
        assert!(!lock.blocking_input);
    }

    #[test]
    fn release_from_another_pointer_does_not_end_blocking() {
        let mut lock = locked();
        let mut down = event("pointerdown");
        down.pointer_id = 1;
        down.over_unlock_button = true;
        lock.block_input(down);
        lock.hold_timer_fired();
        let mut up = event("pointerup");
        up.pointer_id = 2;
        assert_eq!(lock.block_input(up).action, LockAction::None);
        assert!(lock.blocking_input);
    }

    #[test]
    fn moving_off_the_button_cancels_the_hold() {
        let mut lock = locked();
        let mut down = event("pointerdown");
        down.pointer_id = 3;
        down.over_unlock_button = true;
        lock.block_input(down);
        let mut mv = event("pointermove");
        mv.pointer_id = 3;
        assert_eq!(lock.block_input(mv).action, LockAction::CancelHold);
        assert!(!lock.unlock_holding && lock.unlock_button_shown);
        // A later pointerup no longer cancels anything.
        let mut up = event("pointerup");
        up.pointer_id = 3;
        assert_eq!(lock.block_input(up).action, LockAction::None);
    }

    #[test]
    fn pointerdown_off_button_or_hidden_button_starts_no_hold() {
        let mut lock = locked();
        let mut down = event("pointerdown");
        down.pointer_id = 1;
        assert_eq!(lock.block_input(down).action, LockAction::None);
        lock.hide_timer_fired();
        down.over_unlock_button = true;
        assert_eq!(lock.block_input(down).action, LockAction::None);
        // Any click while locked reveals the button again.
        assert_eq!(
            lock.block_input(event("click")).action,
            LockAction::ShowUnlockButton
        );
        assert!(lock.unlock_button_shown);
    }

    #[test]
    fn keyboard_click_on_button_unlocks_without_hold() {
        let mut lock = locked();
        let mut click = event("click");
        click.target_in_unlock_button = true;
        assert_eq!(
            lock.block_input(click).action,
            LockAction::Unlock {
                restore_interface: true
            }
        );
        assert!(!lock.locked && !lock.blocking_input);
    }

    #[test]
    fn pointer_click_on_button_does_not_unlock() {
        let mut lock = locked();
        lock.block_input(event("pointerdown"));
        let mut click = event("click");
        click.target_in_unlock_button = true;
        assert_eq!(lock.block_input(click).action, LockAction::ShowUnlockButton);
        assert!(lock.locked);
    }

    #[test]
    fn unlock_when_not_locked_is_none_and_rect_edges_count() {
        let mut lock = TouchControlsLock::new();
        assert_eq!(lock.unlock(true), None);
        assert!(is_over_unlock_button(
            10.0,
            20.0,
            Some((10.0, 30.0, 20.0, 40.0))
        ));
        assert!(is_over_unlock_button(
            30.0,
            40.0,
            Some((10.0, 30.0, 20.0, 40.0))
        ));
        assert!(!is_over_unlock_button(
            30.5,
            40.0,
            Some((10.0, 30.0, 20.0, 40.0))
        ));
        assert!(!is_over_unlock_button(10.0, 20.0, None));
        assert!(!is_over_unlock_button(
            f64::NAN,
            20.0,
            Some((10.0, 30.0, 20.0, 40.0))
        ));
    }
}
