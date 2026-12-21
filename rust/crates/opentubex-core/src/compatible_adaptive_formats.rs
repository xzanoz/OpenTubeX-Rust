//! Port of `src/renderer/helpers/player/compatibleAdaptiveFormats.js`.

// Allow normal differences in encoder padding and duration rounding.
const DURATION_TOLERANCE_MS: f64 = 1000.0;

/// The fields of a youtubei.js `Misc.Format` the filter reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub itag: u32,
    pub has_audio: bool,
    pub has_video: bool,
    pub approx_duration_ms: Option<f64>,
}

/// YouTube can serve different edits of a video across codecs. Only exclude
/// duration outliers when the audio agrees and a matching video is available.
pub fn get_compatible_adaptive_formats(formats: &[Format]) -> Vec<&Format> {
    let audio_durations: Vec<Option<f64>> = formats
        .iter()
        .filter(|format| format.has_audio && !format.has_video)
        .map(|format| format.approx_duration_ms)
        .collect();
    let finite_positive = |duration: &Option<f64>| {
        duration.is_some_and(|duration| duration.is_finite() && duration > 0.0)
    };
    if audio_durations.is_empty() || !audio_durations.iter().all(finite_positive) {
        return formats.iter().collect();
    }
    let durations: Vec<f64> = audio_durations.into_iter().flatten().collect();
    let max = durations.iter().copied().fold(f64::MIN, f64::max);
    let min = durations.iter().copied().fold(f64::MAX, f64::min);
    if max - min > DURATION_TOLERANCE_MS {
        return formats.iter().collect();
    }

    let matches_audio = |format: &Format| {
        format.approx_duration_ms.is_some_and(|duration| {
            durations
                .iter()
                .any(|audio| (duration - audio).abs() <= DURATION_TOLERANCE_MS)
        })
    };
    if !formats
        .iter()
        .any(|format| format.has_video && !format.has_audio && matches_audio(format))
    {
        return formats.iter().collect();
    }

    formats
        .iter()
        .filter(|format| {
            !format.has_video
                || format.has_audio
                || !finite_positive(&format.approx_duration_ms)
                || matches_audio(format)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(itag: u32, duration: Option<f64>, audio: bool) -> Format {
        Format {
            itag,
            has_audio: audio,
            has_video: !audio,
            approx_duration_ms: duration,
        }
    }
    fn itags(formats: &[Format]) -> Vec<u32> {
        get_compatible_adaptive_formats(formats)
            .iter()
            .map(|format| format.itag)
            .collect()
    }

    // Parity with tests/unit/compatible-adaptive-formats.test.mjs; the DASH
    // manifest assertions reduce to which representations survive.
    #[test]
    fn excludes_the_stale_av1_edit() {
        // Durations from w9P1BPt16-A: AV1 holds 24 extra seconds.
        let formats = [
            format(140, Some(11_570_386.0), true),
            format(135, Some(11_570_336.0), false),
            format(397, Some(11_594_326.0), false),
        ];
        assert_eq!(itags(&formats), [140, 135]);
        assert_eq!(formats.len(), 3, "does not mutate the extracted formats");
    }

    #[test]
    fn retains_encoder_padding_differences_and_matching_av1_streams() {
        let formats = [
            format(140, Some(600_150.0), true),
            format(135, Some(600_000.0), false),
            format(397, Some(600_050.0), false),
        ];
        assert_eq!(itags(&formats), [140, 135, 397]);
    }

    #[test]
    fn does_not_guess_when_durations_are_missing_audio_disagrees_or_no_video_matches() {
        for formats in [
            vec![
                format(135, Some(600_000.0), false),
                format(397, Some(624_000.0), false),
            ],
            vec![
                format(140, None, true),
                format(135, Some(600_000.0), false),
                format(397, Some(624_000.0), false),
            ],
            vec![
                format(140, Some(600_000.0), true),
                format(141, Some(624_000.0), true),
                format(135, Some(600_000.0), false),
                format(397, Some(624_000.0), false),
            ],
            vec![
                format(140, Some(600_000.0), true),
                format(397, Some(624_000.0), false),
            ],
            vec![
                format(140, Some(600_000.0), true),
                format(135, Some(600_000.0), false),
                format(397, None, false),
            ],
        ] {
            let expected: Vec<u32> = formats.iter().map(|format| format.itag).collect();
            assert_eq!(itags(&formats), expected);
        }
    }

    #[test]
    fn excludes_mismatched_video_regardless_of_codec_or_whether_it_is_shorter() {
        let formats = [
            format(140, Some(600_000.0), true),
            format(135, Some(576_000.0), false),
            format(397, Some(600_000.0), false),
        ];
        assert_eq!(itags(&formats), [140, 397]);
    }
}
