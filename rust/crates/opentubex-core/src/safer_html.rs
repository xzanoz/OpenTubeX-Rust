//! The `v-safer-html` directive's decisions, ported from
//! `src/renderer/directives/vSaferHtml.js`. Vue, the DOM, the native
//! Sanitizer, DOMPurify, and image placeholders stay with the caller: it
//! passes the value, old value, and modifiers, then applies the returned
//! action with the allowlists below. The tests below mirror
//! `tests/unit/safer-html.test.mjs`.

/// One allowed element and the attributes it may keep.
pub struct AllowedElement {
    pub name: &'static str,
    pub attributes: &'static [&'static str],
}

const fn element(name: &'static str) -> AllowedElement {
    AllowedElement {
        name,
        attributes: &[],
    }
}

/// Release-note markup: what the lenient sanitizer allows, native or
/// DOMPurify alike. Forms and styles are deliberately absent.
pub const LENIENT_ELEMENTS: &[AllowedElement] = &[
    element("br"),
    element("code"),
    element("del"),
    element("em"),
    element("h1"),
    element("h2"),
    element("h3"),
    element("h4"),
    element("h5"),
    element("h6"),
    element("hr"),
    element("kbd"),
    element("p"),
    element("pre"),
    element("s"),
    element("strong"),
    element("summary"),
    element("table"),
    element("tbody"),
    element("td"),
    element("th"),
    element("thead"),
    element("tr"),
    element("ul"),
    AllowedElement {
        name: "a",
        attributes: &["href", "title"],
    },
    AllowedElement {
        name: "blockquote",
        attributes: &["data-alert"],
    },
    AllowedElement {
        name: "details",
        attributes: &["open"],
    },
    AllowedElement {
        name: "img",
        attributes: &["alt", "height", "loading", "src", "title", "width"],
    },
    AllowedElement {
        name: "li",
        attributes: &["value"],
    },
    AllowedElement {
        name: "ol",
        attributes: &["start"],
    },
];

/// The strict configuration used in most places. `style` on `img` is for
/// live chat emojis; see [`kept_style`].
pub const STRICT_ELEMENTS: &[AllowedElement] = &[
    element("br"),
    element("b"),
    element("i"),
    element("mark"),
    element("s"),
    AllowedElement {
        name: "a",
        attributes: &["data-time", "dir", "href", "lang", "tabindex"],
    },
    AllowedElement {
        name: "img",
        attributes: &["alt", "height", "loading", "src", "style", "title", "width"],
    },
];

/// The DOMPurify fallback config derived from an allowlist, matching the
/// native one instead of DOMPurify's default, which keeps forms and
/// styles. Attribute order follows the original's derivation.
pub struct DomPurifyConfig {
    pub allowed_tags: Vec<&'static str>,
    pub allowed_attr: Vec<&'static str>,
}

pub fn dom_purify_config(elements: &[AllowedElement]) -> DomPurifyConfig {
    DomPurifyConfig {
        allowed_tags: elements.iter().map(|entry| entry.name).collect(),
        allowed_attr: elements
            .iter()
            .flat_map(|entry| entry.attributes.iter().copied())
            .collect(),
    }
}

/// The strict DOMPurify config, whose attribute list the original spells
/// out (alphabetical) rather than deriving.
pub fn dom_purify_strict_config() -> DomPurifyConfig {
    DomPurifyConfig {
        allowed_tags: vec!["br", "b", "i", "mark", "s", "a", "img"],
        allowed_attr: vec![
            "alt",
            "data-time",
            "dir",
            "height",
            "href",
            "lang",
            "loading",
            "src",
            "style",
            "tabindex",
            "title",
            "width",
        ],
    }
}

/// Whether the native Sanitizer is used: always on Electron, otherwise
/// when the engine has both `Sanitizer` and `HTMLElement.prototype.setHTML`.
pub fn use_native_sanitizer(is_electron: bool, has_sanitizer: bool, has_set_html: bool) -> bool {
    is_electron || (has_sanitizer && has_set_html)
}

/// Text without markup or entities shows the same without the sanitizer,
/// and stays text.
pub fn is_plain_text(value: &str) -> bool {
    !value.contains('<') && !value.contains('&')
}

fn contains_tag(value: &str, tags: &[&str]) -> bool {
    let lower = value.to_ascii_lowercase();
    tags.iter().any(|tag| {
        lower.match_indices(&format!("<{tag}")).any(|(at, _)| {
            lower[at + tag.len() + 1..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-')
        })
    })
}

#[derive(Debug, PartialEq)]
pub enum SaferHtmlAction {
    /// The value did not change.
    NoChange,
    /// Set `textContent` and clean up image placeholders.
    SetText,
    /// Sanitize and insert as HTML.
    Sanitize {
        lenient: bool,
        /// Chromium doesn't set up the disclosure widget for `details`
        /// elements `setHTML` creates; the caller recreates them (native
        /// lenient path only).
        recreate_details: bool,
        /// Remote styles could lay content over app controls, so strict
        /// markup keeps only emoji alignment; see [`kept_style`].
        strip_styles: bool,
        /// Add image placeholders instead of cleaning them up.
        image_placeholders: bool,
    },
}

/// Decides one directive update. `value` is `None` for a non-string value,
/// which the original still sanitizes and always gives placeholders.
pub fn safer_html_action(
    value: Option<&str>,
    old_value: Option<&str>,
    lenient: bool,
    native_sanitizer: bool,
) -> SaferHtmlAction {
    // The original applies on mount (oldValue null) and on change.
    if old_value.is_some() && value == old_value {
        return SaferHtmlAction::NoChange;
    }
    if let Some(value) = value {
        if is_plain_text(value) {
            return SaferHtmlAction::SetText;
        }
    }
    SaferHtmlAction::Sanitize {
        lenient,
        recreate_details: lenient
            && native_sanitizer
            && value.is_some_and(|value| contains_tag(value, &["details"])),
        strip_styles: !lenient,
        image_placeholders: value.is_none_or(|value| contains_tag(value, &["img", "image"])),
    }
}

/// The style a styled element keeps under the strict rules: only the
/// `vertical-align: middle` of live chat emojis. Everything else,
/// positioning included, is removed.
pub fn kept_style<'a>(tag_name: &str, style: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let align_middle = tag_name == "IMG"
        && style
            .iter()
            .any(|(property, value)| *property == "verticalAlign" && *value == "middle");
    if align_middle {
        vec![("verticalAlign", "middle")]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_fallback_only_keeps_the_release_note_markup() {
        let config = dom_purify_config(LENIENT_ELEMENTS);
        assert!(config.allowed_tags.contains(&"details") && config.allowed_tags.contains(&"a"));
        for tag in ["form", "input", "button", "textarea", "style"] {
            assert!(!config.allowed_tags.contains(&tag), "{tag}");
        }
        for attribute in ["style", "action", "formaction", "class"] {
            assert!(!config.allowed_attr.contains(&attribute), "{attribute}");
        }
    }

    #[test]
    fn remote_styles_cannot_position_content_only_emoji_alignment_remains() {
        let overlay = [("position", "fixed"), ("inset", "0"), ("zIndex", "9999")];
        let link = [
            ("position", "fixed"),
            ("inset", "0"),
            ("verticalAlign", "middle"),
        ];
        let emoji = [("verticalAlign", "middle"), ("position", "absolute")];
        assert_eq!(kept_style("IMG", &overlay), Vec::new());
        assert_eq!(kept_style("A", &link), Vec::new());
        assert_eq!(kept_style("IMG", &emoji), vec![("verticalAlign", "middle")]);
    }

    #[test]
    fn only_text_without_markup_or_entities_skips_the_sanitizer() {
        assert_eq!(
            safer_html_action(Some("A plain title"), None, false, false),
            SaferHtmlAction::SetText
        );
        for value in ["Tom &amp; Jerry", "<img src=x onerror=alert(1)>", "a < b"] {
            assert!(
                matches!(
                    safer_html_action(Some(value), None, false, false),
                    SaferHtmlAction::Sanitize { .. }
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn unchanged_values_and_details_and_placeholders() {
        assert_eq!(
            safer_html_action(Some("<p>x</p>"), Some("<p>x</p>"), false, false),
            SaferHtmlAction::NoChange
        );
        assert_eq!(
            safer_html_action(
                Some("<details><summary>s</summary></details>"),
                None,
                true,
                true
            ),
            SaferHtmlAction::Sanitize {
                lenient: true,
                recreate_details: true,
                strip_styles: false,
                image_placeholders: false,
            }
        );
        assert!(matches!(
            safer_html_action(None, None, false, false),
            SaferHtmlAction::Sanitize {
                image_placeholders: true,
                ..
            }
        ));
    }
}
