//! Port of `src/renderer/helpers/api/visionos-streams.js`.
//!
//! Caller boundary: `sessionStorage`, `Date.now()` and `console.warn` stay
//! with the caller. Storage contents are forwarded as the raw strings the
//! JS stored ([`VisionOsStreamsState`]), the current time as epoch
//! milliseconds, and warnings are returned for the caller to log. The
//! `/player` response is forwarded as plain structs.

pub const FALLBACK_KEY: &str = "visionOsStreamsFallback";
pub const REFUSALS_KEY: &str = "visionOsStreamsRefusals";

/// How long videos play the WEB client's streams after googlevideo refused a
/// visionOS stream. YouTube may serve them again later, such as to another
/// IP address, but a wrong retry costs a stalled start, so this waits
/// longer than the direct player.
pub const VISIONOS_STREAMS_RETRY_DELAY_MS: i64 = 30 * 60_000;

/// The two `sessionStorage` values, as raw strings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisionOsStreamsState {
    pub fallback: Option<String>,
    pub refusals: Option<String>,
}

fn is_recent(timestamp: Option<&str>, now_ms: i64) -> bool {
    // JS: `timestamp != null && Date.now() - Number(timestamp) < delay`.
    // `Number("")` is 0; unparsable values are NaN and never recent.
    let Some(timestamp) = timestamp else {
        return false;
    };
    let value = if timestamp.trim().is_empty() {
        0.0
    } else {
        match timestamp.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => return false,
        }
    };
    (now_ms as f64 - value) < VISIONOS_STREAMS_RETRY_DELAY_MS as f64
}

/// Parses the refusals JSON object (`{"videoId": epochMs, ...}`), keeping
/// only recent entries, in stored order. Invalid JSON yields no refusals,
/// like the JS `try/catch`.
fn recent_refusals(state: &VisionOsStreamsState, now_ms: i64) -> Vec<(String, i64)> {
    let Some(json) = state.refusals.as_deref() else {
        return Vec::new();
    };
    parse_refusals_json(json)
        .into_iter()
        .filter(|(_, at)| is_recent(Some(&at.to_string()), now_ms))
        .collect()
}

fn parse_refusals_json(json: &str) -> Vec<(String, i64)> {
    // Minimal object parser for the exact shape JSON.stringify wrote:
    // string keys, numeric values. Anything else is rejected wholesale,
    // matching the JS catch returning {}.
    let bytes: Vec<char> = json.chars().collect();
    let mut index = 0;
    let mut entries: Vec<(String, i64)> = Vec::new();
    let skip_ws = |index: &mut usize| {
        while bytes.get(*index).is_some_and(|c| c.is_whitespace()) {
            *index += 1;
        }
    };
    skip_ws(&mut index);
    if bytes.get(index) != Some(&'{') {
        return Vec::new();
    }
    index += 1;
    skip_ws(&mut index);
    if bytes.get(index) == Some(&'}') {
        return entries;
    }
    loop {
        skip_ws(&mut index);
        if bytes.get(index) != Some(&'"') {
            return Vec::new();
        }
        index += 1;
        let mut key = String::new();
        loop {
            match bytes.get(index) {
                Some(&'"') => {
                    index += 1;
                    break;
                }
                Some(&'\\') => {
                    index += 1;
                    match bytes.get(index) {
                        Some(&escaped) => {
                            key.push(match escaped {
                                'n' => '\n',
                                't' => '\t',
                                'r' => '\r',
                                other => other,
                            });
                            index += 1;
                        }
                        None => return Vec::new(),
                    }
                }
                Some(&c) => {
                    key.push(c);
                    index += 1;
                }
                None => return Vec::new(),
            }
        }
        skip_ws(&mut index);
        if bytes.get(index) != Some(&':') {
            return Vec::new();
        }
        index += 1;
        skip_ws(&mut index);
        let start = index;
        while bytes
            .get(index)
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
        {
            index += 1;
        }
        let Ok(value) = bytes[start..index]
            .iter()
            .collect::<String>()
            .parse::<f64>()
        else {
            return Vec::new();
        };
        match entries.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, existing)) => *existing = value as i64,
            None => entries.push((key, value as i64)),
        }
        skip_ws(&mut index);
        match bytes.get(index) {
            Some(&',') => index += 1,
            Some(&'}') => return entries,
            _ => return Vec::new(),
        }
    }
}

fn refusals_to_json(refusals: &[(String, i64)]) -> String {
    let parts: Vec<String> = refusals
        .iter()
        .map(|(video_id, at)| {
            format!(
                "\"{}\":{}",
                video_id.replace('\\', "\\\\").replace('"', "\\\""),
                at
            )
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}

/// Whether videos can play the direct streams of the visionOS client. They
/// need neither a PO token nor the player script, and play without SABR and
/// its backoffs. Like the direct player, a refusal turns them off for a
/// while. `video_id` also checks whether googlevideo refused this video's
/// streams.
pub fn is_visionos_streams_enabled(
    state: &VisionOsStreamsState,
    now_ms: i64,
    video_id: Option<&str>,
) -> bool {
    if is_recent(state.fallback.as_deref(), now_ms) {
        return false;
    }
    match video_id {
        None => true,
        Some(video_id) => !recent_refusals(state, now_ms)
            .iter()
            .any(|(refused, _)| refused == video_id),
    }
}

/// Tries the visionOS streams again, as YouTube may serve them to another
/// IP address. The caller removes both storage keys.
pub fn forget_visionos_streams_fallback(state: &mut VisionOsStreamsState) {
    state.fallback = None;
    state.refusals = None;
}

/// Records that googlevideo refused a video's visionOS streams, and the
/// fresh ones that replaced them. It can refuse the streams of a single
/// player while others keep playing, so only a second video turns them off
/// for the others. Returns whether the other videos stop using the
/// visionOS streams too, plus the warning for the caller to log (if any).
pub fn record_visionos_streams_refusal(
    state: &mut VisionOsStreamsState,
    now_ms: i64,
    video_id: &str,
    reason: &str,
) -> (bool, Option<String>) {
    if !is_visionos_streams_enabled(state, now_ms, None) {
        return (true, None);
    }
    let mut refusals = recent_refusals(state, now_ms);
    match refusals
        .iter_mut()
        .find(|(existing, _)| existing == video_id)
    {
        Some((_, at)) => *at = now_ms,
        None => refusals.push((video_id.to_string(), now_ms)),
    }
    state.refusals = Some(refusals_to_json(&refusals));
    let minutes = VISIONOS_STREAMS_RETRY_DELAY_MS / 60_000;
    if refusals.len() > 1 {
        state.fallback = Some(now_ms.to_string());
        return (
            true,
            Some(format!(
                "Playing videos through the WEB client's streams for the next {minutes} minutes: {reason}"
            )),
        );
    }
    (
        false,
        Some(format!(
            "Playing {video_id} through the WEB client's streams for the next {minutes} minutes: {reason}"
        )),
    )
}

/// Percent-decodes one query value (`+` is a space, as in URLSearchParams).
fn decode_query_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        decoded.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `(hostname, query parameter)` for an absolute URL, `None` when the JS
/// `new URL` would throw.
fn url_hostname_and_param(url: &str, param: &str) -> Option<(String, Option<String>)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let hostname = authority
        .rsplit('@')
        .next()?
        .split(':')
        .next()?
        .to_ascii_lowercase();
    if hostname.is_empty() {
        return None;
    }
    let query = tail
        .split_once('?')
        .map(|(_, query)| query.split('#').next().unwrap_or(""));
    let value = query.and_then(|query| {
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_query_value(key) == param).then(|| decode_query_value(value))
        })
    });
    Some((hostname, value))
}

/// Whether a stream request's URL is a visionOS stream.
pub fn is_visionos_stream_url(url: Option<&str>) -> bool {
    let Some(url) = url.filter(|url| !url.is_empty()) else {
        return false;
    };
    match url_hostname_and_param(url, "c") {
        Some((hostname, client)) => {
            hostname.ends_with(".googlevideo.com") && client.as_deref() == Some("VISIONOS")
        }
        None => false,
    }
}

/// The YouTube experiment (`fexp`) whose direct streams googlevideo refuses
/// with HTTP 403 past about their first minute, as they lack a PO token.
/// YouTube assigns it per visitor data, so another visitor usually gets
/// streams without it. Their HLS manifest plays in full.
const STREAMS_TOKEN_EXPERIMENT: &str = "52227522";

/// Why a response in that experiment cannot provide the streams.
pub const STREAMS_TOKEN_EXPERIMENT_REASON: &str =
    "streams that stop after about a minute without a PO token";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AdaptiveFormat {
    pub url: Option<String>,
    /// Whether `drmFamilies` is present and truthy.
    pub has_drm_families: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerResponse {
    pub playability_status: Option<String>,
    pub playability_reason: Option<String>,
    pub video_id: Option<String>,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub is_post_live_dvr: bool,
    /// `None` when `streamingData.adaptiveFormats` is not an array.
    pub adaptive_formats: Option<Vec<AdaptiveFormat>>,
}

fn is_in_streams_token_experiment(format: &AdaptiveFormat) -> bool {
    let Some(url) = format.url.as_deref() else {
        return false;
    };
    match url_hostname_and_param(url, "fexp") {
        Some((_, Some(fexp))) => fexp.split(',').any(|part| part == STREAMS_TOKEN_EXPERIMENT),
        _ => false,
    }
}

/// Returns why a visionOS `/player` response cannot provide a video's
/// streams; `None` when its streams can be used.
pub fn get_visionos_streams_fallback_reason(
    player_response: &PlayerResponse,
    video_id: &str,
) -> Option<String> {
    if player_response.playability_status.as_deref() != Some("OK") {
        return Some(format!(
            "playability status {}: {}",
            player_response
                .playability_status
                .as_deref()
                .unwrap_or("undefined"),
            player_response
                .playability_reason
                .as_deref()
                .unwrap_or("undefined")
        ));
    }
    if player_response.video_id.as_deref() != Some(video_id) {
        return Some("response for another video".to_string());
    }
    // Ongoing streams and premieres keep their SABR, HLS and DASH manifests.
    if player_response.is_live || player_response.is_upcoming || player_response.is_post_live_dvr {
        return Some("live or upcoming video".to_string());
    }
    let Some(formats) = player_response
        .adaptive_formats
        .as_deref()
        .filter(|formats| !formats.is_empty())
    else {
        return Some("no adaptive formats".to_string());
    };
    if formats.iter().any(|format| format.url.is_none()) {
        return Some("formats without a direct URL".to_string());
    }
    if formats.iter().any(|format| format.has_drm_families) {
        return Some("DRM protected formats".to_string());
    }
    if formats.iter().any(is_in_streams_token_experiment) {
        return Some(STREAMS_TOKEN_EXPERIMENT_REASON.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playable() -> PlayerResponse {
        PlayerResponse {
            playability_status: Some("OK".into()),
            video_id: Some("testVideo01".into()),
            adaptive_formats: Some(vec![AdaptiveFormat {
                // The control group of the experiment plays in full.
                url: Some(
                    "https://rr1---sn-test.googlevideo.com/videoplayback?c=VISIONOS&fexp=51565115%2C52227521"
                        .into(),
                ),
                has_drm_families: false,
            }]),
            ..Default::default()
        }
    }

    // Mirrors tests/unit/visionos-streams.test.mjs (the Watch-view refresh
    // half belongs to playbackRecovery, not this module).
    #[test]
    fn a_playable_visionos_response_provides_the_streams() {
        assert_eq!(
            get_visionos_streams_fallback_reason(&playable(), "testVideo01"),
            None
        );
    }

    #[test]
    fn unusable_responses_keep_the_web_streams() {
        let mut bot_check = playable();
        bot_check.playability_status = Some("LOGIN_REQUIRED".into());
        bot_check.playability_reason = Some("Sign in to confirm you’re not a bot".into());

        let mut live = playable();
        live.is_live = true;
        let mut premiere = playable();
        premiere.is_upcoming = true;
        let mut post_live = playable();
        post_live.is_post_live_dvr = true;

        let mut ciphered = playable();
        ciphered.adaptive_formats = Some(vec![AdaptiveFormat::default()]);
        let mut drm = playable();
        drm.adaptive_formats.as_mut().unwrap()[0].has_drm_families = true;
        let mut missing = playable();
        missing.adaptive_formats = None;
        let mut experiment = playable();
        experiment.adaptive_formats.as_mut().unwrap()[0].url = Some(
            "https://rr1---sn-test.googlevideo.com/videoplayback?c=VISIONOS&fexp=51565115%2C52227522"
                .into(),
        );

        let cases: Vec<(PlayerResponse, &str)> = vec![
            (bot_check, "testVideo01"),
            (playable(), "otherVideo1"),
            (live, "testVideo01"),
            (premiere, "testVideo01"),
            (post_live, "testVideo01"),
            (ciphered, "testVideo01"),
            (drm, "testVideo01"),
            (missing, "testVideo01"),
            (experiment, "testVideo01"),
        ];
        for (response, video_id) in &cases {
            assert!(
                get_visionos_streams_fallback_reason(response, video_id).is_some(),
                "{response:?}"
            );
        }
    }

    #[test]
    fn recognizes_visionos_stream_urls() {
        assert!(is_visionos_stream_url(Some(
            "https://rr1---sn-test.googlevideo.com/videoplayback?itag=137&c=VISIONOS"
        )));
        assert!(!is_visionos_stream_url(Some(
            "https://rr1---sn-test.googlevideo.com/videoplayback?itag=137&c=WEB"
        )));
        assert!(!is_visionos_stream_url(Some(
            "https://example.com/videoplayback?c=VISIONOS"
        )));
        assert!(!is_visionos_stream_url(None));
    }

    #[test]
    fn a_refused_video_only_plays_itself_through_the_web_streams_until_a_second_one() {
        let mut state = VisionOsStreamsState::default();
        let mut now = 1_000_000;

        let (all, _) = record_visionos_streams_refusal(&mut state, now, "oddVideo001", "refused");
        assert!(!all);
        assert!(!is_visionos_streams_enabled(
            &state,
            now,
            Some("oddVideo001")
        ));
        assert!(is_visionos_streams_enabled(
            &state,
            now,
            Some("otherVideo1")
        ));

        now += VISIONOS_STREAMS_RETRY_DELAY_MS - 1;
        let (all, _) = record_visionos_streams_refusal(&mut state, now, "oddVideo002", "refused");
        assert!(all);
        assert!(!is_visionos_streams_enabled(
            &state,
            now,
            Some("otherVideo1")
        ));

        now += VISIONOS_STREAMS_RETRY_DELAY_MS;
        assert!(is_visionos_streams_enabled(
            &state,
            now,
            Some("otherVideo1")
        ));
    }
}
