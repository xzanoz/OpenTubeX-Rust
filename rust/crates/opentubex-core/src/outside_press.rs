//! Port of `src/renderer/helpers/outsidePress.js`.
//! Tests mirror `tests/unit/outside-press.test.mjs`.
//! The caller owns the document listeners (`pointerdown`/`pointerup`/
//! `pointercancel`, with its capture flag) and forwards events here; a
//! completed press comes back from [`OutsidePress::pointer_up`] as the
//! payload recorded at `pointerdown`, for the caller to hand to its handler.

use std::collections::HashMap;

/// Tracks presses by pointer id. A press only counts once it ends:
/// Android delivers the start of an edge Back swipe to the page before
/// cancelling it, and closing a popup on `pointerdown` would let that
/// Back also close the layer behind the popup.
pub struct OutsidePress<T> {
    presses: HashMap<i64, T>,
    listening: bool,
}

impl<T> Default for OutsidePress<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> OutsidePress<T> {
    pub fn new() -> Self {
        Self {
            presses: HashMap::new(),
            listening: true,
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening
    }

    pub fn pointer_down(&mut self, pointer_id: i64, press: T) {
        if self.listening {
            self.presses.insert(pointer_id, press);
        }
    }

    /// Ends a press, returning the payload from its `pointerdown`.
    pub fn pointer_up(&mut self, pointer_id: i64) -> Option<T> {
        if self.listening {
            self.presses.remove(&pointer_id)
        } else {
            None
        }
    }

    pub fn pointer_cancel(&mut self, pointer_id: i64) {
        self.presses.remove(&pointer_id);
    }

    /// Removes the listeners: pending presses are dropped and later
    /// events are ignored.
    pub fn stop(&mut self) {
        self.listening = false;
        self.presses.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_closes_popups_only_once_it_ends_not_when_android_claims_it_for_back() {
        let mut outside = OutsidePress::new();
        let mut presses = Vec::new();

        outside.pointer_down(1, "edge");
        outside.pointer_cancel(1);
        if let Some(press) = outside.pointer_up(1) {
            presses.push(press);
        }
        assert!(presses.is_empty());

        outside.pointer_down(2, "page");
        // The handler receives the press start, not the `pointerup` target.
        if let Some(press) = outside.pointer_up(2) {
            presses.push(press);
        }
        assert_eq!(presses, ["page"]);

        outside.stop();
        assert!(!outside.is_listening());
        outside.pointer_down(3, "page");
        assert_eq!(outside.pointer_up(3), None);
    }
}
