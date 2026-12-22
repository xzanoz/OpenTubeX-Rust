//! Port of `src/renderer/helpers/api/youtube-account-parsers.js`.
//!
//! Pure rules over already-extracted response fields: text and thumbnail
//! picking, the protobuf field layouts (encoding stays with the caller),
//! duration and count parsing, and rating/status classification. Walking
//! the TV renderer JSON, youtubei.js nodes, and localized count parsing
//! stay with the caller.

/// A TV text object: `simpleText` wins, otherwise the runs join.
pub fn read_text(simple_text: Option<&str>, runs: Option<&[Option<&str>]>) -> String {
    if let Some(text) = simple_text {
        return text.to_string();
    }
    runs.map(|runs| runs.iter().map(|run| run.unwrap_or("")).collect())
        .unwrap_or_default()
}

/// The widest thumbnail's URL, with a protocol-relative URL made https.
pub fn best_thumbnail(thumbnails: &[(Option<&str>, Option<f64>)]) -> Option<String> {
    let url = thumbnails
        .iter()
        .reduce(|best, thumb| {
            if thumb.1.unwrap_or(0.0) > best.1.unwrap_or(0.0) {
                thumb
            } else {
                best
            }
        })
        .and_then(|thumb| thumb.0)?;
    if url.is_empty() {
        return None;
    }
    Some(match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    })
}

/// What comments are on: a video, or a post identified with its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentTarget<'a> {
    Video(&'a str),
    Post {
        post_id: &'a str,
        channel_id: &'a str,
    },
}

/// One protobuf field before encoding; nested messages are field lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtoValue<'a> {
    Int(i64),
    Text(&'a str),
    Message(Vec<ProtoField<'a>>),
    Empty,
}

pub type ProtoField<'a> = (u32, ProtoValue<'a>);

fn int(number: u32, value: i64) -> ProtoField<'static> {
    (number, ProtoValue::Int(value))
}

/// The options message of a post's comments continuation, before the caller
/// wraps and encodes it. A linked comment sits after the sort field.
pub fn post_comments_options<'a>(
    post_id: &'a str,
    channel_id: &'a str,
    newest_first: bool,
    comment_id: Option<&'a str>,
) -> Vec<ProtoField<'a>> {
    let mut options = vec![
        int(15, 2),
        (29, ProtoValue::Text(post_id)),
        (30, ProtoValue::Text(channel_id)),
    ];
    if let Some(comment_id) = comment_id {
        if !comment_id.is_empty() {
            options.insert(1, (16, ProtoValue::Text(comment_id)));
        }
    }
    if newest_first {
        options.insert(0, int(6, 1));
    }
    options
}

/// Inner continuation parameters are URL-safe base64 inside the token.
pub fn url_safe_base64(encoded: &str) -> String {
    encoded.replace('+', "-").replace('/', "_")
}

pub fn create_comment_params(target: CommentTarget) -> Vec<ProtoField> {
    match target {
        CommentTarget::Post {
            post_id,
            channel_id,
        } => vec![
            (5, ProtoValue::Message(vec![int(1, 0)])),
            int(10, 1),
            (20, ProtoValue::Text(post_id)),
            (21, ProtoValue::Text(channel_id)),
        ],
        CommentTarget::Video(video_id) => vec![
            (2, ProtoValue::Text(video_id)),
            (5, ProtoValue::Empty),
            int(10, 7),
        ],
    }
}

/// A reply's ID is `parentId.replyId`; the thread is its first part.
pub fn thread_id(comment_id: &str) -> &str {
    comment_id.split('.').next().unwrap_or(comment_id)
}

pub fn create_reply_params<'a>(
    target: CommentTarget<'a>,
    comment_id: &'a str,
) -> Vec<ProtoField<'a>> {
    let thread = thread_id(comment_id);
    let mut fields = match target {
        CommentTarget::Post { .. } => vec![
            (4, ProtoValue::Text(thread)),
            (5, ProtoValue::Message(vec![int(1, 0)])),
            int(10, 1),
        ],
        CommentTarget::Video(video_id) => vec![
            (2, ProtoValue::Text(video_id)),
            (4, ProtoValue::Text(thread)),
            (5, ProtoValue::Message(vec![int(1, 0)])),
            int(10, 7),
        ],
    };
    // The replied-to reply nests the new reply under it.
    if thread != comment_id {
        fields.push((14, ProtoValue::Text(comment_id)));
    }
    if let CommentTarget::Post {
        post_id,
        channel_id,
    } = target
    {
        fields.push((20, ProtoValue::Text(post_id)));
        fields.push((21, ProtoValue::Text(channel_id)));
    }
    fields
}

pub fn update_comment_params<'a>(
    target: CommentTarget<'a>,
    comment_id: &'a str,
) -> Vec<ProtoField<'a>> {
    match target {
        CommentTarget::Post {
            post_id,
            channel_id,
        } => vec![
            (1, ProtoValue::Text(comment_id)),
            (5, ProtoValue::Message(vec![int(1, 0)])),
            int(8, 1),
            (10, ProtoValue::Text(post_id)),
            (11, ProtoValue::Text(channel_id)),
            (18, ProtoValue::Empty),
        ],
        CommentTarget::Video(video_id) => vec![
            (1, ProtoValue::Text(comment_id)),
            (4, ProtoValue::Text(video_id)),
            (5, ProtoValue::Message(vec![int(1, 0)])),
            int(8, 12),
            (18, ProtoValue::Empty),
        ],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentAction {
    Like,
    Unlike,
    Dislike,
    Undislike,
    Delete,
}

pub fn comment_action_type(action: CommentAction) -> i64 {
    match action {
        CommentAction::Like | CommentAction::Unlike => 5,
        CommentAction::Dislike | CommentAction::Undislike => 4,
        CommentAction::Delete => 6,
    }
}

pub fn comment_action_params<'a>(
    action: CommentAction,
    comment_id: &'a str,
    target: CommentTarget<'a>,
) -> Vec<ProtoField<'a>> {
    let mut fields = match target {
        CommentTarget::Post {
            post_id,
            channel_id,
        } => vec![
            int(1, comment_action_type(action)),
            int(2, 7),
            (3, ProtoValue::Text(comment_id)),
            (22, ProtoValue::Text(post_id)),
            (23, ProtoValue::Text(channel_id)),
        ],
        CommentTarget::Video(video_id) => vec![
            int(1, comment_action_type(action)),
            int(2, 2),
            (3, ProtoValue::Text(comment_id)),
            (5, ProtoValue::Text(video_id)),
        ],
    };
    if matches!(action, CommentAction::Unlike | CommentAction::Undislike) {
        fields.push(int(7, 1));
    }
    fields
}

/// Voting for another choice moves the vote; quizzes also report whether
/// the choice is the correct answer.
pub fn poll_vote_params<'a>(
    post_id: &'a str,
    channel_id: &'a str,
    choice_index: i64,
    vote: bool,
    is_correct_answer: Option<bool>,
) -> Vec<ProtoField<'a>> {
    let mut fields = vec![
        int(1, if vote { 9 } else { 10 }),
        (3, ProtoValue::Text(post_id)),
        (11, ProtoValue::Text(channel_id)),
        int(12, choice_index),
    ];
    if let Some(correct) = is_correct_answer {
        fields.push(int(40, 1));
        fields.push(int(41, i64::from(correct)));
    }
    fields
}

/// Liking a post replaces a dislike and the reverse.
pub fn post_rating_params<'a>(
    action: CommentAction,
    post_id: &'a str,
    channel_id: &'a str,
) -> Vec<ProtoField<'a>> {
    let undo = matches!(action, CommentAction::Unlike | CommentAction::Undislike);
    vec![
        int(1, comment_action_type(action)),
        (3, ProtoValue::Text(post_id)),
        int(7, i64::from(undo)),
        (11, ProtoValue::Text(channel_id)),
        int(56, 2),
    ]
}

pub fn create_post_page_params<'a>(post_id: &'a str, channel_id: &'a str) -> Vec<ProtoField<'a>> {
    vec![(
        56,
        ProtoValue::Message(vec![
            (2, ProtoValue::Text(channel_id)),
            (3, ProtoValue::Text(post_id)),
            (11, ProtoValue::Text(channel_id)),
        ]),
    )]
}

/// The first channel ID (`UC` plus 22 word or hyphen characters) in decoded
/// parameter text.
pub fn find_channel_id(decoded: &str) -> Option<&str> {
    let bytes = decoded.as_bytes();
    (0..bytes.len().saturating_sub(23)).find_map(|start| {
        let candidate = &decoded[start..start + 24];
        (candidate.starts_with("UC")
            && candidate[2..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .then_some(candidate)
    })
}

/// One poll choice state: a non-finite count reads as zero and the ratio
/// is clamped to the bar.
pub fn poll_choice_share(vote_count: Option<f64>, progress_bar_width: Option<f64>) -> (f64, f64) {
    let count = vote_count.filter(|value| value.is_finite()).unwrap_or(0.0);
    let ratio = progress_bar_width
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
        .unwrap_or(0.0);
    (count, ratio)
}

/// A handle only counts with its `@`; profiles sort the Google account's
/// own channel (no page ID) before brand accounts, stably.
pub fn normalize_handle(handle: &str) -> Option<&str> {
    handle.starts_with('@').then_some(handle)
}

pub fn sort_profiles_own_first<T>(profiles: &mut [T], has_page_id: impl Fn(&T) -> bool) {
    profiles.sort_by_key(|profile| has_page_id(profile));
}

/// `H:MM:SS`, `MM:SS`, or bare seconds; anything else is no duration.
pub fn duration_to_seconds(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some(parts.iter().fold(0u64, |total, part| {
        total * 60 + part.parse::<u64>().unwrap_or(0)
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    Video,
    Short,
    Other,
}

pub fn tile_kind(content_type: Option<&str>) -> TileKind {
    match content_type {
        Some("TILE_CONTENT_TYPE_VIDEO") => TileKind::Video,
        Some("TILE_CONTENT_TYPE_SHORTS") => TileKind::Short,
        _ => TileKind::Other,
    }
}

/// Music tiles carry an audio icon or play with the video's radio mix.
pub fn tile_is_music(icon_type: Option<&str>, playlist_id: Option<&str>, video_id: &str) -> bool {
    icon_type == Some("AUDIO") || playlist_id == Some(&format!("RD{video_id}"))
}

/// Live, upcoming, and status-less tiles have no length.
pub fn tile_length_seconds(
    live_now: bool,
    is_upcoming: bool,
    has_time_status: bool,
    duration_text: &str,
) -> Option<u64> {
    if live_now || is_upcoming || !has_time_status {
        None
    } else {
        duration_to_seconds(duration_text)
    }
}

/// A playlist tile's count text: digits are the count, other text such as
/// "No videos" is zero, and no text is unknown.
pub fn playlist_video_count(count_text: &str) -> Option<u64> {
    let digits: String = count_text.chars().filter(char::is_ascii_digit).collect();
    if !digits.is_empty() {
        digits.parse().ok()
    } else if !count_text.is_empty() {
        Some(0)
    } else {
        None
    }
}

/// The signature changes with the count text and the unsigned thumbnail.
pub fn playlist_signature(count_text: &str, thumbnail: Option<&str>) -> String {
    let thumbnail = thumbnail
        .map(|url| url.split('?').next().unwrap_or_default())
        .unwrap_or_default();
    format!("{count_text}\n{thumbnail}")
}

/// The account's rating: `LIKE`/`DISLIKE`, `None` for indifferent, and
/// `Err` when YouTube did not say, which must not take back a local rating.
#[allow(clippy::result_unit_err)]
pub fn parse_vote_status(status: Option<&str>) -> Result<Option<&'static str>, ()> {
    match status {
        Some("LIKE") => Ok(Some("LIKE")),
        Some("DISLIKE") => Ok(Some("DISLIKE")),
        Some("INDIFFERENT") => Ok(None),
        _ => Err(()),
    }
}

/// The first recognized rating among button and entity statuses.
pub fn parse_video_rating<'a>(statuses: &[Option<&'a str>]) -> Option<&'a str> {
    statuses
        .iter()
        .copied()
        .flatten()
        .find(|status| ["LIKE", "DISLIKE", "INDIFFERENT"].contains(status))
}

/// Deleting succeeds only when the removal action for that comment did;
/// other actions succeed on any succeeded result.
pub fn is_comment_action_successful(
    action: CommentAction,
    comment_id: &str,
    removals: &[(&str, Option<&str>)],
    result_statuses: &[Option<&str>],
) -> bool {
    if action == CommentAction::Delete {
        removals
            .iter()
            .any(|(id, status)| *id == comment_id && *status == Some("STATUS_SUCCEEDED"))
    } else {
        result_statuses
            .iter()
            .any(|status| *status == Some("STATUS_SUCCEEDED"))
    }
}

/// Only an OK player response with an https tracking URL counts.
pub fn parse_watch_history_url<'a>(
    playability_status: Option<&str>,
    base_url: Option<&'a str>,
) -> Option<&'a str> {
    if playability_status != Some("OK") {
        return None;
    }
    base_url.filter(|url| url.starts_with("https://"))
}

/// The video comments continuation fields, before encoding.
pub fn video_comments_continuation_fields(
    video_id: &str,
    newest_first: bool,
) -> Vec<ProtoField<'_>> {
    vec![
        (
            2,
            ProtoValue::Message(vec![(2, ProtoValue::Text(video_id))]),
        ),
        int(3, 6),
        (
            6,
            ProtoValue::Message(vec![
                (
                    4,
                    ProtoValue::Message(vec![
                        (4, ProtoValue::Text(video_id)),
                        int(6, i64::from(newest_first)),
                        int(15, 2),
                        int(62, 1),
                    ]),
                ),
                int(6, 1),
                (8, ProtoValue::Text("engagement-panel-comments-section")),
            ]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_thumbnails() {
        assert_eq!(read_text(Some("a"), Some(&[Some("b")])), "a");
        assert_eq!(read_text(None, Some(&[Some("a"), None, Some("b")])), "ab");
        assert_eq!(read_text(None, None), "");
        assert_eq!(
            best_thumbnail(&[
                (Some("//x.test/s.jpg"), Some(10.0)),
                (Some("https://x.test/l.jpg"), Some(20.0))
            ])
            .as_deref(),
            Some("https://x.test/l.jpg")
        );
        assert_eq!(
            best_thumbnail(&[(Some("//x.test/a.jpg"), None)]).as_deref(),
            Some("https://x.test/a.jpg")
        );
        assert_eq!(best_thumbnail(&[(Some(""), Some(1.0))]), None);
        assert_eq!(best_thumbnail(&[]), None);
    }

    #[test]
    fn comment_param_layouts() {
        let video = CommentTarget::Video("v1");
        assert_eq!(create_comment_params(video)[2], int(10, 7));
        let post = CommentTarget::Post {
            post_id: "p1",
            channel_id: "c1",
        };
        assert_eq!(create_comment_params(post).len(), 4);
        assert_eq!(thread_id("parent.reply"), "parent");
        let reply = create_reply_params(video, "parent.reply");
        assert!(reply.contains(&(14, ProtoValue::Text("parent.reply"))));
        assert_eq!(create_reply_params(video, "parent").len(), 4);
        assert_eq!(update_comment_params(post, "x")[2], int(8, 1));
        assert_eq!(update_comment_params(video, "x")[3], int(8, 12));
        let unlike = comment_action_params(CommentAction::Unlike, "x", video);
        assert_eq!(unlike[0], int(1, 5));
        assert_eq!(unlike.last(), Some(&int(7, 1)));
        assert_eq!(
            comment_action_params(CommentAction::Delete, "x", post)[1],
            int(2, 7)
        );
    }

    #[test]
    fn poll_and_post_params() {
        assert_eq!(poll_vote_params("p", "c", 2, true, None)[0], int(1, 9));
        assert_eq!(poll_vote_params("p", "c", 2, false, Some(true)).len(), 6);
        assert_eq!(
            post_rating_params(CommentAction::Undislike, "p", "c")[2],
            int(7, 1)
        );
        let options = post_comments_options("p", "c", true, Some("x"));
        assert_eq!(options[0], int(6, 1));
        assert_eq!(options[2], (16, ProtoValue::Text("x")));
        assert_eq!(url_safe_base64("a+b/c"), "a-b_c");
        assert_eq!(create_post_page_params("p", "c")[0].0, 56);
    }

    #[test]
    fn ids_counts_and_durations() {
        let id = "UC12345678901234567890ab";
        assert_eq!(find_channel_id(&format!("xx{id}yy")), Some(id));
        assert_eq!(find_channel_id("UCshort"), None);
        assert_eq!(poll_choice_share(Some(3.0), Some(1.4)), (3.0, 1.0));
        assert_eq!(poll_choice_share(None, Some(f64::NAN)), (0.0, 0.0));
        assert_eq!(normalize_handle("@name"), Some("@name"));
        assert_eq!(normalize_handle("name"), None);
        let mut profiles = vec![("brand", true), ("own", false), ("brand2", true)];
        sort_profiles_own_first(&mut profiles, |profile| profile.1);
        assert_eq!(profiles[0].0, "own");
        assert_eq!(duration_to_seconds("1:02:03"), Some(3723));
        assert_eq!(duration_to_seconds("12:34"), Some(754));
        assert_eq!(duration_to_seconds("1:2:3:4"), None);
        assert_eq!(duration_to_seconds(""), None);
    }

    #[test]
    fn tiles_playlists_and_statuses() {
        assert_eq!(tile_kind(Some("TILE_CONTENT_TYPE_SHORTS")), TileKind::Short);
        assert_eq!(
            tile_kind(Some("TILE_CONTENT_TYPE_PLAYLIST")),
            TileKind::Other
        );
        assert!(tile_is_music(Some("AUDIO"), None, "v1"));
        assert!(tile_is_music(None, Some("RDv1"), "v1"));
        assert!(!tile_is_music(None, Some("RDother"), "v1"));
        assert_eq!(tile_length_seconds(true, false, true, "1:00"), None);
        assert_eq!(tile_length_seconds(false, false, true, "1:00"), Some(60));
        assert_eq!(playlist_video_count("12 videos"), Some(12));
        assert_eq!(playlist_video_count("No videos"), Some(0));
        assert_eq!(playlist_video_count(""), None);
        assert_eq!(
            playlist_signature("3", Some("https://x.test/a.jpg?sig=1")),
            "3\nhttps://x.test/a.jpg"
        );
        assert_eq!(parse_vote_status(Some("LIKE")), Ok(Some("LIKE")));
        assert_eq!(parse_vote_status(Some("INDIFFERENT")), Ok(None));
        assert_eq!(parse_vote_status(None), Err(()));
        assert_eq!(
            parse_video_rating(&[None, Some("DISLIKE")]),
            Some("DISLIKE")
        );
        assert!(is_comment_action_successful(
            CommentAction::Delete,
            "x",
            &[("x", Some("STATUS_SUCCEEDED"))],
            &[]
        ));
        assert!(!is_comment_action_successful(
            CommentAction::Like,
            "x",
            &[],
            &[Some("STATUS_FAILED")]
        ));
        assert_eq!(
            parse_watch_history_url(Some("OK"), Some("https://s.youtube.com/x")),
            Some("https://s.youtube.com/x")
        );
        assert_eq!(
            parse_watch_history_url(Some("ERROR"), Some("https://x")),
            None
        );
        assert_eq!(video_comments_continuation_fields("v1", true).len(), 3);
    }
}
