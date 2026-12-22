//! Port of `src/renderer/views/Home/HomeSectionHeading.vue`.
//!
//! Caller boundary: rendering the heading, translating the view-all
//! label, routing, and handling the `view-all` emit stay with the caller.
//! This module keeps the prop defaults and which view-all control the
//! template renders. There is no JS unit test for this component; tests
//! come from the source branches.

/// i18n key of the view-all label.
pub const VIEW_ALL_LABEL_KEY: &str = "Home Page.View all";
/// Class shared by the view-all button and link.
pub const VIEW_ALL_CLASS: &str = "viewAllLink";
/// FontAwesome icon beside the label: `['fas', 'arrow-right']`.
pub const VIEW_ALL_ICON: (&str, &str) = ("fas", "arrow-right");
/// Event emitted when the view-all button is clicked.
pub const VIEW_ALL_EVENT: &str = "view-all";
/// Default of the `to` prop (a string or route object).
pub const DEFAULT_TO: &str = "";
/// Default of the `viewAllButton` prop.
pub const DEFAULT_VIEW_ALL_BUTTON: bool = false;
/// The heading icon is decorative (`aria-hidden="true"`) and tinted with
/// the primary colour.
pub const HEADING_ICON_COLOR: &str = "var(--primary-color)";

/// Which view-all control the template renders, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewAllControl {
    /// A `<button type="button">` emitting `view-all`.
    Button,
    /// A `RouterLink` to the `to` prop.
    Link,
    /// Neither branch matched.
    None,
}

/// Pick the view-all control: `viewAllButton` wins outright (`v-if`),
/// otherwise a truthy `to` renders the link (`v-else-if`). `has_to` is
/// the JavaScript truthiness of `to`: the default empty string is falsy,
/// a non-empty string or a route object is truthy.
pub fn view_all_control(view_all_button: bool, has_to: bool) -> ViewAllControl {
    if view_all_button {
        ViewAllControl::Button
    } else if has_to {
        ViewAllControl::Link
    } else {
        ViewAllControl::None
    }
}

/// JavaScript truthiness of a string `to` prop.
pub fn string_to_is_truthy(to: &str) -> bool {
    !to.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_render_no_view_all_control() {
        assert_eq!(
            view_all_control(DEFAULT_VIEW_ALL_BUTTON, string_to_is_truthy(DEFAULT_TO)),
            ViewAllControl::None
        );
    }

    #[test]
    fn button_wins_over_a_link_target() {
        assert_eq!(view_all_control(true, true), ViewAllControl::Button);
        assert_eq!(view_all_control(true, false), ViewAllControl::Button);
    }

    #[test]
    fn link_renders_only_with_a_truthy_target() {
        assert_eq!(view_all_control(false, true), ViewAllControl::Link);
        assert!(string_to_is_truthy("/subscriptions"));
        assert!(!string_to_is_truthy(""));
    }
}
