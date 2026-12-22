//! Port of the pure decisions in
//! `src/renderer/components/TabBar/CapacitorTabletTabBar.vue`: tab row
//! classes and state icons, which trailing buttons render, keyboard
//! navigation along the tab list, and the body-scroll lock that keeps
//! the bar inert while a tab menu is open.
//!
//! Caller boundary: Vue rendering, the store, the tab service, drag
//! reordering (`useTabletTabReorder`), the actions and selection
//! logic (`useCapacitorTabActions`), hold gestures, focus and scroll
//! calls, `ResizeObserver`, and i18n stay with the caller. A tab
//! arrives reduced to the fields the template reads; its title, its
//! playing state, and whether it has an avatar or page icon are
//! resolved by the caller.

/// Translation key of the tab list's label.
pub const TAB_LIST_LABEL_KEY: &str = "Tab Organizer.Title";
/// Translation key of a tab's selection checkbox label.
pub const SELECT_TAB_KEY: &str = "Tab Organizer.Select Tab";
/// Translation key of a tab's close button label.
pub const CLOSE_TAB_KEY: &str = "Tab Organizer.Close Tab";
/// Translation key of the close button's title.
pub const CLOSE_TAB_TITLE_KEY: &str = "Close Tab";
/// Translation key of the new tab button.
pub const NEW_TAB_KEY: &str = "New Tab";
/// Translation key of the new incognito tab button.
pub const NEW_INCOGNITO_TAB_KEY: &str = "New Incognito Tab";
/// Translation key of the reopen-closed-tab button.
pub const REOPEN_CLOSED_TAB_KEY: &str = "KeyboardShortcutPrompt.Reopen Closed Tab";
/// Translation key describing the reopen button's hold gesture.
pub const RECENTLY_CLOSED_HINT_KEY: &str = "Tab Organizer.Recently Closed Hint";

/// A tab as far as the bar reads one. `has_icon` is the caller's
/// avatar-or-page-icon verdict and `playing` its `isTabPlaying`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabletTab {
    pub id: String,
    pub title: String,
    pub is_loading: bool,
    pub has_icon: bool,
    pub is_pinned: bool,
    pub is_incognito: bool,
    pub is_unloaded: bool,
    pub automatically_unloaded: bool,
    pub playing: bool,
}

/// Whether the bar is inert: the inherited `inert` attribute applies
/// only while no tab is being held, so a held tab's own actions menu
/// stays reachable.
pub fn bar_inert(inherited_inert: bool, holding: bool) -> bool {
    inherited_inert && !holding
}

/// The classes on one tab row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabRowClasses {
    pub active: bool,
    pub unloaded: bool,
    pub holding: bool,
    pub dragging: bool,
    pub settling: bool,
}

/// The drag state shared by the rows: which tab is held, if any, and
/// whether the gesture is dragging or settling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragState<'a> {
    pub held_tab_id: Option<&'a str>,
    pub dragging: bool,
    pub settling: bool,
}

pub fn tab_row_classes(tab: &TabletTab, active_tab_id: &str, drag: DragState) -> TabRowClasses {
    let held = drag.held_tab_id == Some(tab.id.as_str());
    TabRowClasses {
        active: tab.id == active_tab_id,
        unloaded: tab.is_unloaded,
        holding: held,
        dragging: held && drag.dragging,
        settling: held && drag.settling,
    }
}

/// Whether the tab's icon slot renders: a loading spinner always
/// shows, an avatar or page icon only when tab icons are enabled.
pub fn show_tab_icon(tab: &TabletTab, show_tab_icons: bool) -> bool {
    tab.is_loading || (show_tab_icons && tab.has_icon)
}

/// A state icon beside the title, by its Font Awesome name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabStateIcon {
    Pinned,
    Incognito,
    Playing,
    AutomaticallyUnloaded,
}

impl TabStateIcon {
    pub fn icon_name(self) -> &'static str {
        match self {
            TabStateIcon::Pinned => "thumbtack",
            TabStateIcon::Incognito => "user-secret",
            TabStateIcon::Playing => "play",
            TabStateIcon::AutomaticallyUnloaded => "memory",
        }
    }
}

/// The state icons in render order. Playing and automatically
/// unloaded are alternatives: a playing tab never shows the memory
/// icon, and a manually unloaded tab shows neither.
pub fn tab_state_icons(tab: &TabletTab) -> Vec<TabStateIcon> {
    let mut icons = Vec::new();
    if tab.is_pinned {
        icons.push(TabStateIcon::Pinned);
    }
    if tab.is_incognito {
        icons.push(TabStateIcon::Incognito);
    }
    if tab.playing {
        icons.push(TabStateIcon::Playing);
    } else if tab.is_unloaded && tab.automatically_unloaded {
        icons.push(TabStateIcon::AutomaticallyUnloaded);
    }
    icons
}

/// The tab button's `tabindex` and `aria-pressed`: only the active
/// tab is in the tab order.
pub fn tab_button_tabindex(tab_id: &str, active_tab_id: &str) -> i32 {
    if tab_id == active_tab_id {
        0
    } else {
        -1
    }
}

pub fn tab_button_pressed(tab_id: &str, active_tab_id: &str) -> bool {
    tab_id == active_tab_id
}

/// What renders at a row's trailing edge: the selection checkbox
/// while selecting, the close button otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabTrailing {
    SelectionCheckbox,
    CloseButton,
}

pub fn tab_trailing(selecting: bool) -> TabTrailing {
    if selecting {
        TabTrailing::SelectionCheckbox
    } else {
        TabTrailing::CloseButton
    }
}

/// A pointer press starts a drag only outside selection mode, and a
/// click activates only when the drag did not suppress it.
pub fn start_drag_on_pointerdown(selecting: bool) -> bool {
    !selecting
}

pub fn activate_on_click(suppress_click: bool) -> bool {
    !suppress_click
}

/// The buttons after the tab list. Selection mode replaces all of
/// them with the selection controls, and the reopen button needs a
/// closed tab to reopen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailingButtons {
    pub selection_controls: bool,
    pub new_tab: bool,
    pub new_incognito_tab: bool,
    pub reopen_closed_tab: bool,
}

pub fn trailing_buttons(selecting: bool, closed_tab_count: usize) -> TrailingButtons {
    TrailingButtons {
        selection_controls: selecting,
        new_tab: !selecting,
        new_incognito_tab: !selecting,
        reopen_closed_tab: !selecting && closed_tab_count > 0,
    }
}

/// The selection controls' derived props. The `can_*` verdicts come
/// from the actions logic; the rest is computed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionControls {
    pub count: usize,
    pub busy: bool,
    pub can_select_all: bool,
    pub all_youtube_links: bool,
}

/// `selected_links` holds one entry per selected tab: whether its
/// link is a YouTube link, `None` when it has none. With no
/// selection every link trivially qualifies, as `every` does on an
/// empty array.
pub fn selection_controls(
    tab_ids: &[String],
    selected_tab_ids: &[String],
    closing_tabs: bool,
    running_selection_action: bool,
    selected_links: &[Option<bool>],
) -> SelectionControls {
    SelectionControls {
        count: selected_tab_ids.len(),
        busy: closing_tabs || running_selection_action,
        can_select_all: tab_ids.iter().any(|id| !selected_tab_ids.contains(id)),
        all_youtube_links: selected_links.iter().all(|link| *link == Some(true)),
    }
}

/// What a tab-list key press does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabListKeyPlan {
    pub target_tab_id: String,
    /// Selection mode only moves focus; otherwise the target tab
    /// activates and then takes focus.
    pub activate: bool,
    pub prevent_default: bool,
}

/// Arrow keys move along the list with wrap-around, Home and End jump
/// to its ends, and every other key is left alone. The walk starts
/// from the focused tab while selecting and from the active tab
/// otherwise; a start that is not in the list counts as the first
/// tab, as `Math.max(0, indexOf(...))` makes it. An empty list has
/// no target.
pub fn tab_list_keydown(
    key: &str,
    tab_ids: &[String],
    selecting: bool,
    focused_tab_id: Option<&str>,
    active_tab_id: &str,
) -> Option<TabListKeyPlan> {
    if !matches!(key, "ArrowLeft" | "ArrowRight" | "Home" | "End") {
        return None;
    }
    if tab_ids.is_empty() {
        return None;
    }
    let start_id = if selecting {
        focused_tab_id
    } else {
        Some(active_tab_id)
    };
    let current = start_id
        .and_then(|id| tab_ids.iter().position(|tab| tab == id))
        .unwrap_or(0);
    let target = match key {
        "Home" => 0,
        "End" => tab_ids.len() - 1,
        "ArrowLeft" => (current + tab_ids.len() - 1) % tab_ids.len(),
        _ => (current + 1) % tab_ids.len(),
    };
    Some(TabListKeyPlan {
        target_tab_id: tab_ids[target].clone(),
        activate: !selecting,
        prevent_default: true,
    })
}

/// Restoring a closed tab closes the closed-tabs menu first. `None`
/// restores the most recently closed tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreClosedPlan {
    pub close_menu: bool,
    pub closed_tab_id: Option<String>,
}

pub fn restore_closed_tab(closed_tab_id: Option<&str>) -> RestoreClosedPlan {
    RestoreClosedPlan {
        close_menu: true,
        closed_tab_id: closed_tab_id.map(str::to_string),
    }
}

/// Clearing the closed tabs closes the menu and dispatches
/// `clearClosedTabs`.
pub fn clear_closed_tabs() -> RestoreClosedPlan {
    RestoreClosedPlan {
        close_menu: true,
        closed_tab_id: None,
    }
}

/// The body-scroll lock held while a tab menu is open, and the tab to
/// focus once it closes. Selecting a tab while locked defers its
/// focus until the bar renders without `inert` again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionsLock {
    pub locked: bool,
    pub tab_to_focus: Option<String>,
}

/// What a lock transition asks the caller to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockAction {
    /// Lock body scroll and register the open prompt.
    Lock,
    /// Unregister the prompt, unlock body scroll, and focus this tab
    /// on the next tick, if one was deferred.
    Unlock { focus_tab_id: Option<String> },
    /// Focus this tab now.
    FocusNow(String),
    /// Nothing.
    None,
}

impl ActionsLock {
    /// A menu opened or closed. Opening locks once; closing alone
    /// never unlocks, because the menu's own closed event does.
    pub fn menu_open_changed(&mut self, is_open: bool) -> LockAction {
        if is_open && !self.locked {
            self.locked = true;
            LockAction::Lock
        } else {
            LockAction::None
        }
    }

    /// A menu finished closing. The lock releases only when no menu
    /// remains open.
    pub fn release(&mut self, action_tab_open: bool, closed_tabs_menu_open: bool) -> LockAction {
        if action_tab_open || closed_tabs_menu_open || !self.locked {
            return LockAction::None;
        }
        self.locked = false;
        LockAction::Unlock {
            focus_tab_id: self.tab_to_focus.take(),
        }
    }

    /// A tab was selected from a menu: focus it now, or defer the
    /// focus while the bar is still inert.
    pub fn after_select(&mut self, tab_id: &str) -> LockAction {
        if self.locked {
            self.tab_to_focus = Some(tab_id.to_string());
            LockAction::None
        } else {
            LockAction::FocusNow(tab_id.to_string())
        }
    }
}

/// Mounting observes the tab list for resizes only when the content
/// element exists and `ResizeObserver` is available.
pub fn observe_on_mount(has_content: bool, has_resize_observer: bool) -> bool {
    has_content && has_resize_observer
}

/// A resize cancels any drag and clamps the scroll position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResizePlan {
    pub cancel_drag: bool,
    pub clamp_scroll: bool,
}

pub fn on_tabs_resize() -> ResizePlan {
    ResizePlan {
        cancel_drag: true,
        clamp_scroll: true,
    }
}

/// Unmounting, in the source's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnmountPlan {
    pub disconnect_resize_observer: bool,
    pub cancel_reopen_hold: bool,
    pub close_closed_tabs_menu: bool,
    pub close_tab_actions: bool,
    pub release_tab_actions: bool,
}

pub fn on_unmount() -> UnmountPlan {
    UnmountPlan {
        disconnect_resize_observer: true,
        cancel_reopen_hold: true,
        close_closed_tabs_menu: true,
        close_tab_actions: true,
        release_tab_actions: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str) -> TabletTab {
        TabletTab {
            id: id.to_string(),
            ..TabletTab::default()
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn bar_inert_yields_while_holding() {
        assert!(bar_inert(true, false));
        assert!(!bar_inert(true, true));
        assert!(!bar_inert(false, false));
    }

    #[test]
    fn row_classes_follow_the_held_tab() {
        let mut held = tab("a");
        held.is_unloaded = true;
        let drag = DragState {
            held_tab_id: Some("a"),
            dragging: true,
            settling: false,
        };
        assert_eq!(
            tab_row_classes(&held, "a", drag),
            TabRowClasses {
                active: true,
                unloaded: true,
                holding: true,
                dragging: true,
                settling: false,
            }
        );
        let other = tab_row_classes(&tab("b"), "a", drag);
        assert!(!other.active);
        assert!(!other.holding);
        assert!(!other.dragging);
        let settling = DragState {
            settling: true,
            dragging: false,
            ..drag
        };
        assert!(tab_row_classes(&held, "b", settling).settling);
    }

    #[test]
    fn icon_slot_shows_loading_or_enabled_icons() {
        let mut loading = tab("a");
        loading.is_loading = true;
        assert!(show_tab_icon(&loading, false));
        let mut with_icon = tab("b");
        with_icon.has_icon = true;
        assert!(show_tab_icon(&with_icon, true));
        assert!(!show_tab_icon(&with_icon, false));
        assert!(!show_tab_icon(&tab("c"), true));
    }

    #[test]
    fn state_icons_order_and_playing_wins_over_unloaded() {
        let mut full = tab("a");
        full.is_pinned = true;
        full.is_incognito = true;
        full.playing = true;
        full.is_unloaded = true;
        full.automatically_unloaded = true;
        let names: Vec<&str> = tab_state_icons(&full)
            .iter()
            .map(|icon| icon.icon_name())
            .collect();
        assert_eq!(names, ["thumbtack", "user-secret", "play"]);

        let mut slept = tab("b");
        slept.is_unloaded = true;
        slept.automatically_unloaded = true;
        assert_eq!(
            tab_state_icons(&slept),
            [TabStateIcon::AutomaticallyUnloaded]
        );

        let mut manual = tab("c");
        manual.is_unloaded = true;
        assert!(tab_state_icons(&manual).is_empty());
        assert!(tab_state_icons(&tab("d")).is_empty());
    }

    #[test]
    fn only_the_active_tab_is_tabbed_to() {
        assert_eq!(tab_button_tabindex("a", "a"), 0);
        assert_eq!(tab_button_tabindex("b", "a"), -1);
        assert!(tab_button_pressed("a", "a"));
        assert!(!tab_button_pressed("b", "a"));
    }

    #[test]
    fn trailing_edge_and_gesture_guards() {
        assert_eq!(tab_trailing(true), TabTrailing::SelectionCheckbox);
        assert_eq!(tab_trailing(false), TabTrailing::CloseButton);
        assert!(!start_drag_on_pointerdown(true));
        assert!(start_drag_on_pointerdown(false));
        assert!(!activate_on_click(true));
        assert!(activate_on_click(false));
    }

    #[test]
    fn trailing_buttons_hide_while_selecting() {
        assert_eq!(
            trailing_buttons(false, 2),
            TrailingButtons {
                selection_controls: false,
                new_tab: true,
                new_incognito_tab: true,
                reopen_closed_tab: true,
            }
        );
        assert!(!trailing_buttons(false, 0).reopen_closed_tab);
        assert_eq!(
            trailing_buttons(true, 2),
            TrailingButtons {
                selection_controls: true,
                new_tab: false,
                new_incognito_tab: false,
                reopen_closed_tab: false,
            }
        );
    }

    #[test]
    fn selection_controls_derived_props() {
        let controls = selection_controls(
            &ids(&["a", "b", "c"]),
            &ids(&["a"]),
            false,
            true,
            &[Some(true)],
        );
        assert_eq!(controls.count, 1);
        assert!(controls.busy);
        assert!(controls.can_select_all);
        assert!(controls.all_youtube_links);

        let all = selection_controls(&ids(&["a"]), &ids(&["a"]), false, false, &[None]);
        assert!(!all.can_select_all);
        assert!(!all.all_youtube_links);
        assert!(!all.busy);

        // `every` on an empty selection is true in the source.
        let empty = selection_controls(&ids(&["a"]), &[], false, false, &[]);
        assert!(empty.all_youtube_links);
        assert!(empty.can_select_all);
    }

    #[test]
    fn arrow_keys_wrap_from_the_active_tab() {
        let tabs = ids(&["a", "b", "c"]);
        let plan = tab_list_keydown("ArrowRight", &tabs, false, None, "c").expect("plan");
        assert_eq!(plan.target_tab_id, "a");
        assert!(plan.activate);
        assert!(plan.prevent_default);
        let plan = tab_list_keydown("ArrowLeft", &tabs, false, None, "a").expect("plan");
        assert_eq!(plan.target_tab_id, "c");
        assert_eq!(
            tab_list_keydown("Home", &tabs, false, None, "c")
                .expect("plan")
                .target_tab_id,
            "a"
        );
        assert_eq!(
            tab_list_keydown("End", &tabs, false, None, "a")
                .expect("plan")
                .target_tab_id,
            "c"
        );
    }

    #[test]
    fn selecting_walks_from_focus_without_activating() {
        let tabs = ids(&["a", "b", "c"]);
        let plan = tab_list_keydown("ArrowRight", &tabs, true, Some("b"), "a").expect("plan");
        assert_eq!(plan.target_tab_id, "c");
        assert!(!plan.activate);
        // No focused tab counts as the first, like a missing active tab.
        let plan = tab_list_keydown("ArrowRight", &tabs, true, None, "c").expect("plan");
        assert_eq!(plan.target_tab_id, "b");
        let plan = tab_list_keydown("ArrowLeft", &tabs, false, None, "gone").expect("plan");
        assert_eq!(plan.target_tab_id, "c");
    }

    #[test]
    fn other_keys_and_empty_lists_do_nothing() {
        let tabs = ids(&["a"]);
        assert_eq!(tab_list_keydown("Enter", &tabs, false, None, "a"), None);
        assert_eq!(
            tab_list_keydown("arrowright", &tabs, false, None, "a"),
            None
        );
        assert_eq!(tab_list_keydown("End", &[], false, None, "a"), None);
        assert_eq!(tab_list_keydown("ArrowRight", &[], true, None, "a"), None);
        // A single tab wraps onto itself.
        assert_eq!(
            tab_list_keydown("ArrowRight", &tabs, false, None, "a")
                .expect("plan")
                .target_tab_id,
            "a"
        );
    }

    #[test]
    fn restore_and_clear_close_the_menu() {
        assert_eq!(restore_closed_tab(None).closed_tab_id, None);
        assert!(restore_closed_tab(None).close_menu);
        assert_eq!(
            restore_closed_tab(Some("x")).closed_tab_id.as_deref(),
            Some("x")
        );
        assert!(clear_closed_tabs().close_menu);
    }

    #[test]
    fn lock_holds_until_every_menu_closes() {
        let mut lock = ActionsLock::default();
        assert_eq!(lock.menu_open_changed(false), LockAction::None);
        assert_eq!(lock.menu_open_changed(true), LockAction::Lock);
        assert_eq!(lock.menu_open_changed(true), LockAction::None);
        assert_eq!(lock.release(true, false), LockAction::None);
        assert_eq!(lock.release(false, true), LockAction::None);
        assert!(lock.locked);
        assert_eq!(
            lock.release(false, false),
            LockAction::Unlock { focus_tab_id: None }
        );
        assert!(!lock.locked);
        assert_eq!(lock.release(false, false), LockAction::None);
    }

    #[test]
    fn selection_focus_defers_while_locked() {
        let mut lock = ActionsLock::default();
        assert_eq!(
            lock.after_select("a"),
            LockAction::FocusNow("a".to_string())
        );
        lock.menu_open_changed(true);
        assert_eq!(lock.after_select("b"), LockAction::None);
        assert_eq!(
            lock.release(false, false),
            LockAction::Unlock {
                focus_tab_id: Some("b".to_string())
            }
        );
        assert_eq!(lock.tab_to_focus, None);
    }

    #[test]
    fn mount_resize_and_unmount_plans() {
        assert!(observe_on_mount(true, true));
        assert!(!observe_on_mount(false, true));
        assert!(!observe_on_mount(true, false));
        assert!(on_tabs_resize().cancel_drag);
        assert!(on_tabs_resize().clamp_scroll);
        let unmount = on_unmount();
        assert!(unmount.disconnect_resize_observer);
        assert!(unmount.cancel_reopen_hold);
        assert!(unmount.close_closed_tabs_menu);
        assert!(unmount.close_tab_actions);
        assert!(unmount.release_tab_actions);
    }
}
