//! Port of `src/renderer/helpers/viewport.js`. There is no JS unit test
//! for this module; the tests below cover the branches of the source.
//!
//! Caller boundary: reading the window's size lays out the page if a
//! script has changed it since the last layout, and Android WebView lays
//! it out for `innerWidth` and `innerHeight` regardless, so the caller
//! (the thin JS side) reads the size once at startup and on every resize
//! event and records it here; readers get the last recorded size instead
//! of measuring again. Without a window nothing is ever recorded and the
//! size stays at the source's initial 0 by 0.

/// The window size as of its last resize.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewportSize {
    width: f64,
    height: f64,
}

impl ViewportSize {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the size a resize event (or the initial read) reported.
    pub fn record_resize(&mut self, width: f64, height: f64) {
        self.width = width;
        self.height = height;
    }

    /// The window's innerWidth as of its last resize.
    pub fn width(&self) -> f64 {
        self.width
    }

    /// The window's innerHeight as of its last resize.
    pub fn height(&self) -> f64 {
        self.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_starts_at_zero_until_recorded() {
        let size = ViewportSize::new();
        assert_eq!(size.width(), 0.0);
        assert_eq!(size.height(), 0.0);
    }

    #[test]
    fn recorded_size_is_what_readers_get() {
        let mut size = ViewportSize::new();
        size.record_resize(1280.0, 720.0);
        assert_eq!(size.width(), 1280.0);
        assert_eq!(size.height(), 720.0);
    }

    #[test]
    fn later_resize_replaces_the_earlier_size() {
        let mut size = ViewportSize::new();
        size.record_resize(1280.0, 720.0);
        size.record_resize(800.0, 600.0);
        assert_eq!(size.width(), 800.0);
        assert_eq!(size.height(), 600.0);
    }
}
