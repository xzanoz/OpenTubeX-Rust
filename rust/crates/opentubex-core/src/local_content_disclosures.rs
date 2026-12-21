//! Port of the pure `extractLocalContentDisclosures` from
//! `src/renderer/helpers/api/local.js`, reduced to the panel/item/run
//! fields it reads (the `YTNodes.StructuredDescriptionContent` and
//! `HowThisWasMadeSectionView` type checks become flags). The unit tests
//! below mirror `tests/unit/local-content-disclosures.test.mjs`.

/// One text run; `endpoint_url` is `run.endpoint?.metadata?.url`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub endpoint_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub runs: Vec<Run>,
}

/// A structured-description item; only `how_this_was_made` items are kept
/// (the JS `filterType(YTNodes.HowThisWasMadeSectionView)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub how_this_was_made: bool,
    pub body_header: Option<Text>,
    pub body_text: Option<Text>,
    pub attribution_text: Option<Text>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    pub target_id: String,
    /// `content.is(YTNodes.StructuredDescriptionContent)`, with its items.
    pub structured_items: Option<Vec<Item>>,
}

/// `info.page[1].engagement_panels`; `None` anywhere the JS optional
/// chaining would stop.
pub type EngagementPanels = Option<Vec<Panel>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disclosure {
    pub label: String,
    pub description: String,
    pub attribution: String,
    pub is_ai_generated: bool,
}

const AI_HELP_URLS: [&str; 2] = [
    "support.google.com/youtube/answer/15447836",
    "support.google.com/youtube/answer/14328491",
];

/// Drops the trailing "Learn more" link run, in any language.
fn link_free_end(runs: &[Run]) -> Option<String> {
    if runs.len() > 1 && runs[runs.len() - 1].endpoint_url.is_some() {
        Some(
            runs[..runs.len() - 1]
                .iter()
                .map(|run| run.text.as_str())
                .collect(),
        )
    } else {
        None
    }
}

/// The JS `/\s*Learn more\.?$/i` replacement, then `.trim()`.
fn strip_learn_more(text: &str) -> String {
    let trimmed = text.trim_end();
    let without_dot = trimmed.strip_suffix('.').unwrap_or(trimmed);
    let lower = without_dot.to_lowercase();
    let stripped = if lower.ends_with("learn more") {
        &without_dot[..without_dot.len() - "learn more".len()]
    } else {
        without_dot
    };
    // Only strip the dot when it followed "Learn more".
    let stripped = if lower.ends_with("learn more") {
        stripped
    } else {
        trimmed
    };
    stripped.trim().to_string()
}

pub fn extract_local_content_disclosures(panels: &EngagementPanels) -> Option<Vec<Disclosure>> {
    let panels = panels.as_ref()?;
    let panel = panels
        .iter()
        .find(|panel| panel.target_id == "engagement-panel-structured-description")?;
    let items = panel.structured_items.as_ref()?;

    let disclosures: Vec<Disclosure> = items
        .iter()
        .filter(|item| item.how_this_was_made)
        .map(|item| {
            let body = item.body_text.as_ref();
            let description = body
                .and_then(|body| link_free_end(&body.runs).or_else(|| Some(body.text.clone())))
                .map(|text| strip_learn_more(&text))
                .unwrap_or_default();
            Disclosure {
                label: item
                    .body_header
                    .as_ref()
                    .map(|t| t.text.clone())
                    .unwrap_or_default(),
                description,
                attribution: item
                    .attribution_text
                    .as_ref()
                    .map(|t| t.text.clone())
                    .unwrap_or_default(),
                // The label is translated, but its "Learn more" link leads
                // to the help article about AI content.
                is_ai_generated: body.is_some_and(|body| {
                    body.runs.iter().any(|run| {
                        run.endpoint_url.as_deref().is_some_and(|url| {
                            AI_HELP_URLS.iter().any(|help| {
                                url.split(help).nth(1).is_some_and(|rest| {
                                    !rest
                                        .chars()
                                        .next()
                                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                                })
                            })
                        })
                    })
                }),
            }
        })
        .collect();

    if disclosures.is_empty() {
        None
    } else {
        Some(disclosures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(content: &str) -> Option<Text> {
        Some(Text {
            text: content.into(),
            runs: vec![],
        })
    }

    fn video_info(items: Vec<Item>) -> EngagementPanels {
        Some(vec![
            Panel::default(),
            Panel {
                target_id: "engagement-panel-structured-description".into(),
                structured_items: Some(items),
            },
        ])
    }

    fn section(header: Option<Text>, body: Option<Text>, attribution: Option<Text>) -> Item {
        Item {
            how_this_was_made: true,
            body_header: header,
            body_text: body,
            attribution_text: attribution,
        }
    }

    #[test]
    fn extracts_disclosure_text_and_attribution() {
        let info = video_info(vec![section(
            text("Altered or synthetic content"),
            text("Sound or visuals were significantly edited. Learn more."),
            text("Disclosure added by the creator"),
        )]);
        assert_eq!(
            extract_local_content_disclosures(&info),
            Some(vec![Disclosure {
                label: "Altered or synthetic content".into(),
                description: "Sound or visuals were significantly edited.".into(),
                attribution: "Disclosure added by the creator".into(),
                is_ai_generated: false,
            }])
        );
    }

    #[test]
    fn recognizes_a_translated_ai_disclosure_by_its_help_link() {
        let body =
            "Audioinhalte oder visuelle Inhalte wurden mit KI generiert. Weitere Informationen";
        let (main, link) = body.split_at(body.find("Weitere").unwrap());
        let url = "//support.google.com/youtube/answer/15447836?hl=de";
        let info = video_info(vec![section(
            text("Mit KI erstellt"),
            Some(Text {
                text: body.into(),
                runs: vec![
                    Run {
                        text: main.into(),
                        endpoint_url: None,
                    },
                    Run {
                        text: link.into(),
                        endpoint_url: Some(url.into()),
                    },
                ],
            }),
            None,
        )]);
        let items = extract_local_content_disclosures(&info).unwrap();
        assert!(items[0].is_ai_generated);
        assert_eq!(
            items[0].description,
            "Audioinhalte oder visuelle Inhalte wurden mit KI generiert."
        );
    }

    #[test]
    fn handles_absent_panels_empty_sections_and_missing_optional_text() {
        for info in [None, Some(vec![]), video_info(vec![])] {
            assert_eq!(extract_local_content_disclosures(&info), None);
        }
        assert_eq!(
            extract_local_content_disclosures(&video_info(vec![section(None, None, None)])),
            Some(vec![Disclosure {
                label: String::new(),
                description: String::new(),
                attribution: String::new(),
                is_ai_generated: false,
            }])
        );
    }
}
