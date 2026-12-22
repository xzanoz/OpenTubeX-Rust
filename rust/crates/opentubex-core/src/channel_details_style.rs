//! The stylesheet geometry of `ChannelDetails.css`
//! (`src/renderer/components/ChannelDetails/ChannelDetails.css`),
//! the channel header: banner, avatar, name, actions, and tabs.
//!
//! Caller boundary: Vue rendering, channel data, tab overflow
//! measurement, and the theme custom properties (`--card-bg-*`,
//! `--fixed-background-host-*`, `--primary-text-color`,
//! `--shape-corner-large`, `--tertiary-text-color`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! banner is 13vi tall clamped between 110px and 32vb, overflowed
//! tabs stay measured but leave the accessibility tree, and each
//! tab label reserves its bold width through a hidden copy.

/// Banner block size: `13vi`, at least 110px, at most `32vb`.
pub const BANNER_VIEWPORT_INLINE_SHARE: f64 = 0.13;
pub const BANNER_MIN_BLOCK_PX: f64 = 110.0;
pub const BANNER_MAX_VIEWPORT_BLOCK_SHARE: f64 = 0.32;
/// Header gap, also the info container's block padding.
pub const HEADER_GAP_PX: f64 = 20.0;
/// Info container inline padding.
pub const INFO_PADDING_INLINE_PX: f64 = 16.0;
/// Avatar box; its corner radius is half, a circle.
pub const THUMBNAIL_PX: f64 = 100.0;
/// Channel name font size and letter spacing in em.
pub const NAME_FONT_PX: f64 = 28.0;
pub const NAME_LETTER_SPACING_EM: f64 = -0.01;
/// Metadata column gap and the separator's inline-end margin.
pub const METADATA_GAP_EM: f64 = 0.5;
/// Actions row gap, tightening at or below 680px.
pub const ACTIONS_GAP_PX: f64 = 10.0;
pub const ACTIONS_GAP_NARROW_PX: f64 = 8.0;
/// Channel search inline size and cap in the tab row.
pub const SEARCH_INLINE_PX: f64 = 220.0;
pub const SEARCH_MAX_INLINE_PX: f64 = 250.0;
/// Tab row gap.
pub const TABS_GAP_PX: f64 = 32.0;
/// Tab padding, font size, and bottom border.
pub const TAB_PADDING_BLOCK_PX: f64 = 15.0;
pub const TAB_PADDING_INLINE_PX: f64 = 15.0;
pub const TAB_FONT_PX: f64 = 15.0;
pub const TAB_BORDER_BLOCK_END_PX: f64 = 3.0;
/// Tab icon font size and reserved width in em.
pub const TAB_ICON_FONT_PX: f64 = 16.0;
pub const TAB_ICON_WIDTH_EM: f64 = 1.25;
/// Narrow tab minimum block size and paddings at or below 800px.
pub const TAB_MIN_BLOCK_NARROW_PX: f64 = 48.0;
pub const TAB_PADDING_BLOCK_NARROW_PX: f64 = 4.0;
pub const TAB_PADDING_INLINE_NARROW_PX: f64 = 12.0;
/// Tab font scale at or below 800px: `0.9em`.
pub const TAB_FONT_SCALE_NARROW: f64 = 0.9;

/// The banner's block size: 13vi clamped to [110px, 32vb]. The
/// minimum wins when 32vb is smaller, as CSS clamp resolves.
pub fn banner_block_px(viewport_inline_px: f64, viewport_block_px: f64) -> f64 {
    let preferred = BANNER_VIEWPORT_INLINE_SHARE * viewport_inline_px;
    let max = BANNER_MAX_VIEWPORT_BLOCK_SHARE * viewport_block_px;
    preferred.min(max).max(BANNER_MIN_BLOCK_PX)
}

/// The avatar's corner radius: half its box.
pub fn thumbnail_radius_px() -> f64 {
    THUMBNAIL_PX / 2.0
}

/// The name's letter spacing in px at its 28px font size.
pub fn name_letter_spacing_px() -> f64 {
    NAME_LETTER_SPACING_EM * NAME_FONT_PX
}

/// The info container's content inline size: both 16px paddings
/// come off.
pub fn info_content_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px - 2.0 * INFO_PADDING_INLINE_PX
}

/// Whether the actions row renders: an empty row is hidden.
pub fn actions_visible(child_count: u32) -> bool {
    child_count > 0
}

/// The actions gap: 8px at or below 680px, 10px otherwise.
pub fn actions_gap_px(width_px: f64) -> f64 {
    if width_px <= 680.0 {
        ACTIONS_GAP_NARROW_PX
    } else {
        ACTIONS_GAP_PX
    }
}

/// The action order at or below 680px: Subscribe leads, then
/// Share, then the search toggle last.
pub fn narrow_action_order(action: &str) -> Option<u32> {
    match action {
        "pin" => Some(1),
        "share" => Some(2),
        "search-toggle" => Some(3),
        _ => None,
    }
}

/// The channel search's inline size in the tab row: 220px capped
/// at 250px wide; the full row at or below 800px, where it also
/// moves above the tabs.
pub fn search_inline_px(row_inline_px: f64, width_px: f64) -> f64 {
    if width_px <= 800.0 {
        row_inline_px
    } else {
        SEARCH_INLINE_PX.min(SEARCH_MAX_INLINE_PX)
    }
}

/// Whether the channel search shows: always above 800px; at or
/// below, only while expanded, with a toggle shown instead.
pub fn search_visible(width_px: f64, expanded: bool) -> bool {
    width_px > 800.0 || expanded
}

/// Whether the search toggle shows: only at or below 800px.
pub fn search_toggle_visible(width_px: f64) -> bool {
    width_px <= 800.0
}

/// A tab's block size around its label line: both block paddings
/// and the 3px bottom border, floored at 48px at or below 800px.
pub fn tab_block_px(label_line_px: f64, width_px: f64) -> f64 {
    if width_px <= 800.0 {
        (label_line_px + 2.0 * TAB_PADDING_BLOCK_NARROW_PX + TAB_BORDER_BLOCK_END_PX)
            .max(TAB_MIN_BLOCK_NARROW_PX)
    } else {
        label_line_px + 2.0 * TAB_PADDING_BLOCK_PX + TAB_BORDER_BLOCK_END_PX
    }
}

/// A tab's inline padding: 12px at or below 800px, 15px otherwise.
pub fn tab_padding_inline_px(width_px: f64) -> f64 {
    if width_px <= 800.0 {
        TAB_PADDING_INLINE_NARROW_PX
    } else {
        TAB_PADDING_INLINE_PX
    }
}

/// A tab's font size: 15px, or 0.9em of the inherited size at or
/// below 800px.
pub fn tab_font_px(inherited_font_px: f64, width_px: f64) -> f64 {
    if width_px <= 800.0 {
        TAB_FONT_SCALE_NARROW * inherited_font_px
    } else {
        TAB_FONT_PX
    }
}

/// The width a tab reserves for its icon: 1.25em at the icon's
/// 16px font size, or nothing when tab icons are hidden.
pub fn tab_icon_reserved_px(icons_hidden: bool) -> f64 {
    if icons_hidden {
        0.0
    } else {
        TAB_ICON_WIDTH_EM * TAB_ICON_FONT_PX
    }
}

/// Whether an overflowed tab is visible: it stays measured in the
/// row but hidden and out of the accessibility tree.
pub fn overflowed_tab_visible() -> bool {
    false
}

/// A tab's text color token: primary when selected, tertiary
/// otherwise. The More tab's icon inherits the label color.
pub fn tab_color_token(selected: bool) -> &'static str {
    if selected {
        "--primary-text-color"
    } else {
        "--tertiary-text-color"
    }
}

/// The info row direction at each width: column at or below
/// 680px, row otherwise; at or below 400px it also centers.
pub fn info_is_column(width_px: f64) -> bool {
    width_px <= 680.0
}

/// Whether the narrowest layout centers the header: at or below
/// 400px the line container drops its 1em start padding and the
/// thumbnail stacks above the text.
pub fn header_centered(width_px: f64) -> bool {
    width_px <= 400.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_clamps_between_110_and_32vb() {
        assert_eq!(banner_block_px(1000.0, 800.0), 130.0);
        assert_eq!(banner_block_px(500.0, 800.0), 110.0);
        assert_eq!(banner_block_px(4000.0, 800.0), 256.0);
        // 32vb below the minimum: the minimum wins.
        assert_eq!(banner_block_px(4000.0, 200.0), 110.0);
    }

    #[test]
    fn header_geometry() {
        assert_eq!(thumbnail_radius_px(), 50.0);
        assert_eq!(name_letter_spacing_px(), -0.28);
        assert_eq!(info_content_inline_px(800.0), 768.0);
        assert!(!actions_visible(0));
        assert!(actions_visible(1));
    }

    #[test]
    fn actions_tighten_and_reorder_when_narrow() {
        assert_eq!(actions_gap_px(681.0), 10.0);
        assert_eq!(actions_gap_px(680.0), 8.0);
        assert_eq!(narrow_action_order("pin"), Some(1));
        assert_eq!(narrow_action_order("share"), Some(2));
        assert_eq!(narrow_action_order("search-toggle"), Some(3));
        assert_eq!(narrow_action_order("other"), None);
    }

    #[test]
    fn search_moves_above_tabs_and_hides_until_expanded() {
        assert_eq!(search_inline_px(900.0, 1000.0), 220.0);
        assert_eq!(search_inline_px(900.0, 800.0), 900.0);
        assert!(search_visible(1000.0, false));
        assert!(!search_visible(800.0, false));
        assert!(search_visible(800.0, true));
        assert!(search_toggle_visible(800.0));
        assert!(!search_toggle_visible(801.0));
    }

    #[test]
    fn tab_geometry_and_states() {
        assert_eq!(tab_block_px(18.0, 1000.0), 51.0);
        assert_eq!(tab_block_px(18.0, 800.0), 48.0);
        assert_eq!(tab_padding_inline_px(1000.0), 15.0);
        assert_eq!(tab_padding_inline_px(800.0), 12.0);
        assert_eq!(tab_font_px(16.0, 1000.0), 15.0);
        assert_eq!(tab_font_px(16.0, 800.0), 14.4);
        assert_eq!(tab_icon_reserved_px(false), 20.0);
        assert_eq!(tab_icon_reserved_px(true), 0.0);
        assert!(!overflowed_tab_visible());
        assert_eq!(tab_color_token(true), "--primary-text-color");
        assert_eq!(tab_color_token(false), "--tertiary-text-color");
    }

    #[test]
    fn info_stacks_then_centers() {
        assert!(!info_is_column(681.0));
        assert!(info_is_column(680.0));
        assert!(!header_centered(401.0));
        assert!(header_centered(400.0));
    }
}
