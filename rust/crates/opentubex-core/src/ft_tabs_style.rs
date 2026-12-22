//! The stylesheet geometry of `FtTabs.css`
//! (`src/renderer/components/FtTabs/FtTabs.css`), the shared
//! in-page material tabs.
//!
//! Caller boundary: Vue rendering, the tab labels and selection,
//! layout grids and scrolling of the owning view, browser tabs
//! and tab preview cards (their own layout), and the theme custom
//! properties (`--primary-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--divider-color`, `--ui-roundness`,
//! `--oklch-l`, `--native-color-scheme`, `--phone-touch-target`,
//! the `--motion-*` tokens, and the optional
//! `--material-tab-padding-inline`, `--material-tab-min-height`,
//! `--material-tab-font-size`, and
//! `--material-tab-highlight-transition` overrides) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! focus outline is drawn inside the tab (offset -3px), a
//! disabled tab keeps its colors and only changes the cursor,
//! selected tabs tint hover and active at the same 8% (unlike
//! unselected tabs), and segmented highlights only fade because
//! the segment already fills its cell.

/// Gap between tabs in a plain tablist; segmented tabs share one
/// outline, so their gap is zero.
pub const TABLIST_GAP_PX: f64 = 6.0;
pub const SEGMENTED_GAP_PX: f64 = 0.0;
/// Tab padding: 8px block, and inline
/// `var(--material-tab-padding-inline, 16px)`.
pub const TAB_PADDING_BLOCK_PX: f64 = 8.0;
pub const TAB_PADDING_INLINE_DEFAULT_PX: f64 = 16.0;
/// Gap between a tab's icon and label.
pub const TAB_GAP_PX: f64 = 8.0;
/// Tab minimum block size:
/// `var(--material-tab-min-height, 40px)`, raised to
/// `var(--phone-touch-target, 48px)` on coarse pointers.
pub const TAB_MIN_BLOCK_PX: f64 = 40.0;
pub const TAB_MIN_BLOCK_COARSE_DEFAULT_PX: f64 = 48.0;
/// Tab corner radius before the roundness factor:
/// `calc(24px * var(--ui-roundness))`, for plain tabs and for
/// the segmented outline; segmented tabs themselves are square.
pub const TAB_RADIUS_BASE_PX: f64 = 24.0;
/// Tab label line height and weight.
pub const TAB_LINE_HEIGHT: f64 = 1.25;
pub const TAB_FONT_WEIGHT: u32 = 500;
/// Focus outline width and its (inward) offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -3.0;
/// Share of the primary text color mixed into the background of
/// an unselected tab under the pointer, and while pressed:
/// `color-mix(in srgb, var(--primary-text-color) 8%, transparent)`
/// and `12%`. A selected tab mixes its tint color at 8% in both
/// states instead.
pub const HOVER_TEXT_MIX: f64 = 0.08;
pub const ACTIVE_TEXT_MIX: f64 = 0.12;
pub const SELECTED_STATE_TINT_MIX: f64 = 0.08;
/// Segmented outline width, and the divider between segments.
pub const SEGMENTED_BORDER_PX: f64 = 1.0;
/// Share of the tint color in the selection highlight
/// (`::before`), and the inline scale it springs open from.
pub const HIGHLIGHT_TINT_MIX: f64 = 0.20;
pub const HIGHLIGHT_ENTER_SCALE_INLINE: f64 = 0.6;
/// Opacity of the highlight unselected and selected.
pub const HIGHLIGHT_OPACITY: f64 = 0.0;
pub const HIGHLIGHT_SELECTED_OPACITY: f64 = 1.0;
/// OKLCH lightness clamps for the tint and selected label colors
/// where `light-dark()` and relative colors are supported, as
/// multiples of `--oklch-l`: the tint keeps the primary hue at
/// `max(l, 0.7 * var(--oklch-l))` in light themes and
/// `min(l, 0.4 * var(--oklch-l))` in dark ones; the selected
/// label is the opposite way round, `min(l, 0.4 * ...)` in light
/// and `max(l, 0.9 * ...)` in dark, to reach 4.5:1. Without
/// support the tint is the primary color and the label the
/// primary text color.
pub const TINT_LIGHTNESS_LIGHT_FACTOR: f64 = 0.7;
pub const TINT_LIGHTNESS_DARK_FACTOR: f64 = 0.4;
pub const SELECTED_LIGHTNESS_LIGHT_FACTOR: f64 = 0.4;
pub const SELECTED_LIGHTNESS_DARK_FACTOR: f64 = 0.9;

/// A tab's corner radius at a UI roundness factor. Segmented
/// tabs are square even while pressed; a pressed plain tab takes
/// the caller's `--shape-corner-medium` instead.
pub fn tab_radius_px(ui_roundness: f64, segmented: bool) -> f64 {
    if segmented {
        0.0
    } else {
        TAB_RADIUS_BASE_PX * ui_roundness
    }
}

/// A tab's minimum block size: the caller's override when set,
/// else 40px, or the phone touch target (48px by default) on
/// coarse pointers.
pub fn tab_min_block_px(
    coarse_pointer: bool,
    override_px: Option<f64>,
    touch_target_px: f64,
) -> f64 {
    override_px.unwrap_or(if coarse_pointer {
        touch_target_px
    } else {
        TAB_MIN_BLOCK_PX
    })
}

/// Which color a tab background mixes in, and how much of it.
/// `None` is the transparent rest background; disabled tabs never
/// tint, and a selected tab's rest background is transparent
/// too, its color coming from the highlight layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundMix {
    PrimaryText,
    Tint,
}

pub fn background_mix(
    selected: bool,
    hover: bool,
    active: bool,
    disabled: bool,
) -> Option<(BackgroundMix, f64)> {
    if disabled || (!hover && !active) {
        return None;
    }
    if selected {
        Some((BackgroundMix::Tint, SELECTED_STATE_TINT_MIX))
    } else if active {
        Some((BackgroundMix::PrimaryText, ACTIVE_TEXT_MIX))
    } else {
        Some((BackgroundMix::PrimaryText, HOVER_TEXT_MIX))
    }
}

/// The tint color's OKLCH lightness in a light or dark theme,
/// given the primary color's lightness `l` and `--oklch-l`.
pub fn tint_lightness(light_theme: bool, l: f64, oklch_l: f64) -> f64 {
    if light_theme {
        l.max(TINT_LIGHTNESS_LIGHT_FACTOR * oklch_l)
    } else {
        l.min(TINT_LIGHTNESS_DARK_FACTOR * oklch_l)
    }
}

/// The selected label's OKLCH lightness, opposite its tint.
pub fn selected_lightness(light_theme: bool, l: f64, oklch_l: f64) -> f64 {
    if light_theme {
        l.min(SELECTED_LIGHTNESS_LIGHT_FACTOR * oklch_l)
    } else {
        l.max(SELECTED_LIGHTNESS_DARK_FACTOR * oklch_l)
    }
}

/// An RGB channel of those relative colors, clamped to 0-255.
pub fn clamp_channel(channel: f64) -> f64 {
    channel.clamp(0.0, 255.0)
}

/// One tab's inline size when tabs share the row: the row minus
/// the gaps (and, segmented, the outline and dividers), split
/// evenly. `fitLabels` tabs also keep at least their label's
/// max-content size, even past the row's end.
pub fn tab_inline_px(row_inline_px: f64, tabs: u32, segmented: bool) -> f64 {
    if tabs == 0 {
        return 0.0;
    }
    let gaps = if segmented {
        SEGMENTED_GAP_PX * (tabs - 1) as f64
            + 2.0 * SEGMENTED_BORDER_PX
            + SEGMENTED_BORDER_PX * (tabs - 1) as f64
    } else {
        TABLIST_GAP_PX * (tabs - 1) as f64
    };
    (row_inline_px - gaps) / tabs as f64
}

/// The highlight layer's inline scale: it springs open from 0.6
/// when selected, except in segmented tablists, where it only
/// fades and never scales.
pub fn highlight_scale_inline(selected: bool, segmented: bool) -> f64 {
    if selected || segmented {
        1.0
    } else {
        HIGHLIGHT_ENTER_SCALE_INLINE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_scales_with_roundness_unless_segmented() {
        assert_eq!(tab_radius_px(1.0, false), 24.0);
        assert_eq!(tab_radius_px(0.5, false), 12.0);
        assert_eq!(tab_radius_px(1.0, true), 0.0);
    }

    #[test]
    fn min_block_follows_pointer_and_override() {
        assert_eq!(tab_min_block_px(false, None, 48.0), 40.0);
        assert_eq!(tab_min_block_px(true, None, 48.0), 48.0);
        assert_eq!(tab_min_block_px(true, None, 52.0), 52.0);
        assert_eq!(tab_min_block_px(true, Some(36.0), 48.0), 36.0);
    }

    #[test]
    fn background_mixes_by_state() {
        assert_eq!(background_mix(false, false, false, false), None);
        assert_eq!(
            background_mix(false, true, false, false),
            Some((BackgroundMix::PrimaryText, 0.08))
        );
        assert_eq!(
            background_mix(false, true, true, false),
            Some((BackgroundMix::PrimaryText, 0.12))
        );
        // Selected hover and active tint alike.
        assert_eq!(
            background_mix(true, true, false, false),
            Some((BackgroundMix::Tint, 0.08))
        );
        assert_eq!(
            background_mix(true, false, true, false),
            Some((BackgroundMix::Tint, 0.08))
        );
        assert_eq!(background_mix(false, true, true, true), None);
    }

    #[test]
    fn lightness_clamps_opposite_for_tint_and_label() {
        assert_eq!(tint_lightness(true, 0.5, 1.0), 0.7);
        assert_eq!(tint_lightness(true, 0.8, 1.0), 0.8);
        assert_eq!(tint_lightness(false, 0.5, 1.0), 0.4);
        assert_eq!(selected_lightness(true, 0.5, 1.0), 0.4);
        assert_eq!(selected_lightness(false, 0.5, 1.0), 0.9);
        assert_eq!(clamp_channel(-3.0), 0.0);
        assert_eq!(clamp_channel(300.0), 255.0);
        assert_eq!(clamp_channel(128.0), 128.0);
    }

    #[test]
    fn tabs_share_the_row() {
        // 312px, three tabs, two 6px gaps.
        assert_eq!(tab_inline_px(312.0, 3, false), 100.0);
        // Segmented: outline plus two dividers come off instead.
        assert_eq!(tab_inline_px(304.0, 3, true), 100.0);
        assert_eq!(tab_inline_px(304.0, 0, true), 0.0);
    }

    #[test]
    fn highlight_scales_except_when_segmented() {
        assert_eq!(highlight_scale_inline(false, false), 0.6);
        assert_eq!(highlight_scale_inline(true, false), 1.0);
        assert_eq!(highlight_scale_inline(false, true), 1.0);
    }
}
