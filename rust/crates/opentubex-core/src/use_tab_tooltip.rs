//! Port of `src/renderer/components/TabBar/useTabTooltip.js`.
//!
//! Caller boundary: Vue reactivity and provide/inject, the DOM
//! `aria-describedby` attributes, the show/hide timers, capturing tab
//! previews, waiting out the preview-capturing class, and the window
//! blur listener stay with the caller. This module owns the tooltip
//! state machine: which tooltip is active or pending, when showing is
//! immediate or delayed, and the blur generation counter.

/// Delay before a first tooltip appears, in milliseconds. Switching
/// straight from one tab to another shows immediately instead.
pub const SHOW_DELAY_MS: u32 = 80;
/// Delay bridging the small gaps between tabs before hiding, so the
/// entry fade does not replay when the pointer crosses back.
pub const HIDE_DELAY_MS: u32 = 120;
/// Previews captured for a group tooltip; a single tab captures one.
pub const GROUP_PREVIEW_LIMIT: usize = 6;

/// A tooltip asking to show. `element` identifies its anchor element
/// for the `aria-describedby` bookkeeping; the caller maps it back to
/// the DOM node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tooltip<'a> {
    pub id: &'a str,
    pub element: Option<&'a str>,
    pub show_preview: bool,
    pub is_group: bool,
    pub tab_count: usize,
}

/// The `aria-describedby` changes of activating a tooltip: remove the
/// attribute from `clear_element`, set it to the tooltip ID on
/// `set_element`. Either is `None` when the source skips it (no
/// element, or the same element stays described).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AriaChange<'a> {
    pub clear_element: Option<&'a str>,
    pub set_element: Option<&'a str>,
}

/// What `show` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowOutcome<'a> {
    /// Another tooltip was active: this one replaces it at once.
    Immediate(AriaChange<'a>),
    /// No tooltip was active: the caller starts the show timer for
    /// [`SHOW_DELAY_MS`], then captures previews and activates the
    /// pending tooltip if it is still pending.
    Delayed,
}

/// What `leave` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveOutcome {
    /// The tooltip was only pending (or unknown): nothing more to do.
    Nothing,
    /// The active tooltip: the caller starts the hide timer for
    /// [`HIDE_DELAY_MS`], then calls [`TabTooltip::hide`] with the ID.
    ScheduleHide,
}

/// How many tab previews to capture before showing: none without
/// `showPreview`, up to [`GROUP_PREVIEW_LIMIT`] for a group, else one,
/// never more than the tabs there are.
pub fn preview_capture_count(tooltip: &Tooltip) -> usize {
    if !tooltip.show_preview {
        return 0;
    }
    let limit = if tooltip.is_group {
        GROUP_PREVIEW_LIMIT
    } else {
        1
    };
    tooltip.tab_count.min(limit)
}

/// The provider's state. Timers themselves belong to the caller; this
/// tracks what they would act on.
#[derive(Debug, Default)]
pub struct TabTooltip<'a> {
    active: Option<Tooltip<'a>>,
    pending: Option<Tooltip<'a>>,
    blur_generation: u64,
}

impl<'a> TabTooltip<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_id(&self) -> Option<&'a str> {
        self.active.map(|tooltip| tooltip.id)
    }

    pub fn pending_id(&self) -> Option<&'a str> {
        self.pending.map(|tooltip| tooltip.id)
    }

    /// Monotonic counter bumped on every window blur, so one shared
    /// blur listener can suppress tooltips without one per tab.
    pub fn blur_generation(&self) -> u64 {
        self.blur_generation
    }

    fn set_active(&mut self, next: Option<Tooltip<'a>>) -> AriaChange<'a> {
        let previous = self.active;
        let change = AriaChange {
            clear_element: match (previous, next) {
                (Some(previous), next)
                    if previous.element.is_some()
                        && previous.element != next.and_then(|tooltip| tooltip.element) =>
                {
                    previous.element
                }
                _ => None,
            },
            set_element: next.and_then(|tooltip| tooltip.element),
        };
        self.active = next;
        change
    }

    /// `show`: clears any pending tooltip and timers, then replaces
    /// the active tooltip immediately or becomes pending behind the
    /// show delay.
    pub fn show(&mut self, tooltip: Tooltip<'a>) -> ShowOutcome<'a> {
        self.pending = None;
        if self.active.is_some() {
            ShowOutcome::Immediate(self.set_active(Some(tooltip)))
        } else {
            self.pending = Some(tooltip);
            ShowOutcome::Delayed
        }
    }

    /// Whether `id` is still the pending tooltip. The caller checks
    /// this after each await of the delayed show (preview capture,
    /// the capturing-class wait) and abandons the show when false.
    pub fn is_pending(&self, id: &str) -> bool {
        self.pending.is_some_and(|tooltip| tooltip.id == id)
    }

    /// The delayed show finished: activate the pending tooltip if it
    /// is still `id`, clearing the pending slot either way it matched.
    /// Returns the aria change, or `None` when superseded.
    pub fn activate_pending(&mut self, id: &str) -> Option<AriaChange<'a>> {
        let tooltip = self.pending.filter(|tooltip| tooltip.id == id)?;
        self.pending = None;
        Some(self.set_active(Some(tooltip)))
    }

    /// `dismiss`: clear timers and pending, deactivate. Returns the
    /// aria change for the caller to apply.
    pub fn dismiss(&mut self) -> AriaChange<'a> {
        self.pending = None;
        self.set_active(None)
    }

    /// Window blur: bump the generation and dismiss.
    pub fn handle_window_blur(&mut self) -> AriaChange<'a> {
        self.blur_generation += 1;
        self.dismiss()
    }

    /// `hide(id)`: dismiss only when that tooltip is active or
    /// pending. Returns the aria change when it dismissed.
    pub fn hide(&mut self, id: &str) -> Option<AriaChange<'a>> {
        if self.active_id() == Some(id) || self.is_pending(id) {
            Some(self.dismiss())
        } else {
            None
        }
    }

    /// `leave(id)`: a pending tooltip is dropped at once; the active
    /// one hides after the bridging delay.
    pub fn leave(&mut self, id: &str) -> LeaveOutcome {
        if self.is_pending(id) {
            self.pending = None;
        }
        if self.active_id() != Some(id) {
            return LeaveOutcome::Nothing;
        }
        LeaveOutcome::ScheduleHide
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tooltip(id: &'static str) -> Tooltip<'static> {
        Tooltip {
            id,
            element: Some(id),
            show_preview: true,
            is_group: false,
            tab_count: 1,
        }
    }

    #[test]
    fn first_show_is_delayed_and_switching_is_immediate() {
        let mut state = TabTooltip::new();
        assert_eq!(state.show(tooltip("a")), ShowOutcome::Delayed);
        assert_eq!(state.pending_id(), Some("a"));
        assert!(state.is_pending("a"));
        let change = state.activate_pending("a").expect("pending activates");
        assert_eq!(
            change,
            AriaChange {
                clear_element: None,
                set_element: Some("a")
            }
        );
        assert_eq!(state.pending_id(), None);

        // Switching tabs replaces at once and moves aria-describedby.
        assert_eq!(
            state.show(tooltip("b")),
            ShowOutcome::Immediate(AriaChange {
                clear_element: Some("a"),
                set_element: Some("b")
            })
        );
        assert_eq!(state.active_id(), Some("b"));
    }

    #[test]
    fn a_superseded_pending_show_never_activates() {
        let mut state = TabTooltip::new();
        state.show(tooltip("a"));
        state.show(tooltip("b"));
        assert!(!state.is_pending("a"));
        assert_eq!(state.activate_pending("a"), None);
        assert_eq!(state.active_id(), None);
        assert!(state.activate_pending("b").is_some());
    }

    #[test]
    fn same_element_keeps_its_aria_attribute() {
        let mut state = TabTooltip::new();
        state.show(tooltip("a"));
        state.activate_pending("a");
        let mut next = tooltip("b");
        next.element = Some("a");
        assert_eq!(
            state.show(next),
            ShowOutcome::Immediate(AriaChange {
                clear_element: None,
                set_element: Some("a")
            })
        );
        // Dismissing clears the element that was described.
        assert_eq!(
            state.dismiss(),
            AriaChange {
                clear_element: Some("a"),
                set_element: None
            }
        );
        assert_eq!(state.dismiss(), AriaChange::default());
    }

    #[test]
    fn hide_and_leave_only_act_on_their_tooltip() {
        let mut state = TabTooltip::new();
        state.show(tooltip("a"));
        assert_eq!(state.leave("other"), LeaveOutcome::Nothing);
        assert_eq!(state.pending_id(), Some("a"));
        // Leaving a pending tooltip drops it without a hide timer.
        assert_eq!(state.leave("a"), LeaveOutcome::Nothing);
        assert_eq!(state.pending_id(), None);

        state.show(tooltip("a"));
        state.activate_pending("a");
        assert_eq!(state.hide("other"), None);
        assert_eq!(state.leave("a"), LeaveOutcome::ScheduleHide);
        assert_eq!(state.active_id(), Some("a"));
        assert!(state.hide("a").is_some());
        assert_eq!(state.active_id(), None);
    }

    #[test]
    fn blur_bumps_the_generation_and_dismisses() {
        let mut state = TabTooltip::new();
        state.show(tooltip("a"));
        state.handle_window_blur();
        assert_eq!(state.blur_generation(), 1);
        assert_eq!(state.pending_id(), None);
        state.handle_window_blur();
        assert_eq!(state.blur_generation(), 2);
    }

    #[test]
    fn preview_captures_are_capped_by_kind() {
        let mut tip = tooltip("a");
        tip.tab_count = 9;
        assert_eq!(preview_capture_count(&tip), 1);
        tip.is_group = true;
        assert_eq!(preview_capture_count(&tip), GROUP_PREVIEW_LIMIT);
        tip.tab_count = 3;
        assert_eq!(preview_capture_count(&tip), 3);
        tip.show_preview = false;
        assert_eq!(preview_capture_count(&tip), 0);
    }
}
