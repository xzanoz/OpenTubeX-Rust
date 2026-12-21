//! Port of the `GridVideo`, `GridMovie`, and `PlaylistVideo` branches of
//! `parseLocalListVideo` / `parseLocalPlaylistVideo` in
//! `src/renderer/helpers/api/local-feed-parsers.js`, reduced to the fields
//! those branches read for the result. The unit tests below mirror
//! `tests/unit/local-grid-video.test.mjs`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    GridVideo,
    GridMovie,
    PlaylistVideo,
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub kind: Option<ItemKind>,
    pub video_id: Option<String>,
    pub title: Option<String>,
    /// Duration badge text, e.g. `"1:23"` or `"LIVE"`.
    pub duration_text: Option<String>,
    /// `duration.seconds`; `None` stands in for `NaN`.
    pub duration_seconds: Option<i64>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
    pub is_live: bool,
    pub is_upcoming: bool,
    /// A thumbnail overlay with `style === 'LIVE'`.
    pub live_overlay: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedVideo {
    pub video_id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub has_collaborators: bool,
    /// `None` stands in for JavaScript's `''`.
    pub length_seconds: Option<i64>,
    pub live_now: bool,
    pub is_upcoming: bool,
}

/// YouTube replaces the regular channel link with a collaboration dialog for
/// videos with multiple authors.
/// shortcut: only the English `and` list form; the localized-list check
/// needs the YouTube text language, upgrade when that is ported.
pub fn is_collaborative_video_author(author: Option<&str>) -> bool {
    let Some(author) = author else { return false };
    author
        .split_whitespace()
        .any(|word| word.eq_ignore_ascii_case("and"))
        && author.to_lowercase().contains(" and ")
}

fn time_to_seconds(text: &str) -> Option<i64> {
    text.split(':').try_fold(0i64, |total, part| {
        Some(total * 60 + part.parse::<i64>().ok()?)
    })
}

pub fn parse_local_list_video(
    item: &Item,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> Option<ParsedVideo> {
    match item.kind? {
        ItemKind::GridVideo => {
            // This can happen for unavailable clip on channel home page
            let video_id = item.video_id.clone().filter(|id| !id.is_empty())?;
            // The duration's "LIVE" is translated, but not the overlay's style
            let is_live = item.duration_text.as_deref() == Some("LIVE") || item.live_overlay;
            Some(ParsedVideo {
                video_id,
                title: item.title.as_deref().map(|title| title.trim().to_string()),
                author: item
                    .author_name
                    .clone()
                    .or_else(|| channel_name.map(str::to_string)),
                author_id: match item.author_id.as_deref() {
                    Some(id) if id != "N/A" => Some(id.to_string()),
                    _ => channel_id.map(str::to_string),
                },
                has_collaborators: matches!(item.author_id.as_deref(), None | Some("N/A"))
                    && is_collaborative_video_author(item.author_name.as_deref()),
                length_seconds: if is_live {
                    None
                } else {
                    item.duration_text.as_deref().and_then(time_to_seconds)
                },
                live_now: is_live,
                is_upcoming: item.is_upcoming,
            })
        }
        ItemKind::GridMovie => Some(ParsedVideo {
            video_id: item.video_id.clone()?,
            title: item.title.clone(),
            author: named_author(item).or_else(|| channel_name.map(str::to_string)),
            author_id: identified_author(item).or_else(|| channel_id.map(str::to_string)),
            has_collaborators: false,
            // Unlike Movie's, GridMovie's duration is a text, or null without one
            length_seconds: item
                .duration_text
                .as_deref()
                .filter(|text| {
                    !text.is_empty()
                        && text
                            .chars()
                            .all(|c| c.is_ascii_digit() || c == ':' || c == ',')
                })
                .and_then(time_to_seconds),
            live_now: false,
            is_upcoming: item.is_upcoming,
        }),
        ItemKind::PlaylistVideo => parse_local_playlist_video(item),
    }
}

pub fn parse_local_playlist_video(item: &Item) -> Option<ParsedVideo> {
    Some(ParsedVideo {
        video_id: item.video_id.clone()?,
        title: item.title.as_deref().map(|title| title.trim().to_string()),
        // YouTube.js names the author N/A when the entry has no byline, as a
        // show season's episodes don't
        author: named_author(item),
        author_id: identified_author(item),
        has_collaborators: matches!(item.author_id.as_deref(), None | Some("N/A"))
            && is_collaborative_video_author(item.author_name.as_deref()),
        length_seconds: item.duration_seconds,
        live_now: item.is_live,
        is_upcoming: item.is_upcoming,
    })
}

fn named_author(item: &Item) -> Option<String> {
    item.author_name.clone().filter(|name| name != "N/A")
}

fn identified_author(item: &Item) -> Option<String> {
    item.author_id.clone().filter(|id| id != "N/A")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind) -> Item {
        Item {
            kind: Some(kind),
            ..Item::default()
        }
    }

    #[test]
    fn skips_an_unavailable_grid_clip_with_null_video_id() {
        let mut clip = item(ItemKind::GridVideo);
        clip.title = Some("Unavailable clip".into());
        assert_eq!(parse_local_list_video(&clip, None, None), None);
    }

    #[test]
    fn parses_an_available_grid_video_and_preserves_channel_fallbacks() {
        let mut video = item(ItemKind::GridVideo);
        video.video_id = Some("available-id".into());
        video.title = Some(" Available clip ".into());
        video.duration_text = Some("1:23".into());
        let result = parse_local_list_video(&video, Some("channel-id"), Some("Channel")).unwrap();
        assert_eq!(result.video_id, "available-id");
        assert_eq!(result.title.as_deref(), Some("Available clip"));
        assert_eq!(result.author_id.as_deref(), Some("channel-id"));
        assert_eq!(result.author.as_deref(), Some("Channel"));
        assert_eq!(result.length_seconds, Some(83));
        assert!(!result.live_now);
    }

    #[test]
    fn flags_collaborative_grid_videos_even_with_a_caller_supplied_channel_id() {
        let mut video = item(ItemKind::GridVideo);
        video.video_id = Some("collab-id".into());
        video.title = Some("Collaboration video".into());
        video.author_name = Some("Creator One and Creator Two".into());
        video.duration_text = Some("1:23".into());
        let result =
            parse_local_list_video(&video, Some("UCfallback"), Some("Creator One")).unwrap();
        assert_eq!(result.author_id.as_deref(), Some("UCfallback"));
        assert!(result.has_collaborators);
    }

    #[test]
    fn flags_collaborative_playlist_videos_without_a_channel_endpoint() {
        let mut video = item(ItemKind::PlaylistVideo);
        video.video_id = Some("collab-id".into());
        video.title = Some("Collaboration video".into());
        video.author_name = Some("Creator One and Creator Two".into());
        video.author_id = Some("N/A".into());
        video.duration_seconds = Some(83);
        let result = parse_local_playlist_video(&video).unwrap();
        assert!(result.has_collaborators);
    }

    #[test]
    fn parses_a_grid_movie_which_has_no_author_with_the_channel_fallbacks() {
        let mut movie = item(ItemKind::GridMovie);
        movie.video_id = Some("movie-id".into());
        movie.title = Some("Sample movie".into());
        movie.duration_text = Some("1:32:05".into());
        let result = parse_local_list_video(&movie, Some("channel-id"), Some("Channel")).unwrap();
        assert_eq!(result.video_id, "movie-id");
        assert_eq!(result.author.as_deref(), Some("Channel"));
        assert_eq!(result.author_id.as_deref(), Some("channel-id"));
        assert_eq!(result.length_seconds, Some(5525));
    }
}
