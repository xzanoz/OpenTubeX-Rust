//! The stylesheet geometry of `SideNavMoreOptions.css`
//! (`src/renderer/components/SideNavMoreOptions/SideNavMoreOptions.css`),
//! the mobile "more options" sheet reached from the side navigation.
//!
//! Caller boundary: Vue rendering, pinned-item data and drag reorder,
//! routing, and theme custom properties (`--primary-color`,
//! `--side-nav-hover-color`, `--side-nav-active-color`,
//! `--secondary-text-color`, `--primary-text-color`,
//! `--shape-corner-medium`, `--shape-corner-small`, `--ui-roundness`,
//! `--safe-area-inset-inline-*`, `--mobile-nav-content-height`,
//! `--motion-*`, `--content-filter`) stay with the caller. No
//! JavaScript unit test covers this stylesheet, so the tests follow
//! its rules. Preserved quirks: the sheet entry is hidden above
//! 680px, the small-mobile settings entry flips at exactly 400px in
//! both directions, and pinned thumbnails overflow their 24px icon
//! box by 4px on every side so labels stay aligned.

pub const OPTION_PADDING_PX: f64 = 5.0;
pub const ACTIVE_PRIMARY_MIX: f64 = 0.20;
pub const CONTENT_MIN_INLINE_PADDING_PX: f64 = 16.0;
pub const ROW_GAP_PX: f64 = 24.0;
pub const ROW_MIN_BLOCK_PX: f64 = 56.0;
pub const ROW_PADDING_BLOCK_PX: f64 = 16.0;
pub const ROW_PADDING_INLINE_PX: f64 = 8.0;
/// Half the 56px row height, scaled by `--ui-roundness`: a pill.
pub const ROW_RADIUS_BASE_PX: f64 = 28.0;
pub const ICON_SIZE_PX: f64 = 24.0;
pub const THUMBNAIL_SIZE_PX: f64 = 32.0;
pub const THUMBNAIL_MARGIN_PX: f64 = -4.0;
pub const THUMBNAIL_BLUR_PX: f64 = 5.0;
pub const DIVIDER_BLOCK_PX: f64 = 1.0;
pub const DIVIDER_MARGIN_BLOCK_PX: f64 = 8.0;
pub const DIVIDER_MARGIN_INLINE_PX: f64 = 8.0;
pub const DIVIDER_TEXT_MIX: f64 = 0.16;
pub const GRIP_SIZE_PX: f64 = 48.0;
pub const GRIP_FONT_PX: f64 = 20.0;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
pub const LABEL_LINE_HEIGHT: f64 = 1.5;
pub const MOBILE_VIEWPORT_MAX_PX: f64 = 680.0;
pub const SMALL_MOBILE_VIEWPORT_MAX_PX: f64 = 400.0;
pub const MOBILE_BAR_BLOCK_PX: f64 = 60.0;
pub const MOBILE_OPTION_INLINE_PX: f64 = 70.0;
pub const MOBILE_OPTION_BLOCK_PX: f64 = 40.0;
pub const MOBILE_OPTION_PADDING_BLOCK_PX: f64 = 10.0;
pub const MOBILE_LABEL_FONT_PX: f64 = 11.0;
pub const USER_CHECK_SHIFT_EM: f64 = 0.15;

/// Whether the mobile layout applies (`width <= 680px`): only then
/// is the more-options entry shown at all.
pub fn mobile(viewport_px: f64) -> bool {
    viewport_px <= MOBILE_VIEWPORT_MAX_PX
}

pub fn entry_display(viewport_px: f64) -> &'static str {
    if mobile(viewport_px) {
        "block"
    } else {
        "none"
    }
}

/// The small-mobile-only entry (settings): shown at or below 400px,
/// hidden above it. Both media queries meet exactly at 400px.
pub fn small_mobile_only_display(viewport_px: f64) -> &'static str {
    if viewport_px <= SMALL_MOBILE_VIEWPORT_MAX_PX {
        "block"
    } else {
        "none"
    }
}

/// Sheet content inline padding on one side:
/// `max(16px, safe-area inset)`.
pub fn content_padding_inline_px(safe_area_inset_px: f64) -> f64 {
    CONTENT_MIN_INLINE_PADDING_PX.max(safe_area_inset_px)
}

/// Row corner radius: the 28px pill scaled by roundness, morphing
/// to the medium token while pressed.
pub fn row_radius_px(ui_roundness: f64, active: bool) -> Option<f64> {
    (!active).then_some(ROW_RADIUS_BASE_PX * ui_roundness)
}

pub fn row_radius_token(active: bool) -> Option<&'static str> {
    active.then_some("--shape-corner-medium")
}

/// Row label inline size: the row minus inline padding, the 24px
/// icon, and the 24px gap. Never below zero.
pub fn row_label_inline_px(row_inline_px: f64) -> f64 {
    (row_inline_px - 2.0 * ROW_PADDING_INLINE_PX - ICON_SIZE_PX - ROW_GAP_PX).max(0.0)
}

/// A pinned thumbnail's layout footprint: 32px with -4px margins
/// occupies exactly the 24px icon box.
pub fn thumbnail_footprint_px() -> f64 {
    THUMBNAIL_SIZE_PX + 2.0 * THUMBNAIL_MARGIN_PX
}

/// Thumbnail corner: round for channels, small token for playlists.
pub fn thumbnail_radius(playlist: bool) -> ThumbnailRadius {
    if playlist {
        ThumbnailRadius::Token("--shape-corner-small")
    } else {
        ThumbnailRadius::Percent(50.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThumbnailRadius {
    Percent(f64),
    Token(&'static str),
}

/// Grip cursor: grab, grabbing while pressed. Only the grip drags
/// (`touch-action: none`); the rest of the sheet scrolls.
pub fn grip_cursor(active: bool) -> &'static str {
    if active {
        "grabbing"
    } else {
        "grab"
    }
}

/// Compact-label mode hides the more-option label on mobile only.
pub fn compact_label_display(viewport_px: f64, compact: bool) -> &'static str {
    if mobile(viewport_px) && compact {
        "none"
    } else {
        "block"
    }
}

/// Disabled options take no pointer events.
pub fn option_pointer_events(disabled: bool) -> &'static str {
    if disabled {
        "none"
    } else {
        "auto"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_only_shows_on_mobile() {
        assert_eq!(entry_display(680.0), "block");
        assert_eq!(entry_display(681.0), "none");
    }

    #[test]
    fn small_mobile_entry_flips_at_400() {
        assert_eq!(small_mobile_only_display(400.0), "block");
        assert_eq!(small_mobile_only_display(401.0), "none");
        assert_eq!(small_mobile_only_display(320.0), "block");
    }

    #[test]
    fn content_padding_floors_at_16() {
        assert_eq!(content_padding_inline_px(0.0), 16.0);
        assert_eq!(content_padding_inline_px(16.0), 16.0);
        assert_eq!(content_padding_inline_px(24.0), 24.0);
    }

    #[test]
    fn row_radius_pill_morphs_when_pressed() {
        assert_eq!(row_radius_px(1.0, false), Some(28.0));
        assert_eq!(row_radius_px(0.5, false), Some(14.0));
        assert_eq!(row_radius_px(1.0, true), None);
        assert_eq!(row_radius_token(true), Some("--shape-corner-medium"));
        assert_eq!(row_radius_token(false), None);
    }

    #[test]
    fn label_and_thumbnail_geometry() {
        assert_eq!(row_label_inline_px(320.0), 256.0);
        assert_eq!(row_label_inline_px(40.0), 0.0);
        assert_eq!(thumbnail_footprint_px(), 24.0);
        assert_eq!(thumbnail_radius(false), ThumbnailRadius::Percent(50.0));
        assert_eq!(
            thumbnail_radius(true),
            ThumbnailRadius::Token("--shape-corner-small")
        );
    }

    #[test]
    fn grip_compact_and_disabled_states() {
        assert_eq!(grip_cursor(false), "grab");
        assert_eq!(grip_cursor(true), "grabbing");
        assert_eq!(compact_label_display(680.0, true), "none");
        assert_eq!(compact_label_display(681.0, true), "block");
        assert_eq!(compact_label_display(680.0, false), "block");
        assert_eq!(option_pointer_events(true), "none");
        assert_eq!(option_pointer_events(false), "auto");
    }
}
