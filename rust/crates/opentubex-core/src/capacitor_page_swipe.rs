//! Port of `src/renderer/helpers/capacitorPageSwipe.js`.
//! The unit tests mirror `tests/unit/capacitor-page-swipe.test.mjs`,
//! plus derived cases for `shouldFinishPageSwipe`, which that file
//! does not cover.

/// A tab as far as page swiping reads one: its `id` and `loadState`
/// (`"loaded"`, `"unloaded"`, `"mounting"`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwipeTab<'a> {
    pub id: &'a str,
    pub load_state: &'a str,
}

/// The tab a swipe from `active_tab_id` lands on: the adjacent tab in
/// `direction` (`1` or `-1`), unloaded and mounting tabs included, or
/// `None` at either end. A swipe only starts from a loaded tab.
pub fn find_swipe_tab<'a>(
    tabs: &'a [SwipeTab<'a>],
    active_tab_id: &str,
    direction: isize,
) -> Option<&'a SwipeTab<'a>> {
    let index = tabs.iter().position(|tab| tab.id == active_tab_id)?;
    if tabs[index].load_state != "loaded" {
        return None;
    }
    let target = index.checked_add_signed(direction)?;
    tabs.get(target)
}

/// Whether a page swipe travelled far enough, or fast enough, to
/// finish instead of snapping back. `elapsed` is in milliseconds.
pub fn should_finish_page_swipe(distance: f64, width: f64, elapsed: f64) -> bool {
    distance.abs() >= width * 0.25
        || (distance.abs() >= 32.0 && distance.abs() / elapsed.max(1.0) >= 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/capacitor-page-swipe.test.mjs.
    #[test]
    fn swiping_visits_adjacent_unloaded_and_mounting_tabs_without_skipping() {
        let tabs = [
            SwipeTab {
                id: "first",
                load_state: "loaded",
            },
            SwipeTab {
                id: "unloaded",
                load_state: "unloaded",
            },
            SwipeTab {
                id: "mounting",
                load_state: "mounting",
            },
            SwipeTab {
                id: "last",
                load_state: "loaded",
            },
        ];

        assert_eq!(
            find_swipe_tab(&tabs, "first", 1).map(|tab| tab.id),
            Some("unloaded")
        );
        assert_eq!(
            find_swipe_tab(&tabs, "last", -1).map(|tab| tab.id),
            Some("mounting")
        );
        assert_eq!(find_swipe_tab(&tabs, "last", 1), None);
        assert_eq!(find_swipe_tab(&tabs, "unloaded", 1), None);
    }

    // Derived from shouldFinishPageSwipe; no JavaScript test covers it.
    #[test]
    fn a_swipe_finishes_at_a_quarter_of_the_width_or_when_fast() {
        assert!(should_finish_page_swipe(100.0, 400.0, 10_000.0));
        assert!(should_finish_page_swipe(-100.0, 400.0, 10_000.0));
        assert!(!should_finish_page_swipe(99.0, 400.0, 10_000.0));
        // 32px in 64ms is exactly the 0.5px/ms flick threshold.
        assert!(should_finish_page_swipe(32.0, 400.0, 64.0));
        assert!(!should_finish_page_swipe(32.0, 400.0, 65.0));
        assert!(!should_finish_page_swipe(31.0, 400.0, 1.0));
        // A zero elapsed time is clamped to 1ms instead of dividing by zero.
        assert!(should_finish_page_swipe(32.0, 400.0, 0.0));
    }
}
