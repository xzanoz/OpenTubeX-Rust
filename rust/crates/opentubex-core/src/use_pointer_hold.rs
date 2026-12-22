//! Port of `src/renderer/composables/usePointerHold.js`.
//!
//! Caller boundary: the DOM events and window listeners, the timer
//! and movement tracking of `startPointerHold` (ported in
//! `pointer_hold`), `suppressReleaseClick`, and the `onHold` action
//! stay with the caller, which reports each event and performs the
//! actions these decisions name. Bind `onPointerDown` on the
//! element, and call `cancel` when the element goes away without
//! unmounting. No JavaScript unit test covers this composable
//! directly, so the tests follow the source branches.

/// How long a pointer must hold still before the action runs
/// (`MENU_HOLD_DELAY` in `src/renderer/helpers/pointerHold.js`),
/// duplicated in miniature from `pointer_hold` so this module
/// stands alone.
pub const MENU_HOLD_DELAY_MS: u64 = 500;

/// One window listener the composable registers while a hold is
/// armed, and removes when it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldListener {
    pub event: &'static str,
    pub capture: bool,
}

/// The listeners armed with a hold. `contextmenu` is captured ahead
/// of the app's long-press link menu, which listens on the document;
/// `blur` catches a press released in another window.
pub const HOLD_LISTENERS: &[HoldListener] = &[
    HoldListener {
        event: "pointermove",
        capture: true,
    },
    HoldListener {
        event: "pointerup",
        capture: true,
    },
    HoldListener {
        event: "pointercancel",
        capture: true,
    },
    HoldListener {
        event: "contextmenu",
        capture: true,
    },
    HoldListener {
        event: "dragstart",
        capture: true,
    },
    HoldListener {
        event: "blur",
        capture: false,
    },
];

/// One `pointerdown` event, reduced to what the handler reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerDown<'a> {
    pub pointer_id: i64,
    pub pointer_type: &'a str,
    pub is_primary: bool,
    /// `event.button`; only the main button (`0`) arms a hold.
    pub button: i64,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub alt_key: bool,
}

/// What a `pointerdown` asks the caller to do. Any previous hold is
/// stopped first, even when the new press does not arm one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerDownAction {
    /// Cancel the previous press and remove its listeners.
    pub stopped_previous: bool,
    /// Start a press with [`MENU_HOLD_DELAY_MS`] and add
    /// [`HOLD_LISTENERS`].
    pub started: bool,
}

/// What firing the hold asks the caller to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FireAction {
    /// Cancel the press timer, suppress the release click, and run
    /// the hold action. The listeners stay until the press ends.
    pub fired: bool,
}

/// What a `contextmenu` event asks the caller to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextMenuAction {
    pub prevent_default: bool,
    pub stop_propagation: bool,
    /// The hold fired early, replacing the long-press link menu.
    pub fired: bool,
    /// The hold was stopped and its listeners removed.
    pub stopped: bool,
}

/// What a `dragstart` event asks the caller to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragStartAction {
    pub prevent_default: bool,
    /// The hold was stopped and its listeners removed.
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActiveHold {
    pointer_id: i64,
    pointer_type: String,
    fired: bool,
}

/// The composable's state: at most one armed hold. A touch hold
/// also replaces the long-press link menu, which it fires earlier
/// when the system's long-press delay is shorter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PointerHold {
    hold: Option<ActiveHold>,
}

impl PointerHold {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a hold is armed (including one that already fired
    /// and is waiting for the press to end).
    pub fn is_armed(&self) -> bool {
        self.hold.is_some()
    }

    /// Whether the armed hold already fired.
    pub fn has_fired(&self) -> bool {
        self.hold.as_ref().is_some_and(|hold| hold.fired)
    }

    /// `onPointerDown`: stop any previous hold, then arm a new one
    /// only for a primary main-button press without modifiers.
    pub fn on_pointer_down(&mut self, event: &PointerDown<'_>) -> PointerDownAction {
        let stopped_previous = self.stop();
        if !event.is_primary
            || event.button != 0
            || event.ctrl_key
            || event.meta_key
            || event.shift_key
            || event.alt_key
        {
            return PointerDownAction {
                stopped_previous,
                started: false,
            };
        }
        self.hold = Some(ActiveHold {
            pointer_id: event.pointer_id,
            pointer_type: event.pointer_type.to_owned(),
            fired: false,
        });
        PointerDownAction {
            stopped_previous,
            started: true,
        }
    }

    /// The press timer elapsed (or the context menu arrived first):
    /// fire once per hold.
    pub fn fire(&mut self) -> FireAction {
        match &mut self.hold {
            Some(hold) if !hold.fired => {
                hold.fired = true;
                FireAction { fired: true }
            }
            _ => FireAction::default(),
        }
    }

    /// A `pointermove`: `press_moved_too_far` is the caller's
    /// `press.move(event)` result. Returns whether the hold stopped
    /// (cancel the press, remove the listeners).
    pub fn on_pointer_move(&mut self, press_moved_too_far: bool) -> bool {
        if self.hold.is_some() && press_moved_too_far {
            self.stop()
        } else {
            false
        }
    }

    /// A `pointerup` or `pointercancel`: only the held pointer
    /// ending stops the hold.
    pub fn on_pointer_release(&mut self, pointer_id: i64) -> bool {
        if self
            .hold
            .as_ref()
            .is_some_and(|hold| hold.pointer_id == pointer_id)
        {
            self.stop()
        } else {
            false
        }
    }

    /// A `contextmenu` event. A mouse opens the menu on purpose,
    /// such as with Control-click on macOS, so its hold just stops.
    /// Any other pointer (or no hold at all, as in the JavaScript)
    /// has the menu suppressed and the hold fired instead.
    pub fn on_context_menu(&mut self) -> ContextMenuAction {
        if self
            .hold
            .as_ref()
            .is_some_and(|hold| hold.pointer_type == "mouse")
        {
            return ContextMenuAction {
                stopped: self.stop(),
                ..ContextMenuAction::default()
            };
        }
        ContextMenuAction {
            prevent_default: true,
            stop_propagation: true,
            fired: self.fire().fired,
            stopped: false,
        }
    }

    /// A `dragstart` event. Android drags a held link, so a touch
    /// drag is prevented and the hold continues; any other drag
    /// ends the press.
    pub fn on_drag_start(&mut self) -> DragStartAction {
        if self
            .hold
            .as_ref()
            .is_some_and(|hold| hold.pointer_type == "touch")
        {
            DragStartAction {
                prevent_default: true,
                stopped: false,
            }
        } else {
            DragStartAction {
                prevent_default: false,
                stopped: self.stop(),
            }
        }
    }

    /// Ends a hold that has not fired yet; a fired hold keeps its
    /// listeners until the press ends. Returns whether it stopped.
    pub fn cancel(&mut self) -> bool {
        if self.hold.as_ref().is_some_and(|hold| !hold.fired) {
            self.stop()
        } else {
            false
        }
    }

    /// Stops the hold outright: window blur and unmount. Returns
    /// whether a hold was armed (the caller cancels its press and
    /// removes [`HOLD_LISTENERS`]).
    pub fn stop(&mut self) -> bool {
        self.hold.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(pointer_type: &str) -> PointerDown<'_> {
        PointerDown {
            pointer_id: 7,
            pointer_type,
            is_primary: true,
            button: 0,
            ..PointerDown::default()
        }
    }

    #[test]
    fn listeners_cover_move_release_menu_drag_and_blur() {
        let events: Vec<&str> = HOLD_LISTENERS.iter().map(|l| l.event).collect();
        assert_eq!(
            events,
            [
                "pointermove",
                "pointerup",
                "pointercancel",
                "contextmenu",
                "dragstart",
                "blur"
            ]
        );
        assert!(HOLD_LISTENERS[..5].iter().all(|l| l.capture));
        assert!(!HOLD_LISTENERS[5].capture);
    }

    #[test]
    fn only_primary_unmodified_main_button_presses_arm_a_hold() {
        let mut hold = PointerHold::new();
        assert_eq!(
            hold.on_pointer_down(&press("touch")),
            PointerDownAction {
                stopped_previous: false,
                started: true
            }
        );
        assert!(hold.is_armed());
        for event in [
            PointerDown {
                is_primary: false,
                ..press("touch")
            },
            PointerDown {
                button: 2,
                ..press("mouse")
            },
            PointerDown {
                ctrl_key: true,
                ..press("mouse")
            },
            PointerDown {
                meta_key: true,
                ..press("mouse")
            },
            PointerDown {
                shift_key: true,
                ..press("mouse")
            },
            PointerDown {
                alt_key: true,
                ..press("mouse")
            },
        ] {
            // Each rejected press still stops the previous hold first.
            hold.on_pointer_down(&press("touch"));
            let action = hold.on_pointer_down(&event);
            assert!(action.stopped_previous);
            assert!(!action.started);
            assert!(!hold.is_armed());
        }
    }

    #[test]
    fn firing_happens_once_and_keeps_the_hold_until_release() {
        let mut hold = PointerHold::new();
        assert!(!hold.fire().fired);
        hold.on_pointer_down(&press("touch"));
        assert!(hold.fire().fired);
        assert!(hold.has_fired());
        assert!(!hold.fire().fired);
        // Cancel does not end a fired hold; its own release does.
        assert!(!hold.cancel());
        assert!(hold.is_armed());
        assert!(!hold.on_pointer_release(8));
        assert!(hold.on_pointer_release(7));
        assert!(!hold.is_armed());
    }

    #[test]
    fn moving_too_far_or_cancelling_stops_an_unfired_hold() {
        let mut hold = PointerHold::new();
        hold.on_pointer_down(&press("mouse"));
        assert!(!hold.on_pointer_move(false));
        assert!(hold.is_armed());
        assert!(hold.on_pointer_move(true));
        assert!(!hold.is_armed());
        assert!(!hold.on_pointer_move(true));
        hold.on_pointer_down(&press("mouse"));
        assert!(hold.cancel());
        assert!(!hold.cancel());
    }

    #[test]
    fn context_menu_fires_touch_holds_but_not_mouse_holds() {
        let mut hold = PointerHold::new();
        hold.on_pointer_down(&press("touch"));
        let action = hold.on_context_menu();
        assert!(action.prevent_default);
        assert!(action.stop_propagation);
        assert!(action.fired);
        assert!(!action.stopped);
        // A second menu does not fire again.
        assert!(!hold.on_context_menu().fired);

        hold.on_pointer_down(&press("mouse"));
        let action = hold.on_context_menu();
        assert_eq!(
            action,
            ContextMenuAction {
                stopped: true,
                ..ContextMenuAction::default()
            }
        );
        assert!(!hold.is_armed());
        // With no hold the menu is still suppressed, as in the source.
        let action = hold.on_context_menu();
        assert!(action.prevent_default);
        assert!(!action.fired);
    }

    #[test]
    fn drag_start_prevents_touch_drags_and_ends_other_holds() {
        let mut hold = PointerHold::new();
        hold.on_pointer_down(&press("touch"));
        assert_eq!(
            hold.on_drag_start(),
            DragStartAction {
                prevent_default: true,
                stopped: false
            }
        );
        assert!(hold.is_armed());
        hold.on_pointer_down(&press("pen"));
        assert_eq!(
            hold.on_drag_start(),
            DragStartAction {
                prevent_default: false,
                stopped: true
            }
        );
        assert!(!hold.is_armed());
        assert_eq!(hold.on_drag_start(), DragStartAction::default());
    }

    #[test]
    fn stop_is_idempotent_for_blur_and_unmount() {
        let mut hold = PointerHold::new();
        assert!(!hold.stop());
        hold.on_pointer_down(&press("touch"));
        assert!(hold.stop());
        assert!(!hold.stop());
    }
}
