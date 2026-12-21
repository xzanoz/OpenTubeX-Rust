//! Port of `src/renderer/views/Watch/playbackRecovery.js`.
//! Tests mirror `tests/unit/playback-recovery.test.mjs`.

// timeupdate fires about four times a second, so a natural tick stays well
// under a second even at the fastest playback rate, while the smallest seek
// shortcut jumps 5s. Anything above this is a seek and must not count as played
// content, otherwise seeking around a broken stream would keep handing it fresh
// recovery attempts.
pub const MAX_PLAYBACK_TICK_SECONDS: f64 = 2.0;
// A SABR session can go stale more than once during a long video, so the
// refetch budget is per incident rather than per video: it refills once the
// refreshed stream has played this many seconds, and only bounds reload loops
// where the refreshed stream fails again before it ever settles.
pub const MAX_SABR_RELOADS: u32 = 3;
// Natural playback after which a reloaded or retried stream counts as healthy
// and may spend its budget again.
pub const RELOAD_SETTLE_SECONDS: f64 = 30.0;
// Natural playback after which a recovered stream no longer needs its notice.
pub const NOTICE_SETTLE_SECONDS: f64 = 10.0;
// The refill above deliberately has no time limit, so a video that breaks every
// time it has played just past the settle threshold could otherwise reload for
// ever. This is the hard stop for a whole video: once it is spent the format
// fallback runs and the video settles on something that plays.
pub const MAX_RELOADS_PER_VIDEO: u32 = 8;

/// A bounded number of recovery attempts. With `settle_seconds`, a stream that
/// plays that long after its last attempt has proven itself, and the attempts
/// refill. Without it, only `reset()` refills them, such as for the next video.
#[derive(Debug, Clone)]
pub struct RecoveryBudget {
    max_attempts: u32,
    settle_seconds: f64,
    attempts: u32,
    played_seconds: f64,
}

impl RecoveryBudget {
    pub fn new(max_attempts: u32, settle_seconds: Option<f64>) -> Self {
        Self {
            max_attempts,
            settle_seconds: settle_seconds.unwrap_or(f64::INFINITY),
            attempts: 0,
            played_seconds: 0.0,
        }
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Natural playback since the last attempt.
    pub fn played_seconds(&self) -> f64 {
        self.played_seconds
    }

    pub fn available(&self) -> bool {
        self.attempts < self.max_attempts
    }

    /// Whether an attempt was left, which this call spends.
    pub fn try_consume(&mut self) -> bool {
        if self.attempts >= self.max_attempts {
            return false;
        }
        self.attempts += 1;
        self.played_seconds = 0.0;
        true
    }

    /// Counts natural playback towards settling a spent budget.
    /// Returns whether the budget settled and refilled.
    pub fn on_playback_tick(&mut self, seconds: f64) -> bool {
        if self.attempts == 0 {
            return false;
        }
        self.played_seconds += seconds;
        if self.played_seconds < self.settle_seconds {
            return false;
        }
        self.reset();
        true
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
        self.played_seconds = 0.0;
    }
}

/// The recovery budgets of the Watch page's player, which bound how often each
/// way of recovering from a stream failure may run for the current video.
#[derive(Debug)]
pub struct PlaybackRecovery {
    // Reloads of the SABR session after a stream failure or SABR's own reload request
    pub sabr_reload: RecoveryBudget,
    pub sabr_reload_per_video: RecoveryBudget,
    // One more reload after YouTube withheld media pending attestation; an
    // unattested session only gets media up to the same point in the video
    pub withheld_sabr_reload: RecoveryBudget,
    // Player reloads of a non-SABR built-in stream with its current streams
    pub player_reload: RecoveryBudget,
    pub player_reload_per_video: RecoveryBudget,
    // In-place retries once the stream's server answers again
    pub network_retry: RecoveryBudget,
    // Reloads with fresh streaming data: the page, or the yt-dlp streams
    pub stream_error_reload: RecoveryBudget,
    pub android_http_retry: RecoveryBudget,
    pub vision_os_refusal_refresh: RecoveryBudget,
    pub engine_fallback: RecoveryBudget,
    pub ip_block_recovery: RecoveryBudget,
    // Several recovery paths can apply the same yt-dlp source to one video
    pub rate_limit_notice: RecoveryBudget,
    // Keeps the stream recovery notice until the recovered stream plays on
    pub notice: RecoveryBudget,
    /// Where the SABR stream played at its last time update since a reload.
    sabr_reload_position: Option<f64>,
    playback_progressed: bool,
}

impl Default for PlaybackRecovery {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackRecovery {
    pub fn new() -> Self {
        Self {
            sabr_reload: RecoveryBudget::new(MAX_SABR_RELOADS, Some(RELOAD_SETTLE_SECONDS)),
            sabr_reload_per_video: RecoveryBudget::new(MAX_RELOADS_PER_VIDEO, None),
            withheld_sabr_reload: RecoveryBudget::new(1, None),
            player_reload: RecoveryBudget::new(1, Some(RELOAD_SETTLE_SECONDS)),
            player_reload_per_video: RecoveryBudget::new(MAX_RELOADS_PER_VIDEO, None),
            network_retry: RecoveryBudget::new(1, Some(RELOAD_SETTLE_SECONDS)),
            stream_error_reload: RecoveryBudget::new(1, None),
            android_http_retry: RecoveryBudget::new(1, None),
            vision_os_refusal_refresh: RecoveryBudget::new(1, None),
            engine_fallback: RecoveryBudget::new(1, None),
            ip_block_recovery: RecoveryBudget::new(1, None),
            rate_limit_notice: RecoveryBudget::new(1, None),
            notice: RecoveryBudget::new(1, Some(NOTICE_SETTLE_SECONDS)),
            sabr_reload_position: None,
            playback_progressed: false,
        }
    }

    fn budgets_mut(&mut self) -> [&mut RecoveryBudget; 13] {
        [
            &mut self.sabr_reload,
            &mut self.sabr_reload_per_video,
            &mut self.withheld_sabr_reload,
            &mut self.player_reload,
            &mut self.player_reload_per_video,
            &mut self.network_retry,
            &mut self.stream_error_reload,
            &mut self.android_http_retry,
            &mut self.vision_os_refusal_refresh,
            &mut self.engine_fallback,
            &mut self.ip_block_recovery,
            &mut self.rate_limit_notice,
            &mut self.notice,
        ]
    }

    /// Whether the current video has played naturally, so a recovery interrupts playback.
    pub fn playback_progressed(&self) -> bool {
        self.playback_progressed
    }

    pub fn can_reload_sabr(&self) -> bool {
        self.sabr_reload.available() && self.sabr_reload_per_video.available()
    }

    /// Spends a SABR reload, counting the reloaded stream's playback from `position`.
    pub fn try_consume_sabr_reload(&mut self, position: f64) -> bool {
        if !try_consume_both(&mut self.sabr_reload, &mut self.sabr_reload_per_video) {
            return false;
        }
        self.sabr_reload_position = Some(position);
        true
    }

    pub fn try_consume_player_reload(&mut self) -> bool {
        try_consume_both(&mut self.player_reload, &mut self.player_reload_per_video)
    }

    /// Restarts the notice's settle time for a newly shown notice.
    pub fn show_notice(&mut self) {
        self.notice.reset();
        self.notice.try_consume();
    }

    /// Counts the SABR stream's playback since its last reload. Unlike the
    /// other budgets, it measures from the reload position, which every time
    /// update moves, so a jump larger than a tick does not count either.
    /// `natural` is whether the update is natural playback, not a seek or a
    /// paused player's. Returns whether the SABR reload budget settled.
    pub fn on_time_update(&mut self, current_seconds: f64, natural: bool) -> bool {
        let Some(position) = self.sabr_reload_position else {
            return false;
        };
        let elapsed = current_seconds - position;
        self.sabr_reload_position = Some(current_seconds);
        if !(natural
            && elapsed > 0.0
            && elapsed <= MAX_PLAYBACK_TICK_SECONDS
            && self.sabr_reload.on_playback_tick(elapsed))
        {
            return false;
        }
        self.sabr_reload_position = None;
        true
    }

    /// Counts a tick of natural playback, which is neither a seek nor paused.
    /// `player_reload_may_settle` is whether the reloaded player's own streams
    /// play, rather than an outgoing player's, and `notice_shown` whether the
    /// notice is still shown. Returns whether the notice settled.
    pub fn on_natural_playback(
        &mut self,
        seconds: f64,
        player_reload_may_settle: bool,
        notice_shown: bool,
    ) -> bool {
        self.playback_progressed = true;
        self.network_retry.on_playback_tick(seconds);
        if player_reload_may_settle {
            self.player_reload.on_playback_tick(seconds);
        }
        notice_shown && self.notice.on_playback_tick(seconds)
    }

    pub fn reset_for_video(&mut self) {
        for budget in self.budgets_mut() {
            budget.reset();
        }
        self.sabr_reload_position = None;
        self.playback_progressed = false;
    }
}

fn try_consume_both(incident: &mut RecoveryBudget, per_video: &mut RecoveryBudget) -> bool {
    if !incident.available() || !per_video.available() {
        return false;
    }
    incident.try_consume();
    per_video.try_consume();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays `seconds` in natural time updates of a quarter second.
    fn play(
        recovery: &mut PlaybackRecovery,
        seconds: f64,
        player_reload_may_settle: bool,
        notice_shown: bool,
    ) -> bool {
        let mut notice_settled = false;
        let mut played = 0.0;
        while played < seconds {
            notice_settled |=
                recovery.on_natural_playback(0.25, player_reload_may_settle, notice_shown);
            played += 0.25;
        }
        notice_settled
    }

    #[test]
    fn a_recovery_budget_refills_only_after_its_stream_settles() {
        let mut budget = RecoveryBudget::new(2, Some(30.0));
        // Playback before any attempt must not count towards the next one settling
        assert!(!budget.on_playback_tick(29.0));
        assert_eq!(
            [
                budget.try_consume(),
                budget.try_consume(),
                budget.try_consume()
            ],
            [true, true, false]
        );

        assert!(!budget.on_playback_tick(29.0));
        assert!(!budget.available());
        assert!(budget.on_playback_tick(1.0));
        assert_eq!((budget.attempts(), budget.available()), (0, true));

        // A new attempt restarts the settle time
        budget.try_consume();
        budget.on_playback_tick(20.0);
        budget.try_consume();
        assert!(!budget.on_playback_tick(20.0));

        budget.reset();
        assert_eq!((budget.attempts(), budget.played_seconds()), (0, 0.0));
    }

    #[test]
    fn a_recovery_budget_without_a_settle_time_stays_spent_until_it_is_reset() {
        let mut budget = RecoveryBudget::new(1, None);
        assert!(budget.try_consume());
        assert!(!budget.on_playback_tick(1_000_000.0));
        assert!(!budget.try_consume());
        budget.reset();
        assert!(budget.try_consume());
    }

    #[test]
    fn sabr_reloads_settle_from_the_reload_position_and_ignore_seeks() {
        let mut recovery = PlaybackRecovery::new();
        for _ in 0..MAX_SABR_RELOADS {
            assert!(recovery.try_consume_sabr_reload(60.0));
        }
        assert!(!recovery.can_reload_sabr());

        let mut position = 60.0;
        let mut settled = false;
        fn advance(
            recovery: &mut PlaybackRecovery,
            position: &mut f64,
            settled: &mut bool,
            seconds: f64,
        ) {
            *position += seconds;
            *settled |= recovery.on_time_update(*position, true);
        }
        advance(&mut recovery, &mut position, &mut settled, -30.0);
        advance(&mut recovery, &mut position, &mut settled, 10.0);
        let mut played = 0.0;
        while played < RELOAD_SETTLE_SECONDS - 0.25 {
            advance(&mut recovery, &mut position, &mut settled, 0.25);
            played += 0.25;
        }
        assert!(!settled, "seeks must not count as played content");
        advance(&mut recovery, &mut position, &mut settled, 0.25);
        assert!(settled);
        assert!(recovery.can_reload_sabr());
        // A settled budget stops counting until the next reload
        assert!(!recovery.on_time_update(position + 0.25, true));
    }

    #[test]
    fn paused_and_seek_time_updates_do_not_settle_sabr_reloads_but_move_their_position() {
        let mut recovery = PlaybackRecovery::new();
        recovery.try_consume_sabr_reload(0.0);
        // Seeking forward a second at a time while paused, as the seek shortcuts can
        let mut position = 0.0;
        while position < RELOAD_SETTLE_SECONDS * 2.0 {
            assert!(!recovery.on_time_update(position + 1.0, false));
            position += 1.0;
        }
        assert_eq!(recovery.sabr_reload.played_seconds(), 0.0);
        // The next natural tick measures from where the seeks left the stream
        recovery.on_time_update(position + 0.25, true);
        assert_eq!(recovery.sabr_reload.played_seconds(), 0.25);
    }

    #[test]
    fn the_per_video_caps_stop_reloads_that_keep_failing_just_after_they_settle() {
        let mut recovery = PlaybackRecovery::new();
        for _ in 0..MAX_RELOADS_PER_VIDEO {
            assert!(recovery.try_consume_sabr_reload(0.0));
            assert!(recovery.try_consume_player_reload());
            let mut position = 0.25;
            while position <= RELOAD_SETTLE_SECONDS {
                recovery.on_time_update(position, true);
                position += 0.25;
            }
            play(&mut recovery, RELOAD_SETTLE_SECONDS, true, false);
        }
        assert!(recovery.sabr_reload.available());
        assert!(recovery.player_reload.available());
        assert!(!recovery.try_consume_sabr_reload(0.0));
        assert!(!recovery.try_consume_player_reload());
    }

    #[test]
    fn natural_playback_settles_the_player_reload_only_on_its_own_streams_and_the_notice_only_while_shown(
    ) {
        let mut recovery = PlaybackRecovery::new();
        recovery.try_consume_player_reload();
        recovery.network_retry.try_consume();
        recovery.show_notice();
        play(&mut recovery, RELOAD_SETTLE_SECONDS, false, false);
        assert_eq!(
            (
                recovery.player_reload.available(),
                recovery.network_retry.available(),
                recovery.notice.played_seconds()
            ),
            (false, true, 0.0)
        );
        assert!(!play(
            &mut recovery,
            NOTICE_SETTLE_SECONDS - 0.25,
            true,
            true
        ));
        assert!(play(&mut recovery, 0.25, true, true));
    }

    #[test]
    fn a_new_video_gets_every_recovery_budget_back() {
        let mut recovery = PlaybackRecovery::new();
        recovery.try_consume_sabr_reload(10.0);
        recovery.try_consume_player_reload();
        recovery.withheld_sabr_reload.try_consume();
        recovery.network_retry.try_consume();
        recovery.stream_error_reload.try_consume();
        recovery.android_http_retry.try_consume();
        recovery.vision_os_refusal_refresh.try_consume();
        recovery.engine_fallback.try_consume();
        recovery.ip_block_recovery.try_consume();
        recovery.rate_limit_notice.try_consume();
        recovery.notice.try_consume();
        play(&mut recovery, 1.0, false, false);
        assert!(recovery.playback_progressed());

        recovery.reset_for_video();
        let attempts: Vec<u32> = recovery
            .budgets_mut()
            .iter()
            .map(|budget| budget.attempts())
            .collect();
        assert_eq!(attempts.len(), 13);
        assert!(attempts.iter().all(|attempts| *attempts == 0));
        assert!(!recovery.playback_progressed());
    }
}
