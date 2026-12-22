//! Port of the open/close watcher logic of
//! `src/renderer/components/FtPhonePanel/FtPhonePanel.vue`, as exercised by
//! `tests/unit/phone-panel.test.mjs`.
//!
//! The caller owns the DOM and Vue: it reports the scroller's `scrollTop`
//! (or `None` once unmounted), waits for `nextTick` after opening, then asks
//! [`PhonePanel::finish_open_tick`] whether restoring is still valid before
//! applying `restoreOverlayScrollTop` and clamping. It also emits the
//! `close` event when [`PhonePanel::handle_closed`] says so.

/// What the caller should do after an `open` change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OpenChange {
    /// Nothing: the panel closed and its reading position was saved.
    Closed,
    /// Wait for the DOM update, then check `finish_open_tick` before
    /// restoring this reading position.
    RestoreAfterTick { reading_position: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhonePanel {
    open: bool,
    panel_rendered: bool,
    reading_position: f64,
}

impl PhonePanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn panel_rendered(&self) -> bool {
        self.panel_rendered
    }

    pub fn reading_position(&self) -> f64 {
        self.reading_position
    }

    /// The `watch(() => props.open, ...)` callback. `scroller_scroll_top`
    /// is the scroller element's current `scrollTop`, or `None` when there
    /// is no scroller element.
    pub fn on_open_change(&mut self, open: bool, scroller_scroll_top: Option<f64>) -> OpenChange {
        self.open = open;
        if open {
            self.panel_rendered = true;
            OpenChange::RestoreAfterTick {
                reading_position: self.reading_position,
            }
        } else {
            self.reading_position = scroller_scroll_top.unwrap_or(0.0);
            OpenChange::Closed
        }
    }

    /// After the DOM update following an open: restore only if the panel is
    /// still open and the scroller element still exists. Closing or
    /// unmounting during the update stops the restoration.
    pub fn finish_open_tick(&self, scroller_present: bool) -> bool {
        self.open && scroller_present
    }

    /// The sheet finished closing. Returns whether the caller should emit
    /// `close` with `'presentation'`: the sheet closed without being
    /// dismissed, for example because it was disabled, which pages can tell
    /// from a user closing the panel.
    pub fn handle_closed(&mut self) -> bool {
        self.panel_rendered = false;
        self.open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/phone-panel.test.mjs: restoration stops after a
    // close during the DOM update.
    #[test]
    fn restoration_stops_after_close_during_dom_update() {
        let mut panel = PhonePanel::new();
        panel.reading_position = 100.0;
        let change = panel.on_open_change(true, Some(0.0));
        assert_eq!(
            change,
            OpenChange::RestoreAfterTick {
                reading_position: 100.0
            }
        );
        assert!(panel.panel_rendered());
        // The panel closes before the update finishes.
        panel.on_open_change(false, Some(0.0));
        assert!(!panel.finish_open_tick(true));
    }

    // Mirrors tests/unit/phone-panel.test.mjs: restoration stops after an
    // unmount during the DOM update.
    #[test]
    fn restoration_stops_after_unmount_during_dom_update() {
        let mut panel = PhonePanel::new();
        panel.reading_position = 100.0;
        panel.on_open_change(true, Some(0.0));
        // The scroller is gone by the time the update finishes.
        assert!(!panel.finish_open_tick(false));
    }

    #[test]
    fn restoration_runs_when_still_open_with_scroller() {
        let mut panel = PhonePanel::new();
        panel.on_open_change(true, Some(0.0));
        assert!(panel.finish_open_tick(true));
    }

    #[test]
    fn closing_saves_reading_position_for_next_open() {
        let mut panel = PhonePanel::new();
        panel.on_open_change(true, Some(0.0));
        assert_eq!(panel.on_open_change(false, Some(240.0)), OpenChange::Closed);
        assert_eq!(panel.reading_position(), 240.0);
        assert_eq!(
            panel.on_open_change(true, Some(0.0)),
            OpenChange::RestoreAfterTick {
                reading_position: 240.0
            }
        );
        // Closing without a scroller saves 0, as `?? 0` does.
        panel.on_open_change(false, None);
        assert_eq!(panel.reading_position(), 0.0);
    }

    #[test]
    fn handle_closed_emits_presentation_only_when_still_open() {
        let mut panel = PhonePanel::new();
        panel.on_open_change(true, Some(0.0));
        assert!(panel.handle_closed());
        assert!(!panel.panel_rendered());

        let mut panel = PhonePanel::new();
        panel.on_open_change(true, Some(0.0));
        panel.on_open_change(false, Some(0.0));
        assert!(!panel.handle_closed());
    }
}
