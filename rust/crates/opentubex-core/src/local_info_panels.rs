//! Port of `extractLocalInfoPanels` from
//! `src/renderer/helpers/api/local.js`.
//! The unit tests below mirror `tests/unit/local-info-panels.test.mjs`.
//!
//! youtubei.js `VideoInfo` memo nodes become [`InfoPanelInput`]s: the
//! caller walks `contents_memo`, drops containers without content, marks
//! contents nested in a container, and hands over the texts and source
//! endpoint URLs the extractor reads. Fetching stays with the caller.

/// One info panel content node, reduced to the fields the extractor reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InfoPanelContent {
    /// `paragraphs` texts, when the node has them.
    pub paragraphs: Option<Vec<Option<String>>>,
    /// `attributed_paragraphs` texts, used when `paragraphs` is absent.
    pub attributed_paragraphs: Option<Vec<Option<String>>>,
    pub inline_source: Option<String>,
    /// `source.text`; empty when the node carries no source text.
    pub source_text: String,
    pub disclaimer: Option<String>,
    /// `source_endpoint.payload.url`, falling back to `metadata.url`
    /// (the caller resolves that chain).
    pub source_url: Option<String>,
}

/// One panel candidate: a container (with its nested content) or a
/// standalone content node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InfoPanelInput {
    Container {
        title: Option<String>,
        content: InfoPanelContent,
    },
    /// A content node; `nested_in_container` mirrors the memo identity
    /// check that drops contents already shown through their container.
    Content {
        title: Option<String>,
        content: InfoPanelContent,
        nested_in_container: bool,
    },
}

/// An extracted information panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalInfoPanel {
    pub title: String,
    pub paragraphs: Vec<String>,
    pub source: String,
    pub disclaimer: String,
    pub url: String,
}

/// Extracts information panels (publicly funded broadcaster notices, topic
/// context, health sources). `None` mirrors both JavaScript `null` returns:
/// no memo (`has_memo == false`) and no surviving panels.
pub fn extract_local_info_panels(
    has_memo: bool,
    inputs: &[InfoPanelInput],
) -> Option<Vec<LocalInfoPanel>> {
    if !has_memo {
        return None;
    }
    // Containers first, then standalone contents, as the memo walk orders them.
    let ordered = inputs
        .iter()
        .filter(|input| matches!(input, InfoPanelInput::Container { .. }))
        .chain(inputs.iter().filter(|input| {
            matches!(
                input,
                InfoPanelInput::Content {
                    nested_in_container: false,
                    ..
                }
            )
        }));

    let panels: Vec<LocalInfoPanel> = ordered
        .map(|input| {
            let (title, content) = match input {
                InfoPanelInput::Container { title, content } => (title, content),
                InfoPanelInput::Content { title, content, .. } => (title, content),
            };
            let mut paragraphs: Vec<String> = content
                .paragraphs
                .as_ref()
                .or(content.attributed_paragraphs.as_ref())
                .map(|paragraphs| {
                    paragraphs
                        .iter()
                        .filter_map(|paragraph| paragraph.as_deref())
                        .map(|paragraph| paragraph.trim().to_string())
                        .filter(|paragraph| !paragraph.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let mut source = content
                .inline_source
                .clone()
                .filter(|source| !source.is_empty())
                .unwrap_or_else(|| content.source_text.clone());
            let disclaimer = content.disclaimer.clone().unwrap_or_default();

            // Topic panels start their first paragraph with the source name,
            // e.g. "Wikipedia • The Holocaust was..."
            if source.is_empty() && !paragraphs.is_empty() {
                if let Some((prefix_source, rest)) = split_source_prefix(&paragraphs[0]) {
                    source = prefix_source;
                    paragraphs[0] = rest;
                }
            }

            let mut url = content.source_url.clone().unwrap_or_default();
            if let Some(rest) = url.strip_prefix("//") {
                url = format!("https://{rest}");
            }
            if !is_http_url(&url) {
                url = String::new();
            } else if source.is_empty() && disclaimer.is_empty() {
                source = url_host(&url);
            }

            LocalInfoPanel {
                title: title.clone().unwrap_or_default(),
                paragraphs,
                source,
                disclaimer,
                url,
            }
        })
        .filter(|panel| !panel.title.is_empty() || !panel.paragraphs.is_empty())
        .collect();

    if panels.is_empty() {
        None
    } else {
        Some(panels)
    }
}

/// `/^([^•]{1,80}?) • /`: the shortest source name of 1 to 80 characters
/// before a bullet separator.
fn split_source_prefix(paragraph: &str) -> Option<(String, String)> {
    let separator = paragraph.find(" • ")?;
    let source = &paragraph[..separator];
    let length = source.chars().count();
    if !(1..=80).contains(&length) || source.contains('•') {
        return None;
    }
    Some((
        source.to_string(),
        paragraph[separator + " • ".len()..].to_string(),
    ))
}

/// `/^https?:\/\//` plus `URL.canParse`: an http(s) URL with a host.
fn is_http_url(url: &str) -> bool {
    let rest = match url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    {
        Some(rest) => rest,
        None => return false,
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty() && !host.chars().any(|c| c.is_whitespace())
}

fn url_host(url: &str) -> String {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    // `URL.hostname` drops the port and lowercases the host.
    let host = if let Some(end) = host_port.find(']') {
        &host_port[..=end]
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    host.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(paragraphs: &[&str], source_url: Option<&str>) -> InfoPanelContent {
        InfoPanelContent {
            paragraphs: Some(paragraphs.iter().map(|p| Some(p.to_string())).collect()),
            source_url: source_url.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn extracts_topic_broadcaster_and_health_source_panels() {
        let topic = InfoPanelInput::Container {
            title: Some("Climate change".to_string()),
            content: InfoPanelContent {
                attributed_paragraphs: Some(vec![Some(
                    "United Nations • Climate change refers to long-term shifts in temperatures and weather patterns.".to_string(),
                )]),
                source_url: Some("https://www.un.org/en/climatechange/what-is-climate-change".to_string()),
                ..Default::default()
            },
        };
        let broadcaster = InfoPanelInput::Content {
            title: None,
            nested_in_container: false,
            content: InfoPanelContent {
                inline_source: Some("Wikipedia".to_string()),
                ..content(
                    &["DW is a German public broadcast service."],
                    Some("https://en.wikipedia.org/wiki/Deutsche_Welle?wprov=yicw1"),
                )
            },
        };
        let health = InfoPanelInput::Content {
            title: None,
            nested_in_container: false,
            content: InfoPanelContent {
                disclaimer: Some("Learn more about how experts define health sources".to_string()),
                ..content(
                    &["From a doctor licensed in the US"],
                    Some("https://support.google.com/youtube/answer/9795167"),
                )
            },
        };

        assert_eq!(
            extract_local_info_panels(true, &[topic, broadcaster, health]),
            Some(vec![
                LocalInfoPanel {
                    title: "Climate change".to_string(),
                    paragraphs: vec![
                        "Climate change refers to long-term shifts in temperatures and weather patterns.".to_string()
                    ],
                    source: "United Nations".to_string(),
                    disclaimer: String::new(),
                    url: "https://www.un.org/en/climatechange/what-is-climate-change".to_string(),
                },
                LocalInfoPanel {
                    title: String::new(),
                    paragraphs: vec!["DW is a German public broadcast service.".to_string()],
                    source: "Wikipedia".to_string(),
                    disclaimer: String::new(),
                    url: "https://en.wikipedia.org/wiki/Deutsche_Welle?wprov=yicw1".to_string(),
                },
                LocalInfoPanel {
                    title: String::new(),
                    paragraphs: vec!["From a doctor licensed in the US".to_string()],
                    source: String::new(),
                    disclaimer: "Learn more about how experts define health sources".to_string(),
                    url: "https://support.google.com/youtube/answer/9795167".to_string(),
                },
            ])
        );
    }

    #[test]
    fn falls_back_to_the_link_host_and_drops_links_that_cannot_open_externally() {
        let panel = |url: Option<&str>| InfoPanelInput::Content {
            title: None,
            nested_in_container: false,
            content: content(&["A notice."], url),
        };
        assert_eq!(
            extract_local_info_panels(true, &[panel(Some("//example.org/about"))]),
            Some(vec![LocalInfoPanel {
                title: String::new(),
                paragraphs: vec!["A notice.".to_string()],
                source: "example.org".to_string(),
                disclaimer: String::new(),
                url: "https://example.org/about".to_string(),
            }])
        );
        for url in [None, Some("javascript:alert(1)"), Some("/watch?v=abc")] {
            assert_eq!(
                extract_local_info_panels(true, &[panel(url)]),
                Some(vec![LocalInfoPanel {
                    title: String::new(),
                    paragraphs: vec!["A notice.".to_string()],
                    source: String::new(),
                    disclaimer: String::new(),
                    url: String::new(),
                }])
            );
        }
    }

    #[test]
    fn no_memo_nested_contents_and_empty_panels_yield_none() {
        assert_eq!(extract_local_info_panels(false, &[]), None);
        let nested = InfoPanelInput::Content {
            title: None,
            nested_in_container: true,
            content: content(&["Nested."], None),
        };
        assert_eq!(extract_local_info_panels(true, &[nested]), None);
        let empty = InfoPanelInput::Content {
            title: None,
            nested_in_container: false,
            content: content(&["  "], None),
        };
        assert_eq!(extract_local_info_panels(true, &[empty]), None);
    }
}
