//! The pure logic of `PhoneQueueButton.vue`
//! (`src/renderer/components/PhoneQueueButton/PhoneQueueButton.vue`),
//! the phone panel button that opens the queue and previews the
//! next video's title.
//!
//! Caller boundary: Vue rendering, the `FtIcon` component, the
//! i18n lookup behind `t('Video.Queue')`, the queue itself, and the
//! scoped stylesheets (`PhoneQueueButton.css`, `phonePanelCard.css`)
//! stay with the caller. There is no JavaScript unit test for this
//! component, so the tests below follow its template and script.
//! Preserved quirks: the preview span is always rendered, even with
//! the default empty `nextTitle`, with `dir="auto"` so an RTL title
//! lays out correctly; both icons are `aria-hidden`; and space
//! keydown/keyup are stopped from propagating so the button does
//! not also trigger whatever space handling surrounds it.

/// The button's classes, in template order.
pub const BUTTON_CLASSES: [&str; 3] = ["phonePanelButton", "phonePanelCard", "phoneQueueButton"];
/// The button is a plain `type="button"`, never a submit button.
pub const BUTTON_TYPE: &str = "button";
/// The leading icon: `['fas', 'queue']`.
pub const LEADING_ICON: (&str, &str) = ("fas", "queue");
/// The trailing icon: `['fas', 'angle-down']`.
pub const TRAILING_ICON: (&str, &str) = ("fas", "angle-down");
/// The i18n key of the visible label next to the preview.
pub const LABEL_I18N_KEY: &str = "Video.Queue";
/// The preview span's text direction, `dir="auto"`.
pub const PREVIEW_DIR: &str = "auto";

/// The component's props: `nextTitle`, a string defaulting to empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhoneQueueButton {
    pub next_title: String,
}

/// The component's only emitted event: `open`, on click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneQueueButtonEmit {
    Open,
}

impl PhoneQueueButton {
    /// A button previewing the given next title.
    pub fn new(next_title: impl Into<String>) -> Self {
        Self {
            next_title: next_title.into(),
        }
    }

    /// Clicking the button emits `open`.
    pub fn click(&self) -> PhoneQueueButtonEmit {
        PhoneQueueButtonEmit::Open
    }

    /// The preview text: the next title as given, empty by default.
    /// The span renders either way; only its text changes.
    pub fn preview_text(&self) -> &str {
        &self.next_title
    }
}

/// Whether a keydown is stopped from propagating: only space is
/// (`@keydown.space.stop`); every other key passes through.
pub fn keydown_stops_propagation(key: &str) -> bool {
    key == " "
}

/// Whether a keyup is stopped from propagating: only space is
/// (`@keyup.space.stop`), matching the keydown handler.
pub fn keyup_stops_propagation(key: &str) -> bool {
    key == " "
}

/// Whether an icon is hidden from assistive technology: both icons
/// carry `aria-hidden="true"`, leaving the label and preview as
/// the button's accessible name.
pub fn icon_aria_hidden() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_title_defaults_to_empty() {
        let button = PhoneQueueButton::default();
        assert_eq!(button.next_title, "");
        assert_eq!(button.preview_text(), "");
    }

    #[test]
    fn preview_shows_the_given_next_title() {
        let button = PhoneQueueButton::new("Some video");
        assert_eq!(button.preview_text(), "Some video");
    }

    #[test]
    fn click_emits_open() {
        assert_eq!(
            PhoneQueueButton::default().click(),
            PhoneQueueButtonEmit::Open
        );
        assert_eq!(
            PhoneQueueButton::new("Next").click(),
            PhoneQueueButtonEmit::Open
        );
    }

    #[test]
    fn only_space_is_stopped_on_keydown_and_keyup() {
        assert!(keydown_stops_propagation(" "));
        assert!(keyup_stops_propagation(" "));
        assert!(!keydown_stops_propagation("Enter"));
        assert!(!keyup_stops_propagation("Enter"));
        assert!(!keydown_stops_propagation("a"));
        assert!(!keyup_stops_propagation("a"));
    }

    #[test]
    fn template_constants_match_the_component() {
        assert_eq!(
            BUTTON_CLASSES,
            ["phonePanelButton", "phonePanelCard", "phoneQueueButton"]
        );
        assert_eq!(BUTTON_TYPE, "button");
        assert_eq!(LEADING_ICON, ("fas", "queue"));
        assert_eq!(TRAILING_ICON, ("fas", "angle-down"));
        assert_eq!(LABEL_I18N_KEY, "Video.Queue");
        assert_eq!(PREVIEW_DIR, "auto");
        assert!(icon_aria_hidden());
    }
}
