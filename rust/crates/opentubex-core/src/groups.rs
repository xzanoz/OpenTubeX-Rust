//! Helpers shared by subscription and playlist groups, ported from
//! `src/renderer/helpers/groups.js` (with the tab group icons it imports
//! from `src/tabGroupIcons.js` inlined).
//!
//! Loosely typed values arrive as the small enums below; a locale collator
//! arrives as a comparison closure. The unit tests mirror the group cases
//! in `tests/unit/subscription-groups.test.mjs` and
//! `tests/unit/playlist-groups.test.mjs`.

use std::cmp::Ordering;

/// The tab group icons, except the default one that stands for the tab
/// organizer.
pub const GROUP_ICONS: &[&str] = &[
    "folder-open",
    "bookmark",
    "heart",
    "film",
    "gamepad",
    "flask",
    "palette",
    "globe",
    "podcast",
    "clock",
    "puzzle-piece",
    "users",
    "chart-line",
    "calendar-days",
    "images",
    "headphones",
    "newspaper",
    "graduation-cap",
    "book-open",
    "lightbulb",
    "code",
    "smartphone",
    "rocket",
    "landmark",
    "language",
    "futbol",
    "person-running",
    "heart-pulse",
    "utensils",
    "leaf",
    "car",
    "house",
    "wrench",
    "camera",
    "tv",
    "face-smile",
    "skull",
    "fire",
    "shirt",
    "cart-shopping",
    "money-check-dollar",
];

/// Long enough for any single emoji, such as flags and ZWJ sequences.
/// Counted in UTF-16 code units, as JavaScript string length is.
pub const MAX_EMOJI_LENGTH: usize = 32;

/// A group icon as it arrives from sync or a settings import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawGroupIcon {
    /// A string value, a [`GROUP_ICONS`] name when known.
    Named(String),
    /// A record value such as `{ type: 'emoji', value }`; `value` is `None`
    /// when it is missing or not a string.
    Typed { kind: String, value: Option<String> },
    /// Anything else.
    Other,
}

/// A [`GROUP_ICONS`] value or a custom emoji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupIcon {
    Named(String),
    Emoji(String),
}

/// Keeps a known icon or a custom emoji, drops anything else.
pub fn normalize_group_icon(icon: Option<&RawGroupIcon>) -> Option<GroupIcon> {
    match icon {
        Some(RawGroupIcon::Named(name)) if GROUP_ICONS.contains(&name.as_str()) => {
            Some(GroupIcon::Named(name.clone()))
        }
        Some(RawGroupIcon::Typed { kind, value }) if kind == "emoji" => value
            .as_ref()
            .filter(|value| !value.is_empty() && value.encode_utf16().count() <= MAX_EMOJI_LENGTH)
            .map(|value| GroupIcon::Emoji(value.clone())),
        _ => None,
    }
}

/// The icon prop for FtIcon: a `['fas', name]` pair or the emoji record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupIconProp {
    Fas(String),
    Emoji(String),
}

pub fn group_icon_prop(icon: Option<&GroupIcon>) -> Option<GroupIconProp> {
    icon.map(|icon| match icon {
        GroupIcon::Named(name) => GroupIconProp::Fas(name.clone()),
        GroupIcon::Emoji(value) => GroupIconProp::Emoji(value.clone()),
    })
}

/// One ID as it arrives, a string or anything else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawId {
    Str(String),
    Other,
}

/// The non-empty string IDs, deduplicated in first-seen order. A non-array
/// value (`None`) has none.
pub fn normalize_ids(value: Option<&[RawId]>) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in value.into_iter().flatten() {
        if let RawId::Str(id) = id {
            if !id.is_empty() && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// Applies an editor's membership changes to the saved members, so members
/// another window or device changed meanwhile stay as they are.
pub fn apply_member_changes(
    saved_ids: &[String],
    added_ids: &[String],
    removed_ids: &[String],
) -> Vec<String> {
    let kept: Vec<String> = saved_ids
        .iter()
        .filter(|id| !removed_ids.contains(id))
        .cloned()
        .collect();
    let added: Vec<String> = added_ids
        .iter()
        .filter(|id| !kept.contains(id))
        .cloned()
        .collect();
    kept.into_iter().chain(added).collect()
}

/// A group as it arrives, with the fields its kind adds in `fields`.
#[derive(Debug, Clone, PartialEq)]
pub struct RawGroup<F> {
    pub id: Option<String>,
    pub name: Option<String>,
    pub icon: Option<RawGroupIcon>,
    pub fields: F,
}

/// A well-formed group: trimmed name, normalized icon, and the fields its
/// kind normalized.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedGroup<T> {
    pub id: String,
    pub name: String,
    pub icon: Option<GroupIcon>,
    pub fields: T,
}

/// Groups arrive from sync and settings imports, so only well-formed ones
/// are used: a non-empty, unseen, unreserved string ID and a name that is
/// not blank. A non-array value (`None`) has none.
pub fn normalize_groups<F, T>(
    value: Option<Vec<RawGroup<F>>>,
    normalize_fields: impl Fn(&F) -> T,
    is_reserved_id: impl Fn(&str) -> bool,
) -> Vec<NormalizedGroup<T>> {
    let mut ids: Vec<String> = Vec::new();
    let mut groups = Vec::new();
    for group in value.into_iter().flatten() {
        let (Some(id), Some(name)) = (group.id, group.name) else {
            continue;
        };
        if id.is_empty() || ids.contains(&id) || is_reserved_id(&id) || name.trim().is_empty() {
            continue;
        }
        ids.push(id.clone());
        groups.push(NormalizedGroup {
            id,
            name: name.trim().to_string(),
            icon: normalize_group_icon(group.icon.as_ref()),
            fields: normalize_fields(&group.fields),
        });
    }
    groups
}

/// The groups sorted by name with the caller's collator, stably, leaving
/// the input order of equal names.
pub fn sort_groups_by_name<T>(
    mut groups: Vec<T>,
    name: impl Fn(&T) -> &str,
    compare: impl Fn(&str, &str) -> Ordering,
) -> Vec<T> {
    groups.sort_by(|a, b| compare(name(a), name(b)));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> RawGroupIcon {
        RawGroupIcon::Named(name.to_string())
    }

    fn emoji(value: &str) -> RawGroupIcon {
        RawGroupIcon::Typed {
            kind: "emoji".to_string(),
            value: Some(value.to_string()),
        }
    }

    #[test]
    fn synced_group_icons_keep_known_icons_and_custom_emojis() {
        // Mirrors the subscription-groups test, Scotland flag included: its
        // 14 UTF-16 units fit, 33 of anything do not.
        let icons = [
            named("newspaper"),
            emoji("🏴󠁧󠁢󠁳󠁣󠁴󠁿"),
            named("layer-group"),
            named("unknown-icon"),
            emoji(""),
            emoji(&"x".repeat(33)),
            RawGroupIcon::Typed {
                kind: "image".to_string(),
                value: Some("data:image/png;base64,".to_string()),
            },
        ];
        let normalized: Vec<_> = icons
            .iter()
            .map(|icon| normalize_group_icon(Some(icon)))
            .collect();
        assert_eq!(
            normalized,
            [
                Some(GroupIcon::Named("newspaper".to_string())),
                Some(GroupIcon::Emoji("🏴󠁧󠁢󠁳󠁣󠁴󠁿".to_string())),
                None,
                None,
                None,
                None,
                None,
            ]
        );
        assert_eq!(normalize_group_icon(None), None);
        assert_eq!(
            group_icon_prop(normalized[0].as_ref()),
            Some(GroupIconProp::Fas("newspaper".to_string()))
        );
        assert_eq!(
            group_icon_prop(normalized[1].as_ref()),
            Some(GroupIconProp::Emoji("🏴󠁧󠁢󠁳󠁣󠁴󠁿".to_string()))
        );
        assert_eq!(group_icon_prop(None), None);
    }

    #[test]
    fn ids_keep_only_non_empty_strings_once() {
        // Mirrors the playlist-groups case `['a', 'a', '', 3, 'PLb']`.
        let ids = [
            RawId::Str("a".to_string()),
            RawId::Str("a".to_string()),
            RawId::Str(String::new()),
            RawId::Other,
            RawId::Str("PLb".to_string()),
        ];
        assert_eq!(normalize_ids(Some(&ids)), ["a", "PLb"]);
        assert_eq!(normalize_ids(None), Vec::<String>::new());
    }

    #[test]
    fn member_changes_keep_members_changed_meanwhile() {
        let strings = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        assert_eq!(
            apply_member_changes(
                &strings(&["a", "b", "c"]),
                &strings(&["c", "d"]),
                &strings(&["b"])
            ),
            strings(&["a", "c", "d"])
        );
        // Added IDs are only checked against the kept members, as in JS.
        assert_eq!(
            apply_member_changes(&strings(&[]), &strings(&["x", "x"]), &strings(&[])),
            strings(&["x", "x"])
        );
    }

    #[test]
    fn only_well_formed_groups_are_used() {
        let group = |id: Option<&str>, name: Option<&str>| RawGroup {
            id: id.map(str::to_string),
            name: name.map(str::to_string),
            icon: Some(named("headphones")),
            fields: 1,
        };
        let groups = normalize_groups(
            Some(vec![
                group(Some("music"), Some(" Music ")),
                group(Some("music"), Some("Duplicate")),
                group(Some(""), Some("No id")),
                group(None, Some("Missing id")),
                group(Some("blank"), Some("   ")),
                group(Some("reserved"), Some("Reserved")),
                group(Some("videos"), Some("Videos")),
            ]),
            |fields| fields + 1,
            |id| id == "reserved",
        );
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].id, "music");
        assert_eq!(groups[0].name, "Music");
        assert_eq!(
            groups[0].icon,
            Some(GroupIcon::Named("headphones".to_string()))
        );
        assert_eq!(groups[0].fields, 2);
        assert_eq!(groups[1].id, "videos");
        assert!(normalize_groups::<(), ()>(None, |_| (), |_| false).is_empty());
    }

    #[test]
    fn groups_sort_by_name_with_the_collator() {
        let groups = vec![("banana", 1), ("Apple", 2), ("apple", 3)];
        let sorted = sort_groups_by_name(
            groups,
            |group| group.0,
            |a, b| a.to_lowercase().cmp(&b.to_lowercase()),
        );
        // Stable: the two apples keep their input order.
        assert_eq!(sorted, [("Apple", 2), ("apple", 3), ("banana", 1)]);
    }
}
