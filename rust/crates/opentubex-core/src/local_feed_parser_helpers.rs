//! Small helpers of `src/renderer/helpers/api/local-feed-parsers.js`
//! that the earlier ports left with the caller:
//! `isLocalPlaylistAlertError`, `getShortsLockupThumbnailUrl`,
//! `parseLocalChannelShorts`, `parseLocalListPlaylists`, and the
//! lockup metadata `findPartText` search.
//!
//! Caller boundary: the youtubei.js nodes stay with the caller,
//! which hands in the fields these helpers read and parses each
//! Short and playlist through the already ported parsers
//! (`local_shorts_parser`, `local_playlist_types`,
//! `local_lockup_video`). No JavaScript unit test covers these
//! helpers directly, so the tests follow the source branches.

/// A failed playlist load's error, reduced to what
/// `isLocalPlaylistAlertError` reads: its message, and its `info`
/// type and alert type when it carries them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaylistLoadError<'a> {
    pub message: Option<&'a str>,
    pub info_type: Option<&'a str>,
    pub alert_type: Option<&'a str>,
}

/// Whether youtubei.js failed to load a playlist because YouTube
/// shows an error alert, such as that it does not exist or that its
/// type is unviewable. Only the alert's type says that, as YouTube
/// translates its message; the one English message is matched
/// exactly, punctuation included.
pub fn is_local_playlist_alert_error(error: Option<&PlaylistLoadError<'_>>) -> bool {
    let Some(error) = error else {
        return false;
    };
    error.message == Some("The playlist does not exist.")
        || (error.info_type == Some("Alert") && error.alert_type == Some("ERROR"))
}

/// `getShortsLockupThumbnailUrl`: a Shorts lockup's thumbnail URL at
/// `index`, counting from the end for a negative index as
/// JavaScript's `at` does. The lockup's own thumbnail list wins
/// when it has entries; an empty or missing list falls back to the
/// thumbnail view model's image list. An index outside the chosen
/// list, or no list at all, is no URL. The caller passes each
/// thumbnail's URL, with `None` where a thumbnail carries none.
pub fn shorts_lockup_thumbnail_url<'a>(
    thumbnail: Option<&[Option<&'a str>]>,
    thumbnail_view_model_image: Option<&[Option<&'a str>]>,
    index: i64,
) -> Option<&'a str> {
    let thumbnails = match thumbnail {
        Some(list) if !list.is_empty() => list,
        _ => thumbnail_view_model_image?,
    };
    let position = if index < 0 {
        thumbnails.len() as i64 + index
    } else {
        index
    };
    if position < 0 {
        return None;
    }
    thumbnails.get(position as usize).copied().flatten()
}

/// `parseLocalChannelShorts`: every Short on a channel parses, in
/// order, with the channel as its author; none are dropped, as
/// `parseShort` always returns a video.
pub fn parse_local_channel_shorts<T, U>(
    shorts: &[T],
    channel_id: Option<&str>,
    channel_name: Option<&str>,
    mut parse_short: impl FnMut(&T, Option<&str>, Option<&str>) -> U,
) -> Vec<U> {
    shorts
        .iter()
        .map(|short| parse_short(short, channel_id, channel_name))
        .collect()
}

/// `parseLocalListPlaylists`: every playlist parses with the
/// channel as its fallback author, and the ones the parser rejects
/// (`None`, as a members-only lockup is) are dropped, order kept.
pub fn parse_local_list_playlists<T, U>(
    playlists: &[T],
    channel_id: Option<&str>,
    channel_name: Option<&str>,
    mut parse_playlist: impl FnMut(&T, Option<&str>, Option<&str>) -> Option<U>,
) -> Vec<U> {
    playlists
        .iter()
        .filter_map(|playlist| parse_playlist(playlist, channel_id, channel_name))
        .collect()
}

/// The lockup metadata `findPartText` search: the first part text
/// that is present, non-empty, and satisfies `predicate`, searching
/// every metadata part in row order, byline included. Parts without
/// a text, and empty texts, are skipped without asking the
/// predicate, as the source's `part.text?.text && predicate(...)`
/// short-circuits.
pub fn find_part_text<'a>(
    part_texts: &[Option<&'a str>],
    mut predicate: impl FnMut(&str) -> bool,
) -> Option<&'a str> {
    part_texts
        .iter()
        .copied()
        .flatten()
        .find(|text| !text.is_empty() && predicate(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_alert_is_recognized_by_message_or_alert_type() {
        let message = PlaylistLoadError {
            message: Some("The playlist does not exist."),
            ..Default::default()
        };
        assert!(is_local_playlist_alert_error(Some(&message)));
        // The message match is exact: no period, another case, or a
        // translated message does not count on its own.
        for text in [
            "The playlist does not exist",
            "the playlist does not exist.",
            "Die Playlist existiert nicht.",
        ] {
            let error = PlaylistLoadError {
                message: Some(text),
                ..Default::default()
            };
            assert!(!is_local_playlist_alert_error(Some(&error)), "{text}");
        }
        // An error alert counts whatever its translated message says.
        let alert = PlaylistLoadError {
            message: Some("Diese Playlist ist nicht verfügbar."),
            info_type: Some("Alert"),
            alert_type: Some("ERROR"),
        };
        assert!(is_local_playlist_alert_error(Some(&alert)));
        // Other alert types and other info types do not.
        for (info_type, alert_type) in [
            (Some("Alert"), Some("INFO")),
            (Some("Alert"), None),
            (Some("Error"), Some("ERROR")),
            (None, Some("ERROR")),
        ] {
            let error = PlaylistLoadError {
                message: None,
                info_type,
                alert_type,
            };
            assert!(!is_local_playlist_alert_error(Some(&error)));
        }
        assert!(!is_local_playlist_alert_error(None));
        assert!(!is_local_playlist_alert_error(Some(
            &PlaylistLoadError::default()
        )));
    }

    #[test]
    fn the_lockup_thumbnail_list_wins_over_the_view_model() {
        let own = [Some("own-0"), Some("own-1")];
        let view_model = [Some("vm-0"), Some("vm-1"), Some("vm-2")];
        assert_eq!(
            shorts_lockup_thumbnail_url(Some(&own), Some(&view_model), 0),
            Some("own-0")
        );
        // A negative index counts from the end, for the low
        // resolution thumbnail.
        assert_eq!(
            shorts_lockup_thumbnail_url(Some(&own), Some(&view_model), -1),
            Some("own-1")
        );
        // An empty or missing own list falls back to the view model.
        assert_eq!(
            shorts_lockup_thumbnail_url(Some(&[]), Some(&view_model), -1),
            Some("vm-2")
        );
        assert_eq!(
            shorts_lockup_thumbnail_url(None, Some(&view_model), 1),
            Some("vm-1")
        );
        // Outside the chosen list there is no URL, even when the
        // other list is longer.
        assert_eq!(
            shorts_lockup_thumbnail_url(Some(&own), Some(&view_model), 2),
            None
        );
        assert_eq!(
            shorts_lockup_thumbnail_url(Some(&own), Some(&view_model), -3),
            None
        );
        assert_eq!(shorts_lockup_thumbnail_url(None, None, 0), None);
        assert_eq!(shorts_lockup_thumbnail_url(Some(&[]), None, 0), None);
        // A thumbnail without a URL reads as none.
        let urlless = [None, Some("own-1")];
        assert_eq!(
            shorts_lockup_thumbnail_url(Some(&urlless), Some(&view_model), 0),
            None
        );
    }

    #[test]
    fn channel_shorts_all_parse_with_the_channel_as_author() {
        let parsed = parse_local_channel_shorts(
            &["short1", "short2"],
            Some("channel1"),
            Some("Channel"),
            |short, channel_id, channel_name| {
                format!(
                    "{short} by {} ({})",
                    channel_name.unwrap_or("?"),
                    channel_id.unwrap_or("?")
                )
            },
        );
        assert_eq!(
            parsed,
            [
                "short1 by Channel (channel1)",
                "short2 by Channel (channel1)"
            ]
        );
        let empty: Vec<String> =
            parse_local_channel_shorts(&[] as &[&str], None, None, |short, _, _| short.to_string());
        assert!(empty.is_empty());
    }

    #[test]
    fn list_playlists_drop_the_rejected_ones() {
        let parsed = parse_local_list_playlists(
            &["list1", "members-only", "list2"],
            Some("channel1"),
            None,
            |playlist, channel_id, _| {
                if *playlist == "members-only" {
                    None
                } else {
                    Some(format!("{playlist} of {}", channel_id.unwrap_or("?")))
                }
            },
        );
        assert_eq!(parsed, ["list1 of channel1", "list2 of channel1"]);
    }

    #[test]
    fn find_part_text_skips_missing_and_empty_parts() {
        let parts = [None, Some(""), Some("Channel"), Some("3 days ago")];
        let mut asked: Vec<String> = Vec::new();
        let found = find_part_text(&parts, |text| {
            asked.push(text.to_owned());
            text.ends_with("ago")
        });
        assert_eq!(found, Some("3 days ago"));
        // The predicate only ever sees present, non-empty texts, and
        // the search stops at the first match.
        assert_eq!(asked, ["Channel".to_owned(), "3 days ago".to_owned()]);
        assert_eq!(find_part_text(&parts, |_| false), None);
        assert_eq!(find_part_text(&[], |_| true), None);
    }
}
