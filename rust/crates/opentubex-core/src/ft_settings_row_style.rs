//! The stylesheet geometry of `FtSettingsRow.css`
//! (`src/renderer/components/FtSettingsRow/FtSettingsRow.css`), a
//! Material 3 list item row: leading icon, name with an optional
//! supporting line, and its control at the end.
//!
//! Caller boundary: rendering rows and controls, subgrid support,
//! container queries, and theme tokens stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: rows share
//! the list's columns so controls line up at the widest one's
//! width, a subpage row's whole surface is its button, and above
//! 560px the control icons move into room the text leaves so no
//! icon moves when another appears.

/// Shared list columns: icon column, text, and the control column
/// capped at the smaller of 45% and 420px.
pub const ICON_COLUMN_PX: f64 = 40.0;
pub const COLUMN_GAP_PX: f64 = 16.0;
pub const CONTROL_MAX_PERCENT: f64 = 45.0;
pub const CONTROL_MAX_PX: f64 = 420.0;
/// Row block padding at density 1, scaled by `--ui-density`.
pub const ROW_PADDING_BLOCK_PX: f64 = 12.0;
/// Divider between adjacent rows.
pub const DIVIDER_PX: f64 = 1.0;
/// Switch halo on row hover: ring plus spread.
pub const SWITCH_HALO_RING_PX: f64 = 1.0;
pub const SWITCH_HALO_SPREAD_PX: f64 = 6.0;
/// Subpage row surface reach past the icon and control, and its
/// focus ring.
pub const SUBPAGE_REACH_PX: f64 = 8.0;
pub const SUBPAGE_FOCUS_OUTLINE_PX: f64 = 2.0;
pub const SUBPAGE_FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;
pub const SUBPAGE_BUTTON_FONT_PX: f64 = 18.0;
/// Leading icon box, glyph, and tint share.
pub const ICON_SIZE_PX: f64 = 40.0;
pub const ICON_FONT_PX: f64 = 18.0;
pub const ICON_TINT: f64 = 0.18;
/// Title and description type.
pub const TITLE_FONT_REM: f64 = 1.0;
pub const TITLE_LINE_HEIGHT_REM: f64 = 1.5;
pub const DESCRIPTION_FONT_REM: f64 = 0.875;
pub const DESCRIPTION_LINE_HEIGHT_REM: f64 = 1.25;
pub const DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 2.0;
/// Inline markers beside the title.
pub const PERFORMANCE_MARGIN_INLINE_START_PX: f64 = 6.0;
pub const TOOLTIP_FONT_REM: f64 = 0.875;
pub const TOOLTIP_MARGIN_INLINE_START_PX: f64 = 4.0;
/// Stacked control (wide controls below the text) top margin,
/// and the narrower stacked margin in narrow sections.
pub const STACKED_CONTROL_MARGIN_BLOCK_START_PX: f64 = 10.0;
pub const NARROW_CONTROL_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Sliders in a row share one width so tracks line up; padding
/// or the changed-setting marker gutter moves outside the column.
pub const SLIDER_INLINE_PX: f64 = 260.0;
pub const SLIDER_PADDING_PX: f64 = 5.0;
/// Details slider cap and margins.
pub const DETAILS_SLIDER_MAX_PX: f64 = 380.0;
pub const DETAILS_SLIDER_MARGIN_BLOCK_START_PX: f64 = 4.0;
/// Container width where control icons move beside the text;
/// above it they reserve fixed room in the text's end padding.
pub const WIDE_CONTAINER_PX: f64 = 560.0;
pub const ICON_TOOLTIP_PX: f64 = 32.0;
pub const ICON_SYNC_PX: f64 = 22.0;
pub const ICON_PROFILE_PX: f64 = 22.0;
pub const ICON_RESET_PX: f64 = 22.0;
/// Icons end this far before a select's box or a slider's track.
pub const ICONS_END_GAP_PX: f64 = 8.0;
pub const SLIDER_ICONS_GAP_PX: f64 = 6.0;
/// Changed-setting marker bar beside the icons in wide sections.
pub const CHANGED_MARKER_BORDER_PX: f64 = 3.0;
pub const CHANGED_MARKER_PADDING_INLINE_START_PX: f64 = 9.0;

/// The control column's maximum inline size for a list width:
/// `fit-content(min(45%, 420px))` caps the widest control there.
pub fn control_max_px(list_inline_px: f64) -> f64 {
    (list_inline_px * CONTROL_MAX_PERCENT / 100.0).min(CONTROL_MAX_PX)
}

/// Row block padding at a UI density.
pub fn row_padding_block_px(density: f64) -> f64 {
    ROW_PADDING_BLOCK_PX * density
}

/// Whether a divider shows above a row: every row but the first.
pub fn divider_visible(first: bool) -> bool {
    !first
}

/// Whether a switch row shows the pointer cursor: the whole row
/// toggles, unless its switch is disabled.
pub fn switch_row_pointer(switch_disabled: bool) -> bool {
    !switch_disabled
}

/// Whether the switch halo shows: hover-capable device, row
/// hovered, switch not disabled.
pub fn switch_halo(hover_capable: bool, row_hovered: bool, switch_disabled: bool) -> bool {
    hover_capable && row_hovered && !switch_disabled
}

/// The slider offset outside the control column: its padding, or
/// the marker gutter when larger. In wide sections the marker
/// moves to the icons, so only the padding remains.
pub fn slider_offset_px(marker_gutter_px: f64, wide: bool) -> f64 {
    if wide {
        SLIDER_PADDING_PX
    } else {
        SLIDER_PADDING_PX.max(marker_gutter_px)
    }
}

/// A row slider's inline size including the offset and end
/// padding outside the column.
pub fn slider_inline_px(marker_gutter_px: f64, wide: bool) -> f64 {
    SLIDER_INLINE_PX + slider_offset_px(marker_gutter_px, wide) + SLIDER_PADDING_PX
}

/// A details slider's inline size: the container plus the offset,
/// capped at 380px.
pub fn details_slider_inline_px(container_px: f64, marker_gutter_px: f64) -> f64 {
    (container_px + slider_offset_px(marker_gutter_px, false)).min(DETAILS_SLIDER_MAX_PX)
}

/// Whether the wide icon layout applies: container above 560px.
pub fn wide_layout(container_inline_px: f64) -> bool {
    container_inline_px > WIDE_CONTAINER_PX
}

/// Room reserved in the text's end padding for the control icons
/// present, in wide sections. Icons shown only for some values
/// are furthest out, so each keeps its own fixed slot.
pub fn icon_reserve_px(tooltip: bool, sync: bool, profile: bool, reset: bool) -> f64 {
    let mut reserve = 0.0;
    if tooltip {
        reserve += ICON_TOOLTIP_PX;
    }
    if sync {
        reserve += ICON_SYNC_PX;
    }
    if profile {
        reserve += ICON_PROFILE_PX;
    }
    if reset {
        reserve += ICON_RESET_PX;
    }
    reserve
}

/// The control's grid placement (column start, row): beside the
/// text normally, below it when stacked, and below it in narrow
/// sections unless the row is a switch or subpage row, whose
/// control stays at the end.
pub fn control_placement(stacked: bool, narrow: bool, switch_or_subpage: bool) -> (u32, u32) {
    if stacked || (narrow && !switch_or_subpage) {
        (2, 2)
    } else {
        (3, 1)
    }
}

/// The details block's grid row: below the control when stacked
/// or in narrow non-switch rows, otherwise row 2.
pub fn details_row(stacked: bool, narrow: bool, switch_or_subpage: bool) -> u32 {
    if stacked || (narrow && !switch_or_subpage) {
        3
    } else {
        2
    }
}

/// The control's top margin when it sits below the text: the
/// stacked margin, or the narrow one; zero beside the text. The
/// narrow rule comes later, so it wins when both apply.
pub fn control_margin_block_start_px(stacked: bool, narrow: bool, switch_or_subpage: bool) -> f64 {
    if narrow && !switch_or_subpage {
        NARROW_CONTROL_MARGIN_BLOCK_START_PX
    } else if stacked {
        STACKED_CONTROL_MARGIN_BLOCK_START_PX
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_padding_and_divider() {
        assert_eq!(control_max_px(800.0), 360.0);
        assert_eq!(control_max_px(2000.0), 420.0);
        assert_eq!(row_padding_block_px(1.0), 12.0);
        assert_eq!(row_padding_block_px(0.5), 6.0);
        assert!(!divider_visible(true));
        assert!(divider_visible(false));
    }

    #[test]
    fn switch_row_cursor_and_halo() {
        assert!(switch_row_pointer(false));
        assert!(!switch_row_pointer(true));
        assert!(switch_halo(true, true, false));
        assert!(!switch_halo(false, true, false));
        assert!(!switch_halo(true, true, true));
    }

    #[test]
    fn slider_offset_and_widths() {
        assert_eq!(slider_offset_px(0.0, false), 5.0);
        assert_eq!(slider_offset_px(12.0, false), 12.0);
        assert_eq!(slider_offset_px(12.0, true), 5.0);
        assert_eq!(slider_inline_px(0.0, false), 270.0);
        assert_eq!(slider_inline_px(12.0, false), 277.0);
        assert_eq!(details_slider_inline_px(300.0, 0.0), 305.0);
        assert_eq!(details_slider_inline_px(500.0, 0.0), 380.0);
    }

    #[test]
    fn wide_icons_and_placement() {
        assert!(wide_layout(561.0));
        assert!(!wide_layout(560.0));
        assert_eq!(icon_reserve_px(false, false, false, false), 0.0);
        assert_eq!(icon_reserve_px(true, true, true, true), 98.0);
        assert_eq!(icon_reserve_px(false, false, false, true), 22.0);
        assert_eq!(control_placement(false, false, false), (3, 1));
        assert_eq!(control_placement(true, false, false), (2, 2));
        assert_eq!(control_placement(false, true, false), (2, 2));
        assert_eq!(control_placement(false, true, true), (3, 1));
        assert_eq!(details_row(false, false, false), 2);
        assert_eq!(details_row(true, false, false), 3);
        assert_eq!(details_row(false, true, true), 2);
        assert_eq!(control_margin_block_start_px(true, false, false), 10.0);
        assert_eq!(control_margin_block_start_px(true, true, false), 8.0);
        assert_eq!(control_margin_block_start_px(false, false, false), 0.0);
    }
}
