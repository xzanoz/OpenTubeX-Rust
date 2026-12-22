//! Port of the pure show/hide state machine of
//! `src/renderer/components/TabBar/TabTooltip.vue`. There is no
//! JavaScript unit test for this component; the tests below cover
//! the branches of its handlers and watchers.
//!
//! The caller owns Vue, the DOM, the injected tooltip service, and
//! the tooltip content props: it forwards pointer, focus, and prop
//! changes here and calls the service's `show`, `hide`, and `leave`
//! as returned. The blur generation is the service's counter, read
//! by the caller at each event.

/// What the caller does with the tooltip service after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipAction {
    /// Call `show` with this tooltip's id, element, and props.
    Show,
    /// Call `hide` with this tooltip's id.
    Hide,
    /// Call `leave` with this tooltip's id.
    Leave,
    /// Hide, then show again (the preview was switched on while
    /// this tooltip was the active one).
    HideThenShow,
    /// Do nothing.
    None,
}

/// One tab's tooltip suppression state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabTooltipState {
    suppress_until_pointer_leave: bool,
    last_seen_blur_generation: u64,
}

impl TabTooltipState {
    /// `lastSeenBlurGeneration` starts at the service's current
    /// generation, so only a later blur suppresses the tooltip.
    pub fn new(blur_generation: u64) -> Self {
        Self {
            suppress_until_pointer_leave: false,
            last_seen_blur_generation: blur_generation,
        }
    }

    pub fn suppress_until_pointer_leave(&self) -> bool {
        self.suppress_until_pointer_leave
    }

    /// A blur since the last check suppresses the tooltip until the
    /// pointer leaves and re-enters; the generation is consumed by
    /// the check either way.
    fn is_suppressed(&mut self, blur_generation: u64) -> bool {
        if blur_generation != self.last_seen_blur_generation {
            self.last_seen_blur_generation = blur_generation;
            self.suppress_until_pointer_leave = true;
        }
        self.suppress_until_pointer_leave
    }

    /// `showTooltip`, also the focus-in handler. Disabled tooltips
    /// short-circuit before the suppression check, so a pending
    /// blur generation is not consumed while disabled.
    pub fn show(&mut self, disable_tooltips: bool, blur_generation: u64) -> TooltipAction {
        if disable_tooltips || self.is_suppressed(blur_generation) {
            TooltipAction::None
        } else {
            TooltipAction::Show
        }
    }

    /// Pointer enter clears any suppression, then shows.
    pub fn pointer_enter(&mut self, disable_tooltips: bool, blur_generation: u64) -> TooltipAction {
        self.last_seen_blur_generation = blur_generation;
        self.suppress_until_pointer_leave = false;
        self.show(disable_tooltips, blur_generation)
    }

    /// Pointer leave always leaves; it clears suppression only
    /// while the document has focus.
    pub fn pointer_leave(
        &mut self,
        document_has_focus: bool,
        blur_generation: u64,
    ) -> TooltipAction {
        if document_has_focus {
            self.last_seen_blur_generation = blur_generation;
            self.suppress_until_pointer_leave = false;
        }
        TooltipAction::Leave
    }

    /// Pointer down suppresses the tooltip and hides it, so a click
    /// does not leave it hanging over the tab it activates.
    pub fn pointer_down(&mut self) -> TooltipAction {
        self.suppress_until_pointer_leave = true;
        TooltipAction::Hide
    }

    /// Focus out and unmount both hide.
    pub fn hide(&self) -> TooltipAction {
        TooltipAction::Hide
    }

    /// The `isActive` watcher: becoming the active tab hides.
    pub fn watch_is_active(&self, active: bool) -> TooltipAction {
        if active {
            TooltipAction::Hide
        } else {
            TooltipAction::None
        }
    }

    /// The `disableTooltips` watcher: disabling hides.
    pub fn watch_disable_tooltips(&self, disabled: bool) -> TooltipAction {
        if disabled {
            TooltipAction::Hide
        } else {
            TooltipAction::None
        }
    }

    /// The `tabBarPosition` watcher hides on any change.
    pub fn watch_tab_bar_position(&self) -> TooltipAction {
        TooltipAction::Hide
    }

    /// The `showPreview` watcher: switching the preview on while
    /// this tooltip is active re-shows it with the preview. The
    /// re-show goes through the same disabled and suppression
    /// checks as any show.
    pub fn watch_show_preview(
        &mut self,
        enabled: bool,
        is_active_tooltip: bool,
        disable_tooltips: bool,
        blur_generation: u64,
    ) -> TooltipAction {
        if enabled && is_active_tooltip {
            match self.show(disable_tooltips, blur_generation) {
                TooltipAction::Show => TooltipAction::HideThenShow,
                _ => TooltipAction::Hide,
            }
        } else {
            TooltipAction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_when_enabled_and_not_suppressed() {
        let mut state = TabTooltipState::new(3);
        assert_eq!(state.show(false, 3), TooltipAction::Show);
        assert!(!state.suppress_until_pointer_leave());
    }

    #[test]
    fn disabled_tooltips_never_show_and_keep_the_blur_pending() {
        let mut state = TabTooltipState::new(3);
        assert_eq!(state.show(true, 4), TooltipAction::None);
        // The blur generation was not consumed while disabled, so
        // the first enabled show is suppressed by it.
        assert_eq!(state.show(false, 4), TooltipAction::None);
        assert!(state.suppress_until_pointer_leave());
    }

    #[test]
    fn a_blur_suppresses_until_the_pointer_reenters() {
        let mut state = TabTooltipState::new(3);
        assert_eq!(state.show(false, 4), TooltipAction::None);
        // The generation is consumed, but suppression sticks.
        assert_eq!(state.show(false, 4), TooltipAction::None);
        assert_eq!(state.pointer_enter(false, 4), TooltipAction::Show);
        assert!(!state.suppress_until_pointer_leave());
    }

    #[test]
    fn any_generation_change_suppresses_even_backwards() {
        let mut state = TabTooltipState::new(10);
        assert_eq!(state.show(false, 9), TooltipAction::None);
    }

    #[test]
    fn pointer_leave_clears_suppression_only_with_document_focus() {
        let mut state = TabTooltipState::new(0);
        state.pointer_down();
        assert_eq!(state.pointer_leave(false, 0), TooltipAction::Leave);
        assert!(state.suppress_until_pointer_leave());
        assert_eq!(state.show(false, 0), TooltipAction::None);

        assert_eq!(state.pointer_leave(true, 0), TooltipAction::Leave);
        assert!(!state.suppress_until_pointer_leave());
        assert_eq!(state.show(false, 0), TooltipAction::Show);
    }

    #[test]
    fn pointer_leave_with_focus_consumes_a_pending_blur() {
        let mut state = TabTooltipState::new(1);
        assert_eq!(state.pointer_leave(true, 2), TooltipAction::Leave);
        assert_eq!(state.show(false, 2), TooltipAction::Show);
    }

    #[test]
    fn pointer_down_suppresses_and_hides() {
        let mut state = TabTooltipState::new(0);
        assert_eq!(state.pointer_down(), TooltipAction::Hide);
        assert_eq!(state.show(false, 0), TooltipAction::None);
        // Re-entering with the pointer is the way back.
        assert_eq!(state.pointer_enter(false, 0), TooltipAction::Show);
    }

    #[test]
    fn pointer_enter_still_respects_disabled_tooltips() {
        let mut state = TabTooltipState::new(0);
        state.pointer_down();
        assert_eq!(state.pointer_enter(true, 0), TooltipAction::None);
        assert!(!state.suppress_until_pointer_leave());
    }

    #[test]
    fn watchers_hide_on_their_changes() {
        let state = TabTooltipState::new(0);
        assert_eq!(state.hide(), TooltipAction::Hide);
        assert_eq!(state.watch_is_active(true), TooltipAction::Hide);
        assert_eq!(state.watch_is_active(false), TooltipAction::None);
        assert_eq!(state.watch_disable_tooltips(true), TooltipAction::Hide);
        assert_eq!(state.watch_disable_tooltips(false), TooltipAction::None);
        assert_eq!(state.watch_tab_bar_position(), TooltipAction::Hide);
    }

    #[test]
    fn enabling_the_preview_reshows_the_active_tooltip() {
        let mut state = TabTooltipState::new(0);
        assert_eq!(
            state.watch_show_preview(true, true, false, 0),
            TooltipAction::HideThenShow
        );
        assert_eq!(
            state.watch_show_preview(true, false, false, 0),
            TooltipAction::None
        );
        assert_eq!(
            state.watch_show_preview(false, true, false, 0),
            TooltipAction::None
        );
    }

    #[test]
    fn preview_reshow_still_checks_disabled_and_suppression() {
        let mut state = TabTooltipState::new(0);
        assert_eq!(
            state.watch_show_preview(true, true, true, 0),
            TooltipAction::Hide
        );
        state.pointer_down();
        assert_eq!(
            state.watch_show_preview(true, true, false, 0),
            TooltipAction::Hide
        );
    }
}
