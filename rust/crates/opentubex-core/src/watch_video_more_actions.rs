//! Port of the pure decisions in
//! `src/renderer/components/WatchVideoMoreActions/WatchVideoMoreActions.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below follow the branches of the source.
//!
//! The caller owns rendering, the sheet and dropdown themselves,
//! phone-layout detection, and scroll clamping. It feeds layout
//! changes in, performs the returned effects, and runs the handoff
//! callback when told to: closing the dropdown and emitting the
//! selection inside that callback, as the source does.

/// One action in the list. The icon stays a caller-owned payload.
#[derive(Clone, Debug, PartialEq)]
pub struct MoreAction<I> {
    pub value: String,
    pub label: String,
    pub icon: I,
    /// Optional active state; `None` is the source's missing
    /// property, which renders `aria-pressed` as `null`.
    pub active: Option<bool>,
    /// Whether choosing the action opens a sheet or dialog.
    pub opens_overlay: bool,
}

impl<I> MoreAction<I> {
    /// The button's `aria-pressed`: the active state, or `None` for
    /// the source's `null` when the action has no active state.
    pub fn aria_pressed(&self) -> Option<bool> {
        self.active
    }

    /// Whether the check icon shows, which the source gates on the
    /// active state being truthy.
    pub fn show_check(&self) -> bool {
        self.active == Some(true)
    }
}

/// Side effects the caller performs, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Call the injected `closeIconDropdown`.
    CloseDropdown,
    /// Emit `select` with this action value.
    EmitSelect(String),
    /// Hand off to the sheet the chosen action opens: the caller
    /// runs the sheet's handoff with a callback that closes the
    /// dropdown and emits `select` with this value.
    Handoff(String),
}

/// The component's state: whether the sheet is open and the action
/// chosen while waiting for the sheet to slide out. The phone layout
/// is read live by the source, so the caller passes its current
/// value to each decision.
#[derive(Clone, Debug, PartialEq)]
pub struct MoreActions {
    sheet_open: bool,
    chosen: Option<String>,
}

impl Default for MoreActions {
    fn default() -> Self {
        Self::new()
    }
}

impl MoreActions {
    /// The sheet starts open and nothing is chosen.
    pub fn new() -> Self {
        Self {
            sheet_open: true,
            chosen: None,
        }
    }

    pub fn sheet_open(&self) -> bool {
        self.sheet_open
    }

    /// Whether scroll clamping is enabled, which follows the phone
    /// layout.
    pub fn scroll_clamp_enabled(phone_layout: bool) -> bool {
        phone_layout
    }

    /// Choosing an action. On a phone the sheet closes first: an
    /// overlay-opening action hands off right away when the sheet
    /// exists, otherwise the choice waits for [`Self::finish`]. Off
    /// a phone the dropdown closes and the selection emits at once.
    pub fn choose<I>(
        &mut self,
        action: &MoreAction<I>,
        phone_layout: bool,
        sheet_present: bool,
    ) -> Vec<Effect> {
        if phone_layout {
            self.sheet_open = false;
            if action.opens_overlay && sheet_present {
                vec![Effect::Handoff(action.value.clone())]
            } else {
                self.chosen = Some(action.value.clone());
                Vec::new()
            }
        } else {
            vec![
                Effect::CloseDropdown,
                Effect::EmitSelect(action.value.clone()),
            ]
        }
    }

    /// The sheet asking to close. On a phone it closes itself; off a
    /// phone it is only a wrapper inside the dropdown, so the
    /// dropdown closes instead.
    pub fn close(&mut self, phone_layout: bool) -> Vec<Effect> {
        if phone_layout {
            self.sheet_open = false;
            Vec::new()
        } else {
            vec![Effect::CloseDropdown]
        }
    }

    /// The sheet finished closing: the dropdown closes and a waiting
    /// choice emits. An empty-string value still emits, matching the
    /// source's `chosen !== null` test.
    pub fn finish(&mut self) -> Vec<Effect> {
        let mut effects = vec![Effect::CloseDropdown];
        if let Some(value) = self.chosen.take() {
            effects.push(Effect::EmitSelect(value));
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(value: &str, opens_overlay: bool) -> MoreAction<u8> {
        MoreAction {
            value: value.to_string(),
            label: value.to_string(),
            icon: 0,
            active: None,
            opens_overlay,
        }
    }

    #[test]
    fn starts_open_with_nothing_chosen() {
        let mut actions = MoreActions::new();
        assert!(actions.sheet_open());
        assert_eq!(actions.finish(), vec![Effect::CloseDropdown]);
    }

    #[test]
    fn phone_choice_waits_for_the_sheet_to_finish() {
        let mut actions = MoreActions::new();
        assert_eq!(actions.choose(&action("loop", false), true, true), vec![]);
        assert!(!actions.sheet_open());
        assert_eq!(
            actions.finish(),
            vec![
                Effect::CloseDropdown,
                Effect::EmitSelect("loop".to_string())
            ]
        );
        // The choice is spent; finishing again only closes.
        assert_eq!(actions.finish(), vec![Effect::CloseDropdown]);
    }

    #[test]
    fn overlay_action_hands_off_immediately_on_a_phone() {
        let mut actions = MoreActions::new();
        assert_eq!(
            actions.choose(&action("share", true), true, true),
            vec![Effect::Handoff("share".to_string())]
        );
        assert!(!actions.sheet_open());
        // Nothing waits, so finishing emits no selection.
        assert_eq!(actions.finish(), vec![Effect::CloseDropdown]);
    }

    #[test]
    fn overlay_action_without_a_sheet_waits_like_any_other() {
        let mut actions = MoreActions::new();
        assert_eq!(actions.choose(&action("share", true), true, false), vec![]);
        assert_eq!(
            actions.finish(),
            vec![
                Effect::CloseDropdown,
                Effect::EmitSelect("share".to_string())
            ]
        );
    }

    #[test]
    fn off_phone_choice_closes_and_emits_at_once() {
        let mut actions = MoreActions::new();
        assert_eq!(
            actions.choose(&action("loop", true), false, true),
            vec![
                Effect::CloseDropdown,
                Effect::EmitSelect("loop".to_string())
            ]
        );
        assert!(actions.sheet_open());
    }

    #[test]
    fn close_depends_on_the_layout() {
        let mut actions = MoreActions::new();
        assert_eq!(actions.close(true), vec![]);
        assert!(!actions.sheet_open());

        let mut actions = MoreActions::new();
        assert_eq!(actions.close(false), vec![Effect::CloseDropdown]);
        assert!(actions.sheet_open());
    }

    #[test]
    fn an_empty_value_still_emits() {
        let mut actions = MoreActions::new();
        actions.choose(&action("", false), true, true);
        assert_eq!(
            actions.finish(),
            vec![Effect::CloseDropdown, Effect::EmitSelect(String::new())]
        );
    }

    #[test]
    fn active_state_drives_pressed_and_check() {
        let mut item = action("loop", false);
        assert_eq!(item.aria_pressed(), None);
        assert!(!item.show_check());
        item.active = Some(false);
        assert_eq!(item.aria_pressed(), Some(false));
        assert!(!item.show_check());
        item.active = Some(true);
        assert_eq!(item.aria_pressed(), Some(true));
        assert!(item.show_check());
        assert!(MoreActions::scroll_clamp_enabled(true));
        assert!(!MoreActions::scroll_clamp_enabled(false));
    }
}
