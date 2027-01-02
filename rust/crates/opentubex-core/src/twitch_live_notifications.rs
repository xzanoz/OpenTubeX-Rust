//! Port of `src/renderer/helpers/twitchLiveNotifications.js`: which
//! followed Twitch channels are checked for live streams, how a
//! stream is announced on mobile, and the check scheduling rules.
//!
//! Caller boundary: the store and its watchers, fetching channels,
//! local storage, timers, visibility, notifications, and the
//! desktop main-process checker stay with the caller. This module
//! builds the configuration from followed channels, decides
//! announcement and background-check gates, and models the
//! one-check-at-a-time scheduler. Parsing a channel login from a
//! URL and taking newly-live streams are other helpers; the caller
//! supplies their results. Tests follow
//! `tests/unit/twitch-live-notifications.test.mjs` where it covers
//! this behavior and the source branches elsewhere.

/// Storage key for the streams known at the last mobile check.
pub const KNOWN_STREAMS_STORAGE_KEY: &str = "twitchKnownStreams";
/// How often live streams are rechecked while the app is in use.
pub const LIVE_CHECK_INTERVAL_MS: u64 = 3 * 60_000;

/// One followed channel as the configuration sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedChannel {
    pub platform: String,
    pub id: String,
    pub name: String,
    /// Login parsed from the channel URL; `None` when unparsable.
    pub login: Option<String>,
}

/// One channel to check; `autoplay` marks channels whose streams
/// the desktop app plays in background tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChannel {
    pub id: String,
    pub login: String,
    pub name: String,
    pub autoplay: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveConfiguration {
    pub enabled: bool,
    pub channels: Vec<LiveChannel>,
    pub title: String,
    pub quiet_hours: Option<(u32, u32)>,
}

/// Builds the configuration: only Twitch follows with a parsable
/// login are checked, autoplay marks apply only on Electron, and
/// checking is enabled only with notifications on, a mode other
/// than `off`, and at least one channel. Quiet hours ride along
/// only when set, for the desktop checker.
pub fn live_configuration(
    followed: &[FollowedChannel],
    autoplay_ids: &[String],
    is_electron: bool,
    notifications_enabled: bool,
    notification_mode: &str,
    title: &str,
    quiet_hours: Option<(u32, u32)>,
) -> LiveConfiguration {
    let channels: Vec<LiveChannel> = followed
        .iter()
        .filter(|channel| channel.platform == "twitch")
        .filter_map(|channel| {
            channel.login.as_ref().map(|login| LiveChannel {
                id: channel.id.clone(),
                login: login.clone(),
                name: channel.name.clone(),
                autoplay: is_electron && autoplay_ids.contains(&channel.id),
            })
        })
        .collect();
    LiveConfiguration {
        enabled: notifications_enabled && notification_mode != "off" && !channels.is_empty(),
        channels,
        title: title.to_string(),
        quiet_hours,
    }
}

/// The announcement title for one channel: every `{channel}` in the
/// configured title is replaced with the channel name.
pub fn announcement_title(title: &str, channel_name: &str) -> String {
    title.replace("{channel}", channel_name)
}

/// Whether a stream is announced: its channel must still be in the
/// configuration and produce a notification target (the caller's
/// URL building), and the thumbnail rides along only when present
/// and thumbnails are allowed.
pub fn announcement_thumbnail(thumbnail: Option<&str>, thumbnails_allowed: bool) -> Option<&str> {
    thumbnail.filter(|_| thumbnails_allowed)
}

/// Whether Android checks while the app is hidden or closed: only
/// Android, only when checking is enabled, and only when closed-app
/// subscription refresh is allowed.
pub fn checks_while_closed(
    is_android: bool,
    configuration_enabled: bool,
    closed_app_refresh: bool,
) -> bool {
    is_android && configuration_enabled && closed_app_refresh
}

/// What the periodic background job does on entry: without platform
/// follows or closed-app checking it unregisters itself instead of
/// checking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundAction {
    Check,
    Unregister,
}

pub fn background_action(supports_follows: bool, checks_while_closed: bool) -> BackgroundAction {
    if supports_follows && checks_while_closed {
        BackgroundAction::Check
    } else {
        BackgroundAction::Unregister
    }
}

/// The scheduler state behind `startTwitchLiveNotifications`: one
/// check at a time, a request during a check reruns once after it
/// with the configuration then, checks pause while hidden and catch
/// up on return, and turning notifications off bumps the generation
/// so an in-flight check keeps no streams.
#[derive(Debug, Default)]
pub struct LiveScheduler {
    pub stopped: bool,
    pub timer_set: bool,
    pub last_check_ms: u64,
    pub running: bool,
    pub check_again: bool,
    pub generation: u64,
}

impl LiveScheduler {
    /// Requests a check. Returns `true` when the caller should run
    /// the check loop now; during a running check the request is
    /// remembered instead. Any pending timer is cleared either way.
    pub fn request_check(&mut self) -> bool {
        self.timer_set = false;
        if self.running {
            self.check_again = true;
            return false;
        }
        self.running = true;
        true
    }

    /// One pass of the check loop decides whether to actually check:
    /// not stopped, enabled, and the app visible. Checking stamps
    /// the last-check time before the fetch.
    pub fn begin_pass(&mut self, enabled: bool, app_hidden: bool, now_ms: u64) -> bool {
        self.check_again = false;
        let check = !self.stopped && enabled && !app_hidden;
        if check {
            self.last_check_ms = now_ms;
        }
        check
    }

    /// After a pass, the loop repeats only when another check was
    /// requested during it.
    pub fn pass_repeats(&self) -> bool {
        self.check_again
    }

    /// Ends the loop: a timer for the next interval is set only
    /// when not stopped and checking is still enabled.
    pub fn finish(&mut self, enabled: bool) {
        self.running = false;
        self.timer_set = !self.stopped && enabled;
    }

    /// On returning to visibility, a check catches up only when a
    /// timer was pending (checks were active) and a full interval
    /// has passed since the last check.
    pub fn catch_up_on_visible(&self, app_hidden: bool, now_ms: u64) -> bool {
        !app_hidden
            && self.timer_set
            && now_ms.saturating_sub(self.last_check_ms) >= LIVE_CHECK_INTERVAL_MS
    }

    /// Turning notifications off on mobile: cancel the timer and
    /// forget known streams by bumping the generation, so turning
    /// them on again starts from the streams live then. On Electron
    /// the configuration goes to the main process instead.
    pub fn notifications_turned_off(&mut self, is_electron: bool) -> bool {
        if is_electron {
            return false;
        }
        self.timer_set = false;
        self.generation += 1;
        true
    }

    /// Whether an in-flight check may still announce: the generation
    /// must not have moved and notifications must still be enabled.
    pub fn may_announce(&self, check_generation: u64, still_enabled: bool) -> bool {
        still_enabled && check_generation == self.generation
    }

    pub fn stop(&mut self) {
        self.stopped = true;
        self.timer_set = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn followed() -> Vec<FollowedChannel> {
        vec![
            FollowedChannel {
                platform: "twitch".into(),
                id: "1".into(),
                name: "Streamer".into(),
                login: Some("streamer".into()),
            },
            FollowedChannel {
                platform: "youtube".into(),
                id: "2".into(),
                name: "Other".into(),
                login: Some("other".into()),
            },
            FollowedChannel {
                platform: "twitch".into(),
                id: "3".into(),
                name: "Broken".into(),
                login: None,
            },
        ]
    }

    #[test]
    fn configuration_keeps_only_checkable_twitch_channels() {
        let config = live_configuration(
            &followed(),
            &["1".to_string()],
            true,
            true,
            "all",
            "{channel} is live",
            Some((22, 7)),
        );
        assert!(config.enabled);
        assert_eq!(config.channels.len(), 1);
        assert!(config.channels[0].autoplay);
        assert_eq!(config.quiet_hours, Some((22, 7)));
        // Autoplay marks are desktop-only.
        let mobile = live_configuration(
            &followed(),
            &["1".to_string()],
            false,
            true,
            "all",
            "t",
            None,
        );
        assert!(!mobile.channels[0].autoplay);
        // Mode off, notifications off, or no channels disables.
        assert!(!live_configuration(&followed(), &[], true, true, "off", "t", None).enabled);
        assert!(!live_configuration(&followed(), &[], true, false, "all", "t", None).enabled);
        assert!(!live_configuration(&[], &[], true, true, "all", "t", None).enabled);
    }

    #[test]
    fn announcement_title_and_thumbnail_rules() {
        assert_eq!(
            announcement_title("{channel} is live", "Streamer"),
            "Streamer is live"
        );
        assert_eq!(announcement_title("{channel} & {channel}", "A"), "A & A");
        // `$` sequences in a name stay literal, never replacement syntax.
        assert_eq!(
            announcement_title("{channel} is live", "A$&B$$C$'D"),
            "A$&B$$C$'D is live"
        );
        assert_eq!(announcement_thumbnail(Some("x.jpg"), true), Some("x.jpg"));
        assert_eq!(announcement_thumbnail(Some("x.jpg"), false), None);
        assert_eq!(announcement_thumbnail(None, true), None);
    }

    #[test]
    fn closed_app_checking_gates() {
        assert!(checks_while_closed(true, true, true));
        assert!(!checks_while_closed(false, true, true));
        assert!(!checks_while_closed(true, false, true));
        assert!(!checks_while_closed(true, true, false));
        assert_eq!(background_action(true, true), BackgroundAction::Check);
        assert_eq!(background_action(false, true), BackgroundAction::Unregister);
        assert_eq!(background_action(true, false), BackgroundAction::Unregister);
    }

    #[test]
    fn scheduler_coalesces_and_catches_up() {
        let mut scheduler = LiveScheduler::default();
        assert!(scheduler.request_check());
        assert!(!scheduler.request_check());
        assert!(scheduler.pass_repeats());
        assert!(scheduler.begin_pass(true, false, 1_000));
        assert!(!scheduler.pass_repeats());
        scheduler.finish(true);
        assert!(scheduler.timer_set);
        assert!(!scheduler.catch_up_on_visible(false, 1_000 + LIVE_CHECK_INTERVAL_MS - 1));
        assert!(scheduler.catch_up_on_visible(false, 1_000 + LIVE_CHECK_INTERVAL_MS));
        assert!(!scheduler.catch_up_on_visible(true, 1_000 + LIVE_CHECK_INTERVAL_MS));
        // Hidden or disabled passes do not stamp the last check.
        assert!(scheduler.request_check());
        assert!(!scheduler.begin_pass(true, true, 9_999));
        assert_eq!(scheduler.last_check_ms, 1_000);
        scheduler.finish(false);
        assert!(!scheduler.timer_set);
    }

    #[test]
    fn turning_off_forgets_streams_on_mobile_only() {
        let mut scheduler = LiveScheduler {
            timer_set: true,
            ..Default::default()
        };
        let generation = scheduler.generation;
        assert!(scheduler.may_announce(generation, true));
        assert!(scheduler.notifications_turned_off(false));
        assert!(!scheduler.timer_set);
        assert!(!scheduler.may_announce(generation, true));
        assert!(!scheduler.may_announce(scheduler.generation, false));
        assert!(!scheduler.notifications_turned_off(true));
        scheduler.stop();
        assert!(scheduler.stopped);
    }
}
