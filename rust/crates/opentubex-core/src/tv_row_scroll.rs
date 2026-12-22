//! Port of the decisions in `src/renderer/helpers/tvRowScroll.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source functions.
//!
//! The DOM stays with the caller: the viewport element, its scroll and
//! wheel listeners, the `ResizeObserver`, and the child animations. The
//! TV layout's rows scroll instantly so that the remote's spatial
//! navigation measures where they ended up; their content then glides
//! from where it was, which the compositor animates. The caller runs
//! that glide for each child (translate from the delta to zero,
//! composite "add", so presses in quick succession add up instead of
//! jumping), tracks the running animations, and finishes them all
//! before the next press, as spatial navigation measures where items
//! are and a running glide would move them.

/// How long the content glides after the row scrolls instantly.
pub const GLIDE_DURATION_MS: u32 = 200;
/// The easing of the glide.
pub const GLIDE_EASING: &str = "cubic-bezier(0.2, 0, 0, 1)";
/// How much of a page the pointer arrows scroll.
pub const PAGE_FRACTION: f64 = 0.8;

/// Whether a row shows its start and its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowEnds {
    pub start: bool,
    pub end: bool,
}

/// What a scroll event needs: the ends to report, if any, and the glide
/// delta to animate, if any.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TvRowScrollOutcome {
    pub report_ends: Option<RowEnds>,
    pub glide_delta: Option<f64>,
}

/// The scroll state of one TV row.
#[derive(Debug, Clone, PartialEq)]
pub struct TvRowScroll {
    last_scroll_left: f64,
    ends: Option<RowEnds>,
}

impl TvRowScroll {
    /// Attach to a row at its current scroll offset.
    pub fn new(scroll_left: f64) -> Self {
        Self {
            last_scroll_left: scroll_left,
            ends: None,
        }
    }

    /// Report the ends when they changed, or always when `always` (new
    /// items and sizes report even unchanged ends, as the owner may have
    /// more items to show at the end). Scrolling reports only changes,
    /// as every press scrolls the row and its owner would render all of
    /// its items again. A hidden row has no size to tell and reports
    /// nothing. Right-to-left rows scroll to negative offsets.
    pub fn report_ends(
        &mut self,
        client_width: f64,
        scroll_width: f64,
        scroll_left: f64,
        always: bool,
    ) -> Option<RowEnds> {
        if client_width == 0.0 {
            return None;
        }
        let offset = scroll_left.abs();
        let ends = RowEnds {
            start: offset < 1.0,
            end: offset >= scroll_width - client_width - 1.0,
        };
        let changed = self.ends != Some(ends);
        if !changed && !always {
            return None;
        }
        if changed {
            self.ends = Some(ends);
        }
        self.ends
    }

    /// New items can widen the row without resizing it.
    pub fn refresh(
        &mut self,
        client_width: f64,
        scroll_width: f64,
        scroll_left: f64,
    ) -> Option<RowEnds> {
        self.report_ends(client_width, scroll_width, scroll_left, true)
    }

    /// The row scrolled: report changed ends, and glide the content
    /// from where it was unless nothing moved or reduced motion is on.
    pub fn on_scroll(
        &mut self,
        client_width: f64,
        scroll_width: f64,
        scroll_left: f64,
        reduced_motion: bool,
    ) -> TvRowScrollOutcome {
        let report_ends = self.report_ends(client_width, scroll_width, scroll_left, false);
        let delta = scroll_left - self.last_scroll_left;
        self.last_scroll_left = scroll_left;
        let glide_delta = if delta == 0.0 || reduced_motion {
            None
        } else {
            Some(delta)
        };
        TvRowScrollOutcome {
            report_ends,
            glide_delta,
        }
    }
}

/// A touchpad, or a mouse wheel with Shift, scrolls sideways. The
/// caller adds the delta to the row's scroll offset and prevents the
/// default when the offset actually changed (the browser clamps it).
pub fn tv_row_wheel_delta(delta_x: f64, delta_y: f64, shift_key: bool) -> f64 {
    if delta_x != 0.0 {
        delta_x
    } else if shift_key {
        delta_y
    } else {
        0.0
    }
}

/// Whether a wheel scroll moved the row, so the caller prevents the
/// default.
pub fn tv_row_wheel_moved(before: f64, after: f64) -> bool {
    after != before
}

/// How far a pointer arrow pages the row: `direction` is -1 or 1, and
/// right-to-left rows scroll the other way.
pub fn tv_row_page_delta(direction: i8, rtl: bool, client_width: f64) -> f64 {
    f64::from(direction) * if rtl { -1.0 } else { 1.0 } * client_width * PAGE_FRACTION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_report_start_and_end_with_a_pixel_of_tolerance() {
        let mut row = TvRowScroll::new(0.0);
        assert_eq!(
            row.report_ends(100.0, 300.0, 0.0, false),
            Some(RowEnds {
                start: true,
                end: false
            })
        );
        assert_eq!(
            row.report_ends(100.0, 300.0, 0.5, false),
            None,
            "still at the start"
        );
        assert_eq!(
            row.report_ends(100.0, 300.0, 150.0, false),
            Some(RowEnds {
                start: false,
                end: false
            })
        );
        assert_eq!(
            row.report_ends(100.0, 300.0, 199.0, false),
            Some(RowEnds {
                start: false,
                end: true
            })
        );
    }

    #[test]
    fn a_row_that_fits_shows_both_ends() {
        let mut row = TvRowScroll::new(0.0);
        assert_eq!(
            row.report_ends(300.0, 300.0, 0.0, false),
            Some(RowEnds {
                start: true,
                end: true
            })
        );
    }

    #[test]
    fn right_to_left_rows_scroll_to_negative_offsets() {
        let mut row = TvRowScroll::new(0.0);
        assert_eq!(
            row.report_ends(100.0, 300.0, -200.0, false),
            Some(RowEnds {
                start: false,
                end: true
            })
        );
    }

    #[test]
    fn a_hidden_row_reports_nothing_and_keeps_its_ends() {
        let mut row = TvRowScroll::new(0.0);
        assert_eq!(row.report_ends(0.0, 300.0, 0.0, true), None);
        // The first visible report still counts as a change.
        assert_eq!(
            row.report_ends(100.0, 300.0, 0.0, false),
            Some(RowEnds {
                start: true,
                end: false
            })
        );
    }

    #[test]
    fn refresh_reports_even_unchanged_ends() {
        let mut row = TvRowScroll::new(0.0);
        let ends = row.refresh(100.0, 300.0, 0.0);
        assert_eq!(
            ends,
            Some(RowEnds {
                start: true,
                end: false
            })
        );
        assert_eq!(row.refresh(100.0, 300.0, 0.0), ends);
        assert_eq!(row.report_ends(100.0, 300.0, 0.0, false), None);
    }

    #[test]
    fn scrolling_glides_by_the_delta_unless_reduced_motion() {
        let mut row = TvRowScroll::new(0.0);
        let outcome = row.on_scroll(100.0, 300.0, 80.0, false);
        assert_eq!(outcome.glide_delta, Some(80.0));
        assert_eq!(
            outcome.report_ends,
            Some(RowEnds {
                start: false,
                end: false
            })
        );
        // No movement, no glide and no report.
        let outcome = row.on_scroll(100.0, 300.0, 80.0, false);
        assert_eq!(outcome.glide_delta, None);
        assert_eq!(outcome.report_ends, None);
        // Reduced motion still moves the baseline.
        let outcome = row.on_scroll(100.0, 300.0, 160.0, true);
        assert_eq!(outcome.glide_delta, None);
        let outcome = row.on_scroll(100.0, 300.0, 200.0, false);
        assert_eq!(outcome.glide_delta, Some(40.0));
        // Scrolling back glides the other way.
        let outcome = row.on_scroll(100.0, 300.0, 120.0, false);
        assert_eq!(outcome.glide_delta, Some(-80.0));
    }

    #[test]
    fn the_wheel_scrolls_sideways_directly_or_with_shift() {
        assert_eq!(tv_row_wheel_delta(30.0, 50.0, false), 30.0);
        assert_eq!(tv_row_wheel_delta(0.0, 50.0, true), 50.0);
        assert_eq!(tv_row_wheel_delta(0.0, 50.0, false), 0.0);
        assert!(tv_row_wheel_moved(0.0, 30.0));
        assert!(!tv_row_wheel_moved(200.0, 200.0));
    }

    #[test]
    fn paging_moves_a_page_fraction_and_flips_in_rtl() {
        assert_eq!(tv_row_page_delta(1, false, 100.0), 80.0);
        assert_eq!(tv_row_page_delta(-1, false, 100.0), -80.0);
        assert_eq!(tv_row_page_delta(1, true, 100.0), -80.0);
        assert_eq!(tv_row_page_delta(-1, true, 100.0), 80.0);
    }
}
