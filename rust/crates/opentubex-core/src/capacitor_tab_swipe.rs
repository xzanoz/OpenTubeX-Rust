//! Port of `src/renderer/helpers/capacitorTabSwipe.js`.
//!
//! Caller boundary: the caller tracks the swipe gesture on the phone tab
//! switcher and supplies the horizontal `distance` and `width` in pixels
//! and the `elapsed` time in milliseconds; this module only decides
//! whether releasing the swipe closes the tab. No JavaScript unit test
//! covers this helper, so the tests below are derived from the source
//! branches.

/// Whether a swiped tab should close on release: either it was dragged
/// at least 35% of its width (capped at 120 px), or it was flicked at
/// least 32 px at 0.55 px/ms or faster.
pub fn should_close_swiped_tab(distance: f64, elapsed: f64, width: f64) -> bool {
    let absolute_distance = distance.abs();
    let velocity = absolute_distance / elapsed.max(1.0);

    absolute_distance >= (width * 0.35).min(120.0)
        || (absolute_distance >= 32.0 && velocity >= 0.55)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_drag_closes_regardless_of_speed() {
        // 35% of a 300 px tab is 105 px.
        assert!(should_close_swiped_tab(105.0, 10_000.0, 300.0));
        assert!(!should_close_swiped_tab(104.0, 10_000.0, 300.0));
        // The distance threshold is capped at 120 px on wide tabs.
        assert!(should_close_swiped_tab(120.0, 10_000.0, 1_000.0));
        assert!(!should_close_swiped_tab(119.0, 10_000.0, 1_000.0));
    }

    #[test]
    fn fast_flick_closes_from_32_px() {
        // 55 px in 100 ms is exactly the 0.55 px/ms threshold.
        assert!(should_close_swiped_tab(55.0, 100.0, 1_000.0));
        assert!(!should_close_swiped_tab(54.0, 100.0, 1_000.0));
        // A fast but shorter flick does not close.
        assert!(!should_close_swiped_tab(31.0, 10.0, 1_000.0));
        assert!(should_close_swiped_tab(32.0, 10.0, 1_000.0));
    }

    #[test]
    fn direction_and_zero_elapsed() {
        // Swiping the other way counts the same.
        assert!(should_close_swiped_tab(-120.0, 10_000.0, 1_000.0));
        // Elapsed time is clamped to at least 1 ms, so a zero elapsed
        // flick still has a finite, very high velocity.
        assert!(should_close_swiped_tab(32.0, 0.0, 1_000.0));
        assert!(!should_close_swiped_tab(0.0, 0.0, 300.0));
    }
}
