//! The stylesheet geometry of `FtFindBar.css`
//! (`src/renderer/components/FtFindBar/FtFindBar.css`), the
//! Material 3 search bar floating over the page: a full-pill
//! container holding the field, the match count, and icon buttons.
//!
//! Caller boundary: Vue rendering, the query and match count,
//! focus handling, and the theme custom properties
//! (`--top-nav-sticky-offset`, `--safe-area-inset-inline-end`,
//! `--safe-area-inset-inline-start`, `--app-safe-area-inset-top`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--search-bar-color`, `--input-border-color`,
//! `--shape-corner-full`, `--shape-corner-medium`,
//! `--focus-border-width`, `--focus-ring-contrast-color`,
//! `--primary-color`, `--divider-color`, `--ui-roundness`, and
//! the motion tokens) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the match count doubles
//! as the divider, phones drop the icon and let the count
//! truncate, and the button radius is half the button scaled by
//! UI roundness so the press morph starts moving at once.

/// Gap between the bar's children; tighter on phones.
pub const GAP_PX: f64 = 4.0;
pub const PHONE_GAP_PX: f64 = 2.0;
/// Bar inline size cap, and the viewport margin kept on both
/// sides combined: `min(440px, calc(100vi - 36px))`.
pub const MAX_INLINE_PX: f64 = 440.0;
pub const VIEWPORT_MARGIN_PX: f64 = 36.0;
/// Bar minimum block size and its block padding.
pub const MIN_BLOCK_PX: f64 = 48.0;
pub const PADDING_BLOCK_PX: f64 = 4.0;
/// Bar inline padding: start, then end. Phones widen the start.
pub const PADDING_INLINE_START_PX: f64 = 14.0;
pub const PADDING_INLINE_END_PX: f64 = 4.0;
pub const PHONE_PADDING_INLINE_START_PX: f64 = 12.0;
/// Offsets from the sticky top nav and the inline-end safe area;
/// phones anchor to the app safe area instead.
pub const TOP_OFFSET_PX: f64 = 10.0;
pub const INLINE_END_OFFSET_PX: f64 = 18.0;
pub const PHONE_TOP_OFFSET_PX: f64 = 12.0;
pub const PHONE_INLINE_OFFSET_PX: f64 = 8.0;
/// Stacking order above page content.
pub const Z_INDEX: i32 = 10001;
/// Icon and button glyph size; the field text size.
pub const ICON_FONT_PX: f64 = 20.0;
pub const INPUT_FONT_PX: f64 = 16.0;
/// Field block size and inline padding.
pub const INPUT_BLOCK_PX: f64 = 40.0;
pub const INPUT_PADDING_INLINE_START_PX: f64 = 10.0;
pub const INPUT_PADDING_INLINE_END_PX: f64 = 4.0;
/// Match count: minimum inline size, end padding and margin,
/// divider width, text size and line height.
pub const STATUS_MIN_INLINE_PX: f64 = 48.0;
pub const STATUS_PADDING_INLINE_END_PX: f64 = 8.0;
pub const STATUS_MARGIN_INLINE_END_PX: f64 = 4.0;
pub const STATUS_DIVIDER_PX: f64 = 1.0;
pub const STATUS_FONT_PX: f64 = 12.0;
pub const STATUS_LINE_HEIGHT_PX: f64 = 24.0;
/// Icon buttons are square at this size.
pub const BUTTON_PX: f64 = 40.0;
/// Share of the primary text color mixed into the button
/// background on hover or focus, and while pressed.
pub const BUTTON_HOVER_MIX: f64 = 0.08;
pub const BUTTON_ACTIVE_MIX: f64 = 0.12;
/// Enter keyframe start: rise distance and scale, fading from
/// transparent.
pub const ENTER_RISE_PX: f64 = -8.0;
pub const ENTER_SCALE: f64 = 0.96;
/// Viewport width at or below which the phone layout applies.
pub const PHONE_MAX_WIDTH_PX: f64 = 680.0;

/// Whether the phone layout applies at a viewport width.
pub fn is_phone(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= PHONE_MAX_WIDTH_PX
}

/// Bar inline size on desktop: capped at 440px, else the
/// viewport minus the combined margin. Phones stretch between
/// the safe-area offsets instead (`inline-size: auto`).
pub fn inline_px(viewport_inline_px: f64) -> f64 {
    MAX_INLINE_PX.min(viewport_inline_px - VIEWPORT_MARGIN_PX)
}

/// Gap between the bar's children.
pub fn gap_px(phone: bool) -> f64 {
    if phone {
        PHONE_GAP_PX
    } else {
        GAP_PX
    }
}

/// Bar inline-start padding.
pub fn padding_inline_start_px(phone: bool) -> f64 {
    if phone {
        PHONE_PADDING_INLINE_START_PX
    } else {
        PADDING_INLINE_START_PX
    }
}

/// Whether the leading icon shows: phones give its room to the
/// query, since the placeholder names the field.
pub fn icon_visible(phone: bool) -> bool {
    !phone
}

/// Match count minimum inline size: fixed on desktop, zero on
/// phones so long translations truncate instead of crowding out
/// the query.
pub fn status_min_inline_px(phone: bool) -> f64 {
    if phone {
        0.0
    } else {
        STATUS_MIN_INLINE_PX
    }
}

/// Transform origin corner the bar scales in from: top right,
/// mirrored to top left in RTL.
pub fn transform_origin(rtl: bool) -> &'static str {
    if rtl {
        "top left"
    } else {
        "top right"
    }
}

/// Button corner radius at rest: half the button scaled by UI
/// roundness. While pressed it takes the medium corner token.
pub fn button_radius_px(ui_roundness: f64) -> f64 {
    BUTTON_PX / 2.0 * ui_roundness
}

/// Share of the primary text color in a button's background:
/// stronger while pressed, none at rest.
pub fn button_background_mix(hover_or_focus: bool, active: bool) -> f64 {
    if active {
        BUTTON_ACTIVE_MIX
    } else if hover_or_focus {
        BUTTON_HOVER_MIX
    } else {
        0.0
    }
}

/// Whether the bar itself draws the focus ring: when the field
/// is focus-visible and outlines are not hidden. The field's own
/// outline is always suppressed in that case.
pub fn bar_focus_ring(input_focus_visible: bool, hide_outlines: bool) -> bool {
    input_focus_visible && !hide_outlines
}

/// Focus ring contrast line width: the focus border plus 1px,
/// keeping light accents visible.
pub fn focus_ring_contrast_px(focus_border_px: f64) -> f64 {
    focus_border_px + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_width_caps_at_440_with_viewport_margin() {
        assert_eq!(inline_px(1200.0), 440.0);
        assert_eq!(inline_px(400.0), 364.0);
        assert!(is_phone(680.0));
        assert!(!is_phone(681.0));
    }

    #[test]
    fn phone_layout_drops_icon_and_truncates_count() {
        assert_eq!(gap_px(false), 4.0);
        assert_eq!(gap_px(true), 2.0);
        assert_eq!(padding_inline_start_px(false), 14.0);
        assert_eq!(padding_inline_start_px(true), 12.0);
        assert!(icon_visible(false));
        assert!(!icon_visible(true));
        assert_eq!(status_min_inline_px(false), 48.0);
        assert_eq!(status_min_inline_px(true), 0.0);
    }

    #[test]
    fn origin_mirrors_in_rtl() {
        assert_eq!(transform_origin(false), "top right");
        assert_eq!(transform_origin(true), "top left");
    }

    #[test]
    fn button_radius_and_background_follow_state() {
        assert_eq!(button_radius_px(1.0), 20.0);
        assert_eq!(button_radius_px(0.5), 10.0);
        assert_eq!(button_background_mix(false, false), 0.0);
        assert_eq!(button_background_mix(true, false), 0.08);
        assert_eq!(button_background_mix(true, true), 0.12);
        assert_eq!(button_background_mix(false, true), 0.12);
    }

    #[test]
    fn focus_ring_moves_to_the_bar_unless_outlines_hidden() {
        assert!(bar_focus_ring(true, false));
        assert!(!bar_focus_ring(true, true));
        assert!(!bar_focus_ring(false, false));
        assert_eq!(focus_ring_contrast_px(2.0), 3.0);
    }
}
