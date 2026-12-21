//! Port of `src/renderer/components/WatchVideoLiveChat/liveChatReplay.js`.
//! The unit tests below mirror `tests/unit/live-chat-replay.test.mjs`.
//! The async coalescing poller becomes a small state machine: the caller
//! runs the poll itself between [`CoalescingPoller::request`] and
//! [`CoalescingPoller::finish`], which preserves the one-at-a-time and
//! re-run-if-requested behavior without an async runtime.

/// How far ahead of the player replay messages are fetched, in milliseconds.
pub const REPLAY_PREFETCH_MS: f64 = 20_000.0;

/// The player position a replay action belongs to, in milliseconds.
/// `None` is JavaScript's `undefined`; unusable offsets fall back to 0.
pub fn parse_replay_offset_ms(video_offset_time_msec: Option<&str>) -> f64 {
    // Number.parseInt: leading whitespace, optional sign, then digits.
    let text = video_offset_time_msec.unwrap_or("").trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits.chars().take_while(|c| c.is_ascii_digit()).collect();
    let offset = sign * digits.parse::<f64>().unwrap_or(f64::NAN);
    if offset.is_finite() && offset > 0.0 {
        offset
    } else {
        0.0
    }
}

/// Removes the buffered messages the player has reached from `pending`
/// (oldest first) and returns them, oldest first.
pub fn take_due_replay_comments<T>(
    pending: &mut Vec<T>,
    current_seconds: f64,
    offset_ms: impl Fn(&T) -> f64,
) -> Vec<T> {
    let current_offset_ms = current_seconds * 1000.0;
    let due = pending
        .iter()
        .take_while(|item| offset_ms(item) <= current_offset_ms)
        .count();
    pending.drain(..due).collect()
}

/// Whether the replay has not been fetched far enough ahead of the player.
pub fn should_prefetch_replay(fetched_until_ms: f64, current_seconds: f64) -> bool {
    fetched_until_ms < current_seconds * 1000.0 + REPLAY_PREFETCH_MS
}

/// One poll at a time; a request made while one is running re-runs it
/// afterwards instead of being dropped.
#[derive(Debug, Default)]
pub struct CoalescingPoller {
    in_flight: bool,
    pending: bool,
}

impl CoalescingPoller {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks for a poll. Returns `true` when the caller should run it now;
    /// `false` when one is already in flight and this request was queued
    /// as a re-run.
    pub fn request(&mut self) -> bool {
        if self.in_flight {
            self.pending = true;
            return false;
        }
        self.in_flight = true;
        true
    }

    /// Marks the running poll finished (successfully or not, so a failing
    /// poll does not wedge the poller). Returns `true` when a queued
    /// request means the caller should run the poll again immediately;
    /// the poller is then in flight again.
    pub fn finish(&mut self) -> bool {
        self.in_flight = false;
        if self.pending {
            self.pending = false;
            self.in_flight = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_the_start_of_the_video_for_unusable_replay_offsets() {
        assert_eq!(parse_replay_offset_ms(None), 0.0);
        assert_eq!(parse_replay_offset_ms(Some("")), 0.0);
        assert_eq!(parse_replay_offset_ms(Some("not a number")), 0.0);
        // Messages sent before the stream went live carry a negative offset.
        assert_eq!(parse_replay_offset_ms(Some("-4000")), 0.0);
    }

    #[test]
    fn shows_only_the_buffered_messages_the_player_has_reached() {
        let mut pending = vec![(1000.0, "a"), (2000.0, "b"), (9000.0, "c")];
        let offset = |item: &(f64, &str)| item.0;
        assert_eq!(
            take_due_replay_comments(&mut pending, 2.0, offset),
            [(1000.0, "a"), (2000.0, "b")]
        );
        assert_eq!(pending, [(9000.0, "c")]);
        assert!(take_due_replay_comments(&mut pending, 2.0, offset).is_empty());
        assert_eq!(pending, [(9000.0, "c")]);
        assert_eq!(
            take_due_replay_comments(&mut pending, 30.0, offset),
            [(9000.0, "c")]
        );
        assert!(pending.is_empty());
        assert!(take_due_replay_comments(&mut pending, 30.0, offset).is_empty());
    }

    #[test]
    fn keeps_fetching_while_the_replay_does_not_reach_far_enough_ahead() {
        assert!(should_prefetch_replay(0.0, 0.0));
        assert!(should_prefetch_replay(19_000.0, 0.0));
        assert!(!should_prefetch_replay(20_000.0, 0.0));
        // A quiet stretch leaves nothing pending, but the replay has still
        // been fetched past the player, so it must not be refetched.
        assert!(!should_prefetch_replay(3_600_000.0, 3000.0));
        // Seeking ahead of everything fetched so far has to refill.
        assert!(should_prefetch_replay(60_000.0, 3000.0));
    }

    #[test]
    fn runs_one_poll_at_a_time_and_collapses_queued_requests() {
        let mut poller = CoalescingPoller::new();
        let mut calls = 0;
        // Three requests while the first poll runs.
        assert!(poller.request());
        calls += 1;
        assert!(!poller.request());
        assert!(!poller.request());
        // The two queued requests collapse into one re-run.
        assert!(poller.finish());
        calls += 1;
        assert!(!poller.finish());
        assert_eq!(calls, 2);
    }

    #[test]
    fn re_runs_a_poll_requested_while_one_was_in_flight() {
        let mut poller = CoalescingPoller::new();
        let mut positions = Vec::new();
        let mut current_position = 0;
        assert!(poller.request());
        let first_position = current_position;
        // Seek while that first poll is still in flight.
        current_position = 3600;
        assert!(!poller.request());
        positions.push(first_position);
        assert!(poller.finish());
        positions.push(current_position);
        assert!(!poller.finish());
        assert_eq!(positions, [0, 3600]);
    }

    #[test]
    fn a_failing_poll_does_not_wedge_the_poller() {
        let mut poller = CoalescingPoller::new();
        let mut calls = 0;
        for _ in 0..2 {
            assert!(poller.request());
            calls += 1;
            // The poll throws; finish still releases the in-flight flag.
            assert!(!poller.finish());
        }
        assert_eq!(calls, 2);
    }
}
