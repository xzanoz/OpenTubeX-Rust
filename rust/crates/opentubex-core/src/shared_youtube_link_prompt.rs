//! Port of the pure logic of
//! `src/renderer/components/SharedYoutubeLinkPrompt/SharedYoutubeLinkPrompt.vue`.
//!
//! Caller boundary: rendering, i18n, the store, `loadVideoMetadata`,
//! `supportsYtDlp`, the toast, and the `AbortController` stay with the
//! caller; it passes `supports_yt_dlp` and the downloads setting in,
//! loads metadata when told to, and performs the returned effects. No
//! JavaScript unit test covers this component, so the tests below
//! follow the branches of the source.

/// The prompt's label key.
pub const LABEL_KEY: &str = "Share.Shared YouTube Link";
pub const OPEN_IN_PLAYER_KEY: &str = "Share.Open in Player";
pub const OPEN_LINK_KEY: &str = "Share.Open Link";
pub const ADD_TO_PLAYLIST_KEY: &str = "User Playlists.Add to Playlist";
pub const ADD_TO_QUEUE_KEY: &str = "Video.Add to Queue";
pub const DOWNLOAD_KEY: &str = "Downloads.Download";
pub const LOADING_KEY: &str = "Share.Loading Video Information";
pub const FAILED_KEY: &str = "Share.Video Information Failed";
pub const CANCEL_KEY: &str = "Cancel";
pub const ADDED_TO_QUEUE_KEY: &str = "Video.Added to Queue";

/// What `addVideo` is asked to do with the loaded video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddAction {
    Playlist,
    Queue,
}

/// A side effect for the caller to perform, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// `loadVideoMetadata(videoId, signal)` for this action.
    LoadMetadata(AddAction),
    /// Dispatch `showAddToPlaylistPromptForManyVideos` with the video.
    ShowAddToPlaylistPrompt,
    /// Commit `addVideoToWatchQueue` with the video.
    AddToWatchQueue,
    /// Show the added-to-queue toast.
    ShowAddedToQueueToast,
    /// Emit `close`.
    Close,
    /// Emit `open`.
    Open,
}

/// Which prompt the template shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    SharedLinkPrompt,
    DownloadPrompt,
    /// The download prompt was asked for while downloads are off; the
    /// watcher normally resets that state before it can render.
    Nothing,
}

/// The actions row, as the template renders it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actions {
    pub primary_label_key: &'static str,
    pub add_to_playlist: bool,
    pub add_to_queue: bool,
    pub download: bool,
    /// Every action button is disabled while loading.
    pub disabled: bool,
    pub aria_busy: bool,
    pub show_loading_status: bool,
    pub show_failed_alert: bool,
}

/// The component's state: props plus its three refs and the abort flag
/// of its `AbortController`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedYoutubeLinkPrompt {
    pub url: String,
    pub video_id: String,
    enable_downloads: bool,
    loading: bool,
    failed: bool,
    show_download_prompt: bool,
    aborted: bool,
}

impl SharedYoutubeLinkPrompt {
    /// `enable_downloads` is `supportsYtDlp && getEnableDownloads`,
    /// computed by [`enable_downloads`].
    pub fn new(url: &str, video_id: &str, enable_downloads: bool) -> Self {
        Self {
            url: url.to_string(),
            video_id: video_id.to_string(),
            enable_downloads,
            loading: false,
            failed: false,
            show_download_prompt: false,
            aborted: false,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn has_failed(&self) -> bool {
        self.failed
    }

    pub fn view(&self) -> View {
        if !self.show_download_prompt {
            View::SharedLinkPrompt
        } else if self.enable_downloads {
            View::DownloadPrompt
        } else {
            View::Nothing
        }
    }

    pub fn actions(&self) -> Actions {
        let has_video = !self.video_id.is_empty();
        Actions {
            primary_label_key: if has_video {
                OPEN_IN_PLAYER_KEY
            } else {
                OPEN_LINK_KEY
            },
            add_to_playlist: has_video,
            add_to_queue: has_video,
            download: has_video && self.enable_downloads,
            disabled: self.loading,
            aria_busy: self.loading,
            show_loading_status: self.loading,
            show_failed_alert: self.failed,
        }
    }

    /// The `enableDownloads` watcher: turning downloads off closes
    /// the download prompt.
    pub fn set_enable_downloads(&mut self, enabled: bool) {
        self.enable_downloads = enabled;
        if !enabled {
            self.show_download_prompt = false;
        }
    }

    /// The download button: disabled while loading, so a click then
    /// does nothing.
    pub fn click_download(&mut self) -> bool {
        if self.loading {
            return false;
        }
        self.show_download_prompt = true;
        true
    }

    /// `addVideo`: a second call while loading is dropped. The source
    /// does not check `videoId` here; only the buttons gate on it.
    pub fn add_video(&mut self, action: AddAction) -> Option<Effect> {
        if self.loading {
            return None;
        }
        self.loading = true;
        self.failed = false;
        Some(Effect::LoadMetadata(action))
    }

    /// Metadata loaded: `throwIfAborted` runs before the dispatch, so
    /// an aborted prompt does nothing and does not close. Otherwise
    /// the video goes to the playlist prompt or the queue (with its
    /// toast), then the prompt closes. Loading always clears.
    pub fn on_metadata_loaded(&mut self, action: AddAction) -> Vec<Effect> {
        self.loading = false;
        if self.aborted {
            return Vec::new();
        }
        match action {
            AddAction::Playlist => vec![Effect::ShowAddToPlaylistPrompt, Effect::Close],
            AddAction::Queue => vec![
                Effect::AddToWatchQueue,
                Effect::ShowAddedToQueueToast,
                Effect::Close,
            ],
        }
    }

    /// Metadata failed: the alert shows unless the prompt was aborted
    /// (the caller logs the error either way). Loading always clears.
    pub fn on_metadata_failed(&mut self) {
        self.loading = false;
        if !self.aborted {
            self.failed = true;
        }
    }

    /// `onBeforeUnmount`: abort the controller.
    pub fn on_before_unmount(&mut self) {
        self.aborted = true;
    }
}

/// The `enableDownloads` computed.
pub fn enable_downloads(supports_yt_dlp: bool, downloads_setting: bool) -> bool {
    supports_yt_dlp && downloads_setting
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_need_support_and_the_setting() {
        assert!(enable_downloads(true, true));
        assert!(!enable_downloads(true, false));
        assert!(!enable_downloads(false, true));
        assert!(!enable_downloads(false, false));
    }

    #[test]
    fn actions_follow_video_id_and_downloads() {
        let prompt = SharedYoutubeLinkPrompt::new("https://youtu.be/x", "x", true);
        let actions = prompt.actions();
        assert_eq!(actions.primary_label_key, OPEN_IN_PLAYER_KEY);
        assert!(actions.add_to_playlist && actions.add_to_queue && actions.download);
        assert!(!actions.disabled && !actions.aria_busy);
        assert!(!actions.show_loading_status && !actions.show_failed_alert);

        let prompt = SharedYoutubeLinkPrompt::new("https://example.com", "", true);
        let actions = prompt.actions();
        assert_eq!(actions.primary_label_key, OPEN_LINK_KEY);
        assert!(!actions.add_to_playlist && !actions.add_to_queue && !actions.download);

        let prompt = SharedYoutubeLinkPrompt::new("https://youtu.be/x", "x", false);
        assert!(!prompt.actions().download);
        assert!(prompt.actions().add_to_queue);
    }

    #[test]
    fn add_video_loads_once_and_clears_failure() {
        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", false);
        prompt.on_metadata_failed();
        assert!(prompt.has_failed());
        assert_eq!(
            prompt.add_video(AddAction::Queue),
            Some(Effect::LoadMetadata(AddAction::Queue))
        );
        assert!(prompt.is_loading());
        assert!(!prompt.has_failed());
        assert!(prompt.actions().disabled && prompt.actions().aria_busy);
        assert!(prompt.actions().show_loading_status);
        // A second call while loading is dropped.
        assert_eq!(prompt.add_video(AddAction::Playlist), None);
    }

    #[test]
    fn loaded_video_goes_to_playlist_or_queue_then_closes() {
        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", false);
        prompt.add_video(AddAction::Playlist);
        assert_eq!(
            prompt.on_metadata_loaded(AddAction::Playlist),
            [Effect::ShowAddToPlaylistPrompt, Effect::Close]
        );
        assert!(!prompt.is_loading());

        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", false);
        prompt.add_video(AddAction::Queue);
        assert_eq!(
            prompt.on_metadata_loaded(AddAction::Queue),
            [
                Effect::AddToWatchQueue,
                Effect::ShowAddedToQueueToast,
                Effect::Close
            ]
        );
        assert!(!prompt.is_loading());
    }

    #[test]
    fn failure_shows_the_alert_and_clears_loading() {
        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", false);
        prompt.add_video(AddAction::Queue);
        prompt.on_metadata_failed();
        assert!(prompt.has_failed());
        assert!(prompt.actions().show_failed_alert);
        assert!(!prompt.is_loading());
    }

    #[test]
    fn abort_suppresses_dispatch_close_and_alert() {
        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", false);
        prompt.add_video(AddAction::Queue);
        prompt.on_before_unmount();
        assert!(prompt.on_metadata_loaded(AddAction::Queue).is_empty());
        assert!(!prompt.is_loading());

        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", false);
        prompt.add_video(AddAction::Playlist);
        prompt.on_before_unmount();
        prompt.on_metadata_failed();
        assert!(!prompt.has_failed());
        assert!(!prompt.is_loading());
    }

    #[test]
    fn download_prompt_view_and_watcher() {
        let mut prompt = SharedYoutubeLinkPrompt::new("u", "x", true);
        assert_eq!(prompt.view(), View::SharedLinkPrompt);
        assert!(prompt.click_download());
        assert_eq!(prompt.view(), View::DownloadPrompt);
        // Turning downloads off closes the download prompt.
        prompt.set_enable_downloads(false);
        assert_eq!(prompt.view(), View::SharedLinkPrompt);
        prompt.set_enable_downloads(true);
        assert_eq!(prompt.view(), View::SharedLinkPrompt);

        // While loading the download button is disabled.
        prompt.add_video(AddAction::Queue);
        assert!(!prompt.click_download());
        assert_eq!(prompt.view(), View::SharedLinkPrompt);
    }
}
