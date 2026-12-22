//! Setup and cleanup wiring of `setupMenuTransitions` in
//! `src/renderer/helpers/player/menuTransitions.js`, plus the
//! element-selection parts of `onAnimationEnd` and
//! `measureWithoutMenuZoom`. The zoom decisions themselves are already
//! ported in `menu_transitions`; that module names neither
//! `setupMenuTransitions` nor the `submenuopen`/`animationend`
//! registrations, the observer options, or the cleanup order, so this
//! wiring was not yet ported.
//!
//! Caller boundary: Shaka, the DOM, mutation and animation
//! observation, and `requestAnimationFrame` stay with the caller,
//! which registers and removes exactly these listeners, runs the
//! observer with these options, and performs each cleanup step.
//! Elements are opaque IDs. No JavaScript unit test covers this file,
//! so the tests below follow the branches of the source.

/// The marker attribute zoomed views carry (also in
/// `menu_transitions`).
pub const MENU_TRANSITION_ATTRIBUTE: &str = "data-ft-menu-transition";
/// The dataset flag that makes the menu close at once from a submenu.
pub const MENU_INSTANT_CLOSE_DATASET: &str = "ftMenuInstantClose";
/// The selector for the marked descendants a menu-target animation
/// end clears, and cleanup unmarks.
pub const MARKED_SELECTOR: &str = "[data-ft-menu-transition]";
/// The open-submenu probe `onSubmenuClose` runs inside the container:
/// a direct child submenu that is not hidden. Shaka also sends the
/// close event when the menu opens or closes and on every seek bar
/// input, so only a submenu that was open counts.
pub const OPEN_SUBMENU_SELECTOR: &str = ":scope > .shaka-sub-menu:not(.shaka-hidden)";

/// One listener `setupMenuTransitions` registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listener {
    /// Which element the listener sits on.
    pub target: ListenerTarget,
    pub event: &'static str,
    pub handler: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenerTarget {
    /// The Shaka controls, which send the submenu events.
    Controls,
    /// The overflow menu itself, for its zoom animations.
    Menu,
}

/// The listeners, in registration order. Both the end and the cancel
/// of a zoom animation run the same handler, as going back before the
/// submenu has zoomed in cancels that zoom under the new marker.
pub const SETUP_LISTENERS: [Listener; 4] = [
    Listener {
        target: ListenerTarget::Controls,
        event: "submenuopen",
        handler: "onSubmenuOpen",
    },
    Listener {
        target: ListenerTarget::Controls,
        event: "submenuclose",
        handler: "onSubmenuClose",
    },
    Listener {
        target: ListenerTarget::Menu,
        event: "animationend",
        handler: "onAnimationEnd",
    },
    Listener {
        target: ListenerTarget::Menu,
        event: "animationcancel",
        handler: "onAnimationEnd",
    },
];

/// The class observer's options: class changes anywhere in the menu,
/// with the old value, as Shaka hides the submenu along with the menu
/// and only their old classes tell that the menu closed from a
/// submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassObserverOptions {
    pub attributes: bool,
    pub attribute_filter: [&'static str; 1],
    pub attribute_old_value: bool,
    pub subtree: bool,
}

pub const CLASS_OBSERVER_OPTIONS: ClassObserverOptions = ClassObserverOptions {
    attributes: true,
    attribute_filter: ["class"],
    attribute_old_value: true,
    subtree: true,
};

/// How many animation frames the instant-close flag stays set: it is
/// deleted in a nested `requestAnimationFrame`, so hidden by the
/// frame after, the menu can fade again.
pub const INSTANT_CLOSE_FRAMES: u32 = 2;

/// Which elements' markers an animation end may clear. When the
/// animation ran on the menu itself, the menu and every marked
/// descendant are candidates, as the menu zooms itself for the views
/// of the menu groups in it too; otherwise only the target's closest
/// marked ancestor (or itself) is. The caller then clears only those
/// marked with the ended zoom (`menu_transitions::clears_marker`).
/// `None` from the closest lookup stays a candidate the caller skips,
/// as the source's `instanceof HTMLElement` check does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkerParents {
    MenuAndMarkedDescendants,
    ClosestMarked(Option<u64>),
}

pub fn marker_parents(target_is_menu: bool, closest_marked: Option<u64>) -> MarkerParents {
    if target_is_menu {
        MarkerParents::MenuAndMarkedDescendants
    } else {
        MarkerParents::ClosestMarked(closest_marked)
    }
}

/// The menu `measureWithoutMenuZoom` measures in: the element's
/// closest overflow menu, or the element itself when it is in none
/// (the source's `?? element` fallback).
pub fn measure_menu(element: u64, closest_menu: Option<u64>) -> u64 {
    closest_menu.unwrap_or(element)
}

/// The inline style a measurement sets on each scaled animation's
/// target and removes again even when measuring fails. Inline, as the
/// menu's observers react to its classes.
pub const MEASURE_SCALE_PROPERTY: (&str, &str, &str) = ("scale", "none", "important");

/// The cleanup `setupMenuTransitions` returns, in source order:
/// disconnect the observer, remove exactly the setup listeners,
/// unmark every marked descendant, then delete the menu's own marker
/// and instant-close flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleanupPlan {
    pub disconnect_class_observer: bool,
    pub remove_listeners: [Listener; 4],
    pub unmark_marked_descendants: bool,
    pub delete_menu_marker: bool,
    pub delete_menu_instant_close: bool,
}

pub const CLEANUP_PLAN: CleanupPlan = CleanupPlan {
    disconnect_class_observer: true,
    remove_listeners: SETUP_LISTENERS,
    unmark_marked_descendants: true,
    delete_menu_marker: true,
    delete_menu_instant_close: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submenu_events_sit_on_the_controls_animation_events_on_the_menu() {
        let targets: Vec<ListenerTarget> = SETUP_LISTENERS
            .iter()
            .map(|listener| listener.target)
            .collect();
        assert_eq!(
            targets,
            vec![
                ListenerTarget::Controls,
                ListenerTarget::Controls,
                ListenerTarget::Menu,
                ListenerTarget::Menu,
            ]
        );
        assert_eq!(SETUP_LISTENERS[2].handler, SETUP_LISTENERS[3].handler);
        assert_eq!(SETUP_LISTENERS[3].event, "animationcancel");
    }

    #[test]
    fn the_class_observer_watches_old_classes_in_the_subtree() {
        assert_eq!(
            CLASS_OBSERVER_OPTIONS,
            ClassObserverOptions {
                attributes: true,
                attribute_filter: ["class"],
                attribute_old_value: true,
                subtree: true,
            }
        );
        assert_eq!(CLASS_OBSERVER_OPTIONS.attribute_filter, ["class"]);
        assert_eq!(
            OPEN_SUBMENU_SELECTOR,
            ":scope > .shaka-sub-menu:not(.shaka-hidden)"
        );
    }

    #[test]
    fn a_menu_animation_end_clears_the_menu_and_its_marked_descendants() {
        assert_eq!(
            marker_parents(true, Some(9)),
            MarkerParents::MenuAndMarkedDescendants
        );
        assert_eq!(
            marker_parents(false, Some(9)),
            MarkerParents::ClosestMarked(Some(9))
        );
        // No marked ancestor: the candidate is skipped, not the menu.
        assert_eq!(
            marker_parents(false, None),
            MarkerParents::ClosestMarked(None)
        );
    }

    #[test]
    fn measuring_falls_back_to_the_element_outside_a_menu() {
        assert_eq!(measure_menu(5, Some(2)), 2);
        assert_eq!(measure_menu(5, None), 5);
        assert_eq!(MEASURE_SCALE_PROPERTY, ("scale", "none", "important"));
    }

    #[test]
    fn the_instant_close_flag_lives_two_frames() {
        assert_eq!(INSTANT_CLOSE_FRAMES, 2);
        assert_eq!(MENU_INSTANT_CLOSE_DATASET, "ftMenuInstantClose");
    }

    #[test]
    fn cleanup_removes_exactly_what_setup_added() {
        assert_eq!(
            CLEANUP_PLAN,
            CleanupPlan {
                disconnect_class_observer: true,
                remove_listeners: SETUP_LISTENERS,
                unmark_marked_descendants: true,
                delete_menu_marker: true,
                delete_menu_instant_close: true,
            }
        );
        assert_eq!(CLEANUP_PLAN.remove_listeners, SETUP_LISTENERS);
        assert_eq!(MARKED_SELECTOR, "[data-ft-menu-transition]");
    }
}
