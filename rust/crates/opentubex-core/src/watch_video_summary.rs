//! Port of the pure presentation logic of
//! `src/renderer/components/WatchVideoSummary/WatchVideoSummary.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below cover the branches of its template and prop defaults.
//!
//! The caller owns Vue, localization, and the DOM: it renders the
//! `details` element from the returned presentation and stops the
//! Enter and Space key events on the summary as the template does.

/// Translation key of the summary title.
pub const TITLE_KEY: &str = "Video.AI-generated video summary";
/// Translation key of the accuracy disclaimer.
pub const DISCLAIMER_KEY: &str = "Video.Quality and accuracy may vary";

/// Class always on the `details` element.
pub const BASE_CLASS: &str = "videoSummary";
/// Extra classes on the `details` element in the phone layout.
pub const PHONE_CLASSES: [&str; 2] = ["phoneVideoSummary", "phonePanelCard"];
/// Class of the phone robot icon.
pub const PHONE_ICON_CLASS: &str = "summaryIcon";
/// Icon shown before the heading in the phone layout.
pub const PHONE_ICON: [&str; 2] = ["fas", "robot"];
/// Class of the heading metadata.
pub const HEADING_CLASS: &str = "summaryHeading";
/// Class of the title span.
pub const TITLE_CLASS: &str = "summaryTitle";
/// Class of the disclaimer span.
pub const DISCLAIMER_CLASS: &str = "summaryDisclaimer";
/// Class of the chevron icon.
pub const CHEVRON_CLASS: &str = "summaryChevron";
/// Chevron icon, always rendered.
pub const CHEVRON_ICON: [&str; 2] = ["fas", "angle-down"];
/// Class of each summary paragraph.
pub const PARAGRAPH_CLASS: &str = "summaryParagraph";
/// `dir` attribute of each summary paragraph.
pub const PARAGRAPH_DIR: &str = "auto";

/// Keys whose keydown and keyup on the summary are stopped, so the
/// native `details` toggle does not also fire from the keyboard.
pub const STOPPED_KEYS: [&str; 2] = ["enter", "space"];

/// The component's props after Vue applies the defaults: `expanded`
/// and `phone` default to `false` when the caller passes nothing
/// (`undefined`); `paragraphs` is required and has no default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchVideoSummaryProps {
    pub paragraphs: Vec<String>,
    pub expanded: bool,
    pub phone: bool,
}

impl WatchVideoSummaryProps {
    pub fn new(paragraphs: Vec<String>, expanded: Option<bool>, phone: Option<bool>) -> Self {
        Self {
            paragraphs,
            expanded: expanded.unwrap_or(false),
            phone: phone.unwrap_or(false),
        }
    }

    /// What the template renders for these props.
    pub fn presentation(&self) -> WatchVideoSummaryPresentation<'_> {
        WatchVideoSummaryPresentation {
            open: self.expanded,
            phone_classes: self.phone,
            show_phone_icon: self.phone,
            // Closed details render only their summary, so the fixed
            // background inside it is skipped in the phone layout,
            // where the summary sits on the panel card instead.
            show_fixed_background: !self.phone,
            paragraphs: &self.paragraphs,
        }
    }
}

/// What the caller renders for the current props.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchVideoSummaryPresentation<'a> {
    /// The `open` attribute of the `details` element.
    pub open: bool,
    /// Whether the phone classes join [`BASE_CLASS`].
    pub phone_classes: bool,
    /// Whether the robot icon precedes the heading.
    pub show_phone_icon: bool,
    /// Whether the fixed background renders inside the summary.
    pub show_fixed_background: bool,
    /// Paragraphs in order; the template keys each by its index, so
    /// duplicate paragraphs render as separate entries.
    pub paragraphs: &'a [String],
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraphs() -> Vec<String> {
        vec!["First.".to_string(), "Second.".to_string()]
    }

    #[test]
    fn defaults_are_collapsed_and_not_phone() {
        let props = WatchVideoSummaryProps::new(paragraphs(), None, None);
        assert!(!props.expanded);
        assert!(!props.phone);
        let presentation = props.presentation();
        assert!(!presentation.open);
        assert!(!presentation.phone_classes);
        assert!(!presentation.show_phone_icon);
        assert!(presentation.show_fixed_background);
    }

    #[test]
    fn expanded_opens_the_details() {
        let props = WatchVideoSummaryProps::new(paragraphs(), Some(true), None);
        assert!(props.presentation().open);
        let props = WatchVideoSummaryProps::new(paragraphs(), Some(false), None);
        assert!(!props.presentation().open);
    }

    #[test]
    fn phone_swaps_background_for_icon_and_classes() {
        let props = WatchVideoSummaryProps::new(paragraphs(), None, Some(true));
        let presentation = props.presentation();
        assert!(presentation.phone_classes);
        assert!(presentation.show_phone_icon);
        assert!(!presentation.show_fixed_background);
    }

    #[test]
    fn phone_and_expanded_combine() {
        let props = WatchVideoSummaryProps::new(paragraphs(), Some(true), Some(true));
        let presentation = props.presentation();
        assert!(presentation.open);
        assert!(presentation.phone_classes);
        assert!(!presentation.show_fixed_background);
    }

    #[test]
    fn paragraphs_pass_through_in_order_with_duplicates() {
        let props = WatchVideoSummaryProps::new(
            vec!["Same.".to_string(), "Same.".to_string(), String::new()],
            None,
            None,
        );
        assert_eq!(
            props.presentation().paragraphs,
            ["Same.".to_string(), "Same.".to_string(), String::new()]
        );
    }

    #[test]
    fn empty_paragraphs_still_render_the_summary() {
        let props = WatchVideoSummaryProps::new(Vec::new(), None, None);
        let presentation = props.presentation();
        assert!(presentation.paragraphs.is_empty());
        assert!(presentation.show_fixed_background);
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(TITLE_KEY, "Video.AI-generated video summary");
        assert_eq!(DISCLAIMER_KEY, "Video.Quality and accuracy may vary");
        assert_eq!(PHONE_CLASSES, ["phoneVideoSummary", "phonePanelCard"]);
        assert_eq!(PHONE_ICON, ["fas", "robot"]);
        assert_eq!(CHEVRON_ICON, ["fas", "angle-down"]);
        assert_eq!(STOPPED_KEYS, ["enter", "space"]);
        assert_eq!(PARAGRAPH_DIR, "auto");
    }
}
