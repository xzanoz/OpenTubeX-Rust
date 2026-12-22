//! Playlist-page assembly, ported from `parseLocalPlaylistPage`,
//! `parseIndexedPlaylistPage`, and `getLocalPlaylistChannelName` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: youtubei.js playlist items and their parsing
//! (`parseLocalPlaylistVideo`, including the members-only-keeping parser
//! the channel index uses) stay with the caller, which hands in one
//! `Option` per raw item, in page order: `None` for an entry the parser
//! dropped. The playlist `info` arrives reduced to its author name (`Some`
//! whenever an author object exists, even with an empty name) and its
//! subtitle text.

/// One kept video of a playlist page. `index` is its position in the whole
/// playlist, or `None` on pages whose entries have no position (a show
/// season's episodes).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistPageEntry<T> {
    pub video: T,
    pub index: Option<f64>,
}

/// Keeps each video's playlist position, which the entries the parser drops
/// would otherwise shift. `offset` is the number of playlist entries before
/// this page, or `None` for pages of a show's season.
pub fn parse_local_playlist_page<T>(
    items: Vec<Option<T>>,
    offset: Option<f64>,
) -> Vec<PlaylistPageEntry<T>> {
    items
        .into_iter()
        .enumerate()
        .filter_map(|(index, video)| {
            video.map(|video| PlaylistPageEntry {
                video,
                index: offset.map(|offset| offset + index as f64),
            })
        })
        .collect()
}

/// A playlist page's videos for the channel index, including members-only
/// ones: the caller parses with the parser that keeps them, and this only
/// drops the entries it could not parse.
pub fn parse_indexed_playlist_page<T>(items: Vec<Option<T>>) -> Vec<T> {
    items.into_iter().flatten().collect()
}

/// Playlists without an author link name their channel in the subtitle,
/// before its first `•` separator.
pub fn get_local_playlist_channel_name(
    author_name: Option<&str>,
    subtitle: Option<&str>,
) -> String {
    if let Some(name) = author_name {
        return name.to_owned();
    }
    let Some(subtitle) = subtitle.filter(|subtitle| !subtitle.is_empty()) else {
        return String::new();
    };
    // `substring(0, subtitle.lastIndexOf('•'))`: with no separator the index
    // is -1, which `substring` clamps to an empty string.
    let end = subtitle.rfind('•').unwrap_or(0);
    subtitle[..end].trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_survive_dropped_entries() {
        let page = parse_local_playlist_page(vec![Some("a"), None, Some("c")], Some(100.0));
        assert_eq!(
            page,
            vec![
                PlaylistPageEntry {
                    video: "a",
                    index: Some(100.0)
                },
                PlaylistPageEntry {
                    video: "c",
                    index: Some(102.0)
                },
            ]
        );
    }

    #[test]
    fn season_pages_have_no_positions() {
        let page = parse_local_playlist_page(vec![None, Some("ep")], None);
        assert_eq!(
            page,
            vec![PlaylistPageEntry {
                video: "ep",
                index: None
            }]
        );
        assert!(parse_local_playlist_page::<&str>(vec![], Some(0.0)).is_empty());
        assert!(parse_local_playlist_page(vec![None::<&str>], Some(5.0)).is_empty());
    }

    #[test]
    fn indexed_page_only_drops_unparsed() {
        assert_eq!(
            parse_indexed_playlist_page(vec![Some(1), None, Some(3)]),
            vec![1, 3]
        );
        assert!(parse_indexed_playlist_page::<i32>(vec![]).is_empty());
    }

    #[test]
    fn author_name_wins_even_when_empty() {
        assert_eq!(
            get_local_playlist_channel_name(Some("Chan"), Some("Other • 3 videos")),
            "Chan"
        );
        assert_eq!(
            get_local_playlist_channel_name(Some(""), Some("Other • x")),
            ""
        );
    }

    #[test]
    fn channel_name_comes_from_subtitle_before_last_separator() {
        // `lastIndexOf`, so a name containing `•` keeps its earlier parts.
        assert_eq!(
            get_local_playlist_channel_name(None, Some("A • B • 12 videos")),
            "A • B"
        );
        assert_eq!(
            get_local_playlist_channel_name(None, Some("  Chan  • 12 videos")),
            "Chan"
        );
        assert_eq!(
            get_local_playlist_channel_name(None, Some("• 12 videos")),
            ""
        );
    }

    #[test]
    fn missing_or_separatorless_subtitle_names_nobody() {
        assert_eq!(get_local_playlist_channel_name(None, None), "");
        assert_eq!(get_local_playlist_channel_name(None, Some("")), "");
        assert_eq!(get_local_playlist_channel_name(None, Some("12 videos")), "");
    }
}
