//! Pure decisions of `src/renderer/helpers/overlayScrollbars.js`.
//!
//! Caller boundary: DOM creation, observers, animations, pointer capture,
//! computed styles, the store and Android scrollbar calls stay with the
//! caller. It hands in measured sizes, offsets and style values.

pub const VIEWPORT_ATTRIBUTE: &str = "data-overlayscrollbars-viewport";
pub const KEEP_END_ATTRIBUTE: &str = "data-scrollbar-keep-end";
pub const CLICK_SCROLL_ATTRIBUTE: &str = "data-scrollbar-click-scroll";
pub const ALWAYS_VISIBLE_ATTRIBUTE: &str = "data-scrollbar-always-visible";
/// A remaining range up to this size is rounding at fractional zoom.
pub const SCROLL_BOUNDARY_TOLERANCE: f64 = 1.0;
pub const CLICK_SCROLL_DISTANCE: f64 = 0.9;
pub const UNPOSITIONED_VIEWPORT_ERROR: &str =
    "Overlay scrollbars need a positioned scroll container, use position: relative instead of static";
pub const CLIPPED_OVERFLOW: [&str; 2] = ["hidden", "clip"];
pub const ANIMATION_END_EVENTS: [&str; 4] = [
    "transitionend",
    "transitioncancel",
    "animationend",
    "animationcancel",
];
/// Transitions of these cannot change a scroll range.
pub const PAINT_ONLY_PROPERTIES: [&str; 11] = [
    "background-color",
    "border-color",
    "box-shadow",
    "color",
    "fill",
    "filter",
    "opacity",
    "outline-color",
    "stroke",
    "text-decoration-color",
    "visibility",
];

pub fn scrollbar_class(axis: char) -> &'static str {
    if axis == 'x' {
        "os-scrollbar os-scrollbar-horizontal os-scrollbar-handle-interactive os-scrollbar-cornerless os-scrollbar-unusable"
    } else {
        "os-scrollbar os-scrollbar-vertical os-scrollbar-handle-interactive os-scrollbar-cornerless os-scrollbar-unusable"
    }
}

/// A static container hands the bars to an ancestor; report it once.
pub fn static_container_reported(is_page: bool, already_reported: bool, position: &str) -> bool {
    !is_page && !already_reported && position == "static"
}

pub fn scroll_range(scroll_size: f64, client_size: f64) -> f64 {
    (scroll_size - client_size).max(0.0)
}

pub fn bar_usable(overflow: &str, range: f64) -> bool {
    !CLIPPED_OVERFLOW.contains(&overflow) && range > SCROLL_BOUNDARY_TOLERANCE
}

/// Handle length share of the track, as the `--os-viewport-percent` value.
pub fn viewport_percent(usable: bool, client_size: f64, scroll_size: f64) -> String {
    let percent = if usable {
        client_size / scroll_size
    } else {
        1.0
    };
    format!("{percent:.4}")
}

pub fn cornerless(horizontal_usable: bool, vertical_usable: bool) -> bool {
    !horizontal_usable || !vertical_usable
}

pub fn at_scroll_end(range: f64, scroll_top: f64) -> bool {
    range > SCROLL_BOUNDARY_TOLERANCE && scroll_top >= range - SCROLL_BOUNDARY_TOLERANCE
}

/// A container at its end stays there through viewport resizes, and with
/// keep-end while content grows, unless scrolled away since.
#[allow(clippy::too_many_arguments)]
pub fn snap_back_to_end(
    is_page: bool,
    at_end: bool,
    client_height_changed: bool,
    keep_end: bool,
    range_grew: bool,
    scroll_top: f64,
    previous_range: f64,
    range: f64,
) -> bool {
    !is_page
        && at_end
        && (client_height_changed
            || (keep_end && range_grew && scroll_top >= previous_range - SCROLL_BOUNDARY_TOLERANCE))
        && scroll_top < range - SCROLL_BOUNDARY_TOLERANCE
}

/// An unchanged measurement skips the update unless forced.
pub fn update_skipped(force: bool, measurement: &str, previous: &str) -> bool {
    !force && measurement == previous
}

pub fn measurement_key(parts: &[&str]) -> String {
    parts.join(",")
}

/// Sticky track offsets from the bar and container box values.
pub fn sticky_block(
    bar_top: f64,
    bar_border_top: f64,
    bar_padding_top: f64,
    container_padding_top: f64,
) -> f64 {
    bar_top + bar_border_top + bar_padding_top - container_padding_top
}

#[allow(clippy::too_many_arguments)]
pub fn sticky_inline(
    rtl: bool,
    bar_right: f64,
    bar_border_right: f64,
    bar_padding_right: f64,
    container_padding_right: f64,
    bar_left: f64,
    bar_border_left: f64,
    bar_padding_left: f64,
    container_padding_left: f64,
) -> f64 {
    if rtl {
        bar_right + bar_border_right + bar_padding_right - container_padding_right
    } else {
        bar_left + bar_border_left + bar_padding_left - container_padding_left
    }
}

/// The extra pixel covers ranges rounded down at fractional zoom levels.
pub fn track_travel(range: f64) -> f64 {
    if range > 0.0 {
        range + 1.0
    } else {
        0.0
    }
}

pub fn sticky_geometry_key(block: f64, inline: f64, range_x: f64, range_y: f64) -> String {
    format!("{block},{inline},{range_x},{range_y}")
}

/// Handle travel from the scroll offset without scroll-linked animations.
pub fn handle_travel(offset: f64, range: f64, span: f64, axis: char, rtl: bool) -> f64 {
    let travel = (offset.abs() / range).min(1.0) * span;
    if axis == 'x' && rtl {
        -travel
    } else {
        travel
    }
}

pub fn handle_span(track_size: f64, handle_size: f64) -> f64 {
    (track_size - handle_size).max(0.0)
}

/// Scroll-linked handle transforms; RTL flips the horizontal end.
pub fn handle_end_transform(axis: char, rtl: bool) -> &'static str {
    match (axis, rtl) {
        ('x', true) => "translateX(calc(-100cqi + 100%))",
        ('x', false) => "translateX(calc(100cqi - 100%))",
        _ => "translateY(calc(100cqb - 100%))",
    }
}

pub fn handle_start_transform(axis: char) -> &'static str {
    if axis == 'x' {
        "translateX(0px)"
    } else {
        "translateY(0px)"
    }
}

/// A scroll event after a range change may be the browser clamping the
/// offset, which must not count as scrolling away from the end.
pub fn scroll_sync_action(
    intended: bool,
    range: f64,
    known_range: f64,
    at_end: bool,
    scroll_top: f64,
) -> &'static str {
    if !intended && range != known_range {
        if at_end && scroll_top >= range - SCROLL_BOUNDARY_TOLERANCE {
            "keep-end-and-update"
        } else {
            "update"
        }
    } else {
        "recompute-at-end"
    }
}

/// Where along the handle it was grabbed, as a ratio that stays under the
/// pointer when the handle's length changes.
pub fn grab_ratio(axis: char, rtl: bool, pointer: f64, handle_start: f64, handle_end: f64) -> f64 {
    let length = handle_end - handle_start;
    if axis == 'x' && rtl {
        (handle_end - pointer) / length
    } else {
        (pointer - handle_start) / length
    }
}

/// Drag progress: the grab point placed under the pointer in the track.
pub fn drag_progress(
    axis: char,
    rtl: bool,
    pointer: f64,
    grab: f64,
    track_start: f64,
    track_end: f64,
    span: f64,
) -> Option<f64> {
    if span <= 0.0 {
        return None;
    }
    let handle_offset = if axis == 'x' && rtl {
        track_end - pointer - grab
    } else {
        pointer - grab - track_start
    };
    Some((handle_offset / span).clamp(0.0, 1.0))
}

pub fn drag_scroll_offset(progress: f64, range: f64, axis: char, rtl: bool) -> Option<f64> {
    if range <= 0.0 {
        None
    } else if axis == 'x' && rtl {
        Some(-progress * range)
    } else {
        Some(progress * range)
    }
}

/// Track click direction and page distance. Offsets are physical, also in
/// RTL where scrollLeft is negative.
pub fn click_scroll_direction(pointer: f64, handle_end: f64) -> f64 {
    if pointer > handle_end {
        1.0
    } else {
        -1.0
    }
}

pub fn click_scroll_distance(client_size: f64, direction: f64) -> f64 {
    direction * client_size * CLICK_SCROLL_DISTANCE
}

/// Tracks overlay the content, so clicks pass through unless the bar opted
/// in or the setting enables them everywhere.
pub fn click_scroll_enabled(opt_in: bool, setting: bool) -> bool {
    opt_in || setting
}

pub fn auto_hide_disabled(always_visible: bool, always_show_setting: bool) -> bool {
    always_visible || always_show_setting
}

/// Blocking wheel listeners install only while a custom speed is active.
pub fn scroll_speed_handler_action(
    normalized_speed: f64,
    default_speed: f64,
    has_handler: bool,
) -> &'static str {
    let custom = normalized_speed != default_speed;
    if custom && !has_handler {
        "install"
    } else if !custom && has_handler {
        "remove"
    } else {
        "keep"
    }
}

/// Only a right-side vertical tab rail covers the page bar's edge.
pub fn page_scrollbar_right_offset(tab_bar_position: &str, rail_width: f64) -> Option<String> {
    if tab_bar_position == "right" {
        Some(format!("{rail_width}px"))
    } else {
        None
    }
}

pub fn toggle_action(enabled: bool, has_instance: bool) -> &'static str {
    match (enabled, has_instance) {
        (true, false) => "create",
        (false, true) => "destroy",
        _ => "keep",
    }
}

/// The directive leaves native scrollbars alone only for `false`.
pub fn directive_enabled(value: Option<bool>) -> bool {
    value != Some(false)
}

/// A hidden nested container keeps its layout and position unmeasured.
pub fn skipped(is_body: bool, rendered: bool) -> bool {
    !is_body && !rendered
}

pub fn maximum_scroll_top(content_end: f64, viewport_height: f64) -> f64 {
    (content_end - viewport_height).max(0.0)
}

/// Content end from a content element: its offset within the scroller,
/// height, end margin and the scroller's bottom padding.
pub fn content_end(
    offset_top: f64,
    offset_height: f64,
    margin_block_end: f64,
    padding_bottom: f64,
) -> f64 {
    offset_top + offset_height + margin_block_end + padding_bottom
}

/// Restoring clamps the target to the rendered end when one is given.
pub fn restored_scroll_top(target: f64, maximum: Option<f64>) -> f64 {
    maximum.map_or(target, |max| target.min(max))
}

/// Fractional zoom can leave the boundary a subpixel past the maximum.
pub fn scroll_top_out_of_bounds(scroll_top: f64, maximum: f64) -> bool {
    scroll_top > maximum + SCROLL_BOUNDARY_TOLERANCE
}

/// Horizontal clamp, mirrored for RTL's negative scrollLeft.
pub fn clamped_scroll_left(scroll_left: f64, maximum: f64, rtl: bool) -> Option<f64> {
    let out = if rtl {
        scroll_left < -maximum - SCROLL_BOUNDARY_TOLERANCE
    } else {
        scroll_left > maximum + SCROLL_BOUNDARY_TOLERANCE
    };
    out.then_some(if rtl { -maximum } else { maximum })
}

/// scrollWidth stops at the padding box; content borders render too.
pub fn content_width(scroll_width: f64, offset_width: f64, client_width: f64) -> f64 {
    scroll_width + offset_width - client_width
}

pub fn maximum_scroll_left(content_width: f64, client_width: f64) -> f64 {
    (content_width - client_width).max(0.0)
}

/// Animation ends that can change a scroll range schedule a remeasure;
/// paint-only transitions and the bars' own animations do not.
pub fn animation_end_remeasures(property: Option<&str>, inside_ignored: bool) -> bool {
    !inside_ignored && !property.is_some_and(|name| PAINT_ONLY_PROPERTIES.contains(&name))
}

/// Page mutations count only when elements came or went; nested containers
/// also count text changes.
pub fn mutation_content_changed(
    is_page: bool,
    has_added_element: bool,
    has_removed_element: bool,
) -> bool {
    !is_page || has_added_element || has_removed_element
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_usability() {
        assert_eq!(scroll_range(500.0, 200.0), 300.0);
        assert_eq!(scroll_range(100.0, 200.0), 0.0);
        assert!(bar_usable("auto", 50.0));
        assert!(!bar_usable("hidden", 50.0));
        assert!(!bar_usable("auto", 1.0));
        assert_eq!(viewport_percent(true, 200.0, 500.0), "0.4000");
        assert_eq!(viewport_percent(false, 200.0, 500.0), "1.0000");
        assert!(cornerless(true, false));
    }

    #[test]
    fn end_tracking() {
        assert!(at_scroll_end(300.0, 299.5));
        assert!(!at_scroll_end(1.0, 1.0));
        assert!(snap_back_to_end(
            false, true, true, false, false, 250.0, 300.0, 300.0
        ));
        assert!(!snap_back_to_end(
            true, true, true, false, false, 250.0, 300.0, 300.0
        ));
        assert_eq!(
            scroll_sync_action(false, 200.0, 300.0, true, 199.5),
            "keep-end-and-update"
        );
        assert_eq!(
            scroll_sync_action(true, 200.0, 300.0, true, 0.0),
            "recompute-at-end"
        );
    }

    #[test]
    fn handle_geometry() {
        assert_eq!(track_travel(300.0), 301.0);
        assert_eq!(track_travel(0.0), 0.0);
        assert_eq!(handle_travel(150.0, 300.0, 100.0, 'y', false), 50.0);
        assert_eq!(handle_travel(-150.0, 300.0, 100.0, 'x', true), -50.0);
        assert_eq!(
            handle_end_transform('x', true),
            "translateX(calc(-100cqi + 100%))"
        );
        assert_eq!(grab_ratio('y', false, 30.0, 10.0, 50.0), 0.5);
        assert_eq!(
            drag_progress('y', false, 60.0, 10.0, 0.0, 200.0, 100.0),
            Some(0.5)
        );
        assert_eq!(drag_scroll_offset(0.5, 300.0, 'x', true), Some(-150.0));
        assert_eq!(drag_scroll_offset(0.5, 0.0, 'y', false), None);
    }

    #[test]
    fn clicks_and_handlers() {
        assert_eq!(click_scroll_direction(90.0, 80.0), 1.0);
        assert_eq!(click_scroll_distance(200.0, -1.0), -180.0);
        assert!(click_scroll_enabled(false, true));
        assert_eq!(scroll_speed_handler_action(150.0, 100.0, false), "install");
        assert_eq!(scroll_speed_handler_action(100.0, 100.0, true), "remove");
        assert_eq!(
            page_scrollbar_right_offset("right", 48.0).as_deref(),
            Some("48px")
        );
        assert_eq!(page_scrollbar_right_offset("left", 48.0), None);
        assert_eq!(toggle_action(true, false), "create");
        assert!(!directive_enabled(Some(false)));
        assert!(directive_enabled(None));
    }

    #[test]
    fn clamping() {
        assert_eq!(maximum_scroll_top(500.0, 200.0), 300.0);
        assert_eq!(restored_scroll_top(400.0, Some(300.0)), 300.0);
        assert_eq!(restored_scroll_top(400.0, None), 400.0);
        assert!(scroll_top_out_of_bounds(301.5, 300.0));
        assert!(!scroll_top_out_of_bounds(300.5, 300.0));
        assert_eq!(clamped_scroll_left(-400.0, 300.0, true), Some(-300.0));
        assert_eq!(clamped_scroll_left(200.0, 300.0, false), None);
        assert!(!animation_end_remeasures(Some("opacity"), false));
        assert!(animation_end_remeasures(Some("height"), false));
        assert!(!mutation_content_changed(true, false, false));
    }
}
