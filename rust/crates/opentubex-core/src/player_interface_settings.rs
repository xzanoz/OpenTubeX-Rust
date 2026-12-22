//! Player interface settings logic, ported from
//! `src/renderer/components/Settings/Playback/PlayerInterfaceSettings.vue`.
//!
//! Caller boundary: the caller owns the store getters and dispatch,
//! the switch and slider components, and translation. It passes the
//! four getter values in and renders the rows this module decides.
//! No JavaScript unit test covers this component, so the tests cover
//! the source branches directly.

/// One plain switch row: setting key, title key, and icon name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchRow {
    pub setting: &'static str,
    pub title_key: &'static str,
    pub icon: &'static str,
}

/// The two `FtSettingSwitchRow` rows, in template order.
pub const SWITCH_ROWS: &[SwitchRow] = &[
    SwitchRow {
        setting: "showPlayerControlsWhenPaused",
        title_key: "Settings.Distraction Free Settings.Show Player Controls",
        icon: "control-bar",
    },
    SwitchRow {
        setting: "showFullscreenActionsWhenPaused",
        title_key: "Settings.Distraction Free Settings.Show Bottom Right Actions Dock",
        icon: "bookmark",
    },
];

/// The paused-interface hide delay slider configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DelaySlider {
    pub setting_key: &'static str,
    pub min_value: f64,
    pub max_value: f64,
    pub step: f64,
    pub value_extension: &'static str,
    pub icon: &'static str,
}

/// The `FtSlider` attributes for `pausedInterfaceHideDelay`.
pub const DELAY_SLIDER: DelaySlider = DelaySlider {
    setting_key: "pausedInterfaceHideDelay",
    min_value: 0.5,
    max_value: 10.0,
    step: 0.5,
    value_extension: "s",
    icon: "eye-slash",
};

/// The four store values the component reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PausedInterface {
    pub show_player_controls_when_paused: bool,
    pub show_video_title_when_paused: bool,
    pub hide_fullscreen_video_title: bool,
    pub show_fullscreen_actions_when_paused: bool,
}

impl PausedInterface {
    /// `pausedInterfaceVisibilityUnchanged`: pausing hides nothing
    /// when controls show, the title shows or is hidden everywhere
    /// anyway, and the actions dock shows.
    pub fn visibility_unchanged(&self) -> bool {
        self.show_player_controls_when_paused
            && (self.show_video_title_when_paused || self.hide_fullscreen_video_title)
            && self.show_fullscreen_actions_when_paused
    }

    /// The delay row renders only when pausing hides something.
    pub fn shows_delay_row(&self) -> bool {
        !self.visibility_unchanged()
    }

    /// The video-title switch is disabled while the fullscreen title
    /// is hidden elsewhere.
    pub fn video_title_switch_disabled(&self) -> bool {
        self.hide_fullscreen_video_title
    }

    /// The video-title switch default value:
    /// `showVideoTitleWhenPaused && !hideFullscreenVideoTitle`.
    pub fn video_title_switch_value(&self) -> bool {
        self.show_video_title_when_paused && !self.hide_fullscreen_video_title
    }

    /// Whether the row description explains the title is turned off
    /// elsewhere (the Focus category), rather than being empty.
    pub fn shows_turned_off_elsewhere(&self) -> bool {
        self.hide_fullscreen_video_title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(controls: bool, title: bool, hide_title: bool, dock: bool) -> PausedInterface {
        PausedInterface {
            show_player_controls_when_paused: controls,
            show_video_title_when_paused: title,
            hide_fullscreen_video_title: hide_title,
            show_fullscreen_actions_when_paused: dock,
        }
    }

    #[test]
    fn all_visible_hides_the_delay_row() {
        let s = state(true, true, false, true);
        assert!(s.visibility_unchanged());
        assert!(!s.shows_delay_row());
    }

    #[test]
    fn title_hidden_everywhere_also_counts_as_unchanged() {
        assert!(state(true, false, true, true).visibility_unchanged());
        assert!(state(true, true, true, true).visibility_unchanged());
    }

    #[test]
    fn any_hidden_piece_shows_the_delay_row() {
        assert!(state(false, true, false, true).shows_delay_row());
        assert!(state(true, false, false, true).shows_delay_row());
        assert!(state(true, true, false, false).shows_delay_row());
        assert!(state(false, false, false, false).shows_delay_row());
    }

    #[test]
    fn video_title_switch_follows_hide_fullscreen_title() {
        let shown = state(true, true, false, true);
        assert!(shown.video_title_switch_value());
        assert!(!shown.video_title_switch_disabled());
        assert!(!shown.shows_turned_off_elsewhere());

        let hidden = state(true, true, true, true);
        assert!(!hidden.video_title_switch_value());
        assert!(hidden.video_title_switch_disabled());
        assert!(hidden.shows_turned_off_elsewhere());

        let off = state(true, false, false, true);
        assert!(!off.video_title_switch_value());
        assert!(!off.video_title_switch_disabled());
    }

    #[test]
    fn switch_rows_and_slider_match_the_template() {
        assert_eq!(SWITCH_ROWS.len(), 2);
        assert_eq!(SWITCH_ROWS[0].setting, "showPlayerControlsWhenPaused");
        assert_eq!(SWITCH_ROWS[0].icon, "control-bar");
        assert_eq!(SWITCH_ROWS[1].setting, "showFullscreenActionsWhenPaused");
        assert_eq!(SWITCH_ROWS[1].icon, "bookmark");
        assert_eq!(DELAY_SLIDER.setting_key, "pausedInterfaceHideDelay");
        assert_eq!(DELAY_SLIDER.min_value, 0.5);
        assert_eq!(DELAY_SLIDER.max_value, 10.0);
        assert_eq!(DELAY_SLIDER.step, 0.5);
        assert_eq!(DELAY_SLIDER.value_extension, "s");
        assert_eq!(DELAY_SLIDER.icon, "eye-slash");
    }
}
