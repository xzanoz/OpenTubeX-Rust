//! Port of `src/renderer/composables/usePlaybackFollow.js`.
//!
//! Caller boundary: Vue refs and watchers, the DOM scroller, timers, and
//! the reduced motion setting stay with the caller, which binds the same
//! events and modifiers as `WatchVideoChapters` and applies the scroll
//! actions this module returns. Measurements are CSS pixels, fractional
//! at fractional UI scales.

/// A remaining range up to this size is rounding at fractional UI scales.
pub const SCROLL_RANGE_TOLERANCE: f64 = 1.0;
/// The sync button's inset from the list's bottom, also kept above it.
pub const SYNC_BUTTON_INSET: f64 = 12.0;
/// The sync button's minimum height, until the first measurement.
pub const SYNC_BUTTON_MIN_BLOCK_SIZE: f64 = 40.0;

/// The keys that scroll a focused list.
pub const SCROLL_KEYS: [&str; 6] = ["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"];

/// A scroller's measurements at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollerMetrics {
    pub scroll_height: f64,
    pub client_height: f64,
    pub scroll_top: f64,
}

/// A scroll to the very end the caller applies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollToEnd {
    /// `scrollTop` set directly, under reduced motion.
    Instant { top: f64 },
    /// `scrollTo` with smooth behavior.
    Smooth { top: f64 },
}

/// Lets a list that follows playback, such as the chapters or the
/// transcript, stop following when it is scrolled by hand, until the sync
/// button or the component brings it back by setting `following`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackFollow {
    pub following: bool,
    pub sync_button_block_size: f64,
    keep_at_end: bool,
    touch_start_y: Option<f64>,
}

impl Default for PlaybackFollow {
    fn default() -> Self {
        Self {
            following: true,
            sync_button_block_size: 0.0,
            keep_at_end: false,
            touch_start_y: None,
        }
    }
}

impl PlaybackFollow {
    pub fn new() -> Self {
        Self::default()
    }

    /// The room below the content for the sync button: nothing while
    /// following, else the button's measured height (its minimum until
    /// measured, and for a `NaN` measurement, as `||` falls back) plus
    /// the inset above and below, so the last row can scroll past it.
    pub fn sync_space(&self) -> f64 {
        if self.following {
            return 0.0;
        }
        let block_size =
            if self.sync_button_block_size == 0.0 || self.sync_button_block_size.is_nan() {
                SYNC_BUTTON_MIN_BLOCK_SIZE
            } else {
                self.sync_button_block_size
            };
        block_size + SYNC_BUTTON_INSET * 2.0
    }

    /// Whether the list has a scroll range worth syncing. The room left
    /// below the last row for the sync button is not one.
    pub fn can_scroll(&self, scroller: Option<ScrollerMetrics>) -> bool {
        match scroller {
            Some(metrics) => {
                metrics.scroll_height - metrics.client_height - self.sync_space()
                    > SCROLL_RANGE_TOLERANCE
            }
            None => false,
        }
    }

    /// Whether the list can scroll further down (positive direction) or
    /// up (negative).
    pub fn can_scroll_toward(&self, scroller: Option<ScrollerMetrics>, direction: f64) -> bool {
        let metrics = match scroller {
            Some(metrics) if direction != 0.0 => metrics,
            _ => return false,
        };
        if direction < 0.0 {
            metrics.scroll_top > SCROLL_RANGE_TOLERANCE
        } else {
            metrics.scroll_height - metrics.client_height - metrics.scroll_top
                > SCROLL_RANGE_TOLERANCE
        }
    }

    /// Stops following, when following is allowed and the list can scroll.
    pub fn stop_following(&mut self, can_follow: bool, scroller: Option<ScrollerMetrics>) {
        if self.following && can_follow && self.can_scroll(scroller) {
            self.following = false;
        }
    }

    /// A downward wheel that settles in the sync button's room continues
    /// to the end, so the last row clears the button.
    pub fn continue_to_end(
        &self,
        scroller: Option<ScrollerMetrics>,
        reduced_motion: bool,
    ) -> Option<ScrollToEnd> {
        let metrics = scroller?;
        if !self.keep_at_end {
            return None;
        }
        let remaining = metrics.scroll_height - metrics.client_height - metrics.scroll_top;
        if remaining <= SCROLL_RANGE_TOLERANCE
            || remaining > self.sync_space() + SCROLL_RANGE_TOLERANCE
        {
            return None;
        }
        Some(if reduced_motion {
            ScrollToEnd::Instant {
                top: metrics.scroll_height,
            }
        } else {
            ScrollToEnd::Smooth {
                top: metrics.scroll_height,
            }
        })
    }

    /// The sync space watcher: losing the space releases the end, gaining
    /// it continues there.
    pub fn on_sync_space_change(
        &mut self,
        space: f64,
        scroller: Option<ScrollerMetrics>,
        reduced_motion: bool,
    ) -> Option<ScrollToEnd> {
        if space == 0.0 {
            self.keep_at_end = false;
            None
        } else {
            self.continue_to_end(scroller, reduced_motion)
        }
    }

    /// A wheel event. A sideways trackpad swipe cannot scroll the list;
    /// every event of a downward gesture keeps the end, not only the
    /// first.
    pub fn handle_wheel(
        &mut self,
        delta_y: f64,
        can_follow: bool,
        scroller: Option<ScrollerMetrics>,
    ) {
        if delta_y == 0.0 {
            self.keep_at_end = false;
            return;
        }
        self.keep_at_end = delta_y > 0.0;
        self.stop_following(can_follow, scroller);
    }

    /// A touch starting: only a single touch is tracked.
    pub fn handle_touch_start(&mut self, touch_client_ys: &[f64]) {
        self.keep_at_end = false;
        self.touch_start_y = if touch_client_ys.len() == 1 {
            Some(touch_client_ys[0])
        } else {
            None
        };
    }

    /// A touch moving. Like the browser, only the first movement decides
    /// whether the swipe scrolls this list; a finger moving up scrolls
    /// the list down.
    pub fn handle_touch_move(
        &mut self,
        touch_client_ys: &[f64],
        can_follow: bool,
        scroller: Option<ScrollerMetrics>,
    ) {
        let start_y = match self.touch_start_y {
            Some(start_y) if touch_client_ys.len() == 1 => start_y,
            _ => return,
        };
        let direction = start_y - touch_client_ys[0];
        if direction == 0.0 {
            return;
        }
        self.touch_start_y = None;
        if self.following && can_follow && self.can_scroll_toward(scroller, direction) {
            self.following = false;
        }
    }

    /// A pointer press: the middle button and the overlay scrollbar stop
    /// following; other presses only release the end.
    pub fn handle_pointer_down(
        &mut self,
        button: i64,
        target_is_scrollbar: bool,
        can_follow: bool,
        scroller: Option<ScrollerMetrics>,
    ) {
        self.keep_at_end = false;
        if button == 1 || target_is_scrollbar {
            self.stop_following(can_follow, scroller);
        }
    }

    /// A key press. Returns whether the caller should check, after every
    /// listener has seen the key, whether it scrolled the list; the
    /// player's shortcuts and remote navigation take some of these keys
    /// and prevent the scrolling.
    pub fn handle_keydown(&mut self, key: &str) -> bool {
        self.keep_at_end = false;
        SCROLL_KEYS.contains(&key)
    }

    /// The deferred keydown check: stop following unless another listener
    /// prevented the key's default.
    pub fn on_keydown_settled(
        &mut self,
        default_prevented: bool,
        can_follow: bool,
        scroller: Option<ScrollerMetrics>,
    ) {
        if !default_prevented {
            self.stop_following(can_follow, scroller);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(scroll_height: f64, client_height: f64, scroll_top: f64) -> Option<ScrollerMetrics> {
        Some(ScrollerMetrics {
            scroll_height,
            client_height,
            scroll_top,
        })
    }

    #[test]
    fn sync_space_is_zero_while_following_then_button_plus_insets() {
        let mut follow = PlaybackFollow::new();
        assert_eq!(follow.sync_space(), 0.0);
        follow.following = false;
        assert_eq!(follow.sync_space(), 64.0);
        follow.sync_button_block_size = 52.5;
        assert_eq!(follow.sync_space(), 76.5);
        follow.sync_button_block_size = f64::NAN;
        assert_eq!(follow.sync_space(), 64.0);
    }

    #[test]
    fn can_scroll_ignores_the_sync_buttons_room_and_rounding() {
        let mut follow = PlaybackFollow::new();
        assert!(follow.can_scroll(metrics(1000.0, 400.0, 0.0)));
        assert!(!follow.can_scroll(metrics(401.0, 400.0, 0.0)));
        assert!(follow.can_scroll(metrics(401.5, 400.0, 0.0)));
        assert!(!follow.can_scroll(None));
        follow.following = false;
        // The 64 of sync space is not a range worth syncing.
        assert!(!follow.can_scroll(metrics(464.0, 400.0, 0.0)));
        assert!(follow.can_scroll(metrics(466.0, 400.0, 0.0)));
    }

    #[test]
    fn can_scroll_toward_checks_each_direction() {
        let follow = PlaybackFollow::new();
        assert!(follow.can_scroll_toward(metrics(1000.0, 400.0, 100.0), -1.0));
        assert!(!follow.can_scroll_toward(metrics(1000.0, 400.0, 1.0), -1.0));
        assert!(follow.can_scroll_toward(metrics(1000.0, 400.0, 100.0), 1.0));
        assert!(!follow.can_scroll_toward(metrics(1000.0, 400.0, 599.0), 1.0));
        assert!(!follow.can_scroll_toward(metrics(1000.0, 400.0, 100.0), 0.0));
        assert!(!follow.can_scroll_toward(None, 1.0));
    }

    #[test]
    fn stop_following_needs_permission_and_range() {
        let mut follow = PlaybackFollow::new();
        follow.stop_following(false, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);
        follow.stop_following(true, metrics(400.0, 400.0, 0.0));
        assert!(follow.following);
        follow.stop_following(true, metrics(1000.0, 400.0, 0.0));
        assert!(!follow.following);
    }

    #[test]
    fn downward_wheel_stops_and_continues_into_the_room() {
        let mut follow = PlaybackFollow::new();
        follow.handle_wheel(120.0, true, metrics(1000.0, 400.0, 0.0));
        assert!(!follow.following);
        // Settled 30 short of the end, inside the 64 of sync space.
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 570.0), false),
            Some(ScrollToEnd::Smooth { top: 1000.0 })
        );
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 570.0), true),
            Some(ScrollToEnd::Instant { top: 1000.0 })
        );
        // Already at the end, or too far from it.
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 599.5), false),
            None
        );
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 500.0), false),
            None
        );
        assert_eq!(follow.continue_to_end(None, false), None);
    }

    #[test]
    fn sideways_and_upward_wheels_release_the_end() {
        let mut follow = PlaybackFollow::new();
        follow.handle_wheel(120.0, true, metrics(1000.0, 400.0, 0.0));
        follow.handle_wheel(0.0, true, metrics(1000.0, 400.0, 570.0));
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 570.0), false),
            None
        );
        follow.handle_wheel(120.0, true, metrics(1000.0, 400.0, 570.0));
        follow.handle_wheel(-120.0, true, metrics(1000.0, 400.0, 570.0));
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 570.0), false),
            None
        );
    }

    #[test]
    fn sync_space_change_releases_or_continues() {
        let mut follow = PlaybackFollow::new();
        follow.handle_wheel(120.0, true, metrics(1000.0, 400.0, 0.0));
        assert_eq!(
            follow.on_sync_space_change(64.0, metrics(1000.0, 400.0, 570.0), false),
            Some(ScrollToEnd::Smooth { top: 1000.0 })
        );
        assert_eq!(
            follow.on_sync_space_change(0.0, metrics(1000.0, 400.0, 570.0), false),
            None
        );
        assert_eq!(
            follow.continue_to_end(metrics(1000.0, 400.0, 570.0), false),
            None
        );
    }

    #[test]
    fn only_the_first_touch_movement_decides() {
        let mut follow = PlaybackFollow::new();
        follow.handle_touch_start(&[500.0]);
        follow.handle_touch_move(&[500.0], true, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);
        // Finger up: the list scrolls down, away from following.
        follow.handle_touch_move(&[480.0], true, metrics(1000.0, 400.0, 0.0));
        assert!(!follow.following);

        // A swipe the list cannot scroll toward keeps following, and later
        // movements do not revisit the decision.
        let mut follow = PlaybackFollow::new();
        follow.handle_touch_start(&[500.0]);
        follow.handle_touch_move(&[520.0], true, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);
        follow.handle_touch_move(&[400.0], true, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);

        // Multi-touch is not tracked.
        let mut follow = PlaybackFollow::new();
        follow.handle_touch_start(&[500.0, 300.0]);
        follow.handle_touch_move(&[400.0], true, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);
    }

    #[test]
    fn middle_button_and_scrollbar_stop_following() {
        let mut follow = PlaybackFollow::new();
        follow.handle_pointer_down(0, false, true, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);
        follow.handle_pointer_down(1, false, true, metrics(1000.0, 400.0, 0.0));
        assert!(!follow.following);

        let mut follow = PlaybackFollow::new();
        follow.handle_pointer_down(0, true, true, metrics(1000.0, 400.0, 0.0));
        assert!(!follow.following);
    }

    #[test]
    fn scroll_keys_stop_following_unless_prevented() {
        let mut follow = PlaybackFollow::new();
        assert!(!follow.handle_keydown("a"));
        assert!(follow.handle_keydown("PageDown"));
        follow.on_keydown_settled(true, true, metrics(1000.0, 400.0, 0.0));
        assert!(follow.following);
        assert!(follow.handle_keydown("End"));
        follow.on_keydown_settled(false, true, metrics(1000.0, 400.0, 0.0));
        assert!(!follow.following);
    }
}
