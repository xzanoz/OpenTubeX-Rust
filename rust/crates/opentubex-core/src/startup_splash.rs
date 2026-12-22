//! The pure timing and geometry decisions of
//! `src/renderer/helpers/startupSplash.js` (`cacheStartupAppearance`,
//! `isStartupRevealPending`, `whenStartupSplashHidden`, and the
//! measurements inside `revealStartupSplash`): when deferred work
//! may run, how the `--motion-fast-spatial` value is read, and how
//! the cookie-shaped hole grows past the window corners.
//!
//! Caller boundary: DOM lookup and mutation, `localStorage`,
//! `getComputedStyle`, `CSS.supports`, animation, timers, and
//! event listeners stay with the caller, which supplies the
//! observed flags, sizes, and custom-property text. There is no
//! JavaScript unit test for this file, so the tests below follow
//! its code. Preserved quirks: a motion value with no space makes
//! the whole value its own easing, an unparseable or zero duration
//! falls back to 350ms, the reveal is done at 99% progress rather
//! than at the end of the spring's overshoot, and deferred work on
//! Capacitor waits two frames after the splash hides while desktop
//! runs it at once.

/// Matches `--motion-fast-spatial`; also the fallback duration.
pub const STARTUP_REVEAL_DURATION_MS: f64 = 350.0;
/// `localStorage` key for the cached startup appearance.
pub const STARTUP_APPEARANCE_KEY: &str = "opentubex-startup-appearance";
/// The event dispatched once the splash has revealed the app.
pub const STARTUP_SPLASH_HIDDEN_EVENT: &str = "startup-splash-hidden";
/// The attribute that removes the splash before the renderer runs.
pub const HIDE_STARTUP_SPLASH_ATTRIBUTE: &str = "data-hide-startup-splash";

/// The 9-sided cookie's innermost points lie 42% of its size from
/// its center; the margin covers the edges between them.
const COOKIE_INNER_RADIUS: f64 = 0.4;
/// After first reaching its target, the spring swings back to just
/// below it before it settles, so the window counts as uncovered
/// at this progress.
const UNCOVERED_PROGRESS: f64 = 0.99;

/// Whether deferred work still waits for a splash that was removed
/// before the renderer ran: it waits until the reveal that would
/// have happened.
pub fn waits_for_hidden_splash(hidden_revealed: bool, hide_attribute_present: bool) -> bool {
    !hidden_revealed && hide_attribute_present
}

/// `isStartupRevealPending`: a splash element still in the page, or
/// a hidden splash whose reveal is still owed.
pub fn is_startup_reveal_pending(
    splash_present: bool,
    hidden_revealed: bool,
    hide_attribute_present: bool,
) -> bool {
    splash_present || waits_for_hidden_splash(hidden_revealed, hide_attribute_present)
}

/// What `whenStartupSplashHidden` does with its callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupCallbackTiming {
    /// The reveal already happened; run now.
    Immediate,
    /// Register a one-time listener for the hidden event.
    WaitForHiddenEvent,
}

/// The first decision: run at once, or wait for the event.
pub fn startup_callback_timing(reveal_pending: bool) -> StartupCallbackTiming {
    if reveal_pending {
        StartupCallbackTiming::WaitForHiddenEvent
    } else {
        StartupCallbackTiming::Immediate
    }
}

/// What happens once the hidden event fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupAfterHidden {
    /// Run the callback right away: desktop always, and Capacitor
    /// when the page is hidden and paints no frames.
    RunNow,
    /// Yield two frames so the first uncovered paints land before
    /// deferred work contends for the main thread.
    YieldTwoFrames,
}

/// The post-event decision in `whenStartupSplashHidden`.
pub fn startup_after_hidden(is_capacitor: bool, document_hidden: bool) -> StartupAfterHidden {
    if !is_capacitor || document_hidden {
        StartupAfterHidden::RunNow
    } else {
        StartupAfterHidden::YieldTwoFrames
    }
}

/// Reads the `--motion-fast-spatial` value the way the source does:
/// the first space-separated token is the duration (`350ms`, or
/// `.35s` as the production minifier writes it) and the rest is
/// the easing. An unparseable or zero duration falls back to
/// [`STARTUP_REVEAL_DURATION_MS`], and an empty easing to
/// `ease-out`. With no space at all, the whole value is the easing.
pub fn parse_motion(motion: &str) -> (f64, String) {
    let time = motion.split(' ').next().unwrap_or("");
    let parsed = parse_float_prefix(time) * if time.ends_with("ms") { 1.0 } else { 1000.0 };
    let duration = if parsed == 0.0 || parsed.is_nan() {
        STARTUP_REVEAL_DURATION_MS
    } else {
        parsed
    };
    let easing = match motion.find(' ') {
        Some(index) => &motion[index + 1..],
        None => motion,
    };
    let easing = if easing.is_empty() {
        "ease-out".to_owned()
    } else {
        easing.to_owned()
    };
    (duration, easing)
}

/// `Number.parseFloat`: the longest numeric prefix, or NaN.
fn parse_float_prefix(text: &str) -> f64 {
    let text = text.trim_start();
    let bytes = text.as_bytes();
    let mut end = 0;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    if text[end..].starts_with("Infinity") {
        return if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits = true;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits = true;
        }
    }
    if !digits {
        return f64::NAN;
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exponent_end = end + 1;
        if exponent_end < bytes.len()
            && (bytes[exponent_end] == b'+' || bytes[exponent_end] == b'-')
        {
            exponent_end += 1;
        }
        let digits_start = exponent_end;
        while exponent_end < bytes.len() && bytes[exponent_end].is_ascii_digit() {
            exponent_end += 1;
        }
        if exponent_end > digits_start {
            end = exponent_end;
        }
    }
    text[..end].parse().unwrap_or(f64::NAN)
}

/// The `--splash-cookie` polygon points, recentered so each
/// coordinate is relative to the splash center: the source matches
/// `(-?[\d.]+)%\s+(-?[\d.]+)%` pairs and maps `x / 100 - 0.5`.
pub fn cookie_points(css: &str) -> Vec<(f64, f64)> {
    let bytes = css.as_bytes();
    let mut points = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match parse_cookie_pair(css, index) {
            Some((point, next)) => {
                points.push(point);
                index = next;
            }
            None => index += 1,
        }
    }
    points
}

fn parse_cookie_number(css: &str, start: usize) -> Option<(f64, usize)> {
    let bytes = css.as_bytes();
    let mut end = start;
    if end < bytes.len() && bytes[end] == b'-' {
        end += 1;
    }
    let digits_start = end;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
        end += 1;
    }
    if end == digits_start || end >= bytes.len() || bytes[end] != b'%' {
        return None;
    }
    // `[\d.]+` also matches text like `..`, which Number() reads as NaN.
    let value = css[start..end].parse::<f64>().unwrap_or(f64::NAN);
    Some((value, end + 1))
}

fn parse_cookie_pair(css: &str, start: usize) -> Option<((f64, f64), usize)> {
    let (x, after_x) = parse_cookie_number(css, start)?;
    let bytes = css.as_bytes();
    let mut index = after_x;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index == after_x {
        return None;
    }
    let (y, after_y) = parse_cookie_number(css, index)?;
    Some(((x / 100.0 - 0.5, y / 100.0 - 0.5), after_y))
}

/// Whether the cookie clip path is used: more than two points and
/// `path(evenodd, ...)` support; otherwise the splash just fades.
pub fn use_cookie_clip(point_count: usize, supports_evenodd_path: bool) -> bool {
    point_count > 2 && supports_evenodd_path
}

/// The hole size at which even the cookie's innermost points pass
/// the window corners.
pub fn cookie_hole_size(width: f64, height: f64) -> f64 {
    width.hypot(height) / 2.0 / COOKIE_INNER_RADIUS
}

/// The even-odd clip path for a hole of `hole_size`: an outer
/// rectangle leaving room for the window to grow, then the cookie
/// polygon around the splash center, coordinates to one decimal.
pub fn cookie_clip_path(
    width: f64,
    height: f64,
    size: f64,
    points: &[(f64, f64)],
    hole_size: f64,
) -> String {
    let center_x = width / 2.0;
    let center_y = height / 2.0;
    let outer = format!(
        "M{} {}H{}V{}H{}Z",
        -size,
        -size,
        width + size,
        height + size,
        -size
    );
    let hole = points
        .iter()
        .map(|(x, y)| {
            format!(
                "{:.1} {:.1}",
                center_x + x * hole_size,
                center_y + y * hole_size
            )
        })
        .collect::<Vec<_>>()
        .join("L");
    format!("path(evenodd, \"{outer}M{hole}Z\")")
}

/// Whether the reveal finishes immediately instead of animating:
/// a hidden page, or reduced motion.
pub fn finish_reveal_immediately(document_hidden: bool, reduced_motion: bool) -> bool {
    document_hidden || reduced_motion
}

/// Whether the growing hole has uncovered the window.
pub fn reveal_uncovered(progress: f64) -> bool {
    progress >= UNCOVERED_PROGRESS
}

/// The progress indicator's fade duration, in milliseconds.
pub const PROGRESS_FADE_MS: f64 = 120.0;
/// The fallback whole-splash fade when the cookie path is unused.
pub const FALLBACK_FADE_MS: f64 = 250.0;

/// The tonal cookie's opacity fade: 40% of the reveal duration.
pub fn shape_fade_ms(duration_ms: f64) -> f64 {
    duration_ms * 0.4
}

/// The safety timeout that finishes the reveal regardless.
pub fn reveal_timeout_ms(duration_ms: f64) -> f64 {
    duration_ms + 100.0
}

/// The shape's final scale, growing with the hole.
pub fn shape_final_scale(size: f64, shape_offset_width: f64) -> f64 {
    size / shape_offset_width
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_covers_present_and_hidden_splashes() {
        assert!(is_startup_reveal_pending(true, true, false));
        assert!(is_startup_reveal_pending(false, false, true));
        assert!(!is_startup_reveal_pending(false, true, true));
        assert!(!is_startup_reveal_pending(false, false, false));
    }

    #[test]
    fn callback_waits_then_desktop_runs_at_once() {
        assert_eq!(
            startup_callback_timing(true),
            StartupCallbackTiming::WaitForHiddenEvent
        );
        assert_eq!(
            startup_callback_timing(false),
            StartupCallbackTiming::Immediate
        );
        assert_eq!(
            startup_after_hidden(false, false),
            StartupAfterHidden::RunNow
        );
        assert_eq!(startup_after_hidden(true, true), StartupAfterHidden::RunNow);
        assert_eq!(
            startup_after_hidden(true, false),
            StartupAfterHidden::YieldTwoFrames
        );
    }

    #[test]
    fn motion_parsing_handles_ms_seconds_and_fallbacks() {
        assert_eq!(
            parse_motion("350ms cubic-bezier(0, 0, 0, 1)"),
            (350.0, "cubic-bezier(0, 0, 0, 1)".to_owned())
        );
        assert_eq!(parse_motion(".35s ease-out").0, 350.0);
        assert_eq!(parse_motion("").0, STARTUP_REVEAL_DURATION_MS);
        assert_eq!(parse_motion("0s linear").0, STARTUP_REVEAL_DURATION_MS);
        assert_eq!(parse_motion("nonsense linear").1, "linear");
    }

    #[test]
    fn motion_without_space_is_its_own_easing() {
        assert_eq!(parse_motion("350ms"), (350.0, "350ms".to_owned()));
        assert_eq!(parse_motion("350ms "), (350.0, "ease-out".to_owned()));
    }

    #[test]
    fn cookie_points_recenter_and_need_three_for_clip() {
        let points = cookie_points("polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%)");
        assert_eq!(
            points,
            vec![(0.0, -0.5), (0.5, 0.0), (0.0, 0.5), (-0.5, 0.0)]
        );
        assert!(use_cookie_clip(points.len(), true));
        assert!(!use_cookie_clip(2, true));
        assert!(!use_cookie_clip(9, false));
    }

    #[test]
    fn hole_geometry_and_clip_path() {
        // A 600x800 window: half the diagonal is 500, over 0.4.
        assert_eq!(cookie_hole_size(600.0, 800.0), 1250.0);
        let clip = cookie_clip_path(600.0, 800.0, 1250.0, &[(0.0, -0.5), (0.5, 0.0)], 100.0);
        assert_eq!(
            clip,
            "path(evenodd, \"M-1250 -1250H1850V2050H-1250ZM300.0 350.0L350.0 400.0Z\")"
        );
        assert!(reveal_uncovered(0.99));
        assert!(!reveal_uncovered(0.98));
        assert_eq!(shape_fade_ms(350.0), 140.0);
        assert_eq!(reveal_timeout_ms(350.0), 450.0);
    }
}
