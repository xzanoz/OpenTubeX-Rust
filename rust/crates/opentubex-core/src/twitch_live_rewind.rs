//! Port of the pure source-switching logic in
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useTwitchLiveRewind.js`.
//!
//! Caller boundary: Shaka, the media element, Vue reactivity, `Date.now()`,
//! and the deferred switch check stay with the caller. It passes the real
//! seek range, playhead date, and clock in, and runs the switch check on
//! its own timer when [`TwitchLiveRewind::request_switch`] asks for one.
//! Twitch's live playlist only covers the last few seconds, so seeking
//! behind it switches to the recording, and seeking past the end of the
//! recording returns to the live playlist.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchLiveMode {
    Live,
    Recording,
}

/// JavaScript `Math.min`/`Math.max` propagate `NaN`; `f64::min` does not.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// One live time update. `playhead_date_ms` is Shaka's playhead time as
/// epoch ms; `now_ms` is the caller's clock.
#[derive(Clone, Copy, Debug)]
pub struct LiveTimeUpdate {
    pub has_player: bool,
    pub has_real_seek_range: bool,
    pub seeking: bool,
    pub playhead_date_ms: Option<f64>,
    pub current_time: f64,
    pub real_range_end: f64,
    pub now_ms: f64,
}

#[derive(Clone, Debug)]
pub struct TwitchLiveRewind {
    /// The source to load.
    pub mode: TwitchLiveMode,
    /// The source Shaka has loaded, `None` while switching.
    loaded_mode: Option<TwitchLiveMode>,
    /// The playlist that replaces the manifest source.
    pub live_manifest_src: Option<String>,
    /// The playlist the current one replaced; at first the one an ad-free
    /// playlist replaced.
    replaced_live_manifest_src: Option<String>,
    /// Epoch ms at which the live source's timeline starts.
    live_origin: Option<f64>,
    /// How far the live playlist trails the clock.
    live_latency_ms: f64,
    /// Where the next load starts: outer `None` is JS `undefined` (keep the
    /// current position), `Some(None)` is JS `null` (the live edge).
    switch_start_time: Option<Option<f64>>,
    switch_check_scheduled: bool,
    requested_time: Option<f64>,
}

impl TwitchLiveRewind {
    pub fn new(twitch_live_fallback_src: Option<String>) -> Self {
        Self {
            mode: TwitchLiveMode::Live,
            loaded_mode: None,
            live_manifest_src: None,
            replaced_live_manifest_src: twitch_live_fallback_src,
            live_origin: None,
            live_latency_ms: 0.0,
            switch_start_time: None,
            switch_check_scheduled: false,
            requested_time: None,
        }
    }

    /// The manifest to load: the recording's while rewound, else the
    /// replacement live playlist, else the original manifest.
    pub fn manifest_src<'a>(
        &'a self,
        manifest_src: &'a str,
        recording_manifest_src: Option<&'a str>,
    ) -> &'a str {
        if self.mode == TwitchLiveMode::Recording {
            if let Some(recording) = recording_manifest_src {
                return recording;
            }
        }
        self.live_manifest_src.as_deref().unwrap_or(manifest_src)
    }

    /// The whole broadcast as the seek range: in live mode the start
    /// reaches back to the recording's start, in recording mode the end
    /// reaches the estimated live edge. Times are seconds except
    /// `recording_started_at` and `now_ms`, which are epoch ms.
    pub fn seek_range(
        &self,
        real_start: f64,
        real_end: f64,
        recording_started_at: f64,
        now_ms: f64,
    ) -> (f64, f64) {
        match self.loaded_mode {
            Some(TwitchLiveMode::Live) => match self.live_origin {
                Some(origin) => (
                    js_min(real_start, (recording_started_at - origin) / 1000.0),
                    real_end,
                ),
                None => (real_start, real_end),
            },
            Some(TwitchLiveMode::Recording) => (
                real_start,
                js_max(
                    real_end,
                    (now_ms - self.live_latency_ms - recording_started_at) / 1000.0,
                ),
            ),
            None => (real_start, real_end),
        }
    }

    pub fn handle_loaded(&mut self) {
        self.loaded_mode = Some(self.mode);
    }

    /// Learns the live timeline origin and latency from a time update.
    pub fn handle_time_update(&mut self, update: &LiveTimeUpdate) {
        if self.loaded_mode != Some(TwitchLiveMode::Live)
            || !update.has_real_seek_range
            || !update.has_player
            || update.seeking
        {
            return;
        }
        let Some(date_ms) = update.playhead_date_ms else {
            return;
        };
        let origin = date_ms - update.current_time * 1000.0;
        self.live_origin = Some(origin);
        self.live_latency_ms = js_max(
            0.0,
            update.now_ms - (origin + update.real_range_end * 1000.0),
        );
    }

    /// Whether the other source covers `time`, replacing the seek. The
    /// second value tells the caller to schedule the deferred switch
    /// check; the latest seek wins, also when it returns into the loaded
    /// source while dragging.
    pub fn request_switch(
        &mut self,
        time: f64,
        has_player: bool,
        real_start: f64,
        real_end: f64,
        current_time: f64,
    ) -> (bool, bool) {
        if !has_player || !time.is_finite() {
            return (false, false);
        }
        // Shaka's stall handling moves a playhead that fell behind the live
        // playlist forward; that is not a seek back into the recording.
        let switches = (self.loaded_mode == Some(TwitchLiveMode::Live)
            && self.live_origin.is_some()
            && time < real_start - 0.5
            && time < current_time)
            || (self.loaded_mode == Some(TwitchLiveMode::Recording) && time > real_end + 0.5);
        self.requested_time = if switches { Some(time) } else { None };
        let schedule = switches && !self.switch_check_scheduled;
        if schedule {
            self.switch_check_scheduled = true;
        }
        (switches, schedule)
    }

    /// Runs the deferred switch check. Returns the mode switched to, or
    /// `None` while the seek bar is still being dragged, when the latest
    /// seek stayed in the loaded source, or while a switch is in flight.
    /// `controls_seeking` is `None` when there are no controls, which the
    /// source treats as not seeking.
    pub fn run_switch_check(
        &mut self,
        controls_seeking: Option<bool>,
        recording_started_at: f64,
    ) -> Option<TwitchLiveMode> {
        self.switch_check_scheduled = false;
        if controls_seeking == Some(true) || self.requested_time.is_none() {
            return None;
        }
        let loaded = self.loaded_mode?;
        let target = self.requested_time.take()?;
        if loaded == TwitchLiveMode::Live {
            let origin = self.live_origin.unwrap_or(f64::NAN);
            self.switch_start_time = Some(Some(js_max(
                0.0,
                (origin + target * 1000.0 - recording_started_at) / 1000.0,
            )));
            self.switch_to(TwitchLiveMode::Recording);
        } else {
            self.switch_start_time = Some(None);
            self.switch_to(TwitchLiveMode::Live);
        }
        Some(self.mode)
    }

    fn switch_to(&mut self, new_mode: TwitchLiveMode) {
        self.loaded_mode = None;
        self.live_origin = None;
        self.mode = new_mode;
    }

    /// Replaces the loaded live playlist, which reloads at the live edge,
    /// as timelines differ between playlists. Returns whether the player
    /// loads the playlist.
    pub fn replace_live_source(&mut self, src: String) -> bool {
        if self.mode != TwitchLiveMode::Live {
            return false;
        }
        self.replaced_live_manifest_src = self.live_manifest_src.clone();
        self.load_live_source(Some(src));
        true
    }

    /// Returns to the playlist the last replacement replaced, at the live
    /// edge. The recording has no ads, so returning from it checks the
    /// live playlist again.
    pub fn restore_live_source(&mut self) -> bool {
        if self.mode != TwitchLiveMode::Live {
            return false;
        }
        let src = self.replaced_live_manifest_src.clone();
        self.load_live_source(src);
        true
    }

    fn load_live_source(&mut self, src: Option<String>) {
        self.live_manifest_src = src;
        self.loaded_mode = None;
        self.live_origin = None;
        self.switch_start_time = Some(None);
    }

    /// The start time of a load caused by switching sources, as positions
    /// differ between them. Outer `None` keeps the current position,
    /// `Some(None)` starts at the live edge.
    pub fn take_switch_start_time(&mut self) -> Option<Option<f64>> {
        self.switch_start_time.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STARTED_AT: f64 = 1_000_000.0;

    fn live_with_origin() -> TwitchLiveRewind {
        let mut rewind = TwitchLiveRewind::new(None);
        rewind.handle_loaded();
        // Playhead date 60 s into the broadcast at currentTime 60, range
        // ending at 65, clock 5 s past the range end.
        rewind.handle_time_update(&LiveTimeUpdate {
            has_player: true,
            has_real_seek_range: true,
            seeking: false,
            playhead_date_ms: Some(STARTED_AT + 60_000.0),
            current_time: 60.0,
            real_range_end: 65.0,
            now_ms: STARTED_AT + 70_000.0,
        });
        rewind
    }

    #[test]
    fn manifest_prefers_recording_then_replacement_then_original() {
        let mut rewind = TwitchLiveRewind::new(Some("fallback".into()));
        assert_eq!(rewind.manifest_src("live", Some("rec")), "live");
        assert!(rewind.replace_live_source("ad-free".into()));
        assert_eq!(rewind.manifest_src("live", Some("rec")), "ad-free");
        assert!(rewind.restore_live_source());
        assert_eq!(rewind.manifest_src("live", Some("rec")), "live");
        rewind.mode = TwitchLiveMode::Recording;
        assert_eq!(rewind.manifest_src("live", Some("rec")), "rec");
        assert_eq!(rewind.manifest_src("live", None), "live");
    }

    #[test]
    fn replace_and_restore_are_refused_while_rewound() {
        let mut rewind = TwitchLiveRewind::new(None);
        rewind.mode = TwitchLiveMode::Recording;
        assert!(!rewind.replace_live_source("x".into()));
        assert!(!rewind.restore_live_source());
        assert_eq!(rewind.live_manifest_src, None);
    }

    #[test]
    fn live_seek_range_reaches_back_to_recording_start() {
        let rewind = live_with_origin();
        // Origin is the broadcast start, so the range starts at 0.
        assert_eq!(rewind.seek_range(55.0, 65.0, STARTED_AT, 0.0), (0.0, 65.0));
    }

    #[test]
    fn recording_seek_range_reaches_the_live_edge() {
        let mut rewind = live_with_origin();
        // Latency learned above is 5 s; switch into the recording.
        assert_eq!(
            rewind.request_switch(10.0, true, 55.0, 65.0, 60.0),
            (true, true)
        );
        assert_eq!(
            rewind.run_switch_check(Some(false), STARTED_AT),
            Some(TwitchLiveMode::Recording)
        );
        assert_eq!(rewind.take_switch_start_time(), Some(Some(10.0)));
        rewind.handle_loaded();
        let now = STARTED_AT + 120_000.0;
        assert_eq!(rewind.seek_range(0.0, 90.0, STARTED_AT, now), (0.0, 115.0));
    }

    #[test]
    fn seek_within_half_a_second_of_the_edge_does_not_switch() {
        let mut rewind = live_with_origin();
        assert_eq!(
            rewind.request_switch(54.5, true, 55.0, 65.0, 60.0),
            (false, false)
        );
        assert_eq!(
            rewind.request_switch(54.49, true, 55.0, 65.0, 60.0),
            (true, true)
        );
    }

    #[test]
    fn forward_jump_behind_live_playlist_is_not_a_rewind() {
        let mut rewind = live_with_origin();
        // Stall handling moves the playhead forward past the requested time.
        assert_eq!(
            rewind.request_switch(50.0, true, 55.0, 65.0, 40.0),
            (false, false)
        );
    }

    #[test]
    fn non_finite_and_playerless_seeks_never_switch() {
        let mut rewind = live_with_origin();
        for time in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                rewind.request_switch(time, true, 55.0, 65.0, 60.0),
                (false, false)
            );
        }
        assert_eq!(
            rewind.request_switch(0.0, false, 55.0, 65.0, 60.0),
            (false, false)
        );
    }

    #[test]
    fn latest_seek_wins_and_dragging_defers_the_switch() {
        let mut rewind = live_with_origin();
        assert_eq!(
            rewind.request_switch(10.0, true, 55.0, 65.0, 60.0),
            (true, true)
        );
        // Dragging back into the loaded source cancels the switch, and no
        // second check is scheduled while one is pending.
        assert_eq!(
            rewind.request_switch(60.0, true, 55.0, 65.0, 60.0),
            (false, false)
        );
        assert_eq!(rewind.run_switch_check(Some(false), STARTED_AT), None);
        assert_eq!(rewind.mode, TwitchLiveMode::Live);
        // Still dragging: the check does nothing and keeps the request.
        assert_eq!(
            rewind.request_switch(10.0, true, 55.0, 65.0, 60.0),
            (true, true)
        );
        assert_eq!(rewind.run_switch_check(Some(true), STARTED_AT), None);
        assert_eq!(rewind.mode, TwitchLiveMode::Live);
    }

    #[test]
    fn seeking_past_recording_end_returns_to_live_edge() {
        let mut rewind = live_with_origin();
        rewind.request_switch(10.0, true, 55.0, 65.0, 60.0);
        rewind.run_switch_check(None, STARTED_AT);
        rewind.handle_loaded();
        assert_eq!(
            rewind.request_switch(90.5, true, 0.0, 90.0, 80.0),
            (false, false)
        );
        assert_eq!(
            rewind.request_switch(91.0, true, 0.0, 90.0, 80.0),
            (true, true)
        );
        assert_eq!(
            rewind.run_switch_check(None, STARTED_AT),
            Some(TwitchLiveMode::Live)
        );
        assert_eq!(rewind.take_switch_start_time(), Some(None));
        assert_eq!(rewind.take_switch_start_time(), None);
    }

    #[test]
    fn time_update_guards_and_nan_propagation() {
        let mut rewind = TwitchLiveRewind::new(None);
        // Not loaded yet: origin stays unknown, range is the real one.
        let update = |seeking, playhead_date_ms| LiveTimeUpdate {
            has_player: true,
            has_real_seek_range: true,
            seeking,
            playhead_date_ms,
            current_time: 0.0,
            real_range_end: 10.0,
            now_ms: STARTED_AT,
        };
        rewind.handle_time_update(&update(false, Some(STARTED_AT)));
        assert_eq!(rewind.seek_range(5.0, 10.0, STARTED_AT, 0.0), (5.0, 10.0));
        rewind.handle_loaded();
        rewind.handle_time_update(&update(true, Some(STARTED_AT)));
        assert_eq!(rewind.seek_range(5.0, 10.0, STARTED_AT, 0.0), (5.0, 10.0));
        rewind.handle_time_update(&update(false, None));
        assert_eq!(rewind.seek_range(5.0, 10.0, STARTED_AT, 0.0), (5.0, 10.0));
        // A NaN playhead date poisons the origin like Math.min would.
        rewind.handle_time_update(&update(false, Some(f64::NAN)));
        assert!(rewind.seek_range(5.0, 10.0, STARTED_AT, 0.0).0.is_nan());
    }
}
