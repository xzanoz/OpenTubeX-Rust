//! Port of the pure logic in
//! `src/renderer/components/FtPrompt/FtPrompt.vue`.
//!
//! Caller boundary: the teleport, DOM focus, scroll locking, the
//! store's open-prompt registry, root classes, and event listeners
//! stay with the caller. This module holds the option button styling
//! decisions, the described-by wiring, click and Escape guards, and
//! the arrow-key focus wrapping.

/// Default of the `theme` prop.
pub const DEFAULT_THEME: &str = "base";
/// Default of the `lockScroll` prop.
pub const DEFAULT_LOCK_SCROLL: bool = true;
/// Default of the `contentScrollable` prop.
pub const DEFAULT_CONTENT_SCROLLABLE: bool = true;
/// Class of the prompt overlay.
pub const ROOT_CLASS: &str = "prompt";
/// Extra root class while body scroll is locked.
pub const LOCK_SCROLL_CLASS: &str = "lockScroll";
/// Class of the prompt card.
pub const CARD_CLASS: &str = "promptCard";
/// Extra card class in the autosize layout.
pub const AUTOSIZE_CLASS: &str = "autosize";
/// Extra card class in the fixed layout.
pub const FIXED_LAYOUT_CLASS: &str = "fixedLayout";
/// Extra card class for a plain option prompt.
pub const OPTION_PROMPT_CLASS: &str = "optionPrompt";
/// Class of the fixed-layout content scroller.
pub const CONTENT_SCROLLER_CLASS: &str = "promptContentScroller";
/// Class of the fixed-layout content wrapper when the content
/// manages its own scrolling.
pub const MANAGED_CONTENT_CLASS: &str = "promptManagedContent";
/// Root class held while a prompt is open.
pub const OPEN_ROOT_CLASS: &str = "appPromptOpen";
/// Selector for the buttons arrow keys move between.
pub const BUTTON_SELECTOR: &str = ":is(.btn.ripple, .iconButton, .promptAction):not(:disabled)";

/// Whether an option is destructive: the first option when
/// `isFirstOptionDestructive` is set, or among the first
/// `destructiveOptionCount` options, whichever reaches further.
pub fn is_option_destructive(
    index: usize,
    is_first_option_destructive: bool,
    destructive_option_count: i64,
) -> bool {
    let count = destructive_option_count.max(if is_first_option_destructive { 1 } else { 0 });
    (index as i64) < count
}

/// The text color of an option button: destructive options, then the
/// first, then the middle ones; the last plain option keeps the
/// default (`None`). With a single option it is the first, so it
/// takes the main color.
pub fn option_button_text_color(
    index: usize,
    option_count: usize,
    destructive: bool,
) -> Option<&'static str> {
    if destructive {
        Some("var(--destructive-text-color)")
    } else if index == 0 {
        Some("var(--text-with-main-color)")
    } else if index + 1 < option_count {
        Some("var(--text-with-accent-color)")
    } else {
        None
    }
}

/// The background color of an option button, following the same
/// branches as the text color.
pub fn option_button_background_color(
    index: usize,
    option_count: usize,
    destructive: bool,
) -> Option<&'static str> {
    if destructive {
        Some("var(--destructive-color)")
    } else if index == 0 {
        Some("var(--primary-color)")
    } else if index + 1 < option_count {
        Some("var(--accent-color)")
    } else {
        None
    }
}

/// The theme of an option button: destructive, or the empty theme.
pub fn option_button_theme(destructive: bool) -> &'static str {
    if destructive {
        "destructive"
    } else {
        ""
    }
}

/// The icon of an option button as a prefix and name: the given icon
/// wins, a destructive option without one gets the trash can, and a
/// plain option without one gets none.
pub fn option_icon<'a>(
    given: Option<(&'a str, &'a str)>,
    destructive: bool,
) -> Option<(&'a str, &'a str)> {
    match given {
        Some(icon) => Some(icon),
        None if destructive => Some(("fas", "trash")),
        None => None,
    }
}

/// A plain option prompt: no fixed layout and no default slot
/// content, so the extra labels and option buttons show.
pub fn is_option_prompt(fixed_layout: bool, has_default_slot: bool) -> bool {
    !fixed_layout && !has_default_slot
}

/// The card classes in template order.
pub fn card_classes<'a>(
    autosize: bool,
    fixed_layout: bool,
    has_default_slot: bool,
    theme: &'a str,
    card_class: &'a str,
) -> Vec<&'a str> {
    let mut classes = vec![CARD_CLASS];
    if autosize {
        classes.push(AUTOSIZE_CLASS);
    }
    if fixed_layout {
        classes.push(FIXED_LAYOUT_CLASS);
    }
    if is_option_prompt(fixed_layout, has_default_slot) {
        classes.push(OPTION_PROMPT_CLASS);
    }
    classes.push(theme);
    if !card_class.is_empty() {
        classes.push(card_class);
    }
    classes
}

/// The `aria-describedby` value: the extra label IDs, only for an
/// option prompt that has extra labels.
pub fn described_by(
    id: &str,
    fixed_layout: bool,
    has_default_slot: bool,
    extra_label_count: usize,
) -> Option<String> {
    if !is_option_prompt(fixed_layout, has_default_slot) || extra_label_count == 0 {
        return None;
    }
    let mut value = String::new();
    for index in 0..extra_label_count {
        if index > 0 {
            value.push(' ');
        }
        value.push_str(id);
        value.push_str("-description-");
        value.push_str(&index.to_string());
    }
    Some(value)
}

/// The class of the fixed-layout content wrapper.
pub fn content_wrapper_class(content_scrollable: bool) -> &'static str {
    if content_scrollable {
        CONTENT_SCROLLER_CLASS
    } else {
        MANAGED_CONTENT_CLASS
    }
}

/// What a click on an option, or hiding, emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptClick<T> {
    /// Busy: nothing is emitted.
    Ignored,
    /// `click` with the option's value.
    Value(T),
    /// `click` with `null`, from hiding.
    Null,
}

/// `click(value)`, guarded by `busy`.
pub fn click<T>(busy: bool, value: T) -> PromptClick<T> {
    if busy {
        PromptClick::Ignored
    } else {
        PromptClick::Value(value)
    }
}

/// `hide()`: a click with `null`, still guarded by `busy`.
pub fn hide(busy: bool) -> PromptClick<()> {
    if busy {
        PromptClick::Ignored
    } else {
        PromptClick::Null
    }
}

/// What a click on the prompt overlay does: on the overlay itself it
/// hides, inside it the document click handler runs instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayClick {
    Hide,
    DocumentClick,
}

/// `handleClick`'s branch.
pub fn overlay_click(target_is_overlay: bool) -> OverlayClick {
    if target_is_overlay {
        OverlayClick::Hide
    } else {
        OverlayClick::DocumentClick
    }
}

/// Enter on the overlay itself hides; Enter inside does not, and
/// Space never hides from the key handler.
pub fn enter_hides(target_is_overlay: bool) -> bool {
    target_is_overlay
}

/// Whether Escape hides the prompt: it is the Escape key, the prompt
/// is not inert, nothing already handled the key, this is the
/// topmost prompt, and focus is not inside an open dialog or an open
/// select, which take Escape first.
pub fn escape_hides(
    key: &str,
    inert: bool,
    default_prevented: bool,
    is_topmost: bool,
    inside_open_dialog: bool,
    inside_open_select: bool,
) -> bool {
    !inside_open_dialog
        && !inside_open_select
        && key == "Escape"
        && !inert
        && !default_prevented
        && is_topmost
}

/// The button index to focus, wrapping at both ends: below zero
/// wraps to the last button however far below, past the end wraps
/// to the first. No buttons, no focus.
pub fn focus_index(index: i64, button_count: usize) -> Option<usize> {
    if button_count == 0 {
        return None;
    }
    if index < 0 {
        Some(button_count - 1)
    } else if index as usize >= button_count {
        Some(0)
    } else {
        Some(index as usize)
    }
}

/// An arrow key move between the prompt buttons, or `None` when the
/// focused element is not one of them (`current` is its index).
/// Left moves back, right moves forward, wrapping around.
pub fn arrow_focus(key: &str, current: Option<usize>, button_count: usize) -> Option<usize> {
    let current = current?;
    let direction: i64 = if key == "ArrowLeft" { -1 } else { 1 };
    focus_index(current as i64 + direction, button_count)
}

/// Body scroll locks on prepare only when `lockScroll` is set and
/// the settings overlay is active.
pub fn locks_scroll_on_prepare(lock_scroll: bool, settings_overlay_active: bool) -> bool {
    lock_scroll && settings_overlay_active
}

/// Activation runs only while the settings overlay is active and
/// the prompt element is connected.
pub fn activates(settings_overlay_active: bool, is_connected: bool) -> bool {
    settings_overlay_active && is_connected
}

/// On deactivate, focus returns to the previously focused element
/// only when the prompt had registered and the settings overlay is
/// still active.
pub fn restores_focus(registered: bool, settings_overlay_active: bool) -> bool {
    registered && settings_overlay_active
}

/// Where initial focus goes: the element matching the
/// `initialFocus` selector when one is set and found, else the
/// first button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialFocus {
    SelectorMatch,
    FirstButton,
}

/// The initial focus decision.
pub fn initial_focus(selector_set: bool, selector_matched: bool) -> InitialFocus {
    if selector_set && selector_matched {
        InitialFocus::SelectorMatch
    } else {
        InitialFocus::FirstButton
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destructive_options_come_first() {
        assert!(is_option_destructive(0, true, 0));
        assert!(!is_option_destructive(1, true, 0));
        assert!(is_option_destructive(1, false, 2));
        assert!(!is_option_destructive(2, false, 2));
        // The count can extend past the first-option flag.
        assert!(is_option_destructive(2, true, 3));
        assert!(!is_option_destructive(0, false, 0));
        assert!(!is_option_destructive(0, false, -1));
    }

    #[test]
    fn option_colors_by_position() {
        // Three plain options: main, accent, default.
        assert_eq!(
            option_button_text_color(0, 3, false),
            Some("var(--text-with-main-color)")
        );
        assert_eq!(
            option_button_text_color(1, 3, false),
            Some("var(--text-with-accent-color)")
        );
        assert_eq!(option_button_text_color(2, 3, false), None);
        assert_eq!(
            option_button_background_color(0, 3, false),
            Some("var(--primary-color)")
        );
        assert_eq!(
            option_button_background_color(1, 3, false),
            Some("var(--accent-color)")
        );
        assert_eq!(option_button_background_color(2, 3, false), None);
        // A single option is the first, not the last.
        assert_eq!(
            option_button_background_color(0, 1, false),
            Some("var(--primary-color)")
        );
        // Destructive wins over position.
        assert_eq!(
            option_button_text_color(0, 3, true),
            Some("var(--destructive-text-color)")
        );
        assert_eq!(
            option_button_background_color(2, 3, true),
            Some("var(--destructive-color)")
        );
    }

    #[test]
    fn option_theme_and_icon() {
        assert_eq!(option_button_theme(true), "destructive");
        assert_eq!(option_button_theme(false), "");
        assert_eq!(
            option_icon(Some(("fas", "check")), true),
            Some(("fas", "check"))
        );
        assert_eq!(option_icon(None, true), Some(("fas", "trash")));
        assert_eq!(option_icon(None, false), None);
    }

    #[test]
    fn card_classes_in_template_order() {
        assert_eq!(
            card_classes(false, false, false, "base", ""),
            vec!["promptCard", "optionPrompt", "base"]
        );
        assert_eq!(
            card_classes(true, true, true, "base", "wide"),
            vec!["promptCard", "autosize", "fixedLayout", "base", "wide"]
        );
        // Slot content without the fixed layout is not an option prompt.
        assert_eq!(
            card_classes(false, false, true, "base", ""),
            vec!["promptCard", "base"]
        );
    }

    #[test]
    fn described_by_lists_extra_labels() {
        assert_eq!(
            described_by("v1", false, false, 2).as_deref(),
            Some("v1-description-0 v1-description-1")
        );
        assert_eq!(described_by("v1", false, false, 0), None);
        assert_eq!(described_by("v1", true, false, 2), None);
        assert_eq!(described_by("v1", false, true, 2), None);
        assert_eq!(content_wrapper_class(true), "promptContentScroller");
        assert_eq!(content_wrapper_class(false), "promptManagedContent");
    }

    #[test]
    fn clicks_are_guarded_by_busy() {
        assert_eq!(click(false, "yes"), PromptClick::Value("yes"));
        assert_eq!(click(true, "yes"), PromptClick::Ignored);
        assert_eq!(hide(false), PromptClick::Null);
        assert_eq!(hide(true), PromptClick::Ignored);
        assert_eq!(overlay_click(true), OverlayClick::Hide);
        assert_eq!(overlay_click(false), OverlayClick::DocumentClick);
        assert!(enter_hides(true));
        assert!(!enter_hides(false));
    }

    #[test]
    fn escape_guards() {
        assert!(escape_hides("Escape", false, false, true, false, false));
        assert!(!escape_hides("Enter", false, false, true, false, false));
        assert!(!escape_hides("Escape", true, false, true, false, false));
        assert!(!escape_hides("Escape", false, true, true, false, false));
        assert!(!escape_hides("Escape", false, false, false, false, false));
        assert!(!escape_hides("Escape", false, false, true, true, false));
        assert!(!escape_hides("Escape", false, false, true, false, true));
    }

    #[test]
    fn focus_wraps_at_both_ends() {
        assert_eq!(focus_index(0, 3), Some(0));
        assert_eq!(focus_index(2, 3), Some(2));
        assert_eq!(focus_index(3, 3), Some(0));
        assert_eq!(focus_index(-1, 3), Some(2));
        // However far below zero, it wraps to the last button.
        assert_eq!(focus_index(-9, 3), Some(2));
        assert_eq!(focus_index(0, 0), None);
    }

    #[test]
    fn arrow_keys_move_between_buttons() {
        assert_eq!(arrow_focus("ArrowRight", Some(0), 3), Some(1));
        assert_eq!(arrow_focus("ArrowRight", Some(2), 3), Some(0));
        assert_eq!(arrow_focus("ArrowLeft", Some(0), 3), Some(2));
        assert_eq!(arrow_focus("ArrowLeft", Some(1), 3), Some(0));
        // Focus outside the buttons: no move.
        assert_eq!(arrow_focus("ArrowRight", None, 3), None);
    }

    #[test]
    fn lifecycle_guards() {
        assert!(locks_scroll_on_prepare(true, true));
        assert!(!locks_scroll_on_prepare(true, false));
        assert!(!locks_scroll_on_prepare(false, true));
        assert!(activates(true, true));
        assert!(!activates(true, false));
        assert!(!activates(false, true));
        assert!(restores_focus(true, true));
        assert!(!restores_focus(true, false));
        assert!(!restores_focus(false, true));
    }

    #[test]
    fn initial_focus_prefers_the_selector_match() {
        assert_eq!(initial_focus(true, true), InitialFocus::SelectorMatch);
        assert_eq!(initial_focus(true, false), InitialFocus::FirstButton);
        assert_eq!(initial_focus(false, true), InitialFocus::FirstButton);
    }
}
