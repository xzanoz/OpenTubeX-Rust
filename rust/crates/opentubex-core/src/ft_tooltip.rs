//! Port of `src/renderer/components/FtTooltip/FtTooltip.vue` (pure
//! logic).
//!
//! Caller boundary: rendering the button, prompt, and teleported
//! text, measuring and placing the popup with Floating UI, tracking
//! placement, the fullscreen layer, and the phone-layout and
//! settings-overlay composables stay with the caller; it feeds the
//! hover, focus, and overlay flags in. Sides are logical: `left` and
//! `right` swap in right-to-left layouts. There is no JavaScript
//! unit test for this component; the tests below follow the source
//! branches.

pub const DEFAULT_POSITION: &str = "bottom";
pub const DEFAULT_ALLOW_NEWLINES: bool = false;
pub const TOOLTIP_GAP: u32 = 16;
pub const POSITIONS: [&str; 5] = ["bottom", "left", "right", "top", "bottom-left"];

/// The `position` prop validator.
pub fn is_valid_position(value: &str) -> bool {
    POSITIONS.contains(&value)
}

/// `FALLBACK_PLACEMENTS`: the preferred side first, then the sides
/// tried in order. An unknown position falls back to the `bottom`
/// list, like the source's `?? FALLBACK_PLACEMENTS.bottom`.
pub fn fallback_placements(position: &str) -> [&'static str; 4] {
    match position {
        "bottom-left" => ["bottom-left", "top-left", "left", "right"],
        "top" => ["top", "bottom", "right", "left"],
        "left" => ["left", "right", "bottom", "top"],
        "right" => ["right", "left", "bottom", "top"],
        _ => ["bottom", "top", "right", "left"],
    }
}

/// `toPlacement`: a logical side as a Floating UI placement.
pub fn to_placement(side: &str, rtl: bool) -> &str {
    match side {
        "left" => {
            if rtl {
                "right"
            } else {
                "left"
            }
        }
        "right" => {
            if rtl {
                "left"
            } else {
                "right"
            }
        }
        "top-left" => "top-end",
        "bottom-left" => "bottom-end",
        _ => side,
    }
}

/// `toTooltipPlacement`: a Floating UI placement back as a logical
/// side for the text's class.
pub fn to_tooltip_placement(placement: &str, rtl: bool) -> &str {
    match placement {
        "left" => {
            if rtl {
                "right"
            } else {
                "left"
            }
        }
        "right" => {
            if rtl {
                "left"
            } else {
                "right"
            }
        }
        "top-end" => "top-left",
        "bottom-end" => "bottom-left",
        _ => placement,
    }
}

/// The placements handed to the popup placer: the preferred side and
/// its fallbacks, already mapped for the layout direction.
pub fn preferred_and_fallbacks(position: &str, rtl: bool) -> (&'static str, Vec<&'static str>) {
    let sides = fallback_placements(position);
    let preferred = to_placement(sides[0], rtl);
    let fallbacks = sides[1..]
        .iter()
        .map(|side| to_placement(side, rtl))
        .collect();
    (preferred, fallbacks)
}

/// Hover and focus visibility. Turning either on is refused while
/// the settings overlay is inactive or the device cannot hover
/// (touch screens, where a tap would leave a focus tooltip stuck
/// open); turning either off always applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TooltipVisibility {
    hovered: bool,
    focused: bool,
}

impl TooltipVisibility {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_hovered(&mut self, value: bool, overlay_active: bool, no_hover: bool) {
        if value && (!overlay_active || no_hover) {
            return;
        }
        self.hovered = value;
    }

    pub fn set_focused(&mut self, value: bool, overlay_active: bool, no_hover: bool) {
        if value && (!overlay_active || no_hover) {
            return;
        }
        self.focused = value;
    }

    /// The settings overlay closing clears both, like the
    /// `useSettingsOverlay` callback.
    pub fn clear(&mut self) {
        self.hovered = false;
        self.focused = false;
    }

    pub fn is_visible(&self) -> bool {
        self.hovered || self.focused
    }
}

/// Clicking the trigger opens the dialog only where hovering is
/// impossible; on hover-capable devices the click closes it.
pub fn dialog_open_on_click(no_hover: bool) -> bool {
    no_hover
}

/// The trigger's anchor name: `--tooltip-${id}`.
pub fn tooltip_anchor(id: &str) -> String {
    format!("--tooltip-{id}")
}

/// The button's `anchor-name` style, set only while visible.
pub fn anchor_style(visible: bool, id: &str) -> Option<String> {
    if visible {
        Some(tooltip_anchor(id))
    } else {
        None
    }
}

/// The tooltip text classes: `text`, the placement side,
/// `allowNewlines` when set, and `open` only while visible with the
/// settings overlay active.
pub fn text_classes(
    placement: &str,
    allow_newlines: bool,
    visible: bool,
    overlay_active: bool,
) -> Vec<String> {
    let mut classes = vec!["text".to_string(), placement.to_string()];
    if allow_newlines {
        classes.push("allowNewlines".to_string());
    }
    if visible && overlay_active {
        classes.push("open".to_string());
    }
    classes
}

/// The dialog text classes.
pub fn dialog_text_classes(allow_newlines: bool) -> Vec<&'static str> {
    let mut classes = vec!["dialogText"];
    if allow_newlines {
        classes.push("allowNewlines");
    }
    classes
}

/// Freezing the position for the close animation needs the text
/// element and an anchor-based style to freeze from.
pub fn should_freeze_position(has_text: bool, has_position_anchor: bool) -> bool {
    has_text && has_position_anchor
}

/// Placement tracking starts only while visible, not already
/// tracking, and with both elements present.
pub fn should_start_tracking(
    visible: bool,
    already_tracking: bool,
    has_button: bool,
    has_text: bool,
) -> bool {
    visible && !already_tracking && has_button && has_text
}

/// After the placement await, a superseded request or a tooltip
/// that closed meanwhile abandons its result.
pub fn placement_result_applies(request: u64, current_request: u64, visible: bool) -> bool {
    request == current_request && visible
}

/// The deferred positioning after becoming visible runs only if the
/// overlay is still active and the tooltip still visible.
pub fn should_position_after_tick(overlay_active: bool, visible: bool) -> bool {
    overlay_active && visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validator_accepts_only_listed_positions() {
        for position in POSITIONS {
            assert!(is_valid_position(position));
        }
        assert!(!is_valid_position("bottom-right"));
        assert!(!is_valid_position(""));
        assert!(is_valid_position(std::hint::black_box(DEFAULT_POSITION)));
    }

    #[test]
    fn fallback_lists_start_with_the_preferred_side() {
        assert_eq!(
            fallback_placements("bottom"),
            ["bottom", "top", "right", "left"]
        );
        assert_eq!(
            fallback_placements("bottom-left"),
            ["bottom-left", "top-left", "left", "right"]
        );
        assert_eq!(
            fallback_placements("top"),
            ["top", "bottom", "right", "left"]
        );
        assert_eq!(
            fallback_placements("left"),
            ["left", "right", "bottom", "top"]
        );
        assert_eq!(
            fallback_placements("right"),
            ["right", "left", "bottom", "top"]
        );
        // Unknown positions use the bottom list.
        assert_eq!(
            fallback_placements("diagonal"),
            fallback_placements("bottom")
        );
    }

    #[test]
    fn sides_map_to_placements_and_back() {
        assert_eq!(to_placement("left", false), "left");
        assert_eq!(to_placement("left", true), "right");
        assert_eq!(to_placement("right", false), "right");
        assert_eq!(to_placement("right", true), "left");
        assert_eq!(to_placement("top-left", false), "top-end");
        assert_eq!(to_placement("bottom-left", true), "bottom-end");
        assert_eq!(to_placement("bottom", true), "bottom");
        assert_eq!(to_placement("top", false), "top");

        assert_eq!(to_tooltip_placement("left", true), "right");
        assert_eq!(to_tooltip_placement("right", true), "left");
        assert_eq!(to_tooltip_placement("top-end", false), "top-left");
        assert_eq!(to_tooltip_placement("bottom-end", true), "bottom-left");
        assert_eq!(to_tooltip_placement("bottom", false), "bottom");

        for rtl in [false, true] {
            for side in ["left", "right", "top-left", "bottom-left", "bottom", "top"] {
                assert_eq!(to_tooltip_placement(to_placement(side, rtl), rtl), side);
            }
        }
    }

    #[test]
    fn preferred_and_fallbacks_are_mapped_for_direction() {
        assert_eq!(
            preferred_and_fallbacks("left", false),
            ("left", vec!["right", "bottom", "top"])
        );
        assert_eq!(
            preferred_and_fallbacks("left", true),
            ("right", vec!["left", "bottom", "top"])
        );
        assert_eq!(
            preferred_and_fallbacks("bottom-left", false),
            ("bottom-end", vec!["top-end", "left", "right"])
        );
    }

    #[test]
    fn hover_and_focus_show_only_when_allowed() {
        let mut visibility = TooltipVisibility::new();
        assert!(!visibility.is_visible());
        visibility.set_hovered(true, true, false);
        assert!(visibility.is_visible());
        visibility.set_hovered(false, true, false);
        assert!(!visibility.is_visible());
        visibility.set_focused(true, true, false);
        assert!(visibility.is_visible());
        // Clearing one while the other holds keeps it visible.
        visibility.set_hovered(true, true, false);
        visibility.set_focused(false, true, false);
        assert!(visibility.is_visible());
        visibility.clear();
        assert!(!visibility.is_visible());
    }

    #[test]
    fn turning_on_is_refused_without_overlay_or_hover() {
        let mut visibility = TooltipVisibility::new();
        visibility.set_hovered(true, false, false);
        assert!(!visibility.is_visible());
        visibility.set_focused(true, true, true);
        assert!(!visibility.is_visible());
        // Turning off always applies, even in those states.
        visibility.set_hovered(true, true, false);
        visibility.set_hovered(false, false, true);
        assert!(!visibility.is_visible());
    }

    #[test]
    fn click_opens_the_dialog_only_without_hover() {
        assert!(dialog_open_on_click(true));
        assert!(!dialog_open_on_click(false));
    }

    #[test]
    fn anchor_name_and_style_follow_visibility() {
        assert_eq!(tooltip_anchor("v-1"), "--tooltip-v-1");
        assert_eq!(anchor_style(true, "v-1"), Some("--tooltip-v-1".to_string()));
        assert_eq!(anchor_style(false, "v-1"), None);
    }

    #[test]
    fn text_classes_compose_in_order() {
        assert_eq!(
            text_classes(
                "bottom",
                std::hint::black_box(DEFAULT_ALLOW_NEWLINES),
                true,
                true
            ),
            ["text", "bottom", "open"]
        );
        assert_eq!(
            text_classes("top-left", true, true, false),
            ["text", "top-left", "allowNewlines"]
        );
        assert_eq!(text_classes("left", false, false, true), ["text", "left"]);
        assert_eq!(dialog_text_classes(true), ["dialogText", "allowNewlines"]);
        assert_eq!(dialog_text_classes(false), ["dialogText"]);
    }

    #[test]
    fn placement_guards() {
        assert!(should_freeze_position(true, true));
        assert!(!should_freeze_position(true, false));
        assert!(!should_freeze_position(false, true));

        assert!(should_start_tracking(true, false, true, true));
        assert!(!should_start_tracking(false, false, true, true));
        assert!(!should_start_tracking(true, true, true, true));
        assert!(!should_start_tracking(true, false, false, true));
        assert!(!should_start_tracking(true, false, true, false));

        assert!(placement_result_applies(3, 3, true));
        assert!(!placement_result_applies(2, 3, true));
        assert!(!placement_result_applies(3, 3, false));

        assert!(should_position_after_tick(true, true));
        assert!(!should_position_after_tick(false, true));
        assert!(!should_position_after_tick(true, false));
        assert_eq!(std::hint::black_box(TOOLTIP_GAP), 16);
    }
}
