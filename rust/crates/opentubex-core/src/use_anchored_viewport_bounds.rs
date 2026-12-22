//! Port of the pure decisions in
//! `src/renderer/composables/useAnchoredViewportBounds.js`. There is
//! no JavaScript unit test for this composable; the tests below
//! follow the branches of the source.
//!
//! CSS anchors follow the trigger, but their post-layout scroll
//! shift can move an already-clamped popup outside the viewport.
//! This corrects only that overflow, without measuring the trigger
//! or recalculating its preferred placement. The caller owns Vue
//! reactivity, the DOM, observers, listeners, and animation frames:
//! it reports watcher inputs and events, computes the correction
//! with `getAnchoredViewportCorrection`, and performs the returned
//! effects. Elements are caller-chosen IDs; the trigger's ancestors
//! are supplied in walk order, trigger first.

/// Side effects the caller performs, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect<E> {
    /// Set the popup's `translate` style to this value.
    SetTranslate(String),
    /// Remove the popup's `translate` style property.
    RemoveTranslate,
    /// Disconnect both observers, then observe the popup for resize.
    ResetObservers,
    /// Observe this ancestor for `class`/`hidden`/`style` mutations
    /// and for resize.
    ObserveAncestor(E),
    /// Request an animation frame; the caller calls
    /// [`AnchoredViewportBounds::advance_frame`] when it fires.
    RequestFrame,
    /// Cancel the pending animation frame.
    CancelFrame,
    /// Disconnect both observers.
    DisconnectObservers,
}

/// What kind of event asked for a scheduled correction. Only scroll
/// events are filtered, by whether their target contains the
/// trigger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScheduleEvent {
    /// A window resize, or a call with no event.
    Other,
    /// A scroll event whose target is a node; `contains_trigger`
    /// says whether that node contains the trigger.
    Scroll { contains_trigger: bool },
    /// A scroll event whose target is not a node.
    ScrollNonNode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Frame {
    None,
    /// The first of the two nested frames is pending.
    First,
    /// The second frame is pending; its callback corrects.
    Second,
}

/// One watcher activation: the state between the popup opening and
/// cleanup. Constructing it is the watch callback running; a
/// `None` from [`Self::start`] means the callback returned early.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchoredViewportBounds<E> {
    ancestors: Vec<E>,
    frame: Frame,
    invalidated: bool,
    correcting: bool,
    opening: bool,
}

impl<E: Clone> AnchoredViewportBounds<E> {
    /// Whether the composable installs its watcher at all: without
    /// anchor-positioning support it returns immediately.
    pub fn installs_watcher(supports_anchor_positioning: bool) -> bool {
        supports_anchor_positioning
    }

    /// The watch callback: it does nothing unless the popup is open
    /// with both a trigger and a popup. On success the caller adds
    /// the scroll (capture, passive) and resize listeners and
    /// observes the popup for resize.
    pub fn start(
        open: bool,
        has_trigger: bool,
        has_popup: bool,
        ancestors: Vec<E>,
    ) -> Option<Self> {
        if !open || !has_trigger || !has_popup {
            return None;
        }
        Some(Self {
            ancestors,
            frame: Frame::None,
            invalidated: false,
            correcting: false,
            opening: true,
        })
    }

    pub fn is_correcting(&self) -> bool {
        self.correcting
    }

    /// Applies a correction the caller computed, or nothing when the
    /// caller reports `None`. A zero correction removes the
    /// translate; a nonzero one sets it. Ancestor observation
    /// follows only while a correction is active, and the observer
    /// set resets only when that state flips.
    pub fn correct(&mut self, correction: Option<(f64, f64)>) -> Vec<Effect<E>> {
        let Some((x, y)) = correction else {
            return Vec::new();
        };
        let needs_correction = x != 0.0 || y != 0.0;
        let mut effects = if needs_correction {
            vec![Effect::SetTranslate(format!(
                "{}px {}px",
                js_number(x),
                js_number(y)
            ))]
        } else {
            vec![Effect::RemoveTranslate]
        };
        if needs_correction != self.correcting {
            self.correcting = needs_correction;
            effects.push(Effect::ResetObservers);
            if self.correcting {
                for ancestor in &self.ancestors {
                    effects.push(Effect::ObserveAncestor(ancestor.clone()));
                }
            }
        }
        effects
    }

    /// Asks for a correction after the compositor's anchor scroll
    /// shift, two frames out. A scroll that does not pass through
    /// the trigger is ignored; a request while a frame is pending
    /// only marks the pending check invalidated.
    pub fn schedule(&mut self, event: ScheduleEvent) -> Vec<Effect<E>> {
        if let ScheduleEvent::Scroll { contains_trigger } = event {
            if !contains_trigger {
                return Vec::new();
            }
        }
        if self.frame != Frame::None {
            self.invalidated = true;
            return Vec::new();
        }
        self.frame = Frame::First;
        vec![Effect::RequestFrame]
    }

    /// A requested frame fired. The first frame only requests the
    /// second. The second clears the pending frame, reschedules
    /// itself first if a later event invalidated it, and then
    /// corrects with the caller's fresh correction.
    pub fn advance_frame(&mut self, correction: Option<(f64, f64)>) -> Vec<Effect<E>> {
        match self.frame {
            Frame::None => Vec::new(),
            Frame::First => {
                self.frame = Frame::Second;
                vec![Effect::RequestFrame]
            }
            Frame::Second => {
                self.frame = Frame::None;
                let mut effects = Vec::new();
                if self.invalidated {
                    self.invalidated = false;
                    effects.extend(self.schedule(ScheduleEvent::Other));
                }
                effects.extend(self.correct(correction));
                effects
            }
        }
    }

    /// The resize observer fired. On the opening callback the popup
    /// is corrected right away, before paint; every callback also
    /// schedules a later check.
    pub fn resize_observed(&mut self, correction: Option<(f64, f64)>) -> Vec<Effect<E>> {
        let mut effects = Vec::new();
        if self.opening {
            self.opening = false;
            effects.extend(self.correct(correction));
        }
        effects.extend(self.schedule(ScheduleEvent::Other));
        effects
    }

    /// Watcher cleanup: the caller removes both listeners, cancels a
    /// pending frame, disconnects both observers, and removes the
    /// translate. The cancel is included only when a frame is
    /// actually pending.
    pub fn cleanup(&mut self) -> Vec<Effect<E>> {
        let mut effects = Vec::new();
        if self.frame != Frame::None {
            self.frame = Frame::None;
            effects.push(Effect::CancelFrame);
        }
        effects.push(Effect::DisconnectObservers);
        effects.push(Effect::RemoveTranslate);
        effects
    }
}

/// Formats a number the way JavaScript string interpolation does for
/// the values a correction can take: no trailing `.0`, and negative
/// zero as `0`.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{value:.0}");
    }
    format!("{value}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started() -> AnchoredViewportBounds<&'static str> {
        AnchoredViewportBounds::start(true, true, true, vec!["button", "toolbar", "body"])
            .expect("open with trigger and popup")
    }

    #[test]
    fn without_anchor_support_no_watcher_installs() {
        assert!(!AnchoredViewportBounds::<u8>::installs_watcher(false));
        assert!(AnchoredViewportBounds::<u8>::installs_watcher(true));
    }

    #[test]
    fn the_watcher_needs_open_trigger_and_popup() {
        assert!(AnchoredViewportBounds::<u8>::start(false, true, true, vec![]).is_none());
        assert!(AnchoredViewportBounds::<u8>::start(true, false, true, vec![]).is_none());
        assert!(AnchoredViewportBounds::<u8>::start(true, true, false, vec![]).is_none());
        assert!(AnchoredViewportBounds::<u8>::start(true, true, true, vec![]).is_some());
    }

    #[test]
    fn a_missing_correction_changes_nothing() {
        let mut bounds = started();
        assert_eq!(bounds.correct(None), vec![]);
        assert!(!bounds.is_correcting());
    }

    #[test]
    fn a_nonzero_correction_sets_translate_and_observes_ancestors() {
        let mut bounds = started();
        assert_eq!(
            bounds.correct(Some((-12.0, 0.5))),
            vec![
                Effect::SetTranslate("-12px 0.5px".to_string()),
                Effect::ResetObservers,
                Effect::ObserveAncestor("button"),
                Effect::ObserveAncestor("toolbar"),
                Effect::ObserveAncestor("body"),
            ]
        );
        assert!(bounds.is_correcting());
        // Still correcting: the translate updates, observers stay.
        assert_eq!(
            bounds.correct(Some((-4.0, 0.0))),
            vec![Effect::SetTranslate("-4px 0px".to_string())]
        );
    }

    #[test]
    fn a_zero_correction_removes_translate_and_stops_observing() {
        let mut bounds = started();
        bounds.correct(Some((3.0, 0.0)));
        assert_eq!(
            bounds.correct(Some((0.0, -0.0))),
            vec![Effect::RemoveTranslate, Effect::ResetObservers]
        );
        assert!(!bounds.is_correcting());
        // Already clear: no observer reset the second time.
        assert_eq!(
            bounds.correct(Some((0.0, 0.0))),
            vec![Effect::RemoveTranslate]
        );
    }

    #[test]
    fn scrolls_outside_the_trigger_do_not_schedule() {
        let mut bounds = started();
        assert_eq!(
            bounds.schedule(ScheduleEvent::Scroll {
                contains_trigger: false
            }),
            vec![]
        );
        assert_eq!(
            bounds.schedule(ScheduleEvent::Scroll {
                contains_trigger: true
            }),
            vec![Effect::RequestFrame]
        );
    }

    #[test]
    fn correction_runs_two_frames_out() {
        let mut bounds = started();
        assert_eq!(
            bounds.schedule(ScheduleEvent::Other),
            vec![Effect::RequestFrame]
        );
        assert_eq!(
            bounds.advance_frame(Some((9.0, 9.0))),
            vec![Effect::RequestFrame]
        );
        let effects = bounds.advance_frame(Some((9.0, 0.0)));
        assert_eq!(effects[0], Effect::SetTranslate("9px 0px".to_string()));
        // No frame pending afterwards.
        assert_eq!(bounds.advance_frame(Some((1.0, 1.0))), vec![]);
    }

    #[test]
    fn an_event_during_the_wait_reschedules_before_correcting() {
        let mut bounds = started();
        bounds.schedule(ScheduleEvent::Other);
        // A later event only invalidates the pending check.
        assert_eq!(bounds.schedule(ScheduleEvent::ScrollNonNode), vec![]);
        bounds.advance_frame(None);
        let effects = bounds.advance_frame(Some((2.0, 0.0)));
        assert_eq!(effects[0], Effect::RequestFrame);
        assert_eq!(effects[1], Effect::SetTranslate("2px 0px".to_string()));
    }

    #[test]
    fn the_opening_resize_corrects_immediately_then_schedules() {
        let mut bounds = started();
        let effects = bounds.resize_observed(Some((0.0, -6.0)));
        assert_eq!(effects[0], Effect::SetTranslate("0px -6px".to_string()));
        assert_eq!(effects.last(), Some(&Effect::RequestFrame));
        // Later resizes only schedule; with a frame pending they
        // merely invalidate it.
        assert_eq!(bounds.resize_observed(Some((5.0, 5.0))), vec![]);
    }

    #[test]
    fn cleanup_cancels_only_a_pending_frame() {
        let mut bounds = started();
        assert_eq!(
            bounds.cleanup(),
            vec![Effect::DisconnectObservers, Effect::RemoveTranslate]
        );
        let mut bounds = started();
        bounds.schedule(ScheduleEvent::Other);
        assert_eq!(
            bounds.cleanup(),
            vec![
                Effect::CancelFrame,
                Effect::DisconnectObservers,
                Effect::RemoveTranslate
            ]
        );
    }
}
