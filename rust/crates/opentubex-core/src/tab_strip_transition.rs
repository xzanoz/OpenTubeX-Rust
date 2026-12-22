//! Port of `src/renderer/components/TabBar/tabStripTransition.js`.
//!
//! Caller boundary: DOM measurement, computed styles, Web Animations,
//! ghost cloning, and the imported animation-speed / reduced-motion
//! helpers stay with the caller, which passes rects, style values, and
//! boolean results in. This module holds the timings, layout-rect math,
//! clip-path shaping, spans, and run-wipe keyframe offsets.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub duration_ms: u32,
    pub easing: &'static str,
}

pub const OPEN_TIMING: Timing = Timing {
    duration_ms: 200,
    easing: "cubic-bezier(0.2, 0, 0, 1)",
};
pub const CLOSE_TIMING: Timing = Timing {
    duration_ms: 150,
    easing: "cubic-bezier(0.3, 0, 1, 1)",
};
/// The content fades over these parts of the wipe of its tab.
pub const CONTENT_FADE_IN: [f64; 2] = [0.3, 0.9];
pub const CONTENT_FADE_OUT: [f64; 2] = [0.0, 0.47];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// `getLayoutRect`: the box without translate, transform, or scale.
/// `matrix` is `(a, d, e, f)` of the computed transform.
pub fn layout_rect(
    rect: Rect,
    translate: (f64, f64),
    matrix: (f64, f64, f64, f64),
    origin: (f64, f64),
) -> Rect {
    let (a, d, e, f) = matrix;
    Rect {
        left: rect.left - translate.0 - e - origin.0 * (1.0 - a),
        top: rect.top - translate.1 - f - origin.1 * (1.0 - d),
        width: rect.width / if a == 0.0 { 1.0 } else { a },
        height: rect.height / if d == 0.0 { 1.0 } else { d },
    }
}

/// Whether an `::after` line is drawn, from its computed style values.
pub fn line_is_drawn(position: &str, content: &str, visibility: &str, hidden: bool) -> bool {
    position == "absolute"
        && content != "none"
        && content != "normal"
        && (hidden || visibility != "hidden")
}

/// How far the group line reaches past one side of the border box, or
/// -1 where it stays inside (no line, or an unparsable inset).
pub fn line_reach(inset: Option<f64>, border_width: f64, has_line: bool) -> f64 {
    if !has_line {
        return -1.0;
    }
    match inset {
        Some(inset) if inset.is_finite() => -inset - border_width,
        _ => -1.0,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clips {
    pub open: String,
    pub shut: String,
    pub lead: f64,
    pub trail: f64,
}

fn px(value: f64) -> String {
    if value == value.trunc() {
        format!("{}px", value as i64)
    } else {
        format!("{value}px")
    }
}

/// `getClips` from the four line reaches (top, right, bottom, left) and
/// the tab's top-left border radius. A corner stays square where the
/// line runs through it.
pub fn clips(reaches: [f64; 4], radius: &str, vertical: bool, rtl: bool) -> Clips {
    let extents = reaches.map(|reach| reach.max(0.0));
    let [top, right, bottom, left] = extents;
    let corner = |a: usize, b: usize| {
        if (reaches[a] >= 0.0 && reaches[b] >= 0.0) || reaches[a] > 1.0 || reaches[b] > 1.0 {
            "0px".to_string()
        } else {
            format!("calc({radius} + {}px)", extents[a].max(extents[b]))
        }
    };
    let round = format!(
        "round {} {} {} {}",
        corner(0, 3),
        corner(0, 1),
        corner(2, 1),
        corner(2, 3)
    );
    let insets = [-top, -right, -bottom, -left].map(px);
    let trailing = if vertical {
        2
    } else if rtl {
        3
    } else {
        1
    };
    let lead = if vertical {
        top
    } else if rtl {
        right
    } else {
        left
    };
    let mut shut_insets = insets.clone();
    shut_insets[trailing] = format!("calc(100% + {lead}px)");
    Clips {
        open: format!("inset({} {round})", insets.join(" ")),
        shut: format!("inset({} {round})", shut_insets.join(" ")),
        lead,
        trail: extents[trailing],
    }
}

/// Clips for a line an element draws with `::after`.
pub fn line_clips(vertical: bool, rtl: bool) -> Clips {
    let mut shut_insets = ["0px", "0px", "0px", "0px"];
    shut_insets[if vertical {
        2
    } else if rtl {
        3
    } else {
        1
    }] = "100%";
    Clips {
        open: "inset(0px)".to_string(),
        shut: format!("inset({})", shut_insets.join(" ")),
        lead: 0.0,
        trail: 0.0,
    }
}

/// Where a box lies along the strip, leading to trailing edge.
pub fn span(rect: Rect, vertical: bool, rtl: bool) -> [f64; 2] {
    if vertical {
        [rect.top, rect.top + rect.height]
    } else if rtl {
        [-rect.left - rect.width, -rect.left]
    } else {
        [rect.left, rect.left + rect.width]
    }
}

/// Where an `::after` line lies along the strip, from its insets
/// (left, top, right, bottom; unparsable values count as 0).
pub fn line_span(rect: Rect, insets: [f64; 4], vertical: bool, rtl: bool) -> [f64; 2] {
    let left = rect.left + insets[0];
    let top = rect.top + insets[1];
    span(
        Rect {
            left,
            top,
            width: rect.left + rect.width - insets[2] - left,
            height: rect.top + rect.height - insets[3] - top,
        },
        vertical,
        rtl,
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunWipe {
    /// `(offset, clip path)` keyframes.
    pub clip_path: Vec<(f64, String)>,
    /// `(offset, opacity)` keyframes.
    pub fade: Vec<(f64, f64)>,
}

/// `getRunWipes`: parts of a run wipe as one block; closing runs the
/// offsets backwards. Each part is its span and clips.
pub fn run_wipes(parts: &[([f64; 2], Clips)], opening: bool) -> Vec<RunWipe> {
    if parts.is_empty() {
        return Vec::new();
    }
    let start = parts
        .iter()
        .map(|(span, clips)| span[0] - clips.lead)
        .fold(f64::INFINITY, f64::min);
    let end = parts
        .iter()
        .map(|(span, clips)| span[1] + clips.trail)
        .fold(f64::NEG_INFINITY, f64::max);
    let length = if end - start == 0.0 { 1.0 } else { end - start };
    parts
        .iter()
        .map(|(span, clips)| {
            let from = ((span[0] - clips.lead - start) / length).clamp(0.0, 1.0);
            let to = ((span[1] + clips.trail - start) / length).clamp(from, 1.0);
            let at = |fraction: f64| from + (to - from) * fraction;
            let mut clip_path = vec![
                (0.0, clips.shut.clone()),
                (from, clips.shut.clone()),
                (to, clips.open.clone()),
                (1.0, clips.open.clone()),
            ];
            let [fade_start, fade_end] = if opening {
                CONTENT_FADE_IN
            } else {
                CONTENT_FADE_OUT
            };
            let fade = if opening {
                vec![
                    (0.0, 0.0),
                    (at(fade_start), 0.0),
                    (at(fade_end), 1.0),
                    (1.0, 1.0),
                ]
            } else {
                vec![
                    (0.0, 1.0),
                    (1.0 - at(1.0 - fade_start), 1.0),
                    (1.0 - at(1.0 - fade_end), 0.0),
                    (1.0, 0.0),
                ]
            };
            if !opening {
                clip_path = clip_path
                    .into_iter()
                    .map(|(offset, path)| (1.0 - offset, path))
                    .rev()
                    .collect();
            }
            RunWipe { clip_path, fade }
        })
        .collect()
}

/// A slide starts where the item was: before minus after.
pub fn slide_delta(before: Rect, after: Rect) -> (f64, f64) {
    (before.left - after.left, before.top - after.top)
}

/// Entering tabs animate only once the strip shows its initial tabs
/// and motion is not reduced.
pub fn should_animate_enter(should_animate: bool, reduced_motion: bool) -> bool {
    should_animate && !reduced_motion
}

/// The ghost window's margin and shift for the item after a closing
/// run, along the strip axis.
pub fn ghost_window(before: Rect, after: Rect, vertical: bool) -> (f64, f64) {
    let shift = if vertical {
        after.top - before.top
    } else {
        after.left - before.left
    };
    let size = if vertical {
        before.height
    } else {
        before.width
    };
    (shift, size + shift.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_rect_undoes_translate_and_scale() {
        let rect = layout_rect(
            Rect {
                left: 110.0,
                top: 60.0,
                width: 200.0,
                height: 40.0,
            },
            (10.0, 5.0),
            (2.0, 2.0, 0.0, 0.0),
            (50.0, 10.0),
        );
        assert_eq!(rect.left, 150.0);
        assert_eq!(rect.top, 65.0);
        assert_eq!(rect.width, 100.0);
        assert_eq!(rect.height, 20.0);
        let unscaled = layout_rect(rect, (0.0, 0.0), (0.0, 0.0, 0.0, 0.0), (0.0, 0.0));
        assert_eq!(unscaled.width, rect.width);
    }

    #[test]
    fn clips_hide_against_the_leading_edge() {
        let plain = clips([-1.0; 4], "8px", false, false);
        assert_eq!(plain.open, "inset(0px 0px 0px 0px round calc(8px + 0px) calc(8px + 0px) calc(8px + 0px) calc(8px + 0px))");
        assert!(plain.shut.contains("calc(100% + 0px)"));
        assert_eq!(plain.lead, 0.0);
        let lined = clips([0.0, 0.0, 2.0, 0.0], "8px", true, false);
        assert!(lined.open.contains("round 0px"));
        assert_eq!(lined.trail, 2.0);
        assert_eq!(line_clips(false, true).shut, "inset(0px 0px 0px 100%)");
        assert_eq!(line_clips(true, false).shut, "inset(0px 0px 100% 0px)");
        assert!(line_is_drawn("absolute", "\"\"", "visible", false));
        assert!(!line_is_drawn("absolute", "\"\"", "hidden", false));
        assert!(line_is_drawn("absolute", "\"\"", "hidden", true));
        assert_eq!(line_reach(Some(-3.0), 1.0, true), 2.0);
        assert_eq!(line_reach(None, 1.0, true), -1.0);
        assert_eq!(line_reach(Some(-3.0), 1.0, false), -1.0);
    }

    #[test]
    fn spans_follow_orientation() {
        let rect = Rect {
            left: 10.0,
            top: 20.0,
            width: 100.0,
            height: 30.0,
        };
        assert_eq!(span(rect, false, false), [10.0, 110.0]);
        assert_eq!(span(rect, false, true), [-110.0, -10.0]);
        assert_eq!(span(rect, true, false), [20.0, 50.0]);
        assert_eq!(
            line_span(rect, [5.0, 0.0, 5.0, 0.0], false, false),
            [15.0, 105.0]
        );
        assert_eq!(slide_delta(rect, Rect { left: 30.0, ..rect }), (-20.0, 0.0));
        assert!(should_animate_enter(true, false));
        assert!(!should_animate_enter(true, true));
        assert_eq!(
            ghost_window(rect, Rect { left: 0.0, ..rect }, false),
            (-10.0, 110.0)
        );
    }

    #[test]
    fn run_wipes_sweep_as_one_block() {
        let part = |left: f64| {
            (
                [left, left + 100.0],
                Clips {
                    open: "open".to_string(),
                    shut: "shut".to_string(),
                    lead: 0.0,
                    trail: 0.0,
                },
            )
        };
        let opening = run_wipes(&[part(0.0), part(100.0)], true);
        assert_eq!(opening[0].clip_path[2].0, 0.5);
        assert_eq!(opening[1].clip_path[1].0, 0.5);
        assert_eq!(opening[0].fade[1].0, 0.15);
        let closing = run_wipes(&[part(0.0), part(100.0)], false);
        assert_eq!(closing[0].clip_path[0].0, 0.0);
        assert_eq!(closing[0].clip_path[0].1, "open");
        assert_eq!(closing[0].clip_path[3].1, "shut");
        assert_eq!(closing[1].fade[3].1, 0.0);
        assert!(run_wipes(&[], true).is_empty());
    }
}
