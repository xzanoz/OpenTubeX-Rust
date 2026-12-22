//! Port of the pure decisions in
//! `src/renderer/components/TabBar/CapacitorClosedTabsMenu.vue`.
//!
//! Caller boundary: rendering the bottom sheet and tab icons, the
//! store's closed-tab list, translations, scroll clamping and
//! restoring, and focus itself stay with the caller. This module
//! holds what each row shows and announces, which actions exist,
//! and when focus is captured and returned. There is no JavaScript
//! unit test for this component; the tests below follow the source
//! branches.

/// Sheet layer class, tablet mode included.
pub const LAYER_CLASS: &str = "capacitorTabActionsBackdrop mode-tablet";
pub const SHEET_CLASS: &str = "capacitorTabActions";
pub const HEADER_CLASS: &str = "capacitorTabActionHeader";
pub const LIST_CLASS: &str = "capacitorTabActionList";
pub const CONTENT_CLASS: &str = "capacitorTabActionContent";
pub const TITLE_CLASS: &str = "closedTabTitle";
pub const DANGER_CLASS: &str = "dangerAction";
/// Translation key for the sheet label and header.
pub const TITLE_KEY: &str = "Tab Organizer.Recently Closed";
/// Translation key prefixed to each restore row's label.
pub const RESTORE_KEY: &str = "Restore";
/// Translation key for the clear row.
pub const CLEAR_KEY: &str = "Tab Organizer.Clear";
/// Icon on the clear row; tab rows show the tab icon without an
/// avatar.
pub const CLEAR_ICON: [&str; 2] = ["fas", "trash"];
/// Default `open` prop.
pub const DEFAULT_OPEN: bool = false;

/// One recently closed tab, as much of it as the menu reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedTab {
    pub id: String,
    pub title: String,
    pub route_full_path: String,
}

impl ClosedTab {
    /// The row text: `title || route.fullPath`, so an empty title
    /// falls back to the path, and both empty stays empty.
    pub fn display_title(&self) -> &str {
        if self.title.is_empty() {
            &self.route_full_path
        } else {
            &self.title
        }
    }

    /// The row's accessible label: the restore word, a colon, and
    /// the same text the row shows.
    pub fn aria_label(&self, restore_label: &str) -> String {
        let mut label = String::from(restore_label);
        label.push_str(": ");
        label.push_str(self.display_title());
        label
    }
}

/// One menu row. Restore rows come first, in list order, and the
/// clear row always follows, even with no closed tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuRow {
    Restore { tab_id: String },
    Clear,
}

pub fn menu_rows(closed_tabs: &[ClosedTab]) -> Vec<MenuRow> {
    let mut rows: Vec<MenuRow> = closed_tabs
        .iter()
        .map(|tab| MenuRow::Restore {
            tab_id: tab.id.clone(),
        })
        .collect();
    rows.push(MenuRow::Clear);
    rows
}

/// What the sheet's own events emit: dismissing only asks the
/// parent to close; the closed event runs the focus return below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetEvent {
    Dismiss,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emitted {
    Dismiss,
    Closed,
}

pub fn emitted_for(event: SheetEvent) -> Emitted {
    match event {
        SheetEvent::Dismiss => Emitted::Dismiss,
        SheetEvent::Closed => Emitted::Closed,
    }
}

/// The plan for the watcher on `open`. The watcher is not
/// immediate, so a menu mounted already open captures nothing;
/// each later opening recaptures the focused element, then, after
/// the next tick, scrolls the list back to the top when the list
/// exists and focuses the sheet without scrolling. Closing does
/// nothing here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenPlan {
    pub capture_previous_focus: bool,
    pub restore_scroll_top: i64,
    pub focus_sheet_prevent_scroll: bool,
}

pub fn on_open_change(is_open: bool) -> Option<OpenPlan> {
    if is_open {
        Some(OpenPlan {
            capture_previous_focus: true,
            restore_scroll_top: 0,
            focus_sheet_prevent_scroll: true,
        })
    } else {
        None
    }
}

/// Whether the element captured on open gets focus back after the
/// sheet closes: only while the menu is still closed (not
/// reopened in the meantime), the element is still connected, and
/// focus has fallen back to the body, so focus the user already
/// moved is never stolen. The refocus prevents scrolling, letting
/// the tablet parent release its inert state first.
pub fn returns_focus(
    still_open: bool,
    previous_focus_connected: bool,
    active_element_is_body: bool,
) -> bool {
    !still_open && previous_focus_connected && active_element_is_body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, title: &str, path: &str) -> ClosedTab {
        ClosedTab {
            id: id.to_string(),
            title: title.to_string(),
            route_full_path: path.to_string(),
        }
    }

    #[test]
    fn empty_title_falls_back_to_the_route() {
        assert_eq!(tab("1", "Video", "/watch?v=1").display_title(), "Video");
        assert_eq!(tab("1", "", "/watch?v=1").display_title(), "/watch?v=1");
        assert_eq!(tab("1", "", "").display_title(), "");
        assert_eq!(
            tab("1", "", "/watch?v=1").aria_label("Restore"),
            "Restore: /watch?v=1"
        );
    }

    #[test]
    fn clear_row_exists_even_without_closed_tabs() {
        assert_eq!(menu_rows(&[]), [MenuRow::Clear]);
        assert_eq!(
            menu_rows(&[tab("a", "A", "/a"), tab("b", "B", "/b")]),
            [
                MenuRow::Restore {
                    tab_id: "a".to_string()
                },
                MenuRow::Restore {
                    tab_id: "b".to_string()
                },
                MenuRow::Clear,
            ]
        );
    }

    #[test]
    fn sheet_events_emit_their_namesakes() {
        assert_eq!(emitted_for(SheetEvent::Dismiss), Emitted::Dismiss);
        assert_eq!(emitted_for(SheetEvent::Closed), Emitted::Closed);
    }

    #[test]
    fn opening_captures_focus_and_closing_does_nothing() {
        assert_eq!(
            on_open_change(true),
            Some(OpenPlan {
                capture_previous_focus: true,
                restore_scroll_top: 0,
                focus_sheet_prevent_scroll: true,
            })
        );
        assert_eq!(on_open_change(false), None);
    }

    #[test]
    fn focus_returns_only_when_nothing_else_took_it() {
        assert!(returns_focus(false, true, true));
        assert!(!returns_focus(true, true, true));
        assert!(!returns_focus(false, false, true));
        assert!(!returns_focus(false, true, false));
    }
}
