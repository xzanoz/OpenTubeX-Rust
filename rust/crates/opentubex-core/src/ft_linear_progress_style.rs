//! The stylesheet geometry of `FtLinearProgress.css`
//! (`src/renderer/components/FtLinearProgress/FtLinearProgress.css`),
//! the Material 3 Expressive linear progress indicator: a traveling
//! wave (or flat bar), a gap, the remaining track, and a stop dot.
//!
//! Caller boundary: Vue rendering, the `--progress-fraction` value,
//! the theme custom properties (`--primary-color`,
//! `--motion-slow-effects`), the wave mask image, and running the
//! animations stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the indeterminate segment rests at a 61%
//! shift when animations are off, its keyframes run from -100% to
//! 222.2% of its own 45% width, and the track clip starts a gap
//! past the progress point so it can go negative-width near done.

/// Bar height with the wave; the flat bar is only as tall as the
/// indicator thickness.
pub const HEIGHT_PX: f64 = 10.0;
pub const THICKNESS_PX: f64 = 4.0;
/// Gap between the active indicator and the remaining track.
pub const GAP_PX: f64 = 4.0;
/// One wave period; the wave layer is one wavelength wider than
/// the bar so moving it by a wavelength loops seamlessly.
pub const WAVELENGTH_PX: f64 = 40.0;
/// Share of the primary color in the track color mix.
pub const TRACK_PRIMARY_MIX: f64 = 0.24;
/// Wave loop duration in seconds, linear and infinite.
pub const WAVE_DURATION_S: f64 = 1.0;
/// Indeterminate segment width as a share of the bar, its rest
/// shift, and its keyframe endpoints (shares of its own width).
pub const INDETERMINATE_WIDTH_SHARE: f64 = 0.45;
pub const INDETERMINATE_REST_SHIFT: f64 = 0.61;
pub const INDETERMINATE_FROM_SHIFT: f64 = -1.0;
pub const INDETERMINATE_TO_SHIFT: f64 = 2.222;
/// Indeterminate crossing duration in seconds.
pub const INDETERMINATE_DURATION_S: f64 = 2.0;
/// The track pseudo-elements flanking the indeterminate segment
/// are this many times its width.
pub const INDETERMINATE_TRACK_WIDTH_MULTIPLE: f64 = 3.0;

/// Bar height: the wave height, or just the thickness when flat.
pub fn height_px(flat: bool) -> f64 {
    if flat {
        THICKNESS_PX
    } else {
        HEIGHT_PX
    }
}

/// Corner radius of the indicator, track, and clips: half the
/// thickness.
pub fn corner_radius_px() -> f64 {
    THICKNESS_PX / 2.0
}

/// Block inset of the track (and the indeterminate flanks): the
/// leftover height split evenly above and below.
pub fn track_block_inset_px(flat: bool) -> f64 {
    (height_px(flat) - THICKNESS_PX) / 2.0
}

/// Direction sign: 1 left-to-right, -1 in RTL.
pub fn direction(rtl: bool) -> f64 {
    if rtl {
        -1.0
    } else {
        1.0
    }
}

/// Share of the bar clipped off the active indicator's trailing
/// side: everything past the progress fraction. The clip lands on
/// the inline-end side in LTR and inline-start in RTL.
pub fn active_clip_share(progress_fraction: f64) -> f64 {
    1.0 - progress_fraction
}

/// Inline offset where the remaining track starts, in pixels from
/// the inline-start edge: the progress point plus the gap. Past
/// the bar's end the track clip is empty, leaving only the stop
/// dot clipped away with it.
pub fn track_start_px(bar_inline_px: f64, progress_fraction: f64) -> f64 {
    progress_fraction * bar_inline_px + GAP_PX
}

/// Stop dot diameter: square (`aspect-ratio: 1`) at the track's
/// block size, i.e. the thickness.
pub fn stop_dot_diameter_px() -> f64 {
    THICKNESS_PX
}

/// Wave layer inline size: the bar plus one wavelength, so the
/// loop shift never exposes an edge. The flat bar's layer is
/// exactly the bar (both insets pinned, size auto).
pub fn wave_inline_px(bar_inline_px: f64, flat: bool) -> f64 {
    if flat {
        bar_inline_px
    } else {
        bar_inline_px + WAVELENGTH_PX
    }
}

/// Wave loop shift at a phase in `0..=1`: from one wavelength
/// against the direction back to rest.
pub fn wave_shift_px(phase: f64, rtl: bool) -> f64 {
    direction(rtl) * (phase - 1.0) * WAVELENGTH_PX
}

/// Indeterminate segment inline size in pixels.
pub fn indeterminate_segment_px(bar_inline_px: f64) -> f64 {
    INDETERMINATE_WIDTH_SHARE * bar_inline_px
}

/// Indeterminate shift at a phase in `0..=1`, as a share of the
/// segment's own width, signed by direction: from just before
/// the start to just past the end of the bar.
pub fn indeterminate_shift_share(phase: f64, rtl: bool) -> f64 {
    direction(rtl)
        * (INDETERMINATE_FROM_SHIFT + phase * (INDETERMINATE_TO_SHIFT - INDETERMINATE_FROM_SHIFT))
}

/// Whether the animations run: paused while the app is hidden,
/// for both the wave and the indeterminate segment.
pub fn animation_running(app_hidden: bool) -> bool {
    !app_hidden
}

/// Whether the plain remaining track shows: hidden while
/// indeterminate, where the flanking pseudo-elements carry it.
pub fn track_visible(indeterminate: bool) -> bool {
    !indeterminate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_bar_is_only_as_tall_as_the_indicator() {
        assert_eq!(height_px(false), 10.0);
        assert_eq!(height_px(true), 4.0);
        assert_eq!(track_block_inset_px(false), 3.0);
        assert_eq!(track_block_inset_px(true), 0.0);
        assert_eq!(corner_radius_px(), 2.0);
        assert_eq!(stop_dot_diameter_px(), 4.0);
    }

    #[test]
    fn clips_follow_the_progress_fraction() {
        assert_eq!(active_clip_share(0.0), 1.0);
        assert_eq!(active_clip_share(0.25), 0.75);
        assert_eq!(active_clip_share(1.0), 0.0);
        assert_eq!(track_start_px(200.0, 0.25), 54.0);
        assert_eq!(track_start_px(200.0, 1.0), 204.0);
    }

    #[test]
    fn wave_layer_overhangs_by_one_wavelength() {
        assert_eq!(wave_inline_px(200.0, false), 240.0);
        assert_eq!(wave_inline_px(200.0, true), 200.0);
        assert_eq!(wave_shift_px(0.0, false), -40.0);
        assert_eq!(wave_shift_px(1.0, false), 0.0);
        assert_eq!(wave_shift_px(0.0, true), 40.0);
        assert_eq!(direction(false), 1.0);
        assert_eq!(direction(true), -1.0);
    }

    #[test]
    fn indeterminate_segment_crosses_the_whole_bar() {
        assert_eq!(indeterminate_segment_px(200.0), 90.0);
        assert_eq!(indeterminate_shift_share(0.0, false), -1.0);
        assert_eq!(indeterminate_shift_share(1.0, false), 2.222);
        assert_eq!(indeterminate_shift_share(0.0, true), 1.0);
        assert_eq!(indeterminate_shift_share(1.0, true), -2.222);
        assert!(!track_visible(true));
        assert!(track_visible(false));
    }

    #[test]
    fn animations_pause_while_the_app_is_hidden() {
        assert!(animation_running(false));
        assert!(!animation_running(true));
    }
}
