//! Port of `src/renderer/composables/useOnScreen.js`.
//!
//! Caller boundary: the shared `IntersectionObserver`, the Vue refs,
//! and the mount/unmount hooks stay with the caller, which assigns
//! each element a stable ID. This module owns the tracked-element
//! registry: which elements are watched and whether each currently
//! intersects. There is no JavaScript unit test for this module; the
//! tests below cover the branches of the source function.
//!
//! Running CSS animations keep the WebView drawing every frame, also
//! once their element scrolled away or its page is kept hidden for
//! Back. Content-visibility then skips the styles that would pause
//! them, so components take their animated parts out while this is
//! false.

use std::collections::HashMap;

/// Every component starts on screen until the observer reports.
pub const INITIAL_ON_SCREEN: bool = true;

/// What mounting a component asks of the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountOutcome {
    /// The component's starting value, always [`INITIAL_ON_SCREEN`].
    pub on_screen: bool,
    /// Create the shared observer first (`observer ??= ...`).
    pub create_observer: bool,
    /// Observe this element; false when there is no element.
    pub observe: bool,
}

/// The source's `tracked` map and shared-observer flag. The
/// JavaScript registry is module-global; here the caller owns it.
#[derive(Debug, Default)]
pub struct OnScreenTracker {
    tracked: HashMap<u64, bool>,
    observer_created: bool,
}

impl OnScreenTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// `onMounted`: a null element is not tracked and does not create
    /// the observer. Registering an element that is already tracked
    /// replaces its state with the new component's starting value, as
    /// `tracked.set` replaces the ref in the source.
    pub fn on_mount(&mut self, element: Option<u64>) -> MountOutcome {
        let Some(element) = element else {
            return MountOutcome {
                on_screen: INITIAL_ON_SCREEN,
                create_observer: false,
                observe: false,
            };
        };
        let create_observer = !self.observer_created;
        self.observer_created = true;
        self.tracked.insert(element, INITIAL_ON_SCREEN);
        MountOutcome {
            on_screen: INITIAL_ON_SCREEN,
            create_observer,
            observe: true,
        }
    }

    /// One observer entry: the new value for a tracked element, or
    /// `None` for an element nobody tracks any more, which the source
    /// skips.
    pub fn on_entry(&mut self, element: u64, is_intersecting: bool) -> Option<bool> {
        let state = self.tracked.get_mut(&element)?;
        *state = is_intersecting;
        Some(is_intersecting)
    }

    /// The current value of a tracked element.
    pub fn is_on_screen(&self, element: u64) -> Option<bool> {
        self.tracked.get(&element).copied()
    }

    /// `onBeforeUnmount`: whether the caller unobserves the element.
    /// A component that mounted without an element does nothing; the
    /// shared observer itself is never disconnected.
    pub fn on_before_unmount(&mut self, element: Option<u64>) -> bool {
        let Some(element) = element else {
            return false;
        };
        self.tracked.remove(&element);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounting_without_an_element_tracks_nothing() {
        let mut tracker = OnScreenTracker::new();
        assert_eq!(
            tracker.on_mount(None),
            MountOutcome {
                on_screen: true,
                create_observer: false,
                observe: false,
            }
        );
        assert_eq!(tracker.is_on_screen(1), None);
        assert!(!tracker.on_before_unmount(None));
    }

    #[test]
    fn the_first_element_creates_the_shared_observer() {
        let mut tracker = OnScreenTracker::new();
        assert!(tracker.on_mount(Some(1)).create_observer);
        assert!(!tracker.on_mount(Some(2)).create_observer);
        assert_eq!(tracker.is_on_screen(1), Some(true));
        assert_eq!(tracker.is_on_screen(2), Some(true));
    }

    #[test]
    fn entries_update_only_tracked_elements() {
        let mut tracker = OnScreenTracker::new();
        tracker.on_mount(Some(1));
        assert_eq!(tracker.on_entry(1, false), Some(false));
        assert_eq!(tracker.is_on_screen(1), Some(false));
        assert_eq!(tracker.on_entry(99, false), None);
        assert_eq!(tracker.on_entry(1, true), Some(true));
    }

    #[test]
    fn unmounting_untracks_and_asks_to_unobserve() {
        let mut tracker = OnScreenTracker::new();
        tracker.on_mount(Some(1));
        assert!(tracker.on_before_unmount(Some(1)));
        assert_eq!(tracker.is_on_screen(1), None);
        assert_eq!(tracker.on_entry(1, true), None);
        // The observer survives for the next component.
        assert!(!tracker.on_mount(Some(2)).create_observer);
    }

    #[test]
    fn remounting_an_element_starts_on_screen_again() {
        let mut tracker = OnScreenTracker::new();
        tracker.on_mount(Some(1));
        tracker.on_entry(1, false);
        assert!(tracker.on_mount(Some(1)).on_screen);
        assert_eq!(tracker.is_on_screen(1), Some(true));
    }
}
