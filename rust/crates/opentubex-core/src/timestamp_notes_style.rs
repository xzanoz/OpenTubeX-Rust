//! The stylesheet geometry of `TimestampNotes.css`
//! (`src/renderer/views/TimestampNotes/TimestampNotes.css`), the
//! timestamp notes page: its filter row, note groups, and the two
//! container breakpoints that fold it for narrow pages.
//!
//! Caller boundary: Vue rendering, the notes data and selection
//! state, container queries, and the theme custom properties
//! (`--primary-color`, `--secondary-card-bg-color`,
//! `--card-bg-color`, `--ui-roundness`, `--motion-fast-spatial`,
//! the text colors, `--destructive-color`, `--scrollbar-color`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: both breakpoints are strict (`< 760px`, `< 520px`), the
//! checkbox labels are screen-reader-only 1px boxes, and the note
//! time column keeps a `7.5em` minimum where subgrid is missing so
//! texts stay aligned.

/// Page width cap: `max-inline-size: 92dvi` of the viewport inline
/// size, and never wider than its container (`inline-size: 100%`).
pub const PAGE_MAX_INLINE_DVI: f64 = 92.0;
/// Space below the page (`margin-block: 0 60px`).
pub const PAGE_MARGIN_BLOCK_END_PX: f64 = 60.0;

/// Container inline size below which the page is narrow: the
/// search takes its own row and selection actions become icons.
pub const NARROW_BREAKPOINT_PX: f64 = 760.0;
/// Container inline size below which the page is compact: smaller
/// thumbnails and the note text wraps under its time.
pub const COMPACT_BREAKPOINT_PX: f64 = 520.0;

/// Search field flex basis and cap outside the narrow layout:
/// `flex: 1 1 240px; max-inline-size: 480px`.
pub const SEARCH_BASIS_PX: f64 = 240.0;
pub const SEARCH_MAX_INLINE_PX: f64 = 480.0;
/// Gap between filter controls, and below the filter row.
pub const FILTERS_GAP_PX: f64 = 12.0;
pub const FILTERS_MARGIN_BLOCK_END_PX: f64 = 8.0;

/// Toolbar minimum block size and its gaps.
pub const TOOLBAR_MIN_BLOCK_PX: f64 = 48.0;
pub const TOOLBAR_GAP_BLOCK_PX: f64 = 4.0;
pub const TOOLBAR_GAP_INLINE_PX: f64 = 12.0;
/// Gap between selection action buttons; compact pages close it.
pub const SELECTION_ACTIONS_GAP_PX: f64 = 4.0;
/// Minimum inline size of an icon-only selection action on narrow
/// pages, with its reduced inline padding.
pub const NARROW_ACTION_MIN_INLINE_PX: f64 = 40.0;
pub const NARROW_ACTION_PADDING_INLINE_PX: f64 = 8.0;

/// Gap between note groups, and the group header's padding/gap.
pub const GROUP_GAP_PX: f64 = 4.0;
pub const GROUP_HEADER_PADDING_PX: f64 = 8.0;
pub const GROUP_HEADER_GAP_PX: f64 = 12.0;
pub const COMPACT_GROUP_HEADER_GAP_PX: f64 = 8.0;
/// Thumbnail column inline size in the group header grid
/// (`auto 128px minmax(0, 1fr) auto`), smaller when compact.
pub const THUMBNAIL_COLUMN_PX: f64 = 128.0;
pub const COMPACT_THUMBNAIL_COLUMN_PX: f64 = 96.0;
/// Note list column gap, smaller when compact.
pub const NOTE_LIST_COLUMN_GAP_PX: f64 = 12.0;
pub const COMPACT_NOTE_LIST_COLUMN_GAP_PX: f64 = 8.0;

/// Corner radii before the `--ui-roundness` multiplier: group and
/// notes-off cards, thumbnails, and the note time pill.
pub const CARD_RADIUS_PX: f64 = 12.0;
pub const THUMBNAIL_RADIUS_PX: f64 = 8.0;
pub const TIME_PILL_RADIUS_PX: f64 = 16.0;

/// Blur over a blurred thumbnail, image included.
pub const THUMBNAIL_BLUR_PX: f64 = 20.0;
/// Lines the group title may take before it is clipped.
pub const TITLE_LINE_CLAMP: u32 = 2;
/// Rotation of the group toggle chevron while expanded.
pub const TOGGLE_EXPANDED_ROTATE_DEG: f64 = 180.0;

/// Checkbox label inline size once its text is screen-reader only.
pub const CHECKBOX_LABEL_INLINE_PX: f64 = 18.0;
/// The screen-reader-only box: 1px, clipped to its center.
pub const SR_ONLY_SIZE_PX: f64 = 1.0;

/// Minimum inline size of the note time column without subgrid,
/// in em: `minmax(7.5em, max-content)`.
pub const TIME_COLUMN_MIN_EM: f64 = 7.5;
/// Note row padding and the divider above each note.
pub const NOTE_PADDING_BLOCK_PX: f64 = 4.0;
pub const NOTE_PADDING_INLINE_START_PX: f64 = 8.0;
pub const NOTE_DIVIDER_PX: f64 = 1.0;
/// Note time pill padding and its gap to the time text.
pub const TIME_PADDING_BLOCK_PX: f64 = 4.0;
pub const TIME_PADDING_INLINE_PX: f64 = 8.0;
pub const TIME_GAP_PX: f64 = 6.0;
/// Note text block padding; compact pages move it below the time.
pub const TEXT_PADDING_BLOCK_PX: f64 = 10.0;
pub const COMPACT_TEXT_PADDING_BLOCK_END_PX: f64 = 4.0;

/// Obsidian description and vault input caps.
pub const OBSIDIAN_MAX_INLINE_PX: f64 = 600.0;
pub const VAULT_INPUT_MAX_INLINE_PX: f64 = 600.0;
/// The vault input leaves this much of the viewport inline size
/// beside it: `min(600px, calc(100vi - 100px))`.
pub const VAULT_INPUT_VIEWPORT_GUTTER_PX: f64 = 100.0;

/// Whether a container inline size is in the narrow layout
/// (`@container (inline-size < 760px)`).
pub fn is_narrow(container_inline_px: f64) -> bool {
    container_inline_px < NARROW_BREAKPOINT_PX
}

/// Whether a container inline size is in the compact layout
/// (`@container (inline-size < 520px)`), which is also narrow.
pub fn is_compact(container_inline_px: f64) -> bool {
    container_inline_px < COMPACT_BREAKPOINT_PX
}

/// The page's inline size: its container, capped at 92dvi.
pub fn page_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    container_inline_px.min(PAGE_MAX_INLINE_DVI / 100.0 * viewport_inline_px)
}

/// The search field's inline size for the room the filter row
/// gives it: full row when narrow, otherwise its flexed size
/// capped at 480px.
pub fn search_inline_px(available_px: f64, container_inline_px: f64) -> f64 {
    if is_narrow(container_inline_px) {
        available_px
    } else {
        available_px.min(SEARCH_MAX_INLINE_PX)
    }
}

/// The thumbnail column inline size for a container.
pub fn thumbnail_column_px(container_inline_px: f64) -> f64 {
    if is_compact(container_inline_px) {
        COMPACT_THUMBNAIL_COLUMN_PX
    } else {
        THUMBNAIL_COLUMN_PX
    }
}

/// A thumbnail's block size at its `16 / 9` aspect ratio.
pub fn thumbnail_block_px(thumbnail_inline_px: f64) -> f64 {
    thumbnail_inline_px * 9.0 / 16.0
}

/// A corner radius scaled by `--ui-roundness`.
pub fn radius_px(base_px: f64, ui_roundness: f64) -> f64 {
    base_px * ui_roundness
}

/// The group toggle chevron rotation: turned while expanded.
pub fn toggle_rotate_deg(expanded: bool) -> f64 {
    if expanded {
        TOGGLE_EXPANDED_ROTATE_DEG
    } else {
        0.0
    }
}

/// A note group's background token: the secondary card color only
/// once it holds a note list, transparent otherwise. The
/// thumbnail inside flips to the plain card color the same way.
pub fn group_background_token(has_note_list: bool) -> Option<&'static str> {
    has_note_list.then_some("--secondary-card-bg-color")
}

/// The thumbnail background token, the inverse of the group's.
pub fn thumbnail_background_token(has_note_list: bool) -> &'static str {
    if has_note_list {
        "--card-bg-color"
    } else {
        "--secondary-card-bg-color"
    }
}

/// The gap between selection actions for a container.
pub fn selection_actions_gap_px(container_inline_px: f64) -> f64 {
    if is_compact(container_inline_px) {
        0.0
    } else {
        SELECTION_ACTIONS_GAP_PX
    }
}

/// The vault input's inline size: the smaller of 600px and the
/// viewport minus its gutter, never past its container.
pub fn vault_input_inline_px(viewport_inline_px: f64, container_inline_px: f64) -> f64 {
    VAULT_INPUT_MAX_INLINE_PX
        .min(viewport_inline_px - VAULT_INPUT_VIEWPORT_GUTTER_PX)
        .clamp(0.0, container_inline_px.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_are_strict_and_nested() {
        assert!(is_narrow(759.0));
        assert!(!is_narrow(760.0));
        assert!(is_compact(519.0));
        assert!(!is_compact(520.0));
        assert!(is_narrow(400.0) && is_compact(400.0));
    }

    #[test]
    fn page_is_capped_at_92dvi() {
        assert_eq!(page_inline_px(2000.0, 1000.0), 920.0);
        assert_eq!(page_inline_px(800.0, 1000.0), 800.0);
    }

    #[test]
    fn search_fills_its_row_only_when_narrow() {
        assert_eq!(search_inline_px(700.0, 700.0), 700.0);
        assert_eq!(search_inline_px(700.0, 900.0), 480.0);
        assert_eq!(search_inline_px(300.0, 900.0), 300.0);
    }

    #[test]
    fn thumbnails_shrink_when_compact_and_keep_16_9() {
        assert_eq!(thumbnail_column_px(900.0), 128.0);
        assert_eq!(thumbnail_column_px(400.0), 96.0);
        assert_eq!(thumbnail_block_px(128.0), 72.0);
        assert_eq!(thumbnail_block_px(96.0), 54.0);
    }

    #[test]
    fn radii_scale_with_roundness() {
        assert_eq!(radius_px(CARD_RADIUS_PX, 0.5), 6.0);
        assert_eq!(radius_px(TIME_PILL_RADIUS_PX, 1.0), 16.0);
        assert_eq!(radius_px(THUMBNAIL_RADIUS_PX, 0.0), 0.0);
    }

    #[test]
    fn group_and_thumbnail_backgrounds_flip_together() {
        assert_eq!(
            group_background_token(true),
            Some("--secondary-card-bg-color")
        );
        assert_eq!(group_background_token(false), None);
        assert_eq!(thumbnail_background_token(true), "--card-bg-color");
        assert_eq!(
            thumbnail_background_token(false),
            "--secondary-card-bg-color"
        );
    }

    #[test]
    fn toggle_turns_only_while_expanded() {
        assert_eq!(toggle_rotate_deg(true), 180.0);
        assert_eq!(toggle_rotate_deg(false), 0.0);
    }

    #[test]
    fn compact_pages_close_the_selection_gap() {
        assert_eq!(selection_actions_gap_px(900.0), 4.0);
        assert_eq!(selection_actions_gap_px(400.0), 0.0);
    }

    #[test]
    fn vault_input_leaves_its_gutter_and_stays_in_container() {
        assert_eq!(vault_input_inline_px(1000.0, 900.0), 600.0);
        assert_eq!(vault_input_inline_px(500.0, 900.0), 400.0);
        assert_eq!(vault_input_inline_px(1000.0, 300.0), 300.0);
        assert_eq!(vault_input_inline_px(50.0, 900.0), 0.0);
    }
}
