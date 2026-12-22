//! Scroll mini-player rectangle geometry, ported from
//! `src/renderer/helpers/scrollMiniPlayer.js`.
//!
//! Caller boundary: DOM measurement (`offsetWidth`, viewport size,
//! nav/tab-bar rects, `isRendered`), JSON parsing of the saved rect,
//! persistence, and style application stay with the caller, which
//! passes measured numbers in. This module owns the constants, the
//! inline-height estimate, vertical-anchor picking, clamping,
//! edge snapping, stashing, and easing. Preserved quirks: a saved
//! rect is deliberately not clamped on parse, ties dock left and
//! anchor bottom, and portrait aspect ratios shrink the width
//! factor below 1 while landscape ones cap it at 1.

pub const DEFAULT_SIZE: f64 = 360.0;
pub const DEFAULT_HEIGHT: f64 = 202.0;
pub const MIN_SIZE: f64 = 240.0;
pub const MAX_SIZE: f64 = 560.0;
pub const MARGIN: f64 = 16.0;
pub const EDGE_SNAP: f64 = 72.0;
pub const BOUNCE_MS: f64 = 450.0;
pub const DEFAULT_ASPECT_RATIO: f64 = 16.0 / 9.0;
pub const ENTER_MINI_RATIO: f64 = 0.15;
pub const EXIT_MINI_RATIO: f64 = 0.35;
/// A pinned player taller than this share of the viewport docks instead.
pub const PINNED_PLAYER_MAX_VIEWPORT_RATIO: f64 = 0.5;
/// Minimum inline layout height before the mini player may activate.
pub const SCROLL_MINI_MIN_INLINE_LAYOUT_HEIGHT: f64 = 135.0;
pub const SCROLL_MINI_STASH_VISIBLE_SIZE: f64 = 36.0;
pub const SCROLL_MINI_STASH_THRESHOLD: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalDock {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub dock: Dock,
    pub vertical_dock: Option<VerticalDock>,
    pub vertical_offset: Option<f64>,
    pub stashed_side: Option<Dock>,
}

/// The view's edges the player keeps clear of, plus its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub viewport_width: f64,
    pub viewport_height: f64,
}

/// Expected 16:9 inline player height from container width; 0 when
/// there is no container or it is not rendered (width 0).
pub fn inline_layout_height(
    container_width: Option<f64>,
    measured_height: f64,
    last_known_height: f64,
) -> f64 {
    match container_width {
        Some(width) if width > 0.0 => {
            let expected = (width * 9.0 / 16.0).round();
            measured_height.max(expected).max(last_known_height)
        }
        _ => 0.0,
    }
}

/// Validate a parsed saved rect: all geometry finite, dock defaults
/// to right unless exactly `left`, anchor/stash kept only if valid.
/// Not clamped here, matching the source.
#[allow(clippy::too_many_arguments)]
pub fn saved_rect(
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    dock: Option<&str>,
    vertical_dock: Option<&str>,
    vertical_offset: Option<f64>,
    stashed_side: Option<&str>,
) -> Option<Rect> {
    if ![left, top, width, height].iter().all(|v| v.is_finite()) {
        return None;
    }
    let anchor = pick_vertical_anchor(vertical_dock, vertical_offset);
    Some(Rect {
        left,
        top,
        width,
        height,
        dock: if dock == Some("left") {
            Dock::Left
        } else {
            Dock::Right
        },
        vertical_dock: anchor.map(|(d, _)| d),
        vertical_offset: anchor.map(|(_, o)| o),
        stashed_side: match stashed_side {
            Some("left") => Some(Dock::Left),
            Some("right") => Some(Dock::Right),
            _ => None,
        },
    })
}

/// The anchor a rect already carries, if any; a negative offset is
/// corrupt and rejected.
pub fn pick_vertical_anchor(
    vertical_dock: Option<&str>,
    vertical_offset: Option<f64>,
) -> Option<(VerticalDock, f64)> {
    let dock = match vertical_dock {
        Some("top") => VerticalDock::Top,
        Some("bottom") => VerticalDock::Bottom,
        _ => return None,
    };
    match vertical_offset {
        Some(offset) if offset.is_finite() && offset >= 0.0 => Some((dock, offset)),
        _ => None,
    }
}

/// Which vertical edge the rect is parked at, and how far from it.
/// Bottom wins ties.
pub fn vertical_anchor(rect: &Rect, insets: &Insets) -> (VerticalDock, f64) {
    let top_offset = rect.top - insets.top;
    let bottom_offset = insets.viewport_height - insets.bottom - (rect.top + rect.height);
    if bottom_offset <= top_offset {
        (VerticalDock::Bottom, bottom_offset.max(0.0))
    } else {
        (VerticalDock::Top, top_offset.max(0.0))
    }
}

/// Anchor for rects saved before anchors were recorded: only trusted
/// within `EDGE_SNAP` of an edge, else fresh-player bottom/0.
pub fn legacy_vertical_anchor(rect: &Rect, insets: &Insets) -> (VerticalDock, f64) {
    let anchor = vertical_anchor(rect, insets);
    if anchor.1 <= EDGE_SNAP {
        anchor
    } else {
        (VerticalDock::Bottom, 0.0)
    }
}

pub fn normalize_aspect_ratio(aspect_ratio: f64) -> f64 {
    if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
        aspect_ratio
    } else {
        DEFAULT_ASPECT_RATIO
    }
}

fn height_for_width(width: f64, aspect_ratio: f64) -> f64 {
    (width / normalize_aspect_ratio(aspect_ratio))
        .round()
        .max(1.0)
}

fn width_for_height(height: f64, aspect_ratio: f64) -> f64 {
    (height * normalize_aspect_ratio(aspect_ratio))
        .round()
        .max(1.0)
}

/// The fresh-player rect: default size docked bottom-right.
pub fn default_rect(aspect_ratio: f64, insets: &Insets) -> Rect {
    let width = DEFAULT_SIZE * normalize_aspect_ratio(aspect_ratio).min(1.0);
    let height = height_for_width(width, aspect_ratio);
    Rect {
        left: insets.viewport_width - width - insets.right,
        top: insets.viewport_height - height - insets.bottom,
        width,
        height,
        dock: Dock::Right,
        vertical_dock: None,
        vertical_offset: None,
        stashed_side: None,
    }
}

pub fn dock_from_rect(left: f64, width: f64, insets: &Insets) -> Dock {
    let left_dist = left - insets.left;
    let right_dist = insets.viewport_width - insets.right - (left + width);
    if left_dist <= right_dist {
        Dock::Left
    } else {
        Dock::Right
    }
}

/// Clamp size then position into the usable viewport. Note the
/// source's `Math.min(Math.max(...))` order: when the viewport is
/// narrower than the minimum, the maximum wins.
pub fn clamp_rect(rect: &Rect, aspect_ratio: f64, insets: &Insets) -> Rect {
    let ratio = normalize_aspect_ratio(aspect_ratio);
    let width_factor = ratio.min(1.0);
    let max_width =
        (MAX_SIZE * width_factor).min(insets.viewport_width - insets.left - insets.right);
    let max_height = insets.viewport_height - insets.top - insets.bottom;
    let mut width = rect.width.max(MIN_SIZE * width_factor).min(max_width);
    let mut height = height_for_width(width, ratio);
    if height > max_height {
        height = max_height;
        width = width_for_height(height, ratio);
    }
    let max_left = insets.viewport_width - insets.right - width;
    let max_top = insets.viewport_height - insets.bottom - height;
    let left = rect.left.max(insets.left).min(max_left);
    let top = rect.top.max(insets.top).min(max_top);
    Rect {
        left,
        top,
        width,
        height,
        dock: dock_from_rect(left, width, insets),
        vertical_dock: None,
        vertical_offset: None,
        stashed_side: None,
    }
}

/// Snap horizontally to the rect's docked edge.
pub fn snap_to_edge(rect: &Rect, insets: &Insets) -> Rect {
    let left = match rect.dock {
        Dock::Left => insets.left,
        Dock::Right => insets.viewport_width - insets.right - rect.width,
    };
    Rect { left, ..*rect }
}

/// Re-place a rect against the current viewport, keeping its
/// distance from the edges it was docked to. The longest edge is
/// shared across orientations.
pub fn reanchor_rect(rect: &Rect, aspect_ratio: f64, insets: &Insets) -> Rect {
    let width = rect.width.max(rect.height) * normalize_aspect_ratio(aspect_ratio).min(1.0);
    let sized = clamp_rect(&Rect { width, ..*rect }, aspect_ratio, insets);
    let anchor = match (rect.vertical_dock, rect.vertical_offset) {
        (Some(dock), Some(offset)) if offset.is_finite() && offset >= 0.0 => (dock, offset),
        _ => legacy_vertical_anchor(&sized, insets),
    };
    let top = match anchor.0 {
        VerticalDock::Top => insets.top + anchor.1,
        VerticalDock::Bottom => insets.viewport_height - insets.bottom - sized.height - anchor.1,
    };
    let placed = clamp_rect(
        &snap_to_edge(
            &Rect {
                top,
                dock: rect.dock,
                ..sized
            },
            insets,
        ),
        aspect_ratio,
        insets,
    );
    Rect {
        vertical_dock: Some(anchor.0),
        vertical_offset: Some(anchor.1),
        ..placed
    }
}

/// The physical side crossed by a drag far enough to stash.
pub fn stash_side(start: &Rect, delta_x: f64, insets: &Insets) -> Option<Dock> {
    let raw_left = start.left + delta_x;
    if raw_left < insets.left - SCROLL_MINI_STASH_THRESHOLD {
        Some(Dock::Left)
    } else if raw_left + start.width
        > insets.viewport_width - insets.right + SCROLL_MINI_STASH_THRESHOLD
    {
        Some(Dock::Right)
    } else {
        None
    }
}

/// Leaves a tappable video sliver visible at the selected edge.
pub fn stashed_rect(rect: &Rect, side: Dock, insets: &Insets) -> Rect {
    let left = match side {
        Dock::Left => insets.left - rect.width + SCROLL_MINI_STASH_VISIBLE_SIZE,
        Dock::Right => insets.viewport_width - insets.right - SCROLL_MINI_STASH_VISIBLE_SIZE,
    };
    Rect { left, ..*rect }
}

/// Whether the rect is far enough from both edges to bounce.
pub fn should_bounce_to_edge(rect: &Rect, insets: &Insets) -> bool {
    let right_edge = insets.viewport_width - insets.right - rect.width;
    rect.left - insets.left > EDGE_SNAP && right_edge - rect.left > EDGE_SNAP
}

pub fn ease_out_back(t: f64) -> f64 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insets() -> Insets {
        Insets {
            top: 16.0,
            left: 16.0,
            right: 16.0,
            bottom: 16.0,
            viewport_width: 1000.0,
            viewport_height: 800.0,
        }
    }

    fn rect(left: f64, top: f64) -> Rect {
        Rect {
            left,
            top,
            width: 360.0,
            height: 202.0,
            dock: Dock::Right,
            vertical_dock: None,
            vertical_offset: None,
            stashed_side: None,
        }
    }

    #[test]
    fn inline_height_uses_max_of_measured_expected_last() {
        assert_eq!(inline_layout_height(None, 500.0, 500.0), 0.0);
        assert_eq!(inline_layout_height(Some(0.0), 500.0, 500.0), 0.0);
        assert_eq!(inline_layout_height(Some(640.0), 300.0, 0.0), 360.0);
        assert_eq!(inline_layout_height(Some(640.0), 400.0, 0.0), 400.0);
    }

    #[test]
    fn saved_rect_defaults_and_rejects_non_finite() {
        let r = saved_rect(
            1.0,
            2.0,
            3.0,
            4.0,
            Some("up"),
            Some("top"),
            Some(-1.0),
            Some("left"),
        )
        .unwrap();
        assert_eq!(r.dock, Dock::Right);
        assert_eq!(r.vertical_dock, None);
        assert_eq!(r.stashed_side, Some(Dock::Left));
        assert!(saved_rect(f64::NAN, 2.0, 3.0, 4.0, None, None, None, None).is_none());
    }

    #[test]
    fn anchor_bottom_wins_ties_and_legacy_falls_back() {
        // top offset 284, bottom offset 800-16-(300+202)=282: bottom.
        assert_eq!(
            vertical_anchor(&rect(0.0, 300.0), &insets()),
            (VerticalDock::Bottom, 282.0)
        );
        assert_eq!(
            legacy_vertical_anchor(&rect(0.0, 300.0), &insets()),
            (VerticalDock::Bottom, 0.0)
        );
        assert_eq!(
            legacy_vertical_anchor(&rect(0.0, 16.0), &insets()),
            (VerticalDock::Top, 0.0)
        );
    }

    #[test]
    fn clamp_and_default_and_snap() {
        let d = default_rect(DEFAULT_ASPECT_RATIO, &insets());
        assert_eq!(
            (d.width, d.height, d.left, d.top),
            (360.0, 203.0, 624.0, 581.0)
        );
        let c = clamp_rect(&rect(-100.0, 900.0), DEFAULT_ASPECT_RATIO, &insets());
        assert_eq!((c.left, c.top, c.dock), (16.0, 581.0, Dock::Left));
        assert_eq!(snap_to_edge(&rect(500.0, 0.0), &insets()).left, 624.0);
    }

    #[test]
    fn stash_thresholds_are_strict() {
        let r = rect(16.0, 0.0);
        assert_eq!(stash_side(&r, -24.0, &insets()), None);
        assert_eq!(stash_side(&r, -25.0, &insets()), Some(Dock::Left));
        assert_eq!(stashed_rect(&r, Dock::Left, &insets()).left, -308.0);
        assert_eq!(stashed_rect(&r, Dock::Right, &insets()).left, 948.0);
    }

    #[test]
    fn bounce_and_ease() {
        assert!(!should_bounce_to_edge(&rect(16.0, 0.0), &insets()));
        assert!(should_bounce_to_edge(&rect(400.0, 0.0), &insets()));
        assert!((ease_out_back(0.0)).abs() < 1e-9);
        assert!((ease_out_back(1.0) - 1.0).abs() < 1e-9);
        assert!(ease_out_back(0.8) > 1.0);
    }
}
