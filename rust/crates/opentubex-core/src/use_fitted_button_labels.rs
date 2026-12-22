//! Port of the pure fitting decisions in
//! `src/renderer/composables/useFittedButtonLabels.js`.
//!
//! Caller boundary: the DOM stays with the caller. It measures the visible
//! buttons (only those with client rects, in DOM order), reads computed
//! margins, gaps and row padding, toggles `data-label-collapsed`, and owns
//! the Resize/Mutation observers, animation frames and Vue refs. This
//! module only decides, from those measurements, which labels collapse and
//! how many overflow buttons move to the menu. No JavaScript unit test
//! covers this file, so the tests below follow the source branches.

/// Fallback width of an icon-only button, used for actions in the More menu.
pub const ICON_BUTTON_SIZE: f64 = 48.0;

/// One visible button, as the caller measured it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FittedItem<'a> {
    /// Whether the button has a direct `.buttonLabel` child.
    pub collapsible: bool,
    /// Outer width with the label shown.
    pub labeled_width: f64,
    /// Outer width with the label collapsed to the icon.
    pub collapsed_width: f64,
    /// Its `data-overflow-key`, if it may move to the menu.
    pub overflow_key: Option<&'a str>,
}

/// The result of one fitting pass.
#[derive(Clone, Debug, PartialEq)]
pub struct FitResult {
    /// Per item, whether its label collapses to the icon.
    pub collapsed: Vec<bool>,
    /// How many of the overflow order's buttons move to the menu.
    pub overflow_count: usize,
    /// Whether the count changed, so the caller fits again next tick for
    /// the buttons that come back.
    pub refit_needed: bool,
}

/// A button's outer width: its rect width plus its inline margins, as
/// `getOuterWidth` sums them. Unparseable margins arrive as `NaN`, as
/// `parseFloat` reports them, and poison the sum the same way.
pub fn outer_width(rect_width: f64, margin_inline_start: f64, margin_inline_end: f64) -> f64 {
    rect_width + margin_inline_start + margin_inline_end
}

/// Why a fitting pass does or does not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitGate {
    /// The group or the row is not mounted yet.
    Missing,
    /// The row is not rendered (a background tab): fit once it shows.
    WaitUntilShown,
    /// The row has no width yet.
    ZeroWidth,
    /// Measure and fit now.
    Fit,
}

/// The early returns of `update`, in source order. `is_rendered` is the
/// caller's `isRendered(rowElement)` check.
pub fn fit_gate(
    has_group: bool,
    has_row: bool,
    is_rendered: bool,
    row_client_width: f64,
) -> FitGate {
    if !has_group || !has_row {
        return FitGate::Missing;
    }
    if !is_rendered {
        return FitGate::WaitUntilShown;
    }
    if row_client_width == 0.0 {
        return FitGate::ZeroWidth;
    }
    FitGate::Fit
}

/// Whether showing the tab schedules the deferred fit: only when a pass
/// found the row unrendered and the tab is now presented.
pub fn should_fit_when_shown(fit_when_shown: bool, presented: bool) -> bool {
    presented && fit_when_shown
}

/// The keys currently moved to the menu: the first `overflow_count` of the
/// overflow order, as the `overflowed` computed slices them.
pub fn overflowed<'a>(overflow_order: &[&'a str], overflow_count: usize) -> Vec<&'a str> {
    overflow_order
        .iter()
        .take(overflow_count)
        .copied()
        .collect()
}

/// One fitting pass over the measured items.
///
/// `gap` is the parsed column gap (`parseFloat(...) || 0`, so `NaN` and
/// zero both mean no gap). `available_width` is the row's client width
/// minus its inline padding, plus the source's half-pixel slack; see
/// [`available_width`]. `previous_overflow_count` is the count the last
/// pass left behind: buttons already in the menu are budgeted at an icon
/// button's width each, so the freed space does not bring them back.
pub fn fit_button_labels(
    items: &[FittedItem<'_>],
    overflow_order: &[&str],
    gap: f64,
    available_width: f64,
    previous_overflow_count: usize,
) -> FitResult {
    let gap = if gap.is_nan() { 0.0 } else { gap };
    let sum_widths =
        |widths: &[f64]| widths.iter().sum::<f64>() + gap * (widths.len().saturating_sub(1) as f64);
    let labeled: Vec<f64> = items.iter().map(|item| item.labeled_width).collect();
    let collapsed_widths: Vec<f64> = items.iter().map(|item| item.collapsed_width).collect();

    let hidden_count = overflowed(overflow_order, previous_overflow_count).len();
    let icon_width = items
        .iter()
        .find(|item| item.collapsible)
        .map_or(ICON_BUTTON_SIZE, |item| item.collapsed_width);
    // Moved buttons come back as icons, so they are budgeted in the
    // collapsed width.
    let hidden_width = hidden_count as f64 * (icon_width + gap);

    let mut collapsed_width = sum_widths(&collapsed_widths) + hidden_width;
    let mut count = 0;
    while collapsed_width > available_width && count < overflow_order.len() {
        let index = items
            .iter()
            .position(|item| item.overflow_key == Some(overflow_order[count]));
        collapsed_width -= index.map_or(icon_width, |index| collapsed_widths[index]) + gap;
        count += 1;
    }

    // Labels collapse from the last button backwards, and all of them
    // collapse while any button is in the menu.
    let mut width = sum_widths(&labeled) + hidden_width;
    let mut collapsed = vec![false; items.len()];
    for index in (0..items.len()).rev() {
        if !items[index].collapsible {
            continue;
        }
        let collapse = count > 0 || width > available_width;
        if collapse {
            width -= labeled[index] - collapsed_widths[index];
        }
        collapsed[index] = collapse;
    }

    FitResult {
        collapsed,
        overflow_count: count,
        refit_needed: count != previous_overflow_count,
    }
}

/// The width the group may use: the row's client width minus its inline
/// padding, plus half a pixel of slack.
pub fn available_width(
    row_client_width: f64,
    padding_inline_start: f64,
    padding_inline_end: f64,
) -> f64 {
    row_client_width - padding_inline_start - padding_inline_end + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        collapsible: bool,
        labeled: f64,
        collapsed: f64,
        key: Option<&'static str>,
    ) -> FittedItem<'static> {
        FittedItem {
            collapsible,
            labeled_width: labeled,
            collapsed_width: collapsed,
            overflow_key: key,
        }
    }

    #[test]
    fn outer_width_adds_margins_and_keeps_nan() {
        assert_eq!(outer_width(100.0, 4.0, 6.0), 110.0);
        assert!(outer_width(100.0, f64::NAN, 6.0).is_nan());
    }

    #[test]
    fn gate_follows_source_order() {
        assert_eq!(fit_gate(false, true, true, 100.0), FitGate::Missing);
        assert_eq!(fit_gate(true, false, false, 0.0), FitGate::Missing);
        assert_eq!(fit_gate(true, true, false, 0.0), FitGate::WaitUntilShown);
        assert_eq!(fit_gate(true, true, true, 0.0), FitGate::ZeroWidth);
        assert_eq!(fit_gate(true, true, true, 100.0), FitGate::Fit);
        assert!(should_fit_when_shown(true, true));
        assert!(!should_fit_when_shown(true, false));
        assert!(!should_fit_when_shown(false, true));
    }

    #[test]
    fn labels_stay_when_they_fit() {
        let items = [item(true, 100.0, 48.0, None), item(true, 100.0, 48.0, None)];
        let result = fit_button_labels(&items, &[], 8.0, 300.0, 0);
        assert_eq!(result.collapsed, [false, false]);
        assert_eq!(result.overflow_count, 0);
        assert!(!result.refit_needed);
    }

    #[test]
    fn labels_collapse_from_the_last_button() {
        // Labeled total 208 with gap; collapsing the last saves 52.
        let items = [item(true, 100.0, 48.0, None), item(true, 100.0, 48.0, None)];
        let result = fit_button_labels(&items, &[], 8.0, 160.0, 0);
        assert_eq!(result.collapsed, [false, true]);

        let result = fit_button_labels(&items, &[], 8.0, 100.0, 0);
        assert_eq!(result.collapsed, [true, true]);
    }

    #[test]
    fn non_collapsible_buttons_never_collapse() {
        let items = [
            item(false, 100.0, 100.0, None),
            item(true, 100.0, 48.0, None),
        ];
        let result = fit_button_labels(&items, &[], 0.0, 120.0, 0);
        assert_eq!(result.collapsed, [false, true]);
    }

    #[test]
    fn overflow_moves_buttons_until_icons_fit() {
        // Collapsed total 3*48 + 2*8 = 160; available 110 needs one out
        // (160 - 56 = 104), and any overflow collapses every label.
        let items = [
            item(true, 120.0, 48.0, Some("a")),
            item(true, 120.0, 48.0, Some("b")),
            item(true, 120.0, 48.0, None),
        ];
        let result = fit_button_labels(&items, &["a", "b"], 8.0, 110.0, 0);
        assert_eq!(result.overflow_count, 1);
        assert_eq!(result.collapsed, [true, true, true]);
        assert!(result.refit_needed);
        assert_eq!(overflowed(&["a", "b"], result.overflow_count), ["a"]);
    }

    #[test]
    fn overflow_stops_at_the_order_length_and_missing_keys_cost_an_icon() {
        // Neither key is among the items, so each costs icon width + gap,
        // and the wide fixed button keeps the total over the available
        // width until the order runs out.
        let items = [
            item(true, 120.0, 48.0, None),
            item(false, 200.0, 200.0, None),
        ];
        let result = fit_button_labels(&items, &["x", "y"], 8.0, 10.0, 0);
        assert_eq!(result.overflow_count, 2);
    }

    #[test]
    fn hidden_buttons_are_budgeted_as_icons() {
        // One button already in the menu: the visible labeled pair would
        // fit 300 alone, but the hidden icon budget (48 + 8) is added to
        // both totals, so the last label still collapses... 208 + 56 =
        // 264 fits; use 250 so it does not.
        let items = [
            item(true, 100.0, 48.0, Some("a")),
            item(true, 100.0, 48.0, None),
        ];
        let result = fit_button_labels(&items, &["a"], 8.0, 250.0, 1);
        assert_eq!(result.collapsed, [false, true]);
        // The collapsed total 104 + 56 = 160 fits, so nothing more moves
        // out, and the count is unchanged: no refit.
        assert_eq!(result.overflow_count, 0);
        assert!(result.refit_needed);
    }

    #[test]
    fn icon_fallback_and_nan_gap() {
        // No collapsible item: the fallback 48 budgets a missing key.
        let items = [item(false, 200.0, 200.0, None)];
        let result = fit_button_labels(&items, &["x"], f64::NAN, 190.0, 0);
        assert_eq!(result.overflow_count, 1);
        assert_eq!(result.collapsed, [false]);
    }

    #[test]
    fn available_width_keeps_the_half_pixel() {
        assert_eq!(available_width(400.0, 16.0, 16.0), 368.5);
        assert!(available_width(400.0, f64::NAN, 16.0).is_nan());
    }

    #[test]
    fn empty_group_fits() {
        let result = fit_button_labels(&[], &["a"], 8.0, 0.0, 0);
        assert!(result.collapsed.is_empty());
        assert_eq!(result.overflow_count, 0);
    }
}
