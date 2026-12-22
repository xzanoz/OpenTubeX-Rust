//! Port of `src/renderer/helpers/sync-setting-playlist-ids.js`.
//!
//! Caller boundary: setting values arrive as the typed
//! [`PlaylistIdSettingValue`] shapes below; non-string IDs and group fields
//! beyond `playlistIds` stay with the caller, which puts its originals back
//! where this module reports [`SettingIdValue::Other`] or a group without
//! an ID list. The YouTube playlist key is `playlistGroupKey` from
//! `src/renderer/helpers/playlist-groups.js` for a YouTube-synced playlist
//! (`youtube:<accountKey>:<playlistId>`), inlined so this file stands
//! alone. Calling `to_sync`/`to_local` with an unknown key throws in the
//! original; here it returns `None`, and [`is_playlist_id_setting`] is the
//! check. There is no unit test file for this module, so the tests below
//! follow the source's branches.

/// Settings that name playlists, by how their value holds the playlist keys.
const SINGLE_ID_SETTINGS: [&str; 2] = ["quickBookmarkTargetPlaylistId", "sharePlaylistId"];
const ID_LIST_SETTINGS: [&str; 3] = [
    "pinnedPlaylistIds",
    "userPlaylistsPinnedIds",
    "userPlaylistsCustomOrder",
];
const GROUP_SETTINGS: [&str; 1] = ["playlistGroups"];

pub fn is_playlist_id_setting(key: &str) -> bool {
    SINGLE_ID_SETTINGS.contains(&key)
        || ID_LIST_SETTINGS.contains(&key)
        || GROUP_SETTINGS.contains(&key)
}

/// One ID slot of a setting value: a playlist key, or a non-string value
/// the original passes through untouched.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingIdValue {
    Id(String),
    Other,
}

/// One playlist group of the `playlistGroups` setting. `playlist_ids:
/// None` mirrors a group whose `playlistIds` is not an array (or a
/// non-object entry), which the original passes through untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingPlaylistGroup {
    pub playlist_ids: Option<Vec<SettingIdValue>>,
}

/// A playlist-ID setting's value, in the shape its key holds it.
/// [`PlaylistIdSettingValue::Other`] mirrors a value of the wrong shape
/// (for example a non-array where a list belongs), passed through as is.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaylistIdSettingValue {
    Single(SettingIdValue),
    Ids(Vec<SettingIdValue>),
    Groups(Vec<SettingPlaylistGroup>),
    Other,
}

/// A playlist as the mapping reads it: its local ID and, for a playlist
/// synced from a YouTube account, that account's key and the YouTube
/// playlist ID.
#[derive(Clone, Debug, PartialEq)]
pub struct MappingPlaylist {
    pub local_id: String,
    pub youtube: Option<(String, String)>,
}

/// Translates the playlists that settings name between this device and the
/// server. The server knows a playlist by the ID the playlist sync gave it,
/// which differs from the local one where a legacy server created it, and a
/// playlist synced from a YouTube account by its account and YouTube
/// playlist, as each device imports it with another ID. Unknown keys stay
/// as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingPlaylistIdMapping {
    remote_id_by_local_id: Vec<(String, String)>,
    local_id_by_sync_id: Vec<(String, String)>,
    // Playlist groups name YouTube playlists by their key on this device too.
    local_id_by_remote_id: Vec<(String, String)>,
}

fn set(map: &mut Vec<(String, String)>, key: &str, value: &str) {
    match map.iter_mut().find(|(existing, _)| existing == key) {
        Some(slot) => slot.1 = value.to_string(),
        None => map.push((key.to_string(), value.to_string())),
    }
}

fn get<'a>(map: &'a [(String, String)], key: &str) -> Option<&'a str> {
    map.iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value.as_str())
}

/// Builds the mapping from the playlists and `playlist_snapshot`, the
/// baselines of the playlist sync by local ID (`None` when playlists do
/// not sync). A snapshot entry's value is its `remoteId` when that is a
/// string.
pub fn create_setting_playlist_id_mapping(
    playlists: &[MappingPlaylist],
    playlist_snapshot: Option<&[(String, Option<String>)]>,
) -> SettingPlaylistIdMapping {
    let mut mapping = SettingPlaylistIdMapping::default();
    for (local_id, remote_id) in playlist_snapshot.unwrap_or(&[]) {
        let Some(remote_id) = remote_id.as_deref().filter(|remote| *remote != local_id) else {
            continue;
        };
        set(&mut mapping.remote_id_by_local_id, local_id, remote_id);
        set(&mut mapping.local_id_by_sync_id, remote_id, local_id);
        set(&mut mapping.local_id_by_remote_id, remote_id, local_id);
    }
    for playlist in playlists {
        let Some((account_key, playlist_id)) = &playlist.youtube else {
            continue;
        };
        let key = format!("youtube:{account_key}:{playlist_id}");
        set(&mut mapping.remote_id_by_local_id, &playlist.local_id, &key);
        set(&mut mapping.local_id_by_sync_id, &key, &playlist.local_id);
    }
    mapping
}

impl SettingPlaylistIdMapping {
    /// Translates a local setting value to its synced form. `None` for a
    /// key that is not a playlist-ID setting.
    pub fn to_sync(
        &self,
        key: &str,
        value: PlaylistIdSettingValue,
    ) -> Option<PlaylistIdSettingValue> {
        self.translate(key, value, |id| {
            get(&self.remote_id_by_local_id, id)
                .unwrap_or(id)
                .to_string()
        })
    }

    /// Translates a synced setting value back to its local form. `None`
    /// for a key that is not a playlist-ID setting.
    pub fn to_local(
        &self,
        key: &str,
        value: PlaylistIdSettingValue,
    ) -> Option<PlaylistIdSettingValue> {
        if GROUP_SETTINGS.contains(&key) {
            self.translate(key, value, |id| {
                get(&self.local_id_by_remote_id, id)
                    .unwrap_or(id)
                    .to_string()
            })
        } else {
            self.translate(key, value, |id| {
                get(&self.local_id_by_sync_id, id).unwrap_or(id).to_string()
            })
        }
    }

    fn translate(
        &self,
        key: &str,
        value: PlaylistIdSettingValue,
        map_id: impl Fn(&str) -> String,
    ) -> Option<PlaylistIdSettingValue> {
        if !is_playlist_id_setting(key) {
            return None;
        }
        let map_ids = |ids: Vec<SettingIdValue>| {
            ids.into_iter()
                .map(|id| match id {
                    SettingIdValue::Id(id) => SettingIdValue::Id(map_id(&id)),
                    other => other,
                })
                .collect()
        };
        Some(match value {
            PlaylistIdSettingValue::Single(SettingIdValue::Id(id))
                if SINGLE_ID_SETTINGS.contains(&key) =>
            {
                PlaylistIdSettingValue::Single(SettingIdValue::Id(map_id(&id)))
            }
            PlaylistIdSettingValue::Ids(ids) if ID_LIST_SETTINGS.contains(&key) => {
                PlaylistIdSettingValue::Ids(map_ids(ids))
            }
            PlaylistIdSettingValue::Groups(groups) if GROUP_SETTINGS.contains(&key) => {
                PlaylistIdSettingValue::Groups(
                    groups
                        .into_iter()
                        .map(|group| SettingPlaylistGroup {
                            playlist_ids: group.playlist_ids.map(map_ids),
                        })
                        .collect(),
                )
            }
            // A value of the wrong shape for its key passes through, as
            // the original's type checks leave it.
            other => other,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> SettingIdValue {
        SettingIdValue::Id(value.to_string())
    }

    fn mapping() -> SettingPlaylistIdMapping {
        create_setting_playlist_id_mapping(
            &[
                MappingPlaylist {
                    local_id: "local-yt".to_string(),
                    youtube: Some(("account".to_string(), "PL123".to_string())),
                },
                MappingPlaylist {
                    local_id: "local-plain".to_string(),
                    youtube: None,
                },
            ],
            Some(&[
                (
                    "local-legacy".to_string(),
                    Some("remote-legacy".to_string()),
                ),
                // A baseline naming itself, and one without a remote ID,
                // contribute nothing.
                ("local-plain".to_string(), Some("local-plain".to_string())),
                ("local-none".to_string(), None),
            ]),
        )
    }

    #[test]
    fn recognizes_the_playlist_id_settings() {
        for key in [
            "quickBookmarkTargetPlaylistId",
            "sharePlaylistId",
            "pinnedPlaylistIds",
            "userPlaylistsPinnedIds",
            "userPlaylistsCustomOrder",
            "playlistGroups",
        ] {
            assert!(is_playlist_id_setting(key), "{key}");
        }
        assert!(!is_playlist_id_setting("volume"));
        assert_eq!(
            mapping().to_sync("volume", PlaylistIdSettingValue::Other),
            None
        );
    }

    #[test]
    fn single_and_list_ids_translate_both_ways() {
        let mapping = mapping();
        assert_eq!(
            mapping.to_sync(
                "sharePlaylistId",
                PlaylistIdSettingValue::Single(id("local-legacy")),
            ),
            Some(PlaylistIdSettingValue::Single(id("remote-legacy")))
        );
        assert_eq!(
            mapping.to_sync(
                "sharePlaylistId",
                PlaylistIdSettingValue::Single(id("local-yt")),
            ),
            Some(PlaylistIdSettingValue::Single(id("youtube:account:PL123")))
        );
        assert_eq!(
            mapping.to_local(
                "pinnedPlaylistIds",
                PlaylistIdSettingValue::Ids(vec![
                    id("remote-legacy"),
                    id("youtube:account:PL123"),
                    id("unknown"),
                    SettingIdValue::Other,
                ]),
            ),
            Some(PlaylistIdSettingValue::Ids(vec![
                id("local-legacy"),
                id("local-yt"),
                id("unknown"),
                SettingIdValue::Other,
            ]))
        );
    }

    #[test]
    fn groups_use_the_remote_id_map_on_the_way_back() {
        let mapping = mapping();
        let groups = PlaylistIdSettingValue::Groups(vec![
            SettingPlaylistGroup {
                playlist_ids: Some(vec![id("local-legacy"), id("local-yt")]),
            },
            SettingPlaylistGroup { playlist_ids: None },
        ]);
        let synced = mapping.to_sync("playlistGroups", groups).unwrap();
        assert_eq!(
            synced,
            PlaylistIdSettingValue::Groups(vec![
                SettingPlaylistGroup {
                    playlist_ids: Some(vec![id("remote-legacy"), id("youtube:account:PL123")]),
                },
                SettingPlaylistGroup { playlist_ids: None },
            ])
        );
        // Groups name YouTube playlists by their key on this device too,
        // so only the legacy remote ID translates back.
        assert_eq!(
            mapping.to_local("playlistGroups", synced),
            Some(PlaylistIdSettingValue::Groups(vec![
                SettingPlaylistGroup {
                    playlist_ids: Some(vec![id("local-legacy"), id("youtube:account:PL123")]),
                },
                SettingPlaylistGroup { playlist_ids: None },
            ]))
        );
    }

    #[test]
    fn wrong_shaped_values_pass_through() {
        let mapping = mapping();
        assert_eq!(
            mapping.to_sync("pinnedPlaylistIds", PlaylistIdSettingValue::Other),
            Some(PlaylistIdSettingValue::Other)
        );
        assert_eq!(
            mapping.to_sync(
                "sharePlaylistId",
                PlaylistIdSettingValue::Single(SettingIdValue::Other),
            ),
            Some(PlaylistIdSettingValue::Single(SettingIdValue::Other))
        );
        // Without a snapshot, only YouTube keys translate.
        let no_snapshot = create_setting_playlist_id_mapping(
            &[MappingPlaylist {
                local_id: "local-yt".to_string(),
                youtube: Some(("account".to_string(), "PL123".to_string())),
            }],
            None,
        );
        assert_eq!(
            no_snapshot.to_sync(
                "sharePlaylistId",
                PlaylistIdSettingValue::Single(id("local-legacy")),
            ),
            Some(PlaylistIdSettingValue::Single(id("local-legacy")))
        );
    }
}
