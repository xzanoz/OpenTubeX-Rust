//! Port of `src/renderer/helpers/player/paidPromotion.js`.
//! The unit tests below mirror `tests/unit/paid-promotion.test.mjs`.
//!
//! Without a JSON dependency, the structs below carry only the fields the
//! JavaScript original reads, collapsing its optional-chaining wrappers:
//! a legacy overlay is `paidContentOverlay.paidContentOverlayRenderer`, and
//! each current overlay entry is one feature's
//! `paidContentOverlayElementRendererOptions`, `None` where any wrapper on
//! the way was missing. `duration_ms` is the string YouTube sends, which
//! JavaScript passes through `Number(...)`; a caller holding a numeric
//! duration formats it first.

const DEFAULT_PAID_PROMOTION_DURATION_MS: f64 = 10000.0;

/// One paid-content overlay: the legacy renderer, or one feature's options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidPromotionOverlay<'a> {
    pub duration_ms: Option<&'a str>,
}

/// The parts of a raw YouTube player response the disclosure is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerResponse<'a> {
    /// `paidContentOverlay.paidContentOverlayRenderer`.
    pub legacy_overlay: Option<PaidPromotionOverlay<'a>>,
    /// Every layer's features, in order.
    pub overlay_layers: Option<&'a [&'a [Option<PaidPromotionOverlay<'a>>]]>,
}

/// Reads YouTube's paid-content disclosure from a raw player response:
/// the overlay duration, or `None` when there is no disclosure.
pub fn get_paid_promotion_duration_ms(player_response: &PlayerResponse) -> Option<f64> {
    let current_overlay = player_response
        .overlay_layers
        .into_iter()
        .flatten()
        .flat_map(|layer| layer.iter())
        .find_map(|feature| *feature);
    // The legacy overlay wins even when it carries no duration, as
    // JavaScript's `legacyOverlay ?? currentOverlay` does.
    let overlay = player_response.legacy_overlay.or(current_overlay)?;
    let duration_ms = overlay
        .duration_ms
        .and_then(|duration| duration.trim().parse::<f64>().ok())
        .unwrap_or(f64::NAN);
    Some(if duration_ms.is_finite() && duration_ms > 0.0 {
        duration_ms
    } else {
        DEFAULT_PAID_PROMOTION_DURATION_MS
    })
}

/// Whether the paid-promotion timer starts now: the metadata arrived for the
/// video already playing, outside the shorts player, while it is not paused.
/// `paid_promotion` is JavaScript's truthy check, `paused` its `=== false`.
pub fn should_start_paid_promotion_timer(
    video_id: &str,
    previous_video_id: &str,
    paid_promotion: bool,
    shorts_player: bool,
    paused: bool,
) -> bool {
    previous_video_id == video_id && paid_promotion && !shorts_player && !paused
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: PlayerResponse = PlayerResponse {
        legacy_overlay: None,
        overlay_layers: None,
    };

    #[test]
    fn reads_the_paid_promotion_duration_from_youtube_player_metadata() {
        let response = PlayerResponse {
            overlay_layers: Some(&[&[Some(PaidPromotionOverlay {
                duration_ms: Some("10000"),
            })]]),
            ..EMPTY
        };
        assert_eq!(get_paid_promotion_duration_ms(&response), Some(10000.0));
    }

    #[test]
    fn falls_back_to_ten_seconds_when_youtube_omits_the_duration() {
        let response = PlayerResponse {
            legacy_overlay: Some(PaidPromotionOverlay { duration_ms: None }),
            ..EMPTY
        };
        assert_eq!(get_paid_promotion_duration_ms(&response), Some(10000.0));
    }

    #[test]
    fn does_not_mark_videos_without_the_paid_content_overlay() {
        assert_eq!(get_paid_promotion_duration_ms(&EMPTY), None);
    }

    #[test]
    fn starts_the_timer_when_promotion_metadata_arrives_during_playback() {
        assert!(should_start_paid_promotion_timer(
            "E6O3dOjQX3c",
            "E6O3dOjQX3c",
            true,
            false,
            false
        ));
        assert!(!should_start_paid_promotion_timer(
            "new-video",
            "old-video",
            true,
            false,
            false
        ));
    }
}
