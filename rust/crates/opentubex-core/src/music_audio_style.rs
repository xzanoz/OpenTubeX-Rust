//! The stylesheet geometry of `musicAudio.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/musicAudio.css`),
//! the music audio surface scoped by `FtShakaVideoPlayer.vue`: the
//! blurred backdrop and shade, the artwork and metadata layout, the
//! visualizer canvas, and the narrow and scroll-mini-player forms.
//! The visualizer's drawing itself is `music_visualizer`.
//!
//! Caller boundary: Vue rendering, the player classes, the artwork
//! image, and `--ui-roundness` / `--content-filter` stay with the
//! caller, which supplies the viewport and container sizes. There is
//! no JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the player element itself is
//! transparent for audio-only and music tracks (the surface replaces
//! it), the visualizer disappears under reduced motion and in the
//! scroll mini player, and the metadata hides in the scroll mini
//! player unless the mobile morph is running.

/// The surface covers the player, under the content layer.
pub const SURFACE_Z_INDEX: i64 = 0;
pub const CONTENT_Z_INDEX: i64 = 1;
/// Surface text color and background.
pub const SURFACE_COLOR: &str = "#fff";
pub const SURFACE_BACKGROUND: &str = "#080808";
/// Backdrop opacity, blur, saturation, and scale.
pub const BACKDROP_OPACITY: f64 = 0.42;
pub const BACKDROP_BLUR_PX: f64 = 30.0;
pub const BACKDROP_SATURATE: f64 = 1.15;
pub const BACKDROP_SCALE: f64 = 1.14;
/// Shade radial gradient: transparent at the center, then black at
/// these (opacity percent, stop percent) pairs, centered at 50% /
/// 35% of the surface.
pub const SHADE_RADIAL_CENTER_PERCENT: (f64, f64) = (50.0, 35.0);
pub const SHADE_RADIAL_STOPS: [(f64, f64); 2] = [(24.0, 55.0), (70.0, 100.0)];
/// Shade linear gradient black opacity percents, top to bottom.
pub const SHADE_LINEAR_OPACITY_PERCENT: (f64, f64) = (12.0, 62.0);

/// Visualizer canvas bottom inset, block size, and opacity; its
/// mask fades in over the first 28%.
pub const VISUALIZER_INSET_BLOCK_END_PERCENT: f64 = 11.0;
pub const VISUALIZER_BLOCK_PERCENT: f64 = 42.0;
pub const VISUALIZER_OPACITY: f64 = 0.48;
pub const VISUALIZER_MASK_FADE_PERCENT: f64 = 28.0;

/// Content maximum block size, as a share of the surface.
pub const CONTENT_MAX_BLOCK_FRACTION: f64 = 0.68;
/// Artwork maximum inline share of the content, maximum block size
/// (`min(48vb, 340px)`), corner radius factor, background, and
/// shadow.
pub const ARTWORK_MAX_INLINE_FRACTION: f64 = 0.46;
pub const ARTWORK_MAX_BLOCK_VB_FRACTION: f64 = 0.48;
pub const ARTWORK_MAX_BLOCK_PX: f64 = 340.0;
pub const ARTWORK_RADIUS_FACTOR_PX: f64 = 12.0;
pub const ARTWORK_BACKGROUND: &str = "rgb(0 0 0 / 32%)";
pub const ARTWORK_SHADOW: &str = "0 18px 48px rgb(0 0 0 / 38%)";
/// Title line clamp, wide and narrow; title weight and line height.
pub const TITLE_LINE_CLAMP: usize = 3;
pub const TITLE_LINE_CLAMP_NARROW: usize = 2;
pub const TITLE_FONT_WEIGHT: u32 = 650;
pub const TITLE_LINE_HEIGHT: f64 = 1.14;
/// Creator row gap, and artist line height and color.
pub const CREATOR_GAP_PX: f64 = 10.0;
pub const ARTIST_LINE_HEIGHT: f64 = 1.35;
pub const ARTIST_COLOR: &str = "rgb(255 255 255 / 78%)";

/// The narrow layout bound: `@media (width <= 560px)`.
pub const NARROW_MAX_WIDTH_PX: f64 = 560.0;
/// Narrow content inline and block shares, gap, and bottom margin.
pub const NARROW_CONTENT_INLINE_FRACTION: f64 = 0.82;
pub const NARROW_CONTENT_BLOCK_FRACTION: f64 = 0.76;
pub const NARROW_CONTENT_GAP_PX: f64 = 12.0;
pub const NARROW_CONTENT_MARGIN_BLOCK_END_PX: f64 = 48.0;
/// Narrow artwork maximum inline and block shares.
pub const NARROW_ARTWORK_MAX_INLINE_FRACTION: f64 = 0.6;
pub const NARROW_ARTWORK_MAX_BLOCK_FRACTION: f64 = 0.56;
/// Narrow creator top margin.
pub const NARROW_CREATOR_MARGIN_BLOCK_START_PX: f64 = 4.0;

/// Scroll mini player content and artwork shares.
pub const MINI_CONTENT_MAX_BLOCK_FRACTION: f64 = 0.76;
pub const MINI_ARTWORK_FRACTION: f64 = 0.74;

/// CSS `clamp(min, preferred, max)`: the preferred value bounded by
/// both ends, with the minimum winning if it exceeds the maximum,
/// as in CSS. Callers supply finite values.
fn css_clamp(min: f64, preferred: f64, max: f64) -> f64 {
    min.max(preferred.min(max))
}

/// Whether the narrow layout applies at a viewport width.
pub fn is_narrow(viewport_width_px: f64) -> bool {
    viewport_width_px <= NARROW_MAX_WIDTH_PX
}

/// Content gap: `clamp(20px, 4vi, 56px)`.
pub fn content_gap_px(viewport_inline_px: f64) -> f64 {
    css_clamp(20.0, 0.04 * viewport_inline_px, 56.0)
}

/// Content inline size: `min(82%, 980px)` of the surface.
pub fn content_inline_size_px(container_inline_px: f64) -> f64 {
    (0.82 * container_inline_px).min(980.0)
}

/// Content bottom margin: `clamp(42px, 8%, 88px)`; the percentage
/// resolves against the containing block's inline size, as CSS
/// margins do.
pub fn content_margin_block_end_px(container_inline_px: f64) -> f64 {
    css_clamp(42.0, 0.08 * container_inline_px, 88.0)
}

/// Artwork inline size before its caps: `clamp(120px, 28vi, 340px)`.
pub fn artwork_inline_size_px(viewport_inline_px: f64) -> f64 {
    css_clamp(120.0, 0.28 * viewport_inline_px, 340.0)
}

/// The artwork's rendered square size: the clamped inline size,
/// capped by `max-inline-size: 46%` of the content and by
/// `max-block-size: min(48vb, 340px)`, which the 1:1 aspect ratio
/// transfers to the inline axis.
pub fn artwork_size_px(
    viewport_inline_px: f64,
    viewport_block_px: f64,
    content_inline_px: f64,
) -> f64 {
    artwork_inline_size_px(viewport_inline_px)
        .min(ARTWORK_MAX_INLINE_FRACTION * content_inline_px)
        .min((ARTWORK_MAX_BLOCK_VB_FRACTION * viewport_block_px).min(ARTWORK_MAX_BLOCK_PX))
}

/// Artwork corner radius: `calc(12px * var(--ui-roundness))`.
pub fn artwork_radius_px(ui_roundness: f64) -> f64 {
    ARTWORK_RADIUS_FACTOR_PX * ui_roundness
}

/// Title font size: `clamp(20px, 3.1vi, 42px)`, or
/// `clamp(16px, 5vi, 24px)` in the narrow layout.
pub fn title_font_size_px(viewport_inline_px: f64) -> f64 {
    if is_narrow(viewport_inline_px) {
        css_clamp(16.0, 0.05 * viewport_inline_px, 24.0)
    } else {
        css_clamp(20.0, 0.031 * viewport_inline_px, 42.0)
    }
}

/// Title lines shown before the ellipsis, by layout width.
pub fn title_line_clamp(viewport_width_px: f64) -> usize {
    if is_narrow(viewport_width_px) {
        TITLE_LINE_CLAMP_NARROW
    } else {
        TITLE_LINE_CLAMP
    }
}

/// Creator row top margin: `clamp(8px, 1.3vi, 16px)`, or a fixed
/// 4px in the narrow layout.
pub fn creator_margin_block_start_px(viewport_inline_px: f64) -> f64 {
    if is_narrow(viewport_inline_px) {
        NARROW_CREATOR_MARGIN_BLOCK_START_PX
    } else {
        css_clamp(8.0, 0.013 * viewport_inline_px, 16.0)
    }
}

/// Avatar size: `clamp(24px, 2.8vi, 40px)`, square.
pub fn avatar_size_px(viewport_inline_px: f64) -> f64 {
    css_clamp(24.0, 0.028 * viewport_inline_px, 40.0)
}

/// Artist font size: `clamp(14px, 1.8vi, 23px)`, or
/// `clamp(13px, 3.8vi, 18px)` in the narrow layout.
pub fn artist_font_size_px(viewport_inline_px: f64) -> f64 {
    if is_narrow(viewport_inline_px) {
        css_clamp(13.0, 0.038 * viewport_inline_px, 18.0)
    } else {
        css_clamp(14.0, 0.018 * viewport_inline_px, 23.0)
    }
}

/// Whether the visualizer canvas renders: reduced motion hides it
/// with `!important`, and the scroll mini player hides it too.
pub fn visualizer_shown(reduced_motion: bool, scroll_mini_player: bool) -> bool {
    !reduced_motion && !scroll_mini_player
}

/// Whether the metadata renders: the scroll mini player hides it
/// unless the mobile morph attribute is present.
pub fn metadata_shown(scroll_mini_player: bool, mobile_mini_morph: bool) -> bool {
    !scroll_mini_player || mobile_mini_morph
}

/// Whether the player element itself is transparent: audio-only and
/// music-audio tracks render the surface instead of the video.
pub fn player_transparent(audio_only: bool, music_audio_track: bool) -> bool {
    audio_only || music_audio_track
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_layout_bound() {
        assert!(is_narrow(390.0));
        assert!(is_narrow(560.0));
        assert!(!is_narrow(561.0));
    }

    #[test]
    fn content_clamps_and_caps() {
        assert_eq!(content_gap_px(400.0), 20.0);
        assert_eq!(content_gap_px(1000.0), 40.0);
        assert_eq!(content_gap_px(2000.0), 56.0);
        assert_eq!(content_inline_size_px(1000.0), 820.0);
        assert_eq!(content_inline_size_px(2000.0), 980.0);
        assert_eq!(content_margin_block_end_px(400.0), 42.0);
        assert_eq!(content_margin_block_end_px(1000.0), 80.0);
        assert_eq!(content_margin_block_end_px(2000.0), 88.0);
    }

    #[test]
    fn artwork_size_respects_every_cap() {
        // Clamp alone: 28vi of 1000px.
        assert_eq!(artwork_inline_size_px(1000.0), 280.0);
        assert_eq!(artwork_inline_size_px(300.0), 120.0);
        assert_eq!(artwork_inline_size_px(2000.0), 340.0);
        // Content cap: 46% of 400px.
        assert_eq!(artwork_size_px(1000.0, 1000.0, 400.0), 184.0);
        // Block cap: 48vb of 500px.
        assert_eq!(artwork_size_px(1000.0, 500.0, 1000.0), 240.0);
        // No cap binds.
        assert_eq!(artwork_size_px(1000.0, 1000.0, 1000.0), 280.0);
        assert_eq!(artwork_radius_px(1.0), 12.0);
        assert_eq!(artwork_radius_px(0.0), 0.0);
    }

    #[test]
    fn type_scales_switch_in_the_narrow_layout() {
        assert_eq!(title_font_size_px(1000.0), 31.0);
        assert_eq!(title_font_size_px(2000.0), 42.0);
        assert_eq!(title_font_size_px(400.0), 20.0);
        assert_eq!(title_font_size_px(300.0), 16.0);
        assert_eq!(title_line_clamp(400.0), 2);
        assert_eq!(title_line_clamp(1000.0), 3);
        assert_eq!(artist_font_size_px(1000.0), 18.0);
        assert_eq!(artist_font_size_px(400.0), 15.2);
        assert_eq!(avatar_size_px(1000.0), 28.0);
        assert_eq!(avatar_size_px(2000.0), 40.0);
        assert_eq!(creator_margin_block_start_px(1000.0), 13.0);
        assert_eq!(creator_margin_block_start_px(400.0), 4.0);
    }

    #[test]
    fn visualizer_and_metadata_visibility() {
        assert!(visualizer_shown(false, false));
        assert!(!visualizer_shown(true, false));
        assert!(!visualizer_shown(false, true));
        assert!(metadata_shown(false, false));
        assert!(!metadata_shown(true, false));
        assert!(metadata_shown(true, true));
    }

    #[test]
    fn player_is_transparent_for_audio_tracks() {
        assert!(player_transparent(true, false));
        assert!(player_transparent(false, true));
        assert!(!player_transparent(false, false));
    }
}
