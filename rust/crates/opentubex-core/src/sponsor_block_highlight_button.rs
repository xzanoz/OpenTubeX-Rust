//! Port of the pure logic of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SponsorBlockHighlightButton.js`.
//!
//! Caller boundary: Shaka's element and icon, the DOM button and its
//! classes, event listening, and i18n stay with the caller. It passes
//! the localized name and the name with its Enter shortcut appended
//! (`addKeyboardShortcutToActionTitle` over `Keys.enter`) whenever
//! strings are (re)localized, applies `hidden`/`collapsed` as the
//! `shaka-hidden`/`ft-shaka-highlight-button-collapsed` classes, and
//! dispatches [`CLICK_EVENT`] on click. No JavaScript unit test covers
//! this button, so the tests below follow the branches of the source.

/// Dispatched on the shared event target when the button is clicked.
pub const CLICK_EVENT: &str = "skipToSponsorBlockHighlight";
/// Listened to for visibility changes.
pub const STATE_CHANGED_EVENT: &str = "sponsorBlockHighlightStateChanged";
pub const BUTTON_CLASSES: [&str; 3] =
    ["ft-shaka-highlight-button", "shaka-tooltip", "shaka-hidden"];
pub const LABEL_CLASS: &str = "ft-shaka-highlight-button-label";
pub const COLLAPSED_CLASS: &str = "ft-shaka-highlight-button-collapsed";
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// The i18n key of the button's name.
pub const NAME_KEY: &str = "Video.Player.SponsorBlock.SkipToHighlight";

/// The state announced with [`STATE_CHANGED_EVENT`], and the initial
/// state already announced to earlier buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightState {
    pub visible: bool,
    pub label_visible: bool,
    pub shortcut_available: bool,
}

/// The button's label, aria label, and class state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SponsorBlockHighlightButton {
    shortcut_available: bool,
    hidden: bool,
    collapsed: bool,
    label: String,
    aria_label: String,
}

impl SponsorBlockHighlightButton {
    /// The constructor: strings localize first (shortcut assumed
    /// available), then an initial state, when given, applies without
    /// waiting for the next announcement. The button starts hidden.
    pub fn new(
        name: &str,
        name_with_shortcut: &str,
        initial_state: Option<HighlightState>,
    ) -> Self {
        let mut button = Self {
            shortcut_available: true,
            hidden: true,
            collapsed: false,
            label: String::new(),
            aria_label: String::new(),
        };
        button.update_localised_strings(name, name_with_shortcut);
        if let Some(state) = initial_state {
            button.update_visibility(state, name, name_with_shortcut);
        }
        button
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    pub fn shortcut_available(&self) -> bool {
        self.shortcut_available
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn aria_label(&self) -> &str {
        &self.aria_label
    }

    /// `updateLocalisedStrings_`, also the `localeChanged` handler:
    /// the label carries the shortcut while it is available, and the
    /// aria label is the name with one trailing `?` dropped.
    pub fn update_localised_strings(&mut self, name: &str, name_with_shortcut: &str) {
        self.label = if self.shortcut_available {
            name_with_shortcut.to_string()
        } else {
            name.to_string()
        };
        self.aria_label = name.strip_suffix('?').unwrap_or(name).to_string();
    }

    /// `updateVisibility_`: a shortcut-availability change relocalizes
    /// (returns `true`), the collapsed class follows `label_visible`,
    /// and the hidden class follows `visible`.
    pub fn update_visibility(
        &mut self,
        state: HighlightState,
        name: &str,
        name_with_shortcut: &str,
    ) -> bool {
        let mut relocalised = false;
        if state.shortcut_available != self.shortcut_available {
            self.shortcut_available = state.shortcut_available;
            self.update_localised_strings(name, name_with_shortcut);
            relocalised = true;
        }
        self.collapsed = !state.label_visible;
        self.hidden = !state.visible;
        relocalised
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "Skip to highlight?";
    const WITH_SHORTCUT: &str = "Skip to highlight? (Enter)";

    fn state(visible: bool, label_visible: bool, shortcut_available: bool) -> HighlightState {
        HighlightState {
            visible,
            label_visible,
            shortcut_available,
        }
    }

    #[test]
    fn starts_hidden_with_the_shortcut_label() {
        let button = SponsorBlockHighlightButton::new(NAME, WITH_SHORTCUT, None);
        assert!(button.is_hidden());
        assert!(!button.is_collapsed());
        assert!(button.shortcut_available());
        assert_eq!(button.label(), WITH_SHORTCUT);
        assert_eq!(button.aria_label(), "Skip to highlight");
    }

    #[test]
    fn initial_state_applies_at_construction() {
        let button =
            SponsorBlockHighlightButton::new(NAME, WITH_SHORTCUT, Some(state(true, false, true)));
        assert!(!button.is_hidden());
        assert!(button.is_collapsed());
        assert_eq!(button.label(), WITH_SHORTCUT);

        let button =
            SponsorBlockHighlightButton::new(NAME, WITH_SHORTCUT, Some(state(true, true, false)));
        assert!(!button.is_hidden());
        assert!(!button.is_collapsed());
        assert!(!button.shortcut_available());
        assert_eq!(button.label(), NAME);
        assert_eq!(button.aria_label(), "Skip to highlight");
    }

    #[test]
    fn aria_label_drops_one_trailing_question_mark() {
        for (name, aria) in [
            ("Skip?", "Skip"),
            ("Skip??", "Skip?"),
            ("Skip", "Skip"),
            ("?Skip", "?Skip"),
            ("?", ""),
            ("", ""),
        ] {
            let button = SponsorBlockHighlightButton::new(name, name, None);
            assert_eq!(button.aria_label(), aria, "{name}");
        }
    }

    #[test]
    fn visibility_toggles_hidden_and_collapsed() {
        let mut button = SponsorBlockHighlightButton::new(NAME, WITH_SHORTCUT, None);
        assert!(!button.update_visibility(state(true, true, true), NAME, WITH_SHORTCUT));
        assert!(!button.is_hidden() && !button.is_collapsed());
        assert!(!button.update_visibility(state(false, false, true), NAME, WITH_SHORTCUT));
        assert!(button.is_hidden() && button.is_collapsed());
        assert!(!button.update_visibility(state(true, false, true), NAME, WITH_SHORTCUT));
        assert!(!button.is_hidden() && button.is_collapsed());
    }

    #[test]
    fn shortcut_change_relocalises_only_on_change() {
        let mut button = SponsorBlockHighlightButton::new(NAME, WITH_SHORTCUT, None);
        assert!(button.update_visibility(state(true, true, false), NAME, WITH_SHORTCUT));
        assert_eq!(button.label(), NAME);
        // Same availability again: no relocalization, label untouched
        // even if the caller passes different strings.
        assert!(!button.update_visibility(state(true, true, false), "Other?", "Other? (Enter)"));
        assert_eq!(button.label(), NAME);
        assert!(button.update_visibility(state(true, true, true), NAME, WITH_SHORTCUT));
        assert_eq!(button.label(), WITH_SHORTCUT);
    }

    #[test]
    fn locale_change_relocalises_with_current_availability() {
        let mut button =
            SponsorBlockHighlightButton::new(NAME, WITH_SHORTCUT, Some(state(true, true, false)));
        button.update_localised_strings("Aller?", "Aller? (Entrée)");
        assert_eq!(button.label(), "Aller?");
        assert_eq!(button.aria_label(), "Aller");
    }
}
