//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/LiveText.js`.
//!
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: Vue rendering stays with the caller (the Leptos/WASM
//! renderer later, around the thin JS player bridge). The source renders
//! frequently changing text in its own render, so a ticking value, like a
//! countdown, does not render the whole player template again. Its only
//! prop, `text`, is a required function the caller passes as a getter
//! (`:text="() => label"`); the render is exactly that getter's return
//! value. This module records that contract: the component name, the
//! required getter prop, and that each render calls the getter afresh
//! instead of caching a string.

/// The component's `name`, as registered in the player template.
pub const LIVE_TEXT_NAME: &str = "LiveText";

/// The one prop: `text`, a required function returning the current text.
pub const LIVE_TEXT_PROP: &str = "text";
pub const LIVE_TEXT_PROP_REQUIRED: bool = true;

/// Renders the text by calling the caller's getter, as the source's
/// `setup: props => () => props.text()` does on every render.
pub fn render_live_text(text: impl FnOnce() -> String) -> String {
    text()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn name_and_prop_match_source() {
        assert_eq!(LIVE_TEXT_NAME, "LiveText");
        assert_eq!(LIVE_TEXT_PROP, "text");
        assert!(std::hint::black_box(LIVE_TEXT_PROP_REQUIRED));
    }

    #[test]
    fn render_is_the_getters_return_value() {
        assert_eq!(
            render_live_text(|| "Up next in 5".to_owned()),
            "Up next in 5"
        );
        assert_eq!(render_live_text(String::new), "");
    }

    #[test]
    fn getter_is_called_afresh_each_render() {
        let seconds = Cell::new(5);
        let render = || render_live_text(|| format!("Up next in {}", seconds.get()));
        assert_eq!(render(), "Up next in 5");
        seconds.set(4);
        assert_eq!(render(), "Up next in 4");
    }
}
