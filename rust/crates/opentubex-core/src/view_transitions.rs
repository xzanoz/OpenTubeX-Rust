//! Port of the pure decisions in
//! `src/renderer/helpers/viewTransitions.js`: pending thumbnail
//! morph requests, Shorts detection, morph geometry, and the
//! compositor scale rewrite.
//!
//! Caller boundary: the View Transitions API, DOM lookup
//! (thumbnails, players, tab targets), computed styles, router
//! guards, animation objects, and timers stay with the caller,
//! which supplies support/reduced-motion flags, timestamps, and
//! rectangles. There is no JavaScript unit test for this helper
//! (morph behavior is covered by
//! `tests/unit/background-tab-morph.test.mjs`).

pub const VIDEO_MORPH_NAME: &str = "video-morph";
/// How long a morph waits for its destination route to load.
pub const MORPH_DESTINATION_LOAD_TIMEOUT_MS: u64 = 500;
/// A pending request older than this is stale.
pub const PENDING_MAX_AGE_MS: i64 = 1000;
/// How long the new-tab morph waits for its tab to appear.
pub const NEW_TAB_TARGET_TIMEOUT_MS: u64 = 3000;
pub const NEW_TAB_MORPH_DURATION_MS: u64 = 300;
pub const NEW_TAB_MORPH_EASING: &str = "cubic-bezier(0.4, 0, 0.2, 1)";
pub const ACTIVE_CLASS: &str = "viewTransitionMorphActive";
pub const SHORT_ACTIVE_CLASS: &str = "viewTransitionShortMorphActive";

/// Whether the destination uses the Shorts layout: an explicit
/// flag wins, otherwise the link address decides.
pub fn short_morph_requested(is_short: Option<bool>, href: &str) -> bool {
    is_short.unwrap_or_else(|| href.contains("short=true") || href.contains("/shorts/"))
}

/// A pending thumbnail morph request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MorphRequest {
    /// Identifies the latest request; only it can be cancelled.
    pub id: u64,
    pub requested_at_ms: i64,
    pub short: bool,
    /// Whether a source thumbnail holds the shared name.
    pub has_source: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MorphState {
    current: Option<MorphRequest>,
    last_id: u64,
}

impl MorphState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a request. Unsupported transitions or reduced
    /// motion make it a no-op, as in the source. A new request
    /// replaces any unconsumed earlier one. `has_source` is the
    /// caller's DOM result: a thumbnail was found and no visible
    /// player blocks the shared name.
    pub fn request(
        &mut self,
        supported: bool,
        reduced_motion: bool,
        is_short: Option<bool>,
        href: &str,
        has_source: bool,
        now_ms: i64,
    ) -> Option<u64> {
        if !supported || reduced_motion {
            return None;
        }
        self.last_id += 1;
        self.current = Some(MorphRequest {
            id: self.last_id,
            requested_at_ms: now_ms,
            short: short_morph_requested(is_short, href),
            has_source,
        });
        Some(self.last_id)
    }

    pub fn request_id(&self) -> u64 {
        self.last_id
    }

    pub fn has_pending(
        &self,
        supported: bool,
        reduced_motion: bool,
        now_ms: i64,
        max_age_ms: i64,
    ) -> bool {
        supported
            && !reduced_motion
            && self
                .current
                .is_some_and(|request| now_ms - request.requested_at_ms <= max_age_ms)
    }

    /// Consume the pending request for a navigation, or clean it
    /// up when it is stale. Returns the consumed request.
    pub fn take(&mut self, now_ms: i64, max_age_ms: i64) -> Option<MorphRequest> {
        let request = self.current?;
        self.current = None;
        if now_ms - request.requested_at_ms > max_age_ms {
            return None;
        }
        Some(request)
    }

    /// Forget a pending morph whose navigation will not happen;
    /// a newer request is left alone.
    pub fn cancel(&mut self, request_id: u64) {
        if self.current.is_some_and(|request| request.id == request_id) {
            self.current = None;
        }
    }

    pub fn clear(&mut self) {
        self.current = None;
    }
}

/// Whether an image is shown: loaded, with a real size. A
/// still-loading retry image is a hidden 1px box.
pub fn is_shown_image(
    complete: bool,
    natural_width: u32,
    offset_width: f64,
    offset_height: f64,
) -> bool {
    complete && natural_width > 0 && offset_width > 1.0 && offset_height > 1.0
}

/// The visible border radius walking up same-size wrappers: a
/// larger ancestor stops the walk, a visible-overflow wrapper is
/// skipped, the first non-zero radius wins. Each entry is
/// `(width, height, overflow_visible, border_radius)` from the
/// box itself upward.
pub fn visible_border_radius<'a>(
    box_width: f64,
    box_height: f64,
    ancestors: &[(f64, f64, bool, &'a str)],
) -> &'a str {
    for (index, (width, height, overflow_visible, radius)) in ancestors.iter().enumerate() {
        if index > 0 {
            if (width - box_width).abs() > 1.0 || (height - box_height).abs() > 1.0 {
                break;
            }
            if *overflow_visible {
                continue;
            }
        }
        if *radius != "0px" {
            return radius;
        }
    }
    "0px"
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn is_empty(self) -> bool {
        self.width == 0.0 || self.height == 0.0
    }
}

/// End keyframe of the new-tab morph: move and scale the source
/// box onto the destination while fading out.
pub fn new_tab_morph_transform(source: Rect, destination: Rect) -> Option<String> {
    if source.is_empty() || destination.is_empty() {
        return None;
    }
    Some(format!(
        "translate({}px, {}px) scale({}, {})",
        destination.x - source.x,
        destination.y - source.y,
        destination.width / source.width,
        destination.height / source.height
    ))
}

/// Whether the compositor scale rewrite applies: all sizes
/// known, and the aspect change small enough that scaling does
/// not visibly stretch the snapshots.
pub fn compositor_scale(
    from_width: f64,
    from_height: f64,
    to_width: f64,
    to_height: f64,
) -> Option<(f64, f64)> {
    if !(from_width != 0.0 && from_height != 0.0 && to_width != 0.0 && to_height != 0.0) {
        return None;
    }
    let scale_x = from_width / to_width;
    let scale_y = from_height / to_height;
    if (scale_x / scale_y).ln().abs() > 0.05 {
        return None;
    }
    Some((scale_x, scale_y))
}

/// Classes on the root element while a morph runs.
pub fn active_classes(short: bool) -> Vec<&'static str> {
    if short {
        vec![ACTIVE_CLASS, SHORT_ACTIVE_CLASS]
    } else {
        vec![ACTIVE_CLASS]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_detection() {
        assert!(short_morph_requested(None, "/watch/x?short=true"));
        assert!(short_morph_requested(None, "https://youtube.com/shorts/x"));
        assert!(!short_morph_requested(None, "/watch/x"));
        assert!(!short_morph_requested(Some(false), "/shorts/x"));
        assert!(short_morph_requested(Some(true), "/watch/x"));
    }

    #[test]
    fn pending_request_lifecycle() {
        let mut state = MorphState::new();
        assert_eq!(state.request(false, false, None, "/watch/x", true, 0), None);
        assert_eq!(state.request(true, true, None, "/watch/x", true, 0), None);
        let first = state.request(true, false, None, "/shorts/x", true, 1000);
        assert_eq!(first, Some(1));
        assert!(state.has_pending(true, false, 1500, PENDING_MAX_AGE_MS));
        assert!(!state.has_pending(true, false, 2001, PENDING_MAX_AGE_MS));
        // A newer request replaces the old; cancelling the old
        // id leaves the new one alone.
        let second = state.request(true, false, Some(false), "/watch/x", false, 1600);
        state.cancel(first.expect("first request"));
        assert!(state.has_pending(true, false, 1700, PENDING_MAX_AGE_MS));
        let taken = state.take(1800, PENDING_MAX_AGE_MS).expect("pending");
        assert_eq!(Some(taken.id), second);
        assert!(!taken.short);
        assert!(!taken.has_source);
        assert_eq!(state.take(1800, PENDING_MAX_AGE_MS), None);
        // A stale request is cleaned up, not consumed.
        state.request(true, false, None, "/watch/x", true, 0);
        assert_eq!(state.take(5000, PENDING_MAX_AGE_MS), None);
        assert_eq!(state.request_id(), 3);
    }

    #[test]
    fn image_and_radius() {
        assert!(is_shown_image(true, 320, 160.0, 90.0));
        assert!(!is_shown_image(true, 320, 1.0, 1.0));
        assert!(!is_shown_image(false, 320, 160.0, 90.0));
        assert_eq!(
            visible_border_radius(160.0, 90.0, &[(160.0, 90.0, false, "8px")]),
            "8px"
        );
        assert_eq!(
            visible_border_radius(
                160.0,
                90.0,
                &[(160.0, 90.0, false, "0px"), (161.0, 90.0, false, "12px")]
            ),
            "12px"
        );
        // A larger ancestor rounds corners the box does not reach.
        assert_eq!(
            visible_border_radius(
                160.0,
                90.0,
                &[(160.0, 90.0, false, "0px"), (400.0, 90.0, false, "12px")]
            ),
            "0px"
        );
        // Visible-overflow wrappers do not clip.
        assert_eq!(
            visible_border_radius(
                160.0,
                90.0,
                &[
                    (160.0, 90.0, false, "0px"),
                    (160.0, 90.0, true, "12px"),
                    (160.0, 90.0, false, "6px")
                ]
            ),
            "6px"
        );
    }

    #[test]
    fn geometry() {
        let source = Rect {
            x: 10.0,
            y: 20.0,
            width: 160.0,
            height: 90.0,
        };
        let destination = Rect {
            x: 110.0,
            y: 5.0,
            width: 80.0,
            height: 45.0,
        };
        assert_eq!(
            new_tab_morph_transform(source, destination).as_deref(),
            Some("translate(100px, -15px) scale(0.5, 0.5)")
        );
        assert_eq!(
            new_tab_morph_transform(
                source,
                Rect {
                    width: 0.0,
                    ..destination
                }
            ),
            None
        );
        assert_eq!(compositor_scale(160.0, 90.0, 80.0, 45.0), Some((2.0, 2.0)));
        // Landscape into a Short stretches too much.
        assert_eq!(compositor_scale(160.0, 90.0, 90.0, 160.0), None);
        assert_eq!(compositor_scale(0.0, 90.0, 80.0, 45.0), None);
        assert_eq!(active_classes(true).len(), 2);
        assert_eq!(active_classes(false), vec![ACTIVE_CLASS]);
    }
}
