//! `repairInvidiousManifest`, ported from
//! `src/renderer/helpers/player/utils.js`.
//! The unit tests below mirror `tests/unit/invidious-manifest-repair.test.mjs`.
//!
//! `Intl.DisplayNames('en-US', { type: 'language' })` stays with the
//! caller, which supplies the language name lookup.

/// One node of the parsed DASH manifest, as Shaka's XML parser gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmlNode {
    pub tag_name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<XmlChild>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlChild {
    Text(String),
    Node(XmlNode),
}

impl XmlNode {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, value)| value.as_str())
    }

    fn set_attribute(&mut self, name: &str, value: String) {
        match self
            .attributes
            .iter_mut()
            .find(|(existing, _)| existing == name)
        {
            Some((_, existing)) => *existing = value,
            None => self.attributes.push((name.to_owned(), value)),
        }
    }

    fn remove_attribute(&mut self, name: &str) {
        self.attributes.retain(|(existing, _)| existing != name);
    }
}

/// Label the audio adaptation sets of an Invidious manifest from the
/// `xtags` of their stream URLs, replacing Invidious's bitrate labels
/// and roles, which would otherwise read as separate audio tracks.
pub fn repair_invidious_manifest(periods: &mut [XmlNode], language_name: impl Fn(&str) -> String) {
    for period in periods.iter_mut() {
        for child in period.children.iter_mut() {
            let XmlChild::Node(adaptation_set) = child else {
                continue;
            };
            if adaptation_set.tag_name != "AdaptationSet"
                || !adaptation_set
                    .attribute("mimeType")
                    .is_some_and(|mime| mime.starts_with("audio/"))
            {
                continue;
            }
            repair_audio_adaptation_set(adaptation_set, &language_name);
        }
    }
}

fn repair_audio_adaptation_set(
    adaptation_set: &mut XmlNode,
    language_name: &impl Fn(&str) -> String,
) {
    // Invidious adds a label to every audio stream with its bitrate;
    // remove those labels so they don't get treated as multiple tracks.
    adaptation_set.remove_attribute("label");

    // Invidious gives the first audio stream the main role and the rest
    // the alternate role regardless of which one is actually the main track.
    if let Some(role_index) = adaptation_set
        .children
        .iter()
        .position(|child| matches!(child, XmlChild::Node(node) if node.tag_name == "Role"))
    {
        adaptation_set.children.remove(role_index);
    }

    // Extract the language and audio content type from the URL if
    // available and add the language, role and label to the adaptation set.
    let Some(base_url) = adaptation_set
        .children
        .iter()
        .find_map(|child| match child {
            XmlChild::Node(node) if node.tag_name == "Representation" => Some(node),
            _ => None,
        })
        .and_then(|representation| {
            representation
                .children
                .iter()
                .find_map(|child| match child {
                    XmlChild::Node(node) if node.tag_name == "BaseURL" => Some(node),
                    _ => None,
                })
        })
        .and_then(|base_url| match base_url.children.first() {
            Some(XmlChild::Text(text)) => Some(text.clone()),
            _ => None,
        })
    else {
        return;
    };
    if base_url.is_empty() {
        return;
    }

    // Proxied manifests can use relative URLs, and only the query matters here.
    let unescaped = base_url.replace("&amp;", "&");
    let Some(xtags) = query_param(&unescaped, "xtags") else {
        return;
    };
    let xtags: Vec<&str> = xtags.split(':').collect();
    let lang = xtags
        .iter()
        .find(|xtag| xtag.starts_with("lang="))
        .map(|xtag| xtag["lang=".len()..].to_owned());
    let audio_content = xtags
        .iter()
        .find(|xtag| xtag.starts_with("acont="))
        .map(|xtag| xtag["acont=".len()..].to_owned());

    let mut label_parts: Vec<String> = Vec::new();
    if let Some(lang) = &lang {
        if !lang.is_empty() {
            adaptation_set.set_attribute("lang", lang.clone());
            label_parts.push(language_name(lang));
        }
    }

    if let Some(audio_content) = &audio_content {
        if !audio_content.is_empty() {
            let (role, label) = match audio_content.as_str() {
                "original" => ("main", Some("original")),
                "dubbed" | "dubbed-auto" => ("dub", None),
                "descriptive" => ("description", Some("descriptive")),
                "secondary" => ("alternate", Some("secondary")),
                _ => ("alternate", Some("alternative")),
            };
            if let Some(label) = label {
                label_parts.push(label.to_owned());
            }
            adaptation_set.children.push(XmlChild::Node(XmlNode {
                tag_name: "Role".to_owned(),
                attributes: vec![
                    (
                        "schemeIdUri".to_owned(),
                        "urn:mpeg:dash:role:2011".to_owned(),
                    ),
                    ("value".to_owned(), role.to_owned()),
                ],
                children: Vec::new(),
            }));
        }
    }

    if !label_parts.is_empty() {
        adaptation_set.set_attribute("label", label_parts.join(" "));
    }
}

/// One `URLSearchParams.get`: the first match, percent-decoded with
/// `+` as a space.
fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' => match value
                .get(index + 1..index + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            {
                Some(byte) => {
                    decoded.push(byte);
                    index += 3;
                }
                None => {
                    decoded.push(bytes[index]);
                    index += 1;
                }
            },
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(tag_name: &str, attributes: &[(&str, &str)], children: Vec<XmlChild>) -> XmlChild {
        XmlChild::Node(XmlNode {
            tag_name: tag_name.to_owned(),
            attributes: attributes
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            children,
        })
    }

    // Mirrors tests/unit/invidious-manifest-repair.test.mjs; the
    // DisplayNames lookup is stubbed with the one name it asks for.
    #[test]
    fn labels_audio_tracks_from_proxied_manifests_with_relative_stream_urls() {
        // Invidious proxies Invidious companion streams on its own origin.
        let base_url =
            "/companion/videoplayback?id=abc&amp;itag=140&amp;xtags=acont%3Doriginal%3Alang%3Den";
        let adaptation_set = XmlNode {
            tag_name: "AdaptationSet".to_owned(),
            attributes: vec![
                ("mimeType".to_owned(), "audio/mp4".to_owned()),
                ("label".to_owned(), "128k".to_owned()),
            ],
            children: vec![
                node("Role", &[("value", "main")], Vec::new()),
                node(
                    "Representation",
                    &[],
                    vec![node(
                        "BaseURL",
                        &[],
                        vec![XmlChild::Text(base_url.to_owned())],
                    )],
                ),
            ],
        };
        let mut periods = vec![XmlNode {
            tag_name: "Period".to_owned(),
            attributes: Vec::new(),
            children: vec![XmlChild::Node(adaptation_set)],
        }];

        repair_invidious_manifest(&mut periods, |lang| match lang {
            "en" => "English".to_owned(),
            other => other.to_owned(),
        });

        let XmlChild::Node(adaptation_set) = &periods[0].children[0] else {
            panic!("adaptation set");
        };
        assert_eq!(adaptation_set.attribute("lang"), Some("en"));
        assert_eq!(adaptation_set.attribute("label"), Some("English original"));
        let role = adaptation_set
            .children
            .iter()
            .find_map(|child| match child {
                XmlChild::Node(node) if node.tag_name == "Role" => Some(node),
                _ => None,
            })
            .expect("role");
        assert_eq!(role.attribute("value"), Some("main"));
    }
}
