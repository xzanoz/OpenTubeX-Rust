//! Port of the pure logic in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/AbRepeatControl.js`:
//! the A-B repeat overflow-menu buttons, which boundary a click sets, the
//! labels and current-state text, visibility, and the per-controls
//! context registry.
//!
//! Caller boundary: Shaka's UI classes, the DOM, Vue refs, i18n, keyboard
//! shortcut titles, and `scheduleOverflowMenuScrollClamp` stay with the
//! caller. It passes the context state in (with the start/end labels
//! already formatted by `formatAbRepeatTimestamp`, whose port is
//! `ab_repeat`), renders what this module decides, and performs the
//! actions. No JavaScript unit test covers this file directly, so the
//! tests below follow the branches of the source.

/// The repeat button's icon (`AB_REPEAT_ICON`).
pub const AB_REPEAT_ICON_PATH: &str =
    "M4 4h13V1l5 4-5 4V6H4V4Zm16 16H7v3l-5-4 5-4v3h13v2ZM7 10h2v5H7v-5Zm8 0h2v5h-2v-5Zm-6 1.5h6v2H9v-2Z";
pub const AB_REPEAT_ICON_VIEW_BOX: &str = "0 0 24 24";

/// The clear button's icon (`CLEAR_AB_REPEAT_ICON`).
pub const CLEAR_AB_REPEAT_ICON_PATH: &str =
    "M7 21q-.825 0-1.412-.587T5 19V6H4V4h5V3h6v1h5v2h-1v13q0 .825-.587 1.413T17 21zM17 6H7v13h10zM9 17h2V8H9zm4 0h2V8h-2zM7 6v13z";
pub const CLEAR_AB_REPEAT_ICON_VIEW_BOX: &str = "0 0 24 24";

/// Classes of the two buttons, before the `shaka-hidden` visibility class.
pub const REPEAT_BUTTON_CLASSES: [&str; 3] =
    ["ab-repeat-button", "shaka-no-propagation", "shaka-tooltip"];
pub const CLEAR_BUTTON_CLASSES: [&str; 3] = [
    "ab-repeat-clear-button",
    "shaka-no-propagation",
    "shaka-tooltip",
];

/// The error constructing the control without a registered context
/// throws.
pub const MISSING_CONTEXT_ERROR: &str = "Missing A-B repeat context";

/// The A-B repeat context state the control reads. `None` is a JavaScript
/// `null` boundary; `validation` is the validation key or `null`, and
/// `validation_message` its localized text (empty when valid).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbRepeatState {
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub enabled: bool,
    pub validation: Option<String>,
    pub validation_message: String,
}

impl AbRepeatState {
    /// Either boundary is set.
    pub fn has_point(&self) -> bool {
        self.start.is_some() || self.end.is_some()
    }

    /// Both boundaries set and no validation problem.
    pub fn is_valid(&self) -> bool {
        self.start.is_some() && self.end.is_some() && self.validation.is_none()
    }
}

/// Which boundary a click sets, or toggling the repeat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatAction {
    /// Hide the settings menus, then `setCurrentBoundary('start')`.
    SetStart,
    /// Hide the settings menus, then `setCurrentBoundary('end')`.
    SetEnd,
    /// A valid range is set: `toggle()` it on or off, menus stay.
    Toggle,
}

/// `handleRepeatAction_`: no start sets the start; a missing end or an
/// invalid range (re)sets the end; a valid range toggles.
pub fn repeat_action(state: &AbRepeatState) -> RepeatAction {
    if state.start.is_none() {
        RepeatAction::SetStart
    } else if state.end.is_none() || state.validation.is_some() {
        RepeatAction::SetEnd
    } else {
        RepeatAction::Toggle
    }
}

/// The repeat button's label: a translation key, plus which shortcut the
/// accessible title appends. A valid range's pause/resume label gets no
/// shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepeatLabel {
    pub translation_key: &'static str,
    /// The `getShortcut` action for the title, or `None` for no shortcut.
    pub shortcut_action: Option<&'static str>,
}

/// The label half of `updateLocalisedStrings_`.
pub fn repeat_label(state: &AbRepeatState) -> RepeatLabel {
    if state.start.is_some() && (state.end.is_none() || state.validation.is_some()) {
        RepeatLabel {
            translation_key: "Video.Player.A-B Repeat.Set Repeat End",
            shortcut_action: Some("end"),
        }
    } else if state.is_valid() {
        RepeatLabel {
            translation_key: if state.enabled {
                "Video.Player.A-B Repeat.Pause Repeat"
            } else {
                "Video.Player.A-B Repeat.Resume Repeat"
            },
            shortcut_action: None,
        }
    } else {
        RepeatLabel {
            translation_key: "Video.Player.A-B Repeat.Set Repeat Start",
            shortcut_action: Some("start"),
        }
    }
}

/// The clear button's label key; its title always appends the `clear`
/// shortcut.
pub const CLEAR_LABEL_KEY: &str = "Video.Player.A-B Repeat.Clear Range";
pub const CLEAR_SHORTCUT_ACTION: &str = "clear";

/// The current-state text beside the repeat label, and the button's
/// `aria-pressed` (`None` removes the attribute).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentState {
    pub text: CurrentStateText,
    pub aria_pressed: Option<bool>,
}

/// What the current-state span shows, in the source's precedence order.
/// The caller renders `Off` through its translation key and the rest
/// literally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CurrentStateText {
    /// The validation message, verbatim.
    ValidationMessage(String),
    /// `"<start>–<end>"` with an en dash.
    Range {
        start_label: String,
        end_label: String,
    },
    /// `"A <start>"` while only the start is usable.
    StartOnly(String),
    /// `"B <end>"` while only the end label is usable.
    EndOnly(String),
    /// The localized "Off".
    Off,
}

/// The translation key for [`CurrentStateText::Off`].
pub const OFF_LABEL_KEY: &str = "Video.Player.A-B Repeat.Off";

/// The current-state half of `updateLocalisedStrings_`. The labels are
/// `formatAbRepeatTimestamp(start)` / `(end)`: empty for a missing or
/// unformattable boundary, which is why a valid range of unformattable
/// values still shows as a range of empty labels.
pub fn current_state(state: &AbRepeatState, start_label: &str, end_label: &str) -> CurrentState {
    if !state.validation_message.is_empty() {
        return CurrentState {
            text: CurrentStateText::ValidationMessage(state.validation_message.clone()),
            aria_pressed: None,
        };
    }
    if state.is_valid() {
        return CurrentState {
            text: CurrentStateText::Range {
                start_label: start_label.to_string(),
                end_label: end_label.to_string(),
            },
            aria_pressed: Some(state.enabled),
        };
    }
    if !start_label.is_empty() {
        return CurrentState {
            text: CurrentStateText::StartOnly(start_label.to_string()),
            aria_pressed: None,
        };
    }
    if !end_label.is_empty() {
        return CurrentState {
            text: CurrentStateText::EndOnly(end_label.to_string()),
            aria_pressed: None,
        };
    }
    CurrentState {
        text: CurrentStateText::Off,
        aria_pressed: None,
    }
}

/// The two buttons' visibility (`updateVisibility_`), including whether
/// the overflow menu's scroll needs clamping because the last point was
/// just cleared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonVisibility {
    pub repeat_hidden: bool,
    pub clear_hidden: bool,
    pub schedule_scroll_clamp: bool,
}

/// Tracks `hadPoint_` across visibility updates: the clamp is scheduled
/// once, when the buttons go from having a point to having none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisibilityTracker {
    had_point: bool,
}

impl VisibilityTracker {
    /// The tracker starts from the context's initial point state, as the
    /// constructor reads it before the first update.
    pub fn new(state: &AbRepeatState) -> Self {
        VisibilityTracker {
            had_point: state.has_point(),
        }
    }

    /// `updateVisibility_`: both buttons hide while a submenu is open or
    /// the stream is live; the clear button also hides with no point to
    /// clear.
    pub fn update(
        &mut self,
        state: &AbRepeatState,
        submenu_opened: bool,
        is_live: bool,
    ) -> ButtonVisibility {
        let unavailable = submenu_opened || is_live;
        let has_point = state.has_point();
        let visibility = ButtonVisibility {
            repeat_hidden: unavailable,
            clear_hidden: unavailable || !has_point,
            schedule_scroll_clamp: self.had_point && !has_point,
        };
        self.had_point = has_point;
        visibility
    }
}

/// The player events that refresh visibility.
pub const VISIBILITY_REFRESH_EVENTS: [&str; 3] = ["unloading", "loaded", "manifestupdated"];

/// The context fields whose changes refresh the labels: the Vue `watch`
/// sources.
pub const WATCHED_FIELDS: [&str; 5] =
    ["start", "end", "enabled", "validation", "validationMessage"];

/// The per-controls context registry (`abRepeatContexts`, a `WeakMap` in
/// the source). Controls and contexts are identified by caller-chosen
/// IDs; dropping a controls entry is the caller's garbage collection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextRegistry {
    entries: Vec<(u64, u64)>,
}

impl ContextRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// `setAbRepeatContext`: registers the context for the controls,
    /// replacing any previous one. The returned remover is
    /// [`ContextRegistry::remove_if_current`] with these IDs.
    pub fn set(&mut self, controls: u64, context: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|(id, _)| *id == controls) {
            entry.1 = context;
        } else {
            self.entries.push((controls, context));
        }
    }

    /// The context registered for the controls, if any. Constructing the
    /// control without one throws [`MISSING_CONTEXT_ERROR`].
    pub fn get(&self, controls: u64) -> Option<u64> {
        self.entries
            .iter()
            .find(|(id, _)| *id == controls)
            .map(|(_, context)| *context)
    }

    /// The remover `setAbRepeatContext` returns: it only deletes the
    /// entry while it still holds the context it registered, so a stale
    /// remover cannot unregister a newer context.
    pub fn remove_if_current(&mut self, controls: u64, context: u64) {
        if self.get(controls) == Some(context) {
            self.entries.retain(|(id, _)| *id != controls);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(start: Option<f64>, end: Option<f64>) -> AbRepeatState {
        AbRepeatState {
            start,
            end,
            ..AbRepeatState::default()
        }
    }

    #[test]
    fn click_sets_start_then_end_then_toggles() {
        assert_eq!(repeat_action(&state(None, None)), RepeatAction::SetStart);
        // An end without a start still asks for the start first.
        assert_eq!(
            repeat_action(&state(None, Some(30.0))),
            RepeatAction::SetStart
        );
        assert_eq!(
            repeat_action(&state(Some(10.0), None)),
            RepeatAction::SetEnd
        );
        assert_eq!(
            repeat_action(&state(Some(10.0), Some(30.0))),
            RepeatAction::Toggle
        );
        // An invalid range re-sets the end instead of toggling.
        let mut invalid = state(Some(30.0), Some(10.0));
        invalid.validation = Some("end-not-after-start".to_string());
        assert_eq!(repeat_action(&invalid), RepeatAction::SetEnd);
    }

    #[test]
    fn labels_follow_the_action() {
        let label = repeat_label(&state(None, None));
        assert_eq!(
            label.translation_key,
            "Video.Player.A-B Repeat.Set Repeat Start"
        );
        assert_eq!(label.shortcut_action, Some("start"));

        let label = repeat_label(&state(Some(10.0), None));
        assert_eq!(
            label.translation_key,
            "Video.Player.A-B Repeat.Set Repeat End"
        );
        assert_eq!(label.shortcut_action, Some("end"));

        let mut valid = state(Some(10.0), Some(30.0));
        valid.enabled = true;
        let label = repeat_label(&valid);
        assert_eq!(
            label.translation_key,
            "Video.Player.A-B Repeat.Pause Repeat"
        );
        assert_eq!(label.shortcut_action, None);

        valid.enabled = false;
        let label = repeat_label(&valid);
        assert_eq!(
            label.translation_key,
            "Video.Player.A-B Repeat.Resume Repeat"
        );
        assert_eq!(label.shortcut_action, None);

        // Invalid with both points: set the end again.
        let mut invalid = state(Some(30.0), Some(10.0));
        invalid.validation = Some("end-not-after-start".to_string());
        assert_eq!(repeat_label(&invalid).shortcut_action, Some("end"));
    }

    #[test]
    fn current_state_precedence() {
        // Validation message wins over everything and drops aria-pressed.
        let mut invalid = state(Some(30.0), Some(10.0));
        invalid.validation = Some("end-not-after-start".to_string());
        invalid.validation_message = "End must be after start".to_string();
        invalid.enabled = true;
        let current = current_state(&invalid, "0:30", "0:10");
        assert_eq!(
            current.text,
            CurrentStateText::ValidationMessage("End must be after start".to_string())
        );
        assert_eq!(current.aria_pressed, None);

        // A valid range shows both labels and the pressed state.
        let mut valid = state(Some(10.0), Some(30.0));
        valid.enabled = true;
        let current = current_state(&valid, "0:10", "0:30");
        assert_eq!(
            current.text,
            CurrentStateText::Range {
                start_label: "0:10".to_string(),
                end_label: "0:30".to_string()
            }
        );
        assert_eq!(current.aria_pressed, Some(true));
        valid.enabled = false;
        assert_eq!(
            current_state(&valid, "0:10", "0:30").aria_pressed,
            Some(false)
        );

        // One usable label at a time.
        assert_eq!(
            current_state(&state(Some(10.0), None), "0:10", "").text,
            CurrentStateText::StartOnly("0:10".to_string())
        );
        assert_eq!(
            current_state(&state(None, Some(30.0)), "", "0:30").text,
            CurrentStateText::EndOnly("0:30".to_string())
        );
        assert_eq!(
            current_state(&state(None, None), "", "").text,
            CurrentStateText::Off
        );
    }

    #[test]
    fn valid_range_of_unformattable_values_still_shows_a_range() {
        // Negative boundaries format to empty labels, but validity only
        // checks for null and the validation key.
        let valid = state(Some(-5.0), Some(-1.0));
        let current = current_state(&valid, "", "");
        assert_eq!(
            current.text,
            CurrentStateText::Range {
                start_label: String::new(),
                end_label: String::new()
            }
        );
        assert_eq!(current.aria_pressed, Some(false));
    }

    #[test]
    fn visibility_hides_for_submenu_live_and_no_point() {
        let mut tracker = VisibilityTracker::new(&state(None, None));
        let visibility = tracker.update(&state(None, None), false, false);
        assert_eq!(
            visibility,
            ButtonVisibility {
                repeat_hidden: false,
                clear_hidden: true,
                schedule_scroll_clamp: false,
            }
        );

        let visibility = tracker.update(&state(Some(10.0), None), false, false);
        assert!(!visibility.repeat_hidden);
        assert!(!visibility.clear_hidden);

        // Live and submenu each hide both buttons.
        assert!(
            tracker
                .update(&state(Some(10.0), None), false, true)
                .repeat_hidden
        );
        assert!(
            tracker
                .update(&state(Some(10.0), None), true, false)
                .clear_hidden
        );
    }

    #[test]
    fn clearing_the_last_point_schedules_one_clamp() {
        let mut tracker = VisibilityTracker::new(&state(Some(10.0), Some(30.0)));
        // Still has a point: no clamp.
        assert!(
            !tracker
                .update(&state(Some(10.0), None), false, false)
                .schedule_scroll_clamp
        );
        // Last point cleared: clamp once.
        assert!(
            tracker
                .update(&state(None, None), false, false)
                .schedule_scroll_clamp
        );
        assert!(
            !tracker
                .update(&state(None, None), false, false)
                .schedule_scroll_clamp
        );
        // Setting and clearing again clamps again.
        tracker.update(&state(Some(5.0), None), false, false);
        assert!(
            tracker
                .update(&state(None, None), false, false)
                .schedule_scroll_clamp
        );
    }

    #[test]
    fn registry_replaces_and_only_removes_the_current_context() {
        let mut registry = ContextRegistry::new();
        assert_eq!(registry.get(1), None);
        registry.set(1, 100);
        assert_eq!(registry.get(1), Some(100));
        registry.set(1, 200);
        assert_eq!(registry.get(1), Some(200));
        // The stale remover for context 100 leaves 200 registered.
        registry.remove_if_current(1, 100);
        assert_eq!(registry.get(1), Some(200));
        registry.remove_if_current(1, 200);
        assert_eq!(registry.get(1), None);
        // Other controls are independent.
        registry.set(2, 300);
        assert_eq!(registry.get(1), None);
        assert_eq!(registry.get(2), Some(300));
    }

    #[test]
    fn icons_and_classes_match_the_source() {
        assert!(AB_REPEAT_ICON_PATH.starts_with("M4 4h13V1l5 4"));
        assert!(CLEAR_AB_REPEAT_ICON_PATH.starts_with("M7 21q"));
        assert_eq!(AB_REPEAT_ICON_VIEW_BOX, "0 0 24 24");
        assert_eq!(CLEAR_AB_REPEAT_ICON_VIEW_BOX, "0 0 24 24");
        assert_eq!(REPEAT_BUTTON_CLASSES[0], "ab-repeat-button");
        assert_eq!(CLEAR_BUTTON_CLASSES[0], "ab-repeat-clear-button");
        assert_eq!(MISSING_CONTEXT_ERROR, "Missing A-B repeat context");
        assert_eq!(CLEAR_LABEL_KEY, "Video.Player.A-B Repeat.Clear Range");
        assert_eq!(OFF_LABEL_KEY, "Video.Player.A-B Repeat.Off");
    }
}
