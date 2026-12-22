//! Stylesheet geometry of `src/renderer/startup/splash.css`, the startup splash.
//!
//! Caller boundary: DOM, theme/startup custom properties, cookie clip path,
//! SVG wave markup, hiding the splash, and animation playback stay with the
//! caller. No JS unit test exists; tests follow the stylesheet rules.
//! Quirks: initial palette is kept until saved settings load, indicator rests
//! at translateX(60%) when animations are off, reduced-motion attribute wins
//! over the media query (media only applies when attribute is absent).

pub const Z_INDEX: i64 = 2_147_483_647;
pub const SHAPE_SIZE_PX: f64 = 160.0;
pub const CONTAINER_PRIMARY_MIX: f64 = 0.24;
pub const ON_CONTAINER_PRIMARY_MIX: f64 = 0.40;
pub const LOGO_SHARE: f64 = 0.60;
pub const TURN_DURATION_S: f64 = 12.0;
pub const PROGRESS_GAP_PX: f64 = 28.0;
pub const PROGRESS_BLOCK_PX: f64 = 12.0;
pub const TRACK_INSET_BLOCK_PX: f64 = 4.0;
pub const TRACK_RADIUS_PX: f64 = 2.0;
pub const INDICATOR_SHARE: f64 = 0.45;
pub const INDICATOR_PADDING_INLINE_PX: f64 = 4.0;
pub const INDICATOR_REST_TRANSLATE_PCT: f64 = 60.0;
pub const INDICATOR_FROM_PCT: f64 = -60.0;
pub const INDICATOR_TO_PCT: f64 = 190.0;
pub const INDICATOR_DURATION_S: f64 = 1.8;
pub const WAVE_DURATION_S: f64 = 0.5;
pub const WAVE_TRAVEL_PX: f64 = 24.0;
pub const WAVE_STROKE_PX: f64 = 4.0;

/// Default (dark) or light-scheme palette: (background, foreground, primary).
pub fn default_palette(light_scheme: bool) -> (&'static str, &'static str, &'static str) {
    if light_scheme {
        ("#f6f5f4", "#212121", "#ba0c06")
    } else {
        ("#111", "#eee", "#ff6e5b")
    }
}
pub fn logo_size_px() -> f64 {
    SHAPE_SIZE_PX * LOGO_SHARE
}
/// Progress top offset from viewport center: half shape plus gap.
pub fn progress_offset_from_center_px() -> f64 {
    SHAPE_SIZE_PX / 2.0 + PROGRESS_GAP_PX
}
pub fn track_block_px() -> f64 {
    PROGRESS_BLOCK_PX - 2.0 * TRACK_INSET_BLOCK_PX
}
pub fn indicator_inline_px() -> f64 {
    SHAPE_SIZE_PX * INDICATOR_SHARE
}
/// Indicator travel in px for a translate percent of its own width.
pub fn indicator_translate_px(pct: f64) -> f64 {
    indicator_inline_px() * pct / 100.0
}
pub fn splash_display(hidden: bool) -> &'static str {
    if hidden {
        "none"
    } else {
        "block"
    }
}
/// Animations off when reduced-motion attribute is `reduce`, or (attribute
/// absent and system prefers reduced motion).
pub fn animations_enabled(attr: Option<&str>, system_reduce: bool) -> bool {
    match attr {
        Some("reduce") => false,
        Some(_) => true,
        None => !system_reduce,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_switches_with_scheme() {
        assert_eq!(default_palette(false), ("#111", "#eee", "#ff6e5b"));
        assert_eq!(default_palette(true), ("#f6f5f4", "#212121", "#ba0c06"));
    }
    #[test]
    fn geometry() {
        assert_eq!(logo_size_px(), 96.0);
        assert_eq!(progress_offset_from_center_px(), 108.0);
        assert_eq!(track_block_px(), 4.0);
        assert_eq!(indicator_inline_px(), 72.0);
        assert_eq!(indicator_translate_px(INDICATOR_REST_TRANSLATE_PCT), 43.2);
        assert_eq!(indicator_translate_px(INDICATOR_FROM_PCT), -43.2);
        assert_eq!(indicator_translate_px(INDICATOR_TO_PCT), 136.8);
    }
    #[test]
    fn hidden_and_reduced_motion() {
        assert_eq!(splash_display(true), "none");
        assert_eq!(splash_display(false), "block");
        assert!(!animations_enabled(Some("reduce"), false));
        assert!(animations_enabled(Some("no-preference"), true));
        assert!(!animations_enabled(None, true));
        assert!(animations_enabled(None, false));
    }
}
