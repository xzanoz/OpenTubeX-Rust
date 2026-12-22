//! Reporting each watched minute of a Twitch livestream, ported from
//! `createTwitchWatchTimeReporter` in
//! `src/renderer/helpers/twitchWatchTime.js`. There is no JavaScript unit
//! test; the tests cover the source branches.
//!
//! The caller supplies the clock, whether channel points are earned, the
//! playing channel's login and the account id, and performs the report
//! (broadcast lookup, minute-watched send, points claim) when `track`
//! returns one. [`LastReports`] is the JS module-level map shared by every
//! reporter, so tabs playing the same stream report each minute once.

pub const MINUTE_MS: i64 = 60_000;
// Time updates further apart than this mean stalled playback or a suspended
// timer, not watching.
pub const MAX_TICK_GAP_MS: i64 = 5_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastReports {
    entries: Vec<(String, i64)>,
}

impl LastReports {
    fn get(&self, watched: &str) -> Option<i64> {
        self.entries
            .iter()
            .find(|(key, _)| key == watched)
            .map(|(_, time)| *time)
    }

    fn set(&mut self, watched: &str, time: i64) {
        match self.entries.iter_mut().find(|(key, _)| key == watched) {
            Some((_, existing)) => *existing = time,
            None => self.entries.push((watched.to_string(), time)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinuteReport {
    pub login: String,
    pub account_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TwitchWatchTimeReporter {
    last_tick: Option<i64>,
    /// The account and channel the watched time is for.
    watched: String,
    watched_ms: i64,
}

impl TwitchWatchTimeReporter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Call on every playback time update. Returns the minute to report,
    /// if one completed and no reporter already reported it.
    pub fn track(
        &mut self,
        last_reports: &mut LastReports,
        earn_channel_points: bool,
        login: Option<&str>,
        account_id: Option<&str>,
        now_ms: i64,
    ) -> Option<MinuteReport> {
        let login = if earn_channel_points { login } else { None };
        let (login, account_id) = match (login, account_id) {
            (Some(login), Some(account_id)) if !login.is_empty() => (login, account_id),
            _ => {
                self.last_tick = None;
                return None;
            }
        };
        let watched = format!("{account_id} {login}");
        if watched != self.watched {
            self.watched = watched;
            self.watched_ms = 0;
            self.last_tick = None;
        }
        let elapsed = self.last_tick.map_or(0, |last| now_ms - last);
        if elapsed > 0 && elapsed <= MAX_TICK_GAP_MS {
            self.watched_ms += elapsed;
        }
        self.last_tick = Some(now_ms);
        if self.watched_ms < MINUTE_MS {
            return None;
        }
        self.watched_ms -= MINUTE_MS;
        if let Some(reported) = last_reports.get(&self.watched) {
            if now_ms - reported < MINUTE_MS - MAX_TICK_GAP_MS {
                return None;
            }
        }
        last_reports.set(&self.watched, now_ms);
        Some(MinuteReport {
            login: login.to_string(),
            account_id: account_id.to_string(),
        })
    }

    /// Call when playback stalls, so the time until it resumes doesn't count.
    pub fn reset(&mut self) {
        self.last_tick = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(
        reporter: &mut TwitchWatchTimeReporter,
        reports: &mut LastReports,
        now_ms: i64,
    ) -> Option<MinuteReport> {
        reporter.track(reports, true, Some("channel"), Some("42"), now_ms)
    }

    #[test]
    fn a_minute_of_ticks_reports_once() {
        let mut reporter = TwitchWatchTimeReporter::new();
        let mut reports = LastReports::default();
        // Twelve 5-second gaps make the first minute.
        for step in 0..12 {
            assert_eq!(tick(&mut reporter, &mut reports, step * 5_000), None);
        }
        assert_eq!(
            tick(&mut reporter, &mut reports, 60_000),
            Some(MinuteReport {
                login: "channel".to_string(),
                account_id: "42".to_string(),
            })
        );
        // The next minute needs another twelve gaps.
        for step in 13..24 {
            assert_eq!(tick(&mut reporter, &mut reports, step * 5_000), None);
        }
        assert!(tick(&mut reporter, &mut reports, 120_000).is_some());
    }

    #[test]
    fn stalls_and_long_gaps_do_not_count() {
        let mut reporter = TwitchWatchTimeReporter::new();
        let mut reports = LastReports::default();
        assert_eq!(tick(&mut reporter, &mut reports, 0), None);
        // A gap over the maximum is not watching time.
        assert_eq!(tick(&mut reporter, &mut reports, 30_000), None);
        reporter.reset();
        // After a reset the next tick starts a new stretch.
        assert_eq!(tick(&mut reporter, &mut reports, 35_000), None);
        for step in 1..12 {
            assert_eq!(
                tick(&mut reporter, &mut reports, 35_000 + step * 5_000),
                None
            );
        }
        assert!(tick(&mut reporter, &mut reports, 95_000).is_some());
    }

    #[test]
    fn two_reporters_of_the_same_stream_report_each_minute_once() {
        let mut first = TwitchWatchTimeReporter::new();
        let mut second = TwitchWatchTimeReporter::new();
        let mut reports = LastReports::default();
        for step in 0..=12 {
            let now = step * 5_000;
            let a = tick(&mut first, &mut reports, now);
            let b = tick(&mut second, &mut reports, now);
            if step < 12 {
                assert_eq!((a, b), (None, None));
            } else {
                assert!(a.is_some());
                assert_eq!(b, None);
            }
        }
    }

    #[test]
    fn switching_account_or_channel_restarts_the_minute() {
        let mut reporter = TwitchWatchTimeReporter::new();
        let mut reports = LastReports::default();
        for step in 0..12 {
            assert_eq!(tick(&mut reporter, &mut reports, step * 5_000), None);
        }
        // 55 seconds watched, then another channel: the count restarts.
        assert_eq!(
            reporter.track(&mut reports, true, Some("other"), Some("42"), 60_000),
            None
        );
        for step in 1..12 {
            assert_eq!(
                reporter.track(
                    &mut reports,
                    true,
                    Some("other"),
                    Some("42"),
                    60_000 + step * 5_000
                ),
                None
            );
        }
        assert_eq!(
            reporter
                .track(&mut reports, true, Some("other"), Some("42"), 120_000)
                .map(|report| report.login),
            Some("other".to_string())
        );
    }

    #[test]
    fn not_earning_or_no_account_clears_only_the_tick() {
        let mut reporter = TwitchWatchTimeReporter::new();
        let mut reports = LastReports::default();
        for step in 0..6 {
            assert_eq!(tick(&mut reporter, &mut reports, step * 5_000), None);
        }
        // 25 seconds watched; earning off drops the tick, not the count.
        assert_eq!(
            reporter.track(&mut reports, false, Some("channel"), Some("42"), 30_000),
            None
        );
        assert_eq!(
            reporter.track(&mut reports, true, None, Some("42"), 35_000),
            None
        );
        assert_eq!(
            reporter.track(&mut reports, true, Some("channel"), None, 40_000),
            None
        );
        // Seven more 5-second gaps finish the minute (25 + 35).
        for step in 0..7 {
            assert_eq!(
                tick(&mut reporter, &mut reports, 45_000 + step * 5_000),
                None
            );
        }
        assert!(tick(&mut reporter, &mut reports, 80_000).is_some());
    }
}
