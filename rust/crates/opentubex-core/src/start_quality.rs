//! Port of `src/renderer/helpers/player/startQuality.js`.
//! The unit tests below mirror `tests/unit/start-quality.test.mjs`.
//! Storage, connection type, and the clock are injected instead of read
//! from `localStorage`, `navigator`, and `Date.now()`.

/// The parts of a `shaka.extern.Variant` that choosing one needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityVariant {
    pub video: Option<VideoSize>,
    pub audio_bandwidth: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSize {
    pub width: f64,
    pub height: f64,
}

/// Picks the variant that playback of a chosen quality starts with, like the
/// quality menu picks one for it: that quality, else the closest one below
/// it, else the lowest. Of those, it takes the best audio. `variants` are
/// the ones Shaka chooses from, in the preferred audio and codecs.
pub fn choose_start_variant(variants: &[QualityVariant], quality: f64) -> Option<&QualityVariant> {
    let with_video: Vec<&QualityVariant> = variants
        .iter()
        .filter(|variant| {
            variant
                .video
                .is_some_and(|video| video.width != 0.0 && video.height != 0.0)
        })
        .collect();
    if with_video.is_empty() {
        return None;
    }

    let width = |variant: &QualityVariant| variant.video.map_or(0.0, |v| v.width);
    let height = |variant: &QualityVariant| variant.video.map_or(0.0, |v| v.height);
    let is_portrait = height(with_video[0]) > width(with_video[0]);
    let size = |variant: &QualityVariant| {
        if is_portrait {
            width(variant)
        } else {
            height(variant)
        }
    };

    let mut matches: Vec<&QualityVariant> = with_video
        .iter()
        .copied()
        .filter(|variant| {
            get_dash_quality_from_dimensions(width(variant), height(variant)) == quality
        })
        .collect();
    if matches.is_empty() {
        matches = with_video
            .iter()
            .copied()
            .filter(|variant| quality > size(variant))
            .collect();
    }
    if matches.is_empty() {
        let lowest = with_video
            .iter()
            .map(|variant| size(variant))
            .fold(f64::INFINITY, f64::min);
        matches = with_video
            .iter()
            .copied()
            .filter(|variant| size(variant) == lowest)
            .collect();
    }

    let largest = matches
        .iter()
        .map(|variant| size(variant))
        .fold(f64::NEG_INFINITY, f64::max);
    matches
        .into_iter()
        .filter(|variant| size(variant) == largest)
        .reduce(|best, variant| {
            if variant.audio_bandwidth.unwrap_or(0.0) > best.audio_bandwidth.unwrap_or(0.0) {
                variant
            } else {
                best
            }
        })
}

/// Mirrors `getDashQualityFromDimensions` in `videoQuality.js` (also ported
/// as `video_quality.rs`); inlined so this file stands alone.
fn get_dash_quality_from_dimensions(width: f64, height: f64) -> f64 {
    let (primary, secondary) = if height > width {
        (width, height)
    } else {
        (height, width)
    };
    if secondary / primary > 16.0 / 9.0 {
        (secondary * 9.0 / 16.0).round()
    } else {
        primary
    }
}

pub const BANDWIDTH_ESTIMATE_KEY: &str = "playerBandwidthEstimate";
// A connection's speed changes over the day, so an older measurement says little
const BANDWIDTH_ESTIMATE_MAX_AGE_MS: f64 = 60.0 * 60.0 * 1000.0;

/// The bandwidth that automatic quality measured last on this kind of
/// connection, so the next video starts at a quality that fits it.
/// `saved` is the stored JSON text, if any. Returns bits per second.
pub fn load_bandwidth_estimate(
    saved: Option<&str>,
    connection_type: &str,
    now_ms: f64,
) -> Option<f64> {
    let saved = saved?;
    if json_string(saved, "connectionType")? != connection_type {
        return None;
    }
    let bits_per_second = json_number(saved, "bitsPerSecond")?;
    let saved_at = json_number(saved, "savedAt")?;
    // Negated comparisons so NaN is rejected, as in JavaScript.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(bits_per_second > 0.0) || !(now_ms - saved_at < BANDWIDTH_ESTIMATE_MAX_AGE_MS) {
        return None;
    }
    Some(bits_per_second)
}

/// The JSON text to store for this estimate, or `None` when JavaScript
/// would store nothing.
pub fn save_bandwidth_estimate(
    bits_per_second: f64,
    connection_type: &str,
    now_ms: f64,
) -> Option<String> {
    if !bits_per_second.is_finite() || bits_per_second <= 0.0 {
        return None;
    }
    Some(format!(
        "{{\"bitsPerSecond\":{},\"connectionType\":{:?},\"savedAt\":{}}}",
        bits_per_second.round() as i64,
        connection_type,
        now_ms as i64
    ))
}

/// Reads a `"key":"value"` string field; enough for the JSON written above
/// and by the JavaScript original.
fn json_string<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let rest = json.split(&format!("\"{key}\"")).nth(1)?;
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    rest.split('"').next()
}

fn json_number(json: &str, key: &str) -> Option<f64> {
    let rest = json.split(&format!("\"{key}\"")).nth(1)?;
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant(width: f64, height: f64, audio_bandwidth: f64) -> QualityVariant {
        QualityVariant {
            video: Some(VideoSize { width, height }),
            audio_bandwidth: Some(audio_bandwidth),
        }
    }

    #[test]
    fn playback_starts_in_the_chosen_quality_with_its_best_audio() {
        let low = variant(854.0, 480.0, 128_000.0);
        let chosen = variant(1280.0, 720.0, 160_000.0);
        let variants = [
            variant(1920.0, 1080.0, 128_000.0),
            low,
            variant(1280.0, 720.0, 64_000.0),
            chosen,
        ];
        assert_eq!(choose_start_variant(&variants, 720.0), Some(&chosen));
        // Without it, the closest one below, else the lowest
        assert_eq!(choose_start_variant(&variants, 600.0), Some(&low));
        assert_eq!(
            choose_start_variant(&[variant(1920.0, 1080.0, 128_000.0), low], 360.0),
            Some(&low)
        );
        assert_eq!(
            choose_start_variant(
                &[QualityVariant {
                    video: None,
                    audio_bandwidth: Some(1.0)
                }],
                720.0
            ),
            None
        );
    }

    #[test]
    fn a_portrait_video_starts_in_the_quality_of_its_width() {
        let chosen = variant(720.0, 1280.0, 128_000.0);
        let variants = [
            variant(1080.0, 1920.0, 128_000.0),
            chosen,
            variant(480.0, 854.0, 128_000.0),
        ];
        assert_eq!(choose_start_variant(&variants, 720.0), Some(&chosen));
    }

    #[test]
    fn automatic_quality_starts_from_the_last_estimate_of_the_same_kind_of_connection_for_an_hour()
    {
        let now = 1_000_000.0;
        let saved = save_bandwidth_estimate(12_345_678.4, "wifi", now);
        assert_eq!(
            load_bandwidth_estimate(saved.as_deref(), "wifi", now),
            Some(12_345_678.0)
        );
        assert_eq!(
            load_bandwidth_estimate(saved.as_deref(), "cellular", now),
            None
        );
        assert_eq!(
            load_bandwidth_estimate(saved.as_deref(), "wifi", now + 60.0 * 60.0 * 1000.0),
            None
        );
        // Saving NaN stores nothing, so the expired estimate still loads as none.
        assert_eq!(save_bandwidth_estimate(f64::NAN, "wifi", now), None);
        assert_eq!(
            load_bandwidth_estimate(saved.as_deref(), "wifi", now + 60.0 * 60.0 * 1000.0),
            None
        );
    }
}
