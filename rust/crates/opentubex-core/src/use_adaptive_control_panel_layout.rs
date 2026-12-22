//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/useAdaptiveControlPanelLayout.js`.
//!
//! Caller boundary: DOM measurement, observers, class toggling, and Vue
//! refs stay with the caller, which passes measured bounds, visibility
//! facts, and platform flags in. This module holds the overflow math, the
//! compact-mode priority rules, and the scheduling decisions.

/// Compact modes in the priority order they are applied while the bar
/// overflows.
pub const COMPACT_CLASSES: &[&str] = &[
    "ft-controls-hide-highlight-label",
    "ft-controls-compact-chapters",
    "ft-controls-stack-times",
    "ft-controls-overflow-pip",
    "ft-controls-overflow-captions",
    "ft-controls-overflow-marker",
];
pub const STACK_TIMES_CLASS: &str = "ft-controls-stack-times";
pub const MEASURING_CLASS: &str = "ft-controls-measuring";
pub const VOLUME_GROUP_CLASS: &str = "ft-volume-control-group";
pub const TIME_DISPLAY_GROUP_CLASS: &str = "ft-time-display-group";
pub const CONTROL_GLASS_CLASS: &str = "ft-control-glass";
pub const RIGHT_CONTROL_GLASS_CLASS: &str = "ft-right-control-glass";
pub const HIDDEN_CONTROL_ATTRIBUTE: &str = "data-ft-control-hidden";
/// The quick playback-rate bar reserves at most this much width.
pub const QUICK_RATE_MAX_RESERVED_WIDTH: f64 = 180.0;
pub const QUICK_RATE_WINDOW_FRACTION: f64 = 0.7;
/// Edge and width comparisons allow one pixel of slack.
pub const OVERFLOW_SLACK: f64 = 1.0;

/// Full-window transitions scale the player container; margins stay in the
/// same visual coordinate space as the bounding rectangles.
pub fn inline_scale(panel_bounds_width: f64, client_width: f64) -> f64 {
    if client_width > 0.0 {
        panel_bounds_width / client_width
    } else {
        1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChildMeasurement {
    pub left: f64,
    pub right: f64,
    pub width: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    /// Hidden, `shaka-hidden`, the right glass, `display: none`, or
    /// absolutely positioned children take no part.
    pub skipped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverflowMeasurement {
    pub overflows: bool,
    pub content_width: f64,
}

pub fn measure_panel_overflow(
    panel_left: f64,
    panel_right: f64,
    panel_bounds_width: f64,
    client_width: f64,
    children: &[ChildMeasurement],
) -> OverflowMeasurement {
    let scale = inline_scale(panel_bounds_width, client_width);
    let mut content_width = 0.0;
    let mut crosses_panel_edge = false;
    for child in children.iter().filter(|child| !child.skipped) {
        crosses_panel_edge |=
            child.left < panel_left - OVERFLOW_SLACK || child.right > panel_right + OVERFLOW_SLACK;
        content_width += child.width + (child.margin_left * scale) + (child.margin_right * scale);
    }
    OverflowMeasurement {
        overflows: crosses_panel_edge || content_width > panel_bounds_width + scale,
        content_width: if scale > 0.0 {
            content_width / scale
        } else {
            content_width
        },
    }
}

/// Which visible controls a compact mode can affect. The caller reports
/// whether each control is present and not hidden; the overflow modes
/// only exist on Capacitor. Unknown classes count as affecting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisibleControls {
    pub highlight_button: bool,
    pub chapters_button: bool,
    pub pip_button: bool,
    pub captions_button: bool,
    pub marker_button: bool,
}

pub fn compact_class_affects_visible_control(
    compact_class: &str,
    is_capacitor: bool,
    visible: VisibleControls,
) -> bool {
    match compact_class {
        "ft-controls-hide-highlight-label" => visible.highlight_button,
        "ft-controls-compact-chapters" => visible.chapters_button,
        "ft-controls-stack-times" => true,
        "ft-controls-overflow-pip" => is_capacitor && visible.pip_button,
        "ft-controls-overflow-captions" => is_capacitor && visible.captions_button,
        "ft-controls-overflow-marker" => is_capacitor && visible.marker_button,
        _ => true,
    }
}

/// The width the quick playback-rate bar wants to keep.
pub fn quick_rate_reserved_width(scroll_width: f64, window_inner_width: f64) -> f64 {
    scroll_width
        .min((window_inner_width * QUICK_RATE_WINDOW_FRACTION).min(QUICK_RATE_MAX_RESERVED_WIDTH))
}

/// Whether the live panel already fits without cloning: no compact classes,
/// no width-transitioning highlight/chapter buttons, the quick-rate bar
/// not shrunk, and no overflow.
pub fn live_uncompacted_panel_fits(
    has_compact_class: bool,
    visible: VisibleControls,
    quick_rate: Option<(f64, f64)>, // (client width, reserved width)
    overflows: bool,
) -> bool {
    if has_compact_class || visible.highlight_button || visible.chapters_button {
        return false;
    }
    if let Some((client_width, reserved_width)) = quick_rate {
        if client_width + OVERFLOW_SLACK < reserved_width {
            return false;
        }
    }
    !overflows
}

/// Whether stack-times is the only compact class that can apply, so the
/// panel toggles directly instead of measuring a clone.
pub fn only_stack_times_applies(
    is_capacitor: bool,
    has_quick_rate_bar: bool,
    visible: VisibleControls,
) -> bool {
    !is_capacitor && !has_quick_rate_bar && !visible.highlight_button && !visible.chapters_button
}

/// The classes the direct toggle path switches: the first three compact
/// classes follow the overflow decision, the rest stay off.
pub fn direct_toggle_classes(needs_compact: bool) -> Vec<&'static str> {
    if needs_compact {
        COMPACT_CLASSES[..3].to_vec()
    } else {
        Vec::new()
    }
}

/// With a remembered uncompacted width, compact again at or below it.
pub fn needs_compact_from_cached_width(client_width: f64, uncompacted_content_width: f64) -> bool {
    client_width <= uncompacted_content_width + OVERFLOW_SLACK
}

/// Clone measurement: apply compact classes in priority order while the
/// panel still overflows. `overflows_after` reports the overflow state
/// after each class that affects a visible control; classes that affect
/// nothing are still added, without a re-read.
pub fn applied_compact_classes(
    initially_overflows: bool,
    affects: &[bool],
    overflows_after: &[bool],
) -> Vec<&'static str> {
    let mut applied = Vec::new();
    let mut overflows = initially_overflows;
    let mut reads = overflows_after.iter();
    for (index, compact_class) in COMPACT_CLASSES.iter().enumerate() {
        if !overflows {
            break;
        }
        applied.push(*compact_class);
        if affects.get(index).copied().unwrap_or(true) {
            overflows = reads.next().copied().unwrap_or(false);
        }
    }
    applied
}

/// What an update does: measure afresh, or only re-check the current
/// modes against the new size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutUpdate {
    Measure,
    Recheck,
    Keep,
}

pub fn layout_update(
    measure: bool,
    compact: bool,
    client_width: f64,
    measured_panel_width: f64,
    overflows: bool,
) -> LayoutUpdate {
    if measure {
        LayoutUpdate::Measure
    } else if (compact && client_width > measured_panel_width) || overflows {
        LayoutUpdate::Recheck
    } else {
        LayoutUpdate::Keep
    }
}

/// Background tabs and the scroll mini player never schedule layout.
pub fn should_schedule_layout(
    is_active_tab: bool,
    scroll_mini_player_active: bool,
    scroll_mini_player_animating: bool,
    has_scroll_mini_player_drag_style: bool,
) -> bool {
    is_active_tab
        && !scroll_mini_player_active
        && !scroll_mini_player_animating
        && !has_scroll_mini_player_drag_style
}

/// A resize of anything but the panel, the time group, or the preset
/// strip invalidates the remembered widths.
pub fn resize_invalidates_widths(
    target_is_panel: bool,
    target_is_time_group: bool,
    target_is_quick_rate_bar: bool,
) -> bool {
    !target_is_panel && !target_is_time_group && !target_is_quick_rate_bar
}

/// The right glass pill spans the visible right buttons, in unscaled
/// panel coordinates.
pub fn right_glass_geometry(
    panel_left: f64,
    panel_bounds_width: f64,
    client_width: f64,
    first_button_left: f64,
    last_button_right: f64,
) -> (f64, f64) {
    let scale = inline_scale(panel_bounds_width, client_width);
    (
        (first_button_left - panel_left) / scale,
        (last_button_right - first_button_left) / scale,
    )
}

/// A pointer released outside the volume group blurs its pointer focus.
pub fn pointer_outside_bounds(
    client_x: f64,
    client_y: f64,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
) -> bool {
    client_x < left || client_x > right || client_y < top || client_y > bottom
}

/// Pointer leaving with no buttons pressed blurs pointer focus.
pub fn pointer_leave_blurs(buttons: i64) -> bool {
    buttons == 0
}

/// A mutation schedules layout unless it is the panel itself, an SVG
/// element, a non-attribute change inside the time group, inside a
/// long-hidden subtree, or a class attribute that did not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MutationFacts {
    pub target_is_panel: bool,
    pub target_is_svg: bool,
    pub is_attribute_change: bool,
    pub inside_time_group: bool,
    pub has_hidden_ancestor: bool,
    pub hidden_ancestor_is_target: bool,
    pub was_hidden_before: bool,
    pub class_changed: bool,
}

pub fn mutation_schedules_layout(facts: MutationFacts) -> bool {
    if facts.target_is_panel
        || facts.target_is_svg
        || (!facts.is_attribute_change && facts.inside_time_group)
    {
        return false;
    }
    if facts.has_hidden_ancestor && (!facts.hidden_ancestor_is_target || facts.was_hidden_before) {
        return false;
    }
    !facts.is_attribute_change || facts.class_changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child(left: f64, width: f64) -> ChildMeasurement {
        ChildMeasurement {
            left,
            right: left + width,
            width,
            margin_left: 0.0,
            margin_right: 0.0,
            skipped: false,
        }
    }

    #[test]
    fn overflow_counts_width_and_edges() {
        let fits = measure_panel_overflow(
            0.0,
            300.0,
            300.0,
            300.0,
            &[child(0.0, 100.0), child(100.0, 150.0)],
        );
        assert!(!fits.overflows);
        assert_eq!(fits.content_width, 250.0);
        let wide = measure_panel_overflow(
            0.0,
            300.0,
            300.0,
            300.0,
            &[child(0.0, 200.0), child(200.0, 150.0)],
        );
        assert!(wide.overflows);
        // A child crossing the edge overflows even when widths fit, and
        // skipped children do not count.
        let mut skipped = child(0.0, 500.0);
        skipped.skipped = true;
        let edge = measure_panel_overflow(0.0, 300.0, 300.0, 300.0, &[child(250.0, 60.0), skipped]);
        assert!(edge.overflows);
        assert_eq!(edge.content_width, 60.0);
    }

    #[test]
    fn scaled_panels_measure_in_client_units() {
        // Bounds are twice the client width during a transition.
        let mut with_margins = child(0.0, 100.0);
        with_margins.margin_left = 10.0;
        let measured = measure_panel_overflow(0.0, 600.0, 600.0, 300.0, &[with_margins]);
        assert_eq!(measured.content_width, 60.0);
        assert_eq!(inline_scale(600.0, 0.0), 1.0);
    }

    #[test]
    fn compact_classes_need_visible_controls() {
        let visible = VisibleControls {
            highlight_button: true,
            pip_button: true,
            ..VisibleControls::default()
        };
        assert!(compact_class_affects_visible_control(
            "ft-controls-hide-highlight-label",
            false,
            visible
        ));
        assert!(!compact_class_affects_visible_control(
            "ft-controls-compact-chapters",
            false,
            visible
        ));
        assert!(compact_class_affects_visible_control(
            STACK_TIMES_CLASS,
            false,
            visible
        ));
        // Overflow modes are Capacitor-only.
        assert!(!compact_class_affects_visible_control(
            "ft-controls-overflow-pip",
            false,
            visible
        ));
        assert!(compact_class_affects_visible_control(
            "ft-controls-overflow-pip",
            true,
            visible
        ));
        assert!(compact_class_affects_visible_control(
            "other", false, visible
        ));
    }

    #[test]
    fn live_fit_and_direct_toggle_rules() {
        let none = VisibleControls::default();
        assert!(live_uncompacted_panel_fits(false, none, None, false));
        assert!(!live_uncompacted_panel_fits(true, none, None, false));
        assert!(!live_uncompacted_panel_fits(
            false,
            none,
            Some((100.0, 180.0)),
            false
        ));
        assert!(live_uncompacted_panel_fits(
            false,
            none,
            Some((179.0, 180.0)),
            false
        ));
        assert_eq!(quick_rate_reserved_width(500.0, 1000.0), 180.0);
        assert_eq!(quick_rate_reserved_width(500.0, 200.0), 140.0);
        assert!(only_stack_times_applies(false, false, none));
        assert!(!only_stack_times_applies(true, false, none));
        assert_eq!(direct_toggle_classes(true), COMPACT_CLASSES[..3]);
        assert!(direct_toggle_classes(false).is_empty());
        assert!(needs_compact_from_cached_width(401.0, 400.0));
        assert!(!needs_compact_from_cached_width(402.0, 400.0));
    }

    #[test]
    fn clone_measurement_applies_in_priority_order() {
        // Fits after the second affecting class.
        let applied = applied_compact_classes(true, &[true, true, true], &[true, false]);
        assert_eq!(applied, COMPACT_CLASSES[..2]);
        // A class affecting nothing is added without consuming a read.
        let applied = applied_compact_classes(true, &[false, true], &[false]);
        assert_eq!(applied, COMPACT_CLASSES[..2]);
        assert!(applied_compact_classes(false, &[], &[]).is_empty());
        // Never fits: every class applies.
        let applied = applied_compact_classes(true, &[true; 6], &[true; 6]);
        assert_eq!(applied, COMPACT_CLASSES);
    }

    #[test]
    fn update_and_schedule_decisions() {
        assert_eq!(
            layout_update(true, false, 300.0, 300.0, false),
            LayoutUpdate::Measure
        );
        assert_eq!(
            layout_update(false, true, 400.0, 300.0, false),
            LayoutUpdate::Recheck
        );
        assert_eq!(
            layout_update(false, false, 300.0, 300.0, true),
            LayoutUpdate::Recheck
        );
        assert_eq!(
            layout_update(false, true, 300.0, 300.0, false),
            LayoutUpdate::Keep
        );
        assert!(should_schedule_layout(true, false, false, false));
        assert!(!should_schedule_layout(false, false, false, false));
        assert!(!should_schedule_layout(true, true, false, false));
        assert!(resize_invalidates_widths(false, false, false));
        assert!(!resize_invalidates_widths(false, false, true));
    }

    #[test]
    fn glass_and_pointer_geometry() {
        assert_eq!(
            right_glass_geometry(10.0, 600.0, 300.0, 410.0, 590.0),
            (200.0, 90.0)
        );
        assert!(pointer_outside_bounds(5.0, 5.0, 10.0, 20.0, 0.0, 10.0));
        assert!(!pointer_outside_bounds(15.0, 5.0, 10.0, 20.0, 0.0, 10.0));
        assert!(pointer_leave_blurs(0));
        assert!(!pointer_leave_blurs(1));
    }

    #[test]
    fn mutation_filter() {
        let base = MutationFacts {
            is_attribute_change: true,
            class_changed: true,
            ..MutationFacts::default()
        };
        assert!(mutation_schedules_layout(base));
        assert!(!mutation_schedules_layout(MutationFacts {
            target_is_panel: true,
            ..base
        }));
        assert!(!mutation_schedules_layout(MutationFacts {
            class_changed: false,
            ..base
        }));
        assert!(!mutation_schedules_layout(MutationFacts {
            has_hidden_ancestor: true,
            hidden_ancestor_is_target: true,
            was_hidden_before: true,
            ..base
        }));
        // A control that just became visible schedules.
        assert!(mutation_schedules_layout(MutationFacts {
            was_hidden_before: true,
            ..base
        }));
        // Character data outside the time group schedules.
        assert!(mutation_schedules_layout(MutationFacts::default()));
        assert!(!mutation_schedules_layout(MutationFacts {
            inside_time_group: true,
            ..MutationFacts::default()
        }));
    }
}
