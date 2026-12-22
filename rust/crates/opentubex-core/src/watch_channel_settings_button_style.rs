//! The stylesheet geometry of `WatchChannelSettingsButton.css`
//! (`src/renderer/components/WatchChannelSettingsButton/WatchChannelSettingsButton.css`),
//! the per-channel settings dropdown on the watch page: its rows
//! and the save button in each row.
//!
//! Caller boundary: Vue rendering, the dropdown/popover behavior,
//! the settings data, and the theme custom properties
//! (`--shape-corner-medium`, `--shape-corner-extra-small`,
//! `--secondary-text-color`, `--side-nav-hover-color`,
//! `--side-nav-hover-text-color`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the dropdown sizes to its
//! content but never wider than the viewport minus 16px, and the
//! save button's corner radius shrinks to the extra-small token
//! only while pressed and enabled.

/// Padding on every side of the dropdown.
pub const DROPDOWN_PADDING_PX: f64 = 4.0;
/// How much narrower than the viewport (`100vi`) the dropdown's
/// maximum inline size stays: `calc(100vi - 16px)`.
pub const DROPDOWN_VIEWPORT_INSET_PX: f64 = 16.0;

/// Gap between a row's save button and its trailing control.
pub const ROW_GAP_PX: f64 = 4.0;
/// Block-start margin between sibling rows
/// (`.channelSettingRow + .channelSettingRow`).
pub const ROW_SIBLING_MARGIN_PX: f64 = 2.0;

/// Gap between the save button's icon and its label.
pub const SAVE_GAP_PX: f64 = 12.0;
/// The save button's minimum block size.
pub const SAVE_MIN_BLOCK_PX: f64 = 40.0;
/// Save button padding, block and inline. It has no border.
pub const SAVE_PADDING_BLOCK_PX: f64 = 8.0;
pub const SAVE_PADDING_INLINE_PX: f64 = 12.0;
/// The save button icon's inline size (`flex: none`) and font size.
pub const SAVE_ICON_INLINE_PX: f64 = 18.0;
pub const SAVE_ICON_FONT_PX: f64 = 16.0;
/// Opacity of the disabled save button.
pub const SAVE_DISABLED_OPACITY: f64 = 0.5;

/// The dropdown's maximum inline size in a viewport.
pub fn dropdown_max_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px - DROPDOWN_VIEWPORT_INSET_PX
}

/// The dropdown's inline size: `max-content` plus its padding on
/// both sides, capped by the viewport maximum.
pub fn dropdown_inline_px(content_inline_px: f64, viewport_inline_px: f64) -> f64 {
    (content_inline_px + 2.0 * DROPDOWN_PADDING_PX).min(dropdown_max_inline_px(viewport_inline_px))
}

/// The save button's inline size in a row: it is `flex: 1`, so it
/// takes what the row's other content and the gap leave.
pub fn save_inline_px(row_inline_px: f64, other_inline_px: f64) -> f64 {
    row_inline_px - other_inline_px - ROW_GAP_PX
}

/// The save button's content inline size: both inline paddings
/// come off its width.
pub fn save_content_inline_px(save_inline_px: f64) -> f64 {
    save_inline_px - 2.0 * SAVE_PADDING_INLINE_PX
}

/// The inline size left for the label: the content minus the fixed
/// icon and the gap.
pub fn save_label_inline_px(save_inline_px: f64) -> f64 {
    save_content_inline_px(save_inline_px) - SAVE_ICON_INLINE_PX - SAVE_GAP_PX
}

/// The save button's block size for a content height: the content
/// plus both block paddings, floored at the minimum.
pub fn save_block_px(content_block_px: f64) -> f64 {
    (content_block_px + 2.0 * SAVE_PADDING_BLOCK_PX).max(SAVE_MIN_BLOCK_PX)
}

/// The total block size of stacked rows: their heights plus the
/// sibling margin between each pair.
pub fn rows_block_px(row_block_px: &[f64]) -> f64 {
    if row_block_px.is_empty() {
        return 0.0;
    }
    row_block_px.iter().sum::<f64>() + ROW_SIBLING_MARGIN_PX * (row_block_px.len() - 1) as f64
}

/// The save button's opacity: halved while disabled.
pub fn save_opacity(disabled: bool) -> f64 {
    if disabled {
        SAVE_DISABLED_OPACITY
    } else {
        1.0
    }
}

/// Whether the hover/focus colors apply: only while enabled and
/// hovered or focus-visible.
pub fn save_highlighted(disabled: bool, hover: bool, focus_visible: bool) -> bool {
    !disabled && (hover || focus_visible)
}

/// The save button's corner radius token: the extra-small token
/// while pressed and enabled, the medium token otherwise.
pub fn save_radius_token(disabled: bool, active: bool) -> &'static str {
    if !disabled && active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-medium"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropdown_sizes_to_content_capped_by_viewport() {
        assert_eq!(dropdown_max_inline_px(400.0), 384.0);
        assert_eq!(dropdown_inline_px(300.0, 400.0), 308.0);
        assert_eq!(dropdown_inline_px(500.0, 400.0), 384.0);
    }

    #[test]
    fn save_button_takes_the_row_remainder() {
        assert_eq!(save_inline_px(320.0, 40.0), 276.0);
        assert_eq!(save_content_inline_px(276.0), 252.0);
        assert_eq!(save_label_inline_px(276.0), 222.0);
    }

    #[test]
    fn save_block_floors_at_the_minimum() {
        assert_eq!(save_block_px(16.0), 40.0);
        assert_eq!(save_block_px(30.0), 46.0);
    }

    #[test]
    fn rows_stack_with_sibling_margins_only() {
        assert_eq!(rows_block_px(&[]), 0.0);
        assert_eq!(rows_block_px(&[40.0]), 40.0);
        assert_eq!(rows_block_px(&[40.0, 40.0, 40.0]), 124.0);
    }

    #[test]
    fn disabled_state_dims_and_blocks_highlight() {
        assert_eq!(save_opacity(true), 0.5);
        assert_eq!(save_opacity(false), 1.0);
        assert!(save_highlighted(false, true, false));
        assert!(save_highlighted(false, false, true));
        assert!(!save_highlighted(true, true, true));
        assert!(!save_highlighted(false, false, false));
    }

    #[test]
    fn radius_shrinks_only_while_pressed_and_enabled() {
        assert_eq!(save_radius_token(false, true), "--shape-corner-extra-small");
        assert_eq!(save_radius_token(true, true), "--shape-corner-medium");
        assert_eq!(save_radius_token(false, false), "--shape-corner-medium");
    }
}
