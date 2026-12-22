//! Share-menu playlist choice, ported from
//! `src/renderer/helpers/sharePlaylist.js`.
//!
//! Caller boundary: the JavaScript original reads the Vuex store
//! (`getSharePlaylistId`, `getPlaylist`, `getAllPlaylists`). The caller
//! passes the configured playlist ID and the IDs of all playlists, in
//! store order; this module only picks which one the system share menu's
//! "Save to playlist" entry saves to. No JS parity test exists for this
//! module, so the tests below cover the branches of the source directly.

/// The playlist the share menu saves to: the configured one while it still
/// exists and is not Favorites, else Watch Later, else the first playlist
/// that is not Favorites. `None` without playlists besides Favorites.
/// Watch Later or another playlist stands in for a deleted configured one.
pub fn get_share_playlist_id<'a>(
    configured_id: Option<&str>,
    playlist_ids: &[&'a str],
) -> Option<&'a str> {
    if let Some(configured) = configured_id {
        if configured != "favorites" {
            if let Some(found) = playlist_ids.iter().find(|id| **id == configured) {
                return Some(found);
            }
        }
    }
    if let Some(watch_later) = playlist_ids.iter().find(|id| **id == "watchLater") {
        return Some(watch_later);
    }
    playlist_ids.iter().find(|id| **id != "favorites").copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_playlist_wins_while_it_exists() {
        let playlists = ["favorites", "watchLater", "mine"];
        assert_eq!(
            get_share_playlist_id(Some("mine"), &playlists),
            Some("mine")
        );
    }

    #[test]
    fn favorites_or_deleted_configured_falls_back_to_watch_later() {
        let playlists = ["favorites", "watchLater", "mine"];
        assert_eq!(
            get_share_playlist_id(Some("favorites"), &playlists),
            Some("watchLater")
        );
        assert_eq!(
            get_share_playlist_id(Some("deleted"), &playlists),
            Some("watchLater")
        );
        assert_eq!(get_share_playlist_id(None, &playlists), Some("watchLater"));
    }

    #[test]
    fn without_watch_later_the_first_other_playlist_stands_in() {
        let playlists = ["favorites", "mine", "theirs"];
        assert_eq!(get_share_playlist_id(None, &playlists), Some("mine"));
    }

    #[test]
    fn only_favorites_or_nothing_gives_none() {
        assert_eq!(get_share_playlist_id(None, &["favorites"]), None);
        assert_eq!(get_share_playlist_id(Some("favorites"), &[]), None);
    }
}
