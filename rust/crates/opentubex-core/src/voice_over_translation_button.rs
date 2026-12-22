//! Port of the pure presentation logic of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/VoiceOverTranslationButton.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source class.
//!
//! The caller owns the DOM, Shaka, Vue reactivity, localization, and
//! the toggle action: it passes the state string and enabled flag
//! whenever they (or the locale) change and renders the result.

/// Classes the source puts on the button element.
pub const BUTTON_CLASSES: [&str; 3] = [
    "voice-over-translation-button",
    "shaka-no-propagation",
    "shaka-tooltip",
];

/// Translation key of the button's name span.
pub const NAME_KEY: &str = "Settings.Player Settings.Voice-over Translation.Title";

/// Where the current-selection text comes from. The caller resolves
/// translation keys through i18n and `On`/`Off` through Shaka's
/// localization, exactly as the source does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceOverStateLabel {
    /// An i18n translation key.
    TranslationKey(&'static str),
    /// A Shaka localization key, `"ON"` or `"OFF"`.
    LocalizationKey(&'static str),
}

/// What the caller renders for one state and enabled flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceOverPresentation {
    pub name_key: &'static str,
    pub state_label: VoiceOverStateLabel,
    /// Whether the menu switch is shown; only `On` and `Off` become
    /// a switch, not the actions before them.
    pub switch_shown: bool,
    /// The `aria-pressed` attribute value, `"true"` or `"false"`.
    pub aria_pressed: &'static str,
    /// Whether the button carries `voice-over-translation-loading`.
    pub loading_class: bool,
    /// Whether the button carries `shaka-hidden` because a submenu is open.
    pub hidden: bool,
}

/// `update_` plus the submenu visibility toggle. State matching is
/// exact and case-sensitive, as in the source: any state other than
/// `loading`, `error`, or `ready` (including an empty or unknown
/// string) offers to start.
pub fn presentation(state: &str, enabled: bool, sub_menu_opened: bool) -> VoiceOverPresentation {
    let state_label = match state {
        "loading" => {
            VoiceOverStateLabel::TranslationKey("Video.Player.Voice-over Translation.Cancel")
        }
        "error" => VoiceOverStateLabel::TranslationKey("Video.Player.Voice-over Translation.Retry"),
        "ready" => VoiceOverStateLabel::LocalizationKey(if enabled { "ON" } else { "OFF" }),
        _ => VoiceOverStateLabel::TranslationKey("Video.Player.Voice-over Translation.Start"),
    };
    VoiceOverPresentation {
        name_key: NAME_KEY,
        state_label,
        switch_shown: state == "ready",
        aria_pressed: if enabled { "true" } else { "false" },
        loading_class: state == "loading",
        hidden: sub_menu_opened,
    }
}

/// The `aria-label` the source builds from the resolved name and
/// state text: `"{label}: {stateLabel}"`.
pub fn aria_label(label: &str, state_label: &str) -> String {
    format!("{label}: {state_label}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_offers_cancel_with_the_loading_class() {
        let shown = presentation("loading", false, false);
        assert_eq!(
            shown.state_label,
            VoiceOverStateLabel::TranslationKey("Video.Player.Voice-over Translation.Cancel")
        );
        assert!(shown.loading_class);
        assert!(!shown.switch_shown);
        assert_eq!(shown.aria_pressed, "false");
        assert_eq!(shown.name_key, NAME_KEY);
    }

    #[test]
    fn error_offers_retry() {
        let shown = presentation("error", true, false);
        assert_eq!(
            shown.state_label,
            VoiceOverStateLabel::TranslationKey("Video.Player.Voice-over Translation.Retry")
        );
        assert!(!shown.loading_class);
        assert!(!shown.switch_shown);
        // `aria-pressed` follows the enabled flag even in error state.
        assert_eq!(shown.aria_pressed, "true");
    }

    #[test]
    fn ready_shows_on_or_off_and_the_switch() {
        let on = presentation("ready", true, false);
        assert_eq!(on.state_label, VoiceOverStateLabel::LocalizationKey("ON"));
        assert!(on.switch_shown);
        assert_eq!(on.aria_pressed, "true");

        let off = presentation("ready", false, false);
        assert_eq!(off.state_label, VoiceOverStateLabel::LocalizationKey("OFF"));
        assert!(off.switch_shown);
        assert_eq!(off.aria_pressed, "false");
    }

    #[test]
    fn any_other_state_offers_start() {
        for state in ["", "idle", "Loading", "READY", "ready ", "done"] {
            let shown = presentation(state, true, false);
            assert_eq!(
                shown.state_label,
                VoiceOverStateLabel::TranslationKey("Video.Player.Voice-over Translation.Start"),
                "state {state:?}"
            );
            assert!(!shown.switch_shown, "state {state:?}");
            assert!(!shown.loading_class, "state {state:?}");
        }
    }

    #[test]
    fn submenu_open_hides_the_button() {
        assert!(presentation("ready", true, true).hidden);
        assert!(!presentation("ready", true, false).hidden);
    }

    #[test]
    fn aria_label_joins_name_and_state() {
        assert_eq!(aria_label("Voice-over", "On"), "Voice-over: On");
        assert_eq!(aria_label("", ""), ": ");
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(BUTTON_CLASSES[0], "voice-over-translation-button");
        assert_eq!(
            NAME_KEY,
            "Settings.Player Settings.Voice-over Translation.Title"
        );
    }
}
