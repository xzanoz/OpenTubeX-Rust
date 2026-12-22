//! The stylesheet geometry of `WatchVideoTranscript.css`
//! (`src/renderer/components/WatchVideoTranscript/WatchVideoTranscript.css`),
//! the transcript card: header, controls, and segment list.
//!
//! Caller boundary: Vue rendering, `fitHeader()` overflow
//! measuring, windowing and measured chunk heights, scrolling and
//! the sync button, and the theme custom properties stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! segment list fades clipped text at both ends while a separate
//! mask strip keeps the overlay scrollbar sharp (mirrored in RTL),
//! the gap between segments is padding inside each row so chunk
//! heights measure it, and the first row of the first chunk has
//! no top padding.

/// Card top padding; the header's bottom margin outside
/// fullscreen.
pub const CARD_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const HEADER_MARGIN_BLOCK_END_PX: f64 = 16.0;
/// Header gap, title gap, header actions gap.
pub const HEADER_GAP_PX: f64 = 16.0;
pub const TITLE_GAP_PX: f64 = 9.0;
pub const HEADER_ACTIONS_GAP_PX: f64 = 8.0;
/// Round header action buttons and their icon size.
pub const HEADER_ACTION_SIZE_PX: f64 = 40.0;
pub const HEADER_ACTION_FONT_PX: f64 = 20.0;
/// Language menu: offset below the header, inline end inset,
/// inline size, viewport margin, and block size caps
/// (`min(320px, 50dvb)`).
pub const LANGUAGE_MENU_TOP_GAP_PX: f64 = 8.0;
pub const LANGUAGE_MENU_INSET_INLINE_END_PX: f64 = 40.0;
pub const LANGUAGE_MENU_INLINE_PX: f64 = 260.0;
pub const LANGUAGE_MENU_VIEWPORT_MARGIN_PX: f64 = 48.0;
pub const LANGUAGE_MENU_MAX_BLOCK_PX: f64 = 320.0;
pub const LANGUAGE_MENU_MAX_BLOCK_VIEWPORT_FRACTION: f64 = 0.5;
/// In a one-row dock header the menu aligns to the header's end
/// with this inset and stays within the header minus twice it.
pub const LANGUAGE_MENU_DOCK_INSET_PX: f64 = 8.0;
/// Controls row gap and block margins; outside fullscreen the top
/// margin is removed.
pub const CONTROLS_GAP_PX: f64 = 16.0;
pub const CONTROLS_MARGIN_BLOCK_PX: f64 = 16.0;
/// Segment list: fade size at each end, scrollbar reserve strip,
/// and default max block size (`var(--panel-resize-size, 420px)`).
pub const FADE_SIZE_PX: f64 = 16.0;
pub const SCROLLBAR_RESERVE_PX: f64 = 14.0;
pub const SEGMENTS_MAX_BLOCK_FALLBACK_PX: f64 = 420.0;
/// Unmounted chunk estimate per segment: `22px + 1.4em`, the 22px
/// covering both block paddings and the 2px row gap.
pub const CHUNK_ROW_FIXED_PX: f64 = 22.0;
pub const CHUNK_ROW_LINE_EM: f64 = 1.4;
/// Row top padding between segments.
pub const ROW_PADDING_BLOCK_START_PX: f64 = 2.0;
/// Segment: timestamp column width, gap, padding, line height.
pub const TIMESTAMP_COLUMN_EM: f64 = 5.0;
pub const TIMESTAMP_COLUMN_NARROW_EM: f64 = 4.5;
pub const SEGMENT_GAP_PX: f64 = 12.0;
pub const SEGMENT_PADDING_BLOCK_PX: f64 = 10.0;
pub const SEGMENT_PADDING_INLINE_PX: f64 = 12.0;
pub const SEGMENT_PADDING_INLINE_NARROW_PX: f64 = 4.0;
pub const SEGMENT_LINE_HEIGHT: f64 = 1.4;
/// Segment background tint shares: resting and hovered mix the
/// primary text color; the active segment mixes the primary
/// color, stronger while hovered or focused.
pub const SEGMENT_TINT: f64 = 0.06;
pub const SEGMENT_TINT_HOVER: f64 = 0.14;
pub const SEGMENT_ACTIVE_TINT: f64 = 0.24;
pub const SEGMENT_ACTIVE_TINT_HOVER: f64 = 0.32;
/// At or below this width the controls stack and segments narrow.
pub const NARROW_MAX_WIDTH_PX: f64 = 600.0;

/// The header's bottom margin: only outside fullscreen.
pub fn header_margin_block_end_px(fullscreen: bool) -> f64 {
    if fullscreen {
        0.0
    } else {
        HEADER_MARGIN_BLOCK_END_PX
    }
}

/// The controls' top margin: removed outside fullscreen, where
/// the header already spaced them.
pub fn controls_margin_block_start_px(fullscreen: bool) -> f64 {
    if fullscreen {
        CONTROLS_MARGIN_BLOCK_PX
    } else {
        0.0
    }
}

/// A header action's corner token: circular at rest, the medium
/// corner while pressed and not disabled.
pub fn header_action_radius_token(active: bool, disabled: bool) -> &'static str {
    if active && !disabled {
        "--shape-corner-medium"
    } else {
        "50%"
    }
}

/// The language menu's inline size: 260px, capped by the viewport
/// minus 48px; in a dock, capped by the header minus 16px.
pub fn language_menu_inline_px(viewport_inline_px: f64, dock_header_inline_px: Option<f64>) -> f64 {
    let cap = match dock_header_inline_px {
        Some(header) => header - 2.0 * LANGUAGE_MENU_DOCK_INSET_PX,
        None => viewport_inline_px - LANGUAGE_MENU_VIEWPORT_MARGIN_PX,
    };
    LANGUAGE_MENU_INLINE_PX.min(cap)
}

/// The language menu's max block size: `min(320px, 50dvb)`.
pub fn language_menu_max_block_px(viewport_block_px: f64) -> f64 {
    LANGUAGE_MENU_MAX_BLOCK_PX.min(LANGUAGE_MENU_MAX_BLOCK_VIEWPORT_FRACTION * viewport_block_px)
}

/// The segment list's max block size: the panel resize size when
/// set, else 420px.
pub fn segments_max_block_px(panel_resize_px: Option<f64>) -> f64 {
    panel_resize_px.unwrap_or(SEGMENTS_MAX_BLOCK_FALLBACK_PX)
}

/// Whether each end of the list fades: the fade classes turn the
/// matching end transparent; without them both ends stay solid.
pub fn fade_transparent(fade_class_present: bool) -> bool {
    fade_class_present
}

/// The mask strips' inline sizes (text strip, scrollbar strip):
/// the reserve is carved out of the list width so the scrollbar
/// stays sharp while text fades.
pub fn mask_strip_inline_px(list_inline_px: f64) -> (f64, f64) {
    (list_inline_px - SCROLLBAR_RESERVE_PX, SCROLLBAR_RESERVE_PX)
}

/// The scrollbar strip's inline position: at the end in LTR, at
/// the start in RTL.
pub fn scrollbar_strip_at_start(rtl: bool) -> bool {
    rtl
}

/// An unmounted chunk's estimated block size: one line per
/// segment plus the fixed padding and gap.
pub fn chunk_estimate_block_px(rows: u32, font_px: f64) -> f64 {
    rows as f64 * (CHUNK_ROW_FIXED_PX + CHUNK_ROW_LINE_EM * font_px)
}

/// A row's top padding: the first row of the first chunk has no
/// gap or neighbor above it.
pub fn row_padding_block_start_px(first_chunk: bool, first_row: bool) -> f64 {
    if first_chunk && first_row {
        0.0
    } else {
        ROW_PADDING_BLOCK_START_PX
    }
}

/// A segment's background tint share and which color it mixes:
/// active segments mix the primary color, others the primary
/// text color; hover and focus strengthen either.
pub fn segment_tint(active: bool, hover_or_focus: bool) -> (f64, &'static str) {
    match (active, hover_or_focus) {
        (true, true) => (SEGMENT_ACTIVE_TINT_HOVER, "--primary-color"),
        (true, false) => (SEGMENT_ACTIVE_TINT, "--primary-color"),
        (false, true) => (SEGMENT_TINT_HOVER, "--primary-text-color"),
        (false, false) => (SEGMENT_TINT, "--primary-text-color"),
    }
}

/// The timestamp column width in em: narrower at or below 600px.
pub fn timestamp_column_em(width_px: f64) -> f64 {
    if width_px <= NARROW_MAX_WIDTH_PX {
        TIMESTAMP_COLUMN_NARROW_EM
    } else {
        TIMESTAMP_COLUMN_EM
    }
}

/// A segment's inline padding: narrower at or below 600px.
pub fn segment_padding_inline_px(width_px: f64) -> f64 {
    if width_px <= NARROW_MAX_WIDTH_PX {
        SEGMENT_PADDING_INLINE_NARROW_PX
    } else {
        SEGMENT_PADDING_INLINE_PX
    }
}

/// Which header parts `fitHeader()` overflow hides, by level:
/// the title icon at levels 1-3, the actions at 2-3, the language
/// action at 3, and the More action below level 2 (it only
/// appears once something moved into it).
pub fn header_part_hidden(part: &str, overflow_level: u8) -> bool {
    match part {
        "titleIcon" => (1..=3).contains(&overflow_level),
        "actions" => (2..=3).contains(&overflow_level),
        "languageAction" => overflow_level == 3,
        "moreAction" => !(2..=3).contains(&overflow_level),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_moves_the_spacing() {
        assert_eq!(header_margin_block_end_px(false), 16.0);
        assert_eq!(header_margin_block_end_px(true), 0.0);
        assert_eq!(controls_margin_block_start_px(false), 0.0);
        assert_eq!(controls_margin_block_start_px(true), 16.0);
        assert_eq!(
            header_action_radius_token(true, false),
            "--shape-corner-medium"
        );
        assert_eq!(header_action_radius_token(true, true), "50%");
        assert_eq!(header_action_radius_token(false, false), "50%");
    }

    #[test]
    fn language_menu_caps_by_viewport_or_dock() {
        assert_eq!(language_menu_inline_px(800.0, None), 260.0);
        assert_eq!(language_menu_inline_px(280.0, None), 232.0);
        assert_eq!(language_menu_inline_px(800.0, Some(240.0)), 224.0);
        assert_eq!(language_menu_max_block_px(800.0), 320.0);
        assert_eq!(language_menu_max_block_px(500.0), 250.0);
    }

    #[test]
    fn segment_list_fade_and_scrollbar_strip() {
        assert_eq!(segments_max_block_px(None), 420.0);
        assert_eq!(segments_max_block_px(Some(300.0)), 300.0);
        assert!(fade_transparent(true));
        assert!(!fade_transparent(false));
        assert_eq!(mask_strip_inline_px(400.0), (386.0, 14.0));
        assert!(scrollbar_strip_at_start(true));
        assert!(!scrollbar_strip_at_start(false));
    }

    #[test]
    fn chunk_estimate_and_first_row_gap() {
        assert_eq!(chunk_estimate_block_px(10, 16.0), 444.0);
        assert_eq!(chunk_estimate_block_px(0, 16.0), 0.0);
        assert_eq!(row_padding_block_start_px(true, true), 0.0);
        assert_eq!(row_padding_block_start_px(true, false), 2.0);
        assert_eq!(row_padding_block_start_px(false, true), 2.0);
    }

    #[test]
    fn segment_tint_and_narrow_layout() {
        assert_eq!(segment_tint(false, false), (0.06, "--primary-text-color"));
        assert_eq!(segment_tint(false, true), (0.14, "--primary-text-color"));
        assert_eq!(segment_tint(true, false), (0.24, "--primary-color"));
        assert_eq!(segment_tint(true, true), (0.32, "--primary-color"));
        assert_eq!(timestamp_column_em(600.0), 4.5);
        assert_eq!(timestamp_column_em(601.0), 5.0);
        assert_eq!(segment_padding_inline_px(600.0), 4.0);
        assert_eq!(segment_padding_inline_px(601.0), 12.0);
    }

    #[test]
    fn overflow_levels_hide_header_parts() {
        assert!(!header_part_hidden("titleIcon", 0));
        assert!(header_part_hidden("titleIcon", 1));
        assert!(!header_part_hidden("actions", 1));
        assert!(header_part_hidden("actions", 2));
        assert!(!header_part_hidden("languageAction", 2));
        assert!(header_part_hidden("languageAction", 3));
        assert!(header_part_hidden("moreAction", 0));
        assert!(header_part_hidden("moreAction", 1));
        assert!(!header_part_hidden("moreAction", 2));
        assert!(!header_part_hidden("moreAction", 3));
    }
}
