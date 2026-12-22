//! Port of the replay position handling in
//! `src/renderer/components/WatchVideoLiveChat/WatchVideoLiveChat.vue`
//! (`clearChat`, `releaseReplayComments`, the currentTime/seekRequest
//! watcher, `startLiveChatLocal`, `initializeLiveChat`) and
//! `handlePlayerSeeking` in `src/renderer/views/Watch/Watch.js`. Tests
//! mirror `tests/unit/live-chat-replay-position.test.mjs`.
//!
//! Caller boundary: Vue watchers, the youtubei.js live chat instance,
//! polling/fetching and rendering stay with the caller. The caller forwards
//! each playback update and seek request to
//! [`ReplayPosition::on_playback_update`], performs the recorded
//! `seek_requests_ms` on the chat instance, and polls when `poll_requests`
//! grows. A seek request's identity is its `id`: the same request forwarded
//! again with a time update is not a new seek, a fresh request to the same
//! position is.

/// A player seek, as `Watch.js` forwards it: a fresh object per seek.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeekRequest {
    pub id: u64,
    pub seconds: f64,
}

/// The Watch seeking handler forwards the player position even before
/// loading completes; `has_loaded` does not gate it.
pub fn handle_player_seeking(id: u64, player_current_time_seconds: f64) -> SeekRequest {
    SeekRequest {
        id,
        seconds: player_current_time_seconds,
    }
}

/// A chat instance reduced to what starting it reads. The caller passes the
/// raw instance, never a Vue proxy, so its private-field methods work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatInstance {
    pub is_replay: bool,
    pub starts: usize,
}

impl ChatInstance {
    pub fn start(&mut self) {
        self.starts += 1;
    }
}

/// Starts the passed chat instance without proxying its private fields.
pub fn start_passed_chat_instance(instance: &mut ChatInstance) {
    instance.start();
}

/// A buffered replay comment and the player position it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReplayComment {
    pub offset_ms: i64,
    pub comment: String,
}

/// Replay chat position state: what is on screen, what is buffered, and a
/// seek that arrived before the chat instance was ready.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayPosition {
    /// Comments on screen, oldest first.
    pub comments: Vec<String>,
    pub pending_replay_comments: Vec<PendingReplayComment>,
    /// Player position the replay has been fetched up to, in milliseconds.
    pub replay_fetched_until_ms: i64,
    /// Seeks the caller must perform on the chat instance, in milliseconds.
    pub seek_requests_ms: Vec<f64>,
    /// How often the caller must request more replay comments.
    pub poll_requests: usize,
    is_replay: bool,
    instance_ready: bool,
    pending_replay_seek_seconds: Option<f64>,
    last_seek_request_id: Option<u64>,
}

impl Default for ReplayPosition {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayPosition {
    pub fn new() -> Self {
        Self {
            comments: Vec::new(),
            pending_replay_comments: Vec::new(),
            replay_fetched_until_ms: 0,
            seek_requests_ms: Vec::new(),
            poll_requests: 0,
            is_replay: false,
            instance_ready: false,
            pending_replay_seek_seconds: None,
            last_seek_request_id: None,
        }
    }

    /// The chat instance exists and is a replay (or not), before it starts.
    pub fn set_instance(&mut self, is_replay: bool, ready: bool) {
        self.is_replay = is_replay;
        self.instance_ready = ready;
    }

    pub fn pending_replay_seek_seconds(&self) -> Option<f64> {
        self.pending_replay_seek_seconds
    }

    /// Drops everything on screen, which is what switching to a different
    /// part of the video leaves behind.
    pub fn clear_chat(&mut self) {
        self.comments.clear();
        self.pending_replay_comments.clear();
        self.replay_fetched_until_ms = 0;
    }

    /// Shows every buffered replay message the player has reached by now.
    pub fn release_replay_comments(&mut self, current_seconds: f64) {
        let current_offset_ms = current_seconds * 1000.0;
        let mut due_count = 0;
        while due_count < self.pending_replay_comments.len()
            && self.pending_replay_comments[due_count].offset_ms as f64 <= current_offset_ms
        {
            due_count += 1;
        }
        let due: Vec<String> = self
            .pending_replay_comments
            .drain(..due_count)
            .map(|entry| entry.comment)
            .collect();
        self.comments.extend(due);
    }

    /// One watcher firing: the rounded playback position, the latest seek
    /// request (if any), and whether the player is offline. The seek
    /// request stays the same object across time updates until the next
    /// seek replaces it.
    pub fn on_playback_update(
        &mut self,
        current_time_seconds: f64,
        seek_request: Option<SeekRequest>,
        offline: bool,
    ) {
        let seeked =
            seek_request.is_some_and(|request| Some(request.id) != self.last_seek_request_id);
        self.last_seek_request_id = seek_request.map(|request| request.id);

        if !self.instance_ready {
            // Metadata loading can finish after a paused seek. Keep its
            // precision, but use the latest playback position if playback
            // has since moved on.
            if seeked {
                self.pending_replay_seek_seconds = seek_request.map(|request| request.seconds);
            } else if self
                .pending_replay_seek_seconds
                .is_some_and(|pending| current_time_seconds != pending.floor())
            {
                self.pending_replay_seek_seconds = None;
            }
            return;
        }
        if !self.is_replay {
            return;
        }

        if offline {
            if seeked {
                self.pending_replay_seek_seconds = seek_request.map(|request| request.seconds);
            } else if self
                .pending_replay_seek_seconds
                .is_some_and(|pending| current_time_seconds != pending.floor())
            {
                self.pending_replay_seek_seconds = Some(current_time_seconds);
            }
            if self.pending_replay_seek_seconds.is_some() {
                return;
            }
        }

        if seeked || self.pending_replay_seek_seconds.is_some() {
            // Only an actual player seek invalidates chat. Delayed time
            // updates can span many seconds on a busy or backgrounded
            // renderer during ordinary playback.
            self.clear_chat();
            let seconds = if seeked {
                seek_request.map_or(0.0, |request| request.seconds)
            } else {
                self.pending_replay_seek_seconds.unwrap_or(0.0)
            };
            self.seek_requests_ms.push(seconds * 1000.0);
            self.pending_replay_seek_seconds = None;
        } else {
            self.release_replay_comments(current_time_seconds);
        }

        self.poll_requests += 1;
    }

    /// The chat instance starts: a replay seeks to a pending seek if one
    /// arrived during loading, else to the current playback position (videos
    /// opened at a saved watch progress start midway through the replay).
    pub fn start_chat_instance(&mut self, instance_is_replay: bool, current_time_seconds: f64) {
        self.is_replay = instance_is_replay;
        self.instance_ready = true;
        let start_seconds = self
            .pending_replay_seek_seconds
            .unwrap_or(current_time_seconds);
        self.pending_replay_seek_seconds = None;
        if self.is_replay && start_seconds > 0.0 {
            self.seek_requests_ms.push(start_seconds * 1000.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(is_replay: bool, ready: bool) -> ReplayPosition {
        let mut chat = ReplayPosition::new();
        chat.set_instance(is_replay, ready);
        chat.comments = vec!["already visible".to_string()];
        chat.pending_replay_comments = vec![PendingReplayComment {
            offset_ms: 12_000,
            comment: "next message".to_string(),
        }];
        chat.replay_fetched_until_ms = 30_000;
        chat
    }

    #[test]
    fn delayed_playback_updates_keep_visible_chat_and_release_buffered_messages() {
        let mut chat = setup(true, true);
        chat.on_playback_update(18.0, None, false);
        assert_eq!(chat.comments, ["already visible", "next message"]);
        assert!(chat.seek_requests_ms.is_empty());
        assert_eq!(chat.poll_requests, 1);
    }

    #[test]
    fn an_actual_seek_clears_old_chat_and_fetches_while_paused() {
        let mut chat = setup(true, true);
        // The rounded playback prop need not have changed before seeking.
        let seek = SeekRequest {
            id: 1,
            seconds: 10.2,
        };
        chat.on_playback_update(10.0, Some(seek), false);
        assert!(chat.comments.is_empty());
        assert_eq!(chat.seek_requests_ms, [10_200.0]);
        assert_eq!(chat.poll_requests, 1);

        // The following time update, with the same seek request, must not
        // seek again.
        chat.on_playback_update(10.0, Some(seek), false);
        assert_eq!(chat.seek_requests_ms, [10_200.0]);
    }

    #[test]
    fn repeated_seeks_to_the_same_position_are_delivered() {
        let mut chat = setup(true, true);
        for id in 1..=2 {
            chat.on_playback_update(10.0, Some(SeekRequest { id, seconds: 10.0 }), false);
        }
        assert_eq!(chat.seek_requests_ms, [10_000.0, 10_000.0]);
    }

    #[test]
    fn a_seek_and_time_update_in_the_same_render_use_the_precise_seek_position() {
        let mut chat = setup(true, true);
        chat.on_playback_update(
            600.0,
            Some(SeekRequest {
                id: 1,
                seconds: 600.25,
            }),
            false,
        );
        assert!(chat.comments.is_empty());
        assert_eq!(chat.seek_requests_ms, [600_250.0]);
        assert_eq!(chat.poll_requests, 1);
    }

    #[test]
    fn live_chat_ignores_playback_updates_and_seeks() {
        let mut chat = setup(false, true);
        chat.on_playback_update(
            600.0,
            Some(SeekRequest {
                id: 1,
                seconds: 600.0,
            }),
            false,
        );
        assert_eq!(chat.comments, ["already visible"]);
        assert!(chat.seek_requests_ms.is_empty());
        assert_eq!(chat.poll_requests, 0);
    }

    #[test]
    fn the_watch_seeking_handler_forwards_the_player_position_even_before_loading_completes() {
        // `hasLoaded: false`, player at 42.25s.
        let seek = handle_player_seeking(1, 42.25);
        let mut chat = setup(true, true);
        chat.on_playback_update(10.0, Some(seek), false);
        assert_eq!(chat.seek_requests_ms, [42_250.0]);
    }

    #[test]
    fn a_seek_during_metadata_loading_follows_the_latest_position() {
        for playback_position in [None, Some(20.0), Some(23.0)] {
            let mut chat = setup(false, false);
            let mut current_time = 10.0;
            chat.on_playback_update(
                current_time,
                Some(SeekRequest {
                    id: 1,
                    seconds: 20.9,
                }),
                false,
            );
            assert!(chat.seek_requests_ms.is_empty());
            if let Some(position) = playback_position {
                current_time = position;
                chat.on_playback_update(
                    current_time,
                    Some(SeekRequest {
                        id: 1,
                        seconds: 20.9,
                    }),
                    false,
                );
            }
            // Metadata arrives; the instance is a replay.
            chat.start_chat_instance(true, current_time);
            let expected = if playback_position == Some(23.0) {
                23_000.0
            } else {
                20_900.0
            };
            assert_eq!(chat.seek_requests_ms, [expected], "{playback_position:?}");
        }
    }

    #[test]
    fn starts_the_passed_chat_instance_without_proxying_its_private_fields() {
        let mut instance = ChatInstance {
            is_replay: true,
            starts: 0,
        };
        start_passed_chat_instance(&mut instance);
        assert_eq!(instance.starts, 1);
    }
}
