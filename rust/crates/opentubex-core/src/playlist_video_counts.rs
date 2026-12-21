//! Port of `src/renderer/helpers/playlist-video-counts.js`.
//! Tests mirror `tests/unit/playlist-video-counts.test.mjs`.
//! The caller owns reactivity (Vue `toRaw`/tracking); video ids arrive as
//! `Option<&str>`, where `None` is a missing `videoId`.

use std::collections::{HashMap, HashSet};

/// How many playlists each video id appears in. Counts rather than a plain
/// set, because the same video can be in several playlists and removing it
/// from one must not forget the others.
pub type PlaylistVideoCounts = HashMap<String, u64>;

pub fn increment_playlist_video_counts(
    counts: &mut PlaylistVideoCounts,
    videos: Option<&[Option<&str>]>,
) {
    let Some(videos) = videos else { return };
    for video_id in videos.iter().flatten() {
        *counts.entry((*video_id).to_owned()).or_insert(0) += 1;
    }
}

pub fn decrement_playlist_video_counts(
    counts: &mut PlaylistVideoCounts,
    videos: Option<&[Option<&str>]>,
) {
    let Some(videos) = videos else { return };
    for video_id in videos.iter().flatten() {
        match counts.get(*video_id) {
            Some(&count) if count > 1 => {
                counts.insert((*video_id).to_owned(), count - 1);
            }
            Some(_) => {
                counts.remove(*video_id);
            }
            None => {}
        }
    }
}

/// Rebuilds the counts in place, so the map identity that consumers already
/// track survives a bulk replacement of the playlists. Each playlist is its
/// video ids, or `None` when it has no `videos` list.
pub fn reset_playlist_video_counts(
    counts: &mut PlaylistVideoCounts,
    playlists: Option<&[Option<&[Option<&str>]>]>,
) {
    counts.clear();
    let Some(playlists) = playlists else { return };
    for videos in playlists {
        increment_playlist_video_counts(counts, *videos);
    }
}

/// The saved videos a "Hide saved videos" scope leaves out.
pub enum SavedVideoIds<'a> {
    Counts(&'a PlaylistVideoCounts),
    Ids(HashSet<String>),
}

impl SavedVideoIds<'_> {
    pub fn has(&self, video_id: &str) -> bool {
        match self {
            Self::Counts(counts) => counts.contains_key(video_id),
            Self::Ids(ids) => ids.contains(video_id),
        }
    }
}

/// `None` when the scope leaves out none. `favorites`/`watch_later` are the
/// video ids of those playlists, or `None` when the playlist is missing.
pub fn get_saved_video_ids<'a>(
    scope: &str,
    counts: &'a PlaylistVideoCounts,
    favorites: Option<&[Option<&str>]>,
    watch_later: Option<&[Option<&str>]>,
) -> Option<SavedVideoIds<'a>> {
    match scope {
        "allPlaylists" => Some(SavedVideoIds::Counts(counts)),
        "favoritesAndWatchLater" => {
            let mut ids = HashSet::new();
            for videos in [favorites, watch_later].into_iter().flatten() {
                if videos.is_empty() {
                    continue;
                }
                for video_id in videos.iter().flatten() {
                    ids.insert((*video_id).to_owned());
                }
            }
            Some(SavedVideoIds::Ids(ids))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids<'a>(videos: &'a [&'a str]) -> Vec<Option<&'a str>> {
        videos.iter().map(|id| Some(*id)).collect()
    }

    #[test]
    fn a_video_stays_known_while_another_playlist_still_holds_it() {
        let mut counts = PlaylistVideoCounts::new();

        increment_playlist_video_counts(&mut counts, Some(&ids(&["a", "b"])));
        increment_playlist_video_counts(&mut counts, Some(&ids(&["a"])));

        decrement_playlist_video_counts(&mut counts, Some(&ids(&["a"])));
        assert!(counts.contains_key("a"), "still in the second playlist");

        decrement_playlist_video_counts(&mut counts, Some(&ids(&["a"])));
        assert!(!counts.contains_key("a"));
        assert!(counts.contains_key("b"));
    }

    #[test]
    fn resetting_rebuilds_from_the_given_playlists() {
        let mut counts = PlaylistVideoCounts::new();
        let first = ids(&["a", "b"]);
        let second = ids(&["b"]);

        reset_playlist_video_counts(&mut counts, Some(&[Some(&first), Some(&second), None]));
        let mut sorted: Vec<_> = counts.iter().collect();
        sorted.sort();
        assert_eq!(sorted, [(&"a".to_owned(), &1), (&"b".to_owned(), &2)]);

        reset_playlist_video_counts(&mut counts, Some(&[]));
        assert!(counts.is_empty());
    }

    #[test]
    fn duplicate_entries_of_one_video_in_a_single_playlist_are_counted_separately() {
        let mut counts = PlaylistVideoCounts::new();

        // Bulk adds intentionally allow duplicates, so one removal must not
        // make the video look unsaved while a second copy is still there.
        increment_playlist_video_counts(&mut counts, Some(&ids(&["a", "a"])));

        decrement_playlist_video_counts(&mut counts, Some(&ids(&["a"])));
        assert!(counts.contains_key("a"));

        decrement_playlist_video_counts(&mut counts, Some(&ids(&["a"])));
        assert!(!counts.contains_key("a"));
    }

    #[test]
    fn missing_lists_and_ids_are_ignored() {
        let mut counts = PlaylistVideoCounts::new();
        increment_playlist_video_counts(&mut counts, None);
        increment_playlist_video_counts(&mut counts, Some(&[None, Some("a")]));
        decrement_playlist_video_counts(&mut counts, None);
        decrement_playlist_video_counts(&mut counts, Some(&[None, Some("unknown")]));
        assert_eq!(counts.get("a"), Some(&1));

        reset_playlist_video_counts(&mut counts, None);
        assert!(counts.is_empty());
    }

    #[test]
    fn saved_video_scopes() {
        let mut counts = PlaylistVideoCounts::new();
        increment_playlist_video_counts(&mut counts, Some(&ids(&["a", "b"])));

        let all = get_saved_video_ids("allPlaylists", &counts, None, None).unwrap();
        assert!(all.has("a") && all.has("b") && !all.has("c"));

        let favorites = ids(&["a"]);
        let some =
            get_saved_video_ids("favoritesAndWatchLater", &counts, Some(&favorites), None).unwrap();
        assert!(some.has("a") && !some.has("b"));

        assert!(get_saved_video_ids("off", &counts, None, None).is_none());
    }
}
