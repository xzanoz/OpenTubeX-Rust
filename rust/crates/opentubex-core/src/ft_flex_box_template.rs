//! Template half of `src/renderer/components/ft-flex-box/ft-flex-box.vue`
//! (the script half is `ft_flex_box.rs`, the styles `ft_flex_box_style.rs`).
//!
//! Caller boundary: rendering the element and the default slot, and
//! applying the scoped styles, stay with the caller (Vue today, Leptos in
//! the renderer phase). This module fixes the template's shape only. No
//! JS unit test covers it; the tests follow the source.

/// Root element tag.
pub const ROOT_TAG: &str = "div";
/// Root element class.
pub const ROOT_CLASS: &str = "ft-flex-box";
/// Class carried by the default slot.
pub const SLOT_CLASS: &str = "flex-container";
/// Script the SFC loads.
pub const SCRIPT_SRC: &str = "./ft-flex-box.js";
/// Scoped stylesheet the SFC loads.
pub const STYLE_SRC: &str = "./ft-flex-box.css";

/// Classes on the root element; the template binds no dynamic classes.
pub fn root_classes() -> &'static [&'static str] {
    &[ROOT_CLASS]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_shape() {
        assert_eq!(ROOT_TAG, "div");
        assert_eq!(root_classes(), ["ft-flex-box"]);
        assert_eq!(SLOT_CLASS, "flex-container");
        assert_eq!(SCRIPT_SRC, "./ft-flex-box.js");
        assert_eq!(STYLE_SRC, "./ft-flex-box.css");
    }
}
