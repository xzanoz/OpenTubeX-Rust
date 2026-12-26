//! SABR protocol helpers, ported from
//! `src/renderer/helpers/player/sabrProtocol.js`.
//!
//! Caller boundary: the googlevideo UMP reader and protobuf codecs stay
//! with the caller. This module owns the pure decisions around them:
//! the response size budget, the UMP varint and format-id parsing, the
//! live head and cuepoint arithmetic, and the listener registry the
//! transport and manifest parser share (the caller keeps the two
//! registries and invokes the listeners `publish` returns). Tests
//! mirror `tests/unit/sabr-protocol.test.mjs` where it covers this
//! file, and otherwise follow the branches of the source.

// Application safety budget, not a protocol maximum. A response supplies
// one requested segment; leave ample room for high-bitrate media while
// bounding retained payloads and the copy used to assemble the completed
// segment.
pub const MAX_SABR_RESPONSE_BYTES: u64 = 128 * 1024 * 1024;

/// Whether a declared UMP part exceeds the response budget. The reader
/// rejects an oversized part once its payload starts, instead of
/// buffering it.
pub fn sabr_part_exceeds_limit(total_size: u64) -> bool {
    total_size > MAX_SABR_RESPONSE_BYTES
}

/// Reads the UMP varint that starts MEDIA and MEDIA_END parts. Header
/// IDs can exceed one byte, so the first byte alone is not the ID.
/// Returns the value and its length, or `None` when the buffer ends
/// inside the varint, where the JavaScript throws.
pub fn read_ump_var_int(buffer: &[u8]) -> Option<(u64, usize)> {
    let first = *buffer.first()?;
    let length = if first < 0x80 {
        1
    } else if first < 0xc0 {
        2
    } else if first < 0xe0 {
        3
    } else if first < 0xf0 {
        4
    } else {
        5
    };
    if buffer.len() < length {
        return None;
    }
    let mut value = if length == 5 {
        0
    } else {
        u64::from(first & (0xff >> length))
    };
    let mut shift = if length == 5 { 0 } else { 8 - length };
    for byte in &buffer[1..length] {
        value += u64::from(*byte) << shift;
        shift += 8;
    }
    Some((value, length))
}

/// A SABR format identity. Absent fields stay `None`, as googlevideo
/// leaves them undefined, also in received headers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SabrFormatId {
    pub itag: Option<i64>,
    pub last_modified: Option<String>,
    pub xtags: Option<String>,
}

/// JavaScript `parseInt` without a radix: leading space, an optional
/// sign, then digits; `None` where it yields `NaN`.
fn parse_int(value: &str) -> Option<i64> {
    let value = value.trim_start_matches(|c: char| c.is_whitespace());
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    // A `0x` prefix reads as hexadecimal.
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        let taken: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        return i64::from_str_radix(&taken, 16).ok().map(|n| sign * n);
    }
    let taken: String = digits.chars().take_while(|c| c.is_ascii_digit()).collect();
    if taken.is_empty() {
        return None;
    }
    taken.parse::<i64>().ok().map(|n| sign * n)
}

/// JavaScript `String.slice` with possibly negative bounds, on the
/// byte positions `indexOf` reports for ASCII separators. The format
/// IDs this parses are ASCII; a bound inside a multi-byte character
/// clamps to its start instead of splitting it.
fn js_slice(value: &str, start: i64, end: i64) -> String {
    let len = value.len() as i64;
    let clamp = |bound: i64| {
        let bound = if bound < 0 { len + bound } else { bound };
        bound.clamp(0, len) as usize
    };
    let (start, end) = (clamp(start), clamp(end));
    if start >= end {
        return String::new();
    }
    let start = (0..=start)
        .rev()
        .find(|index| value.is_char_boundary(*index))
        .unwrap_or(0);
    let end = (end..=value.len())
        .find(|index| value.is_char_boundary(*index))
        .unwrap_or(value.len());
    value[start..end].to_string()
}

pub fn parse_sabr_format_id(format_id: &str) -> SabrFormatId {
    // xtags can contain hyphens, so only the first two separators are
    // structural.
    let first_separator = format_id.find('-').map_or(-1, |index| index as i64);
    let second_separator = if first_separator < 0 {
        format_id.find('-').map_or(-1, |index| index as i64)
    } else {
        format_id[first_separator as usize + 1..]
            .find('-')
            .map_or(-1, |index| first_separator + 1 + index as i64)
    };
    let xtags = js_slice(format_id, second_separator + 1, format_id.len() as i64);
    SabrFormatId {
        itag: parse_int(&js_slice(format_id, 0, first_separator)),
        last_modified: Some(js_slice(format_id, first_separator + 1, second_separator)),
        xtags: (!xtags.is_empty()).then_some(xtags),
    }
}

/// googlevideo leaves fields the server omits undefined, which in proto3
/// means zero. Live media headers omit the zero lastModified, for
/// example.
pub fn is_same_sabr_format(received: Option<&SabrFormatId>, requested: &SabrFormatId) -> bool {
    received.map(|format| format.itag) == Some(requested.itag)
        && received
            .and_then(|format| format.last_modified.as_deref())
            .unwrap_or("0")
            == requested.last_modified.as_deref().unwrap_or("0")
        && received
            .and_then(|format| format.xtags.as_deref())
            .unwrap_or("")
            == requested.xtags.as_deref().unwrap_or("")
}

/// The response shape Shaka expects for an abandoned request. The
/// caller pairs it with the original request object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbandonedSabrResponse {
    pub uri: String,
    pub original_uri: String,
    pub data_len: usize,
    pub status: u16,
    pub from_cache: bool,
    pub time_ms: u64,
}

pub fn create_abandoned_sabr_response(uri: &str) -> AbandonedSabrResponse {
    AbandonedSabrResponse {
        uri: uri.to_string(),
        original_uri: uri.to_string(),
        data_len: 0,
        status: 200,
        from_cache: false,
        time_ms: 0,
    }
}

/// Asks SABR for the live head, as YouTube's player does when it joins
/// a stream: `String(Number.MAX_SAFE_INTEGER)`.
pub const SABR_LIVE_HEAD_TIME_MS: &str = "9007199254740991";

/// Ongoing streams and premieres, by the URL's `source` parameter.
pub fn is_sabr_live_broadcast_url(url: &str) -> bool {
    let Some(query) = url.split(['?', '#']).nth(1) else {
        return false;
    };
    if !url.contains('?') {
        return false;
    }
    let query = query.split('#').next().unwrap_or("");
    query.split('&').any(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        decode_query_component(key) == "source"
            && matches!(
                decode_query_component(value).as_str(),
                "yt_live_broadcast" | "yt_premiere_broadcast"
            )
    })
}

fn decode_query_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The live head the server reported.
#[derive(Debug, Clone, PartialEq)]
pub struct SabrLiveHead {
    /// Newest segment the server can deliver.
    pub sequence_number: f64,
    /// Media start time of that segment.
    pub time_ms: f64,
    pub min_seekable_time_ms: f64,
    pub max_seekable_time_ms: f64,
    /// Local time when the head was reported.
    pub received_at_ms: f64,
}

/// The `SabrLiveMetadata` fields the head reads, as the protobuf
/// decoder hands them over: tick counts as decimal strings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SabrLiveMetadata {
    pub head_sequence_number: Option<String>,
    pub head_time_ms: Option<String>,
    pub min_seekable_time_ticks: Option<String>,
    pub min_seekable_timescale: Option<f64>,
    pub max_seekable_time_ticks: Option<String>,
    pub max_seekable_timescale: Option<f64>,
}

/// JavaScript `Number(value)` for the decimal strings protobuf fields
/// carry: absent is `NaN`, empty is zero.
fn js_number(value: Option<&str>) -> f64 {
    match value {
        None => f64::NAN,
        Some(text) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else {
                text.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
    }
}

fn ticks_to_ms(ticks: Option<&str>, timescale: Option<f64>) -> Option<f64> {
    let value = js_number(ticks);
    match (ticks, timescale) {
        (Some(ticks), Some(timescale))
            if !ticks.is_empty() && timescale > 0.0 && value.is_finite() =>
        {
            Some(value * 1000.0 / timescale)
        }
        _ => None,
    }
}

pub fn parse_sabr_live_head(
    live_metadata: &SabrLiveMetadata,
    received_at_ms: f64,
) -> Option<SabrLiveHead> {
    let sequence_number = js_number(live_metadata.head_sequence_number.as_deref());
    let time_ms = js_number(live_metadata.head_time_ms.as_deref());
    let safe_integer = sequence_number.is_finite()
        && sequence_number.fract() == 0.0
        && sequence_number.abs() <= 9_007_199_254_740_991.0;
    // A negative or past-safe-integer time cannot round-trip
    // through the JSON head or the player's arithmetic, and
    // tick math can overflow to infinity on a tiny timescale:
    // fall back to the head time instead of encoding "inf".
    let usable_time =
        |time: f64| time.is_finite() && (0.0..=9_007_199_254_740_991.0).contains(&time);
    if !safe_integer
        || sequence_number <= 0.0
        || !usable_time(time_ms)
        || time_ms <= 0.0
        || !received_at_ms.is_finite()
        || received_at_ms < 0.0
    {
        return None;
    }
    let seekable = |ticks: Option<&str>, timescale: Option<f64>| {
        ticks_to_ms(ticks, timescale)
            .filter(|time| usable_time(*time))
            .unwrap_or(time_ms)
    };
    Some(SabrLiveHead {
        sequence_number,
        time_ms,
        min_seekable_time_ms: seekable(
            live_metadata.min_seekable_time_ticks.as_deref(),
            live_metadata.min_seekable_timescale,
        ),
        max_seekable_time_ms: seekable(
            live_metadata.max_seekable_time_ticks.as_deref(),
            live_metadata.max_seekable_timescale,
        ),
        received_at_ms,
    })
}

/// The SABR transport sees every live head and delivered segment, while
/// the manifest parser keeps the timeline. Both share the player's
/// unique scheme. Listeners are identified by the id `on` returns;
/// `publish` hands back the ids to invoke, in registration order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SabrLiveEvents {
    listeners: Vec<(String, Vec<u64>)>,
    next_id: u64,
}

impl SabrLiveEvents {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a listener for `scheme` and returns its id, which
    /// removes it again, as the JavaScript unsubscribe does.
    pub fn on(&mut self, scheme: &str) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        match self.listeners.iter_mut().find(|(name, _)| name == scheme) {
            Some((_, ids)) => ids.push(id),
            None => self.listeners.push((scheme.to_string(), vec![id])),
        }
        id
    }

    pub fn remove(&mut self, scheme: &str, id: u64) {
        if let Some(position) = self.listeners.iter().position(|(name, _)| name == scheme) {
            self.listeners[position].1.retain(|known| *known != id);
            if self.listeners[position].1.is_empty() {
                self.listeners.remove(position);
            }
        }
    }

    /// The listener ids a value published on `scheme` reaches.
    pub fn publish(&self, scheme: &str) -> Vec<u64> {
        self.listeners
            .iter()
            .find(|(name, _)| name == scheme)
            .map(|(_, ids)| ids.clone())
            .unwrap_or_default()
    }
}

/// `JSON.stringify` of the head, in the field order the object is
/// built in.
pub fn encode_sabr_live_head(head: &SabrLiveHead) -> Vec<u8> {
    format!(
        "{{\"sequenceNumber\":{},\"timeMs\":{},\"minSeekableTimeMs\":{},\"maxSeekableTimeMs\":{},\"receivedAtMs\":{}}}",
        js_number_string(head.sequence_number),
        js_number_string(head.time_ms),
        js_number_string(head.min_seekable_time_ms),
        js_number_string(head.max_seekable_time_ms),
        js_number_string(head.received_at_ms),
    )
    .into_bytes()
}

/// `JSON.parse` of an encoded head; `None` where the JavaScript
/// throws or a field is not a number.
pub fn decode_sabr_live_head(data: &[u8]) -> Option<SabrLiveHead> {
    let text = std::str::from_utf8(data).ok()?.trim();
    if !text.starts_with('{') || !text.ends_with('}') {
        return None;
    }
    let field = |name: &str| -> Option<f64> {
        let at = text.find(&format!("\"{name}\""))? + name.len() + 2;
        let rest = text[at..].trim_start().strip_prefix(':')?.trim_start();
        let taken: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
            .collect();
        taken.parse::<f64>().ok()
    };
    let head = SabrLiveHead {
        sequence_number: field("sequenceNumber")?,
        time_ms: field("timeMs")?,
        min_seekable_time_ms: field("minSeekableTimeMs")?,
        max_seekable_time_ms: field("maxSeekableTimeMs")?,
        received_at_ms: field("receivedAtMs")?,
    };
    // `1e999` parses to infinity and a hand-built head can
    // carry negative times: neither is a usable live head.
    let usable = head.sequence_number > 0.0
        && head.sequence_number.fract() == 0.0
        && [
            head.sequence_number,
            head.time_ms,
            head.min_seekable_time_ms,
            head.max_seekable_time_ms,
        ]
        .iter()
        .all(|time| time.is_finite() && (0.0..=9_007_199_254_740_991.0).contains(time))
        && head.time_ms > 0.0
        && head.received_at_ms.is_finite()
        && head.received_at_ms >= 0.0;
    usable.then_some(head)
}

/// `String(number)` for the finite values a head carries.
fn js_number_string(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e21 {
        // Past i64::MAX an `as i64` cast saturates and would
        // print a different number than the head carries.
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

/// The segment duration of a live stream, in seconds: the largest
/// positive `target_duration_sec` among the formats.
pub fn get_sabr_live_target_duration(durations: &[Option<f64>]) -> Option<f64> {
    durations
        .iter()
        .filter_map(|duration| *duration)
        .filter(|duration| duration.is_finite() && *duration > 0.0)
        .reduce(f64::max)
}

/// One ad break of a CUEPOINT_LIST part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrCuepoint {
    pub identifier: String,
    pub start_time_ms: i64,
    pub duration_ms: i64,
}

/// A decoded cuepoint entry, as the protobuf decoder hands it over.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SabrCuepointEntry {
    pub identifier: Option<String>,
    pub playhead_time_sec: Option<f64>,
    pub total_duration_sec: Option<f64>,
    pub time_range: Option<SabrCuepointTimeRange>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SabrCuepointTimeRange {
    pub timescale: Option<f64>,
    pub start_ticks: Option<f64>,
}

/// JavaScript `Math.round`: halves go toward positive infinity.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// Reads the ad breaks of a CUEPOINT_LIST part. Entries without a
/// cuepoint or a time range are skipped, so the caller passes `None`
/// for an entry that lacks its cuepoint.
pub fn parse_sabr_cuepoints(entries: &[Option<SabrCuepointEntry>]) -> Vec<SabrCuepoint> {
    let mut cuepoints = Vec::new();
    for entry in entries.iter().flatten() {
        let Some(time_range) = &entry.time_range else {
            continue;
        };
        let timescale = match time_range.timescale {
            Some(timescale) if timescale != 0.0 => timescale,
            _ => 1000.0,
        };
        let start_time_ms = ((time_range.start_ticks.unwrap_or(0.0) / timescale
            - entry.playhead_time_sec.unwrap_or(0.0))
            * 1000.0)
            .floor();
        let duration_ms = js_round(entry.total_duration_sec.unwrap_or(0.0) * 1000.0);
        let identifier = entry.identifier.clone().unwrap_or_default();
        // Non-finite or out-of-timeline values would cast to
        // saturated i64 extremes naming a cuepoint at the end
        // of time; the net parser skips them too.
        let in_timeline = |value: f64| value.is_finite() && value.abs() <= 9_007_199_254_740_991.0;
        if identifier.len() > 256 || !in_timeline(start_time_ms) || !in_timeline(duration_ms) {
            continue;
        }
        cuepoints.push(SabrCuepoint {
            identifier,
            start_time_ms: start_time_ms as i64,
            duration_ms: duration_ms as i64,
        });
    }
    cuepoints
}

/// How the client handled an ad break, for the next SABR request. Like
/// YouTube's player when it throttles ad requests, this skips the ad:
/// the state is `AdState.RATECONTROL_CLIENT`, which the caller maps to
/// the protobuf enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsapPlaybackInfo {
    pub ad_cpns: Vec<String>,
    pub cuepoint_id: String,
    pub state: &'static str,
    pub start_time_ms: String,
    pub duration_ms: String,
}

pub fn create_ssap_playback_infos<'a>(
    cuepoints: impl IntoIterator<Item = &'a SabrCuepoint>,
) -> Vec<SsapPlaybackInfo> {
    cuepoints
        .into_iter()
        .map(|cuepoint| SsapPlaybackInfo {
            ad_cpns: Vec::new(),
            cuepoint_id: cuepoint.identifier.clone(),
            state: "RATECONTROL_CLIENT",
            start_time_ms: cuepoint.start_time_ms.to_string(),
            duration_ms: cuepoint.duration_ms.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_parts_exceed_the_budget() {
        assert!(!sabr_part_exceeds_limit(MAX_SABR_RESPONSE_BYTES));
        assert!(sabr_part_exceeds_limit(MAX_SABR_RESPONSE_BYTES + 1));
        assert!(!sabr_part_exceeds_limit(0));
    }

    #[test]
    fn ump_varints_read_each_length() {
        assert_eq!(read_ump_var_int(&[21]), Some((21, 1)));
        assert_eq!(read_ump_var_int(&[0x7f]), Some((127, 1)));
        // 300 as the UMP writer encodes it: two bytes, low bits first.
        assert_eq!(read_ump_var_int(&[0xac, 0x04]), Some((300, 2)));
        assert_eq!(read_ump_var_int(&[0x80, 0x01]), Some((64, 2)));
        assert_eq!(read_ump_var_int(&[0xc0, 0x01, 0x00]), Some((32, 3)));
        assert_eq!(read_ump_var_int(&[0xe0, 0x01, 0x00, 0x00]), Some((16, 4)));
        assert_eq!(
            read_ump_var_int(&[0xf0, 0xff, 0xff, 0xff, 0xff]),
            Some((u64::from(u32::MAX), 5))
        );
        assert_eq!(read_ump_var_int(&[]), None);
        assert_eq!(read_ump_var_int(&[0xac]), None);
        assert_eq!(read_ump_var_int(&[0xf0, 0x01]), None);
    }

    #[test]
    fn format_ids_keep_hyphens_inside_xtags() {
        assert_eq!(
            parse_sabr_format_id("251-1720000000000-acont=dubbed-auto:lang=ar"),
            SabrFormatId {
                itag: Some(251),
                last_modified: Some("1720000000000".to_string()),
                xtags: Some("acont=dubbed-auto:lang=ar".to_string()),
            }
        );
        assert_eq!(
            parse_sabr_format_id("140-1700000000000-"),
            SabrFormatId {
                itag: Some(140),
                last_modified: Some("1700000000000".to_string()),
                xtags: None,
            }
        );
        // Missing separators slice the way the JavaScript does.
        assert_eq!(
            parse_sabr_format_id("251"),
            SabrFormatId {
                itag: Some(25),
                last_modified: Some("25".to_string()),
                xtags: Some("251".to_string()),
            }
        );
        assert_eq!(parse_sabr_format_id("x-1-y").itag, None);
    }

    #[test]
    fn same_format_treats_absent_fields_as_zero() {
        let requested = SabrFormatId {
            itag: Some(251),
            last_modified: Some("0".to_string()),
            xtags: None,
        };
        let received = SabrFormatId {
            itag: Some(251),
            last_modified: None,
            xtags: Some(String::new()),
        };
        assert!(is_same_sabr_format(Some(&received), &requested));
        assert!(!is_same_sabr_format(None, &requested));
        let other = SabrFormatId {
            itag: Some(140),
            ..received.clone()
        };
        assert!(!is_same_sabr_format(Some(&other), &requested));
    }

    #[test]
    fn abandoned_response_shape() {
        let response = create_abandoned_sabr_response("sabr1:video");
        assert_eq!(response.uri, "sabr1:video");
        assert_eq!(response.original_uri, "sabr1:video");
        assert_eq!(response.data_len, 0);
        assert_eq!(response.status, 200);
        assert!(!response.from_cache);
        assert_eq!(response.time_ms, 0);
    }

    #[test]
    fn live_broadcast_urls() {
        assert!(is_sabr_live_broadcast_url(
            "https://example.invalid/videoplayback?source=yt_live_broadcast&x=1"
        ));
        assert!(is_sabr_live_broadcast_url(
            "https://example.invalid/v?source=yt_premiere_broadcast"
        ));
        assert!(!is_sabr_live_broadcast_url(
            "https://example.invalid/v?source=yt_otf_broadcast"
        ));
        assert!(!is_sabr_live_broadcast_url("https://example.invalid/v"));
        assert!(!is_sabr_live_broadcast_url(
            "https://example.invalid/v#source=yt_live_broadcast"
        ));
    }

    #[test]
    fn live_heads_parse_and_reject() {
        let metadata = SabrLiveMetadata {
            head_sequence_number: Some("42".to_string()),
            head_time_ms: Some("120000".to_string()),
            min_seekable_time_ticks: Some("90000".to_string()),
            min_seekable_timescale: Some(1000.0),
            max_seekable_time_ticks: Some("240".to_string()),
            max_seekable_timescale: Some(2.0),
        };
        assert_eq!(
            parse_sabr_live_head(&metadata, 999.0),
            Some(SabrLiveHead {
                sequence_number: 42.0,
                time_ms: 120000.0,
                min_seekable_time_ms: 90000.0,
                max_seekable_time_ms: 120000.0,
                received_at_ms: 999.0,
            })
        );
        // Unusable seekable ranges fall back to the head time.
        let bare = SabrLiveMetadata {
            head_sequence_number: Some("1".to_string()),
            head_time_ms: Some("5000".to_string()),
            min_seekable_time_ticks: Some(String::new()),
            min_seekable_timescale: Some(1000.0),
            max_seekable_time_ticks: Some("10".to_string()),
            max_seekable_timescale: Some(0.0),
        };
        let head = parse_sabr_live_head(&bare, 0.0).unwrap();
        assert_eq!(head.min_seekable_time_ms, 5000.0);
        assert_eq!(head.max_seekable_time_ms, 5000.0);

        for bad in ["0", "-3", "1.5", "9007199254740992", "soon"] {
            let metadata = SabrLiveMetadata {
                head_sequence_number: Some(bad.to_string()),
                head_time_ms: Some("1".to_string()),
                ..Default::default()
            };
            assert_eq!(parse_sabr_live_head(&metadata, 0.0), None, "{bad}");
        }
        assert_eq!(
            parse_sabr_live_head(&SabrLiveMetadata::default(), 0.0),
            None
        );
    }

    #[test]
    fn live_events_reach_only_their_scheme() {
        let mut events = SabrLiveEvents::new();
        let first = events.on("sabr1:");
        let second = events.on("sabr1:");
        let other = events.on("sabr2:");
        assert_eq!(events.publish("sabr1:"), vec![first, second]);
        assert_eq!(events.publish("sabr2:"), vec![other]);
        assert!(events.publish("sabr3:").is_empty());
        events.remove("sabr1:", first);
        assert_eq!(events.publish("sabr1:"), vec![second]);
        events.remove("sabr1:", second);
        assert!(events.publish("sabr1:").is_empty());
        // Removing twice or under another scheme changes nothing.
        events.remove("sabr1:", second);
        events.remove("sabr2:", second);
        assert_eq!(events.publish("sabr2:"), vec![other]);
    }

    #[test]
    fn live_heads_round_trip_through_json() {
        let head = SabrLiveHead {
            sequence_number: 42.0,
            time_ms: 120000.5,
            min_seekable_time_ms: 90000.0,
            max_seekable_time_ms: 240000.0,
            received_at_ms: 999.0,
        };
        let encoded = encode_sabr_live_head(&head);
        assert_eq!(
            String::from_utf8(encoded.clone()).unwrap(),
            "{\"sequenceNumber\":42,\"timeMs\":120000.5,\"minSeekableTimeMs\":90000,\"maxSeekableTimeMs\":240000,\"receivedAtMs\":999}"
        );
        assert_eq!(decode_sabr_live_head(&encoded), Some(head));
        assert_eq!(decode_sabr_live_head(b"not json"), None);
        assert_eq!(decode_sabr_live_head(b"{\"sequenceNumber\":1}"), None);
        assert_eq!(
            decode_sabr_live_head(
                b"{\"sequenceNumber\":1,\"timeMs\":1e999,\"minSeekableTimeMs\":0,\"maxSeekableTimeMs\":0,\"receivedAtMs\":0}"
            ),
            None
        );
        let bad = SabrLiveMetadata {
            head_sequence_number: Some("1".into()),
            head_time_ms: Some("-5".into()),
            ..SabrLiveMetadata::default()
        };
        assert_eq!(parse_sabr_live_head(&bad, 0.0), None);
    }

    #[test]
    fn target_duration_is_the_largest_positive() {
        assert_eq!(
            get_sabr_live_target_duration(&[Some(5.0), None, Some(10.0), Some(0.0)]),
            Some(10.0)
        );
        assert_eq!(get_sabr_live_target_duration(&[]), None);
        assert_eq!(
            get_sabr_live_target_duration(&[None, Some(-1.0), Some(f64::NAN)]),
            None
        );
    }

    #[test]
    fn cuepoints_skip_incomplete_entries() {
        let entries = vec![
            None,
            Some(SabrCuepointEntry {
                identifier: Some("ad1".to_string()),
                playhead_time_sec: Some(2.5),
                total_duration_sec: Some(15.0005),
                time_range: Some(SabrCuepointTimeRange {
                    timescale: Some(90000.0),
                    start_ticks: Some(90000.0 * 62.5),
                }),
            }),
            Some(SabrCuepointEntry {
                identifier: None,
                playhead_time_sec: None,
                total_duration_sec: None,
                time_range: Some(SabrCuepointTimeRange {
                    timescale: None,
                    start_ticks: None,
                }),
            }),
            Some(SabrCuepointEntry::default()),
        ];
        assert_eq!(
            parse_sabr_cuepoints(&entries),
            vec![
                SabrCuepoint {
                    identifier: "ad1".to_string(),
                    start_time_ms: 60000,
                    duration_ms: 15001,
                },
                SabrCuepoint {
                    identifier: String::new(),
                    start_time_ms: 0,
                    duration_ms: 0,
                },
            ]
        );
    }

    #[test]
    fn cuepoints_skip_non_finite_times() {
        let entries = vec![Some(SabrCuepointEntry {
            identifier: Some("ad".into()),
            playhead_time_sec: Some(0.0),
            total_duration_sec: Some(f64::INFINITY),
            time_range: Some(SabrCuepointTimeRange {
                timescale: Some(1000.0),
                start_ticks: Some(0.0),
            }),
        })];
        assert!(parse_sabr_cuepoints(&entries).is_empty());
    }

    #[test]
    fn ssap_infos_skip_the_ad() {
        let cuepoints = [SabrCuepoint {
            identifier: "ad1".to_string(),
            start_time_ms: 60000,
            duration_ms: 15000,
        }];
        assert_eq!(
            create_ssap_playback_infos(&cuepoints),
            vec![SsapPlaybackInfo {
                ad_cpns: Vec::new(),
                cuepoint_id: "ad1".to_string(),
                state: "RATECONTROL_CLIENT",
                start_time_ms: "60000".to_string(),
                duration_ms: "15000".to_string(),
            }]
        );
    }
}
