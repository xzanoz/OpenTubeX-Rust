//! The stylesheet geometry of `videoLayout.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/videoLayout.css`):
//! how the player makes room for a docked side panel in
//! fullscreen or full window, the mobile mini bar thumbnail, and
//! the landscape Shorts controls.
//!
//! Caller boundary: Vue rendering, the class and attribute state
//! (`presentationModeChanging`, `fullscreenDockLayoutOpen`,
//! `data-mobile-mini-morph`, and the rest), Shaka's own elements,
//! and the custom properties (`--side-panel-width`,
//! `--video-rotation`, `--ui-roundness`, the `--mobile-mini-*`
//! geometry, `--safe-area-inset-top`) stay with the caller. There
//! is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the value popup
//! centers on the pushed video, so RTL moves it the other way;
//! the mini bar thumbnail drops zoom but keeps rotation, scaled
//! by 9/16 on a quarter turn so the 16:9 box fits itself; and
//! the landscape container queries use strict `<` widths while
//! the media queries use `<=` heights.

/// Player transform transition in fullscreen or full window:
/// `transform 200ms ease-out`. Only the video image and the panel
/// slide animate; a dock push reflows once.
pub const PLAYER_TRANSFORM_MS: u32 = 200;
/// Shorts top controls fade in fullscreen or full window, with a
/// matching delayed `visibility` flip.
pub const SHORTS_CONTROLS_FADE_MS: u32 = 600;
/// Caption container `bottom` transition, in seconds:
/// `cubic-bezier(0.4, 0, 0.6, 1) 0.1s`.
pub const CAPTION_BOTTOM_TRANSITION_S: f64 = 0.1;
/// Clearance kept around the value change popup:
/// `max-width: calc(100% - var(--side-panel-width) - 32px)`.
pub const VALUE_POPUP_CLEARANCE_PX: f64 = 32.0;
/// Stacking order of the morphing mobile mini player.
pub const MINI_MORPH_Z_INDEX: i32 = 150;
/// Default media scale while morphing: `var(--mobile-mini-media-scale, 1)`.
pub const MINI_MORPH_DEFAULT_SCALE: f64 = 1.0;
/// Scale that fits a quarter-turned 16:9 thumbnail into itself.
pub const QUARTER_TURN_SCALE: f64 = 9.0 / 16.0;
/// Landscape Shorts rules apply at this height and below.
pub const LANDSCAPE_MAX_HEIGHT_PX: f64 = 600.0;
/// Below this container width the captions control is hidden.
pub const CAPTIONS_HIDDEN_BELOW_PX: f64 = 180.0;
/// Below this container width the Shorts controls stack.
pub const CONTROLS_STACK_BELOW_PX: f64 = 100.0;
/// Landscape Shorts control size, padding, and group gap.
pub const LANDSCAPE_CONTROL_PX: f64 = 42.0;
pub const LANDSCAPE_CONTROLS_PADDING_PX: f64 = 4.0;
pub const LANDSCAPE_GROUP_GAP_PX: f64 = 2.0;
/// Phone width at and below which a dock drops the Shorts
/// metadata column.
pub const PHONE_DOCK_MAX_WIDTH_PX: f64 = 680.0;
/// Extra top padding over the safe-area inset for Shorts
/// fullscreen controls on Capacitor.
pub const SHORTS_SAFE_AREA_EXTRA_PX: f64 = 16.0;

/// The dock-open classes that, on a phone, leave no room for a
/// separate Shorts metadata column.
pub const DOCK_OPEN_CLASSES: [&str; 10] = [
    "fullscreenDockLayoutOpen",
    "fullscreenMetadataOpen",
    "fullscreenTranscriptOpen",
    "fullscreenSponsorBlockOpen",
    "fullscreenLiveChatOpen",
    "fullscreenCommentsOpen",
    "fullscreenPlaylistOpen",
    "fullscreenQueueOpen",
    "fullscreenRecommendationsOpen",
    "chaptersOverlayOpen",
];

/// Whether the player is in a presentation mode (fullscreen or
/// full window) with a dock pushing it aside: the only state in
/// which the video, controls, and overlays shrink by the side
/// panel width instead of being covered by it.
pub fn dock_push_active(presentation: bool, dock_layout_open: bool) -> bool {
    presentation && dock_layout_open
}

/// Inline size of the pushed player and controls:
/// `calc(100% - var(--side-panel-width))` while a dock pushes,
/// unset otherwise.
pub fn pushed_inline_px(
    container_inline_px: f64,
    side_panel_px: f64,
    presentation: bool,
    dock_layout_open: bool,
) -> Option<f64> {
    dock_push_active(presentation, dock_layout_open).then_some(container_inline_px - side_panel_px)
}

/// Inline-end inset of the overlays that keep `inline-size: auto`
/// (spinner, posters, annotations, captions): the side panel
/// width while a dock pushes, unset otherwise.
pub fn overlay_inset_inline_end_px(
    side_panel_px: f64,
    presentation: bool,
    dock_layout_open: bool,
) -> Option<f64> {
    dock_push_active(presentation, dock_layout_open).then_some(side_panel_px)
}

/// The value change popup's `left`, centered on the pushed
/// video: half the container minus half the panel in LTR, plus
/// half the panel in RTL, where the panel sits on the other side.
pub fn value_popup_left_px(container_inline_px: f64, side_panel_px: f64, rtl: bool) -> f64 {
    let half_panel = side_panel_px / 2.0;
    if rtl {
        container_inline_px / 2.0 + half_panel
    } else {
        container_inline_px / 2.0 - half_panel
    }
}

/// The value change popup's `max-width` while a dock pushes.
pub fn value_popup_max_inline_px(container_inline_px: f64, side_panel_px: f64) -> f64 {
    container_inline_px - side_panel_px - VALUE_POPUP_CLEARANCE_PX
}

/// The player transform transition duration, if any. A
/// presentation-mode switch kills it with `!important`, and zoom
/// panning or pinching must track the pointer instead of easing;
/// otherwise it runs only in a presentation mode.
pub fn player_transition_ms(
    presentation: bool,
    presentation_mode_changing: bool,
    zoom_panning: bool,
    zoom_pinching: bool,
) -> Option<u32> {
    if presentation_mode_changing || zoom_panning || zoom_pinching {
        None
    } else {
        presentation.then_some(PLAYER_TRANSFORM_MS)
    }
}

/// Whether the fullscreen swipe layers stay promoted with
/// `will-change: translate, scale`: Capacitor tabs with swipe
/// enabled, never for Shorts, whose swipe is different.
pub fn swipe_layers_promoted(
    capacitor_tabs: bool,
    mobile_fullscreen_swipe_enabled: bool,
    shorts_player: bool,
) -> bool {
    capacitor_tabs && mobile_fullscreen_swipe_enabled && !shorts_player
}

/// The Shorts player's `object-fit`: `cover` filling its box
/// outside a presentation mode, `contain` inside one, and
/// `contain` again for a short landscape Capacitor layout even
/// outside a presentation mode.
pub fn shorts_object_fit(presentation: bool, short_landscape_capacitor: bool) -> &'static str {
    if presentation || short_landscape_capacitor {
        "contain"
    } else {
        "cover"
    }
}

/// The mobile mini bar thumbnail box: inset from the top and
/// left, inline and block size. The single-row bar is smaller
/// and lower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniBarThumbnail {
    pub inset_block_start_px: f64,
    pub inset_inline_start_px: f64,
    pub inline_px: f64,
    pub block_px: f64,
}

pub fn mini_bar_thumbnail(single_row: bool) -> MiniBarThumbnail {
    if single_row {
        MiniBarThumbnail {
            inset_block_start_px: 14.0,
            inset_inline_start_px: 8.0,
            inline_px: 64.0,
            block_px: 36.0,
        }
    } else {
        MiniBarThumbnail {
            inset_block_start_px: 7.5,
            inset_inline_start_px: 10.0,
            inline_px: 80.0,
            block_px: 45.0,
        }
    }
}

/// The mini bar thumbnail's corner radius:
/// `calc(4px * var(--ui-roundness))`.
pub fn mini_bar_radius_px(ui_roundness: f64) -> f64 {
    4.0 * ui_roundness
}

/// The mini bar thumbnail's transform scale: zoom is dropped,
/// rotation is kept by the caller, and a quarter turn scales by
/// 9/16 so the rotated 16:9 box fits the unrotated one.
pub fn mini_bar_scale(quarter_turned: bool) -> f64 {
    if quarter_turned {
        QUARTER_TURN_SCALE
    } else {
        1.0
    }
}

/// Whether the short-landscape Shorts rules apply:
/// `(orientation: landscape) and (height <= 600px)` on Capacitor
/// tabs, outside a presentation mode.
pub fn short_landscape_shorts(
    capacitor_tabs: bool,
    shorts_player: bool,
    presentation: bool,
    landscape: bool,
    height_px: f64,
) -> bool {
    capacitor_tabs
        && shorts_player
        && !presentation
        && landscape
        && height_px <= LANDSCAPE_MAX_HEIGHT_PX
}

/// Whether the captions control is hidden in the landscape
/// Shorts container: strict `< 180px`, so exactly 180px shows it.
pub fn captions_control_hidden(container_inline_px: f64) -> bool {
    container_inline_px < CAPTIONS_HIDDEN_BELOW_PX
}

/// Whether the landscape Shorts controls stack in a column:
/// strict `< 100px`.
pub fn controls_stacked(container_inline_px: f64) -> bool {
    container_inline_px < CONTROLS_STACK_BELOW_PX
}

/// The phone player options panel in short landscape. Beside the
/// player while there is room; under 980px viewport width it
/// centers over the player instead, flipping its translate in
/// RTL.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhoneOptionsPanel {
    pub inline_px: f64,
    pub centered: bool,
    pub translate_x_fraction: f64,
}

pub fn phone_options_panel(
    viewport_inline_px: f64,
    container_inline_px: f64,
    rtl: bool,
) -> PhoneOptionsPanel {
    if viewport_inline_px < 980.0 {
        PhoneOptionsPanel {
            inline_px: 320.0_f64.min(viewport_inline_px - 48.0),
            centered: true,
            translate_x_fraction: if rtl { 0.5 } else { -0.5 },
        }
    } else {
        PhoneOptionsPanel {
            // min(300px, calc(50vw - 50% - 108px))
            inline_px: 300.0_f64.min(viewport_inline_px / 2.0 - container_inline_px / 2.0 - 108.0),
            centered: false,
            translate_x_fraction: 0.0,
        }
    }
}

/// The phone options panel's corner radius:
/// `calc(12px * var(--ui-roundness))`.
pub fn phone_options_radius_px(ui_roundness: f64) -> f64 {
    12.0 * ui_roundness
}

/// Whether the Shorts metadata column is dropped on a phone:
/// the dock already contains the metadata, and reserving another
/// column would squeeze the title into a one-character strip.
pub fn shorts_metadata_dropped(
    capacitor_tabs: bool,
    shorts_player: bool,
    presentation: bool,
    width_px: f64,
    open_classes: &[&str],
) -> bool {
    capacitor_tabs
        && shorts_player
        && presentation
        && width_px <= PHONE_DOCK_MAX_WIDTH_PX
        && open_classes
            .iter()
            .any(|class| DOCK_OPEN_CLASSES.contains(class))
}

/// Top padding of the Shorts fullscreen controls on Capacitor,
/// clearing the system bars Android draws behind.
pub fn shorts_controls_padding_block_start_px(safe_area_inset_top_px: f64) -> f64 {
    safe_area_inset_top_px + SHORTS_SAFE_AREA_EXTRA_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dock_pushes_only_in_a_presentation_mode() {
        assert_eq!(pushed_inline_px(1000.0, 320.0, true, true), Some(680.0));
        assert_eq!(pushed_inline_px(1000.0, 320.0, false, true), None);
        assert_eq!(pushed_inline_px(1000.0, 320.0, true, false), None);
        assert_eq!(overlay_inset_inline_end_px(320.0, true, true), Some(320.0));
        assert_eq!(overlay_inset_inline_end_px(320.0, false, false), None);
    }

    #[test]
    fn the_value_popup_centers_on_the_pushed_video() {
        assert_eq!(value_popup_left_px(1000.0, 320.0, false), 340.0);
        assert_eq!(value_popup_left_px(1000.0, 320.0, true), 660.0);
        assert_eq!(value_popup_max_inline_px(1000.0, 320.0), 648.0);
    }

    #[test]
    fn switching_and_zooming_kill_the_player_transition() {
        assert_eq!(player_transition_ms(true, false, false, false), Some(200));
        assert_eq!(player_transition_ms(false, false, false, false), None);
        assert_eq!(player_transition_ms(true, true, false, false), None);
        assert_eq!(player_transition_ms(true, false, true, false), None);
        assert_eq!(player_transition_ms(true, false, false, true), None);
    }

    #[test]
    fn swipe_layers_stay_promoted_except_for_shorts() {
        assert!(swipe_layers_promoted(true, true, false));
        assert!(!swipe_layers_promoted(true, true, true));
        assert!(!swipe_layers_promoted(true, false, false));
        assert!(!swipe_layers_promoted(false, true, false));
    }

    #[test]
    fn shorts_cover_outside_and_contain_inside_presentation() {
        assert_eq!(shorts_object_fit(false, false), "cover");
        assert_eq!(shorts_object_fit(true, false), "contain");
        assert_eq!(shorts_object_fit(false, true), "contain");
    }

    #[test]
    fn the_mini_bar_thumbnail_shrinks_on_a_single_row() {
        let two_row = mini_bar_thumbnail(false);
        assert_eq!(two_row.inline_px, 80.0);
        assert_eq!(two_row.block_px, 45.0);
        assert_eq!(two_row.inset_block_start_px, 7.5);
        let single = mini_bar_thumbnail(true);
        assert_eq!(single.inline_px, 64.0);
        assert_eq!(single.block_px, 36.0);
        assert_eq!(single.inset_inline_start_px, 8.0);
        assert_eq!(mini_bar_radius_px(1.5), 6.0);
        assert_eq!(mini_bar_scale(true), 9.0 / 16.0);
        assert_eq!(mini_bar_scale(false), 1.0);
    }

    #[test]
    fn landscape_edges_are_inclusive_for_height_strict_for_width() {
        assert!(short_landscape_shorts(true, true, false, true, 600.0));
        assert!(!short_landscape_shorts(true, true, false, true, 601.0));
        assert!(!short_landscape_shorts(true, true, true, true, 500.0));
        assert!(captions_control_hidden(179.0));
        assert!(!captions_control_hidden(180.0));
        assert!(controls_stacked(99.0));
        assert!(!controls_stacked(100.0));
    }

    #[test]
    fn phone_options_sit_beside_then_center_when_narrow() {
        let beside = phone_options_panel(1200.0, 400.0, false);
        assert_eq!(beside.inline_px, 292.0);
        assert!(!beside.centered);
        let capped = phone_options_panel(1600.0, 400.0, false);
        assert_eq!(capped.inline_px, 300.0);
        let centered = phone_options_panel(800.0, 400.0, false);
        assert_eq!(centered.inline_px, 320.0);
        assert!(centered.centered);
        assert_eq!(centered.translate_x_fraction, -0.5);
        assert_eq!(
            phone_options_panel(800.0, 400.0, true).translate_x_fraction,
            0.5
        );
        assert_eq!(phone_options_panel(300.0, 200.0, false).inline_px, 252.0);
        assert_eq!(phone_options_radius_px(0.5), 6.0);
    }

    #[test]
    fn a_phone_dock_drops_the_shorts_metadata_column() {
        assert!(shorts_metadata_dropped(
            true,
            true,
            true,
            680.0,
            &["fullscreenQueueOpen"]
        ));
        assert!(!shorts_metadata_dropped(
            true,
            true,
            true,
            681.0,
            &["fullscreenQueueOpen"]
        ));
        assert!(!shorts_metadata_dropped(true, true, true, 600.0, &[]));
        assert!(!shorts_metadata_dropped(
            true,
            true,
            false,
            600.0,
            &["chaptersOverlayOpen"]
        ));
        assert_eq!(DOCK_OPEN_CLASSES.len(), 10);
        assert_eq!(shorts_controls_padding_block_start_px(24.0), 40.0);
    }
}
