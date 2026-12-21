//! Scroll clamping for themed scrollers, ported from
//! `src/renderer/composables/useScrollClamp.js`. The unit tests mirror
//! `tests/unit/use-scroll-clamp.test.mjs`.
//!
//! The Vue watcher, `ResizeObserver` and animation frame stay with the
//! caller, which drives this state machine: each watcher run is a
//! [`WatchRun`] that resumes after the next tick, and only a run that was
//! not superseded in the meantime may install its observer. Clamping itself
//! (`clampOverlayScrollTop`) is the caller's, run when [`ScrollClamp`]
//! reports a frame is due.

/// One watcher run, identified by the elements it saw. Element identity is
/// the caller's: `None` is a missing scroller or content element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchRun {
    generation: u64,
    scroller: Option<u64>,
    content: Option<u64>,
}

/// The clamp state for one scroller/content pair.
#[derive(Debug, Default)]
pub struct ScrollClamp {
    generation: u64,
    observer_installed: bool,
    frame_pending: bool,
    scroller: Option<u64>,
    content: Option<u64>,
    enabled: bool,
}

impl ScrollClamp {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    /// The watcher fired for these elements. Any previous observer is
    /// disconnected right away; the returned run resumes after the next
    /// tick, unless [`ScrollClamp::cleanup`] supersedes it first. Returns
    /// the run and whether an observer was disconnected.
    pub fn watch(&mut self, scroller: Option<u64>, content: Option<u64>) -> (WatchRun, bool) {
        self.generation += 1;
        self.scroller = scroller;
        self.content = content;
        let disconnected = self.observer_installed;
        self.observer_installed = false;
        (
            WatchRun {
                generation: self.generation,
                scroller,
                content,
            },
            disconnected,
        )
    }

    /// The watcher cleanup for a run: it can no longer install an observer,
    /// and the current observer is disconnected.
    pub fn cleanup(&mut self, run: WatchRun) -> bool {
        if run.generation == self.generation {
            self.generation += 1;
        }
        let disconnected = self.observer_installed;
        self.observer_installed = false;
        disconnected
    }

    /// A run resumed after the next tick. Returns whether the caller must
    /// create a `ResizeObserver` observing both elements and schedule a
    /// clamp: a superseded run, or one missing an element, installs
    /// nothing.
    pub fn resume(&mut self, run: WatchRun) -> bool {
        if run.generation != self.generation || run.scroller.is_none() || run.content.is_none() {
            return false;
        }
        self.observer_installed = true;
        self.schedule_clamp();
        true
    }

    pub fn observer_installed(&self) -> bool {
        self.observer_installed
    }

    /// The observer reported a resize: the caller runs its `onResize`
    /// first, then this schedules the clamp for the next frame.
    pub fn resized(&mut self) {
        self.schedule_clamp();
    }

    /// Schedule a clamp for the next frame, for changes the observer
    /// cannot see. A frame already pending is cancelled and re-requested,
    /// as in the JS.
    pub fn schedule_clamp(&mut self) {
        self.frame_pending = true;
    }

    /// The animation frame fired. Returns the elements to clamp, or `None`
    /// when an element is gone or clamping is disabled in this layout.
    pub fn run_frame(&mut self) -> Option<(u64, u64)> {
        if !self.frame_pending {
            return None;
        }
        self.frame_pending = false;
        match (self.scroller, self.content, self.enabled) {
            (Some(scroller), Some(content), true) => Some((scroller, content)),
            _ => None,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Unmounting disconnects the observer and cancels the pending frame.
    pub fn unmount(&mut self) -> bool {
        let disconnected = self.observer_installed;
        self.observer_installed = false;
        self.frame_pending = false;
        disconnected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_superseded_scroll_clamp_watcher_cannot_install_a_stale_observer() {
        let mut clamp = ScrollClamp::new(true);
        let mut observers = 0;

        let (stale, _) = clamp.watch(Some(1), Some(2));
        clamp.cleanup(stale);
        let (current, _) = clamp.watch(Some(1), Some(2));

        // The stale run resumes first and must install nothing.
        if clamp.resume(stale) {
            observers += 1;
        }
        assert_eq!(observers, 0);

        if clamp.resume(current) {
            observers += 1;
        }
        assert_eq!(observers, 1);
        assert!(clamp.observer_installed());
    }
}
