//! The stylesheet geometry of `ChannelSettings.css`
//! (`src/renderer/components/Settings/Subscriptions/ChannelSettings.css`),
//! the subscription channel manager in settings.
//!
//! Caller boundary: Vue rendering, channel data and preferences,
//! overlay scrollbars, and the theme custom properties
//! (`--border-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--settings-subpage-padding`,
//! `--shape-corner-extra-small`, `--shape-corner-large`,
//! `--side-nav-hover-color`, `--side-nav-hover-text-color`) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the channel list reaches through the subpage padding
//! so its scrollbar sits at the window edge, scroll anchoring is
//! off because the caller clamps the offset instead, and every
//! preference reserves 30px above for a floating label so rows
//! stay level.

/// Section description cap and inline padding.
pub const DESCRIPTION_MAX_INLINE_PX: f64 = 700.0;
pub const DESCRIPTION_PADDING_INLINE_PX: f64 = 20.0;
/// Toolbar gaps: 12px rows, 16px columns.
pub const TOOLBAR_ROW_GAP_PX: f64 = 12.0;
pub const TOOLBAR_COLUMN_GAP_PX: f64 = 16.0;
/// Short landscape header: at or below this height the heading
/// sits beside the search.
pub const LANDSCAPE_HEADER_MAX_HEIGHT_PX: f64 = 600.0;
pub const LANDSCAPE_HEADER_GAP_PX: f64 = 16.0;
pub const LANDSCAPE_HEADING_REM: f64 = 1.25;
/// Add-channel empty state cap.
pub const EMPTY_STATE_MAX_INLINE_PX: f64 = 320.0;
/// Add-channel option grid: 40px avatar, flexible name, 16px icon.
pub const OPTION_AVATAR_PX: f64 = 40.0;
pub const OPTION_ICON_PX: f64 = 16.0;
pub const OPTION_GAP_PX: f64 = 12.0;
pub const OPTION_MIN_BLOCK_PX: f64 = 48.0;
pub const OPTION_PADDING_BLOCK_PX: f64 = 4.0;
pub const OPTION_PADDING_INLINE_PX: f64 = 8.0;
/// Channel search flex basis in the toolbar.
pub const SEARCH_BASIS_PX: f64 = 240.0;
/// Channel list container padding keeping focus outlines clear.
pub const LIST_CONTAINER_PADDING_PX: f64 = 2.0;
/// Channel card flex basis, cap, padding in em, and border.
pub const ENTRY_BASIS_PX: f64 = 520.0;
pub const ENTRY_MAX_INLINE_PX: f64 = 760.0;
pub const ENTRY_PADDING_EM: f64 = 1.0;
pub const ENTRY_BORDER_PX: f64 = 1.0;
/// Channel header gap in em.
pub const HEADER_GAP_EM: f64 = 0.75;
/// Channel thumbnail box; placeholder icon font size.
pub const THUMBNAIL_PX: f64 = 40.0;
pub const THUMBNAIL_PLACEHOLDER_FONT_PX: f64 = 20.0;
/// Handle font scale.
pub const HANDLE_FONT_EM: f64 = 0.875;
/// Preference grid track minimum and gaps in em.
pub const PREFERENCE_TRACK_MIN_PX: f64 = 250.0;
pub const PREFERENCE_ROW_GAP_EM: f64 = 0.5;
pub const PREFERENCE_COLUMN_GAP_EM: f64 = 1.0;
/// Preference row minimum block size and label room above.
pub const PREFERENCE_MIN_BLOCK_PX: f64 = 56.0;
pub const PREFERENCE_LABEL_SPACE_PX: f64 = 30.0;
/// Preference icon inline size.
pub const PREFERENCE_ICON_PX: f64 = 20.0;

/// The description's content inline size: capped at 700px with
/// both 20px paddings inside.
pub fn description_content_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(DESCRIPTION_MAX_INLINE_PX) - 2.0 * DESCRIPTION_PADDING_INLINE_PX
}

/// Whether the add-channel header goes side by side: landscape
/// orientation at or below 600px height.
pub fn landscape_header(landscape: bool, height_px: f64) -> bool {
    landscape && height_px <= LANDSCAPE_HEADER_MAX_HEIGHT_PX
}

/// The landscape heading font size: 1.25rem.
pub fn landscape_heading_font_px(rem_px: f64) -> f64 {
    LANDSCAPE_HEADING_REM * rem_px
}

/// An add-channel option's name track: the row minus avatar, icon,
/// gaps, and inline paddings.
pub fn option_name_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px
        - OPTION_AVATAR_PX
        - OPTION_ICON_PX
        - 2.0 * OPTION_GAP_PX
        - 2.0 * OPTION_PADDING_INLINE_PX
}

/// An add-channel option's block size: its content plus both
/// paddings, at least 48px.
pub fn option_block_px(content_block_px: f64) -> f64 {
    (content_block_px + 2.0 * OPTION_PADDING_BLOCK_PX).max(OPTION_MIN_BLOCK_PX)
}

/// The channel list container's inline-end margin and padding: it
/// reaches through the subpage padding so the scrollbar sits at
/// the window edge while cards keep 2px clearance.
pub fn list_container_end_px(subpage_padding_px: f64) -> (f64, f64) {
    (
        -subpage_padding_px,
        LIST_CONTAINER_PADDING_PX + subpage_padding_px,
    )
}

/// How many channel cards fit a row: flex items with a 520px basis
/// and a 1em gap, at least one.
pub fn entries_per_row(container_inline_px: f64, em_px: f64) -> u32 {
    let gap = em_px;
    let fit = ((container_inline_px + gap) / (ENTRY_BASIS_PX + gap)).floor();
    (fit as u32).max(1)
}

/// One channel card's inline size: its row share, capped at
/// 760px; a lone card centers at the cap instead of stretching.
pub fn entry_inline_px(container_inline_px: f64, em_px: f64, per_row: u32) -> f64 {
    let share = (container_inline_px - (per_row - 1) as f64 * em_px) / per_row as f64;
    share.min(ENTRY_MAX_INLINE_PX)
}

/// A channel card's content inline size: both 1em paddings and
/// both borders come off.
pub fn entry_content_inline_px(entry_inline_px: f64, em_px: f64) -> f64 {
    entry_inline_px - 2.0 * ENTRY_PADDING_EM * em_px - 2.0 * ENTRY_BORDER_PX
}

/// How many preference columns auto-fit: 250px minima with a 1em
/// column gap, at least one.
pub fn preference_columns(container_inline_px: f64, em_px: f64) -> u32 {
    let gap = PREFERENCE_COLUMN_GAP_EM * em_px;
    let fit = ((container_inline_px + gap) / (PREFERENCE_TRACK_MIN_PX + gap)).floor();
    (fit as u32).max(1)
}

/// One preference column's inline size.
pub fn preference_column_inline_px(container_inline_px: f64, em_px: f64, columns: u32) -> f64 {
    let gap = PREFERENCE_COLUMN_GAP_EM * em_px;
    (container_inline_px - (columns - 1) as f64 * gap) / columns as f64
}

/// A preference row's block size: the 30px label room plus its
/// content, at least 56px, so rows stay level.
pub fn preference_block_px(content_block_px: f64) -> f64 {
    (PREFERENCE_LABEL_SPACE_PX + content_block_px).max(PREFERENCE_MIN_BLOCK_PX)
}

/// The handle font size at an inherited size: 0.875em.
pub fn handle_font_px(inherited_font_px: f64) -> f64 {
    HANDLE_FONT_EM * inherited_font_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_and_empty_state_caps() {
        assert_eq!(description_content_inline_px(900.0), 660.0);
        assert_eq!(description_content_inline_px(500.0), 460.0);
    }

    #[test]
    fn landscape_header_only_when_short() {
        assert!(landscape_header(true, 600.0));
        assert!(!landscape_header(true, 601.0));
        assert!(!landscape_header(false, 500.0));
        assert_eq!(landscape_heading_font_px(16.0), 20.0);
    }

    #[test]
    fn option_grid_tracks() {
        assert_eq!(option_name_inline_px(400.0), 304.0);
        assert_eq!(option_block_px(40.0), 48.0);
        assert_eq!(option_block_px(60.0), 68.0);
    }

    #[test]
    fn list_container_reaches_through_subpage_padding() {
        assert_eq!(list_container_end_px(24.0), (-24.0, 26.0));
        assert_eq!(list_container_end_px(0.0), (0.0, 2.0));
    }

    #[test]
    fn entries_wrap_at_their_basis_and_cap() {
        assert_eq!(entries_per_row(400.0, 16.0), 1);
        assert_eq!(entries_per_row(1056.0, 16.0), 2);
        assert_eq!(entry_inline_px(1056.0, 16.0, 2), 520.0);
        assert_eq!(entry_inline_px(2000.0, 16.0, 1), 760.0);
        assert_eq!(entry_content_inline_px(760.0, 16.0), 726.0);
    }

    #[test]
    fn preferences_auto_fit_and_stay_level() {
        assert_eq!(preference_columns(200.0, 16.0), 1);
        assert_eq!(preference_columns(516.0, 16.0), 2);
        assert_eq!(preference_column_inline_px(516.0, 16.0, 2), 250.0);
        assert_eq!(preference_block_px(20.0), 56.0);
        assert_eq!(preference_block_px(40.0), 70.0);
        assert_eq!(handle_font_px(16.0), 14.0);
    }
}
