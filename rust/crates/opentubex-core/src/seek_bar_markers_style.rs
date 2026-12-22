//! The stylesheet geometry of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/seekBarMarkers.css`,
//! the seek-bar markers: sponsor draft, A-B repeat range/handles, and
//! timestamp-note dots.
//!
//! Caller boundary: DOM creation, marker positions/times, drag and
//! click handling, Shaka, and theme properties (`--primary-color`,
//! `--text-with-main-color`, `--ui-roundness`, `--motion-fast-spatial`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved quirks:
//! handles are 44px touch targets whose visible stem is only 2px, the
//! note dot is drawn by an inset pseudo-element inside a 24px target,
//! and both focus rings outrank Shaka's (2px white, different offsets).

pub const RANGE_BORDER_PX: f64 = 2.0;
pub const RANGE_BLOCK_INSET_PX: f64 = -2.0;
pub const RANGE_BORDER_PRIMARY_MIX: f64 = 0.78;
pub const RANGE_BG_PRIMARY_MIX: f64 = 0.32;
pub const INACTIVE_OPACITY: f64 = 0.55;
pub const RANGE_Z: i32 = 0;
pub const NOTE_Z: i32 = 2;
pub const MARKER_Z: i32 = 3;

pub const MARKER_SIZE_PX: f64 = 44.0;
pub const MARKER_BLOCK_START_PX: f64 = -21.0;
pub const MARKER_STEM_INLINE_START_PX: f64 = 21.0;
pub const MARKER_STEM_INLINE_PX: f64 = 2.0;
pub const MARKER_STEM_BLOCK_START_PX: f64 = 13.0;
pub const MARKER_BADGE_SIZE_PX: f64 = 18.0;
pub const MARKER_BADGE_INLINE_START_PX: f64 = 13.0;
pub const MARKER_BADGE_RADIUS_BASE_PX: f64 = 5.0;
pub const MARKER_BADGE_FONT_PX: f64 = 10.0;
pub const MARKER_BADGE_FONT_WEIGHT: u32 = 700;
pub const MARKER_FOCUS_RADIUS_BASE_PX: f64 = 6.0;

pub const NOTE_SIZE_PX: f64 = 24.0;
pub const NOTE_DOT_INSET_PX: f64 = 7.0;
pub const NOTE_DOT_BORDER_PX: f64 = 2.0;
pub const NOTE_HOVER_SCALE: f64 = 1.3;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;

/// Opacity of an A-B range or handle: dimmed when inactive.
pub fn inactive_opacity(active: bool) -> f64 {
    if active {
        1.0
    } else {
        INACTIVE_OPACITY
    }
}

/// Handle cursor: `grabbing` while dragging, else `ew-resize`.
pub fn marker_cursor(dragging: bool) -> &'static str {
    if dragging {
        "grabbing"
    } else {
        "ew-resize"
    }
}

/// Badge colors as tokens: A is black on white, B is
/// `--text-with-main-color` on `--primary-color`.
pub fn badge_colors(is_b: bool) -> (&'static str, &'static str) {
    if is_b {
        ("--text-with-main-color", "--primary-color")
    } else {
        ("#000", "#fff")
    }
}

/// Handle stem color: white for A, primary for B (`currentcolor`).
pub fn marker_color(is_b: bool) -> &'static str {
    if is_b {
        "--primary-color"
    } else {
        "#fff"
    }
}

/// Radius scaled by `--ui-roundness`: badge 5px, focus ring 6px.
pub fn scaled_radius_px(base_px: f64, ui_roundness: f64) -> f64 {
    base_px * ui_roundness
}

/// Visible note-dot diameter: 24px target minus 7px inset each side.
pub fn note_dot_px() -> f64 {
    NOTE_SIZE_PX - 2.0 * NOTE_DOT_INSET_PX
}

/// Note-dot background token: primary, or black when empty.
pub fn note_dot_background(empty: bool) -> &'static str {
    if empty {
        "#000"
    } else {
        "--primary-color"
    }
}

/// Note-dot scale: grows on hover or keyboard focus.
pub fn note_dot_scale(hover: bool, focus_visible: bool) -> f64 {
    if hover || focus_visible {
        NOTE_HOVER_SCALE
    } else {
        1.0
    }
}

/// Focus outline offset: 2px for handles, 0 for round note dots.
pub fn focus_outline_offset_px(is_note: bool) -> f64 {
    if is_note {
        0.0
    } else {
        2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacking_and_inactive_dimming() {
        assert_eq!((RANGE_Z, NOTE_Z, MARKER_Z), (0, 2, 3));
        assert_eq!(inactive_opacity(true), 1.0);
        assert_eq!(inactive_opacity(false), 0.55);
        assert_eq!(RANGE_BORDER_PRIMARY_MIX, 0.78);
        assert_eq!(RANGE_BG_PRIMARY_MIX, 0.32);
    }

    #[test]
    fn handle_geometry_and_cursor() {
        assert_eq!(MARKER_SIZE_PX, 44.0);
        assert_eq!(MARKER_STEM_INLINE_START_PX + MARKER_STEM_INLINE_PX, 23.0);
        assert_eq!(MARKER_BADGE_INLINE_START_PX + MARKER_BADGE_SIZE_PX, 31.0);
        assert_eq!(marker_cursor(false), "ew-resize");
        assert_eq!(marker_cursor(true), "grabbing");
        assert_eq!(scaled_radius_px(MARKER_BADGE_RADIUS_BASE_PX, 2.0), 10.0);
        assert_eq!(scaled_radius_px(MARKER_FOCUS_RADIUS_BASE_PX, 0.5), 3.0);
    }

    #[test]
    fn a_and_b_colors_differ() {
        assert_eq!(badge_colors(false), ("#000", "#fff"));
        assert_eq!(
            badge_colors(true),
            ("--text-with-main-color", "--primary-color")
        );
        assert_eq!(marker_color(false), "#fff");
        assert_eq!(marker_color(true), "--primary-color");
    }

    #[test]
    fn note_dot_inside_its_target() {
        assert_eq!(note_dot_px(), 10.0);
        assert_eq!(note_dot_background(false), "--primary-color");
        assert_eq!(note_dot_background(true), "#000");
        assert_eq!(note_dot_scale(true, false), 1.3);
        assert_eq!(note_dot_scale(false, true), 1.3);
        assert_eq!(note_dot_scale(false, false), 1.0);
        assert_eq!(focus_outline_offset_px(true), 0.0);
        assert_eq!(focus_outline_offset_px(false), 2.0);
    }
}
