//! The stylesheet decisions of `classicPlayerControls.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/classicPlayerControls.css`),
//! the classic option that restores the pre-glass-pill control
//! surfaces: flat transparent buttons, the chapters button's
//! backdrop, darkened overlay surfaces, and the removal of every
//! backdrop filter over the video.
//!
//! Caller boundary: shaka's DOM, the `classicPlayerControls`
//! class, the theme custom properties (`--ui-roundness`,
//! `--ft-chapters-active-color`, `--card-bg-color`, `--bg-color`),
//! and relative-color support detection stay with the caller,
//! which supplies button state. There is no JavaScript unit test
//! for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: every backdrop filter is dropped with
//! `!important` because Chromium can only hand the video to the
//! GPU as an overlay (which RTX Video Super Resolution and RTX
//! HDR need) while no backdrop filter overlaps it, even a
//! faded-out one, and the final rule hiding shaka's unused ad
//! control is not scoped to the classic option at all.

/// Control panel children (buttons, volume and time groups) at
/// rest and hovered: transparent, square-cornered, this opacity.
pub const CONTROL_OPACITY: f64 = 0.9;
pub const CONTROL_OPACITY_HOVER: f64 = 1.0;

/// Chapters button backdrop insets: block 8px, inline 0, so it
/// spans the button's width behind the label.
pub const CHAPTERS_BACKDROP_INSET_BLOCK_PX: f64 = 8.0;
/// Its corner radius factor: `calc(18px * var(--ui-roundness))`.
pub const CHAPTERS_BACKDROP_RADIUS_FACTOR_PX: f64 = 18.0;
/// Compact chapters backdrop: 6px inset on every side and a
/// `calc(50% * var(--ui-roundness))` radius.
pub const CHAPTERS_COMPACT_INSET_PX: f64 = 6.0;
pub const CHAPTERS_COMPACT_RADIUS_PERCENT: f64 = 50.0;
/// Backdrop background alphas: black at rest, white on hover or
/// focus-visible, transparent when compact.
pub const CHAPTERS_BACKDROP_BLACK_ALPHA_PERCENT: f64 = 16.0;
pub const CHAPTERS_BACKDROP_WHITE_ALPHA_PERCENT: f64 = 10.0;
/// Open chapters backdrop: the active color mixed into
/// transparent for the fill and the 1px inset ring.
pub const CHAPTERS_OPEN_FILL_MIX_PERCENT: f64 = 18.0;
pub const CHAPTERS_OPEN_RING_MIX_PERCENT: f64 = 60.0;
pub const CHAPTERS_OPEN_RING_PX: f64 = 1.0;

/// Quick playback rate bar inside the panel: block size and inline
/// padding; flat (no radius, background, shadow, or blur) at full
/// opacity, unlike the other panel children.
pub const QUICK_RATE_BAR_BLOCK_PX: f64 = 48.0;
pub const QUICK_RATE_BAR_PADDING_INLINE_PX: f64 = 2.0;

/// Darkened surface alphas, black unless noted: the phone options
/// sheet, fullscreen actions and the fullscreen overlay scrims,
/// and the chapter overlay / context menu / panel menu at
/// `rgb(12 12 12 / 88%)`.
pub const PHONE_OPTIONS_ALPHA_PERCENT: f64 = 80.0;
pub const FULLSCREEN_SURFACE_ALPHA_PERCENT: f64 = 55.0;
pub const MENU_RGB: (u8, u8, u8) = (12, 12, 12);
pub const MENU_ALPHA_PERCENT: f64 = 88.0;
/// Fullscreen dropdown background: the card color mixed 96% into
/// the background color, since translucent custom themes pair the
/// card color with a blur the classic option removes. With
/// relative-color support both colors are forced opaque first;
/// older WebViews keep the theme colors' alpha.
pub const DROPDOWN_CARD_MIX_PERCENT: f64 = 96.0;

/// Whether the glass pill surfaces render: never under the
/// classic option (`.ft-control-glass` and
/// `.ft-right-control-glass` are `display: none`).
pub fn glass_pills_shown(classic: bool) -> bool {
    !classic
}

/// Whether any backdrop filter may overlap the video: never under
/// the classic option, on the player, every descendant, their
/// `::before` / `::after`, and `::backdrop`, all `!important`.
pub fn backdrop_filter_allowed(classic: bool) -> bool {
    !classic
}

/// Whether shaka's ad info control renders: never, in either
/// option; shaka creates it unused alongside the time display and
/// the hiding rule is unscoped.
pub fn ad_info_shown() -> bool {
    false
}

/// A panel child's opacity: 0.9 at rest, 1 on hover. The quick
/// rate bar is the exception, always 1.
pub fn control_opacity(hover: bool, quick_rate_bar: bool) -> f64 {
    if hover || quick_rate_bar {
        CONTROL_OPACITY_HOVER
    } else {
        CONTROL_OPACITY
    }
}

/// Which background the chapters button's backdrop renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChaptersBackdropBackground {
    /// `rgb(0 0 0 / 16%)`.
    Black,
    /// `rgb(255 255 255 / 10%)` on hover or focus-visible.
    White,
    /// Transparent, in the compact panel.
    Transparent,
    /// The active color mixed 18% into transparent, with the 60%
    /// inset ring, while the chapters list is open.
    OpenActive,
}

/// The chapters backdrop's geometry and background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChaptersBackdrop {
    pub inset_block_px: f64,
    pub inset_inline_px: f64,
    /// Corner radius in px, or `None` for the compact form's
    /// percentage radius (`calc(50% * var(--ui-roundness))`).
    pub radius_px: Option<f64>,
    pub background: ChaptersBackdropBackground,
    /// Whether the 1px inset ring renders (open only).
    pub ring: bool,
}

/// The chapters backdrop for a button state at a `--ui-roundness`
/// value, in stylesheet order: hover/focus lightens it, the
/// compact panel shrinks and clears it, and the open rule,
/// declared last at equal specificity to compact, recolors it and
/// adds the ring while keeping the compact geometry.
pub fn chapters_backdrop(
    hover_or_focus_visible: bool,
    compact: bool,
    open: bool,
    ui_roundness: f64,
) -> ChaptersBackdrop {
    let mut backdrop = ChaptersBackdrop {
        inset_block_px: CHAPTERS_BACKDROP_INSET_BLOCK_PX,
        inset_inline_px: 0.0,
        radius_px: Some(CHAPTERS_BACKDROP_RADIUS_FACTOR_PX * ui_roundness),
        background: if hover_or_focus_visible {
            ChaptersBackdropBackground::White
        } else {
            ChaptersBackdropBackground::Black
        },
        ring: false,
    };
    if compact {
        backdrop.inset_block_px = CHAPTERS_COMPACT_INSET_PX;
        backdrop.inset_inline_px = CHAPTERS_COMPACT_INSET_PX;
        backdrop.radius_px = None;
        backdrop.background = ChaptersBackdropBackground::Transparent;
    }
    if open {
        backdrop.background = ChaptersBackdropBackground::OpenActive;
        backdrop.ring = true;
    }
    backdrop
}

/// The compact backdrop's corner radius as a percentage of its
/// box at a `--ui-roundness` value.
pub fn chapters_compact_radius_percent(ui_roundness: f64) -> f64 {
    CHAPTERS_COMPACT_RADIUS_PERCENT * ui_roundness
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_drops_glass_and_every_backdrop_filter() {
        assert!(!glass_pills_shown(true));
        assert!(glass_pills_shown(false));
        assert!(!backdrop_filter_allowed(true));
        assert!(backdrop_filter_allowed(false));
    }

    #[test]
    fn ad_info_is_hidden_in_both_options() {
        assert!(!ad_info_shown());
    }

    #[test]
    fn controls_sit_at_nine_tenths_until_hovered() {
        assert_eq!(control_opacity(false, false), 0.9);
        assert_eq!(control_opacity(true, false), 1.0);
        // The quick rate bar never dims.
        assert_eq!(control_opacity(false, true), 1.0);
    }

    #[test]
    fn chapters_backdrop_at_rest_and_hovered() {
        let rest = chapters_backdrop(false, false, false, 1.0);
        assert_eq!(rest.inset_block_px, 8.0);
        assert_eq!(rest.inset_inline_px, 0.0);
        assert_eq!(rest.radius_px, Some(18.0));
        assert_eq!(rest.background, ChaptersBackdropBackground::Black);
        assert!(!rest.ring);
        let hover = chapters_backdrop(true, false, false, 0.5);
        assert_eq!(hover.radius_px, Some(9.0));
        assert_eq!(hover.background, ChaptersBackdropBackground::White);
    }

    #[test]
    fn compact_chapters_backdrop_shrinks_and_clears() {
        let compact = chapters_backdrop(true, true, false, 1.0);
        assert_eq!(compact.inset_block_px, 6.0);
        assert_eq!(compact.inset_inline_px, 6.0);
        assert_eq!(compact.radius_px, None);
        assert_eq!(compact.background, ChaptersBackdropBackground::Transparent);
        assert_eq!(chapters_compact_radius_percent(1.0), 50.0);
        assert_eq!(chapters_compact_radius_percent(0.5), 25.0);
    }

    #[test]
    fn open_chapters_backdrop_wins_over_compact() {
        let open = chapters_backdrop(false, true, true, 1.0);
        // Geometry stays compact; the later open rule recolors.
        assert_eq!(open.inset_block_px, 6.0);
        assert_eq!(open.radius_px, None);
        assert_eq!(open.background, ChaptersBackdropBackground::OpenActive);
        assert!(open.ring);
        let open_wide = chapters_backdrop(false, false, true, 1.0);
        assert_eq!(open_wide.inset_block_px, 8.0);
        assert_eq!(open_wide.radius_px, Some(18.0));
    }
}
