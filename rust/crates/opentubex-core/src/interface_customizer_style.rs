//! The stylesheet geometry of `InterfaceCustomizer.css`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/InterfaceCustomizer.css`),
//! the interface customizer with its editor and live preview.
//!
//! Caller boundary: Vue rendering, the tab components, and the
//! theme custom properties (`--divider-color`, `--bg-color`,
//! `--card-bg-color`, `--secondary-text-color`,
//! `--shape-corner-medium`, `--phone-touch-target`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the tabs stay outside the editor's scroll viewport,
//! the panel is a size container so the breakpoints measure the
//! panel rather than the window, narrow layouts label only the
//! selected tab (the others keep a 1px clipped label as their
//! accessible name), and the preview mode switcher keeps a full
//! touch target on coarse pointers.

/// Header padding, block and inline; a 1px divider below it.
pub const HEADER_PADDING_BLOCK_PX: f64 = 8.0;
pub const HEADER_PADDING_INLINE_PX: f64 = 12.0;
pub const DIVIDER_PX: f64 = 1.0;
/// Panel column shares, editor then preview:
/// `minmax(0, 1fr) minmax(0, 1.25fr)`.
pub const EDITOR_COLUMN_SHARE: f64 = 1.0;
pub const PREVIEW_COLUMN_SHARE: f64 = 1.25;
/// Preview padding and gap in the side-by-side layout.
pub const PREVIEW_PADDING_PX: f64 = 16.0;
pub const PREVIEW_GAP_PX: f64 = 12.0;
/// Preview mode tab metrics; the minimum height grows to the
/// phone touch target (48px fallback) on coarse pointers.
pub const PREVIEW_TAB_MIN_HEIGHT_PX: f64 = 34.0;
pub const PREVIEW_TAB_PADDING_INLINE_PX: f64 = 12.0;
pub const PREVIEW_TAB_FONT_SIZE_PX: f64 = 14.0;
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Quick settings stage: 1px border, 8px padding.
pub const STAGE_BORDER_PX: f64 = 1.0;
pub const STAGE_PADDING_PX: f64 = 8.0;
/// Editor scroll padding in the side-by-side layout.
pub const EDITOR_PADDING_PX: f64 = 20.0;
/// The hint's maximum inline size and its block-end margin.
pub const HINT_MAX_INLINE_PX: f64 = 720.0;
pub const HINT_MARGIN_BLOCK_END_PX: f64 = 16.0;
/// Container width at or below which the preview stacks above
/// the editor, and at or below which only selected tabs keep a
/// visible label.
pub const STACKED_MAX_CONTAINER_PX: f64 = 760.0;
pub const LABELS_MAX_CONTAINER_PX: f64 = 560.0;
/// Stacked preview row height: `clamp(120px, 30cqb, 280px)`.
pub const STACKED_PREVIEW_MIN_PX: f64 = 120.0;
pub const STACKED_PREVIEW_SHARE: f64 = 0.30;
pub const STACKED_PREVIEW_MAX_PX: f64 = 280.0;
/// Stacked preview padding, and editor scroll padding then.
pub const STACKED_PREVIEW_PADDING_PX: f64 = 12.0;
pub const STACKED_EDITOR_PADDING_BLOCK_PX: f64 = 16.0;
pub const STACKED_EDITOR_PADDING_INLINE_PX: f64 = 12.0;
/// The visually hidden tab label's size, clipped by
/// `inset(50%)`.
pub const HIDDEN_LABEL_PX: f64 = 1.0;

/// Whether the preview stacks above the editor.
pub fn stacked(container_inline_px: f64) -> bool {
    container_inline_px <= STACKED_MAX_CONTAINER_PX
}

/// The editor and preview column widths side by side: the
/// container split 1 to 1.25, both allowed to shrink to zero.
pub fn column_widths_px(container_inline_px: f64) -> (f64, f64) {
    let total = EDITOR_COLUMN_SHARE + PREVIEW_COLUMN_SHARE;
    (
        container_inline_px * EDITOR_COLUMN_SHARE / total,
        container_inline_px * PREVIEW_COLUMN_SHARE / total,
    )
}

/// The stacked preview row height: 30% of the container block
/// size, clamped between 120px and 280px.
pub fn stacked_preview_block_px(container_block_px: f64) -> f64 {
    (container_block_px * STACKED_PREVIEW_SHARE)
        .clamp(STACKED_PREVIEW_MIN_PX, STACKED_PREVIEW_MAX_PX)
}

/// The preview padding for the layout.
pub fn preview_padding_px(container_inline_px: f64) -> f64 {
    if stacked(container_inline_px) {
        STACKED_PREVIEW_PADDING_PX
    } else {
        PREVIEW_PADDING_PX
    }
}

/// The editor scroll padding `(block, inline)` for the layout.
pub fn editor_padding_px(container_inline_px: f64) -> (f64, f64) {
    if stacked(container_inline_px) {
        (
            STACKED_EDITOR_PADDING_BLOCK_PX,
            STACKED_EDITOR_PADDING_INLINE_PX,
        )
    } else {
        (EDITOR_PADDING_PX, EDITOR_PADDING_PX)
    }
}

/// The preview mode tab minimum height: the touch target on
/// coarse pointers, 34px otherwise.
pub fn preview_tab_min_height_px(coarse_pointer: bool, touch_target_px: Option<f64>) -> f64 {
    if coarse_pointer {
        touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX)
    } else {
        PREVIEW_TAB_MIN_HEIGHT_PX
    }
}

/// Whether a tab's label is visually hidden: only unselected
/// tabs, only at or below 560px container width. The label
/// stays the tab's accessible name.
pub fn tab_label_hidden(container_inline_px: f64, selected: bool) -> bool {
    container_inline_px <= LABELS_MAX_CONTAINER_PX && !selected
}

/// Whether the tab rows wrap: both wrap normally, neither does
/// at or below 560px so they keep one row.
pub fn tabs_wrap(container_inline_px: f64) -> bool {
    container_inline_px > LABELS_MAX_CONTAINER_PX
}

/// The hint's inline size: its container capped at 720px,
/// centered by auto margins.
pub fn hint_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(HINT_MAX_INLINE_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_split_one_to_one_and_a_quarter() {
        assert_eq!(column_widths_px(900.0), (400.0, 500.0));
        assert_eq!(column_widths_px(0.0), (0.0, 0.0));
    }

    #[test]
    fn preview_stacks_at_and_below_760px_container() {
        assert!(stacked(760.0));
        assert!(!stacked(761.0));
        assert_eq!(preview_padding_px(760.0), 12.0);
        assert_eq!(preview_padding_px(761.0), 16.0);
        assert_eq!(editor_padding_px(760.0), (16.0, 12.0));
        assert_eq!(editor_padding_px(761.0), (20.0, 20.0));
    }

    #[test]
    fn stacked_preview_height_clamps() {
        assert_eq!(stacked_preview_block_px(300.0), 120.0);
        assert_eq!(stacked_preview_block_px(600.0), 180.0);
        assert_eq!(stacked_preview_block_px(1200.0), 280.0);
    }

    #[test]
    fn coarse_pointers_get_a_full_touch_target() {
        assert_eq!(preview_tab_min_height_px(false, None), 34.0);
        assert_eq!(preview_tab_min_height_px(true, None), 48.0);
        assert_eq!(preview_tab_min_height_px(true, Some(44.0)), 44.0);
    }

    #[test]
    fn narrow_containers_label_only_the_selected_tab() {
        assert!(tab_label_hidden(560.0, false));
        assert!(!tab_label_hidden(560.0, true));
        assert!(!tab_label_hidden(561.0, false));
        assert!(!tabs_wrap(560.0));
        assert!(tabs_wrap(561.0));
    }

    #[test]
    fn hint_caps_at_720px() {
        assert_eq!(hint_inline_px(900.0), 720.0);
        assert_eq!(hint_inline_px(400.0), 400.0);
    }
}
