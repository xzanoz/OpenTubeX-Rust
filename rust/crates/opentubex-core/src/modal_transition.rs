//! Modal leave transition, ported from
//! `src/renderer/helpers/modalTransition.js`.
//!
//! Caller boundary: Vue, the DOM, and the backdrop handoff stay with the
//! caller. This module holds the decisions: which animations the leave
//! waits for, when a leaving modal is removed at once, and the transition
//! hook shape. The caller registers the after-leave callback in its own
//! weak map keyed by element, applies the class, inert, focus, and
//! aria-hidden changes named in [`LeavePlan`], awaits the animations
//! [`leave_waits_for`] keeps, releases the backdrop, and removes the
//! element, which runs and deletes the callback. No JavaScript unit test
//! covers this file, so the tests below follow the branches of the source.

pub const MODAL_LEAVE_ACTIVE_CLASS: &str = "modal-leave-active";
pub const MODAL_BACKDROP_ENTER_OPACITY_PROPERTY: &str = "--modal-backdrop-enter-opacity";
pub const MODAL_BACKDROP_ENTER_FILTER_PROPERTY: &str = "--modal-backdrop-enter-filter";

/// The Vue transition hooks the modal leave transition installs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModalTransitionHooks {
    pub name: &'static str,
    pub mode: &'static str,
    pub persisted: bool,
}

pub const MODAL_LEAVE_TRANSITION: ModalTransitionHooks = ModalTransitionHooks {
    name: "ModalLeaveTransition",
    mode: "default",
    persisted: false,
};

/// What leaving a modal does, from the element facts the caller reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeavePlan {
    /// Remove the element (and run its after-leave callback) at once,
    /// without the leave animation: Android predictive Back already
    /// played the exit and suppresses the leave animation, then restores
    /// the styles once the modal should be gone.
    pub remove_at_once: bool,
    /// Track the leaving backdrop so a modal that opens meanwhile can
    /// take over its dim and blur. Only HTML elements have one.
    pub track_backdrop: bool,
    /// Make the element inert: a closing modal must not take input meant
    /// for what it uncovers, and focus restoration and shortcut handlers
    /// expect focus to leave with the modal, as on removal.
    pub make_inert: bool,
    /// Blur the focused element inside the modal, for the same reason.
    pub blur_focused_inside: bool,
    /// Hide the leaving modal from assistive technology at once.
    pub set_aria_hidden: bool,
}

/// `animation_name_none` is the element's inline `animation-name: none`,
/// `is_html_element` whether it is an `HTMLElement`, and
/// `focus_inside` whether the document's active element is an
/// `HTMLElement` the modal contains.
pub fn leave_plan(
    is_html_element: bool,
    animation_name_none: bool,
    focus_inside: bool,
) -> LeavePlan {
    if is_html_element && animation_name_none {
        return LeavePlan {
            remove_at_once: true,
            track_backdrop: false,
            make_inert: false,
            blur_focused_inside: false,
            set_aria_hidden: false,
        };
    }
    LeavePlan {
        remove_at_once: false,
        track_backdrop: is_html_element,
        make_inert: is_html_element,
        blur_focused_inside: focus_inside,
        set_aria_hidden: true,
    }
}

/// Which element an animation in the modal's subtree targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationTarget {
    /// The modal element itself.
    Modal,
    /// The dialog, the modal's first element child.
    Dialog,
    Other,
}

/// The leave awaits the animations instead of their CSS duration, since
/// the animation speed setting changes their playback rate, but only the
/// modal's and its dialog's: other subtree animations do not hold it.
pub fn leave_waits_for(target: AnimationTarget) -> bool {
    matches!(target, AnimationTarget::Modal | AnimationTarget::Dialog)
}

/// The backdrop properties an entering modal starts from, when a leaving
/// modal handed its backdrop over. The caller computes the dim opacity
/// from the handed-over background color and sets both properties; with
/// no handoff, neither is set. Only HTML elements take part.
pub fn enter_backdrop_properties(
    is_html_element: bool,
    handed_over: bool,
) -> Option<[&'static str; 2]> {
    (is_html_element && handed_over).then_some([
        MODAL_BACKDROP_ENTER_OPACITY_PROPERTY,
        MODAL_BACKDROP_ENTER_FILTER_PROPERTY,
    ])
}

/// The child a modal transition applies to: the first slot child that is
/// not a comment, by index, or none when the slot holds only comments.
pub fn transition_child(is_comment: &[bool]) -> Option<usize> {
    is_comment.iter().position(|comment| !comment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppressed_animation_removes_at_once() {
        let plan = leave_plan(true, true, true);
        assert!(plan.remove_at_once);
        assert!(!plan.track_backdrop && !plan.make_inert && !plan.set_aria_hidden);
        // A non-HTML element has no inline animation name to suppress it.
        assert!(!leave_plan(false, true, false).remove_at_once);
    }

    #[test]
    fn ordinary_leave_tracks_backdrop_and_clears_focus() {
        let plan = leave_plan(true, false, true);
        assert!(!plan.remove_at_once);
        assert!(plan.track_backdrop && plan.make_inert && plan.blur_focused_inside);
        assert!(plan.set_aria_hidden);
        let plan = leave_plan(false, false, false);
        assert!(!plan.track_backdrop && !plan.make_inert && !plan.blur_focused_inside);
        assert!(plan.set_aria_hidden);
    }

    #[test]
    fn leave_waits_only_for_modal_and_dialog_animations() {
        assert!(leave_waits_for(AnimationTarget::Modal));
        assert!(leave_waits_for(AnimationTarget::Dialog));
        assert!(!leave_waits_for(AnimationTarget::Other));
    }

    #[test]
    fn enter_sets_backdrop_properties_only_on_handoff() {
        assert_eq!(
            enter_backdrop_properties(true, true),
            Some([
                "--modal-backdrop-enter-opacity",
                "--modal-backdrop-enter-filter"
            ])
        );
        assert_eq!(enter_backdrop_properties(true, false), None);
        assert_eq!(enter_backdrop_properties(false, true), None);
    }

    #[test]
    fn transition_applies_to_first_non_comment_child() {
        assert_eq!(transition_child(&[true, false, false]), Some(1));
        assert_eq!(transition_child(&[false]), Some(0));
        assert_eq!(transition_child(&[true, true]), None);
        assert_eq!(transition_child(&[]), None);
        assert_eq!(MODAL_LEAVE_TRANSITION.name, "ModalLeaveTransition");
        assert_eq!(MODAL_LEAVE_TRANSITION.mode, "default");
        assert!(!std::hint::black_box(MODAL_LEAVE_TRANSITION.persisted));
    }
}
