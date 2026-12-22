//! Port of the pure decisions in `src/renderer/components/FtIcon/FtIcon.vue`.
//!
//! Caller boundary: resolving the icon itself (`normalizeIcon`,
//! `resolveIconifyId`, `getCustomIconImageSource`, and the current icon
//! pack), Vue's `normalizeStyle` parsing of a style string or object, the
//! `<img>` element and its load/error/mounted events, and rendering stay
//! with the caller, which passes the resolved values in. This module
//! decides which of the three template branches renders, which attributes
//! and style entries it carries, and the custom-image placeholder state.
//! There is no JavaScript unit test for this component; the tests follow
//! the source branches.

/// The `icon` prop's custom-emoji form: `props.icon?.type === 'emoji'`
/// with a string `value`. Any other shape yields the empty string, which
/// the template's `v-if="customEmoji"` treats as absent.
pub fn custom_emoji<'a>(icon_type: Option<&str>, value: Option<&'a str>) -> &'a str {
    match (icon_type, value) {
        (Some("emoji"), Some(value)) => value,
        _ => "",
    }
}

/// Which template branch renders. The caller passes the computed
/// `customEmoji`, `customImageSource`, and `iconifyId`; empty strings are
/// falsy in the template's `v-if`/`v-else-if` chain, so they fall through
/// to the next branch, and nothing renders when all three are absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconBranch<'a> {
    Emoji(&'a str),
    CustomImage(&'a str),
    Iconify(&'a str),
    Nothing,
}

pub fn branch<'a>(
    custom_emoji: &'a str,
    custom_image_source: Option<&'a str>,
    iconify_id: Option<&'a str>,
) -> IconBranch<'a> {
    if !custom_emoji.is_empty() {
        IconBranch::Emoji(custom_emoji)
    } else if let Some(source) = custom_image_source.filter(|source| !source.is_empty()) {
        IconBranch::CustomImage(source)
    } else if let Some(id) = iconify_id.filter(|id| !id.is_empty()) {
        IconBranch::Iconify(id)
    } else {
        IconBranch::Nothing
    }
}

/// The pack an icon is drawn from: the `pack` prop, or the selected pack
/// when the prop is `null` (the template's `pack ?? currentIconPack`).
pub fn effective_pack<'a>(pack: Option<&'a str>, current_pack: &'a str) -> &'a str {
    pack.unwrap_or(current_pack)
}

/// The wrapper classes the iconify branch adds for the `fixedWidth` and
/// `spin` props, before the caller's own class.
pub fn state_classes(fixed_width: bool, spin: bool) -> Vec<&'static str> {
    let mut classes = Vec::new();
    if fixed_width {
        classes.push("ft-icon--fw");
    }
    if spin {
        classes.push("ft-icon--spin");
    }
    classes
}

/// The attributes forwarded onto the rendered wrapper: everything except
/// `class` and `style`, which the component handles itself, plus
/// `aria-hidden="true"` when the caller gave no accessible name through
/// `aria-hidden`, `aria-label`, or `aria-labelledby`. Like the JavaScript
/// object the original builds, a repeated key keeps its first position
/// and its last value.
pub fn forwarded_attrs(attrs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut forwarded: Vec<(String, String)> = Vec::new();
    for &(key, value) in attrs {
        if key == "class" || key == "style" {
            continue;
        }
        set_entry(&mut forwarded, key, value);
    }
    let named = ["aria-hidden", "aria-label", "aria-labelledby"]
        .iter()
        .any(|key| forwarded.iter().any(|(existing, _)| existing == key));
    if !named {
        forwarded.push(("aria-hidden".to_string(), "true".to_string()));
    }
    forwarded
}

/// The `size` prop: a number, or a string that may already be a CSS length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconSize<'a> {
    Number(f64),
    Text(&'a str),
}

/// `cssFontSizeFromIconSize`: a bare number (numeric type, or a string of
/// digits with an optional fraction) gains `px`; anything else is already
/// a CSS length and passes through. `null` and the empty string give no
/// font size. The string test is the original's `/^\d+(\.\d+)?$/`, so a
/// sign, a trailing dot, or surrounding spaces pass through unchanged.
pub fn css_font_size(size: Option<IconSize<'_>>) -> Option<String> {
    match size {
        None | Some(IconSize::Text("")) => None,
        Some(IconSize::Number(value)) => Some(format!("{}px", js_number(value))),
        Some(IconSize::Text(text)) if is_bare_number(text) => Some(format!("{text}px")),
        Some(IconSize::Text(text)) => Some(text.to_string()),
    }
}

fn is_bare_number(text: &str) -> bool {
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    !whole.is_empty()
        && whole.bytes().all(|byte| byte.is_ascii_digit())
        && fraction.is_none_or(|fraction| {
            !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// JavaScript's number-to-string for the values a size can hold, where
/// Rust's formatting differs (`Infinity`, `NaN`).
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value == f64::INFINITY {
        "Infinity".to_string()
    } else if value == f64::NEG_INFINITY {
        "-Infinity".to_string()
    } else {
        format!("{value}")
    }
}

/// The wrapper style: the caller's normalized style entries with
/// `fontSize` from the `size` prop and `color` from the `color` prop
/// written over them. An empty color writes nothing, as in the original.
/// The custom-icon branches use this same style.
pub fn wrapper_style(
    base: &[(&str, &str)],
    size: Option<IconSize<'_>>,
    color: Option<&str>,
) -> Vec<(String, String)> {
    let mut style: Vec<(String, String)> = Vec::new();
    for &(key, value) in base {
        set_entry(&mut style, key, value);
    }
    if let Some(font_size) = css_font_size(size) {
        set_entry(&mut style, "fontSize", &font_size);
    }
    if let Some(color) = color.filter(|color| !color.is_empty()) {
        set_entry(&mut style, "color", color);
    }
    style
}

fn set_entry(entries: &mut Vec<(String, String)>, key: &str, value: &str) {
    if let Some(entry) = entries.iter_mut().find(|(existing, _)| existing == key) {
        entry.1 = value.to_string();
    } else {
        entries.push((key.to_string(), value.to_string()));
    }
}

/// What shows over a custom image that has not loaded yet: the shimmer
/// while it is still loading, the `file-image` glyph once it has failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImagePlaceholder {
    Shimmer,
    FileImage,
    None,
}

/// The fallback glyph shown for a failed custom image.
pub const FAILED_IMAGE_ICON: [&str; 2] = ["fas", "file-image"];

/// The custom image's load state. Changing the source resets both marks,
/// as the original's watcher does, so a stale load never counts for the
/// new source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomImageState {
    loaded: Option<String>,
    failed: Option<String>,
}

impl CustomImageState {
    pub fn new() -> Self {
        Self::default()
    }

    /// The source changed: forget the previous image's outcome.
    pub fn source_changed(&mut self) {
        self.loaded = None;
        self.failed = None;
    }

    /// The `<img>` fired `load` for `source`.
    pub fn on_load(&mut self, source: &str) {
        self.loaded = Some(source.to_string());
    }

    /// The `<img>` fired `error` for `source`, which also clears any load
    /// mark.
    pub fn on_error(&mut self, source: &str) {
        self.failed = Some(source.to_string());
        self.loaded = None;
    }

    /// `checkCachedImage` on mount/update: an already-complete image is
    /// loaded when it has a natural width and failed when it has none; an
    /// incomplete one is left to its load/error events.
    pub fn check_cached(&mut self, complete: bool, natural_width: u32, source: &str) {
        if !complete {
            return;
        }
        if natural_width > 0 {
            self.loaded = Some(source.to_string());
        } else {
            self.failed = Some(source.to_string());
        }
    }

    /// `customImageLoaded` for the current source.
    pub fn is_loaded(&self, source: &str) -> bool {
        self.loaded.as_deref() == Some(source)
    }

    /// The `<img>` visibility: hidden until loaded, so a broken or pending
    /// image never shows its alt box.
    pub fn image_visibility(&self, source: &str) -> &'static str {
        if self.is_loaded(source) {
            "visible"
        } else {
            "hidden"
        }
    }

    /// The placeholder over the image for the current source.
    pub fn placeholder(&self, source: &str) -> ImagePlaceholder {
        if self.is_loaded(source) {
            ImagePlaceholder::None
        } else if self.failed.as_deref() == Some(source) {
            ImagePlaceholder::FileImage
        } else {
            ImagePlaceholder::Shimmer
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_emoji_needs_the_emoji_type_and_a_string_value() {
        assert_eq!(custom_emoji(Some("emoji"), Some("🔥")), "🔥");
        assert_eq!(custom_emoji(Some("emoji"), None), "");
        assert_eq!(custom_emoji(Some("image"), Some("🔥")), "");
        assert_eq!(custom_emoji(None, Some("🔥")), "");
    }

    #[test]
    fn branches_take_precedence_and_empty_values_fall_through() {
        assert_eq!(
            branch("🔥", Some("img.png"), Some("fas:fire")),
            IconBranch::Emoji("🔥")
        );
        assert_eq!(
            branch("", Some("img.png"), Some("fas:fire")),
            IconBranch::CustomImage("img.png")
        );
        assert_eq!(
            branch("", Some(""), Some("fas:fire")),
            IconBranch::Iconify("fas:fire")
        );
        assert_eq!(branch("", None, Some("")), IconBranch::Nothing);
        assert_eq!(branch("", None, None), IconBranch::Nothing);
    }

    #[test]
    fn pack_prop_wins_over_the_selected_pack() {
        assert_eq!(effective_pack(Some("remix"), "material"), "remix");
        assert_eq!(effective_pack(None, "material"), "material");
        assert_eq!(effective_pack(Some(""), "material"), "");
    }

    #[test]
    fn state_classes_follow_the_props() {
        assert_eq!(state_classes(false, false), Vec::<&str>::new());
        assert_eq!(state_classes(true, false), ["ft-icon--fw"]);
        assert_eq!(state_classes(false, true), ["ft-icon--spin"]);
        assert_eq!(state_classes(true, true), ["ft-icon--fw", "ft-icon--spin"]);
    }

    #[test]
    fn forwarded_attrs_drop_class_and_style_and_default_aria_hidden() {
        assert_eq!(
            forwarded_attrs(&[("class", "big"), ("style", "color: red"), ("title", "Fire"),]),
            [
                ("title".to_string(), "Fire".to_string()),
                ("aria-hidden".to_string(), "true".to_string()),
            ]
        );
    }

    #[test]
    fn forwarded_attrs_keep_a_caller_accessible_name() {
        for key in ["aria-hidden", "aria-label", "aria-labelledby"] {
            let attrs = forwarded_attrs(&[(key, "false")]);
            assert_eq!(attrs, [(key.to_string(), "false".to_string())]);
        }
        // Presence counts even with an empty value, as with `in` in JS.
        assert_eq!(
            forwarded_attrs(&[("aria-label", "")]),
            [("aria-label".to_string(), String::new())]
        );
    }

    #[test]
    fn forwarded_attrs_repeat_keys_keep_first_position_last_value() {
        assert_eq!(
            forwarded_attrs(&[("title", "a"), ("id", "x"), ("title", "b")]),
            [
                ("title".to_string(), "b".to_string()),
                ("id".to_string(), "x".to_string()),
                ("aria-hidden".to_string(), "true".to_string()),
            ]
        );
    }

    #[test]
    fn bare_number_sizes_gain_px_and_css_lengths_pass_through() {
        assert_eq!(css_font_size(None), None);
        assert_eq!(css_font_size(Some(IconSize::Text(""))), None);
        assert_eq!(
            css_font_size(Some(IconSize::Number(14.0))).as_deref(),
            Some("14px")
        );
        assert_eq!(
            css_font_size(Some(IconSize::Number(1.5))).as_deref(),
            Some("1.5px")
        );
        assert_eq!(
            css_font_size(Some(IconSize::Text("20"))).as_deref(),
            Some("20px")
        );
        assert_eq!(
            css_font_size(Some(IconSize::Text("1.25"))).as_deref(),
            Some("1.25px")
        );
        for text in ["1.2em", "20px", "-2", "1.", ".5", " 20", "20 ", "1.2.3"] {
            assert_eq!(
                css_font_size(Some(IconSize::Text(text))).as_deref(),
                Some(text),
                "{text}"
            );
        }
    }

    #[test]
    fn numeric_sizes_format_like_javascript() {
        assert_eq!(
            css_font_size(Some(IconSize::Number(f64::NAN))).as_deref(),
            Some("NaNpx")
        );
        assert_eq!(
            css_font_size(Some(IconSize::Number(f64::INFINITY))).as_deref(),
            Some("Infinitypx")
        );
        assert_eq!(
            css_font_size(Some(IconSize::Number(-3.0))).as_deref(),
            Some("-3px")
        );
    }

    #[test]
    fn wrapper_style_overrides_font_size_and_color_in_place() {
        assert_eq!(
            wrapper_style(
                &[("fontSize", "9px"), ("opacity", "0.5"), ("color", "blue")],
                Some(IconSize::Text("20")),
                Some("red"),
            ),
            [
                ("fontSize".to_string(), "20px".to_string()),
                ("opacity".to_string(), "0.5".to_string()),
                ("color".to_string(), "red".to_string()),
            ]
        );
        // No size and an empty color leave the base style alone.
        assert_eq!(
            wrapper_style(&[("opacity", "0.5")], None, Some("")),
            [("opacity".to_string(), "0.5".to_string())]
        );
    }

    #[test]
    fn custom_image_load_error_and_placeholder() {
        let mut state = CustomImageState::new();
        assert_eq!(state.placeholder("a.png"), ImagePlaceholder::Shimmer);
        assert_eq!(state.image_visibility("a.png"), "hidden");

        state.on_load("a.png");
        assert!(state.is_loaded("a.png"));
        assert_eq!(state.placeholder("a.png"), ImagePlaceholder::None);
        assert_eq!(state.image_visibility("a.png"), "visible");
        // A load mark for another source does not count.
        assert_eq!(state.placeholder("b.png"), ImagePlaceholder::Shimmer);

        state.on_error("a.png");
        assert!(!state.is_loaded("a.png"));
        assert_eq!(state.placeholder("a.png"), ImagePlaceholder::FileImage);
    }

    #[test]
    fn changing_the_source_resets_the_image_state() {
        let mut state = CustomImageState::new();
        state.on_error("a.png");
        state.source_changed();
        assert_eq!(state.placeholder("a.png"), ImagePlaceholder::Shimmer);
        state.on_load("b.png");
        state.source_changed();
        assert!(!state.is_loaded("b.png"));
    }

    #[test]
    fn cached_images_are_judged_by_natural_width() {
        let mut state = CustomImageState::new();
        state.check_cached(false, 0, "a.png");
        assert_eq!(state.placeholder("a.png"), ImagePlaceholder::Shimmer);
        state.check_cached(true, 0, "a.png");
        assert_eq!(state.placeholder("a.png"), ImagePlaceholder::FileImage);
        state.check_cached(true, 64, "a.png");
        assert!(state.is_loaded("a.png"));
        assert_eq!(FAILED_IMAGE_ICON, ["fas", "file-image"]);
    }
}
