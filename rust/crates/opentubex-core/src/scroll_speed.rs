//! Custom wheel scroll speed, ported from
//! `src/renderer/helpers/scrollSpeed.js`.
//!
//! Caller boundary: DOM listeners, computed styles, animation frames,
//! and the scroll offsets themselves stay with the caller. This module
//! owns the speed normalization, the spring animation state, and the
//! per-event decision the handler makes from the values the caller
//! reads off the event and element. Tests mirror the scenarios of
//! `tests/unit/scroll-speed.test.mjs` at the decision and animation
//! level, plus the branches of the source.

pub const DEFAULT_SCROLL_SPEED: f64 = 100.0;
pub const MIN_SCROLL_SPEED: f64 = 25.0;
pub const MAX_SCROLL_SPEED: f64 = 300.0;
pub const SCROLL_SPEED_STEP: f64 = 5.0;

// A mouse wheel notch is 120 device pixels, at least this many CSS
// pixels at the largest UI scale of 300%. Smaller deltas come from
// touchpads and high-resolution wheels, which scroll a few pixels per
// event and need no animation.
const MIN_ANIMATED_WHEEL_DELTA: f64 = 40.0;

// Firefox's wheel scrolling physics as Zen Browser tunes them: a
// critically damped spring pulls the scroll offset toward its
// destination, and each notch moves the destination without resetting
// the speed, so fast wheeling glides. `Math.sqrt(600)`.
const SPRING_FREQUENCY: f64 = 24.494_897_427_831_78;
// Below these, in pixels and pixels per second, the animation ends.
const SETTLE_DISTANCE: f64 = 0.5;
const SETTLE_VELOCITY: f64 = 10.0;

/// A scroll speed setting as stored: a number, or anything else the
/// settings may hold, which the JavaScript runs through
/// `Number.parseFloat`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollSpeedValue<'a> {
    Number(f64),
    Text(&'a str),
    Other,
}

/// The speed as a percentage of the browser's default wheel distance,
/// clamped to the setting's range, with the default for anything
/// unusable.
pub fn normalize_scroll_speed(value: ScrollSpeedValue<'_>) -> f64 {
    let speed = match value {
        ScrollSpeedValue::Number(number) => number,
        ScrollSpeedValue::Text(text) => parse_float_prefix(text),
        ScrollSpeedValue::Other => f64::NAN,
    };
    if speed.is_finite() && speed > 0.0 {
        speed.clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED)
    } else {
        DEFAULT_SCROLL_SPEED
    }
}

/// JavaScript `Number.parseFloat`: leading space, an optional sign,
/// then a decimal or `Infinity`; `NaN` when nothing parses.
fn parse_float_prefix(text: &str) -> f64 {
    let text = text.trim_start_matches(|c: char| c.is_whitespace());
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest.starts_with("Infinity") {
        return sign * f64::INFINITY;
    }
    let mut taken = String::new();
    let mut seen_digit = false;
    let mut seen_dot = false;
    for c in rest.chars() {
        match c {
            '0'..='9' => {
                seen_digit = true;
                taken.push(c);
            }
            '.' if !seen_dot => {
                seen_dot = true;
                taken.push(c);
            }
            'e' | 'E' if seen_digit => {
                taken.push(c);
                // The exponent's sign and digits are taken below.
                let exponent: String = rest[taken.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || matches!(c, '+' | '-'))
                    .collect();
                let exponent = exponent.trim_end_matches(['+', '-']);
                if exponent.chars().any(|c| c.is_ascii_digit()) {
                    taken.push_str(exponent);
                } else {
                    taken.pop();
                }
                break;
            }
            _ => break,
        }
    }
    if seen_digit {
        sign * taken.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// A scroll axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollAxis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct AxisState {
    remaining: f64,
    velocity: f64,
    carry: f64,
}

/// Animates wheel scrolling of one element. It moves the element by
/// relative steps each frame, so scroll anchoring, which shifts the
/// offset when content above the viewport changes size, as in windowed
/// feeds, shifts the remaining scroll along with it. Chromium does not
/// adjust its smooth scrolls for that.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WheelAnimation {
    x: AxisState,
    y: AxisState,
}

impl WheelAnimation {
    pub fn new() -> Self {
        Self::default()
    }

    fn axis(&self, axis: ScrollAxis) -> &AxisState {
        match axis {
            ScrollAxis::X => &self.x,
            ScrollAxis::Y => &self.y,
        }
    }

    fn axis_mut(&mut self, axis: ScrollAxis) -> &mut AxisState {
        match axis {
            ScrollAxis::X => &mut self.x,
            ScrollAxis::Y => &mut self.y,
        }
    }

    pub fn stop(&mut self) {
        self.x = AxisState::default();
        self.y = AxisState::default();
    }

    pub fn remaining(&self, axis: ScrollAxis) -> f64 {
        self.axis(axis).remaining
    }

    pub fn is_active(&self, axis: ScrollAxis) -> bool {
        let state = self.axis(axis);
        state.remaining != 0.0 || state.velocity != 0.0
    }

    /// Moves the destination to `remaining` from the current offset.
    /// Returns whether the caller has to schedule a frame: it does when
    /// no frame is pending, which the caller tracks.
    pub fn set_remaining(&mut self, axis: ScrollAxis, remaining: f64) {
        let state = self.axis_mut(axis);
        state.remaining = remaining;
        // Like Firefox, keep the speed below what the spring could
        // build up from rest, which would overshoot the destination.
        let limit = SPRING_FREQUENCY * remaining.abs();
        state.velocity = state.velocity.clamp(-limit, limit);
    }

    /// One animation frame, `elapsed_seconds` after the last. The
    /// caller applies each axis distance to the element and reports
    /// how far the offset actually moved, since offsets snap to device
    /// pixels. Returns whether another frame is needed. A caller whose
    /// element left the document stops the animation instead, as the
    /// JavaScript does.
    pub fn step(
        &mut self,
        elapsed_seconds: f64,
        apply: &mut dyn FnMut(ScrollAxis, f64) -> f64,
    ) -> bool {
        let elapsed = elapsed_seconds.max(0.0);
        for axis in [ScrollAxis::X, ScrollAxis::Y] {
            let state = *self.axis(axis);
            if state.remaining == 0.0 && state.velocity == 0.0 {
                continue;
            }
            // The spring's closed form, for the displacement from the
            // destination.
            let displacement = -state.remaining;
            let slope = state.velocity + SPRING_FREQUENCY * displacement;
            let decay = (-SPRING_FREQUENCY * elapsed).exp();
            let mut next_remaining = -(displacement + slope * elapsed) * decay;
            let mut velocity =
                (slope - SPRING_FREQUENCY * (displacement + slope * elapsed)) * decay;
            if next_remaining.abs() < SETTLE_DISTANCE && velocity.abs() < SETTLE_VELOCITY {
                next_remaining = 0.0;
                velocity = 0.0;
            }
            // Scroll offsets snap to device pixels, so the rest
            // carries over.
            let distance = state.remaining - next_remaining + state.carry;
            let moved = apply(axis, distance);
            let state = self.axis_mut(axis);
            if distance.abs() >= 2.0 && moved == 0.0 {
                // A boundary, or something else holds the offset.
                *state = AxisState::default();
                continue;
            }
            state.remaining = next_remaining;
            state.velocity = velocity;
            state.carry = if next_remaining == 0.0 && velocity == 0.0 {
                0.0
            } else {
                distance - moved
            };
        }
        self.is_active(ScrollAxis::X) || self.is_active(ScrollAxis::Y)
    }
}

/// Uses the dominant wheel axis, matching how the app's other
/// wheel-controlled interfaces interpret diagonal touchpad gestures.
/// Shift turns a vertical wheel horizontal when it has no horizontal
/// delta of its own.
pub fn primary_wheel_movement(shift_key: bool, delta_x: f64, delta_y: f64) -> (ScrollAxis, f64) {
    let (delta_x, delta_y) = if shift_key && delta_x == 0.0 {
        (delta_y, 0.0)
    } else {
        (delta_x, delta_y)
    };
    if delta_x.abs() > delta_y.abs() {
        (ScrollAxis::X, delta_x)
    } else {
        (ScrollAxis::Y, delta_y)
    }
}

/// Whether the element's overscroll behavior contains wheel input on
/// the axis, from its computed `overscroll-behavior` value.
pub fn has_contained_overscroll(overscroll_behavior: &str) -> bool {
    matches!(overscroll_behavior, "contain" | "none")
}

/// Whether users can scroll the element along the axis, from its
/// computed overflow. While the root's overflow is visible, the page
/// uses the body's, which the caller passes as `body_overflow` when
/// the element is the scrolling element.
pub fn is_user_scrollable(overflow: &str, body_overflow: Option<&str>) -> bool {
    let overflow = if overflow == "visible" {
        body_overflow.unwrap_or(overflow)
    } else {
        overflow
    };
    !matches!(overflow, "hidden" | "clip")
}

pub fn can_move_scroll_target(target: f64, minimum: f64, maximum: f64, delta: f64) -> bool {
    maximum > minimum
        && if delta < 0.0 {
            target > minimum
        } else {
            target < maximum
        }
}

/// A wheel delta in CSS pixels. `delta_mode` is the event's: 0 pixels,
/// 1 lines, 2 pages. `line_height` is the element's computed value as
/// written, and `page_size` its size along the axis.
pub fn wheel_delta_in_pixels(
    delta_mode: u8,
    delta: f64,
    line_height: Option<&str>,
    page_size: f64,
) -> f64 {
    match delta_mode {
        1 => {
            let line_height = line_height.map_or(f64::NAN, parse_float_prefix);
            delta
                * if line_height.is_finite() {
                    line_height
                } else {
                    16.0
                }
        }
        2 => delta * page_size,
        _ => delta,
    }
}

/// Whether a keydown stops the animations: clicks and keys, such as
/// grabbing a scrollbar, a Scroll to Bottom button, or a link to
/// another page, take over from the wheel, like they stop native
/// smooth scrolls. Modifier keys alone do not.
pub fn key_stops_animations(key: &str) -> bool {
    !matches!(key, "Alt" | "Control" | "Meta" | "Shift")
}

/// What one wheel event asks of the caller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelDecision {
    /// Leave the event to the browser and parent handlers.
    Ignore,
    /// A native scroller between the target and the element takes the
    /// input; stop the animation and leave the event alone.
    StopAndIgnore,
    /// Cancel the event and do nothing else: at a contained boundary,
    /// parent handlers see it prevented and leave the page in place.
    PreventDefault,
    /// At a boundary an animation is heading to: parents may take the
    /// input, and if none does, the caller cancels the event so a
    /// native scroll does not compete with the animation.
    PendingBoundary,
    /// Cancel the event and scroll: animate toward `destination`, or
    /// move instantly by `destination - position` plus the axis carry
    /// when `smooth` is false.
    Scroll {
        axis: ScrollAxis,
        destination: f64,
        smooth: bool,
    },
}

/// The event and element values one wheel decision reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelInput<'a> {
    pub default_prevented: bool,
    pub cancelable: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub delta_x: f64,
    pub delta_y: f64,
    pub delta_mode: u8,
    /// The configured speed setting, before normalization.
    pub speed: ScrollSpeedValue<'a>,
    pub line_height: Option<&'a str>,
    /// The element's size along each axis, for page deltas.
    pub client_width: f64,
    pub client_height: f64,
    /// Whether a native scroller between the target and the element
    /// can still scroll that way, or contains its overscroll.
    pub native_scroller_between: bool,
    /// Whether users can scroll the element along the wheel's axis.
    pub user_scrollable: bool,
    /// The element's offset and scrollable range along the wheel's
    /// axis, and whether that axis runs right to left.
    pub position: f64,
    pub range: f64,
    pub is_rtl: bool,
    /// Whether the element contains its overscroll on the wheel's
    /// axis.
    pub contained_overscroll: bool,
    /// Whether smooth scrolling is on.
    pub smooth_scrolling: bool,
}

/// The handler's decision for one wheel event, given the animation's
/// current state. Applying a `Scroll` decision is the caller's part:
/// for a smooth one it clears the axis carry and calls
/// `set_remaining(axis, destination - position)`; for an instant one
/// it stops the animation, scrolls by the distance plus carry, and
/// keeps the sub-pixel rest as the new carry.
pub fn wheel_decision(input: &WheelInput<'_>, animation: &WheelAnimation) -> WheelDecision {
    // Chromium makes the rest of a wheel sequence uncancelable once it
    // has scrolled its start natively.
    if input.default_prevented || !input.cancelable || input.ctrl_key || input.meta_key {
        return WheelDecision::Ignore;
    }
    let speed = normalize_scroll_speed(input.speed);
    if speed == DEFAULT_SCROLL_SPEED {
        return WheelDecision::Ignore;
    }
    let (axis, delta) = primary_wheel_movement(input.shift_key, input.delta_x, input.delta_y);
    if delta == 0.0 {
        return WheelDecision::Ignore;
    }
    let page_size = match axis {
        ScrollAxis::X => input.client_width,
        ScrollAxis::Y => input.client_height,
    };
    let pixels = wheel_delta_in_pixels(input.delta_mode, delta, input.line_height, page_size);
    let pending = animation.is_active(axis);
    let smooth = pending || pixels.abs() >= MIN_ANIMATED_WHEEL_DELTA;
    if input.native_scroller_between {
        return WheelDecision::StopAndIgnore;
    }
    if !input.user_scrollable {
        // Scrolling from here would move a page or container that is
        // locked.
        return WheelDecision::Ignore;
    }
    // Right-to-left elements start at 0 and scroll to negative
    // offsets.
    let (minimum, maximum) = if input.is_rtl {
        (-input.range, 0.0)
    } else {
        (0.0, input.range)
    };
    let target = (input.position + animation.remaining(axis)).clamp(minimum, maximum);
    if !can_move_scroll_target(target, minimum, maximum, delta) {
        if input.contained_overscroll {
            return WheelDecision::PreventDefault;
        }
        if pending {
            return WheelDecision::PendingBoundary;
        }
        return WheelDecision::Ignore;
    }
    let destination = (target + pixels * speed / DEFAULT_SCROLL_SPEED).clamp(minimum, maximum);
    WheelDecision::Scroll {
        axis,
        destination,
        smooth: smooth && input.smooth_scrolling,
    }
}

/// The carry an instant scroll keeps: offsets snap to device pixels, so
/// slow speeds carry the rest of each instant scroll over to the next,
/// unless a boundary ate a whole pixel or more.
pub fn instant_scroll_carry(distance: f64, moved: f64) -> f64 {
    let rest = distance - moved;
    if rest.abs() < 1.0 {
        rest
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_normalize_and_clamp() {
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Number(200.0)),
            200.0
        );
        assert_eq!(normalize_scroll_speed(ScrollSpeedValue::Number(10.0)), 25.0);
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Number(1000.0)),
            300.0
        );
        assert_eq!(normalize_scroll_speed(ScrollSpeedValue::Number(25.0)), 25.0);
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Number(300.0)),
            300.0
        );
        for bad in [0.0, -50.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                normalize_scroll_speed(ScrollSpeedValue::Number(bad)),
                DEFAULT_SCROLL_SPEED,
                "{bad}"
            );
        }
        assert_eq!(normalize_scroll_speed(ScrollSpeedValue::Text("150")), 150.0);
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Text("150%")),
            150.0
        );
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Text("  2e2")),
            200.0
        );
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Text("fast")),
            DEFAULT_SCROLL_SPEED
        );
        assert_eq!(
            normalize_scroll_speed(ScrollSpeedValue::Other),
            DEFAULT_SCROLL_SPEED
        );
    }

    #[test]
    fn primary_movement_picks_the_dominant_axis() {
        assert_eq!(
            primary_wheel_movement(false, 30.0, 10.0),
            (ScrollAxis::X, 30.0)
        );
        assert_eq!(
            primary_wheel_movement(false, 10.0, 30.0),
            (ScrollAxis::Y, 30.0)
        );
        // A tie goes vertical, and shift turns the wheel horizontal.
        assert_eq!(
            primary_wheel_movement(false, 10.0, -10.0),
            (ScrollAxis::Y, -10.0)
        );
        assert_eq!(
            primary_wheel_movement(true, 0.0, 30.0),
            (ScrollAxis::X, 30.0)
        );
        assert_eq!(
            primary_wheel_movement(true, 5.0, 30.0),
            (ScrollAxis::Y, 30.0)
        );
    }

    #[test]
    fn deltas_convert_to_pixels() {
        assert_eq!(wheel_delta_in_pixels(0, 120.0, None, 800.0), 120.0);
        assert_eq!(wheel_delta_in_pixels(1, 3.0, Some("20px"), 800.0), 60.0);
        assert_eq!(wheel_delta_in_pixels(1, 3.0, Some("normal"), 800.0), 48.0);
        assert_eq!(wheel_delta_in_pixels(1, 3.0, None, 800.0), 48.0);
        assert_eq!(wheel_delta_in_pixels(2, 1.0, None, 800.0), 800.0);
        assert_eq!(wheel_delta_in_pixels(2, -0.5, None, 800.0), -400.0);
    }

    #[test]
    fn scrollable_and_contained_values() {
        assert!(has_contained_overscroll("contain"));
        assert!(has_contained_overscroll("none"));
        assert!(!has_contained_overscroll("auto"));
        assert!(is_user_scrollable("auto", None));
        assert!(is_user_scrollable("visible", None));
        assert!(!is_user_scrollable("hidden", None));
        assert!(!is_user_scrollable("clip", None));
        // The root takes the body's overflow while its own is visible.
        assert!(!is_user_scrollable("visible", Some("hidden")));
        assert!(!is_user_scrollable("hidden", Some("auto")));
        assert!(can_move_scroll_target(50.0, 0.0, 100.0, 10.0));
        assert!(!can_move_scroll_target(100.0, 0.0, 100.0, 10.0));
        assert!(can_move_scroll_target(100.0, 0.0, 100.0, -10.0));
        assert!(!can_move_scroll_target(0.0, 0.0, 0.0, 10.0));
        for key in ["Alt", "Control", "Meta", "Shift"] {
            assert!(!key_stops_animations(key), "{key}");
        }
        assert!(key_stops_animations("a"));
        assert!(key_stops_animations(" "));
    }

    fn settle(animation: &mut WheelAnimation, offset: &mut f64, range: f64) -> usize {
        let mut frames = 0;
        loop {
            frames += 1;
            assert!(frames < 200, "the animation ends");
            let mut apply = |axis: ScrollAxis, distance: f64| {
                assert_eq!(axis, ScrollAxis::Y);
                let before = *offset;
                *offset = (*offset + distance).round().clamp(0.0, range);
                *offset - before
            };
            if !animation.step(0.016, &mut apply) {
                return frames;
            }
        }
    }

    #[test]
    fn the_spring_glides_to_its_destination() {
        let mut animation = WheelAnimation::new();
        let mut offset = 0.0;
        animation.set_remaining(ScrollAxis::Y, 240.0);
        assert!(animation.is_active(ScrollAxis::Y));
        assert_eq!(animation.remaining(ScrollAxis::Y), 240.0);
        let frames = settle(&mut animation, &mut offset, 900.0);
        assert!(frames > 5, "notches animate over several frames");
        assert_eq!(offset, 240.0);
        assert!(!animation.is_active(ScrollAxis::Y));
    }

    #[test]
    fn a_boundary_stops_the_animation() {
        let mut animation = WheelAnimation::new();
        let mut offset = 90.0;
        animation.set_remaining(ScrollAxis::Y, 240.0);
        settle(&mut animation, &mut offset, 100.0);
        assert_eq!(offset, 100.0);
        assert!(!animation.is_active(ScrollAxis::Y));
    }

    #[test]
    fn stopping_and_velocity_limits() {
        let mut animation = WheelAnimation::new();
        animation.set_remaining(ScrollAxis::X, 100.0);
        animation.set_remaining(ScrollAxis::Y, -100.0);
        animation.stop();
        assert!(!animation.is_active(ScrollAxis::X));
        assert_eq!(animation.remaining(ScrollAxis::Y), 0.0);
        // Reversing keeps the speed the spring could build from rest.
        let mut animation = WheelAnimation::new();
        let mut offset = 0.0;
        animation.set_remaining(ScrollAxis::Y, 500.0);
        for _ in 0..5 {
            let mut apply = |_: ScrollAxis, distance: f64| {
                let before = offset;
                offset = (offset + distance).round();
                offset - before
            };
            animation.step(0.016, &mut apply);
        }
        animation.set_remaining(ScrollAxis::Y, 10.0);
        settle(&mut animation, &mut offset, 900.0);
        assert!(
            offset <= 510.0,
            "no overshoot past the destination: {offset}"
        );
    }

    fn input<'a>() -> WheelInput<'a> {
        WheelInput {
            default_prevented: false,
            cancelable: true,
            ctrl_key: false,
            meta_key: false,
            shift_key: false,
            delta_x: 0.0,
            delta_y: 120.0,
            delta_mode: 0,
            speed: ScrollSpeedValue::Number(200.0),
            line_height: None,
            client_width: 100.0,
            client_height: 100.0,
            native_scroller_between: false,
            user_scrollable: true,
            position: 0.0,
            range: 900.0,
            is_rtl: false,
            contained_overscroll: false,
            smooth_scrolling: true,
        }
    }

    #[test]
    fn decisions_for_ordinary_wheels() {
        let animation = WheelAnimation::new();
        // A notch at double speed animates 240 pixels.
        assert_eq!(
            wheel_decision(&input(), &animation),
            WheelDecision::Scroll {
                axis: ScrollAxis::Y,
                destination: 240.0,
                smooth: true,
            }
        );
        // A touchpad delta moves instantly.
        let mut touchpad = input();
        touchpad.delta_y = 8.0;
        assert_eq!(
            wheel_decision(&touchpad, &animation),
            WheelDecision::Scroll {
                axis: ScrollAxis::Y,
                destination: 16.0,
                smooth: false,
            }
        );
        // With smooth scrolling off, notches move instantly too.
        let mut instant = input();
        instant.smooth_scrolling = false;
        assert_eq!(
            wheel_decision(&instant, &animation),
            WheelDecision::Scroll {
                axis: ScrollAxis::Y,
                destination: 240.0,
                smooth: false,
            }
        );
        // A running animation makes even small deltas smooth, and the
        // destination builds on where it is heading.
        let mut running = WheelAnimation::new();
        running.set_remaining(ScrollAxis::Y, 240.0);
        assert_eq!(
            wheel_decision(&touchpad, &running),
            WheelDecision::Scroll {
                axis: ScrollAxis::Y,
                destination: 256.0,
                smooth: true,
            }
        );
    }

    #[test]
    fn decisions_that_leave_the_event_alone() {
        let animation = WheelAnimation::new();
        let mut cases = Vec::new();
        let mut case = input();
        case.default_prevented = true;
        cases.push(case);
        let mut case = input();
        case.cancelable = false;
        cases.push(case);
        let mut case = input();
        case.ctrl_key = true;
        cases.push(case);
        let mut case = input();
        case.meta_key = true;
        cases.push(case);
        // The default speed leaves native scrolling in charge.
        let mut case = input();
        case.speed = ScrollSpeedValue::Number(100.0);
        cases.push(case);
        let mut case = input();
        case.delta_y = 0.0;
        cases.push(case);
        let mut case = input();
        case.user_scrollable = false;
        cases.push(case);
        // A settled boundary leaves the input to parents.
        let mut case = input();
        case.position = 900.0;
        cases.push(case);
        for case in cases {
            assert_eq!(wheel_decision(&case, &animation), WheelDecision::Ignore);
        }
        let mut native = input();
        native.native_scroller_between = true;
        assert_eq!(
            wheel_decision(&native, &animation),
            WheelDecision::StopAndIgnore
        );
    }

    #[test]
    fn boundary_decisions() {
        let mut running = WheelAnimation::new();
        running.set_remaining(ScrollAxis::Y, 100.0);
        let mut at_end = input();
        at_end.range = 100.0;
        // Heading to the boundary: parents may take it, else cancel.
        assert_eq!(
            wheel_decision(&at_end, &running),
            WheelDecision::PendingBoundary
        );
        // Contained overscroll cancels outright, animation or not.
        at_end.contained_overscroll = true;
        assert_eq!(
            wheel_decision(&at_end, &running),
            WheelDecision::PreventDefault
        );
        assert_eq!(
            wheel_decision(&at_end, &WheelAnimation::new()),
            WheelDecision::Scroll {
                axis: ScrollAxis::Y,
                destination: 100.0,
                smooth: true,
            }
        );
    }

    #[test]
    fn right_to_left_decisions() {
        let animation = WheelAnimation::new();
        let mut rtl = input();
        rtl.is_rtl = true;
        rtl.range = 400.0;
        rtl.position = -200.0;
        rtl.delta_x = 60.0;
        rtl.delta_y = 0.0;
        assert_eq!(
            wheel_decision(&rtl, &animation),
            WheelDecision::Scroll {
                axis: ScrollAxis::X,
                destination: -80.0,
                smooth: true,
            }
        );
        rtl.delta_x = -60.0;
        assert_eq!(
            wheel_decision(&rtl, &animation),
            WheelDecision::Scroll {
                axis: ScrollAxis::X,
                destination: -320.0,
                smooth: true,
            }
        );
        // The start is a boundary for forward input.
        rtl.position = 0.0;
        rtl.delta_x = 60.0;
        assert_eq!(wheel_decision(&rtl, &animation), WheelDecision::Ignore);
        rtl.delta_x = -60.0;
        assert_eq!(
            wheel_decision(&rtl, &animation),
            WheelDecision::Scroll {
                axis: ScrollAxis::X,
                destination: -120.0,
                smooth: true,
            }
        );
    }

    #[test]
    fn instant_carry_keeps_sub_pixel_rests() {
        assert_eq!(instant_scroll_carry(0.25, 0.0), 0.25);
        assert_eq!(instant_scroll_carry(16.5, 17.0), -0.5);
        assert_eq!(instant_scroll_carry(10.0, 0.0), 0.0);
        assert_eq!(instant_scroll_carry(10.0, 9.0), 0.0);
    }
}
