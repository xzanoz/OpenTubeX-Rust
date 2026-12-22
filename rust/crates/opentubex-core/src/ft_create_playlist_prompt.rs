//! Port of `src/renderer/components/FtCreatePlaylistPrompt/FtCreatePlaylistPrompt.vue`
//! (pure logic).
//!
//! Caller boundary: the Vue prompt, input focus, the store
//! (`ensurePlaylistsLoaded`, `addPlaylist`, closing the prompt), toasts, and
//! the YouTube sync helpers (`canCreateYouTubePlaylists`,
//! `isRejectedByYouTube`, `isExternalMediaHistoryId`,
//! `createYouTubePlaylistWithVideos`) stay with the caller, which passes
//! their boolean results in. There is no JS unit test for this component;
//! the tests below follow the source branches.

pub const PLAYLIST_NAME_MAX_LENGTH: usize = 255;
pub const TITLE_KEY: &str = "User Playlists.CreatePlaylistPrompt.New Playlist Name";
pub const CREATE_FAILED_TOAST_KEY: &str =
    "User Playlists.CreatePlaylistPrompt.Toast[\"There was an issue with creating the playlist.\"]";
pub const CREATE_FAILED_TOAST_ICON: [&str; 2] = ["fas", "circle-exclamation"];
pub const CREATE_SUCCESS_TOAST_KEY: &str = "User Playlists.CreatePlaylistPrompt.Toast[\"Playlist {playlistName} has been successfully created.\"]";
pub const CREATE_SUCCESS_TOAST_ICON: [&str; 2] = ["fac", "playlist-check"];
pub const YOUTUBE_ONLY_VIDEOS_TOOLTIP_KEY: &str =
    "User Playlists.YouTube Playlists Only Take YouTube Videos";

/// `playlistNameBlank`: something was typed, but only whitespace.
pub fn playlist_name_blank(name: &str) -> bool {
    !name.is_empty() && name.trim().is_empty()
}

/// `isPlaylistNameTaken`: an exact, case-sensitive match against an existing
/// playlist name. The empty name is never taken.
pub fn is_playlist_name_taken<'a>(
    name: &str,
    existing_names: impl IntoIterator<Item = &'a str>,
) -> bool {
    !name.is_empty() && existing_names.into_iter().any(|existing| existing == name)
}

/// `playlistWithNameExists`: the check pauses while the prompt creates the
/// playlist, because the new playlist joins the list before it closes.
pub fn playlist_with_name_exists<'a>(
    creating: bool,
    name: &str,
    existing_names: impl IntoIterator<Item = &'a str>,
) -> bool {
    !creating && is_playlist_name_taken(name, existing_names)
}

/// `playlistNameRejectedByYouTube`. `rejected` is the caller's
/// `isRejectedByYouTube(name)` result.
pub fn playlist_name_rejected_by_youtube(
    youtube_available: bool,
    create_on_youtube: bool,
    rejected: bool,
) -> bool {
    youtube_available && create_on_youtube && rejected
}

/// The name checks the template shows messages for, plus whether persisting
/// is disabled (`playlistPersistenceDisabled`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaylistNameValidation {
    pub blank: bool,
    pub with_name_exists: bool,
    pub rejected_by_youtube: bool,
    pub persistence_disabled: bool,
}

pub fn validate_playlist_name<'a>(
    name: &str,
    creating: bool,
    existing_names: impl IntoIterator<Item = &'a str>,
    youtube_available: bool,
    create_on_youtube: bool,
    rejected_by_youtube: bool,
) -> PlaylistNameValidation {
    let blank = playlist_name_blank(name);
    let with_name_exists = playlist_with_name_exists(creating, name, existing_names);
    let rejected_by_youtube = playlist_name_rejected_by_youtube(
        youtube_available,
        create_on_youtube,
        rejected_by_youtube,
    );
    PlaylistNameValidation {
        blank,
        with_name_exists,
        rejected_by_youtube,
        persistence_disabled: name.is_empty() || blank || with_name_exists || rejected_by_youtube,
    }
}

/// `handlePlaylistNameInput`: store the trimmed input, except that an
/// all-whitespace input is stored as typed so the blank message can show.
pub fn handle_playlist_name_input(input: &str) -> &str {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        input
    } else {
        trimmed
    }
}

/// `youTubeRefusesVideos`: YouTube playlists only take YouTube videos, so
/// external media among the videos the new playlist is for keeps it local.
/// The flags are the caller's `isExternalMediaHistoryId(videoId)` results
/// for the payload videos and, only while the add-to-playlist prompt shows,
/// the to-be-added videos.
pub fn youtube_refuses_videos(
    youtube_available: bool,
    payload_videos_external: &[bool],
    show_add_to_playlist_prompt: bool,
    to_be_added_videos_external: &[bool],
) -> bool {
    youtube_available
        && (payload_videos_external.iter().any(|external| *external)
            || (show_add_to_playlist_prompt
                && to_be_added_videos_external.iter().any(|external| *external)))
}

/// The initial `createOnYouTube`: with playlist sync on, new playlists go to
/// YouTube unless the videos refuse or the user turns it off in the prompt.
pub fn initial_create_on_youtube(youtube_available: bool, youtube_refuses_videos: bool) -> bool {
    youtube_available && !youtube_refuses_videos
}

/// The YouTube toggle in the template: shown when YouTube is available,
/// disabled (with a tooltip) when the videos refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YoutubeToggle {
    pub shown: bool,
    pub disabled: bool,
    pub tooltip_key: Option<&'static str>,
}

pub fn youtube_toggle(youtube_available: bool, youtube_refuses_videos: bool) -> YoutubeToggle {
    YoutubeToggle {
        shown: youtube_available,
        disabled: youtube_refuses_videos,
        tooltip_key: youtube_refuses_videos.then_some(YOUTUBE_ONLY_VIDEOS_TOOLTIP_KEY),
    }
}

/// The Create button's `disabled` binding.
pub fn create_button_disabled(persistence_disabled: bool, creating: bool) -> bool {
    persistence_disabled || creating
}

/// Whether a create attempt (button or Enter) starts at all.
pub fn can_start_creating(persistence_disabled: bool, creating: bool) -> bool {
    !persistence_disabled && !creating
}

/// What happens after the caller awaited `ensurePlaylistsLoaded`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterPlaylistsLoaded {
    /// The prompt closed meanwhile; creation is cancelled and `creating`
    /// stays set while the prompt closes.
    Cancelled,
    /// The name no longer validates; the prompt stays open to pick another
    /// name and the caller clears `creating`.
    StayOpen,
    Proceed,
}

pub fn after_playlists_loaded(
    prompt_closed: bool,
    persistence_disabled: bool,
    name_taken: bool,
) -> AfterPlaylistsLoaded {
    if prompt_closed {
        AfterPlaylistsLoaded::Cancelled
    } else if persistence_disabled || name_taken {
        AfterPlaylistsLoaded::StayOpen
    } else {
        AfterPlaylistsLoaded::Proceed
    }
}

/// The `playlistObject` handed to the save call. `videos` are the caller's
/// shallow copies of the payload videos; `description` is the payload
/// description, with a missing or empty one becoming `""` (the JS `|| ''`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPlaylist<T> {
    pub playlist_name: String,
    pub protected: bool,
    pub description: String,
    pub videos: Vec<T>,
    pub source_playlist_id: Option<String>,
}

pub fn playlist_object<T>(
    name: &str,
    description: Option<&str>,
    videos: Vec<T>,
    source_playlist_id: Option<&str>,
) -> NewPlaylist<T> {
    NewPlaylist {
        playlist_name: name.to_owned(),
        protected: false,
        description: description.unwrap_or_default().to_owned(),
        videos,
        // The JS only sets the field when the payload id is truthy.
        source_playlist_id: source_playlist_id
            .filter(|id| !id.is_empty())
            .map(str::to_owned),
    }
}

/// Where the playlist is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTarget {
    Youtube,
    Local,
}

pub fn save_target(youtube_available: bool, create_on_youtube: bool) -> SaveTarget {
    if youtube_available && create_on_youtube {
        SaveTarget::Youtube
    } else {
        SaveTarget::Local
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_means_whitespace_only() {
        assert!(!playlist_name_blank(""));
        assert!(playlist_name_blank("   "));
        assert!(playlist_name_blank("\t\n"));
        assert!(!playlist_name_blank(" Mix "));
    }

    #[test]
    fn taken_is_exact_and_never_empty() {
        let names = ["Mix", "mix 2"];
        assert!(is_playlist_name_taken("Mix", names));
        assert!(!is_playlist_name_taken("mix", names));
        assert!(!is_playlist_name_taken("", [""]));
        assert!(!playlist_with_name_exists(true, "Mix", names));
        assert!(playlist_with_name_exists(false, "Mix", names));
    }

    #[test]
    fn validation_disables_persistence() {
        let ok = validate_playlist_name("New", false, ["Mix"], true, true, false);
        assert_eq!(
            ok,
            PlaylistNameValidation {
                blank: false,
                with_name_exists: false,
                rejected_by_youtube: false,
                persistence_disabled: false,
            }
        );
        assert!(
            validate_playlist_name("", false, ["Mix"], false, false, false).persistence_disabled
        );
        assert!(
            validate_playlist_name("  ", false, ["Mix"], false, false, false).persistence_disabled
        );
        assert!(
            validate_playlist_name("Mix", false, ["Mix"], false, false, false).persistence_disabled
        );
        // Rejection only counts while creating on YouTube.
        assert!(
            validate_playlist_name("a/b", false, ["Mix"], true, true, true).persistence_disabled
        );
        assert!(
            !validate_playlist_name("a/b", false, ["Mix"], true, false, true).persistence_disabled
        );
        assert!(
            !validate_playlist_name("a/b", false, ["Mix"], false, true, true).persistence_disabled
        );
    }

    #[test]
    fn input_is_trimmed_unless_blank() {
        assert_eq!(handle_playlist_name_input("  Mix  "), "Mix");
        assert_eq!(handle_playlist_name_input("   "), "   ");
        assert_eq!(handle_playlist_name_input(""), "");
    }

    #[test]
    fn external_videos_keep_the_playlist_local() {
        assert!(youtube_refuses_videos(true, &[false, true], false, &[]));
        assert!(!youtube_refuses_videos(true, &[false], false, &[true]));
        assert!(youtube_refuses_videos(true, &[false], true, &[true]));
        assert!(!youtube_refuses_videos(false, &[true], true, &[true]));
        assert!(initial_create_on_youtube(true, false));
        assert!(!initial_create_on_youtube(true, true));
        assert!(!initial_create_on_youtube(false, false));
    }

    #[test]
    fn toggle_and_button_states() {
        assert_eq!(
            youtube_toggle(true, true),
            YoutubeToggle {
                shown: true,
                disabled: true,
                tooltip_key: Some(YOUTUBE_ONLY_VIDEOS_TOOLTIP_KEY),
            }
        );
        assert_eq!(youtube_toggle(false, false).tooltip_key, None);
        assert!(create_button_disabled(false, true));
        assert!(create_button_disabled(true, false));
        assert!(!create_button_disabled(false, false));
        assert!(can_start_creating(false, false));
        assert!(!can_start_creating(true, false));
        assert!(!can_start_creating(false, true));
    }

    #[test]
    fn after_loading_branches() {
        assert_eq!(
            after_playlists_loaded(true, false, false),
            AfterPlaylistsLoaded::Cancelled
        );
        assert_eq!(
            after_playlists_loaded(true, true, true),
            AfterPlaylistsLoaded::Cancelled
        );
        assert_eq!(
            after_playlists_loaded(false, true, false),
            AfterPlaylistsLoaded::StayOpen
        );
        assert_eq!(
            after_playlists_loaded(false, false, true),
            AfterPlaylistsLoaded::StayOpen
        );
        assert_eq!(
            after_playlists_loaded(false, false, false),
            AfterPlaylistsLoaded::Proceed
        );
    }

    #[test]
    fn playlist_object_defaults() {
        let playlist = playlist_object("Mix", None, vec!["v1"], Some("src"));
        assert_eq!(playlist.playlist_name, "Mix");
        assert!(!playlist.protected);
        assert_eq!(playlist.description, "");
        assert_eq!(playlist.videos, ["v1"]);
        assert_eq!(playlist.source_playlist_id.as_deref(), Some("src"));
        let bare = playlist_object::<&str>("Mix", Some("desc"), vec![], Some(""));
        assert_eq!(bare.description, "desc");
        assert_eq!(bare.source_playlist_id, None);
    }

    #[test]
    fn save_target_needs_both_flags() {
        assert_eq!(save_target(true, true), SaveTarget::Youtube);
        assert_eq!(save_target(true, false), SaveTarget::Local);
        assert_eq!(save_target(false, true), SaveTarget::Local);
    }
}
