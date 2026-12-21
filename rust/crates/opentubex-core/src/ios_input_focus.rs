//! iOS input focus, ported from the `handleOutsideTouch` logic in
//! `src/renderer/components/FtInput/FtInput.vue`.
//!
//! iOS can retain focus after dismissing the keyboard, then consume player
//! taps to reopen it, so an outside touch clears focus before the tap
//! reaches the player. The caller owns the DOM: it reports whether the
//! input is the active element and whether the touch landed inside the
//! component, and blurs the real input when this returns `true`.
//!
//! The pointer listener lives for the component's lifetime instead of
//! relying on focus/blur pairs, because scrollbar setup restores focus
//! while suppressing focus events.

/// The suggestion-list and listener state of one input.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct IosInputFocus {
    pub show_options: bool,
    pub is_pointer_in_list: bool,
    listener_registered: bool,
}

impl IosInputFocus {
    pub fn new() -> Self {
        Self::default()
    }

    /// The `onMounted` hook: only iOS registers the outside-touch listener.
    pub fn mounted(&mut self, is_ios: bool) {
        if is_ios {
            self.listener_registered = true;
        }
    }

    /// The `onBeforeUnmount` hook: an unmounted input removes its listener.
    pub fn before_unmount(&mut self, is_ios: bool) {
        if is_ios {
            self.listener_registered = false;
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listener_registered
    }

    /// Focusing the field opens the suggestions.
    pub fn handle_focus(&mut self) {
        self.show_options = true;
    }

    /// Blur only emits in JavaScript; it does not hide the suggestions or
    /// unregister anything, so a focus restored without focus events is
    /// still caught by the next outside touch.
    pub fn handle_input_blur(&mut self) {}

    /// `handleOutsideTouch`: returns whether the caller must blur the
    /// input. Only a touch, on the focused input, landing outside the
    /// component dismisses it; a suggestion tap retains focus until
    /// selection and a mouse keeps normal focus behavior.
    pub fn handle_outside_touch(
        &mut self,
        pointer_type: &str,
        input_is_active_element: bool,
        target_inside_component: bool,
    ) -> bool {
        if pointer_type != "touch" || !input_is_active_element || target_inside_component {
            return false;
        }
        self.is_pointer_in_list = false;
        self.show_options = false;
        true
    }

    /// A document `pointerdown` as delivered to the registered listener:
    /// nothing happens once the listener is removed.
    pub fn dispatch_pointer_down(
        &mut self,
        pointer_type: &str,
        input_is_active_element: bool,
        target_inside_component: bool,
    ) -> bool {
        self.listener_registered
            && self.handle_outside_touch(
                pointer_type,
                input_is_active_element,
                target_inside_component,
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_touch_dismisses_only_a_focused_input_touched_outside() {
        // (name, pointer type, inside, focused, dismissed)
        for (pointer_type, inside, focused, dismissed) in [
            // Player tap clears focus even with stale list hover.
            ("touch", false, true, true),
            // Suggestion tap retains focus until selection.
            ("touch", true, true, false),
            // Mouse retains normal focus behavior.
            ("mouse", false, true, false),
            // Unfocused fields do not steal focus.
            ("touch", false, false, false),
        ] {
            let mut input = IosInputFocus {
                show_options: true,
                is_pointer_in_list: true,
                ..Default::default()
            };
            assert_eq!(
                input.handle_outside_touch(pointer_type, focused, inside),
                dismissed
            );
            assert_eq!(input.show_options, !dismissed);
            if dismissed {
                assert!(!input.is_pointer_in_list);
            }
        }
    }

    #[test]
    fn outside_touch_survives_scrollbar_focus_restoration_without_focus_events() {
        let mut input = IosInputFocus::new();
        input.mounted(true);
        assert!(input.is_listening());

        input.handle_focus();
        // OverlayScrollbars can restore the active element while
        // suppressing focus events, after a blur.
        input.handle_input_blur();
        let mut blurred = 0;
        if input.dispatch_pointer_down("touch", true, false) {
            blurred += 1;
        }
        assert_eq!(blurred, 1);

        input.before_unmount(true);
        assert!(!input.is_listening());
        if input.dispatch_pointer_down("touch", true, false) {
            blurred += 1;
        }
        assert_eq!(blurred, 1, "unmounted inputs must remove their listener");
    }

    #[test]
    fn only_ios_registers_the_listener() {
        let mut input = IosInputFocus::new();
        input.mounted(false);
        assert!(!input.is_listening());
        assert!(!input.dispatch_pointer_down("touch", true, false));
    }
}
