//! Port of the pure logic of `src/renderer/helpers/organizerSwipe.js`.
//!
//! Caller boundary: DOM rects, `getCapacitorTabPreviewRegion`, computed
//! style, classes, inline styles, Web Animations, the page-gesture hold and
//! reduced-motion detection stay with the caller. It passes the measured
//! rects/region/radius in, applies the frames returned here to its
//! animations, and performs the cleanup [`OrganizerSwipeState::dispose`]
//! reports. Tests mirror the release cases and the final-frame geometry of
//! `tests/unit/organizer-swipe.test.mjs`; the DOM/animation assertions of
//! that file are the caller's side of the boundary.

/// JS `Math.min`: propagates `NaN`, unlike `f64::min`.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// JS `Math.max`: propagates `NaN`, unlike `f64::max`.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

pub fn organizer_swipe_progress(distance: f64, height: f64) -> f64 {
    js_max(0.0, js_min(1.0, distance / js_min(320.0, height * 0.45)))
}

pub fn should_open_swiped_organizer(distance: f64, height: f64, elapsed: f64) -> bool {
    organizer_swipe_progress(distance, height) >= 0.35
        || (distance >= 48.0 && distance / js_max(1.0, elapsed) > 0.5)
}

/// A measured rectangle, as `getBoundingClientRect` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The morph geometry `createOrganizerSwipeAnimation` derives from the page
/// rect, the preview (card) rect, the preview region's top/bottom and the
/// preview's border radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrganizerSwipeGeometry {
    pub from: SwipeRect,
    pub to: SwipeRect,
    pub scale: f64,
    pub top: f64,
    pub bottom: f64,
    pub visible_bottom: f64,
    pub crop_bottom: f64,
    pub fills_preview: bool,
    pub radius: f64,
}

impl OrganizerSwipeGeometry {
    pub fn new(
        from: SwipeRect,
        to: SwipeRect,
        region_top: f64,
        region_bottom: f64,
        radius: f64,
    ) -> Self {
        let scale = to.width / from.width;
        let top = js_max(0.0, js_min(from.height, region_top - from.top));
        let bottom = js_max(0.0, from.top + from.height - region_bottom);
        let visible_bottom = from.height - bottom;
        let crop_bottom = js_min(visible_bottom, top + to.height / scale);
        let fills_preview = (from.height - top - bottom) * scale >= to.height;
        Self {
            from,
            to,
            scale,
            top,
            bottom,
            visible_bottom,
            crop_bottom,
            fills_preview,
            radius,
        }
    }

    /// The page's morph at a progress, so settling can continue from any
    /// frame. Exact ends keep the final frame identical to the gesture's.
    pub fn page_frame_at(&self, fraction: f64) -> OrganizerPageFrame {
        let mix = |from: f64, to: f64| {
            if fraction == 1.0 {
                to
            } else {
                from + (to - from) * fraction
            }
        };
        OrganizerPageFrame {
            translate_x: mix(0.0, self.to.left - self.from.left),
            translate_y: mix(0.0, self.to.top - self.from.top - self.top * self.scale),
            scale: mix(1.0, self.scale),
            clip_top: self.top,
            clip_bottom_from: mix(self.visible_bottom, self.crop_bottom),
            corner_radius: mix(0.0, self.radius / self.scale),
            opacity: if self.fills_preview {
                1.0
            } else {
                1.0 - fraction
            },
        }
    }
}

/// One page keyframe as numbers; the caller formats `transform` as
/// `translate(<x>px, <y>px) scale(<scale>)` and `clip-path` as
/// `inset(<clip_top>px 0 calc(100% - <clip_bottom_from>px) round <r>px <r>px 0 0)`
/// with `0px` for a zero corner radius, as the original does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrganizerPageFrame {
    pub translate_x: f64,
    pub translate_y: f64,
    pub scale: f64,
    pub clip_top: f64,
    pub clip_bottom_from: f64,
    pub corner_radius: f64,
    pub opacity: f64,
}

/// The progress from which the backdrop is fully shown.
pub const BACKDROP_SHOWN: f64 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackdropFrame {
    pub opacity: f64,
    /// `None` mirrors a keyframe without an explicit `offset`.
    pub offset: Option<f64>,
}

fn backdrop_opacity(progress: f64) -> f64 {
    js_min(1.0, progress / BACKDROP_SHOWN)
}

/// The backdrop's keyframes from one progress to another. The effect's
/// easing applies before keyframe offsets, so they are fractions of that
/// distance.
pub fn backdrop_frames(start: f64, destination: f64) -> Vec<BackdropFrame> {
    let offset = (BACKDROP_SHOWN - start) / (destination - start);
    if offset > 0.0 && offset < 1.0 {
        vec![
            BackdropFrame {
                opacity: backdrop_opacity(start),
                offset: None,
            },
            BackdropFrame {
                opacity: 1.0,
                offset: Some(offset),
            },
            BackdropFrame {
                opacity: backdrop_opacity(destination),
                offset: None,
            },
        ]
    } else {
        vec![
            BackdropFrame {
                opacity: backdrop_opacity(start),
                offset: None,
            },
            BackdropFrame {
                opacity: backdrop_opacity(destination),
                offset: None,
            },
        ]
    }
}

/// The backdrop keyframes the animation starts with: scrubbed over the
/// gesture, or held shown under reduced motion.
pub fn initial_backdrop_frames(reduced: bool) -> Vec<BackdropFrame> {
    if reduced {
        vec![
            BackdropFrame {
                opacity: 0.0,
                offset: None,
            },
            BackdropFrame {
                opacity: 1.0,
                offset: None,
            },
        ]
    } else {
        vec![
            BackdropFrame {
                opacity: 0.0,
                offset: None,
            },
            BackdropFrame {
                opacity: 1.0,
                offset: Some(BACKDROP_SHOWN),
            },
            BackdropFrame {
                opacity: 1.0,
                offset: None,
            },
        ]
    }
}

/// What finishing the swipe asks the caller to do with its animations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OrganizerSwipeFinish {
    /// Scrub the paused animations straight to this progress (reduced
    /// motion, or already at the destination).
    ScrubTo(f64),
    /// Cancel the scrub animations and settle from `start` to `destination`
    /// over `duration_ms` with the original's easing, handing the morph to
    /// the compositor.
    Settle {
        start: f64,
        destination: f64,
        duration_ms: f64,
    },
}

/// The progress/disposed state of one swipe animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrganizerSwipeState {
    progress: f64,
    disposed: bool,
}

impl OrganizerSwipeState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn progress(&self) -> f64 {
        self.progress
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// Records a scrubbed progress and returns the animation time in
    /// milliseconds to set on every animation, or `None` once disposed:
    /// cleanup cannot be undone by an asynchronous continuation.
    pub fn update(&mut self, value: f64) -> Option<f64> {
        if self.disposed {
            return None;
        }
        self.progress = value;
        Some(value * 1000.0)
    }

    /// Finishing towards the organizer (`commit`) or back to the page.
    /// `None` once disposed. A settle leaves `progress` where it was, as
    /// the original does; a scrub updates it to the destination.
    pub fn finish(&mut self, commit: bool, reduced: bool) -> Option<OrganizerSwipeFinish> {
        if self.disposed {
            return None;
        }
        let destination = if commit { 1.0 } else { 0.0 };
        if !reduced && self.progress != destination {
            Some(OrganizerSwipeFinish::Settle {
                start: self.progress,
                destination,
                duration_ms: 240.0,
            })
        } else {
            self.update(destination);
            Some(OrganizerSwipeFinish::ScrubTo(destination))
        }
    }

    /// Marks the animation disposed. Returns `true` on the first call, when
    /// the caller releases the page gesture, cancels the animations and
    /// removes the morph classes/styles.
    pub fn dispose(&mut self) -> bool {
        let first = !self.disposed;
        self.disposed = true;
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_accepts_deliberate_pulls_and_flicks_but_rejects_jitter() {
        assert!(should_open_swiped_organizer(120.0, 800.0, 1000.0));
        assert!(should_open_swiped_organizer(50.0, 800.0, 80.0));
        assert!(!should_open_swiped_organizer(20.0, 800.0, 10.0));
        assert!(!should_open_swiped_organizer(50.0, 800.0, 500.0));
        assert!(!should_open_swiped_organizer(0.0, 800.0, 500.0));
    }

    #[test]
    fn progress_clamps_to_the_pull_distance() {
        assert_eq!(organizer_swipe_progress(0.0, 800.0), 0.0);
        assert_eq!(organizer_swipe_progress(-10.0, 800.0), 0.0);
        assert_eq!(organizer_swipe_progress(1000.0, 800.0), 1.0);
        // Short pages measure against 45% of their height, not 320px.
        assert_eq!(organizer_swipe_progress(90.0, 400.0), 0.5);
        assert!(organizer_swipe_progress(f64::NAN, 800.0).is_nan());
    }

    fn geometry() -> OrganizerSwipeGeometry {
        // The rects and region of the JS test: region top 0, bottom 800.
        OrganizerSwipeGeometry::new(
            SwipeRect {
                left: 0.0,
                top: 80.5,
                width: 375.5,
                height: 700.25,
            },
            SwipeRect {
                left: 16.25,
                top: 180.75,
                width: 160.5,
                height: 90.28125,
            },
            0.0,
            800.0,
            6.0,
        )
    }

    #[test]
    fn final_frame_reaches_the_exact_card_bounds() {
        let geometry = geometry();
        assert!(geometry.fills_preview);
        let frame = geometry.page_frame_at(1.0);
        assert_eq!(frame.translate_x, 16.25);
        assert_eq!(frame.translate_y, 100.25);
        assert_eq!(frame.scale, 160.5 / 375.5);
        assert_eq!(frame.corner_radius, 6.0 / (160.5 / 375.5));
        assert_eq!(frame.opacity, 1.0);
        let start = geometry.page_frame_at(0.0);
        assert_eq!(start.translate_x, 0.0);
        assert_eq!(start.scale, 1.0);
        assert_eq!(start.corner_radius, 0.0);
        assert_eq!(start.clip_bottom_from, geometry.visible_bottom);
    }

    #[test]
    fn page_that_does_not_fill_its_card_fades_out() {
        let geometry = OrganizerSwipeGeometry::new(
            SwipeRect {
                left: 0.0,
                top: 0.0,
                width: 400.0,
                height: 200.0,
            },
            SwipeRect {
                left: 0.0,
                top: 0.0,
                width: 200.0,
                height: 300.0,
            },
            0.0,
            800.0,
            0.0,
        );
        assert!(!geometry.fills_preview);
        assert_eq!(geometry.page_frame_at(0.25).opacity, 0.75);
    }

    #[test]
    fn backdrop_frames_insert_the_fully_shown_point() {
        let frames = backdrop_frames(0.0, 1.0);
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].opacity, 0.0);
        assert_eq!(frames[1].offset, Some(BACKDROP_SHOWN));
        assert_eq!(frames[2].opacity, 1.0);
        // Already past the shown point: no interior keyframe.
        assert_eq!(backdrop_frames(0.4, 1.0).len(), 2);
        assert_eq!(backdrop_frames(0.4, 0.0).len(), 3);
        assert_eq!(initial_backdrop_frames(true).len(), 2);
        assert_eq!(initial_backdrop_frames(false).len(), 3);
    }

    #[test]
    fn state_scrubs_settles_and_stays_disposed() {
        let mut state = OrganizerSwipeState::new();
        assert_eq!(state.update(0.4), Some(400.0));
        assert_eq!(
            state.finish(true, false),
            Some(OrganizerSwipeFinish::Settle {
                start: 0.4,
                destination: 1.0,
                duration_ms: 240.0,
            })
        );
        assert!(state.dispose());
        assert!(!state.dispose());
        assert_eq!(state.update(0.1), None);
        assert_eq!(state.finish(true, false), None);

        let mut reduced = OrganizerSwipeState::new();
        reduced.update(0.4);
        assert_eq!(
            reduced.finish(true, true),
            Some(OrganizerSwipeFinish::ScrubTo(1.0))
        );
        assert_eq!(reduced.progress(), 1.0);
    }
}
