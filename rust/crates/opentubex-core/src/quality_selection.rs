//! Quality (resolution) selection, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/QualitySelection.js`.
//!
//! Caller boundary: the caller owns Shaka, the DOM menu and tiles,
//! i18n and track selection. It maps each Shaka video track to a
//! [`Track`] (resolving the codec family with
//! `getCodecFamily` in `helpers/player/videoCodecPreference.js`)
//! and applies the lists, labels and marks returned here. When a
//! video is available in several codecs, the codecs get a switcher
//! and the tiles list only the chosen codec's resolutions.

/// Same order as the preferred video codec setting.
pub const CODEC_ORDER: [&str; 4] = ["av01", "vp09", "avc1", "hvc1"];
/// The codecs that Shaka labels as Dolby Vision.
pub const DOLBY_VISION_CODECS: [&str; 7] = ["dvh1", "dvhe", "dvav", "dva1", "dav1", "dvc1", "dvi1"];

/// One video track, fields already mapped by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bandwidth: f64,
    pub frame_rate: Option<f64>,
    pub hdr: Option<String>,
    /// Codec family, as `getCodecFamily` returns it.
    pub codec_family: String,
    pub roles: Option<Vec<String>>,
    pub label: String,
    pub video_layout: Option<String>,
    pub pixel_aspect_ratio: Option<String>,
    pub active: bool,
}

#[must_use]
pub fn has_same_roles(a: Option<&[String]>, b: Option<&[String]>) -> bool {
    let roles_a = a.unwrap_or(&[]);
    let roles_b = b.unwrap_or(&[]);
    roles_a.len() == roles_b.len() && roles_a.iter().all(|role| roles_b.contains(role))
}

/// Whether every track label names the track's resolution, like
/// Twitch's "720p" or "1080p60" HLS renditions, rather than an
/// alternative video. Shaka only lists the tracks with the playing
/// track's label, which hides every other resolution then.
#[must_use]
pub fn has_resolution_labels(tracks: &[Track]) -> bool {
    let mut labels: Vec<&str> = Vec::new();
    for track in tracks {
        if !labels.contains(&track.label.as_str()) {
            labels.push(&track.label);
        }
    }
    labels.len() > 1
        && tracks.iter().all(|track| {
            let digits: String = track
                .label
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            !digits.is_empty()
                && track.label[digits.len()..].starts_with('p')
                && digits.parse::<u32>().ok() == track.height
        })
}

/// The distinct codec families present, in switcher order: known
/// codecs by [`CODEC_ORDER`], unknown ones after, in first-seen order.
#[must_use]
pub fn sorted_codecs(tracks: &[Track]) -> Vec<String> {
    let mut codecs: Vec<String> = Vec::new();
    for track in tracks {
        if !codecs.contains(&track.codec_family) {
            codecs.push(track.codec_family.clone());
        }
    }
    codecs.sort_by_key(|codec| {
        CODEC_ORDER
            .iter()
            .position(|known| known == codec)
            .unwrap_or(CODEC_ORDER.len())
    });
    codecs
}

/// The switcher button text for a codec family.
#[must_use]
pub fn codec_name(codec: &str) -> String {
    match codec {
        "av01" => "AV1".to_string(),
        "vp09" => "VP9".to_string(),
        "avc1" => "H.264".to_string(),
        "hvc1" => "HEVC".to_string(),
        other => other.to_uppercase(),
    }
}

/// The codec whose resolutions are listed: the current choice while
/// it exists, else the playing track's codec, else the first codec.
#[must_use]
pub fn selected_codec(
    current: Option<&str>,
    codecs: &[String],
    active: Option<&Track>,
) -> Option<String> {
    if let Some(current) = current {
        if codecs.iter().any(|codec| codec == current) {
            return Some(current.to_string());
        }
    }
    active
        .map(|track| track.codec_family.clone())
        .or_else(|| codecs.first().cloned())
}

/// Whether the frame rate is shown, decided across all codecs so a
/// resolution has the same name in every one.
#[must_use]
pub fn show_frame_rate(tracks: &[Track]) -> bool {
    let mut rates: Vec<i64> = Vec::new();
    for track in tracks {
        let rate = track.frame_rate.unwrap_or(0.0).round() as i64;
        if !rates.contains(&rate) {
            rates.push(rate);
        }
    }
    rates.len() > 1
}

/// The video tracks that Shaka lists, in the same order, as indices
/// into `tracks`: only the playing track's roles, duplicates removed
/// (first wins), tallest first, then highest bandwidth. Equal
/// heights, or a missing height on either side, order by bandwidth.
#[must_use]
pub fn listed_tracks(tracks: &[Track]) -> Vec<usize> {
    let selected = tracks.iter().find(|track| track.active);
    let mut indices: Vec<usize> = tracks
        .iter()
        .enumerate()
        .filter(|(index, track)| {
            if let Some(selected) = selected {
                if !has_same_roles(selected.roles.as_deref(), track.roles.as_deref()) {
                    return false;
                }
            }
            tracks.iter().position(|other| {
                other.height == track.height
                    && other.bandwidth == track.bandwidth
                    && other.frame_rate == track.frame_rate
                    && other.hdr == track.hdr
                    && other.video_layout == track.video_layout
                    && has_same_roles(other.roles.as_deref(), track.roles.as_deref())
                    && other.codec_family == track.codec_family
            }) == Some(*index)
        })
        .map(|(index, _)| index)
        .collect();
    indices.sort_by(|&a, &b| {
        let (a, b) = (&tracks[a], &tracks[b]);
        match (a.height, b.height) {
            (Some(ha), Some(hb)) if ha != hb => hb.cmp(&ha),
            _ => b.bandwidth.total_cmp(&a.bandwidth),
        }
    });
    indices
}

#[must_use]
pub fn has_square_pixels(pixel_aspect_ratio: Option<&str>) -> bool {
    let Some(ratio) = pixel_aspect_ratio.filter(|ratio| !ratio.is_empty()) else {
        return true;
    };
    let mut parts = ratio.split(':');
    let x: f64 = parts
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or(f64::NAN);
    let y: f64 = parts
        .next()
        .map_or(1.0, |part| part.parse().unwrap_or(f64::NAN));
    x == y
}

/// The height that names a track, measured against a 16:9 frame like
/// Shaka's labels and marks, so video with cropped black bars keeps
/// its name. Only video with square pixels is portrait when taller
/// than wide.
#[must_use]
pub fn resolution_height(track: &Track) -> u32 {
    let (width, height) = match (track.width, track.height) {
        (Some(width), Some(height)) => (width, height),
        _ => return 0,
    };
    let (width, height) =
        if height > width && has_square_pixels(track.pixel_aspect_ratio.as_deref()) {
            (height, width)
        } else {
            (width, height)
        };
    height.max((f64::from(width) * 9.0 / 16.0).round() as u32)
}

#[must_use]
pub fn format_bandwidth(bandwidth: f64) -> String {
    if bandwidth >= 1e6 {
        let text = format!("{:.1}", bandwidth / 1e6);
        format!("{} Mbps", text.strip_suffix(".0").unwrap_or(&text))
    } else {
        format!("{} Kbps", (bandwidth / 1e3).floor() as i64)
    }
}

/// Shaka's resolution label, but only telling the tracks of one
/// codec apart: `tracks` is that codec's list.
#[must_use]
pub fn track_label(track: &Track, tracks: &[Track], show_frame_rate: bool) -> String {
    if track.height.is_none()
        || track.height == Some(0)
        || track.width.is_none()
        || track.width == Some(0)
    {
        return if track.bandwidth != 0.0 {
            format_bandwidth(track.bandwidth)
        } else {
            "Unknown".to_string()
        };
    }
    let mut label = format!("{}p", resolution_height(track));
    let frame_rate = track.frame_rate.unwrap_or(0.0).round() as i64;
    if show_frame_rate && frame_rate > 30 {
        label.push_str(&frame_rate.to_string());
    }
    if DOLBY_VISION_CODECS.contains(&track.codec_family.as_str()) {
        label.push_str(" Dolby Vision");
    } else if matches!(track.hdr.as_deref(), Some("PQ" | "HLG")) {
        label.push_str(" HDR");
    }
    if track.codec_family == "lvc1" {
        label.push_str(" LCEVC");
    }
    if track
        .video_layout
        .as_deref()
        .is_some_and(|layout| layout.contains("CH-STEREO"))
    {
        label.push_str(" 3D");
    }
    let is_same_resolution = |other: &Track| {
        !std::ptr::eq(other, track)
            && other.height == track.height
            && other.hdr == track.hdr
            && other.frame_rate.unwrap_or(0.0).round() as i64 == frame_rate
    };
    if tracks.iter().any(is_same_resolution)
        && !tracks
            .iter()
            .any(|other| is_same_resolution(other) && other.bandwidth == track.bandwidth)
    {
        label.push_str(&format!(" ({})", format_bandwidth(track.bandwidth)));
    }
    label
}

/// Shaka's HD and 4K marks. `quality_marks` maps height thresholds
/// to mark text, as Shaka's config does; a missing mark reads as
/// empty here.
#[must_use]
pub fn quality_mark(track: &Track, quality_marks: &[(u32, &str)]) -> String {
    if track.width.is_none()
        || track.width == Some(0)
        || track.height.is_none()
        || track.height == Some(0)
    {
        return String::new();
    }
    let height = resolution_height(track);
    if height >= 8640 {
        return format!("{height}p");
    }
    for threshold in [4320, 2160, 1440, 1080, 720] {
        if height >= threshold {
            return quality_marks
                .iter()
                .find(|(mark_height, _)| *mark_height == threshold)
                .map_or_else(String::new, |(_, mark)| (*mark).to_string());
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(height: u32, bandwidth: f64, codec: &str) -> Track {
        Track {
            width: Some(height * 16 / 9),
            height: Some(height),
            bandwidth,
            frame_rate: Some(30.0),
            hdr: None,
            codec_family: codec.to_string(),
            roles: None,
            label: String::new(),
            video_layout: None,
            pixel_aspect_ratio: None,
            active: false,
        }
    }

    #[test]
    fn codecs_sort_and_name() {
        let tracks = vec![
            track(720, 1e6, "avc1"),
            track(720, 1e6, "zzzz"),
            track(1080, 2e6, "av01"),
        ];
        assert_eq!(sorted_codecs(&tracks), ["av01", "avc1", "zzzz"]);
        assert_eq!(codec_name("vp09"), "VP9");
        assert_eq!(codec_name("lvc1"), "LVC1");
        let codecs = sorted_codecs(&tracks);
        assert_eq!(
            selected_codec(Some("avc1"), &codecs, None).as_deref(),
            Some("avc1")
        );
        assert_eq!(
            selected_codec(Some("vp09"), &codecs, Some(&tracks[0])).as_deref(),
            Some("avc1")
        );
        assert_eq!(selected_codec(None, &codecs, None).as_deref(), Some("av01"));
    }

    #[test]
    fn listed_tracks_dedupe_roles_and_sort() {
        let mut active = track(720, 1e6, "av01");
        active.active = true;
        active.roles = Some(vec!["main".to_string()]);
        let mut other_role = track(1080, 5e6, "av01");
        other_role.roles = Some(vec!["alt".to_string()]);
        let tracks = vec![
            track(360, 5e5, "av01"),
            active.clone(),
            active,
            other_role,
            track(1080, 4e6, "av01"),
        ];
        // The duplicate and the other-role track drop out; the
        // role-less tracks stay only if roles match the active one,
        // so they drop too.
        assert_eq!(listed_tracks(&tracks), [1]);

        let tracks = vec![
            track(360, 5e5, "av01"),
            track(1080, 4e6, "av01"),
            track(720, 2e6, "av01"),
        ];
        assert_eq!(listed_tracks(&tracks), [1, 2, 0]);
    }

    #[test]
    fn resolution_labels() {
        let mut a = track(720, 1e6, "av01");
        a.label = "720p60".to_string();
        let mut b = track(1080, 2e6, "av01");
        b.label = "1080p".to_string();
        assert!(has_resolution_labels(&[a.clone(), b.clone()]));
        b.label = "1080p".to_string();
        a.label = "720p".to_string();
        assert!(has_resolution_labels(&[a.clone(), b.clone()]));
        a.label = "main".to_string();
        assert!(!has_resolution_labels(&[a, b]));
    }

    #[test]
    fn labels_marks_and_bandwidth() {
        assert_eq!(format_bandwidth(2_500_000.0), "2.5 Mbps");
        assert_eq!(format_bandwidth(2_000_000.0), "2 Mbps");
        assert_eq!(format_bandwidth(850_999.0), "850 Kbps");

        let mut cropped = track(720, 1e6, "av01");
        cropped.width = Some(1920);
        cropped.height = Some(800);
        assert_eq!(resolution_height(&cropped), 1080);
        assert_eq!(
            track_label(&cropped, std::slice::from_ref(&cropped), false),
            "1080p"
        );

        let mut portrait = track(1920, 1e6, "av01");
        portrait.width = Some(1080);
        portrait.height = Some(1920);
        assert_eq!(resolution_height(&portrait), 1080);
        portrait.pixel_aspect_ratio = Some("2:1".to_string());
        assert_eq!(resolution_height(&portrait), 1920);

        let mut hdr = track(2160, 10e6, "dvh1");
        hdr.frame_rate = Some(59.94);
        assert_eq!(
            track_label(&hdr, std::slice::from_ref(&hdr), true),
            "2160p60 Dolby Vision"
        );
        hdr.codec_family = "av01".to_string();
        hdr.hdr = Some("PQ".to_string());
        assert_eq!(
            track_label(&hdr, std::slice::from_ref(&hdr), false),
            "2160p HDR"
        );

        let marks = [(2160, "4K"), (1080, "HD"), (720, "HD")];
        assert_eq!(quality_mark(&hdr, &marks), "4K");
        assert_eq!(quality_mark(&track(480, 1e6, "av01"), &marks), "");
        assert_eq!(quality_mark(&track(8640, 1e6, "av01"), &marks), "8640p");

        let mut unknown = track(0, 0.0, "av01");
        unknown.width = None;
        unknown.height = None;
        assert_eq!(track_label(&unknown, &[], false), "Unknown");
        unknown.bandwidth = 1_500_000.0;
        assert_eq!(track_label(&unknown, &[], false), "1.5 Mbps");
    }

    #[test]
    fn same_resolution_bandwidth_suffix() {
        let a = track(720, 1e6, "av01");
        let b = track(720, 2e6, "av01");
        let tracks = vec![a, b];
        assert_eq!(track_label(&tracks[0], &tracks, false), "720p (1 Mbps)");
        let same = vec![track(720, 1e6, "av01"), track(720, 1e6, "av01")];
        assert_eq!(track_label(&same[0], &same, false), "720p");
    }
}
