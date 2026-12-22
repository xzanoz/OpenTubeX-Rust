//! Port of `src/renderer/helpers/player/controlStateAttributes.js`.
//!
//! Caller boundary: the DOM stays with the caller (the player bridge),
//! which runs these selectors, toggles these attributes, registers these
//! events, and owns the `MutationObserver` and animation frame. This
//! module only names them and decides what a set of query results means.

/// Pointer-driven states mirrored onto the player element: attribute and
/// the selector, inside the controls container, that turns it on.
pub const POINTER_STATES: &[(&str, &str)] = &[
    ("data-seek-bar-hovered", ".shaka-seek-bar-container:hover"),
    // Tooltips show on focus only during keyboard navigation, see
    // _scripts/rspack/postcssInputModality.js.
    (
        "data-control-tooltip-shown",
        ".shaka-controls-button-panel > :is(.shaka-tooltip, .shaka-tooltip-status):is(:hover, :focus-visible:where(:root:not(.hideOutlines) *), :active)",
    ),
];

/// Events on the controls container (capturing, passive) that resync the
/// pointer states.
pub const POINTER_EVENTS: &[&str] = &[
    "pointerover",
    "pointerout",
    "pointerdown",
    "focusin",
    "focusout",
    "keydown",
    "keyup",
];

/// A press ends wherever the pointer is released, even outside the
/// controls: events on the owner document that resync the pointer states.
pub const RELEASE_EVENTS: &[&str] = &["pointerup", "pointercancel"];

/// An open options or submenu, for the menu button state.
pub const OPEN_MENU_SELECTOR: &str =
    ".shaka-overflow-menu:not(.shaka-hidden), .shaka-sub-menu:not(.shaka-hidden)";
pub const MENU_BUTTON_SELECTOR: &str = ".shaka-overflow-menu-button";
pub const MENU_BUTTON_STATE: &str = "data-menu-open";

/// Submenus and the control bar's own menus, unlike the options menu itself.
pub const OPEN_NESTED_MENU_SELECTOR: &str =
    ".shaka-settings-menu:not(.shaka-hidden), .shaka-sub-menu:not(.shaka-hidden)";
pub const NESTED_MENU_STATE: &str = "data-nested-menu-open";

/// Any menu element, for the mutation observer's target test.
pub const ANY_MENU_ELEMENT_SELECTOR: &str =
    ".shaka-overflow-menu, .shaka-settings-menu, .shaka-sub-menu, .shaka-context-menu";
pub const OPEN_ANY_MENU_SELECTOR: &str = ".shaka-overflow-menu:not(.shaka-hidden), .shaka-settings-menu:not(.shaka-hidden), .shaka-sub-menu:not(.shaka-hidden), .shaka-context-menu:not(.shaka-hidden)";
pub const ANY_MENU_STATE: &str = "data-ft-any-menu-open";

/// Which menu attributes are on, from the caller's three query results:
/// [`OPEN_MENU_SELECTOR`], [`OPEN_NESTED_MENU_SELECTOR`], and
/// [`OPEN_ANY_MENU_SELECTOR`] each matching something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuStates {
    /// `data-menu-open` on every overflow menu button.
    pub menu_button_open: bool,
    /// `data-nested-menu-open` on the player.
    pub nested_menu_open: bool,
    /// `data-ft-any-menu-open` on the controls container.
    pub any_menu_open: bool,
}

pub fn menu_states(open_menu: bool, open_nested_menu: bool, open_any_menu: bool) -> MenuStates {
    MenuStates {
        menu_button_open: open_menu,
        nested_menu_open: open_nested_menu,
        any_menu_open: open_any_menu,
    }
}

/// Whether a batch of class mutations can change the menu states: some
/// record's target is a menu element. The caller passes each record's
/// `target instanceof Element && target.matches(ANY_MENU_ELEMENT)`.
pub fn mutations_update_menu_states(target_is_menu: &[bool]) -> bool {
    target_is_menu.iter().any(|is_menu| *is_menu)
}

/// Attributes cleanup removes from the player element.
pub fn player_cleanup_attributes() -> Vec<&'static str> {
    POINTER_STATES
        .iter()
        .map(|(attribute, _)| *attribute)
        .chain([NESTED_MENU_STATE])
        .collect()
}

/// Attributes cleanup removes from the controls container.
pub fn container_cleanup_attributes() -> [&'static str; 1] {
    [ANY_MENU_STATE]
}

/// Attributes cleanup removes from every overflow menu button.
pub fn menu_button_cleanup_attributes() -> [&'static str; 1] {
    [MENU_BUTTON_STATE]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_states_pass_the_query_results_through() {
        assert_eq!(
            menu_states(true, false, true),
            MenuStates {
                menu_button_open: true,
                nested_menu_open: false,
                any_menu_open: true,
            }
        );
        assert_eq!(
            menu_states(false, false, false),
            MenuStates {
                menu_button_open: false,
                nested_menu_open: false,
                any_menu_open: false,
            }
        );
    }

    #[test]
    fn only_menu_mutations_update_the_states() {
        assert!(mutations_update_menu_states(&[false, true]));
        assert!(!mutations_update_menu_states(&[false, false]));
        assert!(!mutations_update_menu_states(&[]));
    }

    #[test]
    fn cleanup_removes_every_mirrored_attribute() {
        assert_eq!(
            player_cleanup_attributes(),
            vec![
                "data-seek-bar-hovered",
                "data-control-tooltip-shown",
                "data-nested-menu-open",
            ]
        );
        assert_eq!(container_cleanup_attributes(), ["data-ft-any-menu-open"]);
        assert_eq!(menu_button_cleanup_attributes(), ["data-menu-open"]);
        assert_eq!(POINTER_EVENTS.len(), 7);
        assert_eq!(RELEASE_EVENTS, ["pointerup", "pointercancel"]);
    }
}
