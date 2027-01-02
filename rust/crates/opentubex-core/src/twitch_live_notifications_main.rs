//! Port of the pure decisions in `src/main/twitchLiveNotifications.js`:
//! the desktop main-process checker that announces followed Twitch
//! channels going live, even with no windows open.
//!
//! Caller boundary: timers, fetching channels, reading and atomically
//! writing the state file, removing it, showing notifications, quiet
//! hours evaluation, and the feed helpers (`takeNewTwitchStreams`, the
//! notification target) stay with the caller; their results are
//! supplied here. Tests follow
//! `tests/unit/twitch-live-notifications.test.mjs` where it covers this
//! behavior and the source branches elsewhere. Preserved quirks: the
//! channel list is cut to 2000 entries before invalid ones are
//! dropped, a name or title is cut by characters, notifications only
//! stay enabled with at least one valid channel, and turning them off
//! forgets the announced streams so turning them on again starts from
//! whoever is live then.

/// How often live streams are rechecked while the app runs.
pub const CHECK_INTERVAL_MS: u64 = 3 * 60_000;
/// Delay after a configuration change; windows configure one after
/// another when they open, so this coalesces them.
pub const CONFIGURE_DELAY_MS: u64 = 1000;
/// Most channels a configuration may carry, before validation.
pub const MAX_CHANNELS: usize = 2000;
/// Longest channel name kept.
pub const MAX_NAME_CHARS: usize = 100;
/// Longest notification title template kept.
pub const MAX_TITLE_CHARS: usize = 200;
/// Title template used when none valid is supplied.
pub const DEFAULT_TITLE: &str = "{channel}";
/// Permission mode of the announced-streams state file.
pub const STATE_FILE_MODE: u32 = 0o600;

/// One channel as supplied by a window, before validation. A missing
/// field stands for a non-string or absent JavaScript value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawChannel<'a> {
    pub id: Option<&'a str>,
    pub login: Option<&'a str>,
    pub name: Option<&'a str>,
    pub autoplay: bool,
}

/// One validated channel; `autoplay` plays its streams on their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub login: String,
    pub name: String,
    pub autoplay: bool,
}

/// Quiet hours in minutes of the day, silencing notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietHours {
    pub start: u32,
    pub end: u32,
}

/// A normalized configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Configuration {
    pub enabled: bool,
    pub channels: Vec<Channel>,
    pub title: String,
    pub quiet_hours: Option<QuietHours>,
}

/// Whether a channel id matches `/^\d{1,20}$/`.
pub fn is_channel_id(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether a login matches `/^[a-zA-Z0-9_]{1,25}$/`.
pub fn is_login(login: &str) -> bool {
    (1..=25).contains(&login.len())
        && login
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn take_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Normalizes a configuration from a window: invalid channels drop
/// out, logins lowercase, a missing name falls back to the login as
/// supplied, the title must mention `{channel}`, quiet hours must be
/// minutes of the day, and `enabled` needs a surviving channel.
pub fn normalize(
    enabled: bool,
    channels: &[RawChannel],
    title: Option<&str>,
    quiet_hours: Option<(Option<i64>, Option<i64>)>,
) -> Configuration {
    let channels: Vec<Channel> = channels
        .iter()
        .take(MAX_CHANNELS)
        .filter_map(|channel| {
            let id = channel.id.filter(|id| is_channel_id(id))?;
            let login = channel.login.filter(|login| is_login(login))?;
            let name = match channel.name {
                Some(name) if !name.is_empty() => take_chars(name, MAX_NAME_CHARS),
                _ => login.to_string(),
            };
            Some(Channel {
                id: id.to_string(),
                login: login.to_lowercase(),
                name,
                autoplay: channel.autoplay,
            })
        })
        .collect();
    let title = match title {
        Some(title) if title.contains("{channel}") => take_chars(title, MAX_TITLE_CHARS),
        _ => DEFAULT_TITLE.to_string(),
    };
    let is_minute = |minute: Option<i64>| minute.filter(|minute| (0..24 * 60).contains(minute));
    let quiet_hours = quiet_hours.and_then(|(start, end)| {
        Some(QuietHours {
            start: is_minute(start)? as u32,
            end: is_minute(end)? as u32,
        })
    });
    Configuration {
        enabled: enabled && !channels.is_empty(),
        channels,
        title,
        quiet_hours,
    }
}

/// Whether the checks run: for the notifications, or for the channels
/// whose streams play on their own.
pub fn checks_live(configuration: &Configuration) -> bool {
    configuration.enabled
        || configuration
            .channels
            .iter()
            .any(|channel| channel.autoplay)
}

/// The channel ids a check asks Twitch about: only the ones it checks
/// for, so Twitch learns of no others while notifications are off.
pub fn checked_channel_ids(configuration: &Configuration) -> Vec<&str> {
    configuration
        .channels
        .iter()
        .filter(|channel| configuration.enabled || channel.autoplay)
        .map(|channel| channel.id.as_str())
        .collect()
}

/// Whether saved state lists the streams already announced: an object
/// with a non-array object `known` field. The caller classifies the
/// parsed JSON; other read errors propagate there so a later save
/// cannot announce everything again.
pub fn has_known_streams(known_is_object: bool, known_is_array: bool) -> bool {
    known_is_object && !known_is_array
}

/// The notification title: every `{channel}` replaced by the name.
pub fn notification_title(template: &str, channel_name: &str) -> String {
    template.replace("{channel}", channel_name)
}

/// Whether a freshly live stream is announced: notifications still on
/// and its channel still followed. A failed notification never skips
/// the others; that loop stays with the caller.
pub fn announces(configuration: &Configuration, channel_id: &str) -> bool {
    configuration.enabled
        && configuration
            .channels
            .iter()
            .any(|channel| channel.id == channel_id)
}

/// Delay before the next check after one ends: the check interval, or
/// the short configure delay when the configuration changed meanwhile.
pub fn next_check_delay_ms(same_configuration: bool) -> u64 {
    if same_configuration {
        CHECK_INTERVAL_MS
    } else {
        CONFIGURE_DELAY_MS
    }
}

/// Whether a timer may be armed: not stopped, and checks are wanted.
/// A check already running schedules the next one when it ends.
pub fn arms_timer(stopped: bool, configuration: &Configuration) -> bool {
    !stopped && checks_live(configuration)
}

/// Whether configuring forgets the announced streams and removes the
/// state file: whenever the new configuration has notifications off.
pub fn forgets_known_on_configure(configuration: &Configuration) -> bool {
    !configuration.enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw<'a>(id: &'a str, login: &'a str) -> RawChannel<'a> {
        RawChannel {
            id: Some(id),
            login: Some(login),
            name: None,
            autoplay: false,
        }
    }

    #[test]
    fn ids_and_logins_match_their_patterns() {
        assert!(is_channel_id("12345678901234567890"));
        assert!(!is_channel_id("123456789012345678901"));
        assert!(!is_channel_id(""));
        assert!(!is_channel_id("12a"));
        assert!(is_login("Some_User9"));
        assert!(!is_login("has-dash"));
        assert!(!is_login(""));
        assert!(!is_login(&"a".repeat(26)));
    }

    #[test]
    fn normalize_drops_invalid_and_lowercases() {
        let long_name = "n".repeat(150);
        let channels = [
            RawChannel {
                name: Some(&long_name),
                autoplay: true,
                ..raw("42", "MixedCase")
            },
            raw("nope", "fine"),
            raw("43", "bad-login"),
            RawChannel::default(),
            raw("44", "Second"),
        ];
        let config = normalize(
            true,
            &channels,
            Some("Live: {channel}!"),
            Some((Some(1320), Some(420))),
        );
        assert!(config.enabled);
        assert_eq!(config.channels.len(), 2);
        assert_eq!(config.channels[0].login, "mixedcase");
        assert_eq!(config.channels[0].name.chars().count(), 100);
        assert!(config.channels[0].autoplay);
        assert_eq!(config.channels[1].name, "Second");
        assert_eq!(config.title, "Live: {channel}!");
        assert_eq!(
            config.quiet_hours,
            Some(QuietHours {
                start: 1320,
                end: 420
            })
        );
    }

    #[test]
    fn normalize_falls_back_title_quiet_hours_and_enabled() {
        let config = normalize(
            true,
            &[],
            Some("no placeholder"),
            Some((Some(1440), Some(0))),
        );
        assert!(!config.enabled);
        assert_eq!(config.title, "{channel}");
        assert_eq!(config.quiet_hours, None);
        let config = normalize(false, &[raw("1", "one")], None, None);
        assert!(!config.enabled);
        assert!(forgets_known_on_configure(&config));
    }

    #[test]
    fn channel_cap_applies_before_validation() {
        let mut channels = vec![raw("bad", "bad-login"); MAX_CHANNELS];
        channels.push(raw("1", "one"));
        let config = normalize(true, &channels, None, None);
        assert!(config.channels.is_empty());
        assert!(!config.enabled);
    }

    #[test]
    fn checks_run_for_notifications_or_autoplay() {
        let mut config = normalize(false, &[raw("1", "one"), raw("2", "two")], None, None);
        assert!(!checks_live(&config));
        assert!(checked_channel_ids(&config).is_empty());
        config.channels[1].autoplay = true;
        assert!(checks_live(&config));
        assert_eq!(checked_channel_ids(&config), ["2"]);
        config.enabled = true;
        assert_eq!(checked_channel_ids(&config), ["1", "2"]);
        assert!(arms_timer(false, &config));
        assert!(!arms_timer(true, &config));
    }

    #[test]
    fn announcement_and_scheduling_rules() {
        let config = normalize(true, &[raw("1", "one")], None, None);
        assert!(announces(&config, "1"));
        assert!(!announces(&config, "2"));
        assert_eq!(
            notification_title("{channel} and {channel}", "One"),
            "One and One"
        );
        // `$` sequences in a name stay literal, never replacement syntax.
        assert_eq!(
            notification_title("{channel} is live", "A$&B$$C$'D"),
            "A$&B$$C$'D is live"
        );
        assert_eq!(next_check_delay_ms(true), 180_000);
        assert_eq!(next_check_delay_ms(false), 1000);
        assert!(has_known_streams(true, false));
        assert!(!has_known_streams(true, true));
        assert!(!has_known_streams(false, false));
    }
}
