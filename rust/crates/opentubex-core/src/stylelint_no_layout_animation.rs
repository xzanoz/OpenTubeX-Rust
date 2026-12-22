//! Port of `_scripts/lint/stylelintNoLayoutAnimation.mjs`, the
//! `opentubex/no-layout-animation-properties` rule. It covers what
//! stylelint-high-performance-animation misses: logical shorthands such as
//! `inset`, `gap`, `padding-inline`, and `margin-block`, flex and grid
//! tracks, and transition lists kept in custom properties. Like that rule,
//! it ignores paint-only properties.
//!
//! The caller owns PostCSS and stylelint: it walks declarations and calls
//! [`check_declaration`] with the property, value, the raw text between
//! them (`decl.raws.between`, usually `": "`), whether the declaration sits
//! in a `@keyframes` rule, and whether a later sibling declares
//! `transition-property`. Indexes are byte offsets, matching the
//! JavaScript UTF-16 offsets for the ASCII text CSS properties use.

/// The stylelint rule name.
pub const RULE_NAME: &str = "opentubex/no-layout-animation-properties";

/// Layout properties that stylelint-high-performance-animation also reports.
pub const UPSTREAM_LAYOUT_PROPERTIES: &[&str] = &[
    "position",
    "top",
    "bottom",
    "left",
    "right",
    "inset-block-start",
    "inset-block-end",
    "inset-inline-start",
    "inset-inline-end",
    "width",
    "height",
    "inline-size",
    "block-size",
    "min-width",
    "max-width",
    "min-height",
    "max-height",
    "min-inline-size",
    "max-inline-size",
    "min-block-size",
    "max-block-size",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "padding-block-start",
    "padding-block-end",
    "padding-inline-start",
    "padding-inline-end",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "margin-block-start",
    "margin-block-end",
    "margin-inline-start",
    "margin-inline-end",
    "display",
    "border",
    "border-width",
    "border-spacing",
    "border-collapse",
    "font",
    "font-size",
    "font-family",
    "font-weight",
    "font-style",
    "line-height",
    "float",
    "clear",
    "overflow",
    "overflow-x",
    "overflow-y",
    "overflow-block",
    "overflow-inline",
    "vertical-align",
    "white-space",
    "list-style",
    "list-style-type",
    "zoom",
    "content",
    "box-sizing",
    "text-shadow",
    "text-align",
    "text-indent",
    "text-transform",
    "text-overflow",
    "word-wrap",
    "letter-spacing",
    "appearance",
    "direction",
];

/// Layout properties that stylelint-high-performance-animation does not know.
pub const EXTRA_LAYOUT_PROPERTIES: &[&str] = &[
    "inset",
    "inset-block",
    "inset-inline",
    "padding-block",
    "padding-inline",
    "margin-block",
    "margin-inline",
    "gap",
    "row-gap",
    "column-gap",
    "grid-gap",
    "grid-row-gap",
    "grid-column-gap",
    "grid",
    "grid-template",
    "grid-template-columns",
    "grid-template-rows",
    "grid-template-areas",
    "grid-auto-columns",
    "grid-auto-rows",
    "grid-area",
    "grid-row",
    "grid-column",
    "flex",
    "flex-basis",
    "flex-grow",
    "flex-shrink",
    "order",
    "aspect-ratio",
    "border-block",
    "border-inline",
    "border-block-width",
    "border-inline-width",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
    "border-block-start",
    "border-block-end",
    "border-inline-start",
    "border-inline-end",
    "border-block-start-width",
    "border-block-end-width",
    "border-inline-start-width",
    "border-inline-end-width",
    "columns",
    "column-count",
    "column-width",
    "word-spacing",
    "tab-size",
    "font-stretch",
    "font-width",
    "font-variation-settings",
    "contain-intrinsic-size",
    "contain-intrinsic-inline-size",
    "contain-intrinsic-block-size",
    "contain-intrinsic-width",
    "contain-intrinsic-height",
    "shape-outside",
    "shape-margin",
];

/// Keywords of the transition shorthand that are not property names.
const TRANSITION_KEYWORDS: &[&str] = &[
    "linear",
    "ease",
    "ease-in",
    "ease-out",
    "ease-in-out",
    "step-start",
    "step-end",
    "normal",
    "allow-discrete",
    "none",
    "initial",
    "inherit",
    "unset",
    "revert",
    "revert-layer",
];

/// One part of a split value, with its offset in the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    pub index: usize,
}

/// Splits a value at top-level commas or whitespace, keeping each part's
/// offset. Parentheses nest; an unmatched `)` drives the depth negative,
/// as in the original, so later separators stop being top-level.
pub fn split_value(value: &str, separator: Separator) -> Vec<Part> {
    let bytes = value.as_bytes();
    let mut parts = Vec::new();
    let mut depth: i64 = 0;
    let mut start = 0;
    for index in 0..=bytes.len() {
        let character = bytes.get(index).copied();
        match character {
            Some(b'(') => depth += 1,
            Some(b')') => depth -= 1,
            _ if index == bytes.len()
                || (depth == 0
                    && character.is_some_and(|byte| match separator {
                        Separator::Comma => byte == b',',
                        Separator::Whitespace => (byte as char).is_whitespace(),
                    })) =>
            {
                let text = &value[start..index];
                let trimmed = text.trim_start();
                if !trimmed.is_empty() {
                    parts.push(Part {
                        text: trimmed.trim_end().to_string(),
                        index: start + text.len() - trimmed.len(),
                    });
                }
                start = index + 1;
            }
            _ => {}
        }
    }
    parts
}

/// The separator [`split_value`] splits at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separator {
    Comma,
    Whitespace,
}

fn is_property_word(text: &str) -> bool {
    // /^-?[a-z][\w-]*$/i
    let rest = text.strip_prefix('-').unwrap_or(text);
    let mut chars = rest.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Strips a vendor prefix: `^-?\w+-` after the leading dash, as the
/// original's `replace(/^-\\w+-/, "")` on the lowercased name.
fn strip_vendor_prefix(name: &str) -> &str {
    if let Some(rest) = name.strip_prefix('-') {
        if let Some(dash) = rest.find('-') {
            let prefix = &rest[..dash];
            if !prefix.is_empty()
                && prefix
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return &rest[dash + 1..];
            }
        }
    }
    name
}

/// The property names a `transition` or `transition-property` value
/// animates, lowercased and without vendor prefixes, with offsets.
pub fn transitioned_properties(value: &str, shorthand: bool) -> Vec<Part> {
    let mut properties = Vec::new();
    for transition in split_value(value, Separator::Comma) {
        let words = if shorthand {
            split_value(&transition.text, Separator::Whitespace)
        } else {
            vec![Part {
                text: transition.text.clone(),
                index: 0,
            }]
        };
        if let Some(property) = words.iter().find(|word| {
            is_property_word(&word.text)
                && !TRANSITION_KEYWORDS.contains(&word.text.to_lowercase().as_str())
        }) {
            properties.push(Part {
                text: strip_vendor_prefix(&property.text.to_lowercase()).to_string(),
                index: transition.index + property.index,
            });
        }
    }
    properties
}

/// One reported layout property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub property: String,
    /// `"a transition"`, `"a transition variable"`, or `"an animation"`.
    pub kind: &'static str,
    /// Offset in the declaration text, or `None` in `@keyframes`, where
    /// the original reports the property word instead.
    pub index: Option<usize>,
    pub end_index: Option<usize>,
    pub message: String,
}

fn message(kind: &str, property: &str) -> String {
    format!(
        "Unexpected layout property ({property}) in {kind}. Animate transform, opacity, \
         clip-path or filter instead, or explain why the layout itself has to move."
    )
}

fn check_value(
    value: &str,
    value_index: usize,
    kind: &'static str,
    properties: &[&str],
    shorthand: bool,
    ignored: &[&str],
    findings: &mut Vec<Finding>,
) {
    for property in transitioned_properties(value, shorthand) {
        if !properties.contains(&property.text.as_str())
            || ignored.contains(&property.text.as_str())
        {
            continue;
        }
        let index = value_index + property.index;
        findings.push(Finding {
            message: message(kind, &property.text),
            end_index: Some(index + property.text.len()),
            index: Some(index),
            property: property.text,
            kind,
        });
    }
}

/// Checks one declaration. `ignored` is the rule's `ignoreProperties`
/// option, matched against the normalized name. A `transition` shorthand
/// is left to a later `transition-property`, which replaces its list.
pub fn check_declaration(
    prop: &str,
    value: &str,
    between: &str,
    in_keyframes: bool,
    has_later_transition_property: bool,
    ignored: &[&str],
) -> Vec<Finding> {
    let property = prop.to_lowercase();
    let mut findings = Vec::new();
    if property.starts_with("--") {
        // The upstream rule never sees transitions declared through a variable.
        if property.contains("transition") {
            let variable: Vec<&str> = UPSTREAM_LAYOUT_PROPERTIES
                .iter()
                .chain(EXTRA_LAYOUT_PROPERTIES)
                .chain(["all"].iter())
                .copied()
                .collect();
            check_value(
                value,
                prop.len() + between.len(),
                "a transition variable",
                &variable,
                true,
                ignored,
                &mut findings,
            );
        }
        return findings;
    }
    if in_keyframes {
        let name = strip_vendor_prefix(&property);
        if EXTRA_LAYOUT_PROPERTIES.contains(&name) && !ignored.contains(&name) {
            findings.push(Finding {
                message: message("an animation", name),
                property: name.to_string(),
                kind: "an animation",
                index: None,
                end_index: None,
            });
        }
        return findings;
    }
    if property == "transition" && !has_later_transition_property {
        check_value(
            value,
            prop.len() + between.len(),
            "a transition",
            EXTRA_LAYOUT_PROPERTIES,
            true,
            ignored,
            &mut findings,
        );
    } else if property == "transition-property" {
        check_value(
            value,
            prop.len() + between.len(),
            "a transition",
            EXTRA_LAYOUT_PROPERTIES,
            false,
            ignored,
            &mut findings,
        );
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(value: &str, shorthand: bool) -> Vec<String> {
        transitioned_properties(value, shorthand)
            .into_iter()
            .map(|part| part.text)
            .collect()
    }

    #[test]
    fn split_keeps_offsets_and_nesting() {
        let parts = split_value(
            " opacity 1s, cubic-bezier(0, 0, 1, 1) gap ",
            Separator::Comma,
        );
        assert_eq!(
            parts,
            [
                Part {
                    text: "opacity 1s".into(),
                    index: 1
                },
                Part {
                    text: "cubic-bezier(0, 0, 1, 1) gap".into(),
                    index: 13
                },
            ]
        );
        assert!(split_value(" , ,", Separator::Comma).is_empty());
        assert!(split_value("", Separator::Whitespace).is_empty());
    }

    #[test]
    fn shorthand_picks_first_property_word() {
        assert_eq!(
            names("opacity 1s ease, gap .2s linear", true),
            ["opacity", "gap"]
        );
        assert_eq!(names("1s ease-in-out inset", true), ["inset"]);
        assert_eq!(names("none", true), Vec::<String>::new());
        assert_eq!(names("all 1s", true), ["all"]);
        assert_eq!(names("-webkit-transform 1s", true), ["transform"]);
        assert_eq!(names("var(--x) 1s", true), Vec::<String>::new());
    }

    #[test]
    fn longhand_takes_whole_part() {
        assert_eq!(names("gap, opacity", false), ["gap", "opacity"]);
        assert_eq!(names("gap 1s", false), Vec::<String>::new());
    }

    #[test]
    fn transition_reports_extra_only() {
        // `width` is the upstream rule's job; `gap` is this rule's.
        let findings = check_declaration("transition", "width 1s, gap 1s", ": ", false, false, &[]);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].property, "gap");
        assert_eq!(findings[0].index, Some(22));
        assert_eq!(findings[0].end_index, Some(25));
        assert!(findings[0].message.contains("(gap) in a transition."));
    }

    #[test]
    fn later_transition_property_replaces_shorthand() {
        assert!(check_declaration("transition", "gap 1s", ": ", false, true, &[]).is_empty());
        let findings = check_declaration(
            "transition-property",
            "gap, opacity",
            ": ",
            false,
            false,
            &[],
        );
        assert_eq!(findings.len(), 1);
    }

    #[test]
    fn variable_sees_upstream_and_all() {
        let findings = check_declaration(
            "--my-transition",
            "width 1s, all 2s",
            ": ",
            false,
            false,
            &[],
        );
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].kind, "a transition variable");
        assert!(check_declaration("--color", "width 1s", ": ", false, false, &[]).is_empty());
        assert!(
            check_declaration("--TRANSITION", "gap 1s", ": ", false, false, &["gap"]).is_empty()
        );
    }

    #[test]
    fn keyframes_and_ignored() {
        let findings = check_declaration("-webkit-gap", "1rem", ": ", true, false, &[]);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].property, "gap");
        assert_eq!(findings[0].index, None);
        assert!(check_declaration("width", "1px", ": ", true, false, &[]).is_empty());
        assert!(check_declaration("gap", "1rem", ": ", true, false, &["gap"]).is_empty());
        assert!(check_declaration("color", "red", ": ", false, false, &[]).is_empty());
    }
}
