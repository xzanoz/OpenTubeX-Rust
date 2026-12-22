//! Port of `src/renderer/views/Home/HomeShelf.vue` (pure logic).
//!
//! Caller boundary: rendering the shelf, arrows and pages, measuring
//! the viewport, the `ResizeObserver`, slide/swipe animation and
//! pointer capture, focus handling and TV row scrolling stay with
//! the caller, as does the shelf layout calculation
//! (`getHomeShelfLayout` in `homeShelfPagination.js`, ported
//! separately) and the swipe-finish threshold
//! (`shouldFinishPageSwipe`, also ported separately). There is no JS
//! unit test for this component; the tests below follow the source
//! branches.

pub const DEFAULT_ITEM_MIN_WIDTH: f64 = 260.0;
pub const DEFAULT_ITEM_GAP: f64 = 12.0;

/// A TV row renders its items in batches of this many as focus or a
/// pointer nears the end.
pub const TV_ROW_BATCH: usize = 24;
/// Items the focus can reach from the last rendered one before the
/// next TV batch shows.
pub const TV_ROW_LOOKAHEAD: usize = 6;

/// Slide duration in milliseconds before the animation-speed
/// multiplier divides it.
pub const SLIDE_DURATION_MS: f64 = 240.0;
pub const SLIDE_EASING: &str = "cubic-bezier(0.2, 0, 0, 1)";

/// A shelf layout: how many items a page holds and whether the
/// paging arrows show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShelfLayout {
    pub page_size: usize,
    pub show_controls: bool,
}

/// The `layout` computed: the TV layout puts the whole row on one
/// page with no paging controls; otherwise the caller's measured
/// layout (`getHomeShelfLayout`) passes through.
pub fn layout(tv_layout: bool, item_count: usize, measured: ShelfLayout) -> ShelfLayout {
    if tv_layout {
        ShelfLayout {
            page_size: item_count.max(1),
            show_controls: false,
        }
    } else {
        measured
    }
}

/// `pageCount`: at least one page even when empty. A zero page size
/// cannot come from the layout helpers; it mirrors the JS division,
/// where a non-empty shelf would have infinitely many pages.
pub fn page_count(item_count: usize, page_size: usize) -> usize {
    if page_size == 0 {
        if item_count == 0 {
            1
        } else {
            usize::MAX
        }
    } else {
        item_count.div_ceil(page_size).max(1)
    }
}

/// `renderedPages`: the current page plus the companion page beside
/// it during a swipe or slide, sorted so pages keep DOM order. A
/// missing, current or out-of-range companion renders one page.
pub fn rendered_pages(
    page_index: usize,
    companion_page: Option<usize>,
    page_count: usize,
) -> Vec<usize> {
    match companion_page {
        Some(companion) if companion != page_index && companion < page_count => {
            if companion < page_index {
                vec![companion, page_index]
            } else {
                vec![page_index, companion]
            }
        }
        _ => vec![page_index],
    }
}

/// The item range `itemsForPage` slices out, clamped to the items
/// that exist. A TV row ignores the page and shows its rendered
/// prefix.
pub fn items_range(
    tv_layout: bool,
    page: usize,
    page_size: usize,
    tv_item_count: usize,
    item_count: usize,
) -> (usize, usize) {
    if tv_layout {
        (0, tv_item_count.min(item_count))
    } else {
        let start = page.saturating_mul(page_size).min(item_count);
        let end = start.saturating_add(page_size).min(item_count);
        (start, end)
    }
}

/// `renderMoreTvItems`: grows the rendered prefix by one batch,
/// possibly past the end, only while items remain unrendered.
pub fn render_more_tv_items(tv_item_count: usize, item_count: usize) -> usize {
    if tv_item_count < item_count {
        tv_item_count + TV_ROW_BATCH
    } else {
        tv_item_count
    }
}

/// Whether focusing the item at `index` is close enough to the last
/// rendered one to reveal the next TV batch. The caller passes
/// `None` when the focused element is not a shelf item.
pub fn reveal_more_on_focus(index: Option<usize>, tv_item_count: usize) -> bool {
    match index {
        Some(index) => index + TV_ROW_LOOKAHEAD >= tv_item_count,
        None => false,
    }
}

/// The page clamp when items or the page count change: `None` when
/// the current page and companion are still valid and the watcher
/// returns early, otherwise the page to move to.
pub fn clamped_page(
    page_index: usize,
    companion_page: Option<usize>,
    page_count: usize,
) -> Option<usize> {
    let page = page_index.min(page_count.saturating_sub(1));
    if page == page_index && companion_page.unwrap_or(0) < page_count {
        None
    } else {
        Some(page)
    }
}

/// `changePage`'s target: clamped to the page range, `None` when
/// the move would stay on the current page.
pub fn change_page_target(page_index: usize, offset: i64, page_count: usize) -> Option<usize> {
    let last = page_count.saturating_sub(1) as i64;
    let target = (page_index as i64 + offset).clamp(0, last) as usize;
    if target == page_index {
        None
    } else {
        Some(target)
    }
}

/// The side a page change slides from: `sign` is the side the next
/// page comes from (1 right-to-left aware), flipped going back.
pub fn slide_side(offset: i64, sign: i64) -> i64 {
    if offset > 0 {
        sign
    } else {
        -sign
    }
}

/// JavaScript number-to-string, as the template literal formats the
/// transform offset.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value == 0.0 {
        "0".to_string()
    } else if value.abs() >= 1e21 || value.abs() < 1e-6 {
        let text = format!("{value:e}");
        match text.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => text,
        }
    } else {
        format!("{value}")
    }
}

/// `pageTransform`.
pub fn page_transform(offset: f64) -> String {
    format!("translate3d({}px, 0, 0)", js_number(offset))
}

/// The slide runs only with motion allowed and a measured width;
/// otherwise the pages jump to their end positions.
pub fn slide_animates(reduced_motion: bool, width: f64) -> bool {
    !reduced_motion && width > 0.0
}

/// The previous-page arrow is disabled on the first page and the
/// next-page arrow on the last.
pub fn previous_disabled(page_index: usize) -> bool {
    page_index == 0
}

pub fn next_disabled(page_index: usize, page_count: usize) -> bool {
    page_index + 1 == page_count
}

/// A TV row arrow's class by direction (-1 start, 1 end).
pub fn tv_arrow_class(direction: i64) -> &'static str {
    if direction < 0 {
        "tvRowArrowStart"
    } else {
        "tvRowArrowEnd"
    }
}

/// A TV row arrow hides at its end of the row.
pub fn tv_arrow_hidden(direction: i64, at_start: bool, at_end: bool) -> bool {
    if direction < 0 {
        at_start
    } else {
        at_end
    }
}

/// The `data-home-shelf-page` attribute is one-based.
pub fn data_page(page: usize) -> usize {
    page + 1
}

/// Only the current page is interactive and exposed; companion
/// pages are inert and `aria-hidden`.
pub fn page_inert(page: usize, page_index: usize) -> bool {
    page != page_index
}

/// The page announcement parameters: one-based page and total.
pub fn announcement_pages(page_index: usize, page_count: usize) -> (usize, usize) {
    (page_index + 1, page_count)
}

/// `startSwipe` only tracks a primary touch pointer while paging
/// controls show outside the TV layout.
pub fn swipe_start_allowed(
    pointer_type: &str,
    is_primary: bool,
    show_controls: bool,
    tv_layout: bool,
) -> bool {
    pointer_type == "touch" && is_primary && show_controls && !tv_layout
}

/// What a swipe move does before dragging starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeMove {
    /// Under the 10px threshold in both axes: keep waiting.
    Wait,
    /// Mostly vertical: the page scrolls instead, swipe dropped.
    CancelVertical,
    /// Horizontal enough: dragging starts.
    StartDragging,
}

/// JS `Math.max`, which propagates `NaN` unlike `f64::max`.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// The drag-start decision from the horizontal distance and the
/// absolute vertical distance. With a `NaN` distance both JS
/// comparisons fail and dragging starts, as here.
pub fn swipe_move(distance: f64, vertical: f64) -> SwipeMove {
    if js_max(distance.abs(), vertical) < 10.0 {
        SwipeMove::Wait
    } else if vertical * 1.2 >= distance.abs() {
        SwipeMove::CancelVertical
    } else {
        SwipeMove::StartDragging
    }
}

/// The companion page a drag reveals: dragging left (`distance`
/// negative) reveals the page on the right. Returns the side and
/// the target page, `None` past the first or last page.
pub fn swipe_target(
    page_index: usize,
    distance: f64,
    sign: i64,
    page_count: usize,
) -> (i64, Option<usize>) {
    let side = if distance < 0.0 { 1 } else { -1 };
    let page = page_index as i64 + side * sign;
    let target = if page >= 0 && (page as usize) < page_count {
        Some(page as usize)
    } else {
        None
    };
    (side, target)
}

/// The drag offset: clamped to the viewport width toward a target
/// page, resisted to a quarter past the first or last page.
pub fn swipe_offset(distance: f64, width: f64, has_target: bool) -> f64 {
    if has_target {
        // JS Math.max(-width, Math.min(width, distance)).
        let capped = if width.is_nan() || distance.is_nan() {
            f64::NAN
        } else {
            width.min(distance)
        };
        js_max(-width, capped)
    } else {
        distance / 4.0
    }
}

/// The click ending a swipe is suppressed unless it is a keyboard
/// click (`detail` 0) or no swipe click is pending.
pub fn suppress_swipe_click(has_pending_pointer: bool, detail: i64) -> bool {
    has_pending_pointer && detail != 0
}

/// A resize entry only updates the shelf width when positive and
/// the shelf is rendered.
pub fn resize_accepted(width: f64, is_rendered: bool) -> bool {
    width > 0.0 && is_rendered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tv_layout_takes_the_whole_row() {
        let measured = ShelfLayout {
            page_size: 3,
            show_controls: true,
        };
        assert_eq!(
            layout(true, 40, measured),
            ShelfLayout {
                page_size: 40,
                show_controls: false
            }
        );
        // An empty TV row still has a page size of one.
        assert_eq!(layout(true, 0, measured).page_size, 1);
        assert_eq!(layout(false, 40, measured), measured);
    }

    #[test]
    fn page_count_rounds_up_with_a_floor_of_one() {
        assert_eq!(page_count(0, 3), 1);
        assert_eq!(page_count(3, 3), 1);
        assert_eq!(page_count(4, 3), 2);
        assert_eq!(page_count(9, 3), 3);
        assert_eq!(page_count(0, 0), 1);
        assert_eq!(page_count(5, 0), usize::MAX);
    }

    #[test]
    fn rendered_pages_sort_the_companion_in() {
        assert_eq!(rendered_pages(2, None, 5), [2]);
        assert_eq!(rendered_pages(2, Some(2), 5), [2]);
        assert_eq!(rendered_pages(2, Some(3), 5), [2, 3]);
        assert_eq!(rendered_pages(2, Some(1), 5), [1, 2]);
        // A companion past the shrunken page count is dropped.
        assert_eq!(rendered_pages(2, Some(5), 5), [2]);
    }

    #[test]
    fn items_range_slices_pages_and_tv_prefixes() {
        assert_eq!(items_range(false, 0, 3, 24, 10), (0, 3));
        assert_eq!(items_range(false, 3, 3, 24, 10), (9, 10));
        // A page past the end slices nothing.
        assert_eq!(items_range(false, 9, 3, 24, 10), (10, 10));
        assert_eq!(items_range(true, 0, 40, 24, 40), (0, 24));
        assert_eq!(items_range(true, 0, 40, 48, 40), (0, 40));
    }

    #[test]
    fn tv_batches_grow_and_reveal_on_focus() {
        assert_eq!(render_more_tv_items(24, 100), 48);
        // The batch may overshoot the end, as in the source.
        assert_eq!(render_more_tv_items(24, 30), 48);
        assert_eq!(render_more_tv_items(48, 30), 48);
        assert!(!reveal_more_on_focus(Some(17), 24));
        assert!(reveal_more_on_focus(Some(18), 24));
        assert!(reveal_more_on_focus(Some(23), 24));
        assert!(!reveal_more_on_focus(None, 24));
    }

    #[test]
    fn clamped_page_only_when_out_of_range() {
        assert_eq!(clamped_page(1, None, 3), None);
        assert_eq!(clamped_page(1, Some(2), 3), None);
        // Items removed under the current page.
        assert_eq!(clamped_page(4, None, 3), Some(2));
        // A stale companion forces the reset even on a valid page.
        assert_eq!(clamped_page(1, Some(3), 3), Some(1));
        assert_eq!(clamped_page(0, None, 1), None);
    }

    #[test]
    fn change_page_clamps_and_skips_noops() {
        assert_eq!(change_page_target(0, 1, 3), Some(1));
        assert_eq!(change_page_target(0, -1, 3), None);
        assert_eq!(change_page_target(2, 1, 3), None);
        assert_eq!(change_page_target(0, 10, 3), Some(2));
        assert_eq!(change_page_target(1, 0, 3), None);
        assert_eq!(slide_side(1, 1), 1);
        assert_eq!(slide_side(-1, 1), -1);
        // RTL flips the side the next page comes from.
        assert_eq!(slide_side(1, -1), -1);
        assert_eq!(slide_side(-1, -1), 1);
    }

    #[test]
    fn transforms_and_slide_gating() {
        assert_eq!(page_transform(0.0), "translate3d(0px, 0, 0)");
        assert_eq!(page_transform(-0.0), "translate3d(0px, 0, 0)");
        assert_eq!(page_transform(120.5), "translate3d(120.5px, 0, 0)");
        assert_eq!(page_transform(f64::NAN), "translate3d(NaNpx, 0, 0)");
        assert!(slide_animates(false, 800.0));
        assert!(!slide_animates(true, 800.0));
        assert!(!slide_animates(false, 0.0));
    }

    #[test]
    fn arrows_pages_and_announcement() {
        assert!(previous_disabled(0));
        assert!(!previous_disabled(1));
        assert!(next_disabled(2, 3));
        assert!(!next_disabled(1, 3));
        assert_eq!(tv_arrow_class(-1), "tvRowArrowStart");
        assert_eq!(tv_arrow_class(1), "tvRowArrowEnd");
        assert!(tv_arrow_hidden(-1, true, false));
        assert!(!tv_arrow_hidden(-1, false, true));
        assert!(tv_arrow_hidden(1, false, true));
        assert_eq!(data_page(0), 1);
        assert!(!page_inert(1, 1));
        assert!(page_inert(2, 1));
        assert_eq!(announcement_pages(1, 3), (2, 3));
    }

    #[test]
    fn swipe_start_gating() {
        assert!(swipe_start_allowed("touch", true, true, false));
        assert!(!swipe_start_allowed("mouse", true, true, false));
        assert!(!swipe_start_allowed("touch", false, true, false));
        assert!(!swipe_start_allowed("touch", true, false, false));
        assert!(!swipe_start_allowed("touch", true, true, true));
    }

    #[test]
    fn swipe_move_thresholds() {
        assert_eq!(swipe_move(5.0, 9.0), SwipeMove::Wait);
        assert_eq!(swipe_move(9.9, 0.0), SwipeMove::Wait);
        // Vertical wins ties through the 1.2 factor: page scrolls.
        assert_eq!(swipe_move(12.0, 10.0), SwipeMove::CancelVertical);
        assert_eq!(swipe_move(0.0, 30.0), SwipeMove::CancelVertical);
        assert_eq!(swipe_move(-40.0, 10.0), SwipeMove::StartDragging);
        assert_eq!(swipe_move(10.0, 0.0), SwipeMove::StartDragging);
        // JS comparisons with NaN all fail, so dragging starts.
        assert_eq!(swipe_move(f64::NAN, 0.0), SwipeMove::StartDragging);
    }

    #[test]
    fn swipe_target_and_offset() {
        // Dragging left reveals the next page on the right.
        assert_eq!(swipe_target(1, -50.0, 1, 3), (1, Some(2)));
        assert_eq!(swipe_target(1, 50.0, 1, 3), (-1, Some(0)));
        // Past the ends there is no target; zero distance goes back.
        assert_eq!(swipe_target(2, -50.0, 1, 3), (1, None));
        assert_eq!(swipe_target(0, 0.0, 1, 3), (-1, None));
        // RTL: the next page comes from the left.
        assert_eq!(swipe_target(1, 50.0, -1, 3), (-1, Some(2)));
        assert_eq!(swipe_offset(-50.0, 800.0, true), -50.0);
        assert_eq!(swipe_offset(-900.0, 800.0, true), -800.0);
        assert_eq!(swipe_offset(900.0, 800.0, true), 800.0);
        // Resisted past the ends.
        assert_eq!(swipe_offset(-100.0, 800.0, false), -25.0);
        assert!(swipe_offset(f64::NAN, 800.0, true).is_nan());
    }

    #[test]
    fn swipe_click_suppression_and_resize() {
        assert!(suppress_swipe_click(true, 1));
        assert!(!suppress_swipe_click(true, 0));
        assert!(!suppress_swipe_click(false, 1));
        assert!(resize_accepted(800.0, true));
        assert!(!resize_accepted(0.0, true));
        assert!(!resize_accepted(800.0, false));
        assert!(!resize_accepted(f64::NAN, true));
    }
}
