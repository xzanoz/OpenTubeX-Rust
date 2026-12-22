//! Port of `src/renderer/composables/useCardContextMenu.js`.
//!
//! Caller boundary: the DOM event and its target, the injected
//! mobile actions, `useContextMenuHold`, `openButtonMenu`, the
//! haptic, the selection, and dispatching the window events stay
//! with the caller, which reports the facts these decisions read
//! and performs the actions they name. `beforeOpen` receives the
//! opening event and stops gestures, like a thumbnail swipe, that
//! the menu replaces; the caller runs it before consulting
//! [`open_context_menu`], as the JavaScript does even when the menu
//! then stays closed. No JavaScript unit test covers this
//! composable directly, so the tests follow the source branches.

/// Window event that opens the desktop context menu; its detail
/// carries `x`, `y`, `items`, and `contextEvent`.
pub const CONTEXT_MENU_EVENT: &str = "opentubex:context-menu";
/// Window event dispatched on unmount to close this card's menu;
/// its detail is the card's `items`.
pub const CLOSE_CONTEXT_MENU_EVENT: &str = "opentubex:close-context-menu";
/// Targets that keep their own menus: channel links, dialogs,
/// dropdowns, and menus.
pub const OWN_MENU_SELECTOR: &str =
    "a.channelName, [role=\"dialog\"], [role=\"menu\"], .iconDropdown";

/// The current text selection, reduced to what the handler reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub is_collapsed: bool,
    /// `selection.containsNode(event.target, true)`.
    pub contains_target: bool,
}

/// One opening event, reduced to what `openContextMenu` reads. The
/// caller computes the `target_in_*` flags with `closest`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContextMenuEvent<'a> {
    /// `event.type`, such as `contextmenu` or `keydown`.
    pub event_type: &'a str,
    /// `event.pointerType`; `None` for keyboard events.
    pub pointer_type: Option<&'a str>,
    pub shift_key: bool,
    pub client_x: f64,
    pub client_y: f64,
    /// The target is inside [`OWN_MENU_SELECTOR`].
    pub target_has_own_menu: bool,
    /// The target is inside an `img` or `video`.
    pub target_in_media: bool,
    pub is_electron: bool,
    pub is_capacitor: bool,
    /// `window.isSecureContext`.
    pub is_secure_context: bool,
    /// `window.getSelection()`; `None` when there is none.
    pub selection: Option<Selection>,
    /// `event.target.getBoundingClientRect().left`.
    pub bounds_left: f64,
    /// `event.target.getBoundingClientRect().bottom`.
    pub bounds_bottom: f64,
}

/// What `openContextMenu` decided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OpenDecision {
    /// The menu stays closed and the event is left alone (the
    /// browser or the target's own menu handles it).
    Ignored,
    /// A touch hold: cancel the menu hold, suppress its click, open
    /// the mobile actions (thumbnail actions lead the bottom sheet
    /// on phones), and play the light haptic, after
    /// `preventDefault` and `stopPropagation`.
    MobileActions,
    /// Dispatch [`CONTEXT_MENU_EVENT`] at these coordinates after
    /// `preventDefault`, `stopPropagation`, and cancelling the menu
    /// hold. Keyboard openings anchor to the target's bounds.
    DesktopMenu { x: f64, y: f64 },
}

/// `openContextMenu`: opens a result card's menu from a right
/// click, a touch hold, the menu key, and its options button.
pub fn open_context_menu(event: &ContextMenuEvent<'_>) -> OpenDecision {
    if event.target_has_own_menu {
        return OpenDecision::Ignored;
    }
    if event.pointer_type != Some("touch") && !event.is_electron {
        // Only Electron can merge native image actions into our
        // menu, and the mobile apps can't merge selection actions,
        // nor can the web version without the clipboard of a secure
        // connection. Shift+right-click keeps the browser's menu
        // on the web.
        let selection_keeps_menu = (event.is_capacitor || !event.is_secure_context)
            && event
                .selection
                .is_some_and(|s| !s.is_collapsed && s.contains_target);
        if event.target_in_media
            || (event.event_type == "contextmenu" && event.shift_key)
            || selection_keeps_menu
        {
            return OpenDecision::Ignored;
        }
    }
    if event.pointer_type == Some("touch") {
        return OpenDecision::MobileActions;
    }
    let keyboard =
        event.event_type == "keydown" || (event.client_x == 0.0 && event.client_y == 0.0);
    if keyboard {
        OpenDecision::DesktopMenu {
            x: event.bounds_left,
            y: event.bounds_bottom,
        }
    } else {
        OpenDecision::DesktopMenu {
            x: event.client_x,
            y: event.client_y,
        }
    }
}

/// Whether a keydown is the menu key or Shift+F10, so other
/// shortcuts skip it. `handleMenuKeydown` reports this even when
/// [`open_context_menu`] then leaves the menu closed.
pub fn is_menu_keydown(key: &str, shift_key: bool) -> bool {
    key == "ContextMenu" || (shift_key && key == "F10")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn right_click() -> ContextMenuEvent<'static> {
        ContextMenuEvent {
            event_type: "contextmenu",
            pointer_type: Some("mouse"),
            client_x: 120.0,
            client_y: 240.0,
            is_secure_context: true,
            bounds_left: 10.0,
            bounds_bottom: 90.0,
            ..ContextMenuEvent::default()
        }
    }

    #[test]
    fn targets_with_their_own_menus_are_left_alone() {
        let event = ContextMenuEvent {
            target_has_own_menu: true,
            ..right_click()
        };
        assert_eq!(open_context_menu(&event), OpenDecision::Ignored);
        let touch = ContextMenuEvent {
            pointer_type: Some("touch"),
            ..event
        };
        assert_eq!(open_context_menu(&touch), OpenDecision::Ignored);
    }

    #[test]
    fn desktop_menu_opens_at_the_pointer() {
        assert_eq!(
            open_context_menu(&right_click()),
            OpenDecision::DesktopMenu { x: 120.0, y: 240.0 }
        );
    }

    #[test]
    fn keyboard_openings_anchor_to_the_target_bounds() {
        let keydown = ContextMenuEvent {
            event_type: "keydown",
            pointer_type: None,
            client_x: 0.0,
            client_y: 0.0,
            ..right_click()
        };
        assert_eq!(
            open_context_menu(&keydown),
            OpenDecision::DesktopMenu { x: 10.0, y: 90.0 }
        );
        // A contextmenu at the origin is a keyboard opening too.
        let origin = ContextMenuEvent {
            client_x: 0.0,
            client_y: 0.0,
            ..right_click()
        };
        assert_eq!(
            open_context_menu(&origin),
            OpenDecision::DesktopMenu { x: 10.0, y: 90.0 }
        );
        // Only one zero coordinate still counts as the pointer.
        let edge = ContextMenuEvent {
            client_x: 0.0,
            ..right_click()
        };
        assert_eq!(
            open_context_menu(&edge),
            OpenDecision::DesktopMenu { x: 0.0, y: 240.0 }
        );
    }

    #[test]
    fn touch_opens_the_mobile_actions() {
        let touch = ContextMenuEvent {
            pointer_type: Some("touch"),
            target_in_media: true,
            shift_key: true,
            ..right_click()
        };
        assert_eq!(open_context_menu(&touch), OpenDecision::MobileActions);
    }

    #[test]
    fn web_keeps_the_browser_menu_for_media_and_shift_right_click() {
        let media = ContextMenuEvent {
            target_in_media: true,
            ..right_click()
        };
        assert_eq!(open_context_menu(&media), OpenDecision::Ignored);
        let shifted = ContextMenuEvent {
            shift_key: true,
            ..right_click()
        };
        assert_eq!(open_context_menu(&shifted), OpenDecision::Ignored);
        // Shift with another event type does not keep the menu.
        let shifted_key = ContextMenuEvent {
            event_type: "keydown",
            pointer_type: None,
            shift_key: true,
            ..right_click()
        };
        assert!(matches!(
            open_context_menu(&shifted_key),
            OpenDecision::DesktopMenu { .. }
        ));
        // Electron merges native actions, so it always opens ours.
        let electron = ContextMenuEvent {
            is_electron: true,
            target_in_media: true,
            shift_key: true,
            ..right_click()
        };
        assert!(matches!(
            open_context_menu(&electron),
            OpenDecision::DesktopMenu { .. }
        ));
    }

    #[test]
    fn unmergeable_selection_keeps_the_browser_menu() {
        let selected = Selection {
            is_collapsed: false,
            contains_target: true,
        };
        // Capacitor cannot merge selection actions.
        let capacitor = ContextMenuEvent {
            is_capacitor: true,
            selection: Some(selected),
            ..right_click()
        };
        assert_eq!(open_context_menu(&capacitor), OpenDecision::Ignored);
        // Neither can an insecure web context without the clipboard.
        let insecure = ContextMenuEvent {
            is_secure_context: false,
            selection: Some(selected),
            ..right_click()
        };
        assert_eq!(open_context_menu(&insecure), OpenDecision::Ignored);
        // A secure web context merges them into our menu.
        let secure = ContextMenuEvent {
            selection: Some(selected),
            ..right_click()
        };
        assert!(matches!(
            open_context_menu(&secure),
            OpenDecision::DesktopMenu { .. }
        ));
        // Collapsed selections and selections elsewhere do not count.
        for selection in [
            Selection {
                is_collapsed: true,
                contains_target: true,
            },
            Selection {
                is_collapsed: false,
                contains_target: false,
            },
        ] {
            let event = ContextMenuEvent {
                is_capacitor: true,
                selection: Some(selection),
                ..right_click()
            };
            assert!(matches!(
                open_context_menu(&event),
                OpenDecision::DesktopMenu { .. }
            ));
        }
        let none = ContextMenuEvent {
            is_capacitor: true,
            selection: None,
            ..right_click()
        };
        assert!(matches!(
            open_context_menu(&none),
            OpenDecision::DesktopMenu { .. }
        ));
    }

    #[test]
    fn menu_key_and_shift_f10_open_menus() {
        assert!(is_menu_keydown("ContextMenu", false));
        assert!(is_menu_keydown("ContextMenu", true));
        assert!(is_menu_keydown("F10", true));
        assert!(!is_menu_keydown("F10", false));
        assert!(!is_menu_keydown("f10", true));
        assert!(!is_menu_keydown("Enter", true));
    }
}
