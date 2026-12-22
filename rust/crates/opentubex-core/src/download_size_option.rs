//! Port of the pure decisions in
//! `src/renderer/components/WatchVideoDownloadPrompt/DownloadSizeOption.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering and formatting the byte size
//! (`formatBytes` from `fileSize.js`, ported as `file_size`) stay with
//! the caller, which passes the formatted size in.

/// Class on the detailed option's root span.
pub const DOWNLOAD_SIZE_OPTION_CLASS: &str = "downloadSizeOption";
/// Class on the detail text; `withSize` joins it when a size follows, so
/// the detail keeps its margin only then.
pub const OPTION_DETAIL_CLASS: &str = "optionDetail";
pub const OPTION_DETAIL_WITH_SIZE_CLASS: &str = "withSize";

/// The component's props. `detail` defaults to empty and `size` to
/// `None` (the source's `null`).
#[derive(Clone, Debug, PartialEq)]
pub struct DownloadSizeOption {
    pub label: String,
    pub detail: String,
    /// Estimated size in bytes.
    pub size: Option<f64>,
}

impl DownloadSizeOption {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            size: None,
        }
    }

    /// Whether a usable size estimate exists.
    pub fn has_size(&self) -> bool {
        self.size.is_some_and(|size| size.is_finite() && size > 0.0)
    }

    /// Whether the detailed row renders instead of the bare label.
    pub fn is_detailed(&self) -> bool {
        !self.detail.is_empty() || self.has_size()
    }

    /// The detail text to show, when there is one.
    pub fn shown_detail(&self) -> Option<&str> {
        (!self.detail.is_empty()).then_some(self.detail.as_str())
    }

    /// The detail span's classes: `withSize` only when a size follows it.
    pub fn detail_classes(&self) -> Vec<&'static str> {
        let mut classes = vec![OPTION_DETAIL_CLASS];
        if self.has_size() {
            classes.push(OPTION_DETAIL_WITH_SIZE_CLASS);
        }
        classes
    }

    /// The size text, `≈ <formatted>`, when there is a size. The caller
    /// formats the bytes.
    pub fn size_text(&self, formatted_size: &str) -> Option<String> {
        self.has_size()
            .then(|| format!("\u{2248} {formatted_size}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(detail: &str, size: Option<f64>) -> DownloadSizeOption {
        DownloadSizeOption {
            label: "720p".to_string(),
            detail: detail.to_string(),
            size,
        }
    }

    #[test]
    fn bare_label_without_detail_or_size() {
        let option = option("", None);
        assert!(!option.has_size());
        assert!(!option.is_detailed());
        assert_eq!(option.shown_detail(), None);
        assert_eq!(option.size_text("10 MiB"), None);
    }

    #[test]
    fn unusable_sizes_do_not_count() {
        for size in [Some(0.0), Some(-1.0), Some(f64::NAN), Some(f64::INFINITY)] {
            assert!(!option("", size).has_size(), "{size:?}");
            assert!(!option("", size).is_detailed(), "{size:?}");
        }
    }

    #[test]
    fn detail_alone_is_detailed_without_size_margin() {
        let option = option("mp4", None);
        assert!(option.is_detailed());
        assert_eq!(option.shown_detail(), Some("mp4"));
        assert_eq!(option.detail_classes(), ["optionDetail"]);
        assert_eq!(option.size_text("10 MiB"), None);
    }

    #[test]
    fn size_alone_is_detailed() {
        let option = option("", Some(10_485_760.0));
        assert!(option.has_size());
        assert!(option.is_detailed());
        assert_eq!(option.shown_detail(), None);
        assert_eq!(
            option.size_text("10 MiB").as_deref(),
            Some("\u{2248} 10 MiB")
        );
    }

    #[test]
    fn detail_with_size_gets_the_margin_class() {
        let option = option("mp4", Some(1.0));
        assert_eq!(option.detail_classes(), ["optionDetail", "withSize"]);
        assert_eq!(option.size_text("1 B").as_deref(), Some("\u{2248} 1 B"));
    }
}
