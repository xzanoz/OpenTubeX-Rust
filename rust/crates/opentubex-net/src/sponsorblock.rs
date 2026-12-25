//! Pure SponsorBlock + DeArrow client logic, ported from
//! `src/renderer/helpers/sponsorblock.js` plus the category helpers in
//! `src/renderer/helpers/player/sponsorBlockCategories.js` and
//! `sponsorBlockFullVideo.js`.
//!
//! Caller boundary: transport (`fetch`), the response caches, the store,
//! and randomness stay with the caller. This module only builds request
//! URLs and bodies, parses response text the caller already has, and
//! decides segment actions and categories. Responses parse through
//! `serde_json`, already a crate dependency, standing in for
//! `response.json()`; unknown fields are ignored, as in the source.
//!
//! Status handling mirrors the source: 404 means "nothing registered"
//! for skip segments, video labels, and branding, 204 means no DeArrow
//! thumbnail, and other failures surface the plain-text reason the
//! server sent (see [`error_message`]).

use std::fmt;

/// Default SponsorBlock/DeArrow API base (`sponsorBlockUrl` setting).
pub const DEFAULT_SPONSORBLOCK_URL: &str = "https://sponsor.ajay.app";
/// Default DeArrow thumbnail generator (`deArrowThumbnailGeneratorUrl`).
pub const DEFAULT_DEARROW_THUMBNAIL_URL: &str = "https://dearrow-thumb.ajay.app";

/// Why a response body did not parse as the shape the source expects.
/// In JavaScript these surface as a rejected `response.json()` or a
/// `TypeError` while reading fields off the parsed value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SponsorBlockError {
    /// The body is not valid JSON.
    InvalidJson(String),
    /// Valid JSON, but not the array/object shape the endpoint returns.
    InvalidShape(&'static str),
    /// A non-OK status; carries the message the source would throw.
    Http { status: u16, message: String },
}

impl fmt::Display for SponsorBlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SponsorBlockError::InvalidJson(message) => write!(f, "invalid JSON: {message}"),
            SponsorBlockError::InvalidShape(what) => write!(f, "invalid {what} response"),
            SponsorBlockError::Http { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for SponsorBlockError {}

type Result<T> = std::result::Result<T, SponsorBlockError>;

fn shape<T>(what: &'static str) -> Result<T> {
    Err(SponsorBlockError::InvalidShape(what))
}

/// A SponsorBlock category. `Unknown` keeps a category this build does
/// not know yet instead of dropping the segment, matching the source,
/// which passes category strings through untouched.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Sponsor,
    SelfPromo,
    Interaction,
    Intro,
    Outro,
    Preview,
    Hook,
    MusicOfftopic,
    Filler,
    PoiHighlight,
    ExclusiveAccess,
    Chapter,
    Unknown(String),
}

impl Category {
    /// Every category the source's typedef lists, in source order.
    pub const ALL: [Category; 12] = [
        Category::Sponsor,
        Category::SelfPromo,
        Category::Interaction,
        Category::Intro,
        Category::Outro,
        Category::Preview,
        Category::Hook,
        Category::MusicOfftopic,
        Category::Filler,
        Category::PoiHighlight,
        Category::ExclusiveAccess,
        Category::Chapter,
    ];

    /// `SPONSORBLOCK_SUBMISSION_CATEGORIES`: all but `chapter`, which
    /// users cannot submit.
    pub const SUBMISSION: [Category; 11] = [
        Category::Sponsor,
        Category::SelfPromo,
        Category::Interaction,
        Category::Intro,
        Category::Outro,
        Category::Preview,
        Category::Hook,
        Category::MusicOfftopic,
        Category::Filler,
        Category::PoiHighlight,
        Category::ExclusiveAccess,
    ];

    /// `SPONSORBLOCK_FULL_VIDEO_CATEGORIES`.
    pub const FULL_VIDEO: [Category; 3] = [
        Category::Sponsor,
        Category::SelfPromo,
        Category::ExclusiveAccess,
    ];

    pub fn as_str(&self) -> &str {
        match self {
            Category::Sponsor => "sponsor",
            Category::SelfPromo => "selfpromo",
            Category::Interaction => "interaction",
            Category::Intro => "intro",
            Category::Outro => "outro",
            Category::Preview => "preview",
            Category::Hook => "hook",
            Category::MusicOfftopic => "music_offtopic",
            Category::Filler => "filler",
            Category::PoiHighlight => "poi_highlight",
            Category::ExclusiveAccess => "exclusive_access",
            Category::Chapter => "chapter",
            Category::Unknown(raw) => raw,
        }
    }

    pub fn parse(raw: &str) -> Category {
        match raw {
            "sponsor" => Category::Sponsor,
            "selfpromo" => Category::SelfPromo,
            "interaction" => Category::Interaction,
            "intro" => Category::Intro,
            "outro" => Category::Outro,
            "preview" => Category::Preview,
            "hook" => Category::Hook,
            "music_offtopic" => Category::MusicOfftopic,
            "filler" => Category::Filler,
            "poi_highlight" => Category::PoiHighlight,
            "exclusive_access" => Category::ExclusiveAccess,
            "chapter" => Category::Chapter,
            other => Category::Unknown(other.to_owned()),
        }
    }

    /// `isSponsorBlockFullVideoCategory`.
    pub fn is_full_video(&self) -> bool {
        Category::FULL_VIDEO.contains(self)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What the player does with a segment (`SponsorBlockActionType`).
/// `Unknown` passes a future action string through, as the source does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ActionType {
    Skip,
    Mute,
    Full,
    Poi,
    Chapter,
    Unknown(String),
}

impl ActionType {
    pub fn as_str(&self) -> &str {
        match self {
            ActionType::Skip => "skip",
            ActionType::Mute => "mute",
            ActionType::Full => "full",
            ActionType::Poi => "poi",
            ActionType::Chapter => "chapter",
            ActionType::Unknown(raw) => raw,
        }
    }

    pub fn parse(raw: &str) -> ActionType {
        match raw {
            "skip" => ActionType::Skip,
            "mute" => ActionType::Mute,
            "full" => ActionType::Full,
            "poi" => ActionType::Poi,
            "chapter" => ActionType::Chapter,
            other => ActionType::Unknown(other.to_owned()),
        }
    }
}

impl fmt::Display for ActionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `resolveSponsorBlockActionType`: a highlight is always a point of
/// interest, exclusive access is always a full-video label, a `full`
/// action only sticks on full-video categories, `mute` sticks, and
/// everything else skips.
pub fn resolve_action_type(category: &Category, action_type: Option<&ActionType>) -> ActionType {
    if *category == Category::PoiHighlight {
        return ActionType::Poi;
    }
    if *category == Category::ExclusiveAccess
        || (action_type == Some(&ActionType::Full) && category.is_full_video())
    {
        return ActionType::Full;
    }
    if action_type == Some(&ActionType::Mute) {
        return ActionType::Mute;
    }
    ActionType::Skip
}

/// `getSponsorBlockCategoryVoteOptions`: full-video labels take no
/// category votes, `music_offtopic` only exists as `skip`, and a
/// category is only offered when it resolves to the segment's action.
pub fn category_vote_options(action_type: &ActionType) -> Vec<Category> {
    if *action_type == ActionType::Full {
        return Vec::new();
    }
    Category::SUBMISSION
        .iter()
        .filter(|category| {
            (**category != Category::MusicOfftopic || *action_type == ActionType::Skip)
                && resolve_action_type(category, Some(action_type)) == *action_type
        })
        .cloned()
        .collect()
}

/// One segment as the API returns it. `action_type` is `None` when the
/// field is absent (full-video labels may omit it); `locked` is the
/// source's `1 | 0` as a bool.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub uuid: String,
    pub action_type: Option<ActionType>,
    pub category: Category,
    pub description: String,
    pub locked: bool,
    pub segment: [f64; 2],
    pub video_duration: f64,
    pub votes: f64,
}

impl Segment {
    /// `isSponsorBlockFullVideoSegment`.
    pub fn is_full_video(&self) -> bool {
        self.category.is_full_video() && matches!(self.action_type, None | Some(ActionType::Full))
    }

    /// The action the player applies to this segment.
    pub fn resolved_action(&self) -> ActionType {
        resolve_action_type(&self.category, self.action_type.as_ref())
    }
}

/// `getSponsorBlockSubmissionSegmentTimes` for a draft segment: a
/// full-video label submits `[0, 0]`, a point of interest submits its
/// start twice, anything else its start and end.
pub fn submission_segment_times(action_type: &ActionType, start: f64, end: f64) -> [f64; 2] {
    match action_type {
        ActionType::Full => [0.0, 0.0],
        ActionType::Poi => [start, start],
        _ => [start, end],
    }
}

/// `selectSponsorBlockFullVideoLabel`: the first full-video segment by
/// category priority `sponsor`, then `exclusive_access`, then
/// `selfpromo`, regardless of response order.
pub fn select_full_video_label(segments: &[Segment]) -> Option<&Segment> {
    const PRIORITY: [Category; 3] = [
        Category::Sponsor,
        Category::ExclusiveAccess,
        Category::SelfPromo,
    ];
    PRIORITY.iter().find_map(|category| {
        segments
            .iter()
            .find(|segment| segment.category == *category && segment.is_full_video())
    })
}

// Hashing: SponsorBlock and DeArrow look videos up by the first four
// hex chars of the SHA-256 of the video ID, so the server never sees
// which video was asked about. `std` has no SHA-256, so it lives here.

/// The hash prefix both APIs take in place of a video ID
/// (`getVideoHash`): the first two SHA-256 bytes, lowercase hex.
pub fn video_hash_prefix(video_id: &str) -> String {
    let digest = sha256(video_id.as_bytes());
    format!("{:02x}{:02x}", digest[0], digest[1])
}

/// The public user ID (`getUserHash`): SHA-256 of the hex digest,
/// 5000 rounds, so contribution stats cannot be tied to the private ID
/// used for submissions and votes.
pub fn user_hash(user_id: &str) -> String {
    let mut hash_hex = user_id.to_owned();
    for _ in 0..5000 {
        hash_hex =
            sha256(hash_hex.as_bytes())
                .iter()
                .fold(String::with_capacity(64), |mut hex, byte| {
                    use std::fmt::Write as _;
                    let _ = write!(hex, "{byte:02x}");
                    hex
                });
    }
    hash_hex
}

const USER_ID_CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
/// Length of a generated user ID (`SPONSOR_BLOCK_USER_ID_LENGTH`).
pub const USER_ID_LENGTH: usize = 30;

/// `generateSponsorBlockUserId`, with the randomness supplied by the
/// caller (`crypto.getRandomValues` there): each value picks
/// `charset[value % 62]`, in order. Extra values are ignored; fewer
/// than [`USER_ID_LENGTH`] yields a shorter ID, so pass at least that
/// many.
pub fn generate_user_id(random_values: &[u32]) -> String {
    random_values
        .iter()
        .take(USER_ID_LENGTH)
        .map(|value| USER_ID_CHARSET[(*value as usize) % USER_ID_CHARSET.len()] as char)
        .collect()
}

/// `validateSponsorBlockUserId`: an imported ID is only trimmed.
pub fn validate_user_id(raw: &str) -> &str {
    raw.trim()
}

/// `getExistingSponsorBlockUserId`: the trimmed imported ID wins, else
/// the stored generated one, possibly empty.
pub fn existing_user_id(imported: &str, generated: &str) -> String {
    let imported = validate_user_id(imported);
    if imported.is_empty() {
        generated.to_owned()
    } else {
        imported.to_owned()
    }
}

/// `getOrCreateSponsorBlockUserId`, minus the store: the existing ID
/// when there is one, else a fresh one from the caller's randomness.
/// The bool says the caller must persist the generated ID.
pub fn resolve_user_id(imported: &str, generated: &str, random_values: &[u32]) -> (String, bool) {
    let existing = existing_user_id(imported, generated);
    if existing.is_empty() {
        (generate_user_id(random_values), true)
    } else {
        (existing, false)
    }
}

// Request URLs. `base` is the configured `sponsorBlockUrl` (or the
// thumbnail generator URL) exactly as stored; the source interpolates
// it verbatim, trailing slash and all.

/// `sponsorBlockSkipSegments` request URL. The source defaults
/// `action_types` to `['skip']`; pass that explicitly for the default.
pub fn skip_segments_url(
    base: &str,
    video_id: &str,
    categories: &[Category],
    action_types: &[ActionType],
) -> String {
    let categories = json_string_array(categories.iter().map(Category::as_str));
    let action_types = json_string_array(action_types.iter().map(ActionType::as_str));
    format!(
        "{base}/api/skipSegments/{}?categories={}&actionTypes={}",
        video_hash_prefix(video_id),
        encode_uri_component(&categories),
        encode_uri_component(&action_types),
    )
}

/// `getSponsorBlockVideoLabel` request URL.
pub fn video_labels_url(base: &str, video_id: &str) -> String {
    format!("{base}/api/videoLabels/{}", video_hash_prefix(video_id))
}

/// DeArrow branding request URL (`fetchDeArrowData`).
pub fn branding_url(base: &str, video_id: &str) -> String {
    format!("{base}/api/branding/{}", video_hash_prefix(video_id))
}

/// `deArrowThumbnail` request URL. The video ID is interpolated raw,
/// as in the source; `timestamp` is appended only when present.
pub fn dearrow_thumbnail_url(base: &str, video_id: &str, timestamp: Option<f64>) -> String {
    let mut url = format!("{base}/api/v1/getThumbnail?videoID={video_id}");
    if let Some(timestamp) = timestamp {
        url.push_str(&format!("&time={}", js_number(timestamp)));
    }
    url
}

/// `getSponsorBlockContributionStats` request URL, from the already
/// hashed public user ID (see [`user_hash`]).
pub fn user_info_url(base: &str, public_user_id: &str) -> String {
    let values = json_string_array(["segmentCount", "viewCount", "minutesSaved"].into_iter());
    format!(
        "{base}/api/userInfo?publicUserID={}&values={}",
        encode_form_component(public_user_id),
        encode_form_component(&values),
    )
}

/// `submitSponsorBlockSegments` endpoint (POST, JSON body from
/// [`submit_segments_body`]).
pub fn submit_segments_url(base: &str) -> String {
    format!("{base}/api/skipSegments")
}

/// One draft segment in a submission.
#[derive(Clone, Debug, PartialEq)]
pub struct SubmissionSegment {
    pub segment: [f64; 2],
    pub category: Category,
    pub action_type: ActionType,
    pub description: String,
}

/// The `submitSponsorBlockSegments` JSON body, field order included:
/// `videoID`, `userID`, `videoDuration`, `userAgent`, `segments`.
/// `user_agent` is the source's `${productName}/${version}`.
pub fn submit_segments_body(
    video_id: &str,
    user_id: &str,
    video_duration: f64,
    user_agent: &str,
    segments: &[SubmissionSegment],
) -> String {
    let segments = segments
        .iter()
        .map(|segment| {
            format!(
                "{{\"segment\":[{},{}],\"category\":{},\"actionType\":{},\"description\":{}}}",
                js_number(segment.segment[0]),
                js_number(segment.segment[1]),
                json_string(segment.category.as_str()),
                json_string(segment.action_type.as_str()),
                json_string(&segment.description),
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"videoID\":{},\"userID\":{},\"videoDuration\":{},\"userAgent\":{},\"segments\":[{}]}}",
        json_string(video_id),
        json_string(user_id),
        js_number(video_duration),
        json_string(user_agent),
        segments,
    )
}

/// A vote on a segment: downvote, upvote, undo, or a category change
/// (the source's `0 | 1 | 20 | SponsorBlockCategory`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Vote {
    Down,
    Up,
    Undo,
    Category(Category),
}

/// `voteOnSponsorBlockSegment` request URL (POST, no body).
pub fn vote_url(base: &str, video_id: &str, uuid: &str, user_id: &str, vote: &Vote) -> String {
    let tail = match vote {
        Vote::Down => "type=0".to_owned(),
        Vote::Up => "type=1".to_owned(),
        Vote::Undo => "type=20".to_owned(),
        Vote::Category(category) => {
            format!("category={}", encode_form_component(category.as_str()))
        }
    };
    format!(
        "{base}/api/voteOnSponsorTime?UUID={}&videoID={}&userID={}&{tail}",
        encode_form_component(uuid),
        encode_form_component(video_id),
        encode_form_component(user_id),
    )
}

// Response parsing.

/// The segments for `video_id` out of a skip-segments response: the
/// hash-prefix answer lists every matching video, and the source keeps
/// only the entries whose `videoID` matches, in order.
pub fn parse_skip_segments(body: &str, video_id: &str) -> Result<Vec<Segment>> {
    let results = parse_json(body)?;
    let Some(results) = results.as_array() else {
        return shape("skipSegments");
    };
    let mut segments = Vec::new();
    for result in results {
        if result.get("videoID").and_then(Value::as_str) == Some(video_id) {
            let Some(list) = result.get("segments").and_then(Value::as_array) else {
                return shape("skipSegments");
            };
            for entry in list {
                segments.push(parse_segment(entry)?);
            }
        }
    }
    Ok(segments)
}

/// A whole skip-segments response by status: 404 is an empty list,
/// other non-2xx is the server's message, 2xx parses.
pub fn skip_segments_response(status: u16, body: &str, video_id: &str) -> Result<Vec<Segment>> {
    match status {
        404 => Ok(Vec::new()),
        200..=299 => parse_skip_segments(body, video_id),
        _ => Err(http_error(status, body)),
    }
}

/// The full-video label for `video_id` out of a video-labels response,
/// or `None` when the video has none.
pub fn parse_video_label(body: &str, video_id: &str) -> Result<Option<Segment>> {
    let results = parse_json(body)?;
    let Some(results) = results.as_array() else {
        return shape("videoLabels");
    };
    let Some(result) = results
        .iter()
        .find(|result| result.get("videoID").and_then(Value::as_str) == Some(video_id))
    else {
        return Ok(None);
    };
    // The source reads `?.segments ?? []`: a missing or null list is
    // simply no label, not a malformed response.
    let Some(list) = result.get("segments").and_then(Value::as_array) else {
        return Ok(None);
    };
    let segments = list.iter().map(parse_segment).collect::<Result<Vec<_>>>()?;
    Ok(select_full_video_label(&segments).cloned())
}

/// A whole video-labels response by status, like
/// [`skip_segments_response`].
pub fn video_label_response(status: u16, body: &str, video_id: &str) -> Result<Option<Segment>> {
    match status {
        404 => Ok(None),
        200..=299 => parse_video_label(body, video_id),
        _ => Err(http_error(status, body)),
    }
}

fn parse_segment(entry: &Value) -> Result<Segment> {
    let Some(segment) = entry.get("segment").and_then(Value::as_array) else {
        return shape("segment");
    };
    let (Some(start), Some(end)) = (
        segment.first().and_then(Value::as_f64),
        segment.get(1).and_then(Value::as_f64),
    ) else {
        return shape("segment");
    };
    if !start.is_finite() || !end.is_finite() || start < 0.0 || end < start {
        return shape("segment");
    }
    let Some(category) = entry.get("category").and_then(Value::as_str) else {
        return shape("segment");
    };
    Ok(Segment {
        uuid: entry
            .get("UUID")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        action_type: entry
            .get("actionType")
            .and_then(Value::as_str)
            .map(ActionType::parse),
        category: Category::parse(category),
        description: entry
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        locked: entry.get("locked").and_then(Value::as_f64) == Some(1.0),
        segment: [start, end],
        video_duration: entry
            .get("videoDuration")
            .and_then(Value::as_f64)
            .unwrap_or_default(),
        votes: entry
            .get("votes")
            .and_then(Value::as_f64)
            .unwrap_or_default(),
    })
}

/// One DeArrow title or thumbnail candidate. `title`/`timestamp` is
/// whichever the candidate carries; the other stays at its default.
#[derive(Clone, Debug, PartialEq)]
pub struct DeArrowCandidate {
    pub title: Option<String>,
    pub timestamp: Option<f64>,
    pub locked: bool,
    pub votes: f64,
}

/// The DeArrow branding for one video (`fetchDeArrowData` result).
#[derive(Clone, Debug, PartialEq)]
pub struct DeArrowData {
    pub titles: Vec<DeArrowCandidate>,
    pub thumbnails: Vec<DeArrowCandidate>,
    pub video_duration: Option<f64>,
    pub random_time: Option<f64>,
}

/// The branding for `video_id` out of a branding response, which is an
/// object keyed by video ID. `None` when the video is not in it.
pub fn parse_branding(body: &str, video_id: &str) -> Result<Option<DeArrowData>> {
    let results = parse_json(body)?;
    if !results.is_object() {
        return shape("branding");
    }
    // `json[videoId] ?? undefined`: absent and null both mean no data.
    let Some(data) = results.get(video_id).filter(|data| !data.is_null()) else {
        return Ok(None);
    };
    Ok(Some(DeArrowData {
        titles: parse_candidates(data.get("titles")),
        thumbnails: parse_candidates(data.get("thumbnails")),
        video_duration: data.get("videoDuration").and_then(Value::as_f64),
        random_time: data.get("randomTime").and_then(Value::as_f64),
    }))
}

/// A whole branding response by status: 404 is no branding for the
/// whole prefix, other non-2xx is `HTTP {status}` (the source does not
/// read the body here), 2xx parses.
pub fn branding_response(status: u16, body: &str, video_id: &str) -> Result<Option<DeArrowData>> {
    match status {
        404 => Ok(None),
        200..=299 => parse_branding(body, video_id),
        _ => Err(SponsorBlockError::Http {
            status,
            message: format!("HTTP {status}"),
        }),
    }
}

fn parse_candidates(value: Option<&Value>) -> Vec<DeArrowCandidate> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .map(|entry| DeArrowCandidate {
            title: entry
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_owned),
            timestamp: entry.get("timestamp").and_then(Value::as_f64),
            // The source tests these for truthiness / `>= 0`; a missing
            // `votes` is `undefined`, which fails `>= 0` like NaN would.
            locked: entry.get("locked").is_some_and(truthy),
            votes: entry
                .get("votes")
                .and_then(Value::as_f64)
                .unwrap_or(f64::NAN),
        })
        .collect()
}

/// What `loadDeArrowBranding` stores in the DeArrow cache for a video.
/// `thumbnail` is always empty here; the caller fills it from the
/// thumbnail generator when it wants the image itself.
#[derive(Clone, Debug, PartialEq)]
pub struct DeArrowCacheEntry {
    pub video_id: String,
    pub title: Option<String>,
    pub video_duration: Option<i64>,
    pub thumbnail_timestamp: Option<f64>,
}

/// The cache entry for a branding result (or its absence). Only the
/// first title/thumbnail candidate counts, and only when locked or not
/// downvoted; without a usable thumbnail the timestamp falls back to
/// `videoDuration * randomTime`. Title formatting markers (`>` at a
/// word start) are stripped and the title trimmed.
pub fn dearrow_cache_entry(video_id: &str, data: Option<&DeArrowData>) -> DeArrowCacheEntry {
    let mut entry = DeArrowCacheEntry {
        video_id: video_id.to_owned(),
        title: None,
        video_duration: None,
        thumbnail_timestamp: None,
    };
    let Some(data) = data else {
        return entry;
    };

    if let Some(first) = data.titles.first() {
        if let Some(title) = &first.title {
            if first.locked || first.votes >= 0.0 {
                entry.title = Some(strip_title_markers(title).trim().to_owned());
            }
        }
    }

    if let Some(first) = data.thumbnails.first() {
        if first.locked || first.votes >= 0.0 {
            entry.thumbnail_timestamp = first.timestamp;
        }
    }
    if entry.thumbnail_timestamp.is_none()
        && data
            .thumbnails
            .first()
            .is_none_or(|first| !(first.locked || first.votes >= 0.0))
    {
        if let (Some(duration), Some(random_time)) = (data.video_duration, data.random_time) {
            entry.thumbnail_timestamp = Some(duration * random_time);
        }
    }

    // `data.videoDuration ? Math.floor(...) : null`: 0 and missing
    // both store no duration.
    entry.video_duration = match data.video_duration {
        Some(duration) if duration != 0.0 => Some(duration.floor() as i64),
        _ => None,
    };
    entry
}

/// The DeArrow title formatter's `>` markers: a `>` at the start or
/// after whitespace, directly before a non-space character, is dropped.
fn strip_title_markers(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut chars = title.chars().peekable();
    let mut at_word_start = true;
    while let Some(ch) = chars.next() {
        if ch == '>' && at_word_start {
            if let Some(next) = chars.peek() {
                if !next.is_whitespace() {
                    // The regex consumes the marker and the character
                    // after it together, so that character is kept
                    // literally even when it is another `>`.
                    at_word_start = false;
                    continue;
                }
            }
        }
        at_word_start = ch.is_whitespace();
        out.push(ch);
    }
    out
}

/// Contribution stats (`getSponsorBlockContributionStats` result).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContributionStats {
    pub segment_count: f64,
    pub view_count: f64,
    pub minutes_saved: f64,
}

/// Parse a user-info response. Each value goes through the source's
/// `Number(...)` coercion and is kept only when finite and
/// non-negative, else it counts as 0.
pub fn parse_contribution_stats(body: &str) -> Result<ContributionStats> {
    let stats = parse_json(body)?;
    if stats.is_null() {
        // `Number(stats[key])` on a null body throws in the source;
        // any other non-object just reads missing keys as 0.
        return shape("userInfo");
    }
    let value = |key: &str| {
        let number = stats.get(key).map_or(f64::NAN, to_number);
        if number.is_finite() && number >= 0.0 {
            number
        } else {
            0.0
        }
    };
    Ok(ContributionStats {
        segment_count: value("segmentCount"),
        view_count: value("viewCount"),
        minutes_saved: value("minutesSaved"),
    })
}

/// A whole DeArrow thumbnail response by status (`deArrowThumbnail`):
/// 204 and every other failure mean no thumbnail (the source only logs
/// the failure body), 2xx yields the final URL after redirects, which
/// the caller reads off its response. A network failure still throws
/// in the source, so that stays with the caller.
pub fn dearrow_thumbnail_response(status: u16, final_url: &str) -> Option<String> {
    match status {
        // 204 is checked before `ok` in the source.
        204 => None,
        200..=299 => Some(final_url.to_owned()),
        _ => None,
    }
}

/// A whole contribution-stats response by status. The source returns
/// `null` without a request when no user ID exists; that check is
/// [`existing_user_id`] on the caller side.
pub fn contribution_stats_response(status: u16, body: &str) -> Result<ContributionStats> {
    match status {
        200..=299 => parse_contribution_stats(body),
        _ => Err(http_error(status, body)),
    }
}

/// A whole submit-segments response by status: 2xx parses the created
/// segments the server echoes back, other statuses carry its message
/// (the source names that error `SponsorBlockSubmitError:{status}`).
pub fn submit_segments_response(status: u16, body: &str) -> Result<Vec<Segment>> {
    match status {
        200..=299 => {
            let created = parse_json(body)?;
            let Some(created) = created.as_array() else {
                return shape("skipSegments");
            };
            created.iter().map(parse_segment).collect()
        }
        _ => Err(http_error(status, body)),
    }
}

/// A whole vote response by status: any 2xx is success, other
/// statuses carry the server's message (the source names that error
/// `SponsorBlockVoteError:{status}`).
pub fn vote_response(status: u16, body: &str) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        _ => Err(http_error(status, body)),
    }
}

/// `readSponsorBlockErrorMessage`: the plain-text reason the server
/// sent, reduced to the page title or `HTTP {status} {statusText}`
/// when a proxy answered with an HTML page instead. An empty body
/// yields an empty message so callers can fall back to their own.
pub fn error_message(status: u16, status_text: &str, body: &str) -> String {
    let body = body.trim();
    if body.is_empty() {
        return String::new();
    }
    if let Some(title) = html_title(body) {
        if !title.is_empty() {
            return title;
        }
    }
    if !looks_like_page(body) {
        return body.to_owned();
    }
    format!("HTTP {status} {status_text}").trim().to_owned()
}

fn http_error(status: u16, body: &str) -> SponsorBlockError {
    SponsorBlockError::Http {
        status,
        message: error_message(status, "", body),
    }
}

/// The `<title>` text with character references decoded, as
/// `DOMParser` would report it. `None` when there is no title element.
fn html_title(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = body[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</title")? + open_end;
    Some(decode_entities(body[open_end..close].trim()))
}

/// The source's page test without a DOM: a doctype, elements in head
/// or body, or `html`/`head`/`body` wrappers and comments written in
/// the body. Any element at all stands in for the head/body children;
/// a stray `<` or a character reference alone stays plain text.
fn looks_like_page(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    if lower.contains("<!doctype") || body.contains("<!--") {
        return true;
    }
    let bytes = body.as_bytes();
    bytes.iter().enumerate().any(|(index, byte)| {
        *byte == b'<'
            && bytes
                .get(index + 1)
                .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'/')
            && body[index..].contains('>')
    })
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{00a0}'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// Encoding helpers, matching the JavaScript originals byte for byte.

/// `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// is UTF-8 percent-encoded.
fn encode_uri_component(value: &str) -> String {
    encode_component(value, b"-_.!~*'()")
}

/// `URLSearchParams` serialization: everything but
/// `A-Z a-z 0-9 * - . _` is percent-encoded, space as `+`.
fn encode_form_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn encode_component(value: &str, extra_unreserved: &[u8]) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || extra_unreserved.contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `JSON.stringify` of a string array, as the query parameters carry.
fn json_string_array<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let items = values.map(json_string).collect::<Vec<_>>().join(",");
    format!("[{items}]")
}

/// `JSON.stringify` of one string.
fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("a string always serializes")
}

/// A number as JavaScript prints it in a URL or `JSON.stringify`:
/// integers without a fraction, no exponent for the magnitudes these
/// APIs carry (seconds and durations).
fn js_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else if value == value.trunc() && value.abs() < 1e21 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

// Response JSON through serde_json, with the JavaScript coercions the
// source applies to the fields it reads.

use serde_json::Value;

fn parse_json(body: &str) -> Result<Value> {
    serde_json::from_str(body).map_err(|error| SponsorBlockError::InvalidJson(error.to_string()))
}

/// JavaScript truthiness for a parsed JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().is_some_and(|n| n != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JavaScript `Number(value)` for the shapes a stats field can take.
fn to_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(value) => f64::from(*value),
        Value::Number(value) => value.as_f64().unwrap_or(f64::NAN),
        Value::String(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                0.0
            } else {
                trimmed.parse().unwrap_or(f64::NAN)
            }
        }
        Value::Array(items) => match items.as_slice() {
            [] => 0.0,
            [only] => to_number(only),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

// SHA-256 (FIPS 180-4), only what the two hash functions above need.

fn sha256(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64) * 8;
    let mut padded = input.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks(64) {
        let mut w = [0u32; 64];
        for (index, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                block[index * 4],
                block[index * 4 + 1],
                block[index * 4 + 2],
                block[index * 4 + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }

    let mut digest = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = DEFAULT_SPONSORBLOCK_URL;

    #[test]
    fn hash_prefix_is_first_four_sha256_hex_chars() {
        // Known SHA-256 digests: the prefix is their first two bytes.
        assert_eq!(video_hash_prefix("dQw4w9WgXcQ"), "5f6b");
        assert_eq!(video_hash_prefix("test-video"), "4195");
        assert_eq!(video_hash_prefix(""), "e3b0");
    }

    #[test]
    fn user_hash_is_5000_rounds_of_hex_sha256() {
        assert_eq!(
            user_hash("test-user"),
            "e19a91bc8aa11de6d2effe43f00c28512db93248148d3f4cbb8267e58fb9dc5e"
        );
    }

    #[test]
    fn generated_user_id_maps_values_modulo_charset() {
        let values: Vec<u32> = (0..30).collect();
        assert_eq!(generate_user_id(&values), "abcdefghijklmnopqrstuvwxyzABCD");
        assert_eq!(generate_user_id(&[62, 63, u32::MAX]).len(), 3);
        assert_eq!(&generate_user_id(&[62, 63])[..], "ab");
        assert_eq!(validate_user_id("  abc \n"), "abc");
    }

    #[test]
    fn skip_segments_url_matches_source() {
        let url = skip_segments_url(
            BASE,
            "dQw4w9WgXcQ",
            &[Category::Sponsor, Category::PoiHighlight],
            &[ActionType::Skip, ActionType::Poi],
        );
        assert_eq!(
            url,
            "https://sponsor.ajay.app/api/skipSegments/5f6b\
             ?categories=%5B%22sponsor%22%2C%22poi_highlight%22%5D\
             &actionTypes=%5B%22skip%22%2C%22poi%22%5D"
        );
        assert_eq!(
            video_labels_url(BASE, "dQw4w9WgXcQ"),
            "https://sponsor.ajay.app/api/videoLabels/5f6b"
        );
        assert_eq!(
            branding_url(BASE, "dQw4w9WgXcQ"),
            "https://sponsor.ajay.app/api/branding/5f6b"
        );
        assert_eq!(
            submit_segments_url(BASE),
            "https://sponsor.ajay.app/api/skipSegments"
        );
    }

    #[test]
    fn thumbnail_and_form_urls_match_source() {
        assert_eq!(
            dearrow_thumbnail_url(DEFAULT_DEARROW_THUMBNAIL_URL, "abc123", None),
            "https://dearrow-thumb.ajay.app/api/v1/getThumbnail?videoID=abc123"
        );
        assert_eq!(
            dearrow_thumbnail_url(DEFAULT_DEARROW_THUMBNAIL_URL, "abc123", Some(12.5)),
            "https://dearrow-thumb.ajay.app/api/v1/getThumbnail?videoID=abc123&time=12.5"
        );
        assert_eq!(
            dearrow_thumbnail_url(DEFAULT_DEARROW_THUMBNAIL_URL, "abc123", Some(12.0)),
            "https://dearrow-thumb.ajay.app/api/v1/getThumbnail?videoID=abc123&time=12"
        );
        assert_eq!(
            user_info_url(BASE, "deadbeef"),
            "https://sponsor.ajay.app/api/userInfo?publicUserID=deadbeef\
             &values=%5B%22segmentCount%22%2C%22viewCount%22%2C%22minutesSaved%22%5D"
        );
        assert_eq!(
            vote_url(BASE, "vid", "uuid-1", "user", &Vote::Up),
            "https://sponsor.ajay.app/api/voteOnSponsorTime?UUID=uuid-1&videoID=vid&userID=user&type=1"
        );
        assert_eq!(
            vote_url(BASE, "vid", "uuid-1", "user", &Vote::Undo),
            "https://sponsor.ajay.app/api/voteOnSponsorTime?UUID=uuid-1&videoID=vid&userID=user&type=20"
        );
        assert_eq!(
            vote_url(
                BASE,
                "vid",
                "uuid-1",
                "user",
                &Vote::Category(Category::MusicOfftopic)
            ),
            "https://sponsor.ajay.app/api/voteOnSponsorTime?UUID=uuid-1&videoID=vid&userID=user&category=music_offtopic"
        );
    }

    #[test]
    fn submit_body_matches_json_stringify() {
        let body = submit_segments_body(
            "vid",
            "user",
            212.5,
            "OpenTubeX/1.0",
            &[SubmissionSegment {
                segment: [1.0, 9.25],
                category: Category::Sponsor,
                action_type: ActionType::Skip,
                description: "a \"quoted\" sponsor".to_owned(),
            }],
        );
        assert_eq!(
            body,
            r#"{"videoID":"vid","userID":"user","videoDuration":212.5,"userAgent":"OpenTubeX/1.0","segments":[{"segment":[1,9.25],"category":"sponsor","actionType":"skip","description":"a \"quoted\" sponsor"}]}"#
        );
    }

    #[test]
    fn resolve_action_type_follows_source_rules() {
        use ActionType as A;
        use Category as C;
        assert_eq!(
            resolve_action_type(&C::PoiHighlight, Some(&A::Skip)),
            A::Poi
        );
        assert_eq!(resolve_action_type(&C::ExclusiveAccess, None), A::Full);
        assert_eq!(resolve_action_type(&C::Sponsor, Some(&A::Full)), A::Full);
        assert_eq!(resolve_action_type(&C::Intro, Some(&A::Full)), A::Skip);
        assert_eq!(resolve_action_type(&C::Intro, Some(&A::Mute)), A::Mute);
        assert_eq!(resolve_action_type(&C::Intro, None), A::Skip);
        assert_eq!(resolve_action_type(&C::Chapter, Some(&A::Chapter)), A::Skip);
    }

    #[test]
    fn category_vote_options_follow_source_rules() {
        assert!(category_vote_options(&ActionType::Full).is_empty());
        let skip = category_vote_options(&ActionType::Skip);
        assert!(skip.contains(&Category::MusicOfftopic));
        assert!(!skip.contains(&Category::PoiHighlight));
        assert!(!skip.contains(&Category::ExclusiveAccess));
        let mute = category_vote_options(&ActionType::Mute);
        assert!(!mute.contains(&Category::MusicOfftopic));
        assert!(mute.contains(&Category::Sponsor));
        assert_eq!(
            category_vote_options(&ActionType::Poi),
            vec![Category::PoiHighlight]
        );
    }

    #[test]
    fn submission_times_collapse_full_and_poi() {
        assert_eq!(
            submission_segment_times(&ActionType::Full, 3.0, 9.0),
            [0.0, 0.0]
        );
        assert_eq!(
            submission_segment_times(&ActionType::Poi, 3.0, 9.0),
            [3.0, 3.0]
        );
        assert_eq!(
            submission_segment_times(&ActionType::Mute, 3.0, 9.0),
            [3.0, 9.0]
        );
    }

    const SKIP_BODY: &str = r#"[
        {"videoID":"other","segments":[
            {"UUID":"nope","actionType":"skip","category":"sponsor","description":"","locked":0,"segment":[0,1],"videoDuration":100,"votes":1}
        ]},
        {"videoID":"vid","segments":[
            {"UUID":"a","actionType":"mute","category":"intro","description":"loud","locked":1,"segment":[2.5,7],"videoDuration":212.5,"votes":-2},
            {"UUID":"b","actionType":"poi","category":"poi_highlight","description":"","locked":0,"segment":[42,42],"videoDuration":212.5,"votes":5},
            {"UUID":"c","actionType":"skip","category":"brand_new","description":"","locked":0,"segment":[50,60],"videoDuration":212.5,"votes":0}
        ]}
    ]"#;

    #[test]
    fn parse_skip_segments_keeps_only_matching_video() {
        let segments = parse_skip_segments(SKIP_BODY, "vid").unwrap();
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].uuid, "a");
        assert_eq!(segments[0].action_type, Some(ActionType::Mute));
        assert_eq!(segments[0].category, Category::Intro);
        assert!(segments[0].locked);
        assert_eq!(segments[0].segment, [2.5, 7.0]);
        assert_eq!(segments[0].votes, -2.0);
        assert_eq!(segments[1].resolved_action(), ActionType::Poi);
        // Unknown categories pass through instead of dropping the segment.
        assert_eq!(segments[2].category.as_str(), "brand_new");
        assert!(parse_skip_segments(SKIP_BODY, "missing")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn skip_segments_response_maps_statuses() {
        assert!(skip_segments_response(404, "", "vid").unwrap().is_empty());
        assert_eq!(
            skip_segments_response(200, SKIP_BODY, "vid").unwrap().len(),
            3
        );
        let error = skip_segments_response(500, "Server exploded", "vid").unwrap_err();
        assert_eq!(
            error,
            SponsorBlockError::Http {
                status: 500,
                message: "Server exploded".to_owned()
            }
        );
        assert!(matches!(
            parse_skip_segments("not json", "vid"),
            Err(SponsorBlockError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_skip_segments("{}", "vid"),
            Err(SponsorBlockError::InvalidShape(_))
        ));
    }

    #[test]
    fn video_label_prefers_sponsor_over_response_order() {
        let body = r#"[{"videoID":"vid","segments":[
            {"UUID":"promo","actionType":"full","category":"selfpromo","locked":0,"segment":[0,0],"videoDuration":10,"votes":9},
            {"UUID":"spon","category":"sponsor","locked":1,"segment":[0,0],"videoDuration":10,"votes":1},
            {"UUID":"skip","actionType":"skip","category":"sponsor","locked":0,"segment":[1,2],"videoDuration":10,"votes":99}
        ]}]"#;
        let label = parse_video_label(body, "vid").unwrap().unwrap();
        assert_eq!(label.uuid, "spon");
        assert!(label.is_full_video());
        assert_eq!(video_label_response(404, "", "vid").unwrap(), None);
        assert_eq!(parse_video_label("[]", "vid").unwrap(), None);
    }

    const BRANDING_BODY: &str = r#"{
        "vid": {
            "titles": [{"title": "The >Real >Story", "locked": false, "votes": 3}],
            "thumbnails": [{"timestamp": 17.5, "locked": true, "votes": -4}],
            "videoDuration": 212.9,
            "randomTime": 0.25
        },
        "other": {"titles": [], "thumbnails": [], "videoDuration": 10, "randomTime": 0.5}
    }"#;

    #[test]
    fn branding_parses_and_builds_cache_entry() {
        let data = parse_branding(BRANDING_BODY, "vid").unwrap().unwrap();
        assert_eq!(data.video_duration, Some(212.9));
        let entry = dearrow_cache_entry("vid", Some(&data));
        assert_eq!(entry.title.as_deref(), Some("The Real Story"));
        assert_eq!(entry.thumbnail_timestamp, Some(17.5));
        assert_eq!(entry.video_duration, Some(212));
        assert_eq!(parse_branding(BRANDING_BODY, "missing").unwrap(), None);
        assert_eq!(branding_response(404, "", "vid").unwrap(), None);
        assert!(matches!(
            branding_response(503, "<html>down</html>", "vid"),
            Err(SponsorBlockError::Http { status: 503, message }) if message == "HTTP 503"
        ));
    }

    #[test]
    fn dearrow_cache_entry_rejects_downvoted_and_falls_back() {
        let data = DeArrowData {
            titles: vec![DeArrowCandidate {
                title: Some("Clickbait".to_owned()),
                timestamp: None,
                locked: false,
                votes: -1.0,
            }],
            thumbnails: vec![DeArrowCandidate {
                title: None,
                timestamp: Some(9.0),
                locked: false,
                votes: -2.0,
            }],
            video_duration: Some(100.0),
            random_time: Some(0.3),
        };
        let entry = dearrow_cache_entry("vid", Some(&data));
        assert_eq!(entry.title, None);
        // Downvoted thumbnail: the random-time fallback applies instead.
        assert_eq!(entry.thumbnail_timestamp, Some(30.0));
        assert_eq!(entry.video_duration, Some(100));

        let empty = dearrow_cache_entry("vid", None);
        assert_eq!(empty.title, None);
        assert_eq!(empty.thumbnail_timestamp, None);
        assert_eq!(empty.video_duration, None);
    }

    #[test]
    fn title_markers_only_strip_at_word_starts() {
        assert_eq!(strip_title_markers(">Wow a>b >>x"), "Wow a>b >x");
        assert_eq!(strip_title_markers("a > b"), "a > b");
    }

    #[test]
    fn contribution_stats_coerce_like_number() {
        let stats = parse_contribution_stats(
            r#"{"segmentCount": 12, "viewCount": "340", "minutesSaved": -5}"#,
        )
        .unwrap();
        assert_eq!(stats.segment_count, 12.0);
        assert_eq!(stats.view_count, 340.0);
        assert_eq!(stats.minutes_saved, 0.0);
        let stats = parse_contribution_stats(r#"{"segmentCount": "junk"}"#).unwrap();
        assert_eq!(
            stats,
            ContributionStats {
                segment_count: 0.0,
                view_count: 0.0,
                minutes_saved: 0.0,
            }
        );
    }

    #[test]
    fn error_message_reduces_html_pages() {
        assert_eq!(error_message(500, "Server Error", "  "), "");
        assert_eq!(
            error_message(400, "Bad Request", "bad segment"),
            "bad segment"
        );
        assert_eq!(
            error_message(
                502,
                "Bad Gateway",
                "<html><head><title>Down &amp; Out</title></head><body>x</body></html>"
            ),
            "Down & Out"
        );
        assert_eq!(
            error_message(
                502,
                "Bad Gateway",
                "<!DOCTYPE html><html><body>oops</body></html>"
            ),
            "HTTP 502 Bad Gateway"
        );
        // A stray < or a character reference alone stays plain text.
        assert_eq!(
            error_message(400, "Bad Request", "time < 5 &amp; rising"),
            "time < 5 &amp; rising"
        );
    }

    #[test]
    fn json_reader_handles_escapes_and_unicode() {
        let body = r#"[{"videoID":"vid","segments":[
            {"UUID":"u","actionType":"skip","category":"filler","description":"caf\u00e9 \ud83d\ude00 \"x\"","locked":0,"segment":[0,1e1],"videoDuration":60,"votes":0}
        ]}]"#;
        let segments = parse_skip_segments(body, "vid").unwrap();
        assert_eq!(segments[0].description, "café 😀 \"x\"");
        assert_eq!(segments[0].segment, [0.0, 10.0]);
        assert!(parse_skip_segments("[{\"videoID\":}]", "vid").is_err());
        assert!(parse_skip_segments("[] trailing", "vid").is_err());
    }

    #[test]
    fn user_id_resolution_prefers_imported_then_generated() {
        assert_eq!(existing_user_id("  imp ", "gen"), "imp");
        assert_eq!(existing_user_id(" ", "gen"), "gen");
        assert_eq!(existing_user_id("", ""), "");
        let (id, created) = resolve_user_id("", "", &[0; 30]);
        assert_eq!(id, "a".repeat(30));
        assert!(created);
        assert_eq!(
            resolve_user_id("imp", "gen", &[0; 30]),
            ("imp".to_owned(), false)
        );
    }

    #[test]
    fn thumbnail_and_write_responses_map_statuses() {
        assert_eq!(
            dearrow_thumbnail_response(200, "https://img.example/x.jpg"),
            Some("https://img.example/x.jpg".to_owned())
        );
        assert_eq!(dearrow_thumbnail_response(204, ""), None);
        assert_eq!(dearrow_thumbnail_response(404, ""), None);
        assert!(vote_response(200, "").is_ok());
        assert_eq!(
            vote_response(400, "already voted").unwrap_err(),
            SponsorBlockError::Http {
                status: 400,
                message: "already voted".to_owned()
            }
        );
        let created = submit_segments_response(
            200,
            r#"[{"UUID":"new","actionType":"skip","category":"sponsor","locked":0,"segment":[1,2],"videoDuration":60,"votes":0}]"#,
        )
        .unwrap();
        assert_eq!(created[0].uuid, "new");
        assert!(matches!(
            submit_segments_response(429, "slow down"),
            Err(SponsorBlockError::Http { status: 429, .. })
        ));
        assert_eq!(
            contribution_stats_response(200, r#"{"segmentCount":1}"#)
                .unwrap()
                .segment_count,
            1.0
        );
        assert!(contribution_stats_response(500, "down").is_err());
    }

    #[test]
    fn null_and_missing_fields_follow_source() {
        // `json[videoId] ?? undefined` and `?.segments ?? []`.
        assert_eq!(parse_branding(r#"{"vid":null}"#, "vid").unwrap(), None);
        assert!(matches!(
            parse_branding("[]", "vid"),
            Err(SponsorBlockError::InvalidShape(_))
        ));
        assert_eq!(
            parse_video_label(r#"[{"videoID":"vid"}]"#, "vid").unwrap(),
            None
        );
        assert_eq!(
            parse_video_label(r#"[{"videoID":"vid","segments":null}]"#, "vid").unwrap(),
            None
        );
        assert!(matches!(
            parse_contribution_stats("null"),
            Err(SponsorBlockError::InvalidShape(_))
        ));
        assert_eq!(
            parse_contribution_stats("[]").unwrap(),
            ContributionStats {
                segment_count: 0.0,
                view_count: 0.0,
                minutes_saved: 0.0,
            }
        );
    }

    #[test]
    fn category_and_action_round_trip() {
        for category in Category::ALL {
            assert_eq!(Category::parse(category.as_str()), category);
        }
        assert_eq!(Category::SUBMISSION.len(), 11);
        assert!(!Category::SUBMISSION.contains(&Category::Chapter));
        for action in [
            ActionType::Skip,
            ActionType::Mute,
            ActionType::Full,
            ActionType::Poi,
            ActionType::Chapter,
        ] {
            assert_eq!(ActionType::parse(action.as_str()), action);
        }
    }
}
