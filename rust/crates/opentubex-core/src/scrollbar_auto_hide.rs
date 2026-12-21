//! Scrollbars that show while the pointer moves or the content scrolls and
//! hide once both rest, ported from
//! `src/renderer/helpers/scrollbarAutoHide.js`. The unit tests below mirror
//! `tests/unit/scrollbar-auto-hide.test.mjs`.
//!
//! There is no DOM or timer here: methods return `Some(hidden)` only on a
//! visibility transition (so scroll frames never rewrite the bars' classes)
//! for the caller to toggle [`HIDDEN_CLASS`] with, and
//! [`ScrollbarAutoHide::hide_deadline`] tells the caller when to call
//! [`ScrollbarAutoHide::on_timer`]. Times are milliseconds from any clock
//! the caller chooses.

pub const HIDDEN_CLASS: &str = "app-scrollbar-idle";
pub const AUTO_HIDE_DELAY_MS: i64 = 1300;

#[derive(Debug, Clone)]
pub struct ScrollbarAutoHide {
    hidden: bool,
    hide_deadline: Option<i64>,
    active_pointer: Option<i64>,
    document_listeners_attached: bool,
    removed: bool,
}

impl Default for ScrollbarAutoHide {
    fn default() -> Self {
        Self::new().0
    }
}

impl ScrollbarAutoHide {
    /// Starts hidden, as the original's first `setHidden(true)`; the second
    /// value is that initial transition for the caller to apply.
    pub fn new() -> (Self, Option<bool>) {
        (
            Self {
                hidden: true,
                hide_deadline: None,
                active_pointer: None,
                document_listeners_attached: false,
                removed: false,
            },
            Some(true),
        )
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// When the pending hide timer fires, if any.
    pub fn hide_deadline(&self) -> Option<i64> {
        self.hide_deadline
    }

    /// Whether the caller should have the document-level pointerup and
    /// pointercancel listeners (capture, so they also see a page drag
    /// handler's stopped events) attached.
    pub fn document_listeners_attached(&self) -> bool {
        self.document_listeners_attached
    }

    fn set_hidden(&mut self, value: bool) -> Option<bool> {
        if self.hidden == value {
            return None;
        }
        self.hidden = value;
        Some(value)
    }

    fn show(&mut self, now: i64) -> Option<bool> {
        let transition = self.set_hidden(false);
        self.hide_deadline = Some(now + AUTO_HIDE_DELAY_MS);
        transition
    }

    /// Pointer movement over the host, or a pointer leaving a scrollbar.
    pub fn on_pointer_move(&mut self, pointer_type: &str, now: i64) -> Option<bool> {
        if self.removed || !(pointer_type == "mouse" || pointer_type == "pen") {
            return None;
        }
        self.show(now)
    }

    /// The scroll event element scrolled.
    pub fn on_scroll(&mut self, now: i64) -> Option<bool> {
        if self.removed {
            return None;
        }
        self.show(now)
    }

    /// A pointer pressed a scrollbar.
    pub fn on_pointer_down(
        &mut self,
        button: i64,
        is_primary: bool,
        pointer_id: i64,
        now: i64,
    ) -> Option<bool> {
        if self.removed || button != 0 || !is_primary {
            return None;
        }
        self.active_pointer = Some(pointer_id);
        self.document_listeners_attached = true;
        self.show(now)
    }

    /// pointerup or pointercancel on the document, or lostpointercapture
    /// on a scrollbar.
    pub fn on_pointer_end(&mut self, pointer_id: i64, now: i64) -> Option<bool> {
        if self.removed || self.active_pointer != Some(pointer_id) {
            return None;
        }
        self.active_pointer = None;
        self.document_listeners_attached = false;
        self.show(now)
    }

    /// The hide timer elapsed; a held scrollbar stays visible.
    pub fn on_timer(&mut self, now: i64) -> Option<bool> {
        if self.removed || self.hide_deadline.is_none_or(|deadline| now < deadline) {
            return None;
        }
        self.hide_deadline = None;
        if self.active_pointer.is_none() {
            self.set_hidden(true)
        } else {
            None
        }
    }

    /// Removes the listeners and the pending hide timer.
    pub fn remove(&mut self) {
        self.hide_deadline = None;
        self.document_listeners_attached = false;
        self.removed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two fake scrollbars recording class writes, like the JavaScript
    /// test's `classList.toggle` stubs, driven by a fake clock.
    struct Setup {
        auto_hide: ScrollbarAutoHide,
        now: i64,
        classes: [bool; 2],
        writes: Vec<bool>,
    }

    impl Setup {
        fn new() -> Self {
            let (auto_hide, initial) = ScrollbarAutoHide::new();
            let mut setup = Self {
                auto_hide,
                now: 0,
                classes: [false; 2],
                writes: Vec::new(),
            };
            setup.apply(initial);
            setup
        }

        fn apply(&mut self, transition: Option<bool>) {
            if let Some(hidden) = transition {
                for class in &mut self.classes {
                    self.writes.push(hidden);
                    *class = hidden;
                }
            }
        }

        fn tick(&mut self, ms: i64) {
            self.now += ms;
            if self
                .auto_hide
                .hide_deadline()
                .is_some_and(|deadline| deadline <= self.now)
            {
                let transition = self.auto_hide.on_timer(self.now);
                self.apply(transition);
            }
        }

        fn classes_size(&self) -> usize {
            usize::from(self.classes[0])
        }
    }

    #[test]
    fn a_held_scrollbar_stays_visible_until_pointerup_and_the_idle_delay() {
        held_scrollbar("pointerup");
    }

    #[test]
    fn a_held_scrollbar_stays_visible_until_lostpointercapture_and_the_idle_delay() {
        held_scrollbar("lostpointercapture");
    }

    fn held_scrollbar(ending: &str) {
        let mut setup = Setup::new();
        let transition = setup.auto_hide.on_pointer_down(0, true, 1, setup.now);
        setup.apply(transition);
        setup.tick(3000);
        assert_eq!(setup.classes_size(), 0);
        // Another pointer ending does not release the held scrollbar; both
        // endings reach the same handler, on the document or the bar.
        let _ = ending;
        let transition = setup.auto_hide.on_pointer_end(2, setup.now);
        setup.apply(transition);
        setup.tick(1300);
        assert_eq!(setup.classes_size(), 0);
        let transition = setup.auto_hide.on_pointer_end(1, setup.now);
        setup.apply(transition);
        setup.tick(1299);
        assert_eq!(setup.classes_size(), 0);
        setup.tick(1);
        assert_eq!(setup.classes_size(), 1);
        // Only visibility transitions touched the bars: the initial hide,
        // the show on pointerdown, and the final hide, once per bar.
        assert_eq!(setup.writes, [true, true, false, false, true, true]);
    }
}
