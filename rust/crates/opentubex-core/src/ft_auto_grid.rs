//! Port of the pure decisions in
//! `src/renderer/components/FtAutoGrid/FtAutoGrid.vue`.
//!
//! Caller boundary: Vue rendering, `TransitionGroup`, DOM measurement,
//! `ResizeObserver`, scrolling, focus, timers, the store, thumbnail-size
//! styles, and tile navigation stay with the caller. This module holds the
//! prop defaults, transition decisions, class and attribute decisions, and
//! the small geometry and ordering rules the component applies to values the
//! caller measured.

/// Above this many items the move transition costs more than it conveys.
pub const MOVE_TRANSITION_MAX_ITEMS: usize = 50;
/// Enter duration before the animation-speed multiplier divides it.
pub const ENTER_DURATION_MS: f64 = 300.0;
/// Leave duration in the New feed, before the speed multiplier divides it.
pub const LEAVE_DURATION_MS: f64 = 200.0;
/// Class that disables the move transition.
pub const MOVE_SUPPRESSED_CLASS: &str = "feed-move-suppressed";
/// Attribute marking a grid whose items fade in together.
pub const ENTER_TOGETHER_ATTRIBUTE: &str = "data-feed-enter-together";
/// Attribute keeping leaving items in flow.
pub const IN_FLOW_LEAVE_ATTRIBUTE: &str = "data-feed-leave-in-flow";
/// How long a resize suppresses the move transition, in milliseconds.
pub const SUPPRESS_RESET_MS: u64 = 100;
/// Delay after the last scroll event before checking the page bottom.
pub const SCROLL_BOTTOM_CHECK_MS: u64 = 150;
/// Frames `keepPageAtBottom` rechecks after the first scroll.
pub const KEEP_BOTTOM_FRAMES: u32 = 2;

/// The component props, with the Vue defaults applied by [`Default`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FtAutoGridProps {
    pub appear: bool,
    pub grid: bool,
    pub item_count: usize,
    /// `None` mirrors the `null` default of `itemKeys`.
    pub item_keys: Option<Vec<String>>,
    pub youtube_style_shorts: bool,
    pub disable_move_transition: bool,
}

/// Whether motion is reduced: the `on` setting always, `system` only when
/// the system asks for it, anything else never.
pub fn reduced_motion(setting: &str, system_reduced: bool) -> bool {
    setting == "on" || (setting == "system" && system_reduced)
}

/// The `--feed-transition-duration` value: `300 / multiplier` followed by
/// `ms`. JavaScript prints a zero multiplier as `Infinityms` and a negative
/// one with its sign; Rust's `f64` display matches both.
pub fn feed_transition_duration(multiplier: f64) -> String {
    let value = ENTER_DURATION_MS / multiplier;
    if value.is_nan() {
        "NaNms".to_string()
    } else if value == f64::INFINITY {
        "Infinityms".to_string()
    } else if value == f64::NEG_INFINITY {
        "-Infinityms".to_string()
    } else {
        format!("{value}ms")
    }
}

/// The enter and leave durations handed to `TransitionGroup`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransitionDurations {
    pub enter: f64,
    pub leave: f64,
}

/// Reduced motion zeroes both; only the New feed fades departing cards.
pub fn transition_durations(
    reduced: bool,
    in_new_feed: bool,
    multiplier: f64,
) -> TransitionDurations {
    TransitionDurations {
        enter: if reduced {
            0.0
        } else {
            ENTER_DURATION_MS / multiplier
        },
        leave: if reduced || !in_new_feed {
            0.0
        } else {
            LEAVE_DURATION_MS / multiplier
        },
    }
}

/// Whether per-item transition classes run: not under reduced motion, not
/// while filling an empty grid, and not for the initial appear before mount.
pub fn uses_per_item_transitions(
    reduced: bool,
    filling_empty_grid: bool,
    has_mounted: bool,
    appear: bool,
) -> bool {
    !reduced && !filling_empty_grid && (has_mounted || !appear)
}

/// Inputs to the move-class decision, mirroring the component's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveState {
    pub suppress_move_transition: bool,
    pub disable_move_transition: bool,
    pub reduced_motion: bool,
    pub item_count: usize,
    pub page_presented: bool,
    pub hidden: bool,
    /// `None` mirrors a missing tab-presented injection; the component then
    /// falls back to whether the element itself is rendered.
    pub tab_presented: Option<bool>,
    pub element_rendered: bool,
}

impl MoveState {
    /// Whether measuring the cards is skipped. Note `itemCount` suppresses
    /// only strictly above [`MOVE_TRANSITION_MAX_ITEMS`].
    pub fn suppressed(&self) -> bool {
        self.suppress_move_transition
            || self.disable_move_transition
            || self.reduced_motion
            || self.item_count > MOVE_TRANSITION_MAX_ITEMS
            || !self.page_presented
            || self.hidden
            || (self.tab_presented.is_none() && !self.element_rendered)
    }

    /// The `move-class` binding: the suppressed class or nothing.
    pub fn move_class(&self) -> Option<&'static str> {
        if self.suppressed() {
            Some(MOVE_SUPPRESSED_CLASS)
        } else {
            None
        }
    }

    /// Whether `data-skip-move` is present (empty string) rather than absent.
    pub fn skip_move_attribute(&self) -> bool {
        self.move_class() == Some(MOVE_SUPPRESSED_CLASS)
    }
}

/// Whether the enter-together attribute is rendered: appearing without
/// reduced motion.
pub fn enter_together_attribute(appear: bool, reduced: bool) -> bool {
    appear && !reduced
}

/// The root classes that depend on props and view state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridClasses {
    pub auto_grid: bool,
    pub grid: bool,
    pub list: bool,
    pub thumbnail_size_ready: bool,
    pub full_width: bool,
    pub youtube_style_shorts: bool,
}

/// `fullWidth` never combines with YouTube-style Shorts, and the ready class
/// only applies in grid mode.
pub fn grid_classes(
    grid: bool,
    thumbnail_size_ready: bool,
    youtube_style_shorts: bool,
    full_width_view: bool,
) -> GridClasses {
    GridClasses {
        auto_grid: true,
        grid,
        list: !grid,
        thumbnail_size_ready: grid && thumbnail_size_ready,
        full_width: grid && !youtube_style_shorts && full_width_view,
        youtube_style_shorts,
    }
}

/// The remembered-width key: `${thumbnailSizeSetting}:${route.path}`.
pub fn grid_width_key(thumbnail_size_setting: &str, route_path: &str) -> String {
    format!("{thumbnail_size_setting}:{route_path}")
}

/// Whether the grid counts as rendered for measuring: not hidden, its tab
/// presented (a missing injection counts as presented), and rendered.
pub fn is_grid_rendered(hidden: bool, tab_presented: Option<bool>, rendered: bool) -> bool {
    !hidden && tab_presented != Some(false) && rendered
}

/// Whether the thumbnail-size slider limit is shown for this grid.
pub fn slider_limit_visible(
    active: bool,
    grid_rendered: bool,
    grid: bool,
    grid_width: f64,
) -> bool {
    active && grid_rendered && grid && grid_width > 0.0
}

/// Whether a page counts as presented: anything but an explicit `false`.
pub fn page_presented(tab_presented: Option<bool>) -> bool {
    tab_presented != Some(false)
}

/// What entering together does with the grid element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterTogether {
    /// Remove the attribute and do not animate.
    RemoveAttribute,
    /// Animate opacity and translate over 300 ms.
    Animate,
}

/// An empty grid or reduced motion removes the attribute instead.
pub fn enter_together(child_count: usize, reduced: bool) -> EnterTogether {
    if child_count == 0 || reduced {
        EnterTogether::RemoveAttribute
    } else {
        EnterTogether::Animate
    }
}

/// Whether an update fills an empty grid, so it fades in together.
pub fn filling_empty_grid(child_count: usize, reduced: bool) -> bool {
    child_count == 0 && !reduced
}

/// One existing child considered for the leaving set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeavingCandidate {
    /// The `data-feed-item-key` attribute; `None` mirrors a missing one,
    /// which never matches a retained key.
    pub key: Option<String>,
    pub leave_active: bool,
}

/// Indexes of children leaving: not retained and not already leaving. The
/// caller only runs this in the New feed with item keys present.
pub fn leaving_indexes(candidates: &[LeavingCandidate], retained_keys: &[String]) -> Vec<usize> {
    candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            let retained = candidate
                .key
                .as_ref()
                .is_some_and(|key| retained_keys.contains(key));
            !retained && !candidate.leave_active
        })
        .map(|(index, _)| index)
        .collect()
}

/// Whether leaving cards stay in flow: only when no cards are retained to
/// take their places.
pub fn leaving_in_flow(retained_count: usize) -> bool {
    retained_count == 0
}

/// Whether the page is at its bottom, allowing two pixels of slack. A
/// non-positive scroll position is never the bottom.
pub fn page_at_bottom(scroll_height: f64, client_height: f64, scroll_y: f64) -> bool {
    scroll_y > 0.0 && scroll_height - client_height - scroll_y <= 2.0
}

/// Whether `keepPageAtBottom` stops: scrolled more than two pixels above
/// the target and not at the bottom either.
pub fn keep_bottom_stops(scroll_y: f64, target: f64, at_bottom: bool) -> bool {
    scroll_y < target - 2.0 && !at_bottom
}

/// Whether a resize observation means the grid just hid: zero width while a
/// previous width is known. A grid that never measured is not hidden.
pub fn resize_hidden(width: f64, grid_width: f64) -> bool {
    width == 0.0 && grid_width > 0.0
}

/// JavaScript `Number.parseFloat(value) || 0`: unparsable and `NaN` become
/// zero, as does an explicit zero. Parses a leading numeric prefix, so
/// `"12px"` is 12 and `"  -1.5e2x"` is -150.
pub fn parse_float_or_zero(value: &str) -> f64 {
    let text = value.trim_start();
    let bytes = text.as_bytes();
    let mut end = 0;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    if text[end..].starts_with("Infinity") {
        return if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits = true;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits = true;
        }
    }
    if !digits {
        return 0.0;
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exp_end = end + 1;
        if exp_end < bytes.len() && (bytes[exp_end] == b'+' || bytes[exp_end] == b'-') {
            exp_end += 1;
        }
        let exp_digits_start = exp_end;
        while exp_end < bytes.len() && bytes[exp_end].is_ascii_digit() {
            exp_end += 1;
        }
        if exp_end > exp_digits_start {
            end = exp_end;
        }
    }
    text[..end].parse::<f64>().unwrap_or(0.0)
}

/// The horizontal insets subtracted from the border-box width on a phone
/// width change: padding and border widths, each parsed with
/// [`parse_float_or_zero`].
pub fn horizontal_insets(
    padding_left: &str,
    padding_right: &str,
    border_left: &str,
    border_right: &str,
) -> f64 {
    parse_float_or_zero(padding_left)
        + parse_float_or_zero(padding_right)
        + parse_float_or_zero(border_left)
        + parse_float_or_zero(border_right)
}

/// Focus candidates when the tile at `index` leaves: the following tiles in
/// order, then the preceding ones nearest first.
pub fn focus_candidates(tile_count: usize, index: usize) -> Vec<usize> {
    let mut candidates: Vec<usize> = (index + 1..tile_count).collect();
    candidates.extend((0..index).rev());
    candidates
}

/// Whether a tile-focus keydown is ignored before geometry: TV layout, a
/// non-element target, or no direction.
pub fn tile_focus_ignored(tv_layout: bool, target_is_element: bool, has_direction: bool) -> bool {
    tv_layout || !target_is_element || !has_direction
}

/// Whether a width update keeps the page at the bottom: it was at the
/// bottom, the new width is real, and the grid is not inert or hidden.
pub fn keep_bottom_on_resize(
    was_at_bottom: bool,
    content_width: f64,
    inert_or_hidden: bool,
) -> bool {
    was_at_bottom && content_width > 0.0 && !inert_or_hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_defaults_match_vue() {
        let props = FtAutoGridProps::default();
        assert!(!props.appear);
        assert_eq!(props.item_count, 0);
        assert_eq!(props.item_keys, None);
        assert!(!props.youtube_style_shorts);
        assert!(!props.disable_move_transition);
    }

    #[test]
    fn reduced_motion_setting() {
        assert!(reduced_motion("on", false));
        assert!(reduced_motion("system", true));
        assert!(!reduced_motion("system", false));
        assert!(!reduced_motion("off", true));
        assert!(!reduced_motion("", true));
    }

    #[test]
    fn durations_divide_by_multiplier() {
        assert_eq!(feed_transition_duration(1.0), "300ms");
        assert_eq!(feed_transition_duration(2.0), "150ms");
        assert_eq!(feed_transition_duration(0.0), "Infinityms");
        assert_eq!(feed_transition_duration(f64::NAN), "NaNms");
        let durations = transition_durations(false, true, 2.0);
        assert_eq!(durations.enter, 150.0);
        assert_eq!(durations.leave, 100.0);
        assert_eq!(transition_durations(false, false, 1.0).leave, 0.0);
        assert_eq!(transition_durations(true, true, 1.0).enter, 0.0);
    }

    #[test]
    fn per_item_transitions_gate() {
        assert!(uses_per_item_transitions(false, false, true, true));
        assert!(uses_per_item_transitions(false, false, false, false));
        assert!(!uses_per_item_transitions(false, false, false, true));
        assert!(!uses_per_item_transitions(true, false, true, false));
        assert!(!uses_per_item_transitions(false, true, true, false));
    }

    #[test]
    fn move_suppression_edges() {
        let base = MoveState {
            page_presented: true,
            tab_presented: Some(true),
            element_rendered: true,
            ..MoveState::default()
        };
        assert_eq!(base.move_class(), None);
        assert!(!base.skip_move_attribute());
        let at_max = MoveState {
            item_count: MOVE_TRANSITION_MAX_ITEMS,
            ..base
        };
        assert!(!at_max.suppressed());
        let over_max = MoveState {
            item_count: MOVE_TRANSITION_MAX_ITEMS + 1,
            ..base
        };
        assert_eq!(over_max.move_class(), Some(MOVE_SUPPRESSED_CLASS));
        assert!(over_max.skip_move_attribute());
        let unrendered_fallback = MoveState {
            tab_presented: None,
            element_rendered: false,
            ..base
        };
        assert!(unrendered_fallback.suppressed());
        let presented_injection = MoveState {
            tab_presented: Some(true),
            element_rendered: false,
            ..base
        };
        assert!(!presented_injection.suppressed());
    }

    #[test]
    fn classes_and_keys() {
        let classes = grid_classes(true, true, true, true);
        assert!(classes.auto_grid && classes.grid && !classes.list);
        assert!(classes.thumbnail_size_ready);
        assert!(!classes.full_width);
        assert!(grid_classes(true, false, false, true).full_width);
        assert!(!grid_classes(false, true, false, true).thumbnail_size_ready);
        assert_eq!(
            grid_width_key("thumbnailSize", "/channel/x"),
            "thumbnailSize:/channel/x"
        );
        assert!(enter_together_attribute(true, false));
        assert!(!enter_together_attribute(true, true));
    }

    #[test]
    fn rendered_and_slider_rules() {
        assert!(is_grid_rendered(false, None, true));
        assert!(!is_grid_rendered(false, Some(false), true));
        assert!(!is_grid_rendered(true, Some(true), true));
        assert!(page_presented(None));
        assert!(!page_presented(Some(false)));
        assert!(slider_limit_visible(true, true, true, 0.5));
        assert!(!slider_limit_visible(true, true, true, 0.0));
        assert!(!slider_limit_visible(true, true, false, 10.0));
    }

    #[test]
    fn enter_together_and_leaving() {
        assert_eq!(enter_together(0, false), EnterTogether::RemoveAttribute);
        assert_eq!(enter_together(3, true), EnterTogether::RemoveAttribute);
        assert_eq!(enter_together(3, false), EnterTogether::Animate);
        assert!(filling_empty_grid(0, false));
        assert!(!filling_empty_grid(0, true));
        let candidates = vec![
            LeavingCandidate {
                key: Some("a".into()),
                leave_active: false,
            },
            LeavingCandidate {
                key: Some("b".into()),
                leave_active: false,
            },
            LeavingCandidate {
                key: None,
                leave_active: false,
            },
            LeavingCandidate {
                key: Some("c".into()),
                leave_active: true,
            },
        ];
        assert_eq!(leaving_indexes(&candidates, &["a".to_string()]), vec![1, 2]);
        assert!(leaving_in_flow(0));
        assert!(!leaving_in_flow(1));
    }

    #[test]
    fn bottom_geometry() {
        assert!(page_at_bottom(1000.0, 400.0, 598.0));
        assert!(!page_at_bottom(1000.0, 400.0, 597.0));
        assert!(!page_at_bottom(400.0, 400.0, 0.0));
        assert!(keep_bottom_stops(90.0, 100.0, false));
        assert!(!keep_bottom_stops(98.0, 100.0, false));
        assert!(!keep_bottom_stops(90.0, 100.0, true));
        assert!(resize_hidden(0.0, 800.0));
        assert!(!resize_hidden(0.0, 0.0));
        assert!(keep_bottom_on_resize(true, 800.0, false));
        assert!(!keep_bottom_on_resize(true, 0.0, false));
        assert!(!keep_bottom_on_resize(true, 800.0, true));
    }

    #[test]
    fn parse_float_js_edges() {
        assert_eq!(parse_float_or_zero("12px"), 12.0);
        assert_eq!(parse_float_or_zero("  -1.5e2x"), -150.0);
        assert_eq!(parse_float_or_zero(""), 0.0);
        assert_eq!(parse_float_or_zero("px"), 0.0);
        assert_eq!(parse_float_or_zero("NaN"), 0.0);
        assert_eq!(parse_float_or_zero(".5"), 0.5);
        assert_eq!(parse_float_or_zero("5."), 5.0);
        assert_eq!(parse_float_or_zero("1e"), 1.0);
        assert_eq!(parse_float_or_zero("0x10"), 0.0);
        assert_eq!(horizontal_insets("8px", "8px", "1px", "bad"), 17.0);
    }

    #[test]
    fn focus_candidate_order() {
        assert_eq!(focus_candidates(5, 2), vec![3, 4, 1, 0]);
        assert_eq!(focus_candidates(1, 0), Vec::<usize>::new());
        assert!(tile_focus_ignored(true, true, true));
        assert!(tile_focus_ignored(false, false, true));
        assert!(!tile_focus_ignored(false, true, true));
    }
}
