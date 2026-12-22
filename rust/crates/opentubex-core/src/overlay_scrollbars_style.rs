//! The stylesheet geometry of `overlayScrollbars.css`
//! (`src/renderer/helpers/overlayScrollbars.css`), the drawn
//! scrollbars that float above content instead of taking layout
//! space.
//!
//! Caller boundary: creating the bars, scroll-linked handle
//! animation, sticky track geometry, and the `--scrollbar-*` theme
//! values stay with the caller. There is no JavaScript unit test
//! for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: native bars are hidden with `!important` and
//! the WebKit pseudo-element for old Android WebViews, a wide
//! thumb rests at 6px and only grows while hovered or dragged,
//! and an idle bar stays usable while its track is hovered.

/// Bar padding on both axes; subtracted from the track so the
/// handle ends up exactly the configured thumb width.
pub const PADDING_PERPENDICULAR_PX: f64 = 2.0;
pub const PADDING_AXIS_PX: f64 = 2.0;
/// Extra hit area the handle reaches toward the content.
pub const HANDLE_INTERACTIVE_OFFSET_PX: f64 = 4.0;
/// Handle length limits along the axis; there is no maximum.
pub const HANDLE_MIN_SIZE_PX: f64 = 33.0;
/// Resting perpendicular size cap; hover and drag use the full
/// track (`100%`).
pub const HANDLE_REST_MAX_PX: f64 = 6.0;
/// Share of the hover color mixed toward white for the active
/// color when no `--scrollbar-color-active` is set.
pub const ACTIVE_MIX: f64 = 0.8;
/// Page bars are fixed above everything else.
pub const PAGE_Z_INDEX: i32 = 99999;
/// Sidebar panel bars end above the panel resize handle.
pub const PANEL_RESIZE_INSET_BLOCK_END_PX: f64 = 22.0;

/// Whether a bar shows: visible class set, not idle-hidden (an
/// idle bar under the pointer stays), and never in print.
pub fn bar_visible(visible: bool, idle: bool, hovered: bool, print: bool) -> bool {
    visible && (hovered || !idle) && !print
}

/// Bar opacity matching [`bar_visible`].
pub fn bar_opacity(visible: bool, idle: bool, hovered: bool, print: bool) -> f64 {
    if bar_visible(visible, idle, hovered, print) {
        1.0
    } else {
        0.0
    }
}

/// Resting handle thickness: the configured thumb width, capped
/// so a wide thumb does not cover the content beside it.
pub fn handle_rest_px(thumb_width_px: f64) -> f64 {
    thumb_width_px.min(HANDLE_REST_MAX_PX)
}

/// Handle thickness for the state: full track while the bar is
/// hovered or dragged, the resting cap otherwise.
pub fn handle_perpendicular_px(thumb_width_px: f64, track_px: f64, hovered_or_active: bool) -> f64 {
    if hovered_or_active {
        track_px
    } else {
        handle_rest_px(thumb_width_px)
    }
}

/// Handle length along the axis: the viewport's share of the
/// track, at least the minimum size.
pub fn handle_axis_px(track_axis_px: f64, viewport_fraction: f64) -> f64 {
    (viewport_fraction * track_axis_px).max(HANDLE_MIN_SIZE_PX)
}

/// Handle corner radius: thumb width scaled by UI roundness.
pub fn handle_radius_px(thumb_width_px: f64, roundness: f64) -> f64 {
    thumb_width_px * roundness
}

/// The end inset a bar leaves for the crossing bar: its own size,
/// or zero when cornerless.
pub fn corner_inset_px(cornerless: bool, bar_size_px: f64) -> f64 {
    if cornerless {
        0.0
    } else {
        bar_size_px
    }
}

/// Where the page's vertical bar starts: below the header and a
/// pinned player, whichever reaches further.
pub fn page_block_start_px(header_block_end_px: f64, pinned_player_block_end_px: f64) -> f64 {
    header_block_end_px.max(pinned_player_block_end_px)
}

/// The page vertical bar's block insets (start, end): the footer
/// plus the corner room, unless cornerless.
pub fn page_vertical_insets_px(
    header_block_end_px: f64,
    pinned_player_block_end_px: f64,
    footer_block_px: f64,
    bar_size_px: f64,
    cornerless: bool,
) -> (f64, f64) {
    (
        page_block_start_px(header_block_end_px, pinned_player_block_end_px),
        footer_block_px + corner_inset_px(cornerless, bar_size_px),
    )
}

/// Track hit area reach past the bar on each side: across the
/// perpendicular padding.
pub fn track_hit_inset_px() -> f64 {
    -PADDING_PERPENDICULAR_PX
}

/// Handle hit area insets (toward content, toward edge): a little
/// further toward the content than the track's.
pub fn handle_hit_insets_px() -> (f64, f64) {
    (
        -(PADDING_PERPENDICULAR_PX + HANDLE_INTERACTIVE_OFFSET_PX),
        -PADDING_PERPENDICULAR_PX,
    )
}

/// Whether the track or handle takes pointer events: only when
/// marked interactive, and never while unusable.
pub fn pointer_events(interactive: bool, unusable: bool) -> bool {
    interactive && !unusable
}

/// Handle background token: pressed wins over hovered.
pub fn handle_bg_token(hovered: bool, active: bool) -> &'static str {
    if active {
        "--os-handle-bg-active"
    } else if hovered {
        "--os-handle-bg-hover"
    } else {
        "--os-handle-bg"
    }
}

/// Whether the bar animates: the transitionless class and the
/// unusable handle both turn transitions off with `!important`.
pub fn transition(transitionless: bool, unusable_handle: bool) -> bool {
    !transitionless && !unusable_handle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_idle_hover_and_print() {
        assert!(bar_visible(true, false, false, false));
        assert!(!bar_visible(false, false, false, false));
        assert!(!bar_visible(true, true, false, false));
        assert!(bar_visible(true, true, true, false));
        assert!(!bar_visible(true, false, true, true));
        assert_eq!(bar_opacity(true, true, true, false), 1.0);
        assert_eq!(bar_opacity(true, true, false, false), 0.0);
    }

    #[test]
    fn handle_sizes() {
        assert_eq!(handle_rest_px(10.0), 6.0);
        assert_eq!(handle_rest_px(4.0), 4.0);
        assert_eq!(handle_perpendicular_px(10.0, 14.0, false), 6.0);
        assert_eq!(handle_perpendicular_px(10.0, 14.0, true), 14.0);
        assert_eq!(handle_axis_px(400.0, 0.25), 100.0);
        assert_eq!(handle_axis_px(400.0, 0.01), 33.0);
        assert_eq!(handle_radius_px(10.0, 0.5), 5.0);
    }

    #[test]
    fn corners_and_page_insets() {
        assert_eq!(corner_inset_px(false, 14.0), 14.0);
        assert_eq!(corner_inset_px(true, 14.0), 0.0);
        assert_eq!(page_block_start_px(56.0, 200.0), 200.0);
        assert_eq!(page_block_start_px(56.0, 0.0), 56.0);
        assert_eq!(
            page_vertical_insets_px(56.0, 0.0, 48.0, 14.0, false),
            (56.0, 62.0)
        );
        assert_eq!(
            page_vertical_insets_px(56.0, 0.0, 48.0, 14.0, true),
            (56.0, 48.0)
        );
    }

    #[test]
    fn hit_areas_pointer_and_colors() {
        assert_eq!(track_hit_inset_px(), -2.0);
        assert_eq!(handle_hit_insets_px(), (-6.0, -2.0));
        assert!(pointer_events(true, false));
        assert!(!pointer_events(true, true));
        assert!(!pointer_events(false, false));
        assert_eq!(handle_bg_token(true, true), "--os-handle-bg-active");
        assert_eq!(handle_bg_token(true, false), "--os-handle-bg-hover");
        assert_eq!(handle_bg_token(false, false), "--os-handle-bg");
        assert!(transition(false, false));
        assert!(!transition(true, false));
        assert!(!transition(false, true));
    }
}
