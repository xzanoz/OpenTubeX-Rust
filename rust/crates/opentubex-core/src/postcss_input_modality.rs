//! Port of `_scripts/rspack/postcssInputModality.js`.
//! Tests mirror `tests/unit/postcss-input-modality.test.mjs`.
//! The caller owns PostCSS parsing: it hands each rule's selector list
//! and declaration property names in, and writes the returned selector
//! list back. Rules are transformed one at a time, as the plugin's
//! `Rule` visitor does.
//!
//! `:focus-visible` styles, including those of third-party stylesheets
//! such as Shaka's tooltips, apply only during keyboard navigation (no
//! `hideOutlines`) and in text fields. Chromium makes a clicked element
//! match `:focus-visible` after any key press without Ctrl, Alt or
//! Meta, so a shortcut such as F1 would otherwise highlight it as if
//! Tab had reached it. Selectors that already check `hideOutlines`
//! stay as they are.
//!
//! `:hover` tints don't apply after touch input (`touchInput`), since a
//! tapped element stays hovered until the next tap elsewhere, which
//! looks as if it had kept the focus. Rules that also show, hide, move
//! or resize something keep their `:hover`, since a tap is the only way
//! to trigger them on touch screens.

/// `:where()` adds no specificity, so the cascade stays as written. Text
/// fields show their focus for any input, as Chromium does, since it
/// marks where typing goes.
pub const KEYBOARD_NAVIGATION: &str = ":where(:root:not(.hideOutlines) *, textarea, [contenteditable]:not([contenteditable='false']), input:not([type=button], [type=checkbox], [type=color], [type=file], [type=hidden], [type=image], [type=radio], [type=range], [type=reset], [type=submit]))";

pub const POINTER_HOVER: &str = ":where(:root:not(.touchInput) *)";

/// Whether a declaration only paints, so its rule's `:hover` is a tint.
/// The JavaScript `PAINT_PROPERTY` pattern, spelled out.
pub fn is_paint_property(prop: &str) -> bool {
    if prop.starts_with("--") {
        return true;
    }
    if matches!(
        prop,
        "background"
            | "background-color"
            | "background-image"
            | "box-shadow"
            | "color"
            | "cursor"
            | "fill"
            | "filter"
            | "outline"
            | "outline-color"
            | "outline-offset"
            | "stroke"
            | "transition"
    ) {
        return true;
    }
    if prop == "text-decoration" || prop.starts_with("text-decoration-") {
        return true;
    }
    // border-color, border-top-color, border-inline-start-color, ...
    if let Some(rest) = prop.strip_prefix("border") {
        let rest = rest.strip_suffix("-color").unwrap_or("");
        return matches!(
            rest,
            "" | "-block"
                | "-inline"
                | "-top"
                | "-right"
                | "-bottom"
                | "-left"
                | "-block-start"
                | "-block-end"
                | "-inline-start"
                | "-inline-end"
        ) && prop.ends_with("-color");
    }
    false
}

/// Appends `suffix` after every `pseudo` not followed by a word
/// character or hyphen (the JavaScript `/:focus-visible(?![\w-])/g`).
fn guard_pseudo(selector: &str, pseudo: &str, suffix: &str) -> String {
    let mut result = String::new();
    let mut rest = selector;
    while let Some(at) = rest.find(pseudo) {
        let after = &rest[at + pseudo.len()..];
        result.push_str(&rest[..at + pseudo.len()]);
        if !after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            result.push_str(suffix);
        }
        rest = after;
    }
    result.push_str(rest);
    result
}

/// Splits a selector list on its top-level commas, keeping the spacing
/// PostCSS would print: selectors are trimmed and joined with `, `.
fn split_selectors(selector: &str) -> Vec<String> {
    let mut selectors = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut chars = selector.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(open) => {
                current.push(c);
                if c == '\\' {
                    if let Some(escaped) = chars.next() {
                        current.push(escaped);
                    }
                } else if c == open {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    current.push(c);
                }
                '(' | '[' => {
                    depth += 1;
                    current.push(c);
                }
                ')' | ']' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => {
                    selectors.push(current.trim().to_string());
                    current = String::new();
                }
                _ => current.push(c),
            },
        }
    }
    selectors.push(current.trim().to_string());
    selectors
}

/// One rule's selector list after limiting it to the input it is meant
/// for, which App.vue tracks with classes on the root element.
/// `declaration_props` are the rule's declaration properties in order;
/// non-declaration children (comments, nested rules) don't affect the
/// hover decision and are not passed.
pub fn transform_rule_selector(selector: &str, declaration_props: &[&str]) -> String {
    let focus_visible = selector.contains(":focus-visible");
    let hover =
        selector.contains(":hover") && declaration_props.iter().all(|prop| is_paint_property(prop));
    if !focus_visible && !hover {
        return selector.to_string();
    }
    split_selectors(selector)
        .iter()
        .map(|selector| {
            let mut selector = selector.clone();
            if focus_visible && !selector.contains("hideOutlines") {
                selector = guard_pseudo(&selector, ":focus-visible", KEYBOARD_NAVIGATION);
            }
            if hover {
                selector = guard_pseudo(&selector, ":hover", POINTER_HOVER);
            }
            selector
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard() -> String {
        format!(":focus-visible{KEYBOARD_NAVIGATION}")
    }

    fn pointer() -> String {
        format!(":hover{POINTER_HOVER}")
    }

    #[test]
    fn limits_every_focus_visible_in_a_selector_list_to_keyboard_navigation() {
        let keyboard = keyboard();
        assert_eq!(
            transform_rule_selector(
                ".a:focus-visible::before, .b:is(:hover, :focus-visible), .c:not(:focus-visible), .d:has(input:focus-visible)",
                &["opacity"]
            ),
            format!(
                ".a{keyboard}::before, .b:is(:hover, {keyboard}), .c:not({keyboard}), .d:has(input{keyboard})"
            )
        );
    }

    #[test]
    fn leaves_selectors_that_already_check_for_keyboard_navigation_alone() {
        let guarded =
            ":root:not(.hideOutlines) .a:focus-visible, :where(:root:not(.hideOutlines)) :focus-visible";
        assert_eq!(transform_rule_selector(guarded, &["opacity"]), guarded);
        assert_eq!(
            transform_rule_selector(".a:focus, .b:focus-within", &[]),
            ".a:focus, .b:focus-within"
        );
    }

    #[test]
    fn limits_hover_tints_to_pointers_that_hover_and_keeps_hover_that_shows_something() {
        assert_eq!(
            transform_rule_selector(
                ".a:is(:hover, :focus-visible), .b:hover .c",
                &["background-color", "--fill", "border-inline-color"]
            ),
            format!(".a:is({}, {}), .b{} .c", pointer(), keyboard(), pointer())
        );
        let reveal = ".menu:hover > .submenu";
        assert_eq!(
            transform_rule_selector(reveal, &["color", "visibility"]),
            reveal
        );
    }
}
