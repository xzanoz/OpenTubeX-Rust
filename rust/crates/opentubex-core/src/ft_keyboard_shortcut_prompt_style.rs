//! The stylesheet geometry of `FtKeyboardShortcutPrompt.css`
//! (`src/renderer/components/FtKeyboardShortcutPrompt/FtKeyboardShortcutPrompt.css`),
//! the keyboard shortcut settings prompt: toolbar, search, and
//! the label and shortcut columns.
//!
//! Caller boundary: Vue rendering, the shortcut data and
//! recording state, the settings subpage padding token, and the
//! theme custom properties (`--base-color`,
//! `--secondary-text-color`, `--primary-shadow-color`,
//! `--primary-text-color`, `--card-bg-color`, `--card-bg-blur`,
//! `--accent-color`, `--shape-corner-small`,
//! `--shape-corner-extra-small`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the prompt reaches through
//! the subpage padding with a negative inline margin so the
//! scrollbar sits at the window edge, a modified shortcut button
//! gets the accent border but no outline, and the container rule
//! (later in the file) wins over the viewport rule for labels.

/// Heading font size and block margin in `em`.
pub const HEADING_FONT_PX: f64 = 20.0;
pub const HEADING_MARGIN_BLOCK_EM: f64 = 0.25;

/// Toolbar gap in `em`, block-end margin, and block padding.
pub const TOOLBAR_GAP_EM: f64 = 1.0;
pub const TOOLBAR_MARGIN_BLOCK_END_EM: f64 = 0.5;
pub const TOOLBAR_PADDING_BLOCK_START_EM: f64 = 0.5;
pub const TOOLBAR_PADDING_BLOCK_END_EM: f64 = 1.0;

/// Search field flex basis and control height.
pub const SEARCH_FLEX_BASIS_PX: f64 = 240.0;
pub const SEARCH_CONTROL_HEIGHT_PX: f64 = 36.0;

/// Gap between and inside shortcut columns, the column flex
/// basis, and the columns block-end padding in `em`.
pub const COLUMNS_GAP_PX: f64 = 30.0;
pub const COLUMN_FLEX_BASIS_PX: f64 = 500.0;
pub const COLUMNS_PADDING_BLOCK_END_EM: f64 = 1.0;

/// Label and shortcut row font size, cell block padding in `em`,
/// and the divider width between rows.
pub const ROW_FONT_PX: f64 = 16.0;
pub const CELL_PADDING_BLOCK_EM: f64 = 0.25;
pub const ROW_DIVIDER_PX: f64 = 1.0;

/// Label inline size and inline-end padding in `em`, the smaller
/// label on narrow viewports, and the container and viewport
/// widths at or below which the narrow rules apply.
pub const LABEL_INLINE_PX: f64 = 300.0;
pub const LABEL_PADDING_INLINE_END_EM: f64 = 2.0;
pub const LABEL_INLINE_NARROW_PX: f64 = 200.0;
pub const LABEL_PADDING_INLINE_END_NARROW_EM: f64 = 1.0;
pub const NARROW_MAX_WIDTH_PX: f64 = 600.0;

/// Gap inside one shortcut binding and the inline-start margin
/// of each following binding, in `em`.
pub const BINDING_GAP_EM: f64 = 0.2;
pub const BINDING_MARGIN_INLINE_START_EM: f64 = 0.4;

/// Shortcut button and value padding in `em`, button border
/// width, and the outline width and offset on interaction.
pub const BUTTON_PADDING_BLOCK_EM: f64 = 0.35;
pub const BUTTON_PADDING_INLINE_EM: f64 = 0.6;
pub const BUTTON_BORDER_PX: f64 = 1.0;
pub const BUTTON_OUTLINE_PX: f64 = 2.0;
pub const BUTTON_OUTLINE_OFFSET_PX: f64 = 1.0;

/// The prompt's inline margin: the negative of the settings
/// subpage padding, reaching through it to the window edge.
pub fn prompt_margin_inline_px(settings_subpage_padding_px: f64) -> f64 {
    -settings_subpage_padding_px
}

/// Whether the narrow container rules apply at a container inline
/// size. The prompt is its own inline-size container.
pub fn narrow_container(container_inline_px: f64) -> bool {
    container_inline_px <= NARROW_MAX_WIDTH_PX
}

/// A label's inline size: automatic (`None`) in a narrow
/// container, 200px on a narrow viewport, otherwise 300px. The
/// container rule comes later in the file, so it wins when both
/// apply.
pub fn label_inline_px(viewport_width_px: f64, container_inline_px: f64) -> Option<f64> {
    if narrow_container(container_inline_px) {
        None
    } else if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        Some(LABEL_INLINE_NARROW_PX)
    } else {
        Some(LABEL_INLINE_PX)
    }
}

/// A label's minimum inline size: zero in a narrow container,
/// otherwise the same as its inline size.
pub fn label_min_inline_px(viewport_width_px: f64, container_inline_px: f64) -> f64 {
    label_inline_px(viewport_width_px, container_inline_px).unwrap_or(0.0)
}

/// A label's inline-end padding in `em`: 1em in a narrow
/// container, otherwise 2em.
pub fn label_padding_inline_end_em(container_inline_px: f64) -> f64 {
    if narrow_container(container_inline_px) {
        LABEL_PADDING_INLINE_END_NARROW_EM
    } else {
        LABEL_PADDING_INLINE_END_EM
    }
}

/// Whether the toolbar stacks vertically: only in a narrow
/// container, not on a narrow viewport alone.
pub fn toolbar_stacks(container_inline_px: f64) -> bool {
    narrow_container(container_inline_px)
}

/// The search field's flex basis: automatic (`None`) in a narrow
/// container, otherwise 240px.
pub fn search_flex_basis_px(container_inline_px: f64) -> Option<f64> {
    (!narrow_container(container_inline_px)).then_some(SEARCH_FLEX_BASIS_PX)
}

/// Whether a shortcut column dissolves into its parent
/// (`display: contents`): on a narrow viewport or in a narrow
/// container.
pub fn column_display_contents(viewport_width_px: f64, container_inline_px: f64) -> bool {
    viewport_width_px <= NARROW_MAX_WIDTH_PX || narrow_container(container_inline_px)
}

/// Whether a shortcut button's border takes the accent color:
/// hovered, focus-visible, recording, or modified.
pub fn button_border_accent(
    hover: bool,
    focus_visible: bool,
    recording: bool,
    modified: bool,
) -> bool {
    hover || focus_visible || recording || modified
}

/// Whether a shortcut button gets the accent outline: hovered,
/// focus-visible, or recording. A merely modified button gets
/// the accent border but no outline.
pub fn button_outlined(hover: bool, focus_visible: bool, recording: bool) -> bool {
    hover || focus_visible || recording
}

/// A shortcut button's corner radius token: the extra-small
/// token while pressed, the small token otherwise.
pub fn button_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// A binding's inline-start margin in `em`: every binding after
/// the first.
pub fn binding_margin_inline_start_em(index: usize) -> f64 {
    if index > 0 {
        BINDING_MARGIN_INLINE_START_EM
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_margin_cancels_the_subpage_padding() {
        assert_eq!(prompt_margin_inline_px(24.0), -24.0);
        assert_eq!(prompt_margin_inline_px(0.0), 0.0);
    }

    #[test]
    fn label_size_prefers_container_then_viewport() {
        assert_eq!(label_inline_px(1200.0, 900.0), Some(300.0));
        assert_eq!(label_inline_px(600.0, 900.0), Some(200.0));
        assert_eq!(label_inline_px(601.0, 900.0), Some(300.0));
        assert_eq!(label_inline_px(1200.0, 600.0), None);
        assert_eq!(label_inline_px(500.0, 500.0), None);
        assert_eq!(label_min_inline_px(1200.0, 600.0), 0.0);
        assert_eq!(label_min_inline_px(1200.0, 900.0), 300.0);
        assert_eq!(label_padding_inline_end_em(600.0), 1.0);
        assert_eq!(label_padding_inline_end_em(601.0), 2.0);
    }

    #[test]
    fn toolbar_and_search_follow_the_container_only() {
        assert!(toolbar_stacks(600.0));
        assert!(!toolbar_stacks(601.0));
        assert_eq!(search_flex_basis_px(600.0), None);
        assert_eq!(search_flex_basis_px(601.0), Some(240.0));
    }

    #[test]
    fn columns_dissolve_on_narrow_viewport_or_container() {
        assert!(column_display_contents(600.0, 900.0));
        assert!(column_display_contents(1200.0, 600.0));
        assert!(!column_display_contents(601.0, 601.0));
    }

    #[test]
    fn modified_button_gets_accent_border_but_no_outline() {
        assert!(button_border_accent(false, false, false, true));
        assert!(!button_outlined(false, false, false));
        assert!(button_border_accent(true, false, false, false));
        assert!(button_outlined(false, true, false));
        assert!(button_outlined(false, false, true));
        assert!(!button_border_accent(false, false, false, false));
    }

    #[test]
    fn radius_and_binding_margins_follow_state_and_order() {
        assert_eq!(button_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(button_radius_token(false), "--shape-corner-small");
        assert_eq!(binding_margin_inline_start_em(0), 0.0);
        assert_eq!(binding_margin_inline_start_em(1), 0.4);
    }
}
