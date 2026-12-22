//! Port of `src/renderer/helpers/player/twoFingerTap.js`, with the
//! JavaScript unit tests in `tests/unit/chapter-navigation.test.mjs`
//! mirrored below.
//!
//! The caller owns touch tracking: it reports every finger of the
//! gesture, how far each traveled, the gesture duration, and the
//! direction and times of successive taps. Numbers stay `f64`, as in
//! the source, so `NaN` comparisons behave the same way.

/// A finger that travels further than this belongs to a pinch or a
/// drag. Video zoom waits for the same distance before a pinch starts
/// zooming.
pub const TWO_FINGER_TAP_SLOP: f64 = 12.0;
/// From the first finger down to the last finger up.
pub const TWO_FINGER_TAP_MAX_DURATION: f64 = 450.0;
/// From the last finger up of one tap to the first finger down of the
/// next.
pub const TWO_FINGER_DOUBLE_TAP_GAP: f64 = 350.0;

/// One finger of a gesture: where it landed and the furthest it
/// traveled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoFingerTapTouch {
    pub start_x: f64,
    pub start_y: f64,
    pub max_distance: f64,
}

/// The centroid where the fingers of a tap landed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoFingerTapPoint {
    pub x: f64,
    pub y: f64,
}

/// A finished tap, for double-tap detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviousTwoFingerTap {
    pub direction: f64,
    pub end_time: f64,
}

/// A tap that just started, for double-tap detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoFingerTapStart {
    pub direction: f64,
    pub start_time: f64,
}

/// The centroid where the fingers landed, or `None` when the gesture
/// was not a two-finger tap. `duration` runs from the first finger
/// down to the last finger up.
pub fn get_two_finger_tap_point(
    touches: &[TwoFingerTapTouch],
    duration: f64,
) -> Option<TwoFingerTapPoint> {
    if touches.len() != 2 || !(0.0..=TWO_FINGER_TAP_MAX_DURATION).contains(&duration) {
        return None;
    }
    if touches
        .iter()
        .any(|touch| touch.max_distance > TWO_FINGER_TAP_SLOP)
    {
        return None;
    }
    Some(TwoFingerTapPoint {
        x: (touches[0].start_x + touches[1].start_x) / 2.0,
        y: (touches[0].start_y + touches[1].start_y) / 2.0,
    })
}

/// Whether `tap` is the second half of a double tap after `previous`:
/// same nonzero direction, starting soon after the previous tap ended.
pub fn is_two_finger_double_tap(
    previous: Option<PreviousTwoFingerTap>,
    tap: TwoFingerTapStart,
) -> bool {
    match previous {
        Some(previous) => {
            tap.direction != 0.0
                && previous.direction == tap.direction
                && tap.start_time - previous.end_time <= TWO_FINGER_DOUBLE_TAP_GAP
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(start_x: f64, max_distance: f64) -> TwoFingerTapTouch {
        TwoFingerTapTouch {
            start_x,
            start_y: 100.0,
            max_distance,
        }
    }

    // Mirrors the JavaScript test "two touches that stay within the
    // slop and lift quickly are a tap at their centroid".
    #[test]
    fn two_touches_within_the_slop_are_a_tap_at_their_centroid() {
        assert_eq!(
            get_two_finger_tap_point(
                &[touch(300.0, 0.0), touch(360.0, TWO_FINGER_TAP_SLOP)],
                200.0
            ),
            Some(TwoFingerTapPoint { x: 330.0, y: 100.0 })
        );
        assert_eq!(
            get_two_finger_tap_point(
                &[touch(300.0, 0.0), touch(360.0, TWO_FINGER_TAP_SLOP + 0.5)],
                200.0
            ),
            None
        );
        assert_eq!(
            get_two_finger_tap_point(&[touch(300.0, 0.0), touch(360.0, 0.0)], 451.0),
            None
        );
        assert_eq!(get_two_finger_tap_point(&[touch(300.0, 0.0)], 100.0), None);
        assert_eq!(
            get_two_finger_tap_point(
                &[touch(300.0, 0.0), touch(330.0, 0.0), touch(360.0, 0.0)],
                100.0
            ),
            None
        );
    }

    // Mirrors the JavaScript test "a double tap needs a second tap on
    // the same side soon after the first".
    #[test]
    fn a_double_tap_needs_a_second_tap_on_the_same_side_soon_after() {
        let previous = |direction: f64| {
            Some(PreviousTwoFingerTap {
                direction,
                end_time: 100.0,
            })
        };
        let tap = |direction: f64, start_time: f64| TwoFingerTapStart {
            direction,
            start_time,
        };
        assert!(is_two_finger_double_tap(previous(1.0), tap(1.0, 450.0)));
        assert!(!is_two_finger_double_tap(previous(1.0), tap(1.0, 451.0)));
        assert!(!is_two_finger_double_tap(previous(1.0), tap(-1.0, 200.0)));
        assert!(!is_two_finger_double_tap(previous(0.0), tap(0.0, 200.0)));
        assert!(!is_two_finger_double_tap(None, tap(1.0, 200.0)));
    }

    #[test]
    fn source_branches_the_javascript_tests_do_not_cover() {
        // Negative and NaN durations are not taps; the bounds are.
        assert_eq!(
            get_two_finger_tap_point(&[touch(0.0, 0.0), touch(10.0, 0.0)], -1.0),
            None
        );
        assert_eq!(
            get_two_finger_tap_point(&[touch(0.0, 0.0), touch(10.0, 0.0)], f64::NAN),
            None
        );
        assert!(get_two_finger_tap_point(&[touch(0.0, 0.0), touch(10.0, 0.0)], 0.0).is_some());
        assert!(get_two_finger_tap_point(
            &[touch(0.0, 0.0), touch(10.0, 0.0)],
            TWO_FINGER_TAP_MAX_DURATION
        )
        .is_some());
        // A NaN distance never exceeds the slop, as in the source.
        assert!(
            get_two_finger_tap_point(&[touch(0.0, f64::NAN), touch(10.0, 0.0)], 100.0).is_some()
        );
        // A tap starting before the previous ended still counts: the
        // source only bounds the gap from above.
        assert!(is_two_finger_double_tap(
            Some(PreviousTwoFingerTap {
                direction: 1.0,
                end_time: 100.0
            }),
            TwoFingerTapStart {
                direction: 1.0,
                start_time: 50.0
            }
        ));
    }
}
