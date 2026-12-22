//! Port of `src/renderer/composables/useThumbnailSwipe.js`. The unit
//! tests below mirror the gesture cases of
//! `tests/unit/thumbnail-swipe.test.mjs` (its playlist-context cases
//! belong to the card component, not this composable).
//!
//! Caller boundary: Vue reactivity, the DOM, pointer capture, frame
//! writes and timers stay with the caller. It resolves each direction's
//! action (identified here by a string the caller chooses), measures
//! the card width when a swipe locks, applies each [`SwipeEffect`] and
//! [`Place`], runs the pending frame write when this module asks, and
//! calls [`ThumbnailSwipe::settle_timer_fired`] after the settle
//! duration plus 32 ms. `swipe` changes only when the gesture's
//! direction, action, or readiness does, so the card renders a few
//! times per gesture; the card and its feedback follow the finger
//! through style writes once per frame instead.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDirection {
    Left,
    Right,
}

/// The rendered swipe state. `action` is the caller's action identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeState {
    pub direction: SwipeDirection,
    pub action: String,
    pub ready: bool,
    pub settling: bool,
}

/// Moves the card and fades its feedback in. `after_render` is set when
/// the state changed, so the styles follow the render that adds the
/// feedback element (and turns the card's transition back on when
/// settling).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub offset: f64,
    pub progress: f64,
    pub after_render: bool,
}

impl Place {
    /// The card's `translate` style, as the JS template writes it.
    pub fn translate(&self) -> String {
        format!("{}px 0", format_js_number(self.offset))
    }

    /// The feedback's `--video-swipe-progress` value.
    pub fn progress_text(&self) -> String {
        format_js_number(self.progress)
    }
}

/// JavaScript `String(number)` for the values styles carry.
fn format_js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Something the caller does for the gesture.
#[derive(Clone, Debug, PartialEq)]
pub enum SwipeEffect {
    /// `cancelHold()`: a locked swipe cancels the press-and-hold.
    CancelHold,
    /// `suppressClick()`.
    SuppressClick,
    /// `setPointerCapture(pointerId)` on the card frame.
    CapturePointer,
    /// `event.stopPropagation()`.
    StopPropagation,
    /// `onCommit(action)` on release.
    Commit(String),
    /// Start the settle timer for this many milliseconds.
    ScheduleSettle(f64),
    /// Cancel the settle timer.
    ClearSettleTimer,
    /// Cancel the pending frame write.
    CancelFrameWrite,
    /// The card returns to its own position (`translate = ''`).
    ClearCard,
}

/// The outcome of one gesture event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SwipeOutcome {
    pub effects: Vec<SwipeEffect>,
    /// A style write to apply now; frame-scheduled writes come back
    /// from [`ThumbnailSwipe::flush_frame`].
    pub place: Option<Place>,
}

/// A pointer event, with the DOM answers the JS reads from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipePointerEvent {
    pub pointer_id: i64,
    pub client_x: f64,
    pub client_y: f64,
    /// `event.pointerType === 'touch'`.
    pub is_touch: bool,
    pub is_primary: bool,
    /// The event started on a control inside the card (a button, the
    /// channel name, the grab bar, a dialog or menu, the icon
    /// dropdown), which keeps its own behavior.
    pub on_control: bool,
    /// The card frame's width, measured only once a swipe starts, so
    /// scrolling touches never read layout.
    pub frame_width: f64,
}

struct Pointer {
    id: i64,
    x: f64,
    y: f64,
    locked: bool,
    /// The actions of each direction, resolved once per gesture.
    actions: [Option<Option<String>>; 2],
    threshold: f64,
    max_offset: f64,
}

/// Touch-only thumbnail shortcuts; taps and vertical scrolling keep
/// their normal behavior.
pub struct ThumbnailSwipe {
    swipe: Option<SwipeState>,
    pointer: Option<Pointer>,
    settle_timer: bool,
    /// The card a swipe moves is present.
    target: bool,
    /// The frame write waiting for the next frame.
    pending_render: Option<(Option<SwipeState>, f64, f64)>,
}

impl Default for ThumbnailSwipe {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbnailSwipe {
    pub fn new() -> Self {
        ThumbnailSwipe {
            swipe: None,
            pointer: None,
            settle_timer: false,
            target: false,
            pending_render: None,
        }
    }

    pub fn swipe(&self) -> Option<&SwipeState> {
        self.swipe.as_ref()
    }

    /// Whether swipes are enabled: the caller's own check when it has
    /// one, otherwise whether either direction has an action. The
    /// caller resolves the actions for the second form, as the JS
    /// computed does.
    pub fn enabled(
        is_enabled: Option<bool>,
        mut get_action: impl FnMut(SwipeDirection) -> Option<String>,
    ) -> bool {
        match is_enabled {
            Some(enabled) => enabled,
            None => {
                get_action(SwipeDirection::Left).is_some()
                    || get_action(SwipeDirection::Right).is_some()
            }
        }
    }

    fn render(&mut self, next: Option<SwipeState>, offset: f64, progress: f64) -> Place {
        let changed = match (&next, &self.swipe) {
            (Some(next), Some(current)) => {
                next.direction != current.direction
                    || next.action != current.action
                    || next.ready != current.ready
                    || next.settling != current.settling
            }
            (None, None) => false,
            _ => true,
        };
        if changed {
            self.swipe = next;
        }
        Place {
            offset,
            progress,
            after_render: changed,
        }
    }

    /// Runs the pending frame write, if any.
    pub fn flush_frame(&mut self) -> Option<Place> {
        let (next, offset, progress) = self.pending_render.take()?;
        if !self.target {
            // The JS place() finds no target and writes nothing, but the
            // state still updates.
            self.swipe = next;
            return None;
        }
        Some(self.render(next, offset, progress))
    }

    fn cancel_swipe(&mut self, outcome: &mut SwipeOutcome) {
        outcome.effects.push(SwipeEffect::CancelFrameWrite);
        self.pending_render = None;
        if self.settle_timer {
            outcome.effects.push(SwipeEffect::ClearSettleTimer);
            self.settle_timer = false;
        }
        self.pointer = None;
        if self.target {
            outcome.effects.push(SwipeEffect::ClearCard);
        }
        self.target = false;
        self.swipe = None;
    }

    /// Cancels any swipe, as on unmount or pointer cancellation of the
    /// whole gesture.
    pub fn cancel(&mut self) -> SwipeOutcome {
        let mut outcome = SwipeOutcome::default();
        self.cancel_swipe(&mut outcome);
        outcome
    }

    fn settle_swipe(&mut self, settle_duration: f64, outcome: &mut SwipeOutcome) {
        outcome.effects.push(SwipeEffect::CancelFrameWrite);
        self.pending_render = None;
        self.pointer = None;
        if self.swipe.is_none() || settle_duration == 0.0 {
            self.cancel_swipe(outcome);
            return;
        }
        let mut settling = self.swipe.clone().expect("checked above");
        settling.ready = false;
        settling.settling = true;
        outcome.place = Some(self.render(Some(settling), 0.0, 0.0));
        self.settle_timer = true;
        outcome
            .effects
            .push(SwipeEffect::ScheduleSettle(settle_duration + 32.0));
    }

    /// The settle timer fired: the card is done returning.
    pub fn settle_timer_fired(&mut self) -> SwipeOutcome {
        self.settle_timer = false;
        self.cancel()
    }

    /// Pointer cancellation settles the swipe it belongs to.
    pub fn abort_swipe(&mut self, pointer_id: i64, settle_duration: f64) -> SwipeOutcome {
        let mut outcome = SwipeOutcome::default();
        if self
            .pointer
            .as_ref()
            .is_some_and(|pointer| pointer.id == pointer_id)
        {
            self.settle_swipe(settle_duration, &mut outcome);
        }
        outcome
    }

    pub fn start_swipe(
        &mut self,
        event: &SwipePointerEvent,
        enabled: bool,
        settle_duration: f64,
    ) -> SwipeOutcome {
        let mut outcome = SwipeOutcome::default();
        if self.pointer.is_some() {
            self.settle_swipe(settle_duration, &mut outcome);
            return outcome;
        }
        self.cancel_swipe(&mut outcome);
        if !enabled || !event.is_touch || !event.is_primary || event.on_control {
            return outcome;
        }
        self.pointer = Some(Pointer {
            id: event.pointer_id,
            x: event.client_x,
            y: event.client_y,
            locked: false,
            actions: [None, None],
            threshold: 0.0,
            max_offset: 0.0,
        });
        outcome
    }

    fn action_for(
        pointer: &mut Pointer,
        direction: SwipeDirection,
        get_action: &mut impl FnMut(SwipeDirection) -> Option<String>,
    ) -> Option<String> {
        let index = match direction {
            SwipeDirection::Left => 0,
            SwipeDirection::Right => 1,
        };
        if pointer.actions[index].is_none() {
            pointer.actions[index] = Some(get_action(direction));
        }
        pointer.actions[index].clone().flatten()
    }

    pub fn move_swipe(
        &mut self,
        event: &SwipePointerEvent,
        mut get_action: impl FnMut(SwipeDirection) -> Option<String>,
    ) -> SwipeOutcome {
        let mut outcome = SwipeOutcome::default();
        let Some(pointer) = &mut self.pointer else {
            return outcome;
        };
        if pointer.id != event.pointer_id {
            return outcome;
        }
        let distance = event.client_x - pointer.x;
        let vertical = (event.client_y - pointer.y).abs();
        if !pointer.locked {
            if vertical > 10.0 && vertical >= distance.abs() / 1.5 {
                self.cancel_swipe(&mut outcome);
                return outcome;
            }
            if distance.abs() < 10.0 || distance.abs() < vertical * 1.5 {
                return outcome;
            }
            let direction = if distance < 0.0 {
                SwipeDirection::Left
            } else {
                SwipeDirection::Right
            };
            if Self::action_for(pointer, direction, &mut get_action).is_none() {
                self.cancel_swipe(&mut outcome);
                return outcome;
            }
            pointer.locked = true;
            pointer.threshold = (event.frame_width * 0.25).clamp(48.0, 96.0);
            pointer.max_offset = event.frame_width * 0.55;
            self.target = true;
            outcome.effects.push(SwipeEffect::CancelHold);
            outcome.effects.push(SwipeEffect::SuppressClick);
            outcome.effects.push(SwipeEffect::CapturePointer);
        }
        outcome.effects.push(SwipeEffect::StopPropagation);
        let pointer = self.pointer.as_mut().expect("checked above");
        let direction = if distance < 0.0 {
            SwipeDirection::Left
        } else {
            SwipeDirection::Right
        };
        let action = Self::action_for(pointer, direction, &mut get_action);
        let progress = match &action {
            Some(_) => (distance.abs() / pointer.threshold).min(1.0),
            None => 0.0,
        };
        let offset = match &action {
            Some(_) => distance.clamp(-pointer.max_offset, pointer.max_offset),
            None => 0.0,
        };
        let next = action.map(|action| SwipeState {
            direction,
            action,
            ready: progress == 1.0,
            settling: false,
        });
        self.pending_render = Some((next, offset, progress));
        outcome
    }

    pub fn finish_swipe(
        &mut self,
        event: &SwipePointerEvent,
        settle_duration: f64,
        mut get_action: impl FnMut(SwipeDirection) -> Option<String>,
    ) -> SwipeOutcome {
        let mut outcome = SwipeOutcome::default();
        if self
            .pointer
            .as_ref()
            .is_none_or(|pointer| pointer.id != event.pointer_id)
        {
            return outcome;
        }
        // Use the release position as well, including reversals since
        // the last move.
        let moved = self.move_swipe(event, &mut get_action);
        outcome.effects.extend(moved.effects);
        if let Some(place) = self.flush_frame() {
            outcome.place = Some(place);
        }
        let finished = self.swipe.clone();
        let locked = self.pointer.as_ref().is_some_and(|pointer| pointer.locked);
        self.settle_swipe(settle_duration, &mut outcome);
        if locked {
            outcome.effects.push(SwipeEffect::StopPropagation);
            outcome.effects.push(SwipeEffect::SuppressClick);
        }
        if let Some(finished) = finished.filter(|finished| finished.ready) {
            if let Some(action) = get_action(finished.direction) {
                outcome.effects.push(SwipeEffect::Commit(action));
            }
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn event(x: f64, y: f64) -> SwipePointerEvent {
        SwipePointerEvent {
            pointer_id: 1,
            client_x: x,
            client_y: y,
            is_touch: true,
            is_primary: true,
            on_control: false,
            frame_width: 240.0,
        }
    }

    struct Gesture {
        swipe: ThumbnailSwipe,
        resolved: Rc<RefCell<Vec<SwipeDirection>>>,
    }

    impl Gesture {
        fn new() -> Self {
            Gesture {
                swipe: ThumbnailSwipe::new(),
                resolved: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn get_action(&self) -> impl FnMut(SwipeDirection) -> Option<String> {
            let resolved = self.resolved.clone();
            move |direction| {
                resolved.borrow_mut().push(direction);
                Some(match direction {
                    SwipeDirection::Left => "Left".to_string(),
                    SwipeDirection::Right => "Right".to_string(),
                })
            }
        }

        fn run(&mut self, positions: &[(f64, f64)]) -> SwipeOutcome {
            self.swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
            for (x, y) in positions {
                self.swipe.move_swipe(&event(*x, *y), self.get_action());
            }
            let (x, y) = *positions.last().unwrap();
            self.swipe
                .finish_swipe(&event(x, y), 0.0, self.get_action())
        }
    }

    fn commits(outcome: &SwipeOutcome) -> Vec<&str> {
        outcome
            .effects
            .iter()
            .filter_map(|effect| match effect {
                SwipeEffect::Commit(action) => Some(action.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn left_swipe_commits_once_on_release_and_suppresses_navigation() {
        let mut gesture = Gesture::new();
        gesture.swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        let moved = gesture
            .swipe
            .move_swipe(&event(-80.0, 0.0), gesture.get_action());
        assert!(moved.effects.contains(&SwipeEffect::CancelHold));
        assert!(moved.effects.contains(&SwipeEffect::SuppressClick));
        let place = gesture.swipe.flush_frame().unwrap();
        let state = gesture.swipe.swipe().unwrap();
        assert_eq!(state.direction, SwipeDirection::Left);
        assert!(state.ready);
        assert_eq!(place.translate(), "-80px 0");
        assert_eq!(place.progress_text(), "1");
        assert!(place.after_render);

        let finished = gesture
            .swipe
            .finish_swipe(&event(-80.0, 0.0), 0.0, gesture.get_action());
        assert_eq!(commits(&finished), ["Left"]);
        assert!(finished.effects.contains(&SwipeEffect::ClearCard));
        assert_eq!(gesture.swipe.swipe(), None);
        let again = gesture
            .swipe
            .finish_swipe(&event(-80.0, 0.0), 0.0, gesture.get_action());
        assert!(commits(&again).is_empty());
    }

    #[test]
    fn moves_within_a_frame_render_once_and_release_uses_the_lift() {
        let mut gesture = Gesture::new();
        gesture.swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        for x in [-10.0, -20.0, -30.0] {
            gesture
                .swipe
                .move_swipe(&event(x, 0.0), gesture.get_action());
        }
        assert_eq!(gesture.swipe.swipe(), None, "moves wait for the next frame");
        let place = gesture.swipe.flush_frame().unwrap();
        assert_eq!(place.translate(), "-30px 0");
        // Moves that leave direction and readiness alone move the card
        // without a new state.
        gesture
            .swipe
            .move_swipe(&event(-35.0, 0.0), gesture.get_action());
        let place = gesture.swipe.flush_frame().unwrap();
        assert!(!place.after_render);
        assert_eq!(place.translate(), "-35px 0");
        // The gesture resolves its action once.
        assert_eq!(
            gesture
                .resolved
                .borrow()
                .iter()
                .filter(|direction| **direction == SwipeDirection::Left)
                .count(),
            1
        );
        // Both moves stay below the 60px threshold, so only the lift commits.
        gesture
            .swipe
            .move_swipe(&event(-40.0, 0.0), gesture.get_action());
        let finished = gesture
            .swipe
            .finish_swipe(&event(-100.0, 0.0), 0.0, gesture.get_action());
        assert_eq!(commits(&finished), ["Left"]);
        assert_eq!(gesture.swipe.flush_frame(), None, "no stale update");
    }

    #[test]
    fn taps_scrolls_and_reversals_do_not_commit() {
        for positions in [
            vec![(0.0, 0.0)],
            vec![(20.0, 0.0)],
            vec![(5.0, 20.0), (100.0, 30.0)],
            vec![(20.0, 20.0), (100.0, 25.0)],
            vec![(100.0, 0.0), (5.0, 0.0)],
        ] {
            let mut gesture = Gesture::new();
            let outcome = gesture.run(&positions);
            assert!(commits(&outcome).is_empty(), "{positions:?}");
        }
        // Pointer cancellation settles without committing.
        let mut gesture = Gesture::new();
        gesture.swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        gesture
            .swipe
            .move_swipe(&event(100.0, 0.0), gesture.get_action());
        gesture.swipe.flush_frame();
        let outcome = gesture.swipe.cancel();
        assert!(commits(&outcome).is_empty());
        assert_eq!(gesture.swipe.swipe(), None);
    }

    #[test]
    fn settling_returns_the_card_before_clearing() {
        let mut gesture = Gesture::new();
        gesture.swipe.start_swipe(&event(0.0, 0.0), true, 200.0);
        gesture
            .swipe
            .move_swipe(&event(100.0, 0.0), gesture.get_action());
        gesture.swipe.flush_frame();
        let finished = gesture
            .swipe
            .finish_swipe(&event(100.0, 0.0), 200.0, gesture.get_action());
        assert_eq!(commits(&finished), ["Right"]);
        assert!(finished
            .effects
            .contains(&SwipeEffect::ScheduleSettle(232.0)));
        let state = gesture.swipe.swipe().unwrap();
        assert!(state.settling);
        assert!(!state.ready);
        let place = finished.place.unwrap();
        assert_eq!(place.offset, 0.0);
        assert!(place.after_render);
        gesture.swipe.settle_timer_fired();
        assert_eq!(gesture.swipe.swipe(), None);
    }

    #[test]
    fn start_guards_and_second_pointer() {
        let mut gesture = Gesture::new();
        for (enabled, start_event) in [
            (false, event(0.0, 0.0)),
            (
                true,
                SwipePointerEvent {
                    is_touch: false,
                    ..event(0.0, 0.0)
                },
            ),
            (
                true,
                SwipePointerEvent {
                    is_primary: false,
                    ..event(0.0, 0.0)
                },
            ),
            (
                true,
                SwipePointerEvent {
                    on_control: true,
                    ..event(0.0, 0.0)
                },
            ),
        ] {
            gesture.swipe.start_swipe(&start_event, enabled, 0.0);
            gesture
                .swipe
                .move_swipe(&event(100.0, 0.0), gesture.get_action());
            assert_eq!(gesture.swipe.flush_frame(), None);
        }
        // A second pointer settles the first gesture instead of starting.
        gesture.swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        gesture
            .swipe
            .move_swipe(&event(100.0, 0.0), gesture.get_action());
        gesture.swipe.flush_frame();
        let second = SwipePointerEvent {
            pointer_id: 2,
            ..event(0.0, 0.0)
        };
        gesture.swipe.start_swipe(&second, true, 0.0);
        assert_eq!(gesture.swipe.swipe(), None);
        // Moves from another pointer are ignored.
        gesture.swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        gesture.swipe.move_swipe(
            &SwipePointerEvent {
                pointer_id: 9,
                ..event(100.0, 0.0)
            },
            gesture.get_action(),
        );
        assert_eq!(gesture.swipe.flush_frame(), None);
    }

    #[test]
    fn direction_without_an_action_cancels_and_reversal_clears() {
        let mut swipe = ThumbnailSwipe::new();
        swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        // Only the right direction has an action.
        let outcome = swipe.move_swipe(&event(-50.0, 0.0), |direction| match direction {
            SwipeDirection::Right => Some("Right".to_string()),
            SwipeDirection::Left => None,
        });
        assert!(outcome.effects.contains(&SwipeEffect::CancelFrameWrite));
        assert_eq!(swipe.flush_frame(), None);

        // Locked right, then reversed into the actionless left: the
        // card returns and nothing commits.
        swipe.start_swipe(&event(0.0, 0.0), true, 0.0);
        let mut get_action = |direction| match direction {
            SwipeDirection::Right => Some("Right".to_string()),
            SwipeDirection::Left => None,
        };
        swipe.move_swipe(&event(100.0, 0.0), &mut get_action);
        swipe.flush_frame();
        swipe.move_swipe(&event(-100.0, 0.0), &mut get_action);
        let place = swipe.flush_frame().unwrap();
        assert_eq!(place.offset, 0.0);
        assert_eq!(place.progress, 0.0);
        assert_eq!(swipe.swipe(), None);
        let finished = swipe.finish_swipe(&event(-100.0, 0.0), 0.0, &mut get_action);
        assert!(commits(&finished).is_empty());
    }

    #[test]
    fn enabled_falls_back_to_any_action() {
        assert!(ThumbnailSwipe::enabled(Some(true), |_| None));
        assert!(!ThumbnailSwipe::enabled(Some(false), |_| {
            Some("Left".to_string())
        }));
        assert!(ThumbnailSwipe::enabled(None, |direction| match direction {
            SwipeDirection::Right => Some("Right".to_string()),
            SwipeDirection::Left => None,
        }));
        assert!(!ThumbnailSwipe::enabled(None, |_| None));
    }

    #[test]
    fn threshold_and_offset_follow_the_frame_width() {
        // Narrow card: threshold floors at 48, offset caps at 55%.
        let mut gesture = Gesture::new();
        let narrow = SwipePointerEvent {
            frame_width: 100.0,
            ..event(0.0, 0.0)
        };
        gesture.swipe.start_swipe(&narrow, true, 0.0);
        gesture.swipe.move_swipe(
            &SwipePointerEvent {
                frame_width: 100.0,
                ..event(48.0, 0.0)
            },
            gesture.get_action(),
        );
        let place = gesture.swipe.flush_frame().unwrap();
        assert_eq!(place.progress, 1.0);
        assert_eq!(place.offset, 48.0);
        gesture.swipe.move_swipe(
            &SwipePointerEvent {
                frame_width: 100.0,
                ..event(200.0, 0.0)
            },
            gesture.get_action(),
        );
        assert!((gesture.swipe.flush_frame().unwrap().offset - 55.0).abs() < 1e-9);
    }
}
