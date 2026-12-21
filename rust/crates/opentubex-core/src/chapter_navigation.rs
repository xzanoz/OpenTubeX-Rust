//! Port of `src/renderer/helpers/player/chapterNavigation.js` and
//! `src/renderer/helpers/player/twoFingerTap.js` (both covered by
//! `tests/unit/chapter-navigation.test.mjs`).

/// Restarting a chapter this early goes to the previous one instead, so a
/// repeated restart steps back through the chapters.
pub const CHAPTER_RESTART_THRESHOLD_SECONDS: f64 = 3.0;
/// A seek to a chapter start can land a rounding error before it.
const CHAPTER_START_TOLERANCE_SECONDS: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChapterAction {
    Next,
    Previous,
    /// Returns to the start of the current chapter, or the previous one
    /// near its start.
    Restart,
}

/// Finds the chapter to seek to from the playback time rather than the
/// chapter index the page reports, which only catches up after the next
/// time update. `chapters` holds the start seconds, sorted by start.
/// Returns the index of the chapter to seek to.
pub fn get_chapter_navigation_target(
    chapters: &[f64],
    current_time: f64,
    action: ChapterAction,
) -> Option<usize> {
    let index = chapters
        .iter()
        .rposition(|&start| start <= current_time + CHAPTER_START_TOLERANCE_SECONDS);

    if action == ChapterAction::Next {
        return match index {
            Some(index) if index + 1 < chapters.len() => Some(index + 1),
            // Before the first chapter starts, next goes to it.
            None if !chapters.is_empty() => Some(0),
            _ => None,
        };
    }
    let index = index?;
    if action == ChapterAction::Previous {
        return index.checked_sub(1);
    }
    if index > 0 && current_time - chapters[index] < CHAPTER_RESTART_THRESHOLD_SECONDS {
        Some(index - 1)
    } else {
        Some(index)
    }
}

/// A finger that travels further than this belongs to a pinch or a drag.
/// Video zoom waits for the same distance before a pinch starts zooming.
pub const TWO_FINGER_TAP_SLOP: f64 = 12.0;
/// From the first finger down to the last finger up.
pub const TWO_FINGER_TAP_MAX_DURATION: f64 = 450.0;
/// From the last finger up of one tap to the first finger down of the next.
pub const TWO_FINGER_DOUBLE_TAP_GAP: f64 = 350.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwoFingerTapTouch {
    pub start_x: f64,
    pub start_y: f64,
    pub max_distance: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwoFingerTapPoint {
    pub x: f64,
    pub y: f64,
}

/// The centroid where the fingers landed, or `None` when the gesture was
/// not a two-finger tap. `touches` is every finger of the gesture and
/// `duration` runs from the first finger down to the last finger up.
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviousTap {
    pub direction: i32,
    pub end_time: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub direction: i32,
    pub start_time: f64,
}

pub fn is_two_finger_double_tap(previous: Option<PreviousTap>, tap: Tap) -> bool {
    previous.is_some_and(|previous| {
        tap.direction != 0
            && previous.direction == tap.direction
            && tap.start_time - previous.end_time <= TWO_FINGER_DOUBLE_TAP_GAP
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAPTERS: [f64; 3] = [0.0, 60.0, 120.0];

    #[test]
    fn next_and_previous_follow_playback_time_and_stop_at_the_ends() {
        use ChapterAction::*;
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 70.0, Next),
            Some(2)
        );
        assert_eq!(get_chapter_navigation_target(&CHAPTERS, 130.0, Next), None);
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 70.0, Previous),
            Some(0)
        );
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 10.0, Previous),
            None
        );
        assert_eq!(get_chapter_navigation_target(&[], 0.0, Next), None);
        // A seek to a chapter start can report a time just before it.
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 59.999999, Next),
            Some(2)
        );
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 59.96, Next),
            Some(1)
        );
        // Before the first chapter starts, next goes to it.
        assert_eq!(get_chapter_navigation_target(&[5.0], 1.0, Next), Some(0));
        assert_eq!(get_chapter_navigation_target(&[5.0], 1.0, Restart), None);
    }

    #[test]
    fn restart_returns_to_current_chapter_or_previous_near_its_start() {
        use ChapterAction::Restart;
        assert_eq!(
            get_chapter_navigation_target(
                &CHAPTERS,
                60.0 + CHAPTER_RESTART_THRESHOLD_SECONDS,
                Restart
            ),
            Some(1)
        );
        assert_eq!(
            get_chapter_navigation_target(
                &CHAPTERS,
                60.0 + CHAPTER_RESTART_THRESHOLD_SECONDS - 0.01,
                Restart
            ),
            Some(0)
        );
        // A restart lands exactly on the start, so repeating it steps back.
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 60.0, Restart),
            Some(0)
        );
        assert_eq!(
            get_chapter_navigation_target(&CHAPTERS, 1.0, Restart),
            Some(0)
        );
    }

    #[test]
    fn two_touches_within_the_slop_lifting_quickly_are_a_tap_at_their_centroid() {
        let touch = |start_x, max_distance| TwoFingerTapTouch {
            start_x,
            start_y: 100.0,
            max_distance,
        };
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

    #[test]
    fn a_double_tap_needs_a_second_tap_on_the_same_side_soon_after_the_first() {
        let previous = |direction, end_time| {
            Some(PreviousTap {
                direction,
                end_time,
            })
        };
        let tap = |direction, start_time| Tap {
            direction,
            start_time,
        };
        assert!(is_two_finger_double_tap(previous(1, 100.0), tap(1, 450.0)));
        assert!(!is_two_finger_double_tap(previous(1, 100.0), tap(1, 451.0)));
        assert!(!is_two_finger_double_tap(
            previous(1, 100.0),
            tap(-1, 200.0)
        ));
        assert!(!is_two_finger_double_tap(previous(0, 100.0), tap(0, 200.0)));
        assert!(!is_two_finger_double_tap(None, tap(1, 200.0)));
    }
}
