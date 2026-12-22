//! Shorts feed navigation decisions, ported from
//! `src/renderer/views/Watch/shortsFeedNavigation.js`.
//!
//! Caller boundary: the caller owns Vue state, DOM queries (open menus,
//! panel and expanded-player selectors, nested scrollers), pointer
//! capture, animation frames, the settling animation and opening the
//! chosen Short. It passes the measured facts (active, presented,
//! panel open, scroll positions, pointer coordinates) and applies the
//! decisions returned here: whether to navigate and in which
//! direction, how far a swipe moves the surfaces, and when a swipe
//! settles into a navigation.

/// One gesture moves one Short: navigation locks for this long (ms).
pub const NAVIGATION_LOCK_MS: f64 = 300.0;
/// Document scroll movement below this (px) is not a navigation.
pub const SCROLL_THRESHOLD: f64 = 4.0;
/// Wheel movement below this (px) is not a navigation.
pub const WHEEL_THRESHOLD: f64 = 20.0;
/// Pointer movement below this (px) is not yet a drag.
pub const DRAG_THRESHOLD: f64 = 8.0;
/// A released swipe at least this far (px) navigates, if a neighbor exists.
pub const SETTLE_THRESHOLD: f64 = 50.0;
/// Settling animation duration (ms), 0 with reduced motion.
pub const SETTLE_DURATION_MS: f64 = 220.0;
/// Selector of the expanded player a swipe moves instead of the viewport.
pub const EXPANDED_PLAYER_SELECTOR: &str = ".ftVideoPlayer:is(.fullWindow, :fullscreen)";

/// `navigate`: whether the neighboring Short opens. The caller checks
/// the neighbor exists and passes `has_target`.
#[must_use]
pub fn can_navigate(
    active: bool,
    settling: bool,
    now: f64,
    locked_until: f64,
    has_target: bool,
) -> bool {
    active && !settling && now >= locked_until && has_target
}

/// The lock a successful navigation sets.
#[must_use]
pub fn lock_until(now: f64) -> f64 {
    now + NAVIGATION_LOCK_MS
}

/// What a document scroll event means for the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollAction {
    /// Not our feed, too small, or moving up: only track the position.
    Track,
    /// An expanded player or open menu caused it: reset to the top.
    Reset,
    /// Advance to the next Short, then reset the document scroll.
    Advance,
}

/// `handleWindowScroll` after the reset-pending bookkeeping: the
/// caller resolves `scroll_reset_pending` (a reset's own event at the
/// top is [`ScrollAction::Track`] with the position re-based to 0)
/// and passes whether an expanded player or open menu is present.
#[must_use]
pub fn scroll_action(
    active: bool,
    presented: bool,
    tab_selected: bool,
    expanded_or_menu: bool,
    scroll_y: f64,
    last_scroll_y: f64,
) -> ScrollAction {
    if !active || !presented || !tab_selected {
        return ScrollAction::Track;
    }
    if expanded_or_menu {
        return ScrollAction::Reset;
    }
    if (scroll_y - last_scroll_y).abs() < SCROLL_THRESHOLD {
        return ScrollAction::Track;
    }
    // The document starts at its upper boundary, so only a downward
    // movement intentionally advances the feed.
    if scroll_y > last_scroll_y {
        ScrollAction::Advance
    } else {
        ScrollAction::Track
    }
}

/// Whether the compact action rail or a long error takes the wheel
/// until it reaches its end in the wheel's direction.
#[must_use]
pub fn nested_scroll_takes_wheel(
    delta_y: f64,
    scroll_top: f64,
    client_height: f64,
    scroll_height: f64,
) -> bool {
    if delta_y > 0.0 {
        scroll_top + client_height < scroll_height - 1.0
    } else {
        scroll_top > 0.0
    }
}

/// `handleWheel`: the direction to navigate, if the wheel counts.
#[must_use]
pub fn wheel_direction(
    active: bool,
    panel_event: bool,
    nested_scroll: bool,
    delta_y: f64,
) -> Option<i32> {
    if !active || panel_event || nested_scroll || delta_y.abs() < WHEEL_THRESHOLD {
        None
    } else if delta_y > 0.0 {
        Some(1)
    } else {
        Some(-1)
    }
}

/// Facts `handlePointerDown` checks before a touch starts a swipe.
#[derive(Debug, Clone, Copy)]
pub struct PointerStart {
    pub active: bool,
    pub settling: bool,
    pub now: f64,
    pub locked_until: f64,
    pub panel_open: bool,
    pub panel_event: bool,
    /// The target is a button, link, input or slider.
    pub interactive_target: bool,
    pub is_touch: bool,
    pub is_primary: bool,
}

#[must_use]
pub fn can_start_swipe(start: PointerStart) -> bool {
    start.active
        && !start.settling
        && start.now >= start.locked_until
        && !start.panel_open
        && !start.panel_event
        && !start.interactive_target
        && start.is_touch
        && start.is_primary
}

/// How a pointer move classifies while a swipe is not yet dragging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragStart {
    /// Still below the threshold.
    Waiting,
    /// More horizontal than vertical: the swipe is cancelled.
    Cancelled,
    /// Vertical drag begins.
    Dragging,
}

#[must_use]
pub fn drag_start(dx: f64, dy: f64) -> DragStart {
    if dx.abs().max(dy.abs()) < DRAG_THRESHOLD {
        DragStart::Waiting
    } else if dx.abs() > dy.abs() {
        DragStart::Cancelled
    } else {
        DragStart::Dragging
    }
}

/// The direction a swipe distance reveals: up is the next Short.
#[must_use]
pub fn swipe_direction(distance: f64) -> i32 {
    if distance < 0.0 {
        1
    } else {
        -1
    }
}

/// How far the swipe moves the surfaces: clamped to the viewport
/// height with a neighbor, resisted without one.
#[must_use]
pub fn swipe_offset(distance: f64, height: f64, has_target: bool) -> f64 {
    if has_target {
        distance.clamp(-height, height)
    } else {
        distance / (1.0 + distance.abs() / 60.0)
    }
}

/// The swipe preview surface starts one height in the swipe direction;
/// the Short itself starts at 0.
#[must_use]
pub fn surface_offset(is_preview: bool, direction: i32, height: f64) -> f64 {
    if is_preview {
        f64::from(direction) * height
    } else {
        0.0
    }
}

/// Whether a released swipe settles into a navigation.
#[must_use]
pub fn settle_navigates(has_neighbor: bool, distance: f64) -> bool {
    has_neighbor && distance.abs() >= SETTLE_THRESHOLD
}

/// Where the settling animation ends.
#[must_use]
pub fn settle_target(navigate_afterwards: bool, direction: i32, height: f64) -> f64 {
    if navigate_afterwards {
        -f64::from(direction) * height
    } else {
        0.0
    }
}

#[must_use]
pub fn settle_duration(reduced_motion: bool) -> f64 {
    if reduced_motion {
        0.0
    } else {
        SETTLE_DURATION_MS
    }
}

/// Facts `handleKeydown` checks before an arrow or page key navigates.
#[derive(Debug, Clone, Copy)]
pub struct KeyStart {
    pub active: bool,
    pub presented: bool,
    pub panel_open: bool,
    pub modified: bool,
    /// Focus is in a form field, editable element, dialog or menu.
    pub captured_target: bool,
}

/// `handleKeydown`: the direction for a key, if it counts.
#[must_use]
pub fn key_direction(start: KeyStart, key: &str) -> Option<i32> {
    if !start.active
        || !start.presented
        || start.panel_open
        || start.modified
        || start.captured_target
    {
        return None;
    }
    match key {
        "ArrowDown" | "PageDown" => Some(1),
        "ArrowUp" | "PageUp" => Some(-1),
        _ => None,
    }
}

/// A click after a drag is suppressed, but a keyboard click
/// (`detail` 0) is not.
#[must_use]
pub fn suppress_click(suppress: bool, detail: i32) -> bool {
    suppress && detail > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_lock_and_gates() {
        assert!(can_navigate(true, false, 1000.0, 1000.0, true));
        assert!(!can_navigate(true, false, 999.0, 1000.0, true));
        assert!(!can_navigate(true, true, 2000.0, 0.0, true));
        assert!(!can_navigate(false, false, 2000.0, 0.0, true));
        assert!(!can_navigate(true, false, 2000.0, 0.0, false));
        assert!((lock_until(100.0) - 400.0).abs() < f64::EPSILON);
    }

    #[test]
    fn scroll_decisions() {
        assert_eq!(
            scroll_action(true, true, true, false, 100.0, 0.0),
            ScrollAction::Advance
        );
        assert_eq!(
            scroll_action(true, true, true, false, 0.0, 100.0),
            ScrollAction::Track
        );
        assert_eq!(
            scroll_action(true, true, true, false, 3.0, 0.0),
            ScrollAction::Track
        );
        assert_eq!(
            scroll_action(true, true, true, true, 100.0, 0.0),
            ScrollAction::Reset
        );
        assert_eq!(
            scroll_action(true, false, true, false, 100.0, 0.0),
            ScrollAction::Track
        );
    }

    #[test]
    fn wheel_and_nested_scroll() {
        assert_eq!(wheel_direction(true, false, false, 20.0), Some(1));
        assert_eq!(wheel_direction(true, false, false, -25.0), Some(-1));
        assert_eq!(wheel_direction(true, false, false, 19.0), None);
        assert_eq!(wheel_direction(true, true, false, 100.0), None);
        assert!(nested_scroll_takes_wheel(10.0, 0.0, 100.0, 300.0));
        assert!(!nested_scroll_takes_wheel(10.0, 200.0, 100.0, 300.0));
        assert!(nested_scroll_takes_wheel(-10.0, 5.0, 100.0, 300.0));
        assert!(!nested_scroll_takes_wheel(-10.0, 0.0, 100.0, 300.0));
    }

    #[test]
    fn swipe_math() {
        assert_eq!(drag_start(3.0, 7.0), DragStart::Waiting);
        assert_eq!(drag_start(9.0, 8.0), DragStart::Cancelled);
        assert_eq!(drag_start(8.0, -9.0), DragStart::Dragging);
        assert_eq!(swipe_direction(-1.0), 1);
        assert_eq!(swipe_direction(0.0), -1);
        assert!((swipe_offset(-900.0, 800.0, true) + 800.0).abs() < f64::EPSILON);
        assert!((swipe_offset(60.0, 800.0, false) - 30.0).abs() < f64::EPSILON);
        assert!(settle_navigates(true, -50.0));
        assert!(!settle_navigates(true, 49.0));
        assert!(!settle_navigates(false, 100.0));
        assert!((settle_target(true, 1, 800.0) + 800.0).abs() < f64::EPSILON);
        assert!((surface_offset(true, -1, 800.0) + 800.0).abs() < f64::EPSILON);
    }

    #[test]
    fn keys_and_clicks() {
        let start = KeyStart {
            active: true,
            presented: true,
            panel_open: false,
            modified: false,
            captured_target: false,
        };
        assert_eq!(key_direction(start, "ArrowDown"), Some(1));
        assert_eq!(key_direction(start, "PageUp"), Some(-1));
        assert_eq!(key_direction(start, "ArrowLeft"), None);
        assert_eq!(
            key_direction(
                KeyStart {
                    modified: true,
                    ..start
                },
                "ArrowDown"
            ),
            None
        );
        assert!(suppress_click(true, 1));
        assert!(!suppress_click(true, 0));
    }
}
