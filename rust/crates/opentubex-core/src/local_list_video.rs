//! The fallback `Video` branch of `parseLocalListVideo` in
//! `src/renderer/helpers/api/local-feed-parsers.js`: an
//! ordinary video in a list, such as search results, which
//! is what every node type the other branches do not claim
//! is parsed as. `local_grid_video` ported the `GridVideo`,
//! `GridMovie`, and `PlaylistVideo` branches and
//! `local_list_movie` the `Movie` one; this was left with
//! the caller, apart from its premiere detection
//! (`local_premieres`) and music marking
//! (`local_music_video`), which arrive as fields here.
//!
//! Caller boundary: the youtubei.js node stays with the
//! caller, which hands in the fields the branch reads,
//! resolves `getThumbnailPreviewUrl`,
//! `getResultAuthorThumbnailUrl`, `getAuthorVerification`
//! (ported in `verified_badges`), the collaborator items,
//! and `isCollaborativeVideoAuthor` (ported in
//! `local_lockup_collaborators`), and turns the published
//! text into a timestamp with `calculatePublishedDate`.
//! Counts use the English compact abbreviations of
//! `parseCompactNumber`, as in `local_hashtag_header`. No
//! JavaScript unit test covers this branch directly, so
//! the tests follow the source.

/// A badge on the video, reduced to the fields the branch
/// reads: the members-only and premiere checks read
/// `style`, the quality and format flags read `label`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoBadge {
    pub style: Option<String>,
    pub label: Option<String>,
}

/// A `Video` node, reduced to the fields its branch reads.
/// `published` is the node's published text with its
/// `isEmpty()` answer; `upcoming` is `None` for
/// `undefined`, `Some(None)` for `null`, and
/// `Some(Some(date))` for a premiere date the caller
/// formats. `duration_seconds` is `f64::NAN` when the node
/// has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListVideo {
    pub video_id: String,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
    pub author_is_collaborative: bool,
    pub published: Option<(String, bool)>,
    pub view_count_text: Option<String>,
    pub short_view_count_text: Option<String>,
    pub length_text: Option<String>,
    pub duration_seconds: f64,
    pub description: Option<String>,
    pub badges: Vec<VideoBadge>,
    pub is_live: bool,
    pub is_premiere: bool,
    pub is_upcoming: bool,
    pub upcoming: Option<Option<String>>,
    pub is_4k: bool,
    pub has_captions: bool,
    pub is_music: bool,
    pub thumbnail_preview_url: Option<String>,
    pub author_thumbnail_url: Option<String>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
}

/// A view count as the source holds it: `null` when neither
/// count text is present, `NaN` when the chosen text has
/// no number in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewCount {
    #[default]
    Null,
    Nan,
    Value(i64),
}

/// The video object the branch returns, with the published
/// text the caller dates. `length_seconds` is `None` for
/// the source's `''` (a `NaN` duration).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedListVideo {
    pub video_id: String,
    pub thumbnail_preview_url: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
    pub author_thumbnail_url: Option<String>,
    pub has_collaborators: bool,
    pub description: Option<String>,
    pub view_count: ViewCount,
    pub published_text: Option<String>,
    pub length_seconds: Option<f64>,
    pub live_now: bool,
    pub is_premiere: bool,
    pub is_upcoming: bool,
    pub premiere_date: Option<Option<String>>,
    pub is_4k: bool,
    pub is_8k: bool,
    pub is_new: bool,
    pub is_vr180: bool,
    pub is_vr360: bool,
    pub is_3d: bool,
    pub has_captions: bool,
    pub is_members_only: bool,
    pub is_music: bool,
}

/// English compact abbreviations, longest first so
/// `million` wins over `m`, as in `local_hashtag_header`.
const ABBREVIATIONS: [(&str, u32); 8] = [
    ("thousand", 3),
    ("million", 6),
    ("billion", 9),
    ("trillion", 12),
    ("k", 3),
    ("m", 6),
    ("b", 9),
    ("t", 12),
];

/// `parseCompactNumber` for English texts such as `1.2M`.
fn parse_compact_number(text: &str) -> Option<i64> {
    let normalized = text.trim().to_lowercase();
    let bytes = normalized.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let integer = &normalized[start..end];
        let mut fraction = "";
        let mut separator = None;
        if end < bytes.len()
            && matches!(bytes[end], b'.' | b',')
            && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
        {
            separator = Some(bytes[end]);
            let fraction_start = end + 1;
            end = fraction_start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            fraction = &normalized[fraction_start..end];
        }
        let after_number = normalized[end..].trim_start();
        for (abbreviation, exponent) in ABBREVIATIONS {
            let Some(rest) = after_number.strip_prefix(abbreviation) else {
                continue;
            };
            if rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            let is_fraction =
                !fraction.is_empty() && (separator == Some(b'.') || fraction.len() != 3);
            let digits = format!("{integer}{fraction}");
            let scale = exponent as i64
                - if is_fraction {
                    fraction.len() as i64
                } else {
                    0
                };
            let value: i64 = digits.parse().ok()?;
            return Some(if scale >= 0 {
                value * 10_i64.pow(scale as u32)
            } else {
                (value as f64 / 10_f64.powi(-scale as i32)).round() as i64
            });
        }
    }
    None
}

/// `parseViewCountText`: `no views` is zero, else the
/// compact number, else the digits only; `None` is `NaN`.
fn parse_view_count_text(text: &str) -> Option<i64> {
    if text.trim().eq_ignore_ascii_case("no views") {
        return Some(0);
    }
    parse_compact_number(text).or_else(|| {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

fn badge_has_style(video: &ListVideo, style: &str) -> bool {
    video
        .badges
        .iter()
        .any(|badge| badge.style.as_deref() == Some(style))
}

fn badge_has_label(video: &ListVideo, label: &str) -> bool {
    video
        .badges
        .iter()
        .any(|badge| badge.label.as_deref() == Some(label))
}

/// The fallback branch of `parseLocalListVideo`. `None` is
/// the source's `null` for a video that is not publicly
/// available: the English title YouTube gives it, or a
/// community-post attachment's shape, which has neither a
/// channel nor a publication time nor views.
pub fn parse_list_video(
    video: &ListVideo,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> Option<ParsedListVideo> {
    let is_members_only = badge_has_style(video, "BADGE_STYLE_TYPE_MEMBERS_ONLY");
    let published_is_empty = video
        .published
        .as_ref()
        .map(|(_, is_empty)| *is_empty)
        .unwrap_or(true);
    let upcoming_is_falsy = match &video.upcoming {
        None | Some(None) => true,
        Some(Some(date)) => date.is_empty(),
    };
    let unavailable_attachment =
        matches!(video.author_id.as_deref(), None | Some("") | Some("N/A"))
            && video.author_name.as_deref() == Some("N/A")
            && published_is_empty
            && video
                .view_count_text
                .as_deref()
                .unwrap_or_default()
                .is_empty()
            && video
                .short_view_count_text
                .as_deref()
                .unwrap_or_default()
                .is_empty()
            && upcoming_is_falsy;
    if video.title.as_deref() == Some("This video isn't publicly available")
        || unavailable_attachment
    {
        return None;
    }

    // The "PREMIERE" badge is translated. Unlike a stream, a
    // premiere is an upload, which has a duration before it
    // starts.
    let is_premiere = video.is_premiere
        || (video
            .length_text
            .as_deref()
            .is_some_and(|text| !text.is_empty())
            && (video.upcoming.is_some() || badge_has_style(video, "BADGE_STYLE_TYPE_LIVE_NOW")));

    let view_count = match video
        .view_count_text
        .as_deref()
        .filter(|text| !text.is_empty())
        .or_else(|| {
            video
                .short_view_count_text
                .as_deref()
                .filter(|text| !text.is_empty())
        }) {
        Some(text) => match parse_view_count_text(text) {
            Some(count) => ViewCount::Value(count),
            None => ViewCount::Nan,
        },
        None => ViewCount::Null,
    };

    Some(ParsedListVideo {
        video_id: video.video_id.clone(),
        thumbnail_preview_url: video.thumbnail_preview_url.clone(),
        title: video.title.as_deref().map(|title| title.trim().to_string()),
        author: if video.author_name.as_deref() == Some("N/A") {
            channel_name.map(str::to_string)
        } else {
            video.author_name.clone()
        },
        author_id: if video.author_id.as_deref() == Some("N/A") {
            channel_id.map(str::to_string)
        } else {
            video.author_id.clone()
        },
        author_verified: video.author_verified,
        author_verified_artist: video.author_verified_artist,
        author_thumbnail_url: video.author_thumbnail_url.clone(),
        has_collaborators: video.author_id.as_deref() == Some("N/A")
            && video.author_is_collaborative,
        description: video.description.clone(),
        view_count,
        published_text: video
            .published
            .as_ref()
            .filter(|(_, is_empty)| !is_empty)
            .map(|(text, _)| text.clone()),
        length_seconds: if video.duration_seconds.is_nan() {
            None
        } else {
            Some(video.duration_seconds)
        },
        live_now: video.is_live,
        is_premiere,
        is_upcoming: video.is_upcoming || is_premiere,
        premiere_date: video.upcoming.clone(),
        is_4k: video.is_4k,
        is_8k: badge_has_label(video, "8K"),
        is_new: badge_has_label(video, "New"),
        is_vr180: badge_has_label(video, "VR180"),
        is_vr360: badge_has_label(video, "360°"),
        is_3d: badge_has_label(video, "3D"),
        has_captions: video.has_captions,
        is_members_only,
        is_music: video.is_music,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> ListVideo {
        ListVideo {
            video_id: "video1".to_string(),
            title: Some("  A Video  ".to_string()),
            author_name: Some("Channel".to_string()),
            author_id: Some("UCchannel".to_string()),
            published: Some(("3 days ago".to_string(), false)),
            view_count_text: Some("1.2M views".to_string()),
            duration_seconds: 754.0,
            ..Default::default()
        }
    }

    fn badge(style: Option<&str>, label: Option<&str>) -> VideoBadge {
        VideoBadge {
            style: style.map(str::to_string),
            label: label.map(str::to_string),
        }
    }

    #[test]
    fn an_ordinary_video_parses_whole() {
        let parsed = parse_list_video(&video(), None, None).expect("available");
        assert_eq!(parsed.title.as_deref(), Some("A Video"));
        assert_eq!(parsed.author.as_deref(), Some("Channel"));
        assert_eq!(parsed.author_id.as_deref(), Some("UCchannel"));
        assert_eq!(parsed.view_count, ViewCount::Value(1_200_000));
        assert_eq!(parsed.published_text.as_deref(), Some("3 days ago"));
        assert_eq!(parsed.length_seconds, Some(754.0));
        assert!(!parsed.live_now);
        assert!(!parsed.is_premiere);
        assert!(!parsed.is_upcoming);
        assert!(!parsed.is_members_only);
    }

    #[test]
    fn an_unavailable_video_is_dropped_by_title() {
        let mut input = video();
        input.title = Some("This video isn't publicly available".to_string());
        assert_eq!(parse_list_video(&input, None, None), None);
        // The check is the exact, untrimmed title.
        input.title = Some(" This video isn't publicly available ".to_string());
        assert!(parse_list_video(&input, None, None).is_some());
    }

    #[test]
    fn an_unavailable_attachment_is_dropped_by_shape() {
        let mut input = video();
        input.author_name = Some("N/A".to_string());
        input.author_id = None;
        input.published = None;
        input.view_count_text = None;
        assert_eq!(parse_list_video(&input, None, None), None);
        // Any one sign of a real video keeps it.
        input.short_view_count_text = Some("12 views".to_string());
        let parsed =
            parse_list_video(&input, Some("UCcaller"), Some("Caller")).expect("kept by its views");
        assert_eq!(parsed.author.as_deref(), Some("Caller"));
        assert_eq!(parsed.view_count, ViewCount::Value(12));
        input.short_view_count_text = None;
        input.upcoming = Some(Some("tomorrow".to_string()));
        assert!(parse_list_video(&input, None, None).is_some());
        input.upcoming = None;
        input.published = Some(("3 days ago".to_string(), false));
        assert!(parse_list_video(&input, None, None).is_some());
    }

    #[test]
    fn the_view_count_falls_back_to_the_short_text() {
        let mut input = video();
        input.view_count_text = Some(String::new());
        input.short_view_count_text = Some("3.4K views".to_string());
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.view_count, ViewCount::Value(3400));
        // A present but unreadable count is `NaN`, not null,
        // and does not fall through to the short text.
        input.view_count_text = Some("Views unavailable".to_string());
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.view_count, ViewCount::Nan);
        input.view_count_text = None;
        input.short_view_count_text = None;
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.view_count, ViewCount::Null);
        input.view_count_text = Some("No views".to_string());
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.view_count, ViewCount::Value(0));
        input.view_count_text = Some("1,234 views".to_string());
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.view_count, ViewCount::Value(1234));
    }

    #[test]
    fn a_premiere_is_detected_from_its_duration_and_date() {
        let mut input = video();
        input.length_text = Some("12:34".to_string());
        input.upcoming = Some(Some("tomorrow".to_string()));
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert!(parsed.is_premiere);
        assert!(parsed.is_upcoming);
        assert_eq!(parsed.premiere_date, Some(Some("tomorrow".to_string())));
        // A null upcoming still counts as present.
        input.upcoming = Some(None);
        assert!(
            parse_list_video(&input, None, None)
                .expect("available")
                .is_premiere
        );
        // Without a date, the live-now badge decides.
        input.upcoming = None;
        assert!(
            !parse_list_video(&input, None, None)
                .expect("available")
                .is_premiere
        );
        input.badges = vec![badge(Some("BADGE_STYLE_TYPE_LIVE_NOW"), None)];
        assert!(
            parse_list_video(&input, None, None)
                .expect("available")
                .is_premiere
        );
        // Without a duration text, neither does.
        input.length_text = Some(String::new());
        assert!(
            !parse_list_video(&input, None, None)
                .expect("available")
                .is_premiere
        );
    }

    #[test]
    fn badge_flags_read_styles_and_labels() {
        let mut input = video();
        input.badges = vec![
            badge(Some("BADGE_STYLE_TYPE_MEMBERS_ONLY"), Some("Members only")),
            badge(None, Some("8K")),
            badge(None, Some("New")),
            badge(None, Some("VR180")),
            badge(None, Some("360°")),
            badge(None, Some("3D")),
        ];
        input.is_4k = true;
        input.has_captions = true;
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert!(parsed.is_members_only);
        assert!(parsed.is_4k);
        assert!(parsed.is_8k);
        assert!(parsed.is_new);
        assert!(parsed.is_vr180);
        assert!(parsed.is_vr360);
        assert!(parsed.is_3d);
        assert!(parsed.has_captions);
        // Labels match exactly, case included.
        input.badges = vec![badge(None, Some("new"))];
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert!(!parsed.is_new);
        assert!(!parsed.is_members_only);
    }

    #[test]
    fn collaborators_need_an_unreadable_author_id() {
        let mut input = video();
        input.author_is_collaborative = true;
        assert!(
            !parse_list_video(&input, None, None)
                .expect("available")
                .has_collaborators
        );
        input.author_id = Some("N/A".to_string());
        let parsed = parse_list_video(&input, Some("UCcaller"), None).expect("available");
        assert!(parsed.has_collaborators);
        assert_eq!(parsed.author_id.as_deref(), Some("UCcaller"));
    }

    #[test]
    fn an_empty_published_text_is_not_dated() {
        let mut input = video();
        input.published = Some((String::new(), true));
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.published_text, None);
        input.duration_seconds = f64::NAN;
        let parsed = parse_list_video(&input, None, None).expect("available");
        assert_eq!(parsed.length_seconds, None);
    }
}
