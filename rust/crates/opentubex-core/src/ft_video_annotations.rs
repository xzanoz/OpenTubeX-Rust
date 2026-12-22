//! Port of `src/renderer/components/FtVideoAnnotations/FtVideoAnnotations.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the toggle and cards, routing, image
//! loading, the subscribe button, measuring the root element and the
//! `ResizeObserver` lifecycle stay with the caller, as does computing
//! the video rectangle (`getVideoRect` in `annotationSurface.js`,
//! ported separately). `None` mirrors a JS `null`/`undefined` prop or
//! field. There is no JS unit test for this component; the tests
//! below follow the source branches.

pub const DEFAULT_ACTIVE: bool = true;
pub const DEFAULT_HIDDEN: bool = false;
pub const DEFAULT_VIDEO_FIT: &str = "contain";
pub const VIDEO_FITS: [&str; 2] = ["contain", "cover"];

/// The `videoFit` prop validator.
pub fn is_valid_video_fit(value: &str) -> bool {
    VIDEO_FITS.contains(&value)
}

/// The root renders only while at least one annotation is active.
pub fn show_root(annotation_count: usize) -> bool {
    annotation_count > 0
}

/// `toggleLabel`, used for both `title` and `aria-label`.
pub fn toggle_label_key(hidden: bool) -> &'static str {
    if hidden {
        "Video.Player.Show Annotations"
    } else {
        "Video.Player.Hide Annotations"
    }
}

/// `buttonLabel`, the visible toggle text.
pub fn button_label_key(hidden: bool) -> &'static str {
    if hidden {
        "Video.Player.Show"
    } else {
        "Video.Player.Hide"
    }
}

/// The toggle icon name: an open eye to show, crossed to hide.
pub fn toggle_icon_name(hidden: bool) -> &'static str {
    if hidden {
        "eye"
    } else {
        "eye-slash"
    }
}

/// Clicking the toggle flips the `hidden` model.
pub fn toggled_hidden(hidden: bool) -> bool {
    !hidden
}

/// The cards actually rendered: hiding swaps the list for an empty
/// one, while the toggle itself stays.
pub fn visible_annotations<T>(annotations: &[T], hidden: bool) -> &[T] {
    if hidden {
        &[]
    } else {
        annotations
    }
}

/// Channel annotations get the hovercard treatment; every other
/// type renders as a plain link card. The comparison is exact.
pub fn is_channel_annotation(annotation_type: &str) -> bool {
    annotation_type == "CHANNEL"
}

/// Channel cards in the left half align their hovercard to the start.
/// A `NaN` left fails the comparison, as in JS.
pub fn channel_align_start(left: f64) -> bool {
    left < 0.5
}

/// The non-channel card class: `annotation-` plus the lowercased
/// type (JS `toLowerCase`, Unicode-aware).
pub fn annotation_class(annotation_type: &str) -> String {
    format!("annotation-{}", annotation_type.to_lowercase())
}

/// JS truthiness for the optional string fields: the subscribe
/// button, description and badge render only for a non-empty value.
pub fn show_optional(value: Option<&str>) -> bool {
    matches!(value, Some(text) if !text.is_empty())
}

/// JavaScript number-to-string, as template literals format the
/// percentage and pixel values.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value == 0.0 {
        // JavaScript prints both 0 and -0 as "0".
        "0".to_string()
    } else if value.abs() >= 1e21 || value.abs() < 1e-6 {
        // JS switches to exponential notation outside [1e-6, 1e21),
        // with an explicit sign on a positive exponent.
        let text = format!("{value:e}");
        match text.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => text,
        }
    } else {
        format!("{value}")
    }
}

/// `getAnnotationStyle` for one annotation. `aspect_ratio` is passed
/// through untouched, as Vue binds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnotationStyle {
    pub inset_inline_start: String,
    pub top: String,
    pub width: String,
    pub aspect_ratio: Option<String>,
    pub channel_avatar_size: String,
}

pub fn annotation_style(
    left: f64,
    top: f64,
    width: f64,
    aspect_ratio: Option<&str>,
) -> AnnotationStyle {
    AnnotationStyle {
        inset_inline_start: format!("{}%", js_number(left * 100.0)),
        top: format!("{}%", js_number(top * 100.0)),
        width: format!("{}%", js_number(width * 100.0)),
        aspect_ratio: aspect_ratio.map(str::to_string),
        channel_avatar_size: format!("{}cqw", js_number(width * 100.0)),
    }
}

/// The video rectangle the caller computes with `getVideoRect`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// `annotationSurfaceStyle`: pixel offsets, or `None` (JS
/// `undefined`) when there is no rectangle yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceStyle {
    pub inset_inline_start: String,
    pub top: String,
    pub width: String,
    pub height: String,
}

pub fn surface_style(rect: Option<VideoRect>) -> Option<SurfaceStyle> {
    rect.map(|rect| SurfaceStyle {
        inset_inline_start: format!("{}px", js_number(rect.left)),
        top: format!("{}px", js_number(rect.top)),
        width: format!("{}px", js_number(rect.width)),
        height: format!("{}px", js_number(rect.height)),
    })
}

/// A `ResizeObserver` entry only updates the container size when
/// both dimensions are positive; `NaN` fails, as in JS.
pub fn resize_accepted(width: f64, height: f64) -> bool {
    width > 0.0 && height > 0.0
}

/// What the root-element watcher does when the root changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootWatchAction {
    pub unobserve_old: bool,
    pub observe_new: bool,
    pub measure: bool,
}

pub fn root_watch_action(has_new_root: bool, has_old_root: bool) -> RootWatchAction {
    RootWatchAction {
        unobserve_old: has_old_root,
        observe_new: has_new_root,
        measure: has_new_root,
    }
}

/// Becoming active re-measures the root; becoming inactive does not.
pub fn measure_on_active_change(active: bool) -> bool {
    active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_fit_validator() {
        assert!(is_valid_video_fit("contain"));
        assert!(is_valid_video_fit("cover"));
        assert!(!is_valid_video_fit("fill"));
        assert!(!is_valid_video_fit(""));
        assert!(!is_valid_video_fit("Contain"));
    }

    #[test]
    fn root_and_toggle_labels_follow_hidden() {
        assert!(!show_root(0));
        assert!(show_root(1));
        assert_eq!(toggle_label_key(false), "Video.Player.Hide Annotations");
        assert_eq!(toggle_label_key(true), "Video.Player.Show Annotations");
        assert_eq!(button_label_key(false), "Video.Player.Hide");
        assert_eq!(button_label_key(true), "Video.Player.Show");
        assert_eq!(toggle_icon_name(false), "eye-slash");
        assert_eq!(toggle_icon_name(true), "eye");
        assert!(toggled_hidden(false));
        assert!(!toggled_hidden(true));
    }

    #[test]
    fn hidden_annotations_render_none() {
        let annotations = ["a", "b"];
        assert_eq!(visible_annotations(&annotations, false), ["a", "b"]);
        assert!(visible_annotations(&annotations, true).is_empty());
        assert!(visible_annotations::<&str>(&[], false).is_empty());
    }

    #[test]
    fn channel_annotations_are_exact_and_align_by_half() {
        assert!(is_channel_annotation("CHANNEL"));
        assert!(!is_channel_annotation("channel"));
        assert!(!is_channel_annotation("VIDEO"));
        assert!(channel_align_start(0.0));
        assert!(channel_align_start(0.4999));
        // Exactly half aligns to the end, and NaN never aligns start.
        assert!(!channel_align_start(0.5));
        assert!(!channel_align_start(f64::NAN));
        assert!(channel_align_start(-0.25));
    }

    #[test]
    fn annotation_class_lowercases_the_type() {
        assert_eq!(annotation_class("VIDEO"), "annotation-video");
        assert_eq!(annotation_class("PlayList"), "annotation-playlist");
        assert_eq!(annotation_class(""), "annotation-");
    }

    #[test]
    fn optional_fields_need_a_non_empty_string() {
        assert!(show_optional(Some("UC123")));
        assert!(!show_optional(Some("")));
        assert!(!show_optional(None));
        // A whitespace-only string is truthy in JS.
        assert!(show_optional(Some(" ")));
    }

    #[test]
    fn annotation_style_formats_percentages_like_js() {
        let style = annotation_style(0.1, 0.25, 0.2, Some("16 / 9"));
        assert_eq!(style.inset_inline_start, "10%");
        assert_eq!(style.top, "25%");
        assert_eq!(style.width, "20%");
        assert_eq!(style.aspect_ratio.as_deref(), Some("16 / 9"));
        assert_eq!(style.channel_avatar_size, "20cqw");
        // The binary floating point shows through, exactly as JS
        // template literals print 0.29 * 100.
        let style = annotation_style(0.29, -0.0, 1.0, None);
        assert_eq!(style.inset_inline_start, "28.999999999999996%");
        assert_eq!(style.top, "0%");
        assert_eq!(style.width, "100%");
        assert_eq!(style.aspect_ratio, None);
    }

    #[test]
    fn annotation_style_keeps_js_special_numbers() {
        let style = annotation_style(f64::NAN, f64::INFINITY, f64::NEG_INFINITY, None);
        assert_eq!(style.inset_inline_start, "NaN%");
        assert_eq!(style.top, "Infinity%");
        assert_eq!(style.width, "-Infinity%");
        assert_eq!(style.channel_avatar_size, "-Infinitycqw");
    }

    #[test]
    fn surface_style_is_undefined_without_a_rect() {
        assert_eq!(surface_style(None), None);
        let style = surface_style(Some(VideoRect {
            left: 12.5,
            top: 0.0,
            width: 640.0,
            height: 360.25,
        }))
        .unwrap();
        assert_eq!(style.inset_inline_start, "12.5px");
        assert_eq!(style.top, "0px");
        assert_eq!(style.width, "640px");
        assert_eq!(style.height, "360.25px");
    }

    #[test]
    fn resize_entries_need_positive_dimensions() {
        assert!(resize_accepted(640.0, 360.0));
        assert!(!resize_accepted(0.0, 360.0));
        assert!(!resize_accepted(640.0, -1.0));
        assert!(!resize_accepted(f64::NAN, 360.0));
    }

    #[test]
    fn root_watcher_actions() {
        assert_eq!(
            root_watch_action(true, false),
            RootWatchAction {
                unobserve_old: false,
                observe_new: true,
                measure: true
            }
        );
        assert_eq!(
            root_watch_action(false, true),
            RootWatchAction {
                unobserve_old: true,
                observe_new: false,
                measure: false
            }
        );
        assert!(measure_on_active_change(true));
        assert!(!measure_on_active_change(false));
    }
}
