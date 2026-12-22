//! Port of the pure logic in
//! `src/renderer/components/FtPanelResizeHandle/FtPanelResizeHandle.vue`.
//!
//! Caller boundary: the DOM button, pointer capture, computed styles,
//! `requestAnimationFrame`, the viewport height lookup, Vue watchers and
//! lifecycle, and writing the CSS property stay with the caller. This
//! module holds when the handle is active, the height measurement and
//! clamping math, the drag session decisions, and the keyboard steps.

/// The property the panel's CSS reads its resized height from.
pub const SIZE_PROPERTY: &str = "--panel-resize-size";
/// Height change per arrow key press, in CSS pixels.
pub const KEYBOARD_STEP: f64 = 20.0;
/// Default of the `min` prop, in CSS pixels.
pub const DEFAULT_MIN: f64 = 120.0;
/// Attribute marking the scroller whose overlay scrollbar ends above
/// the handle.
pub const SCROLLER_ATTRIBUTE: &str = "data-panel-resize";
/// Root class of the handle button.
pub const ROOT_CLASS: &str = "panelResizeHandle";
/// Extra root class while a drag session is running.
pub const RESIZING_CLASS: &str = "resizing";
/// Class of the glyph span inside the button.
pub const GLYPH_CLASS: &str = "panelResizeGlyph";

fn js_max(a: f64, b: f64) -> f64 {
    // `Math.max` propagates NaN, unlike `f64::max`.
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a >= b {
        a
    } else {
        b
    }
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a <= b {
        a
    } else {
        b
    }
}

/// `Math.round`: halves round toward positive infinity, unlike
/// `f64::round`, which rounds halves away from zero.
pub fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The `active` computed: a target is rendered, the handle is not
/// disabled, and the phone panel is not enabled. The injected
/// `phonePanelEnabled` may be absent (`None`).
pub fn active(has_target: bool, disabled: bool, phone_panel_enabled: Option<bool>) -> bool {
    has_target && !disabled && !phone_panel_enabled.unwrap_or(false)
}

/// Whether the scroller (`scroller ?? target`, resolved by the caller)
/// gets the `data-panel-resize` attribute: it exists and the handle is
/// active.
pub fn marks_scroller(has_scroller: bool, is_active: bool) -> bool {
    has_scroller && is_active
}

/// The target's current height in the box its height properties apply
/// to. `extras` are the parsed padding and border widths in source
/// order; each is `Number.parseFloat(...) || 0`, so NaN counts as 0.
/// They are only subtracted when the box sizing is not `border-box`.
pub fn measure(rect_height: f64, border_box: bool, extras: [f64; 4]) -> f64 {
    let mut height = rect_height;
    if !border_box {
        for extra in extras {
            height -= if extra.is_nan() { 0.0 } else { extra };
        }
    }
    height
}

/// `clamp`: at least `min`, at most the viewport height, but the upper
/// bound never drops below `min` on a short viewport.
pub fn clamp(height: f64, min: f64, viewport_height: f64) -> f64 {
    js_min(js_max(height, min), js_max(min, viewport_height))
}

/// A running drag session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Session {
    pub pointer_id: i64,
    pub start_y: f64,
    pub start_size: f64,
    pub size: f64,
}

/// Whether a pointerdown starts a session: no session is running, the
/// pointer is primary, it is the main button (`button === 0`), and a
/// target exists.
pub fn can_start(session_running: bool, is_primary: bool, button: i64, has_target: bool) -> bool {
    !session_running && is_primary && button == 0 && has_target
}

/// Starts a session at the measured size.
pub fn start_session(pointer_id: i64, start_y: f64, start_size: f64) -> Session {
    Session {
        pointer_id,
        start_y,
        start_size,
        size: start_size,
    }
}

/// Applies a pointermove: only the session's own pointer moves it, and
/// the live size is the start size plus the vertical travel, clamped.
/// Returns the new live size, or `None` for another pointer.
pub fn pointer_move(
    session: &mut Session,
    pointer_id: i64,
    client_y: f64,
    min: f64,
    viewport_height: f64,
) -> Option<f64> {
    if session.pointer_id != pointer_id {
        return None;
    }
    session.size = clamp(
        session.start_size + client_y - session.start_y,
        min,
        viewport_height,
    );
    Some(session.size)
}

/// The CSS value written for a size, or `None` when the property is
/// removed instead (a `null` size). Numbers format as in a JavaScript
/// template string: whole values have no decimal part.
pub fn size_property_value(height: Option<f64>) -> Option<String> {
    height.map(|height| {
        if height.is_nan() {
            "NaNpx".to_string()
        } else if height == f64::INFINITY {
            "Infinitypx".to_string()
        } else if height == f64::NEG_INFINITY {
            "-Infinitypx".to_string()
        } else {
            format!("{height}px")
        }
    })
}

/// What ending a session does to the model size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndOutcome {
    /// The model is updated to `committed`.
    pub changed: bool,
    /// The size written to the CSS property right away, whether or not
    /// the model changed.
    pub committed: Option<f64>,
}

/// `endSession`'s size decision. A click without movement (under one
/// pixel) keeps the panel's current size, as does a cancel; a real
/// drag commits the rounded final size.
pub fn end_session(
    commit: bool,
    final_size: f64,
    start_size: f64,
    current_size: Option<f64>,
) -> EndOutcome {
    let changed = commit && (final_size - start_size).abs() >= 1.0;
    let committed = if changed {
        Some(js_round(final_size))
    } else {
        current_size
    };
    EndOutcome { changed, committed }
}

/// Whether an end event belongs to the session. A missing event (the
/// handle deactivated or unmounted) always ends it.
pub fn end_matches(session_pointer_id: i64, event_pointer_id: Option<i64>) -> bool {
    match event_pointer_id {
        None => true,
        Some(pointer_id) => pointer_id == session_pointer_id,
    }
}

/// An arrow key step, or `None` when the key is not an arrow, there is
/// no target, or a drag session is running. The step starts from the
/// saved size when there is one, else the measured height, and the
/// result is clamped but not rounded.
pub fn keyboard_step(
    key: &str,
    has_target: bool,
    session_running: bool,
    saved_size: Option<f64>,
    measured_size: f64,
    min: f64,
    viewport_height: f64,
) -> Option<f64> {
    if (key != "ArrowUp" && key != "ArrowDown") || !has_target || session_running {
        return None;
    }
    let current = saved_size.unwrap_or(measured_size);
    let delta = if key == "ArrowUp" {
        -KEYBOARD_STEP
    } else {
        KEYBOARD_STEP
    };
    Some(clamp(current + delta, min, viewport_height))
}

/// Double-clicking resets the model to the panel's default size.
pub fn double_click_size() -> Option<f64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_needs_target_and_no_phone_panel() {
        assert!(active(true, false, None));
        assert!(active(true, false, Some(false)));
        assert!(!active(true, false, Some(true)));
        assert!(!active(true, true, None));
        assert!(!active(false, false, None));
        assert!(marks_scroller(true, true));
        assert!(!marks_scroller(false, true));
        assert!(!marks_scroller(true, false));
    }

    #[test]
    fn measure_subtracts_extras_only_outside_border_box() {
        assert_eq!(measure(200.0, true, [10.0, 10.0, 1.0, 1.0]), 200.0);
        assert_eq!(measure(200.0, false, [10.0, 6.0, 1.0, 2.0]), 181.0);
        // Unparsable computed values count as 0.
        assert_eq!(measure(200.0, false, [f64::NAN, 6.0, f64::NAN, 0.0]), 194.0);
    }

    #[test]
    fn clamp_bounds_by_min_and_viewport() {
        assert_eq!(clamp(50.0, 120.0, 800.0), 120.0);
        assert_eq!(clamp(900.0, 120.0, 800.0), 800.0);
        assert_eq!(clamp(300.0, 120.0, 800.0), 300.0);
        // A viewport shorter than the minimum keeps the minimum.
        assert_eq!(clamp(300.0, 120.0, 80.0), 120.0);
        assert!(clamp(f64::NAN, 120.0, 800.0).is_nan());
    }

    #[test]
    fn pointer_down_guards() {
        assert!(can_start(false, true, 0, true));
        assert!(!can_start(true, true, 0, true));
        assert!(!can_start(false, false, 0, true));
        assert!(!can_start(false, true, 2, true));
        assert!(!can_start(false, true, 0, false));
    }

    #[test]
    fn drag_moves_only_for_its_own_pointer() {
        let mut session = start_session(7, 100.0, 200.0);
        assert_eq!(pointer_move(&mut session, 8, 160.0, 120.0, 800.0), None);
        assert_eq!(session.size, 200.0);
        assert_eq!(
            pointer_move(&mut session, 7, 160.0, 120.0, 800.0),
            Some(260.0)
        );
        // Dragging far up stops at the minimum.
        assert_eq!(
            pointer_move(&mut session, 7, -500.0, 120.0, 800.0),
            Some(120.0)
        );
    }

    #[test]
    fn size_property_formats_like_javascript() {
        assert_eq!(size_property_value(None), None);
        assert_eq!(size_property_value(Some(240.0)).as_deref(), Some("240px"));
        assert_eq!(size_property_value(Some(240.5)).as_deref(), Some("240.5px"));
        assert_eq!(
            size_property_value(Some(f64::NAN)).as_deref(),
            Some("NaNpx")
        );
        assert_eq!(
            size_property_value(Some(f64::INFINITY)).as_deref(),
            Some("Infinitypx")
        );
    }

    #[test]
    fn ending_a_drag_commits_only_real_movement() {
        let outcome = end_session(true, 260.4, 200.0, None);
        assert!(outcome.changed);
        assert_eq!(outcome.committed, Some(260.0));
        // Under a pixel of movement keeps the current size.
        let outcome = end_session(true, 200.9, 200.0, Some(180.0));
        assert!(!outcome.changed);
        assert_eq!(outcome.committed, Some(180.0));
        // Exactly one pixel counts.
        assert!(end_session(true, 201.0, 200.0, None).changed);
        assert!(end_session(true, 199.0, 200.0, None).changed);
        // A cancel never commits, but still rewrites the current size.
        let outcome = end_session(false, 300.0, 200.0, None);
        assert!(!outcome.changed);
        assert_eq!(outcome.committed, None);
    }

    #[test]
    fn committed_size_rounds_halves_up() {
        assert_eq!(end_session(true, 260.5, 200.0, None).committed, Some(261.0));
        // `Math.round(-2.5)` is -2, not -3.
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(2.5), 3.0);
    }

    #[test]
    fn end_event_must_match_the_session_pointer() {
        assert!(end_matches(7, Some(7)));
        assert!(!end_matches(7, Some(8)));
        assert!(end_matches(7, None));
    }

    #[test]
    fn keyboard_steps_from_saved_or_measured_size() {
        assert_eq!(
            keyboard_step("ArrowDown", true, false, Some(200.0), 90.0, 120.0, 800.0),
            Some(220.0)
        );
        assert_eq!(
            keyboard_step("ArrowUp", true, false, None, 200.0, 120.0, 800.0),
            Some(180.0)
        );
        // Clamped at both ends, not rounded.
        assert_eq!(
            keyboard_step("ArrowUp", true, false, Some(130.5), 0.0, 120.0, 800.0),
            Some(120.0)
        );
        assert_eq!(
            keyboard_step("ArrowDown", true, false, Some(795.0), 0.0, 120.0, 800.0),
            Some(800.0)
        );
    }

    #[test]
    fn keyboard_ignores_other_keys_and_running_sessions() {
        assert_eq!(
            keyboard_step("ArrowLeft", true, false, Some(200.0), 0.0, 120.0, 800.0),
            None
        );
        assert_eq!(
            keyboard_step("ArrowDown", false, false, Some(200.0), 0.0, 120.0, 800.0),
            None
        );
        assert_eq!(
            keyboard_step("ArrowDown", true, true, Some(200.0), 0.0, 120.0, 800.0),
            None
        );
        assert_eq!(double_click_size(), None);
    }
}
