//! Port of the pure decisions in
//! `src/renderer/composables/usePlaylistDrag.js`: when a touch
//! pointer drag may start, the 100ms target throttle with its
//! retry, edge auto-scroll, how a drag ends, and the keyboard
//! moves. The native drag itself is `drag_and_drop`. Tests mirror
//! `tests/unit/playlist-touch-drag.test.mjs`.
//!
//! Caller boundary: Vue refs, DOM hit testing and pointer capture,
//! `requestAnimationFrame`, timers, the `MutationObserver` focus
//! restore, scrolling, and emitting stay with the caller. It feeds
//! events, the row under the pointer, and the clock in here.
//! Preserved quirks: mouse pointers never start this drag (native
//! drag handles them); a throttled target update is the only one
//! that keeps the scroll frame alive by itself; pointer release
//! flushes the final destination but cancellation discards it; and
//! the scrollable-ancestor test is a substring match, so any
//! `overflowY` containing `auto` or `scroll` counts.

/// Rows the pointer can drop onto.
pub const ROW_SELECTOR: &str = "[data-playlist-drag-item]";
/// Handles a drag or keyboard move must start from.
pub const HANDLE_SELECTOR: &str = ".grabBar:not(.grabBarDisabled), .videoIndexArea";
/// Minimum milliseconds between target updates while dragging.
pub const TARGET_UPDATE_THROTTLE_MS: f64 = 100.0;
/// Distance from a scroller edge that starts auto-scroll, in px.
pub const EDGE_SCROLL_ZONE_PX: f64 = 48.0;
/// Auto-scroll step per frame, in px (times the direction).
pub const EDGE_SCROLL_STEP_PX: f64 = 8.0;
/// How long a keyboard move keeps restoring focus, in milliseconds.
pub const FOCUS_RESTORE_MS: u32 = 2000;
/// The event emitted when a pointer drag starts, with the dragged
/// video marked `pointerDragging`.
pub const DRAG_VIDEO_EVENT: &str = "drag-video";

/// Whether `startPointerDrag` accepts the event: a primary,
/// non-mouse pointer, main button, no drag already running, and
/// the press on a handle.
pub fn can_start_pointer_drag(
    pointer_type: &str,
    is_primary: bool,
    button: i32,
    session_active: bool,
    on_handle: bool,
) -> bool {
    pointer_type != "mouse" && is_primary && button == 0 && !session_active && on_handle
}

/// Whether an ancestor is the scroller: `/auto|scroll/` against its
/// computed `overflowY`, a substring test.
pub fn is_scrollable_overflow_y(overflow_y: &str) -> bool {
    overflow_y.contains("auto") || overflow_y.contains("scroll")
}

/// The row under the pointer, as the caller found it. `row_id` is
/// an opaque identity for the row element (the JS compares element
/// identity for its last target); the ids are its dataset values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragTargetRow<'a> {
    pub row_id: usize,
    pub in_list: bool,
    pub video_id: Option<&'a str>,
    pub playlist_item_id: Option<&'a str>,
}

/// What one target update decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetUpdate {
    /// Inside the throttle window: the JS returns `true`, so the
    /// scroll frame retries the latest position.
    Throttled,
    /// No row under the pointer, or a row of another list.
    NoRow,
    /// The dragged row itself; the last target is forgotten.
    SameRow,
    /// The row already moved to; the JS returns `false`.
    AlreadyTarget,
    /// Move the dragged video to this row.
    Move,
}

impl TargetUpdate {
    /// Whether this outcome alone keeps the scroll frame scheduled:
    /// only the throttled `true` return does.
    pub fn keeps_frame_alive(self) -> bool {
        self == TargetUpdate::Throttled
    }
}

/// The throttle state of one pointer drag session.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerDragSession {
    pub pointer_id: i64,
    pub x: f64,
    pub y: f64,
    last_move_time: f64,
    last_target_row: Option<usize>,
}

impl PointerDragSession {
    pub fn new(pointer_id: i64, x: f64, y: f64) -> Self {
        Self {
            pointer_id,
            x,
            y,
            last_move_time: 0.0,
            last_target_row: None,
        }
    }

    /// A `pointermove`: ignored from another pointer, else the
    /// position is recorded for the next target update.
    pub fn move_pointer(&mut self, pointer_id: i64, x: f64, y: f64) -> bool {
        if pointer_id != self.pointer_id {
            return false;
        }
        self.x = x;
        self.y = y;
        true
    }

    /// `updateTarget`: throttled unless `flush` (pointer release).
    /// A move records the row and time, so the same row is not
    /// moved to twice and the next update waits out the throttle.
    pub fn update_target(
        &mut self,
        flush: bool,
        now_ms: f64,
        row: Option<DragTargetRow<'_>>,
        dragged_video_id: Option<&str>,
        dragged_playlist_item_id: Option<&str>,
    ) -> TargetUpdate {
        if !flush && now_ms - self.last_move_time < TARGET_UPDATE_THROTTLE_MS {
            return TargetUpdate::Throttled;
        }
        let Some(row) = row.filter(|row| row.in_list) else {
            return TargetUpdate::NoRow;
        };
        if row.video_id == dragged_video_id && row.playlist_item_id == dragged_playlist_item_id {
            self.last_target_row = None;
            return TargetUpdate::SameRow;
        }
        if self.last_target_row == Some(row.row_id) {
            return TargetUpdate::AlreadyTarget;
        }
        self.last_target_row = Some(row.row_id);
        self.last_move_time = now_ms;
        TargetUpdate::Move
    }
}

/// How a pointer event ends the drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEnd {
    /// Another pointer's event: ignored entirely.
    Ignored,
    /// `pointerup`: flush the final destination, then stop.
    FlushAndStop,
    /// `pointercancel` / `lostpointercapture`: stop, discarding a
    /// pending destination.
    DiscardAndStop,
}

pub fn drag_end(event_type: &str, pointer_id: i64, session_pointer_id: i64) -> DragEnd {
    if pointer_id != session_pointer_id {
        DragEnd::Ignored
    } else if event_type == "pointerup" {
        DragEnd::FlushAndStop
    } else {
        DragEnd::DiscardAndStop
    }
}

/// The native `dragVideo` while a pointer session runs is
/// prevented; otherwise it delegates to the native drag.
pub fn native_drag_prevented(session_active: bool) -> bool {
    session_active
}

/// Edge auto-scroll for one frame: `None` when the pointer is
/// horizontally outside the viewport (the frame does not even
/// retry the target), else the direction: -1 near the top, 1 near
/// the bottom, 0 between. Both edge tests are strict.
pub fn edge_scroll_direction(
    x: f64,
    y: f64,
    viewport_left: f64,
    viewport_right: f64,
    viewport_top: f64,
    viewport_bottom: f64,
) -> Option<i32> {
    if x < viewport_left || x > viewport_right {
        return None;
    }
    Some(if y < viewport_top + EDGE_SCROLL_ZONE_PX {
        -1
    } else if y > viewport_bottom - EDGE_SCROLL_ZONE_PX {
        1
    } else {
        0
    })
}

/// Whether the scroll frame reschedules: while auto-scrolling, or
/// while a target update is still throttled.
pub fn scroll_frame_reschedules(direction: i32, update: TargetUpdate) -> bool {
    direction != 0 || update.keeps_frame_alive()
}

/// The event a keyboard move emits for a key, if it is one.
pub fn keyboard_move_action(key: &str) -> Option<&'static str> {
    Some(match key {
        "ArrowUp" => "move-video-up",
        "ArrowDown" => "move-video-down",
        "Home" => "move-video-to-the-top",
        "End" => "move-video-to-the-bottom",
        _ => return None,
    })
}

/// Whether `moveWithKeyboard` acts: a move key on a handle, no
/// pointer drag running, and no modifier held.
#[allow(clippy::too_many_arguments)]
pub fn can_move_with_keyboard(
    key: &str,
    on_handle: bool,
    session_active: bool,
    alt_key: bool,
    ctrl_key: bool,
    meta_key: bool,
    shift_key: bool,
) -> bool {
    keyboard_move_action(key).is_some()
        && on_handle
        && !session_active
        && !alt_key
        && !ctrl_key
        && !meta_key
        && !shift_key
}

/// Whether the focus-restore observer refocuses the handle after a
/// list patch: only while it is still connected and focus fell
/// back to the body (or nowhere), never stealing it back.
pub fn should_restore_focus(handle_connected: bool, focus_on_body_or_none: bool) -> bool {
    handle_connected && focus_on_body_or_none
}

/// Whether a `focusin` ends the restore: focus landing anywhere
/// but the handle means the user moved it themselves.
pub fn focus_restore_stops(focus_target_is_handle: bool) -> bool {
    !focus_target_is_handle
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(row_id: usize) -> DragTargetRow<'static> {
        DragTargetRow {
            row_id,
            in_list: true,
            video_id: Some(match row_id {
                0 => "video-0",
                1 => "video-1",
                _ => "video-2",
            }),
            playlist_item_id: Some(match row_id {
                0 => "item-0",
                1 => "item-1",
                _ => "item-2",
            }),
        }
    }

    fn update(
        session: &mut PointerDragSession,
        flush: bool,
        now: f64,
        row_id: usize,
    ) -> TargetUpdate {
        session.update_target(
            flush,
            now,
            Some(row(row_id)),
            Some("video-0"),
            Some("item-0"),
        )
    }

    #[test]
    fn only_primary_touch_like_presses_on_a_handle_start() {
        assert!(can_start_pointer_drag("touch", true, 0, false, true));
        assert!(can_start_pointer_drag("pen", true, 0, false, true));
        assert!(!can_start_pointer_drag("mouse", true, 0, false, true));
        assert!(!can_start_pointer_drag("touch", false, 0, false, true));
        assert!(!can_start_pointer_drag("touch", true, 2, false, true));
        assert!(!can_start_pointer_drag("touch", true, 0, true, true));
        assert!(!can_start_pointer_drag("touch", true, 0, false, false));
        assert!(is_scrollable_overflow_y("auto"));
        assert!(is_scrollable_overflow_y("scroll"));
        assert!(!is_scrollable_overflow_y("visible"));
        assert!(!is_scrollable_overflow_y("hidden"));
    }

    #[test]
    fn throttled_destination_retries_when_the_finger_stops() {
        let mut session = PointerDragSession::new(4, 400.0, 400.0);
        assert_eq!(update(&mut session, false, 1000.0, 1), TargetUpdate::Move);
        assert_eq!(
            update(&mut session, false, 1050.0, 2),
            TargetUpdate::Throttled
        );
        assert!(TargetUpdate::Throttled.keeps_frame_alive());
        assert_eq!(update(&mut session, false, 1101.0, 2), TargetUpdate::Move);
        // The same row again is not another move.
        assert_eq!(
            update(&mut session, false, 1300.0, 2),
            TargetUpdate::AlreadyTarget
        );
        assert!(!TargetUpdate::AlreadyTarget.keeps_frame_alive());
    }

    #[test]
    fn release_flushes_and_cancellation_discards() {
        let mut session = PointerDragSession::new(4, 400.0, 400.0);
        assert_eq!(update(&mut session, false, 1000.0, 1), TargetUpdate::Move);
        assert_eq!(
            drag_end("pointerup", 4, session.pointer_id),
            DragEnd::FlushAndStop
        );
        assert_eq!(update(&mut session, true, 1050.0, 2), TargetUpdate::Move);

        let mut session = PointerDragSession::new(4, 400.0, 400.0);
        assert_eq!(update(&mut session, false, 1000.0, 1), TargetUpdate::Move);
        assert_eq!(
            update(&mut session, false, 1050.0, 2),
            TargetUpdate::Throttled
        );
        assert_eq!(
            drag_end("pointercancel", 4, session.pointer_id),
            DragEnd::DiscardAndStop
        );
        assert_eq!(
            drag_end("lostpointercapture", 4, session.pointer_id),
            DragEnd::DiscardAndStop
        );
        assert_eq!(
            drag_end("pointerup", 9, session.pointer_id),
            DragEnd::Ignored
        );
    }

    #[test]
    fn same_row_and_foreign_rows_do_not_move() {
        let mut session = PointerDragSession::new(4, 400.0, 400.0);
        assert_eq!(
            update(&mut session, false, 1000.0, 0),
            TargetUpdate::SameRow
        );
        let foreign = DragTargetRow {
            in_list: false,
            ..row(1)
        };
        assert_eq!(
            session.update_target(
                false,
                1200.0,
                Some(foreign),
                Some("video-0"),
                Some("item-0")
            ),
            TargetUpdate::NoRow
        );
        assert_eq!(
            session.update_target(false, 1200.0, None, Some("video-0"), Some("item-0")),
            TargetUpdate::NoRow
        );
        // Another copy of the same video is a different item: it moves.
        let copy = DragTargetRow {
            video_id: Some("video-0"),
            playlist_item_id: Some("item-9"),
            ..row(1)
        };
        assert_eq!(
            session.update_target(false, 1200.0, Some(copy), Some("video-0"), Some("item-0")),
            TargetUpdate::Move
        );
    }

    #[test]
    fn edge_scroll_directions_and_frame_life() {
        // Viewport 0..800 x 0..1000.
        assert_eq!(
            edge_scroll_direction(400.0, 47.0, 0.0, 800.0, 0.0, 1000.0),
            Some(-1)
        );
        assert_eq!(
            edge_scroll_direction(400.0, 48.0, 0.0, 800.0, 0.0, 1000.0),
            Some(0)
        );
        assert_eq!(
            edge_scroll_direction(400.0, 953.0, 0.0, 800.0, 0.0, 1000.0),
            Some(1)
        );
        assert_eq!(
            edge_scroll_direction(400.0, 952.0, 0.0, 800.0, 0.0, 1000.0),
            Some(0)
        );
        assert_eq!(
            edge_scroll_direction(-1.0, 10.0, 0.0, 800.0, 0.0, 1000.0),
            None
        );
        assert_eq!(
            edge_scroll_direction(801.0, 10.0, 0.0, 800.0, 0.0, 1000.0),
            None
        );
        assert!(scroll_frame_reschedules(1, TargetUpdate::NoRow));
        assert!(scroll_frame_reschedules(0, TargetUpdate::Throttled));
        assert!(!scroll_frame_reschedules(0, TargetUpdate::Move));
    }

    #[test]
    fn keyboard_moves_and_focus_restore() {
        assert_eq!(keyboard_move_action("ArrowUp"), Some("move-video-up"));
        assert_eq!(keyboard_move_action("ArrowDown"), Some("move-video-down"));
        assert_eq!(keyboard_move_action("Home"), Some("move-video-to-the-top"));
        assert_eq!(
            keyboard_move_action("End"),
            Some("move-video-to-the-bottom")
        );
        assert_eq!(keyboard_move_action("PageDown"), None);
        assert!(can_move_with_keyboard(
            "ArrowDown",
            true,
            false,
            false,
            false,
            false,
            false
        ));
        assert!(!can_move_with_keyboard(
            "ArrowDown",
            true,
            false,
            false,
            true,
            false,
            false
        ));
        assert!(!can_move_with_keyboard(
            "ArrowDown",
            true,
            true,
            false,
            false,
            false,
            false
        ));
        assert!(!can_move_with_keyboard(
            "ArrowDown",
            false,
            false,
            false,
            false,
            false,
            false
        ));
        assert!(should_restore_focus(true, true));
        assert!(!should_restore_focus(true, false));
        assert!(!should_restore_focus(false, true));
        assert!(focus_restore_stops(false));
        assert!(!focus_restore_stops(true));
        assert!(native_drag_prevented(true));
        assert!(!native_drag_prevented(false));
    }

    #[test]
    fn moves_from_another_pointer_are_ignored() {
        let mut session = PointerDragSession::new(4, 400.0, 400.0);
        assert!(!session.move_pointer(9, 0.0, 0.0));
        assert_eq!((session.x, session.y), (400.0, 400.0));
        assert!(session.move_pointer(4, 401.0, 402.0));
        assert_eq!((session.x, session.y), (401.0, 402.0));
    }
}
