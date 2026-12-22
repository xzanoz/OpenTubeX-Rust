//! Port of `src/renderer/helpers/shimmerVisibility.js`.
//!
//! Caller boundary: the DOM, `IntersectionObserver`, `MutationObserver`
//! and the window-minimized listener stay with the caller. This module
//! decides, for each element and mutation, whether to observe, forget or
//! toggle the visibility attributes that pause loading animations
//! outside their clipped viewport or a visible window.

/// Set on a shimmer element while it intersects its clipped viewport.
pub const SHIMMER_VISIBLE_ATTRIBUTE: &str = "data-shimmer-visible";
/// Set on the root element while the app window is hidden; also pauses
/// infinite spinners, which have no visibility tracking of their own.
pub const APP_HIDDEN_ATTRIBUTE: &str = "data-app-hidden";
/// The class marking a loading shimmer element.
pub const SHIMMER_CLASS: &str = "ft-shimmer";

/// What to do with an element whose class may have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShimmerUpdate {
    /// Newly a shimmer: drop any stale visibility attribute, then observe.
    Observe,
    /// No longer a shimmer: stop observing and drop the attribute.
    Forget,
    Nothing,
}

pub fn shimmer_update(has_shimmer_class: bool, observed: bool) -> ShimmerUpdate {
    match (has_shimmer_class, observed) {
        (true, false) => ShimmerUpdate::Observe,
        (false, true) => ShimmerUpdate::Forget,
        _ => ShimmerUpdate::Nothing,
    }
}

/// The `data-shimmer-visible` value an intersection entry sets, or
/// `None` for an element no longer observed. Edge contact counts as
/// intersecting, which the caller's default-threshold observer reports.
pub fn shimmer_visible(observed: bool, is_intersecting: bool) -> Option<bool> {
    observed.then_some(is_intersecting)
}

/// Only element nodes are scanned for shimmers (`Node.ELEMENT_NODE`).
pub fn should_scan(node_type: u32) -> bool {
    node_type == 1
}

/// How one mutation record is handled. Attribute records only re-check
/// their target; child-list records scan added subtrees, and any removal
/// triggers a sweep for observed elements no longer in the document.
/// Text updates and the visibility attributes themselves need no scan,
/// as the observer only watches `class` attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MutationPlan {
    pub update_target: bool,
    pub scan_added: bool,
    pub sweep_removed: bool,
}

pub fn mutation_plan(is_attributes: bool, removed_count: usize) -> MutationPlan {
    if is_attributes {
        MutationPlan {
            update_target: true,
            scan_added: false,
            sweep_removed: false,
        }
    } else {
        MutationPlan {
            update_target: false,
            scan_added: true,
            sweep_removed: removed_count > 0,
        }
    }
}

/// In the removal sweep, an observed element the root no longer contains
/// is forgotten.
pub fn should_forget_removed(observed: bool, contained_in_root: bool) -> bool {
    observed && !contained_in_root
}

/// Whether `data-app-hidden` is set: the window is minimized or hidden
/// to the tray (which Electron may not report as a visibility event),
/// or the document itself is hidden.
pub fn app_hidden(window_hidden: bool, document_hidden: bool) -> bool {
    window_hidden || document_hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_changes_start_and_stop_observing() {
        assert_eq!(shimmer_update(true, false), ShimmerUpdate::Observe);
        assert_eq!(shimmer_update(false, true), ShimmerUpdate::Forget);
        assert_eq!(shimmer_update(true, true), ShimmerUpdate::Nothing);
        assert_eq!(shimmer_update(false, false), ShimmerUpdate::Nothing);
    }

    #[test]
    fn intersections_only_touch_observed_elements() {
        assert_eq!(shimmer_visible(true, true), Some(true));
        assert_eq!(shimmer_visible(true, false), Some(false));
        assert_eq!(shimmer_visible(false, true), None);
    }

    #[test]
    fn only_element_nodes_are_scanned() {
        assert!(should_scan(1));
        assert!(!should_scan(3));
        assert!(!should_scan(8));
    }

    #[test]
    fn mutations_scan_additions_and_sweep_removals() {
        assert_eq!(
            mutation_plan(true, 2),
            MutationPlan {
                update_target: true,
                scan_added: false,
                sweep_removed: false,
            }
        );
        assert_eq!(
            mutation_plan(false, 0),
            MutationPlan {
                update_target: false,
                scan_added: true,
                sweep_removed: false,
            }
        );
        assert!(mutation_plan(false, 1).sweep_removed);
    }

    #[test]
    fn removed_observed_elements_are_forgotten() {
        assert!(should_forget_removed(true, false));
        assert!(!should_forget_removed(true, true));
        assert!(!should_forget_removed(false, false));
    }

    #[test]
    fn either_hidden_signal_pauses_animations() {
        assert!(app_hidden(true, false));
        assert!(app_hidden(false, true));
        assert!(!app_hidden(false, false));
    }
}
