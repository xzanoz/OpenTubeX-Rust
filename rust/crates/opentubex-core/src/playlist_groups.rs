//! Port of `src/renderer/helpers/playlist-groups.js` (plus the
//! `addPlaylistKeyToGroups` store action in
//! `src/renderer/store/modules/playlist-groups.js`, whose decision is pure).
//! Tests mirror `tests/unit/playlist-groups.test.mjs`.
//! The caller owns Vuex/storage/sync: it hands raw synced values in as
//! [`RawPlaylistGroup`]s and persists what comes back. Values of the wrong
//! type cannot be represented beyond the `Option`/`RawId` markers, so
//! dropping non-object entries is left to whoever builds the raw structs.

use std::collections::HashSet;

/// Selects the playlists that are in no group; it can't name a group.
pub const UNGROUPED_PLAYLIST_GROUP_ID: &str = "ungrouped";

/// `GROUP_ICONS` from `src/renderer/helpers/groups.js`: the tab group icons
/// except the default one that stands for the tab organizer.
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
/// The JavaScript check counts UTF-16 code units; this counts `char`s,
/// which only differs for astral characters near the limit.
pub const MAX_EMOJI_LENGTH: usize = 32;

/// A group icon as it may arrive from sync or a settings import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawGroupIcon {
    Named(String),
    Emoji(String),
    Other,
}

/// A validated group icon: a [`GROUP_ICONS`] value or a custom emoji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupIcon {
    Named(String),
    Emoji(String),
}

fn normalize_group_icon(icon: Option<&RawGroupIcon>) -> Option<GroupIcon> {
    match icon {
        Some(RawGroupIcon::Named(name)) if GROUP_ICONS.contains(&name.as_str()) => {
            Some(GroupIcon::Named(name.clone()))
        }
        Some(RawGroupIcon::Emoji(value))
            if !value.is_empty() && value.chars().count() <= MAX_EMOJI_LENGTH =>
        {
            Some(GroupIcon::Emoji(value.clone()))
        }
        _ => None,
    }
}

/// One entry of a raw `playlistIds` list; non-strings are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawId {
    Text(String),
    Other,
}

/// A playlist group as it may arrive: any field can be absent or mistyped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawPlaylistGroup {
    pub id: Option<String>,
    pub name: Option<String>,
    /// `None` when absent or not an array.
    pub playlist_ids: Option<Vec<RawId>>,
    pub icon: Option<RawGroupIcon>,
}

/// A well-formed playlist group. Removed playlists stay in `playlist_ids`,
/// as other devices may still have them, and saving a playlist again
/// brings back its groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistGroup {
    pub id: String,
    pub name: String,
    pub playlist_ids: Vec<String>,
    pub icon: Option<GroupIcon>,
}

fn normalize_ids(value: Option<&[RawId]>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for id in value.into_iter().flatten() {
        if let RawId::Text(text) = id {
            if !text.is_empty() && seen.insert(text.clone()) {
                ids.push(text.clone());
            }
        }
    }
    ids
}

/// Groups arrive from sync and settings imports, so only well-formed ones
/// are used: unique non-empty IDs (never [`UNGROUPED_PLAYLIST_GROUP_ID`]),
/// a non-blank name (trimmed), and unique non-empty playlist keys.
pub fn normalize_playlist_groups(value: Option<&[RawPlaylistGroup]>) -> Vec<PlaylistGroup> {
    let mut ids = HashSet::new();
    let mut groups = Vec::new();
    for group in value.into_iter().flatten() {
        let (Some(id), Some(name)) = (&group.id, &group.name) else {
            continue;
        };
        if id.is_empty()
            || id == UNGROUPED_PLAYLIST_GROUP_ID
            || ids.contains(id)
            || name.trim().is_empty()
        {
            continue;
        }
        ids.insert(id.clone());
        groups.push(PlaylistGroup {
            id: id.clone(),
            name: name.trim().to_string(),
            playlist_ids: normalize_ids(group.playlist_ids.as_deref()),
            icon: normalize_group_icon(group.icon.as_ref()),
        });
    }
    groups
}

/// The YouTube identity of a playlist synced from a YouTube account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YouTubePlaylistRef {
    pub account_key: String,
    pub playlist_id: String,
}

/// The key that names a playlist in groups. Playlists synced from a
/// YouTube account get another ID on each device, so their account and
/// YouTube playlist name them instead.
pub fn playlist_group_key(
    id: Option<&str>,
    playlist_id: Option<&str>,
    youtube: Option<&YouTubePlaylistRef>,
) -> Option<String> {
    match youtube {
        Some(youtube) => Some(format!(
            "youtube:{}:{}",
            youtube.account_key, youtube.playlist_id
        )),
        None => id.or(playlist_id).map(str::to_string),
    }
}

/// The playlists in a group, in playlist order. `None` (all playlists) and
/// an unknown group ID both return every playlist, as does the
/// JavaScript original; [`UNGROUPED_PLAYLIST_GROUP_ID`] returns the
/// playlists of no group.
pub fn filter_playlists_by_group<'a, T>(
    playlists: &'a [T],
    get_key: impl Fn(&T) -> String,
    group_id: Option<&str>,
    groups: &[PlaylistGroup],
) -> Vec<&'a T> {
    let Some(group_id) = group_id else {
        return playlists.iter().collect();
    };
    if group_id == UNGROUPED_PLAYLIST_GROUP_ID {
        let grouped: HashSet<&str> = groups
            .iter()
            .flat_map(|group| group.playlist_ids.iter().map(String::as_str))
            .collect();
        return playlists
            .iter()
            .filter(|playlist| !grouped.contains(get_key(playlist).as_str()))
            .collect();
    }
    let Some(group) = groups.iter().find(|group| group.id == group_id) else {
        return playlists.iter().collect();
    };
    let playlist_ids: HashSet<&str> = group.playlist_ids.iter().map(String::as_str).collect();
    playlists
        .iter()
        .filter(|playlist| playlist_ids.contains(get_key(playlist).as_str()))
        .collect()
}

/// Adds a playlist's new key to the groups that hold its old key, which
/// stays for the devices that still use it. Checked against the saved
/// groups, as another window may have just added the old key. Returns
/// `None` when nothing changes, so the caller writes nothing.
pub fn add_playlist_key_to_groups(
    saved: &[RawPlaylistGroup],
    from_key: &str,
    to_key: &str,
) -> Option<Vec<PlaylistGroup>> {
    let groups = normalize_playlist_groups(Some(saved));
    let joins = |group: &PlaylistGroup| {
        group.playlist_ids.iter().any(|id| id == from_key)
            && !group.playlist_ids.iter().any(|id| id == to_key)
    };
    if !groups.iter().any(joins) {
        return None;
    }
    Some(
        groups
            .into_iter()
            .map(|mut group| {
                if joins(&group) {
                    group.playlist_ids.push(to_key.to_string());
                }
                group
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(id: &str, name: &str, playlist_ids: Option<Vec<RawId>>) -> RawPlaylistGroup {
        RawPlaylistGroup {
            id: Some(id.to_string()),
            name: Some(name.to_string()),
            playlist_ids,
            icon: None,
        }
    }

    fn text_ids(ids: &[&str]) -> Option<Vec<RawId>> {
        Some(ids.iter().map(|id| RawId::Text(id.to_string())).collect())
    }

    #[test]
    fn synced_playlist_groups_keep_only_well_formed_entries_and_unique_playlist_keys() {
        let mut music = raw(
            "music",
            " Music ",
            Some(vec![
                RawId::Text("a".into()),
                RawId::Text("a".into()),
                RawId::Text(String::new()),
                RawId::Other,
                RawId::Text("PLb".into()),
            ]),
        );
        music.icon = Some(RawGroupIcon::Named("headphones".into()));
        let groups = normalize_playlist_groups(Some(&[
            music,
            raw("music", "Duplicate ID", text_ids(&[])),
            // The Ungrouped filter's ID can't name a group.
            raw(UNGROUPED_PLAYLIST_GROUP_ID, "Ungrouped", text_ids(&["c"])),
            raw("empty", "Empty", None),
            // A channel group's channelIds are not playlist keys.
            raw("channels", "Channels", None),
            RawPlaylistGroup::default(),
        ]));
        assert_eq!(
            groups,
            [
                PlaylistGroup {
                    id: "music".into(),
                    name: "Music".into(),
                    playlist_ids: vec!["a".into(), "PLb".into()],
                    icon: Some(GroupIcon::Named("headphones".into())),
                },
                PlaylistGroup {
                    id: "empty".into(),
                    name: "Empty".into(),
                    playlist_ids: vec![],
                    icon: None,
                },
                PlaylistGroup {
                    id: "channels".into(),
                    name: "Channels".into(),
                    playlist_ids: vec![],
                    icon: None,
                },
            ]
        );
        assert!(normalize_playlist_groups(None).is_empty());
    }

    #[test]
    fn playlist_groups_filter_by_group_and_ungrouped_shows_the_playlists_of_no_group() {
        // (id, playlistId) pairs, as local and saved playlists carry them.
        let playlists = [
            (Some("a"), None),
            (None, Some("PLb")),
            (Some("c"), None),
            (Some("d"), None),
        ];
        let key = |playlist: &(Option<&str>, Option<&str>)| {
            playlist_group_key(playlist.0, playlist.1, None).unwrap()
        };
        let groups = vec![
            PlaylistGroup {
                id: "music".into(),
                name: "Music".into(),
                playlist_ids: vec!["d".into(), "PLb".into(), "gone".into()],
                icon: None,
            },
            PlaylistGroup {
                id: "study".into(),
                name: "Study".into(),
                playlist_ids: vec!["PLb".into()],
                icon: None,
            },
        ];
        let keys = |filtered: Vec<&(Option<&str>, Option<&str>)>| {
            filtered
                .iter()
                .map(|playlist| key(playlist))
                .collect::<Vec<_>>()
        };

        assert_eq!(
            keys(filter_playlists_by_group(&playlists, key, None, &groups)),
            ["a", "PLb", "c", "d"]
        );
        assert_eq!(
            keys(filter_playlists_by_group(
                &playlists,
                key,
                Some("music"),
                &groups
            )),
            ["PLb", "d"]
        );
        assert_eq!(
            keys(filter_playlists_by_group(
                &playlists,
                key,
                Some(UNGROUPED_PLAYLIST_GROUP_ID),
                &groups
            )),
            ["a", "c"]
        );
        // Every playlist is ungrouped again once its groups are deleted.
        assert_eq!(
            keys(filter_playlists_by_group(
                &playlists,
                key,
                Some(UNGROUPED_PLAYLIST_GROUP_ID),
                &[]
            )),
            ["a", "PLb", "c", "d"]
        );
    }

    #[test]
    fn playlists_synced_from_a_youtube_account_keep_their_group_key_on_every_device() {
        let youtube = YouTubePlaylistRef {
            account_key: "account".into(),
            playlist_id: "PLa".into(),
        };
        // Each device saves the synced playlist under its own ID.
        assert_eq!(
            playlist_group_key(Some("device-1"), None, Some(&youtube)),
            playlist_group_key(Some("device-2"), None, Some(&youtube))
        );
        assert_eq!(
            playlist_group_key(Some("device-1"), None, Some(&youtube)).as_deref(),
            Some("youtube:account:PLa")
        );
        assert_eq!(
            playlist_group_key(Some("local"), None, None).as_deref(),
            Some("local")
        );
        assert_eq!(
            playlist_group_key(None, Some("PLsaved"), None).as_deref(),
            Some("PLsaved")
        );
    }

    #[test]
    fn a_playlist_kept_after_youtube_sync_ends_joins_the_groups_of_its_youtube_key() {
        // Another window saved the YouTube key, which this window's store
        // doesn't show yet; the decision runs on the saved groups.
        let saved = [
            raw("music", "Music", text_ids(&["youtube:account:PLa"])),
            raw("other", "Other", text_ids(&[])),
        ];
        let next = add_playlist_key_to_groups(&saved, "youtube:account:PLa", "local")
            .expect("the kept playlist joins the music group");
        let playlist_ids: Vec<&[String]> = next
            .iter()
            .map(|group| group.playlist_ids.as_slice())
            .collect();
        assert_eq!(
            playlist_ids,
            [
                ["youtube:account:PLa".to_string(), "local".to_string()].as_slice(),
                [].as_slice()
            ]
        );

        // Keeping it again changes nothing, so nothing is written.
        let saved_again: Vec<RawPlaylistGroup> = next
            .iter()
            .map(|group| {
                raw(
                    &group.id,
                    &group.name,
                    Some(
                        group
                            .playlist_ids
                            .iter()
                            .map(|id| RawId::Text(id.clone()))
                            .collect(),
                    ),
                )
            })
            .collect();
        assert_eq!(
            add_playlist_key_to_groups(&saved_again, "youtube:account:PLa", "local"),
            None
        );
    }
}
