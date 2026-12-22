//! Port of the pure bookkeeping in
//! `src/renderer/components/CommentSection/commentThreads.js`: the shared
//! near-viewport observer, the filtered-thread line observer, and the
//! directive transitions that bind them.
//!
//! Caller boundary: Vue injection keys and the directive registration, the
//! `IntersectionObserver`/`ResizeObserver` themselves, DOM measurement
//! (`getBoundingClientRect`, connector lookup), style writes, and
//! `requestAnimationFrame` all stay with the caller. Elements are opaque
//! IDs here; the caller creates an observer when a plan says so, forwards
//! observer entries in, reads every measurement before applying any inset
//! (so the threads cost one layout together), and runs the flush when its
//! animation frame fires.
//!
//! No JS unit test covers this module, so the tests below follow the source
//! branches directly.

/// Injection-key names, for the caller's Vue `provide`/`inject`.
pub const COMMENT_THREAD_KEY: &str = "commentThread";
pub const COMMENT_THREAD_NEAR_KEY: &str = "commentThreadNear";

/// As far ahead as windowed lists render, so the times are current before
/// they scroll into view. The scroll margin extends it into the fullscreen
/// dock and the phone sheet, which scroll the comments themselves.
pub const WINDOWED_LIST_OVERSCAN_PX: u32 = 800;
pub const NEAR_VIEWPORT_MARGIN: &str = "800px 0px";

/// The custom property that ends a filtered thread's line at its last
/// shown reply.
pub const THREAD_LINE_INSET: &str = "--filtered-comment-thread-line-inset-block-end";

/// What observing or unobserving asks the caller to do with the shared
/// observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserverAction {
    /// Nothing: already observed, or never was.
    None,
    /// Create the shared observer, then observe this element.
    CreateAndObserve,
    /// Observe this element on the existing observer.
    Observe,
    /// Unobserve this element; others remain.
    Unobserve,
    /// Unobserve this element and disconnect: it was the last one.
    UnobserveAndDisconnect,
}

/// Every thread shares one intersection observer reporting whether it is
/// near the viewport, so relative times only follow the clock while they
/// can be seen.
#[derive(Clone, Debug, Default)]
pub struct NearViewport {
    observed: Vec<String>,
}

impl NearViewport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(&mut self, element: &str) -> ObserverAction {
        if self.observed.iter().any(|id| id == element) {
            // The source replaces the callback and observes again; the
            // count it keeps would then need two stops. Callers observe
            // once per element, so a repeat is a no-op here.
            return ObserverAction::None;
        }
        let action = if self.observed.is_empty() {
            ObserverAction::CreateAndObserve
        } else {
            ObserverAction::Observe
        };
        self.observed.push(element.to_string());
        action
    }

    /// Stops observing. The returned stop function in the source is safe
    /// to call twice: the second call does nothing.
    pub fn unobserve(&mut self, element: &str) -> ObserverAction {
        let Some(index) = self.observed.iter().position(|id| id == element) else {
            return ObserverAction::None;
        };
        self.observed.remove(index);
        if self.observed.is_empty() {
            ObserverAction::UnobserveAndDisconnect
        } else {
            ObserverAction::Unobserve
        }
    }

    /// Forwards observer entries to the callbacks still registered:
    /// entries for elements unobserved meanwhile are dropped.
    pub fn dispatch(&self, entries: &[(String, bool)]) -> Vec<(String, bool)> {
        entries
            .iter()
            .filter(|(element, _)| self.observed.contains(element))
            .cloned()
            .collect()
    }
}

/// Threads whose filtered thread line follows their size, sharing one
/// resize observer. A thread's replies can move without changing its size,
/// so updates also schedule a measurement on the next animation frame.
#[derive(Clone, Debug, Default)]
pub struct ThreadLines {
    observed: Vec<String>,
    pending: Vec<String>,
    frame_scheduled: bool,
}

impl ThreadLines {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_observed(&self, element: &str) -> bool {
        self.observed.iter().any(|id| id == element)
    }

    /// Observing reports each thread's size once, which measures its line.
    pub fn observe(&mut self, element: &str) -> ObserverAction {
        if self.is_observed(element) {
            return ObserverAction::None;
        }
        let action = if self.observed.is_empty() {
            ObserverAction::CreateAndObserve
        } else {
            ObserverAction::Observe
        };
        self.observed.push(element.to_string());
        action
    }

    pub fn unobserve(&mut self, element: &str) -> ObserverAction {
        self.pending.retain(|id| id != element);
        let Some(index) = self.observed.iter().position(|id| id == element) else {
            return ObserverAction::None;
        };
        self.observed.remove(index);
        if self.observed.is_empty() {
            ObserverAction::UnobserveAndDisconnect
        } else {
            ObserverAction::Unobserve
        }
    }

    /// Schedules a measurement; returns `true` when the caller should
    /// request the animation frame (only the first schedule per frame
    /// does, however many threads queue up).
    pub fn schedule(&mut self, element: &str) -> bool {
        if !self.pending.iter().any(|id| id == element) {
            self.pending.push(element.to_string());
        }
        if self.frame_scheduled {
            false
        } else {
            self.frame_scheduled = true;
            true
        }
    }

    /// The animation frame fired: the queued threads to measure now.
    pub fn flush(&mut self) -> Vec<String> {
        self.frame_scheduled = false;
        std::mem::take(&mut self.pending)
    }
}

/// What a directive hook asks the caller to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectiveAction {
    None,
    Observe(ObserverAction),
    /// Already observed: schedule a line measurement on the next frame.
    Schedule,
    /// Unobserve and remove the inset property.
    UnobserveAndClear(ObserverAction),
    /// Unobserve only; the element is going away.
    Unobserve(ObserverAction),
}

/// Binds whether the thread's line follows the filtered replies: the
/// `vFilteredCommentThreadLine` directive's mounted/updated/unmounted.
pub fn directive_mounted(lines: &mut ThreadLines, element: &str, value: bool) -> DirectiveAction {
    if value {
        DirectiveAction::Observe(lines.observe(element))
    } else {
        DirectiveAction::None
    }
}

pub fn directive_updated(lines: &mut ThreadLines, element: &str, value: bool) -> DirectiveAction {
    if !value {
        DirectiveAction::UnobserveAndClear(lines.unobserve(element))
    } else if lines.is_observed(element) {
        lines.schedule(element);
        DirectiveAction::Schedule
    } else {
        DirectiveAction::Observe(lines.observe(element))
    }
}

pub fn directive_unmounted(lines: &mut ThreadLines, element: &str) -> DirectiveAction {
    DirectiveAction::Unobserve(lines.unobserve(element))
}

/// One thread's measurement, read by the caller before any line changes:
/// the element's bottom and its last shown reply connector's top, when it
/// has one.
#[derive(Clone, Debug, PartialEq)]
pub struct LineMeasurement {
    pub element: String,
    pub element_bottom: f64,
    pub last_connector_top: Option<f64>,
}

/// The inset that ends the line at the last shown reply, or `None` to
/// remove the property when no reply connector is shown.
pub fn thread_line_inset(measurement: &LineMeasurement) -> Option<String> {
    measurement
        .last_connector_top
        .map(|top| format!("{}px", measurement.element_bottom - top))
}

/// Plans the inset writes for a batch of measurements: threads no longer
/// observed are skipped, the rest keep their order. The caller reads all
/// measurements first, then applies these writes.
pub fn plan_thread_lines(
    lines: &ThreadLines,
    measurements: &[LineMeasurement],
) -> Vec<(String, Option<String>)> {
    measurements
        .iter()
        .filter(|measurement| lines.is_observed(&measurement.element))
        .map(|measurement| (measurement.element.clone(), thread_line_inset(measurement)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_viewport_shares_one_observer_until_the_last_thread() {
        let mut near = NearViewport::new();
        assert_eq!(near.observe("a"), ObserverAction::CreateAndObserve);
        assert_eq!(near.observe("b"), ObserverAction::Observe);
        assert_eq!(near.observe("a"), ObserverAction::None, "already observed");
        assert_eq!(
            near.dispatch(&[
                ("a".into(), true),
                ("gone".into(), true),
                ("b".into(), false)
            ]),
            vec![("a".into(), true), ("b".into(), false)]
        );
        assert_eq!(near.unobserve("a"), ObserverAction::Unobserve);
        assert_eq!(
            near.unobserve("a"),
            ObserverAction::None,
            "stopping twice is safe"
        );
        assert_eq!(near.unobserve("b"), ObserverAction::UnobserveAndDisconnect);
        assert_eq!(
            near.observe("c"),
            ObserverAction::CreateAndObserve,
            "a fresh observer"
        );
    }

    #[test]
    fn thread_lines_schedule_one_frame_for_many_threads() {
        let mut lines = ThreadLines::new();
        assert_eq!(lines.observe("a"), ObserverAction::CreateAndObserve);
        assert_eq!(lines.observe("b"), ObserverAction::Observe);
        assert_eq!(lines.observe("a"), ObserverAction::None);
        assert!(lines.schedule("a"), "first schedule requests the frame");
        assert!(!lines.schedule("b"));
        assert!(!lines.schedule("a"), "already queued");
        assert_eq!(lines.flush(), vec!["a", "b"]);
        assert!(lines.schedule("b"), "the next frame can be requested again");
        // Unobserving drops a queued measurement.
        assert_eq!(lines.unobserve("b"), ObserverAction::Unobserve);
        assert!(lines.flush().is_empty());
        assert_eq!(lines.unobserve("a"), ObserverAction::UnobserveAndDisconnect);
        assert_eq!(lines.unobserve("a"), ObserverAction::None);
    }

    #[test]
    fn directive_binds_and_unbinds_the_line() {
        let mut lines = ThreadLines::new();
        assert_eq!(
            directive_mounted(&mut lines, "a", false),
            DirectiveAction::None
        );
        assert_eq!(
            directive_mounted(&mut lines, "a", true),
            DirectiveAction::Observe(ObserverAction::CreateAndObserve)
        );
        assert_eq!(
            directive_updated(&mut lines, "a", true),
            DirectiveAction::Schedule
        );
        assert_eq!(lines.flush(), vec!["a"]);
        assert_eq!(
            directive_updated(&mut lines, "a", false),
            DirectiveAction::UnobserveAndClear(ObserverAction::UnobserveAndDisconnect)
        );
        assert_eq!(
            directive_updated(&mut lines, "a", true),
            DirectiveAction::Observe(ObserverAction::CreateAndObserve),
            "turning it back on observes again"
        );
        assert_eq!(
            directive_unmounted(&mut lines, "a"),
            DirectiveAction::Unobserve(ObserverAction::UnobserveAndDisconnect)
        );
    }

    #[test]
    fn inset_ends_the_line_at_the_last_shown_reply() {
        let mut lines = ThreadLines::new();
        lines.observe("a");
        lines.observe("b");
        let measurements = vec![
            LineMeasurement {
                element: "a".into(),
                element_bottom: 500.0,
                last_connector_top: Some(420.5),
            },
            LineMeasurement {
                element: "b".into(),
                element_bottom: 300.0,
                last_connector_top: None,
            },
            LineMeasurement {
                element: "gone".into(),
                element_bottom: 100.0,
                last_connector_top: Some(90.0),
            },
        ];
        assert_eq!(
            plan_thread_lines(&lines, &measurements),
            vec![
                ("a".to_string(), Some("79.5px".to_string())),
                ("b".to_string(), None),
            ],
            "no connector removes the property; unobserved threads are skipped"
        );
    }

    #[test]
    fn margin_matches_the_windowed_list_overscan() {
        assert_eq!(
            NEAR_VIEWPORT_MARGIN,
            format!("{WINDOWED_LIST_OVERSCAN_PX}px 0px")
        );
    }
}
