//! `parseLocalWatchNextVideo` in
//! `src/renderer/helpers/api/local.js`: a related video on
//! the watch page, as a `CompactMovie` or a `CompactVideo`.
//! The `LockupView` case goes to `parseLockupView` (ported
//! in `local_lockup_video`); only the members-only badge
//! check was ported before, in `members_only_visibility`.
//!
//! Caller boundary: the youtubei.js node stays with the
//! caller, which hands in the fields the branches read,
//! resolves `getThumbnailPreviewUrl`, `getAuthorVerification`
//! (ported in `verified_badges`), and the collaborator items,
//! and turns the published text into a timestamp with
//! `calculatePublishedDate`. No JavaScript unit test covers
//! this parser directly, so the tests follow the source.

/// A related video, reduced to the fields its branch reads.
/// `duration_seconds` is the node's `duration.seconds`,
/// `f64::NAN` when it has none; `published` is the node's
/// published text with its `isEmpty()` answer, and
/// `published_timestamp` what the caller computed from the
/// selected text. `badge_styles` are the badge styles, when
/// the node carries badges at all.
#[derive(Clone, Debug, PartialEq)]
pub enum WatchNextVideo {
    CompactMovie {
        id: String,
        title: Option<String>,
        author_name: String,
        author_id: String,
        duration_seconds: f64,
    },
    CompactVideo {
        video_id: String,
        title: Option<String>,
        author_name: String,
        author_id: String,
        view_count_text: Option<String>,
        published: Option<(String, bool)>,
        published_timestamp: Option<i64>,
        duration_seconds: f64,
        is_live: bool,
        is_premiere: bool,
        badge_styles: Option<Vec<String>>,
    },
}

/// `lengthSeconds`: the seconds, or the empty string the
/// source uses when there are none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LengthSeconds {
    Seconds(f64),
    Empty,
}

/// The video object the branches return. A field the movie
/// branch does not set is `None`, as in the source object;
/// `view_count` is also `None` for the compact branch's
/// `null` and its `NaN` count.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedWatchNextVideo {
    pub video_id: String,
    pub title: Option<String>,
    pub author: String,
    pub author_id: String,
    pub view_count: Option<i64>,
    /// The published text the branch selects, for the
    /// caller's `calculatePublishedDate`.
    pub published_text: Option<String>,
    pub published: Option<i64>,
    pub length_seconds: LengthSeconds,
    pub live_now: Option<bool>,
    pub is_premiere: Option<bool>,
    pub is_upcoming: Option<bool>,
    pub is_members_only: Option<bool>,
}

/// `extractNumberFromString`: `parseInt` of the digits only,
/// `None` for JavaScript's `NaN`.
fn extract_number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The badge style that marks a members-only video.
pub const MEMBERS_ONLY_BADGE_STYLE: &str = "BADGE_STYLE_TYPE_MEMBERS_ONLY";

/// `parseLocalWatchNextVideo` for the two compact shapes.
/// The lockup shape is the caller's `parseLockupView`.
pub fn parse_local_watch_next_video(video: &WatchNextVideo) -> ParsedWatchNextVideo {
    match video {
        WatchNextVideo::CompactMovie {
            id,
            title,
            author_name,
            author_id,
            duration_seconds,
        } => ParsedWatchNextVideo {
            video_id: id.clone(),
            title: title.as_deref().map(|text| text.trim().to_string()),
            author: author_name.clone(),
            author_id: author_id.clone(),
            view_count: None,
            published_text: None,
            published: None,
            // The movie branch keeps the seconds as they are,
            // NaN included.
            length_seconds: LengthSeconds::Seconds(*duration_seconds),
            live_now: None,
            is_premiere: None,
            is_upcoming: None,
            is_members_only: None,
        },
        WatchNextVideo::CompactVideo {
            video_id,
            title,
            author_name,
            author_id,
            view_count_text,
            published,
            published_timestamp,
            duration_seconds,
            is_live,
            is_premiere,
            badge_styles,
        } => {
            let published_text = published
                .as_ref()
                .filter(|(_, is_empty)| !is_empty)
                .map(|(text, _)| text.clone());
            ParsedWatchNextVideo {
                video_id: video_id.clone(),
                title: title.as_deref().map(|text| text.trim().to_string()),
                author: author_name.clone(),
                author_id: author_id.clone(),
                view_count: view_count_text.as_deref().and_then(extract_number),
                published_text,
                published: *published_timestamp,
                length_seconds: if duration_seconds.is_nan() {
                    LengthSeconds::Empty
                } else {
                    LengthSeconds::Seconds(*duration_seconds)
                },
                live_now: Some(*is_live),
                is_premiere: Some(*is_premiere),
                // A premiere is the upcoming state here; there
                // is no separate flag on the node.
                is_upcoming: Some(*is_premiere),
                is_members_only: Some(badge_styles.as_ref().is_some_and(|styles| {
                    styles.iter().any(|style| style == MEMBERS_ONLY_BADGE_STYLE)
                })),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compact() -> WatchNextVideo {
        WatchNextVideo::CompactVideo {
            video_id: "vid1".to_string(),
            title: Some("  A video  ".to_string()),
            author_name: "Studio".to_string(),
            author_id: "UCstudio".to_string(),
            view_count_text: Some("1,234 views".to_string()),
            published: Some(("3 days ago".to_string(), false)),
            published_timestamp: Some(1_700_000_000_000),
            duration_seconds: 245.0,
            is_live: false,
            is_premiere: false,
            badge_styles: Some(vec!["BADGE_STYLE_TYPE_SIMPLE".to_string()]),
        }
    }

    #[test]
    fn compact_movie_keeps_only_its_own_fields() {
        let parsed = parse_local_watch_next_video(&WatchNextVideo::CompactMovie {
            id: "movie1".to_string(),
            title: Some("  A movie  ".to_string()),
            author_name: "Studio".to_string(),
            author_id: "UCstudio".to_string(),
            duration_seconds: 5400.0,
        });
        assert_eq!(parsed.video_id, "movie1");
        assert_eq!(parsed.title.as_deref(), Some("A movie"));
        assert_eq!(parsed.length_seconds, LengthSeconds::Seconds(5400.0));
        assert_eq!(parsed.view_count, None);
        assert_eq!(parsed.live_now, None);
        assert_eq!(parsed.is_members_only, None);
    }

    #[test]
    fn compact_movie_duration_stays_nan() {
        let parsed = parse_local_watch_next_video(&WatchNextVideo::CompactMovie {
            id: "movie1".to_string(),
            title: None,
            author_name: "Studio".to_string(),
            author_id: "UCstudio".to_string(),
            duration_seconds: f64::NAN,
        });
        assert_eq!(parsed.title, None);
        assert!(matches!(
            parsed.length_seconds,
            LengthSeconds::Seconds(seconds) if seconds.is_nan()
        ));
    }

    #[test]
    fn compact_video_reads_views_published_and_length() {
        let parsed = parse_local_watch_next_video(&compact());
        assert_eq!(parsed.title.as_deref(), Some("A video"));
        assert_eq!(parsed.view_count, Some(1234));
        assert_eq!(parsed.published_text.as_deref(), Some("3 days ago"));
        assert_eq!(parsed.published, Some(1_700_000_000_000));
        assert_eq!(parsed.length_seconds, LengthSeconds::Seconds(245.0));
        assert_eq!(parsed.live_now, Some(false));
        assert_eq!(parsed.is_premiere, Some(false));
        assert_eq!(parsed.is_upcoming, Some(false));
        assert_eq!(parsed.is_members_only, Some(false));
    }

    #[test]
    fn compact_video_without_a_view_count_is_null() {
        let mut video = compact();
        if let WatchNextVideo::CompactVideo {
            view_count_text, ..
        } = &mut video
        {
            *view_count_text = None;
        }
        assert_eq!(parse_local_watch_next_video(&video).view_count, None);
    }

    #[test]
    fn compact_video_empty_published_text_is_not_selected() {
        let mut video = compact();
        if let WatchNextVideo::CompactVideo { published, .. } = &mut video {
            *published = Some((String::new(), true));
        }
        assert_eq!(parse_local_watch_next_video(&video).published_text, None);
        if let WatchNextVideo::CompactVideo { published, .. } = &mut video {
            *published = None;
        }
        assert_eq!(parse_local_watch_next_video(&video).published_text, None);
    }

    #[test]
    fn compact_video_nan_duration_is_the_empty_length() {
        let mut video = compact();
        if let WatchNextVideo::CompactVideo {
            duration_seconds, ..
        } = &mut video
        {
            *duration_seconds = f64::NAN;
        }
        assert_eq!(
            parse_local_watch_next_video(&video).length_seconds,
            LengthSeconds::Empty
        );
    }

    #[test]
    fn a_premiere_is_also_upcoming() {
        let mut video = compact();
        if let WatchNextVideo::CompactVideo { is_premiere, .. } = &mut video {
            *is_premiere = true;
        }
        let parsed = parse_local_watch_next_video(&video);
        assert_eq!(parsed.is_premiere, Some(true));
        assert_eq!(parsed.is_upcoming, Some(true));
    }

    #[test]
    fn members_only_comes_from_the_badge_style() {
        let mut video = compact();
        if let WatchNextVideo::CompactVideo { badge_styles, .. } = &mut video {
            *badge_styles = Some(vec![
                "BADGE_STYLE_TYPE_SIMPLE".to_string(),
                MEMBERS_ONLY_BADGE_STYLE.to_string(),
            ]);
        }
        assert_eq!(
            parse_local_watch_next_video(&video).is_members_only,
            Some(true)
        );
        if let WatchNextVideo::CompactVideo { badge_styles, .. } = &mut video {
            *badge_styles = None;
        }
        assert_eq!(
            parse_local_watch_next_video(&video).is_members_only,
            Some(false)
        );
    }
}
