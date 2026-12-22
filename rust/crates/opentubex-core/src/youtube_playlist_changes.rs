//! Port of `src/renderer/helpers/youtube-playlist-changes.js`. There is
//! no JavaScript unit test for this module; the tests below cover the
//! branches of the source functions.
//!
//! The playlist store reports edits of playlists synced from YouTube
//! here; YouTube sync listens and sends them to YouTube. The caller owns
//! the store and the sync work: it registers the listener with
//! [`YouTubePlaylistChangeReporter::set_listener`] and reports each edit
//! right after saving it, passing a copy of the playlist taken then (or,
//! for additions, the ID to look up). A JavaScript `undefined` or `null`
//! optional field arrives as `None`.

/// One video in a synced playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedPlaylistVideo {
    pub video_id: String,
    pub playlist_item_id: String,
    pub youtube_set_video_id: Option<String>,
}

/// The YouTube side of a synced playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedPlaylistYouTube {
    pub playlist_id: String,
    pub account_key: String,
}

/// A playlist as the store reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedPlaylist {
    pub id: String,
    pub playlist_name: String,
    pub description: Option<String>,
    pub youtube: Option<SyncedPlaylistYouTube>,
    pub videos: Vec<SyncedPlaylistVideo>,
}

/// One edit of a playlist, as reported to the listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YouTubePlaylistChange {
    Add {
        local_id: String,
        video_ids: Vec<String>,
    },
    Remove {
        playlist: SyncedPlaylist,
        videos: Vec<SyncedPlaylistVideo>,
    },
    Reorder {
        playlist: SyncedPlaylist,
        previous: Vec<SyncedPlaylistVideo>,
    },
    Details {
        playlist: SyncedPlaylist,
        playlist_name: Option<String>,
        description: Option<String>,
    },
    Order {
        playlist: SyncedPlaylist,
        sort_order: String,
    },
    Delete {
        playlist: SyncedPlaylist,
    },
}

impl YouTubePlaylistChange {
    /// The playlist the change carries, or `None` for an addition, which
    /// carries only the local ID to look up.
    pub fn playlist(&self) -> Option<&SyncedPlaylist> {
        match self {
            YouTubePlaylistChange::Add { .. } => None,
            YouTubePlaylistChange::Remove { playlist, .. }
            | YouTubePlaylistChange::Reorder { playlist, .. }
            | YouTubePlaylistChange::Details { playlist, .. }
            | YouTubePlaylistChange::Order { playlist, .. }
            | YouTubePlaylistChange::Delete { playlist } => Some(playlist),
        }
    }

    /// Whether the listener hears about this change: additions always,
    /// other edits only when the playlist is synced from YouTube.
    pub fn is_reported(&self) -> bool {
        match self.playlist() {
            None => true,
            Some(playlist) => playlist.youtube.is_some(),
        }
    }
}

/// The single registered listener, if any.
type ChangeListener = Box<dyn FnMut(&YouTubePlaylistChange)>;

#[derive(Default)]
pub struct YouTubePlaylistChangeReporter {
    listener: Option<ChangeListener>,
}

impl YouTubePlaylistChangeReporter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the listener, replacing any previous one; `None`
    /// unregisters it.
    pub fn set_listener(&mut self, listener: Option<ChangeListener>) {
        self.listener = listener;
    }

    /// Reports an edit saved just now. The listener is called only when
    /// [`YouTubePlaylistChange::is_reported`] holds for the change.
    pub fn report(&mut self, change: &YouTubePlaylistChange) {
        if change.is_reported() {
            if let Some(listener) = &mut self.listener {
                listener(change);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn playlist(synced: bool) -> SyncedPlaylist {
        SyncedPlaylist {
            id: "local".to_string(),
            playlist_name: "Mix".to_string(),
            description: None,
            youtube: synced.then(|| SyncedPlaylistYouTube {
                playlist_id: "PL1".to_string(),
                account_key: "key".to_string(),
            }),
            videos: Vec::new(),
        }
    }

    fn recording_reporter() -> (YouTubePlaylistChangeReporter, Rc<RefCell<Vec<String>>>) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&seen);
        let mut reporter = YouTubePlaylistChangeReporter::new();
        reporter.set_listener(Some(Box::new(move |change| {
            recorded.borrow_mut().push(format!("{change:?}"));
        })));
        (reporter, seen)
    }

    #[test]
    fn additions_are_always_reported() {
        let (mut reporter, seen) = recording_reporter();
        reporter.report(&YouTubePlaylistChange::Add {
            local_id: "local".to_string(),
            video_ids: vec!["v1".to_string()],
        });
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn edits_of_a_synced_playlist_are_reported() {
        let (mut reporter, seen) = recording_reporter();
        reporter.report(&YouTubePlaylistChange::Delete {
            playlist: playlist(true),
        });
        reporter.report(&YouTubePlaylistChange::Order {
            playlist: playlist(true),
            sort_order: "manual".to_string(),
        });
        assert_eq!(seen.borrow().len(), 2);
    }

    #[test]
    fn edits_of_an_unsynced_playlist_are_not_reported() {
        let (mut reporter, seen) = recording_reporter();
        reporter.report(&YouTubePlaylistChange::Remove {
            playlist: playlist(false),
            videos: Vec::new(),
        });
        reporter.report(&YouTubePlaylistChange::Details {
            playlist: playlist(false),
            playlist_name: Some("New".to_string()),
            description: None,
        });
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn reporting_without_a_listener_does_nothing() {
        let mut reporter = YouTubePlaylistChangeReporter::new();
        reporter.report(&YouTubePlaylistChange::Add {
            local_id: "local".to_string(),
            video_ids: Vec::new(),
        });
    }

    #[test]
    fn clearing_the_listener_stops_reports() {
        let (mut reporter, seen) = recording_reporter();
        reporter.set_listener(None);
        reporter.report(&YouTubePlaylistChange::Add {
            local_id: "local".to_string(),
            video_ids: Vec::new(),
        });
        assert!(seen.borrow().is_empty());
    }
}
