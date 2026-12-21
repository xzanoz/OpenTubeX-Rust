//! Port of the gesture decisions in
//! `src/renderer/composables/usePageSwipe.js`: swipes on the phone
//! header between the neighboring tabs, and pulls down on it to open
//! the tab organizer.
//! The unit tests below mirror the decision cases in
//! `tests/unit/header-page-swipe.test.mjs`.
//!
//! Vue, the DOM, pointer capture, frame writes, animations and timers
//! stay with the caller. It feeds pointer events in as plain values,
//! supplies the neighboring tab for a direction (`findSwipeTab`, ported
//! in `capacitor_page_swipe.rs`), whether the organizer accepted a
//! pull, and whether a swipe travelled far enough to finish
//! (`shouldFinishPageSwipe`, same module), then applies the outcomes:
//! schedule the transform for the next frame, update or finish the
//! organizer, settle to an offset, activate a tab, and expire click
//! suppression on its zero-millisecond timer.

/// The two tabs a page swipe moves, and how far.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSwipe {
    pub from_id: String,
    pub to_id: String,
    /// `1` toward the next tab, `-1` toward the previous.
    pub direction: i32,
    pub offset: f64,
    pub width: f64,
    pub scroll_top: f64,
    pub container_top: f64,
}

/// The neighboring tab IDs a swipe could move to, previous then next.
/// Empty unless this is the phone build and the presented tab is the
/// active one.
pub fn page_swipe_neighbor_ids(
    is_capacitor: bool,
    active_tab_id: Option<&str>,
    presented_tab_id: Option<&str>,
    previous: Option<String>,
    next: Option<String>,
) -> Vec<String> {
    if !is_capacitor || active_tab_id != presented_tab_id {
        return Vec::new();
    }
    [previous, next].into_iter().flatten().collect()
}

/// A pointer down on the header, as far as the gesture reads it. The
/// caller resolves the DOM questions: `inside_header` is the target
/// being in `.topNavInner`, `blocked_target` an input, textarea,
/// select, editable, dialog, menu or dropdown the swipe must leave
/// alone, and `width` the tab area's width.
#[derive(Debug, Clone, Copy)]
pub struct PointerStart<'a> {
    pub is_capacitor: bool,
    pub is_touch: bool,
    pub is_primary: bool,
    pub pointer_id: i64,
    pub prompt_open: bool,
    pub active_tab_id: Option<&'a str>,
    pub presented_tab_id: Option<&'a str>,
    pub inside_header: bool,
    pub blocked_target: bool,
    pub x: f64,
    pub y: f64,
    pub time_ms: f64,
    pub width: f64,
    pub scroll_top: f64,
    pub container_top: f64,
}

/// A pointer move, or the release position fed through the same path.
#[derive(Debug, Clone, Copy)]
pub struct PointerMove<'a> {
    pub pointer_id: i64,
    pub x: f64,
    pub y: f64,
    pub prompt_open: bool,
    pub active_tab_id: Option<&'a str>,
    pub presented_tab_id: Option<&'a str>,
    /// The release itself: a drag that starts here has nothing left to
    /// capture, and no move frame is owed.
    pub is_release: bool,
}

/// What a move decided.
#[derive(Debug, Clone, PartialEq)]
pub enum MoveOutcome {
    /// Not this gesture's pointer, or it was already canceled.
    Ignored,
    /// Below the drag threshold, or still ambiguous between directions.
    Pending,
    /// Vertical movement abandoned the pending swipe, or the organizer
    /// would not begin.
    Abandoned,
    /// A prompt opened or the tab changed mid-drag: keep tracking the
    /// release so cancellation cannot turn the drag into a click.
    Canceled { organizer: bool },
    /// The organizer pull took the gesture; update it to this distance.
    OrganizerUpdate { distance: f64 },
    /// No neighboring tab that way; the pages stay put, but the drag
    /// still suppresses the control click.
    NoTarget,
    /// Schedule this swipe's transform for the next frame.
    Swipe(PageSwipe),
}

/// What releasing (or canceling) the pointer decided.
#[derive(Debug, Clone, PartialEq)]
pub enum FinishOutcome {
    Ignored,
    /// Finish the organizer pull; it cleans up either way.
    OrganizerFinish {
        duration_ms: f64,
        canceled: bool,
    },
    /// No swipe was showing; nothing settles.
    NoSwipe,
    /// Settle to `target_offset`, then activate the tab if `commit`
    /// still holds when the settle ends. `had_move_frame` is false
    /// when a busy page merged every move into the release, so the
    /// incoming tab renders once before the animation.
    Settle {
        swipe: PageSwipe,
        commit: bool,
        target_offset: f64,
        had_move_frame: bool,
    },
}

#[derive(Debug, Clone)]
struct Pointer {
    id: i64,
    from_id: String,
    x: f64,
    y: f64,
    time_ms: f64,
    width: f64,
    scroll_top: f64,
    container_top: f64,
    dragging: bool,
    had_move_frame: bool,
    canceled: bool,
    organizer: bool,
}

/// The header gesture state.
#[derive(Debug, Default)]
pub struct HeaderPageSwipe {
    pointer: Option<Pointer>,
    swipe: Option<PageSwipe>,
    organizer_active: bool,
    click_pointer_id: Option<i64>,
}

impl HeaderPageSwipe {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn swipe(&self) -> Option<&PageSwipe> {
        self.swipe.as_ref()
    }

    pub fn organizer_active(&self) -> bool {
        self.organizer_active
    }

    /// A pointer down. A primary pointer first clears any click
    /// suppression an earlier drag left behind, started or not.
    pub fn start(&mut self, event: PointerStart) -> bool {
        if event.is_primary {
            self.click_pointer_id = None;
        }
        if !event.is_capacitor
            || !event.is_touch
            || !event.is_primary
            || self.swipe.is_some()
            || self.organizer_active
            || event.prompt_open
            || event.active_tab_id != event.presented_tab_id
            || !event.inside_header
            || event.blocked_target
            || event.width == 0.0
        {
            return false;
        }
        let Some(from_id) = event.presented_tab_id else {
            return false;
        };
        self.pointer = Some(Pointer {
            id: event.pointer_id,
            from_id: from_id.to_string(),
            x: event.x,
            y: event.y,
            time_ms: event.time_ms,
            width: event.width,
            scroll_top: event.scroll_top,
            container_top: event.container_top,
            dragging: false,
            had_move_frame: false,
            canceled: false,
            organizer: false,
        });
        true
    }

    /// A pointer move. `neighbor` finds the tab in a direction,
    /// `organizer_begin` asks the organizer to take a downward pull.
    pub fn move_pointer(
        &mut self,
        event: PointerMove,
        neighbor: &mut dyn FnMut(i32) -> Option<String>,
        organizer_begin: &mut dyn FnMut() -> bool,
    ) -> MoveOutcome {
        let Some(pointer) = self.pointer.as_mut() else {
            return MoveOutcome::Ignored;
        };
        if pointer.id != event.pointer_id || pointer.canceled {
            return MoveOutcome::Ignored;
        }
        let distance = event.x - pointer.x;
        let vertical = (event.y - pointer.y).abs();
        if !pointer.dragging {
            if distance.abs().max(vertical) < 10.0 {
                return MoveOutcome::Pending;
            }
            if vertical > distance.abs() * 1.2 {
                if event.y <= pointer.y || !organizer_begin() {
                    self.pointer = None;
                    return MoveOutcome::Abandoned;
                }
                pointer.organizer = true;
                self.organizer_active = true;
            } else if distance.abs() < vertical * 1.2 {
                return MoveOutcome::Pending;
            }
        }
        if event.prompt_open
            || event.active_tab_id != Some(pointer.from_id.as_str())
            || event.presented_tab_id != Some(pointer.from_id.as_str())
        {
            pointer.canceled = true;
            self.swipe = None;
            let organizer = pointer.organizer;
            if organizer {
                self.organizer_active = false;
            }
            return MoveOutcome::Canceled { organizer };
        }
        if !pointer.dragging {
            pointer.dragging = true;
            self.click_pointer_id = Some(event.pointer_id);
        }
        if pointer.organizer {
            return MoveOutcome::OrganizerUpdate {
                distance: event.y - pointer.y,
            };
        }
        let direction = if distance < 0.0 { 1 } else { -1 };
        let Some(to_id) = neighbor(direction) else {
            self.swipe = None;
            return MoveOutcome::NoTarget;
        };
        let offset = distance.clamp(-pointer.width, pointer.width);
        let swipe = PageSwipe {
            from_id: pointer.from_id.clone(),
            to_id,
            direction,
            offset,
            width: pointer.width,
            scroll_top: pointer.scroll_top,
            container_top: pointer.container_top,
        };
        self.swipe = Some(swipe.clone());
        if !event.is_release {
            pointer.had_move_frame = true;
        }
        MoveOutcome::Swipe(swipe)
    }

    /// Whether the click after a drag is the drag's own and must be
    /// suppressed. Keyboard clicks (`detail` 0) never are.
    pub fn suppress_click(&mut self, pointer_id: i64, detail: i64) -> bool {
        if detail == 0 || self.click_pointer_id != Some(pointer_id) {
            return false;
        }
        self.click_pointer_id = None;
        true
    }

    /// The caller's zero-millisecond timer fired: suppression expires
    /// even when capture release or cancellation produced no click. A
    /// newer drag's suppression is a different timer's to expire, which
    /// the caller keeps by only firing the timer it scheduled.
    pub fn expire_click_suppression(&mut self) {
        self.click_pointer_id = None;
    }

    /// The pointer was released, or canceled with `canceled`. A release
    /// first runs through the move path, so a drag ends where the
    /// finger lifted, not at the last move the page handled.
    /// `should_finish` judges offset, width and elapsed time;
    /// `neighbor` re-checks the target is still the neighbor.
    pub fn finish(
        &mut self,
        event: PointerMove,
        time_ms: f64,
        canceled: bool,
        neighbor: &mut dyn FnMut(i32) -> Option<String>,
        organizer_begin: &mut dyn FnMut() -> bool,
        should_finish: &dyn Fn(f64, f64, f64) -> bool,
    ) -> FinishOutcome {
        let Some(pointer) = self.pointer.clone() else {
            return FinishOutcome::Ignored;
        };
        if pointer.id != event.pointer_id {
            return FinishOutcome::Ignored;
        }
        if !canceled {
            self.move_pointer(
                PointerMove {
                    is_release: true,
                    ..event
                },
                neighbor,
                organizer_begin,
            );
        }
        let Some(pointer) = self.pointer.take() else {
            return FinishOutcome::NoSwipe;
        };
        // Suppression stays for the click dispatched with the release;
        // the caller expires it on a timer when no click comes.
        if pointer.organizer {
            self.organizer_active = false;
            return FinishOutcome::OrganizerFinish {
                duration_ms: time_ms - pointer.time_ms,
                canceled: canceled
                    || pointer.canceled
                    || event.prompt_open
                    || event.active_tab_id != Some(pointer.from_id.as_str())
                    || event.presented_tab_id != Some(pointer.from_id.as_str()),
            };
        }
        let Some(swipe) = self.swipe.clone() else {
            return FinishOutcome::NoSwipe;
        };
        let commit = !canceled
            && !event.prompt_open
            && should_finish(swipe.offset, swipe.width, time_ms - pointer.time_ms)
            && neighbor(swipe.direction).as_deref() == Some(swipe.to_id.as_str());
        FinishOutcome::Settle {
            target_offset: if commit {
                -f64::from(swipe.direction) * swipe.width
            } else {
                0.0
            },
            swipe,
            commit,
            had_move_frame: pointer.had_move_frame,
        }
    }

    /// The settle ended: the swipe is gone whatever it decided.
    pub fn settled(&mut self) {
        self.swipe = None;
    }

    /// Cancel without a pointer event (the component going away):
    /// returns whether the organizer needs canceling too.
    pub fn cancel_all(&mut self) -> bool {
        self.click_pointer_id = None;
        self.swipe = None;
        self.pointer = None;
        let organizer = self.organizer_active;
        self.organizer_active = false;
        organizer
    }

    /// Whether the organizer may prewarm: visible, idle, no prompt, and
    /// the presented tab is the active one.
    pub fn can_prewarm(
        &self,
        visible: bool,
        prompt_open: bool,
        active_tab_id: Option<&str>,
        presented_tab_id: Option<&str>,
    ) -> bool {
        visible
            && self.pointer.is_none()
            && self.swipe.is_none()
            && !self.organizer_active
            && !prompt_open
            && active_tab_id == presented_tab_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start<'a>() -> PointerStart<'a> {
        PointerStart {
            is_capacitor: true,
            is_touch: true,
            is_primary: true,
            pointer_id: 1,
            prompt_open: false,
            active_tab_id: Some("a"),
            presented_tab_id: Some("a"),
            inside_header: true,
            blocked_target: false,
            x: 100.0,
            y: 20.0,
            time_ms: 0.0,
            width: 400.0,
            scroll_top: 0.0,
            container_top: 56.0,
        }
    }

    fn move_to(x: f64, y: f64) -> PointerMove<'static> {
        PointerMove {
            pointer_id: 1,
            x,
            y,
            prompt_open: false,
            active_tab_id: Some("a"),
            presented_tab_id: Some("a"),
            is_release: false,
        }
    }

    fn neighbor(direction: i32) -> Option<String> {
        Some(if direction > 0 { "b" } else { "z" }.to_string())
    }

    #[test]
    fn swipes_start_on_buttons_but_leave_inputs_alone() {
        let mut gesture = HeaderPageSwipe::new();
        assert!(gesture.start(start()));
        let mut gesture = HeaderPageSwipe::new();
        assert!(!gesture.start(PointerStart {
            blocked_target: true,
            ..start()
        }));
        assert!(!gesture.start(PointerStart {
            inside_header: false,
            ..start()
        }));
        assert!(!gesture.start(PointerStart {
            prompt_open: true,
            ..start()
        }));
        assert!(!gesture.start(PointerStart {
            is_touch: false,
            ..start()
        }));
    }

    #[test]
    fn vertical_movement_abandons_a_pending_swipe() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        // Upward: no organizer pull, the gesture is abandoned.
        assert_eq!(
            gesture.move_pointer(move_to(102.0, 0.0), &mut neighbor, &mut || true),
            MoveOutcome::Abandoned
        );
        // Ambiguous diagonal stays pending until it resolves.
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        assert_eq!(
            gesture.move_pointer(move_to(112.0, 32.0), &mut neighbor, &mut || true),
            MoveOutcome::Pending
        );
        assert!(matches!(
            gesture.move_pointer(move_to(40.0, 32.0), &mut neighbor, &mut || true),
            MoveOutcome::Swipe(_)
        ));
    }

    #[test]
    fn only_a_deliberate_drag_suppresses_the_click() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        gesture.move_pointer(move_to(95.0, 20.0), &mut neighbor, &mut || true);
        assert!(!gesture.suppress_click(1, 1), "a tap is not a drag");
        gesture.move_pointer(move_to(40.0, 20.0), &mut neighbor, &mut || true);
        assert!(gesture.suppress_click(1, 1));
        assert!(!gesture.suppress_click(1, 1), "suppressed once");
        // Keyboard clicks are never suppressed.
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        gesture.move_pointer(move_to(40.0, 20.0), &mut neighbor, &mut || true);
        assert!(!gesture.suppress_click(1, 0));
    }

    #[test]
    fn a_swipe_beyond_the_end_still_cancels_the_click() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        assert_eq!(
            gesture.move_pointer(move_to(40.0, 20.0), &mut |_| None, &mut || true),
            MoveOutcome::NoTarget
        );
        assert!(gesture.suppress_click(1, 1));
    }

    #[test]
    fn downward_pulls_lock_to_the_organizer() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        assert_eq!(
            gesture.move_pointer(move_to(100.0, 60.0), &mut neighbor, &mut || true),
            MoveOutcome::OrganizerUpdate { distance: 40.0 }
        );
        assert!(gesture.organizer_active());
        // Horizontal movement after that cannot become a page swipe.
        assert_eq!(
            gesture.move_pointer(move_to(0.0, 80.0), &mut neighbor, &mut || true),
            MoveOutcome::OrganizerUpdate { distance: 60.0 }
        );
        assert_eq!(
            gesture.finish(
                move_to(0.0, 80.0),
                300.0,
                false,
                &mut neighbor,
                &mut || true,
                &|_, _, _| true
            ),
            FinishOutcome::OrganizerFinish {
                duration_ms: 300.0,
                canceled: false
            }
        );
        assert!(!gesture.organizer_active());
    }

    #[test]
    fn release_settles_from_the_release_position() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        gesture.move_pointer(move_to(80.0, 20.0), &mut neighbor, &mut || true);
        // The last moves merged into the release at x=0.
        let outcome = gesture.finish(
            move_to(0.0, 20.0),
            200.0,
            false,
            &mut neighbor,
            &mut || true,
            &|offset, width, _| offset.abs() >= width * 0.25,
        );
        match outcome {
            FinishOutcome::Settle {
                swipe,
                commit,
                target_offset,
                had_move_frame,
            } => {
                assert_eq!(swipe.offset, -100.0);
                assert!(commit);
                assert_eq!(target_offset, -400.0);
                assert!(had_move_frame);
            }
            other => panic!("expected settle, got {other:?}"),
        }
        // Suppression survives the release, then expires without a click.
        assert!(gesture.suppress_click(1, 1));
    }

    #[test]
    fn a_swipe_whose_moves_merged_into_the_release_still_switches() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        let outcome = gesture.finish(
            move_to(0.0, 20.0),
            200.0,
            false,
            &mut neighbor,
            &mut || true,
            &|offset, width, _| offset.abs() >= width * 0.25,
        );
        match outcome {
            FinishOutcome::Settle {
                commit,
                had_move_frame,
                ..
            } => {
                assert!(commit);
                assert!(!had_move_frame);
            }
            other => panic!("expected settle, got {other:?}"),
        }
    }

    #[test]
    fn a_prompt_prevents_tab_activation() {
        let mut gesture = HeaderPageSwipe::new();
        gesture.start(start());
        gesture.move_pointer(move_to(0.0, 20.0), &mut neighbor, &mut || true);
        let mut release = move_to(0.0, 20.0);
        release.prompt_open = true;
        // The move path cancels the drag; nothing settles or activates,
        // but the click is still suppressed.
        assert_eq!(
            gesture.finish(
                release,
                200.0,
                false,
                &mut neighbor,
                &mut || true,
                &|_, _, _| true
            ),
            FinishOutcome::NoSwipe
        );
        assert!(gesture.suppress_click(1, 1));
    }

    #[test]
    fn neighbor_ids_need_the_presented_tab_active() {
        assert_eq!(
            page_swipe_neighbor_ids(true, Some("a"), Some("a"), None, Some("b".into())),
            ["b"]
        );
        assert!(
            page_swipe_neighbor_ids(true, Some("a"), Some("b"), None, Some("c".into())).is_empty()
        );
        assert!(
            page_swipe_neighbor_ids(false, Some("a"), Some("a"), None, Some("b".into())).is_empty()
        );
    }
}
