//! Mobile mini-player morph geometry, ported from
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/scrollMiniPlayerMorph.js`.
//!
//! Caller boundary: DOM cloning and measurement, style writes,
//! artwork elements, and animation frames stay with the caller.
//! This module owns the interpolation, transform, cover-crop, and
//! overlay-opacity math. Preserved quirks: the video scale is the
//! larger of the width and height ratios, and the overlay fades in
//! only after 20% progress when minimizing but out over the first
//! half when restoring.

/// A measured rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Linear interpolation at `progress`.
pub fn interpolate(start: f64, end: f64, progress: f64) -> f64 {
    start + (end - start) * progress
}

/// How minimized the player is: progress itself, inverted when
/// restoring to inline.
pub fn minimized(progress: f64, restoring: bool) -> f64 {
    if restoring {
        1.0 - progress
    } else {
        progress
    }
}

/// Which rect fixes the base layout box on the first frame: the
/// destination when restoring, the source when minimizing.
pub fn base_rect(from: Rect, to: Rect, restoring: bool) -> Rect {
    if restoring {
        to
    } else {
        from
    }
}

/// Mini-bar overlay opacity for a morph progress.
pub fn overlay_opacity(progress: f64, restoring: bool) -> f64 {
    if restoring {
        (1.0 - progress / 0.5).max(0.0)
    } else {
        ((progress - 0.2) / 0.4).clamp(0.0, 1.0)
    }
}

/// Media aspect ratio, falling back to the base video box when the
/// video dimensions are unknown (zero or NaN ratio in JS).
pub fn media_aspect(video_width: f64, video_height: f64, base: Rect) -> f64 {
    let ratio = video_width / video_height;
    if ratio != 0.0 && ratio.is_finite() {
        ratio
    } else {
        base.width / base.height
    }
}

/// The container transform for one morph frame: `(x, y, scale)`.
/// `video_from`/`video_to` are offsets inside `from`/`to`; `base`
/// and `base_video` are the fixed first-frame boxes.
pub fn container_transform(
    from: Rect,
    to: Rect,
    video_from: Rect,
    video_to: Rect,
    base: Rect,
    base_video: Rect,
    progress: f64,
) -> (f64, f64, f64) {
    let video_width = interpolate(video_from.width, video_to.width, progress);
    let video_height = interpolate(video_from.height, video_to.height, progress);
    let scale = (video_width / base_video.width).max(video_height / base_video.height);
    let video_left = interpolate(
        from.left + video_from.left,
        to.left + video_to.left,
        progress,
    ) + (video_width - base_video.width * scale) / 2.0;
    let video_top = interpolate(from.top + video_from.top, to.top + video_to.top, progress)
        + (video_height - base_video.height * scale) / 2.0;
    (
        video_left - base.left - base_video.left * scale,
        video_top - base.top - base_video.top * scale,
        scale,
    )
}

/// Interpolated video size at a progress: `(width, height)`.
pub fn video_size(video_from: Rect, video_to: Rect, progress: f64) -> (f64, f64) {
    (
        interpolate(video_from.width, video_to.width, progress),
        interpolate(video_from.height, video_to.height, progress),
    )
}

/// Cover scale for a poster surface and its crop insets:
/// `(scale, crop_x, crop_y)`. The music surface never scales;
/// other surfaces blend toward cover by how minimized the player
/// is. A crop under 0.001px on both axes means `clip-path: none`
/// for the caller.
pub fn surface_cover(
    base_video: Rect,
    video_width: f64,
    video_height: f64,
    video_scale: f64,
    aspect: f64,
    minimized: f64,
    is_music_surface: bool,
) -> (f64, f64, f64) {
    let picture_width = base_video.width.min(base_video.height * aspect);
    let picture_height = picture_width / aspect;
    let cover_scale =
        (video_width / picture_width).max(video_height / picture_height) / video_scale;
    let scale = if is_music_surface {
        1.0
    } else {
        1.0 + (cover_scale - 1.0) * minimized
    };
    let crop_x = ((base_video.width - video_width / (video_scale * scale)) / 2.0).max(0.0);
    let crop_y = ((base_video.height - video_height / (video_scale * scale)) / 2.0).max(0.0);
    (scale, crop_x, crop_y)
}

/// Whether the crop is small enough for `clip-path: none`.
pub fn crop_is_none(crop_x: f64, crop_y: f64) -> bool {
    crop_x < 0.001 && crop_y < 0.001
}

/// Artwork transform while minimizing: `(x, y, scale, radius)`.
/// The artwork moves toward the base video center, scales toward
/// cover, and loses its corner radius, all by `minimized`.
#[allow(clippy::too_many_arguments)]
pub fn artwork_transform(
    artwork: Rect,
    radius: f64,
    aspect: f64,
    base_video: Rect,
    video_width: f64,
    video_height: f64,
    video_scale: f64,
    minimized: f64,
) -> (f64, f64, f64, f64) {
    let width = artwork.width.min(artwork.height * aspect);
    let height = width / aspect;
    let cover = (video_width / width).max(video_height / height) / video_scale;
    let scale = 1.0 + (cover - 1.0) * minimized;
    let x = (base_video.width / 2.0 - artwork.left - artwork.width / 2.0) * minimized;
    let y = (base_video.height / 2.0 - artwork.top - artwork.height / 2.0) * minimized;
    (x, y, scale, radius * (1.0 - minimized))
}

/// Music metadata opacity while minimizing.
pub fn metadata_opacity(minimized: f64) -> f64 {
    1.0 - minimized
}

/// Inline video rect from the measured clone: the slot position
/// plus the video's offset inside the clone.
pub fn inline_video_rect(slot_left: f64, slot_top: f64, clone: Rect, video: Rect) -> Rect {
    Rect {
        left: slot_left + video.left - clone.left,
        top: slot_top + video.top - clone.top,
        width: video.width,
        height: video.height,
    }
}

/// Mini-bar video rect relative to the bar's own bounds.
pub fn relative_video_rect(bounds: Rect, video: Rect) -> Rect {
    Rect {
        left: video.left - bounds.left,
        top: video.top - bounds.top,
        width: video.width,
        height: video.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f64, top: f64, width: f64, height: f64) -> Rect {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn progress_helpers() {
        assert_eq!(interpolate(0.0, 100.0, 0.25), 25.0);
        assert_eq!(minimized(0.3, false), 0.3);
        assert_eq!(minimized(0.3, true), 0.7);
        assert_eq!(
            base_rect(rect(0.0, 0.0, 1.0, 1.0), rect(5.0, 5.0, 2.0, 2.0), true).left,
            5.0
        );
        assert_eq!(metadata_opacity(0.25), 0.75);
    }

    #[test]
    fn overlay_fades_asymmetrically() {
        assert_eq!(overlay_opacity(0.1, false), 0.0);
        assert_eq!(overlay_opacity(0.4, false), 0.5);
        assert_eq!(overlay_opacity(0.9, false), 1.0);
        assert_eq!(overlay_opacity(0.0, true), 1.0);
        assert_eq!(overlay_opacity(0.25, true), 0.5);
        assert_eq!(overlay_opacity(0.8, true), 0.0);
    }

    #[test]
    fn aspect_falls_back_to_base_box() {
        assert_eq!(
            media_aspect(1920.0, 1080.0, rect(0.0, 0.0, 100.0, 100.0)),
            1920.0 / 1080.0
        );
        assert_eq!(
            media_aspect(0.0, 0.0, rect(0.0, 0.0, 160.0, 90.0)),
            160.0 / 90.0
        );
    }

    #[test]
    fn transform_at_endpoints() {
        let from = rect(0.0, 0.0, 800.0, 450.0);
        let to = rect(10.0, 700.0, 200.0, 60.0);
        let video_from = rect(0.0, 0.0, 800.0, 450.0);
        let video_to = rect(0.0, 0.0, 100.0, 56.25);
        assert_eq!(
            container_transform(from, to, video_from, video_to, from, video_from, 0.0),
            (0.0, 0.0, 1.0)
        );
        let (x, y, scale) =
            container_transform(from, to, video_from, video_to, from, video_from, 1.0);
        assert_eq!(scale, 0.125);
        assert_eq!(x, 10.0);
        assert_eq!(y, 700.0 + (56.25 - 450.0 * 0.125) / 2.0);
        assert_eq!(video_size(video_from, video_to, 0.5), (450.0, 253.125));
    }

    #[test]
    fn cover_crop_and_artwork() {
        let base = rect(0.0, 0.0, 800.0, 450.0);
        let (scale, crop_x, crop_y) =
            surface_cover(base, 100.0, 56.25, 0.125, 16.0 / 9.0, 1.0, false);
        assert_eq!(scale, 1.0);
        assert!(crop_is_none(crop_x, crop_y));
        let (music_scale, _, _) = surface_cover(base, 100.0, 56.25, 0.125, 1.0, 1.0, true);
        assert_eq!(music_scale, 1.0);
        let (x, y, s, r) = artwork_transform(
            rect(0.0, 0.0, 100.0, 100.0),
            8.0,
            1.0,
            base,
            100.0,
            100.0,
            1.0,
            1.0,
        );
        assert_eq!((x, y, s, r), (350.0, 175.0, 1.0, 0.0));
    }

    #[test]
    fn measured_rects() {
        assert_eq!(
            inline_video_rect(
                10.0,
                20.0,
                rect(0.0, 0.0, 800.0, 450.0),
                rect(5.0, 6.0, 100.0, 50.0)
            ),
            rect(15.0, 26.0, 100.0, 50.0)
        );
        assert_eq!(
            relative_video_rect(rect(10.0, 20.0, 200.0, 60.0), rect(15.0, 26.0, 100.0, 50.0)),
            rect(5.0, 6.0, 100.0, 50.0)
        );
    }
}
