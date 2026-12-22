//! Port of the pure decisions in `src/renderer/tabs/capacitorTabPreviews.js`.
//!
//! Caller boundary: Vue watchers and the store, timers, DOM events and
//! layout, the Screenshot plugin, and the preview cache and image storage
//! (already ported) stay with the caller. This module holds the capture
//! scheduling decisions, the restore/discard bookkeeping, viewport and
//! overlay checks, and the screenshot geometry.

/// Stored preview names carry this prefix before the tab ID.
pub const PREVIEW_PREFIX: &str = "preview-";
/// Previews kept in the cache.
pub const CACHE_CAPACITY: usize = 24;
/// Delay before capturing the presented tab, in milliseconds. Page loaders
/// do not mark mobile tabs as loading, so the capture waits for the spinner.
pub const CAPTURE_DELAY_MS: u64 = 600;
/// Widest screenshot requested, in pixels.
pub const MAX_TARGET_WIDTH: f64 = 640.0;
/// Events that can make the presented page look different.
pub const CONTENT_EVENTS: [&str; 5] = ["scroll", "load", "loadeddata", "playing", "seeked"];

/// Storage name of a tab's preview.
pub fn stored_name(tab_id: &str) -> String {
    format!("{PREVIEW_PREFIX}{tab_id}")
}

/// Tab ID of a stored preview name: the prefix length is sliced off,
/// whatever the name holds.
pub fn tab_id_of_stored(name: &str) -> &str {
    name.get(PREVIEW_PREFIX.len()..).unwrap_or("")
}

/// Whether previews start at all: a Capacitor build with the Screenshot
/// plugin. Otherwise initialization is a no-op whose dispose does nothing.
pub fn starts(is_capacitor: bool, screenshot_plugin_available: bool) -> bool {
    is_capacitor && screenshot_plugin_available
}

/// Whether any gesture pauses previews in the app: the header's page swipe,
/// the tab organizer pull, or its prewarm.
pub fn gesture_pauses(page_swipe: bool, organizer_swipe: bool, organizer_prewarming: bool) -> bool {
    page_swipe || organizer_swipe || organizer_prewarming
}

/// Whether the presented tab can be captured now. `tab_can_capture` is the
/// cache's own check over the store and app visibility.
pub fn can_capture(page_swipe: bool, tab_can_capture: bool, visible_overlay: bool) -> bool {
    !page_swipe && tab_can_capture && !visible_overlay
}

/// What a scheduled capture does when its timer fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureStep {
    /// Capture is not allowed now; nothing stays pending.
    Skip,
    /// The presented tab is still loading: keep the last-seen preview and
    /// try again after the delay, still pending.
    RetryLater,
    /// Capture the presented tab.
    Capture,
}

pub fn capture_step(can_capture: bool, presented_tab_loading: bool) -> CaptureStep {
    if !can_capture {
        return CaptureStep::Skip;
    }
    if presented_tab_loading {
        return CaptureStep::RetryLater;
    }
    CaptureStep::Capture
}

/// Bookkeeping shared by scheduling, discarding, and restoring previews.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewState {
    /// Whether a timer will capture the presented tab.
    pub capture_pending: bool,
    /// Bumped whenever previews are discarded, so a slow disk read cannot
    /// bring them back.
    pub discard_revision: u64,
}

impl PreviewState {
    pub fn new() -> PreviewState {
        PreviewState::default()
    }

    /// Schedules a capture: invalidate the cache, restart the timer.
    pub fn schedule(&mut self) {
        self.capture_pending = true;
    }

    /// Discards the previews and invalidates any restore in flight.
    pub fn discard(&mut self) {
        self.discard_revision += 1;
    }

    /// Preparing for the tab organizer: open from the last-seen preview
    /// without a native capture on the input path, discarding pending
    /// captures before the overlay or animation can paint.
    pub fn prepare_for_organizer(&mut self) {
        self.capture_pending = false;
    }

    /// Whether a restore that started at `restore_revision` may apply:
    /// not disposed, no discard since, and previews still shown.
    pub fn restore_applies(
        &self,
        disposed: bool,
        restore_revision: u64,
        show_tab_previews: bool,
    ) -> bool {
        !disposed && restore_revision == self.discard_revision && show_tab_previews
    }
}

/// What the show-previews setting turning off does; turning on does nothing
/// here, the main watcher schedules a capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnabledChange {
    Nothing,
    /// Discard the previews and remove the stored images.
    DiscardAndRemoveStored,
}

pub fn enabled_change(show_tab_previews: bool) -> EnabledChange {
    if show_tab_previews {
        EnabledChange::Nothing
    } else {
        EnabledChange::DiscardAndRemoveStored
    }
}

/// Watch key of one tab, so route, loading, and reload changes reschedule.
pub fn tab_watch_key(
    id: &str,
    route_full_path: &str,
    is_loading: bool,
    refresh_key: &str,
    load_state: &str,
) -> String {
    format!("{id}:{route_full_path}:{is_loading}:{refresh_key}:{load_state}")
}

/// What a content event does. While a capture is pending anyway, or on
/// scroll, it only postpones the capture. Otherwise the target is measured
/// together with the others in the next frame, since many thumbnails load
/// at once and measuring each would lay out the page every time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentEvent {
    Schedule,
    MeasureNextFrame,
}

pub fn content_event(
    capture_pending: bool,
    event_type: &str,
    target_is_element: bool,
) -> ContentEvent {
    if capture_pending || event_type == "scroll" || !target_is_element {
        ContentEvent::Schedule
    } else {
        ContentEvent::MeasureNextFrame
    }
}

/// A measured rectangle, as `getBoundingClientRect` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
    pub width: f64,
}

/// Whether an element can change the screenshot: connected, rendered, and
/// intersecting the viewport. Images and videos outside it, including
/// background tabs and below-the-fold lazy loading, cannot.
pub fn in_viewport(
    is_connected: bool,
    is_rendered: bool,
    rect: Rect,
    inner_width: f64,
    inner_height: f64,
) -> bool {
    is_connected
        && is_rendered
        && rect.bottom > 0.0
        && rect.right > 0.0
        && rect.top < inner_height
        && rect.left < inner_width
}

/// One candidate overlay element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayCandidate {
    pub is_rendered: bool,
    pub width: f64,
    pub visibility_hidden: bool,
}

/// Whether any dialog, menu, or settings window is visibly open. Overlays
/// left open in a background tab keep their layout, so size alone does not
/// tell; rendered and visibility checks decide.
pub fn has_visible_overlay(candidates: &[OverlayCandidate]) -> bool {
    candidates.iter().any(|candidate| {
        candidate.is_rendered && candidate.width > 0.0 && !candidate.visibility_hidden
    })
}

/// Screenshot request geometry for a capture region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screenshot {
    pub width: f64,
    pub height: f64,
    /// Region top as a share of the window height.
    pub top: f64,
    /// Crop height as a share of the window height.
    pub crop_height: f64,
}

/// Geometry for capturing a region of `width` by `height` starting at
/// `top`, or `None` for an empty region. The crop is at most 16:9 and the
/// screenshot at most [`MAX_TARGET_WIDTH`] wide, keeping the aspect.
pub fn screenshot(width: f64, top: f64, height: f64, inner_height: f64) -> Option<Screenshot> {
    if height <= 0.0 || width <= 0.0 {
        return None;
    }
    let target_width = MAX_TARGET_WIDTH.min(width.round());
    let crop_height = height.min(width * 9.0 / 16.0);
    Some(Screenshot {
        width: target_width,
        height: (target_width * crop_height / width).round().max(1.0),
        top: top / inner_height,
        crop_height: crop_height / inner_height,
    })
}

/// Whether a taken screenshot is kept: an overlay that appeared meanwhile
/// discards it.
pub fn keep_screenshot(visible_overlay_after: bool) -> bool {
    !visible_overlay_after
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_names_round_trip() {
        assert_eq!(stored_name("tab1"), "preview-tab1");
        assert_eq!(tab_id_of_stored("preview-tab1"), "tab1");
        assert_eq!(tab_id_of_stored("preview-"), "");
        assert_eq!(tab_id_of_stored("short"), "");
    }

    #[test]
    fn start_and_gesture_decisions() {
        assert!(starts(true, true));
        assert!(!starts(true, false));
        assert!(!starts(false, true));
        assert!(gesture_pauses(false, false, true));
        assert!(!gesture_pauses(false, false, false));
        assert!(can_capture(false, true, false));
        assert!(!can_capture(true, true, false));
        assert!(!can_capture(false, false, false));
        assert!(!can_capture(false, true, true));
    }

    #[test]
    fn capture_step_waits_for_loading_tabs() {
        assert_eq!(capture_step(false, false), CaptureStep::Skip);
        assert_eq!(capture_step(false, true), CaptureStep::Skip);
        assert_eq!(capture_step(true, true), CaptureStep::RetryLater);
        assert_eq!(capture_step(true, false), CaptureStep::Capture);
    }

    #[test]
    fn discard_invalidates_a_restore_in_flight() {
        let mut state = PreviewState::new();
        let revision = state.discard_revision;
        assert!(state.restore_applies(false, revision, true));
        state.discard();
        assert!(!state.restore_applies(false, revision, true));
        assert!(state.restore_applies(false, state.discard_revision, true));
        assert!(!state.restore_applies(true, state.discard_revision, true));
        assert!(!state.restore_applies(false, state.discard_revision, false));

        state.schedule();
        assert!(state.capture_pending);
        state.prepare_for_organizer();
        assert!(!state.capture_pending);
        assert_eq!(enabled_change(true), EnabledChange::Nothing);
        assert_eq!(enabled_change(false), EnabledChange::DiscardAndRemoveStored);
    }

    #[test]
    fn tab_watch_key_matches_the_original_format() {
        assert_eq!(
            tab_watch_key("t1", "/watch/abc", true, "3", "loaded"),
            "t1:/watch/abc:true:3:loaded"
        );
        assert_eq!(
            tab_watch_key("t1", "/", false, "0", "idle"),
            "t1:/:false:0:idle"
        );
    }

    #[test]
    fn content_events_postpone_or_measure() {
        assert_eq!(content_event(true, "load", true), ContentEvent::Schedule);
        assert_eq!(content_event(false, "scroll", true), ContentEvent::Schedule);
        assert_eq!(content_event(false, "load", false), ContentEvent::Schedule);
        assert_eq!(
            content_event(false, "loadeddata", true),
            ContentEvent::MeasureNextFrame
        );
    }

    #[test]
    fn viewport_intersection_edges() {
        let rect = Rect {
            top: 0.0,
            right: 100.0,
            bottom: 100.0,
            left: 0.0,
            width: 100.0,
        };
        assert!(in_viewport(true, true, rect, 400.0, 800.0));
        assert!(!in_viewport(false, true, rect, 400.0, 800.0));
        assert!(!in_viewport(true, false, rect, 400.0, 800.0));
        // Touching the edge from outside does not intersect.
        assert!(!in_viewport(
            true,
            true,
            Rect {
                bottom: 0.0,
                ..rect
            },
            400.0,
            800.0
        ));
        assert!(!in_viewport(
            true,
            true,
            Rect { right: 0.0, ..rect },
            400.0,
            800.0
        ));
        assert!(!in_viewport(
            true,
            true,
            Rect { top: 800.0, ..rect },
            400.0,
            800.0
        ));
        assert!(!in_viewport(
            true,
            true,
            Rect {
                left: 400.0,
                ..rect
            },
            400.0,
            800.0
        ));
        // Partially visible counts.
        assert!(in_viewport(
            true,
            true,
            Rect {
                top: -50.0,
                left: -50.0,
                ..rect
            },
            400.0,
            800.0
        ));
    }

    #[test]
    fn visible_overlay_needs_rendered_width_and_visibility() {
        let hidden = OverlayCandidate {
            is_rendered: true,
            width: 200.0,
            visibility_hidden: true,
        };
        let background = OverlayCandidate {
            is_rendered: false,
            width: 200.0,
            visibility_hidden: false,
        };
        let visible = OverlayCandidate {
            is_rendered: true,
            width: 200.0,
            visibility_hidden: false,
        };
        assert!(!has_visible_overlay(&[]));
        assert!(!has_visible_overlay(&[hidden, background]));
        assert!(has_visible_overlay(&[hidden, visible]));
        assert!(!keep_screenshot(true));
        assert!(keep_screenshot(false));
    }

    #[test]
    fn screenshot_geometry_caps_width_and_aspect() {
        assert_eq!(screenshot(0.0, 0.0, 100.0, 800.0), None);
        assert_eq!(screenshot(100.0, 0.0, 0.0, 800.0), None);
        assert_eq!(screenshot(-100.0, 0.0, 100.0, 800.0), None);

        let shot = screenshot(1280.0, 80.0, 800.0, 800.0).expect("region");
        assert_eq!(shot.width, 640.0);
        // Crop is 1280 * 9/16 = 720, scaled to 640 wide gives 360.
        assert_eq!(shot.height, 360.0);
        assert_eq!(shot.top, 0.1);
        assert_eq!(shot.crop_height, 0.9);

        // A short region keeps its own height.
        let shot = screenshot(400.0, 0.0, 100.0, 800.0).expect("region");
        assert_eq!(shot.width, 400.0);
        assert_eq!(shot.height, 100.0);
        assert_eq!(shot.crop_height, 0.125);

        // Rounding and the one-pixel floor, as Math.round and Math.max do.
        let shot = screenshot(400.6, 0.0, 10.0, 800.0).expect("region");
        assert_eq!(shot.width, 401.0);
        let shot = screenshot(1000.0, 0.0, 1.0, 800.0).expect("region");
        assert_eq!(shot.height, 1.0);
    }
}
