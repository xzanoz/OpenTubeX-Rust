//! Choosing a video's description in `getLocalVideoDescription`
//! in `src/renderer/helpers/api/local.js`: the watch-next
//! secondary info's description, or the structured
//! description panel's when YouTube omits the main watch
//! panels. The cached lookup around it is ported in
//! `local_watch_next_lookup`; this choice was left with
//! the caller.
//!
//! Caller boundary: creating the session, the `/next`
//! request, and parsing the answer stay with the caller,
//! which hands in the primary description's text and the
//! engagement panels reduced to their identifier and
//! items. Rendering the chosen description's runs stays
//! with the caller too. No JavaScript unit test covers
//! this choice directly, so the tests follow the source.

/// The panel identifier YouTube gives the structured
/// description.
pub const STRUCTURED_DESCRIPTION_PANEL: &str = "engagement-panel-structured-description";

/// One item of an engagement panel, reduced to what the
/// choice reads: whether it is an
/// `ExpandableVideoDescriptionBody`, and its attributed
/// description body text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DescriptionPanelItem {
    pub is_expandable_description_body: bool,
    pub attributed_description_body_text: Option<String>,
}

/// One engagement panel, reduced to its identifier and
/// content items. A panel without content, or without an
/// identifier, is an empty item list or a `None`
/// identifier, neither of which can match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DescriptionPanel {
    pub panel_identifier: Option<String>,
    pub items: Vec<DescriptionPanelItem>,
}

/// Where the chosen description came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptionSource {
    /// The secondary info's description.
    SecondaryInfo,
    /// The structured description panel's expandable body.
    StructuredPanel,
}

/// The chosen description: its source, and its text. The
/// primary text is returned untrimmed, as the source
/// returns the whole description object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenDescription {
    pub source: DescriptionSource,
    pub text: String,
}

/// The description choice of `getLocalVideoDescription`.
/// `primary_text` is the secondary info description's
/// text; it wins when it has anything but whitespace in
/// it. Otherwise the first structured-description panel's
/// first expandable body supplies the text, and `None`
/// is the source's `undefined` when there is none.
pub fn choose_video_description(
    primary_text: Option<&str>,
    panels: &[DescriptionPanel],
) -> Option<ChosenDescription> {
    if let Some(text) = primary_text.filter(|text| !text.trim().is_empty()) {
        return Some(ChosenDescription {
            source: DescriptionSource::SecondaryInfo,
            text: text.to_string(),
        });
    }
    // YouTube can omit the main watch panels while
    // retaining the description in the description panel.
    let panel = panels
        .iter()
        .find(|panel| panel.panel_identifier.as_deref() == Some(STRUCTURED_DESCRIPTION_PANEL))?;
    let item = panel
        .items
        .iter()
        .find(|item| item.is_expandable_description_body)?;
    item.attributed_description_body_text
        .as_ref()
        .map(|text| ChosenDescription {
            source: DescriptionSource::StructuredPanel,
            text: text.clone(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(identifier: Option<&str>, items: Vec<DescriptionPanelItem>) -> DescriptionPanel {
        DescriptionPanel {
            panel_identifier: identifier.map(str::to_string),
            items,
        }
    }

    fn body(text: Option<&str>) -> DescriptionPanelItem {
        DescriptionPanelItem {
            is_expandable_description_body: true,
            attributed_description_body_text: text.map(str::to_string),
        }
    }

    fn structured(text: &str) -> DescriptionPanel {
        panel(Some(STRUCTURED_DESCRIPTION_PANEL), vec![body(Some(text))])
    }

    #[test]
    fn the_primary_description_wins_untrimmed() {
        let chosen = choose_video_description(Some("  Hello.  "), &[structured("Panel text")])
            .expect("a description");
        assert_eq!(chosen.source, DescriptionSource::SecondaryInfo);
        assert_eq!(chosen.text, "  Hello.  ");
    }

    #[test]
    fn a_blank_primary_falls_back_to_the_panel() {
        for primary in [None, Some(""), Some("  \n\t ")] {
            let chosen = choose_video_description(primary, &[structured("Panel text")])
                .expect("a description");
            assert_eq!(chosen.source, DescriptionSource::StructuredPanel);
            assert_eq!(chosen.text, "Panel text");
        }
    }

    #[test]
    fn only_the_structured_panel_counts() {
        let panels = vec![
            panel(Some("engagement-panel-comments"), vec![body(Some("No"))]),
            panel(None, vec![body(Some("No"))]),
            structured("Yes"),
        ];
        let chosen = choose_video_description(None, &panels).expect("a description");
        assert_eq!(chosen.text, "Yes");
        assert_eq!(choose_video_description(None, &panels[..2]), None);
        assert_eq!(choose_video_description(None, &[]), None);
    }

    #[test]
    fn the_first_panel_and_first_body_win() {
        let panels = vec![
            panel(
                Some(STRUCTURED_DESCRIPTION_PANEL),
                vec![
                    DescriptionPanelItem {
                        is_expandable_description_body: false,
                        attributed_description_body_text: Some("Header".to_string()),
                    },
                    body(Some("First body")),
                    body(Some("Second body")),
                ],
            ),
            structured("Later panel"),
        ];
        let chosen = choose_video_description(None, &panels).expect("a description");
        assert_eq!(chosen.text, "First body");
    }

    #[test]
    fn a_body_without_text_is_no_description() {
        let panels = vec![panel(
            Some(STRUCTURED_DESCRIPTION_PANEL),
            vec![body(None), body(Some("Later body"))],
        )];
        // The first expandable body decides, text or not.
        assert_eq!(choose_video_description(None, &panels), None);
        let panels = vec![panel(Some(STRUCTURED_DESCRIPTION_PANEL), vec![])];
        assert_eq!(choose_video_description(None, &panels), None);
    }

    #[test]
    fn an_empty_panel_text_is_still_a_description() {
        // Unlike the primary, the panel text is not checked
        // for emptiness.
        let chosen = choose_video_description(None, &[structured("")]).expect("a description");
        assert_eq!(chosen.source, DescriptionSource::StructuredPanel);
        assert_eq!(chosen.text, "");
    }
}
