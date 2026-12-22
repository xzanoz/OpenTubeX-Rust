//! The stylesheet geometry of `WatchVideoToolbar.css`
//! (`src/renderer/components/WatchVideoToolbar/WatchVideoToolbar.css`),
//! the video options toolbar under the player.
//!
//! Caller boundary: Vue rendering, which actions exist, measuring
//! the natural layout and moving actions to the More menu, the
//! dropdowns, and the theme custom properties stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! toolbar hides itself entirely when no mobile row has content,
//! the even (full-width) layout only applies while not measuring,
//! and in that layout the download button drops its label, border,
//! and inline padding so it matches the icon buttons' width.

/// Gap between toolbar items, and inside each mobile row.
pub const GAP_PX: f64 = 2.0;
/// Toolbar padding on every side.
pub const PADDING_PX: f64 = 5.0;
/// The divider between two non-empty mobile rows.
pub const DIVIDER_INLINE_PX: f64 = 1.0;
pub const DIVIDER_BLOCK_PX: f64 = 22.0;
pub const DIVIDER_MARGIN_INLINE_PX: f64 = 5.0;
/// The active toolbar item's dot, centered under its icon:
/// `inset-inline-start: calc(50% - 2px)`, 4px from the bottom.
pub const ACTIVE_DOT_SIZE_PX: f64 = 4.0;
pub const ACTIVE_DOT_INSET_BLOCK_END_PX: f64 = 4.0;
/// Download button: minimum block size, inline start margin, and
/// inline padding (start, end) in the labeled layout.
pub const DOWNLOAD_MIN_BLOCK_PX: f64 = 40.0;
pub const DOWNLOAD_MARGIN_INLINE_START_PX: f64 = 4.0;
pub const DOWNLOAD_PADDING_INLINE_START_PX: f64 = 12.0;
pub const DOWNLOAD_PADDING_INLINE_END_PX: f64 = 14.0;
/// Share of the button tint mixed into the download button's
/// container, softened while hovered, focused, or pressed so the
/// tonal label stays readable.
pub const DOWNLOAD_TINT: f64 = 0.24;
pub const DOWNLOAD_TINT_INTERACTING: f64 = 0.16;
/// Touch size for icon and download buttons on coarse pointers or
/// widths up to 680px.
pub const TOUCH_MIN_PX: f64 = 48.0;
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;
/// At or below this width, dropdowns pin to the inline start.
pub const DROPDOWN_PIN_MAX_WIDTH_PX: f64 = 380.0;

/// Whether the toolbar renders at all: only while at least one
/// mobile row has content.
pub fn toolbar_visible(any_row_non_empty: bool) -> bool {
    any_row_non_empty
}

/// Whether a mobile row renders: empty rows are `display: none`.
pub fn row_visible(row_non_empty: bool) -> bool {
    row_non_empty
}

/// Whether the even layout applies: the labeled toolbar does not
/// fit (`even`) and it is not in its measuring pass. In the even
/// layout the toolbar takes the full line (`flex-basis: 100%`),
/// rows become `display: contents`, and every button gets an
/// equal share with no minimum inline size.
pub fn even_layout(even: bool, measuring: bool) -> bool {
    even && !measuring
}

/// Whether the More actions button shows: hidden while measuring,
/// so the natural layout is measured without it.
pub fn more_actions_visible(measuring: bool) -> bool {
    !measuring
}

/// Whether the divider between two adjacent rows shows: only when
/// both rows have content.
pub fn divider_visible(previous_non_empty: bool, next_non_empty: bool) -> bool {
    previous_non_empty && next_non_empty
}

/// The divider's total inline footprint including both margins.
pub fn divider_footprint_px() -> f64 {
    DIVIDER_INLINE_PX + 2.0 * DIVIDER_MARGIN_INLINE_PX
}

/// One button's inline size in the even layout: the content width
/// minus the gaps, split equally (`flex: 1 1 0`).
pub fn even_button_inline_px(content_inline_px: f64, buttons: u32) -> f64 {
    (content_inline_px - GAP_PX * (buttons - 1) as f64) / buttons as f64
}

/// An icon button's shape token: the small corner while pressed
/// and not disabled, the medium corner otherwise.
pub fn icon_button_shape_token(active: bool, disabled: bool) -> &'static str {
    if active && !disabled {
        "--shape-corner-small"
    } else {
        "--shape-corner-medium"
    }
}

/// An icon button's color token: the favorite color wins over the
/// accent of an active toolbar item, which wins over the primary
/// text color; hover, focus, and pressed keep the same color.
pub fn icon_color_token(favorite: bool, toolbar_active: bool) -> &'static str {
    if favorite {
        "--favorite-icon-color"
    } else if toolbar_active {
        "--accent-color"
    } else {
        "--primary-text-color"
    }
}

/// The active dot's inline start offset inside its button:
/// centered, `calc(50% - 2px)`.
pub fn active_dot_inset_inline_start_px(button_inline_px: f64) -> f64 {
    button_inline_px / 2.0 - ACTIVE_DOT_SIZE_PX / 2.0
}

/// The download button's tint share: softened while interacting,
/// but a disabled button keeps the resting tint.
pub fn download_tint(disabled: bool, interacting: bool) -> f64 {
    if interacting && !disabled {
        DOWNLOAD_TINT_INTERACTING
    } else {
        DOWNLOAD_TINT
    }
}

/// Whether the download label shows: hidden in the even layout,
/// where the button is icon-only at the other buttons' font size.
pub fn download_label_visible(even: bool, measuring: bool) -> bool {
    !even_layout(even, measuring)
}

/// The download button's inline padding (start, end): zero in the
/// even layout, so even a transparent border would not widen it.
pub fn download_padding_inline_px(even: bool, measuring: bool) -> (f64, f64) {
    if even_layout(even, measuring) {
        (0.0, 0.0)
    } else {
        (
            DOWNLOAD_PADDING_INLINE_START_PX,
            DOWNLOAD_PADDING_INLINE_END_PX,
        )
    }
}

/// Whether buttons get the 48px touch minimum: coarse pointer, or
/// width at or below 680px.
pub fn touch_sized(coarse_pointer: bool, width_px: f64) -> bool {
    coarse_pointer || width_px <= TOUCH_MAX_WIDTH_PX
}

/// Whether a dropdown pins to the inline start (`inset-inline: 0
/// auto`): screen width at or below 380px.
pub fn dropdown_pinned(width_px: f64) -> bool {
    width_px <= DROPDOWN_PIN_MAX_WIDTH_PX
}

/// The toolbar's stacking lift while a dropdown is open, so cards
/// below do not paint over it: `position: relative; z-index: 1`.
pub fn lifted_z_index(dropdown_open: bool) -> Option<i32> {
    dropdown_open.then_some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_and_rows_hide_when_empty() {
        assert!(toolbar_visible(true));
        assert!(!toolbar_visible(false));
        assert!(row_visible(true));
        assert!(!row_visible(false));
        assert!(divider_visible(true, true));
        assert!(!divider_visible(true, false));
        assert!(!divider_visible(false, true));
        assert_eq!(divider_footprint_px(), 11.0);
    }

    #[test]
    fn even_layout_waits_for_measuring_to_finish() {
        assert!(even_layout(true, false));
        assert!(!even_layout(true, true));
        assert!(!even_layout(false, false));
        assert!(!more_actions_visible(true));
        assert!(more_actions_visible(false));
        assert_eq!(even_button_inline_px(302.0, 4), 74.0);
    }

    #[test]
    fn icon_shape_and_color_follow_state() {
        assert_eq!(icon_button_shape_token(true, false), "--shape-corner-small");
        assert_eq!(icon_button_shape_token(true, true), "--shape-corner-medium");
        assert_eq!(
            icon_button_shape_token(false, false),
            "--shape-corner-medium"
        );
        assert_eq!(icon_color_token(true, true), "--favorite-icon-color");
        assert_eq!(icon_color_token(false, true), "--accent-color");
        assert_eq!(icon_color_token(false, false), "--primary-text-color");
        assert_eq!(active_dot_inset_inline_start_px(40.0), 18.0);
    }

    #[test]
    fn download_button_tint_and_even_shrink() {
        assert_eq!(download_tint(false, false), 0.24);
        assert_eq!(download_tint(false, true), 0.16);
        assert_eq!(download_tint(true, true), 0.24);
        assert!(download_label_visible(true, true));
        assert!(!download_label_visible(true, false));
        assert_eq!(download_padding_inline_px(false, false), (12.0, 14.0));
        assert_eq!(download_padding_inline_px(true, false), (0.0, 0.0));
    }

    #[test]
    fn touch_and_dropdown_breakpoints() {
        assert!(touch_sized(true, 1200.0));
        assert!(touch_sized(false, 680.0));
        assert!(!touch_sized(false, 681.0));
        assert!(dropdown_pinned(380.0));
        assert!(!dropdown_pinned(381.0));
        assert_eq!(lifted_z_index(true), Some(1));
        assert_eq!(lifted_z_index(false), None);
    }
}
