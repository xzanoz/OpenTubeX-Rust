//! Port of the pure decisions in
//! `src/renderer/components/FtSubscriptionGroupEditor/FtSubscriptionGroupEditor.vue`.
//!
//! Caller boundary: the store (the subscription root profile's channels,
//! the backend preference and Invidious instance URL, and the
//! save/create/delete dispatches), `youtubeImageUrlToInvidious`, the
//! locale collator that sorts the picker, translating labels, and
//! rendering `FtGroupEditor` stay with the caller. This module builds
//! the picker items, the show-in-all default, and the save plan. There
//! is no JavaScript unit test for this component; the tests follow the
//! source branches.

/// The name field's placeholder translation key.
pub const NAME_PLACEHOLDER_KEY: &str = "Tab Organizer.Icon Labels.Music";
/// The picker search label translation key.
pub const SEARCH_LABEL_KEY: &str = "Channels.Search bar placeholder";
/// The picker load-more label translation key.
pub const LOAD_MORE_LABEL_KEY: &str = "Channels.Load More Channels";
/// The empty-picker message translation key.
pub const EMPTY_MESSAGE_KEY: &str = "Channels.Empty";
/// The empty-picker icon.
pub const EMPTY_ICON: [&str; 2] = ["fas", "users"];
/// The delete prompt translation key, given the group name.
pub const DELETE_PROMPT_KEY: &str = "Subscription Groups.Delete Prompt";
/// The show-in-all toggle label translation key.
pub const SHOW_IN_ALL_LABEL_KEY: &str = "Subscription Groups.Show Channels in All";
/// The show-in-all toggle tooltip translation key.
pub const SHOW_IN_ALL_TOOLTIP_KEY: &str = "Subscription Groups.Show Channels in All Description";

/// A group icon (`GroupIcon`): a named icon or a custom emoji.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupIcon {
    Named(String),
    Emoji(String),
}

/// The group being edited; `None` in the functions below creates one.
/// `show_in_all` is `None` where the saved group omits it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionGroup {
    pub id: String,
    pub name: String,
    pub channel_ids: Vec<String>,
    pub show_in_all: Option<bool>,
}

/// The ids the editor starts with: the group's own, or the initial ids
/// for a new group (`group?.channelIds ?? initialChannelIds`).
pub fn initial_item_ids<'a>(
    group: Option<&'a SubscriptionGroup>,
    initial_channel_ids: &'a [String],
) -> &'a [String] {
    match group {
        Some(group) => &group.channel_ids,
        None => initial_channel_ids,
    }
}

/// The toggle's starting value (`props.group?.showInAll !== false`): on
/// unless the group explicitly turned it off, so a new group and a group
/// that omits the flag both start on.
pub fn initial_show_in_all(group: Option<&SubscriptionGroup>) -> bool {
    group.and_then(|group| group.show_in_all) != Some(false)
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

pub fn delete_prompt(group: Option<&SubscriptionGroup>) -> DeletePrompt {
    match group {
        None => DeletePrompt::Empty,
        Some(group) => DeletePrompt::Localized {
            key: DELETE_PROMPT_KEY,
            group_name: group.name.clone(),
        },
    }
}

/// The Invidious instance thumbnails are rewritten through, when the
/// backend preference is Invidious; any other backend keeps the
/// original thumbnail URLs.
pub fn thumbnail_instance_url<'a>(
    backend_preference: &str,
    current_invidious_instance_url: &'a str,
) -> Option<&'a str> {
    if backend_preference == "invidious" {
        Some(current_invidious_instance_url)
    } else {
        None
    }
}

/// One subscribed channel as the picker build reads it. `name` and
/// `handle` are `None` where the subscription omits them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelInput {
    pub id: String,
    pub name: Option<String>,
    pub thumbnail: String,
    pub handle: Option<String>,
}

/// One picker item, ready for its channel bubble. `search_text` carries
/// the handle under the name so searching finds either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelItem {
    pub id: String,
    pub name: String,
    pub handle: Option<String>,
    pub search_text: String,
    pub thumbnail: String,
}

/// The picker items before the caller's collator sort. A missing name
/// falls back to the channel id (an empty name stays empty), a missing
/// handle becomes `null`, and a truthy handle joins the search text.
/// With an instance URL, each thumbnail goes through the caller's
/// `youtubeImageUrlToInvidious` conversion.
pub fn channel_items(
    channels: &[ChannelInput],
    instance_url: Option<&str>,
    to_invidious: impl Fn(&str, &str) -> String,
) -> Vec<ChannelItem> {
    channels
        .iter()
        .map(|channel| {
            let name = channel.name.clone().unwrap_or_else(|| channel.id.clone());
            let search_text = match channel.handle.as_deref() {
                Some(handle) if !handle.is_empty() => format!("{name}\n{handle}"),
                _ => name.clone(),
            };
            let thumbnail = match instance_url {
                Some(instance_url) => to_invidious(&channel.thumbnail, instance_url),
                None => channel.thumbnail.clone(),
            };
            ChannelItem {
                id: channel.id.clone(),
                name,
                handle: channel.handle.clone(),
                search_text,
                thumbnail,
            }
        })
        .collect()
}

/// The fields `FtGroupEditor` hands to `save`, with the toggle's current
/// value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFields {
    pub name: String,
    pub icon: Option<GroupIcon>,
    pub item_ids: Vec<String>,
    pub added_ids: Vec<String>,
    pub removed_ids: Vec<String>,
    pub show_in_all: bool,
}

/// The group payload the store receives: the fields with the item ids
/// renamed to `channelIds`, and `showInAll` present only when off, so
/// the common case stores nothing extra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedGroup {
    pub name: String,
    pub icon: Option<GroupIcon>,
    pub channel_ids: Vec<String>,
    pub show_in_all: Option<bool>,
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

pub fn save_plan(group: Option<&SubscriptionGroup>, fields: SaveFields) -> SavePlan {
    let saved = SavedGroup {
        name: fields.name,
        icon: fields.icon,
        channel_ids: fields.item_ids,
        show_in_all: if fields.show_in_all {
            None
        } else {
            Some(false)
        },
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
pub fn remove_id(group: Option<&SubscriptionGroup>) -> Option<&str> {
    group.map(|group| group.id.as_str())
}

/// The emitted event names, in `defineEmits` order.
pub const EMITS: [&str; 2] = ["close", "created"];

#[cfg(test)]
mod tests {
    use super::*;

    fn group(show_in_all: Option<bool>) -> SubscriptionGroup {
        SubscriptionGroup {
            id: "g1".to_string(),
            name: "Music".to_string(),
            channel_ids: vec!["c1".to_string()],
            show_in_all,
        }
    }

    fn input(id: &str, name: Option<&str>, handle: Option<&str>) -> ChannelInput {
        ChannelInput {
            id: id.to_string(),
            name: name.map(|name| name.to_string()),
            thumbnail: format!("https://img.example/{id}.jpg"),
            handle: handle.map(|handle| handle.to_string()),
        }
    }

    #[test]
    fn initial_ids_come_from_the_group_or_the_prop() {
        let initial = vec!["c9".to_string()];
        assert_eq!(
            initial_item_ids(Some(&group(None)), &initial),
            ["c1".to_string()]
        );
        assert_eq!(initial_item_ids(None, &initial), ["c9".to_string()]);
    }

    #[test]
    fn show_in_all_starts_on_unless_explicitly_off() {
        assert!(initial_show_in_all(None));
        assert!(initial_show_in_all(Some(&group(None))));
        assert!(initial_show_in_all(Some(&group(Some(true)))));
        assert!(!initial_show_in_all(Some(&group(Some(false)))));
    }

    #[test]
    fn delete_prompt_is_empty_for_a_new_group() {
        assert_eq!(delete_prompt(None), DeletePrompt::Empty);
        assert_eq!(
            delete_prompt(Some(&group(None))),
            DeletePrompt::Localized {
                key: DELETE_PROMPT_KEY,
                group_name: "Music".to_string()
            }
        );
    }

    #[test]
    fn thumbnails_rewrite_only_on_the_invidious_backend() {
        assert_eq!(
            thumbnail_instance_url("invidious", "https://inv.example"),
            Some("https://inv.example")
        );
        assert_eq!(thumbnail_instance_url("local", "https://inv.example"), None);
        assert_eq!(
            thumbnail_instance_url("yattee", "https://inv.example"),
            None
        );
    }

    #[test]
    fn items_fall_back_to_the_id_and_index_the_handle() {
        let items = channel_items(
            &[
                input("c1", Some("Chan"), Some("@chan")),
                input("c2", None, None),
                input("c3", Some(""), Some("")),
                input("c4", None, Some("@four")),
            ],
            None,
            |thumbnail, _| thumbnail.to_string(),
        );
        assert_eq!(items[0].name, "Chan");
        assert_eq!(items[0].search_text, "Chan\n@chan");
        assert_eq!(items[0].handle.as_deref(), Some("@chan"));
        assert_eq!(items[1].name, "c2");
        assert_eq!(items[1].search_text, "c2");
        assert_eq!(items[1].handle, None);
        // An empty name and handle stay empty, and the handle adds nothing.
        assert_eq!(items[2].name, "");
        assert_eq!(items[2].search_text, "");
        assert_eq!(items[2].handle.as_deref(), Some(""));
        assert_eq!(items[3].search_text, "c4\n@four");
        assert_eq!(items[0].thumbnail, "https://img.example/c1.jpg");
    }

    #[test]
    fn items_rewrite_thumbnails_through_the_instance() {
        let items = channel_items(
            &[input("c1", Some("Chan"), None)],
            Some("https://inv.example"),
            |thumbnail, instance| format!("{instance}/vi?{thumbnail}"),
        );
        assert_eq!(
            items[0].thumbnail,
            "https://inv.example/vi?https://img.example/c1.jpg"
        );
    }

    fn fields(show_in_all: bool) -> SaveFields {
        SaveFields {
            name: "Music".to_string(),
            icon: Some(GroupIcon::Named("music".to_string())),
            item_ids: vec!["c1".to_string(), "c2".to_string()],
            added_ids: vec!["c2".to_string()],
            removed_ids: Vec::new(),
            show_in_all,
        }
    }

    #[test]
    fn saving_omits_show_in_all_while_it_is_on() {
        assert_eq!(
            save_plan(Some(&group(Some(false))), fields(true)),
            SavePlan::SaveExisting {
                id: "g1".to_string(),
                group: SavedGroup {
                    name: "Music".to_string(),
                    icon: Some(GroupIcon::Named("music".to_string())),
                    channel_ids: vec!["c1".to_string(), "c2".to_string()],
                    show_in_all: None,
                },
                added_ids: vec!["c2".to_string()],
                removed_ids: Vec::new(),
            }
        );
    }

    #[test]
    fn saving_stores_show_in_all_false_when_off() {
        let SavePlan::Create { group } = save_plan(None, fields(false)) else {
            panic!("a new group creates");
        };
        assert_eq!(group.show_in_all, Some(false));
        assert_eq!(group.channel_ids, ["c1", "c2"]);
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
        assert_eq!(remove_id(Some(&group(None))), Some("g1"));
        assert_eq!(remove_id(None), None);
        assert_eq!(EMITS, ["close", "created"]);
        assert_eq!(EMPTY_ICON, ["fas", "users"]);
    }
}
