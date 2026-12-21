//! DASH quality selection, ported from `setDashQuality` in
//! `src/renderer/components/FtShakaVideoPlayer/FtShakaVideoPlayer.vue`.
//! The unit tests below mirror `tests/unit/dash-quality-audio.test.mjs`.
//!
//! The caller supplies the player's variant tracks plus the helpers the
//! original closes over (default-audio choice, quality from dimensions,
//! closest audio bandwidth) and selects the returned variant.

/// One Shaka variant track.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub id: String,
    pub video_id: String,
    pub language: String,
    pub label: Option<String>,
    pub width: f64,
    pub height: f64,
    pub active: bool,
}

/// The variant to select, and the buffer-safe margin to pass along
/// (`None` selects plainly, as the original does).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DashSelection<'a> {
    pub variant: &'a Variant,
    pub clear_buffer_safe_margin: Option<f64>,
}

/// Picks the variant for `quality`. A requested label wins, then a
/// requested language the tracks actually carry (an unlabeled audio
/// language is kept instead of falling back to the default audio), then
/// the default audio among multiple tracks. Automatic-quality codecs
/// narrow the pool further when present.
#[allow(clippy::too_many_arguments)]
pub fn select_dash_variant<'a>(
    variants: &'a [Variant],
    quality: f64,
    audio_bandwidth: Option<f64>,
    label: Option<&str>,
    language: Option<&str>,
    keep_active_quality: bool,
    clear_buffer_safe_margin: Option<f64>,
    has_multiple_audio_tracks: bool,
    auto_quality_video_ids: &[&str],
    is_default_audio: impl Fn(&Variant) -> bool,
    quality_from_dimensions: impl Fn(f64, f64) -> f64,
    most_similar_audio_bandwidth: impl Fn(&[&Variant], f64) -> usize,
) -> Option<DashSelection<'a>> {
    let mut pool: Vec<&Variant> = variants.iter().collect();
    if let Some(label) = label {
        pool.retain(|variant| variant.label.as_deref() == Some(label));
    } else if let Some(language) =
        language.filter(|language| variants.iter().any(|variant| variant.language == *language))
    {
        pool.retain(|variant| variant.language == language);
    } else if has_multiple_audio_tracks {
        pool.retain(|variant| is_default_audio(variant));
    }

    // In the codecs that automatic quality would play, so the preferred
    // codec can limit the resolution.
    let auto: Vec<&Variant> = pool
        .iter()
        .copied()
        .filter(|variant| auto_quality_video_ids.contains(&variant.video_id.as_str()))
        .collect();
    if !auto.is_empty() {
        pool = auto;
    }
    if pool.is_empty() {
        return None;
    }

    let is_portrait = pool[0].height > pool[0].width;
    let dimension = |variant: &Variant| {
        if is_portrait {
            variant.width
        } else {
            variant.height
        }
    };

    let mut matches: Vec<&Variant> = pool
        .iter()
        .copied()
        .filter(|variant| quality == quality_from_dimensions(variant.width, variant.height))
        .collect();
    if matches.is_empty() {
        matches = pool
            .iter()
            .copied()
            .filter(|variant| quality > dimension(variant))
            .collect();
    }
    if matches.is_empty() {
        let lowest = pool
            .iter()
            .map(|variant| dimension(variant))
            .filter(|value| value.is_finite())
            .fold(f64::INFINITY, f64::min);
        matches = pool
            .iter()
            .copied()
            .filter(|variant| dimension(variant) == lowest)
            .collect();
        if matches.is_empty() {
            matches = vec![pool[0]];
        }
    }
    // Stable, like the original's sort: equal dimensions keep their order.
    matches.sort_by(|a, b| dimension(b).total_cmp(&dimension(a)));

    let chosen = if let Some(audio_bandwidth) = audio_bandwidth {
        let (width, height) = (matches[0].width, matches[0].height);
        let same_size: Vec<&Variant> = matches
            .iter()
            .copied()
            .filter(|variant| variant.width == width && variant.height == height)
            .collect();
        same_size[most_similar_audio_bandwidth(&same_size, audio_bandwidth)]
    } else {
        matches[0]
    };

    if keep_active_quality {
        // Playback starts with the main audio, which a readable dub may
        // replace; only an unchanged track needs no reselection.
        if let Some(active) = variants.iter().find(|track| track.active) {
            if active.language == chosen.language
                && active.label == chosen.label
                && quality_from_dimensions(active.width, active.height)
                    == quality_from_dimensions(chosen.width, chosen.height)
            {
                return None;
            }
        }
    }

    Some(DashSelection {
        variant: chosen,
        clear_buffer_safe_margin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant(id: &str, language: &str, height: f64) -> Variant {
        Variant {
            id: id.to_string(),
            video_id: String::new(),
            language: language.to_string(),
            label: None,
            width: height * 16.0 / 9.0,
            height,
            active: id == "de-1080",
        }
    }

    #[test]
    fn a_quality_change_keeps_an_unlabeled_audio_language_instead_of_the_default() {
        let variants = [
            variant("en-1080", "en", 1080.0),
            variant("en-360", "en", 360.0),
            variant("de-1080", "de", 1080.0),
            variant("de-360", "de", 360.0),
        ];
        let selection = select_dash_variant(
            &variants,
            360.0,
            None,
            None,
            Some("de"),
            false,
            None,
            true,
            &[],
            // The original audio, which playback starts with.
            |variant| variant.language == "en",
            |width, height| width.min(height),
            |tracks, _| {
                let _ = tracks;
                0
            },
        )
        .unwrap();
        assert_eq!(selection.variant.id, "de-360");
    }
}
