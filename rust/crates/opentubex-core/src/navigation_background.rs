//! Port of `nextAnimationFrame` from
//! `src/renderer/tabs/TabNavigationService.js`.
//! The unit tests below mirror `tests/unit/navigation-background.test.mjs`.
//!
//! The browser primitives become events fed to [`NextAnimationFrame`]:
//! starting it registers the visibility listener, the animation frame and
//! the fallback timeout; whichever of a frame, the timeout or the app
//! becoming hidden arrives first completes the wait and releases all three.

/// How long visible navigation waits for a frame before completing anyway
/// (`NAVIGATION_FRAME_TIMEOUT_MS` in the JavaScript).
pub const NAVIGATION_FRAME_TIMEOUT_MS: u64 = 1000;

/// One pending wait for the next animation frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextAnimationFrame {
    done: bool,
    listening: bool,
    /// Outstanding animation frames cancelled on completion.
    pub cancellations: usize,
    /// Fallback timeouts cleared on completion.
    pub cleared_timeouts: usize,
}

impl NextAnimationFrame {
    /// Starts the wait. A hidden app completes at once, without registering
    /// a listener, frame or timeout, as hidden WebViews stop rendering
    /// frames and must not hold later queue navigations.
    pub fn start(hidden: bool) -> Self {
        Self {
            done: hidden,
            listening: !hidden,
            cancellations: 0,
            cleared_timeouts: 0,
        }
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Whether the visibility listener is still registered.
    pub fn is_listening(&self) -> bool {
        self.listening
    }

    /// The document's visibility changed.
    pub fn on_visibility_change(&mut self, hidden: bool) {
        if hidden {
            self.finish();
        }
    }

    /// The requested animation frame rendered.
    pub fn on_frame(&mut self) {
        self.finish();
    }

    /// The fallback timeout expired without a frame, as when a minimized
    /// window's compositor stops producing frames while the document stays
    /// visible.
    pub fn on_timeout(&mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        if self.done {
            return;
        }
        self.done = true;
        self.listening = false;
        self.cancellations += 1;
        self.cleared_timeouts += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_completes_without_a_rendered_frame_when_already_hidden() {
        let wait = NextAnimationFrame::start(true);
        assert!(wait.is_done());
        assert!(!wait.is_listening(), "visibility listeners are released");
        assert_eq!(wait.cancellations, 0);
    }

    #[test]
    fn navigation_completes_without_a_rendered_frame_when_hidden_during_the_wait() {
        let mut wait = NextAnimationFrame::start(false);
        assert!(!wait.is_done());
        wait.on_visibility_change(true);
        assert!(wait.is_done());
        assert!(!wait.is_listening(), "visibility listeners are released");
        assert_eq!(wait.cancellations, 1, "the outstanding frame is cancelled");
    }

    #[test]
    fn visible_navigation_still_waits_for_a_rendered_frame_and_cleans_up_its_listener() {
        let mut wait = NextAnimationFrame::start(false);
        wait.on_visibility_change(false);
        assert!(!wait.is_done());
        wait.on_frame();
        assert!(wait.is_done());
        assert!(!wait.is_listening());
        assert_eq!(wait.cleared_timeouts, 1, "the fallback timeout is cleared");
    }

    #[test]
    fn visible_navigation_completes_when_no_frame_arrives() {
        let mut wait = NextAnimationFrame::start(false);
        wait.on_timeout();
        assert!(wait.is_done());
        assert!(!wait.is_listening());
        assert_eq!(wait.cancellations, 1, "the outstanding frame is cancelled");
    }
}
