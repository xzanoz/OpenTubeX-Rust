//! Port of `src/renderer/helpers/phoneViewport.js`.
//! Tests mirror `tests/unit/phone-viewport.test.mjs`.
//! The caller owns the window/document listeners and the close timer, and
//! forwards resize/scroll/focusout events here; style writes come back from
//! [`PhoneViewport::update`] for the caller to apply to the root element.

// Smaller changes come from the keyboard's own toolbars, not from opening it.
const MIN_KEYBOARD_HEIGHT: f64 = 100.0;
// A keyboard that closes without resizing the page, like a hardware one, sends no resize.
const KEYBOARD_CLOSE_TIMEOUT_MS: i64 = 1000;

#[derive(Debug, Clone, Copy)]
pub struct VisualViewport {
    pub height: f64,
    pub offset_top: f64,
    pub scale: f64,
}

impl VisualViewport {
    pub fn new(height: f64, offset_top: f64) -> Self {
        Self {
            height,
            offset_top,
            scale: 1.0,
        }
    }
}

/// One event's measurements, as the caller read them from the window.
#[derive(Debug, Clone, Copy)]
pub struct ViewportEvent {
    pub inner_width: f64,
    pub inner_height: f64,
    pub visual_viewport: Option<VisualViewport>,
    /// Whether the active element matches `input, textarea, [contenteditable]`.
    pub active_element_is_field: bool,
}

/// Keeps phone dialogs within the viewport while the software keyboard opens.
///
/// Whether the Android software keyboard shrinks the page. Android reports a
/// closed keyboard a few frames after the page blurs its field, and the page is
/// painted at the keyboard-sized viewport until then. Bottom bars stay hidden
/// meanwhile instead of floating where the keyboard was.
#[derive(Debug)]
pub struct PhoneViewport {
    native_resize: bool,
    width: f64,
    height: f64,
    // The page's height without the software keyboard
    keyboardless_height: f64,
    software_keyboard_open: bool,
    phone_keyboard_height: f64,
    close_deadline_ms: Option<i64>,
    last_event: ViewportEvent,
    // The root element's current values, so unchanged writes are skipped and
    // externally overridden values are restored on the next update.
    style: Vec<(&'static str, String)>,
    disposed: bool,
}

impl PhoneViewport {
    /// Sets up and runs the first update, returning its style writes.
    pub fn new(event: ViewportEvent, native_resize: bool) -> (Self, Vec<(&'static str, String)>) {
        let mut viewport = Self {
            native_resize,
            width: event.inner_width,
            height: event.inner_height,
            keyboardless_height: event.inner_height,
            software_keyboard_open: false,
            phone_keyboard_height: 0.0,
            close_deadline_ms: None,
            last_event: event,
            style: Vec::new(),
            disposed: false,
        };
        let writes = viewport.update(event);
        (viewport, writes)
    }

    pub fn software_keyboard_open(&self) -> bool {
        self.software_keyboard_open
    }

    /// How much the software keyboard takes from `--phone-viewport-height`.
    pub fn phone_keyboard_height(&self) -> f64 {
        self.phone_keyboard_height
    }

    pub fn style_value(&self, name: &str) -> Option<&str> {
        self.style
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Records a value something else wrote to the root element.
    pub fn note_external_style(&mut self, name: &'static str, value: String) {
        self.set_style(name, value);
    }

    fn set_style(&mut self, name: &'static str, value: String) {
        match self.style.iter_mut().find(|(key, _)| *key == name) {
            Some((_, current)) => *current = value,
            None => self.style.push((name, value)),
        }
    }

    fn update_software_keyboard(&mut self, event: &ViewportEvent) {
        if event.inner_width != self.width {
            self.software_keyboard_open = false;
        } else if event.inner_height <= self.height - MIN_KEYBOARD_HEIGHT {
            // Focus moves to the field before Android shrinks the page for its keyboard.
            if event.active_element_is_field {
                self.software_keyboard_open = true;
            }
        } else if event.inner_height >= self.height + MIN_KEYBOARD_HEIGHT {
            self.software_keyboard_open = false;
        }
        self.width = event.inner_width;
        self.height = event.inner_height;
    }

    /// A resize or visual-viewport scroll: returns the style writes to apply.
    pub fn update(&mut self, event: ViewportEvent) -> Vec<(&'static str, String)> {
        if self.disposed {
            return Vec::new();
        }
        self.last_event = event;
        // Android resizes the WebView itself. Its visual viewport can briefly
        // subtract the IME again while those two resize events catch up.
        let viewport = if self.native_resize {
            None
        } else {
            event.visual_viewport
        };
        if self.native_resize {
            self.update_software_keyboard(&event);
        }
        if !self.software_keyboard_open {
            self.keyboardless_height = event.inner_height;
        }
        // Pinch zoom shrinks and pans the visual viewport too, while fixed
        // elements keep the layout viewport's size. Only the keyboard's share
        // of the screen counts then, so sheets still reach the bottom edge.
        let zoomed = viewport.is_some_and(|viewport| viewport.scale > 1.0);
        let viewport_height = match viewport {
            None => event.inner_height,
            Some(viewport) if zoomed => event.inner_height.min(viewport.height * viewport.scale),
            Some(viewport) => viewport.height,
        };
        let mut writes = Vec::new();
        let mut set_property = |viewport: &mut Self, name: &'static str, value: String| {
            if viewport.style_value(name) != Some(value.as_str()) {
                viewport.set_style(name, value.clone());
                writes.push((name, value));
            }
        };
        set_property(
            self,
            "--phone-viewport-height",
            format!("{viewport_height}px"),
        );
        set_property(
            self,
            "--phone-viewport-top",
            format!(
                "{}px",
                if zoomed {
                    0.0
                } else {
                    viewport.map_or(0.0, |viewport| viewport.offset_top)
                }
            ),
        );
        self.phone_keyboard_height = (self.keyboardless_height - viewport_height).max(0.0);
        // How much the software keyboard takes from the page, which only Android
        // shrinks for it. The window's field reaches behind the keyboard by that
        // much, so its gradients keep their look when the keyboard opens.
        set_property(
            self,
            "--page-keyboard-height",
            format!(
                "{}px",
                (self.keyboardless_height - event.inner_height).max(0.0)
            ),
        );
        writes
    }

    /// A `focusout` at `now_ms`: schedules the keyboard close check.
    pub fn focus_out(&mut self, now_ms: i64) {
        self.close_deadline_ms = None;
        if !self.native_resize || !self.software_keyboard_open {
            return;
        }
        self.close_deadline_ms = Some(now_ms + KEYBOARD_CLOSE_TIMEOUT_MS);
    }

    /// Advances the close timer; returns style writes when it fires and the
    /// keyboard is closed without a resize.
    pub fn tick(
        &mut self,
        now_ms: i64,
        active_element_is_field: bool,
    ) -> Vec<(&'static str, String)> {
        if self.disposed
            || self
                .close_deadline_ms
                .is_none_or(|deadline| now_ms < deadline)
        {
            return Vec::new();
        }
        self.close_deadline_ms = None;
        if active_element_is_field {
            return Vec::new();
        }
        self.software_keyboard_open = false;
        let mut event = self.last_event;
        event.active_element_is_field = active_element_is_field;
        self.update(event)
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
        self.close_deadline_ms = None;
        self.software_keyboard_open = false;
        self.phone_keyboard_height = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(inner_width: f64, inner_height: f64, visual: Option<VisualViewport>) -> ViewportEvent {
        ViewportEvent {
            inner_width,
            inner_height,
            visual_viewport: visual,
            active_element_is_field: false,
        }
    }

    #[test]
    fn android_keyboard_transitions_do_not_subtract_the_keyboard_height_twice() {
        let (mut viewport, _) = PhoneViewport::new(
            event(0.0, 1026.0, Some(VisualViewport::new(1026.0, 0.0))),
            true,
        );
        // Pixel Android 16 reports visual and layout resize in separate frames.
        for (layout, visual) in [
            (1026.0, 599.0),
            (599.0, 173.0),
            (551.0, 503.0),
            (551.0, 551.0),
            (1026.0, 1026.0),
        ] {
            viewport.update(event(0.0, layout, Some(VisualViewport::new(visual, 0.0))));
            assert_eq!(
                viewport.style_value("--phone-viewport-height"),
                Some(format!("{layout}px").as_str())
            );
        }
        viewport.dispose();
        viewport.update(event(0.0, 100.0, Some(VisualViewport::new(100.0, 0.0))));
        assert_eq!(
            viewport.style_value("--phone-viewport-height"),
            Some("1026px")
        );
    }

    #[test]
    fn browser_dialogs_follow_the_visual_viewport_including_panning() {
        let (mut viewport, _) = PhoneViewport::new(
            event(0.0, 800.0, Some(VisualViewport::new(432.5, 20.5))),
            false,
        );
        assert_eq!(
            viewport.style_value("--phone-viewport-height"),
            Some("432.5px")
        );
        assert_eq!(viewport.style_value("--phone-viewport-top"), Some("20.5px"));
        viewport.dispose();
    }

    #[test]
    fn pinch_zoom_keeps_dialogs_at_the_layout_viewport_minus_only_the_keyboard() {
        let zoomed = VisualViewport {
            height: 400.0,
            offset_top: 300.0,
            scale: 2.0,
        };
        let (mut viewport, _) = PhoneViewport::new(event(0.0, 800.0, Some(zoomed)), false);
        assert_eq!(
            viewport.style_value("--phone-viewport-height"),
            Some("800px")
        );
        assert_eq!(viewport.style_value("--phone-viewport-top"), Some("0px"));

        // A browser keyboard covers 300 screen pixels of the zoomed page.
        viewport.update(event(
            0.0,
            800.0,
            Some(VisualViewport {
                height: 250.0,
                ..zoomed
            }),
        ));
        assert_eq!(
            viewport.style_value("--phone-viewport-height"),
            Some("500px")
        );
        viewport.dispose();
    }

    #[test]
    fn skips_unchanged_root_writes_and_restores_externally_overridden_properties() {
        let visual = Some(VisualViewport::new(781.0, 0.0));
        let (mut viewport, writes) = PhoneViewport::new(event(0.0, 781.0, visual), false);
        assert_eq!(writes.len(), 3);

        // Unchanged scroll/resize events do not touch the root style again.
        assert!(viewport.update(event(0.0, 781.0, visual)).is_empty());
        assert!(viewport.update(event(0.0, 781.0, visual)).is_empty());

        // External changes to the property are restored on the next resize.
        viewport.note_external_style("--phone-viewport-height", "240px".to_string());
        let writes = viewport.update(event(0.0, 781.0, visual));
        assert_eq!(
            viewport.style_value("--phone-viewport-height"),
            Some("781px")
        );
        assert_eq!(writes.len(), 1);
        viewport.dispose();
    }

    #[test]
    fn android_bottom_bars_stay_hidden_until_the_page_grows_back_after_its_keyboard_closes() {
        let (mut viewport, _) = PhoneViewport::new(event(400.0, 800.0, None), true);
        let resize = |viewport: &mut PhoneViewport, height: f64, width: f64, field: bool| {
            let mut event = event(width, height, None);
            event.active_element_is_field = field;
            viewport.update(event);
        };

        // Split screen shrinks the page without a focused field.
        resize(&mut viewport, 500.0, 400.0, false);
        assert!(!viewport.software_keyboard_open());
        resize(&mut viewport, 800.0, 400.0, false);

        resize(&mut viewport, 480.0, 400.0, true);
        assert!(viewport.software_keyboard_open());
        // The keyboard's suggestion strip changes its height.
        resize(&mut viewport, 440.0, 400.0, true);
        assert!(viewport.software_keyboard_open());

        // The page closes the search before Android reports the closed keyboard.
        viewport.focus_out(0);
        assert!(viewport.software_keyboard_open());
        resize(&mut viewport, 800.0, 400.0, false);
        assert!(!viewport.software_keyboard_open());

        // A keyboard that closes without resizing the page.
        resize(&mut viewport, 480.0, 400.0, true);
        viewport.focus_out(0);
        viewport.tick(1000, false);
        assert!(!viewport.software_keyboard_open());

        // Rotation is not a closed keyboard but resets the state.
        resize(&mut viewport, 800.0, 400.0, true);
        resize(&mut viewport, 480.0, 400.0, true);
        assert!(viewport.software_keyboard_open());
        resize(&mut viewport, 300.0, 800.0, true);
        assert!(!viewport.software_keyboard_open());
        viewport.dispose();
    }
}
