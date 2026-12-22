//! Player skip button logic, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SkipButton.js`.
//!
//! Caller boundary: DOM creation, the Shaka icon, i18n lookup, the
//! keyboard-shortcut title template, dispatching the click event, and the
//! Vue `watch` on availability stay with the caller. This module owns
//! what differs between the next and previous buttons and when the
//! button hides. The button stays registered and only hides while there
//! is nothing to skip to; adding or removing it would rebuild every
//! control, which flashes their initial state whenever autoplay toggles.

pub const TOOLTIP_CLASS: &str = "shaka-tooltip";
/// Keeps taps from reaching the controls container, whose touchend
/// handler would cancel the click and hide the controls when the phone
/// layout places this button among the big buttons.
pub const NO_PROPAGATION_CLASS: &str = "shaka-no-propagation";
pub const BUTTON_CLASS: &str = "ft-shaka-skip-button";
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// The button's `type`, defaulting to next as in the source constructor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SkipKind {
    #[default]
    Next,
    Previous,
}

/// Which skip icon the button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipIcon {
    /// `PlayerIcons.SKIP_NEXT_FILLED`.
    NextFilled,
    /// `PlayerIcons.SKIP_PREVIOUS_FILLED`.
    PreviousFilled,
}

impl SkipKind {
    /// The type-specific class, `skip-${type}-button`.
    pub fn type_class(self) -> &'static str {
        match self {
            SkipKind::Next => "skip-next-button",
            SkipKind::Previous => "skip-previous-button",
        }
    }

    pub fn icon(self) -> SkipIcon {
        match self {
            SkipKind::Next => SkipIcon::NextFilled,
            SkipKind::Previous => SkipIcon::PreviousFilled,
        }
    }

    /// The event a click dispatches.
    pub fn event_name(self) -> &'static str {
        match self {
            SkipKind::Next => "nextVideo",
            SkipKind::Previous => "previousVideo",
        }
    }

    /// The i18n key of the label, before the shortcut is appended.
    pub fn label_key(self) -> &'static str {
        match self {
            SkipKind::Next => "Video.Next",
            SkipKind::Previous => "Video.Previous",
        }
    }

    /// `KeyboardShortcuts.VIDEO_PLAYER.PLAYBACK.SKIP_TO_NEXT` /
    /// `SKIP_TO_PREV`.
    pub fn shortcut(self) -> &'static str {
        match self {
            SkipKind::Next => "shift+n",
            SkipKind::Previous => "shift+p",
        }
    }
}

/// Whether the `shaka-hidden` class is toggled on: the watch runs
/// immediately on registration and on every availability change, with
/// `!isAvailable`.
pub fn is_hidden(is_available: bool) -> bool {
    !is_available
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_is_the_default() {
        assert_eq!(SkipKind::default(), SkipKind::Next);
    }

    #[test]
    fn next_button_identity() {
        let kind = SkipKind::Next;
        assert_eq!(kind.type_class(), "skip-next-button");
        assert_eq!(kind.icon(), SkipIcon::NextFilled);
        assert_eq!(kind.event_name(), "nextVideo");
        assert_eq!(kind.label_key(), "Video.Next");
        assert_eq!(kind.shortcut(), "shift+n");
    }

    #[test]
    fn previous_button_identity() {
        let kind = SkipKind::Previous;
        assert_eq!(kind.type_class(), "skip-previous-button");
        assert_eq!(kind.icon(), SkipIcon::PreviousFilled);
        assert_eq!(kind.event_name(), "previousVideo");
        assert_eq!(kind.label_key(), "Video.Previous");
        assert_eq!(kind.shortcut(), "shift+p");
    }

    #[test]
    fn hidden_only_while_unavailable() {
        assert!(is_hidden(false));
        assert!(!is_hidden(true));
    }
}
