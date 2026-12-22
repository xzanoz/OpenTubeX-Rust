//! Port of the pure decisions in
//! `src/renderer/components/FtPlaylistGroupEditor/FtPlaylistGroupEditor.vue`.
//!
//! Caller boundary: the store (the user's playlists, the saved-playlist
//! bookmarks and their validity/list-data conversion, `playlistGroupKey`,
//! and the save/create/delete dispatches), the locale collator that sorts
//! the picker, translating labels, and rendering `FtGroupEditor` stay
//! with the caller, which passes the playlists in the original's
//! concatenation order (own playlists first, then bookmarks). This module
//! builds the picker items, the checkbox selection sync, and the save
//! plan. There is no JavaScript unit test for this component; the tests
//! follow the source branches.

/// The name field's placeholder translation key.
pub const NAME_PLACEHOLDER_KEY: &str = "Tab Organizer.Icon Labels.Music";
/// The picker search label translation key.
pub const SEARCH_LABEL_KEY: &str = "User Playlists.Search bar placeholder";
/// The picker load-more label translation key.
pub const LOAD_MORE_LABEL_KEY: &str = "User Playlists.Load More Playlists";
/// The empty-picker message translation key.
pub const EMPTY_MESSAGE_KEY: &str =
    "User Playlists['You have no playlists. Click on the create new playlist button to create a new one.']";
/// The empty-picker icon.
pub const EMPTY_ICON: [&str; 2] = ["fas", "list"];
/// The delete prompt translation key, given the group name.
pub const DELETE_PROMPT_KEY: &str = "User Playlists.Playlist Groups.Delete Prompt";

/// A group icon (`GroupIcon`): a named icon or a custom emoji.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupIcon {
    Named(String),
    Emoji(String),
}

/// The group being edited; `None` in the functions below creates one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistGroup {
    pub id: String,
    pub name: String,
    pub playlist_ids: Vec<String>,
}

/// The ids the editor starts with: the group's own, or the initial ids
/// for a new group (`group?.playlistIds ?? initialPlaylistIds`).
pub fn initial_item_ids<'a>(
    group: Option<&'a PlaylistGroup>,
    initial_playlist_ids: &'a [String],
) -> &'a [String] {
    match group {
        Some(group) => &group.playlist_ids,
        None => initial_playlist_ids,
    }
}

/// The delete prompt: empty for a new group, otherwise the localized
/// prompt naming the group. The caller translates the key with the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeletePrompt {
    Empty,
    Localized {
        key: &'static str,
        group_name: String,
    },
}

pub fn delete_prompt(group: Option<&PlaylistGroup>) -> DeletePrompt {
    match group {
        None => DeletePrompt::Empty,
        Some(group) => DeletePrompt::Localized {
            key: DELETE_PROMPT_KEY,
            group_name: group.name.clone(),
        },
    }
}

/// One playlist as the picker build reads it: the group key the caller
/// computed, the name (`None` where `playlistName` is not a string), and
/// the author (`None` where absent).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistInput {
    pub key: String,
    pub name: Option<String>,
    pub author: Option<String>,
}

/// One picker item. `search_text` carries the author under the name so
/// searching finds either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistItem {
    pub id: String,
    pub name: String,
    pub search_text: String,
}

/// The picker items before the caller's collator sort: playlists without
/// a string name are dropped, and a truthy author joins the search text.
pub fn playlist_items(playlists: &[PlaylistInput]) -> Vec<PlaylistItem> {
    playlists
        .iter()
        .filter_map(|playlist| {
            let name = playlist.name.as_ref()?;
            let search_text = match playlist.author.as_deref() {
                Some(author) if !author.is_empty() => format!("{name}\n{author}"),
                _ => name.clone(),
            };
            Some(PlaylistItem {
                id: playlist.key.clone(),
                name: name.clone(),
                search_text,
            })
        })
        .collect()
}

/// The checkbox list's labels, values, and checked values for the listed
/// items, each in item order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerSelection {
    pub labels: Vec<String>,
    pub values: Vec<String>,
    pub model_value: Vec<String>,
}

pub fn picker_selection(
    items: &[PlaylistItem],
    is_selected: impl Fn(&str) -> bool,
) -> PickerSelection {
    PickerSelection {
        labels: items.iter().map(|item| item.name.clone()).collect(),
        values: items.iter().map(|item| item.id.clone()).collect(),
        model_value: items
            .iter()
            .filter(|item| is_selected(&item.id))
            .map(|item| item.id.clone())
            .collect(),
    }
}

/// `updateSelection`: the ids to toggle so the listed items match the
/// checked ids, in item order. Only listed items toggle, so a selection
/// outside the current page of items is left alone; a duplicated item
/// toggles once per occurrence, as in the original loop.
pub fn update_selection(
    items: &[PlaylistItem],
    checked_ids: &[String],
    is_selected: impl Fn(&str) -> bool,
) -> Vec<String> {
    items
        .iter()
        .filter(|item| checked_ids.contains(&item.id) != is_selected(&item.id))
        .map(|item| item.id.clone())
        .collect()
}

/// The fields `FtGroupEditor` hands to `save`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFields {
    pub name: String,
    pub icon: Option<GroupIcon>,
    pub item_ids: Vec<String>,
    pub added_ids: Vec<String>,
    pub removed_ids: Vec<String>,
}

/// The group payload the store receives: the fields with the item ids
/// renamed to `playlistIds`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedGroup {
    pub name: String,
    pub icon: Option<GroupIcon>,
    pub playlist_ids: Vec<String>,
}

/// What `save` dispatches: an existing group saves under its id with the
/// membership changes; a new group is created from the payload alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavePlan {
    SaveExisting {
        id: String,
        group: SavedGroup,
        added_ids: Vec<String>,
        removed_ids: Vec<String>,
    },
    Create {
        group: SavedGroup,
    },
}

pub fn save_plan(group: Option<&PlaylistGroup>, fields: SaveFields) -> SavePlan {
    let saved = SavedGroup {
        name: fields.name,
        icon: fields.icon,
        playlist_ids: fields.item_ids,
    };
    match group {
        Some(group) => SavePlan::SaveExisting {
            id: group.id.clone(),
            group: saved,
            added_ids: fields.added_ids,
            removed_ids: fields.removed_ids,
        },
        None => SavePlan::Create { group: saved },
    }
}

/// The outcome of creating a group: a `null` id from the store fails the
/// save with no `created` event; an id emits `created` with it and the
/// save succeeds. The caller returns `succeeded` to the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateOutcome {
    pub succeeded: bool,
    pub created_id: Option<String>,
}

pub fn create_outcome(created_id: Option<String>) -> CreateOutcome {
    match created_id {
        None => CreateOutcome {
            succeeded: false,
            created_id: None,
        },
        Some(id) => CreateOutcome {
            succeeded: true,
            created_id: Some(id),
        },
    }
}

/// The id `remove` deletes. The original reads `props.group.id`
/// unconditionally, so the caller only calls this for an existing group.
pub fn remove_id(group: Option<&PlaylistGroup>) -> Option<&str> {
    group.map(|group| group.id.as_str())
}

/// The emitted event names, in `defineEmits` order.
pub const EMITS: [&str; 2] = ["close", "created"];

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> PlaylistGroup {
        PlaylistGroup {
            id: "g1".to_string(),
            name: "Chill".to_string(),
            playlist_ids: vec!["p1".to_string(), "p2".to_string()],
        }
    }

    fn input(key: &str, name: Option<&str>, author: Option<&str>) -> PlaylistInput {
        PlaylistInput {
            key: key.to_string(),
            name: name.map(|name| name.to_string()),
            author: author.map(|author| author.to_string()),
        }
    }

    #[test]
    fn initial_ids_come_from_the_group_or_the_prop() {
        let initial = vec!["p9".to_string()];
        assert_eq!(
            initial_item_ids(Some(&group()), &initial),
            ["p1".to_string(), "p2".to_string()]
        );
        assert_eq!(initial_item_ids(None, &initial), ["p9".to_string()]);
        assert!(initial_item_ids(None, &[]).is_empty());
    }

    #[test]
    fn delete_prompt_is_empty_for_a_new_group() {
        assert_eq!(delete_prompt(None), DeletePrompt::Empty);
        assert_eq!(
            delete_prompt(Some(&group())),
            DeletePrompt::Localized {
                key: DELETE_PROMPT_KEY,
                group_name: "Chill".to_string()
            }
        );
    }

    #[test]
    fn items_drop_nameless_playlists_and_index_the_author() {
        let items = playlist_items(&[
            input("p1", Some("Mix"), Some("DJ")),
            input("p2", None, Some("DJ")),
            input("p3", Some("Solo"), None),
            input("p4", Some("Quiet"), Some("")),
            input("p5", Some(""), Some("DJ")),
        ]);
        assert_eq!(
            items,
            [
                PlaylistItem {
                    id: "p1".to_string(),
                    name: "Mix".to_string(),
                    search_text: "Mix\nDJ".to_string(),
                },
                PlaylistItem {
                    id: "p3".to_string(),
                    name: "Solo".to_string(),
                    search_text: "Solo".to_string(),
                },
                PlaylistItem {
                    id: "p4".to_string(),
                    name: "Quiet".to_string(),
                    search_text: "Quiet".to_string(),
                },
                // An empty-string name is still a string and is kept.
                PlaylistItem {
                    id: "p5".to_string(),
                    name: String::new(),
                    search_text: "\nDJ".to_string(),
                },
            ]
        );
    }

    #[test]
    fn picker_selection_lists_labels_values_and_checked() {
        let items = playlist_items(&[
            input("p1", Some("Mix"), None),
            input("p2", Some("Solo"), None),
        ]);
        let selection = picker_selection(&items, |id| id == "p2");
        assert_eq!(selection.labels, ["Mix", "Solo"]);
        assert_eq!(selection.values, ["p1", "p2"]);
        assert_eq!(selection.model_value, ["p2"]);
    }

    #[test]
    fn update_selection_toggles_only_the_differences() {
        let items = playlist_items(&[
            input("p1", Some("A"), None),
            input("p2", Some("B"), None),
            input("p3", Some("C"), None),
        ]);
        // p1 stays checked, p2 unchecks, p3 checks.
        let toggles = update_selection(&items, &["p1".to_string(), "p3".to_string()], |id| {
            id == "p1" || id == "p2"
        });
        assert_eq!(toggles, ["p2", "p3"]);
        // Checked ids outside the listed items toggle nothing.
        let toggles = update_selection(&items, &["elsewhere".to_string()], |_| false);
        assert!(toggles.is_empty());
    }

    fn fields() -> SaveFields {
        SaveFields {
            name: "Chill".to_string(),
            icon: Some(GroupIcon::Emoji("🎧".to_string())),
            item_ids: vec!["p1".to_string()],
            added_ids: vec!["p1".to_string()],
            removed_ids: vec!["p2".to_string()],
        }
    }

    #[test]
    fn saving_an_existing_group_keeps_its_id_and_changes() {
        assert_eq!(
            save_plan(Some(&group()), fields()),
            SavePlan::SaveExisting {
                id: "g1".to_string(),
                group: SavedGroup {
                    name: "Chill".to_string(),
                    icon: Some(GroupIcon::Emoji("🎧".to_string())),
                    playlist_ids: vec!["p1".to_string()],
                },
                added_ids: vec!["p1".to_string()],
                removed_ids: vec!["p2".to_string()],
            }
        );
    }

    #[test]
    fn saving_a_new_group_creates_from_the_payload_alone() {
        assert_eq!(
            save_plan(None, fields()),
            SavePlan::Create {
                group: SavedGroup {
                    name: "Chill".to_string(),
                    icon: Some(GroupIcon::Emoji("🎧".to_string())),
                    playlist_ids: vec!["p1".to_string()],
                }
            }
        );
    }

    #[test]
    fn a_null_created_id_fails_without_emitting() {
        assert_eq!(
            create_outcome(None),
            CreateOutcome {
                succeeded: false,
                created_id: None
            }
        );
        assert_eq!(
            create_outcome(Some("g2".to_string())),
            CreateOutcome {
                succeeded: true,
                created_id: Some("g2".to_string())
            }
        );
    }

    #[test]
    fn remove_targets_the_existing_group() {
        assert_eq!(remove_id(Some(&group())), Some("g1"));
        assert_eq!(remove_id(None), None);
        assert_eq!(EMITS, ["close", "created"]);
        assert_eq!(EMPTY_ICON, ["fas", "list"]);
    }
}
