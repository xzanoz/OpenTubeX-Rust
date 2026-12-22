//! Port of `src/renderer/helpers/player/loudnessNormalization.js`.
//!
//! Callers read each format's fields and compute its DASH and SABR IDs
//! (the `formatIds.js` helpers) into [`AudioFormatFacts`]; the IDs are
//! only read for formats with audio and a finite loudness. Loudness is
//! returned as ordered key/value pairs mirroring the JavaScript object,
//! whose keys are the IDs Shaka reports as `originalAudioId`. The parity
//! tests mirror `tests/unit/player-audio-output.test.mjs`.

/// YouTube reports how many decibels a video is louder than its playback
/// target. Like YouTube's player, this only turns loud videos down,
/// because raising quiet ones would clip without a limiter.
///
/// `None` stands for a JavaScript `null`, `undefined`, or non-number.
pub fn get_loudness_normalization_gain(loudness_db: Option<f64>) -> f64 {
    match loudness_db {
        Some(db) if db.is_finite() && db > 0.0 => 10f64.powf(-db / 20.0),
        _ => 1.0,
    }
}

/// The fields of one format the loudness map reads.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFormatFacts {
    pub has_audio: bool,
    /// `None` where `loudness_db` is not a number.
    pub loudness_db: Option<f64>,
    /// The DASH representation ID, as Shaka reports it.
    pub dash_id: String,
    /// The SABR format ID.
    pub sabr_id: String,
}

/// Dubbed and Stable Volume tracks have their own loudness, which
/// YouTube's player uses instead of the video's when
/// `enable_per_format_loudness` is set. The keys are the IDs Shaka
/// reports as `originalAudioId` for the DASH and SABR manifests, plus
/// the DASH ID without its itag for each audio track, which is empty
/// for the only track of a video without labeled tracks.
pub fn get_audio_format_loudness(
    formats: &[AudioFormatFacts],
    enable_per_format_loudness: bool,
) -> Vec<(String, f64)> {
    let mut loudness: Vec<(String, f64)> = Vec::new();
    if !enable_per_format_loudness {
        return loudness;
    }

    for format in formats {
        let Some(db) = format.loudness_db.filter(|db| db.is_finite()) else {
            continue;
        };
        if !format.has_audio {
            continue;
        }
        set(&mut loudness, format.dash_id.clone(), db);
        set(&mut loudness, format.sabr_id.clone(), db);
        // The first format of a track wins its track key (`??=` in
        // JavaScript); later formats of the track keep their own IDs.
        let track_id = get_audio_track_id(&format.dash_id);
        if !loudness.iter().any(|(key, _)| key == track_id) {
            loudness.push((track_id.to_owned(), db));
        }
    }
    loudness
}

/// yt-dlp can list itags of a track that the Local API response left
/// out, so those use the loudness of the track's other formats.
pub fn get_active_audio_loudness_db(
    audio_format_loudness: &[(String, f64)],
    audio_id: &str,
) -> Option<f64> {
    lookup(audio_format_loudness, audio_id)
        .or_else(|| lookup(audio_format_loudness, get_audio_track_id(audio_id)))
}

fn lookup(loudness: &[(String, f64)], key: &str) -> Option<f64> {
    loudness
        .iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, db)| *db)
}

fn set(loudness: &mut Vec<(String, f64)>, key: String, db: f64) {
    if let Some((_, value)) = loudness.iter_mut().find(|(candidate, _)| *candidate == key) {
        *value = db;
    } else {
        loudness.push((key, db));
    }
}

/// The DASH ID without its leading itag and the dash after it
/// (`/^\d+-?/` in JavaScript).
fn get_audio_track_id(dash_id: &str) -> &str {
    let rest = dash_id.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == dash_id.len() {
        dash_id
    } else {
        rest.strip_prefix('-').unwrap_or(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_normalization_only_turns_loud_videos_down() {
        // YouTube reports 6 dB above its target, so the gain halves the
        // amplitude.
        assert!((get_loudness_normalization_gain(Some(6.0)) - 0.501).abs() < 0.001);
        // Quiet videos and videos without loudness information keep
        // their volume.
        assert_eq!(get_loudness_normalization_gain(Some(-4.0)), 1.0);
        assert_eq!(get_loudness_normalization_gain(None), 1.0);
        assert_eq!(get_loudness_normalization_gain(Some(f64::NAN)), 1.0);
        assert_eq!(get_loudness_normalization_gain(Some(0.0)), 1.0);
        assert_eq!(get_loudness_normalization_gain(Some(f64::INFINITY)), 1.0);
    }

    fn format(dash_id: &str, sabr_id: &str, loudness_db: f64) -> AudioFormatFacts {
        AudioFormatFacts {
            has_audio: true,
            loudness_db: Some(loudness_db),
            dash_id: dash_id.to_owned(),
            sabr_id: sabr_id.to_owned(),
        }
    }

    #[test]
    fn per_format_loudness_is_keyed_by_the_ids_shaka_reports() {
        // The formats of the JavaScript test: English original, English
        // DRC, and German dubbed, all itag 140. The caller computes the
        // DASH and SABR IDs the way `formatIds.js` does.
        let drc_xtags = "ChEKBWFjb250EghvcmlnaW5hbAoICgNkcmMSATEKCgoEbGFuZxICZW4";
        let formats = [
            format(
                "140-en.4",
                "140-1700000000000000-ChEKBWFjb250EghvcmlnaW5hbAoKCgRsYW5nEgJlbg",
                7.33,
            ),
            format(
                "140-en.4-drc",
                &format!("140-1700000000000000-{drc_xtags}"),
                0.0,
            ),
            format(
                "140-de.3",
                "140-1700000000000000-Cg8KBWFjb250EgZkdWJiZWQKCgoEbGFuZxICZGU",
                -0.2,
            ),
        ];

        let loudness = get_audio_format_loudness(&formats, true);
        let dash_ids = ["140-en.4", "140-en.4-drc", "140-de.3"];
        assert_eq!(
            dash_ids.map(|id| lookup(&loudness, id)),
            [Some(7.33), Some(0.0), Some(-0.2)]
        );
        assert_eq!(
            lookup(&loudness, &format!("140-1700000000000000-{drc_xtags}")),
            Some(0.0)
        );
        // yt-dlp can offer itags of a track that the response left out.
        assert_eq!(
            get_active_audio_loudness_db(&loudness, "139-de.3"),
            Some(-0.2)
        );
        assert_eq!(
            get_active_audio_loudness_db(&loudness, "139-en.4-drc"),
            Some(0.0)
        );

        // The only track of a video without labeled tracks keys on "".
        let unlabelled = get_audio_format_loudness(&[format("140", "140-0-", 1.5)], true);
        assert_eq!(get_active_audio_loudness_db(&unlabelled, "139"), Some(1.5));

        // Without the flag, YouTube's player uses the video's loudness
        // for every track.
        assert!(get_audio_format_loudness(&formats, false).is_empty());
    }

    #[test]
    fn formats_without_audio_or_finite_loudness_are_skipped() {
        let mut video_only = format("137", "137-0-", 5.0);
        video_only.has_audio = false;
        let mut unknown = format("140-en.4", "140-0-en", f64::NAN);
        let missing = AudioFormatFacts {
            loudness_db: None,
            ..format("251-en.4", "251-0-en", 0.0)
        };
        let loudness = get_audio_format_loudness(&[video_only, unknown.clone(), missing], true);
        assert!(loudness.is_empty());

        unknown.loudness_db = Some(f64::INFINITY);
        assert!(get_audio_format_loudness(&[unknown], true).is_empty());
    }

    #[test]
    fn the_first_format_of_a_track_wins_the_track_key() {
        let formats = [
            format("140-en.4", "140-0-a", 7.33),
            format("251-en.4", "251-0-b", 3.0),
        ];
        let loudness = get_audio_format_loudness(&formats, true);
        assert_eq!(
            get_active_audio_loudness_db(&loudness, "139-en.4"),
            Some(7.33)
        );
        assert_eq!(
            get_active_audio_loudness_db(&loudness, "251-en.4"),
            Some(3.0)
        );
        assert_eq!(get_active_audio_loudness_db(&loudness, "139-fr.1"), None);
    }
}
