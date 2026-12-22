//! Template half of `src/renderer/components/ft-card/ft-card.vue`
//! (the script half is `ft_card.rs`, the styles `ft_card_style.rs`).
//!
//! Caller boundary: rendering the element, the default slot, and the
//! `FtFixedBackground` child, and applying the scoped styles, stay with
//! the caller (Vue today, Leptos in the renderer phase). This module
//! fixes the template's shape and its one conditional. No JS unit test
//! covers it; the tests follow the source.

/// Root element tag.
pub const ROOT_TAG: &str = "div";
/// Root element class, always present.
pub const ROOT_CLASS: &str = "ft-card";
/// Class bound on the root while `fixedBackground` is on; the class name
/// is the prop name verbatim (camelCase in the rendered class list).
pub const FIXED_BACKGROUND_CLASS: &str = "fixedBackground";
/// Child component rendered only while `fixedBackground` is on.
pub const FIXED_BACKGROUND_COMPONENT: &str = "FtFixedBackground";
/// Script the SFC loads.
pub const SCRIPT_SRC: &str = "./ft-card.js";
/// Scoped stylesheet the SFC loads.
pub const STYLE_SRC: &str = "./ft-card.css";

/// Classes on the root element for a `fixedBackground` value.
pub fn root_classes(fixed_background: bool) -> &'static [&'static str] {
    if fixed_background {
        &[ROOT_CLASS, FIXED_BACKGROUND_CLASS]
    } else {
        &[ROOT_CLASS]
    }
}

/// `v-if="fixedBackground"` on the background child.
pub fn shows_fixed_background(fixed_background: bool) -> bool {
    fixed_background
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_background_on() {
        assert_eq!(root_classes(true), ["ft-card", "fixedBackground"]);
        assert!(shows_fixed_background(true));
    }

    #[test]
    fn fixed_background_off() {
        assert_eq!(root_classes(false), ["ft-card"]);
        assert!(!shows_fixed_background(false));
        assert_eq!(ROOT_TAG, "div");
        assert_eq!(FIXED_BACKGROUND_COMPONENT, "FtFixedBackground");
        assert_eq!(SCRIPT_SRC, "./ft-card.js");
        assert_eq!(STYLE_SRC, "./ft-card.css");
    }
}
