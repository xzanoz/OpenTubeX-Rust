//! Port of
//! `src/renderer/components/FtSubscriptionGroupBar/FtSubscriptionGroupBar.vue`
//! (pure logic), with `UNGROUPED_SUBSCRIPTION_GROUP_ID` from
//! `src/renderer/helpers/subscription-groups.js` inlined.
//!
//! Caller boundary: the Vuex store (group list, active group, the
//! `selectSubscriptionGroup` dispatch), i18n, rendering `FtGroupBar`
//! and the async group editor, `nextTick`, and focusing a tab stay with
//! the caller. There is no JS unit test for this component; the tests
//! below follow the source branches.

/// The synthetic tab id for channels in no group.
pub const UNGROUPED_SUBSCRIPTION_GROUP_ID: &str = "ungrouped";

/// The i18n key of the all-channels tab.
pub const ALL_TAB_KEY: &str = "Subscription Groups.All";

/// The i18n key of the ungrouped tab.
pub const UNGROUPED_TAB_KEY: &str = "Subscription Groups.Ungrouped";

/// One subscription group as the store lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionGroup {
    pub id: String,
    pub name: String,
}

/// One tab handed to `FtGroupBar`. The all-channels tab has a `null` id;
/// real groups and the ungrouped tab carry theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupTab {
    pub id: Option<String>,
    pub name: String,
}

/// The `tabs` computed: All first, then every group in store order, then
/// Ungrouped last. Groups pass through untouched, duplicates included,
/// even one whose id collides with the ungrouped tab's.
pub fn tabs(groups: &[SubscriptionGroup], all_label: &str, ungrouped_label: &str) -> Vec<GroupTab> {
    let mut tabs = Vec::with_capacity(groups.len() + 2);
    tabs.push(GroupTab {
        id: None,
        name: all_label.to_string(),
    });
    tabs.extend(groups.iter().map(|group| GroupTab {
        id: Some(group.id.clone()),
        name: group.name.clone(),
    }));
    tabs.push(GroupTab {
        id: Some(UNGROUPED_SUBSCRIPTION_GROUP_ID.to_string()),
        name: ungrouped_label.to_string(),
    });
    tabs
}

/// What closing the editor asks the caller to do about focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// The edited group still exists (or none was edited), so focus
    /// stays where it is.
    KeepFocus,
    /// The edited group was deleted, so its edit button is gone: after
    /// `nextTick`, focus the All tab (`focusTab(null)`).
    FocusAllTab,
}

/// The editor's open state: `editorOpen` plus the `editedGroup`
/// shallow ref, kept here as the edited group's id (`None` while
/// creating a group, or while closed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorState {
    pub open: bool,
    pub edited_group_id: Option<String>,
}

impl EditorState {
    /// `openEditor(group)`: remembers the group (or `None` for a new
    /// one) and opens, replacing any group already being edited.
    pub fn open_editor(&mut self, group_id: Option<String>) {
        self.edited_group_id = group_id;
        self.open = true;
    }

    /// `closeEditor`: closes and forgets the edited group first, then
    /// decides focus from whether that group still exists in
    /// `remaining_group_ids`. The caller waits a tick before focusing.
    pub fn close_editor(&mut self, remaining_group_ids: &[&str]) -> CloseAction {
        let edited_id = self.edited_group_id.take();
        self.open = false;
        match edited_id {
            None => CloseAction::KeepFocus,
            Some(id) if remaining_group_ids.contains(&id.as_str()) => CloseAction::KeepFocus,
            Some(_) => CloseAction::FocusAllTab,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str, name: &str) -> SubscriptionGroup {
        SubscriptionGroup {
            id: id.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn tabs_wrap_groups_with_all_and_ungrouped() {
        let groups = [group("g1", "Music"), group("g2", "News")];
        let tabs = tabs(&groups, "All", "Ungrouped");
        assert_eq!(
            tabs,
            [
                GroupTab {
                    id: None,
                    name: "All".to_string()
                },
                GroupTab {
                    id: Some("g1".to_string()),
                    name: "Music".to_string()
                },
                GroupTab {
                    id: Some("g2".to_string()),
                    name: "News".to_string()
                },
                GroupTab {
                    id: Some("ungrouped".to_string()),
                    name: "Ungrouped".to_string()
                },
            ]
        );
    }

    #[test]
    fn tabs_with_no_groups_are_just_the_synthetic_pair() {
        let tabs = tabs(&[], "All", "Ungrouped");
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].id, None);
        assert_eq!(tabs[1].id.as_deref(), Some("ungrouped"));
    }

    #[test]
    fn a_group_named_like_the_synthetic_tabs_passes_through() {
        // Nothing deduplicates: a real group with the ungrouped id, or an
        // empty id, appears alongside the synthetic tabs as-is.
        let groups = [group("ungrouped", "Mine"), group("", "Blank")];
        let tabs = tabs(&groups, "All", "Ungrouped");
        assert_eq!(tabs.len(), 4);
        assert_eq!(tabs[1].id.as_deref(), Some("ungrouped"));
        assert_eq!(tabs[1].name, "Mine");
        assert_eq!(tabs[2].id.as_deref(), Some(""));
        assert_eq!(tabs[3].name, "Ungrouped");
    }

    #[test]
    fn closing_after_creating_keeps_focus() {
        let mut editor = EditorState::default();
        editor.open_editor(None);
        assert!(editor.open);
        assert_eq!(editor.close_editor(&["g1"]), CloseAction::KeepFocus);
        assert!(!editor.open);
        assert_eq!(editor.edited_group_id, None);
    }

    #[test]
    fn closing_a_surviving_group_keeps_focus() {
        let mut editor = EditorState::default();
        editor.open_editor(Some("g1".to_string()));
        assert_eq!(editor.close_editor(&["g1", "g2"]), CloseAction::KeepFocus);
        assert!(!editor.open);
    }

    #[test]
    fn closing_a_deleted_group_focuses_all() {
        let mut editor = EditorState::default();
        editor.open_editor(Some("g1".to_string()));
        assert_eq!(editor.close_editor(&["g2"]), CloseAction::FocusAllTab);
        // Even with no groups left at all.
        editor.open_editor(Some("g1".to_string()));
        assert_eq!(editor.close_editor(&[]), CloseAction::FocusAllTab);
    }

    #[test]
    fn reopening_replaces_the_edited_group() {
        let mut editor = EditorState::default();
        editor.open_editor(Some("g1".to_string()));
        editor.open_editor(Some("g2".to_string()));
        assert_eq!(editor.edited_group_id.as_deref(), Some("g2"));
        // Closing twice: the second close edits nothing, so no refocus.
        assert_eq!(editor.close_editor(&[]), CloseAction::FocusAllTab);
        assert_eq!(editor.close_editor(&[]), CloseAction::KeepFocus);
    }

    #[test]
    fn template_constants() {
        assert_eq!(
            std::hint::black_box(UNGROUPED_SUBSCRIPTION_GROUP_ID),
            "ungrouped"
        );
        assert_eq!(std::hint::black_box(ALL_TAB_KEY), "Subscription Groups.All");
        assert_eq!(
            std::hint::black_box(UNGROUPED_TAB_KEY),
            "Subscription Groups.Ungrouped"
        );
    }
}
