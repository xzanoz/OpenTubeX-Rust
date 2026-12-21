//! Port of `useScrollMiniPlayerControls` in
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useScrollMiniPlayerControls.js`,
//! reduced to its state: Vue refs become fields/parameters and
//! `setTimeout` becomes deadlines fired by [`ScrollMiniPlayerControls::tick`].
//! The unit tests below mirror `tests/unit/mini-player-pointer-reveal.test.mjs`.

pub const SCROLL_MINI_VOLUME_HIDE_MS: i64 = 250;
pub const SCROLL_MINI_POINTER_REVEAL_SUPPRESS_MS: i64 = 250;
pub const SCROLL_MINI_POINTER_REVEAL_MIN_DISTANCE: f64 = 8.0;

/// The video element reduced to what the controls read: `None` is no
/// element, `Some(paused)` its paused state.
pub type VideoState = Option<bool>;

#[derive(Clone, Debug)]
pub struct ScrollMiniPlayerControls {
    pub play_pause_visible: bool,
    pub volume_expanded: bool,
    play_pause_hide_deadline: Option<i64>,
    volume_hide_deadline: Option<i64>,
    pointer_reveal_suppressed_until: i64,
    // The first pointer position over the player since its controls hid or
    // the pointer left it. The controls come back once the pointer has
    // moved far enough from there, however small the steps between events.
    pointer_reveal_anchor: Option<(f64, f64)>,
}

impl Default for ScrollMiniPlayerControls {
    fn default() -> Self {
        Self {
            play_pause_visible: true,
            volume_expanded: false,
            play_pause_hide_deadline: None,
            volume_hide_deadline: None,
            pointer_reveal_suppressed_until: 0,
            pointer_reveal_anchor: None,
        }
    }
}

impl ScrollMiniPlayerControls {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear_play_pause_hide_timeout(&mut self) {
        self.play_pause_hide_deadline = None;
    }

    pub fn clear_volume_hide_timeout(&mut self) {
        self.volume_hide_deadline = None;
    }

    pub fn show_volume(&mut self) {
        self.clear_volume_hide_timeout();
        self.volume_expanded = true;
    }

    pub fn schedule_volume_hide(&mut self, now_ms: i64) {
        self.volume_hide_deadline = Some(now_ms + SCROLL_MINI_VOLUME_HIDE_MS);
    }

    fn hide_play_pause(&mut self) {
        self.clear_play_pause_hide_timeout();
        self.play_pause_visible = false;
        self.pointer_reveal_anchor = None;
    }

    /// `hide_delay_seconds` is `getPlayingInterfaceHideDelay()`; the JS
    /// `(Number(delay) || 2.5) * 1000` fallback applies to 0/NaN.
    pub fn schedule_play_pause_hide(
        &mut self,
        now_ms: i64,
        video: VideoState,
        hide_delay_seconds: f64,
    ) {
        self.clear_play_pause_hide_timeout();
        if video != Some(false) {
            return;
        }
        let delay = if hide_delay_seconds == 0.0 || hide_delay_seconds.is_nan() {
            2.5
        } else {
            hide_delay_seconds
        };
        self.play_pause_hide_deadline = Some(now_ms + (delay * 1000.0) as i64);
    }

    pub fn show_play_pause(
        &mut self,
        auto_hide: bool,
        now_ms: i64,
        video: VideoState,
        hide_delay_seconds: f64,
    ) {
        self.play_pause_visible = true;
        self.clear_play_pause_hide_timeout();
        if auto_hide {
            self.schedule_play_pause_hide(now_ms, video, hide_delay_seconds);
        }
    }

    pub fn can_reveal_from_pointer(&self, now_ms: i64) -> bool {
        now_ms >= self.pointer_reveal_suppressed_until
    }

    pub fn suppress_pointer_reveal(&mut self, now_ms: i64) {
        self.pointer_reveal_suppressed_until = now_ms + SCROLL_MINI_POINTER_REVEAL_SUPPRESS_MS;
    }

    /// `related_inside` is `currentTarget.contains(relatedTarget)`.
    pub fn handle_player_leave(
        &mut self,
        active: bool,
        video: VideoState,
        related_inside: bool,
        now_ms: i64,
        hide_delay_seconds: f64,
    ) {
        if !active || video != Some(false) || related_inside {
            return;
        }
        self.pointer_reveal_anchor = None;
        if self.play_pause_visible {
            self.schedule_play_pause_hide(now_ms, video, hide_delay_seconds);
        }
    }

    pub fn handle_player_enter(
        &mut self,
        active: bool,
        video: VideoState,
        now_ms: i64,
        hide_delay_seconds: f64,
    ) {
        if !active || video != Some(false) {
            return;
        }
        self.clear_play_pause_hide_timeout();
        if self.play_pause_visible {
            self.schedule_play_pause_hide(now_ms, video, hide_delay_seconds);
        }
    }

    pub fn handle_play_pause_mouse_enter(
        &mut self,
        active: bool,
        video: VideoState,
        now_ms: i64,
        hide_delay_seconds: f64,
    ) {
        if !active || video != Some(false) {
            return;
        }
        self.show_play_pause(true, now_ms, video, hide_delay_seconds);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_controls_pointer_move(
        &mut self,
        active: bool,
        video: VideoState,
        is_mouse: bool,
        buttons: i64,
        client_x: f64,
        client_y: f64,
        now_ms: i64,
        hide_delay_seconds: f64,
    ) {
        if !active || video != Some(false) || self.play_pause_visible {
            return;
        }
        if !self.can_reveal_from_pointer(now_ms) {
            return;
        }
        if is_mouse && buttons != 0 {
            return;
        }
        let Some((anchor_x, anchor_y)) = self.pointer_reveal_anchor else {
            self.pointer_reveal_anchor = Some((client_x, client_y));
            return;
        };
        if (client_x - anchor_x).hypot(client_y - anchor_y)
            < SCROLL_MINI_POINTER_REVEAL_MIN_DISTANCE
        {
            return;
        }
        self.show_play_pause(true, now_ms, video, hide_delay_seconds);
    }

    // Appearing is not an interaction, so it reveals the controls only when paused.
    pub fn restore_play_pause(&mut self, video: VideoState) {
        if video == Some(false) {
            self.hide_play_pause();
        } else {
            self.show_play_pause(false, 0, video, 0.0);
        }
    }

    /// Fires due timers, earliest first. A hide that comes due while the
    /// volume slider is open reschedules instead of hiding.
    pub fn tick(&mut self, now_ms: i64, video: VideoState, hide_delay_seconds: f64) {
        loop {
            let volume_due = self
                .volume_hide_deadline
                .filter(|deadline| *deadline <= now_ms);
            let hide_due = self
                .play_pause_hide_deadline
                .filter(|deadline| *deadline <= now_ms);
            match (volume_due, hide_due) {
                (Some(volume), Some(hide)) if hide < volume => {}
                (Some(_), _) => {
                    self.volume_hide_deadline = None;
                    self.volume_expanded = false;
                    continue;
                }
                (None, None) => break,
                _ => {}
            }
            self.play_pause_hide_deadline = None;
            if self.volume_expanded {
                self.schedule_play_pause_hide(now_ms, video, hide_delay_seconds);
                break;
            } else if video == Some(false) {
                self.hide_play_pause();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> ScrollMiniPlayerControls {
        let mut controls = ScrollMiniPlayerControls::new();
        // A mini player that docks during playback starts with hidden controls.
        controls.restore_play_pause(Some(false));
        assert!(!controls.play_pause_visible);
        controls
    }

    fn move_pointer(controls: &mut ScrollMiniPlayerControls, x: f64, y: f64) {
        controls.handle_controls_pointer_move(true, Some(false), true, 0, x, y, 0, 3.0);
    }

    #[test]
    fn a_slowly_entering_pointer_reveals_hidden_mini_player_controls() {
        let mut controls = setup();
        // Pointer events from a slow mouse arrive a few pixels apart.
        for step in 0..=10 {
            move_pointer(
                &mut controls,
                500.0 - f64::from(step) * 2.0,
                100.0 + f64::from(step),
            );
        }
        assert!(controls.play_pause_visible);
    }

    #[test]
    fn jitter_and_a_stale_position_do_not_reveal_hidden_mini_player_controls() {
        let mut controls = setup();
        for (x, y) in [
            (300.0, 200.0),
            (303.0, 201.0),
            (300.0, 204.0),
            (302.0, 198.0),
        ] {
            move_pointer(&mut controls, x, y);
        }
        assert!(!controls.play_pause_visible);

        move_pointer(&mut controls, 320.0, 200.0);
        assert!(controls.play_pause_visible);

        // After the controls hide again, the position that revealed them
        // must not count toward the next reveal.
        controls.tick(3000, Some(false), 3.0);
        assert!(!controls.play_pause_visible);
        move_pointer(&mut controls, 340.0, 200.0);
        assert!(!controls.play_pause_visible);
        move_pointer(&mut controls, 342.0, 201.0);
        assert!(!controls.play_pause_visible);
    }
}
