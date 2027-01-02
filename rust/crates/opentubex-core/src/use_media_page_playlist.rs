//! The pure decisions of `useMediaPagePlaylist.js`
//! (`src/renderer/composables/useMediaPagePlaylist.js`), the user
//! playlist a media page plays an entry of: its playing order, the
//! next entry, returning after the watch queue, and removing
//! watched entries.
//!
//! Caller boundary: Vue reactivity and watchers, the store, route
//! objects, sorting and shuffling themselves, toasts and i18n stay
//! with the caller, which passes IDs and boolean results in. There
//! is no JavaScript unit test for this composable, so the tests
//! below follow its rules. Preserved quirks: a synced playlist
//! sorted by YouTube plays in its saved order, a new shuffle starts
//! at the playing entry, and the entry after a removed one stays
//! the one that followed it.

/// The session tab when the page has no tab ID.
pub const DEFAULT_TAB_ID: &str = "web";
/// The sort value a YouTube-sorted synced playlist plays in: the
/// order YouTube lists them, which is how they are saved.
pub const CUSTOM_SORT: &str = "custom";

pub fn session_tab_id(tab_id: Option<&str>) -> &str {
    tab_id.unwrap_or(DEFAULT_TAB_ID)
}

/// The playlist a route names: only a user playlist with a string
/// ID. Returns the ID to look up.
pub fn route_playlist_id<'a>(
    playlist_type: Option<&str>,
    playlist_id: Option<&'a str>,
) -> Option<&'a str> {
    (playlist_type == Some("user"))
        .then_some(playlist_id)
        .flatten()
}

/// The order entries play in: YouTube-sorted synced playlists keep
/// their saved order instead of the chosen sort.
pub fn playing_sort_order(sorted_by_youtube: bool, sort_order: &str) -> &str {
    if sorted_by_youtube {
        CUSTOM_SORT
    } else {
        sort_order
    }
}

/// The store key of a user playlist's reversed state.
pub fn reverse_state_key(playlist_id: &str) -> String {
    format!("user:{playlist_id}")
}

/// One playlist entry's IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryIds<'a> {
    pub playlist_item_id: &'a str,
    pub video_id: &'a str,
}

/// The playing entry's index: by playlist item ID when the route
/// carries one, else by the page's history ID.
pub fn find_current_index(
    items: &[EntryIds],
    playlist_item_id: Option<&str>,
    history_id: Option<&str>,
) -> Option<usize> {
    match playlist_item_id {
        Some(id) => items.iter().position(|item| item.playlist_item_id == id),
        None => items
            .iter()
            .position(|item| Some(item.video_id) == history_id),
    }
}

/// A tab's playlist session applies only while it names the
/// playlist on the page.
pub fn session_applies(session_key: Option<&str>, playlist_key: Option<&str>) -> bool {
    session_key.is_some() && session_key == playlist_key
}

/// How the tab plays the playlist, shared with the watch page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionDefaults {
    pub shuffle: bool,
    pub shuffle_from_default: bool,
    pub loop_playlist: bool,
}

/// Opened outside the watch page, the playlist starts with its
/// defaults: its own shuffle setting, no loop, no shuffled order.
pub fn session_defaults(shuffle_by_default: bool) -> SessionDefaults {
    SessionDefaults {
        shuffle: shuffle_by_default,
        shuffle_from_default: shuffle_by_default,
        loop_playlist: false,
    }
}

/// What the shuffle watcher does with the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShuffleAction {
    /// No playlist on the page.
    None,
    /// Not shuffling and no session yet: store the defaults.
    StoreDefaults,
    /// Not shuffling with a session: leave it.
    Leave,
    /// Shuffling with a stored order: keep it, updated for entries
    /// added or removed since.
    UpdateOrder,
    /// Shuffling without an order: start a new one at the playing
    /// entry, like on the watch page.
    StartOrder,
}

pub fn shuffle_action(
    has_playlist: bool,
    shuffle: bool,
    has_session: bool,
    has_order: bool,
) -> ShuffleAction {
    if !has_playlist {
        ShuffleAction::None
    } else if !shuffle {
        if has_session {
            ShuffleAction::Leave
        } else {
            ShuffleAction::StoreDefaults
        }
    } else if has_order {
        ShuffleAction::UpdateOrder
    } else {
        ShuffleAction::StartOrder
    }
}

/// The next entry after the playing one, wrapping to the first
/// when the tab loops the playlist.
pub fn following_index(
    current: Option<usize>,
    item_count: usize,
    loop_playlist: bool,
) -> Option<usize> {
    let current = current?;
    if current + 1 < item_count {
        Some(current + 1)
    } else if loop_playlist && item_count > 0 {
        Some(0)
    } else {
        None
    }
}

/// The remembered following entry clears once it has left the
/// playlist and the playing entry is gone too, as when it was
/// removed once watched.
pub fn following_clears(
    current_found: bool,
    has_following: bool,
    following_still_listed: bool,
) -> bool {
    !current_found && has_following && !following_still_listed
}

/// Opening anything but the route the queue opened leaves the
/// interrupted playlist behind.
pub fn after_queue_clears(has_after_queue: bool, queued_path_matches: bool) -> bool {
    has_after_queue && !queued_path_matches
}

/// Which continuation the queue interruption records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptSource {
    /// The playlist the queue already interrupted continues.
    AlreadyInterrupted,
    /// This page's playlist continues with its next entry.
    NextEntry,
    /// Nothing continues after the queue.
    Nothing,
}

pub fn interrupt_source(has_after_queue: bool, has_next_item: bool) -> InterruptSource {
    if has_after_queue {
        InterruptSource::AlreadyInterrupted
    } else if has_next_item {
        InterruptSource::NextEntry
    } else {
        InterruptSource::Nothing
    }
}

/// The autoplay choice for the playlist that continues next: the
/// interrupted one's recorded choice wins over the stored one.
pub fn autoplay_choice<T: Copy>(interrupted: Option<T>, stored: Option<T>) -> Option<T> {
    interrupted.or(stored)
}

/// Whether the playing entry is removed as watched: only when the
/// playlist removes watched entries, never in incognito, and only
/// once finished or past the threshold while playing.
pub fn should_remove_watched(
    remove_watched_enabled: bool,
    incognito: bool,
    finished: bool,
    playing: bool,
    reached_threshold: bool,
) -> bool {
    remove_watched_enabled && !incognito && (finished || (playing && reached_threshold))
}

/// The once-only key of a removed entry, so one entry is never
/// removed twice.
pub fn removed_entry_key(playlist_id: &str, playlist_item_id: &str) -> String {
    format!("{playlist_id}\n{playlist_item_id}")
}

/// Whether a playlist also loses videos watched outside it: only
/// with both removal preferences on.
pub fn removes_watched_elsewhere(
    remove_watched_videos: bool,
    remove_watched_videos_elsewhere: bool,
) -> bool {
    remove_watched_videos && remove_watched_videos_elsewhere
}

/// Playback that goes back to within this position starts over.
pub const REPLAY_START_SECONDS: f64 = 5.0;

/// One playlist considered for a watched-elsewhere removal. The
/// threshold is already normalized; `None` uses the global watched
/// percentage threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElsewherePlaylist<'a> {
    pub id: &'a str,
    pub remove_watched_videos: bool,
    pub remove_watched_videos_elsewhere: bool,
    pub threshold: Option<i64>,
    pub contains_video: bool,
}

/// `createWatchedElsewhereRemovals`: finds the playlists that lose
/// the playing video although it does not play from them. Each
/// playlist is handled once until the video starts over, so a video
/// saved again after it was removed stays, and time updates do not
/// search the playlists again. Create one for each video that plays;
/// `scope` separates profiles that can share a playlist ID.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchedElsewhereRemovals {
    handled: Vec<String>,
    position: f64,
}

impl WatchedElsewhereRemovals {
    pub fn new() -> Self {
        Self::default()
    }

    /// The playlist IDs to remove the video from now.
    /// `has_watched_enough` answers for a playlist's own threshold,
    /// or the global one when it is `None`. Nothing is removed in
    /// incognito, before the playlists are ready, or before the
    /// video has played long enough to join the history
    /// (`engaged`); the playing playlist only loses its playing
    /// entry, never the video through this path.
    pub fn take_removals(
        &mut self,
        playlists: &[ElsewherePlaylist],
        playing_playlist_id: Option<&str>,
        scope: &str,
        seconds: f64,
        playlists_ready: bool,
        engaged: bool,
        incognito: bool,
        has_watched_enough: impl Fn(Option<i64>) -> bool,
    ) -> Vec<String> {
        // From the position, as Repeat, the queue, skips, the seek
        // bar and opening it again all start it over differently.
        if seconds < self.position && seconds < REPLAY_START_SECONDS {
            self.handled.clear();
        }
        self.position = seconds;
        if !playlists_ready || !engaged || incognito {
            return Vec::new();
        }
        let mut removals = Vec::new();
        for playlist in playlists {
            if !removes_watched_elsewhere(
                playlist.remove_watched_videos,
                playlist.remove_watched_videos_elsewhere,
            ) || Some(playlist.id) == playing_playlist_id
            {
                continue;
            }
            let key = format!("{scope}\n{}", playlist.id);
            if self.handled.contains(&key) || !has_watched_enough(playlist.threshold) {
                continue;
            }
            self.handled.push(key);
            if playlist.contains_video {
                removals.push(playlist.id.to_string());
            }
        }
        removals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_and_sort_rules() {
        assert_eq!(session_tab_id(None), "web");
        assert_eq!(session_tab_id(Some("t1")), "t1");
        assert_eq!(route_playlist_id(Some("user"), Some("p1")), Some("p1"));
        assert_eq!(route_playlist_id(Some("youtube"), Some("p1")), None);
        assert_eq!(route_playlist_id(Some("user"), None), None);
        assert_eq!(playing_sort_order(true, "title"), "custom");
        assert_eq!(playing_sort_order(false, "title"), "title");
        assert_eq!(reverse_state_key("p1"), "user:p1");
    }

    #[test]
    fn current_entry_by_item_id_then_video_id() {
        let items = [
            EntryIds {
                playlist_item_id: "i1",
                video_id: "v1",
            },
            EntryIds {
                playlist_item_id: "i2",
                video_id: "v1",
            },
        ];
        assert_eq!(find_current_index(&items, Some("i2"), Some("v1")), Some(1));
        assert_eq!(find_current_index(&items, None, Some("v1")), Some(0));
        assert_eq!(find_current_index(&items, Some("gone"), Some("v1")), None);
    }

    #[test]
    fn session_and_shuffle_decisions() {
        assert!(session_applies(Some("k"), Some("k")));
        assert!(!session_applies(Some("k"), Some("other")));
        assert!(!session_applies(None, None));
        assert_eq!(
            session_defaults(true),
            SessionDefaults {
                shuffle: true,
                shuffle_from_default: true,
                loop_playlist: false
            }
        );
        assert_eq!(
            shuffle_action(false, true, false, false),
            ShuffleAction::None
        );
        assert_eq!(
            shuffle_action(true, false, false, false),
            ShuffleAction::StoreDefaults
        );
        assert_eq!(
            shuffle_action(true, false, true, false),
            ShuffleAction::Leave
        );
        assert_eq!(
            shuffle_action(true, true, true, true),
            ShuffleAction::UpdateOrder
        );
        assert_eq!(
            shuffle_action(true, true, false, false),
            ShuffleAction::StartOrder
        );
    }

    #[test]
    fn following_and_queue_continuation() {
        assert_eq!(following_index(Some(0), 3, false), Some(1));
        assert_eq!(following_index(Some(2), 3, false), None);
        assert_eq!(following_index(Some(2), 3, true), Some(0));
        assert_eq!(following_index(None, 3, true), None);
        assert!(following_clears(false, true, false));
        assert!(!following_clears(false, true, true));
        assert!(after_queue_clears(true, false));
        assert!(!after_queue_clears(true, true));
        assert_eq!(
            interrupt_source(true, true),
            InterruptSource::AlreadyInterrupted
        );
        assert_eq!(interrupt_source(false, true), InterruptSource::NextEntry);
        assert_eq!(interrupt_source(false, false), InterruptSource::Nothing);
        assert_eq!(autoplay_choice(Some(false), Some(true)), Some(false));
        assert_eq!(autoplay_choice(None, Some(true)), Some(true));
    }

    #[test]
    fn watched_removal_gates() {
        assert!(should_remove_watched(true, false, true, false, false));
        assert!(should_remove_watched(true, false, false, true, true));
        assert!(!should_remove_watched(true, false, false, false, true));
        assert!(!should_remove_watched(true, true, true, true, true));
        assert!(!should_remove_watched(false, false, true, true, true));
        assert_eq!(removed_entry_key("p1", "i1"), "p1\ni1");
    }
    fn elsewhere(id: &str, threshold: Option<i64>) -> ElsewherePlaylist<'_> {
        ElsewherePlaylist {
            id,
            remove_watched_videos: true,
            remove_watched_videos_elsewhere: true,
            threshold,
            contains_video: true,
        }
    }

    #[test]
    fn watched_elsewhere_needs_both_preferences_and_outside_playback() {
        assert!(removes_watched_elsewhere(true, true));
        assert!(!removes_watched_elsewhere(true, false));
        assert!(!removes_watched_elsewhere(false, true));
        let mut off = elsewhere("off", None);
        off.remove_watched_videos_elsewhere = false;
        let playlists = [elsewhere("playing", None), elsewhere("other", None), off];
        let mut removals = WatchedElsewhereRemovals::new();
        // Played from History/search: no playing playlist, both
        // elsewhere playlists lose the video, the off one stays.
        assert_eq!(
            removals.take_removals(&playlists, None, "", 60.0, true, true, false, |_| true),
            ["playing", "other"]
        );
        // Played from "playing": it is excluded here, its entry goes
        // through the playing-entry path instead.
        let mut removals = WatchedElsewhereRemovals::new();
        assert_eq!(
            removals.take_removals(
                &playlists,
                Some("playing"),
                "",
                60.0,
                true,
                true,
                false,
                |_| true
            ),
            ["other"]
        );
    }

    #[test]
    fn watched_elsewhere_own_threshold_else_global_and_gates() {
        let playlists = [elsewhere("own", Some(50)), elsewhere("global", None)];
        let mut removals = WatchedElsewhereRemovals::new();
        // Watched enough for the global threshold, not the own 50.
        assert_eq!(
            removals.take_removals(&playlists, None, "", 60.0, true, true, false, |threshold| {
                threshold.is_none()
            }),
            ["global"]
        );
        // The own-threshold playlist was not handled, so reaching
        // its threshold later still removes.
        assert_eq!(
            removals.take_removals(&playlists, None, "", 90.0, true, true, false, |_| true),
            ["own"]
        );
        for (ready, engaged, incognito) in [
            (false, true, false),
            (true, false, false),
            (true, true, true),
        ] {
            let mut removals = WatchedElsewhereRemovals::new();
            assert!(removals
                .take_removals(
                    &playlists,
                    None,
                    "",
                    60.0,
                    ready,
                    engaged,
                    incognito,
                    |_| true
                )
                .is_empty());
        }
    }

    #[test]
    fn watched_elsewhere_once_until_replay_and_per_scope() {
        let playlists = [elsewhere("p1", None)];
        let mut removals = WatchedElsewhereRemovals::new();
        let take = |removals: &mut WatchedElsewhereRemovals, scope: &str, seconds: f64| {
            removals.take_removals(&playlists, None, scope, seconds, true, true, false, |_| {
                true
            })
        };
        assert_eq!(take(&mut removals, "a", 60.0), ["p1"]);
        // Saved again after removal: stays until the video restarts.
        assert!(take(&mut removals, "a", 61.0).is_empty());
        // Another profile's same-ID playlist is separate.
        assert_eq!(take(&mut removals, "b", 62.0), ["p1"]);
        // Back near the start counts as played again.
        assert_eq!(take(&mut removals, "a", 2.0), ["p1"]);
        // A seek back that stays past the start does not reset.
        assert!(take(&mut removals, "a", 30.0).is_empty());
        assert!(take(&mut removals, "a", 10.0).is_empty());
        // Not containing the video is still handled once.
        let mut missing = elsewhere("p2", None);
        missing.contains_video = false;
        let mut removals = WatchedElsewhereRemovals::new();
        assert!(removals
            .take_removals(&[missing], None, "", 60.0, true, true, false, |_| true)
            .is_empty());
        missing.contains_video = true;
        assert!(removals
            .take_removals(&[missing], None, "", 61.0, true, true, false, |_| true)
            .is_empty());
    }
}
