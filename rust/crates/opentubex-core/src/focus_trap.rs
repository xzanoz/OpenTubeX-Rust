//! Keeping Tab inside a dialog, ported from
//! `src/renderer/helpers/focusTrap.js`.
//!
//! The DOM stays with the caller: it queries the container with
//! [`FOCUSABLE_SELECTOR`], reports each candidate's facts for
//! [`is_tab_stop`], and for a key press reports where the active element
//! sits among the stops. It then prevents the default and focuses the
//! stop [`trap_tab_key`] names, if any.

/// Elements that can be in the Tab order. [`is_tab_stop`] drops the
/// disabled, hidden and inert ones, and those taken out with
/// `tabindex="-1"`.
pub const FOCUSABLE_SELECTOR: &str =
    "a[href], button, input:not([type=\"hidden\"]), select, textarea, summary, [tabindex]";

/// A radio group is one stop: its checked radio, or its first one while
/// none is checked. A radio with no name is a group of its own.
pub fn is_radio_group_stop(
    checked: bool,
    name_is_empty: bool,
    group_has_checked: bool,
    is_first_in_group: bool,
) -> bool {
    checked || name_is_empty || (!group_has_checked && is_first_in_group)
}

/// One element matching [`FOCUSABLE_SELECTOR`], as the caller reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabStopCandidate {
    /// The element's `tabIndex`; negative means taken out of the order.
    pub tab_index: i32,
    /// Whether it matches `:disabled`.
    pub disabled: bool,
    /// Whether it sits inside an `[inert]` subtree.
    pub inert: bool,
    /// For a radio input, whether it is its group's stop (see
    /// [`is_radio_group_stop`]); `None` for everything else.
    pub radio_group_stop: Option<bool>,
    /// Whether it is rendered, visibility included.
    pub rendered: bool,
}

/// Whether a candidate is one of the stops Tab moves through.
pub fn is_tab_stop(candidate: &TabStopCandidate) -> bool {
    candidate.tab_index >= 0
        && !candidate.disabled
        && !candidate.inert
        && candidate.radio_group_stop != Some(false)
        && candidate.rendered
}

/// Where the active element sits, for a Tab press inside a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveElement {
    /// On the stop with this index.
    Stop(usize),
    /// Nowhere, on the dialog itself, or outside it.
    Outside,
    /// Inside the dialog but outside the Tab order (such as a list item
    /// that arrow keys move to), before its first stop.
    BeforeFirstStop,
    /// Inside the dialog but outside the Tab order, after its last stop.
    AfterLastStop,
    /// Inside the dialog but outside the Tab order, between its stops.
    BetweenStops,
}

/// What the caller does with a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapAction {
    /// Leave the key alone: not a Tab the trap handles, or Tab already
    /// moves where it should.
    Ignore,
    /// Prevent the default and move nothing: the dialog has no stops, so
    /// the focus stays.
    KeepFocus,
    /// Prevent the default and focus the stop with this index.
    Focus(usize),
}

/// Keeps Tab and Shift+Tab inside a dialog: they wrap from its last stop
/// to its first and back. Focus on the dialog itself, or outside it,
/// moves to its first or last stop. Keys another handler took, and Tab
/// with Ctrl, Alt or Meta, are left alone.
#[allow(clippy::too_many_arguments)]
pub fn trap_tab_key(
    key_is_tab: bool,
    default_prevented: bool,
    ctrl_key: bool,
    alt_key: bool,
    meta_key: bool,
    has_container: bool,
    shift_key: bool,
    stop_count: usize,
    active: ActiveElement,
) -> TrapAction {
    if !key_is_tab || default_prevented || ctrl_key || alt_key || meta_key || !has_container {
        return TrapAction::Ignore;
    }
    if stop_count == 0 {
        return TrapAction::KeepFocus;
    }

    let first = 0;
    let last = stop_count - 1;
    let target = match active {
        ActiveElement::Stop(index) if shift_key && index == first => Some(last),
        ActiveElement::Stop(index) if !shift_key && index == last => Some(first),
        ActiveElement::Stop(_) => None,
        ActiveElement::Outside => Some(if shift_key { last } else { first }),
        ActiveElement::BeforeFirstStop if shift_key => Some(last),
        ActiveElement::AfterLastStop if !shift_key => Some(first),
        ActiveElement::BeforeFirstStop
        | ActiveElement::AfterLastStop
        | ActiveElement::BetweenStops => None,
    };
    target.map_or(TrapAction::Ignore, TrapAction::Focus)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> TabStopCandidate {
        TabStopCandidate {
            tab_index: 0,
            disabled: false,
            inert: false,
            radio_group_stop: None,
            rendered: true,
        }
    }

    #[test]
    fn tab_stops_drop_disabled_hidden_inert_and_removed_elements() {
        assert!(is_tab_stop(&candidate()));
        for changed in [
            TabStopCandidate {
                tab_index: -1,
                ..candidate()
            },
            TabStopCandidate {
                disabled: true,
                ..candidate()
            },
            TabStopCandidate {
                inert: true,
                ..candidate()
            },
            TabStopCandidate {
                rendered: false,
                ..candidate()
            },
            TabStopCandidate {
                radio_group_stop: Some(false),
                ..candidate()
            },
        ] {
            assert!(!is_tab_stop(&changed), "{changed:?}");
        }
        assert!(is_tab_stop(&TabStopCandidate {
            radio_group_stop: Some(true),
            ..candidate()
        }));
    }

    #[test]
    fn a_radio_group_has_one_stop() {
        // The checked radio, wherever it sits in the group.
        assert!(is_radio_group_stop(true, false, true, false));
        // No name: a group of its own.
        assert!(is_radio_group_stop(false, true, true, false));
        // None checked: only the first.
        assert!(is_radio_group_stop(false, false, false, true));
        assert!(!is_radio_group_stop(false, false, false, false));
        // Another radio is checked: the rest are not stops.
        assert!(!is_radio_group_stop(false, false, true, true));
    }

    fn trap(shift: bool, active: ActiveElement) -> TrapAction {
        trap_tab_key(true, false, false, false, false, true, shift, 3, active)
    }

    #[test]
    fn tab_wraps_at_both_ends_and_moves_normally_between() {
        assert_eq!(trap(false, ActiveElement::Stop(2)), TrapAction::Focus(0));
        assert_eq!(trap(true, ActiveElement::Stop(0)), TrapAction::Focus(2));
        assert_eq!(trap(false, ActiveElement::Stop(0)), TrapAction::Ignore);
        assert_eq!(trap(false, ActiveElement::Stop(1)), TrapAction::Ignore);
        assert_eq!(trap(true, ActiveElement::Stop(2)), TrapAction::Ignore);
    }

    #[test]
    fn focus_outside_the_stops_enters_at_the_nearest_end() {
        assert_eq!(trap(false, ActiveElement::Outside), TrapAction::Focus(0));
        assert_eq!(trap(true, ActiveElement::Outside), TrapAction::Focus(2));
        assert_eq!(
            trap(true, ActiveElement::BeforeFirstStop),
            TrapAction::Focus(2)
        );
        assert_eq!(
            trap(false, ActiveElement::AfterLastStop),
            TrapAction::Focus(0)
        );
        // Moving inward from outside the order is left to the browser.
        assert_eq!(
            trap(false, ActiveElement::BeforeFirstStop),
            TrapAction::Ignore
        );
        assert_eq!(trap(true, ActiveElement::AfterLastStop), TrapAction::Ignore);
        assert_eq!(trap(false, ActiveElement::BetweenStops), TrapAction::Ignore);
        assert_eq!(trap(true, ActiveElement::BetweenStops), TrapAction::Ignore);
    }

    #[test]
    fn other_keys_and_handled_tabs_are_left_alone() {
        for (tab, prevented, ctrl, alt, meta, container) in [
            (false, false, false, false, false, true),
            (true, true, false, false, false, true),
            (true, false, true, false, false, true),
            (true, false, false, true, false, true),
            (true, false, false, false, true, true),
            (true, false, false, false, false, false),
        ] {
            assert_eq!(
                trap_tab_key(
                    tab,
                    prevented,
                    ctrl,
                    alt,
                    meta,
                    container,
                    false,
                    3,
                    ActiveElement::Outside
                ),
                TrapAction::Ignore
            );
        }
    }

    #[test]
    fn a_dialog_without_stops_keeps_the_focus() {
        assert_eq!(
            trap_tab_key(
                true,
                false,
                false,
                false,
                false,
                true,
                false,
                0,
                ActiveElement::Outside
            ),
            TrapAction::KeepFocus
        );
    }
}
