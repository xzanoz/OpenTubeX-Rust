//! Port of `src/renderer/components/FtButton/FtButton.vue` (pure logic).
//!
//! Caller boundary: rendering the `<button>`/`RouterLink`, the icon and
//! label slots, and emitting `click` stay with the caller. `None` mirrors
//! a JS `null` prop (callers pass `:text-color="null"`), and a route
//! object for `to` is passed as `has_to` since only its truthiness and
//! presence matter here. There is no JS unit test for this component;
//! the tests below follow the source branches.

pub const DEFAULT_VARIANT: &str = "";
pub const DEFAULT_SHAPE: &str = "round";
pub const DEFAULT_SIZE: &str = "small";
pub const DEFAULT_LABEL: &str = "";
pub const DEFAULT_TEXT_COLOR: &str = "var(--text-with-accent-color)";
pub const DEFAULT_BACKGROUND_COLOR: &str = "var(--accent-color)";
pub const DEFAULT_THEME: &str = "";

pub const VARIANTS: [&str; 6] = ["", "filled", "tonal", "outlined", "text", "elevated"];
pub const SHAPES: [&str; 2] = ["round", "square"];
pub const SIZES: [&str; 5] = ["extra-small", "small", "medium", "large", "extra-large"];

/// The `variant` prop validator.
pub fn is_valid_variant(value: &str) -> bool {
    VARIANTS.contains(&value)
}

/// The `shape` prop validator.
pub fn is_valid_shape(value: &str) -> bool {
    SHAPES.contains(&value)
}

/// The `size` prop validator.
pub fn is_valid_size(value: &str) -> bool {
    SIZES.contains(&value)
}

/// `buttonTheme`: an explicit theme wins; otherwise the two stock color
/// pairs map to their theme names and anything else is unthemed (`""`),
/// which is when the inline `--button-base`/`--button-on-base` custom
/// properties apply instead.
pub fn button_theme<'a>(
    theme: &'a str,
    background_color: Option<&str>,
    text_color: Option<&str>,
) -> &'a str {
    if !theme.is_empty() {
        return theme;
    }
    if background_color == Some("var(--primary-color)")
        && text_color == Some("var(--text-with-main-color)")
    {
        return "primary";
    }
    if background_color == Some(DEFAULT_BACKGROUND_COLOR) && text_color == Some(DEFAULT_TEXT_COLOR)
    {
        return "secondary";
    }
    ""
}

/// `buttonVariant`: an explicit variant wins; otherwise a missing
/// background (including the string `"null"`) is `outlined` and any
/// other background is `tonal`.
pub fn button_variant<'a>(variant: &'a str, background_color: Option<&str>) -> &'a str {
    if !variant.is_empty() {
        return variant;
    }
    match background_color {
        None | Some("null") => "outlined",
        Some(_) => "tonal",
    }
}

/// Which element the component renders: a route makes it a link so it
/// can open in a new tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonElement {
    Button,
    RouterLink,
}

pub fn button_element(has_to: bool) -> ButtonElement {
    if has_to {
        ButtonElement::RouterLink
    } else {
        ButtonElement::Button
    }
}

/// The root classes: `btn ripple`, the theme when themed, then the
/// variant/shape/size classes and `selected`. Vue drops the empty
/// theme string from the class list, so it is omitted here too.
pub fn root_classes(
    theme: &str,
    variant: &str,
    shape: &str,
    size: &str,
    selected: Option<bool>,
) -> Vec<String> {
    let mut classes = vec!["btn".to_string(), "ripple".to_string()];
    if !theme.is_empty() {
        classes.push(theme.to_string());
    }
    classes.push(format!("variant-{variant}"));
    classes.push(format!("shape-{shape}"));
    classes.push(format!("size-{size}"));
    if selected == Some(true) {
        classes.push("selected".to_string());
    }
    classes
}

/// `aria-pressed`: the `selected` prop wins over a fallthrough
/// attribute; `None` means the attribute is not rendered. A boolean
/// renders as `"true"`/`"false"`, as Vue stringifies it.
pub fn aria_pressed(selected: Option<bool>, attr: Option<&str>) -> Option<String> {
    match selected {
        Some(value) => Some(value.to_string()),
        None => attr.map(str::to_string),
    }
}

/// `data-relative-colors="--button-tint"` is set only when unthemed.
pub fn data_relative_colors(theme: &str) -> Option<&'static str> {
    if theme.is_empty() {
        Some("--button-tint")
    } else {
        None
    }
}

/// The inline `--button-base`/`--button-on-base` values, set only when
/// unthemed; each is `None` when the corresponding color prop is null.
pub fn inline_colors<'a>(
    theme: &str,
    background_color: Option<&'a str>,
    text_color: Option<&'a str>,
) -> (Option<&'a str>, Option<&'a str>) {
    if theme.is_empty() {
        (background_color, text_color)
    } else {
        (None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validators_accept_only_listed_values() {
        assert!(is_valid_variant(""));
        assert!(is_valid_variant("elevated"));
        assert!(!is_valid_variant("ghost"));
        assert!(is_valid_shape("square"));
        assert!(!is_valid_shape("pill"));
        assert!(is_valid_size("extra-large"));
        assert!(!is_valid_size("huge"));
    }

    #[test]
    fn explicit_theme_wins_over_colors() {
        assert_eq!(
            button_theme(
                "primary",
                Some(DEFAULT_BACKGROUND_COLOR),
                Some(DEFAULT_TEXT_COLOR)
            ),
            "primary"
        );
        assert_eq!(button_theme("custom", None, None), "custom");
    }

    #[test]
    fn stock_color_pairs_map_to_themes() {
        assert_eq!(
            button_theme(
                "",
                Some("var(--primary-color)"),
                Some("var(--text-with-main-color)")
            ),
            "primary"
        );
        assert_eq!(
            button_theme("", Some(DEFAULT_BACKGROUND_COLOR), Some(DEFAULT_TEXT_COLOR)),
            "secondary"
        );
    }

    #[test]
    fn other_colors_are_unthemed() {
        assert_eq!(button_theme("", Some("red"), Some(DEFAULT_TEXT_COLOR)), "");
        assert_eq!(button_theme("", None, None), "");
        // One half of a stock pair is not enough.
        assert_eq!(
            button_theme("", Some("var(--primary-color)"), Some(DEFAULT_TEXT_COLOR)),
            ""
        );
    }

    #[test]
    fn variant_falls_back_by_background() {
        assert_eq!(button_variant("filled", None), "filled");
        assert_eq!(button_variant("", None), "outlined");
        assert_eq!(button_variant("", Some("null")), "outlined");
        assert_eq!(button_variant("", Some(DEFAULT_BACKGROUND_COLOR)), "tonal");
        assert_eq!(button_variant("", Some("")), "tonal");
    }

    #[test]
    fn element_depends_on_route() {
        assert_eq!(button_element(true), ButtonElement::RouterLink);
        assert_eq!(button_element(false), ButtonElement::Button);
    }

    #[test]
    fn root_classes_compose_in_order() {
        assert_eq!(
            root_classes("secondary", "tonal", "round", "small", None),
            [
                "btn",
                "ripple",
                "secondary",
                "variant-tonal",
                "shape-round",
                "size-small"
            ]
        );
        assert_eq!(
            root_classes("", "outlined", "square", "medium", Some(true)),
            [
                "btn",
                "ripple",
                "variant-outlined",
                "shape-square",
                "size-medium",
                "selected"
            ]
        );
        // selected=false adds no class, like Vue's object binding.
        assert!(!root_classes("", "tonal", "round", "small", Some(false))
            .contains(&"selected".to_string()));
    }

    #[test]
    fn aria_pressed_prefers_selected_prop() {
        assert_eq!(
            aria_pressed(Some(true), Some("false")),
            Some("true".to_string())
        );
        assert_eq!(aria_pressed(Some(false), None), Some("false".to_string()));
        assert_eq!(aria_pressed(None, Some("true")), Some("true".to_string()));
        assert_eq!(aria_pressed(None, None), None);
    }

    #[test]
    fn relative_colors_and_inline_colors_only_when_unthemed() {
        assert_eq!(data_relative_colors(""), Some("--button-tint"));
        assert_eq!(data_relative_colors("primary"), None);
        assert_eq!(inline_colors("", Some("red"), None), (Some("red"), None));
        assert_eq!(
            inline_colors("primary", Some("red"), Some("blue")),
            (None, None)
        );
    }
}
