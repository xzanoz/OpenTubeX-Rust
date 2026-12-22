//! Port of the pure slide geometry and preview decisions in
//! `src/renderer/helpers/androidBackSlide.js`.
//!
//! Caller boundary: DOM elements, Web Animations, computed styles, fixed
//! background containment, the page-gesture hold, reveal/back callbacks, and
//! applying or restoring styles stay with the caller. This module holds the
//! frames, timing, style-hint choice, and the begin/finish decisions.

/// How far toward the swipe edge the view behind starts, as a share of width.
pub const PARALLAX: f64 = 0.25;
/// How much the view behind is dimmed while the current view covers it.
pub const SCRIM_OPACITY: f64 = 0.3;
/// The gesture maps onto keyframes of this length; it has no real duration.
pub const TIMELINE_MS: f64 = 1000.0;
/// Full settle duration before the distance share and floor are applied.
pub const SETTLE_DURATION_MS: f64 = 300.0;
/// Easing of the settle and entering animations.
pub const SETTLE_EASING: &str = "cubic-bezier(0.2, 0, 0, 1)";

/// Edge the back swipe started at; anything but `Right` slides rightward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    None,
}

impl Edge {
    pub fn from_name(name: &str) -> Edge {
        match name {
            "left" => Edge::Left,
            "right" => Edge::Right,
            _ => Edge::None,
        }
    }
}

/// Frames for each layer of the slide, from gesture start (drag 0) to a view
/// that has left its area (drag 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    direction: f64,
    width: f64,
}

impl Slide {
    pub fn new(edge: Edge, width: f64) -> Slide {
        Slide {
            direction: if edge == Edge::Right { -1.0 } else { 1.0 },
            width,
        }
    }

    /// Horizontal offset of the leaving view, in pixels.
    pub fn current_px(&self, drag: f64) -> f64 {
        self.direction * self.width * drag
    }

    /// Horizontal offset of the view behind, in pixels.
    pub fn previous_px(&self, drag: f64) -> f64 {
        -self.direction * self.width * PARALLAX * (1.0 - drag)
    }

    /// Opacity of the scrim over the view behind.
    pub fn scrim_opacity(&self, drag: f64) -> f64 {
        SCRIM_OPACITY * (1.0 - drag)
    }

    /// Shadow cast by the leaving view, on the side facing the view behind.
    pub fn shadow(&self) -> String {
        format!("{}px 0 16px rgb(0 0 0 / 30%)", -self.direction * 2.0)
    }

    /// `translateX(...)` for the leaving view, as the original formats it.
    pub fn current_transform(&self, drag: f64) -> String {
        format!("translateX({}px)", js_number(self.current_px(drag)))
    }

    /// `translateX(...)` for the view behind.
    pub fn previous_transform(&self, drag: f64) -> String {
        format!("translateX({}px)", js_number(self.previous_px(drag)))
    }

    /// Keyframe time the paused gesture animation is scrubbed to.
    pub fn animation_time_ms(drag: f64) -> f64 {
        drag * TIMELINE_MS
    }

    /// Settle duration from the finger's position to the target (0 or 1),
    /// floored so a short settle still reads as motion.
    pub fn settle_duration_ms(drag: f64, target: f64) -> f64 {
        (SETTLE_DURATION_MS * (target - drag).abs()).max(120.0)
    }
}

/// JavaScript number-to-string for the finite values a slide produces:
/// integers without a fraction, `-0` as `0`.
fn js_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

/// Whether a preview may begin: available, motion allowed, and the target
/// element still connected.
pub fn can_begin(is_available: bool, reduced_motion: bool, target_connected: bool) -> bool {
    is_available && !reduced_motion && target_connected
}

/// The `will-change` value to set, or `None` to keep the element's own hint
/// when it already promotes `transform` (changing it would repaint).
pub fn will_change_value(existing: &str) -> Option<String> {
    let has_transform = existing.split(',').any(|hint| hint.trim() == "transform");
    if has_transform {
        return None;
    }
    Some(if existing == "auto" {
        "transform".to_string()
    } else {
        format!("{existing}, transform")
    })
}

/// How a recorded style is undone on cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleUndo {
    /// Restore the recorded value with its recorded priority.
    Restore,
    /// The property had no value; remove it.
    Remove,
}

pub fn style_undo(recorded_value: &str) -> StyleUndo {
    if recorded_value.is_empty() {
        StyleUndo::Remove
    } else {
        StyleUndo::Restore
    }
}

/// Indices of recorded styles in undo order: later styles can override
/// earlier ones on the same element, so they are undone in reverse.
pub fn style_undo_order(count: usize) -> Vec<usize> {
    (0..count).rev().collect()
}

/// What finishing the gesture does once the settle animation has run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// No preview was running.
    Idle,
    /// The state was replaced while settling; leave the new one alone.
    Superseded,
    /// Not committed: cancel the preview and stay.
    Cancel,
    /// Committed: drop the non-current layers, then go back if available.
    GoBack,
}

pub fn finish(has_state: bool, state_is_current: bool, commit: bool) -> Finish {
    if !has_state {
        return Finish::Idle;
    }
    if !state_is_current {
        return Finish::Superseded;
    }
    if commit {
        Finish::GoBack
    } else {
        Finish::Cancel
    }
}

/// Whether the entering view animates in after going back: only when Back
/// actually ran, nothing was revealed behind the slide, no new preview has
/// started, and the entering element is connected. It starts where a kept
/// view would have been (`previous_px(0)`, opacity 0) and ends in place.
pub fn animates_entering(
    went_back: bool,
    revealed: bool,
    new_state_started: bool,
    entering_connected: bool,
) -> bool {
    went_back && !revealed && !new_state_started && entering_connected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_and_none_edges_slide_right() {
        for edge in [Edge::Left, Edge::None] {
            let slide = Slide::new(edge, 400.0);
            assert_eq!(slide.current_px(0.0), 0.0);
            assert_eq!(slide.current_px(0.5), 200.0);
            assert_eq!(slide.current_px(1.0), 400.0);
            assert_eq!(slide.previous_px(0.0), -100.0);
            assert_eq!(slide.previous_px(1.0), 0.0);
            assert_eq!(slide.shadow(), "-2px 0 16px rgb(0 0 0 / 30%)");
        }
    }

    #[test]
    fn right_edge_mirrors_the_slide() {
        let slide = Slide::new(Edge::Right, 400.0);
        assert_eq!(slide.current_px(0.25), -100.0);
        assert_eq!(slide.previous_px(0.0), 100.0);
        assert_eq!(slide.previous_px(0.5), 50.0);
        assert_eq!(slide.shadow(), "2px 0 16px rgb(0 0 0 / 30%)");
        assert_eq!(slide.current_transform(0.5), "translateX(-200px)");
        assert_eq!(slide.previous_transform(1.0), "translateX(0px)");
    }

    #[test]
    fn scrim_fades_with_the_drag() {
        let slide = Slide::new(Edge::Left, 400.0);
        assert_eq!(slide.scrim_opacity(0.0), 0.3);
        assert_eq!(slide.scrim_opacity(0.5), 0.15);
        assert_eq!(slide.scrim_opacity(1.0), 0.0);
    }

    #[test]
    fn fractional_offsets_keep_their_fraction() {
        let slide = Slide::new(Edge::Left, 333.0);
        assert_eq!(slide.current_transform(0.5), "translateX(166.5px)");
    }

    #[test]
    fn settle_duration_scales_with_a_floor() {
        assert_eq!(Slide::settle_duration_ms(0.0, 1.0), 300.0);
        assert_eq!(Slide::settle_duration_ms(0.5, 1.0), 150.0);
        assert_eq!(Slide::settle_duration_ms(0.9, 1.0), 120.0);
        assert_eq!(Slide::settle_duration_ms(1.0, 1.0), 120.0);
        assert_eq!(Slide::animation_time_ms(0.25), 250.0);
    }

    #[test]
    fn begin_needs_availability_motion_and_a_connected_target() {
        assert!(can_begin(true, false, true));
        assert!(!can_begin(false, false, true));
        assert!(!can_begin(true, true, true));
        assert!(!can_begin(true, false, false));
    }

    #[test]
    fn will_change_keeps_other_hints_and_an_existing_transform() {
        assert_eq!(will_change_value("auto").as_deref(), Some("transform"));
        assert_eq!(
            will_change_value("scroll-position").as_deref(),
            Some("scroll-position, transform")
        );
        assert_eq!(will_change_value("transform"), None);
        assert_eq!(will_change_value("scroll-position, transform"), None);
        // A hint merely containing the word does not count.
        assert_eq!(
            will_change_value("transform-origin").as_deref(),
            Some("transform-origin, transform")
        );
    }

    #[test]
    fn styles_undo_in_reverse_restoring_or_removing() {
        assert_eq!(style_undo_order(3), vec![2, 1, 0]);
        assert_eq!(style_undo_order(0), Vec::<usize>::new());
        assert_eq!(style_undo("none"), StyleUndo::Restore);
        assert_eq!(style_undo(""), StyleUndo::Remove);
    }

    #[test]
    fn finish_and_entering_decisions() {
        assert_eq!(finish(false, false, true), Finish::Idle);
        assert_eq!(finish(true, false, true), Finish::Superseded);
        assert_eq!(finish(true, true, false), Finish::Cancel);
        assert_eq!(finish(true, true, true), Finish::GoBack);
        assert!(animates_entering(true, false, false, true));
        assert!(!animates_entering(false, false, false, true));
        assert!(!animates_entering(true, true, false, true));
        assert!(!animates_entering(true, false, true, true));
        assert!(!animates_entering(true, false, false, false));
    }

    #[test]
    fn edge_names_parse_like_the_original() {
        assert_eq!(Edge::from_name("left"), Edge::Left);
        assert_eq!(Edge::from_name("right"), Edge::Right);
        assert_eq!(Edge::from_name("none"), Edge::None);
        assert_eq!(Edge::from_name(""), Edge::None);
    }
}
