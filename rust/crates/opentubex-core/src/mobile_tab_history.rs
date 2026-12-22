//! Port of the tab-history decisions in
//! `src/renderer/components/TabBar/CapacitorPhoneTabSwitcher.vue` (the
//! `show-history` binding, `selectView`, `focusActiveTab`, `openTabHistory`,
//! `headerTitle`, `tabHistoryEntries`, the Escape branch of
//! `handleDialogKeydown`) and the history menu item in
//! `src/renderer/components/TabBar/CapacitorTabActionsMenu.vue`. Tests
//! mirror `tests/unit/mobile-tab-history.test.mjs`.
//!
//! Caller boundary: Vue rendering, the DOM dialog, overlay scrollbars,
//! focus calls and i18n stay with the caller. This module decides whether
//! the history action shows, which scroll offset to restore and which
//! element to focus (always without scrolling); the caller performs them.

/// A view of the phone tab switcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabSwitcherView {
    Open,
    Synced,
    History,
    Closed,
}

impl TabSwitcherView {
    fn index(self) -> usize {
        match self {
            Self::Open => 0,
            Self::Synced => 1,
            Self::History => 2,
            Self::Closed => 3,
        }
    }
}

/// Whether the actions menu offers Tab History: only for the presented tab,
/// only outside selection mode, and only when it has somewhere to go back
/// or forward to.
pub fn show_tab_history(
    selecting: bool,
    action_tab_id: Option<&str>,
    presented_tab_id: Option<&str>,
    history_length: usize,
) -> bool {
    !selecting && action_tab_id == presented_tab_id && history_length > 1
}

/// How Tab History presents: cards have no history control and reserve no
/// footer row for it; it lives only as a menu item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabHistoryPresentation {
    pub card_history_control: bool,
    pub card_footer_row: bool,
    pub menu_item: bool,
    /// The menu item is a `menuitem` labelled with this i18n key.
    pub menu_item_label_key: &'static str,
}

pub fn tab_history_presentation(show_history: bool) -> TabHistoryPresentation {
    TabHistoryPresentation {
        card_history_control: false,
        card_footer_row: false,
        menu_item: show_history,
        menu_item_label_key: "Tab Organizer.Tab History",
    }
}

/// What to focus after switching views, always with `preventScroll`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusTarget {
    None,
    /// The active tab's card, or the first search result while a search
    /// hides it (`focusable_tab_id`).
    ActiveTabCard {
        tab_id: String,
    },
    /// A view tab button, by element ID.
    ViewTabButton {
        element_id: &'static str,
    },
}

/// The effects of switching views, for the caller to perform in order.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewSelection {
    pub view: TabSwitcherView,
    pub clear_selection: bool,
    /// Scroll offset to restore on the incoming view's scroller.
    pub restore_scroll_top: Option<f64>,
    pub focus: FocusTarget,
}

/// The switcher's view state: the active view and each view's remembered
/// scroll offset.
#[derive(Debug, Clone, PartialEq)]
pub struct MobileTabHistory {
    pub active_view: TabSwitcherView,
    view_scroll_top: [f64; 4],
    pub show_synced_tabs_view: bool,
    /// The active tab, or the first search result while a search hides it.
    pub focusable_tab_id: Option<String>,
}

impl MobileTabHistory {
    pub fn new(show_synced_tabs_view: bool, focusable_tab_id: Option<String>) -> Self {
        Self {
            active_view: TabSwitcherView::Open,
            view_scroll_top: [0.0; 4],
            show_synced_tabs_view,
            focusable_tab_id,
        }
    }

    pub fn view_scroll_top(&self, view: TabSwitcherView) -> f64 {
        self.view_scroll_top[view.index()]
    }

    pub fn set_view_scroll_top(&mut self, view: TabSwitcherView, scroll_top: f64) {
        self.view_scroll_top[view.index()] = scroll_top;
    }

    /// `selectView`: remember the outgoing view's scroll offset, restore
    /// the incoming one's, and optionally move focus. Returning to the open
    /// tabs from history/closed (or when there is no synced view) focuses
    /// the tab card; other switches focus the view's tab button.
    pub fn select_view(
        &mut self,
        view: TabSwitcherView,
        focus: bool,
        outgoing_scroll_top: Option<f64>,
        incoming_scroller_exists: bool,
    ) -> ViewSelection {
        let previous_view = self.active_view;
        if let Some(scroll_top) = outgoing_scroll_top {
            self.view_scroll_top[previous_view.index()] = scroll_top;
        }
        self.active_view = view;
        let restore_scroll_top =
            incoming_scroller_exists.then(|| self.view_scroll_top[view.index()]);
        let focus = if !focus {
            FocusTarget::None
        } else if view == TabSwitcherView::Open
            && (matches!(
                previous_view,
                TabSwitcherView::History | TabSwitcherView::Closed
            ) || !self.show_synced_tabs_view)
        {
            self.focus_active_tab()
        } else {
            FocusTarget::ViewTabButton {
                element_id: if view == TabSwitcherView::Synced {
                    "capacitor-phone-synced-tabs-tab"
                } else {
                    "capacitor-phone-open-tabs-tab"
                },
            }
        };
        ViewSelection {
            view,
            clear_selection: true,
            restore_scroll_top,
            focus,
        }
    }

    /// Focuses the active tab card without scrolling, when there is one.
    pub fn focus_active_tab(&self) -> FocusTarget {
        match &self.focusable_tab_id {
            Some(tab_id) => FocusTarget::ActiveTabCard {
                tab_id: tab_id.clone(),
            },
            None => FocusTarget::None,
        }
    }

    /// `openTabHistory`: the history view starts at the top, then its
    /// current entry is focused and scrolled into view.
    pub fn open_tab_history(&mut self, outgoing_scroll_top: Option<f64>) -> OpenTabHistory {
        self.view_scroll_top[TabSwitcherView::History.index()] = 0.0;
        let selection =
            self.select_view(TabSwitcherView::History, false, outgoing_scroll_top, true);
        OpenTabHistory {
            selection,
            focus_current_entry_prevent_scroll: true,
            scroll_current_entry_into_view_nearest: true,
        }
    }

    /// The header title's i18n key; the caller translates it, filling
    /// `selected_count` into the selection title.
    pub fn header_title_key(&self, selecting: bool) -> &'static str {
        if selecting {
            "Profile.{number} selected"
        } else if self.active_view == TabSwitcherView::Closed {
            "Tab Organizer.Recently Closed"
        } else if self.active_view == TabSwitcherView::History {
            "Tab Organizer.Tab History"
        } else {
            "Tab Organizer.Title"
        }
    }
}

/// The effects of opening a tab's history.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenTabHistory {
    pub selection: ViewSelection,
    pub focus_current_entry_prevent_scroll: bool,
    pub scroll_current_entry_into_view_nearest: bool,
}

/// One history entry's offset from the current entry, for jumping.
pub fn tab_history_entry_offsets(history_length: usize, history_index: usize) -> Vec<i64> {
    (0..history_length)
        .map(|index| index as i64 - history_index as i64)
        .collect()
}

/// What Escape does in the switcher dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    /// Back from history/closed to the open tabs, focusing the card.
    SelectOpenViewWithFocus,
    CancelSelection,
    CloseSearch,
    CloseSwitcher,
}

pub fn escape_action(
    active_view: TabSwitcherView,
    selecting: bool,
    search_open: bool,
) -> EscapeAction {
    if matches!(
        active_view,
        TabSwitcherView::History | TabSwitcherView::Closed
    ) {
        EscapeAction::SelectOpenViewWithFocus
    } else if selecting {
        EscapeAction::CancelSelection
    } else if search_open {
        EscapeAction::CloseSearch
    } else {
        EscapeAction::CloseSwitcher
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_tab_history_menu_action_shows_for_navigation_history() {
        // Presented tab, not selecting, two history entries.
        let show_history = show_tab_history(false, Some("tab"), Some("tab"), 2);
        let presentation = tab_history_presentation(show_history);
        // Cards have no history control and reserve no footer row.
        assert!(!presentation.card_history_control);
        assert!(!presentation.card_footer_row);
        assert!(presentation.menu_item);
        assert_eq!(
            presentation.menu_item_label_key,
            "Tab Organizer.Tab History"
        );
    }

    #[test]
    fn returning_from_history_or_closed_restores_focus_to_the_card_without_scrolling() {
        // A search can hide the active card, so focus falls back to the
        // first result.
        for (view, focusable_tab_id) in [
            (TabSwitcherView::History, "active"),
            (TabSwitcherView::Closed, "first-result"),
        ] {
            let mut switcher = MobileTabHistory::new(true, Some(focusable_tab_id.to_string()));
            switcher.active_view = view;
            switcher.set_view_scroll_top(TabSwitcherView::Open, 120.0);
            let selection = switcher.select_view(TabSwitcherView::Open, true, Some(0.0), true);
            assert_eq!(selection.restore_scroll_top, Some(120.0));
            assert_eq!(
                selection.focus,
                FocusTarget::ActiveTabCard {
                    tab_id: focusable_tab_id.to_string()
                }
            );
        }
    }
}
