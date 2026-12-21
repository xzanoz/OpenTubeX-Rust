//! Port of the mini-player control layout decisions: `resized` in
//! `FtShakaVideoPlayer.vue` and `scheduleControlPanelLayout` in
//! `opentubex/useAdaptiveControlPanelLayout.js`, reduced to the state
//! they read and write. The unit tests below mirror
//! `tests/unit/mini-player-control-layout.test.mjs`.

/// `resized`: the new `onlyUseOverFlowMenu` for a measured inline size.
/// A size of 0 is a hidden tab's collapsed measurement and is ignored;
/// while the mini player is active, animating, or being dragged, and on
/// mobile, the inline controls keep their layout.
pub fn resized_only_use_overflow_menu(
    current: bool,
    inline_size: f64,
    is_mobile: bool,
    scroll_mini_player_active: bool,
    scroll_mini_player_animating: bool,
    scroll_mini_player_dragging: bool,
    overflow_menu_width_threshold: f64,
) -> bool {
    if inline_size == 0.0 {
        return current;
    }
    // Mini-player controls are separate from Shaka's hidden inline controls.
    // Changing their layout here rebuilds every Shaka control at both ends of
    // the animation, even though the inline layout often has not changed.
    // Mobile players always use the overflow menu.
    if !is_mobile
        && !scroll_mini_player_active
        && !scroll_mini_player_animating
        && !scroll_mini_player_dragging
    {
        return inline_size <= overflow_menu_width_threshold;
    }
    current
}

/// `scheduleControlPanelLayout`'s frame state: whether a layout frame
/// is queued, and whether it must measure before laying out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlPanelLayoutScheduler {
    pub frame_pending: bool,
    pub measurement_pending: bool,
}

impl ControlPanelLayoutScheduler {
    /// Schedules a layout frame unless the tab is in the background or
    /// the mini player is active, animating, or being dragged (a held
    /// swipe). Returns whether a frame is now queued; an already queued
    /// frame is cancelled and replaced, as in the JavaScript.
    pub fn schedule(
        &mut self,
        is_active_tab: bool,
        scroll_mini_player_active: bool,
        scroll_mini_player_animating: bool,
        scroll_mini_player_dragging: bool,
        panel_resized: bool,
    ) -> bool {
        // Background tabs remain mounted but hidden. Do not let their control bars
        // enter a resize/mutation feedback loop or lay out the hidden tab.
        if !is_active_tab
            || scroll_mini_player_active
            || scroll_mini_player_animating
            || scroll_mini_player_dragging
        {
            return false;
        }
        if !panel_resized {
            self.measurement_pending = true;
        }
        self.frame_pending = true;
        true
    }

    /// Runs the queued frame. Returns `Some(measure)` when the layout
    /// runs, `None` when it is deferred: a panel without client rects
    /// (native picture-in-picture) or a mini player that took over
    /// since scheduling, such as a new swipe.
    pub fn run_frame(
        &mut self,
        panel_has_client_rects: bool,
        scroll_mini_player_active: bool,
        scroll_mini_player_animating: bool,
        scroll_mini_player_dragging: bool,
    ) -> Option<bool> {
        if !self.frame_pending {
            return None;
        }
        self.frame_pending = false;
        if !panel_has_client_rects {
            self.measurement_pending = true;
            return None;
        }
        if !scroll_mini_player_active
            && !scroll_mini_player_animating
            && !scroll_mini_player_dragging
        {
            let measure = self.measurement_pending;
            self.measurement_pending = false;
            return Some(measure);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THRESHOLD: f64 = 634.0;

    #[test]
    fn mini_player_resize_preserves_the_inline_controls_when_active() {
        // Width 360 would fold a settled inline player into the overflow menu.
        assert!(!resized_only_use_overflow_menu(
            false, 360.0, false, true, false, false, THRESHOLD
        ));
    }

    #[test]
    fn mini_player_resize_preserves_the_inline_controls_when_animating() {
        assert!(!resized_only_use_overflow_menu(
            false, 360.0, false, false, true, false, THRESHOLD
        ));
    }

    #[test]
    fn a_settled_inline_player_still_adapts_its_controls_to_the_actual_width() {
        let mut only_use_overflow_menu = false;
        for (width, expected) in [(633.75, true), (0.0, true), (634.25, false)] {
            only_use_overflow_menu = resized_only_use_overflow_menu(
                only_use_overflow_menu,
                width,
                false,
                false,
                false,
                false,
                THRESHOLD,
            );
            assert_eq!(only_use_overflow_menu, expected);
        }
    }

    #[test]
    fn swipe_previews_defer_hidden_control_layout_until_the_inline_player_settles() {
        let mut scheduler = ControlPanelLayoutScheduler::default();
        let mut frames = 0;
        let mut layouts = 0;
        // A held swipe does not schedule control measurements
        if scheduler.schedule(true, false, false, true, false) {
            frames += 1;
        }
        assert_eq!(frames, 0);

        if scheduler.schedule(true, false, false, false, false) {
            frames += 1;
        }
        assert_eq!(frames, 1);
        // A new swipe cancels work queued before it began
        if scheduler.run_frame(true, false, false, true).is_some() {
            layouts += 1;
        }
        assert_eq!(layouts, 0);

        scheduler.schedule(true, false, false, false, false);
        // Settled inline controls can be measured again
        if scheduler.run_frame(true, false, false, false).is_some() {
            layouts += 1;
        }
        assert_eq!(layouts, 1);
    }
}
