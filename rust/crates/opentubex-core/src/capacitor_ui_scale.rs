//! Capacitor UI scale, ported from
//! `src/renderer/helpers/capacitorUiScale.js`.
//! The unit tests below mirror `tests/unit/capacitor-ui-scale.test.mjs`.
//!
//! Resize the layout viewport along with its visual scale, so responsive
//! layouts and native video bounds use the same CSS coordinates. CSS
//! zoom alone leaves media queries and `window.innerWidth` at the
//! unscaled size. Disabling user scaling pins the page to that scale,
//! since some Android WebViews, such as Vanadium, still pinch-zoom the
//! page while native WebView zoom is disabled.
//!
//! The caller owns the DOM: it feeds window/document snapshots in and
//! applies each returned [`ViewportUpdate`] to the viewport meta tag and
//! the `--capacitor-ui-scale` property. Resize events go through
//! [`CapacitorUiScale::on_resize`], the `opentubex:android-pip` event
//! through [`CapacitorUiScale::on_android_picture_in_picture`] followed
//! by an apply once the body class settles (the JS defers with
//! `queueMicrotask`), and [`CapacitorUiScale::dispose`] stops the
//! listeners, though `set_scale` still applies directly.

pub const CAPACITOR_UI_SCALE_MIN: f64 = 75.0;
pub const CAPACITOR_UI_SCALE_MAX: f64 = 150.0;

/// The window/document values one apply reads. `outer_width` is `None`
/// where `window.outerWidth` is undefined.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiScaleWindow {
    pub has_viewport_meta: bool,
    pub has_visual_viewport: bool,
    pub outer_width: Option<f64>,
    pub visual_viewport_width: f64,
    pub visual_viewport_scale: f64,
    pub body_picture_in_picture: bool,
}

/// A viewport meta content and `--capacitor-ui-scale` value to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewportUpdate {
    pub content: String,
    pub scale_property: String,
}

#[derive(Debug, Clone)]
pub struct CapacitorUiScale {
    scale: f64,
    last_content: String,
    android_picture_in_picture: bool,
    android_return_width: Option<f64>,
    android_pip_window_width: Option<f64>,
    disposed: bool,
}

impl Default for CapacitorUiScale {
    fn default() -> Self {
        Self::new()
    }
}

impl CapacitorUiScale {
    pub fn new() -> Self {
        Self {
            scale: 100.0,
            last_content: String::new(),
            android_picture_in_picture: false,
            android_return_width: None,
            android_pip_window_width: None,
            disposed: false,
        }
    }

    pub fn set_scale(&mut self, value: f64, window: &UiScaleWindow) -> Option<ViewportUpdate> {
        self.scale = if value.is_finite() {
            value.clamp(CAPACITOR_UI_SCALE_MIN, CAPACITOR_UI_SCALE_MAX)
        } else {
            100.0
        };
        self.apply(window)
    }

    /// A window or visual-viewport resize event.
    pub fn on_resize(&mut self, window: &UiScaleWindow) -> Option<ViewportUpdate> {
        if self.disposed {
            return None;
        }
        self.apply(window)
    }

    /// The `opentubex:android-pip` event. The caller applies afterwards,
    /// once the app's own listener restored the body class.
    pub fn on_android_picture_in_picture(
        &mut self,
        active: bool,
        event_window_width: Option<f64>,
        outer_width: Option<f64>,
    ) {
        if self.disposed {
            return;
        }
        let outer = outer_width.unwrap_or(f64::NAN);
        let event_width = event_window_width.unwrap_or(f64::NAN);
        if self.android_picture_in_picture
            && !active
            && event_width.is_finite()
            && event_width > 0.0
            && (outer - event_width).abs() > 1.0
        {
            self.android_return_width = Some(event_width);
            self.android_pip_window_width = outer_width;
        } else if active || (outer - event_width).abs() <= 1.0 {
            self.android_return_width = None;
        }
        self.android_picture_in_picture = active;
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    fn apply(&mut self, window: &UiScaleWindow) -> Option<ViewportUpdate> {
        if !window.has_viewport_meta || !window.has_visual_viewport {
            return None;
        }
        if self.android_return_width.is_some()
            && window.outer_width != self.android_pip_window_width
        {
            self.android_return_width = None;
        }
        if self.android_picture_in_picture || window.body_picture_in_picture {
            // Android scales the live native view, keeping Chromium's
            // viewport and video surface unchanged throughout entry and
            // subsequent PiP resizing.
            return None;
        }
        // WebKit can retain a stale visualViewport.scale after PiP
        // returns while reporting an unscaled width. The window width
        // stays independent of zoom.
        let window_width = self.android_return_width.or(window.outer_width);
        let base_width = match window_width {
            Some(width) if width.is_finite() && width > 0.0 => width.round(),
            _ => (window.visual_viewport_width * window.visual_viewport_scale).round(),
        };
        if base_width <= 0.0 {
            return None;
        }
        let width = (base_width * 100.0 / self.scale).round().max(1.0);
        let zoom = base_width / width;
        let content = format!(
            "width={}, initial-scale={}, user-scalable=no, viewport-fit=cover",
            width as i64,
            js_number(zoom)
        );
        if content == self.last_content {
            return None;
        }
        self.last_content = content.clone();
        Some(ViewportUpdate {
            content,
            scale_property: js_number(zoom),
        })
    }
}

/// JavaScript's number-to-string for the zoom values this module makes:
/// the shortest decimal that round-trips, without a trailing `.0`.
fn js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> UiScaleWindow {
        UiScaleWindow {
            has_viewport_meta: true,
            has_visual_viewport: true,
            outer_width: None,
            visual_viewport_width: 400.0,
            visual_viewport_scale: 1.0,
            body_picture_in_picture: false,
        }
    }

    // Mirrors 'UI scale resizes the layout viewport and remains stable
    // after fractional resize events'.
    #[test]
    fn resizes_layout_viewport_and_stays_stable() {
        let mut scale = CapacitorUiScale::new();
        let mut window = window();
        let update = scale.set_scale(150.0, &window).unwrap();
        assert_eq!(
            update.content,
            "width=267, initial-scale=1.4981273408239701, user-scalable=no, viewport-fit=cover"
        );
        window.visual_viewport_width = 267.00002;
        window.visual_viewport_scale = 400.0 / 267.0;
        assert_eq!(scale.on_resize(&window), None);
        window.visual_viewport_width = 400.0;
        window.visual_viewport_scale = 1.0;
        assert_eq!(
            scale.set_scale(100.0, &window).unwrap().content,
            "width=400, initial-scale=1, user-scalable=no, viewport-fit=cover"
        );
        scale.dispose();
    }

    // Mirrors 'live Android PiP keeps the original viewport and
    // fractional UI scale throughout entry and resizing'.
    #[test]
    fn live_pip_keeps_original_viewport() {
        let mut scale = CapacitorUiScale::new();
        let mut window = window();
        window.outer_width = Some(461.0);
        let original = scale.set_scale(125.0, &window).unwrap();
        window.body_picture_in_picture = true;
        scale.on_android_picture_in_picture(true, None, window.outer_width);
        assert_eq!(scale.on_resize(&window), None);
        for width in [258.0, 400.0, 258.0] {
            window.outer_width = Some(width);
            window.visual_viewport_width = width;
            assert_eq!(scale.on_resize(&window), None);
        }
        // Nothing replaced the original update or its scale property.
        assert_eq!(original.scale_property, js_number(461.0 / 369.0));
        scale.dispose();
    }

    // Mirrors 'Android PiP resizes without rewriting a fixed viewport
    // and restores the saved UI scale on return'.
    #[test]
    fn pip_return_restores_saved_scale() {
        let mut scale = CapacitorUiScale::new();
        let mut window = window();
        window.outer_width = Some(400.0);
        let update = scale.set_scale(125.0, &window).unwrap();
        assert_eq!(
            update.content,
            "width=320, initial-scale=1.25, user-scalable=no, viewport-fit=cover"
        );
        assert_eq!(update.scale_property, "1.25");

        window.body_picture_in_picture = true;
        scale.on_android_picture_in_picture(true, None, window.outer_width);
        assert_eq!(scale.on_resize(&window), None);
        for width in [228.0, 379.0, 228.0, 379.0] {
            window.outer_width = Some(width);
            window.visual_viewport_width = width;
            assert_eq!(scale.on_resize(&window), None);
        }
        // The scale listener can run before App's PiP listener restores
        // the body class.
        scale.on_android_picture_in_picture(false, Some(400.0), window.outer_width);
        window.body_picture_in_picture = false;
        assert_eq!(scale.on_resize(&window), None);
        assert_eq!(scale.on_resize(&window), None);
        scale.on_android_picture_in_picture(false, Some(400.0), window.outer_width);
        assert_eq!(scale.on_resize(&window), None);

        window.outer_width = Some(400.0);
        assert_eq!(scale.on_resize(&window), None);
        window.outer_width = Some(640.0);
        assert_eq!(
            scale.on_resize(&window).unwrap().content,
            "width=512, initial-scale=1.25, user-scalable=no, viewport-fit=cover"
        );
        scale.on_android_picture_in_picture(true, None, window.outer_width);
        assert_eq!(scale.on_resize(&window), None);
        // Configuration.screenWidthDp rounds to an integer; outerWidth
        // can differ by one pixel.
        scale.on_android_picture_in_picture(false, Some(639.0), window.outer_width);
        assert_eq!(scale.on_resize(&window), None);
        scale.dispose();
    }

    // Mirrors 'PiP preparation and repeated callbacks preserve the
    // original viewport'.
    #[test]
    fn pip_preparation_preserves_viewport() {
        let mut scale = CapacitorUiScale::new();
        let mut window = window();
        window.outer_width = Some(400.0);
        let update = scale.set_scale(125.0, &window).unwrap();
        assert_eq!(
            update.content,
            "width=320, initial-scale=1.25, user-scalable=no, viewport-fit=cover"
        );
        window.body_picture_in_picture = true;
        scale.on_android_picture_in_picture(true, None, window.outer_width);
        assert_eq!(scale.on_resize(&window), None);
        // A repeated native preparation callback must not replace the
        // original size.
        window.outer_width = Some(228.0);
        scale.on_android_picture_in_picture(true, None, window.outer_width);
        assert_eq!(scale.on_resize(&window), None);
        scale.dispose();
    }

    // Mirrors 'UI scale follows rotation and window resizing without
    // reacting to keyboard height changes' and 'safe-area CSS receives
    // the actual fractional viewport scale'.
    #[test]
    fn follows_rotation_and_fractional_scale() {
        let mut scale = CapacitorUiScale::new();
        let mut window = window();
        let update = scale.set_scale(150.0, &window).unwrap();
        assert_eq!(update.scale_property.parse::<f64>().unwrap(), 400.0 / 267.0);
        let update = scale.set_scale(75.0, &window).unwrap();
        assert_eq!(update.scale_property.parse::<f64>().unwrap(), 400.0 / 533.0);

        scale.set_scale(125.0, &window);
        window.visual_viewport_width = 640.0;
        window.visual_viewport_scale = 1.25;
        assert_eq!(
            scale.on_resize(&window).unwrap().content,
            "width=640, initial-scale=1.25, user-scalable=no, viewport-fit=cover"
        );
        assert_eq!(scale.on_resize(&window), None);
        scale.dispose();
        window.visual_viewport_width = 320.0;
        assert_eq!(scale.on_resize(&window), None);
    }

    // Mirrors 'PiP return does not multiply the window width by a stale
    // WebKit zoom'.
    #[test]
    fn stale_webkit_zoom_is_ignored() {
        let mut scale = CapacitorUiScale::new();
        let mut window = window();
        window.outer_width = Some(1080.0);
        window.visual_viewport_width = 1080.0;
        assert_eq!(
            scale.set_scale(100.0, &window).unwrap().content,
            "width=1080, initial-scale=1, user-scalable=no, viewport-fit=cover"
        );
        window.visual_viewport_scale = 2.0186915397644043;
        assert_eq!(scale.on_resize(&window), None);
        assert_eq!(
            scale.set_scale(75.0, &window).unwrap().content,
            "width=1440, initial-scale=0.75, user-scalable=no, viewport-fit=cover"
        );
        assert_eq!(
            scale.set_scale(150.0, &window).unwrap().content,
            "width=720, initial-scale=1.5, user-scalable=no, viewport-fit=cover"
        );
        window.outer_width = Some(810.0);
        assert_eq!(
            scale.on_resize(&window).unwrap().content,
            "width=540, initial-scale=1.5, user-scalable=no, viewport-fit=cover"
        );
        scale.dispose();
    }
}
