//! The stylesheet rules of `gridReorder.css`
//! (`src/renderer/helpers/gridReorder.css`), the classes
//! `useGridReorder` sets while an item is dragged: the other items
//! slide aside, and the dragged item lifts above them.
//!
//! Caller boundary: the drag logic that sets these classes, Vue
//! rendering, and the theme custom properties
//! (`--motion-fast-spatial`, `--motion-slow-effects`,
//! `--shape-corner-large`, `--reorder-row-color`, `--card-bg-color`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the transitions override the items' own only for the
//! drag (`!important`), a grid uses the slower effects motion
//! because a spring would carry a card that wraps between rows
//! past the grid's edge and briefly widen the page, and the
//! dragged item has no transition at all until it is dropping.

/// The dragged item's stacking order above its siblings.
pub const DRAGGED_Z_INDEX: i32 = 1;
/// The dragged item's shadow: `0 4px 16px rgb(0 0 0 / 30%)`.
pub const DRAGGED_SHADOW_OFFSET_INLINE_PX: f64 = 0.0;
pub const DRAGGED_SHADOW_OFFSET_BLOCK_PX: f64 = 4.0;
pub const DRAGGED_SHADOW_BLUR_PX: f64 = 16.0;
pub const DRAGGED_SHADOW_ALPHA: f64 = 0.3;

/// Which `translate` transition an item gets during a reorder.
/// The two motion variants name the theme tokens the stylesheet
/// references; their durations stay with the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderTransition {
    /// `transition: none !important` on the dragged item while it
    /// is not dropping, so it follows the pointer exactly.
    None,
    /// `transition: translate var(--motion-fast-spatial) !important`
    /// on the other items of a non-grid reorder.
    FastSpatial,
    /// `transition: translate var(--motion-slow-effects) !important`
    /// on the other items of a grid reorder.
    SlowEffects,
}

/// The cursor over the reorder container and everything in it
/// while a drag is active: `grabbing`. Without an active drag the
/// stylesheet sets no cursor, hence `None`.
pub fn cursor(reorder_active: bool) -> Option<&'static str> {
    reorder_active.then_some("grabbing")
}

/// The transition for one item. Outside an active reorder the
/// stylesheet sets none (`None` here means "not set by this
/// stylesheet", leaving the item's own transition in place); the
/// dragged item is exempt until it drops, and the grid variant
/// slows the siblings down. The dropping dragged item falls back
/// to the siblings' rule for its container kind.
pub fn transition(
    reorder_active: bool,
    reorder_grid: bool,
    is_dragged: bool,
    is_dropping: bool,
) -> Option<ReorderTransition> {
    if !reorder_active {
        return None;
    }
    if is_dragged && !is_dropping {
        return Some(ReorderTransition::None);
    }
    if reorder_grid {
        Some(ReorderTransition::SlowEffects)
    } else {
        Some(ReorderTransition::FastSpatial)
    }
}

/// Whether the dragged styling (relative positioning, z-index,
/// corner radius, background, shadow) applies: only to the dragged
/// item of an active reorder.
pub fn dragged_style_applies(reorder_active: bool, is_dragged: bool) -> bool {
    reorder_active && is_dragged
}

/// The dragged item's background: `--reorder-row-color` when the
/// theme sets it, `--card-bg-color` otherwise, as in
/// `var(--reorder-row-color, var(--card-bg-color))`. The caller
/// resolves the tokens; this picks which one wins.
pub fn dragged_background<'a>(
    reorder_row_color: Option<&'a str>,
    card_bg_color: &'a str,
) -> &'a str {
    reorder_row_color.unwrap_or(card_bg_color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_is_grabbing_only_while_reordering() {
        assert_eq!(cursor(true), Some("grabbing"));
        assert_eq!(cursor(false), None);
    }

    #[test]
    fn siblings_slide_fast_in_a_list_and_slow_in_a_grid() {
        assert_eq!(
            transition(true, false, false, false),
            Some(ReorderTransition::FastSpatial)
        );
        assert_eq!(
            transition(true, true, false, false),
            Some(ReorderTransition::SlowEffects)
        );
    }

    #[test]
    fn dragged_item_has_no_transition_until_it_drops() {
        assert_eq!(
            transition(true, false, true, false),
            Some(ReorderTransition::None)
        );
        assert_eq!(
            transition(true, true, true, false),
            Some(ReorderTransition::None)
        );
        // Dropping: back to the siblings' rule for the container.
        assert_eq!(
            transition(true, false, true, true),
            Some(ReorderTransition::FastSpatial)
        );
        assert_eq!(
            transition(true, true, true, true),
            Some(ReorderTransition::SlowEffects)
        );
    }

    #[test]
    fn no_transition_is_set_outside_a_reorder() {
        assert_eq!(transition(false, false, false, false), None);
        assert_eq!(transition(false, true, true, true), None);
    }

    #[test]
    fn dragged_style_needs_an_active_drag_of_that_item() {
        assert!(dragged_style_applies(true, true));
        assert!(!dragged_style_applies(true, false));
        assert!(!dragged_style_applies(false, true));
    }

    #[test]
    fn dragged_background_falls_back_to_the_card_color() {
        assert_eq!(dragged_background(Some("row"), "card"), "row");
        assert_eq!(dragged_background(None, "card"), "card");
    }
}
