//! Port of the pure decisions in
//! `src/renderer/composables/useGridReorder.js`: dragging grid cards
//! or list rows by their handles, with targets measured against the
//! pre-drag layout.
//!
//! Caller boundary: Vue, DOM measurement and classes, pointer capture
//! and listeners, edge auto-scroll, haptics, frame writes, pointer
//! hold, `computeReorderOffsets` for linear lists, animations, and
//! the commit render stay with the caller. This module carries the
//! drag thresholds, session gates, slot geometry, target choice,
//! proposed order, grid offsets, and settle/cancel decisions. There
//! is no JavaScript unit test for this composable; tests follow the
//! source branches.

/// Pointer travel (CSS px) before a non-touch drag begins.
pub const DRAG_THRESHOLD: f64 = 4.0;
/// Touch travel that cancels a clickable handle's hold (it scrolls).
pub const TOUCH_SLOP: f64 = 8.0;
/// Edge auto-scroll zone width; cards are taller than tabs.
pub const SCROLL_EDGE: f64 = 64.0;
/// Auto-scroll speed, CSS px per millisecond at the scroller's edge.
pub const SCROLL_SPEED: f64 = 0.9;
/// Holding at the edge crosses a playlist of hundreds of videos in
/// seconds: the hold boost multiple for the edge auto-scroll.
pub const SCROLL_HOLD_BOOST: f64 = 4.0;
/// Classes the drag sets on the list and the dragged item.
pub const ACTIVE_CLASS: &str = "reorderActive";
pub const GRID_CLASS: &str = "reorderGrid";
pub const DRAGGED_CLASS: &str = "reorderDragged";
pub const DROPPING_CLASS: &str = "reorderDropping";

/// Whether `onPointerDown` starts a session: no session yet, primary
/// pointer, main button, an element target inside a handle's item,
/// and the item's list inside the bound host.
#[derive(Clone, Copy, Debug)]
pub struct PointerDown {
    pub has_session: bool,
    pub is_primary: bool,
    pub button: i32,
    pub target_is_element: bool,
    pub found_item: bool,
    pub host_contains_list: bool,
}

pub fn accepts_pointer_down(input: PointerDown) -> bool {
    !input.has_session
        && input.is_primary
        && input.button == 0
        && input.target_is_element
        && input.found_item
        && input.host_contains_list
}

/// Non-clickable handles suppress the press (selection, focus,
/// long-press menu) and capture the pointer at once; clickable ones
/// keep focus/click and capture only once the drag begins. Touch on a
/// clickable handle waits for a still hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PressBehavior {
    pub prevent_default: bool,
    pub capture_now: bool,
    pub touch_hold: bool,
    /// Events listen on the window until capture, else on the list.
    pub listen_on_window: bool,
}

pub fn press_behavior(clickable_handles: bool, pointer_is_touch: bool) -> PressBehavior {
    PressBehavior {
        prevent_default: !clickable_handles,
        capture_now: !clickable_handles,
        touch_hold: clickable_handles && pointer_is_touch,
        listen_on_window: clickable_handles,
    }
}

/// `onTouchMove`: once a touch hold started the drag, single-touch
/// moves stop scrolling the page.
pub fn touch_move_prevented(
    session_touch: bool,
    started: bool,
    touch_count: usize,
    cancelable: bool,
) -> bool {
    session_touch && started && touch_count == 1 && cancelable
}

/// `begin` needs at least two items and the dragged item among them.
pub fn can_begin(item_count: usize, source_index: Option<usize>) -> bool {
    item_count >= 2 && source_index.is_some()
}

/// What a pointer move does before the drag has started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreDragMove {
    /// Released where this window could not see it, or a touch that
    /// moved past the slop and scrolls instead.
    Cancel,
    /// Still within the threshold (or waiting out a touch hold).
    Wait,
    Begin,
}

/// The pre-start branch of `onPointerMove`. `distance` is the
/// hypotenuse from the press point.
pub fn pre_drag_move(touch: bool, buttons: i32, distance: f64) -> PreDragMove {
    if !touch && buttons == 0 {
        return PreDragMove::Cancel;
    }
    if touch {
        return if distance > TOUCH_SLOP {
            PreDragMove::Cancel
        } else {
            PreDragMove::Wait
        };
    }
    if distance < DRAG_THRESHOLD {
        PreDragMove::Wait
    } else {
        PreDragMove::Begin
    }
}

/// Whether appended items can join mid-drag (`addItems`): not while
/// dropping, nothing removed, and the existing items unchanged in
/// place. Anything else cancels the drag.
pub fn accepts_appended_items(dropping: bool, any_removed: bool, existing_unchanged: bool) -> bool {
    !dropping && !any_removed && existing_unchanged
}

/// One measured slot, relative to the list without translation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Layout facts `measure` derives from the slots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Every slot shares the first slot's left (within 1px): a list.
    pub linear: bool,
    /// Vertical gap between the first two slots.
    pub gap: f64,
    pub bounds_left: f64,
    pub bounds_top: f64,
    pub bounds_right: f64,
    pub bounds_bottom: f64,
}

/// Derives the layout; needs at least two slots, as `begin` ensures.
pub fn measure_layout(slots: &[Slot]) -> Option<Layout> {
    let (first, second) = (slots.first()?, slots.get(1)?);
    Some(Layout {
        linear: slots
            .iter()
            .all(|slot| (slot.left - first.left).abs() < 1.0),
        gap: second.top - first.top - first.height,
        bounds_left: slots
            .iter()
            .map(|slot| slot.left)
            .fold(f64::INFINITY, f64::min),
        bounds_top: first.top,
        bounds_right: slots
            .iter()
            .map(|slot| slot.left + slot.width)
            .fold(f64::NEG_INFINITY, f64::max),
        bounds_bottom: slots
            .iter()
            .map(|slot| slot.top + slot.height)
            .fold(f64::NEG_INFINITY, f64::max),
    })
}

/// The auto-scroll edge zone: [`SCROLL_EDGE`], capped at a quarter of
/// the visible height, but never under a pixel, so a view mostly
/// covered by pinned bars still has an edge to hold against.
pub fn scroll_edge_zone(view_top: f64, view_bottom: f64) -> f64 {
    1.0f64.max(SCROLL_EDGE.min((view_bottom - view_top) / 4.0))
}

/// JS `clamp`: `Math.min(Math.max(value, min), max)`, NaN-propagating.
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if value.is_nan() || min.is_nan() || max.is_nan() {
        return f64::NAN;
    }
    value.max(min).min(max)
}

/// The dragged card's clamped position in `update`: pointer minus
/// list origin minus grab point, kept inside the bounds.
pub fn dragged_position(
    pointer: (f64, f64),
    origin: (f64, f64),
    grab: (f64, f64),
    layout: &Layout,
    source: &Slot,
) -> (f64, f64) {
    (
        clamp(
            pointer.0 - origin.0 - grab.0,
            layout.bounds_left,
            layout.bounds_right - source.width,
        ),
        clamp(
            pointer.1 - origin.1 - grab.1,
            layout.bounds_top,
            layout.bounds_bottom - source.height,
        ),
    )
}

/// The target index in `update`: nearest slot, ties keeping the
/// earlier index. Lists compare where the card would rest at each
/// index (so a tall card can pass a shorter one); grids compare card
/// and cell centers.
pub fn target_index(
    slots: &[Slot],
    source_index: usize,
    linear: bool,
    dragged_left: f64,
    dragged_top: f64,
) -> usize {
    let source = slots[source_index];
    let mut target = source_index;
    let mut nearest = f64::INFINITY;
    for (index, slot) in slots.iter().enumerate() {
        let distance = if linear {
            let rest_top = if index > source_index {
                slot.top + slot.height - source.height
            } else {
                slot.top
            };
            (dragged_top - rest_top).abs()
        } else {
            (dragged_left + source.width / 2.0 - slot.left - slot.width / 2.0)
                .hypot(dragged_top + source.height / 2.0 - slot.top - slot.height / 2.0)
        };
        if distance < nearest {
            target = index;
            nearest = distance;
        }
    }
    target
}

/// `proposedOrder`: the dragged ID moved to the target index.
pub fn proposed_order<T: Clone>(ids: &[T], source_index: usize, target_index: usize) -> Vec<T> {
    let mut order: Vec<T> = ids
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != source_index)
        .map(|(_, id)| id.clone())
        .collect();
    order.insert(target_index.min(order.len()), ids[source_index].clone());
    order
}

/// Grid offsets in `applyOffsets`: each item slides from its own slot
/// to the slot its proposed position occupies. Returns one `(x, y)`
/// per item in original order; linear lists use the caller's
/// `computeReorderOffsets` instead.
pub fn grid_offsets(slots: &[Slot], source_index: usize, target: usize) -> Vec<(f64, f64)> {
    let order: Vec<usize> =
        proposed_order(&(0..slots.len()).collect::<Vec<_>>(), source_index, target);
    let mut offsets = vec![(0.0, 0.0); slots.len()];
    for (position, &original) in order.iter().enumerate() {
        offsets[original] = (
            slots[position].left - slots[original].left,
            slots[position].top - slots[original].top,
        );
    }
    offsets
}

/// The `translate` style value for an offset: empty at rest.
pub fn translate_value(x: f64, y: f64) -> String {
    if x == 0.0 && y == 0.0 {
        String::new()
    } else {
        format!("{}px {}px", js_number(x), js_number(y))
    }
}

fn js_number(value: f64) -> String {
    if value == value.trunc() && value.is_finite() {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// What `settle` commits after the card glides home: only a drop that
/// changed the index commits the proposed order.
pub fn settle_commits(drop: bool, source_index: usize, target_index: usize) -> bool {
    drop && target_index != source_index
}

/// The target a settle glides to: the drop target, or back to the
/// source slot when cancelled (Escape).
pub fn settle_target(drop: bool, source_index: usize, target_index: usize) -> usize {
    if drop {
        target_index
    } else {
        source_index
    }
}

/// Escape cancels unless the card is already dropping.
pub fn escape_cancels(key: &str, dropping: bool) -> bool {
    key == "Escape" && !dropping
}

/// `onPointerCancel`: a `lostpointercapture` from anything but the
/// list is ignored (capturing releases implicit capture elsewhere);
/// the session pointer's cancel ends the drag.
pub fn pointer_cancel_ends(
    event_type: &str,
    target_is_list: bool,
    event_pointer_id: i64,
    session_pointer_id: Option<i64>,
) -> bool {
    if event_type == "lostpointercapture" && !target_is_list {
        return false;
    }
    session_pointer_id == Some(event_pointer_id)
}

/// `cancel` does nothing once dropping; `finish` still runs then.
pub fn cancel_allowed(has_session: bool, dropping: bool) -> bool {
    has_session && !dropping
}

/// `contentOrigin`: where the list's content starts on screen.
pub fn content_origin(
    bounds_left: f64,
    bounds_top: f64,
    scroll_left: f64,
    scroll_top: f64,
) -> (f64, f64) {
    (bounds_left - scroll_left, bounds_top - scroll_top)
}

/// `currentTranslation`'s `translate` parsing: `none` is zero, else
/// the space-separated px values. The caller adds the transform
/// matrix translation.
pub fn parse_translate(translate: &str) -> (f64, f64) {
    if translate == "none" {
        return (0.0, 0.0);
    }
    let mut parts = translate.split(' ').map(parse_float_prefix);
    (parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0))
}

/// JS `Number.parseFloat`: the longest numeric prefix, else `NaN`.
fn parse_float_prefix(text: &str) -> f64 {
    let end = text
        .char_indices()
        .find(|(index, ch)| {
            !ch.is_ascii_digit() && !matches!(ch, '.' | '-' | '+' | 'e' | 'E')
                || (*index > 0
                    && matches!(ch, '-' | '+')
                    && !matches!(text.as_bytes()[index - 1], b'e' | b'E'))
        })
        .map_or(text.len(), |(index, _)| index);
    text[..end].parse().unwrap_or(f64::NAN)
}

/// Whether a scroller element scrolls vertically (`overflowY` test).
pub fn overflow_scrolls(overflow_y: &str) -> bool {
    overflow_y.contains("auto") || overflow_y.contains("scroll")
}

/// What `addItems` does when rows join or leave mid-drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinedItems {
    /// The measured items no longer match: the drag ends, and a drop
    /// that still settles is canceled too.
    Cancel,
    /// Dropping: joining rows are ignored, the settle stands.
    Ignore,
    /// Rows joined at either end; `prepended` shifted the source
    /// index, so a drag past the rows rendered at its start keeps
    /// going into rows that join later.
    Accept { prepended: usize },
}

/// `addItems`: items may join at either end, such as from a next
/// page or a row window extending. `prepended` is where the first
/// measured item now sits (`None` when it is gone),
/// `any_removed_item` whether a removed node was an item (other
/// removed nodes, such as placeholders, do not count), and
/// `existing_unchanged` whether every measured item still sits at
/// its index plus `prepended`.
pub fn joined_items_decision(
    dropping: bool,
    prepended: Option<usize>,
    any_removed_item: bool,
    existing_unchanged: bool,
) -> JoinedItems {
    let Some(prepended) = prepended else {
        return JoinedItems::Cancel;
    };
    if any_removed_item || !existing_unchanged {
        return JoinedItems::Cancel;
    }
    if dropping {
        return JoinedItems::Ignore;
    }
    JoinedItems::Accept { prepended }
}

/// The source index after rows joined: it moves with its item.
pub fn source_index_after_join(source_index: usize, prepended: usize) -> usize {
    source_index + prepended
}

/// One ancestor of the list, innermost first, as `findScrollers`
/// walks it. The walk stops before `body`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollerAncestor<'a> {
    pub overflow_y: &'a str,
    pub position_fixed: bool,
    pub is_body: bool,
}

/// `findScrollers`: what can scroll the list, innermost first, as
/// ancestor indices plus whether the document scroller joins as the
/// outermost. A fixed ancestor, such as a dialog, ends the walk
/// without the document: the page behind it does not move it.
pub fn find_scrollers(ancestors: &[ScrollerAncestor]) -> (Vec<usize>, bool) {
    let mut scrollers = Vec::new();
    for (index, ancestor) in ancestors.iter().enumerate() {
        if ancestor.is_body {
            break;
        }
        if overflow_scrolls(ancestor.overflow_y) {
            scrollers.push(index);
        }
        if ancestor.position_fixed {
            return (scrollers, false);
        }
    }
    (scrollers, true)
}

/// Whether a row's translate is rewritten this frame. Offsets are
/// sums whose rounding errors change with every measurement, so a
/// sub-hundredth-pixel change keeps the old value instead of
/// restarting every passed row's transition.
pub fn offset_changed(previous: (f64, f64), next: (f64, f64)) -> bool {
    (next.0 - previous.0).abs() >= 0.01 || (next.1 - previous.1).abs() >= 0.01
}

/// Whether a window resize restarts the edge auto-scroll: the edge
/// can reach a pointer that rests, unless the drop is settling.
pub fn resize_restarts_edge_scroll(dropping: bool) -> bool {
    !dropping
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(left: f64, top: f64) -> Slot {
        Slot {
            left,
            top,
            width: 100.0,
            height: 50.0,
        }
    }

    #[test]
    fn pointer_down_and_press_behavior() {
        let ok = PointerDown {
            has_session: false,
            is_primary: true,
            button: 0,
            target_is_element: true,
            found_item: true,
            host_contains_list: true,
        };
        assert!(accepts_pointer_down(ok));
        assert!(!accepts_pointer_down(PointerDown { button: 2, ..ok }));
        assert!(!accepts_pointer_down(PointerDown {
            has_session: true,
            ..ok
        }));
        assert_eq!(
            press_behavior(false, true),
            PressBehavior {
                prevent_default: true,
                capture_now: true,
                touch_hold: false,
                listen_on_window: false
            }
        );
        assert_eq!(
            press_behavior(true, true),
            PressBehavior {
                prevent_default: false,
                capture_now: false,
                touch_hold: true,
                listen_on_window: true
            }
        );
        assert!(touch_move_prevented(true, true, 1, true));
        assert!(!touch_move_prevented(true, false, 1, true));
        assert!(can_begin(2, Some(0)));
        assert!(!can_begin(1, Some(0)));
        assert!(!can_begin(3, None));
    }

    #[test]
    fn pre_drag_thresholds() {
        assert_eq!(pre_drag_move(false, 1, 3.9), PreDragMove::Wait);
        assert_eq!(pre_drag_move(false, 1, 4.0), PreDragMove::Begin);
        assert_eq!(pre_drag_move(false, 0, 100.0), PreDragMove::Cancel);
        assert_eq!(pre_drag_move(true, 0, 8.0), PreDragMove::Wait);
        assert_eq!(pre_drag_move(true, 1, 8.1), PreDragMove::Cancel);
        assert!(accepts_appended_items(false, false, true));
        assert!(!accepts_appended_items(false, true, true));
        assert!(!accepts_appended_items(true, false, true));
    }

    #[test]
    fn layout_geometry() {
        let list = [slot(0.0, 0.0), slot(0.5, 60.0), slot(0.0, 120.0)];
        let layout = measure_layout(&list).unwrap();
        assert!(layout.linear);
        assert_eq!(layout.gap, 10.0);
        assert_eq!(layout.bounds_bottom, 170.0);
        let grid = [slot(0.0, 0.0), slot(110.0, 0.0), slot(0.0, 60.0)];
        let layout = measure_layout(&grid).unwrap();
        assert!(!layout.linear);
        assert_eq!(layout.bounds_right, 210.0);
        assert_eq!(measure_layout(&list[..1]), None);
        assert_eq!(scroll_edge_zone(0.0, 800.0), 64.0);
        assert_eq!(scroll_edge_zone(0.0, 160.0), 40.0);
        assert_eq!(clamp(5.0, 0.0, 10.0), 5.0);
        assert!(clamp(f64::NAN, 0.0, 10.0).is_nan());
        let (left, top) =
            dragged_position((500.0, -50.0), (0.0, 0.0), (10.0, 10.0), &layout, &grid[0]);
        assert_eq!((left, top), (110.0, 0.0));
    }

    #[test]
    fn target_choice_linear_and_grid() {
        // Tall source passing a shorter row: rest tops decide.
        let slots = [
            Slot {
                left: 0.0,
                top: 0.0,
                width: 100.0,
                height: 100.0,
            },
            slot(0.0, 110.0),
            slot(0.0, 170.0),
        ];
        assert_eq!(target_index(&slots, 0, true, 0.0, 0.0), 0);
        assert_eq!(target_index(&slots, 0, true, 0.0, 65.0), 1);
        assert_eq!(target_index(&slots, 0, true, 0.0, 130.0), 2);
        let grid = [
            slot(0.0, 0.0),
            slot(110.0, 0.0),
            slot(0.0, 60.0),
            slot(110.0, 60.0),
        ];
        assert_eq!(target_index(&grid, 0, false, 105.0, 55.0), 3);
        assert_eq!(target_index(&grid, 0, false, 0.0, 0.0), 0);
    }

    #[test]
    fn order_offsets_and_translate() {
        assert_eq!(
            proposed_order(&["a", "b", "c", "d"], 0, 2),
            ["b", "c", "a", "d"]
        );
        assert_eq!(proposed_order(&["a", "b", "c"], 2, 0), ["c", "a", "b"]);
        let grid = [slot(0.0, 0.0), slot(110.0, 0.0), slot(0.0, 60.0)];
        assert_eq!(
            grid_offsets(&grid, 0, 1),
            [(110.0, 0.0), (-110.0, 0.0), (0.0, 0.0)]
        );
        assert_eq!(translate_value(0.0, 0.0), "");
        assert_eq!(translate_value(10.0, -5.5), "10px -5.5px");
    }

    #[test]
    fn settle_and_cancel_decisions() {
        assert!(settle_commits(true, 0, 2));
        assert!(!settle_commits(true, 1, 1));
        assert!(!settle_commits(false, 0, 2));
        assert_eq!(settle_target(false, 1, 3), 1);
        assert!(escape_cancels("Escape", false));
        assert!(!escape_cancels("Escape", true));
        assert!(pointer_cancel_ends("pointercancel", false, 7, Some(7)));
        assert!(!pointer_cancel_ends(
            "lostpointercapture",
            false,
            7,
            Some(7)
        ));
        assert!(pointer_cancel_ends("lostpointercapture", true, 7, Some(7)));
        assert!(!pointer_cancel_ends("pointercancel", true, 8, Some(7)));
        assert!(cancel_allowed(true, false));
        assert!(!cancel_allowed(true, true));
        assert_eq!(content_origin(100.0, 200.0, 0.0, 30.0), (100.0, 170.0));
        assert_eq!(parse_translate("none"), (0.0, 0.0));
        assert_eq!(parse_translate("10px -5.5px"), (10.0, -5.5));
        assert!(overflow_scrolls("auto"));
        assert!(!overflow_scrolls("hidden"));
    }
    #[test]
    fn rows_joining_at_either_end_keep_the_drag_going() {
        // A next page appends: nothing prepended.
        assert_eq!(
            joined_items_decision(false, Some(0), false, true),
            JoinedItems::Accept { prepended: 0 }
        );
        // The row window extends upward past the initial render:
        // the source index shifts with its item.
        assert_eq!(
            joined_items_decision(false, Some(100), false, true),
            JoinedItems::Accept { prepended: 100 }
        );
        assert_eq!(source_index_after_join(250, 100), 350);
        // A removed item, a vanished first item, or a moved measured
        // item cancels; dropping ignores joins instead.
        assert_eq!(
            joined_items_decision(false, Some(0), true, true),
            JoinedItems::Cancel
        );
        assert_eq!(
            joined_items_decision(false, None, false, true),
            JoinedItems::Cancel
        );
        assert_eq!(
            joined_items_decision(false, Some(5), false, false),
            JoinedItems::Cancel
        );
        assert_eq!(
            joined_items_decision(true, Some(0), false, true),
            JoinedItems::Ignore
        );
        // A mostly covered view still keeps a 1px edge zone.
        assert_eq!(scroll_edge_zone(100.0, 102.0), 1.0);
    }

    #[test]
    fn scrollers_are_found_inside_out_and_dialogs_stop_at_fixed() {
        let ancestors = [
            ScrollerAncestor {
                overflow_y: "auto",
                position_fixed: false,
                is_body: false,
            },
            ScrollerAncestor {
                overflow_y: "visible",
                position_fixed: false,
                is_body: false,
            },
            ScrollerAncestor {
                overflow_y: "scroll",
                position_fixed: false,
                is_body: false,
            },
            ScrollerAncestor {
                overflow_y: "visible",
                position_fixed: false,
                is_body: true,
            },
        ];
        assert_eq!(find_scrollers(&ancestors), (vec![0, 2], true));
        // A fixed dialog ancestor: no document scroller behind it.
        let dialog = [
            ScrollerAncestor {
                overflow_y: "auto",
                position_fixed: false,
                is_body: false,
            },
            ScrollerAncestor {
                overflow_y: "visible",
                position_fixed: true,
                is_body: false,
            },
            ScrollerAncestor {
                overflow_y: "scroll",
                position_fixed: false,
                is_body: false,
            },
        ];
        assert_eq!(find_scrollers(&dialog), (vec![0], false));
        assert_eq!(find_scrollers(&[]), (vec![], true));
    }

    #[test]
    fn unchanged_offsets_do_not_restart_row_transitions() {
        assert!(!offset_changed((0.0, 120.0), (0.004, 120.009)));
        assert!(offset_changed((0.0, 120.0), (0.0, 120.01)));
        assert!(offset_changed((0.0, 0.0), (-30.0, 0.0)));
        assert!(resize_restarts_edge_scroll(false));
        assert!(!resize_restarts_edge_scroll(true));
    }
}
