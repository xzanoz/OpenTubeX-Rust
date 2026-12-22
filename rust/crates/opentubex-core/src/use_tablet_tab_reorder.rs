//! Pure decisions of `useTabletTabReorder`
//! (`src/renderer/components/TabBar/useTabletTabReorder.js`), hold-to-drag
//! reordering along the tablet tab strip.
//!
//! Caller boundary: Vue refs, pointer capture, timers, haptics, the DOM
//! rects and style writes, edge auto-scroll, and the tab service stay
//! with the caller; the shift and offset geometry itself lives in the
//! `tabReorder` and `reorderOffsets` helpers. There is no JavaScript
//! unit test for this composable, so the tests below follow its rules.
//! Preserved quirks: movement past 8px before the hold fires cancels
//! the session so a swipe still scrolls, and the scroll range is kept
//! from the real strip because a translated tab can enlarge
//! `scrollWidth`.

/// Pointer movement past this many pixels counts as a drag, or cancels
/// a hold that has not fired yet.
pub const DRAG_THRESHOLD_PX: f64 = 8.0;
/// Settle time after a drop before the move commits, unless reduced
/// motion is on.
pub const DROP_SETTLE_MS: u32 = 160;

/// Whether a pointer down starts a hold session: primary button, not
/// settling, and not on the tab's close button.
pub fn can_start(is_primary: bool, button: i32, settling: bool, on_close: bool) -> bool {
    is_primary && button == 0 && !settling && !on_close
}

/// Whether the pointer moved further than the drag threshold.
pub fn moved_past_threshold(start_x: f64, start_y: f64, x: f64, y: f64) -> bool {
    (x - start_x).hypot(y - start_y) > DRAG_THRESHOLD_PX
}

/// Strip direction multiplier: -1 for right-to-left, else 1.
pub fn direction(is_rtl: bool) -> i32 {
    if is_rtl {
        -1
    } else {
        1
    }
}

/// A tab rect's start in strip coordinates: `left` in LTR, `-right` in
/// RTL, so starts always grow along the strip.
pub fn rect_start(direction: i32, left: f64, right: f64) -> f64 {
    if direction == 1 {
        left
    } else {
        -right
    }
}

/// Drag delta along the strip: pointer movement plus scroll movement,
/// signed by direction.
pub fn drag_delta(
    current_x: f64,
    start_x: f64,
    scroll_left: f64,
    scroll_start: f64,
    direction: i32,
) -> f64 {
    (current_x - start_x + scroll_left - scroll_start) * f64::from(direction)
}

/// Furthest the strip can scroll: content width minus viewport width,
/// never negative.
pub fn maximum_scroll(content_width: f64, client_width: f64) -> f64 {
    (content_width - client_width).max(0.0)
}

/// The scroll range during a drag: `[0, maximum]` in LTR and
/// `[-maximum, 0]` in RTL.
pub fn scroll_range(direction: i32, maximum: f64) -> (f64, f64) {
    if direction == 1 {
        (0.0, maximum)
    } else {
        (-maximum, 0.0)
    }
}

/// Clamps a scrolled position into the drag scroll range.
pub fn clamp_scroll(direction: i32, maximum: f64, value: f64) -> f64 {
    let (minimum, limit) = scroll_range(direction, maximum);
    value.clamp(minimum, limit)
}

/// First and last index sharing the dragged tab's pinned state: a tab
/// only moves within its pinned or unpinned group.
pub fn pinned_range(pinned: &[bool], source_pinned: bool) -> Option<(usize, usize)> {
    let first = pinned.iter().position(|&pin| pin == source_pinned)?;
    let last = pinned.iter().rposition(|&pin| pin == source_pinned)?;
    Some((first, last))
}

/// Drop settle delay: none under reduced motion.
pub fn drop_settle_ms(reduced_motion: bool) -> u32 {
    if reduced_motion {
        0
    } else {
        DROP_SETTLE_MS
    }
}

/// Whether releasing commits a move: the target index changed.
pub fn should_commit(source_index: usize, target_index: usize) -> bool {
    target_index != source_index
}

/// Whether a context menu opens the tab actions: not for the tab in a
/// live session, and not for a touch press whose click is suppressed.
pub fn context_menu_opens(session_tab: bool, is_touch: bool, suppress_click: bool) -> bool {
    !(session_tab || (is_touch && suppress_click))
}

/// Whether a touch move is prevented so the held drag owns it: holding
/// with exactly one touch.
pub fn prevent_hold_scroll(holding: bool, touches: usize) -> bool {
    holding && touches == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_needs_primary_button_off_the_close_button() {
        assert!(can_start(true, 0, false, false));
        assert!(!can_start(false, 0, false, false));
        assert!(!can_start(true, 2, false, false));
        assert!(!can_start(true, 0, true, false));
        assert!(!can_start(true, 0, false, true));
    }

    #[test]
    fn threshold_is_strictly_past_eight_pixels() {
        assert!(!moved_past_threshold(0.0, 0.0, 8.0, 0.0));
        assert!(moved_past_threshold(0.0, 0.0, 6.0, 6.0));
    }

    #[test]
    fn rtl_flips_starts_deltas_and_scroll_range() {
        assert_eq!(direction(true), -1);
        assert_eq!(direction(false), 1);
        assert_eq!(rect_start(1, 10.0, 90.0), 10.0);
        assert_eq!(rect_start(-1, 10.0, 90.0), -90.0);
        assert_eq!(drag_delta(50.0, 20.0, 5.0, 0.0, 1), 35.0);
        assert_eq!(drag_delta(50.0, 20.0, 5.0, 0.0, -1), -35.0);
        assert_eq!(maximum_scroll(500.0, 300.0), 200.0);
        assert_eq!(maximum_scroll(200.0, 300.0), 0.0);
        assert_eq!(clamp_scroll(1, 200.0, 250.0), 200.0);
        assert_eq!(clamp_scroll(-1, 200.0, 50.0), 0.0);
        assert_eq!(clamp_scroll(-1, 200.0, -250.0), -200.0);
    }

    #[test]
    fn pinned_tabs_stay_in_their_group() {
        let pinned = [true, true, false, false];
        assert_eq!(pinned_range(&pinned, true), Some((0, 1)));
        assert_eq!(pinned_range(&pinned, false), Some((2, 3)));
        assert_eq!(pinned_range(&[], false), None);
    }

    #[test]
    fn drop_and_menu_rules() {
        assert_eq!(drop_settle_ms(false), 160);
        assert_eq!(drop_settle_ms(true), 0);
        assert!(should_commit(1, 3));
        assert!(!should_commit(2, 2));
        assert!(context_menu_opens(false, false, true));
        assert!(!context_menu_opens(true, false, false));
        assert!(!context_menu_opens(false, true, true));
        assert!(prevent_hold_scroll(true, 1));
        assert!(!prevent_hold_scroll(true, 2));
        assert!(!prevent_hold_scroll(false, 1));
    }
}
