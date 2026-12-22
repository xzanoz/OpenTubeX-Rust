//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/useFullscreenDocks.js`.
//!
//! Pure dock layout rules: order, insets, boundary clamping, width math,
//! keyboard steps, reorder hit-testing, and animation geometry. Vue
//! reactivity, DOM measurement, pointer events, and the store stay with
//! the caller. The gap and outer inset come from the fullscreen docks
//! helper the source imports.

pub const FULLSCREEN_DOCK_PREFERRED_MIN_HEIGHT: f64 = 360.0;
pub const FULLSCREEN_DOCK_COMPACT_MIN_HEIGHT: f64 = 96.0;
/// Matches the automatic width's minimum in the player stylesheet.
pub const FULLSCREEN_DOCK_MIN_WIDTH: f64 = 260.0;
/// Share of the player the dock column may take, so the video stays watchable.
pub const FULLSCREEN_DOCK_MAX_WIDTH_SHARE: f64 = 0.7;
pub const FULLSCREEN_DOCK_OUTER_INSET: f64 = 12.0;
pub const FULLSCREEN_DOCK_GAP: f64 = 12.0;
pub const FULLSCREEN_DOCK_ANIMATION_MS: u32 = 250;
pub const FULLSCREEN_DOCK_KEY_STEP_PX: f64 = 20.0;
pub const FULLSCREEN_DOCK_ORDER: [&str; 9] = [
    "metadata",
    "transcript",
    "sponsorBlock",
    "liveChat",
    "comments",
    "queue",
    "playlist",
    "recommendations",
    "chapters",
];

/// Open docks in column order. A closed dock being laid out keeps the slot
/// it will enter, so its transition stays horizontal.
pub fn open_docks<'a>(
    order: &[&'a str],
    is_open: impl Fn(&str) -> bool,
    include: Option<&str>,
) -> Vec<&'a str> {
    let mut open: Vec<&str> = order.iter().copied().filter(|dock| is_open(dock)).collect();
    if let Some(include) = include {
        if !open.contains(&include) {
            if let Some(dock) = order.iter().copied().find(|dock| *dock == include) {
                open.push(dock);
                open.sort_by_key(|dock| {
                    order
                        .iter()
                        .position(|name| name == dock)
                        .unwrap_or(usize::MAX)
                });
            }
        }
    }
    open
}

/// Whether another pointer than the one that started a gesture sent this.
pub fn is_other_pointer(event_pointer_id: Option<i64>, gesture_pointer_id: Option<i64>) -> bool {
    event_pointer_id.is_some() && event_pointer_id != gesture_pointer_id
}

/// The fitted video's width and center inside its element bounds.
pub fn video_geometry(
    bounds_left: f64,
    bounds_top: f64,
    bounds_width: f64,
    bounds_height: f64,
    video_width: f64,
    video_height: f64,
) -> Option<(f64, f64, f64)> {
    if video_width == 0.0 || video_height == 0.0 {
        return None;
    }
    let fit = (bounds_width / video_width).min(bounds_height / video_height);
    Some((
        video_width * fit,
        bounds_left + bounds_width / 2.0,
        bounds_top + bounds_height / 2.0,
    ))
}

/// A floating control's inline end: left in RTL, right otherwise.
pub fn floating_inline_end(rtl: bool, left: f64, right: f64) -> f64 {
    if rtl {
        left
    } else {
        right
    }
}

/// Sub-half-pixel moves are not animated.
pub fn push_needs_animation(previous: f64, after: f64) -> bool {
    (previous - after).abs() >= 0.5
}

/// The starting scale and translation that draw the video where it was,
/// compensating for zoom/pan translation and mirroring.
pub fn video_push_start(
    before: (f64, f64, f64),
    after: (f64, f64, f64),
    transform_e: f64,
    transform_f: f64,
    mirrored: bool,
) -> Option<(f64, f64, f64)> {
    if after.0 <= 0.0 {
        return None;
    }
    let scale = before.0 / after.0;
    let mirror_sign = if mirrored { -1.0 } else { 1.0 };
    Some((
        scale,
        before.1 - after.1 + transform_e * mirror_sign * (1.0 - scale),
        before.2 - after.2 + transform_f * (1.0 - scale),
    ))
}

/// A dock's block insets as the source's CSS strings. Weights are looked
/// up by dock name in the caller's pairs.
pub fn dock_insets(open: &[&str], dock: &str, weight_of: impl Fn(&str) -> f64) -> (String, String) {
    let index = open.iter().position(|name| *name == dock).unwrap_or(0);
    let total: f64 = open.iter().map(|name| weight_of(name)).sum();
    let before: f64 = open[..index].iter().map(|name| weight_of(name)).sum();
    let after = total - before - weight_of(dock);
    let start = if index == 0 {
        "calc(var(--safe-area-inset-top, env(safe-area-inset-top, 0px)) + 12px)".to_string()
    } else {
        format!(
            "calc((100% - var(--fullscreen-actions-footer-space, 0px)) * {} + 6px)",
            before / total
        )
    };
    let end = if index + 1 == open.len() {
        "calc(var(--safe-area-inset-bottom, env(safe-area-inset-bottom, 0px)) + 12px + var(--fullscreen-actions-footer-space, 0px))".to_string()
    } else {
        format!(
            "calc((100% - var(--fullscreen-actions-footer-space, 0px)) * {} + var(--fullscreen-actions-footer-space, 0px) + 6px)",
            after / total
        )
    };
    (start, end)
}

/// A slot animation is needed only for a visible dock that moved or
/// resized by at least half a pixel.
pub fn slot_animation(
    from_top: f64,
    from_height: f64,
    to_top: f64,
    to_height: f64,
) -> Option<(f64, bool)> {
    if !(to_height > 0.0
        && ((from_top - to_top).abs() >= 0.5 || (from_height - to_height).abs() >= 0.5))
    {
        return None;
    }
    let start_scale = from_height / to_height;
    Some((start_scale, (start_scale - 1.0).abs() >= 0.001))
}

/// Both transforms apply around the dock's center, which scaling moves.
pub fn slot_start_translate(from_top: f64, to_top: f64, to_height: f64, start_scale: f64) -> f64 {
    from_top - to_top - to_height * (1.0 - start_scale) / 2.0
}

/// Geometrically spaced scales from the start scale to 1, so the inverse
/// scale children get stays close to linear between steps.
pub fn inverse_scale_steps(start_scale: f64) -> Vec<f64> {
    let steps = 16;
    (0..=steps)
        .map(|step| start_scale.powf(1.0 - step as f64 / steps as f64))
        .collect()
}

/// The column height left after the actions footer, at least one pixel.
pub fn dock_bounds_height(container_height: f64, footer_space: f64) -> f64 {
    (container_height - footer_space).max(1.0)
}

pub fn dock_can_resize(portrait: bool, open: &[&str], dock: &str) -> bool {
    if portrait {
        return false;
    }
    match open.iter().position(|name| *name == dock) {
        Some(index) => index + 1 < open.len(),
        None => false,
    }
}

pub fn dock_can_reorder(portrait: bool, open: &[&str], dock: &str) -> bool {
    !portrait && open.len() > 1 && open.contains(&dock)
}

/// Clamps a divider boundary so both docks keep their minimum height. The
/// comfortable minimum only applies when two docks can both have it; dense
/// stacks keep the compact one. Returns the pair's new weights.
pub fn clamp_dock_boundary(
    open_count: usize,
    pair_weight: f64,
    total_weight: f64,
    first_weight: f64,
    layout_height: f64,
) -> (f64, f64) {
    let panel_chrome = FULLSCREEN_DOCK_OUTER_INSET + FULLSCREEN_DOCK_GAP / 2.0;
    let preferred_fits = open_count == 2
        && layout_height
            >= open_count as f64 * FULLSCREEN_DOCK_PREFERRED_MIN_HEIGHT
                + FULLSCREEN_DOCK_OUTER_INSET * 2.0
                + FULLSCREEN_DOCK_GAP * (open_count - 1) as f64;
    let minimum_height = if preferred_fits {
        FULLSCREEN_DOCK_PREFERRED_MIN_HEIGHT
    } else {
        FULLSCREEN_DOCK_COMPACT_MIN_HEIGHT
    };
    let minimum_share = minimum_height + panel_chrome;
    let minimum_weight = (pair_weight / 2.0).min(minimum_share / layout_height * total_weight);
    let clamped = first_weight.clamp(minimum_weight, pair_weight - minimum_weight);
    (clamped, pair_weight - clamped)
}

/// The pointer's weight position inside the column.
pub fn pointer_weight(client_y: f64, top: f64, height: f64, total_weight: f64) -> f64 {
    (client_y - top) / height * total_weight
}

/// CSS clamps the saved width again, so shrinking the window keeps limits.
pub fn dock_width_value(width: f64) -> String {
    format!(
        "min(clamp({}px, {}px, {}%), 100%)",
        FULLSCREEN_DOCK_MIN_WIDTH,
        width,
        FULLSCREEN_DOCK_MAX_WIDTH_SHARE * 100.0
    )
}

/// The column width if its edge were at `client_x`, from the inline end.
pub fn dock_width_at(client_x: f64, end: f64, rtl: bool) -> f64 {
    if rtl {
        client_x - end
    } else {
        end - client_x
    }
}

pub fn clamp_dock_width(width: f64, maximum_width: f64) -> f64 {
    width
        .clamp(FULLSCREEN_DOCK_MIN_WIDTH, maximum_width)
        .round()
}

/// Arrow keys move the edge: towards the inline start widens the dock.
pub fn width_key_delta(key: &str, rtl: bool) -> Option<f64> {
    let towards_start = match key {
        "ArrowLeft" => !rtl,
        "ArrowRight" => rtl,
        _ => return None,
    };
    Some(if towards_start {
        FULLSCREEN_DOCK_KEY_STEP_PX
    } else {
        -FULLSCREEN_DOCK_KEY_STEP_PX
    })
}

/// Arrow keys move a divider by the key step, as weight.
pub fn resize_key_movement(key: &str, layout_height: f64, total_weight: f64) -> Option<f64> {
    let pixels = match key {
        "ArrowUp" => -FULLSCREEN_DOCK_KEY_STEP_PX,
        "ArrowDown" => FULLSCREEN_DOCK_KEY_STEP_PX,
        _ => return None,
    };
    Some(pixels / layout_height * total_weight)
}

/// Where a dragged dock lands among the others, hit-tested against the
/// target layout's midpoints rather than the animating panels.
pub fn reorder_insertion_index(
    open: &[&str],
    dragged: &str,
    weight_of: impl Fn(&str) -> f64,
    top: f64,
    height: f64,
    client_y: f64,
) -> usize {
    let total: f64 = open.iter().map(|name| weight_of(name)).sum();
    let mut insertion = open.iter().filter(|name| **name != dragged).count();
    let mut weight_before = 0.0;
    let mut other_index = 0;
    for dock in open {
        if *dock != dragged {
            let midpoint = top + (weight_before + weight_of(dock) / 2.0) / total * height;
            if client_y < midpoint {
                insertion = other_index;
                break;
            }
            other_index += 1;
        }
        weight_before += weight_of(dock);
    }
    insertion
}

/// A collapsed dock that opens alone expands, so it does not come back as
/// just its header.
pub fn expand_collapsed_on_open(open_count: usize, collapsed: bool) -> bool {
    open_count == 1 && collapsed
}

/// The arrangement key the watcher compares: dock and weight pairs.
pub fn arrangement_key(open: &[&str], weight_of: impl Fn(&str) -> f64) -> String {
    open.iter()
        .map(|dock| format!("{dock}:{}", weight_of(dock)))
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_order_and_pointers() {
        let open = open_docks(
            &FULLSCREEN_DOCK_ORDER,
            |dock| dock == "comments",
            Some("metadata"),
        );
        assert_eq!(open, ["metadata", "comments"]);
        assert!(is_other_pointer(Some(2), Some(1)));
        assert!(!is_other_pointer(None, Some(1)));
        assert!(!is_other_pointer(Some(1), Some(1)));
    }

    #[test]
    fn geometry_and_push() {
        assert_eq!(
            video_geometry(0.0, 0.0, 200.0, 100.0, 100.0, 100.0),
            Some((100.0, 100.0, 50.0))
        );
        assert_eq!(video_geometry(0.0, 0.0, 200.0, 100.0, 0.0, 100.0), None);
        assert_eq!(floating_inline_end(true, 10.0, 90.0), 10.0);
        assert_eq!(floating_inline_end(false, 10.0, 90.0), 90.0);
        assert!(push_needs_animation(10.0, 10.5));
        assert!(!push_needs_animation(10.0, 10.4));
        let (scale, x, y) =
            video_push_start((200.0, 100.0, 50.0), (100.0, 80.0, 40.0), 10.0, 4.0, false).unwrap();
        assert_eq!((scale, x, y), (2.0, 10.0, 6.0));
        assert_eq!(
            video_push_start((1.0, 0.0, 0.0), (0.0, 0.0, 0.0), 0.0, 0.0, false),
            None
        );
    }

    #[test]
    fn insets_and_slots() {
        let open = ["metadata", "comments"];
        let (start, end) = dock_insets(&open, "metadata", |_| 1.0);
        assert!(start.contains("safe-area-inset-top"));
        assert!(end.contains("* 0.5"));
        let (start, end) = dock_insets(&open, "comments", |_| 1.0);
        assert!(start.contains("* 0.5"));
        assert!(end.contains("safe-area-inset-bottom"));
        assert_eq!(slot_animation(0.0, 100.0, 0.0, 100.0), None);
        assert_eq!(slot_animation(0.0, 50.0, 0.0, 100.0), Some((0.5, true)));
        assert_eq!(slot_start_translate(0.0, 10.0, 100.0, 0.5), -35.0);
        let steps = inverse_scale_steps(0.25);
        assert_eq!(steps.len(), 17);
        assert_eq!(steps[0], 0.25);
        assert_eq!(steps[16], 1.0);
        assert_eq!(dock_bounds_height(500.0, 60.0), 440.0);
        assert_eq!(dock_bounds_height(50.0, 60.0), 1.0);
    }

    #[test]
    fn resize_and_width_rules() {
        let open = ["metadata", "comments"];
        assert!(dock_can_resize(false, &open, "metadata"));
        assert!(!dock_can_resize(false, &open, "comments"));
        assert!(!dock_can_resize(true, &open, "metadata"));
        assert!(dock_can_reorder(false, &open, "comments"));
        assert!(!dock_can_reorder(false, &["metadata"], "metadata"));
        // Two tall docks keep the preferred minimum.
        let (first, second) = clamp_dock_boundary(2, 2.0, 2.0, 0.01, 800.0);
        assert!(first > 0.9 && (first + second - 2.0).abs() < 1e-9);
        // A dense stack only keeps the compact minimum.
        let (first, _) = clamp_dock_boundary(4, 2.0, 4.0, 0.01, 800.0);
        assert!(first < 0.6);
        assert_eq!(pointer_weight(300.0, 100.0, 400.0, 2.0), 1.0);
        assert_eq!(
            dock_width_value(400.0),
            "min(clamp(260px, 400px, 70%), 100%)"
        );
        assert_eq!(dock_width_at(700.0, 1000.0, false), 300.0);
        assert_eq!(dock_width_at(300.0, 0.0, true), 300.0);
        assert_eq!(clamp_dock_width(100.0, 700.0), 260.0);
        assert_eq!(clamp_dock_width(900.4, 700.0), 700.0);
    }

    #[test]
    fn keys_reorder_and_misc() {
        assert_eq!(width_key_delta("ArrowLeft", false), Some(20.0));
        assert_eq!(width_key_delta("ArrowLeft", true), Some(-20.0));
        assert_eq!(width_key_delta("ArrowUp", false), None);
        assert_eq!(resize_key_movement("ArrowDown", 400.0, 2.0), Some(0.1));
        assert_eq!(resize_key_movement("ArrowLeft", 400.0, 2.0), None);
        let open = ["metadata", "comments", "queue"];
        assert_eq!(
            reorder_insertion_index(&open, "queue", |_| 1.0, 0.0, 300.0, 40.0),
            0
        );
        assert_eq!(
            reorder_insertion_index(&open, "metadata", |_| 1.0, 0.0, 300.0, 290.0),
            2
        );
        assert!(expand_collapsed_on_open(1, true));
        assert!(!expand_collapsed_on_open(2, true));
        assert_eq!(
            arrangement_key(&open[..2], |_| 1.0),
            "metadata:1,comments:1"
        );
    }
}
