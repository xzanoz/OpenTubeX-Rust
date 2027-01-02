//! Port of `copyPlaylist` in
//! `src/renderer/components/PlaylistInfo/PlaylistInfo.vue`, as exercised by
//! `tests/unit/playlist-copy.test.mjs`.
//!
//! The caller owns the store and the background load: for a remote playlist
//! it starts loading the videos of [`CopyPlaylist::load_playlist_id`] (with
//! the copy icon and loading message) and dispatches
//! `showAddToPlaylistPromptForManyVideos` right away, attaching the load's
//! promise/cancel handles to the pending videos. For a user playlist it
//! dispatches the videos it already has, and for an endless mix the
//! videos the page lists, without the hidden ones or loading it again.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPlaylistDefaultProperties {
    pub title: String,
    pub description: String,
    pub source_playlist_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingVideos<V> {
    pub video_count: Option<u64>,
    /// The first three videos, shown while the rest load.
    pub preview_videos: Vec<V>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyPlaylist<V> {
    /// A user playlist or an endless mix: hand over the listed videos
    /// without loading anything.
    User {
        videos: Vec<V>,
        new_playlist_default_properties: NewPlaylistDefaultProperties,
    },
    /// A remote playlist: open the prompt right away while its videos load.
    Remote {
        load_playlist_id: String,
        pending_videos: PendingVideos<V>,
        new_playlist_default_properties: NewPlaylistDefaultProperties,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistCopyInput<V> {
    pub id: String,
    pub videos: Vec<V>,
    /// The videos the page lists in shown order, without the ones it
    /// hides; a mix copies these.
    pub sorted_videos: Vec<V>,
    pub video_count: Option<u64>,
    pub title: String,
    pub channel_name: String,
    pub description: String,
    pub is_user_playlist: bool,
    /// `selectedUserPlaylist.value?.sourcePlaylistId`.
    pub selected_source_playlist_id: Option<String>,
}

pub fn copy_playlist<V: Clone>(input: PlaylistCopyInput<V>) -> CopyPlaylist<V> {
    let new_playlist_default_properties = NewPlaylistDefaultProperties {
        title: if input.channel_name.is_empty() {
            input.title.clone()
        } else {
            format!("{} | {}", input.title, input.channel_name)
        },
        description: input.description.clone(),
        source_playlist_id: if input.is_user_playlist {
            input.selected_source_playlist_id.clone()
        } else {
            Some(input.id.clone())
        },
    };
    if crate::playlist::uses_listed_videos(input.is_user_playlist, &input.id) {
        CopyPlaylist::User {
            videos: if input.is_user_playlist {
                input.videos
            } else {
                input.sorted_videos
            },
            new_playlist_default_properties,
        }
    } else {
        CopyPlaylist::Remote {
            load_playlist_id: input.id,
            pending_videos: PendingVideos {
                video_count: input.video_count,
                preview_videos: input.videos.iter().take(3).cloned().collect(),
            },
            new_playlist_default_properties,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(is_user_playlist: bool) -> PlaylistCopyInput<&'static str> {
        PlaylistCopyInput {
            id: "source".to_string(),
            videos: vec!["a", "b", "c", "d"],
            sorted_videos: vec!["a", "b", "c", "d"],
            video_count: Some(102),
            title: "Source".to_string(),
            channel_name: String::new(),
            description: String::new(),
            is_user_playlist,
            selected_source_playlist_id: None,
        }
    }

    // Mirrors tests/unit/playlist-copy.test.mjs.
    #[test]
    fn copying_remote_playlist_opens_prompt_while_videos_load() {
        let copied = copy_playlist(input(false));
        let CopyPlaylist::Remote {
            load_playlist_id,
            pending_videos,
            new_playlist_default_properties,
        } = copied
        else {
            panic!("remote playlist must load in the background");
        };
        assert_eq!(load_playlist_id, "source");
        assert_eq!(pending_videos.video_count, Some(102));
        assert_eq!(pending_videos.preview_videos, vec!["a", "b", "c"]);
        assert_eq!(
            new_playlist_default_properties
                .source_playlist_id
                .as_deref(),
            Some("source")
        );
        assert_eq!(new_playlist_default_properties.title, "Source");
    }

    // Mirrors tests/unit/playlist-copy.test.mjs.
    #[test]
    fn copying_user_playlist_hands_over_videos_without_loading() {
        let mut local = input(true);
        local.id = "local".to_string();
        local.videos = vec!["a"];
        local.title = "Local".to_string();
        local.selected_source_playlist_id = Some("source".to_string());
        let copied = copy_playlist(local);
        let CopyPlaylist::User {
            videos,
            new_playlist_default_properties,
        } = copied
        else {
            panic!("user playlist must not load anything");
        };
        assert_eq!(videos, vec!["a"]);
        assert_eq!(
            new_playlist_default_properties
                .source_playlist_id
                .as_deref(),
            Some("source")
        );
    }

    // Mirrors tests/unit/playlist-copy.test.mjs.
    #[test]
    fn copying_a_mix_hands_over_the_listed_videos_without_loading() {
        let mut mix = input(false);
        mix.id = "RDTMAKmix".to_string();
        mix.videos = vec!["a", "hidden", "b"];
        mix.sorted_videos = vec!["b", "a"];
        let copied = copy_playlist(mix);
        let CopyPlaylist::User {
            videos,
            new_playlist_default_properties,
        } = copied
        else {
            panic!("a mix must not load in the background");
        };
        assert_eq!(videos, vec!["b", "a"]);
        assert_eq!(
            new_playlist_default_properties
                .source_playlist_id
                .as_deref(),
            Some("RDTMAKmix")
        );
    }

    #[test]
    fn title_includes_channel_name_when_present() {
        let mut remote = input(false);
        remote.channel_name = "Channel".to_string();
        remote.description = "About".to_string();
        let CopyPlaylist::Remote {
            new_playlist_default_properties,
            ..
        } = copy_playlist(remote)
        else {
            panic!("expected remote copy");
        };
        assert_eq!(new_playlist_default_properties.title, "Source | Channel");
        assert_eq!(new_playlist_default_properties.description, "About");
    }

    #[test]
    fn preview_takes_at_most_three_videos() {
        let mut remote = input(false);
        remote.videos = vec!["a", "b"];
        let CopyPlaylist::Remote { pending_videos, .. } = copy_playlist(remote) else {
            panic!("expected remote copy");
        };
        assert_eq!(pending_videos.preview_videos, vec!["a", "b"]);
    }
}
