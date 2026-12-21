//! Touch range inputs, ported from `src/renderer/helpers/touchRange.js`:
//! defer touch range changes until a tap or an intentional horizontal
//! drag. The unit tests mirror `tests/unit/touch-range.test.mjs`.
//!
//! The DOM input becomes this state machine: the caller feeds pointer
//! events and the measured geometry, applies the returned [`TouchEffect`]s
//! (dispatching `input`/`change`, capturing the pointer, focusing), and
//! reads the value back. The Vue directive wrapper is not ported.

/// What the caller must do to the real input after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchEffect {
    PreventDefault,
    SetPointerCapture(i64),
    /// Dispatch a bubbling `input` event.
    Input,
    /// Dispatch a bubbling `change` event.
    Change,
    /// Focus with `preventScroll`.
    Focus,
    /// Stop the native event from reaching other handlers.
    StopImmediatePropagation,
}

/// A pointer event as the gesture logic reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchPointer {
    pub pointer_type_is_touch: bool,
    pub is_primary: bool,
    pub pointer_id: i64,
    pub client_x: f64,
    pub client_y: f64,
}

/// The input's measured geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeGeometry {
    pub left: f64,
    pub width: f64,
    pub rtl: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Gesture {
    id: i64,
    x: f64,
    y: f64,
    value: String,
    dragging: bool,
    geometry: Option<RangeGeometry>,
}

/// One touch range input. Attaching sets `touch_action` to `pan-y`;
/// [`TouchRange::cleanup`] restores the previous one and detaches.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchRange {
    pub value: String,
    pub min: String,
    pub max: String,
    pub disabled: bool,
    pub touch_action: String,
    previous_touch_action: String,
    gesture: Option<Gesture>,
    touch_pointer_id: Option<i64>,
    accepted_value: String,
    attached: bool,
}

impl TouchRange {
    pub fn attach(value: &str, min: &str, max: &str, touch_action: &str) -> Self {
        Self {
            value: value.to_string(),
            min: min.to_string(),
            max: max.to_string(),
            disabled: false,
            touch_action: "pan-y".to_string(),
            previous_touch_action: touch_action.to_string(),
            gesture: None,
            touch_pointer_id: None,
            accepted_value: value.to_string(),
            attached: true,
        }
    }

    pub fn cleanup(&mut self) {
        self.attached = false;
        self.touch_action = self.previous_touch_action.clone();
    }

    fn update(&mut self, event: &TouchPointer, geometry: RangeGeometry) -> Vec<TouchEffect> {
        let fraction = ((event.client_x - geometry.left) / geometry.width).clamp(0.0, 1.0);
        let min = if self.min.is_empty() {
            0.0
        } else {
            self.min.parse().unwrap_or(f64::NAN)
        };
        let max = if self.max.is_empty() {
            100.0
        } else {
            self.max.parse().unwrap_or(f64::NAN)
        };
        let previous = self.value.clone();
        let value = min
            + if geometry.rtl {
                1.0 - fraction
            } else {
                fraction
            } * (max - min);
        // The native range sanitizes the step and bounds when this is set.
        self.value = format_js_number(value);
        self.accepted_value = self.value.clone();
        if self.value != previous {
            vec![TouchEffect::Input]
        } else {
            Vec::new()
        }
    }

    pub fn pointer_down(&mut self, event: &TouchPointer) -> Vec<TouchEffect> {
        if !self.attached
            || !event.pointer_type_is_touch
            || !event.is_primary
            || self.disabled
            || self.touch_pointer_id.is_some()
        {
            return Vec::new();
        }
        self.touch_pointer_id = Some(event.pointer_id);
        self.accepted_value = self.value.clone();
        self.gesture = Some(Gesture {
            id: event.pointer_id,
            x: event.client_x,
            y: event.client_y,
            value: self.value.clone(),
            dragging: false,
            geometry: None,
        });
        vec![
            TouchEffect::PreventDefault,
            TouchEffect::SetPointerCapture(event.pointer_id),
        ]
    }

    /// `geometry` is measured only when the drag starts: each change can
    /// update the page, so measuring on every move would lay it out again.
    pub fn pointer_move(
        &mut self,
        event: &TouchPointer,
        measure: impl FnOnce() -> RangeGeometry,
    ) -> Vec<TouchEffect> {
        if !self.attached {
            return Vec::new();
        }
        let Some(gesture) = &mut self.gesture else {
            return Vec::new();
        };
        if gesture.id != event.pointer_id {
            return Vec::new();
        }
        let dx = (event.client_x - gesture.x).abs();
        let dy = (event.client_y - gesture.y).abs();
        if !gesture.dragging {
            if dy > 8.0 && dy >= dx {
                self.gesture = None;
                return Vec::new();
            }
            if dx < 8.0 || dx <= dy {
                return Vec::new();
            }
            gesture.dragging = true;
            gesture.geometry = Some(measure());
        }
        let geometry = self.gesture.as_ref().unwrap().geometry.unwrap();
        self.update(event, geometry)
    }

    pub fn pointer_up(
        &mut self,
        event: &TouchPointer,
        measure: impl FnOnce() -> RangeGeometry,
    ) -> Vec<TouchEffect> {
        if !self.attached || self.touch_pointer_id != Some(event.pointer_id) {
            return Vec::new();
        }
        self.touch_pointer_id = None;
        let Some(gesture) = &self.gesture else {
            return Vec::new();
        };
        if gesture.id != event.pointer_id {
            return Vec::new();
        }
        let value = gesture.value.clone();
        let geometry = gesture.geometry.unwrap_or_else(measure);
        let mut effects = self.update(event, geometry);
        self.gesture = None;
        effects.push(TouchEffect::Focus);
        if self.value != value {
            effects.push(TouchEffect::Change);
        }
        effects
    }

    /// `pointercancel` and `lostpointercapture`.
    pub fn pointer_cancel(&mut self, event: &TouchPointer) -> Vec<TouchEffect> {
        if !self.attached || self.touch_pointer_id != Some(event.pointer_id) {
            return Vec::new();
        }
        self.touch_pointer_id = None;
        let changed = self
            .gesture
            .as_ref()
            .is_some_and(|gesture| gesture.dragging && self.value != gesture.value);
        self.gesture = None;
        if changed {
            vec![TouchEffect::Change]
        } else {
            Vec::new()
        }
    }

    pub fn key_down(&mut self) {
        if self.attached {
            self.touch_pointer_id = None;
            self.gesture = None;
        }
    }

    /// A native `input` or `change` event. WebView changes ranges on
    /// touch-down even when pointerdown is canceled, so trusted events
    /// during a touch are suppressed; `update` emits the deliberate ones.
    pub fn native_input(&mut self, is_trusted: bool) -> Vec<TouchEffect> {
        if !self.attached || self.touch_pointer_id.is_none() || !is_trusted {
            return Vec::new();
        }
        self.value = self.accepted_value.clone();
        vec![TouchEffect::StopImmediatePropagation]
    }
}

/// JavaScript's `String(number)` for the values a range produces.
fn format_js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> TouchRange {
        TouchRange::attach("50", "0", "100", "")
    }

    fn pointer() -> TouchPointer {
        TouchPointer {
            pointer_type_is_touch: true,
            is_primary: true,
            pointer_id: 1,
            client_x: 50.0,
            client_y: 0.0,
        }
    }

    fn geometry() -> RangeGeometry {
        RangeGeometry {
            left: 0.0,
            width: 100.0,
            rtl: false,
        }
    }

    #[test]
    fn touch_ranges_accept_accessibility_changes_after_the_gesture_ends() {
        for end in ["pointerup", "pointercancel", "lostpointercapture", "scroll"] {
            let mut range = input();
            let pointer = pointer();
            range.pointer_down(&pointer);
            if end == "scroll" {
                range.pointer_move(
                    &TouchPointer {
                        client_y: 30.0,
                        ..pointer
                    },
                    geometry,
                );
                range.value = "70".into();
                let prevented = range
                    .native_input(true)
                    .contains(&TouchEffect::StopImmediatePropagation);
                assert!(
                    prevented,
                    "native changes during scrolling remain suppressed"
                );
            }
            match end {
                "pointercancel" | "lostpointercapture" => {
                    range.pointer_cancel(&pointer);
                }
                _ => {
                    range.pointer_up(&pointer, geometry);
                }
            }
            range.value = "80".into();
            let prevented = range
                .native_input(true)
                .contains(&TouchEffect::StopImmediatePropagation);
            assert!(!prevented, "{end}");
            assert_eq!(range.value, "80");
            range.cleanup();
        }
    }

    #[test]
    fn another_pointers_events_cannot_interrupt_a_touch_drag() {
        for (other_event, is_touch) in [
            ("pointerdown", false),
            ("pointerdown", true),
            ("pointerup", true),
            ("pointercancel", true),
            ("lostpointercapture", true),
        ] {
            let mut range = input();
            let pointer = pointer();
            range.pointer_down(&pointer);
            let other = TouchPointer {
                pointer_type_is_touch: is_touch,
                is_primary: false,
                pointer_id: 2,
                ..pointer
            };
            match other_event {
                "pointerdown" => {
                    range.pointer_down(&other);
                }
                "pointerup" => {
                    range.pointer_up(&other, geometry);
                }
                _ => {
                    range.pointer_cancel(&other);
                }
            }
            range.value = "90".into();
            let prevented = range
                .native_input(true)
                .contains(&TouchEffect::StopImmediatePropagation);
            assert!(
                prevented,
                "the tracked gesture still suppresses native changes"
            );
            assert_eq!(range.value, "50");
            range.pointer_move(
                &TouchPointer {
                    client_x: 70.0,
                    ..pointer
                },
                geometry,
            );
            assert_eq!(
                range.value, "70",
                "the original pointer can continue dragging"
            );
            range.pointer_up(
                &TouchPointer {
                    client_x: 80.0,
                    ..pointer
                },
                geometry,
            );
            assert_eq!(range.value, "80");
            range.cleanup();
        }
    }
}
