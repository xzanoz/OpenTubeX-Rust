//! Port of the pure logic in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/CaptionTiming.js`:
//! the caption offset field, its step buttons, and the menu strings.
//!
//! Caller boundary: the DOM, shaka-player elements, overlay scrollbars,
//! focus, and translation stay with the caller, which owns the current
//! offset through its `getOffset`/`setOffset` pair. This module
//! computes the next offset, whether typed input counts, what the
//! field shows, and which label each control carries.

/// The step buttons move the offset by this many seconds; the number
/// field uses the same step.
pub const STEP_SECONDS: f64 = 0.1;

/// JavaScript `Math.round`: halves round toward positive infinity, so
/// `Math.round(-1.5)` is `-1`, and a negative input that rounds to
/// zero gives `-0`. `NaN` and infinities pass through.
pub fn js_round(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let rounded = (value + 0.5).floor();
    if rounded == 0.0 && value.is_sign_negative() {
        -0.0
    } else {
        rounded
    }
}

/// One step-button press: add the amount, then round to milliseconds
/// so repeated steps do not accumulate floating point error. Only the
/// step operation rounds; a typed offset keeps its full precision.
pub fn adjusted_offset(current: f64, amount: f64) -> f64 {
    js_round((current + amount) * 1000.0) / 1000.0
}

/// The Earlier button.
pub fn earlier_offset(current: f64) -> f64 {
    adjusted_offset(current, -STEP_SECONDS)
}

/// The Later button.
pub fn later_offset(current: f64) -> f64 {
    adjusted_offset(current, STEP_SECONDS)
}

/// What one `input` event on the offset field does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputOutcome {
    /// A finite number: apply it, mark the field valid.
    Apply(f64),
    /// Empty, unparsable, or infinite (`valueAsNumber` is `NaN` or an
    /// infinity): mark the field invalid, leave the offset alone.
    Reject,
}

impl InputOutcome {
    /// The `aria-invalid` value the field gets either way.
    pub fn aria_invalid(&self) -> &'static str {
        match self {
            InputOutcome::Apply(_) => "false",
            InputOutcome::Reject => "true",
        }
    }
}

/// Classify the field's `valueAsNumber`.
pub fn on_input(value_as_number: f64) -> InputOutcome {
    if value_as_number.is_finite() {
        InputOutcome::Apply(value_as_number)
    } else {
        InputOutcome::Reject
    }
}

/// The reset button is disabled exactly at a zero offset. `-0` counts
/// as zero; `NaN` does not.
pub fn reset_disabled(offset: f64) -> bool {
    offset == 0.0
}

/// `String(offset)` as the field shows it after an update: whole
/// numbers without a decimal point, `-0` as `0`, and JavaScript's
/// exponent form outside `[1e-6, 1e21)`.
pub fn offset_display(offset: f64) -> String {
    if offset.is_nan() {
        return "NaN".to_string();
    }
    if offset.is_infinite() {
        return if offset > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_string();
    }
    if offset == 0.0 {
        return "0".to_string();
    }
    let magnitude = offset.abs();
    if !(1e-6..1e21).contains(&magnitude) {
        // Rust writes `1.5e-7` and `1e21`; JavaScript writes the
        // positive exponent with an explicit plus: `1e+21`.
        let text = format!("{offset:e}");
        return match text.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => text,
        };
    }
    format!("{offset}")
}

/// A `captionTimingChanged` event: while the user is typing in the
/// field only the reset button refreshes, so the text being edited is
/// not overwritten; otherwise the field re-reads the offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingChangedAction {
    RefreshResetOnly,
    RefreshField,
}

pub fn on_timing_changed(field_focused: bool) -> TimingChangedAction {
    if field_focused {
        TimingChangedAction::RefreshResetOnly
    } else {
        TimingChangedAction::RefreshField
    }
}

/// A reset press: zero the offset and refresh the field. Focus moves
/// to the field only when the press came from the keyboard
/// (`:focus-visible`), so touch presses do not open a keyboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResetAction {
    pub new_offset: f64,
    pub focus_field: bool,
}

pub fn on_reset(focus_visible: bool) -> ResetAction {
    ResetAction {
        new_offset: 0.0,
        focus_field: focus_visible,
    }
}

/// Classes on the menu element: the shared shaka classes plus the
/// submenu or settings-menu variant.
pub fn menu_classes(is_sub_menu: bool) -> [&'static str; 5] {
    [
        "shaka-no-propagation",
        "shaka-show-controls-on-mouse-over",
        "shaka-hidden",
        "ft-caption-timing-menu",
        if is_sub_menu {
            "shaka-sub-menu"
        } else {
            "shaka-settings-menu"
        },
    ]
}

/// Icons the controls are built with, in construction order: the
/// action button, reset, earlier, later.
pub const ICONS: [&str; 4] = ["clock", "arrow-rotate-left", "minus", "plus"];

/// Translation keys for every label, refreshed on `localeChanged`.
/// The back button's accessible name is shaka's own `BACK` string,
/// resolved through its localization instead of these keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptionTimingStrings {
    pub title: &'static str,
    pub action: &'static str,
    pub offset: &'static str,
    pub hint: &'static str,
    pub earlier: &'static str,
    pub later: &'static str,
    pub reset: &'static str,
    pub back_aria: &'static str,
}

pub const STRINGS: CaptionTimingStrings = CaptionTimingStrings {
    title: "Video.Player.Caption Timing.Caption Timing",
    action: "Video.Player.Caption Timing.Adjust Timing",
    offset: "Video.Player.Caption Timing.Offset",
    hint: "Video.Player.Caption Timing.Hint",
    earlier: "Video.Player.Caption Timing.Earlier",
    later: "Video.Player.Caption Timing.Later",
    reset: "Video.Player.Caption Timing.Reset",
    back_aria: "BACK",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_round_to_milliseconds() {
        assert_eq!(later_offset(0.0), 0.1);
        assert_eq!(later_offset(0.1), 0.2);
        assert_eq!(earlier_offset(0.2), 0.1);
        assert_eq!(earlier_offset(0.0), -0.1);
        // Ten steps land exactly on 1, no 0.9999999999999999 drift.
        let mut offset = 0.0;
        for _ in 0..10 {
            offset = later_offset(offset);
        }
        assert_eq!(offset, 1.0);
        // A typed offset with more precision keeps it through a step
        // only at millisecond granularity, as the original rounds.
        assert_eq!(later_offset(0.1234), 0.223);
    }

    #[test]
    fn js_round_halves_go_toward_positive_infinity() {
        assert_eq!(js_round(1.5), 2.0);
        assert_eq!(js_round(-1.5), -1.0);
        assert_eq!(js_round(2.5), 3.0);
        assert!(js_round(-0.4).is_sign_negative());
        assert_eq!(js_round(-0.4), 0.0);
        assert!(js_round(f64::NAN).is_nan());
        assert_eq!(js_round(f64::INFINITY), f64::INFINITY);
    }

    #[test]
    fn typed_input_applies_only_when_finite() {
        assert_eq!(on_input(1.25), InputOutcome::Apply(1.25));
        assert_eq!(on_input(-0.0), InputOutcome::Apply(-0.0));
        assert_eq!(on_input(f64::NAN), InputOutcome::Reject);
        assert_eq!(on_input(f64::INFINITY), InputOutcome::Reject);
        assert_eq!(on_input(f64::NEG_INFINITY), InputOutcome::Reject);
        assert_eq!(on_input(0.0).aria_invalid(), "false");
        assert_eq!(on_input(f64::NAN).aria_invalid(), "true");
    }

    #[test]
    fn reset_disables_exactly_at_zero() {
        assert!(reset_disabled(0.0));
        assert!(reset_disabled(-0.0));
        assert!(!reset_disabled(0.1));
        assert!(!reset_disabled(f64::NAN));
    }

    #[test]
    fn field_display_matches_javascript_number_strings() {
        assert_eq!(offset_display(0.0), "0");
        assert_eq!(offset_display(-0.0), "0");
        assert_eq!(offset_display(2.0), "2");
        assert_eq!(offset_display(-1.5), "-1.5");
        assert_eq!(offset_display(0.30000000000000004), "0.30000000000000004");
        assert_eq!(offset_display(f64::NAN), "NaN");
        assert_eq!(offset_display(f64::INFINITY), "Infinity");
        assert_eq!(offset_display(1e21), "1e+21");
        assert_eq!(offset_display(1.5e-7), "1.5e-7");
        assert_eq!(offset_display(0.000001), "0.000001");
    }

    #[test]
    fn change_events_and_reset_focus() {
        assert_eq!(
            on_timing_changed(true),
            TimingChangedAction::RefreshResetOnly
        );
        assert_eq!(on_timing_changed(false), TimingChangedAction::RefreshField);
        assert_eq!(
            on_reset(true),
            ResetAction {
                new_offset: 0.0,
                focus_field: true
            }
        );
        assert!(!on_reset(false).focus_field);
    }

    #[test]
    fn menu_variant_class_and_strings() {
        assert_eq!(menu_classes(true)[4], "shaka-sub-menu");
        assert_eq!(menu_classes(false)[4], "shaka-settings-menu");
        assert_eq!(ICONS[0], "clock");
        assert_eq!(STRINGS.back_aria, "BACK");
    }
}
