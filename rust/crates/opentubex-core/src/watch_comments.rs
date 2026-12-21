//! Port of `src/renderer/views/Watch/watchComments.js`.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchCommentsState<'a> {
    pub is_live: bool,
    pub is_premiere: bool,
    pub hide_comments: bool,
    pub local_file_playback: bool,
    pub channel_id: &'a str,
    pub downloaded_playback_without_metadata: bool,
    pub is_offline: bool,
    pub comments_loaded: bool,
    pub non_retryable_playback_error: Option<&'a str>,
    pub playability_status: Option<&'a str>,
}

pub fn are_comments_available(state: &WatchCommentsState) -> bool {
    (!state.is_offline || state.comments_loaded)
        && !state.downloaded_playback_without_metadata
        && (!state.is_live || state.is_premiere)
        && !state.hide_comments
        && !(state.local_file_playback && state.channel_id.is_empty())
        // YouTube shows signed-out viewers no comments for private videos, nor
        // any for videos it refuses with an error, such as removed ones.
        && state.non_retryable_playback_error != Some("private")
        && state.playability_status != Some("ERROR")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> WatchCommentsState<'static> {
        WatchCommentsState::default()
    }

    // Mirrors the areCommentsAvailable cases in tests/unit/watch-comments.test.mjs.
    #[test]
    fn shows_comments_for_videos_and_active_premieres_but_not_live_streams() {
        assert!(are_comments_available(&state()));
        assert!(are_comments_available(&WatchCommentsState {
            is_live: true,
            is_premiere: true,
            ..state()
        }));
        assert!(!are_comments_available(&WatchCommentsState {
            is_live: true,
            ..state()
        }));
        assert!(!are_comments_available(&WatchCommentsState {
            hide_comments: true,
            ..state()
        }));
    }

    #[test]
    fn errored_and_private_videos_load_no_comments() {
        assert!(!are_comments_available(&WatchCommentsState {
            playability_status: Some("ERROR"),
            ..state()
        }));
        assert!(are_comments_available(&WatchCommentsState {
            playability_status: Some("UNPLAYABLE"),
            ..state()
        }));
        assert!(!are_comments_available(&WatchCommentsState {
            non_retryable_playback_error: Some("private"),
            ..state()
        }));
    }

    #[test]
    fn downloaded_and_offline_playback_rules() {
        // Without online metadata there is no channel to comment under.
        assert!(!are_comments_available(&WatchCommentsState {
            local_file_playback: true,
            ..state()
        }));
        assert!(are_comments_available(&WatchCommentsState {
            local_file_playback: true,
            channel_id: "UCchannel",
            ..state()
        }));
        assert!(!are_comments_available(&WatchCommentsState {
            local_file_playback: true,
            channel_id: "UCchannel",
            is_offline: true,
            downloaded_playback_without_metadata: true,
            ..state()
        }));
        // Losing connectivity preserves comments for loaded streamed videos.
        let loaded = WatchCommentsState {
            channel_id: "UCchannel",
            comments_loaded: true,
            ..state()
        };
        assert!(are_comments_available(&loaded));
        assert!(are_comments_available(&WatchCommentsState {
            is_offline: true,
            ..loaded
        }));
        assert!(!are_comments_available(&WatchCommentsState {
            is_offline: true,
            hide_comments: true,
            ..loaded
        }));
        // Offline comments stay unavailable until comments have loaded.
        assert!(!are_comments_available(&WatchCommentsState {
            is_offline: true,
            ..state()
        }));
        assert!(are_comments_available(&WatchCommentsState {
            is_offline: true,
            comments_loaded: true,
            ..state()
        }));
    }
}
