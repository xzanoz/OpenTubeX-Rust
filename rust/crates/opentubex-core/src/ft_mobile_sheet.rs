//! Port of the pure layout-string and drag-decision logic in
//! `src/renderer/components/FtMobileSheet/FtMobileSheet.vue`
//! (`restingTop`, `sheetStyle`, the activation thresholds in `moveDrag`,
//! the expand/collapse/close decision in `endDrag`, and
//! `handleHeaderClick`'s guard).
//!
//! Caller boundary: the DOM, pointer capture, `getComputedStyle` /
//! `DOMMatrixReadOnly` resolution (`resolveTop`), animation, timers, and
//! Vue reactivity stay in the caller; this module computes the same CSS
//! strings and decisions from values the caller measured. Thresholds are
//! strict comparisons exactly as in JavaScript: a drag of exactly 8px does
//! activate, exactly -60px does not expand, exactly 80px neither collapses
//! nor closes by distance, and the flick velocity must exceed 0.6 px/ms.

/// JavaScript number-to-string for the pixel values interpolated into CSS:
/// integral values print without a decimal point.
fn js_number(value: f64) -> String {
    if value == value.trunc() && value.is_finite() {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `restingTop`: the resting top edge, below the status bar. Not expanded:
/// the measured `sheetTop`; expanded over a portrait Shorts player: 30% of
/// the viewport height; otherwise the very top. Always raised to at least
/// the safe-area inset.
pub fn resting_top(
    expanded: bool,
    sheet_top_px: f64,
    shorts_player: bool,
    landscape: bool,
) -> String {
    let top = if !expanded {
        format!("{}px", js_number(sheet_top_px))
    } else if shorts_player && !landscape {
        "calc(var(--phone-viewport-height, 100dvh) * 0.3)".to_string()
    } else {
        "0px".to_string()
    };
    format!("max(var(--app-safe-area-inset-top, 0px), {top})")
}

/// The style object from `sheetStyle`.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetStyle {
    pub inset_block_start: String,
    pub block_size: String,
}

/// `sheetStyle`: `None` when not docked; otherwise the motion top when one
/// is held, else the resting top, with the block size filling the rest of
/// the viewport.
pub fn sheet_style(
    docked: bool,
    motion_top: Option<&str>,
    resting_top: &str,
) -> Option<SheetStyle> {
    if !docked {
        return None;
    }
    let inset = motion_top.unwrap_or(resting_top);
    Some(SheetStyle {
        inset_block_start: inset.to_string(),
        block_size: format!("calc(var(--phone-viewport-height, 100dvh) - {inset})"),
    })
}

/// What `moveDrag` decides before a drag becomes active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragActivation {
    /// Under the 8px threshold in both axes: keep waiting.
    Waiting,
    /// More horizontal than vertical: abandon the drag.
    Horizontal,
    /// Vertical drag: activate.
    Vertical,
}

/// The activation check in `moveDrag` from the pointer's displacement.
pub fn drag_activation(distance_y: f64, distance_x: f64) -> DragActivation {
    let horizontal = distance_x.abs();
    if distance_y.abs().max(horizontal) < 8.0 {
        DragActivation::Waiting
    } else if horizontal > distance_y.abs() {
        DragActivation::Horizontal
    } else {
        DragActivation::Vertical
    }
}

/// `drag.top = Math.max(drag.minTop, drag.startTop + drag.distance)`.
pub fn drag_top(min_top: f64, start_top: f64, distance: f64) -> f64 {
    min_top.max(start_top + distance)
}

/// What `endDrag` decides when an active drag ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragEnd {
    Expand,
    Collapse,
    Close,
    /// Settle back to the resting top.
    Settle,
}

/// The decision in `endDrag`. `elapsed_ms` is `performance.now() - start`
/// measured by the caller; a zero elapsed with distance over 20px closes,
/// matching JavaScript's division by zero yielding `Infinity`.
pub fn drag_end(expanded: bool, shorts_player: bool, distance: f64, elapsed_ms: f64) -> DragEnd {
    let expand = !expanded && distance < -60.0;
    let collapse = expanded && !shorts_player && distance > 80.0;
    let close = !collapse && (distance > 80.0 || (distance > 20.0 && distance / elapsed_ms > 0.6));
    if close {
        DragEnd::Close
    } else if expand {
        DragEnd::Expand
    } else if collapse {
        DragEnd::Collapse
    } else {
        DragEnd::Settle
    }
}

/// `handleHeaderClick`'s guard: the click is handled unless a drag
/// suppressed it, and keyboard clicks (`detail === 0`) always go through.
pub fn header_click_handled(suppress_drag_click: bool, detail: i64) -> bool {
    !suppress_drag_click || detail == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resting_top_variants() {
        assert_eq!(
            resting_top(false, 120.0, false, false),
            "max(var(--app-safe-area-inset-top, 0px), 120px)"
        );
        assert_eq!(
            resting_top(false, 120.5, true, false),
            "max(var(--app-safe-area-inset-top, 0px), 120.5px)"
        );
        assert_eq!(
            resting_top(true, 120.0, true, false),
            "max(var(--app-safe-area-inset-top, 0px), calc(var(--phone-viewport-height, 100dvh) * 0.3))"
        );
        assert_eq!(
            resting_top(true, 120.0, true, true),
            "max(var(--app-safe-area-inset-top, 0px), 0px)"
        );
        assert_eq!(
            resting_top(true, 120.0, false, false),
            "max(var(--app-safe-area-inset-top, 0px), 0px)"
        );
    }

    #[test]
    fn sheet_style_only_when_docked() {
        assert_eq!(sheet_style(false, None, "10px"), None);
        let style = sheet_style(true, None, "10px").unwrap();
        assert_eq!(style.inset_block_start, "10px");
        assert_eq!(
            style.block_size,
            "calc(var(--phone-viewport-height, 100dvh) - 10px)"
        );
        let held = sheet_style(true, Some("0px"), "10px").unwrap();
        assert_eq!(held.inset_block_start, "0px");
    }

    #[test]
    fn drag_activation_thresholds() {
        assert_eq!(drag_activation(7.9, 0.0), DragActivation::Waiting);
        assert_eq!(drag_activation(0.0, -7.9), DragActivation::Waiting);
        assert_eq!(drag_activation(8.0, 0.0), DragActivation::Vertical);
        assert_eq!(drag_activation(8.0, 8.0), DragActivation::Vertical);
        assert_eq!(drag_activation(8.0, 9.0), DragActivation::Horizontal);
        assert_eq!(drag_top(24.0, 100.0, -90.0), 24.0);
        assert_eq!(drag_top(24.0, 100.0, 50.0), 150.0);
    }

    #[test]
    fn drag_end_expand_collapse_close_settle() {
        assert_eq!(drag_end(false, false, -61.0, 300.0), DragEnd::Expand);
        assert_eq!(drag_end(false, false, -60.0, 300.0), DragEnd::Settle);
        assert_eq!(drag_end(true, false, 81.0, 300.0), DragEnd::Collapse);
        // A Shorts player never collapses; the same drag closes instead.
        assert_eq!(drag_end(true, true, 81.0, 300.0), DragEnd::Close);
        assert_eq!(drag_end(false, false, 81.0, 300.0), DragEnd::Close);
        assert_eq!(drag_end(false, false, 80.0, 300.0), DragEnd::Settle);
    }

    #[test]
    fn drag_end_flick_velocity() {
        // 30px in 40ms = 0.75 px/ms: closes. In 100ms it settles.
        assert_eq!(drag_end(false, false, 30.0, 40.0), DragEnd::Close);
        assert_eq!(drag_end(false, false, 30.0, 100.0), DragEnd::Settle);
        // Exactly 20px or exactly 0.6 px/ms does not close.
        assert_eq!(drag_end(false, false, 20.0, 10.0), DragEnd::Settle);
        assert_eq!(drag_end(false, false, 30.0, 50.0), DragEnd::Settle);
        // Zero elapsed: Infinity velocity in JavaScript.
        assert_eq!(drag_end(false, false, 21.0, 0.0), DragEnd::Close);
    }

    #[test]
    fn header_click_guard() {
        assert!(header_click_handled(false, 1));
        assert!(!header_click_handled(true, 1));
        assert!(header_click_handled(true, 0));
    }
}
