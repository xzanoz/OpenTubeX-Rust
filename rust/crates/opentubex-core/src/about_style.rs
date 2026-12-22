//! The stylesheet geometry of `About.css`
//! (`src/renderer/views/About/About.css`), the about page: the
//! centered column, brand block, and info chunk grid.
//!
//! Caller boundary: Vue rendering, the version and link data, and
//! the theme custom properties (`--secondary-card-bg-color`,
//! `--shape-corner-large`, `--primary-color`, `--card-bg-color`,
//! `--link-color`, `--tertiary-text-color`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the chunk grid
//! column minimum is `min(100%, 18rem)` so a narrow container
//! still gets one full-width column, and the link button follows
//! the link underline setting like the links beside it.

/// Inline size of the about column as a share of its container,
/// and the wider share on narrow screens.
pub const COLUMN_SHARE: f64 = 0.85;
pub const COLUMN_SHARE_NARROW: f64 = 0.90;
/// Viewport width at or below which the narrow share applies.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// Block padding of the about column.
pub const COLUMN_PADDING_BLOCK_PX: f64 = 24.0;

/// Logo inline size before the container cap (`max-inline-size:
/// 100%`), and its block-end margin.
pub const LOGO_INLINE_PX: f64 = 500.0;
pub const LOGO_MARGIN_BLOCK_END_PX: f64 = 24.0;

/// Version text size and the brand block-end margin, in `em`.
pub const VERSION_FONT_EM: f64 = 2.0;
pub const BRAND_MARGIN_BLOCK_END_EM: f64 = 2.0;
/// Block-start margin of the commit line under the version.
pub const COMMIT_MARGIN_BLOCK_START_PX: f64 = 4.0;

/// Runtime version list gaps: row and column, and the gap inside
/// one runtime version entry.
pub const RUNTIME_ROW_GAP_PX: f64 = 4.0;
pub const RUNTIME_COLUMN_GAP_PX: f64 = 16.0;
pub const RUNTIME_ENTRY_GAP_PX: f64 = 4.0;

/// Chunk grid gap, column minimum in `rem`, and maximum inline
/// size of the whole grid.
pub const CHUNK_GRID_GAP_PX: f64 = 16.0;
pub const CHUNK_COLUMN_MIN_REM: f64 = 18.0;
pub const CHUNK_GRID_MAX_INLINE_PX: f64 = 860.0;

/// Chunk padding, its row and column gaps, and the icon circle
/// size and font size.
pub const CHUNK_PADDING_PX: f64 = 18.0;
pub const CHUNK_ROW_GAP_PX: f64 = 6.0;
pub const CHUNK_COLUMN_GAP_PX: f64 = 14.0;
pub const ICON_SIZE_PX: f64 = 40.0;
pub const ICON_FONT_PX: f64 = 20.0;
/// Share of the primary color mixed into the icon circle
/// background: `color-mix(in srgb, var(--primary-color) 16%, ...)`.
pub const ICON_PRIMARY_MIX: f64 = 0.16;

/// Link row gaps: between links, inside a link, and inside a link
/// item in `em`.
pub const LINKS_COLUMN_GAP_PX: f64 = 14.0;
pub const LINK_GAP_PX: f64 = 5.0;
pub const LINK_ITEM_GAP_EM: f64 = 0.3;
/// Link icon and note font sizes, in `em`.
pub const LINK_ICON_FONT_EM: f64 = 0.95;
pub const NOTE_FONT_EM: f64 = 0.9;

/// The about column's inline size in a container at a viewport
/// width: 85% of the container, or 90% at or below 680px.
pub fn column_inline_px(container_inline_px: f64, viewport_width_px: f64) -> f64 {
    let share = if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        COLUMN_SHARE_NARROW
    } else {
        COLUMN_SHARE
    };
    container_inline_px * share
}

/// The logo's inline size: 500px, capped at the container.
pub fn logo_inline_px(container_inline_px: f64) -> f64 {
    LOGO_INLINE_PX.min(container_inline_px)
}

/// The chunk grid's inline size: the container, capped at 860px.
pub fn chunk_grid_inline_px(container_inline_px: f64) -> f64 {
    CHUNK_GRID_MAX_INLINE_PX.min(container_inline_px)
}

/// The chunk grid column minimum in a container: 18rem, or the
/// whole container when it is narrower.
pub fn chunk_column_min_px(container_inline_px: f64, rem_px: f64) -> f64 {
    (CHUNK_COLUMN_MIN_REM * rem_px).min(container_inline_px)
}

/// How many auto-fit chunk columns fit a container: as many
/// minimum columns plus gaps as fit, at least one.
pub fn chunk_column_count(container_inline_px: f64, rem_px: f64) -> u32 {
    let min = chunk_column_min_px(container_inline_px, rem_px);
    let fit = ((container_inline_px + CHUNK_GRID_GAP_PX) / (min + CHUNK_GRID_GAP_PX)).floor();
    (fit as u32).max(1)
}

/// One chunk column's inline size: the grid minus the gaps
/// between columns, split evenly (`1fr` each).
pub fn chunk_column_inline_px(grid_inline_px: f64, columns: u32) -> f64 {
    (grid_inline_px - CHUNK_GRID_GAP_PX * (columns - 1) as f64) / columns as f64
}

/// A chunk's text column inline size: both paddings, the icon
/// column, and the column gap come off its width.
pub fn chunk_text_inline_px(chunk_inline_px: f64) -> f64 {
    chunk_inline_px - 2.0 * CHUNK_PADDING_PX - ICON_SIZE_PX - CHUNK_COLUMN_GAP_PX
}

/// Whether the link button is underlined under a link underline
/// setting: `never` removes it, `hover` keeps it only while
/// hovered or focus-visible, and any other setting keeps it.
pub fn link_button_underlined(setting: &str, hover_or_focus_visible: bool) -> bool {
    match setting {
        "never" => false,
        "hover" => hover_or_focus_visible,
        _ => true,
    }
}

/// A license label with its generated parentheses:
/// `.license::before` and `::after` wrap the text in `(` and `)`.
pub fn license_label(text: &str) -> String {
    format!("({text})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_widens_at_and_below_680px() {
        assert_eq!(column_inline_px(1000.0, 681.0), 850.0);
        assert_eq!(column_inline_px(1000.0, 680.0), 900.0);
        assert_eq!(column_inline_px(400.0, 400.0), 360.0);
    }

    #[test]
    fn logo_and_grid_cap_at_their_maxima() {
        assert_eq!(logo_inline_px(800.0), 500.0);
        assert_eq!(logo_inline_px(320.0), 320.0);
        assert_eq!(chunk_grid_inline_px(1200.0), 860.0);
        assert_eq!(chunk_grid_inline_px(600.0), 600.0);
    }

    #[test]
    fn chunk_columns_auto_fit_at_18rem_plus_gap() {
        assert_eq!(chunk_column_min_px(860.0, 16.0), 288.0);
        assert_eq!(chunk_column_min_px(200.0, 16.0), 200.0);
        assert_eq!(chunk_column_count(200.0, 16.0), 1);
        assert_eq!(chunk_column_count(288.0, 16.0), 1);
        assert_eq!(chunk_column_count(592.0, 16.0), 2);
        assert_eq!(chunk_column_count(860.0, 16.0), 2);
        assert_eq!(chunk_column_inline_px(592.0, 2), 288.0);
        assert_eq!(chunk_column_inline_px(860.0, 2), 422.0);
    }

    #[test]
    fn chunk_text_loses_padding_icon_and_gap() {
        assert_eq!(chunk_text_inline_px(422.0), 332.0);
    }

    #[test]
    fn link_button_follows_the_underline_setting() {
        assert!(!link_button_underlined("never", true));
        assert!(!link_button_underlined("never", false));
        assert!(link_button_underlined("hover", true));
        assert!(!link_button_underlined("hover", false));
        assert!(link_button_underlined("always", false));
    }

    #[test]
    fn license_label_is_parenthesized() {
        assert_eq!(license_label("AGPL-3.0"), "(AGPL-3.0)");
        assert_eq!(license_label(""), "()");
    }
}
