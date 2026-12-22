//! The groups store module's logic, ported from
//! `src/renderer/store/modules/group-module.js`.
//!
//! Caller boundary: Vuex, `localStorage`, `crypto.randomUUID`, the
//! setting update dispatch, group normalization and the locale collator
//! stay with the caller. Groups here are an id plus member ids; the
//! caller keeps the group's other fields and applies these results to
//! the saved groups, so edits from other windows and devices stay.
//! `applyMemberChanges` (helpers/groups.js) is reproduced because the
//! save action's result depends on it. No JS unit test covers this
//! module; the tests below come from the source branches.

/// A group as this module reads it: its id and its members, whichever
/// field (`channelIds`, `playlistIds`, ...) the caller maps them from.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub members: Vec<String>,
}

impl Group {
    pub fn new(id: &str, members: &[&str]) -> Self {
        Group {
            id: id.to_string(),
            members: members.iter().map(|member| member.to_string()).collect(),
        }
    }
}

/// The names a group module is created with: the selected group's
/// state, the getter of the groups by name, and the actions and the
/// mutation. `set_members` is optional, as in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupModuleNames<'a> {
    pub active_id: &'a str,
    pub list: &'a str,
    pub select: &'a str,
    pub create: &'a str,
    pub save: &'a str,
    pub delete: &'a str,
    pub set_member: &'a str,
    pub set_members: Option<&'a str>,
    pub set_active_id: &'a str,
}

/// The module options besides the names: the setting that holds the
/// groups, the action that updates it, the members field of a group,
/// the member field of `setMember`'s payload, and the local storage
/// key of the selected group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupModuleOptions<'a> {
    pub setting_id: &'a str,
    pub update: &'a str,
    pub members_key: &'a str,
    pub member_key: &'a str,
    pub storage_key: &'a str,
    pub names: GroupModuleNames<'a>,
}

/// What saving the selected group id does to local storage. Blocked
/// site storage throws, which the caller catches; the decision is only
/// remove versus set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveGroupStorage<'a> {
    Remove,
    Set(&'a str),
}

pub fn active_group_storage(group_id: Option<&str>) -> ActiveGroupStorage<'_> {
    match group_id {
        None => ActiveGroupStorage::Remove,
        Some(group_id) => ActiveGroupStorage::Set(group_id),
    }
}

/// The create action's saved groups: the new group appended. The
/// caller generates the id and merges the editor's other fields.
pub fn create_group(groups: &[Group], new_group: Group) -> Vec<Group> {
    let mut groups = groups.to_vec();
    groups.push(new_group);
    groups
}

/// The create action's result: the new group's id when the update
/// saved, `None` when it did not.
pub fn created_group_id(saved: bool, id: &str) -> Option<&str> {
    saved.then_some(id)
}

/// `applyMemberChanges` from helpers/groups.js: the saved members
/// minus the removed, then the added that are not already kept, in
/// the order given.
pub fn apply_member_changes(
    saved_ids: &[String],
    added_ids: &[String],
    removed_ids: &[String],
) -> Vec<String> {
    let mut kept: Vec<String> = saved_ids
        .iter()
        .filter(|id| !removed_ids.contains(id))
        .cloned()
        .collect();
    for id in added_ids {
        if !kept.contains(id) {
            kept.push(id.clone());
        }
    }
    kept
}

/// The save action's saved groups. Only the editor's membership
/// changes apply to the saved group, so members another window or
/// device added or removed meanwhile stay. A group another device
/// deleted while it was being edited is restored with the edits,
/// appended as the editor had it.
pub fn save_group(
    groups: &[Group],
    edited: &Group,
    added_ids: &[String],
    removed_ids: &[String],
) -> Vec<Group> {
    match groups.iter().find(|group| group.id == edited.id) {
        None => create_group(groups, edited.clone()),
        Some(saved) => groups
            .iter()
            .map(|group| {
                if group.id == edited.id {
                    Group {
                        id: edited.id.clone(),
                        members: apply_member_changes(&saved.members, added_ids, removed_ids),
                    }
                } else {
                    group.clone()
                }
            })
            .collect(),
    }
}

/// The delete action's outcome: the kept groups, and whether the
/// selected group clears. The members stay; without groups left, a
/// filter such as Ungrouped ends too, so a later first group doesn't
/// bring it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteOutcome {
    pub kept: Vec<Group>,
    pub clear_active: bool,
}

pub fn delete_group(groups: &[Group], group_id: &str, active_id: Option<&str>) -> DeleteOutcome {
    let kept: Vec<Group> = groups
        .iter()
        .filter(|group| group.id != group_id)
        .cloned()
        .collect();
    let clear_active = active_id == Some(group_id) || kept.is_empty();
    DeleteOutcome { kept, clear_active }
}

/// Whether the delete action commits the cleared selection: only when
/// the update saved and the selection clears.
pub fn delete_clears_active(saved: bool, outcome: &DeleteOutcome) -> bool {
    saved && outcome.clear_active
}

/// The `setMember` action's saved groups: only this member changes in
/// the saved groups, so another window's edits stay. A group already
/// in the wanted state is left as it is.
pub fn set_member(groups: &[Group], group_id: &str, member_id: &str, included: bool) -> Vec<Group> {
    groups
        .iter()
        .map(|group| {
            if group.id != group_id || group.members.iter().any(|id| id == member_id) == included {
                return group.clone();
            }
            let members = if included {
                let mut members = group.members.clone();
                members.push(member_id.to_string());
                members
            } else {
                group
                    .members
                    .iter()
                    .filter(|id| id.as_str() != member_id)
                    .cloned()
                    .collect()
            };
            Group {
                id: group.id.clone(),
                members,
            }
        })
        .collect()
}

/// Whether `setMembers` can skip saving entirely: the group is in the
/// current list and every member already is as wanted. Saving nothing
/// would still count as an edit for sync. A group missing from the
/// list does not skip; the update then changes nothing.
pub fn set_members_is_noop(current: Option<&Group>, member_ids: &[String], included: bool) -> bool {
    match current {
        Some(group) => member_ids
            .iter()
            .all(|id| group.members.contains(id) == included),
        None => false,
    }
}

/// The `setMembers` action's saved groups: many members added or
/// removed in one save. Added members keep the payload's order
/// without duplicates; a group with nothing to change is left as is.
pub fn set_members(
    groups: &[Group],
    group_id: &str,
    member_ids: &[String],
    included: bool,
) -> Vec<Group> {
    groups
        .iter()
        .map(|group| {
            if group.id != group_id {
                return group.clone();
            }
            let changed: Vec<&String> = member_ids
                .iter()
                .filter(|id| group.members.contains(id) != included)
                .collect();
            if changed.is_empty() {
                return group.clone();
            }
            let members = if included {
                let mut members = group.members.clone();
                for id in changed {
                    if !members.contains(id) {
                        members.push(id.clone());
                    }
                }
                members
            } else {
                group
                    .members
                    .iter()
                    .filter(|id| !changed.contains(id))
                    .cloned()
                    .collect()
            };
            Group {
                id: group.id.clone(),
                members,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn active_group_storage_removes_or_sets() {
        assert_eq!(active_group_storage(None), ActiveGroupStorage::Remove);
        assert_eq!(
            active_group_storage(Some("g1")),
            ActiveGroupStorage::Set("g1")
        );
    }

    #[test]
    fn create_appends_and_reports_id_only_when_saved() {
        let groups = vec![Group::new("g1", &["a"])];
        let created = create_group(&groups, Group::new("g2", &[]));
        assert_eq!(created.len(), 2);
        assert_eq!(created[1].id, "g2");
        assert_eq!(created_group_id(true, "g2"), Some("g2"));
        assert_eq!(created_group_id(false, "g2"), None);
    }

    #[test]
    fn save_applies_only_the_editors_member_changes() {
        // Another window added "c" while "a" was being removed here.
        let saved = vec![Group::new("g1", &["a", "b", "c"]), Group::new("g2", &[])];
        let edited = Group::new("g1", &["b", "d"]);
        let result = save_group(&saved, &edited, &ids(&["d"]), &ids(&["a"]));
        assert_eq!(result[0].members, ids(&["b", "c", "d"]));
        assert_eq!(result[1], saved[1]);
        // Adding an already-kept member does not duplicate it.
        let result = save_group(&saved, &edited, &ids(&["b"]), &ids(&[]));
        assert_eq!(result[0].members, ids(&["a", "b", "c"]));
    }

    #[test]
    fn save_restores_a_group_deleted_elsewhere() {
        let saved = vec![Group::new("g2", &[])];
        let edited = Group::new("g1", &["a"]);
        let result = save_group(&saved, &edited, &ids(&[]), &ids(&[]));
        assert_eq!(result, vec![saved[0].clone(), edited]);
    }

    #[test]
    fn delete_clears_selection_of_deleted_or_last_group() {
        let groups = vec![Group::new("g1", &[]), Group::new("g2", &[])];
        let outcome = delete_group(&groups, "g1", Some("g1"));
        assert_eq!(outcome.kept, vec![groups[1].clone()]);
        assert!(outcome.clear_active);
        assert!(delete_clears_active(true, &outcome));
        assert!(!delete_clears_active(false, &outcome));

        let outcome = delete_group(&groups, "g1", Some("g2"));
        assert!(!outcome.clear_active);

        let outcome = delete_group(&groups[..1], "g1", None);
        assert!(outcome.kept.is_empty());
        assert!(outcome.clear_active);
    }

    #[test]
    fn set_member_changes_only_that_member() {
        let groups = vec![Group::new("g1", &["a"]), Group::new("g2", &["a"])];
        assert_eq!(
            set_member(&groups, "g1", "b", true)[0].members,
            ids(&["a", "b"])
        );
        assert_eq!(set_member(&groups, "g1", "a", true), groups);
        assert_eq!(set_member(&groups, "g1", "a", false)[0].members, ids(&[]));
        assert_eq!(set_member(&groups, "g1", "b", false), groups);
        assert_eq!(set_member(&groups, "missing", "b", true), groups);
        // The other group is untouched.
        assert_eq!(set_member(&groups, "g1", "b", true)[1], groups[1]);
    }

    #[test]
    fn set_members_skips_noop_and_dedupes_additions() {
        let group = Group::new("g1", &["a", "b"]);
        assert!(set_members_is_noop(Some(&group), &ids(&["a"]), true));
        assert!(set_members_is_noop(Some(&group), &ids(&["c"]), false));
        assert!(!set_members_is_noop(Some(&group), &ids(&["a", "c"]), true));
        assert!(!set_members_is_noop(None, &ids(&["a"]), true));

        let groups = vec![group];
        assert_eq!(
            set_members(&groups, "g1", &ids(&["c", "a", "c", "d"]), true)[0].members,
            ids(&["a", "b", "c", "d"])
        );
        assert_eq!(
            set_members(&groups, "g1", &ids(&["a", "c"]), false)[0].members,
            ids(&["b"])
        );
        assert_eq!(set_members(&groups, "g1", &ids(&["a"]), true), groups);
        assert_eq!(set_members(&groups, "missing", &ids(&["a"]), true), groups);
    }
}
