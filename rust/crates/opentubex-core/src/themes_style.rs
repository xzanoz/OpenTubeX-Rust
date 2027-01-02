//! Port of `src/renderer/themes.css` (the global theme stylesheet).
//!
//! Caller boundary: the caller owns the actual CSS cascade, theme
//! class application, and every per-theme color value (the file
//! defines dozens of base and main-color themes); this module
//! captures the shared geometry, motion, registered-property, and
//! classification rules that sit above those palettes.

/// Body font size; the Font Size setting scales form controls
/// from it through `--font-scale`.
pub const BODY_FONT_PX: f64 = 16.0;
/// Default `--ui-roundness`, `--font-scale`, `--ui-density`, and
/// `--oklch-l` (older Android WebViews set the last to 100).
pub const DEFAULT_UI_ROUNDNESS: f64 = 1.0;
pub const DEFAULT_FONT_SCALE: f64 = 1.0;
pub const DEFAULT_UI_DENSITY: f64 = 1.0;
pub const DEFAULT_OKLCH_L: f64 = 1.0;
pub const LEGACY_WEBVIEW_OKLCH_L: f64 = 100.0;

/// Material 3 corner scale at roundness 1, in CSS pixels:
/// extra-small, small, medium, large, large-increased,
/// extra-large, and the full (pill) corner.
pub const SHAPE_CORNER_EXTRA_SMALL_PX: f64 = 4.0;
pub const SHAPE_CORNER_SMALL_PX: f64 = 8.0;
pub const SHAPE_CORNER_MEDIUM_PX: f64 = 12.0;
pub const SHAPE_CORNER_LARGE_PX: f64 = 16.0;
pub const SHAPE_CORNER_LARGE_INCREASED_PX: f64 = 20.0;
pub const SHAPE_CORNER_EXTRA_LARGE_PX: f64 = 28.0;
pub const SHAPE_CORNER_FULL_PX: f64 = 999.0;

/// A corner radius under the UI Roundness setting:
/// `calc(<base>px * var(--ui-roundness))`.
pub fn shape_corner_px(base_px: f64, ui_roundness: f64) -> f64 {
    base_px * ui_roundness
}

/// Motion durations in milliseconds. Spatial springs overshoot
/// and suit position, size, and shape; effects springs do not
/// and suit color and opacity.
pub const MOTION_FAST_SPATIAL_MS: f64 = 350.0;
pub const MOTION_DEFAULT_SPATIAL_MS: f64 = 450.0;
pub const MOTION_SLOW_SPATIAL_MS: f64 = 650.0;
pub const MOTION_FAST_EFFECTS_MS: f64 = 150.0;
pub const MOTION_DEFAULT_EFFECTS_MS: f64 = 250.0;
pub const MOTION_SLOW_EFFECTS_MS: f64 = 350.0;

/// Modal backdrop blur radius.
pub const MODAL_BACKDROP_BLUR_PX: f64 = 2.0;

/// Focus border width. Chromium truncates zoomed border widths
/// to whole device pixels, so below 100% UI scale the 2px border
/// grows to 3px, and below 0.67dppx to 4px, to stay visibly
/// thicker than the 1px rest state.
pub fn focus_border_width_px(resolution_dppx: f64) -> f64 {
    if resolution_dppx < 0.67 {
        4.0
    } else if resolution_dppx < 1.0 {
        3.0
    } else {
        2.0
    }
}

/// Form-control height at font scale 1; controls grow with the
/// Font Size setting so their text keeps fitting. Registered
/// with `@property` (syntax `<length>`, inherits) so code that
/// reads it gets a plain length.
pub const FORM_CONTROL_HEIGHT_PX: f64 = 45.0;
/// Value padding and label offset, scaled by `--font-scale`.
pub const FORM_CONTROL_VALUE_PADDING_BLOCK_PX: f64 = 18.0;
pub const FORM_CONTROL_VALUE_PADDING_INLINE_PX: f64 = 4.0;
pub const FORM_CONTROL_LABEL_TOP_PX: f64 = 4.0;

/// Switch geometry on desktop; the Capacitor tab shell inherits
/// native touch sizing instead (see below).
pub const SWITCH_TRACK_WIDTH_PX: f64 = 40.0;
pub const SWITCH_TRACK_HEIGHT_PX: f64 = 24.0;
pub const SWITCH_THUMB_INSET_PX: f64 = 3.0;
pub const SWITCH_TOUCH_HEIGHT_PX: f64 = 36.0;

/// Unchecked thumb size: track height minus the inset twice.
pub fn switch_unchecked_thumb_px(track_height_px: f64, thumb_inset_px: f64) -> f64 {
    track_height_px - 2.0 * thumb_inset_px
}

/// Capacitor (`:root.appCapacitorTabs`) form controls: taller,
/// and never below the phone touch target (48px by default).
pub const CAPACITOR_FORM_CONTROL_HEIGHT_PX: f64 = 56.0;
pub const CAPACITOR_FORM_CONTROL_VALUE_PADDING_BLOCK_PX: f64 = 24.0;
pub const CAPACITOR_FORM_CONTROL_VALUE_PADDING_INLINE_PX: f64 = 8.0;
pub const CAPACITOR_FORM_CONTROL_LABEL_TOP_PX: f64 = 8.0;
pub const CAPACITOR_SWITCH_TRACK_WIDTH_PX: f64 = 52.0;
pub const CAPACITOR_SWITCH_TRACK_HEIGHT_PX: f64 = 32.0;
pub const CAPACITOR_SWITCH_THUMB_INSET_PX: f64 = 4.0;
pub const CAPACITOR_SWITCH_UNCHECKED_THUMB_PX: f64 = 24.0;
pub const DEFAULT_PHONE_TOUCH_TARGET_PX: f64 = 48.0;

/// Capacitor form-control height:
/// `max(calc(56px * var(--font-scale)), var(--phone-touch-target, 48px))`.
pub fn capacitor_form_control_height_px(font_scale: f64, phone_touch_target_px: f64) -> f64 {
    (CAPACITOR_FORM_CONTROL_HEIGHT_PX * font_scale).max(phone_touch_target_px)
}

/// Scrollbar thumb width; the track is 4px wider, and both sit
/// on the root so page scroll-padding can reserve tab-bar height.
pub const SCROLLBAR_THUMB_WIDTH_PX: f64 = 6.0;
pub fn scrollbar_track_width_px() -> f64 {
    SCROLLBAR_THUMB_WIDTH_PX + 4.0
}

/// Accent opacity steps (`--accent-color-opacity1` through 4).
pub const ACCENT_OPACITY_STEPS: [f64; 4] = [0.04, 0.12, 0.16, 0.24];
/// Divider color: the border color mixed 45% toward transparent.
pub const DIVIDER_BORDER_MIX: f64 = 0.45;
/// Inactive tabs lift 8% toward the primary text color from the
/// tab bar; the tab bar itself sits 0.03 lightness below the
/// side navigation.
pub const INACTIVE_TAB_TEXT_MIX: f64 = 0.08;
pub const TAB_BAR_LIGHTNESS_STEP: f64 = 0.03;
/// Watched-thumbnail overlay and thumbnail badge background
/// opacities.
pub const WATCHED_THUMBNAIL_OVERLAY_OPACITY: f64 = 0.70;
pub const THUMBNAIL_BADGE_BG_MIX: f64 = 0.85;
/// Tint lightness shared by primary, accent, and destructive
/// tints, and the selected-container mixes built on them.
pub const TINT_LIGHTNESS: f64 = 0.6;
pub const SELECTED_CONTAINER_TINT_MIX: f64 = 0.24;
pub const SELECTED_CONTAINER_HOVER_TINT_MIX: f64 = 0.20;
/// Settings window background: 5% primary text over the card.
pub const SETTINGS_WINDOW_TEXT_MIX: f64 = 0.05;

/// Default destructive palette, before themes override it.
pub const RED_500: &str = "#f44336";
pub const DESTRUCTIVE_COLOR: &str = "#f44336";
pub const DESTRUCTIVE_HOVER_COLOR: &str = "#d32f2f";
pub const DESTRUCTIVE_ACTIVE_COLOR: &str = "#c62828";
pub const MEMBERS_ONLY_COLOR: &str = "#1b7331";
/// Favorite-icon filter chain.
pub const FAVORITE_ICON_FILTER: &str =
    "grayscale(1) sepia(1) saturate(2.2) hue-rotate(68deg) brightness(0.9)";

/// Perceived-brightness weights of the fill-text channel rule:
/// white on medium/dark fills, black on light ones, switching
/// at 127.5 (matching `calculateColorLuminance`).
pub const FILL_TEXT_RED_WEIGHT: f64 = 0.299;
pub const FILL_TEXT_GREEN_WEIGHT: f64 = 0.587;
pub const FILL_TEXT_BLUE_WEIGHT: f64 = 0.114;
pub const FILL_TEXT_BRIGHTNESS_THRESHOLD: f64 = 127.5;

/// The fill-text channel for an 8-bit fill color: 255 (white
/// text) at or below the threshold, 0 (black text) above it.
/// The stylesheet's steep clamp makes the transition one
/// millionth of a brightness unit wide.
pub fn fill_text_channel(red: f64, green: f64, blue: f64) -> f64 {
    let brightness =
        red * FILL_TEXT_RED_WEIGHT + green * FILL_TEXT_GREEN_WEIGHT + blue * FILL_TEXT_BLUE_WEIGHT;
    if brightness <= FILL_TEXT_BRIGHTNESS_THRESHOLD {
        255.0
    } else {
        0.0
    }
}

/// `@property` registrations that inherit: the form-control
/// height, the player controls' fade, and the seek filmstrip's
/// precise-seeking progress. Everything else registers
/// non-inherited so writing it restyles only its own element,
/// not every descendant.
pub const INHERITED_REGISTERED_PROPERTIES: [&str; 3] = [
    "--form-control-height",
    "--ft-controls-fade",
    "--ft-seek-precise-progress",
];

/// Initial values of the typed inherited properties.
pub const FT_CONTROLS_FADE_INITIAL: f64 = 1.0;
pub const FT_SEEK_PRECISE_PROGRESS_INITIAL: f64 = 0.0;

/// Whether a registered custom property inherits. Unknown names
/// are not registered by this stylesheet at all.
pub fn registered_property_inherits(name: &str) -> Option<bool> {
    if INHERITED_REGISTERED_PROPERTIES.contains(&name) {
        return Some(true);
    }
    NON_INHERITED_REGISTERED_PROPERTIES
        .contains(&name)
        .then_some(false)
}

/// `@property` registrations with `inherits: false`: grid,
/// panel, anchor, gesture, and page-root properties written
/// per frame or per resize, read only by their own element.
pub const NON_INHERITED_REGISTERED_PROPERTIES: [&str; 27] = [
    "--thumbnail-grid-size",
    "--thumbnail-grid-stretch",
    "--shorts-thumbnail-grid-min-size",
    "--panel-field-height",
    "--panel-resize-size",
    "--ambient-card-opacity",
    "--anchor-gap",
    "--anchor-bottom-margin",
    "--anchor-shift-y",
    "--anchor-min-left",
    "--anchor-max-left",
    "--anchor-min-top",
    "--anchor-max-top",
    "--retained-page-top",
    "--organizer-swipe-field-size",
    "--organizer-swipe-field-position",
    "--settings-back-reveal-top",
    "--settings-back-reveal-inline",
    "--bottom-sheet-scroll-action",
    "--mobile-mini-dismiss-offset",
    "--mobile-mini-dismiss-duration",
    "--mobile-mini-skip-offset",
    "--mobile-mini-skip-duration",
    "--live-chat-top-fade",
    "--tab-swipe-transform",
    "--tab-swipe-opacity",
    "--browsing-page-width",
];

/// Base theme classes the stylesheet paints as dark (the
/// `system` and `custom` themes join through attribute
/// selectors, not this list).
pub const DARK_BASE_THEMES: [&str; 24] = [
    "dark",
    "openTubeXDark",
    "black",
    "dracula",
    "catppuccinMocha",
    "nordic",
    "solarizedDark",
    "gruvboxDark",
    "catppuccinFrappe",
    "everforestDarkHard",
    "everforestDarkMedium",
    "everforestDarkLow",
    "tokyoNightNight",
    "tokyoNightStorm",
    "tokyoNightMoon",
    "rosePine",
    "rosePineMoon",
    "kanagawaWave",
    "kanagawaDragon",
    "ayuDark",
    "ayuMirage",
    "oneDark",
    "carbonfox",
    "catppuccinMacchiato",
];

/// Base theme classes painted as light in the shared light
/// block (plain `light` and the system/custom variants have
/// their own rules).
pub const LIGHT_BASE_THEMES: [&str; 7] = [
    "pastelPink",
    "everforestLightHard",
    "everforestLightMedium",
    "everforestLightLow",
    "gruvboxLight",
    "solarizedLight",
    "catppuccinLatte",
];

/// Whether a base theme class is one of the dark themes.
pub fn is_dark_base_theme(class: &str) -> bool {
    DARK_BASE_THEMES.contains(&class)
}

/// Whether a base theme class is one of the shared light themes.
pub fn is_light_base_theme(class: &str) -> bool {
    LIGHT_BASE_THEMES.contains(&class)
}

/// Grayscale (digital wellbeing) filter, applied to the root
/// and, separately, to top-layer elements and popovers.
pub const GRAYSCALE_FILTER: &str = "grayscale(1)";

/// Content-only grayscale keeps interface colors: user-picked
/// images (profile pictures, custom icons, app icon presets)
/// and tab previews stay unfiltered.
pub const GRAYSCALE_CONTENT_EXEMPT_SELECTORS: [&str; 4] = [
    ".ft-custom-icon",
    ".appIconPreset",
    ".profileIconImage",
    ".cropCanvas",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_scale_with_roundness() {
        assert_eq!(shape_corner_px(SHAPE_CORNER_SMALL_PX, 1.0), 8.0);
        assert_eq!(shape_corner_px(SHAPE_CORNER_LARGE_PX, 0.5), 8.0);
        assert_eq!(shape_corner_px(SHAPE_CORNER_FULL_PX, 0.0), 0.0);
        let scale = std::hint::black_box([
            SHAPE_CORNER_EXTRA_SMALL_PX,
            SHAPE_CORNER_SMALL_PX,
            SHAPE_CORNER_MEDIUM_PX,
            SHAPE_CORNER_LARGE_PX,
            SHAPE_CORNER_LARGE_INCREASED_PX,
            SHAPE_CORNER_EXTRA_LARGE_PX,
            SHAPE_CORNER_FULL_PX,
        ]);
        assert!(scale.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn focus_border_grows_below_full_resolution() {
        assert_eq!(focus_border_width_px(2.0), 2.0);
        assert_eq!(focus_border_width_px(1.0), 2.0);
        assert_eq!(focus_border_width_px(0.99), 3.0);
        assert_eq!(focus_border_width_px(0.67), 3.0);
        assert_eq!(focus_border_width_px(0.5), 4.0);
    }

    #[test]
    fn switch_thumb_and_capacitor_height() {
        assert_eq!(
            switch_unchecked_thumb_px(SWITCH_TRACK_HEIGHT_PX, SWITCH_THUMB_INSET_PX),
            18.0
        );
        assert_eq!(
            switch_unchecked_thumb_px(
                CAPACITOR_SWITCH_TRACK_HEIGHT_PX,
                CAPACITOR_SWITCH_THUMB_INSET_PX
            ),
            CAPACITOR_SWITCH_UNCHECKED_THUMB_PX
        );
        // The touch target floors the height at small font scales.
        assert_eq!(
            capacitor_form_control_height_px(0.5, DEFAULT_PHONE_TOUCH_TARGET_PX),
            48.0
        );
        assert_eq!(
            capacitor_form_control_height_px(1.0, DEFAULT_PHONE_TOUCH_TARGET_PX),
            56.0
        );
        assert_eq!(scrollbar_track_width_px(), 10.0);
    }

    #[test]
    fn fill_text_switches_at_the_threshold() {
        assert_eq!(fill_text_channel(0.0, 0.0, 0.0), 255.0);
        assert_eq!(fill_text_channel(255.0, 255.0, 255.0), 0.0);
        // Pure green is bright (0.587 weight); pure blue is not.
        assert_eq!(fill_text_channel(0.0, 255.0, 0.0), 0.0);
        assert_eq!(fill_text_channel(0.0, 0.0, 255.0), 255.0);
    }

    #[test]
    fn registered_properties_inherit_only_where_typed() {
        assert_eq!(
            registered_property_inherits("--form-control-height"),
            Some(true)
        );
        assert_eq!(
            registered_property_inherits("--ft-controls-fade"),
            Some(true)
        );
        assert_eq!(registered_property_inherits("--anchor-gap"), Some(false));
        assert_eq!(
            registered_property_inherits("--thumbnail-grid-size"),
            Some(false)
        );
        assert_eq!(registered_property_inherits("--primary-color"), None);
    }

    #[test]
    fn base_themes_classify_dark_and_light() {
        assert!(is_dark_base_theme("openTubeXDark"));
        assert!(is_dark_base_theme("catppuccinMocha"));
        assert!(!is_dark_base_theme("catppuccinLatte"));
        assert!(is_light_base_theme("catppuccinLatte"));
        assert!(is_light_base_theme("pastelPink"));
        assert!(!is_dark_base_theme("hotPink"));
        assert!(!is_light_base_theme("hotPink"));
        // No class is both.
        assert!(DARK_BASE_THEMES
            .iter()
            .all(|theme| !LIGHT_BASE_THEMES.contains(theme)));
    }

    #[test]
    fn motion_and_opacity_steps_are_ordered() {
        let spatial = std::hint::black_box([
            MOTION_FAST_SPATIAL_MS,
            MOTION_DEFAULT_SPATIAL_MS,
            MOTION_SLOW_SPATIAL_MS,
        ]);
        assert!(spatial.windows(2).all(|pair| pair[0] < pair[1]));
        let effects = std::hint::black_box([
            MOTION_FAST_EFFECTS_MS,
            MOTION_DEFAULT_EFFECTS_MS,
            MOTION_SLOW_EFFECTS_MS,
        ]);
        assert!(effects.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(ACCENT_OPACITY_STEPS
            .windows(2)
            .all(|pair| pair[0] < pair[1]));
    }
}
