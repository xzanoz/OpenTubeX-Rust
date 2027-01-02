//! Centered play/pause geometry of `miniBarButtons.css`
//! (`src/renderer/components/FtShakaVideoPlayer/overlays/miniBarButtons.css`),
//! shared by the mobile mini bar (`MobileMiniBar.css`) and the
//! settings preview (`MiniPlayerPreview.css`).
//!
//! Caller boundary: the bar element is the size container
//! (`container-type: inline-size`, `z-index: 1` on the real bar's
//! overlay so the stacking context stays above the posters; the
//! preview's mobile window is its container). The caller puts
//! [`CENTERED_CLASS`] on the buttons row when [`centered`] holds,
//! [`PLAY_CLASS`] on the play/pause button, and the
//! `--mini-before` / `--mini-after` counts from
//! [`style_vars`] on the row. The preview shrinks the bar through
//! `--u` (one pixel of a 360px phone); the real bar uses `--u: 1px`.
//! Physical left/right and LTR direction are kept in RTL, as the
//! upstream rules do.

/// Class that centers play/pause in the bar.
pub const CENTERED_CLASS: &str = "miniBarButtons";
/// Class marking the play/pause button inside the centered row.
pub const PLAY_CLASS: &str = "miniBarPlay";
/// The bar (or preview window) is the inline-size container the
/// `cqi` lengths in the centered rules resolve against.
pub const CONTAINER_TYPE: &str = "inline-size";
/// Stacking order of the real bar's overlay: a size container is a
/// stacking context in older WebViews, which would otherwise put
/// the buttons below the posters.
pub const OVERLAY_Z: i32 = 1;

/// Play/pause inline size, in `--u` units.
pub const PLAY_UNITS: f64 = 48.0;
/// Gap between buttons in the centered row, in `--u` units. The
/// single-row untitled form overrides it to zero.
pub const GAP_UNITS: f64 = 8.0;
/// Side buttons shrink toward this floor before play/pause gives
/// way, in `--u` units.
pub const BUTTON_MIN_UNITS: f64 = 40.0;
/// Single-row untitled: buttons start clear of the thumbnail.
pub const UNTITLED_START_PX: f64 = 72.0;
/// Single-row untitled: space kept at the end, and the larger
/// reserve when the hide button sits there. The settings preview
/// always reserves the hide button's space.
pub const UNTITLED_END_PX: f64 = 4.0;
pub const UNTITLED_END_DISMISSIBLE_PX: f64 = 52.0;
/// Single-row titled: the buttons follow the title at the end,
/// clear of the hide button when there is one. Centered buttons
/// would leave the title too little space.
pub const SINGLE_ROW_RIGHT_PX: f64 = 4.0;
pub const SINGLE_ROW_RIGHT_DISMISSIBLE_PX: f64 = 52.0;
/// The preview's `--u` is calibrated to a phone this wide.
pub const PREVIEW_REFERENCE_INLINE_PX: f64 = 360.0;

/// Whether play/pause is centered: always in the two-row bar, and
/// in the single-row bar only without the title, whose space the
/// buttons then take.
pub fn centered(single_row: bool, title: bool) -> bool {
    !single_row || !title
}

/// The `--mini-before` / `--mini-after` counts for the row's inline
/// style, from the play/pause index and the total button count.
pub fn style_vars(buttons_before_play: usize, button_count: usize) -> String {
    let after = button_count.saturating_sub(buttons_before_play + 1);
    format!("--mini-before: {buttons_before_play}; --mini-after: {after};")
}

/// One `--u` unit in CSS pixels in the settings preview:
/// `calc(min(100cqi, 360px) / 360)`.
pub fn preview_unit_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(PREVIEW_REFERENCE_INLINE_PX) / PREVIEW_REFERENCE_INLINE_PX
}

/// Resolved geometry of the buttons row at a container inline size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiniBarButtonsLayout {
    pub centered: bool,
    /// `--mini-start`: space kept before the row.
    pub start_px: f64,
    /// `--mini-end`: space kept after the row (the hide button's
    /// reserve in the single-row forms).
    pub end_px: f64,
    pub gap_px: f64,
    /// Inline size of each side button; play/pause keeps
    /// `play_px` unless the row cannot fit at all.
    pub button_px: f64,
    pub play_px: f64,
    pub padding_left_px: f64,
    /// Play/pause center minus the bar center; zero when centered
    /// and the side buttons fit around it.
    pub play_center_offset_px: f64,
}

/// The `miniBarButtons.css` calculation, resolved. `unit_px` is
/// `--u` in CSS pixels: 1 on the real bar,
/// [`preview_unit_px`] in the preview. In the single-row titled
/// form the row is not centered and sits at the end instead.
pub fn layout(
    container_inline_px: f64,
    buttons_before_play: usize,
    buttons_after_play: usize,
    single_row: bool,
    title: bool,
    dismissible: bool,
    unit_px: f64,
) -> MiniBarButtonsLayout {
    let play_px = PLAY_UNITS * unit_px;
    if !centered(single_row, title) {
        let end_px = if dismissible {
            SINGLE_ROW_RIGHT_DISMISSIBLE_PX
        } else {
            SINGLE_ROW_RIGHT_PX
        } * unit_px;
        let count = buttons_before_play + buttons_after_play + 1;
        let padding_left_px = container_inline_px - end_px - count as f64 * play_px;
        return MiniBarButtonsLayout {
            centered: false,
            start_px: 0.0,
            end_px,
            gap_px: 0.0,
            button_px: play_px,
            play_px,
            padding_left_px,
            play_center_offset_px: padding_left_px
                + buttons_before_play as f64 * play_px
                + play_px / 2.0
                - container_inline_px / 2.0,
        };
    }

    let (start_px, end_px, gap_px) = if single_row {
        (
            UNTITLED_START_PX * unit_px,
            if dismissible {
                UNTITLED_END_DISMISSIBLE_PX
            } else {
                UNTITLED_END_PX
            } * unit_px,
            0.0,
        )
    } else {
        (0.0, 0.0, GAP_UNITS * unit_px)
    };
    let before = buttons_before_play as f64;
    let after = buttons_after_play as f64;
    // `--mini-beside`: half the bar less half of play/pause, the
    // room each side gets when play/pause sits in the middle.
    let beside_px = container_inline_px / 2.0 - play_px / 2.0;
    let button_px = play_px
        .min(
            (container_inline_px - start_px - end_px - play_px) / (before + after).max(1.0)
                - gap_px,
        )
        .min((BUTTON_MIN_UNITS * unit_px).max(
            ((beside_px - start_px) / before.max(1.0)).min((beside_px - end_px) / after.max(1.0))
                - gap_px,
        ));
    let padding_left_px = start_px.max(
        (beside_px - before * (button_px + gap_px))
            .min(container_inline_px - end_px - play_px - (before + after) * (button_px + gap_px)),
    );
    MiniBarButtonsLayout {
        centered: true,
        start_px,
        end_px,
        gap_px,
        button_px,
        play_px,
        padding_left_px,
        play_center_offset_px: padding_left_px + before * (button_px + gap_px) + play_px / 2.0
            - container_inline_px / 2.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offset(container: f64, before: usize, after: usize) -> f64 {
        layout(container, before, after, false, true, true, 1.0).play_center_offset_px
    }

    #[test]
    fn play_stays_centered_whatever_is_beside_it() {
        // Every split of the five mini player buttons, on a bar
        // wide enough for the side buttons at full size.
        for before in 0..=4 {
            for after in 0..=(4 - before) {
                assert_eq!(
                    offset(720.0, before, after),
                    0.0,
                    "{before} before, {after} after"
                );
            }
        }
        // A 360px phone bar with the default two buttons each side.
        assert_eq!(offset(360.0, 2, 2), 0.0);
        assert_eq!(offset(360.0, 0, 0), 0.0);
        assert_eq!(offset(360.0, 1, 0), 0.0);
        assert_eq!(offset(360.0, 0, 1), 0.0);
    }

    #[test]
    fn side_buttons_shrink_before_play_moves() {
        // Three before, one after, on a 360px bar: the side
        // buttons narrow below 48px and play/pause stays centered.
        let narrow = layout(360.0, 3, 1, false, true, true, 1.0);
        assert!(narrow.button_px < 48.0, "{}", narrow.button_px);
        assert_eq!(narrow.play_px, 48.0);
        assert_eq!(narrow.play_center_offset_px, 0.0);
        // All four on one side cannot fit around the center even
        // at the 40px floor, so play/pause is pushed off center
        // rather than the buttons vanishing.
        let crowded = layout(360.0, 4, 0, false, true, true, 1.0);
        assert_eq!(crowded.button_px, 40.0);
        assert!(crowded.play_center_offset_px > 0.0);
    }

    #[test]
    fn single_row_titled_buttons_follow_the_title() {
        assert!(!centered(true, true));
        assert!(centered(true, false));
        assert!(centered(false, true));
        let titled = layout(360.0, 2, 2, true, true, true, 1.0);
        assert!(!titled.centered);
        assert_eq!(titled.end_px, 52.0);
        assert_ne!(titled.play_center_offset_px, 0.0);
        let titled_keep = layout(360.0, 2, 2, true, true, false, 1.0);
        assert_eq!(titled_keep.end_px, 4.0);
    }

    #[test]
    fn single_row_untitled_clears_thumbnail_and_hide_button() {
        let untitled = layout(360.0, 2, 2, true, false, false, 1.0);
        assert!(untitled.centered);
        assert_eq!(untitled.start_px, 72.0);
        assert_eq!(untitled.end_px, 4.0);
        assert_eq!(untitled.gap_px, 0.0);
        assert!(untitled.padding_left_px >= 72.0);
        // Dismissible reserves the hide button's 52px at the end,
        // and the row still ends clear of it.
        let dismissible = layout(360.0, 2, 2, true, false, true, 1.0);
        assert_eq!(dismissible.end_px, 52.0);
        let row_end =
            dismissible.padding_left_px + 4.0 * dismissible.button_px + dismissible.play_px;
        assert!(row_end <= 360.0 - 52.0, "{row_end}");
    }

    #[test]
    fn preview_unit_shrinks_the_bar() {
        assert_eq!(preview_unit_px(360.0), 1.0);
        assert_eq!(preview_unit_px(720.0), 1.0);
        assert_eq!(preview_unit_px(180.0), 0.5);
        // The preview reserves the hide button's space in the
        // untitled single row, scaled by --u.
        let preview = layout(180.0, 2, 2, true, false, true, preview_unit_px(180.0));
        assert_eq!(preview.start_px, 36.0);
        assert_eq!(preview.end_px, 26.0);
        assert_eq!(preview.play_px, 24.0);
    }

    #[test]
    fn style_vars_count_each_side() {
        assert_eq!(style_vars(2, 5), "--mini-before: 2; --mini-after: 2;");
        assert_eq!(style_vars(0, 5), "--mini-before: 0; --mini-after: 4;");
        assert_eq!(style_vars(4, 5), "--mini-before: 4; --mini-after: 0;");
        assert_eq!(style_vars(0, 1), "--mini-before: 0; --mini-after: 0;");
    }
}
