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

/// A longer hold at the edge speeds up from this many milliseconds on,
/// over this many more (`HOLD_BOOST_DELAY`/`HOLD_BOOST_RAMP` upstream).
pub const HOLD_BOOST_DELAY_MS: f64 = 500.0;
pub const HOLD_BOOST_RAMP_MS: f64 = 2000.0;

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
    hold_boost: f64,
    max_frame_ms: f64,
    keep_running: bool,
    running: bool,
    previous_time: f64,
    held_ms: f64,
    direction: i8,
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
        Self::with_hold_boost(pixels_per_ms, 0.0, max_frame_ms, keep_running)
    }

    /// `hold_boost` is how much faster a long hold at full speed gets,
    /// as a multiple of `pixels_per_ms`. Slower speeds gain less, so
    /// moving away from the edge regains control.
    pub fn with_hold_boost(
        pixels_per_ms: f64,
        hold_boost: f64,
        max_frame_ms: f64,
        keep_running: bool,
    ) -> Self {
        Self {
            pixels_per_ms,
            hold_boost,
            max_frame_ms,
            keep_running,
            running: false,
            previous_time: 0.0,
            held_ms: 0.0,
            direction: 0,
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
        // Leaving the edge, or reversing, restarts the hold: the boost
        // only rewards holding one direction.
        let direction = if speed > 0.0 {
            1
        } else if speed < 0.0 {
            -1
        } else {
            0
        };
        if direction != self.direction {
            self.direction = direction;
            self.held_ms = 0.0;
        }
        if speed == 0.0 && !self.keep_running {
            self.running = false;
            return false;
        }
        let elapsed = js_max(0.0, js_min(time - self.previous_time, self.max_frame_ms));
        self.previous_time = time;
        self.held_ms += elapsed;
        scroll_by(
            speed
                * hold_boost_multiplier(speed, self.held_ms, self.hold_boost)
                * self.pixels_per_ms
                * elapsed,
        );
        true
    }

    /// How long the current direction has been held, for tests and
    /// callers that mirror the boost elsewhere.
    pub fn held_ms(&self) -> f64 {
        self.held_ms
    }

    /// Cancels the pending frame, if any.
    pub fn stop(&mut self) {
        self.running = false;
        self.held_ms = 0.0;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

/// The hold-boost multiplier for one frame: 1 until the hold passes
/// [`HOLD_BOOST_DELAY_MS`], then ramping over [`HOLD_BOOST_RAMP_MS`]
/// to `1 + hold_boost` at full speed, proportionally less slower.
pub fn hold_boost_multiplier(speed: f64, held_ms: f64, hold_boost: f64) -> f64 {
    let boost = hold_boost
        * js_max(
            0.0,
            js_min(1.0, (held_ms - HOLD_BOOST_DELAY_MS) / HOLD_BOOST_RAMP_MS),
        );
    1.0 + speed.abs() * boost
}

/// The header, a top tab bar, a page toolbar and a pinned player can
/// stack (`MAX_STACKED_BARS` in `pinnedBars.js`).
pub const MAX_STACKED_BARS: usize = 4;

/// Which window edge pinned bars stack against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinnedSide {
    Top,
    Bottom,
}

/// Where to probe for the next stacked bar: just inside the edge the
/// previous bar reached, so fractional UI scales that end a bar
/// inside a pixel still find the next one.
pub fn pinned_probe_y(edge: f64, side: PinnedSide) -> f64 {
    match side {
        PinnedSide::Top => edge + 1.0,
        PinnedSide::Bottom => edge - 1.0,
    }
}

/// Which ancestor of the probed element is the pinned bar: the first
/// sticky or fixed one that does not contain the content. Each entry
/// is `(contains_content, position)`, innermost first.
pub fn pinned_bar_index(ancestors: &[(bool, &str)]) -> Option<usize> {
    for (index, &(contains_content, position)) in ancestors.iter().enumerate() {
        if contains_content {
            return None;
        }
        if position == "sticky" || position == "fixed" {
            return Some(index);
        }
    }
    None
}

/// How far the bars stacked at one window edge reach over the
/// content: the inner edge of the last bar found. `bar_edges` holds
/// each probed bar's inner edge in probe order (`rect.bottom` at the
/// top, `rect.top` at the bottom), `None` where a probe found no
/// bar, which ends the stack. At most [`MAX_STACKED_BARS`] count,
/// so a header covering the top edge zone moves the zone below it
/// instead of swallowing the drag.
pub fn pinned_bars_edge(side: PinnedSide, viewport_height: f64, bar_edges: &[Option<f64>]) -> f64 {
    let mut edge = match side {
        PinnedSide::Top => 0.0,
        PinnedSide::Bottom => viewport_height,
    };
    for bar_edge in bar_edges.iter().take(MAX_STACKED_BARS) {
        match bar_edge {
            Some(inner) => edge = *inner,
            None => break,
        }
    }
    edge
}

/// One scroller around the dragged list, innermost first in the
/// caller's list. The document scroller is the outermost and has no
/// rect of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollerRect {
    pub top: f64,
    pub bottom: f64,
    pub is_document: bool,
}

/// What shows of one scroller: its visible span after the pinned
/// bars and the scrollers around it cover the rest, plus how much of
/// it is hidden at each end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollerArea {
    pub top: f64,
    pub bottom: f64,
    pub hidden_start: f64,
    pub hidden_end: f64,
}

/// `visibleAreas` in `useGridReorder.js`: `uncovered` is the span
/// between the pinned bars, and each scroller narrows it for the
/// ones inside it. Input and output are innermost first.
pub fn visible_areas(
    uncovered_top: f64,
    uncovered_bottom: f64,
    scrollers: &[ScrollerRect],
) -> Vec<ScrollerArea> {
    let (mut top, mut bottom) = (uncovered_top, uncovered_bottom);
    let mut areas: Vec<ScrollerArea> = scrollers
        .iter()
        .rev()
        .map(|scroller| {
            if scroller.is_document {
                return ScrollerArea {
                    top,
                    bottom,
                    hidden_start: 0.0,
                    hidden_end: 0.0,
                };
            }
            let area = ScrollerArea {
                top: js_max(top, scroller.top),
                bottom: js_min(bottom, scroller.bottom),
                hidden_start: top - scroller.top,
                hidden_end: scroller.bottom - bottom,
            };
            top = area.top;
            bottom = area.bottom;
            area
        })
        .collect();
    areas.reverse();
    areas
}

/// One scroller's scroll state, as `findScroll` reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollState {
    pub scroll_top: f64,
    pub scroll_height: f64,
    pub client_height: f64,
}

/// `findScroll`: the list scrolls first; once it reaches its end,
/// the scroller around it reveals the part still hidden, but only
/// by the hidden amount. Returns the scroller index (innermost
/// first, matching `areas`) and the distance limit for one frame,
/// or `None` when nothing can reveal more. Less than a pixel
/// hidden, as fractional UI scales leave, reveals nothing.
pub fn find_scroll(
    areas: &[ScrollerArea],
    states: &[ScrollState],
    speed: f64,
) -> Option<(usize, f64)> {
    let mut limit = f64::INFINITY;
    for (index, (area, state)) in areas.iter().zip(states).enumerate() {
        let can_scroll = if speed < 0.0 {
            state.scroll_top > 0.0
        } else {
            state.scroll_top + state.client_height < state.scroll_height - 1.0
        };
        if can_scroll {
            return Some((index, limit));
        }
        limit = if speed < 0.0 {
            area.hidden_start
        } else {
            area.hidden_end
        };
        if limit <= 1.0 {
            return None;
        }
    }
    None
}

/// One frame's distance, held to the reveal limit [`find_scroll`]
/// returned.
pub fn clamp_scroll_distance(distance: f64, limit: f64) -> f64 {
    js_max(-limit, js_min(limit, distance))
}

/// Whether a scroll event invalidates the cached uncovered span:
/// bars can stick or hide as the page scrolls, but not as the list
/// scrolls itself.
pub fn uncovered_invalidated(event_target_is_innermost_scroller: bool) -> bool {
    !event_target_is_innermost_scroller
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
    #[test]
    fn a_long_hold_speeds_up_and_leaving_or_reversing_resets_it() {
        // Full speed, boost 4: plain until 500ms, then ramping to 5x
        // at 2500ms held. Frames cap at 32ms, so hold in steps.
        let mut scroll = EdgeAutoScroll::with_hold_boost(0.9, 4.0, 32.0, false);
        assert!(scroll.start(0.0));
        let mut last = 0.0;
        for frame in 1..=16 {
            assert!(scroll.step(frame as f64 * 32.0, -1.0, |d| last = d));
        }
        // 512ms held: boost barely started.
        assert_eq!(scroll.held_ms(), 512.0);
        assert!(last < -0.9 * 32.0 && last > -0.9 * 32.0 * 1.1);
        for frame in 17..=79 {
            assert!(scroll.step(frame as f64 * 32.0, -1.0, |d| last = d));
        }
        // Past 2500ms held the full 5x applies.
        assert_eq!(last, -1.0 * 5.0 * 0.9 * 32.0);
        // Slower speeds gain proportionally less.
        assert_eq!(hold_boost_multiplier(0.5, 2500.0, 4.0), 3.0);
        assert_eq!(hold_boost_multiplier(1.0, 500.0, 4.0), 1.0);
        assert_eq!(hold_boost_multiplier(1.0, 1500.0, 4.0), 3.0);
        // Reversing restarts the hold from plain speed.
        assert!(scroll.step(80.0 * 32.0, 1.0, |d| last = d));
        assert_eq!(scroll.held_ms(), 32.0);
        assert_eq!(last, 0.9 * 32.0);
        // Leaving the edge stops it and clears the hold.
        assert!(!scroll.step(81.0 * 32.0, 0.0, |_| panic!("must not scroll")));
        assert_eq!(scroll.held_ms(), 0.0);
        // Stopping clears it too.
        assert!(scroll.start(3000.0));
        assert!(scroll.step(3032.0, 1.0, |_| {}));
        scroll.stop();
        assert_eq!(scroll.held_ms(), 0.0);
    }

    #[test]
    fn pinned_bars_move_the_top_edge_below_the_header() {
        // Header to 56, tab bar under it to 104.5 at a fractional
        // scale, then content: the edge zone starts at 104.5.
        assert_eq!(
            pinned_bars_edge(PinnedSide::Top, 800.0, &[Some(56.0), Some(104.5), None]),
            104.5
        );
        assert_eq!(pinned_bars_edge(PinnedSide::Top, 800.0, &[None]), 0.0);
        assert_eq!(
            pinned_bars_edge(PinnedSide::Bottom, 800.0, &[Some(744.0), None]),
            744.0
        );
        // A fifth stacked bar never counts.
        assert_eq!(
            pinned_bars_edge(
                PinnedSide::Top,
                800.0,
                &[Some(10.0), Some(20.0), Some(30.0), Some(40.0), Some(50.0)]
            ),
            40.0
        );
        assert_eq!(pinned_probe_y(104.5, PinnedSide::Top), 105.5);
        assert_eq!(pinned_probe_y(744.0, PinnedSide::Bottom), 743.0);
        // The bar is the first sticky/fixed ancestor that does not
        // contain the content.
        assert_eq!(
            pinned_bar_index(&[(false, "static"), (false, "sticky"), (true, "static")]),
            Some(1)
        );
        assert_eq!(pinned_bar_index(&[(true, "fixed")]), None);
        assert_eq!(pinned_bar_index(&[(false, "relative")]), None);
    }

    #[test]
    fn nested_scrollers_scroll_inside_out_and_reveal_what_bars_hide() {
        // Header covers to 100, bottom bar from 700. The list
        // scroller spans 60..760 inside the document.
        let scrollers = [
            ScrollerRect {
                top: 60.0,
                bottom: 760.0,
                is_document: false,
            },
            ScrollerRect {
                top: 0.0,
                bottom: 800.0,
                is_document: true,
            },
        ];
        let areas = visible_areas(100.0, 700.0, &scrollers);
        assert_eq!(
            areas[0],
            ScrollerArea {
                top: 100.0,
                bottom: 700.0,
                hidden_start: 40.0,
                hidden_end: 60.0
            }
        );
        assert_eq!(
            areas[1],
            ScrollerArea {
                top: 100.0,
                bottom: 700.0,
                hidden_start: 0.0,
                hidden_end: 0.0
            }
        );
        // Pointer at the visible top edge scrolls up, even though
        // the header covers the list's own top.
        assert_eq!(
            edge_scroll_speed(100.0, areas[0].top, areas[0].bottom, 64.0),
            -1.0
        );

        let list_at_top = ScrollState {
            scroll_top: 0.0,
            scroll_height: 5000.0,
            client_height: 700.0,
        };
        let page = ScrollState {
            scroll_top: 300.0,
            scroll_height: 2000.0,
            client_height: 800.0,
        };
        // The list is at its start, so the page reveals the hidden
        // 40px, no more.
        assert_eq!(
            find_scroll(&areas, &[list_at_top, page], -1.0),
            Some((1, 40.0))
        );
        assert_eq!(clamp_scroll_distance(-90.0, 40.0), -40.0);
        // The list itself scrolls first when it can.
        let list_scrolled = ScrollState {
            scroll_top: 120.0,
            ..list_at_top
        };
        assert_eq!(
            find_scroll(&areas, &[list_scrolled, page], -1.0),
            Some((0, f64::INFINITY))
        );
        // Downward: list at its end, page reveals the hidden 60px.
        let list_at_end = ScrollState {
            scroll_top: 4300.0,
            ..list_at_top
        };
        assert_eq!(
            find_scroll(&areas, &[list_at_end, page], 1.0),
            Some((1, 60.0))
        );
        // Nothing hidden worth revealing stops the chain.
        let flush = visible_areas(60.5, 700.0, &scrollers);
        assert_eq!(find_scroll(&flush, &[list_at_top, page], -1.0), None);
        // Page scroll invalidates the uncovered span, list scroll
        // does not.
        assert!(uncovered_invalidated(false));
        assert!(!uncovered_invalidated(true));
    }
}
