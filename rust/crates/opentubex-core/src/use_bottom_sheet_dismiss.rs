//! The pure gesture decisions of `useBottomSheetDismiss.js`
//! (`src/renderer/composables/useBottomSheetDismiss.js`), the
//! bottom sheet dismissal shared by navigation and context sheets:
//! downward drag to dismiss, Android back preview, and the enter
//! and leave transitions.
//!
//! Caller boundary: Vue refs and lifecycle, pointer/touch event
//! listeners, DOM transforms and Web Animations, frame writes,
//! page-gesture holds, reduced-motion and animation-speed helpers,
//! and the Android back-gesture registration stay with the
//! caller; this module decides from already-read gesture state.
//! There is no dedicated JavaScript unit test for the drag math
//! (`tests/unit/android-back-layers.test.mjs` covers the back
//! layers around it), so the tests below follow the composable's
//! rules. Preserved quirks: native upward scrolling stays
//! available and downward pulls only take over at the top of the
//! touched scrollport, the handle is also the close button so a
//! cancelled handle drag suppresses its click, and a release-only
//! sample cannot establish flick velocity.

/// Android back preview duration in milliseconds; preview progress
/// maps linearly onto it.
pub const BACK_PREVIEW_DURATION_MS: f64 = 180.0;
/// Movement in pixels before a drag decides its direction.
pub const DRAG_ACTIVATION_PX: f64 = 8.0;
/// Scroll offset above which a touched scrollport keeps the
/// gesture for native scrolling, and the overlay viewport keeps
/// `pan-y` instead of `pan-down`.
pub const SCROLL_TOP_TOLERANCE_PX: f64 = 1.0;
/// Release offset past which the sheet dismisses outright.
pub const DISMISS_OFFSET_PX: f64 = 80.0;
/// A shorter release still dismisses as a flick: offset above
/// this, moving faster than the velocity below in px per ms,
/// measured from the first movement sample.
pub const FLICK_MIN_OFFSET_PX: f64 = 20.0;
pub const FLICK_MIN_VELOCITY_PX_PER_MS: f64 = 0.6;
/// Settle-back, leave, and enter transition durations; reduced
/// motion zeroes all of them.
pub const SETTLE_DURATION_MS: f64 = 140.0;
pub const LEAVE_DURATION_MS: f64 = 140.0;
pub const ENTER_DURATION_MS: f64 = 220.0;
/// Easing shared by the sheet transitions.
pub const TRANSITION_EASING: &str = "cubic-bezier(0.2, 0, 0, 1)";

/// Whether a pointer down may start tracking a drag: sheet
/// present, not leaving, primary button, primary pointer, no drag
/// already tracked, and either the handle was touched or no
/// ancestor scrollport up to the sheet is scrolled past the top.
/// `is_primary` is `None` when the event does not say.
pub fn drag_may_start(
    sheet_present: bool,
    leaving: bool,
    button: i32,
    is_primary: Option<bool>,
    drag_tracked: bool,
    touched_handle: bool,
    ancestor_scrolled: bool,
) -> bool {
    sheet_present
        && !leaving
        && button == 0
        && is_primary != Some(false)
        && !drag_tracked
        && (touched_handle || !ancestor_scrolled)
}

/// Whether an ancestor scrollport counts as scrolled for drag
/// takeover and for the overlay scroll action.
pub fn scrollport_scrolled(scroll_top_px: f64) -> bool {
    scroll_top_px > SCROLL_TOP_TOLERANCE_PX
}

/// What an inactive drag does with a movement sample, given the
/// downward and sideways distances from the drag start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragActivation {
    /// Under the activation distance: keep waiting.
    Wait,
    /// Upward or mostly sideways: abandon the drag. A handle drag
    /// also suppresses the click its release would fire, since
    /// the handle is the close button.
    Cancel { suppress_click: bool },
    /// Downward and mostly vertical: the sheet takes over, and
    /// the release click is suppressed.
    Activate,
}

pub fn drag_activation(
    distance_down_px: f64,
    distance_sideways_px: f64,
    handle: bool,
) -> DragActivation {
    if distance_down_px.abs().max(distance_sideways_px.abs()) < DRAG_ACTIVATION_PX {
        return DragActivation::Wait;
    }
    if distance_down_px <= 0.0 || distance_sideways_px.abs() > distance_down_px {
        return DragActivation::Cancel {
            suppress_click: handle,
        };
    }
    DragActivation::Activate
}

/// The sheet's drag offset: downward distance, never above its
/// resting place.
pub fn drag_offset_px(distance_down_px: f64) -> f64 {
    distance_down_px.max(0.0)
}

/// The sheet's `translateY` while dragging: where its transform
/// already was when the drag activated, plus the offset.
pub fn drag_translate_y_px(origin_offset_px: f64, offset_px: f64) -> f64 {
    origin_offset_px + offset_px
}

/// Whether releasing an active drag dismisses the sheet: pulled
/// far enough, or flicked down fast enough from its first
/// movement sample. `elapsed_ms` is since activation; a
/// release-only sample has no measured movement and cannot flick.
pub fn release_dismisses(offset_px: f64, start_offset_px: f64, elapsed_ms: f64) -> bool {
    offset_px > DISMISS_OFFSET_PX
        || (offset_px > FLICK_MIN_OFFSET_PX
            && elapsed_ms > 0.0
            && (offset_px - start_offset_px) / elapsed_ms > FLICK_MIN_VELOCITY_PX_PER_MS)
}

/// Whether a touch move keeps the drag: exactly one touch, or
/// the drag cancels.
pub fn touch_move_keeps_drag(touch_count: usize) -> bool {
    touch_count == 1
}

/// Whether a touch end finishes the drag with its changed touch:
/// no touches remain and exactly one changed; anything else
/// cancels, so an unrelated release never advances the drag with
/// another finger's coordinates.
pub fn touch_end_finishes(remaining_touches: usize, changed_touches: usize) -> bool {
    remaining_touches == 0 && changed_touches == 1
}

/// The overlay viewport's `--bottom-sheet-scroll-action`: native
/// vertical panning once scrolled, downward-only at the top so
/// the pull reaches the sheet.
pub fn scroll_action(scroll_top_px: f64) -> &'static str {
    if scrollport_scrolled(scroll_top_px) {
        "pan-y"
    } else {
        "pan-down"
    }
}

/// Whether a click is swallowed after a drag: suppression armed
/// and a real pointer click (`detail` 0 is keyboard/programmatic
/// and always passes).
pub fn click_suppressed(suppress_armed: bool, detail: i32) -> bool {
    suppress_armed && detail != 0
}

/// A transition duration under the reduced-motion setting.
pub fn animation_duration_ms(duration_ms: f64, reduced_motion: bool) -> f64 {
    if reduced_motion {
        0.0
    } else {
        duration_ms
    }
}

/// Whether the Android back preview may begin: not leaving, no
/// active drag, motion allowed, and Back would dismiss rather
/// than return to a parent submenu.
pub fn back_preview_may_begin(
    leaving: bool,
    drag_active: bool,
    reduced_motion: bool,
    can_dismiss_on_back: bool,
) -> bool {
    !leaving && !drag_active && !reduced_motion && can_dismiss_on_back
}

/// Back preview animation time for a gesture progress.
pub fn back_preview_time_ms(progress: f64) -> f64 {
    progress * BACK_PREVIEW_DURATION_MS
}

/// What finishing the back preview does once its animations
/// settle: a cancelled gesture cancels the preview, a committed
/// one dismisses and lets the leave transition keep the finished
/// preview instead of animating again. A stale preview (replaced
/// while settling) does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackPreviewFinish {
    Ignore,
    CancelPreview,
    Dismiss,
}

pub fn back_preview_finish(is_current: bool, commit: bool) -> BackPreviewFinish {
    if !is_current {
        BackPreviewFinish::Ignore
    } else if commit {
        BackPreviewFinish::Dismiss
    } else {
        BackPreviewFinish::CancelPreview
    }
}

/// What a sheet transition does. Leaving with a finished back
/// preview jumps straight to the end state; otherwise the sheet
/// animates between `translateY(100%)` and rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetTransition {
    /// Leave immediately: sheet at `translateY(100%)`, container
    /// transparent, preview cancelled, done at once.
    LeaveWithPreview,
    /// Animate out over the leave duration.
    LeaveAnimated,
    /// Animate in over the enter duration.
    EnterAnimated,
}

pub fn sheet_transition(leaving: bool, has_back_preview: bool) -> SheetTransition {
    match (leaving, has_back_preview) {
        (true, true) => SheetTransition::LeaveWithPreview,
        (true, false) => SheetTransition::LeaveAnimated,
        (false, _) => SheetTransition::EnterAnimated,
    }
}

/// The duration a sheet transition animates over, before the
/// reduced-motion zeroing.
pub fn transition_duration_ms(transition: SheetTransition) -> f64 {
    match transition {
        SheetTransition::LeaveWithPreview => 0.0,
        SheetTransition::LeaveAnimated => LEAVE_DURATION_MS,
        SheetTransition::EnterAnimated => ENTER_DURATION_MS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_starts_only_for_primary_press_at_scrollport_top() {
        assert!(drag_may_start(
            true,
            false,
            0,
            Some(true),
            false,
            false,
            false
        ));
        assert!(drag_may_start(true, false, 0, None, false, true, true));
        assert!(!drag_may_start(false, false, 0, None, false, false, false));
        assert!(!drag_may_start(true, true, 0, None, false, false, false));
        assert!(!drag_may_start(true, false, 2, None, false, false, false));
        assert!(!drag_may_start(
            true,
            false,
            0,
            Some(false),
            false,
            false,
            false
        ));
        assert!(!drag_may_start(true, false, 0, None, true, false, false));
        // Scrolled content keeps the gesture unless the handle is touched.
        assert!(!drag_may_start(true, false, 0, None, false, false, true));
    }

    #[test]
    fn activation_needs_a_downward_mostly_vertical_pull() {
        assert_eq!(drag_activation(7.0, 0.0, false), DragActivation::Wait);
        assert_eq!(drag_activation(0.0, 7.0, false), DragActivation::Wait);
        assert_eq!(drag_activation(8.0, 0.0, false), DragActivation::Activate);
        assert_eq!(
            drag_activation(-20.0, 0.0, false),
            DragActivation::Cancel {
                suppress_click: false
            }
        );
        assert_eq!(
            drag_activation(10.0, 20.0, true),
            DragActivation::Cancel {
                suppress_click: true
            }
        );
        assert_eq!(drag_activation(20.0, 20.0, false), DragActivation::Activate);
    }

    #[test]
    fn offset_never_rises_above_rest() {
        assert_eq!(drag_offset_px(30.0), 30.0);
        assert_eq!(drag_offset_px(-5.0), 0.0);
        assert_eq!(drag_translate_y_px(12.0, 30.0), 42.0);
    }

    #[test]
    fn release_dismisses_on_distance_or_flick() {
        assert!(release_dismisses(81.0, 10.0, 1000.0));
        assert!(!release_dismisses(80.0, 10.0, 1000.0));
        // Flick: 40px past the first sample in 50ms is 0.8px/ms.
        assert!(release_dismisses(50.0, 10.0, 50.0));
        assert!(!release_dismisses(50.0, 10.0, 100.0));
        // Too short, and release-only samples cannot flick.
        assert!(!release_dismisses(20.0, 0.0, 10.0));
        assert!(!release_dismisses(50.0, 10.0, 0.0));
    }

    #[test]
    fn multi_touch_cancels_instead_of_finishing() {
        assert!(touch_move_keeps_drag(1));
        assert!(!touch_move_keeps_drag(2));
        assert!(touch_end_finishes(0, 1));
        assert!(!touch_end_finishes(1, 1));
        assert!(!touch_end_finishes(0, 2));
    }

    #[test]
    fn scroll_action_and_click_suppression() {
        assert_eq!(scroll_action(0.0), "pan-down");
        assert_eq!(scroll_action(1.0), "pan-down");
        assert_eq!(scroll_action(2.0), "pan-y");
        assert!(click_suppressed(true, 1));
        assert!(!click_suppressed(true, 0));
        assert!(!click_suppressed(false, 1));
    }

    #[test]
    fn reduced_motion_zeroes_durations_and_blocks_back_preview() {
        assert_eq!(animation_duration_ms(ENTER_DURATION_MS, false), 220.0);
        assert_eq!(animation_duration_ms(ENTER_DURATION_MS, true), 0.0);
        assert!(back_preview_may_begin(false, false, false, true));
        assert!(!back_preview_may_begin(false, false, true, true));
        assert!(!back_preview_may_begin(false, true, false, true));
        assert!(!back_preview_may_begin(false, false, false, false));
        assert_eq!(back_preview_time_ms(0.5), 90.0);
    }

    #[test]
    fn back_preview_finish_and_transitions() {
        assert_eq!(back_preview_finish(false, true), BackPreviewFinish::Ignore);
        assert_eq!(back_preview_finish(true, true), BackPreviewFinish::Dismiss);
        assert_eq!(
            back_preview_finish(true, false),
            BackPreviewFinish::CancelPreview
        );
        assert_eq!(
            sheet_transition(true, true),
            SheetTransition::LeaveWithPreview
        );
        assert_eq!(
            sheet_transition(true, false),
            SheetTransition::LeaveAnimated
        );
        assert_eq!(
            sheet_transition(false, true),
            SheetTransition::EnterAnimated
        );
        assert_eq!(
            transition_duration_ms(SheetTransition::LeaveAnimated),
            140.0
        );
        assert_eq!(
            transition_duration_ms(SheetTransition::EnterAnimated),
            220.0
        );
        assert_eq!(
            transition_duration_ms(SheetTransition::LeaveWithPreview),
            0.0
        );
    }
}
