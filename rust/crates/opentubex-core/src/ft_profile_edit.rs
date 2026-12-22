//! The profile editor's pure rules, ported from
//! `src/renderer/components/FtProfileEdit/FtProfileEdit.vue`: semantic
//! background colors, the automatic icon choice, the crop geometry,
//! and the save guards.
//!
//! Caller boundary: the caller owns the form, the store, i18n, the
//! canvas, and image decoding. It passes color strings and bitmap
//! dimensions in, supplies the luminance-derived text color for
//! non-theme backgrounds, and draws the crop with the geometry
//! returned here. Toasts, prompts, and dispatching stay with the
//! caller; only the decisions they branch on live here.

/// From `src/constants.js`, imported by the editor.
pub const THEME_BG_COLOR: &str = "var(--primary-color)";
/// From `src/constants.js`, imported by the editor.
pub const THEME_TEXT_COLOR: &str = "var(--text-with-main-color)";
pub const TRANSPARENT: &str = "transparent";

pub const CUSTOM_EMOJI_PLACEHOLDER: &str = "🙂";
pub const EMOJI_OPTIONS: &[&str] = &["😀", "😎", "🤓", "🥳", "🤠", "👻", "🐱", "🐶", "🌈", "⭐"];
pub const DELETE_PROMPT_VALUES: &[&str] = &["delete", "cancel"];

/// The square crop preview edge, in CSS pixels.
pub const CROP_PREVIEW_SIZE: f64 = 320.0;
/// The saved profile image edge, in pixels.
pub const CROP_OUTPUT_SIZE: u32 = 256;
pub const CROP_OUTPUT_MIME: &str = "image/webp";
pub const CROP_OUTPUT_QUALITY: f64 = 0.9;
/// SVG icons are rasterized at most this large on their longest side.
pub const SVG_RASTER_MAX_SIZE: f64 = 1024.0;

/// `isSemanticProfileBgColor`: the theme color and transparent follow
/// the theme instead of naming a fixed color.
pub fn is_semantic_profile_bg_color(color: &str) -> bool {
    color == THEME_BG_COLOR || color == TRANSPARENT
}

/// The remembered semantic color for a background, or `None` when the
/// background is a fixed color.
pub fn semantic_profile_bg_color(color: &str) -> Option<&str> {
    is_semantic_profile_bg_color(color).then_some(color)
}

/// The initial last-opaque background: a transparent profile starts
/// from the theme color, so restoring opacity has somewhere to go.
pub fn initial_last_opaque_bg_color(bg_color: &str) -> &str {
    if bg_color == TRANSPARENT {
        THEME_BG_COLOR
    } else {
        bg_color
    }
}

/// Whether picking a non-image icon restores the last opaque color:
/// only a transparent background (current or remembered semantic) is
/// replaced.
pub fn should_restore_opaque_color(bg_color: &str, semantic_bg_color: Option<&str>) -> bool {
    bg_color == TRANSPARENT || semantic_bg_color == Some(TRANSPARENT)
}

/// The value the native color input shows: it cannot hold a CSS
/// variable, so the theme background resolves through the caller's
/// resolved theme color and transparent shows as black.
pub fn custom_color_picker_value<'a>(bg_color: &'a str, resolved_theme_color: &'a str) -> &'a str {
    if bg_color == THEME_BG_COLOR {
        resolved_theme_color
    } else if bg_color == TRANSPARENT {
        "#000000"
    } else {
        bg_color
    }
}

/// The text color paired with a background: the theme text color on
/// the theme background, otherwise the caller's luminance result.
pub fn profile_text_color<'a>(bg_color: &str, luminance_text_color: &'a str) -> &'a str {
    if bg_color == THEME_BG_COLOR {
        THEME_TEXT_COLOR
    } else {
        luminance_text_color
    }
}

/// Which icon an automatic profile icon resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomaticProfileIcon {
    /// `INITIAL_PROFILE_ICON`: the name's first character.
    Initial,
    /// `DEFAULT_PROFILE_ICON`: no usable name yet.
    Default,
}

/// The automatic icon follows the name: a name with non-whitespace
/// text shows its initial, anything else the default icon.
pub fn automatic_profile_icon(name: &str) -> AutomaticProfileIcon {
    if name.trim().is_empty() {
        AutomaticProfileIcon::Default
    } else {
        AutomaticProfileIcon::Initial
    }
}

/// Whether the own-settings mode changed in a way a save must apply:
/// only for an existing, non-main profile whose toggle moved.
pub fn own_settings_changed(
    is_new: bool,
    is_main_profile: bool,
    keep_settings_separate: bool,
    saved_keep_settings_separate: bool,
) -> bool {
    !is_new && !is_main_profile && keep_settings_separate != saved_keep_settings_separate
}

/// Whether saving must first ask about deleting the profile's own
/// settings: the mode changed away from separate, settings exist,
/// and the user has not confirmed.
pub fn needs_shared_settings_prompt(
    own_settings_changed: bool,
    keep_settings_separate: bool,
    own_settings_count: usize,
    confirmed_shared_settings: bool,
) -> bool {
    own_settings_changed
        && !keep_settings_separate
        && own_settings_count > 0
        && !confirmed_shared_settings
}

/// `getCropScale`: the bitmap covers the square preview, scaled by
/// the zoom; without a bitmap the scale is 1.
pub fn crop_scale(bitmap: Option<(f64, f64)>, zoom: f64) -> f64 {
    match bitmap {
        None => 1.0,
        Some((width, height)) => (CROP_PREVIEW_SIZE / width).max(CROP_PREVIEW_SIZE / height) * zoom,
    }
}

/// `constrainCropOffset`: the offset is clamped so the scaled bitmap
/// always covers the preview.
pub fn constrain_crop_offset(
    width: f64,
    height: f64,
    zoom: f64,
    offset_x: f64,
    offset_y: f64,
) -> (f64, f64) {
    let scale = crop_scale(Some((width, height)), zoom);
    let max_x = ((width * scale - CROP_PREVIEW_SIZE) / 2.0).max(0.0);
    let max_y = ((height * scale - CROP_PREVIEW_SIZE) / 2.0).max(0.0);
    (offset_x.clamp(-max_x, max_x), offset_y.clamp(-max_y, max_y))
}

/// The source rectangle `applyCrop` draws into the output square:
/// `(source_x, source_y, source_size)` in bitmap pixels.
pub fn crop_source_rect(
    width: f64,
    height: f64,
    zoom: f64,
    offset_x: f64,
    offset_y: f64,
) -> (f64, f64, f64) {
    let scale = crop_scale(Some((width, height)), zoom);
    let source_size = CROP_PREVIEW_SIZE / scale;
    (
        (width - source_size) / 2.0 - offset_x / scale,
        (height - source_size) / 2.0 - offset_y / scale,
        source_size,
    )
}

/// Whether an icon file is treated as SVG: by MIME type, or by a
/// case-insensitive `.svg` file name.
pub fn is_svg_icon(mime_type: &str, file_name: &str) -> bool {
    mime_type == "image/svg+xml" || file_name.to_ascii_lowercase().ends_with(".svg")
}

/// The canvas size an SVG icon is rasterized at, or `None` when the
/// SVG has no intrinsic dimensions. The longest side scales toward
/// [`SVG_RASTER_MAX_SIZE`] without upscaling past it, each side is
/// rounded and at least 1.
pub fn svg_raster_size(width: f64, height: f64) -> Option<(u32, u32)> {
    if width == 0.0 || height == 0.0 {
        return None;
    }
    let render_scale = (SVG_RASTER_MAX_SIZE / width.max(height)).min(SVG_RASTER_MAX_SIZE);
    let side = |dimension: f64| ((dimension * render_scale).round() as i64).max(1) as u32;
    Some((side(width), side(height)))
}

/// SVG icons drawn with `currentColor` would rasterize invisibly, so
/// the source swaps the keyword (case-insensitive, whole word) for
/// white before decoding.
pub fn visible_svg(svg: &str) -> String {
    let bytes = svg.as_bytes();
    let keyword = b"currentcolor";
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut result = String::with_capacity(svg.len());
    let mut index = 0;
    while index < bytes.len() {
        let matches = index + keyword.len() <= bytes.len()
            && bytes[index..index + keyword.len()].eq_ignore_ascii_case(keyword)
            && (index == 0 || !is_word(bytes[index - 1]))
            && bytes
                .get(index + keyword.len())
                .is_none_or(|byte| !is_word(*byte));
        if matches {
            result.push_str("#FFFFFF");
            index += keyword.len();
        } else {
            let ch_len = svg[index..].chars().next().unwrap().len_utf8();
            result.push_str(&svg[index..index + ch_len]);
            index += ch_len;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_background_colors() {
        assert!(is_semantic_profile_bg_color(THEME_BG_COLOR));
        assert!(is_semantic_profile_bg_color("transparent"));
        assert!(!is_semantic_profile_bg_color("#ff0000"));
        assert_eq!(
            semantic_profile_bg_color("transparent"),
            Some("transparent")
        );
        assert_eq!(semantic_profile_bg_color("#ff0000"), None);
        assert_eq!(initial_last_opaque_bg_color("transparent"), THEME_BG_COLOR);
        assert_eq!(initial_last_opaque_bg_color("#ff0000"), "#ff0000");
    }

    #[test]
    fn restoring_opaque_color() {
        assert!(should_restore_opaque_color("transparent", None));
        assert!(should_restore_opaque_color("#ff0000", Some("transparent")));
        assert!(!should_restore_opaque_color(
            "#ff0000",
            Some(THEME_BG_COLOR)
        ));
        assert!(!should_restore_opaque_color("#ff0000", None));
    }

    #[test]
    fn color_picker_and_text_color_values() {
        assert_eq!(
            custom_color_picker_value(THEME_BG_COLOR, "#123456"),
            "#123456"
        );
        assert_eq!(
            custom_color_picker_value("transparent", "#123456"),
            "#000000"
        );
        assert_eq!(custom_color_picker_value("#ff0000", "#123456"), "#ff0000");
        assert_eq!(
            profile_text_color(THEME_BG_COLOR, "#000000"),
            THEME_TEXT_COLOR
        );
        assert_eq!(profile_text_color("#ff0000", "#000000"), "#000000");
    }

    #[test]
    fn automatic_icon_follows_the_name() {
        assert_eq!(automatic_profile_icon(""), AutomaticProfileIcon::Default);
        assert_eq!(automatic_profile_icon("  "), AutomaticProfileIcon::Default);
        assert_eq!(
            automatic_profile_icon(" Zan "),
            AutomaticProfileIcon::Initial
        );
    }

    #[test]
    fn own_settings_save_guards() {
        assert!(!own_settings_changed(true, false, true, false));
        assert!(!own_settings_changed(false, true, true, false));
        assert!(!own_settings_changed(false, false, true, true));
        assert!(own_settings_changed(false, false, false, true));
        assert!(needs_shared_settings_prompt(true, false, 2, false));
        assert!(!needs_shared_settings_prompt(true, false, 0, false));
        assert!(!needs_shared_settings_prompt(true, false, 2, true));
        assert!(!needs_shared_settings_prompt(true, true, 2, false));
    }

    #[test]
    fn crop_geometry_covers_the_preview() {
        assert_eq!(crop_scale(None, 2.0), 1.0);
        assert_eq!(crop_scale(Some((640.0, 320.0)), 1.0), 1.0);
        assert_eq!(crop_scale(Some((640.0, 320.0)), 2.0), 2.0);
        // At zoom 1 the 640-wide bitmap can slide 160px each way, the
        // 320-tall side not at all.
        assert_eq!(
            constrain_crop_offset(640.0, 320.0, 1.0, 500.0, 50.0),
            (160.0, 0.0)
        );
        assert_eq!(
            crop_source_rect(640.0, 320.0, 1.0, 160.0, 0.0),
            (0.0, 0.0, 320.0)
        );
    }

    #[test]
    fn svg_detection_and_raster_size() {
        assert!(is_svg_icon("image/svg+xml", "icon.png"));
        assert!(is_svg_icon("", "icon.SVG"));
        assert!(!is_svg_icon("image/png", "icon.png"));
        assert_eq!(svg_raster_size(0.0, 10.0), None);
        assert_eq!(svg_raster_size(2048.0, 1024.0), Some((1024, 512)));
        assert_eq!(svg_raster_size(24.0, 24.0), Some((1024, 1024)));
    }

    #[test]
    fn visible_svg_swaps_whole_word_current_color() {
        assert_eq!(
            visible_svg("<path fill=\"currentColor\" stroke=\"CURRENTCOLOR\"/>"),
            "<path fill=\"#FFFFFF\" stroke=\"#FFFFFF\"/>"
        );
        assert_eq!(visible_svg("myCurrentColor"), "myCurrentColor");
    }
}
