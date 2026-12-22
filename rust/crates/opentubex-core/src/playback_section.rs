//! Port of the pure decisions in
//! `src/renderer/components/Settings/Playback/PlaybackSection.vue`.
//!
//! Caller boundary: rendering `PlayerSettings`, `BufferSettings`,
//! and `CaptionSettings` stays with the caller. This module holds
//! the `activeTab` prop contract and which panel the template picks
//! for a value. The Vue validator only warns on a value outside the
//! list; the prop still arrives, and the template's `v-else` sends
//! every value other than `playback`, `controls`, or `viewing` to
//! the caption settings.

/// Class of the outer element.
pub const ROOT_CLASS: &str = "settingsCategory";
/// Class of the panel wrapper, whose `display: contents` lets the
/// tab's sections join the category grid.
pub const PANEL_CLASS: &str = "playbackPanel";
/// The panel wrapper's `display` value.
pub const PANEL_DISPLAY: &str = "contents";

/// Default `activeTab` when the caller passes none.
pub const DEFAULT_ACTIVE_TAB: &str = "playback";
/// Values the prop validator accepts, in source order.
pub const VALID_ACTIVE_TABS: [&str; 4] = ["playback", "controls", "viewing", "captions"];

/// The panel the template renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// `PlayerSettings` for the playback tab, then `BufferSettings`.
    Playback,
    /// `PlayerSettings` alone, told which tab it is showing.
    PlayerTab(&'static str),
    /// `CaptionSettings`.
    Captions,
}

/// Whether the prop validator accepts `active_tab`. Comparison is
/// exact, so case and surrounding whitespace matter.
pub fn is_valid_active_tab(active_tab: &str) -> bool {
    VALID_ACTIVE_TABS.contains(&active_tab)
}

/// Which panel shows. Only exactly `playback` gets the buffer
/// settings beside the player settings; `controls` and `viewing`
/// pass through as the player tab; `captions` and every invalid
/// value alike fall through to the caption settings.
pub fn panel_for(active_tab: &str) -> Panel {
    match active_tab {
        "playback" => Panel::Playback,
        "controls" => Panel::PlayerTab("controls"),
        "viewing" => Panel::PlayerTab("viewing"),
        _ => Panel::Captions,
    }
}

/// The components a panel renders, in template order.
pub fn panel_components(panel: Panel) -> &'static [&'static str] {
    match panel {
        Panel::Playback => &["PlayerSettings", "BufferSettings"],
        Panel::PlayerTab(_) => &["PlayerSettings"],
        Panel::Captions => &["CaptionSettings"],
    }
}

/// The `tab` prop handed to `PlayerSettings`: fixed for the playback
/// panel, the active tab for the controls and viewing panels, and
/// absent when the caption settings show instead.
pub fn player_settings_tab(panel: Panel) -> Option<&'static str> {
    match panel {
        Panel::Playback => Some("playback"),
        Panel::PlayerTab(tab) => Some(tab),
        Panel::Captions => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_four_named_tabs_validate() {
        for valid in VALID_ACTIVE_TABS {
            assert!(is_valid_active_tab(valid), "{valid}");
        }
        for invalid in [
            "",
            "Playback",
            "PLAYBACK",
            " playback",
            "playback ",
            "caption",
        ] {
            assert!(!is_valid_active_tab(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn panels_follow_the_template_branches() {
        assert_eq!(panel_for(DEFAULT_ACTIVE_TAB), Panel::Playback);
        assert_eq!(panel_for("controls"), Panel::PlayerTab("controls"));
        assert_eq!(panel_for("viewing"), Panel::PlayerTab("viewing"));
        assert_eq!(panel_for("captions"), Panel::Captions);
        // Invalid values warn in the validator but still render,
        // through the v-else branch.
        for invalid in ["", "Playback", " controls", "other"] {
            assert_eq!(panel_for(invalid), Panel::Captions, "{invalid:?}");
        }
    }

    #[test]
    fn playback_panel_adds_buffer_settings() {
        assert_eq!(
            panel_components(panel_for("playback")),
            ["PlayerSettings", "BufferSettings"]
        );
        assert_eq!(panel_components(panel_for("viewing")), ["PlayerSettings"]);
        assert_eq!(panel_components(panel_for("captions")), ["CaptionSettings"]);
        assert_eq!(player_settings_tab(panel_for("playback")), Some("playback"));
        assert_eq!(player_settings_tab(panel_for("controls")), Some("controls"));
        assert_eq!(player_settings_tab(panel_for("captions")), None);
        assert_eq!(player_settings_tab(panel_for("bogus")), None);
    }
}
