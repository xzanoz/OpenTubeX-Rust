//! Port of the pure decisions in
//! `src/renderer/helpers/windowedList.js`: overscan, holds,
//! eviction/remeasure choices, retry backoff, and the remembered
//! row-height / grid-width caches.
//!
//! Caller boundary: IntersectionObserver/ResizeObserver,
//! requestAnimationFrame, timers, DOM measurement
//! (`isRendered`/`isInHiddenPage`, bounding rects, `offsetTop`),
//! and actually mounting/unmounting rows stay with the caller,
//! which feeds the booleans and measurements used here. The
//! JavaScript unit test is `tests/unit/windowed-list.test.mjs`;
//! the tests below cover the same branches without a DOM.

/// Overscan kept mounted above and below the viewport.
pub const WINDOWED_LIST_OVERSCAN_PX: u32 = 800;
pub const MAX_REMEMBERED_HEIGHTS: usize = 5000;
pub const MAX_REMEMBERED_GRID_WIDTHS: usize = 200;
/// First eviction retry delay; it doubles up to the cap.
pub const RETRY_START_MS: u64 = 1000;
pub const RETRY_MAX_MS: u64 = 30_000;

/// Observer `rootMargin`/`scrollMargin` for the overscan.
pub fn overscan_margin() -> String {
    format!("{WINDOWED_LIST_OVERSCAN_PX}px 0px")
}

/// Global hold counter: while held, rows neither mount nor evict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    count: u32,
}

impl Holds {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_held(self) -> bool {
        self.count > 0
    }
    /// Take a hold; the returned token releases it once.
    pub fn hold(&mut self) -> HoldToken {
        self.count += 1;
        HoldToken { held: true }
    }
    /// Release one hold; true when the last hold went away and
    /// every list must catch up.
    pub fn release(&mut self, token: &mut HoldToken) -> bool {
        if !token.held {
            return false;
        }
        token.held = false;
        self.count = self.count.saturating_sub(1);
        self.count == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldToken {
    held: bool,
}

/// Whether a row may evict now, mirroring `canEvict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvictDecision {
    Evict,
    /// Held: queue the row for catch-up instead.
    HoldForCatchUp,
    /// Not rendered or protected: retry after the backoff delay.
    RetryAfter(u64),
    /// Suspended, near, or already disposed: do nothing.
    Skip,
}

pub fn can_evict(
    suspended: bool,
    near: bool,
    still_observed: bool,
    held: bool,
    rendered: bool,
    protected: bool,
    retry_delay_ms: u64,
) -> EvictDecision {
    if suspended || near || !still_observed {
        return EvictDecision::Skip;
    }
    if held {
        return EvictDecision::HoldForCatchUp;
    }
    if rendered && !protected {
        EvictDecision::Evict
    } else {
        EvictDecision::RetryAfter(retry_delay_ms)
    }
}

/// Next retry delay after one was used.
pub fn next_retry_delay(delay_ms: u64) -> u64 {
    (delay_ms * 2).min(RETRY_MAX_MS)
}

/// Height kept by an evicted shell: the measured height, or the
/// previous one when measurement gave nothing. Zero means the row
/// is not evicted at all.
pub fn evict_height(measured: f64, previous: f64) -> Option<f64> {
    let height = if measured != 0.0 { measured } else { previous };
    (height > 0.0).then_some(height)
}

/// Whether a resize entry should schedule a remeasure, update the
/// stored height, or be ignored. `previous_width` is `None` until
/// the first entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeDecision {
    /// Zero width: the row is hidden.
    Hidden,
    Remeasure,
    /// Mounted: store the new height; release when not near.
    StoreHeight {
        release: bool,
    },
    Ignore,
}

pub fn resize_decision(
    content_width: f64,
    width: f64,
    previous_width: Option<f64>,
    mounted: bool,
    height: f64,
    near: bool,
) -> ResizeDecision {
    if content_width <= 0.0 {
        return ResizeDecision::Hidden;
    }
    let resized = previous_width.is_some_and(|old| (width - old).abs() > 0.01);
    if resized && !mounted && height > 0.0 {
        ResizeDecision::Remeasure
    } else if mounted {
        ResizeDecision::StoreHeight { release: !near }
    } else {
        ResizeDecision::Ignore
    }
}

/// One remeasure pass remounts at most one grid row per frame:
/// after two rows, a different `offsetTop` defers the rest.
pub fn remeasure_defers(count_done: usize, row_top: Option<f64>, top: Option<f64>) -> bool {
    count_done >= 2 && top != row_top
}

/// A height-only restyle: a mounted row whose height moved by
/// more than half a pixel from the stored one.
pub fn height_restyled(mounted: bool, stored: f64, rendered: bool, measured: f64) -> bool {
    mounted && stored > 0.0 && rendered && (measured - stored).abs() > 0.5
}

/// Least-recently-remembered cache, as the source `Map` keeps it:
/// re-remembering a key makes it newest, overflow drops oldest.
#[derive(Clone, Debug)]
pub struct Remembered {
    max: usize,
    entries: Vec<(String, f64)>,
}

impl Remembered {
    pub fn heights() -> Self {
        Self::new(MAX_REMEMBERED_HEIGHTS)
    }
    pub fn grid_widths() -> Self {
        Self::new(MAX_REMEMBERED_GRID_WIDTHS)
    }
    pub fn new(max: usize) -> Self {
        Self {
            max,
            entries: Vec::new(),
        }
    }
    /// Remembered value, or 0 when unknown.
    pub fn get(&self, key: &str) -> f64 {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map_or(0.0, |(_, v)| *v)
    }
    pub fn remember(&mut self, key: &str, value: f64) {
        self.entries.retain(|(k, _)| k != key);
        self.entries.push((key.to_owned(), value));
        if self.entries.len() > self.max {
            self.entries.remove(0);
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_and_holds() {
        assert_eq!(overscan_margin(), "800px 0px");
        let mut holds = Holds::new();
        let mut a = holds.hold();
        let mut b = holds.hold();
        assert!(holds.is_held());
        assert!(!holds.release(&mut a));
        assert!(!holds.release(&mut a)); // second release is a no-op
        assert!(holds.release(&mut b));
        assert!(!holds.is_held());
    }

    #[test]
    fn eviction_branches() {
        assert_eq!(
            can_evict(true, false, true, false, true, false, 1000),
            EvictDecision::Skip
        );
        assert_eq!(
            can_evict(false, true, true, false, true, false, 1000),
            EvictDecision::Skip
        );
        assert_eq!(
            can_evict(false, false, true, true, true, false, 1000),
            EvictDecision::HoldForCatchUp
        );
        assert_eq!(
            can_evict(false, false, true, false, true, false, 1000),
            EvictDecision::Evict
        );
        assert_eq!(
            can_evict(false, false, true, false, true, true, 2000),
            EvictDecision::RetryAfter(2000)
        );
        assert_eq!(
            can_evict(false, false, true, false, false, false, 4000),
            EvictDecision::RetryAfter(4000)
        );
        assert_eq!(next_retry_delay(1000), 2000);
        assert_eq!(next_retry_delay(20_000), RETRY_MAX_MS);
        assert_eq!(evict_height(120.5, 90.0), Some(120.5));
        assert_eq!(evict_height(0.0, 90.0), Some(90.0));
        assert_eq!(evict_height(0.0, 0.0), None);
    }

    #[test]
    fn resize_and_remeasure_branches() {
        assert_eq!(
            resize_decision(0.0, 0.0, Some(100.0), false, 50.0, false),
            ResizeDecision::Hidden
        );
        assert_eq!(
            resize_decision(200.0, 200.0, Some(100.0), false, 50.0, false),
            ResizeDecision::Remeasure
        );
        // Sub-hundredth width change is not a resize.
        assert_eq!(
            resize_decision(100.005, 100.005, Some(100.0), false, 50.0, false),
            ResizeDecision::Ignore
        );
        assert_eq!(
            resize_decision(200.0, 200.0, None, true, 0.0, false),
            ResizeDecision::StoreHeight { release: true }
        );
        assert!(!remeasure_defers(1, Some(0.0), Some(50.0)));
        assert!(!remeasure_defers(3, Some(50.0), Some(50.0)));
        assert!(remeasure_defers(2, Some(50.0), Some(100.0)));
        assert!(remeasure_defers(2, Some(50.0), None));
        assert!(height_restyled(true, 100.0, true, 101.0));
        assert!(!height_restyled(true, 100.0, true, 100.5));
        assert!(!height_restyled(false, 100.0, true, 101.0));
    }

    #[test]
    fn remembered_cache_evicts_oldest() {
        let mut cache = Remembered::new(2);
        assert_eq!(cache.get("missing"), 0.0);
        cache.remember("a", 10.0);
        cache.remember("b", 20.0);
        cache.remember("a", 11.0); // a is newest again
        cache.remember("c", 30.0);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get("a"), 11.0);
        assert_eq!(cache.get("b"), 0.0);
        assert_eq!(cache.get("c"), 30.0);
        assert_eq!(Remembered::heights().max, 5000);
        assert_eq!(Remembered::grid_widths().max, 200);
    }
}
