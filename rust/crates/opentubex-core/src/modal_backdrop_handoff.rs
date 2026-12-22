//! Port of `src/renderer/helpers/modalBackdropHandoff.js`.
//!
//! Caller boundary: elements are identified by caller-chosen ids, and the
//! caller reads computed styles, applies the cleared properties
//! ([`TAKEOVER_CLEARED_PROPERTIES`]) to the backdrops a takeover reports,
//! and supplies relative-color support and resolution from
//! `relativeColorPolyfill.js`. The handoff decisions, the color-alpha
//! reading, and the dim math are the module's own. There is no direct
//! JavaScript unit test for this module; `tests/unit/android-back-layers.test.mjs`
//! only injects `HIDDEN_MODAL_BACKDROP` into the module under test. The
//! tests below are written from the branches of the source.

/// A backdrop's dim and blur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackdropStyle {
    pub background_color: String,
    pub backdrop_filter: String,
}

/// Fading a backdrop's opacity would crossfade a sharp and a blurred copy
/// of the page, which flickers on Android. Backdrops clear their dim and
/// blur instead.
///
/// Backdrops with CSS animations, such as FtPrompt's, paint their dim on
/// a `::before` layer that sets `--modal-backdrop-dim-layer`, and fade
/// its opacity. Chromium runs a CSS background-color animation on the
/// compositor through a paint worklet, which repaints the backdrop when
/// the animation starts and ends, and Android WebView can draw those
/// frames before the worklet has painted: the dim and the blur vanish
/// and the page flashes through.
///
/// JavaScript's frozen `HIDDEN_MODAL_BACKDROP` object; a fresh value here.
pub fn hidden_modal_backdrop() -> BackdropStyle {
    BackdropStyle {
        background_color: "transparent".to_string(),
        backdrop_filter: "blur(0)".to_string(),
    }
}

/// The alpha of a computed color, as the two patterns of the source read
/// it: a legacy `rgba(..., alpha)`, or a modern `... / alpha)` with an
/// optional percent sign. Anything else is opaque, except `transparent`.
/// A capture JavaScript's `Number` cannot read, such as `1.2.3`, is NaN.
pub fn color_alpha(color: &str) -> f64 {
    if let Some(alpha) = legacy_rgba_alpha(color) {
        return alpha;
    }
    if let Some(alpha) = modern_slash_alpha(color) {
        return alpha;
    }
    if color == "transparent" {
        0.0
    } else {
        1.0
    }
}

/// `/^rgba\(.*,\s*([\d.e+-]+)\)$/`: the capture cannot contain a comma,
/// so only the last comma can start it.
fn legacy_rgba_alpha(color: &str) -> Option<f64> {
    let inner = color.strip_prefix("rgba(")?.strip_suffix(')')?;
    let after_comma = &inner[inner.rfind(',')? + 1..];
    let capture = after_comma.trim_start();
    if capture.is_empty() || !capture.bytes().all(is_alpha_capture_byte) {
        return None;
    }
    Some(parse_js_number(capture))
}

/// `/\/\s*([\d.e+-]+)(%?)\s*\)$/`: the capture cannot contain a slash,
/// so only the last slash can start it.
fn modern_slash_alpha(color: &str) -> Option<f64> {
    let inner = color.strip_suffix(')')?;
    let after_slash = &inner[inner.rfind('/')? + 1..];
    let rest = after_slash.trim_start().trim_end();
    let (capture, percent) = match rest.strip_suffix('%') {
        Some(capture) => (capture, true),
        None => (rest, false),
    };
    if capture.is_empty() || !capture.bytes().all(is_alpha_capture_byte) {
        return None;
    }
    Some(parse_js_number(capture) / if percent { 100.0 } else { 1.0 })
}

fn is_alpha_capture_byte(byte: u8) -> bool {
    byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'+' | b'-')
}

fn parse_js_number(capture: &str) -> f64 {
    capture.parse().unwrap_or(f64::NAN)
}

/// The computed style of a backdrop's dim layer, its `::before` layer
/// that sets `--modal-backdrop-dim-layer`, if it has one. `opacity` is
/// the layer's computed opacity as a number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimLayer<'a> {
    pub display_none: bool,
    pub background_color: &'a str,
    pub opacity: f64,
}

/// The backdrop's current dim and blur, for the other end of a scripted
/// backdrop animation. Chromium only runs a background-color animation
/// on the compositor when no keyframe falls back to the element's own
/// style, and otherwise keeps the blur on the main thread too.
///
/// Without a dim layer the computed style stands. With one, the dim is
/// restated as a relative color at the layer's effective alpha, resolved
/// by `resolve_relative` where relative colors are unsupported, and
/// falling back to the layer's own color when resolution fails.
pub fn modal_backdrop_style(
    computed_background_color: &str,
    computed_backdrop_filter: &str,
    dim: Option<DimLayer>,
    supports_relative_colors: bool,
    resolve_relative: impl Fn(&str) -> Option<String>,
) -> BackdropStyle {
    let Some(dim) = dim else {
        return BackdropStyle {
            background_color: computed_background_color.to_string(),
            backdrop_filter: computed_backdrop_filter.to_string(),
        };
    };
    let alpha = if dim.display_none {
        0.0
    } else {
        color_alpha(dim.background_color) * dim.opacity
    };
    let color = format!(
        "rgb(from {} r g b / {})",
        dim.background_color,
        js_number_string(alpha)
    );
    BackdropStyle {
        background_color: if supports_relative_colors {
            color
        } else {
            resolve_relative(&color).unwrap_or_else(|| dim.background_color.to_string())
        },
        backdrop_filter: computed_backdrop_filter.to_string(),
    }
}

/// JavaScript's number-to-string for the alpha in a relative color,
/// including its exponent form outside the plain range.
fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value != 0.0 && !(1e-6..1e21).contains(&value.abs()) {
        let exponential = format!("{value:e}");
        return match exponential.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => exponential,
        };
    }
    format!("{value}")
}

/// The opacity that a backdrop's dim layer starts from to match `color`.
/// `dim_background_color` is the dim layer's computed background color,
/// or `None` when the backdrop has no dim layer.
pub fn modal_backdrop_dim_opacity(dim_background_color: Option<&str>, color: &str) -> f64 {
    let alpha = dim_background_color.map_or(0.0, color_alpha);
    if alpha > 0.0 {
        (color_alpha(color) / alpha).min(1.0)
    } else {
        0.0
    }
}

/// The properties a takeover clears on each leaving backdrop it takes
/// from, as (name, value, important). Important declarations override
/// the leave animation.
pub const TAKEOVER_CLEARED_PROPERTIES: [(&str, &str, bool); 3] = [
    ("background-color", "transparent", true),
    ("backdrop-filter", "none", true),
    ("--modal-backdrop-dim-display", "none", false),
];

/// What a takeover found: the entering backdrop's starting keyframe, or
/// `None` if no backdrop is leaving, and the leaving backdrops whose
/// dim and blur the caller clears with [`TAKEOVER_CLEARED_PROPERTIES`].
/// They paint nothing afterwards, so a later modal must not start from
/// them, and they are no longer tracked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeOver {
    pub from: Option<BackdropStyle>,
    pub cleared: Vec<usize>,
}

/// The backdrops that are animating out, in the order they started
/// leaving, as the JavaScript set holds them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LeavingBackdrops {
    ids: Vec<usize>,
}

impl LeavingBackdrops {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets a modal that opens while this backdrop animates out take it
    /// over. Tracking the same backdrop twice counts once, as in a set.
    pub fn track(&mut self, backdrop: usize) {
        if !self.ids.contains(&backdrop) {
            self.ids.push(backdrop);
        }
    }

    /// Call once the backdrop is removed.
    pub fn release(&mut self, backdrop: usize) {
        self.ids.retain(|id| *id != backdrop);
    }

    /// A menu sheet that opens a dialog closes as the dialog opens.
    /// Clearing one backdrop while the other builds up shows the page
    /// sharp in between, and fully so when a slow frame lets the first
    /// finish before the second starts. Instead, the entering backdrop
    /// starts from the leaving one's current dim and blur, and the
    /// leaving one stops painting them.
    ///
    /// `is_connected` and `style_of` read the leaving backdrops; the
    /// entering backdrop itself and any no longer connected stay
    /// tracked, as in JavaScript.
    pub fn take_over(
        &mut self,
        entering: usize,
        is_connected: impl Fn(usize) -> bool,
        style_of: impl Fn(usize) -> BackdropStyle,
    ) -> TakeOver {
        let mut from = None;
        let mut cleared = Vec::new();
        let mut remaining = Vec::new();
        for leaving in std::mem::take(&mut self.ids) {
            if leaving == entering || !is_connected(leaving) {
                remaining.push(leaving);
                continue;
            }
            if from.is_none() {
                from = Some(style_of(leaving));
            }
            cleared.push(leaving);
        }
        self.ids = remaining;
        TakeOver { from, cleared }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_backdrop_clears_dim_and_blur() {
        assert_eq!(
            hidden_modal_backdrop(),
            BackdropStyle {
                background_color: "transparent".to_string(),
                backdrop_filter: "blur(0)".to_string(),
            }
        );
    }

    #[test]
    fn color_alpha_reads_legacy_and_modern_forms() {
        assert_eq!(color_alpha("rgba(0, 0, 0, 0.48)"), 0.48);
        assert_eq!(color_alpha("rgba(0,0,0,1)"), 1.0);
        assert_eq!(color_alpha("rgb(0 0 0 / 0.48)"), 0.48);
        assert_eq!(color_alpha("rgb(0 0 0 / 48%)"), 0.48);
        assert_eq!(color_alpha("rgb(0 0 0 / 48% )"), 0.48);
        assert_eq!(color_alpha("transparent"), 0.0);
        assert_eq!(color_alpha("rgb(0, 0, 0)"), 1.0);
        assert_eq!(color_alpha("red"), 1.0);
        // Not anchored as a legacy color, and no slash alpha either.
        assert_eq!(color_alpha(" rgba(0, 0, 0, 0.5)"), 1.0);
        assert!(color_alpha("rgba(0, 0, 0, 1.2.3)").is_nan());
    }

    #[test]
    fn backdrop_style_without_a_dim_layer_is_the_computed_style() {
        let style = modal_backdrop_style("rgb(0, 0, 0)", "blur(8px)", None, true, |_| {
            panic!("not resolved")
        });
        assert_eq!(style.background_color, "rgb(0, 0, 0)");
        assert_eq!(style.backdrop_filter, "blur(8px)");
    }

    #[test]
    fn backdrop_style_restates_the_dim_at_its_effective_alpha() {
        let dim = DimLayer {
            display_none: false,
            background_color: "rgba(0, 0, 0, 0.6)",
            opacity: 0.8,
        };
        let style = modal_backdrop_style("transparent", "blur(8px)", Some(dim), true, |_| {
            panic!("not resolved")
        });
        assert_eq!(
            style.background_color,
            "rgb(from rgba(0, 0, 0, 0.6) r g b / 0.48)"
        );
        assert_eq!(style.backdrop_filter, "blur(8px)");

        // A hidden dim layer contributes no alpha.
        let hidden = DimLayer {
            display_none: true,
            ..dim
        };
        let style = modal_backdrop_style("transparent", "none", Some(hidden), true, |_| None);
        assert_eq!(
            style.background_color,
            "rgb(from rgba(0, 0, 0, 0.6) r g b / 0)"
        );
    }

    #[test]
    fn unsupported_relative_colors_are_resolved_or_fall_back() {
        let dim = DimLayer {
            display_none: false,
            background_color: "rgba(0, 0, 0, 0.6)",
            opacity: 1.0,
        };
        let resolved = modal_backdrop_style("transparent", "none", Some(dim), false, |color| {
            assert_eq!(color, "rgb(from rgba(0, 0, 0, 0.6) r g b / 0.6)");
            Some("rgba(0, 0, 0, 0.6)".to_string())
        });
        assert_eq!(resolved.background_color, "rgba(0, 0, 0, 0.6)");

        let fallback = modal_backdrop_style("transparent", "none", Some(dim), false, |_| None);
        assert_eq!(fallback.background_color, "rgba(0, 0, 0, 0.6)");
    }

    #[test]
    fn dim_opacity_matches_the_color_and_clamps() {
        assert_eq!(
            modal_backdrop_dim_opacity(Some("rgba(0, 0, 0, 0.6)"), "rgba(0, 0, 0, 0.3)"),
            0.5
        );
        assert_eq!(
            modal_backdrop_dim_opacity(Some("rgba(0, 0, 0, 0.6)"), "rgb(0, 0, 0)"),
            1.0
        );
        assert_eq!(modal_backdrop_dim_opacity(None, "rgb(0, 0, 0)"), 0.0);
        assert_eq!(
            modal_backdrop_dim_opacity(Some("transparent"), "rgb(0, 0, 0)"),
            0.0
        );
    }

    #[test]
    fn takeover_starts_from_the_first_leaving_backdrop_and_clears_them_all() {
        let mut leaving = LeavingBackdrops::new();
        leaving.track(1);
        leaving.track(2);
        leaving.track(2);
        leaving.track(3);
        let style = |id: usize| BackdropStyle {
            background_color: format!("color-{id}"),
            backdrop_filter: "blur(8px)".to_string(),
        };
        // 2 is the entering backdrop, 3 is no longer connected.
        let take_over = leaving.take_over(2, |id| id != 3, style);
        assert_eq!(take_over.from, Some(style(1)));
        assert_eq!(take_over.cleared, vec![1]);

        // 1 paints nothing now, so the next takeover starts from 2,
        // once it is connected again as a leaving backdrop.
        let take_over = leaving.take_over(9, |_| true, style);
        assert_eq!(take_over.from, Some(style(2)));
        assert_eq!(take_over.cleared, vec![2, 3]);

        let take_over = leaving.take_over(9, |_| true, style);
        assert_eq!(
            take_over,
            TakeOver {
                from: None,
                cleared: vec![]
            }
        );
    }

    #[test]
    fn release_forgets_a_leaving_backdrop() {
        let mut leaving = LeavingBackdrops::new();
        leaving.track(1);
        leaving.release(1);
        leaving.release(1);
        assert_eq!(
            leaving.take_over(2, |_| true, |_| panic!("no style read")),
            TakeOver {
                from: None,
                cleared: vec![]
            }
        );
    }
}
