//! The stylesheet geometry of `controlBarItems.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/controlBarItems.css`),
//! the extra items in the player control bar: the highlight button,
//! the time display group, and the quick playback rate strip.
//!
//! Caller boundary: Shaka's control bar DOM and classes, the
//! highlight and rate data, measuring and collapsing the controls,
//! and the theme properties (`--ui-roundness`,
//! `--ft-control-pill-radius`, `--ft-control-pill-size`,
//! `--ft-controls-fade`, `--primary-color`, `--app-font-family`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the live dot aligns to the capital letters with a `cap`
//! fallback, the rate strip scrolls without a visible scrollbar,
//! and speed controls hide at the live edge.

/// Icon sizes: SponsorBlock, then the highlight button.
pub const SPONSORBLOCK_ICON_PX: f64 = 28.0;
pub const HIGHLIGHT_ICON_PX: f64 = 26.0;
/// Highlight button gap, inline padding, and the margin after a
/// visible chapters button.
pub const HIGHLIGHT_GAP_PX: f64 = 6.0;
pub const HIGHLIGHT_PADDING_INLINE_PX: f64 = 8.0;
pub const AFTER_CHAPTERS_MARGIN_PX: f64 = 2.0;
/// The highlight label's widest size and its collapsed shift.
pub const HIGHLIGHT_LABEL_MAX_PX: f64 = 220.0;
pub const HIGHLIGHT_LABEL_COLLAPSED_SHIFT_PX: f64 = -12.0;
/// Time display group height and inline padding.
pub const TIME_GROUP_BLOCK_PX: f64 = 48.0;
pub const TIME_GROUP_PADDING_INLINE_PX: f64 = 8.0;
/// Font size of the time and highlight label, and the smaller size
/// outside the classic controls.
pub const TIME_FONT_PX: f64 = 14.0;
pub const TIME_FONT_COMPACT_PX: f64 = 13.0;
/// The live dot's size and trailing margin.
pub const LIVE_DOT_PX: f64 = 8.0;
pub const LIVE_DOT_MARGIN_PX: f64 = 6.0;
/// Focus ring of the time group and of a rate button.
pub const TIME_FOCUS_OUTLINE_PX: f64 = 2.0;
pub const TIME_FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;
pub const RATE_FOCUS_OUTLINE_OFFSET_PX: f64 = 1.0;
/// Quick rate strip gap, viewport share, and widest sizes: in the
/// bar, standalone, and while the controls are measuring.
pub const RATE_BAR_GAP_PX: f64 = 3.0;
pub const RATE_BAR_VIEWPORT_SHARE: f64 = 0.70;
pub const RATE_BAR_MAX_PX: f64 = 640.0;
pub const RATE_BAR_MEASURING_MAX_PX: f64 = 180.0;
pub const RATE_BAR_PADDING_INLINE_PX: f64 = 6.0;
/// A rate preset button's minimum height, inline padding, and type.
pub const RATE_BUTTON_MIN_BLOCK_PX: f64 = 26.0;
pub const RATE_BUTTON_PADDING_INLINE_PX: f64 = 6.0;
pub const RATE_BUTTON_FONT_PX: f64 = 10.0;
/// Underline of the channel-default rate.
pub const DEFAULT_RATE_UNDERLINE_PX: f64 = 2.0;
pub const DEFAULT_RATE_UNDERLINE_OFFSET_PX: f64 = 3.0;

/// The pill radius shared by the time group and the rate strip:
/// `calc(999px * var(--ui-roundness))`.
pub fn pill_radius_px(ui_roundness: f64) -> f64 {
    999.0 * ui_roundness
}

/// Whether the highlight label is collapsed: the button itself is
/// collapsed, or the bar hides highlight labels.
pub fn highlight_label_collapsed(button_collapsed: bool, bar_hides_labels: bool) -> bool {
    button_collapsed || bar_hides_labels
}

/// The highlight label's maximum inline size and shift, and the
/// button's gap: all collapse to nothing with the label.
pub fn highlight_label_max_px(collapsed: bool) -> f64 {
    if collapsed {
        0.0
    } else {
        HIGHLIGHT_LABEL_MAX_PX
    }
}

pub fn highlight_label_shift_px(collapsed: bool) -> f64 {
    if collapsed {
        HIGHLIGHT_LABEL_COLLAPSED_SHIFT_PX
    } else {
        0.0
    }
}

pub fn highlight_gap_px(collapsed: bool) -> f64 {
    if collapsed {
        0.0
    } else {
        HIGHLIGHT_GAP_PX
    }
}

/// Transitions pause while the bar measures an uncollapsed
/// highlight button, so the measurement sees its final size.
pub fn highlight_transition_none(measuring: bool, button_collapsed: bool) -> bool {
    measuring && !button_collapsed
}

/// The time and highlight label font size: smaller outside the
/// classic controls.
pub fn time_font_px(classic_controls: bool) -> f64 {
    if classic_controls {
        TIME_FONT_PX
    } else {
        TIME_FONT_COMPACT_PX
    }
}

/// The live dot's vertical alignment: half a cap height minus
/// half the dot, with an em approximation before `cap` units.
pub fn live_dot_align_cap_px(cap_height_px: f64) -> f64 {
    0.5 * cap_height_px - LIVE_DOT_PX / 2.0
}

pub fn live_dot_align_em_px(font_size_px: f64) -> f64 {
    0.35 * font_size_px - LIVE_DOT_PX / 2.0
}

/// The stacked-times layout: the time group turns into a column
/// with no inline padding and an auto-height time line.
pub fn stacked_time_padding_inline_px(stacked: bool) -> f64 {
    if stacked {
        0.0
    } else {
        TIME_GROUP_PADDING_INLINE_PX
    }
}

/// Overflow items (picture-in-picture, captions, marker) hide in
/// the Capacitor tab layout.
pub fn overflow_item_shown(capacitor_tabs: bool) -> bool {
    !capacitor_tabs
}

/// The rate strip's maximum inline size: 70vw capped at 640px,
/// capped tighter at 180px while measuring, and uncapped once it
/// sits in the button panel, where it shrinks instead.
pub fn rate_bar_max_px(viewport_width_px: f64, measuring: bool, in_panel: bool) -> Option<f64> {
    if in_panel && !measuring {
        None
    } else {
        let cap = if measuring {
            RATE_BAR_MEASURING_MAX_PX
        } else {
            RATE_BAR_MAX_PX
        };
        Some((RATE_BAR_VIEWPORT_SHARE * viewport_width_px).min(cap))
    }
}

/// Speed controls hide at the live edge, where Shaka cancels
/// faster speeds and slower ones only fall behind.
pub fn speed_controls_shown(live_edge: bool) -> bool {
    !live_edge
}

/// The spacer gives up its basis while a rate strip is present, so
/// the presets get room before any empty space is reserved.
pub fn spacer_flex_basis(rate_bar_present: bool) -> Option<f64> {
    rate_bar_present.then_some(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_label_collapses_with_the_button_or_the_bar() {
        assert!(highlight_label_collapsed(true, false));
        assert!(highlight_label_collapsed(false, true));
        assert!(!highlight_label_collapsed(false, false));
        assert_eq!(highlight_label_max_px(false), 220.0);
        assert_eq!(highlight_label_max_px(true), 0.0);
        assert_eq!(highlight_label_shift_px(true), -12.0);
        assert_eq!(highlight_label_shift_px(false), 0.0);
        assert_eq!(highlight_gap_px(false), 6.0);
        assert_eq!(highlight_gap_px(true), 0.0);
        assert!(highlight_transition_none(true, false));
        assert!(!highlight_transition_none(true, true));
        assert!(!highlight_transition_none(false, false));
    }

    #[test]
    fn time_group_type_and_live_dot() {
        assert_eq!(time_font_px(true), 14.0);
        assert_eq!(time_font_px(false), 13.0);
        assert_eq!(live_dot_align_cap_px(10.0), 1.0);
        assert_eq!(live_dot_align_em_px(20.0), 3.0);
        assert_eq!(stacked_time_padding_inline_px(true), 0.0);
        assert_eq!(stacked_time_padding_inline_px(false), 8.0);
        assert_eq!(pill_radius_px(0.5), 499.5);
    }

    #[test]
    fn rate_strip_caps_by_viewport_and_state() {
        assert_eq!(rate_bar_max_px(1000.0, false, false), Some(640.0));
        assert_eq!(rate_bar_max_px(800.0, false, false), Some(560.0));
        assert_eq!(rate_bar_max_px(1000.0, true, true), Some(180.0));
        assert_eq!(rate_bar_max_px(200.0, true, true), Some(140.0));
        assert_eq!(rate_bar_max_px(1000.0, false, true), None);
    }

    #[test]
    fn live_edge_and_overflow_hiding() {
        assert!(!speed_controls_shown(true));
        assert!(speed_controls_shown(false));
        assert!(!overflow_item_shown(true));
        assert!(overflow_item_shown(false));
        assert_eq!(spacer_flex_basis(true), Some(0.0));
        assert_eq!(spacer_flex_basis(false), None);
    }
}
