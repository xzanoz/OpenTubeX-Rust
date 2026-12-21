//! Playback startup holds and the hidden-tab startup turn, ported from
//! `src/renderer/helpers/playbackStartup.js`. The unit tests below mirror
//! `tests/unit/playback-startup.test.mjs`.
//!
//! Starting a video needs the renderer thread, which a large subscription
//! refresh keeps busy parsing and storing feeds. Refreshes wait between
//! channels while a player loads its first media. A load that never
//! settles releases its hold after [`MAX_HOLD_MS`], so it cannot stop the
//! refresh. Hidden tabs share the renderer and network with the shown one;
//! starting several of their videos at once delays the one the user
//! switches to, so they start one at a time.
//!
//! There are no promises or timers here: the state is an explicit value,
//! the caller passes the current time in milliseconds, polls
//! [`PlaybackStartup::wait_for_playback_startup`] and the turn queue after
//! each change, and calls [`PlaybackStartup::advance_to`] as time passes
//! (which fires hold expiries, the turn timeout, and the handoff check the
//! original schedules with `setTimeout`).

/// A hold or turn that never settles is released after this long.
pub const MAX_HOLD_MS: i64 = 15_000;

#[derive(Debug, Clone)]
struct Hold {
    id: u64,
    owner: Option<String>,
    expires_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnOutcome {
    /// The caller may start now (including keeping a turn it already has).
    Granted,
    /// Another hidden tab is starting; the caller waits in the queue.
    Queued,
    /// The caller's signal was already aborted.
    Aborted,
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackStartup {
    holds: Vec<Hold>,
    next_hold_id: u64,
    turn_owner: Option<String>,
    turn_expires_at: Option<i64>,
    turn_queue: Vec<String>,
    /// The handoff check scheduled for after the current tick, with the
    /// sequence number that keeps it from firing inside the same
    /// `advance_to` that scheduled it, before the granted tab's hold lands.
    handoff_check: Option<(String, i64, u64)>,
    sequence: u64,
}

impl PlaybackStartup {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pauses subscription refreshes between channels until
    /// [`PlaybackStartup::release`] is called with the returned ID, or
    /// until the hold expires. `owner` is the tab whose video is starting.
    pub fn hold_for_playback_startup(&mut self, owner: Option<&str>, now: i64) -> u64 {
        self.next_hold_id += 1;
        let id = self.next_hold_id;
        self.holds.push(Hold {
            id,
            owner: owner.map(str::to_string),
            expires_at: now + MAX_HOLD_MS,
        });
        id
    }

    pub fn release(&mut self, hold_id: u64, now: i64) {
        let Some(at) = self.holds.iter().position(|hold| hold.id == hold_id) else {
            return;
        };
        let hold = self.holds.remove(at);
        if hold.owner.is_some() && hold.owner == self.turn_owner {
            self.check_turn_after_handoff(now);
        }
    }

    /// Whether a refresh may proceed: no player is loading its first media,
    /// or its signal aborted. The Watch page hands its hold to the player
    /// in the same tick it releases it, so the caller checks again after
    /// waking up, which polling this after each change does.
    pub fn wait_for_playback_startup(&self, aborted: bool) -> bool {
        self.holds.is_empty() || aborted
    }

    pub fn turn_owner(&self) -> Option<&str> {
        self.turn_owner.as_deref()
    }

    pub fn is_queued_for_turn(&self, owner: &str) -> bool {
        self.turn_queue.iter().any(|queued| queued == owner)
    }

    /// Waits until no other hidden tab is starting its video. The turn
    /// passes on once the owner's startup holds are released, or after the
    /// hold timeout. `aborted` stops waiting, e.g. once the tab is shown.
    pub fn wait_for_background_playback_turn(
        &mut self,
        owner: &str,
        aborted: bool,
        now: i64,
    ) -> TurnOutcome {
        if aborted {
            return TurnOutcome::Aborted;
        }
        // A replacement load keeps the current turn, so it cannot extend it.
        if self.turn_owner.as_deref() == Some(owner) {
            return TurnOutcome::Granted;
        }
        if self.turn_owner.is_none() {
            self.take_turn(owner, now);
            return TurnOutcome::Granted;
        }
        self.turn_queue.push(owner.to_string());
        TurnOutcome::Queued
    }

    /// The queued tab's signal aborted: it leaves the queue and its wait
    /// resolves.
    pub fn cancel_background_playback_turn(&mut self, owner: &str) {
        if let Some(at) = self.turn_queue.iter().position(|queued| queued == owner) {
            self.turn_queue.remove(at);
        }
    }

    fn take_turn(&mut self, owner: &str, now: i64) {
        self.turn_owner = Some(owner.to_string());
        self.turn_expires_at = Some(now + MAX_HOLD_MS);
        // A load that ends before it holds, e.g. a replaced one, must not
        // keep the turn.
        self.check_turn_after_handoff(now);
    }

    fn check_turn_after_handoff(&mut self, now: i64) {
        // The Watch page hands its hold to the player in the same tick it
        // releases it, so the check runs after that tick.
        if let Some(owner) = &self.turn_owner {
            self.sequence += 1;
            self.handoff_check = Some((owner.clone(), now, self.sequence));
        }
    }

    fn pass_turn(&mut self, now: i64) {
        self.turn_owner = None;
        self.turn_expires_at = None;
        if !self.turn_queue.is_empty() {
            let next = self.turn_queue.remove(0);
            self.take_turn(&next, now);
        }
    }

    /// Fires every timer due by `now`, earliest first: hold expiries, the
    /// turn timeout, and a handoff check scheduled before this call.
    pub fn advance_to(&mut self, now: i64) {
        let scheduled_before = self.sequence;
        loop {
            // (due time, kind order) with the turn timeout before hold
            // expiries at the same instant, as its timer was set first.
            let mut next: Option<(i64, u8)> = None;
            if let Some(expires) = self.turn_expires_at.filter(|at| *at <= now) {
                next = Some((expires, 0));
            }
            for hold in &self.holds {
                if hold.expires_at <= now
                    && next.is_none_or(|(at, kind)| (hold.expires_at, 1) < (at, kind))
                {
                    next = Some((hold.expires_at, 1));
                }
            }
            if let Some((_, due, sequence)) = &self.handoff_check {
                if *due <= now
                    && *sequence <= scheduled_before
                    && next.is_none_or(|(at, kind)| (*due, 2) < (at, kind))
                {
                    next = Some((*due, 2));
                }
            }
            let Some((at, kind)) = next else { return };
            match kind {
                0 => self.pass_turn(at),
                1 => {
                    let expired: Vec<u64> = self
                        .holds
                        .iter()
                        .filter(|hold| hold.expires_at == at)
                        .map(|hold| hold.id)
                        .collect();
                    for id in expired {
                        self.release(id, at);
                    }
                }
                _ => {
                    let (owner, _, _) = self.handoff_check.take().unwrap();
                    if self.turn_owner.as_deref() == Some(owner.as_str())
                        && !self
                            .holds
                            .iter()
                            .any(|hold| hold.owner.as_deref() == Some(owner.as_str()))
                    {
                        self.pass_turn(at);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hidden Watch page, which holds once it starts loading.
    struct HiddenTab {
        owner: &'static str,
        started: bool,
        release: Option<u64>,
    }

    impl HiddenTab {
        fn start(startup: &mut PlaybackStartup, owner: &'static str, now: i64) -> Self {
            let mut tab = Self {
                owner,
                started: false,
                release: None,
            };
            if startup.wait_for_background_playback_turn(owner, false, now) == TurnOutcome::Granted
            {
                tab.grant(startup, now);
            }
            tab
        }

        fn grant(&mut self, startup: &mut PlaybackStartup, now: i64) {
            self.started = true;
            self.release = Some(startup.hold_for_playback_startup(Some(self.owner), now));
        }

        /// The turn reached this tab while it queued.
        fn poll(&mut self, startup: &mut PlaybackStartup, now: i64) {
            if !self.started
                && !startup.is_queued_for_turn(self.owner)
                && startup.turn_owner() == Some(self.owner)
            {
                self.grant(startup, now);
            }
        }

        fn release(&mut self, startup: &mut PlaybackStartup, now: i64) {
            if let Some(id) = self.release.take() {
                startup.release(id, now);
            }
        }
    }

    /// The turn passes on after the tick in which the Watch page hands its
    /// hold to the player.
    fn after_handoff(startup: &mut PlaybackStartup, now: i64) -> i64 {
        startup.advance_to(now + 5);
        now + 5
    }

    #[test]
    fn refreshes_wait_until_every_starting_player_releases_its_hold() {
        let mut startup = PlaybackStartup::new();
        let release_first = startup.hold_for_playback_startup(None, 0);
        let release_second = startup.hold_for_playback_startup(None, 0);
        assert!(!startup.wait_for_playback_startup(false));

        startup.release(release_first, 0);
        assert!(!startup.wait_for_playback_startup(false));
        // The Watch page hands its hold to the mounting player in the same
        // tick.
        startup.release(release_second, 0);
        let release_player = startup.hold_for_playback_startup(None, 0);
        assert!(!startup.wait_for_playback_startup(false));
        startup.release(release_player, 0);
        assert!(startup.wait_for_playback_startup(false));

        // A cancelled refresh doesn't wait for a player.
        let release_third = startup.hold_for_playback_startup(None, 0);
        assert!(startup.wait_for_playback_startup(true));
        startup.release(release_third, 0);
    }

    #[test]
    fn a_player_load_that_never_settles_stops_holding_refreshes() {
        let mut startup = PlaybackStartup::new();
        startup.hold_for_playback_startup(None, 0);
        startup.advance_to(14_999);
        assert!(!startup.wait_for_playback_startup(false));
        startup.advance_to(15_000);
        assert!(startup.wait_for_playback_startup(false));
    }

    #[test]
    fn hidden_tabs_start_their_videos_one_at_a_time() {
        let mut startup = PlaybackStartup::new();
        let mut now = 0;
        let mut first = HiddenTab::start(&mut startup, "first", now);
        let mut second = HiddenTab::start(&mut startup, "second", now);
        let mut third = HiddenTab::start(&mut startup, "third", now);
        assert!(first.started);

        // The Watch page hands its hold to the mounting player in the same
        // tick.
        first.release(&mut startup, now);
        let release_player = startup.hold_for_playback_startup(Some("first"), now);
        now = after_handoff(&mut startup, now);
        third.poll(&mut startup, now);
        assert!(!third.started);

        // A tab the user switches to stops waiting and leaves the queue.
        startup.cancel_background_playback_turn("second");
        second.started = true;
        assert!(second.started);
        third.poll(&mut startup, now);
        assert!(!third.started);

        startup.release(release_player, now);
        now = after_handoff(&mut startup, now);
        third.poll(&mut startup, now);
        assert!(third.started);
        third.release(&mut startup, now);
        after_handoff(&mut startup, now);
    }

    #[test]
    fn a_hidden_tab_that_doesnt_start_loading_passes_its_turn_on() {
        let mut startup = PlaybackStartup::new();
        assert_eq!(
            startup.wait_for_background_playback_turn("replaced", false, 0),
            TurnOutcome::Granted
        );
        let mut next = HiddenTab::start(&mut startup, "next", 0);
        let now = after_handoff(&mut startup, 0);
        next.poll(&mut startup, now);
        assert!(next.started);
        next.release(&mut startup, now);
        after_handoff(&mut startup, now);
    }

    #[test]
    fn a_hidden_tab_whose_video_never_settles_stops_holding_the_turn() {
        let mut startup = PlaybackStartup::new();
        let mut slow = HiddenTab::start(&mut startup, "slow", 0);
        assert!(slow.started);
        startup.advance_to(0);
        let mut next = HiddenTab::start(&mut startup, "next", 0);

        // Replacing the video doesn't restart the turn.
        startup.advance_to(10_000);
        let mut replacement = HiddenTab::start(&mut startup, "slow", 10_000);
        assert!(replacement.started);

        startup.advance_to(14_999);
        next.poll(&mut startup, 14_999);
        assert!(!next.started);
        startup.advance_to(15_000);
        next.poll(&mut startup, 15_000);
        assert!(next.started);
        replacement.release(&mut startup, 15_000);
        next.release(&mut startup, 15_000);
        startup.advance_to(15_000);
        let _ = &mut slow;
    }
}
