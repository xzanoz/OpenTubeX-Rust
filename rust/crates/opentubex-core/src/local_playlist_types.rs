//! Port of the playlist-type flags of `parseLocalListPlaylist` and the
//! playlist branch of `parseLockupView`
//! (`src/renderer/helpers/api/local-feed-parsers.js`), reduced to the
//! fields those branches read for the flags, count, and channel fallback.
//! The unit tests below mirror `tests/unit/local-playlist-types.test.mjs`.

/// A thumbnail-overlay badge of a lockup, reduced to its text and icon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Badge {
    pub text: Option<String>,
    pub icon_name: Option<String>,
}

/// The playlist shapes `parseLocalListPlaylist` distinguishes, reduced to
/// the fields read for type flags, video count, and channel fallback.
/// `overlay_icon_types` is `None` when `thumbnail_overlays` is absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistInput {
    /// `LockupView`, `GridPlaylist`, or `Playlist` (the fallback branch).
    pub node_type: String,
    /// A lockup's `content_type`, e.g. `COURSE`, `ALBUM`, `PODCAST`.
    pub content_type: Option<String>,
    pub badges: Vec<Badge>,
    pub overlay_icon_types: Option<Vec<Option<String>>>,
    pub video_count_text: Option<String>,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
}

/// The parsed fields the tests assert. A flag is `None` when the branch
/// does not set it at all, as in the JavaScript objects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistTypes {
    pub is_course: Option<bool>,
    pub is_album: Option<bool>,
    pub is_podcast: Option<bool>,
    pub video_count: Option<i64>,
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
}

/// `extractNumberFromString`: `parseInt` of the digits only, `None` for
/// JavaScript's `NaN`.
fn extract_number(text: Option<&str>) -> Option<i64> {
    let digits: String = text?.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn overlay_has(input: &PlaylistInput, icon_type: &str) -> bool {
    input.overlay_icon_types.as_ref().is_some_and(|overlays| {
        overlays
            .iter()
            .any(|icon| icon.as_deref() == Some(icon_type))
    })
}

pub fn parse_local_list_playlist(
    input: &PlaylistInput,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> PlaylistTypes {
    match input.node_type.as_str() {
        "LockupView" => {
            let content_type = input.content_type.as_deref();
            let badge_has = |icon: &str| {
                input
                    .badges
                    .iter()
                    .any(|badge| badge.icon_name.as_deref() == Some(icon))
            };
            PlaylistTypes {
                is_course: Some(content_type == Some("COURSE") || badge_has("COURSE")),
                is_album: Some(content_type == Some("ALBUM") || badge_has("music")),
                is_podcast: Some(content_type == Some("PODCAST")),
                video_count: extract_number(
                    input.badges.first().and_then(|badge| badge.text.as_deref()),
                ),
                channel_id: channel_id.map(str::to_string),
                channel_name: channel_name.map(str::to_string),
            }
        }
        "GridPlaylist" => PlaylistTypes {
            is_album: Some(overlay_has(input, "MUSIC")),
            video_count: extract_number(input.video_count_text.as_deref()),
            channel_id: input.author_id.clone(),
            channel_name: input.author_name.clone(),
            ..Default::default()
        },
        _ => {
            // An author with a real id wins; otherwise the caller's channel
            // fills in, and an id-less author text ("Playlist") is last.
            let (channel_id, channel_name) =
                if input.author_id.as_deref().is_some_and(|id| id != "N/A") {
                    (input.author_id.clone(), input.author_name.clone())
                } else if channel_id.is_some() || channel_name.is_some() {
                    (
                        channel_id.map(str::to_string),
                        channel_name.map(str::to_string),
                    )
                } else {
                    (None, input.author_name.clone())
                };
            PlaylistTypes {
                is_course: Some(overlay_has(input, "COURSE")),
                is_album: Some(overlay_has(input, "MUSIC")),
                video_count: extract_number(input.video_count_text.as_deref()),
                channel_id,
                channel_name,
                ..Default::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lockup(content_type: &str, icon_name: Option<&str>) -> PlaylistInput {
        PlaylistInput {
            node_type: "LockupView".to_string(),
            content_type: Some(content_type.to_string()),
            badges: vec![Badge {
                text: Some("12 episodes".to_string()),
                icon_name: icon_name.map(str::to_string),
            }],
            ..Default::default()
        }
    }

    fn typed_lockup(content_type: &str) -> PlaylistTypes {
        parse_local_list_playlist(
            &lockup(content_type, None),
            Some("UC-types"),
            Some("Type channel"),
        )
    }

    #[test]
    fn parses_course_lockups_with_their_playlist_type_and_channel_fallback() {
        let result = typed_lockup("COURSE");
        assert_eq!(result.is_course, Some(true));
        assert_eq!(result.video_count, Some(12));
        assert_eq!(result.channel_id.as_deref(), Some("UC-types"));
        assert_eq!(result.channel_name.as_deref(), Some("Type channel"));
    }

    #[test]
    fn parses_album_lockups_with_their_playlist_type_and_channel_fallback() {
        let result = typed_lockup("ALBUM");
        assert_eq!(result.is_album, Some(true));
        assert_eq!(result.video_count, Some(12));
        assert_eq!(result.channel_id.as_deref(), Some("UC-types"));
        assert_eq!(result.channel_name.as_deref(), Some("Type channel"));
    }

    #[test]
    fn parses_podcast_lockups_with_their_playlist_type_and_channel_fallback() {
        let result = typed_lockup("PODCAST");
        assert_eq!(result.is_podcast, Some(true));
        assert_eq!(result.video_count, Some(12));
        assert_eq!(result.channel_id.as_deref(), Some("UC-types"));
        assert_eq!(result.channel_name.as_deref(), Some("Type channel"));
    }

    #[test]
    fn recognizes_course_badges_on_ordinary_playlist_lockups() {
        let result = parse_local_list_playlist(&lockup("PLAYLIST", Some("COURSE")), None, None);
        assert_eq!(result.is_course, Some(true));
    }

    #[test]
    fn recognizes_music_badges_on_ordinary_playlist_lockups() {
        let result = parse_local_list_playlist(&lockup("PLAYLIST", Some("music")), None, None);
        assert_eq!(result.is_album, Some(true));
    }

    fn ordinary_playlist(node_type: &str, overlays: Option<Vec<Option<String>>>) -> PlaylistTypes {
        let input = PlaylistInput {
            node_type: node_type.to_string(),
            overlay_icon_types: overlays,
            video_count_text: Some("4".to_string()),
            ..Default::default()
        };
        parse_local_list_playlist(&input, None, None)
    }

    #[test]
    fn recognizes_music_overlays_on_grid_playlist_without_requiring_overlays() {
        assert_eq!(
            ordinary_playlist("GridPlaylist", None).is_album,
            Some(false)
        );
        let overlays = Some(vec![Some("MUSIC".to_string())]);
        assert_eq!(
            ordinary_playlist("GridPlaylist", overlays).is_album,
            Some(true)
        );
    }

    #[test]
    fn recognizes_music_overlays_on_playlist_without_requiring_overlays() {
        assert_eq!(ordinary_playlist("Playlist", None).is_album, Some(false));
        let music = Some(vec![Some("MUSIC".to_string())]);
        assert_eq!(ordinary_playlist("Playlist", music).is_album, Some(true));
        let course = Some(vec![Some("COURSE".to_string())]);
        assert_eq!(ordinary_playlist("Playlist", course).is_course, Some(true));
    }
}
