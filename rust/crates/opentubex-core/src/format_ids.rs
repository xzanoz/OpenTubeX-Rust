//! Stream format IDs, ported from `src/renderer/helpers/player/formatIds.js`.

/// The stream ID the SABR manifest parser gives a format, which Shaka
/// reports as `originalAudioId` or `originalVideoId`.
pub fn sabr_format_id(itag: i64, last_modified: Option<&str>, xtags: Option<&str>) -> String {
    format!(
        "{itag}-{}-{}",
        last_modified.unwrap_or("0"),
        xtags.unwrap_or("")
    )
}

/// The representation ID youtubei.js's `toDash` gives an audio format, which
/// Shaka reports as `originalAudioId`.
pub fn dash_audio_format_id(
    itag: i64,
    audio_track_id: Option<&str>,
    is_drc: bool,
    is_vb: bool,
) -> String {
    let mut id = itag.to_string();
    if let Some(audio_track_id) = audio_track_id {
        id.push('-');
        id.push_str(audio_track_id);
    }
    if is_drc {
        id.push_str("-drc");
    }
    if is_vb {
        id.push_str("-vb");
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sabr_ids_default_the_missing_parts() {
        // The shape tests/unit/player-audio-output.test.mjs looks up.
        assert_eq!(
            sabr_format_id(140, Some("1700000000"), Some("drc")),
            "140-1700000000-drc"
        );
        assert_eq!(sabr_format_id(140, None, None), "140-0-");
        assert_eq!(
            sabr_format_id(251, Some("1700000000"), None),
            "251-1700000000-"
        );
    }

    #[test]
    fn dash_ids_append_track_and_flags_in_order() {
        assert_eq!(dash_audio_format_id(140, None, false, false), "140");
        assert_eq!(
            dash_audio_format_id(140, Some("en.4"), false, false),
            "140-en.4"
        );
        assert_eq!(
            dash_audio_format_id(140, Some("en.4"), true, false),
            "140-en.4-drc"
        );
        assert_eq!(dash_audio_format_id(140, None, false, true), "140-vb");
        assert_eq!(
            dash_audio_format_id(140, Some("en.4"), true, true),
            "140-en.4-drc-vb"
        );
    }
}
