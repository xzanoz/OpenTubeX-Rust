//! Port of `createMobileNavigationScroll` from
//! `src/renderer/helpers/mobileNavigationScroll.js`.
//! The unit tests below mirror the module tests in
//! `tests/unit/mobile-navigation-scroll.test.mjs` (its remaining tests
//! exercise the SideNav component, not this module).

/// Accumulate small scroll steps without reacting to subpixel jitter or
/// overscroll.
pub struct MobileNavigationScroll {
    reveal_threshold: f64,
    anchor: f64,
    hidden: bool,
}

impl Default for MobileNavigationScroll {
    fn default() -> Self {
        Self::new()
    }
}

impl MobileNavigationScroll {
    pub fn new() -> Self {
        Self::with_reveal_threshold(8.0)
    }

    pub fn with_reveal_threshold(reveal_threshold: f64) -> Self {
        Self {
            reveal_threshold,
            anchor: 0.0,
            hidden: false,
        }
    }

    pub fn reset(&mut self, position: f64, preserve_hidden: bool) {
        self.anchor = position.max(0.0);
        self.hidden = preserve_hidden;
    }

    /// Feed the current scroll `position` and its `maximum`; returns
    /// whether the navigation is hidden.
    pub fn update(&mut self, position: f64, maximum: f64) -> bool {
        let top = position.min(maximum.max(0.0)).max(0.0);
        if top <= 8.0 {
            self.hidden = false;
            self.anchor = 0.0;
        } else if self.hidden {
            self.anchor = self.anchor.max(top);
            if self.anchor - top >= self.reveal_threshold {
                self.hidden = false;
                self.anchor = top;
            }
        } else {
            self.anchor = self.anchor.min(top);
            if top - self.anchor >= 8.0 {
                self.hidden = true;
                self.anchor = top;
            }
        }
        self.hidden
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_downward_and_reveals_upward_after_a_small_accumulated_movement() {
        let mut nav = MobileNavigationScroll::new();
        nav.reset(0.0, false);
        assert!(!nav.update(4.0, 1000.0));
        assert!(nav.update(9.0, 1000.0));
        assert!(nav.update(200.0, 1000.0));
        assert!(nav.update(197.5, 1000.0));
        assert!(!nav.update(191.5, 1000.0));
    }

    #[test]
    fn clamps_overscroll_reveals_at_the_top_and_resets_after_navigation() {
        let mut nav = MobileNavigationScroll::new();
        nav.reset(0.0, false);
        assert!(nav.update(100.0, 100.0));
        assert!(nav.update(120.0, 100.0));
        assert!(nav.update(100.0, 100.0));
        assert!(!nav.update(-10.0, 100.0));
        assert!(!nav.update(0.0, 100.0));
        nav.update(80.0, 100.0);
        nav.reset(80.0, false);
        assert!(!nav.update(80.0, 100.0));
        assert!(nav.update(90.0, 100.0));
        assert!(!nav.update(0.0, 0.0));
    }
}
