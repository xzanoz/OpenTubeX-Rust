//! Port of `src/renderer/helpers/motionTiming.js`.
//!
//! The caller reads the spring motion token from `themes.css`
//! (`getComputedStyle(document.body).getPropertyValue(token)`), passes
//! whether reduced motion is enabled, and answers the
//! `CSS.supports('transition-timing-function', easing)` check through
//! `easing_supported`, which is only called for an easing the token
//! actually names. There is no direct JavaScript unit test for this
//! module; `tests/unit/mobile-sheet-presentation.test.mjs` stubs it.
//! The tests below are written from the branches of the source.

/// Web Animations timing read from a motion token.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionTiming {
    pub duration: f64,
    pub easing: String,
}

/// Reads a spring motion token as Web Animations timing. WebViews
/// without `linear()` easing support keep the given fallback, and
/// reduced motion turns the animation off.
pub fn motion_timing(
    reduced_motion: bool,
    token_value: &str,
    fallback_duration: f64,
    fallback_easing: &str,
    easing_supported: impl Fn(&str) -> bool,
) -> MotionTiming {
    if reduced_motion {
        return MotionTiming {
            duration: 0.0,
            easing: "linear".to_owned(),
        };
    }
    let fallback = || MotionTiming {
        duration: fallback_duration,
        easing: fallback_easing.to_owned(),
    };
    let Some((duration, easing)) = parse_token(token_value) else {
        return fallback();
    };
    if !easing_supported(easing) {
        return fallback();
    }
    MotionTiming {
        // `Number(duration)` in JavaScript: a token like `1.2.3ms`
        // matches the pattern and yields `NaN`, not the fallback.
        duration: duration.parse().unwrap_or(f64::NAN),
        easing: easing.to_owned(),
    }
}

/// The `/^([\d.]+)ms\s+(.+)$/` match on the trimmed token value.
fn parse_token(token_value: &str) -> Option<(&str, &str)> {
    let value = token_value.trim_matches(is_js_whitespace);
    let duration_len = value
        .bytes()
        .take_while(|byte| byte.is_ascii_digit() || *byte == b'.')
        .count();
    if duration_len == 0 {
        return None;
    }
    let (duration, rest) = value.split_at(duration_len);
    let rest = rest.strip_prefix("ms")?;
    // `\s+` is greedy, and the trimmed value ends with a
    // non-whitespace character, so the easing starts after all of it.
    let easing = rest.trim_start_matches(is_js_whitespace);
    if easing.len() == rest.len()
        || easing.is_empty()
        || easing.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
    {
        return None;
    }
    Some((duration, easing))
}

/// The characters JavaScript's `\s` and `String.prototype.trim` match.
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn timing(token_value: &str, supported: bool) -> MotionTiming {
        motion_timing(false, token_value, 200.0, "ease", |_| supported)
    }

    #[test]
    fn reduced_motion_turns_the_animation_off() {
        let checked = Cell::new(false);
        let result = motion_timing(true, "300ms linear(0, 1)", 200.0, "ease", |_| {
            checked.set(true);
            true
        });
        assert_eq!(
            result,
            MotionTiming {
                duration: 0.0,
                easing: "linear".to_owned()
            }
        );
        assert!(!checked.get());
    }

    #[test]
    fn a_supported_token_gives_its_duration_and_easing() {
        assert_eq!(
            timing(" 300ms linear(0, 0.5, 1) ", true),
            MotionTiming {
                duration: 300.0,
                easing: "linear(0, 0.5, 1)".to_owned()
            }
        );
        assert_eq!(timing(".5ms\tease-out", true).duration, 0.5);
        assert_eq!(timing("1.ms ease", true).duration, 1.0);
    }

    #[test]
    fn an_unsupported_easing_keeps_the_fallback() {
        assert_eq!(
            timing("300ms linear(0, 1)", false),
            MotionTiming {
                duration: 200.0,
                easing: "ease".to_owned()
            }
        );
    }

    #[test]
    fn values_outside_the_pattern_keep_the_fallback_without_a_check() {
        for value in [
            "",
            "300ms",
            "300ms ",
            "300 msease",
            "ms ease",
            "-300ms ease",
            "300s ease",
            "300ms ease\nout",
            "var(--spring)",
        ] {
            let checked = Cell::new(false);
            let result = motion_timing(false, value, 200.0, "ease", |_| {
                checked.set(true);
                true
            });
            assert_eq!(result.duration, 200.0, "{value:?}");
            assert_eq!(result.easing, "ease", "{value:?}");
            assert!(!checked.get(), "{value:?}");
        }
    }

    #[test]
    fn a_malformed_duration_number_is_nan_like_in_javascript() {
        // `1.2.3` and `.` match `[\d.]+`, so `Number(...)` decides.
        assert!(timing("1.2.3ms ease", true).duration.is_nan());
        assert!(timing(".ms ease", true).duration.is_nan());
    }
}
