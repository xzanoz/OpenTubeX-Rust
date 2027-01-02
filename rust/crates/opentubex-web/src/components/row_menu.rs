//! Lusi wiring, reconciled to core: one edge menu button for
//! queue/playlist rows, drag edge auto-scroll, and new-tab search
//! focus. Core decisions stay the source of truth
//! (`playlist_menu_decision`, `queue_menu_decision`,
//! `edge_auto_scroll`, `grid_reorder`, `new_tab_search_focus`);
//! this module only translates DOM events and renders.
//!
//! Mount points for the coordinator (files outside this territory):
//! - `EdgeMenuButton`: one per watch queue row (screens/misc.rs
//!   watch-queue) and per watch playlist row, shown only when the
//!   core decision's `show_edge_menu_button` holds, items led by
//!   the row actions when `row_actions_first` holds. The card's
//!   own menu button must stay hidden on those rows
//!   (`show_card_menu_button` false), so two buttons never sit
//!   side by side. Only one menu open at a time is the caller's
//!   `open` signal: pass the same signal to every row.
//! - `DragScroll`: the list owner attaches pointer handlers on
//!   its rows, calls `pointer_move` with the scroller's effective
//!   rect (container minus pinned bars, core `pinned_bars_edge`),
//!   and runs one `requestAnimationFrame` loop calling `frame`
//!   while it returns true. Commit reorder only on `pointer_up`
//!   returning `Some(target)`; cancel/Escape returns the item to
//!   its origin with no partial commit.
//! - `NewTabSearchFocus`: app.rs `top_header` search input needs
//!   an id; call `presented` after a tab renders with that id.
//!   Phone layout, Vim navigation and an open Settings window
//!   drop the marker in core, so no virtual keyboard pops up.

use leptos::prelude::*;
use opentubex_core::edge_auto_scroll::{edge_scroll_speed, EdgeAutoScroll, AUTO_SCROLL_EDGE};
use opentubex_core::grid_reorder::{pre_drag_move, PreDragMove, DRAG_THRESHOLD, TOUCH_SLOP};
use opentubex_core::new_tab_search_focus::{
    new_tab_focus_decision, NewTabFocusDecision, SearchSuggestionsGate,
};

/// One edge menu item: label already localized by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeMenuItem {
    pub label: String,
    pub enabled: bool,
}

/// The single edge menu button of a queue/playlist row. Always
/// visible (not hover-only), 44px target, `aria-haspopup="menu"`;
/// the menu is `role="menu"` with `role="menuitem"` buttons, the
/// shape controller.rs already navigates. Escape closes and
/// returns focus to the trigger; activating an item closes first,
/// then runs the caller's action by index.
#[component]
pub fn EdgeMenuButton(
    /// Accessible name, e.g. "More options" plus the row title.
    label: String,
    items: Vec<EdgeMenuItem>,
    /// Shared across rows so only one menu opens at a time.
    open: RwSignal<bool>,
    on_select: Callback<usize>,
) -> impl IntoView {
    let trigger = NodeRef::<leptos::html::Button>::new();
    let close_and_refocus = move || {
        open.set(false);
        #[cfg(target_arch = "wasm32")]
        if let Some(button) = trigger.get_untracked() {
            let _ = button.focus();
        }
    };
    view! {
        <div class="edge-menu">
            <button
                type="button"
                class="edge-menu-button"
                node_ref=trigger
                aria-haspopup="menu"
                aria-expanded=move || open.get().to_string()
                aria-label=label
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <svg aria-hidden="true" focusable="false" width="18" height="18" viewBox="0 0 18 18">
                    <circle cx="9" cy="3" r="1.8" fill="currentColor" />
                    <circle cx="9" cy="9" r="1.8" fill="currentColor" />
                    <circle cx="9" cy="15" r="1.8" fill="currentColor" />
                </svg>
            </button>
            {move || {
                open.get()
                    .then(|| {
                        let items = items.clone();
                        view! {
                            <div
                                class="edge-menu-list"
                                role="menu"
                                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                    if event.key() == "Escape" {
                                        event.prevent_default();
                                        close_and_refocus();
                                    }
                                }
                            >
                                {items
                                    .into_iter()
                                    .enumerate()
                                    .map(|(index, item)| {
                                        view! {
                                            <button
                                                type="button"
                                                role="menuitem"
                                                class="edge-menu-item"
                                                disabled=!item.enabled
                                                autofocus=index == 0
                                                on:click=move |_| {
                                                    open.set(false);
                                                    on_select.run(index);
                                                }
                                            >
                                                {item.label}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                    })
            }}
        </div>
    }
}

/// Drag reorder edge auto-scroll state for one list. Pointer
/// capture and the animation frame stay with the list owner;
/// thresholds, edge speed and hold boost are core's.
#[derive(Debug)]
pub struct DragScroll {
    scroll: EdgeAutoScroll,
    origin: Option<usize>,
    start_y: f64,
    active: bool,
    speed: f64,
}

impl Default for DragScroll {
    fn default() -> Self {
        Self::new()
    }
}

impl DragScroll {
    pub fn new() -> Self {
        Self {
            // Grid reorder values: 0.9 px/ms at full tilt, hold
            // boost up to 4x (core grid_reorder constants).
            scroll: EdgeAutoScroll::with_hold_boost(
                opentubex_core::grid_reorder::SCROLL_SPEED,
                opentubex_core::grid_reorder::SCROLL_HOLD_BOOST,
                32.0,
                false,
            ),
            origin: None,
            start_y: 0.0,
            active: false,
            speed: 0.0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn origin(&self) -> Option<usize> {
        self.origin
    }

    /// Press on a row: remember origin, wait for the threshold.
    pub fn pointer_down(&mut self, index: usize, y: f64) {
        self.origin = Some(index);
        self.start_y = y;
        self.active = false;
        self.speed = 0.0;
    }

    /// Touch hold elapsed (owner's long-press timer): begin.
    /// Touch moves past the slop before this scroll instead and
    /// cancel, per core `pre_drag_move`.
    pub fn begin(&mut self) {
        if self.origin.is_some() {
            self.active = true;
        }
    }

    /// Move: below the core threshold nothing happens (a click
    /// stays a click, so drag never triggers the menu). Once
    /// active, speed comes from the pointer's depth in the
    /// effective edge zone (`start`/`end` already corrected for
    /// pinned bars by the caller). Returns whether the caller
    /// should schedule an animation frame.
    pub fn pointer_move(
        &mut self,
        y: f64,
        touch: bool,
        buttons: i32,
        start: f64,
        end: f64,
        now_ms: f64,
    ) -> bool {
        if self.origin.is_none() {
            return false;
        }
        if !self.active {
            let distance = (y - self.start_y).abs();
            let threshold = if touch { TOUCH_SLOP } else { DRAG_THRESHOLD };
            if distance < threshold {
                return false;
            }
            match pre_drag_move(touch, buttons, distance) {
                PreDragMove::Begin => self.active = true,
                PreDragMove::Cancel => {
                    self.cancel();
                    return false;
                }
                PreDragMove::Wait => return false,
            }
        }
        self.speed = edge_scroll_speed(y, start, end, AUTO_SCROLL_EDGE);
        self.speed != 0.0 && self.scroll.start(now_ms)
    }

    /// One animation frame: scrolls by the boosted distance and
    /// returns whether to schedule the next frame. Leaving the
    /// zone or reversing resets the hold boost in core.
    pub fn frame(&mut self, now_ms: f64, scroll_by: impl FnOnce(f64)) -> bool {
        if !self.active {
            return false;
        }
        self.scroll.step(now_ms, self.speed, scroll_by)
    }

    /// Release: commit only an active drag, to `target`.
    pub fn pointer_up(&mut self, target: usize) -> Option<usize> {
        let commit = (self.active && self.origin.is_some()).then_some(target);
        self.cancel();
        commit
    }

    /// Escape / pointercancel / release outside: no commit, the
    /// item returns to its origin, boost stops.
    pub fn cancel(&mut self) {
        self.origin = None;
        self.active = false;
        self.speed = 0.0;
        self.scroll.stop();
    }
}

/// New-tab search focus: one pending marker, consumed by core's
/// decision when the tab is presented. The suggestions gate keeps
/// suggestions closed until typing, click or arrow keys.
#[derive(Debug, Default)]
pub struct NewTabSearchFocus {
    pending_tab: Option<u64>,
    pub gate: SearchSuggestionsGate,
}

impl NewTabSearchFocus {
    /// A blank tab opened: mark it pending once.
    pub fn mark_new_tab(&mut self, tab: u64) {
        self.pending_tab = Some(tab);
    }

    /// The presented tab changed: core decides, and on
    /// `FocusWithoutOptions` the caller focuses the search input
    /// (by id, wasm only) without opening suggestions. A
    /// background tab keeps the marker; phone/Vim/Settings drop it.
    pub fn presented(
        &mut self,
        presented_tab: Option<u64>,
        phone_layout: bool,
        vim_navigation: bool,
        settings_window_open: bool,
        settings_window_minimized: bool,
    ) -> NewTabFocusDecision {
        let decision = new_tab_focus_decision(
            self.pending_tab.as_ref(),
            presented_tab.as_ref(),
            phone_layout,
            vim_navigation,
            settings_window_open,
            settings_window_minimized,
        );
        if decision != NewTabFocusDecision::KeepPending {
            self.pending_tab = None;
        }
        decision
    }

    /// Focus the header search input by id, once, no retry.
    /// Returns whether focus was requested; the gate records the
    /// without-options state either way it was decided.
    pub fn focus_input(&mut self, input_id: &str, already_focused: bool) -> bool {
        if !self.gate.focus_without_options(already_focused) {
            return false;
        }
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(element) = leptos::web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id(input_id))
            {
                if let Ok(html) = element.dyn_into::<leptos::web_sys::HtmlElement>() {
                    let _ = html.focus();
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = input_id;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_below_threshold_is_a_click_not_a_drag() {
        let mut drag = DragScroll::new();
        drag.pointer_down(2, 100.0);
        assert!(!drag.pointer_move(102.0, false, 1, 0.0, 600.0, 0.0));
        assert!(!drag.is_active());
        assert_eq!(drag.pointer_up(5), None);
    }

    #[test]
    fn edge_hold_scrolls_and_cancel_commits_nothing() {
        let mut drag = DragScroll::new();
        drag.pointer_down(0, 300.0);
        // Deep in the bottom edge zone: schedule frames.
        assert!(drag.pointer_move(595.0, false, 1, 0.0, 600.0, 0.0));
        assert!(drag.is_active());
        let mut scrolled = 0.0;
        assert!(drag.frame(16.0, |d| scrolled = d));
        assert!(scrolled > 0.0);
        drag.cancel();
        assert!(!drag.is_active());
        assert_eq!(drag.pointer_up(3), None);
    }

    #[test]
    fn active_drag_commits_target_on_release() {
        let mut drag = DragScroll::new();
        drag.pointer_down(1, 300.0);
        drag.pointer_move(340.0, false, 1, 0.0, 600.0, 0.0);
        assert_eq!(drag.pointer_up(4), Some(4));
    }

    #[test]
    fn new_tab_focus_marker_consumed_once() {
        let mut focus = NewTabSearchFocus::default();
        focus.mark_new_tab(7);
        // Background tab: marker kept.
        assert_eq!(
            focus.presented(Some(3), false, false, false, false),
            NewTabFocusDecision::KeepPending
        );
        // Presented on desktop: focus, marker gone.
        assert_eq!(
            focus.presented(Some(7), false, false, false, false),
            NewTabFocusDecision::FocusWithoutOptions
        );
        assert_eq!(
            focus.presented(Some(7), false, false, false, false),
            NewTabFocusDecision::KeepPending
        );
        // Phone drops it instead of popping the keyboard.
        focus.mark_new_tab(8);
        assert_eq!(
            focus.presented(Some(8), true, false, false, false),
            NewTabFocusDecision::DropPending
        );
    }
}
