//! iOS long-press context menu, ported from
//! `src/renderer/helpers/iosContextMenu.js`.
//! The unit tests below mirror `tests/unit/ios-context-menu.test.mjs`.
//!
//! WebKit does not emit `contextmenu` for many touch targets. This is the
//! state machine only: the caller resolves the `closest(...)` lookups,
//! runs the 500 ms timer, and dispatches the `contextmenu` event this
//! returns from [`IosContextMenu::timer_fired`], without taking over
//! scrolling. Targets are whatever identity the caller uses for an
//! element (the JavaScript object identity).

/// How long a touch must be held before the menu opens.
pub const HOLD_MS: u64 = 500;
/// Movement beyond this many pixels cancels the hold.
pub const MOVE_TOLERANCE_PX: f64 = 10.0;

/// What the `closest(...)` lookups found for a `pointerdown` target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldTarget<T> {
    /// Inside `[data-hold-menu]`: opts in to a hold menu, even on a button.
    HoldMenu(T),
    /// Inside `button, input, textarea, select, [contenteditable="true"]`
    /// without opting in: buttons keep their native tap.
    Interactive,
    /// Inside `a[href], .ft-list-video, .ft-list-playlist`.
    Link(T),
    /// Nothing a hold menu can open on.
    None,
}

/// A `pointerdown` as the handler reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct PointerDown<T> {
    pub pointer_type: &'static str,
    pub is_primary: bool,
    pub button: i32,
    pub pointer_id: i64,
    pub client_x: f64,
    pub client_y: f64,
    pub target: HoldTarget<T>,
}

/// The `contextmenu` event to dispatch on the target.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenuEvent<T> {
    pub target: T,
    pub pointer_type: &'static str,
    pub client_x: f64,
    pub client_y: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Hold<T> {
    pointer_id: i64,
    x: f64,
    y: f64,
    target: T,
}

/// The pending hold, the target a menu opened on, and whether listeners
/// are installed.
#[derive(Debug, Clone)]
pub struct IosContextMenu<T> {
    hold: Option<Hold<T>>,
    opened_target: Option<T>,
    dispatching: bool,
    installed: bool,
}

impl<T: Clone + PartialEq> Default for IosContextMenu<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + PartialEq> IosContextMenu<T> {
    pub fn new() -> Self {
        Self {
            hold: None,
            opened_target: None,
            dispatching: false,
            installed: false,
        }
    }

    /// Install the capture listeners.
    pub fn install(&mut self) {
        self.installed = true;
    }

    /// Remove the listeners (the cleanup function the install returns).
    pub fn dispose(&mut self) {
        self.cancel();
        self.opened_target = None;
        self.installed = false;
    }

    fn cancel(&mut self) {
        self.hold = None;
    }

    /// One `pointerdown`. Returns whether the caller should start the
    /// [`HOLD_MS`] timer; a new press always cancels the previous hold
    /// and forgets the previously opened menu.
    pub fn pointer_down(&mut self, event: PointerDown<T>) -> bool {
        if !self.installed {
            return false;
        }
        self.cancel();
        self.opened_target = None;
        if event.pointer_type != "touch" || !event.is_primary || event.button != 0 {
            return false;
        }
        let target = match event.target {
            HoldTarget::HoldMenu(target) | HoldTarget::Link(target) => target,
            HoldTarget::Interactive | HoldTarget::None => return false,
        };
        self.hold = Some(Hold {
            pointer_id: event.pointer_id,
            x: event.client_x,
            y: event.client_y,
            target,
        });
        true
    }

    /// One `pointermove`: another pointer, or movement past the
    /// tolerance, cancels so scrolling keeps working.
    pub fn pointer_move(&mut self, pointer_id: i64, client_x: f64, client_y: f64) {
        if let Some(hold) = &self.hold {
            if pointer_id != hold.pointer_id
                || (client_x - hold.x).hypot(client_y - hold.y) > MOVE_TOLERANCE_PX
            {
                self.cancel();
            }
        }
    }

    /// One `pointerup`, `pointercancel` or `scroll`.
    pub fn cancel_hold(&mut self) {
        self.cancel();
    }

    /// The hold timer fired. Returns the `contextmenu` event to dispatch
    /// when the target is still connected; the caller then calls
    /// [`IosContextMenu::finish_dispatch`] after dispatching, as the
    /// JavaScript `dispatching` flag only covers the synchronous
    /// dispatch.
    pub fn timer_fired(&mut self, target_is_connected: bool) -> Option<ContextMenuEvent<T>> {
        let hold = self.hold.take()?;
        if !target_is_connected {
            return None;
        }
        self.opened_target = Some(hold.target.clone());
        self.dispatching = true;
        Some(ContextMenuEvent {
            target: hold.target,
            pointer_type: "touch",
            client_x: hold.x,
            client_y: hold.y,
        })
    }

    pub fn finish_dispatch(&mut self) {
        self.dispatching = false;
    }

    /// One `contextmenu` or `click` on its way through the capture
    /// listener. Returns whether to `preventDefault` and
    /// `stopImmediatePropagation`, suppressing the release navigation
    /// after a long press. `opened_contains_target` is the JavaScript
    /// `openedTarget?.contains(event.target)`.
    pub fn suppress(
        &mut self,
        event_type: &'static str,
        detail: i32,
        pointer_type: Option<&str>,
        opened_contains_target: bool,
    ) -> bool {
        if self.dispatching {
            return false;
        }
        self.cancel();
        let keyboard_click = event_type == "click" && detail == 0 && pointer_type.is_none();
        let suppress_click =
            !keyboard_click && self.opened_target.is_some() && opened_contains_target;
        if event_type == "click" {
            self.opened_target = None;
        }
        suppress_click
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed_menu() -> IosContextMenu<&'static str> {
        let mut menu = IosContextMenu::new();
        menu.install();
        menu
    }

    fn down(target: HoldTarget<&'static str>) -> PointerDown<&'static str> {
        PointerDown {
            pointer_type: "touch",
            is_primary: true,
            button: 0,
            pointer_id: 1,
            client_x: 40.0,
            client_y: 80.0,
            target,
        }
    }

    #[test]
    fn a_held_link_opens_its_context_menu_and_suppresses_release_navigation() {
        let mut menu = installed_menu();
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        let event = menu.timer_fired(true).expect("contextmenu event");
        assert_eq!(event.target, "link");
        assert_eq!(event.client_x, 40.0);
        assert_eq!(event.client_y, 80.0);
        // The dispatched contextmenu itself is not suppressed.
        assert!(!menu.suppress("contextmenu", 0, Some("touch"), true));
        menu.finish_dispatch();
        menu.cancel_hold(); // pointerup
        assert!(menu.suppress("click", 1, Some("touch"), true));
        // A plain tap afterwards clicks normally.
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        menu.cancel_hold();
        assert!(!menu.suppress("click", 1, Some("touch"), true));
    }

    #[test]
    fn a_held_button_keeps_its_native_tap() {
        let mut menu = installed_menu();
        assert!(!menu.pointer_down(down(HoldTarget::Interactive)));
        assert!(menu.timer_fired(true).is_none());
        // Unless it opts in to a hold menu.
        assert!(menu.pointer_down(down(HoldTarget::HoldMenu("button"))));
        assert_eq!(menu.timer_fired(true).unwrap().target, "button");
    }

    #[test]
    fn pointercancel_and_pointermove_cancel_a_pending_hold() {
        for action in ["pointercancel", "pointermove"] {
            let mut menu = installed_menu();
            assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
            if action == "pointercancel" {
                menu.cancel_hold();
            } else {
                menu.pointer_move(1, 40.0, 100.0);
            }
            assert!(menu.timer_fired(true).is_none(), "{action}");
        }
        // Small movement and the same pointer keep the hold.
        let mut menu = installed_menu();
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        menu.pointer_move(1, 45.0, 85.0);
        assert!(menu.timer_fired(true).is_some());
        // Another pointer cancels it.
        let mut menu = installed_menu();
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        menu.pointer_move(2, 40.0, 80.0);
        assert!(menu.timer_fired(true).is_none());
    }

    #[test]
    fn keyboard_activation_works_after_a_long_press_without_a_release_click() {
        let mut menu = installed_menu();
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        assert!(menu.timer_fired(true).is_some());
        menu.finish_dispatch();
        menu.cancel_hold(); // pointerup
        assert!(!menu.suppress("click", 0, None, true));
        assert!(!menu.suppress("click", 0, None, true));
    }

    #[test]
    fn only_a_primary_touch_press_starts_a_hold() {
        let mut menu = installed_menu();
        for event in [
            PointerDown {
                pointer_type: "mouse",
                ..down(HoldTarget::Link("link"))
            },
            PointerDown {
                is_primary: false,
                ..down(HoldTarget::Link("link"))
            },
            PointerDown {
                button: 2,
                ..down(HoldTarget::Link("link"))
            },
            down(HoldTarget::None),
        ] {
            assert!(!menu.pointer_down(event));
            assert!(menu.timer_fired(true).is_none());
        }
    }

    #[test]
    fn a_disconnected_target_and_dispose_open_nothing() {
        let mut menu = installed_menu();
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        assert!(menu.timer_fired(false).is_none());
        assert!(menu.pointer_down(down(HoldTarget::Link("link"))));
        menu.dispose();
        assert!(menu.timer_fired(true).is_none());
        assert!(!menu.pointer_down(down(HoldTarget::Link("link"))));
    }
}
