//! Port of `src/renderer/helpers/api/direct-player.js`.
//!
//! `sessionStorage` is the caller's map and `now_ms` is `Date.now()`; the
//! `console.warn` calls come back as the returned warning.

use std::collections::{BTreeMap, HashMap};

const FALLBACK_KEY: &str = "directPlayerFallback";
const REFUSALS_KEY: &str = "directPlayerRefusals";

/// How long the watch page loads videos after the direct requests failed. YouTube
/// may serve them again later, such as after a VPN or Tor exit change, and a
/// wrong retry only costs one request.
pub const DIRECT_PLAYER_RETRY_DELAY_MS: i64 = 10 * 60_000;

fn is_recent(timestamp: Option<&str>, now_ms: i64) -> bool {
    // Number(timestamp ?? 0): a malformed value is NaN, never recent.
    let at = timestamp.map_or(0.0, |value| value.parse::<f64>().unwrap_or(f64::NAN));
    (now_ms as f64 - at) < DIRECT_PLAYER_RETRY_DELAY_MS as f64
}

/// The videos whose direct requests YouTube refused, while the watch page played them.
fn get_recent_refusals(storage: &HashMap<String, String>, now_ms: i64) -> BTreeMap<String, i64> {
    storage
        .get(REFUSALS_KEY)
        .and_then(|value| parse_refusals(value))
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, at)| is_recent(Some(&at.to_string()), now_ms))
        .collect()
}

/// Whether videos can skip the watch page and request /player and /next directly.
/// A failure turns this off for a while. `video_id` also checks whether
/// YouTube refused this video's direct requests.
pub fn is_direct_player_enabled(
    storage: &HashMap<String, String>,
    video_id: Option<&str>,
    now_ms: i64,
) -> bool {
    if is_recent(storage.get(FALLBACK_KEY).map(String::as_str), now_ms) {
        return false;
    }
    video_id.is_none_or(|video_id| !get_recent_refusals(storage, now_ms).contains_key(video_id))
}

/// Tries the direct requests again, as YouTube may serve them to another IP address.
pub fn forget_direct_player_fallback(storage: &mut HashMap<String, String>) {
    storage.remove(FALLBACK_KEY);
    storage.remove(REFUSALS_KEY);
}

pub fn disable_direct_player(
    storage: &mut HashMap<String, String>,
    reason: &str,
    now_ms: i64,
) -> Option<String> {
    if !is_direct_player_enabled(storage, None, now_ms) {
        return None;
    }
    storage.insert(FALLBACK_KEY.to_string(), now_ms.to_string());
    Some(format!(
        "Loading videos through the watch page for the next {} minutes: {reason}",
        DIRECT_PLAYER_RETRY_DELAY_MS / 60_000
    ))
}

/// Records that YouTube refused a video's direct requests, though the watch page
/// played it. YouTube can answer a single video differently, such as one it
/// shows as private to some requests, so only a second video turns the direct
/// requests off for the others.
pub fn record_direct_player_refusal(
    storage: &mut HashMap<String, String>,
    video_id: &str,
    reason: &str,
    now_ms: i64,
) -> Option<String> {
    let mut refusals = get_recent_refusals(storage, now_ms);
    refusals.insert(video_id.to_string(), now_ms);
    storage.insert(REFUSALS_KEY.to_string(), serialize_refusals(&refusals));
    if refusals.len() > 1 {
        disable_direct_player(storage, reason, now_ms)
    } else {
        Some(format!(
            "Loading {video_id} through the watch page for the next {} minutes: {reason}",
            DIRECT_PLAYER_RETRY_DELAY_MS / 60_000
        ))
    }
}

/// The `playabilityStatus` of a /player response.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playability<'a> {
    pub status: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub desktop_legacy_age_gate_reason: Option<f64>,
}

/// Whether YouTube asks to sign in to confirm the viewer's age, in any language.
pub fn is_age_restricted_playability(playability: Option<&Playability>) -> bool {
    playability
        .and_then(|playability| playability.desktop_legacy_age_gate_reason)
        .unwrap_or(0.0)
        > 0.0
}

/// Returns why a /player response for a locally generated session needs the
/// watch page instead; `None` when the response can be used.
/// `streaming_data` is `None` without `streamingData`, and otherwise whether
/// it holds a `serverAbrStreamingUrl`.
pub fn get_direct_player_fallback_reason(
    playability: Option<&Playability>,
    streaming_data: Option<bool>,
) -> Option<String> {
    let status = playability.and_then(|playability| playability.status);
    if status != Some("OK") {
        // The embedded player fallback handles these, as it does after the watch page
        let is_age_restricted = matches!(status, Some("UNPLAYABLE" | "LOGIN_REQUIRED"))
            && (playability.and_then(|playability| playability.reason)
                == Some("Sign in to confirm your age")
                || is_age_restricted_playability(playability));
        if is_age_restricted {
            return None;
        }
        // `playability status ${status}: ${reason}`, undefined included.
        return Some(format!(
            "playability status {}: {}",
            status.unwrap_or("undefined"),
            playability
                .and_then(|playability| playability.reason)
                .unwrap_or("undefined")
        ));
    }
    match streaming_data {
        None => Some("no streaming data".to_string()),
        Some(false) => Some("no SABR streaming URL".to_string()),
        Some(true) => None,
    }
}

/// A JSON object of video id to refusal time; `None` when malformed, as
/// `JSON.parse` throwing leaves no refusals.
fn parse_refusals(value: &str) -> Option<BTreeMap<String, i64>> {
    let mut rest = value.trim().strip_prefix('{')?.trim_start();
    let mut refusals = BTreeMap::new();
    if let Some(after) = rest.strip_prefix('}') {
        return after.trim().is_empty().then_some(refusals);
    }
    loop {
        let (key, after) = json_string(rest)?;
        let after = after.trim_start().strip_prefix(':')?.trim_start();
        let end = after.find([',', '}'])?;
        refusals.insert(key, after[..end].trim().parse().ok()?);
        rest = after[end..].trim_start();
        if let Some(after) = rest.strip_prefix('}') {
            return after.trim().is_empty().then_some(refusals);
        }
        rest = rest.strip_prefix(',')?.trim_start();
    }
}

fn serialize_refusals(refusals: &BTreeMap<String, i64>) -> String {
    let entries: Vec<String> = refusals
        .iter()
        .map(|(key, at)| format!("\"{key}\":{at}"))
        .collect();
    format!("{{{}}}", entries.join(","))
}

fn json_string(value: &str) -> Option<(String, &str)> {
    let mut chars = value.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((index, char)) = chars.next() {
        match char {
            '"' => return Some((out, &value[index + 2..])),
            '\\' => match chars.next()?.1 {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            char if (char as u32) < 0x20 => return None,
            char => out.push(char),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playability<'a>(status: &'a str, reason: Option<&'a str>) -> Playability<'a> {
        Playability {
            status: Some(status),
            reason,
            desktop_legacy_age_gate_reason: None,
        }
    }

    // Parity with tests/unit/direct-player.test.mjs.
    #[test]
    fn a_playable_direct_player_response_is_used() {
        assert_eq!(
            get_direct_player_fallback_reason(Some(&playability("OK", None)), Some(true)),
            None
        );
    }

    #[test]
    fn age_restricted_videos_keep_the_direct_response() {
        assert_eq!(
            get_direct_player_fallback_reason(
                Some(&playability(
                    "LOGIN_REQUIRED",
                    Some("Sign in to confirm your age")
                )),
                None
            ),
            None
        );
    }

    #[test]
    fn bot_check_missing_streaming_data_and_missing_sabr_url_fall_back() {
        for reason in [
            get_direct_player_fallback_reason(
                Some(&playability(
                    "LOGIN_REQUIRED",
                    Some("Sign in to confirm you\u{2019}re not a bot"),
                )),
                None,
            ),
            get_direct_player_fallback_reason(Some(&playability("OK", None)), None),
            get_direct_player_fallback_reason(Some(&playability("OK", None)), Some(false)),
        ] {
            assert!(reason.is_some());
        }
    }

    #[test]
    fn one_refused_video_only_loads_itself_through_the_watch_page_for_a_while() {
        let mut storage = HashMap::new();
        let now = 1_000_000;
        record_direct_player_refusal(
            &mut storage,
            "oddVideo001",
            "playability status LOGIN_REQUIRED",
            now,
        );
        assert!(!is_direct_player_enabled(
            &storage,
            Some("oddVideo001"),
            now
        ));
        assert!(is_direct_player_enabled(&storage, Some("otherVideo1"), now));
        assert!(is_direct_player_enabled(
            &storage,
            Some("oddVideo001"),
            now + DIRECT_PLAYER_RETRY_DELAY_MS
        ));
    }

    #[test]
    fn a_second_refused_video_turns_the_direct_requests_off_for_a_while() {
        let mut storage = HashMap::new();
        let now = 1_000_000;
        record_direct_player_refusal(&mut storage, "oddVideo001", "refused", now);
        let later = now + DIRECT_PLAYER_RETRY_DELAY_MS - 1;
        record_direct_player_refusal(&mut storage, "oddVideo002", "refused", later);
        assert!(!is_direct_player_enabled(
            &storage,
            Some("otherVideo1"),
            later
        ));
        assert!(is_direct_player_enabled(
            &storage,
            Some("otherVideo1"),
            later + DIRECT_PLAYER_RETRY_DELAY_MS
        ));
    }

    #[test]
    fn refusals_further_apart_than_the_delay_leave_the_direct_requests_on() {
        let mut storage = HashMap::new();
        let now = 1_000_000;
        record_direct_player_refusal(&mut storage, "oddVideo001", "refused", now);
        let later = now + DIRECT_PLAYER_RETRY_DELAY_MS;
        record_direct_player_refusal(&mut storage, "oddVideo002", "refused", later);
        assert!(is_direct_player_enabled(
            &storage,
            Some("otherVideo1"),
            later
        ));
    }

    #[test]
    fn a_new_ip_address_tries_the_direct_requests_again_at_once() {
        let mut storage = HashMap::new();
        let now = 1_000_000;
        disable_direct_player(
            &mut storage,
            "SABR reported a session pending attestation",
            now,
        );
        record_direct_player_refusal(&mut storage, "oddVideo001", "refused", now);
        forget_direct_player_fallback(&mut storage);
        assert!(is_direct_player_enabled(&storage, Some("oddVideo001"), now));
    }
}
