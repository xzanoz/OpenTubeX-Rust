//! Port of the pure logic in `src/renderer/helpers/utilityWindowMorph.js`.
//!
//! Caller boundary: the DOM, Vue transition hooks, the Web Animations
//! calls, reduced-motion and animation-speed settings, and the timers stay
//! with the caller. This module computes the collapsed keyframe from the
//! rectangles the caller measured, picks the settings window's icon button,
//! and decides what a morph may do. There are no JavaScript unit tests for
//! this file; the tests below follow the branches of the source.

/// The animation ID the morph runs under. Detached windows no longer report
/// their animations, so the caller keeps them by element to cancel later.
pub const MORPH_ANIMATION_ID: &str = "utility-window-morph";

/// How long opening waits for the morph to start. The async window renders
/// after its chunk loads on the first open.
pub const MORPH_START_TIMEOUT_MS: u64 = 1_000;

/// The morph's duration and easing; transform and opacity run on the
/// compositor, so it stays smooth while the main thread renders or tears
/// down the window.
pub const MORPH_DURATION_MS: u64 = 260;
pub const MORPH_EASING: &str = "cubic-bezier(0.2, 0.8, 0.2, 1)";

/// A measured rectangle, as `getBoundingClientRect` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// One morph keyframe.
#[derive(Clone, Debug, PartialEq)]
pub struct MorphKeyframe {
    pub transform: String,
    pub opacity: f64,
}

/// The keyframe the window collapses to: centered on the button and scaled
/// to its width, or, without a visible button, the regular window
/// transition's start. The caller passes `None` for a button with no client
/// rectangles, as `getVisibleRect` does.
pub fn collapsed_keyframe(element: Rect, button: Option<Rect>) -> MorphKeyframe {
    let Some(button) = button else {
        return MorphKeyframe {
            transform: "translateY(8px) scale(0.98)".to_owned(),
            opacity: 0.0,
        };
    };
    let x = button.left + button.width / 2.0 - element.left - element.width / 2.0;
    let y = button.top + button.height / 2.0 - element.top - element.height / 2.0;
    MorphKeyframe {
        transform: format!(
            "translate({}px, {}px) scale({})",
            js_number(x),
            js_number(y),
            js_number(button.width / element.width)
        ),
        opacity: 0.0,
    }
}

/// The expanded keyframe a morph opens to and closes from.
pub fn expanded_keyframe() -> MorphKeyframe {
    MorphKeyframe {
        transform: "none".to_owned(),
        opacity: 1.0,
    }
}

/// The two keyframes in play order: opening runs collapsed to expanded,
/// closing (`reverse`) expanded to collapsed.
pub fn morph_keyframes(reverse: bool, collapsed: MorphKeyframe) -> [MorphKeyframe; 2] {
    if reverse {
        [expanded_keyframe(), collapsed]
    } else {
        [collapsed, expanded_keyframe()]
    }
}

/// The animation fill mode: a closing window must stay collapsed until Vue
/// removes it.
pub fn morph_fill_mode(reverse: bool) -> &'static str {
    if reverse {
        "forwards"
    } else {
        "none"
    }
}

/// Which icon button a settings view morphs from, by its
/// `data-settings-window-icon` value. The About view has none; the TV
/// layout hides the header with its buttons and shows its rail's instead,
/// which the caller finds among the matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsWindowIcon {
    Downloads,
    Settings,
}

impl SettingsWindowIcon {
    pub fn as_str(self) -> &'static str {
        match self {
            SettingsWindowIcon::Downloads => "downloads",
            SettingsWindowIcon::Settings => "settings",
        }
    }
}

pub fn settings_window_icon(view: Option<&str>) -> Option<SettingsWindowIcon> {
    match view {
        Some("about") => None,
        Some("downloads") => Some(SettingsWindowIcon::Downloads),
        _ => Some(SettingsWindowIcon::Settings),
    }
}

/// Which of the matching buttons to morph from, given whether each has
/// client rectangles: the first visible one, else the first, else none.
pub fn choose_icon_button(visible: &[bool]) -> Option<usize> {
    if visible.is_empty() {
        None
    } else {
        Some(visible.iter().position(|&v| v).unwrap_or(0))
    }
}

/// Whether a morph is created at all: reduced motion skips it, and the
/// window still switches to the morph hooks and back around the update.
pub fn should_create_morph(reduced_motion: bool) -> bool {
    !reduced_motion
}

/// What playing a morph does when its hook fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphPlayDecision {
    /// Run the animation.
    Play,
    /// This morph is still the active one but its element is gone: settle
    /// it with no animation and finish the transition.
    SettleWithoutAnimation,
    /// A later morph took over: just finish the transition. Hooks from an
    /// earlier morph, such as a window that finished loading after its
    /// morph timed out, must not settle a later one.
    FinishOnly,
}

pub fn morph_play_decision(
    active_is_this_morph: bool,
    element_connected: bool,
) -> MorphPlayDecision {
    if active_is_this_morph && element_connected {
        MorphPlayDecision::Play
    } else if active_is_this_morph {
        MorphPlayDecision::SettleWithoutAnimation
    } else {
        MorphPlayDecision::FinishOnly
    }
}

/// The active morph after one finishes: cleared only when it is still the
/// active one, so a morph that was replaced stays replaced. Morphs are
/// identified by a caller-assigned number.
pub fn clear_active_morph(active: Option<u64>, finished: u64) -> Option<u64> {
    if active == Some(finished) {
        None
    } else {
        active
    }
}

/// A number as JavaScript writes it in a template string, for the transform
/// values above: no trailing `.0`, `-0` as `0`, and exponent form outside
/// the range JavaScript prints in full.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let magnitude = value.abs();
    if !(1e-6..1e21).contains(&magnitude) {
        // Rust writes 1.5e21 and 1.5e-7; JavaScript writes 1.5e+21 and
        // 1.5e-7.
        let text = format!("{value:e}");
        return match text.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => text,
        };
    }
    format!("{value}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f64, top: f64, width: f64, height: f64) -> Rect {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn collapsed_keyframe_centers_on_the_button() {
        // Button center (120, 70), element center (300, 250), scale 40/400.
        let keyframe = collapsed_keyframe(
            rect(100.0, 50.0, 400.0, 400.0),
            Some(rect(100.0, 50.0, 40.0, 40.0)),
        );
        assert_eq!(keyframe.transform, "translate(-180px, -180px) scale(0.1)");
        assert_eq!(keyframe.opacity, 0.0);

        // Fractional geometry keeps its fractions, as CSS pixels do.
        let keyframe = collapsed_keyframe(
            rect(0.0, 0.0, 300.0, 200.0),
            Some(rect(10.5, 20.25, 33.0, 33.0)),
        );
        assert_eq!(
            keyframe.transform,
            "translate(-123px, -63.25px) scale(0.11)"
        );
    }

    #[test]
    fn collapsed_keyframe_without_a_button_falls_back() {
        let keyframe = collapsed_keyframe(rect(0.0, 0.0, 400.0, 400.0), None);
        assert_eq!(keyframe.transform, "translateY(8px) scale(0.98)");
        assert_eq!(keyframe.opacity, 0.0);
    }

    #[test]
    fn keyframe_order_and_fill_follow_direction() {
        let collapsed = collapsed_keyframe(rect(0.0, 0.0, 100.0, 100.0), None);
        let opening = morph_keyframes(false, collapsed.clone());
        assert_eq!(opening[0], collapsed);
        assert_eq!(opening[1], expanded_keyframe());
        let closing = morph_keyframes(true, collapsed.clone());
        assert_eq!(closing[0], expanded_keyframe());
        assert_eq!(closing[1], collapsed);
        assert_eq!(morph_fill_mode(false), "none");
        assert_eq!(morph_fill_mode(true), "forwards");
    }

    #[test]
    fn settings_views_pick_their_icon_button() {
        assert_eq!(settings_window_icon(Some("about")), None);
        assert_eq!(
            settings_window_icon(Some("downloads")),
            Some(SettingsWindowIcon::Downloads)
        );
        assert_eq!(
            settings_window_icon(Some("general")),
            Some(SettingsWindowIcon::Settings)
        );
        assert_eq!(
            settings_window_icon(None),
            Some(SettingsWindowIcon::Settings)
        );
        assert_eq!(SettingsWindowIcon::Downloads.as_str(), "downloads");
        assert_eq!(SettingsWindowIcon::Settings.as_str(), "settings");

        assert_eq!(choose_icon_button(&[]), None);
        assert_eq!(choose_icon_button(&[false, true, true]), Some(1));
        assert_eq!(choose_icon_button(&[false, false]), Some(0));
        assert_eq!(choose_icon_button(&[true]), Some(0));
    }

    #[test]
    fn morph_guards_follow_the_source() {
        assert!(should_create_morph(false));
        assert!(!should_create_morph(true));
        assert_eq!(morph_play_decision(true, true), MorphPlayDecision::Play);
        assert_eq!(
            morph_play_decision(true, false),
            MorphPlayDecision::SettleWithoutAnimation
        );
        assert_eq!(
            morph_play_decision(false, true),
            MorphPlayDecision::FinishOnly
        );
        assert_eq!(
            morph_play_decision(false, false),
            MorphPlayDecision::FinishOnly
        );
        assert_eq!(clear_active_morph(Some(3), 3), None);
        assert_eq!(clear_active_morph(Some(4), 3), Some(4));
        assert_eq!(clear_active_morph(None, 3), None);
    }

    #[test]
    fn numbers_format_as_javascript_writes_them() {
        assert_eq!(js_number(0.0), "0");
        assert_eq!(js_number(-0.0), "0");
        assert_eq!(js_number(8.0), "8");
        assert_eq!(js_number(0.98), "0.98");
        assert_eq!(js_number(-63.25), "-63.25");
        assert_eq!(js_number(f64::NAN), "NaN");
        assert_eq!(js_number(f64::INFINITY), "Infinity");
        assert_eq!(js_number(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(js_number(1.5e21), "1.5e+21");
        assert_eq!(js_number(1.5e-7), "1.5e-7");
        assert_eq!(js_number(0.000001), "0.000001");
    }
}
