//! Port of `src/renderer/components/FtGroupBar/FtGroupBar.vue` (pure
//! logic).
//!
//! Caller boundary: rendering the tabs, `getGroupIconProp`, focusing
//! tab elements after `nextTick`, reading the computed text direction,
//! `preventDefault`, and dispatching `showOutlines` to the store stay
//! with the caller. Tab IDs are `Option<&str>` because the All tab's
//! ID is `null`. There is no JS unit test for this component; the
//! tests below follow the source branches.

/// i18n keys used by the bar.
pub const GROUPS_LABEL_KEY: &str = "Subscription Groups.Groups";
pub const EDIT_GROUP_KEY: &str = "Subscription Groups.Edit Group";
pub const NEW_GROUP_KEY: &str = "Subscription Groups.New Group";

/// The edit button shows only when the selected tab is an editable
/// group; creating a group is always offered and emits `edit` with
/// `null`.
pub fn shows_edit_button(has_editable_group: bool) -> bool {
    has_editable_group
}

/// What selecting a tab does: re-selecting the active tab emits
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectAction<'a> {
    None,
    Emit(Option<&'a str>),
}

pub fn select_group<'a>(active_id: Option<&str>, group_id: Option<&'a str>) -> SelectAction<'a> {
    if group_id == active_id {
        SelectAction::None
    } else {
        SelectAction::Emit(group_id)
    }
}

/// A tab's `aria-selected` and roving `tabindex`.
pub fn is_active_tab(active_id: Option<&str>, tab_id: Option<&str>) -> bool {
    active_id == tab_id
}

pub fn tab_index(active_id: Option<&str>, tab_id: Option<&str>) -> i32 {
    if is_active_tab(active_id, tab_id) {
        0
    } else {
        -1
    }
}

/// The tab's `:key` and `data-group-id`: the All tab's `null` ID
/// becomes the empty string.
pub fn tab_key(tab_id: Option<&str>) -> &str {
    tab_id.unwrap_or("")
}

/// `setTabRef`: an HTML element is remembered for focusing, anything
/// else (a component instance or `null` on unmount) forgets the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabRefAction {
    Remember,
    Forget,
}

pub fn tab_ref_action(is_html_element: bool) -> TabRefAction {
    if is_html_element {
        TabRefAction::Remember
    } else {
        TabRefAction::Forget
    }
}

/// Keys the tablist handles (`@keydown.left.right.home.end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupBarKey {
    ArrowLeft,
    ArrowRight,
    Home,
    End,
}

/// Alt+Left/Right navigate back and forward, so the handler leaves
/// those alone entirely, including `preventDefault`.
pub fn handles_key(alt_key: bool) -> bool {
    !alt_key
}

/// `switchGroup`: the index of the tab a key press moves to, wrapping
/// at both ends. The tabs follow the reading direction, so Left
/// points forward in RTL. A focused ID not among the tabs behaves as
/// index -1, as `indexOf` returns: forward lands on the first tab,
/// backward on the last. `None` for an empty tab list or Alt keys,
/// where the original selects nothing.
pub fn switch_target_index(
    tab_ids: &[Option<&str>],
    focused_group_id: Option<&str>,
    key: GroupBarKey,
    rtl: bool,
    alt_key: bool,
) -> Option<usize> {
    if !handles_key(alt_key) || tab_ids.is_empty() {
        return None;
    }
    let last = tab_ids.len() - 1;
    let index = tab_ids.iter().position(|id| *id == focused_group_id);
    let forward = (key == GroupBarKey::ArrowRight) != rtl;
    let target = match key {
        GroupBarKey::Home => 0,
        GroupBarKey::End => last,
        _ if forward => match index {
            Some(i) if i < last => i + 1,
            Some(_) => 0,
            None => 0,
        },
        _ => match index {
            Some(i) if i > 0 => i - 1,
            _ => last,
        },
    };
    Some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: [Option<&str>; 3] = [None, Some("a"), Some("b")];

    #[test]
    fn selecting_active_tab_emits_nothing() {
        assert_eq!(select_group(Some("a"), Some("a")), SelectAction::None);
        assert_eq!(select_group(None, None), SelectAction::None);
        assert_eq!(
            select_group(Some("a"), Some("b")),
            SelectAction::Emit(Some("b"))
        );
        assert_eq!(select_group(Some("a"), None), SelectAction::Emit(None));
    }

    #[test]
    fn tab_attributes_follow_active_id() {
        assert!(is_active_tab(None, None));
        assert!(!is_active_tab(None, Some("a")));
        assert_eq!(tab_index(Some("a"), Some("a")), 0);
        assert_eq!(tab_index(Some("a"), Some("b")), -1);
        assert_eq!(tab_key(None), "");
        assert_eq!(tab_key(Some("a")), "a");
    }

    #[test]
    fn tab_refs_remember_only_elements() {
        assert_eq!(tab_ref_action(true), TabRefAction::Remember);
        assert_eq!(tab_ref_action(false), TabRefAction::Forget);
        assert!(shows_edit_button(true));
        assert!(!shows_edit_button(false));
    }

    #[test]
    fn arrow_keys_wrap_in_ltr() {
        assert_eq!(
            switch_target_index(&TABS, None, GroupBarKey::ArrowRight, false, false),
            Some(1)
        );
        assert_eq!(
            switch_target_index(&TABS, Some("b"), GroupBarKey::ArrowRight, false, false),
            Some(0)
        );
        assert_eq!(
            switch_target_index(&TABS, None, GroupBarKey::ArrowLeft, false, false),
            Some(2)
        );
        assert_eq!(
            switch_target_index(&TABS, Some("a"), GroupBarKey::ArrowLeft, false, false),
            Some(0)
        );
    }

    #[test]
    fn arrow_keys_reverse_in_rtl() {
        // Left points forward when the tabs run right to left.
        assert_eq!(
            switch_target_index(&TABS, None, GroupBarKey::ArrowLeft, true, false),
            Some(1)
        );
        assert_eq!(
            switch_target_index(&TABS, Some("b"), GroupBarKey::ArrowLeft, true, false),
            Some(0)
        );
        assert_eq!(
            switch_target_index(&TABS, None, GroupBarKey::ArrowRight, true, false),
            Some(2)
        );
    }

    #[test]
    fn home_and_end_jump_to_ends() {
        assert_eq!(
            switch_target_index(&TABS, Some("b"), GroupBarKey::Home, false, false),
            Some(0)
        );
        assert_eq!(
            switch_target_index(&TABS, None, GroupBarKey::End, true, false),
            Some(2)
        );
    }

    #[test]
    fn alt_keys_and_unknown_focus() {
        assert!(!handles_key(true));
        assert_eq!(
            switch_target_index(&TABS, None, GroupBarKey::ArrowRight, false, true),
            None
        );
        // indexOf -1: forward to the first tab, backward to the last.
        assert_eq!(
            switch_target_index(&TABS, Some("gone"), GroupBarKey::ArrowRight, false, false),
            Some(0)
        );
        assert_eq!(
            switch_target_index(&TABS, Some("gone"), GroupBarKey::ArrowLeft, false, false),
            Some(2)
        );
        assert_eq!(
            switch_target_index(&[], None, GroupBarKey::Home, false, false),
            None
        );
    }
}
