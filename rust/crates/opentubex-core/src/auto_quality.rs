//! Port of `src/renderer/helpers/player/autoQuality.js`.
//!
//! The automatic quality selection (shaka-player's ABR) is broken with SABR:
//! the initial selection works, but any later switch runs into errors.
//! Streams that don't go through SABR, like the visionOS client's, yt-dlp's
//! and Invidious' manifests, are unaffected, so auto quality can be offered
//! for those.
//!
//! `window`/`process.env` reads in the original become parameters here.

/// The qualities that the fallback for auto picks from, highest first.
const AUTO_QUALITY_FALLBACKS: [u32; 6] = [1080, 720, 480, 360, 240, 144];

/// Physical pixels per CSS pixel of the screen. Electron's zoom factor,
/// which UI Scale sets, is part of `device_pixel_ratio` but not of the
/// screen size, so pass `1.0` as `zoom_factor` outside Electron.
pub fn get_screen_pixel_ratio(device_pixel_ratio: f64, zoom_factor: f64) -> f64 {
    device_pixel_ratio / zoom_factor
}

/// The quality that a stored `auto` falls back to while auto quality is
/// unavailable: the highest one that fits the screen's short side in
/// physical pixels, which a fullscreen landscape video fills. The quality
/// stays fixed for the whole video, so it can't step down on a slow
/// connection, which is why it stops at 1080p. Anything that displays the
/// fallback has to use this as well, to agree with playback.
pub fn get_auto_quality_fallback(
    screen_width: f64,
    screen_height: f64,
    pixel_ratio: f64,
) -> &'static str {
    // Rounded, as the zoom factor and devicePixelRatio differ in float precision
    let short_side = (screen_width.min(screen_height) * pixel_ratio).round();
    let quality = AUTO_QUALITY_FALLBACKS
        .iter()
        .find(|&&quality| f64::from(quality) <= short_side)
        .unwrap_or(&AUTO_QUALITY_FALLBACKS[AUTO_QUALITY_FALLBACKS.len() - 1]);

    match quality {
        1080 => "1080",
        720 => "720",
        480 => "480",
        360 => "360",
        240 => "240",
        _ => "144",
    }
}

/// Whether the currently playing streams support the automatic quality
/// selection. `format` is `"dash"`, `"audio"` or `"legacy"`; the legacy
/// formats have their own quality selection.
pub fn streams_support_auto_quality(format: &str, is_sabr: bool) -> bool {
    format != "legacy" && !is_sabr
}

/// Whether the settings should offer auto as a quality. Only the built-in
/// stream extraction method uses SABR, and only for all videos when the
/// user chose it. Otherwise most videos play its visionOS DASH streams,
/// and the player falls back to a fixed quality for those that still use
/// SABR. `supports_local_api` mirrors `process.env.SUPPORTS_LOCAL_API`.
pub fn playback_engine_supports_auto_quality(
    supports_local_api: bool,
    video_playback_engine: &str,
    built_in_streams: &str,
) -> bool {
    !supports_local_api || video_playback_engine == "yt-dlp" || built_in_streams != "sabr"
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/auto-quality.test.mjs.
    #[test]
    fn auto_quality_is_unavailable_for_sabr_streams() {
        // ABR quality switches are broken with SABR, see FreeTube#8906
        assert!(!streams_support_auto_quality("dash", true));
        assert!(!streams_support_auto_quality("audio", true));
        assert!(!streams_support_auto_quality("legacy", false));
        assert!(streams_support_auto_quality("dash", false));
    }

    #[test]
    fn only_the_built_in_method_loses_auto_quality_and_only_with_sabr_only() {
        assert!(playback_engine_supports_auto_quality(
            true, "yt-dlp", "sabr"
        ));
        assert!(playback_engine_supports_auto_quality(
            true, "built-in", "auto"
        ));
        assert!(!playback_engine_supports_auto_quality(
            true, "built-in", "sabr"
        ));
    }

    #[test]
    fn builds_without_the_local_api_always_support_auto_quality() {
        // those never use SABR, as they get their streams from Invidious
        assert!(playback_engine_supports_auto_quality(
            false, "built-in", "sabr"
        ));
    }

    #[test]
    fn the_fallback_for_auto_fits_the_screen_in_physical_pixels_up_to_1080p() {
        // A portrait phone with a 1080 x 2400 pixel display
        assert_eq!(get_auto_quality_fallback(412.0, 915.0, 2.625), "1080");
        // A 1366 x 768 laptop
        assert_eq!(get_auto_quality_fallback(1366.0, 768.0, 1.0), "720");
        // A 4K display, which a fixed quality shouldn't saturate the connection for
        assert_eq!(get_auto_quality_fallback(1920.0, 1080.0, 2.0), "1080");
        // Smaller than every fallback
        assert_eq!(get_auto_quality_fallback(320.0, 240.0, 0.5), "144");
    }

    #[test]
    fn ui_scale_does_not_change_the_fallback_for_auto() {
        // Electron's zoom factor is part of devicePixelRatio, but not of the screen size
        let pixel_ratio = get_screen_pixel_ratio(0.949999988079071, 0.95);
        assert_eq!(
            get_auto_quality_fallback(1920.0, 1080.0, pixel_ratio),
            "1080"
        );
    }
}
