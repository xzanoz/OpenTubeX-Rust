//! The `GridPlaylist` and fallback `Playlist` branches of
//! `parseLocalListPlaylist` in
//! `src/renderer/helpers/api/local-feed-parsers.js`.
//! `local_playlist_types` ported these branches' type
//! flags and a reduced channel fallback; their identity,
//! thumbnail choice, and the full channel choice (a text
//! author, an `N/A` name) were left with the caller, as
//! were the `CompactStation` and `GridShow` branches
//! before `local_station_show_playlists`.
//!
//! Caller boundary: the youtubei.js node stays with the
//! caller, which hands in the fields the branches read
//! and resolves `getAuthorVerification` (ported in
//! `verified_badges`) and `getResultAuthorThumbnailUrl`
//! itself. Thumbnails are read directly in the source,
//! which throws without them; here they arrive as
//! `Option`s. No JavaScript unit test covers these
//! branches directly, so the tests follow the source.

/// A playlist's channel id as the source holds it:
/// `undefined` when no author or caller supplied one,
/// `null` when the fallback branch looked and found none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChannelId {
    #[default]
    Undefined,
    Null,
    Id(String),
}

/// The author of an ordinary playlist. youtubei.js gives
/// either a channel author or a plain text author, such
/// as the "Playlist" text of an auto-generated album.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaylistAuthor {
    Text {
        text: Option<String>,
        id: Option<String>,
    },
    Channel {
        name: Option<String>,
        id: Option<String>,
    },
}

/// A playlist node, reduced to the fields its branch
/// reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListPlaylist {
    GridPlaylist {
        id: String,
        title: String,
        thumbnail: Option<String>,
        author_name: Option<String>,
        author_id: Option<String>,
        video_count_text: String,
        author_thumbnail_url: Option<String>,
        author_verified: bool,
        author_verified_artist: bool,
    },
    Playlist {
        id: String,
        title: String,
        /// The thumbnail renderer's first thumbnail; the
        /// outer `None` is no renderer at all, which sends
        /// the branch to `thumbnail` instead.
        renderer_thumbnail: Option<Option<String>>,
        thumbnail: Option<String>,
        author: Option<PlaylistAuthor>,
        video_count_text: String,
        author_thumbnail_url: Option<String>,
        author_verified: bool,
        author_verified_artist: bool,
    },
}

/// The playlist object the branches return, without the
/// type flags `local_playlist_types` owns. `video_count`
/// is `None` for JavaScript's `NaN`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedListPlaylist {
    pub playlist_id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub channel_name: Option<String>,
    pub channel_id: ChannelId,
    pub author_verified: bool,
    pub author_verified_artist: bool,
    pub author_thumbnail_url: Option<String>,
    pub video_count: Option<i64>,
}

/// `extractNumberFromString`: the digits only, `None` for
/// JavaScript's `NaN`. Localized digits are normalized by
/// the caller, as in `local_playlist_types`.
fn extract_number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The channel of an ordinary playlist: a real author
/// wins, then the caller's channel, then an id-less
/// author text.
fn playlist_channel(
    author: Option<&PlaylistAuthor>,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> (Option<String>, ChannelId) {
    let author_id = match author {
        Some(PlaylistAuthor::Text { id, .. }) => id.as_deref(),
        Some(PlaylistAuthor::Channel { id, .. }) => id.as_deref(),
        None => None,
    };
    if author.is_some() && author_id != Some("N/A") {
        return match author {
            Some(PlaylistAuthor::Text { text, .. }) => (
                text.clone(),
                match channel_id.filter(|id| !id.is_empty()) {
                    Some(id) => ChannelId::Id(id.to_string()),
                    None => ChannelId::Null,
                },
            ),
            Some(PlaylistAuthor::Channel { name, id }) => (
                if name.as_deref() == Some("N/A") {
                    channel_name
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                        .or_else(|| name.clone())
                } else {
                    name.clone()
                },
                match id {
                    Some(id) => ChannelId::Id(id.clone()),
                    None => ChannelId::Undefined,
                },
            ),
            None => (None, ChannelId::Null),
        };
    }
    if channel_id.is_some_and(|id| !id.is_empty())
        || channel_name.is_some_and(|name| !name.is_empty())
    {
        return (
            channel_name.map(str::to_string),
            match channel_id {
                Some(id) => ChannelId::Id(id.to_string()),
                None => ChannelId::Undefined,
            },
        );
    }
    // Auto-generated album playlists don't have an author,
    // so in search results the author text is "Playlist"
    // and doesn't have a link or channel ID. A text author
    // has no `name`, so only a channel author reaches this.
    let name = match author {
        Some(PlaylistAuthor::Channel { name, .. }) => name.clone().filter(|name| !name.is_empty()),
        _ => None,
    };
    (name, ChannelId::Null)
}

/// The `GridPlaylist` and fallback branches of
/// `parseLocalListPlaylist`. A grid playlist names its
/// own channel and ignores the caller's; an ordinary one
/// falls back to it.
pub fn parse_list_playlist(
    playlist: &ListPlaylist,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> ParsedListPlaylist {
    match playlist {
        ListPlaylist::GridPlaylist {
            id,
            title,
            thumbnail,
            author_name,
            author_id,
            video_count_text,
            author_thumbnail_url,
            author_verified,
            author_verified_artist,
        } => ParsedListPlaylist {
            playlist_id: id.clone(),
            title: title.clone(),
            thumbnail: thumbnail.clone(),
            channel_name: author_name.clone(),
            channel_id: match author_id {
                Some(id) => ChannelId::Id(id.clone()),
                None => ChannelId::Undefined,
            },
            author_verified: *author_verified,
            author_verified_artist: *author_verified_artist,
            author_thumbnail_url: author_thumbnail_url.clone(),
            video_count: extract_number(video_count_text),
        },
        ListPlaylist::Playlist {
            id,
            title,
            renderer_thumbnail,
            thumbnail,
            author,
            video_count_text,
            author_thumbnail_url,
            author_verified,
            author_verified_artist,
        } => {
            let (channel_name, channel_id) =
                playlist_channel(author.as_ref(), channel_id, channel_name);
            ParsedListPlaylist {
                playlist_id: id.clone(),
                title: title.clone(),
                thumbnail: match renderer_thumbnail {
                    Some(renderer) => renderer.clone(),
                    None => thumbnail.clone(),
                },
                channel_name,
                channel_id,
                author_verified: *author_verified,
                author_verified_artist: *author_verified_artist,
                author_thumbnail_url: author_thumbnail_url.clone(),
                video_count: extract_number(video_count_text),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> ListPlaylist {
        ListPlaylist::GridPlaylist {
            id: "PLgrid".to_string(),
            title: "Grid Playlist".to_string(),
            thumbnail: Some("https://example.com/grid.jpg".to_string()),
            author_name: Some("Grid Channel".to_string()),
            author_id: Some("UCgrid".to_string()),
            video_count_text: "7 videos".to_string(),
            author_thumbnail_url: None,
            author_verified: false,
            author_verified_artist: false,
        }
    }

    fn ordinary(author: Option<PlaylistAuthor>) -> ListPlaylist {
        ListPlaylist::Playlist {
            id: "PLplain".to_string(),
            title: "Plain Playlist".to_string(),
            renderer_thumbnail: Some(Some("https://example.com/renderer.jpg".to_string())),
            thumbnail: Some("https://example.com/plain.jpg".to_string()),
            author,
            video_count_text: "9 videos".to_string(),
            author_thumbnail_url: None,
            author_verified: false,
            author_verified_artist: false,
        }
    }

    fn channel_author(name: Option<&str>, id: Option<&str>) -> Option<PlaylistAuthor> {
        Some(PlaylistAuthor::Channel {
            name: name.map(str::to_string),
            id: id.map(str::to_string),
        })
    }

    #[test]
    fn a_grid_playlist_names_its_own_channel() {
        let parsed = parse_list_playlist(&grid(), Some("UCcaller"), Some("Caller"));
        assert_eq!(parsed.playlist_id, "PLgrid");
        assert_eq!(parsed.channel_name.as_deref(), Some("Grid Channel"));
        assert_eq!(parsed.channel_id, ChannelId::Id("UCgrid".to_string()));
        assert_eq!(parsed.video_count, Some(7));
    }

    #[test]
    fn a_grid_playlist_without_an_author_has_no_channel() {
        let mut input = grid();
        if let ListPlaylist::GridPlaylist {
            author_name,
            author_id,
            ..
        } = &mut input
        {
            *author_name = None;
            *author_id = None;
        }
        let parsed = parse_list_playlist(&input, Some("UCcaller"), Some("Caller"));
        assert_eq!(parsed.channel_name, None);
        assert_eq!(parsed.channel_id, ChannelId::Undefined);
    }

    #[test]
    fn an_ordinary_playlist_prefers_its_renderer_thumbnail() {
        let parsed = parse_list_playlist(
            &ordinary(channel_author(Some("Channel"), Some("UCchannel"))),
            None,
            None,
        );
        assert_eq!(
            parsed.thumbnail.as_deref(),
            Some("https://example.com/renderer.jpg")
        );
        assert_eq!(parsed.channel_name.as_deref(), Some("Channel"));
        assert_eq!(parsed.channel_id, ChannelId::Id("UCchannel".to_string()));
        assert_eq!(parsed.video_count, Some(9));

        let mut input = ordinary(None);
        if let ListPlaylist::Playlist {
            renderer_thumbnail, ..
        } = &mut input
        {
            *renderer_thumbnail = None;
        }
        let parsed = parse_list_playlist(&input, None, None);
        assert_eq!(
            parsed.thumbnail.as_deref(),
            Some("https://example.com/plain.jpg")
        );
    }

    #[test]
    fn a_text_author_takes_the_caller_id() {
        let author = Some(PlaylistAuthor::Text {
            text: Some("Playlist".to_string()),
            id: None,
        });
        let parsed = parse_list_playlist(&ordinary(author.clone()), Some("UCcaller"), None);
        assert_eq!(parsed.channel_name.as_deref(), Some("Playlist"));
        assert_eq!(parsed.channel_id, ChannelId::Id("UCcaller".to_string()));
        // Without a caller id, the id stays null.
        let parsed = parse_list_playlist(&ordinary(author), None, Some("Caller"));
        assert_eq!(parsed.channel_name.as_deref(), Some("Playlist"));
        assert_eq!(parsed.channel_id, ChannelId::Null);
    }

    #[test]
    fn an_unreadable_author_name_falls_back_to_the_caller() {
        let parsed = parse_list_playlist(
            &ordinary(channel_author(Some("N/A"), Some("UCchannel"))),
            Some("UCcaller"),
            Some("Caller"),
        );
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
        assert_eq!(parsed.channel_id, ChannelId::Id("UCchannel".to_string()));
        // An empty caller name is falsy, so `N/A` stands.
        let parsed = parse_list_playlist(
            &ordinary(channel_author(Some("N/A"), Some("UCchannel"))),
            None,
            Some(""),
        );
        assert_eq!(parsed.channel_name.as_deref(), Some("N/A"));
    }

    #[test]
    fn an_unreadable_author_id_falls_back_to_the_caller_channel() {
        let parsed = parse_list_playlist(
            &ordinary(channel_author(Some("Channel"), Some("N/A"))),
            Some("UCcaller"),
            Some("Caller"),
        );
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
        assert_eq!(parsed.channel_id, ChannelId::Id("UCcaller".to_string()));
        // With no caller channel, the author name is last.
        let parsed = parse_list_playlist(
            &ordinary(channel_author(Some("Channel"), Some("N/A"))),
            None,
            None,
        );
        assert_eq!(parsed.channel_name.as_deref(), Some("Channel"));
        assert_eq!(parsed.channel_id, ChannelId::Null);
    }

    #[test]
    fn no_author_and_no_caller_channel_is_null() {
        let parsed = parse_list_playlist(&ordinary(None), None, None);
        assert_eq!(parsed.channel_name, None);
        assert_eq!(parsed.channel_id, ChannelId::Null);
        let parsed = parse_list_playlist(&ordinary(None), None, Some("Caller"));
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
        assert_eq!(parsed.channel_id, ChannelId::Undefined);
    }

    #[test]
    fn an_unreadable_video_count_is_nan() {
        let mut input = ordinary(None);
        if let ListPlaylist::Playlist {
            video_count_text, ..
        } = &mut input
        {
            *video_count_text = "videos".to_string();
        }
        assert_eq!(parse_list_playlist(&input, None, None).video_count, None);
    }
}
