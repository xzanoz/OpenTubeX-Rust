//! The pure logic of `PhonePlaylistButton.vue`
//! (`src/renderer/components/PhonePlaylistButton/PhonePlaylistButton.vue`),
//! the phone panel button that opens the playlist dialog: a list
//! icon, the localized playlist label, and a chevron.
//!
//! Caller boundary: Vue rendering, the `open` emit's handler, the
//! i18n lookup for the label, the icon components, and the scoped
//! stylesheets (`PhonePlaylistButton.css`, `phonePanelCard.css`)
//! stay with the caller. There is no JavaScript unit test for
//! this component, so the tests below follow its template and
//! script. Preserved quirks: Space keydown and keyup both stop
//! propagation (so the panel behind the button never sees them),
//! while activation still goes through the native button click,
//! and both icons are decorative (`aria-hidden`).

/// The button element's `type`, so it never submits a form.
pub const BUTTON_TYPE: &str = "button";
/// Classes on the button, in template order.
pub const BUTTON_CLASSES: [&str; 3] = ["phonePanelButton", "phonePanelCard", "phonePlaylistButton"];
/// The button opens a dialog: `aria-haspopup="dialog"`, with
/// `aria-expanded` mirroring the `expanded` prop.
pub const ARIA_HASPOPUP: &str = "dialog";
/// Class on the label span.
pub const LABEL_CLASS: &str = "phonePlaylistLabel";
/// i18n key of the label text.
pub const LABEL_I18N_KEY: &str = "Playlist.Playlist";
/// Icon before the label, as a Font Awesome pack/name pair.
pub const LEADING_ICON: (&str, &str) = ("fas", "list");
/// Icon after the label, as a Font Awesome pack/name pair.
pub const TRAILING_ICON: (&str, &str) = ("fas", "angle-down");
/// The only event the component emits, on click.
pub const OPEN_EMIT: &str = "open";

/// Component props: whether the playlist dialog is expanded.
/// Defaults to `false`, matching the prop definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PhonePlaylistButtonProps {
    pub expanded: bool,
}

/// The `aria-expanded` attribute value for the current prop.
pub fn aria_expanded(expanded: bool) -> &'static str {
    if expanded {
        "true"
    } else {
        "false"
    }
}

/// The event a click emits. The button does not toggle itself;
/// the caller owns the expanded state.
pub fn click_emit() -> &'static str {
    OPEN_EMIT
}

/// Whether a key event's propagation is stopped: Space on both
/// keydown and keyup (`.space.stop` on each), nothing else.
pub fn stops_propagation(key: &str) -> bool {
    key == " " || key == "Spacebar"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_defaults_to_false() {
        let props = PhonePlaylistButtonProps::default();
        assert!(!props.expanded);
        assert_eq!(aria_expanded(props.expanded), "false");
    }

    #[test]
    fn aria_expanded_mirrors_the_prop() {
        assert_eq!(aria_expanded(true), "true");
        assert_eq!(aria_expanded(false), "false");
    }

    #[test]
    fn click_emits_open() {
        assert_eq!(click_emit(), "open");
    }

    #[test]
    fn only_space_stops_propagation() {
        assert!(stops_propagation(" "));
        assert!(stops_propagation("Spacebar"));
        assert!(!stops_propagation("Enter"));
        assert!(!stops_propagation("a"));
    }

    #[test]
    fn template_constants_match_the_component() {
        assert_eq!(BUTTON_TYPE, "button");
        assert_eq!(ARIA_HASPOPUP, "dialog");
        assert_eq!(LABEL_I18N_KEY, "Playlist.Playlist");
        assert_eq!(LEADING_ICON, ("fas", "list"));
        assert_eq!(TRAILING_ICON, ("fas", "angle-down"));
        assert_eq!(BUTTON_CLASSES.len(), 3);
        assert_eq!(LABEL_CLASS, "phonePlaylistLabel");
    }
}
