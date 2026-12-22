//! Port of `src/renderer/components/FtToast/FtToastItem.vue`.
//!
//! Caller boundary: rendering, the Vuex store getters, vue-sonner's
//! dismiss handling and pause clock, DOM listeners on the toast row, and
//! running the toast's action/button callbacks stay with the caller. This
//! module keeps the pure decisions: template classes, the timeout
//! indicator's geometry, and what close/action/pointer/keyboard events do.
//! There is no JS unit test for this component; the tests below follow the
//! source branches.

/// Distance in px the pointer may travel before a click counts as the tail
/// end of a swipe.
pub const CLICK_SLOP: f64 = 5.0;

/// The toast fields the template and handlers read. `duration` is
/// milliseconds; non-finite means the toast stays until dismissed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToastItem {
    pub has_image: bool,
    pub avatar: bool,
    pub has_icon: bool,
    pub has_action: bool,
    pub duration: f64,
    pub dismissible: bool,
    /// `dismissOnAction !== false`: `None` (absent) still dismisses.
    pub dismiss_on_action: Option<bool>,
    pub button_count: usize,
    pub vertical_buttons: bool,
}

/// Template classes and attributes for the toast element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastView {
    pub has_image_class: bool,
    pub actionable_class: bool,
    pub indefinite_class: bool,
    /// `tabindex="0"` only when the toast has an action.
    pub focusable: bool,
    /// The image renders when present; the icon only without an image.
    pub show_image: bool,
    pub show_icon: bool,
    /// An avatar image falls back to the toast icon; a plain image doesn't.
    pub image_fallback_is_icon: bool,
    pub show_buttons: bool,
    pub vertical_buttons_class: bool,
}

pub fn toast_view(toast: &ToastItem) -> ToastView {
    ToastView {
        has_image_class: toast.has_image && !toast.avatar,
        actionable_class: toast.has_action,
        indefinite_class: !toast.duration.is_finite(),
        focusable: toast.has_action,
        show_image: toast.has_image,
        show_icon: !toast.has_image && toast.has_icon,
        image_fallback_is_icon: toast.avatar,
        show_buttons: toast.button_count > 0,
        vertical_buttons_class: toast.vertical_buttons,
    }
}

/// `showTimeoutIndicator`: the setting is on and the duration is finite.
pub fn show_timeout_indicator(setting_enabled: bool, duration: f64) -> bool {
    setting_enabled && duration.is_finite()
}

/// Corner radius of the timeout line, matching `--shape-corner-large`
/// scaled by the UI roundness percentage.
pub fn toast_progress_radius(ui_roundness: f64) -> f64 {
    16.0 * ui_roundness / 100.0
}

/// Line width of the timeout line, clamped to 2..=4 px.
pub fn toast_progress_line_width(ui_roundness: f64) -> f64 {
    (2.0 * ui_roundness / 100.0).clamp(2.0, 4.0)
}

/// What `close()` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseOutcome {
    /// Not dismissible: the caller calls the toast's own `dismiss()`.
    CallToastDismiss,
    /// Emit `closeToast` for vue-sonner.
    EmitCloseToast,
}

pub fn close_outcome(dismissible: bool) -> CloseOutcome {
    if dismissible {
        CloseOutcome::EmitCloseToast
    } else {
        CloseOutcome::CallToastDismiss
    }
}

/// Row keydown: Escape on a dismissible toast prevents default and closes;
/// anything else is left alone. Bound on the row so a key press reaches
/// every toast, including one that already ran an action.
pub fn row_keydown_closes(key: &str, dismissible: bool) -> bool {
    key == "Escape" && dismissible
}

/// What `performAction()` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionOutcome {
    pub run_action: bool,
    pub close: bool,
}

pub fn perform_action(toast: &ToastItem) -> ActionOutcome {
    if !toast.has_action {
        return ActionOutcome {
            run_action: false,
            close: false,
        };
    }
    ActionOutcome {
        run_action: true,
        close: toast.dismiss_on_action != Some(false),
    }
}

/// `performButtonAction`: run the button's action if it has one, then
/// always close.
pub fn perform_button_action(has_button_action: bool) -> ActionOutcome {
    ActionOutcome {
        run_action: has_button_action,
        close: true,
    }
}

/// Pointer tracking for swipe-vs-click: `pointer_down_x` is `None` when no
/// press is in flight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerTracker {
    pub down_x: Option<f64>,
    pub moved: bool,
}

impl PointerTracker {
    pub fn on_pointer_down(&mut self, client_x: f64) {
        self.down_x = Some(client_x);
        self.moved = false;
    }

    pub fn on_pointer_up(&mut self, client_x: f64) {
        self.moved = self
            .down_x
            .is_some_and(|down_x| (client_x - down_x).abs() > CLICK_SLOP);
        self.down_x = None;
    }

    /// `onClick`: a click after a drag is the tail end of a swipe and is
    /// swallowed once; otherwise the toast action runs. Returns whether
    /// to perform the action.
    pub fn on_click(&mut self) -> bool {
        if self.moved {
            self.moved = false;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast() -> ToastItem {
        ToastItem {
            has_image: false,
            avatar: false,
            has_icon: false,
            has_action: false,
            duration: 4000.0,
            dismissible: true,
            dismiss_on_action: None,
            button_count: 0,
            vertical_buttons: false,
        }
    }

    #[test]
    fn plain_toast_view() {
        let view = toast_view(&toast());
        assert!(!view.has_image_class);
        assert!(!view.actionable_class);
        assert!(!view.indefinite_class);
        assert!(!view.focusable);
        assert!(!view.show_image);
        assert!(!view.show_icon);
        assert!(!view.show_buttons);
    }

    #[test]
    fn image_avatar_and_icon_branches() {
        let mut item = toast();
        item.has_image = true;
        item.has_icon = true;
        let view = toast_view(&item);
        assert!(view.has_image_class);
        assert!(view.show_image);
        assert!(!view.show_icon);
        assert!(!view.image_fallback_is_icon);

        item.avatar = true;
        let view = toast_view(&item);
        assert!(!view.has_image_class);
        assert!(view.image_fallback_is_icon);

        item.has_image = false;
        let view = toast_view(&item);
        assert!(view.show_icon);
    }

    #[test]
    fn action_makes_toast_actionable_and_focusable() {
        let mut item = toast();
        item.has_action = true;
        let view = toast_view(&item);
        assert!(view.actionable_class);
        assert!(view.focusable);
    }

    #[test]
    fn indefinite_duration_and_buttons() {
        let mut item = toast();
        item.duration = f64::INFINITY;
        item.button_count = 2;
        item.vertical_buttons = true;
        let view = toast_view(&item);
        assert!(view.indefinite_class);
        assert!(view.show_buttons);
        assert!(view.vertical_buttons_class);
    }

    #[test]
    fn timeout_indicator_needs_setting_and_finite_duration() {
        assert!(show_timeout_indicator(true, 4000.0));
        assert!(!show_timeout_indicator(false, 4000.0));
        assert!(!show_timeout_indicator(true, f64::INFINITY));
        assert!(!show_timeout_indicator(true, f64::NAN));
    }

    #[test]
    fn progress_geometry_scales_with_roundness() {
        assert_eq!(toast_progress_radius(100.0), 16.0);
        assert_eq!(toast_progress_radius(50.0), 8.0);
        assert_eq!(toast_progress_radius(0.0), 0.0);
        assert_eq!(toast_progress_line_width(100.0), 2.0);
        assert_eq!(toast_progress_line_width(150.0), 3.0);
        assert_eq!(toast_progress_line_width(300.0), 4.0);
        assert_eq!(toast_progress_line_width(0.0), 2.0);
    }

    #[test]
    fn close_branches_on_dismissible() {
        assert_eq!(close_outcome(true), CloseOutcome::EmitCloseToast);
        assert_eq!(close_outcome(false), CloseOutcome::CallToastDismiss);
    }

    #[test]
    fn escape_closes_only_dismissible_toasts() {
        assert!(row_keydown_closes("Escape", true));
        assert!(!row_keydown_closes("Escape", false));
        assert!(!row_keydown_closes("Enter", true));
    }

    #[test]
    fn action_runs_and_dismisses_unless_opted_out() {
        let mut item = toast();
        assert_eq!(
            perform_action(&item),
            ActionOutcome {
                run_action: false,
                close: false
            }
        );
        item.has_action = true;
        assert_eq!(
            perform_action(&item),
            ActionOutcome {
                run_action: true,
                close: true
            }
        );
        item.dismiss_on_action = Some(true);
        assert!(perform_action(&item).close);
        item.dismiss_on_action = Some(false);
        assert_eq!(
            perform_action(&item),
            ActionOutcome {
                run_action: true,
                close: false
            }
        );
    }

    #[test]
    fn button_action_is_optional_but_close_is_not() {
        assert_eq!(
            perform_button_action(true),
            ActionOutcome {
                run_action: true,
                close: true
            }
        );
        assert_eq!(
            perform_button_action(false),
            ActionOutcome {
                run_action: false,
                close: true
            }
        );
    }

    #[test]
    fn click_after_small_move_runs_action() {
        let mut tracker = PointerTracker::default();
        tracker.on_pointer_down(100.0);
        tracker.on_pointer_up(100.0 + CLICK_SLOP);
        assert!(!tracker.moved);
        assert!(tracker.on_click());
    }

    #[test]
    fn click_after_swipe_is_swallowed_once() {
        let mut tracker = PointerTracker::default();
        tracker.on_pointer_down(100.0);
        tracker.on_pointer_up(100.0 + CLICK_SLOP + 1.0);
        assert!(tracker.moved);
        assert!(!tracker.on_click());
        assert!(tracker.on_click());
    }

    #[test]
    fn pointer_up_without_down_is_not_a_move() {
        let mut tracker = PointerTracker::default();
        tracker.on_pointer_up(500.0);
        assert!(!tracker.moved);
        assert!(tracker.on_click());
        // A fresh press resets a previous move.
        tracker.moved = true;
        tracker.on_pointer_down(0.0);
        assert!(!tracker.moved);
    }
}
