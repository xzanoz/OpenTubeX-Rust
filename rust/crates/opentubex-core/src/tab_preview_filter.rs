//! Port of `src/renderer/tabs/tabPreviewFilter.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The caller owns the reactive value and the Electron bridge: it keeps
//! this state, and when [`TabPreviewFilter::set`] returns a value it
//! reports it to the main process (`tabs.setPreviewFilter`), which
//! outlives a renderer reload. A missing bridge method is the caller's
//! optional chain, as in the source.

/// The grayscale filter the page currently paints with: empty when none
/// applies, otherwise the grayscale scope. Page captures show the page
/// with this filter, so a capture only matches the page while the filter
/// is unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabPreviewFilter {
    filter: String,
}

impl TabPreviewFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self) -> &str {
        &self.filter
    }

    /// Set the current filter. Returns the value to report to the main
    /// process on Electron, including the first value and repeats of the
    /// same value, as the source reports every call; `None` elsewhere.
    pub fn set(&mut self, filter: &str, is_electron: bool) -> Option<String> {
        self.filter = filter.to_owned();
        is_electron.then(|| filter.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_filter_applies_at_first() {
        assert_eq!(TabPreviewFilter::new().get(), "");
    }

    #[test]
    fn setting_stores_the_filter_and_reports_it_on_electron() {
        let mut filter = TabPreviewFilter::new();
        // The first value is reported too.
        assert_eq!(
            filter.set("grayscale(1)", true),
            Some("grayscale(1)".to_owned())
        );
        assert_eq!(filter.get(), "grayscale(1)");
        // Repeats are reported again, as in the source.
        assert_eq!(
            filter.set("grayscale(1)", true),
            Some("grayscale(1)".to_owned())
        );
        assert_eq!(filter.set("", true), Some(String::new()));
        assert_eq!(filter.get(), "");
    }

    #[test]
    fn off_electron_nothing_is_reported() {
        let mut filter = TabPreviewFilter::new();
        assert_eq!(filter.set("grayscale(1)", false), None);
        assert_eq!(filter.get(), "grayscale(1)");
    }
}
