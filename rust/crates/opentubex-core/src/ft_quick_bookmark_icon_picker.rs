//! Port of the pure logic in
//! `src/renderer/components/FtQuickBookmarkIconPicker/FtQuickBookmarkIconPicker.vue`:
//! the icon/emoji galleries, custom-emoji selection, SVG preparation, and
//! the square crop geometry.
//!
//! Caller boundary: Vue, file reading, image decoding, canvas drawing, and
//! emoji picking (`pickEmoji`) stay with the caller. It passes the model
//! value and bitmap dimensions in and draws with the rectangles returned.

/// The placeholder shown while no custom emoji is selected.
pub const CUSTOM_EMOJI_PLACEHOLDER: &str = "🙂";

/// The preset emoji gallery, in template order.
pub const EMOJI_OPTIONS: [&str; 10] = ["⭐", "💖", "🕖", "🎬", "🎧", "🎮", "💡", "📌", "🚀", "🌈"];

/// The crop preview canvas is square at this size; the applied crop is
/// exported at `CROP_OUTPUT_SIZE` as WebP.
pub const CROP_CANVAS_SIZE: f64 = 320.0;
pub const CROP_OUTPUT_SIZE: u32 = 256;
pub const CROP_OUTPUT_QUALITY: f64 = 0.9;

/// The crop zoom slider's range and step.
pub const CROP_ZOOM_MIN: f64 = 1.0;
pub const CROP_ZOOM_MAX: f64 = 4.0;
pub const CROP_ZOOM_STEP: f64 = 0.01;

/// The picker's model value: a named icon string, or an emoji/image
/// object. `Other` mirrors any other object shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BookmarkIcon {
    Named(String),
    Emoji(String),
    Image(String),
    Other,
}

/// The gallery label of a named icon; unknown names have none, as the
/// original's lookup returns `undefined`.
pub fn icon_label(icon: &str) -> Option<&'static str> {
    match icon {
        "bookmark" => Some("Bookmark"),
        "clock" => Some("Watch later"),
        "heart" => Some("Favorite"),
        "list" => Some("List"),
        "play" => Some("Play"),
        "film" => Some("Film"),
        _ => None,
    }
}

/// A gallery icon is selected when it equals the model value; object
/// values never equal a name.
pub fn is_selected_icon(model: &BookmarkIcon, icon: &str) -> bool {
    matches!(model, BookmarkIcon::Named(name) if name == icon)
}

/// `selectedEmoji`: the emoji value, or empty for anything else.
pub fn selected_emoji(model: &BookmarkIcon) -> &str {
    match model {
        BookmarkIcon::Emoji(value) => value,
        _ => "",
    }
}

pub fn is_selected_emoji(model: &BookmarkIcon, emoji: &str) -> bool {
    matches!(model, BookmarkIcon::Emoji(value) if value == emoji)
}

/// What picking a gallery emoji emits.
pub fn select_emoji(emoji: &str) -> BookmarkIcon {
    BookmarkIcon::Emoji(emoji.to_string())
}

/// What a custom-emoji input emits: nothing when unchanged, the emoji when
/// one was picked, and back to the bookmark icon when cleared.
pub fn select_custom_emoji(candidate: &str, current_selected: &str) -> Option<BookmarkIcon> {
    if candidate == current_selected {
        None
    } else if candidate.is_empty() {
        Some(BookmarkIcon::Named("bookmark".to_string()))
    } else {
        Some(BookmarkIcon::Emoji(candidate.to_string()))
    }
}

/// The "use bookmark icon" reset shows only for non-string values.
pub fn show_use_bookmark_icon(model: &BookmarkIcon) -> bool {
    !matches!(model, BookmarkIcon::Named(_))
}

/// An image file is treated as SVG by MIME type or by a `.svg` name,
/// case-insensitively.
pub fn is_svg_file(mime_type: &str, file_name: &str) -> bool {
    mime_type == "image/svg+xml" || file_name.to_lowercase().ends_with(".svg")
}

/// `svg.replaceAll(/\bcurrentColor\b/gi, '#FFFFFF')`: `currentColor` as a
/// whole word (JS `\b` over `[A-Za-z0-9_]`), any case, becomes white so
/// the icon stays visible.
pub fn visible_svg(svg: &str) -> String {
    const WORD: &str = "currentcolor";
    let bytes = svg.as_bytes();
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut out = String::with_capacity(svg.len());
    let mut index = 0;
    while index < bytes.len() {
        let end = index + WORD.len();
        let matches = end <= bytes.len()
            && svg[index..end].eq_ignore_ascii_case(WORD)
            && (index == 0 || !is_word(bytes[index - 1]))
            && (end == bytes.len() || !is_word(bytes[end]));
        if matches {
            out.push_str("#FFFFFF");
            index = end;
        } else {
            // Copy one char, not one byte, so non-ASCII text survives.
            let ch = svg[index..].chars().next().expect("index is in bounds");
            out.push(ch);
            index += ch.len_utf8();
        }
    }
    out
}

/// The SVG rasterization scale: fit the longest side into 1024, never
/// upscale past 1024x. `None` when a dimension is zero, where the
/// original throws "SVG has no intrinsic dimensions".
pub fn svg_render_scale(width: f64, height: f64) -> Option<f64> {
    if width == 0.0 || height == 0.0 {
        None
    } else {
        Some((1024.0 / width.max(height)).min(1024.0))
    }
}

/// The raster canvas size: rounded like `Math.round`, at least 1px.
pub fn svg_canvas_size(width: f64, height: f64, render_scale: f64) -> (f64, f64) {
    let size = |dimension: f64| ((dimension * render_scale + 0.5).floor()).max(1.0);
    (size(width), size(height))
}

/// `getCropScale`: cover the 320px square, times the zoom. Without a
/// bitmap the scale is 1.
pub fn crop_scale(bitmap: Option<(f64, f64)>, zoom: f64) -> f64 {
    match bitmap {
        None => 1.0,
        Some((width, height)) => (CROP_CANVAS_SIZE / width).max(CROP_CANVAS_SIZE / height) * zoom,
    }
}

/// The crop offset clamped so the scaled image always covers the square.
pub fn constrain_crop_offset(
    bitmap: Option<(f64, f64)>,
    zoom: f64,
    offset: (f64, f64),
) -> (f64, f64) {
    let Some((width, height)) = bitmap else {
        return offset;
    };
    let scale = crop_scale(bitmap, zoom);
    let max_x = ((width * scale - CROP_CANVAS_SIZE) / 2.0).max(0.0);
    let max_y = ((height * scale - CROP_CANVAS_SIZE) / 2.0).max(0.0);
    (
        offset.0.min(max_x).max(-max_x),
        offset.1.min(max_y).max(-max_y),
    )
}

/// Where the scaled bitmap is drawn in the preview: centered, plus the
/// crop offset. Returns `(x, y, width, height)`.
pub fn crop_preview_rect(
    bitmap: (f64, f64),
    zoom: f64,
    offset: (f64, f64),
) -> (f64, f64, f64, f64) {
    let scale = crop_scale(Some(bitmap), zoom);
    let width = bitmap.0 * scale;
    let height = bitmap.1 * scale;
    (
        (CROP_CANVAS_SIZE - width) / 2.0 + offset.0,
        (CROP_CANVAS_SIZE - height) / 2.0 + offset.1,
        width,
        height,
    )
}

/// A crop drag move: pointer deltas scale from displayed size to canvas
/// pixels, then the offset is constrained.
pub fn crop_drag_offset(
    bitmap: Option<(f64, f64)>,
    zoom: f64,
    offset: (f64, f64),
    pointer_delta: (f64, f64),
    displayed_width: f64,
) -> (f64, f64) {
    let display_scale = CROP_CANVAS_SIZE / displayed_width;
    constrain_crop_offset(
        bitmap,
        zoom,
        (
            offset.0 + pointer_delta.0 * display_scale,
            offset.1 + pointer_delta.1 * display_scale,
        ),
    )
}

/// The source square `applyCrop` draws from: `(x, y, size)`, centered and
/// shifted opposite the offset.
pub fn crop_source_rect(bitmap: (f64, f64), zoom: f64, offset: (f64, f64)) -> (f64, f64, f64) {
    let scale = crop_scale(Some(bitmap), zoom);
    let source_size = CROP_CANVAS_SIZE / scale;
    (
        (bitmap.0 - source_size) / 2.0 - offset.0 / scale,
        (bitmap.1 - source_size) / 2.0 - offset.1 / scale,
        source_size,
    )
}

/// A loaded image only applies while its selection request is still the
/// latest; unmounting bumps the counter and stales every request.
pub fn image_selection_applies(request: u64, latest_request: u64) -> bool {
    request == latest_request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_labels_and_selection() {
        assert_eq!(icon_label("bookmark"), Some("Bookmark"));
        assert_eq!(icon_label("clock"), Some("Watch later"));
        assert_eq!(icon_label("rocket"), None);
        assert_eq!(EMOJI_OPTIONS.len(), 10);
        assert_eq!(EMOJI_OPTIONS[0], "⭐");
        let model = BookmarkIcon::Named("heart".into());
        assert!(is_selected_icon(&model, "heart"));
        assert!(!is_selected_icon(&model, "bookmark"));
        assert_eq!(selected_emoji(&model), "");
        assert!(!show_use_bookmark_icon(&model));
    }

    #[test]
    fn emoji_selection() {
        let model = BookmarkIcon::Emoji("🎮".into());
        assert_eq!(selected_emoji(&model), "🎮");
        assert!(is_selected_emoji(&model, "🎮"));
        assert!(!is_selected_emoji(&model, "⭐"));
        assert!(show_use_bookmark_icon(&model));
        assert!(show_use_bookmark_icon(&BookmarkIcon::Image("data:".into())));
        assert_eq!(select_emoji("🚀"), BookmarkIcon::Emoji("🚀".into()));
        assert_eq!(select_custom_emoji("🎮", "🎮"), None);
        assert_eq!(
            select_custom_emoji("🌈", "🎮"),
            Some(BookmarkIcon::Emoji("🌈".into()))
        );
        assert_eq!(
            select_custom_emoji("", "🎮"),
            Some(BookmarkIcon::Named("bookmark".into()))
        );
        // Clearing when nothing was selected is the unchanged case.
        assert_eq!(select_custom_emoji("", ""), None);
    }

    #[test]
    fn svg_detection_and_recolor() {
        assert!(is_svg_file("image/svg+xml", "icon.png"));
        assert!(is_svg_file("image/png", "icon.SVG"));
        assert!(!is_svg_file("image/png", "icon.svg.png"));
        assert_eq!(
            visible_svg("<path fill=\"currentColor\"/>"),
            "<path fill=\"#FFFFFF\"/>"
        );
        assert_eq!(visible_svg("CURRENTCOLOR"), "#FFFFFF");
        // Word boundaries: longer identifiers are untouched.
        assert_eq!(visible_svg("myCurrentColor"), "myCurrentColor");
        assert_eq!(visible_svg("currentColor2"), "currentColor2");
        assert_eq!(visible_svg("_currentColor"), "_currentColor");
        assert_eq!(visible_svg("a currentColor b"), "a #FFFFFF b");
        assert_eq!(visible_svg("🎮 currentColor"), "🎮 #FFFFFF");
    }

    #[test]
    fn svg_raster_size() {
        assert_eq!(svg_render_scale(2048.0, 1024.0), Some(0.5));
        assert_eq!(svg_render_scale(100.0, 50.0), Some(10.24));
        // Tiny icons upscale at most 1024x.
        assert_eq!(svg_render_scale(0.5, 0.25), Some(1024.0));
        assert_eq!(svg_render_scale(0.0, 10.0), None);
        assert_eq!(svg_render_scale(10.0, 0.0), None);
        assert_eq!(svg_canvas_size(100.0, 50.0, 10.24), (1024.0, 512.0));
        assert_eq!(svg_canvas_size(1.0, 1.0, 0.1), (1.0, 1.0));
    }

    #[test]
    fn crop_geometry() {
        // Wide bitmap: height drives the cover scale.
        assert_eq!(crop_scale(Some((640.0, 320.0)), 1.0), 1.0);
        assert_eq!(crop_scale(Some((640.0, 320.0)), 2.0), 2.0);
        assert_eq!(crop_scale(None, 2.0), 1.0);
        assert_eq!(
            constrain_crop_offset(Some((640.0, 320.0)), 1.0, (500.0, 50.0)),
            (160.0, 0.0)
        );
        assert_eq!(
            constrain_crop_offset(Some((640.0, 320.0)), 1.0, (-500.0, -50.0)),
            (-160.0, 0.0)
        );
        assert_eq!(constrain_crop_offset(None, 1.0, (5.0, 6.0)), (5.0, 6.0));
        assert_eq!(
            crop_preview_rect((640.0, 320.0), 1.0, (10.0, 0.0)),
            (-150.0, 0.0, 640.0, 320.0)
        );
        assert_eq!(
            crop_source_rect((640.0, 320.0), 1.0, (10.0, 0.0)),
            (150.0, 0.0, 320.0)
        );
        // Zoomed in, the source square shrinks around the center.
        assert_eq!(
            crop_source_rect((640.0, 640.0), 4.0, (0.0, 0.0)),
            (240.0, 240.0, 160.0)
        );
    }

    #[test]
    fn crop_drag_scales_and_clamps() {
        // Displayed at half size, deltas double in canvas pixels.
        assert_eq!(
            crop_drag_offset(Some((640.0, 320.0)), 1.0, (0.0, 0.0), (10.0, 10.0), 160.0),
            (20.0, 0.0)
        );
        assert_eq!(
            crop_drag_offset(Some((640.0, 320.0)), 1.0, (150.0, 0.0), (100.0, 0.0), 320.0),
            (160.0, 0.0)
        );
        assert!(image_selection_applies(3, 3));
        assert!(!image_selection_applies(2, 3));
    }
}
