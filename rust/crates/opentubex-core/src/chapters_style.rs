//! The stylesheet geometry of `chapters.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/chapters.css`),
//! the docked chapters panel in fullscreen and full window mode
//! and the chapters button in the control bar.
//!
//! Caller boundary: Shaka's control bar DOM, the chapter data and
//! open state, dock resizing and reordering, and the theme
//! properties (`--side-panel-width`, `--fullscreen-dock-bg`,
//! `--side-nav-hover-color`, `--primary-text-color`,
//! `--tertiary-text-color`, `--seekbar-played-color`,
//! `--primary-color`, `--ui-roundness`, and the safe-area insets)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the panel slides past its own margin so no sliver
//! shows, the width handle only exists in fullscreen and full
//! window, and dock cursors override Shaka's hidden cursor while
//! resizing or reordering.

/// Panel inset from the player edges and its stacking order.
pub const OVERLAY_INSET_PX: f64 = 12.0;
pub const OVERLAY_Z_INDEX: i32 = 4;
/// Panel border width, corner radius before `--ui-roundness`, and
/// slide duration.
pub const OVERLAY_BORDER_PX: f64 = 1.0;
pub const OVERLAY_RADIUS_PX: f64 = 12.0;
pub const SLIDE_MS: f64 = 260.0;
/// Header height, inline padding, title size and gap, icon size.
pub const HEADER_BLOCK_PX: f64 = 52.0;
pub const HEADER_PADDING_INLINE_START_PX: f64 = 14.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 8.0;
pub const TITLE_FONT_PX: f64 = 18.0;
pub const TITLE_GAP_PX: f64 = 9.0;
pub const TITLE_ICON_PX: f64 = 22.0;
/// Close button size and type.
pub const CLOSE_PX: f64 = 36.0;
pub const CLOSE_FONT_PX: f64 = 18.0;
/// Note row padding, gap, and type.
pub const NOTE_PADDING_BLOCK_PX: f64 = 8.0;
pub const NOTE_PADDING_INLINE_PX: f64 = 14.0;
pub const NOTE_GAP_PX: f64 = 8.0;
pub const NOTE_FONT_PX: f64 = 13.0;
/// Chapters button height, gap, inline margin and padding, and
/// its widest size: 260px or 28vw.
pub const BUTTON_BLOCK_PX: f64 = 48.0;
pub const BUTTON_GAP_PX: f64 = 6.0;
pub const BUTTON_MARGIN_INLINE_PX: f64 = 6.0;
pub const BUTTON_PADDING_INLINE_START_PX: f64 = 12.0;
pub const BUTTON_PADDING_INLINE_END_PX: f64 = 9.0;
pub const BUTTON_MAX_PX: f64 = 260.0;
pub const BUTTON_MAX_VIEWPORT_SHARE: f64 = 0.28;
/// Compact chapters button: a 48px square with tight padding.
pub const COMPACT_BUTTON_PX: f64 = 48.0;
pub const COMPACT_PADDING_INLINE_PX: f64 = 2.0;
/// Current chapter title type and the chevron box.
pub const CURRENT_TITLE_FONT_PX: f64 = 12.0;
pub const CHEVRON_INLINE_PX: f64 = 12.0;
pub const CHEVRON_BLOCK_PX: f64 = 16.0;
pub const CHEVRON_FONT_PX: f64 = 18.0;
/// Chevron rotation while the panel is open.
pub const CHEVRON_OPEN_DEG: f64 = 90.0;
/// The chapters icon's resting scale in the full button.
pub const ICON_REST_SCALE: f64 = 0.75;
/// Resize handles: the row handle's height and inline inset, the
/// column handle's width, and both grips.
pub const ROW_HANDLE_BLOCK_PX: f64 = 10.0;
pub const ROW_HANDLE_INSET_INLINE_PX: f64 = 10.0;
pub const COLUMN_HANDLE_INLINE_PX: f64 = 12.0;
pub const GRIP_LONG_PX: f64 = 42.0;
pub const GRIP_SHORT_PX: f64 = 3.0;
pub const HANDLE_Z_INDEX: i32 = 5;

/// The panel's inline size: the side panel width minus both 12px
/// insets.
pub fn overlay_inline_px(side_panel_width_px: f64) -> f64 {
    side_panel_width_px - 2.0 * OVERLAY_INSET_PX
}

/// The panel's corner radius scaled by `--ui-roundness`, and the
/// pill radius of the handle grips.
pub fn overlay_radius_px(ui_roundness: f64) -> f64 {
    OVERLAY_RADIUS_PX * ui_roundness
}

pub fn grip_radius_px(ui_roundness: f64) -> f64 {
    999.0 * ui_roundness
}

/// The slide distance as a share of the panel plus the extra
/// pixels past its margin, signed for the writing direction.
pub fn slide_extra_px() -> f64 {
    2.0 * OVERLAY_INSET_PX
}

pub fn slide_shift_px(panel_inline_px: f64, rtl: bool) -> f64 {
    let shift = panel_inline_px + slide_extra_px();
    if rtl {
        -shift
    } else {
        shift
    }
}

/// The width handle shows only in fullscreen and full window.
pub fn width_handle_shown(fullscreen: bool, full_window: bool) -> bool {
    fullscreen || full_window
}

/// The width handle's inline-end offset: it fills the gap between
/// the pushed video and the dock column.
pub fn width_handle_inset_end_px(side_panel_width_px: f64) -> f64 {
    side_panel_width_px - COLUMN_HANDLE_INLINE_PX
}

/// A handle grip's opacity: clear until hovered, focused, active,
/// or dragged.
pub fn grip_opacity(hover_focus_active: bool, dragging: bool) -> f64 {
    if hover_focus_active || dragging {
        1.0
    } else {
        0.0
    }
}

/// The cursor forced over the whole player while a dock gesture
/// runs, or none. Reordering wins over resizing in the cascade
/// only when both classes are present in that order; callers pass
/// the single active gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockGesture {
    None,
    ResizeRow,
    ResizeColumn,
    Reorder,
}

pub fn gesture_cursor(gesture: DockGesture) -> Option<&'static str> {
    match gesture {
        DockGesture::None => None,
        DockGesture::ResizeRow => Some("row-resize"),
        DockGesture::ResizeColumn => Some("col-resize"),
        DockGesture::Reorder => Some("grabbing"),
    }
}

/// Dock headers take the grab cursor while reordering is armed.
pub fn header_cursor(reorderable: bool) -> Option<&'static str> {
    reorderable.then_some("grab")
}

/// The chapters button's maximum inline size.
pub fn button_max_inline_px(viewport_width_px: f64) -> f64 {
    BUTTON_MAX_PX.min(BUTTON_MAX_VIEWPORT_SHARE * viewport_width_px)
}

/// The chapters button's inline size, margin, and padding in the
/// full and compact forms. The full form sizes to its title.
pub fn button_inline_px(compact: bool, title_inline_px: f64) -> f64 {
    if compact {
        COMPACT_BUTTON_PX
    } else {
        title_inline_px
    }
}

pub fn button_margin_inline_px(compact: bool) -> f64 {
    if compact {
        0.0
    } else {
        BUTTON_MARGIN_INLINE_PX
    }
}

pub fn button_padding_inline_px(compact: bool) -> (f64, f64) {
    if compact {
        (COMPACT_PADDING_INLINE_PX, COMPACT_PADDING_INLINE_PX)
    } else {
        (BUTTON_PADDING_INLINE_START_PX, BUTTON_PADDING_INLINE_END_PX)
    }
}

/// The chapters icon inside the button: hidden at rest in the full
/// form, shown at full scale in the compact form.
pub fn icon_opacity(compact: bool) -> f64 {
    if compact {
        1.0
    } else {
        0.0
    }
}

pub fn icon_scale(compact: bool) -> f64 {
    if compact {
        1.0
    } else {
        ICON_REST_SCALE
    }
}

/// The title and chevron fade and shift out in the compact form.
pub fn title_opacity(compact: bool) -> f64 {
    if compact {
        0.0
    } else {
        1.0
    }
}

pub fn title_shift_px(compact: bool) -> f64 {
    if compact {
        -8.0
    } else {
        0.0
    }
}

/// The chevron rotation: turned while the panel is open.
pub fn chevron_rotate_deg(open: bool) -> f64 {
    if open {
        CHEVRON_OPEN_DEG
    } else {
        0.0
    }
}

/// Transitions pause while the bar measures the chapters button.
pub fn transition_none(measuring: bool) -> bool {
    measuring
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_sizes_from_the_side_panel_width() {
        assert_eq!(overlay_inline_px(400.0), 376.0);
        assert_eq!(overlay_radius_px(0.5), 6.0);
        assert_eq!(grip_radius_px(1.0), 999.0);
        assert_eq!(slide_extra_px(), 24.0);
        assert_eq!(slide_shift_px(376.0, false), 400.0);
        assert_eq!(slide_shift_px(376.0, true), -400.0);
    }

    #[test]
    fn width_handle_only_in_fullscreen_or_full_window() {
        assert!(width_handle_shown(true, false));
        assert!(width_handle_shown(false, true));
        assert!(!width_handle_shown(false, false));
        assert_eq!(width_handle_inset_end_px(400.0), 388.0);
        assert_eq!(grip_opacity(false, false), 0.0);
        assert_eq!(grip_opacity(true, false), 1.0);
        assert_eq!(grip_opacity(false, true), 1.0);
    }

    #[test]
    fn dock_gesture_cursors() {
        assert_eq!(gesture_cursor(DockGesture::None), None);
        assert_eq!(gesture_cursor(DockGesture::ResizeRow), Some("row-resize"));
        assert_eq!(
            gesture_cursor(DockGesture::ResizeColumn),
            Some("col-resize")
        );
        assert_eq!(gesture_cursor(DockGesture::Reorder), Some("grabbing"));
        assert_eq!(header_cursor(true), Some("grab"));
        assert_eq!(header_cursor(false), None);
    }

    #[test]
    fn chapters_button_full_and_compact() {
        assert_eq!(button_max_inline_px(1000.0), 260.0);
        assert_eq!(button_max_inline_px(500.0), 140.0);
        assert_eq!(button_inline_px(false, 180.0), 180.0);
        assert_eq!(button_inline_px(true, 180.0), 48.0);
        assert_eq!(button_margin_inline_px(false), 6.0);
        assert_eq!(button_margin_inline_px(true), 0.0);
        assert_eq!(button_padding_inline_px(false), (12.0, 9.0));
        assert_eq!(button_padding_inline_px(true), (2.0, 2.0));
        assert_eq!(icon_opacity(false), 0.0);
        assert_eq!(icon_scale(false), 0.75);
        assert_eq!(icon_opacity(true), 1.0);
        assert_eq!(icon_scale(true), 1.0);
        assert_eq!(title_opacity(true), 0.0);
        assert_eq!(title_shift_px(true), -8.0);
        assert_eq!(title_opacity(false), 1.0);
        assert_eq!(chevron_rotate_deg(true), 90.0);
        assert_eq!(chevron_rotate_deg(false), 0.0);
        assert!(transition_none(true));
        assert!(!transition_none(false));
    }
}
