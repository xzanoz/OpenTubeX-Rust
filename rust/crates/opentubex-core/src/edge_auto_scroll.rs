//! Edge auto-scroll for drags, ported from
//! `src/renderer/helpers/edgeAutoScroll.js`.
//!
//! The animation-frame scheduling stays with the caller: [`EdgeAutoScroll`]
//! is the state machine behind it. `start` reports whether a frame should
//! be scheduled, and `step` reports whether the next frame should be.
//! The unit tests mirror the drag cases in
//! `tests/unit/tab-drag-performance.test.mjs`.

/// How close to a scroller's edge, in CSS pixels, a dragged item starts
/// scrolling it.
pub const AUTO_SCROLL_EDGE: f64 = 48.0;

/// `Math.min`, which propagates `NaN` where `f64::min` drops it.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// `Math.max`, which propagates `NaN` where `f64::max` drops it.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// How fast a drag scrolls toward one end of a scroller: from -1 toward the
/// start to 1 toward the end, growing as the pointer nears or passes that
/// edge, and 0 between the edge zones.
pub fn edge_scroll_speed(pointer: f64, start: f64, end: f64, edge: f64) -> f64 {
    if pointer < start + edge {
        -js_min(1.0, (start + edge - pointer) / edge)
    } else {
        js_max(0.0, js_min(1.0, (pointer - end + edge) / edge))
    }
}

/// Scrolls once per frame while a drag holds the pointer in an edge zone,
/// by `speed * pixels_per_ms` for each millisecond of the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeAutoScroll {
    pixels_per_ms: f64,
    max_frame_ms: f64,
    keep_running: bool,
    running: bool,
    previous_time: f64,
}

impl Default for EdgeAutoScroll {
    fn default() -> Self {
        Self::new(0.6, 32.0, false)
    }
}

impl EdgeAutoScroll {
    /// `pixels_per_ms` is the speed at full tilt, `max_frame_ms` limits the
    /// jump after a stalled frame, and `keep_running` runs every frame
    /// until stopped, even at speed 0, for callers that also update the
    /// drag from it. Otherwise a frame at speed 0 stops it, and the next
    /// pointer move starts it again.
    pub fn new(pixels_per_ms: f64, max_frame_ms: f64, keep_running: bool) -> Self {
        Self {
            pixels_per_ms,
            max_frame_ms,
            keep_running,
            running: false,
            previous_time: 0.0,
        }
    }

    /// Call on every pointer move, with the current time. Returns whether
    /// the caller should schedule a frame; it only schedules, the frame
    /// reads the speed, so pointer events read no layout.
    pub fn start(&mut self, now: f64) -> bool {
        if self.running {
            return false;
        }
        self.previous_time = now;
        self.running = true;
        true
    }

    /// One frame at `time`. Calls `scroll_by` with the distance for this
    /// frame unless the speed is 0 and this does not keep running, which
    /// stops it. Returns whether the caller should schedule the next frame.
    pub fn step(&mut self, time: f64, speed: f64, scroll_by: impl FnOnce(f64)) -> bool {
        if speed == 0.0 && !self.keep_running {
            self.running = false;
            return false;
        }
        let elapsed = js_max(0.0, js_min(time - self.previous_time, self.max_frame_ms));
        self.previous_time = time;
        scroll_by(speed * self.pixels_per_ms * elapsed);
        true
    }

    /// Cancels the pending frame, if any.
    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_grows_through_the_edge_zones_and_caps_at_the_ends() {
        // Scroller from 100 to 500 with 48px edge zones.
        assert_eq!(
            edge_scroll_speed(300.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            0.0
        );
        assert_eq!(
            edge_scroll_speed(148.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            0.0
        );
        assert_eq!(
            edge_scroll_speed(124.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            -0.5
        );
        assert_eq!(
            edge_scroll_speed(100.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            -1.0
        );
        assert_eq!(edge_scroll_speed(0.0, 100.0, 500.0, AUTO_SCROLL_EDGE), -1.0);
        assert_eq!(
            edge_scroll_speed(452.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            0.0
        );
        assert_eq!(
            edge_scroll_speed(476.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            0.5
        );
        assert_eq!(
            edge_scroll_speed(500.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            1.0
        );
        assert_eq!(
            edge_scroll_speed(900.0, 100.0, 500.0, AUTO_SCROLL_EDGE),
            1.0
        );
        assert!(edge_scroll_speed(f64::NAN, 100.0, 500.0, AUTO_SCROLL_EDGE).is_nan());
    }

    #[test]
    fn frames_scroll_by_speed_and_elapsed_time_capped_at_max_frame() {
        let mut scroll = EdgeAutoScroll::default();
        let mut distances = Vec::new();
        assert!(scroll.start(1000.0));
        // A second pointer move does not schedule another frame.
        assert!(!scroll.start(1008.0));
        assert!(scroll.step(1016.0, 1.0, |d| distances.push(d)));
        // A stalled frame jumps by at most max_frame_ms worth.
        assert!(scroll.step(2000.0, -0.5, |d| distances.push(d)));
        assert_eq!(distances, [0.6 * 16.0, -0.5 * 0.6 * 32.0]);
        // Time going backwards scrolls nowhere but keeps running.
        assert!(scroll.step(1990.0, 1.0, |d| distances.push(d)));
        assert_eq!(distances[2], 0.0);
    }

    #[test]
    fn a_frame_at_speed_zero_stops_it_unless_it_keeps_running() {
        let mut scroll = EdgeAutoScroll::default();
        assert!(scroll.start(0.0));
        assert!(!scroll.step(16.0, 0.0, |_| panic!("must not scroll")));
        assert!(!scroll.is_running());
        // The next pointer move starts it again.
        assert!(scroll.start(32.0));

        let mut kept = EdgeAutoScroll::new(0.6, 32.0, true);
        assert!(kept.start(0.0));
        let mut distances = Vec::new();
        assert!(kept.step(16.0, 0.0, |d| distances.push(d)));
        assert_eq!(distances, [0.0]);
        kept.stop();
        assert!(!kept.is_running());
        assert!(kept.start(32.0));
    }
}
