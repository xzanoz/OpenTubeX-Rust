//! Port of the pure logic in
//! `src/renderer/components/FtCardHoverPopover/FtCardHoverPopover.vue`.
//!
//! Caller boundary: the DOM target and popover element, pointer/scroll/
//! key listeners, the show timer, the `load` lookup itself, `nextTick`,
//! `placePopup` measuring, and rendering stay with the caller. This
//! module holds the hover/dismiss state machine, the generation guard
//! that invalidates stale lookups, the placement plan, and the template
//! visibility rules. There is no JS unit test for this component; the
//! tests below follow the source branches.

/// `SHOW_DELAY_MS`: longer than title tooltips, so moving the pointer
/// across a feed shows and loads nothing.
pub const SHOW_DELAY_MS: u64 = 800;
/// `GAP_PX` passed to `placePopup`.
pub const GAP_PX: u32 = 8;
/// `VIEWPORT_MARGIN_PX` passed to `placePopup`.
pub const VIEWPORT_MARGIN_PX: u32 = 8;
/// Initial value of the `placement` ref.
pub const DEFAULT_PLACEMENT: &str = "right";
/// Default of the `disclaimer` prop.
pub const DEFAULT_DISCLAIMER: &str = "";
/// Default of the `preformatted` prop.
pub const DEFAULT_PREFORMATTED: bool = false;

/// The placement request handed to `placePopup`: beside the card where
/// there is room, otherwise below or above it. In RTL the preferred and
/// first fallback sides swap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementPlan {
    pub placement: &'static str,
    pub fallback_placements: [&'static str; 3],
    pub gap_px: u32,
    pub margin_px: u32,
    pub rtl: bool,
}

/// The `placePopup` options `position` builds for the given direction.
pub fn placement_plan(rtl: bool) -> PlacementPlan {
    let after = if rtl { "left-start" } else { "right-start" };
    let before = if rtl { "right-start" } else { "left-start" };
    PlacementPlan {
        placement: after,
        fallback_placements: [before, "bottom-start", "top-start"],
        gap_px: GAP_PX,
        margin_px: VIEWPORT_MARGIN_PX,
        rtl,
    }
}

/// The `data-placement` value for a `placePopup` result side: `bottom`
/// and `top` are renamed, any other side passes through unchanged.
pub fn placement_for_side(side: &str) -> String {
    match side {
        "bottom" => "below".to_string(),
        "top" => "above".to_string(),
        other => other.to_string(),
    }
}

/// The `maxBlockSize` style for a `placePopup` result: cleared when the
/// result has no maximum height.
pub fn max_block_size(max_height: Option<f64>) -> String {
    match max_height {
        None => String::new(),
        Some(height) => format!("{height}px"),
    }
}

/// The `left`/`top` style value for a `placePopup` result coordinate,
/// formatted as JavaScript formats the number in a template string.
pub fn position_style(value: f64) -> String {
    format!("{value}px")
}

/// Whether the popover is rendered at all: the template teleports it
/// only once paragraphs exist.
pub fn rendered(paragraph_count: usize) -> bool {
    paragraph_count > 0
}

/// Whether the disclaimer paragraph shows: any non-empty string.
pub fn disclaimer_shown(disclaimer: &str) -> bool {
    !disclaimer.is_empty()
}

/// The paragraph class: `popoverText` only when `preformatted` keeps the
/// line breaks of plain text.
pub fn paragraph_class(preformatted: bool) -> Option<&'static str> {
    if preformatted {
        Some("popoverText")
    } else {
        None
    }
}

/// The component state: hover flag, pending show timer, the generation
/// counter invalidating stale lookups, loaded paragraphs, and the
/// current placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverPopover {
    pub hovered: bool,
    pub show_timer_pending: bool,
    pub generation: u64,
    pub paragraphs: Vec<String>,
    pub placement: String,
}

impl Default for HoverPopover {
    fn default() -> Self {
        Self::new()
    }
}

impl HoverPopover {
    pub fn new() -> Self {
        Self {
            hovered: false,
            show_timer_pending: false,
            generation: 0,
            paragraphs: Vec::new(),
            placement: DEFAULT_PLACEMENT.to_string(),
        }
    }

    /// `handlePointerEnter`: touch pointers never start the delay.
    /// Returns whether the caller should (re)arm the show timer and add
    /// the global blur/resize/scroll/keydown listeners; re-entering
    /// while already hovered re-arms the timer in the source too.
    pub fn pointer_enter(&mut self, pointer_type: Option<&str>) -> bool {
        if pointer_type == Some("touch") {
            return false;
        }
        self.hovered = true;
        self.show_timer_pending = true;
        true
    }

    /// `onMounted`: cards can mount this once the pointer entered them,
    /// so a target already matching `:hover` starts the delay at once.
    pub fn mounted(&mut self, target_hovered: bool) -> bool {
        if target_hovered {
            self.pointer_enter(None)
        } else {
            false
        }
    }

    /// `dismiss`: unconditional in the source, even when not hovered.
    /// Bumps the generation so a lookup finishing later is dropped,
    /// cancels the timer, and leaves the paragraphs in place. The
    /// caller hides the popover element and removes the listeners.
    pub fn dismiss(&mut self) {
        self.hovered = false;
        self.generation = self.generation.wrapping_add(1);
        self.show_timer_pending = false;
    }

    /// `handleScroll`: only scrolling the card away hides the popover,
    /// not other scrollers on the page. A scroll target that is not a
    /// node containing the card does nothing.
    pub fn scroll(&mut self, target_contains_card: bool) {
        if target_contains_card {
            self.dismiss();
        }
    }

    /// The `contentKey` watcher: a recycled card showing another item
    /// dismisses and drops the old paragraphs.
    pub fn content_key_changed(&mut self) {
        self.dismiss();
        self.paragraphs.clear();
    }

    /// The `target` watcher: a previous target is unlistened and
    /// dismissed before the new one gets its listeners. Returns whether
    /// the caller should attach listeners to the new target.
    pub fn target_changed(&mut self, had_previous: bool, has_new: bool) -> bool {
        if had_previous {
            self.dismiss();
        }
        has_new
    }

    /// `onBeforeUnmount`: dismiss; the caller also removes the target
    /// listeners.
    pub fn before_unmount(&mut self) {
        self.dismiss();
    }

    /// The start of `show`, when the timer fires: the timer slot clears
    /// and the lookup takes the next generation. Returns the lookup id
    /// the caller compares against after `load` settles.
    pub fn begin_show(&mut self) -> u64 {
        self.show_timer_pending = false;
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    /// A rejected `load`: the source only warns. Hover state and the
    /// generation stay as they are, so the card can be re-entered.
    pub fn load_failed(&mut self) {}

    /// Whether a finished lookup may show: it must still be the current
    /// generation, the pointer must still rest on the card, the content
    /// must be non-empty, and the target must still be connected.
    pub fn lookup_accepted(&self, lookup: u64, content_len: usize, target_connected: bool) -> bool {
        lookup == self.generation && self.hovered && content_len > 0 && target_connected
    }

    /// Storing an accepted lookup's paragraphs. Returns whether they
    /// were stored; a rejected lookup leaves the old paragraphs alone.
    pub fn finish_load(
        &mut self,
        lookup: u64,
        content: Vec<String>,
        target_connected: bool,
    ) -> bool {
        if !self.lookup_accepted(lookup, content.len(), target_connected) {
            return false;
        }
        self.paragraphs = content;
        true
    }

    /// The check after `nextTick` in `show`, before reopening the
    /// popover element: same generation and the element exists.
    pub fn may_open(&self, lookup: u64, popover_exists: bool) -> bool {
        lookup == self.generation && popover_exists
    }

    /// The check after `placePopup` resolves in `position`: same
    /// generation and the popover element is still the measured one.
    /// On success the placement from the result side is stored.
    pub fn finish_position(&mut self, lookup: u64, same_element: bool, side: &str) -> bool {
        if lookup != self.generation || !same_element {
            return false;
        }
        self.placement = placement_for_side(side);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_and_defaults() {
        assert_eq!(SHOW_DELAY_MS, 800);
        assert_eq!(GAP_PX, 8);
        assert_eq!(VIEWPORT_MARGIN_PX, 8);
        assert_eq!(DEFAULT_PLACEMENT, "right");
        assert_eq!(DEFAULT_DISCLAIMER, "");
        let popover = HoverPopover::new();
        assert!(!popover.hovered);
        assert!(!popover.show_timer_pending);
        assert_eq!(popover.generation, 0);
        assert!(popover.paragraphs.is_empty());
        assert_eq!(popover.placement, "right");
    }

    #[test]
    fn touch_never_starts_the_delay() {
        let mut popover = HoverPopover::new();
        assert!(!popover.pointer_enter(Some("touch")));
        assert!(!popover.hovered);
        assert!(!popover.show_timer_pending);
        assert!(popover.pointer_enter(Some("mouse")));
        assert!(popover.hovered);
        assert!(popover.show_timer_pending);
        assert!(popover.pointer_enter(Some("pen")));
        assert!(popover.pointer_enter(None));
    }

    #[test]
    fn mounted_hovering_card_starts_at_once() {
        let mut popover = HoverPopover::new();
        assert!(!popover.mounted(false));
        assert!(!popover.hovered);
        assert!(popover.mounted(true));
        assert!(popover.hovered);
        assert!(popover.show_timer_pending);
    }

    #[test]
    fn dismiss_is_unconditional_and_keeps_paragraphs() {
        let mut popover = HoverPopover::new();
        popover.dismiss();
        assert_eq!(popover.generation, 1);
        popover.pointer_enter(None);
        popover.paragraphs = vec!["text".to_string()];
        popover.dismiss();
        assert!(!popover.hovered);
        assert!(!popover.show_timer_pending);
        assert_eq!(popover.generation, 2);
        assert_eq!(popover.paragraphs, vec!["text".to_string()]);
    }

    #[test]
    fn only_scrolling_the_card_away_dismisses() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        popover.scroll(false);
        assert!(popover.hovered);
        assert_eq!(popover.generation, 0);
        popover.scroll(true);
        assert!(!popover.hovered);
        assert_eq!(popover.generation, 1);
    }

    #[test]
    fn content_key_change_dismisses_and_clears() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        popover.paragraphs = vec!["old".to_string()];
        popover.content_key_changed();
        assert!(!popover.hovered);
        assert!(popover.paragraphs.is_empty());
        assert_eq!(popover.generation, 1);
    }

    #[test]
    fn target_change_dismisses_only_with_a_previous_target() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        assert!(popover.target_changed(false, true));
        assert!(popover.hovered);
        assert!(!popover.target_changed(true, false));
        assert!(!popover.hovered);
        assert_eq!(popover.generation, 1);
        assert!(popover.target_changed(false, true));
    }

    #[test]
    fn accepted_lookup_stores_paragraphs() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        let lookup = popover.begin_show();
        assert!(!popover.show_timer_pending);
        assert_eq!(lookup, 1);
        assert!(popover.finish_load(lookup, vec!["a".to_string(), "b".to_string()], true));
        assert_eq!(popover.paragraphs.len(), 2);
        assert!(rendered(popover.paragraphs.len()));
    }

    #[test]
    fn stale_empty_or_disconnected_lookups_are_dropped() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        let lookup = popover.begin_show();
        // Empty content.
        assert!(!popover.finish_load(lookup, Vec::new(), true));
        // Target left the document.
        assert!(!popover.finish_load(lookup, vec!["a".to_string()], false));
        // Pointer left while loading: dismiss bumps the generation.
        popover.dismiss();
        assert!(!popover.finish_load(lookup, vec!["a".to_string()], true));
        assert!(popover.paragraphs.is_empty());
        assert!(!rendered(0));
    }

    #[test]
    fn second_lookup_invalidates_the_first() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        let first = popover.begin_show();
        let second = popover.begin_show();
        assert_eq!(second, first + 1);
        assert!(!popover.lookup_accepted(first, 1, true));
        assert!(popover.lookup_accepted(second, 1, true));
        assert!(!popover.may_open(first, true));
        assert!(popover.may_open(second, true));
        assert!(!popover.may_open(second, false));
    }

    #[test]
    fn failed_load_keeps_hover_and_generation() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        let lookup = popover.begin_show();
        popover.load_failed();
        assert!(popover.hovered);
        assert_eq!(popover.generation, lookup);
        assert!(popover.paragraphs.is_empty());
    }

    #[test]
    fn placement_plan_swaps_sides_in_rtl() {
        let ltr = placement_plan(false);
        assert_eq!(ltr.placement, "right-start");
        assert_eq!(
            ltr.fallback_placements,
            ["left-start", "bottom-start", "top-start"]
        );
        assert!(!ltr.rtl);
        let rtl = placement_plan(true);
        assert_eq!(rtl.placement, "left-start");
        assert_eq!(
            rtl.fallback_placements,
            ["right-start", "bottom-start", "top-start"]
        );
        assert!(rtl.rtl);
        assert_eq!(rtl.gap_px, 8);
        assert_eq!(rtl.margin_px, 8);
    }

    #[test]
    fn placement_names_and_styles() {
        assert_eq!(placement_for_side("bottom"), "below");
        assert_eq!(placement_for_side("top"), "above");
        assert_eq!(placement_for_side("left"), "left");
        assert_eq!(placement_for_side("right"), "right");
        assert_eq!(max_block_size(None), "");
        assert_eq!(max_block_size(Some(240.0)), "240px");
        assert_eq!(position_style(12.5), "12.5px");
        assert_eq!(position_style(0.0), "0px");
    }

    #[test]
    fn finish_position_checks_generation_and_element() {
        let mut popover = HoverPopover::new();
        popover.pointer_enter(None);
        let lookup = popover.begin_show();
        assert!(!popover.finish_position(lookup + 1, true, "bottom"));
        assert_eq!(popover.placement, "right");
        assert!(!popover.finish_position(lookup, false, "bottom"));
        assert!(popover.finish_position(lookup, true, "bottom"));
        assert_eq!(popover.placement, "below");
    }

    #[test]
    fn template_visibility_rules() {
        assert!(!disclaimer_shown(""));
        assert!(disclaimer_shown("AI summary"));
        assert_eq!(paragraph_class(true), Some("popoverText"));
        assert_eq!(paragraph_class(false), None);
    }
}
