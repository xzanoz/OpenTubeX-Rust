//! The overflow layout logic of `WatchVideoToolbar.vue`
//! (`src/renderer/components/WatchVideoToolbar/WatchVideoToolbar.vue`),
//! the video options toolbar under the player.
//!
//! Caller boundary: Vue rendering and slots, measuring the DOM
//! (computed styles, bounding rects, rendered items), the resize
//! and mutation observers, animation frames, tab presentation,
//! picture-in-picture state, and running the actions stay with
//! the caller. Preserved quirks: the labeled toolbar keeps its
//! natural width when it fits, with half a pixel of slack;
//! otherwise buttons share the width evenly and, below a 44px
//! touch target, actions move to the More menu in the caller's
//! overflow order, the More button itself taking one slot; the
//! divider width keeps being budgeted while anything overflows,
//! because freeing it would bring an action back and the divider
//! with it; and a layout skipped for picture-in-picture or a
//! hidden tab is retried when the page shows again.

/// Smallest touch target of a button in the even layout.
pub const MIN_EVEN_BUTTON_SIZE_PX: f64 = 44.0;
/// Slack added to the row width before comparing widths.
pub const AVAILABLE_WIDTH_SLACK_PX: f64 = 0.5;

/// The toolbar layout: labeled at natural width, or buttons
/// sharing the full width evenly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Full,
    Even,
}

impl Layout {
    pub fn class_name(self) -> &'static str {
        match self {
            Layout::Full => "full",
            Layout::Even => "even",
        }
    }
}

/// A layout decision: the layout and how many visible actions, in
/// overflow order, move to the More menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub layout: Layout,
    pub overflow_count: usize,
}

/// The overflow order restricted to visible actions.
pub fn visible_overflow_order<'a>(
    overflow_order: &[&'a str],
    is_visible: impl Fn(&str) -> bool,
) -> Vec<&'a str> {
    overflow_order
        .iter()
        .copied()
        .filter(|key| is_visible(key))
        .collect()
}

/// The actions that overflow: the first `overflow_count` of the
/// visible overflow order.
pub fn overflowed_actions<'a>(
    visible_overflow_order: &[&'a str],
    overflow_count: usize,
) -> Vec<&'a str> {
    visible_overflow_order
        .iter()
        .take(overflow_count)
        .copied()
        .collect()
}

/// Whether an action renders in the toolbar: visible and not
/// overflowed to the More menu.
pub fn in_toolbar(visible: bool, overflowed: bool) -> bool {
    visible && !overflowed
}

/// Whether the More button renders: only with overflowed actions.
pub fn more_button_visible(overflowed_count: usize) -> bool {
    overflowed_count > 0
}

/// An item's inline margins added together.
pub fn inline_margins_px(start_px: f64, end_px: f64) -> f64 {
    start_px + end_px
}

/// A group's divider width: none when the divider has no content,
/// else its inline size plus its margins and one gap.
pub fn divider_width_px(
    has_content: bool,
    inline_size_px: f64,
    margins_px: f64,
    gap_px: f64,
) -> f64 {
    if has_content {
        inline_size_px + margins_px + gap_px
    } else {
        0.0
    }
}

/// A group's width on one line: its items with their margins, the
/// gaps between them, and its divider.
pub fn group_width_px(items_px: &[f64], gap_px: f64, divider_px: f64) -> f64 {
    let items: f64 = items_px.iter().sum();
    let gaps = gap_px * items_px.len().saturating_sub(1) as f64;
    items + gaps + divider_px
}

/// The remembered divider width after a measurement: a positive
/// measurement replaces it, a vanished divider does not clear it.
pub fn remembered_divider_width_px(previous_px: f64, measured_px: f64) -> f64 {
    if measured_px > 0.0 {
        measured_px
    } else {
        previous_px
    }
}

/// The divider width a layout budgets for: the remembered width
/// while anything overflows, the measured width otherwise.
pub fn budgeted_dividers_px(overflow_count: usize, remembered_px: f64, measured_px: f64) -> f64 {
    if overflow_count > 0 {
        remembered_px
    } else {
        measured_px
    }
}

/// The width the overflowed actions would add back: a button and
/// a gap each, plus the divider if moving them removed it.
pub fn hidden_width_px(
    overflowed_count: usize,
    button_px: f64,
    gap_px: f64,
    budgeted_dividers_px: f64,
    measured_dividers_px: f64,
) -> f64 {
    overflowed_count as f64 * (button_px + gap_px) + budgeted_dividers_px - measured_dividers_px
}

/// The toolbar's natural width: its groups, the gaps between
/// them, its inline padding, and the hidden actions' width.
pub fn natural_width_px(groups_px: &[f64], gap_px: f64, padding_px: f64, hidden_px: f64) -> f64 {
    let groups: f64 = groups_px.iter().sum();
    let gaps = gap_px * groups_px.len().saturating_sub(1) as f64;
    groups + gaps + padding_px + hidden_px
}

/// The width available to the toolbar: the row's width plus the
/// half-pixel slack.
pub fn available_width_px(row_client_width_px: f64) -> f64 {
    row_client_width_px + AVAILABLE_WIDTH_SLACK_PX
}

/// How many even-layout buttons fit: the available width minus
/// padding and dividers, in touch targets plus gaps. Can go
/// negative in a very narrow row, as in the source.
pub fn even_capacity(available_px: f64, padding_px: f64, dividers_px: f64, gap_px: f64) -> i64 {
    ((available_px - padding_px - dividers_px + gap_px) / (MIN_EVEN_BUTTON_SIZE_PX + gap_px))
        .floor() as i64
}

/// The layout decision from measured widths. `button_count`
/// counts every button including the overflowed actions, so the
/// More button's slot comes out of the capacity.
pub fn decide(
    natural_px: f64,
    available_px: f64,
    button_count: usize,
    padding_px: f64,
    dividers_px: f64,
    gap_px: f64,
) -> Decision {
    if natural_px <= available_px {
        return Decision {
            layout: Layout::Full,
            overflow_count: 0,
        };
    }
    let capacity = even_capacity(available_px, padding_px, dividers_px, gap_px);
    let overflow_count = if button_count as i64 > capacity {
        (button_count as i64 - capacity + 1).max(0) as usize
    } else {
        0
    };
    Decision {
        layout: Layout::Even,
        overflow_count,
    }
}

/// Why a layout pass is skipped, if it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// Android picture-in-picture hides the page; the layout is
    /// pending until it is restored.
    PictureInPicture,
    /// The row is not rendered or has no width; the layout runs
    /// when the tab is presented again.
    NotShown,
}

/// Whether a layout pass runs, and what to remember when it does
/// not. A missing toolbar or row also skips, silently.
pub fn layout_skip(
    picture_in_picture: bool,
    has_toolbar_and_row: bool,
    row_rendered: bool,
    row_client_width_px: f64,
) -> Option<Skip> {
    if picture_in_picture {
        return Some(Skip::PictureInPicture);
    }
    if !has_toolbar_and_row {
        return Some(Skip::NotShown);
    }
    if !row_rendered || row_client_width_px == 0.0 {
        return Some(Skip::NotShown);
    }
    None
}

/// Whether a presented tab reruns a skipped layout.
pub fn layout_on_presented(presented: bool, layout_when_shown: bool) -> bool {
    presented && layout_when_shown
}

/// Whether the picture-in-picture restore event reruns a layout:
/// only one was pending.
pub fn layout_on_pip_restored(layout_pending: bool) -> bool {
    layout_pending
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_follows_visible_order() {
        let order = ["share", "save", "download"];
        let visible = visible_overflow_order(&order, |key| key != "save");
        assert_eq!(visible, vec!["share", "download"]);
        assert_eq!(overflowed_actions(&visible, 1), vec!["share"]);
        assert_eq!(overflowed_actions(&visible, 9), visible);
        assert!(in_toolbar(true, false));
        assert!(!in_toolbar(true, true));
        assert!(!in_toolbar(false, false));
        assert!(more_button_visible(1));
        assert!(!more_button_visible(0));
    }

    #[test]
    fn widths_add_items_gaps_and_dividers() {
        assert_eq!(inline_margins_px(2.0, 3.0), 5.0);
        assert_eq!(divider_width_px(false, 1.0, 4.0, 2.0), 0.0);
        assert_eq!(divider_width_px(true, 1.0, 4.0, 2.0), 7.0);
        assert_eq!(group_width_px(&[40.0, 40.0], 2.0, 7.0), 89.0);
        assert_eq!(group_width_px(&[], 2.0, 0.0), 0.0);
        assert_eq!(natural_width_px(&[89.0, 50.0], 2.0, 10.0, 0.0), 151.0);
        assert_eq!(available_width_px(400.0), 400.5);
    }

    #[test]
    fn divider_stays_budgeted_while_overflowing() {
        assert_eq!(remembered_divider_width_px(7.0, 0.0), 7.0);
        assert_eq!(remembered_divider_width_px(7.0, 9.0), 9.0);
        assert_eq!(budgeted_dividers_px(1, 7.0, 0.0), 7.0);
        assert_eq!(budgeted_dividers_px(0, 7.0, 0.0), 0.0);
        assert_eq!(hidden_width_px(2, 40.0, 2.0, 7.0, 0.0), 91.0);
        assert_eq!(hidden_width_px(0, 40.0, 2.0, 7.0, 7.0), 0.0);
    }

    #[test]
    fn natural_width_that_fits_stays_full() {
        let decision = decide(400.5, 400.5, 8, 10.0, 0.0, 2.0);
        assert_eq!(
            decision,
            Decision {
                layout: Layout::Full,
                overflow_count: 0
            }
        );
        assert_eq!(decision.layout.class_name(), "full");
    }

    #[test]
    fn even_layout_overflows_below_touch_targets() {
        // 200px fits four 44px buttons with 2px gaps after padding.
        assert_eq!(even_capacity(200.5, 10.0, 0.0, 2.0), 4);
        let fits = decide(300.0, 200.5, 4, 10.0, 0.0, 2.0);
        assert_eq!(fits.layout, Layout::Even);
        assert_eq!(fits.overflow_count, 0);
        // Six buttons, four slots, one taken by More: three move.
        let overflows = decide(300.0, 200.5, 6, 10.0, 0.0, 2.0);
        assert_eq!(overflows.overflow_count, 3);
        assert_eq!(overflows.layout.class_name(), "even");
    }

    #[test]
    fn skipped_layouts_retry_when_shown() {
        assert_eq!(
            layout_skip(true, true, true, 400.0),
            Some(Skip::PictureInPicture)
        );
        assert_eq!(layout_skip(false, false, true, 400.0), Some(Skip::NotShown));
        assert_eq!(layout_skip(false, true, false, 400.0), Some(Skip::NotShown));
        assert_eq!(layout_skip(false, true, true, 0.0), Some(Skip::NotShown));
        assert_eq!(layout_skip(false, true, true, 400.0), None);
        assert!(layout_on_presented(true, true));
        assert!(!layout_on_presented(true, false));
        assert!(layout_on_pip_restored(true));
        assert!(!layout_on_pip_restored(false));
    }
}
