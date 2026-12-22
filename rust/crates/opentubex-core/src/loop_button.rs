//! The loop toggle button, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/LoopButton.js`.
//!
//! The button toggles looping from the control bar, the context menu, or
//! the overflow menu. A caller may register a context per controls
//! instance (A-B repeat uses one) that supplies the enabled/visible
//! state and the toggle; without a context the button reads and flips
//! the media element's `loop` flag. It hides for live playback and
//! while a submenu is open.
//!
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller owns the DOM, the Shaka element, the
//! `MutationObserver` on the `loop` attribute, the context subscription,
//! and the localization. Controls and contexts are opaque ids here.
//! This module carries the registry semantics and the location, enabled,
//! visible, click, label, and scroll-clamp decisions. The Shaka player
//! itself stays in the documented JS bridge; this is the control logic
//! around it.

/// Class on the button element, beside `shaka-no-propagation` and
/// `shaka-tooltip`.
pub const LOOP_BUTTON_CLASS: &str = "loop-button";
pub const NO_PROPAGATION_CLASS: &str = "shaka-no-propagation";
pub const TOOLTIP_CLASS: &str = "shaka-tooltip";
/// Class toggled on the button while looping must not show.
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// Classes on the label element inside the button.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
/// Class on the span showing the current On/Off state.
pub const CURRENT_STATE_CLASS: &str = "shaka-current-selection-span";
/// Parent classes that place the button in a menu.
pub const OVERFLOW_MENU_CLASS: &str = "shaka-overflow-menu";
pub const CONTEXT_MENU_CLASS: &str = "shaka-context-menu";

/// Events the button listens to, by target. The caller wires them to
/// the refresh each one triggers in the source: control events and
/// locale changes refresh the strings, player and duration events
/// refresh visibility.
pub const CONTROLS_EVENTS: [&str; 3] = ["contextmenu", "submenuopen", "submenuclose"];
pub const PLAYER_EVENTS: [&str; 3] = ["unloading", "loaded", "manifestupdated"];
pub const VIDEO_EVENTS: [&str; 1] = ["durationchange"];
/// The media attribute the caller's observer watches, so changes from
/// shortcuts and other controls refresh the button.
pub const OBSERVED_VIDEO_ATTRIBUTE: &str = "loop";

/// Where the button sits, from its parent element's classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopLocation {
    Controls,
    Context,
    Overflow,
}

/// Classifies the parent as the source does: overflow wins over
/// context when both classes are present.
pub fn location_from_parent_classes(parent_classes: &[&str]) -> LoopLocation {
    if parent_classes.contains(&OVERFLOW_MENU_CLASS) {
        LoopLocation::Overflow
    } else if parent_classes.contains(&CONTEXT_MENU_CLASS) {
        LoopLocation::Context
    } else {
        LoopLocation::Controls
    }
}

/// The per-controls context registry (`WeakMap` in the source, keyed by
/// opaque controls id). Registering replaces any previous context for
/// the same controls; the cleanup returned at registration removes the
/// entry only while it is still the registered one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoopButtonContexts {
    entries: Vec<(u64, u64)>,
}

impl LoopButtonContexts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `context_id` for `controls_id`, replacing any previous
    /// context, as `setLoopButtonContext` does.
    pub fn set(&mut self, controls_id: u64, context_id: u64) {
        self.entries.retain(|(id, _)| *id != controls_id);
        self.entries.push((controls_id, context_id));
    }

    pub fn get(&self, controls_id: u64) -> Option<u64> {
        self.entries
            .iter()
            .find(|(id, _)| *id == controls_id)
            .map(|(_, context_id)| *context_id)
    }

    /// The cleanup `setLoopButtonContext` returns: removes the entry
    /// only if it still holds `context_id`, so a stale cleanup cannot
    /// unregister a newer context. Returns whether it removed anything.
    pub fn remove_if_current(&mut self, controls_id: u64, context_id: u64) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|entry| *entry != (controls_id, context_id));
        self.entries.len() != before
    }
}

/// Whether looping is enabled: the context decides when one is
/// registered, otherwise the media element's `loop` flag does.
pub fn is_loop_enabled(context_enabled: Option<bool>, video_loop: bool) -> bool {
    context_enabled.unwrap_or(video_loop)
}

/// Whether the button shows: never for live playback or while a submenu
/// is open, and otherwise as the context's visibility check decides for
/// this location (visible when it has none).
pub fn is_loop_visible(
    is_live: bool,
    is_sub_menu_opened: bool,
    context_visible: Option<bool>,
) -> bool {
    !is_live && !is_sub_menu_opened && context_visible.unwrap_or(true)
}

/// What a click toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopClickAction {
    /// `context.toggle()`
    ToggleContext,
    /// `video.loop = !video.loop`, carrying the new value.
    SetVideoLoop(bool),
}

pub fn click_action(has_context: bool, video_loop: bool) -> LoopClickAction {
    if has_context {
        LoopClickAction::ToggleContext
    } else {
        LoopClickAction::SetVideoLoop(!video_loop)
    }
}

/// The icon the button shows. Since Shaka 5.3, `LOOP` is the active
/// glyph and `UNLOOP` the inactive one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopIcon {
    Loop,
    Unloop,
}

/// The strings the caller resolves through localization and applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopButtonStrings {
    /// Name span: always the `LOOP` key.
    pub name_key: &'static str,
    /// Current-state span: `ON` or `OFF`.
    pub state_key: &'static str,
    pub icon: LoopIcon,
    /// Button `aria-label`: `EXIT_LOOP_MODE` or `ENTER_LOOP_MODE`.
    pub aria_label_key: &'static str,
    /// Button `aria-pressed`: `"true"` or `"false"`.
    pub aria_pressed: &'static str,
}

pub fn strings(loop_enabled: bool) -> LoopButtonStrings {
    LoopButtonStrings {
        name_key: "LOOP",
        state_key: if loop_enabled { "ON" } else { "OFF" },
        icon: if loop_enabled {
            LoopIcon::Loop
        } else {
            LoopIcon::Unloop
        },
        aria_label_key: if loop_enabled {
            "EXIT_LOOP_MODE"
        } else {
            "ENTER_LOOP_MODE"
        },
        aria_pressed: if loop_enabled { "true" } else { "false" },
    }
}

/// The button's remembered state, for the transitions the source
/// reacts to: strings refresh only when the enabled state changes, and
/// hiding the button schedules an overflow-menu scroll clamp only when
/// it was visible and neither live playback nor an open submenu caused
/// the hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopButtonState {
    pub enabled: bool,
    pub visible: bool,
}

/// What one state refresh asks the caller to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopButtonUpdate {
    /// The enabled state changed, so the strings need refreshing.
    pub refresh_strings: bool,
    /// The button now carries [`HIDDEN_CLASS`].
    pub hidden: bool,
    /// Schedule the overflow-menu scroll clamp for the parent.
    pub schedule_scroll_clamp: bool,
}

impl LoopButtonState {
    pub fn new(enabled: bool, visible: bool) -> Self {
        Self { enabled, visible }
    }

    /// `updateState_` plus `updateVisibility_` from the source, given
    /// the freshly read enabled/visible inputs.
    pub fn update(
        &mut self,
        enabled: bool,
        is_live: bool,
        is_sub_menu_opened: bool,
        context_visible: Option<bool>,
    ) -> LoopButtonUpdate {
        let refresh_strings = self.enabled != enabled;
        self.enabled = enabled;

        let visible = is_loop_visible(is_live, is_sub_menu_opened, context_visible);
        let schedule_scroll_clamp = self.visible && !visible && !is_live && !is_sub_menu_opened;
        self.visible = visible;

        LoopButtonUpdate {
            refresh_strings,
            hidden: !visible,
            schedule_scroll_clamp,
        }
    }

    /// `checkAvailability()` only refreshes visibility; the enabled
    /// state and strings stay as they are.
    pub fn check_availability(
        &mut self,
        is_live: bool,
        is_sub_menu_opened: bool,
        context_visible: Option<bool>,
    ) -> LoopButtonUpdate {
        let visible = is_loop_visible(is_live, is_sub_menu_opened, context_visible);
        let schedule_scroll_clamp = self.visible && !visible && !is_live && !is_sub_menu_opened;
        self.visible = visible;
        LoopButtonUpdate {
            refresh_strings: false,
            hidden: !visible,
            schedule_scroll_clamp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_comes_from_parent_classes_with_overflow_first() {
        assert_eq!(location_from_parent_classes(&[]), LoopLocation::Controls);
        assert_eq!(
            location_from_parent_classes(&["shaka-context-menu"]),
            LoopLocation::Context
        );
        assert_eq!(
            location_from_parent_classes(&["shaka-overflow-menu"]),
            LoopLocation::Overflow
        );
        assert_eq!(
            location_from_parent_classes(&["shaka-context-menu", "shaka-overflow-menu"]),
            LoopLocation::Overflow
        );
    }

    #[test]
    fn context_cleanup_only_removes_the_current_context() {
        let mut contexts = LoopButtonContexts::new();
        assert_eq!(contexts.get(1), None);
        contexts.set(1, 10);
        assert_eq!(contexts.get(1), Some(10));

        // A newer registration replaces the old one; the old cleanup
        // must not unregister it.
        contexts.set(1, 11);
        assert!(!contexts.remove_if_current(1, 10));
        assert_eq!(contexts.get(1), Some(11));

        assert!(contexts.remove_if_current(1, 11));
        assert_eq!(contexts.get(1), None);
        assert!(!contexts.remove_if_current(1, 11));
    }

    #[test]
    fn enabled_prefers_context_over_video_loop() {
        assert!(is_loop_enabled(Some(true), false));
        assert!(!is_loop_enabled(Some(false), true));
        assert!(is_loop_enabled(None, true));
        assert!(!is_loop_enabled(None, false));
    }

    #[test]
    fn visible_needs_not_live_no_submenu_and_context_allows() {
        assert!(is_loop_visible(false, false, None));
        assert!(is_loop_visible(false, false, Some(true)));
        assert!(!is_loop_visible(false, false, Some(false)));
        assert!(!is_loop_visible(true, false, Some(true)));
        assert!(!is_loop_visible(false, true, Some(true)));
    }

    #[test]
    fn click_toggles_context_or_flips_video_loop() {
        assert_eq!(click_action(true, false), LoopClickAction::ToggleContext);
        assert_eq!(click_action(true, true), LoopClickAction::ToggleContext);
        assert_eq!(
            click_action(false, false),
            LoopClickAction::SetVideoLoop(true)
        );
        assert_eq!(
            click_action(false, true),
            LoopClickAction::SetVideoLoop(false)
        );
    }

    #[test]
    fn strings_follow_enabled_state() {
        assert_eq!(
            strings(true),
            LoopButtonStrings {
                name_key: "LOOP",
                state_key: "ON",
                icon: LoopIcon::Loop,
                aria_label_key: "EXIT_LOOP_MODE",
                aria_pressed: "true",
            }
        );
        assert_eq!(
            strings(false),
            LoopButtonStrings {
                name_key: "LOOP",
                state_key: "OFF",
                icon: LoopIcon::Unloop,
                aria_label_key: "ENTER_LOOP_MODE",
                aria_pressed: "false",
            }
        );
    }

    #[test]
    fn update_refreshes_strings_only_on_enabled_change() {
        let mut state = LoopButtonState::new(false, true);
        let same = state.update(false, false, false, None);
        assert!(!same.refresh_strings);
        assert!(!same.hidden);
        assert!(!same.schedule_scroll_clamp);

        let changed = state.update(true, false, false, None);
        assert!(changed.refresh_strings);
        assert!(state.enabled);
    }

    #[test]
    fn hiding_clamps_scroll_only_when_not_live_or_submenu() {
        // Context hides it: clamp.
        let mut state = LoopButtonState::new(false, true);
        let update = state.update(false, false, false, Some(false));
        assert!(update.hidden);
        assert!(update.schedule_scroll_clamp);

        // Live playback hides it: no clamp.
        let mut state = LoopButtonState::new(false, true);
        let update = state.update(false, true, false, None);
        assert!(update.hidden);
        assert!(!update.schedule_scroll_clamp);

        // An open submenu hides it: no clamp.
        let mut state = LoopButtonState::new(false, true);
        let update = state.update(false, false, true, None);
        assert!(update.hidden);
        assert!(!update.schedule_scroll_clamp);

        // Already hidden: hiding again does not clamp.
        let mut state = LoopButtonState::new(false, false);
        let update = state.update(false, false, false, Some(false));
        assert!(update.hidden);
        assert!(!update.schedule_scroll_clamp);
    }

    #[test]
    fn check_availability_refreshes_visibility_only() {
        let mut state = LoopButtonState::new(true, true);
        let update = state.check_availability(true, false, None);
        assert!(!update.refresh_strings);
        assert!(update.hidden);
        assert!(state.enabled);
        assert!(!state.visible);
    }
}
