//! Pure scheduling rules from
//! `src/renderer/composables/useSubscriptionAutoRefresh.js`: storage
//! keys, deadlines, interval parsing, and progress normalization.
//!
//! Caller boundary: Vue watchers, the store, localStorage, timers,
//! Android and Electron background configuration, notifications, and
//! the refresh handlers themselves stay with the caller; this module
//! only builds keys and decides times from values the caller read.

pub const FAILURE_RETRY_INTERVAL_MS: u64 = 60 * 1000;
pub const LOCK_RETRY_INTERVAL_MS: u64 = 1000;
pub const LEGACY_STORAGE_KEY_PREFIX: &str = "opentubex.subscriptionAutoRefresh.";
pub const COMPLETION_STORAGE_KEY_PREFIX: &str = "opentubex.subscriptionAutoRefresh.completed.";
pub const DEADLINE_STORAGE_KEY_PREFIX: &str = "opentubex.subscriptionAutoRefresh.deadline.";
pub const PROGRESS_STORAGE_KEY: &str = "opentubex.subscriptionAutoRefresh.inProgress";
pub const TABS: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// Which interval setting a tab reads; unknown tabs fall back to the
/// videos feed, as the source switch's default does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalSetting {
    Videos,
    Shorts,
    Live,
    Posts,
}

pub fn interval_setting(tab: &str) -> IntervalSetting {
    match tab {
        "shorts" => IntervalSetting::Shorts,
        "live" => IntervalSetting::Live,
        "posts" => IntervalSetting::Posts,
        _ => IntervalSetting::Videos,
    }
}

/// `parseInt(value, 10)`: leading whitespace and sign allowed, parsing
/// stops at the first non-digit, no digits means NaN (`None` here).
pub fn parse_interval(value: &str) -> Option<i64> {
    let text = value.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1i64, text.strip_prefix('+').unwrap_or(text)),
    };
    let digit_len = digits.chars().take_while(|c| c.is_ascii_digit()).count();
    if digit_len == 0 {
        return None;
    }
    digits[..digit_len]
        .parse::<i64>()
        .ok()
        .map(|number| sign * number)
}

/// A tab auto-refreshes only when data is ready, the tab is not
/// hidden, and its interval parses to a positive number.
pub fn tab_enabled(data_ready: bool, hidden: bool, interval_value: &str) -> bool {
    data_ready && !hidden && parse_interval(interval_value).is_some_and(|interval| interval > 0)
}

/// Hidden feed types in tab order, from the four hide flags. Posts
/// also hide under RSS feeds; live hides under either live flag.
/// The caller resolves those two combinations into the flags.
pub fn hidden_feed_types(
    hide_videos: bool,
    hide_shorts: bool,
    hide_live: bool,
    hide_posts: bool,
) -> Vec<&'static str> {
    let flags = [hide_videos, hide_shorts, hide_live, hide_posts];
    TABS.iter()
        .copied()
        .zip(flags)
        .filter(|(_, hidden)| *hidden)
        .map(|(tab, _)| tab)
        .collect()
}

/// Yattee servers have no posts, so without a fallback the posts tab
/// is hidden for background refresh even when shown in the app.
pub fn background_hidden_feed_types(
    hidden: &[&str],
    backend_is_yattee: bool,
    backend_fallback: bool,
) -> Vec<String> {
    let mut result: Vec<String> = hidden.iter().map(|tab| tab.to_string()).collect();
    if backend_is_yattee && !backend_fallback && !result.iter().any(|tab| tab == "posts") {
        result.push("posts".to_string());
    }
    result
}

/// Percent-encoding for the profile id inside a storage key, matching
/// `encodeURIComponent`: unreserved characters pass through.
pub fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Percent-decoding; malformed escapes or invalid UTF-8 fail, as
/// `decodeURIComponent` throws.
pub fn decode_uri_component(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

pub fn storage_key(prefix: &str, profile_id: &str, tab: &str) -> String {
    format!("{prefix}{}/{tab}", encode_uri_component(profile_id))
}

pub fn legacy_storage_key(tab: &str) -> String {
    format!("{LEGACY_STORAGE_KEY_PREFIX}{tab}")
}

/// A stored timestamp counts only when it parses to a finite,
/// positive number; anything else reads as missing.
pub fn stored_timestamp(raw: Option<&str>) -> Option<f64> {
    let value: f64 = raw?.trim().parse().ok()?;
    if value.is_finite() && value > 0.0 {
        Some(value)
    } else {
        None
    }
}

/// Splits a storage key back into profile and tab. The tab is the
/// segment after the last slash and must be a known tab; the profile
/// part must be non-empty and decodable.
pub fn parse_storage_key<'a>(key: Option<&'a str>, prefix: &str) -> Option<(String, &'a str)> {
    let key = key?;
    if !key.starts_with(prefix) {
        return None;
    }
    let separator = key.rfind('/')?;
    let tab = &key[separator + 1..];
    if separator < prefix.len() || !TABS.contains(&tab) {
        return None;
    }
    let profile_id = decode_uri_component(&key[prefix.len()..separator])?;
    Some((profile_id, tab))
}

/// The next deadline when scheduling: the stored one when present,
/// otherwise one interval from now. The timer delay never goes
/// negative, so an overdue deadline fires immediately.
pub fn next_deadline(stored: Option<f64>, now: f64, interval_ms: i64) -> f64 {
    stored.unwrap_or(now + interval_ms as f64)
}

pub fn timer_delay_ms(deadline: f64, now: f64) -> f64 {
    (deadline - now).max(0.0)
}

/// Resetting a tab for every profile sets the deadline one interval
/// out when enabled, and clears it when not.
pub fn reset_deadline(enabled: bool, now: f64, interval_ms: i64) -> Option<f64> {
    if enabled {
        Some(now + interval_ms as f64)
    } else {
        None
    }
}

/// After a completed refresh the next deadline counts from the
/// completion time, when the tab is still enabled.
pub fn deadline_after_completion(
    enabled: bool,
    completed_at: f64,
    interval_ms: i64,
) -> Option<f64> {
    reset_deadline(enabled, completed_at, interval_ms)
}

/// The pending queue key deduplicates refreshes per profile and tab.
pub fn pending_key(profile_id: &str, tab: &str) -> String {
    format!("{profile_id}:{tab}")
}

/// Progress percentages clamp into 0..=100; non-finite reads as 0.
pub fn normalize_progress(percentage: f64) -> f64 {
    if percentage.is_finite() {
        percentage.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Background refresh is configured only in the native apps with data
/// ready, never on iOS or the plain web build.
pub fn background_configuration_allowed(
    is_ios: bool,
    is_capacitor: bool,
    is_electron: bool,
    data_ready: bool,
) -> bool {
    !is_ios && (is_capacitor || is_electron) && data_ready
}

/// Notification permission is requested only when some tab actually
/// refreshes on an interval.
pub fn any_interval_positive(intervals: &[i64]) -> bool {
    intervals.iter().any(|interval| *interval > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_parsing_matches_parse_int() {
        assert_eq!(parse_interval("3600000"), Some(3_600_000));
        assert_eq!(parse_interval("  5000ms"), Some(5000));
        assert_eq!(parse_interval("-5"), Some(-5));
        assert_eq!(parse_interval("+42"), Some(42));
        assert_eq!(parse_interval(""), None);
        assert_eq!(parse_interval("never"), None);
        assert_eq!(interval_setting("live"), IntervalSetting::Live);
        assert_eq!(interval_setting("videos"), IntervalSetting::Videos);
        assert_eq!(interval_setting("unknown"), IntervalSetting::Videos);
    }

    #[test]
    fn tab_enabled_needs_ready_visible_positive() {
        assert!(tab_enabled(true, false, "60000"));
        assert!(!tab_enabled(false, false, "60000"));
        assert!(!tab_enabled(true, true, "60000"));
        assert!(!tab_enabled(true, false, "0"));
        assert!(!tab_enabled(true, false, ""));
    }

    #[test]
    fn hidden_feed_types_in_tab_order() {
        assert_eq!(
            hidden_feed_types(true, false, true, false),
            ["videos", "live"]
        );
        assert!(hidden_feed_types(false, false, false, false).is_empty());
        assert_eq!(
            background_hidden_feed_types(&["videos"], true, false),
            ["videos", "posts"]
        );
        assert_eq!(
            background_hidden_feed_types(&["posts"], true, false),
            ["posts"]
        );
        assert_eq!(
            background_hidden_feed_types(&["videos"], true, true),
            ["videos"]
        );
    }

    #[test]
    fn storage_keys_round_trip() {
        let key = storage_key(DEADLINE_STORAGE_KEY_PREFIX, "profile/with space", "shorts");
        assert_eq!(
            key,
            "opentubex.subscriptionAutoRefresh.deadline.profile%2Fwith%20space/shorts"
        );
        assert_eq!(
            parse_storage_key(Some(&key), DEADLINE_STORAGE_KEY_PREFIX),
            Some(("profile/with space".to_string(), "shorts"))
        );
        assert_eq!(
            legacy_storage_key("live"),
            "opentubex.subscriptionAutoRefresh.live"
        );
        assert_eq!(parse_storage_key(None, DEADLINE_STORAGE_KEY_PREFIX), None);
        assert_eq!(
            parse_storage_key(Some("other.prefix.x/videos"), DEADLINE_STORAGE_KEY_PREFIX),
            None
        );
        assert_eq!(
            parse_storage_key(
                Some("opentubex.subscriptionAutoRefresh.deadline.p/unknown"),
                DEADLINE_STORAGE_KEY_PREFIX
            ),
            None
        );
        assert_eq!(
            parse_storage_key(
                Some("opentubex.subscriptionAutoRefresh.deadline.%zz/videos"),
                DEADLINE_STORAGE_KEY_PREFIX
            ),
            None
        );
    }

    #[test]
    fn timestamps_and_deadlines() {
        assert_eq!(
            stored_timestamp(Some("1700000000000")),
            Some(1_700_000_000_000.0)
        );
        assert_eq!(stored_timestamp(Some("0")), None);
        assert_eq!(stored_timestamp(Some("-5")), None);
        assert_eq!(stored_timestamp(Some("junk")), None);
        assert_eq!(stored_timestamp(None), None);
        assert_eq!(next_deadline(Some(500.0), 100.0, 60_000), 500.0);
        assert_eq!(next_deadline(None, 100.0, 60_000), 60_100.0);
        assert_eq!(timer_delay_ms(50.0, 100.0), 0.0);
        assert_eq!(timer_delay_ms(250.0, 100.0), 150.0);
        assert_eq!(reset_deadline(true, 100.0, 1000), Some(1100.0));
        assert_eq!(reset_deadline(false, 100.0, 1000), None);
        assert_eq!(deadline_after_completion(true, 500.0, 1000), Some(1500.0));
        assert_eq!(pending_key("p1", "videos"), "p1:videos");
    }

    #[test]
    fn progress_and_background_rules() {
        assert_eq!(normalize_progress(140.0), 100.0);
        assert_eq!(normalize_progress(-5.0), 0.0);
        assert_eq!(normalize_progress(f64::NAN), 0.0);
        assert_eq!(normalize_progress(42.5), 42.5);
        assert!(background_configuration_allowed(false, true, false, true));
        assert!(background_configuration_allowed(false, false, true, true));
        assert!(!background_configuration_allowed(true, true, false, true));
        assert!(!background_configuration_allowed(false, false, false, true));
        assert!(!background_configuration_allowed(false, true, false, false));
        assert!(any_interval_positive(&[0, 60_000]));
        assert!(!any_interval_positive(&[0, 0]));
    }
}
