//! The `Movie` branch of `parseLocalListVideo` in
//! `src/renderer/helpers/api/local-feed-parsers.js`: a movie
//! in a list, such as search results. `local_grid_video`
//! ported the `GridVideo`, `GridMovie`, and `PlaylistVideo`
//! branches; this one was left with the caller.
//!
//! Caller boundary: the youtubei.js node stays with the
//! caller, which hands in the fields the branch reads and
//! resolves `getThumbnailPreviewUrl` and
//! `getAuthorVerification` (ported in `verified_badges`)
//! itself. No JavaScript unit test covers this branch
//! directly, so the tests follow the source.

/// A movie's author, reduced to the fields the branch reads.
/// A missing author is `None` on [`ListMovie`]; a present
/// author can still have an undefined name or id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovieAuthor {
    pub name: Option<String>,
    pub id: Option<String>,
}

/// A `Movie` node, reduced to the fields its branch reads.
/// `duration_seconds` is the node's `duration.seconds`,
/// `f64::NAN` when it has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListMovie {
    pub id: String,
    pub title: Option<String>,
    pub author: Option<MovieAuthor>,
    pub description_snippet: Option<String>,
    pub duration_seconds: f64,
    pub thumbnail_preview_url: Option<String>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
}

/// The video object the branch returns. `length_seconds` is
/// `None` for the source's `''` (a `NaN` duration).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedListMovie {
    pub video_id: String,
    pub thumbnail_preview_url: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
    pub description: Option<String>,
    pub length_seconds: Option<f64>,
    pub live_now: bool,
    pub is_upcoming: bool,
}

/// The `Movie` branch of `parseLocalListVideo`. The caller's
/// channel fills in only for a missing author or one named
/// or identified as `N/A`, as youtubei.js names an author
/// it could not read.
pub fn parse_list_movie(
    movie: &ListMovie,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> ParsedListMovie {
    let author = match &movie.author {
        Some(author) if author.name.as_deref() != Some("N/A") => author.name.clone(),
        _ => channel_name.map(str::to_string),
    };
    let author_id = match &movie.author {
        Some(author) if author.id.as_deref() != Some("N/A") => author.id.clone(),
        _ => channel_id.map(str::to_string),
    };
    ParsedListMovie {
        video_id: movie.id.clone(),
        thumbnail_preview_url: movie.thumbnail_preview_url.clone(),
        title: movie.title.as_deref().map(|title| title.trim().to_string()),
        author,
        author_id,
        author_verified: movie.author_verified,
        author_verified_artist: movie.author_verified_artist,
        description: movie.description_snippet.clone(),
        length_seconds: if movie.duration_seconds.is_nan() {
            None
        } else {
            Some(movie.duration_seconds)
        },
        live_now: false,
        is_upcoming: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie() -> ListMovie {
        ListMovie {
            id: "movie1".to_string(),
            title: Some("  A Movie  ".to_string()),
            author: Some(MovieAuthor {
                name: Some("Studio".to_string()),
                id: Some("UCstudio".to_string()),
            }),
            description_snippet: Some("A film.".to_string()),
            duration_seconds: 5400.0,
            thumbnail_preview_url: Some("https://example.com/preview.jpg".to_string()),
            author_verified: true,
            author_verified_artist: false,
        }
    }

    #[test]
    fn a_movie_keeps_its_author_and_duration() {
        let parsed = parse_list_movie(&movie(), Some("UCchannel"), Some("Channel"));
        assert_eq!(parsed.video_id, "movie1");
        assert_eq!(parsed.title.as_deref(), Some("A Movie"));
        assert_eq!(parsed.author.as_deref(), Some("Studio"));
        assert_eq!(parsed.author_id.as_deref(), Some("UCstudio"));
        assert!(parsed.author_verified);
        assert!(!parsed.author_verified_artist);
        assert_eq!(parsed.description.as_deref(), Some("A film."));
        assert_eq!(parsed.length_seconds, Some(5400.0));
        assert!(!parsed.live_now);
        assert!(!parsed.is_upcoming);
    }

    #[test]
    fn a_missing_author_falls_back_to_the_channel() {
        let mut input = movie();
        input.author = None;
        let parsed = parse_list_movie(&input, Some("UCchannel"), Some("Channel"));
        assert_eq!(parsed.author.as_deref(), Some("Channel"));
        assert_eq!(parsed.author_id.as_deref(), Some("UCchannel"));
        // Without a caller channel either, both stay undefined.
        let parsed = parse_list_movie(&input, None, None);
        assert_eq!(parsed.author, None);
        assert_eq!(parsed.author_id, None);
    }

    #[test]
    fn an_unreadable_author_falls_back_per_field() {
        let mut input = movie();
        input.author = Some(MovieAuthor {
            name: Some("N/A".to_string()),
            id: Some("UCstudio".to_string()),
        });
        let parsed = parse_list_movie(&input, Some("UCchannel"), Some("Channel"));
        assert_eq!(parsed.author.as_deref(), Some("Channel"));
        assert_eq!(parsed.author_id.as_deref(), Some("UCstudio"));

        input.author = Some(MovieAuthor {
            name: Some("Studio".to_string()),
            id: Some("N/A".to_string()),
        });
        let parsed = parse_list_movie(&input, Some("UCchannel"), Some("Channel"));
        assert_eq!(parsed.author.as_deref(), Some("Studio"));
        assert_eq!(parsed.author_id.as_deref(), Some("UCchannel"));
    }

    #[test]
    fn an_undefined_author_field_is_not_the_channel() {
        // Only `N/A` (or no author at all) falls back; an
        // undefined name or id is returned as it is.
        let mut input = movie();
        input.author = Some(MovieAuthor::default());
        let parsed = parse_list_movie(&input, Some("UCchannel"), Some("Channel"));
        assert_eq!(parsed.author, None);
        assert_eq!(parsed.author_id, None);
    }

    #[test]
    fn a_nan_duration_is_an_empty_length() {
        let mut input = movie();
        input.duration_seconds = f64::NAN;
        assert_eq!(parse_list_movie(&input, None, None).length_seconds, None);
        // `isNaN(Infinity)` is false, so it passes through.
        input.duration_seconds = f64::INFINITY;
        assert_eq!(
            parse_list_movie(&input, None, None).length_seconds,
            Some(f64::INFINITY)
        );
        input.duration_seconds = 0.0;
        assert_eq!(
            parse_list_movie(&input, None, None).length_seconds,
            Some(0.0)
        );
    }

    #[test]
    fn missing_title_and_description_stay_missing() {
        let mut input = movie();
        input.title = None;
        input.description_snippet = None;
        let parsed = parse_list_movie(&input, None, None);
        assert_eq!(parsed.title, None);
        assert_eq!(parsed.description, None);
    }
}
