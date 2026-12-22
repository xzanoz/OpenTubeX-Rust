//! Port of the pure prop and branch logic in
//! `src/renderer/components/SaferHtmlContent.vue`: the `html` and
//! `lenient` props with their defaults, and which form of the
//! `v-safer-html` directive the template applies.
//!
//! Caller boundary: the sanitization itself lives in the
//! `vSaferHtml` directive (`src/renderer/directives/vSaferHtml.js`,
//! strict config by default, the lenient element list under the
//! `.lenient` modifier) and stays in the caller, as does Vue
//! rendering. This module only resolves the props and picks the
//! directive form; it never touches the HTML string.

/// Which form of the `v-safer-html` directive the template
/// applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaferHtmlMode {
    /// `v-safer-html="html"`: the directive's strict config.
    Strict,
    /// `v-safer-html.lenient="html"`: the directive's lenient
    /// element list, for content such as release notes that needs
    /// headings, tables, and images.
    Lenient,
}

impl SaferHtmlMode {
    /// The directive modifier for this mode, `None` when the
    /// template writes the directive without one.
    pub fn directive_modifier(&self) -> Option<&'static str> {
        match self {
            SaferHtmlMode::Strict => None,
            SaferHtmlMode::Lenient => Some("lenient"),
        }
    }
}

/// The component's props after defaults are applied:
/// `html: { type: String, default: '' }` and
/// `lenient: { type: Boolean, default: false }`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SaferHtmlContent<'a> {
    pub html: &'a str,
    pub lenient: bool,
}

impl<'a> SaferHtmlContent<'a> {
    /// Resolves the props the caller passed; `None` is an omitted
    /// prop and takes the declared default. An explicitly passed
    /// empty string or `false` is kept as passed.
    pub fn resolve(html: Option<&'a str>, lenient: Option<bool>) -> Self {
        SaferHtmlContent {
            html: html.unwrap_or(""),
            lenient: lenient.unwrap_or(false),
        }
    }

    /// The template's `v-if="lenient"` branch: lenient only when
    /// the prop is exactly `true`.
    pub fn mode(&self) -> SaferHtmlMode {
        if self.lenient {
            SaferHtmlMode::Lenient
        } else {
            SaferHtmlMode::Strict
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_props_take_the_declared_defaults() {
        let props = SaferHtmlContent::resolve(None, None);
        assert_eq!(props.html, "");
        assert!(!props.lenient);
        assert_eq!(props, SaferHtmlContent::default());
        assert_eq!(props.mode(), SaferHtmlMode::Strict);
    }

    #[test]
    fn lenient_true_selects_the_lenient_directive_form() {
        let props = SaferHtmlContent::resolve(Some("<h1>Notes</h1>"), Some(true));
        assert_eq!(props.html, "<h1>Notes</h1>");
        assert_eq!(props.mode(), SaferHtmlMode::Lenient);
        assert_eq!(props.mode().directive_modifier(), Some("lenient"));
    }

    #[test]
    fn explicit_false_and_empty_string_are_kept() {
        let props = SaferHtmlContent::resolve(Some(""), Some(false));
        assert_eq!(props.html, "");
        assert!(!props.lenient);
        assert_eq!(props.mode(), SaferHtmlMode::Strict);
        assert_eq!(props.mode().directive_modifier(), None);
    }

    #[test]
    fn props_resolve_independently() {
        let html_only = SaferHtmlContent::resolve(Some("<p>Hi</p>"), None);
        assert_eq!(html_only.mode(), SaferHtmlMode::Strict);
        let lenient_only = SaferHtmlContent::resolve(None, Some(true));
        assert_eq!(lenient_only.html, "");
        assert_eq!(lenient_only.mode(), SaferHtmlMode::Lenient);
    }
}
