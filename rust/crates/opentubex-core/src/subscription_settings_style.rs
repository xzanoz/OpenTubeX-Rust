//! The stylesheet geometry of `SubscriptionSettings.css`
//! (`src/renderer/components/Settings/Subscriptions/SubscriptionSettings.css`):
//! the auto-refresh interval selects' indicator space and the
//! container width at which the four short selects share one row.
//!
//! Caller boundary: Vue rendering, the select grid's own rules, and
//! the `--settings-select-*` custom properties' consumers stay with
//! the caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! indicator space is written `calc(8px + 22px + 22px)` because the
//! heading holds the tooltip, so the selects only keep room for
//! their sync and reset icons; and the container query is a strict
//! `inline-size > 1160px`, so exactly 1160px does not switch.

/// Base space in the indicator calc, before the two icons.
pub const INDICATOR_BASE_PX: f64 = 8.0;
/// Width kept for each of the sync and reset icons.
pub const INDICATOR_ICON_PX: f64 = 22.0;
/// How many icons the selects keep room for (sync and reset).
pub const INDICATOR_ICON_COUNT: u32 = 2;

/// The `settings-content` container inline size above which the
/// selects switch to four columns; the comparison is strict.
pub const FOUR_COLUMN_CONTAINER_MIN_PX: f64 = 1160.0;
/// `--settings-select-grid-columns` once the container is wide enough.
pub const WIDE_GRID_COLUMNS: u32 = 4;

/// `--settings-select-indicator-space: calc(8px + 22px + 22px)`.
pub fn indicator_space_px() -> f64 {
    INDICATOR_BASE_PX + INDICATOR_ICON_COUNT as f64 * INDICATOR_ICON_PX
}

/// Whether the container query
/// `@container settings-content (inline-size > 1160px)` matches.
pub fn four_across(container_inline_px: f64) -> bool {
    container_inline_px > FOUR_COLUMN_CONTAINER_MIN_PX
}

/// The `--settings-select-grid-columns` this stylesheet sets for a
/// container width: 4 when wide, otherwise unset here (`None`), so
/// the caller's default column count applies.
pub fn grid_columns(container_inline_px: f64) -> Option<u32> {
    four_across(container_inline_px).then_some(WIDE_GRID_COLUMNS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indicator_space_is_base_plus_two_icons() {
        assert_eq!(indicator_space_px(), 52.0);
    }

    #[test]
    fn four_columns_only_above_1160px() {
        assert_eq!(grid_columns(1600.0), Some(4));
        assert_eq!(grid_columns(1160.5), Some(4));
        assert!(four_across(1161.0));
    }

    #[test]
    fn exactly_1160px_does_not_switch() {
        assert!(!four_across(1160.0));
        assert_eq!(grid_columns(1160.0), None);
        assert_eq!(grid_columns(800.0), None);
        assert_eq!(grid_columns(0.0), None);
    }
}
