//! Port of `src/renderer/views/Home/recommendationImpressions.js`.
//!
//! No JS unit test covers this module directly, so the tests below follow
//! the branches of the source. Caller boundary: the shared
//! `IntersectionObserver`, the dwell timer, and the impression callback
//! (with the entry it captured) stay with the caller; this module tracks
//! each element's visibility state and tells the caller when to start or
//! cancel a timer and when the observer can be released.

// A recommendation counts as seen once most of its card stays in view for
// a moment, so scrolling past it does not count.
pub const IMPRESSION_THRESHOLD: f64 = 0.6;
pub const IMPRESSION_DWELL_MS: u64 = 1000;

/// What the caller does after an observer entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryAction {
    Ignore,
    /// Cancel the element's pending dwell timer.
    CancelTimer,
    /// Start a dwell timer of this length; on fire, report through
    /// [`RecommendationImpressions::timer_fired`] and call the callback.
    StartTimer {
        dwell_ms: u64,
    },
}

/// What the caller does after unobserving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnobserveAction {
    /// The element was not observed with this callback; do nothing.
    pub ignored: bool,
    pub cancel_timer: bool,
    /// No card waits to be seen; disconnect the shared observer.
    pub disconnect_observer: bool,
}

struct ImpressionState<Element> {
    element: Element,
    callback_id: u64,
    visible: Option<bool>,
    timer_pending: bool,
}

/// Impression tracking for every card, sharing one observer.
#[derive(Default)]
pub struct RecommendationImpressions<Element> {
    states: Vec<ImpressionState<Element>>,
    observed_count: usize,
    observer_active: bool,
}

impl<Element: Clone + PartialEq> RecommendationImpressions<Element> {
    pub fn new() -> Self {
        Self {
            states: Vec::new(),
            observed_count: 0,
            observer_active: false,
        }
    }

    /// Starts observing `element` for the callback the caller registered
    /// under `callback_id`. Returns whether the caller must create the
    /// shared observer first. Observing an element again replaces its
    /// state and counts again, as in the original.
    pub fn observe(&mut self, element: Element, callback_id: u64) -> bool {
        let create_observer = !self.observer_active;
        self.observer_active = true;
        match self
            .states
            .iter_mut()
            .find(|state| state.element == element)
        {
            Some(state) => {
                state.callback_id = callback_id;
                state.visible = None;
                state.timer_pending = false;
            }
            None => self.states.push(ImpressionState {
                element,
                callback_id,
                visible: None,
                timer_pending: false,
            }),
        }
        self.observed_count += 1;
        create_observer
    }

    /// An `IntersectionObserver` entry for `element`.
    pub fn handle_entry(
        &mut self,
        element: &Element,
        is_intersecting: bool,
        intersection_ratio: f64,
    ) -> EntryAction {
        let Some(state) = self
            .states
            .iter_mut()
            .find(|state| &state.element == element)
        else {
            return EntryAction::Ignore;
        };
        // Browsers can report a target that slowly enters as
        // intersecting with a ratio of 0.
        let visible = is_intersecting && intersection_ratio >= IMPRESSION_THRESHOLD;
        if state.visible == Some(visible) {
            return EntryAction::Ignore;
        }
        state.visible = Some(visible);
        state.timer_pending = visible;
        if visible {
            EntryAction::StartTimer {
                dwell_ms: IMPRESSION_DWELL_MS,
            }
        } else {
            EntryAction::CancelTimer
        }
    }

    /// The dwell timer fired; returns the callback to call, if the
    /// element still has that timer pending.
    pub fn timer_fired(&mut self, element: &Element) -> Option<u64> {
        let state = self
            .states
            .iter_mut()
            .find(|state| &state.element == element)?;
        if !state.timer_pending {
            return None;
        }
        state.timer_pending = false;
        Some(state.callback_id)
    }

    /// Stops observing `element`, but only for the callback that
    /// observed it.
    pub fn unobserve(&mut self, element: &Element, callback_id: u64) -> UnobserveAction {
        let ignored = UnobserveAction {
            ignored: true,
            cancel_timer: false,
            disconnect_observer: false,
        };
        let Some(index) = self
            .states
            .iter()
            .position(|state| &state.element == element)
        else {
            return ignored;
        };
        if self.states[index].callback_id != callback_id {
            return ignored;
        }
        let state = self.states.remove(index);
        self.observed_count -= 1;
        let disconnect_observer = self.observed_count == 0;
        if disconnect_observer {
            self.observer_active = false;
        }
        UnobserveAction {
            ignored: false,
            cancel_timer: state.timer_pending,
            disconnect_observer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_of_the_card_must_stay_in_view() {
        let mut impressions = RecommendationImpressions::new();
        assert!(impressions.observe("card", 1));
        // Intersecting at a low ratio, as a slowly entering card
        // reports, is not visible yet.
        assert_eq!(
            impressions.handle_entry(&"card", true, 0.0),
            EntryAction::CancelTimer
        );
        assert_eq!(
            impressions.handle_entry(&"card", true, 0.59),
            EntryAction::Ignore
        );
        assert_eq!(
            impressions.handle_entry(&"card", true, IMPRESSION_THRESHOLD),
            EntryAction::StartTimer { dwell_ms: 1000 }
        );
        // Repeated visible entries do not restart the dwell.
        assert_eq!(
            impressions.handle_entry(&"card", true, 1.0),
            EntryAction::Ignore
        );
        assert_eq!(impressions.timer_fired(&"card"), Some(1));
        // The timer fires once.
        assert_eq!(impressions.timer_fired(&"card"), None);
    }

    #[test]
    fn scrolling_past_cancels_the_dwell() {
        let mut impressions = RecommendationImpressions::new();
        impressions.observe("card", 1);
        assert_eq!(
            impressions.handle_entry(&"card", true, 0.8),
            EntryAction::StartTimer { dwell_ms: 1000 }
        );
        assert_eq!(
            impressions.handle_entry(&"card", false, 0.0),
            EntryAction::CancelTimer
        );
        assert_eq!(impressions.timer_fired(&"card"), None);
        // Entries for unobserved elements are ignored.
        assert_eq!(
            impressions.handle_entry(&"other", true, 1.0),
            EntryAction::Ignore
        );
    }

    #[test]
    fn one_observer_is_shared_and_released_with_the_last_card() {
        let mut impressions = RecommendationImpressions::new();
        assert!(impressions.observe("a", 1));
        assert!(!impressions.observe("b", 2));
        impressions.handle_entry(&"a", true, 1.0);
        let action = impressions.unobserve(&"a", 1);
        assert_eq!(
            action,
            UnobserveAction {
                ignored: false,
                cancel_timer: true,
                disconnect_observer: false,
            }
        );
        let action = impressions.unobserve(&"b", 2);
        assert!(action.disconnect_observer);
        // The next card creates a fresh observer.
        assert!(impressions.observe("c", 3));
    }

    #[test]
    fn only_the_observing_callback_can_unobserve() {
        let mut impressions = RecommendationImpressions::new();
        impressions.observe("card", 1);
        assert!(impressions.unobserve(&"card", 2).ignored);
        assert!(impressions.unobserve(&"missing", 1).ignored);
        assert!(!impressions.unobserve(&"card", 1).ignored);
        // A second unobserve finds nothing.
        assert!(impressions.unobserve(&"card", 1).ignored);
    }
}
