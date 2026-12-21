//! Port of `src/renderer/helpers/player/liveManifest.js`.
//! The unit tests below mirror `tests/unit/live-manifest.test.mjs` and the
//! `getLiveDvrWindowSeconds` use in `tests/unit/live-manifest-selection.test.mjs`
//! (the manifest selection itself lives in `Watch.js`).

const MINIMUM_LIVE_DVR_WINDOW_SECONDS: i64 = 30;

/// Preserve missing DVR metadata instead of coercing it to false, as
/// YouTube.js does. `None` is a missing or non-boolean `isLiveDvrEnabled`.
pub fn get_live_dvr_enabled(is_live_dvr_enabled: Option<bool>) -> Option<bool> {
    is_live_dvr_enabled
}

pub fn has_limited_live_dvr_window(url: Option<&str>) -> bool {
    matches!(get_live_dvr_window_seconds(url), Some(duration) if duration <= MINIMUM_LIVE_DVR_WINDOW_SECONDS)
}

pub fn get_live_dvr_window_seconds(url: Option<&str>) -> Option<i64> {
    let url = url?;
    // /\/(?:manifest|playlist)_duration\/(\d+)\//
    for (index, _) in url.match_indices('/') {
        let rest = &url[index + 1..];
        for prefix in ["manifest_duration/", "playlist_duration/"] {
            if let Some(digits) = rest.strip_prefix(prefix) {
                let digit_count = digits.bytes().take_while(u8::is_ascii_digit).count();
                if digit_count > 0 && digits[digit_count..].starts_with('/') {
                    return digits[..digit_count].parse().ok();
                }
            }
        }
    }
    None
}

/// The WEB player response occasionally omits live manifests while the
/// parallel ANDROID response still contains one. The argument is the
/// response's `data.streamingData.hlsManifestUrl`, when present.
pub fn get_android_live_hls_manifest_url(hls_manifest_url: Option<&str>) -> Option<String> {
    get_android_live_manifest_url(hls_manifest_url)
}

/// Android can supply a DASH fallback for recently ended streams. The
/// argument is the response's `data.streamingData.dashManifestUrl`.
pub fn get_android_live_dash_manifest_url(dash_manifest_url: Option<&str>) -> Option<String> {
    get_android_live_manifest_url(dash_manifest_url)
}

fn get_android_live_manifest_url(manifest_url: Option<&str>) -> Option<String> {
    // `new URL(...)` plus `url.protocol === 'https:'`, returning
    // `url.toString()`: scheme and host lowercased, a bare host gains `/`.
    let manifest_url = manifest_url?;
    if manifest_url
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return None;
    }
    let (scheme, rest) = manifest_url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (Some(userinfo), host_port),
        None => (None, authority),
    };
    if host_port.is_empty() {
        return None;
    }
    let mut normalized = String::from("https://");
    if let Some(userinfo) = userinfo {
        normalized.push_str(userinfo);
        normalized.push('@');
    }
    normalized.push_str(&host_port.to_ascii_lowercase());
    let tail = &rest[authority_end..];
    if tail.is_empty() {
        normalized.push('/');
    } else if !tail.starts_with('/') {
        normalized.push('/');
        normalized.push_str(tail);
    } else {
        normalized.push_str(tail);
    }
    Some(normalized)
}

// Matches the rewind range of YouTube's own live DASH manifests. YouTube
// serves these segments even when a stream's DVR is disabled.
const LIVE_DASH_TIME_SHIFT_BUFFER_SECONDS: i64 = 4 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveHeadSegment {
    /// The newest available `sq` segment.
    pub sequence_number: i64,
    /// The media timestamp at which that segment starts, in milliseconds.
    pub media_time_ms: i64,
    /// When that segment was reported to be the newest, in epoch milliseconds.
    pub wall_time_ms: i64,
}

fn parse_header_number(value: Option<&str>) -> f64 {
    // Number(headers.get(...) ?? NaN): a missing header is NaN, an empty one
    // is 0, and surrounding whitespace is ignored.
    let Some(value) = value else {
        return f64::NAN;
    };
    let value = value.trim();
    if value.is_empty() {
        return 0.0;
    }
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        return i64::from_str_radix(hex, 16)
            .map(|number| number as f64)
            .unwrap_or(f64::NAN);
    }
    if value
        .chars()
        .any(|ch| ch.is_ascii_alphabetic() && !matches!(ch, 'e' | 'E'))
    {
        return f64::NAN;
    }
    value.parse().unwrap_or(f64::NAN)
}

/// Reads the newest segment of an ongoing stream from a googlevideo
/// response's `X-Head-Seqnum` and `X-Head-Time-Millis` headers.
pub fn get_live_head_segment(
    head_seqnum: Option<&str>,
    head_time_millis: Option<&str>,
    wall_time_ms: i64,
) -> Option<LiveHeadSegment> {
    let sequence_number = parse_header_number(head_seqnum);
    let media_time_ms = parse_header_number(head_time_millis);
    let safe = |value: f64| {
        value.is_finite()
            && value.fract() == 0.0
            && value.abs() <= 9_007_199_254_740_991.0
            && value >= 0.0
    };
    if !safe(sequence_number) || !safe(media_time_ms) {
        return None;
    }
    Some(LiveHeadSegment {
        sequence_number: sequence_number as i64,
        media_time_ms: media_time_ms as i64,
        wall_time_ms,
    })
}

/// `new Date(ms).toISOString()` for the timestamps a live manifest carries.
fn iso_string(epoch_ms: i64) -> String {
    let days = epoch_ms.div_euclid(86_400_000);
    let day_ms = epoch_ms.rem_euclid(86_400_000);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        day_ms / 3_600_000,
        day_ms / 60_000 % 60,
        day_ms / 1000 % 60,
        day_ms % 1000
    )
}

/// Turns youtubei.js's Post-Live-DVR manifest of `sq` segmented formats into
/// a live one. A segment timeline can only grow by refreshing the manifest,
/// which a data URL cannot do. A duration template lets shaka-player derive
/// the newest segment number from the clock instead, anchored so the head
/// segment ends now. `None` when the manifest does not have the expected
/// shape.
pub fn to_live_dash_manifest(
    manifest: &str,
    head: &LiveHeadSegment,
    segment_duration_seconds: f64,
) -> Option<String> {
    let duration_ms = (segment_duration_seconds * 1000.0).round() as i64;
    if duration_ms <= 0 {
        return None;
    }

    let segment_count = (head.sequence_number + 1)
        .min(LIVE_DASH_TIME_SHIFT_BUFFER_SECONDS * 1000 / duration_ms)
        .max(1);
    let start_number = head.sequence_number + 1 - segment_count;
    let presentation_time_offset = (head.media_time_ms - (segment_count - 1) * duration_ms).max(0);
    let seconds = |ms: i64| format!("PT{:.3}S", ms as f64 / 1000.0);

    // .replace(/ type="static"(?: mediaPresentationDuration="[^"]*")?/, ...)
    let mut live = String::with_capacity(manifest.len());
    match manifest.find(" type=\"static\"") {
        Some(index) => {
            live.push_str(&manifest[..index]);
            let mut rest = &manifest[index + " type=\"static\"".len()..];
            if let Some(after) = rest.strip_prefix(" mediaPresentationDuration=\"") {
                if let Some(end) = after.find('"') {
                    rest = &after[end + 1..];
                }
            }
            live.push_str(&format!(
                " type=\"dynamic\" availabilityStartTime=\"{}\" publishTime=\"{}\" timeShiftBufferDepth=\"{}\" maxSegmentDuration=\"{}\" suggestedPresentationDelay=\"{}\"",
                iso_string(head.wall_time_ms - segment_count * duration_ms),
                iso_string(head.wall_time_ms),
                seconds(LIVE_DASH_TIME_SHIFT_BUFFER_SECONDS * 1000),
                seconds(duration_ms),
                seconds(2 * duration_ms),
            ));
            live.push_str(rest);
        }
        None => live.push_str(manifest),
    }
    // .replace('<Period>', '<Period start="PT0S">')
    let live = live.replacen("<Period>", "<Period start=\"PT0S\">", 1);

    // .replaceAll(/<SegmentTemplate startNumber="\d+" timescale="1000"( media="[^"]*")><SegmentTimeline>.*?<\/SegmentTimeline><\/SegmentTemplate>/g, ...)
    let mut templates = 0;
    let mut result = String::with_capacity(live.len());
    let mut rest = live.as_str();
    loop {
        let Some(index) = rest.find("<SegmentTemplate startNumber=\"") else {
            result.push_str(rest);
            break;
        };
        let after = &rest[index + "<SegmentTemplate startNumber=\"".len()..];
        let digit_count = after.bytes().take_while(u8::is_ascii_digit).count();
        let replacement = (digit_count > 0)
            .then(|| after[digit_count..].strip_prefix("\" timescale=\"1000\""))
            .flatten()
            .and_then(|after| {
                let media_end = after.strip_prefix(" media=\"")?.find('"')? + " media=\"".len() + 1;
                let media = &after[..media_end];
                let timeline = after[media_end..].strip_prefix("><SegmentTimeline>")?;
                let end = timeline.find("</SegmentTimeline></SegmentTemplate>")?;
                Some((
                    media,
                    &timeline[end + "</SegmentTimeline></SegmentTemplate>".len()..],
                ))
            });
        match replacement {
            Some((media, tail)) => {
                templates += 1;
                result.push_str(&rest[..index]);
                result.push_str(&format!(
                    "<SegmentTemplate startNumber=\"{start_number}\" timescale=\"1000\" duration=\"{duration_ms}\" presentationTimeOffset=\"{presentation_time_offset}\"{media}/>"
                ));
                rest = tail;
            }
            None => {
                result.push_str(&rest[..index + 1]);
                rest = &rest[index + 1..];
            }
        }
    }

    if templates > 0
        && result.contains(" type=\"dynamic\"")
        && result.contains("<Period start=\"PT0S\">")
        && !result.contains("<SegmentTimeline")
    {
        Some(result)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_explicit_dvr_metadata_and_leaves_missing_metadata_unknown() {
        assert_eq!(get_live_dvr_enabled(Some(false)), Some(false));
        assert_eq!(get_live_dvr_enabled(Some(true)), Some(true));
        // undefined, null, {}, and { isLiveDvrEnabled: null }
        assert_eq!(get_live_dvr_enabled(None), None);
    }

    #[test]
    fn uses_the_android_hls_manifest_when_its_live_player_response_provides_one() {
        assert_eq!(
            get_android_live_hls_manifest_url(Some(
                "https://manifest.googlevideo.com/api/manifest/hls_variant/id/test"
            )),
            Some("https://manifest.googlevideo.com/api/manifest/hls_variant/id/test".to_string())
        );
    }

    #[test]
    fn rejects_missing_and_non_https_android_live_manifests() {
        assert_eq!(get_android_live_hls_manifest_url(None), None);
        assert_eq!(
            get_android_live_hls_manifest_url(Some("http://example.com/live.m3u8")),
            None
        );
        assert_eq!(get_android_live_dash_manifest_url(None), None);
        assert_eq!(
            get_android_live_dash_manifest_url(Some("http://example.com/live.mpd")),
            None
        );
    }

    #[test]
    fn reads_the_android_dash_fallback_independently_of_hls() {
        assert_eq!(
            get_android_live_dash_manifest_url(Some("https://example.com/post-live.mpd")),
            Some("https://example.com/post-live.mpd".to_string())
        );
    }

    #[test]
    fn reads_the_dvr_window_from_manifest_urls() {
        assert_eq!(
            get_live_dvr_window_seconds(Some("https://example.com/manifest_duration/30/live.m3u8")),
            Some(30)
        );
        assert_eq!(
            get_live_dvr_window_seconds(Some(
                "https://example.com/playlist_duration/21600/live.m3u8"
            )),
            Some(21600)
        );
        assert_eq!(get_live_dvr_window_seconds(None), None);
        assert!(has_limited_live_dvr_window(Some(
            "https://example.com/manifest_duration/30/live.m3u8"
        )));
        assert!(!has_limited_live_dvr_window(Some(
            "https://example.com/manifest_duration/21600/live.m3u8"
        )));
    }

    #[test]
    fn anchors_a_live_dash_manifest_of_sq_segments_at_the_head_segment() {
        // Date.parse('2026-11-09T14:00:00.000Z')
        let head =
            get_live_head_segment(Some("4100807"), Some("20503031733"), 1_794_232_800_000).unwrap();
        // The Post-Live-DVR manifest youtubei.js generates for these formats,
        // reduced to the parts the conversion rewrites.
        let manifest = concat!(
            "<MPD type=\"static\" mediaPresentationDuration=\"PT20503.317S\">",
            "<Period><AdaptationSet>",
            "<SegmentTemplate startNumber=\"0\" timescale=\"1000\" media=\"https://rr1---sn-test.googlevideo.com/videoplayback?itag=315&amp;live=1&amp;sq=$Number$\"><SegmentTimeline><S t=\"0\" d=\"5000\"/></SegmentTimeline></SegmentTemplate>",
            "</AdaptationSet><AdaptationSet>",
            "<SegmentTemplate startNumber=\"0\" timescale=\"1000\" media=\"https://rr1---sn-test.googlevideo.com/videoplayback?itag=140&amp;live=1&amp;sq=$Number$\"><SegmentTimeline><S t=\"0\" d=\"5000\"/></SegmentTimeline></SegmentTemplate>",
            "</AdaptationSet></Period></MPD>"
        );

        let live = to_live_dash_manifest(manifest, &head, 5.0).unwrap();

        // Four hours of 5 second segments, ending with the head segment when the head was read
        assert!(live.contains(
            " type=\"dynamic\" availabilityStartTime=\"2026-11-09T10:00:00.000Z\" publishTime=\"2026-11-09T14:00:00.000Z\" timeShiftBufferDepth=\"PT14400.000S\" "
        ));
        assert!(!live.contains("mediaPresentationDuration"));
        assert!(!live.contains("SegmentTimeline"));
        let templates: Vec<&str> = live
            .match_indices("<SegmentTemplate ")
            .map(|(index, _)| {
                let end = live[index..].find("/>").unwrap() + index + 2;
                &live[index..end]
            })
            .collect();
        assert_eq!(templates.len(), 2);
        for template in templates {
            assert!(template.contains(
                " startNumber=\"4097928\" timescale=\"1000\" duration=\"5000\" presentationTimeOffset=\"20488636733\" "
            ));
            assert!(template.contains("&amp;sq=$Number$\""));
        }
        // A young stream keeps growing into the full window, as the manifest is never refreshed
        let young = to_live_dash_manifest(
            manifest,
            &LiveHeadSegment {
                sequence_number: 120,
                media_time_ms: 600_000,
                ..head
            },
            5.0,
        )
        .unwrap();
        assert!(young.contains(" timeShiftBufferDepth=\"PT14400.000S\" "));
        assert!(young.contains(
            " startNumber=\"0\" timescale=\"1000\" duration=\"5000\" presentationTimeOffset=\"0\" "
        ));
    }
}
