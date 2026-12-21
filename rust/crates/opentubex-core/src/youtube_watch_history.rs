//! Port of the watch view's `addToYouTubeWatchHistory` method in
//! `src/renderer/views/Watch/Watch.js`. The unit tests below mirror
//! `tests/unit/youtube-watch-history.test.mjs`.
//!
//! The account lookup, sign-in check, setting, and the request itself are
//! caller-owned; the request's async rejection becomes its `Err`, which
//! clears the history key so playing again retries.

/// The watch-view state the history guard reads and updates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YouTubeWatchHistory {
    pub video_id: String,
    pub is_incognito_tab: bool,
    pub youtube_history_key: Option<String>,
    pub local_file_playback: bool,
    pub is_offline: bool,
}

impl YouTubeWatchHistory {
    /// Add the video to the YouTube account watch history, unless this
    /// playback already did, or the tab is incognito, local, or offline,
    /// or the account is signed out or has history turned off.
    pub fn add_to_youtube_watch_history<E>(
        &mut self,
        channel_key: &str,
        is_signed_in: bool,
        account_watch_history_enabled: bool,
        mut request: impl FnMut(&str) -> Result<(), E>,
    ) {
        // Each channel and sign-in has its own history.
        let key = format!("{}\n{}", self.video_id, channel_key);
        if self.youtube_history_key.as_deref() == Some(key.as_str())
            || self.local_file_playback
            || self.is_offline
            || self.is_incognito_tab
            || !is_signed_in
            || !account_watch_history_enabled
        {
            return;
        }
        self.youtube_history_key = Some(key.clone());
        if request(&self.video_id).is_err() && self.youtube_history_key.as_deref() == Some(&key) {
            // Playing again retries.
            self.youtube_history_key = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incognito_tabs_do_not_add_videos_to_the_youtube_account_watch_history() {
        for is_incognito_tab in [false, true] {
            let mut requests = Vec::new();
            let mut watch = YouTubeWatchHistory {
                video_id: "aaaaaaaaaaa".into(),
                is_incognito_tab,
                youtube_history_key: None,
                local_file_playback: false,
                is_offline: false,
            };
            watch.add_to_youtube_watch_history("channel", true, true, |video_id| {
                requests.push(video_id.to_string());
                Ok::<(), ()>(())
            });
            assert_eq!(
                requests,
                if is_incognito_tab {
                    Vec::new()
                } else {
                    vec!["aaaaaaaaaaa".to_string()]
                }
            );
        }
    }
}
