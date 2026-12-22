//! Port of the pure presentation logic of
//! `src/renderer/components/WatchVideoInfoPanels/WatchVideoInfoPanels.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below cover the branches of its template.
//!
//! The caller owns Vue, localization, and the DOM: it renders each
//! panel from the returned presentation and localizes the source
//! label with the panel's source name. Parsing panels out of the
//! Innertube response stays with the caller (see `local_info_panels`).

/// Class of the card wrapping every panel.
pub const CARD_CLASS: &str = "infoPanels";
/// Class of one panel.
pub const PANEL_CLASS: &str = "infoPanel";
/// Class of the panel icon.
pub const ICON_CLASS: &str = "infoPanelIcon";
/// Icon shown beside every panel.
pub const ICON: [&str; 2] = ["fas", "circle-info"];
/// Class of the panel content column.
pub const CONTENT_CLASS: &str = "infoPanelContent";
/// Class of the panel title heading.
pub const TITLE_CLASS: &str = "infoPanelTitle";
/// Class of each paragraph, including the disclaimer paragraph.
pub const PARAGRAPH_CLASS: &str = "infoPanelParagraph";
/// Class of the source link or text.
pub const SOURCE_CLASS: &str = "infoPanelSource";
/// Class of the external-link icon inside the source link.
pub const SOURCE_ICON_CLASS: &str = "infoPanelSourceIcon";
/// Icon inside the source link.
pub const SOURCE_ICON: [&str; 2] = ["fas", "arrow-up-right-from-square"];
/// `dir` attribute of the title, paragraphs, and source line.
pub const TEXT_DIR: &str = "auto";
/// `target` of the source link.
pub const SOURCE_TARGET: &str = "_blank";
/// `rel` of the source link.
pub const SOURCE_REL: &str = "noopener noreferrer";
/// Translation key of the source label, with a `source` placeholder.
pub const SOURCE_LABEL_KEY: &str = "Video.Info panel source";

/// One info panel, reduced to the fields the template reads. A
/// missing field and an empty string are both falsy in JavaScript
/// and take the same branches; a whitespace-only string is truthy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfoPanel<'a> {
    pub title: Option<&'a str>,
    pub paragraphs: &'a [&'a str],
    pub source: Option<&'a str>,
    pub disclaimer: Option<&'a str>,
    pub url: Option<&'a str>,
}

fn truthy(value: Option<&str>) -> bool {
    value.is_some_and(|text| !text.is_empty())
}

/// The text of the source line: the localized label naming the
/// source, or the disclaimer when there is no source. With neither,
/// the template renders the disclaimer expression, which is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceText<'a> {
    /// Localize [`SOURCE_LABEL_KEY`] with this source name.
    SourceLabel(&'a str),
    /// The disclaimer verbatim, possibly missing.
    Disclaimer(Option<&'a str>),
}

/// How the source line renders, if at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLine<'a> {
    /// An external link to the panel URL, with the link icon.
    Link { url: &'a str, text: SourceText<'a> },
    /// Plain text, when there is a source or disclaimer but no URL.
    Text(SourceText<'a>),
    /// No source, disclaimer, or URL: nothing renders.
    None,
}

/// What the caller renders for one panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoPanelPresentation<'a> {
    /// The heading text, when `v-if="panel.title"` passes.
    pub title: Option<&'a str>,
    /// Paragraphs in order, keyed by index in the template.
    pub paragraphs: &'a [&'a str],
    /// The extra disclaimer paragraph, rendered only when both a
    /// source and a disclaimer are present.
    pub disclaimer_paragraph: Option<&'a str>,
    pub source_line: SourceLine<'a>,
}

impl<'a> InfoPanel<'a> {
    pub fn presentation(&self) -> InfoPanelPresentation<'a> {
        let text = if truthy(self.source) {
            SourceText::SourceLabel(self.source.unwrap_or_default())
        } else {
            SourceText::Disclaimer(self.disclaimer)
        };
        let source_line = if truthy(self.url) {
            SourceLine::Link {
                url: self.url.unwrap_or_default(),
                text,
            }
        } else if truthy(self.source) || truthy(self.disclaimer) {
            SourceLine::Text(text)
        } else {
            SourceLine::None
        };
        InfoPanelPresentation {
            title: self.title.filter(|title| !title.is_empty()),
            paragraphs: self.paragraphs,
            disclaimer_paragraph: if truthy(self.source) && truthy(self.disclaimer) {
                self.disclaimer
            } else {
                None
            },
            source_line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_panel_renders_title_disclaimer_paragraph_and_link() {
        let panel = InfoPanel {
            title: Some("About"),
            paragraphs: &["One.", "Two."],
            source: Some("Example"),
            disclaimer: Some("May vary."),
            url: Some("https://example.com"),
        };
        let presentation = panel.presentation();
        assert_eq!(presentation.title, Some("About"));
        assert_eq!(presentation.paragraphs, ["One.", "Two."]);
        assert_eq!(presentation.disclaimer_paragraph, Some("May vary."));
        assert_eq!(
            presentation.source_line,
            SourceLine::Link {
                url: "https://example.com",
                text: SourceText::SourceLabel("Example"),
            }
        );
    }

    #[test]
    fn disclaimer_without_source_is_the_source_line_text() {
        let panel = InfoPanel {
            disclaimer: Some("May vary."),
            ..InfoPanel::default()
        };
        let presentation = panel.presentation();
        // The extra paragraph needs both source and disclaimer.
        assert_eq!(presentation.disclaimer_paragraph, None);
        assert_eq!(
            presentation.source_line,
            SourceLine::Text(SourceText::Disclaimer(Some("May vary.")))
        );
    }

    #[test]
    fn source_without_url_or_disclaimer_is_plain_text() {
        let panel = InfoPanel {
            source: Some("Example"),
            ..InfoPanel::default()
        };
        let presentation = panel.presentation();
        assert_eq!(presentation.disclaimer_paragraph, None);
        assert_eq!(
            presentation.source_line,
            SourceLine::Text(SourceText::SourceLabel("Example"))
        );
    }

    #[test]
    fn url_without_source_links_with_the_disclaimer_text() {
        let panel = InfoPanel {
            disclaimer: Some("May vary."),
            url: Some("https://example.com"),
            ..InfoPanel::default()
        };
        assert_eq!(
            panel.presentation().source_line,
            SourceLine::Link {
                url: "https://example.com",
                text: SourceText::Disclaimer(Some("May vary.")),
            }
        );
    }

    #[test]
    fn bare_url_links_with_empty_text() {
        // `v-if="panel.url"` passes, and the label expression falls
        // back to the missing disclaimer.
        let panel = InfoPanel {
            url: Some("https://example.com"),
            ..InfoPanel::default()
        };
        assert_eq!(
            panel.presentation().source_line,
            SourceLine::Link {
                url: "https://example.com",
                text: SourceText::Disclaimer(None),
            }
        );
    }

    #[test]
    fn empty_panel_renders_no_title_or_source_line() {
        let presentation = InfoPanel::default().presentation();
        assert_eq!(presentation.title, None);
        assert!(presentation.paragraphs.is_empty());
        assert_eq!(presentation.disclaimer_paragraph, None);
        assert_eq!(presentation.source_line, SourceLine::None);
    }

    #[test]
    fn empty_strings_are_falsy_like_missing_fields() {
        let panel = InfoPanel {
            title: Some(""),
            paragraphs: &[],
            source: Some(""),
            disclaimer: Some(""),
            url: Some(""),
        };
        let presentation = panel.presentation();
        assert_eq!(presentation.title, None);
        assert_eq!(presentation.disclaimer_paragraph, None);
        assert_eq!(presentation.source_line, SourceLine::None);
    }

    #[test]
    fn whitespace_strings_are_truthy() {
        let panel = InfoPanel {
            title: Some(" "),
            paragraphs: &[],
            source: Some(" "),
            disclaimer: Some(" "),
            url: Some(" "),
        };
        let presentation = panel.presentation();
        assert_eq!(presentation.title, Some(" "));
        assert_eq!(presentation.disclaimer_paragraph, Some(" "));
        assert_eq!(
            presentation.source_line,
            SourceLine::Link {
                url: " ",
                text: SourceText::SourceLabel(" "),
            }
        );
    }

    #[test]
    fn paragraphs_pass_through_with_duplicates_and_empties() {
        let panel = InfoPanel {
            paragraphs: &["Same.", "Same.", ""],
            ..InfoPanel::default()
        };
        assert_eq!(panel.presentation().paragraphs, ["Same.", "Same.", ""]);
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(ICON, ["fas", "circle-info"]);
        assert_eq!(SOURCE_ICON, ["fas", "arrow-up-right-from-square"]);
        assert_eq!(SOURCE_TARGET, "_blank");
        assert_eq!(SOURCE_REL, "noopener noreferrer");
        assert_eq!(SOURCE_LABEL_KEY, "Video.Info panel source");
        assert_eq!(TEXT_DIR, "auto");
    }
}
