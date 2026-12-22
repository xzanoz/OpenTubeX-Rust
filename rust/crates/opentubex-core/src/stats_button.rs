//! Player stats button logic, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/StatsButton.js`.
//!
//! Caller boundary: DOM creation, the Shaka icon, i18n lookup, the
//! keyboard-shortcut title template, and dispatching/listening for the
//! event stay with the caller. This module owns the button's state: a
//! click only asks for the opposite visibility, and the state itself
//! changes when the `setStatsVisibility` event comes back.

pub const BUTTON_CLASS: &str = "stats-button";
pub const LABEL_CLASSES: [&str; 2] = [
    "shaka-overflow-button-label",
    "shaka-simple-overflow-button-label-inline",
];
pub const CURRENT_STATE_CLASS: &str = "shaka-current-selection-span";
pub const EVENT_NAME: &str = "setStatsVisibility";
/// `KeyboardShortcuts.VIDEO_PLAYER.GENERAL.STATS`.
pub const SHORTCUT: &str = "d";
pub const SHOW_LABEL_KEY: &str = "Video.Player.Show Stats";
pub const HIDE_LABEL_KEY: &str = "Video.Player.Hide Stats";

/// Which chart icon the button shows: filled while stats are visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsIcon {
    /// `PlayerIcons.INSERT_CHART_DEFAULT`.
    Default,
    /// `PlayerIcons.INSERT_CHART_FILLED`.
    Filled,
}

/// The button's `showStats_` state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsButton {
    show_stats: bool,
}

impl StatsButton {
    pub fn new(show_stats: bool) -> Self {
        Self { show_stats }
    }

    pub fn show_stats(self) -> bool {
        self.show_stats
    }

    /// The `detail` of the click's `setStatsVisibility` event. The click
    /// does not change the button's own state; that happens in
    /// [`StatsButton::on_set_stats_visibility`] when the event returns,
    /// so a click nobody answers leaves the button as it was.
    pub fn click_detail(self) -> bool {
        !self.show_stats
    }

    /// The event listener: adopt the event's detail, then refresh the
    /// localized strings (icon and label) from the new state.
    pub fn on_set_stats_visibility(&mut self, detail: bool) {
        self.show_stats = detail;
    }

    pub fn icon(self) -> StatsIcon {
        if self.show_stats {
            StatsIcon::Filled
        } else {
            StatsIcon::Default
        }
    }

    /// The i18n key of the base label, before the shortcut is appended.
    pub fn label_key(self) -> &'static str {
        if self.show_stats {
            HIDE_LABEL_KEY
        } else {
            SHOW_LABEL_KEY
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_stats_offer_to_show() {
        let button = StatsButton::new(false);
        assert!(!button.show_stats());
        assert!(button.click_detail());
        assert_eq!(button.icon(), StatsIcon::Default);
        assert_eq!(button.label_key(), SHOW_LABEL_KEY);
    }

    #[test]
    fn visible_stats_offer_to_hide() {
        let button = StatsButton::new(true);
        assert!(button.show_stats());
        assert!(!button.click_detail());
        assert_eq!(button.icon(), StatsIcon::Filled);
        assert_eq!(button.label_key(), HIDE_LABEL_KEY);
    }

    #[test]
    fn click_alone_does_not_change_state() {
        let mut button = StatsButton::new(false);
        assert!(button.click_detail());
        // No event came back, so the next click asks for the same thing.
        assert!(!button.show_stats());
        assert!(button.click_detail());
        button.on_set_stats_visibility(true);
        assert!(button.show_stats());
        assert!(!button.click_detail());
    }

    #[test]
    fn external_event_can_set_either_way() {
        let mut button = StatsButton::new(true);
        button.on_set_stats_visibility(true);
        assert!(button.show_stats());
        button.on_set_stats_visibility(false);
        assert_eq!(button.icon(), StatsIcon::Default);
        assert_eq!(button.label_key(), SHOW_LABEL_KEY);
    }
}
