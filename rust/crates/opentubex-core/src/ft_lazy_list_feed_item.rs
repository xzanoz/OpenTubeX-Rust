//! Port of `src/renderer/components/FtListFeedItem/FtLazyListFeedItem.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the shell and the feed item, the
//! first-visible directive, windowed-list observation, remembered
//! heights storage, focus handling and neighbor DOM traversal stay
//! with the caller. Heights are `Option<f64>`: `None` mirrors a JS
//! `null`/`undefined`, while `Some(0.0)` and `Some(NaN)` keep their
//! JS falsiness where the source tests it. There is no JS unit test
//! for this component; the tests below follow the source branches.

pub const DEFAULT_LAYOUT: &str = "grid";
pub const DEFAULT_FIRST_SCREEN: bool = false;
pub const DEFAULT_BLOCKED: bool = false;

/// Rows revealed on each side of the focused one for a TV remote,
/// enough for the row above and below in a grid.
pub const REVEALED_REMOTE_NEIGHBORS: usize = 8;

/// The initial `visible` state: first-screen rows mount immediately.
pub fn initial_visible(first_screen: bool) -> bool {
    first_screen
}

/// `heightKey`: the remembered-height key for a row.
pub fn height_key(layout: &str, item_key: &str) -> String {
    format!("feed:{layout}:{item_key}")
}

/// JS truthiness for a height value.
fn height_truthy(height: Option<f64>) -> bool {
    matches!(height, Some(value) if value != 0.0 && !value.is_nan())
}

/// The shell classes: the layout class only for the two known
/// layouts, plus `placeholder` while an unmounted row has no
/// remembered height.
pub fn shell_classes(layout: &str, visible: bool, shell_height: Option<f64>) -> Vec<&'static str> {
    let mut classes = Vec::new();
    match layout {
        "grid" => classes.push("grid"),
        "list" => classes.push("list"),
        _ => {}
    }
    if !visible && !height_truthy(shell_height) {
        classes.push("placeholder");
    }
    classes
}

/// JavaScript number-to-string, as the template literal formats the
/// shell height.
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

/// The shell `blockSize` style: only an unmounted row with a
/// remembered height is sized; otherwise the style is `undefined`.
pub fn shell_block_size(visible: bool, shell_height: Option<f64>) -> Option<String> {
    if !visible && height_truthy(shell_height) {
        shell_height.map(|height| format!("{}px", js_number(height)))
    } else {
        None
    }
}

/// What the `v-first-visible` directive receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstVisibleDirective {
    /// `false`: windowing or visibility already handles mounting.
    Disabled,
    /// The `onFirstVisible` handler.
    OnFirstVisible,
}

pub fn first_visible_directive(
    windowed: bool,
    defer_windowing: bool,
    window_item_observed: bool,
    visible: bool,
) -> FirstVisibleDirective {
    if (windowed && !defer_windowing) || window_item_observed || visible {
        FirstVisibleDirective::Disabled
    } else {
        FirstVisibleDirective::OnFirstVisible
    }
}

/// The blocked item's `reveal-key`: `data.url ?? null`, so only a
/// missing URL becomes `None`; an empty string passes through.
pub fn reveal_key(data_url: Option<&str>) -> Option<&str> {
    data_url
}

/// A layout change refreshes the remembered height only for a row
/// that has not rendered yet.
pub fn layout_change_refreshes_height(visible: bool) -> bool {
    !visible
}

/// The height remembered on unmount, or `None` to remember nothing.
/// `measured` is the windowed item's measured height (`None` when
/// there is no windowed item) and `rect_height` the shell's bounding
/// height (`None` when the shell is gone); both keep JS falsiness,
/// so a measured `0` falls back like the source `||` chain.
pub fn unmount_remembered_height(
    visible: bool,
    shell_height: Option<f64>,
    measured: Option<f64>,
    rect_height: Option<f64>,
) -> Option<f64> {
    if !visible && !height_truthy(shell_height) {
        return None;
    }
    let fallback = if visible { rect_height } else { shell_height };
    let height = if height_truthy(measured) {
        measured
    } else {
        fallback
    };
    match height {
        Some(value) if value > 0.0 => Some(value),
        _ => None,
    }
}

/// The shell watcher starts windowing for a present element, unless
/// windowing is deferred (Electron) and the row is not visible yet.
pub fn start_windowing_on_shell(has_element: bool, defer_windowing: bool, visible: bool) -> bool {
    has_element && (!defer_windowing || visible)
}

/// With deferred windowing, becoming visible starts windowing once
/// the shell exists and no windowed item does yet.
pub fn start_windowing_on_visible(
    defer_windowing: bool,
    visible: bool,
    has_shell: bool,
    has_window_item: bool,
) -> bool {
    defer_windowing && visible && has_shell && !has_window_item
}

/// Whether the row's bounds fall within the overscan band around the
/// viewport, as the deferred-windowing protection check measures.
pub fn near_viewport(bottom: f64, top: f64, viewport_height: f64, overscan_px: f64) -> bool {
    bottom > -overscan_px && top < viewport_height + overscan_px
}

/// The windowed item's `isProtected`: menus, the download prompt and
/// swipes keep their row. With deferred windowing a disconnected
/// element is always protected, and only then does the near-viewport
/// result count; otherwise it stays `false` as in the source.
#[allow(clippy::too_many_arguments)]
pub fn is_protected(
    defer_windowing: bool,
    is_connected: bool,
    near_viewport: bool,
    contains_active_element: bool,
    next_to_focus: bool,
    has_protected_descendant: bool,
) -> bool {
    if defer_windowing && !is_connected {
        return true;
    }
    let near = defer_windowing && near_viewport;
    near || contains_active_element || next_to_focus || has_protected_descendant
}

/// How many neighbors on each side a focus reveals: a remote moves
/// up and down a grid, a keyboard only steps one row.
pub fn neighbor_reveal_count(television: bool) -> usize {
    if television {
        REVEALED_REMOTE_NEIGHBORS
    } else {
        1
    }
}

/// Iterations of the neighbor-reveal loop: it steps both sibling
/// chains together and stops at the count or when both run out.
pub fn neighbor_reveal_iterations(
    count: usize,
    previous_available: usize,
    next_available: usize,
) -> usize {
    count.min(previous_available.max(next_available))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_visibility_and_height_key() {
        assert!(initial_visible(true));
        assert!(!initial_visible(false));
        assert_eq!(height_key("grid", "video-1"), "feed:grid:video-1");
        assert_eq!(height_key("list", ""), "feed:list:");
    }

    #[test]
    fn shell_classes_by_layout_and_placeholder() {
        assert_eq!(shell_classes("grid", true, None), ["grid"]);
        assert_eq!(shell_classes("list", false, Some(120.0)), ["list"]);
        assert_eq!(shell_classes("grid", false, None), ["grid", "placeholder"]);
        // A remembered height of 0 or NaN is falsy, so the
        // placeholder minimum height still applies.
        assert_eq!(
            shell_classes("list", false, Some(0.0)),
            ["list", "placeholder"]
        );
        assert_eq!(
            shell_classes("list", false, Some(f64::NAN)),
            ["list", "placeholder"]
        );
        // Unknown layouts get neither layout class.
        assert_eq!(shell_classes("compact", true, None), Vec::<&str>::new());
        assert_eq!(shell_classes("compact", false, None), ["placeholder"]);
    }

    #[test]
    fn shell_block_size_only_for_unmounted_remembered_rows() {
        assert_eq!(
            shell_block_size(false, Some(264.5)),
            Some("264.5px".to_string())
        );
        assert_eq!(shell_block_size(true, Some(264.5)), None);
        assert_eq!(shell_block_size(false, None), None);
        assert_eq!(shell_block_size(false, Some(0.0)), None);
        assert_eq!(shell_block_size(false, Some(f64::NAN)), None);
        // A negative height is truthy in JS and passes through.
        assert_eq!(
            shell_block_size(false, Some(-12.0)),
            Some("-12px".to_string())
        );
    }

    #[test]
    fn first_visible_directive_gating() {
        use FirstVisibleDirective::*;
        // Native windowing without deferral disables the directive.
        assert_eq!(first_visible_directive(true, false, false, false), Disabled);
        // Deferred (Electron) windowing keeps it until observed.
        assert_eq!(
            first_visible_directive(true, true, false, false),
            OnFirstVisible
        );
        assert_eq!(first_visible_directive(true, true, true, false), Disabled);
        // A visible row never needs it; a plain web row does.
        assert_eq!(first_visible_directive(false, false, false, true), Disabled);
        assert_eq!(
            first_visible_directive(false, false, false, false),
            OnFirstVisible
        );
    }

    #[test]
    fn reveal_key_keeps_empty_url() {
        assert_eq!(
            reveal_key(Some("https://example.test")),
            Some("https://example.test")
        );
        assert_eq!(reveal_key(Some("")), Some(""));
        assert_eq!(reveal_key(None), None);
        assert!(layout_change_refreshes_height(false));
        assert!(!layout_change_refreshes_height(true));
    }

    #[test]
    fn unmount_height_fallback_chain() {
        // Unmounted with no remembered height: nothing to store.
        assert_eq!(unmount_remembered_height(false, None, None, None), None);
        assert_eq!(
            unmount_remembered_height(false, Some(0.0), Some(200.0), None),
            None
        );
        // Unmounted rows re-remember their shell height.
        assert_eq!(
            unmount_remembered_height(false, Some(180.0), None, None),
            Some(180.0)
        );
        // The windowed measurement wins over the rect.
        assert_eq!(
            unmount_remembered_height(true, None, Some(210.0), Some(190.0)),
            Some(210.0)
        );
        // A measured 0 or NaN is falsy and falls back to the rect.
        assert_eq!(
            unmount_remembered_height(true, None, Some(0.0), Some(190.0)),
            Some(190.0)
        );
        assert_eq!(
            unmount_remembered_height(true, None, Some(f64::NAN), Some(190.0)),
            Some(190.0)
        );
        // Non-positive final heights are not remembered.
        assert_eq!(unmount_remembered_height(true, None, None, Some(0.0)), None);
        assert_eq!(
            unmount_remembered_height(true, None, None, Some(-5.0)),
            None
        );
        assert_eq!(unmount_remembered_height(true, None, None, None), None);
    }

    #[test]
    fn windowing_start_conditions() {
        assert!(start_windowing_on_shell(true, false, false));
        assert!(!start_windowing_on_shell(true, true, false));
        assert!(start_windowing_on_shell(true, true, true));
        assert!(!start_windowing_on_shell(false, false, true));
        assert!(start_windowing_on_visible(true, true, true, false));
        assert!(!start_windowing_on_visible(true, true, true, true));
        assert!(!start_windowing_on_visible(false, true, true, false));
        assert!(!start_windowing_on_visible(true, false, true, false));
        assert!(!start_windowing_on_visible(true, true, false, false));
    }

    #[test]
    fn near_viewport_overscan_band() {
        assert!(near_viewport(100.0, 0.0, 800.0, 400.0));
        // Exactly at the overscan edge is outside: strict comparisons.
        assert!(!near_viewport(-400.0, 0.0, 800.0, 400.0));
        assert!(!near_viewport(2000.0, 1200.0, 800.0, 400.0));
        assert!(near_viewport(-399.0, 1199.0, 800.0, 400.0));
        assert!(!near_viewport(f64::NAN, 0.0, 800.0, 400.0));
    }

    #[test]
    fn protection_rules() {
        // Deferred windowing: a disconnected row is always kept.
        assert!(is_protected(true, false, false, false, false, false));
        // Near the viewport only counts with deferred windowing.
        assert!(is_protected(true, true, true, false, false, false));
        assert!(!is_protected(false, true, true, false, false, false));
        // Focus, neighbor focus and open menus protect either way.
        assert!(is_protected(false, true, false, true, false, false));
        assert!(is_protected(false, true, false, false, true, false));
        assert!(is_protected(false, true, false, false, false, true));
        assert!(!is_protected(true, true, false, false, false, false));
    }

    #[test]
    fn neighbor_reveal_counts_and_iterations() {
        assert_eq!(neighbor_reveal_count(true), 8);
        assert_eq!(neighbor_reveal_count(false), 1);
        assert_eq!(neighbor_reveal_iterations(8, 3, 10), 8);
        assert_eq!(neighbor_reveal_iterations(8, 3, 2), 3);
        assert_eq!(neighbor_reveal_iterations(1, 0, 5), 1);
        assert_eq!(neighbor_reveal_iterations(8, 0, 0), 0);
    }
}
