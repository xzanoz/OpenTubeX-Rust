//! Port of `src/renderer/helpers/popoverPolyfill.js`: keeping the
//! polyfill's open class on popovers Vue re-renders.
//!
//! Caller boundary: applying `@oddbird/popover-polyfill`, the
//! `MutationObserver`, patching `HTMLElement.prototype`, and touching
//! class lists stay with the caller (the JS bridge). It identifies
//! elements by an opaque id, reports their state, and carries out
//! the actions returned here. No JavaScript test covers this file,
//! so the tests follow the branches of the source.

/// The class the polyfill marks open popovers with. CSS cannot be
/// polyfilled, so styles must match this class too.
pub const OPEN_CLASS: &str = ":popover-open";

/// The `HTMLElement` methods wrapped so the open set tracks them.
pub const WRAPPED_METHODS: [&str; 3] = ["showPopover", "hidePopover", "togglePopover"];

/// What loading the module does. Popover needs Chrome 114, which
/// some WebViews lack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupPlan {
    /// Native popover support: do nothing.
    Native,
    /// Apply the polyfill, then keep its open class restored.
    ApplyPolyfillAndKeepOpenClass,
}

/// The module top level: `if (!isSupported()) { apply(); keepOpenClass() }`.
pub fn startup_plan(is_supported: bool) -> StartupPlan {
    if is_supported {
        StartupPlan::Native
    } else {
        StartupPlan::ApplyPolyfillAndKeepOpenClass
    }
}

/// The element state the caller reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementState {
    pub is_connected: bool,
    pub has_popover_attribute: bool,
    pub has_open_class: bool,
}

/// What the mutation callback does to one tracked element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationAction {
    /// Gone or no longer a popover: stop tracking it.
    StopTracking(u64),
    /// Vue replaced the class attribute: restore the open class.
    RestoreOpenClass(u64),
}

/// The `open` set of `keepOpenClass`, in insertion order like the
/// JavaScript `Set`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OpenPopovers {
    open: Vec<u64>,
}

impl OpenPopovers {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self, element: u64) -> bool {
        self.open.contains(&element)
    }

    /// `track`: after a wrapped method runs, an element carrying the
    /// open class joins the set and one without it leaves. Returns
    /// the elements to observe for `class` attribute changes, after
    /// disconnecting the observer, in set order.
    pub fn track(&mut self, element: u64, has_open_class: bool) -> Vec<u64> {
        if has_open_class {
            if !self.open.contains(&element) {
                self.open.push(element);
            }
        } else {
            self.open.retain(|open| *open != element);
        }
        self.open.clone()
    }

    /// The wrapper runs `track` in a `finally`, so it happens whether
    /// the original method returned or threw; the caller rethrows.
    pub fn track_after_call(&mut self, element: u64, has_open_class: bool) -> Vec<u64> {
        self.track(element, has_open_class)
    }

    /// The `MutationObserver` callback. `states` reports every
    /// tracked element; one missing from it is treated as
    /// disconnected. Actions come back in set order.
    pub fn on_mutation(&mut self, states: &[(u64, ElementState)]) -> Vec<MutationAction> {
        let mut actions = Vec::new();
        let mut still_open = Vec::new();
        for element in self.open.drain(..) {
            let state = states
                .iter()
                .find(|(id, _)| *id == element)
                .map(|(_, state)| *state);
            match state {
                Some(state) if state.is_connected && state.has_popover_attribute => {
                    if !state.has_open_class {
                        actions.push(MutationAction::RestoreOpenClass(element));
                    }
                    still_open.push(element);
                }
                _ => actions.push(MutationAction::StopTracking(element)),
            }
        }
        self.open = still_open;
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(connected: bool, popover: bool, open: bool) -> ElementState {
        ElementState {
            is_connected: connected,
            has_popover_attribute: popover,
            has_open_class: open,
        }
    }

    #[test]
    fn native_support_skips_the_polyfill() {
        assert_eq!(startup_plan(true), StartupPlan::Native);
        assert_eq!(
            startup_plan(false),
            StartupPlan::ApplyPolyfillAndKeepOpenClass
        );
    }

    #[test]
    fn tracking_adds_open_and_removes_closed() {
        let mut open = OpenPopovers::new();
        assert_eq!(open.track(1, true), vec![1]);
        assert_eq!(open.track(2, true), vec![1, 2]);
        // Re-tracking an open element does not duplicate it.
        assert_eq!(open.track(1, true), vec![1, 2]);
        assert_eq!(open.track(1, false), vec![2]);
        assert!(!open.is_open(1));
        assert!(open.is_open(2));
    }

    #[test]
    fn mutation_restores_a_stripped_open_class() {
        let mut open = OpenPopovers::new();
        open.track(1, true);
        open.track(2, true);
        let actions =
            open.on_mutation(&[(1, state(true, true, false)), (2, state(true, true, true))]);
        assert_eq!(actions, vec![MutationAction::RestoreOpenClass(1)]);
        assert!(open.is_open(1) && open.is_open(2));
    }

    #[test]
    fn mutation_drops_disconnected_and_non_popovers() {
        let mut open = OpenPopovers::new();
        open.track(1, true);
        open.track(2, true);
        open.track(3, true);
        let actions = open.on_mutation(&[
            (1, state(false, true, true)),
            (2, state(true, false, true)),
            // 3 is not reported at all.
        ]);
        assert_eq!(
            actions,
            vec![
                MutationAction::StopTracking(1),
                MutationAction::StopTracking(2),
                MutationAction::StopTracking(3),
            ]
        );
        assert_eq!(open.track(4, true), vec![4]);
    }
}
