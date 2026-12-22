//! The stylesheet geometry of `SideNav.css`
//! (`src/renderer/components/SideNav/SideNav.css`), the desktop
//! navigation rail and its mobile bottom bar form.
//!
//! Caller boundary: Vue rendering, navigation and pin data, scroll
//! hide-on-scroll state, and theme custom properties
//! (`--desktop-nav-rail-width`, `--top-nav-sticky-offset`,
//! `--connection-status-space`, `--side-nav-color`,
//! `--side-nav-hover-color`, `--side-nav-active-color`,
//! `--primary-color`, `--primary-shadow-color`,
//! `--mobile-nav-height`, `--mobile-nav-content-height`,
//! `--mobile-nav-float-gap`, `--safe-area-inset-*`,
//! `--shape-corner-small`, `--ui-roundness`, `--content-filter`,
//! `--motion-*`) stay with the caller. No JavaScript unit test
//! covers this stylesheet, so the tests follow its rules. Preserved
//! quirks: hidden labels only shrink the rail above 680px, the
//! mobile bar hides by translating its full height (plus 24px when
//! floating), and the small-mobile settings entry flips at 400px.

pub const TOP_NAV_OFFSET_DEFAULT_PX: f64 = 60.0;
pub const CONNECTION_SPACE_DEFAULT_PX: f64 = 0.0;
pub const Z_INDEX: i32 = 3;
pub const MOBILE_Z_INDEX: i32 = 4;
pub const TOP_OPTION_MARGIN_BLOCK_START_PX: f64 = 10.0;
pub const OPTION_PADDING_PX: f64 = 5.0;
pub const OPTION_MIN_BLOCK_PX: f64 = 35.0;
pub const FOCUS_Z_INDEX: i32 = 2;
pub const USER_CHECK_SHIFT_EM: f64 = 0.15;
pub const LABEL_FONT_PX: f64 = 11.0;
pub const CHANNEL_LABEL_FONT_PX: f64 = 12.0;
pub const CHANNEL_LABEL_MARGIN_PX: f64 = 40.0;
pub const THUMBNAIL_SIZE_PX: f64 = 35.0;
pub const THUMBNAIL_MARGIN_BLOCK_EM: f64 = 0.3;
pub const SENTINEL_BLOCK_PX: f64 = 1.0;
pub const RULE_INLINE_SHARE: f64 = 0.90;
pub const RULE_BLOCK_PX: f64 = 1.0;
pub const REFRESH_ICON_INSET_PX: f64 = 20.0;
pub const HIDDEN_LABELS_INLINE_PX: f64 = 50.0;
pub const EXPAND_ICON_BLOCK_EM: f64 = 1.3;
pub const MOBILE_VIEWPORT_MAX_PX: f64 = 680.0;
pub const SMALL_MOBILE_VIEWPORT_MAX_PX: f64 = 400.0;
pub const MOBILE_GAP_PX: f64 = 4.0;
pub const MOBILE_PADDING_INLINE_PX: f64 = 4.0;
pub const FLOATING_MIN_PADDING_INLINE_PX: f64 = 12.0;
pub const FLOATING_HIDDEN_EXTRA_PX: f64 = 24.0;
pub const FLOATING_INNER_PADDING_INLINE_PX: f64 = 8.0;
pub const FLOATING_MINI_BAR_MIN_INLINE_PX: f64 = 320.0;
pub const MOBILE_OPTION_INLINE_PX: f64 = 70.0;
pub const MOBILE_OPTION_BLOCK_PX: f64 = 40.0;
pub const MOBILE_OPTION_PADDING_BLOCK_PX: f64 = 10.0;
pub const MOBILE_TOP_OPTION_PADDING_INLINE_PX: f64 = 10.0;
pub const THUMBNAIL_BLUR_PX: f64 = 5.0;

pub fn mobile(viewport_px: f64) -> bool {
    viewport_px <= MOBILE_VIEWPORT_MAX_PX
}

/// Desktop rail block size: `100dvb` minus the top nav offset and
/// the connection status space, never below zero.
pub fn rail_block_px(viewport_block_px: f64, top_offset_px: f64, connection_space_px: f64) -> f64 {
    (viewport_block_px - top_offset_px - connection_space_px).max(0.0)
}

/// Rail inline size: the rail width token, or 50px with hidden
/// labels, but only above 680px; on mobile the bar is full width.
pub fn rail_inline_px(viewport_px: f64, rail_width_px: f64, hidden_labels: bool) -> Option<f64> {
    if mobile(viewport_px) {
        None
    } else if hidden_labels {
        Some(HIDDEN_LABELS_INLINE_PX)
    } else {
        Some(rail_width_px)
    }
}

/// Whether nav labels show: hidden only in hidden-labels mode above
/// 680px, or in compact-labels mode on mobile.
pub fn label_display(viewport_px: f64, hidden_labels: bool, compact_labels: bool) -> &'static str {
    let hidden = (!mobile(viewport_px) && hidden_labels) || (mobile(viewport_px) && compact_labels);
    if hidden {
        "none"
    } else {
        "block"
    }
}

/// The more option and refresh icon swap between layouts: the more
/// option shows only on mobile; the refresh icon is hidden on
/// mobile (and `display: none` by default on desktop too, shown by
/// the caller when refreshing).
pub fn more_option_display(viewport_px: f64) -> &'static str {
    if mobile(viewport_px) {
        "block"
    } else {
        "none"
    }
}

/// Small-mobile-only hidden entry (settings): hidden at or below
/// 400px, shown above it.
pub fn small_mobile_only_hidden_display(viewport_px: f64) -> &'static str {
    if viewport_px <= SMALL_MOBILE_VIEWPORT_MAX_PX {
        "none"
    } else {
        "block"
    }
}

/// Channel label inline margin: 40px on the start side, mirrored
/// in RTL (the stylesheet uses physical margins here).
pub fn channel_label_margins_px(rtl: bool) -> (f64, f64) {
    if rtl {
        (0.0, CHANNEL_LABEL_MARGIN_PX)
    } else {
        (CHANNEL_LABEL_MARGIN_PX, 0.0)
    }
}

/// Rule (`hr`) inline size: 90% of the rail.
pub fn rule_inline_px(rail_inline_px: f64) -> f64 {
    rail_inline_px * RULE_INLINE_SHARE
}

/// Mobile bar hide translation, as a share of its own height plus
/// extra pixels: 100% normally, 100% + 24px when floating so its
/// shadow leaves too. No hide while focus is inside.
pub fn hidden_translate(floating: bool, focus_visible: bool) -> Option<(f64, f64)> {
    if focus_visible {
        None
    } else if floating {
        Some((1.0, FLOATING_HIDDEN_EXTRA_PX))
    } else {
        Some((1.0, 0.0))
    }
}

/// Floating bar inline padding on one side:
/// `max(12px, safe-area inset)`.
pub fn floating_padding_inline_px(safe_area_inset_px: f64) -> f64 {
    FLOATING_MIN_PADDING_INLINE_PX.max(safe_area_inset_px)
}

/// Floating pill corner radius: half the content height scaled by
/// roundness.
pub fn floating_pill_radius_px(content_height_px: f64, ui_roundness: f64) -> f64 {
    content_height_px / 2.0 * ui_roundness
}

/// Floating pill minimum inline size while the mini bar is up:
/// `min(100%, 320px)` of its container.
pub fn floating_mini_bar_min_inline_px(container_px: f64) -> f64 {
    FLOATING_MINI_BAR_MIN_INLINE_PX.min(container_px)
}

/// Thumbnail corner: round for channels, small token for playlists.
pub fn thumbnail_radius_token(playlist: bool) -> Option<&'static str> {
    playlist.then_some("--shape-corner-small")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_block_subtracts_offsets() {
        assert_eq!(rail_block_px(800.0, 60.0, 0.0), 740.0);
        assert_eq!(rail_block_px(800.0, 60.0, 24.0), 716.0);
        assert_eq!(rail_block_px(50.0, 60.0, 0.0), 0.0);
    }

    #[test]
    fn hidden_labels_only_shrink_desktop_rail() {
        assert_eq!(rail_inline_px(1024.0, 72.0, false), Some(72.0));
        assert_eq!(rail_inline_px(1024.0, 72.0, true), Some(50.0));
        assert_eq!(rail_inline_px(680.0, 72.0, true), None);
        assert_eq!(label_display(1024.0, true, false), "none");
        assert_eq!(label_display(680.0, true, false), "block");
        assert_eq!(label_display(680.0, false, true), "none");
        assert_eq!(label_display(1024.0, false, true), "block");
    }

    #[test]
    fn mobile_and_small_mobile_entries() {
        assert_eq!(more_option_display(680.0), "block");
        assert_eq!(more_option_display(681.0), "none");
        assert_eq!(small_mobile_only_hidden_display(400.0), "none");
        assert_eq!(small_mobile_only_hidden_display(401.0), "block");
    }

    #[test]
    fn channel_label_margin_mirrors_in_rtl() {
        assert_eq!(channel_label_margins_px(false), (40.0, 0.0));
        assert_eq!(channel_label_margins_px(true), (0.0, 40.0));
        assert_eq!(rule_inline_px(72.0), 64.8);
    }

    #[test]
    fn hidden_bar_translation_and_focus() {
        assert_eq!(hidden_translate(false, false), Some((1.0, 0.0)));
        assert_eq!(hidden_translate(true, false), Some((1.0, 24.0)));
        assert_eq!(hidden_translate(true, true), None);
        assert_eq!(hidden_translate(false, true), None);
    }

    #[test]
    fn floating_pill_geometry() {
        assert_eq!(floating_padding_inline_px(0.0), 12.0);
        assert_eq!(floating_padding_inline_px(20.0), 20.0);
        assert_eq!(floating_pill_radius_px(56.0, 1.0), 28.0);
        assert_eq!(floating_pill_radius_px(56.0, 0.5), 14.0);
        assert_eq!(floating_mini_bar_min_inline_px(400.0), 320.0);
        assert_eq!(floating_mini_bar_min_inline_px(300.0), 300.0);
        assert_eq!(thumbnail_radius_token(true), Some("--shape-corner-small"));
        assert_eq!(thumbnail_radius_token(false), None);
    }
}
