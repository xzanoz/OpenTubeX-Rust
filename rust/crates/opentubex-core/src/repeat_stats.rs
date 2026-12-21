//! Port of `src/renderer/helpers/player/repeatStats.js`.
//! The unit tests below mirror `tests/unit/repeat-stats.test.mjs`.
//! Video events and the clock are injected; the latest published stats
//! stand in for the `onChange` callback.

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VideoState {
    pub current_time: f64,
    pub duration: f64,
    pub playback_rate: f64,
    pub paused: bool,
    pub seeking: bool,
    pub ready_state: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatStatsEvent {
    Playing,
    Pause,
    Waiting,
    Ended,
    Emptied,
    Error,
    Seeking,
    Seeked,
    TimeUpdate,
    RateChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatStats {
    pub active: bool,
    pub repeats: u64,
    pub seconds: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepeatStatsState {
    pub session: Option<String>,
    pub repeats: f64,
    pub milliseconds: f64,
}

#[derive(Debug, Clone, Copy)]
struct Position {
    time: f64,
    clock: f64,
    rate: f64,
}

/// Tracks one video's repeat session. Time is wall-clock playing time, so
/// playback speed and seeks cannot turn skipped media time into time spent
/// watching.
pub struct RepeatStatsTracker {
    session: Option<String>,
    mode: Option<String>,
    repeats: u64,
    milliseconds: f64,
    waiting: bool,
    playing: bool,
    last_clock: f64,
    position: Option<Position>,
    stats: RepeatStats,
    destroyed: bool,
}

impl RepeatStatsTracker {
    pub fn new(video: VideoState, now_ms: f64) -> Self {
        Self {
            session: None,
            mode: None,
            repeats: 0,
            milliseconds: 0.0,
            waiting: false,
            playing: !video.paused && !video.seeking && video.ready_state >= 3,
            last_clock: now_ms,
            position: None,
            stats: RepeatStats {
                active: false,
                repeats: 0,
                seconds: 0,
            },
            destroyed: false,
        }
    }

    pub fn stats(&self) -> RepeatStats {
        self.stats
    }

    fn publish(&mut self) {
        self.stats = RepeatStats {
            active: self.mode.is_some(),
            repeats: self.repeats,
            seconds: (self.milliseconds / 1000.0).floor() as u64,
        };
    }

    fn account_time(&mut self, now_ms: f64) {
        if self.mode.is_some() && self.playing {
            self.milliseconds += (now_ms - self.last_clock).max(0.0);
        }
        self.last_clock = now_ms;
    }

    fn sample_position(&mut self, video: VideoState, now_ms: f64) {
        self.position = Some(Position {
            time: video.current_time,
            clock: now_ms,
            rate: video.playback_rate,
        });
    }

    fn start(&mut self, video: VideoState, now_ms: f64) {
        self.account_time(now_ms);
        self.playing = !self.waiting && !video.paused && !video.seeking && video.ready_state >= 3;
        self.sample_position(video, now_ms);
        self.publish();
    }

    fn stop(&mut self, now_ms: f64) {
        self.account_time(now_ms);
        self.playing = false;
        self.position = None;
        self.publish();
    }

    fn tick(&mut self, video: VideoState, now_ms: f64) {
        // Chromium sends timeupdate during seeks as well as during playback.
        if video.seeking {
            return;
        }
        self.account_time(now_ms);
        self.sample_position(video, now_ms);
        self.publish();
    }

    fn count_native_repeat(&mut self, video: VideoState, now_ms: f64) {
        // Native looping seeks to zero without firing ended. Require enough
        // natural playback to have reached the end since the last sample; an
        // ordinary backwards seek, including one near the end, must not
        // count as a repeat.
        if self.mode.as_deref() == Some("video")
            && self.playing
            && video.duration.is_finite()
            && video.duration > 0.0
            && video.current_time <= 0.05
            && self.position.is_some_and(|position| {
                position.time > video.current_time
                    && position.time + (now_ms - position.clock) / 1000.0 * position.rate
                        >= video.duration - 0.02
            })
        {
            self.repeats += 1;
        }
    }

    pub fn handle_event(&mut self, event: RepeatStatsEvent, video: VideoState, now_ms: f64) {
        if self.destroyed {
            return;
        }
        match event {
            RepeatStatsEvent::Playing => {
                self.waiting = false;
                self.start(video, now_ms);
            }
            RepeatStatsEvent::Waiting => {
                // A completed seek does not mean playback resumed after
                // buffering or native audio-focus suppression. Wait for the
                // playing event.
                self.waiting = true;
                self.stop(now_ms);
            }
            RepeatStatsEvent::Pause
            | RepeatStatsEvent::Ended
            | RepeatStatsEvent::Emptied
            | RepeatStatsEvent::Error => self.stop(now_ms),
            RepeatStatsEvent::Seeking => {
                self.count_native_repeat(video, now_ms);
                self.stop(now_ms);
            }
            RepeatStatsEvent::Seeked => {
                // Android reports automatic repeat discontinuities as
                // seeked only. An explicit seek already cleared position, so
                // it cannot count again here.
                self.count_native_repeat(video, now_ms);
                self.start(video, now_ms);
            }
            RepeatStatsEvent::TimeUpdate | RepeatStatsEvent::RateChange => self.tick(video, now_ms),
        }
    }

    /// `next_mode` is a stable range key, `"video"`, or `None` when disabled.
    pub fn set_mode(&mut self, next_mode: Option<&str>, video: VideoState, now_ms: f64) {
        self.account_time(now_ms);
        if let Some(next_mode) = next_mode {
            if self.session.as_deref() != Some(next_mode) {
                self.session = Some(next_mode.to_string());
                self.repeats = 0;
                self.milliseconds = 0.0;
            }
        }
        self.mode = next_mode.map(str::to_string);
        self.sample_position(video, now_ms);
        self.publish();
    }

    /// Called only when natural A-B playback reaches the repeat boundary.
    pub fn repeat(&mut self, now_ms: f64) {
        self.account_time(now_ms);
        if self.mode.is_some() {
            self.repeats += 1;
        }
        self.publish();
    }

    pub fn get_state(&mut self, now_ms: f64) -> RepeatStatsState {
        self.account_time(now_ms);
        RepeatStatsState {
            session: self.session.clone(),
            repeats: self.repeats as f64,
            milliseconds: self.milliseconds,
        }
    }

    pub fn restore(&mut self, state: Option<RepeatStatsState>, now_ms: f64) {
        let Some(state) = state else { return };
        let Some(session) = state.session else { return };

        self.session = Some(session);
        self.repeats = if state.repeats.fract() == 0.0
            && state.repeats >= 0.0
            && state.repeats <= 9_007_199_254_740_991.0
        {
            state.repeats as u64
        } else {
            0
        };
        self.milliseconds = if state.milliseconds.is_finite() && state.milliseconds >= 0.0 {
            state.milliseconds
        } else {
            0.0
        };
        self.last_clock = now_ms;
        self.publish();
    }

    pub fn reset(&mut self, now_ms: f64) {
        self.repeats = 0;
        self.milliseconds = 0.0;
        self.session = None;
        self.position = None;
        self.last_clock = now_ms;
        self.publish();
    }

    pub fn destroy(&mut self) {
        self.destroyed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        video: VideoState,
        tracker: RepeatStatsTracker,
        clock: f64,
    }

    fn setup() -> Setup {
        let video = VideoState {
            current_time: 0.0,
            duration: 30.0,
            playback_rate: 1.0,
            paused: true,
            seeking: false,
            ready_state: 4,
        };
        Setup {
            video,
            tracker: RepeatStatsTracker::new(video, 0.0),
            clock: 0.0,
        }
    }

    impl Setup {
        fn event(&mut self, name: RepeatStatsEvent, update: impl FnOnce(&mut VideoState)) {
            update(&mut self.video);
            self.tracker.handle_event(name, self.video, self.clock);
        }

        fn advance(&mut self, ms: f64) {
            self.clock += ms;
        }

        fn set_mode(&mut self, mode: Option<&str>) {
            self.tracker.set_mode(mode, self.video, self.clock);
        }

        fn stats(&self) -> RepeatStats {
            self.tracker.stats()
        }
    }

    fn stats(active: bool, repeats: u64, seconds: u64) -> RepeatStats {
        RepeatStats {
            active,
            repeats,
            seconds,
        }
    }

    #[test]
    fn counts_only_playing_time_excluding_pauses_buffering_seeking_and_disabled_looping() {
        let mut s = setup();
        s.set_mode(Some("video"));
        s.advance(5000.0);
        s.event(RepeatStatsEvent::Playing, |v| v.paused = false);
        s.advance(2000.0);
        s.event(RepeatStatsEvent::Pause, |v| v.paused = true);
        assert_eq!(s.stats().seconds, 2);
        s.advance(10000.0);
        s.event(RepeatStatsEvent::Playing, |v| v.paused = false);
        s.advance(1000.0);
        s.event(RepeatStatsEvent::Waiting, |v| v.ready_state = 2);
        s.advance(10000.0);
        s.event(RepeatStatsEvent::Playing, |v| v.ready_state = 4);
        s.advance(1000.0);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 20.0;
        });
        s.advance(10000.0);
        s.event(RepeatStatsEvent::TimeUpdate, |_| {});
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        s.advance(1000.0);
        s.set_mode(None);
        s.advance(10000.0);
        s.event(RepeatStatsEvent::TimeUpdate, |_| {});
        assert_eq!(s.stats(), stats(false, 0, 5));
        s.set_mode(Some("video"));
        assert_eq!(s.stats().seconds, 5);
    }

    #[test]
    fn playback_speed_changes_do_not_multiply_time_spent() {
        let mut s = setup();
        s.set_mode(Some("video"));
        s.event(RepeatStatsEvent::Playing, |v| v.paused = false);
        s.advance(1000.0);
        s.event(RepeatStatsEvent::RateChange, |v| {
            v.playback_rate = 2.0;
            v.current_time = 1.0;
        });
        s.advance(1000.0);
        s.event(RepeatStatsEvent::TimeUpdate, |v| v.current_time = 3.0);
        assert_eq!(s.stats().seconds, 2);
    }

    #[test]
    fn native_loop_seeking_counts_once_while_normal_seeks_and_seek_timeupdates_do_not() {
        let mut s = setup();
        s.set_mode(Some("video"));
        s.event(RepeatStatsEvent::Playing, |v| {
            v.paused = false;
            v.current_time = 29.8;
        });
        s.advance(100.0);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 0.0;
        });
        assert_eq!(
            s.stats().repeats,
            0,
            "seeking near the end is not a completed repeat"
        );
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 29.8;
        });
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        s.advance(200.0);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 0.0;
        });
        s.event(RepeatStatsEvent::TimeUpdate, |_| {});
        assert_eq!(s.stats().repeats, 1);
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        s.event(RepeatStatsEvent::TimeUpdate, |v| v.current_time = 0.01);
        assert_eq!(s.stats().repeats, 1);
    }

    #[test]
    fn android_automatic_loops_report_seeked_without_a_preceding_seeking_event() {
        let mut s = setup();
        s.set_mode(Some("video"));
        s.event(RepeatStatsEvent::Playing, |v| {
            v.paused = false;
            v.current_time = 29.8;
        });
        s.advance(200.0);
        s.event(RepeatStatsEvent::Seeked, |v| v.current_time = 0.0);
        s.event(RepeatStatsEvent::TimeUpdate, |_| {});
        assert_eq!(s.stats().repeats, 1);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 29.8;
        });
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 0.0;
        });
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        assert_eq!(s.stats().repeats, 1);
    }

    #[test]
    fn ab_repeats_retain_the_session_when_toggled_and_reset_for_a_different_range_or_video() {
        let mut s = setup();
        s.set_mode(Some("ab:5:10"));
        s.event(RepeatStatsEvent::Playing, |v| {
            v.paused = false;
            v.current_time = 5.0;
        });
        s.advance(5000.0);
        s.tracker.repeat(s.clock);
        s.event(RepeatStatsEvent::Seeking, |v| {
            v.seeking = true;
            v.current_time = 5.0;
        });
        s.event(RepeatStatsEvent::Seeked, |v| v.seeking = false);
        assert_eq!(s.stats(), stats(true, 1, 5));
        s.set_mode(None);
        s.advance(5000.0);
        s.set_mode(Some("ab:5:10"));
        assert_eq!(s.stats(), stats(true, 1, 5));
        s.set_mode(Some("ab:5:15"));
        assert_eq!(s.stats(), stats(true, 0, 0));
        s.tracker.repeat(s.clock);
        s.set_mode(Some("video"));
        assert_eq!(s.stats().repeats, 0);
        s.tracker.repeat(s.clock);
        s.tracker.reset(s.clock);
        assert_eq!(s.stats(), stats(true, 0, 0));
    }

    #[test]
    fn restores_a_repeat_session_in_a_replacement_tracker() {
        let mut first = setup();
        first.set_mode(Some("video"));
        first.event(RepeatStatsEvent::Playing, |v| v.paused = false);
        first.advance(2500.0);
        first.tracker.repeat(first.clock);

        let saved = first.tracker.get_state(first.clock);
        let mut replacement = setup();
        replacement.tracker.restore(Some(saved), replacement.clock);
        replacement.set_mode(Some("video"));
        assert_eq!(replacement.stats(), stats(true, 1, 2));

        replacement.set_mode(None);
        replacement.set_mode(Some("video"));
        assert_eq!(replacement.stats(), stats(true, 1, 2));
    }
}
