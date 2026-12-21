//! Port of `src/renderer/helpers/automaticDownloadRules.js`.

/// A rule with this template downloads no media, for example to only save
/// thumbnails.
pub const NO_MEDIA_TEMPLATE: &str = "none";

/// A number as stored: rules saved by older versions may hold strings,
/// which the original coerces with `Number(...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum NumberLike {
    Num(f64),
    Str(String),
}

impl NumberLike {
    fn to_number(&self) -> f64 {
        match self {
            NumberLike::Num(value) => *value,
            // Number('') and Number('  ') are 0, Number('30') is 30.
            NumberLike::Str(value) => {
                let value = value.trim();
                if value.is_empty() {
                    0.0
                } else {
                    value.parse().unwrap_or(f64::NAN)
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawAutomaticDownloadRule {
    pub template: Option<String>,
    pub save_thumbnail: Option<bool>,
    pub save_thumbnail_enabled_at: Option<NumberLike>,
    pub enabled_at: Option<NumberLike>,
    pub include_videos: Option<bool>,
    pub include_shorts: Option<bool>,
    pub include_livestreams: Option<bool>,
    pub min_duration_seconds: Option<NumberLike>,
    pub max_duration_seconds: Option<NumberLike>,
    pub min_file_size_mb: Option<NumberLike>,
    pub max_file_size_mb: Option<NumberLike>,
    pub max_age_days: Option<NumberLike>,
    pub title_includes: Option<String>,
    pub title_excludes: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutomaticDownloadRule {
    pub template: String,
    pub save_thumbnail: bool,
    /// When saving thumbnails was turned on, which can be after the rule
    /// was enabled.
    pub save_thumbnail_enabled_at: Option<f64>,
    pub enabled_at: Option<f64>,
    pub include_videos: bool,
    pub include_shorts: bool,
    pub include_livestreams: bool,
    pub min_duration_seconds: Option<f64>,
    pub max_duration_seconds: Option<f64>,
    pub min_file_size_mb: Option<f64>,
    pub max_file_size_mb: Option<f64>,
    pub max_age_days: Option<f64>,
    pub title_includes: String,
    pub title_excludes: String,
}

pub fn default_automatic_download_rule() -> AutomaticDownloadRule {
    AutomaticDownloadRule {
        template: "video:best".to_string(),
        save_thumbnail: false,
        save_thumbnail_enabled_at: None,
        enabled_at: None,
        include_videos: true,
        include_shorts: false,
        include_livestreams: false,
        min_duration_seconds: None,
        max_duration_seconds: None,
        min_file_size_mb: None,
        max_file_size_mb: None,
        max_age_days: None,
        title_includes: String::new(),
        title_excludes: String::new(),
    }
}

fn optional_positive_number(value: &Option<NumberLike>) -> Option<f64> {
    value
        .as_ref()
        .map(NumberLike::to_number)
        .filter(|number| number.is_finite() && *number > 0.0)
}

pub fn normalize_automatic_download_rule(rule: &RawAutomaticDownloadRule) -> AutomaticDownloadRule {
    let default = default_automatic_download_rule();
    AutomaticDownloadRule {
        template: match &rule.template {
            Some(template) if !template.is_empty() => template.clone(),
            _ => default.template,
        },
        save_thumbnail: rule.save_thumbnail == Some(true),
        save_thumbnail_enabled_at: optional_positive_number(&rule.save_thumbnail_enabled_at),
        enabled_at: optional_positive_number(&rule.enabled_at),
        include_videos: rule.include_videos != Some(false),
        include_shorts: rule.include_shorts == Some(true),
        include_livestreams: rule.include_livestreams == Some(true),
        min_duration_seconds: optional_positive_number(&rule.min_duration_seconds),
        max_duration_seconds: optional_positive_number(&rule.max_duration_seconds),
        min_file_size_mb: optional_positive_number(&rule.min_file_size_mb),
        max_file_size_mb: optional_positive_number(&rule.max_file_size_mb),
        max_age_days: optional_positive_number(&rule.max_age_days),
        title_includes: rule.title_includes.clone().unwrap_or_default(),
        title_excludes: rule.title_excludes.clone().unwrap_or_default(),
    }
}

/// Parses the stored per-channel rules. Anything that is not a JSON object
/// of rule objects becomes no rules.
pub fn parse_automatic_download_rules(value: &str) -> Vec<(String, RawAutomaticDownloadRule)> {
    let value = if value.is_empty() { "{}" } else { value };
    let Some(fields) = parse_json_object(value) else {
        return Vec::new();
    };
    fields
        .into_iter()
        .map(|(channel, fields)| (channel, raw_rule(&fields)))
        .collect()
}

fn raw_rule(fields: &[(String, JsonValue)]) -> RawAutomaticDownloadRule {
    let get = |key: &str| {
        fields
            .iter()
            .find(|(field, _)| field == key)
            .map(|(_, v)| v)
    };
    let string = |key: &str| match get(key) {
        Some(JsonValue::Str(value)) => Some(value.clone()),
        _ => None,
    };
    let boolean = |key: &str| match get(key) {
        Some(JsonValue::Bool(value)) => Some(*value),
        // Present but not a boolean: `=== true` is false, `!== false` true.
        Some(_) => Some(false),
        None => None,
    };
    let number = |key: &str| match get(key) {
        Some(JsonValue::Num(value)) => Some(NumberLike::Num(*value)),
        Some(JsonValue::Str(value)) => Some(NumberLike::Str(value.clone())),
        _ => None,
    };
    RawAutomaticDownloadRule {
        template: string("template"),
        save_thumbnail: boolean("saveThumbnail"),
        save_thumbnail_enabled_at: number("saveThumbnailEnabledAt"),
        enabled_at: number("enabledAt"),
        include_videos: match get("includeVideos") {
            Some(JsonValue::Bool(false)) => Some(false),
            Some(_) => Some(true),
            None => None,
        },
        include_shorts: boolean("includeShorts"),
        include_livestreams: boolean("includeLivestreams"),
        min_duration_seconds: number("minDurationSeconds"),
        max_duration_seconds: number("maxDurationSeconds"),
        min_file_size_mb: number("minFileSizeMb"),
        max_file_size_mb: number("maxFileSizeMb"),
        max_age_days: number("maxAgeDays"),
        title_includes: string("titleIncludes"),
        title_excludes: string("titleExcludes"),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum LengthSeconds {
    #[default]
    Missing,
    Num(f64),
    Str(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutomaticDownloadVideo {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub published: Option<f64>,
    pub subscription_feed_published: Option<f64>,
    pub length_seconds: LengthSeconds,
    pub is_new_in_subscription_feed: bool,
    pub live_now: bool,
    pub is_upcoming: bool,
    pub premiere: bool,
}

fn duration_seconds(video: &AutomaticDownloadVideo) -> Option<f64> {
    let number = match &video.length_seconds {
        LengthSeconds::Num(value) => *value,
        LengthSeconds::Str(value) => NumberLike::Str(value.clone()).to_number(),
        LengthSeconds::Missing => f64::NAN,
    };
    if number.is_finite() && number > 0.0 {
        return Some(number);
    }
    // /^(\d+)(?::([0-5]?\d)){1,2}$/ as "M:SS" or "H:MM:SS"
    let LengthSeconds::Str(value) = &video.length_seconds else {
        return None;
    };
    let parts: Vec<&str> = value.split(':').collect();
    if !(2..=3).contains(&parts.len())
        || parts[0].is_empty()
        || !parts[0].chars().all(|c| c.is_ascii_digit())
        || parts[1..].iter().any(|part| {
            part.is_empty()
                || part.len() > 2
                || !part.chars().all(|c| c.is_ascii_digit())
                || part.parse::<u32>().is_ok_and(|part| part > 59)
        })
    {
        return None;
    }
    let seconds = parts.iter().fold(0.0, |total, part| {
        total * 60.0 + part.parse::<f64>().unwrap_or(0.0)
    });
    (seconds > 0.0).then_some(seconds)
}

fn terms(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|term| term.trim().to_lowercase())
        .filter(|term| !term.is_empty())
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomaticDownloadSource {
    Videos,
    Shorts,
    Live,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchOptions {
    /// Thumbnails match upcoming streams, which have one but no media
    /// yet. They need a known duration for duration filters, which only
    /// yt-dlp checks again for media.
    pub include_upcoming: bool,
    pub require_known_duration: bool,
}

pub fn matches_automatic_download_rule(
    video: &AutomaticDownloadVideo,
    source: AutomaticDownloadSource,
    raw_rule: &RawAutomaticDownloadRule,
    now: f64,
    options: MatchOptions,
) -> bool {
    matches_rule(
        video,
        source,
        &normalize_automatic_download_rule(raw_rule),
        now,
        options,
    )
}

fn matches_rule(
    video: &AutomaticDownloadVideo,
    source: AutomaticDownloadSource,
    rule: &AutomaticDownloadRule,
    now: f64,
    options: MatchOptions,
) -> bool {
    if !video.is_new_in_subscription_feed || video.video_id.is_none() {
        return false;
    }
    let is_livestream = source == AutomaticDownloadSource::Live
        || video.live_now
        || video.is_upcoming
        || video.premiere;

    // An upcoming stream has no complete file yet. It can be picked up by
    // a later live-feed refresh after it starts.
    if !options.include_upcoming && (video.is_upcoming || video.premiere) {
        return false;
    }
    let included = if source == AutomaticDownloadSource::Shorts {
        rule.include_shorts
    } else if is_livestream {
        rule.include_livestreams
    } else {
        rule.include_videos
    };
    if !included {
        return false;
    }

    let duration = duration_seconds(video);
    if duration.is_none()
        && options.require_known_duration
        && (rule.min_duration_seconds.is_some() || rule.max_duration_seconds.is_some())
    {
        return false;
    }
    // RSS feeds do not provide a usable duration. Keep the candidate so
    // yt-dlp can apply the same min/max constraints after it extracts real
    // metadata.
    if let Some(duration) = duration {
        if rule.min_duration_seconds.is_some_and(|min| duration < min)
            || rule.max_duration_seconds.is_some_and(|max| duration > max)
        {
            return false;
        }
    }

    let published = video
        .subscription_feed_published
        .or(video.published)
        .unwrap_or(f64::NAN);
    if let Some(enabled_at) = rule.enabled_at {
        if !published.is_finite() || (published / 1000.0).floor() < (enabled_at / 1000.0).floor() {
            return false;
        }
    }
    if let Some(max_age_days) = rule.max_age_days {
        if published.is_finite() && published < now - max_age_days * 24.0 * 60.0 * 60.0 * 1000.0 {
            return false;
        }
    }

    let title = video.title.as_deref().unwrap_or_default().to_lowercase();
    let included_terms = terms(&rule.title_includes);
    let excluded_terms = terms(&rule.title_excludes);
    (included_terms.is_empty() || included_terms.iter().any(|term| title.contains(term)))
        && !excluded_terms.iter().any(|term| title.contains(term))
}

/// The rule for a channel's thumbnails, which only match uploads
/// published since saving them was turned on.
pub fn get_automatic_thumbnail_rule(raw_rule: &RawAutomaticDownloadRule) -> AutomaticDownloadRule {
    let mut rule = normalize_automatic_download_rule(raw_rule);
    if rule
        .save_thumbnail_enabled_at
        .is_some_and(|since| since > rule.enabled_at.unwrap_or(0.0))
    {
        rule.enabled_at = rule.save_thumbnail_enabled_at;
    }
    rule
}

/// Whether an upload matches a channel's thumbnail rule, with the options
/// the thumbnails need: upcoming streams have one, and only known
/// durations can pass duration filters.
pub fn matches_automatic_thumbnail_rule(
    video: &AutomaticDownloadVideo,
    source: AutomaticDownloadSource,
    thumbnail_rule: &AutomaticDownloadRule,
    now: f64,
) -> bool {
    matches_rule(
        video,
        source,
        thumbnail_rule,
        now,
        MatchOptions {
            include_upcoming: true,
            require_known_duration: true,
        },
    )
}

/// Whether a refresh that runs while the app is closed saves an upload's
/// thumbnail. It cannot tell which uploads are new in the feed, so it
/// takes those published since thumbnail saving was turned on; the saved
/// record skips the ones saved before. The Android worker mirrors this in
/// AutomaticThumbnails.java.
pub fn matches_closed_app_thumbnail_rule(
    video: &AutomaticDownloadVideo,
    source: AutomaticDownloadSource,
    thumbnail_rule: &AutomaticDownloadRule,
    now: f64,
) -> bool {
    // An upcoming stream without a parsed date is newer than any rule,
    // even after the clock moved back.
    let enabled_at = thumbnail_rule.enabled_at.unwrap_or(f64::NAN);
    let published = video
        .subscription_feed_published
        .or(video.published)
        .unwrap_or(f64::NAN);
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    let undated = (video.is_upcoming || video.premiere) && !(published > 0.0);
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(enabled_at > 0.0) {
        return false;
    }
    let mut video = video.clone();
    video.is_new_in_subscription_feed = true;
    if undated {
        video.subscription_feed_published = Some(now.max(enabled_at));
    }
    matches_automatic_thumbnail_rule(&video, source, thumbnail_rule, now)
}

// Minimal JSON object parsing, enough for the stored rules: a top-level
// object whose values are rule objects of primitives. Nested values are
// skipped as `Other`.
#[derive(Clone, Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Other,
}

type JsonObject = Vec<(String, Vec<(String, JsonValue)>)>;

fn parse_json_object(source: &str) -> Option<JsonObject> {
    let mut parser = Parser {
        chars: source.chars().collect(),
        index: 0,
    };
    let fields = parser.object()?;
    parser.whitespace();
    if parser.index != parser.chars.len() {
        return None;
    }
    Some(
        fields
            .into_iter()
            .map(|(channel, value)| match value {
                JsonFields::Object(fields) => (channel, fields),
                JsonFields::Value(_) => (channel, Vec::new()),
            })
            .collect(),
    )
}

enum JsonFields {
    Object(Vec<(String, JsonValue)>),
    Value(JsonValue),
}

struct Parser {
    chars: Vec<char>,
    index: usize,
}

impl Parser {
    fn whitespace(&mut self) {
        while matches!(self.chars.get(self.index), Some(' ' | '\t' | '\n' | '\r')) {
            self.index += 1;
        }
    }

    fn eat(&mut self, expected: char) -> Option<()> {
        self.whitespace();
        if self.chars.get(self.index) == Some(&expected) {
            self.index += 1;
            Some(())
        } else {
            None
        }
    }

    fn object(&mut self) -> Option<Vec<(String, JsonFields)>> {
        self.eat('{')?;
        let mut fields = Vec::new();
        if self.eat('}').is_some() {
            return Some(fields);
        }
        loop {
            let key = self.string()?;
            self.eat(':')?;
            self.whitespace();
            let value = if self.chars.get(self.index) == Some(&'{') {
                JsonFields::Object(
                    self.object()?
                        .into_iter()
                        .map(|(key, value)| {
                            (
                                key,
                                match value {
                                    JsonFields::Value(value) => value,
                                    JsonFields::Object(_) => JsonValue::Other,
                                },
                            )
                        })
                        .collect(),
                )
            } else {
                JsonFields::Value(self.value()?)
            };
            fields.push((key, value));
            if self.eat('}').is_some() {
                return Some(fields);
            }
            self.eat(',')?;
        }
    }

    fn value(&mut self) -> Option<JsonValue> {
        self.whitespace();
        match self.chars.get(self.index)? {
            '"' => self.string().map(JsonValue::Str),
            '[' => {
                // Skip a balanced array; rule fields never hold one.
                let mut depth = 0;
                loop {
                    match self.chars.get(self.index)? {
                        '"' => {
                            self.string()?;
                            continue;
                        }
                        '[' | '{' => depth += 1,
                        ']' | '}' => {
                            depth -= 1;
                            self.index += 1;
                            if depth == 0 {
                                return Some(JsonValue::Other);
                            }
                            continue;
                        }
                        _ => {}
                    }
                    self.index += 1;
                }
            }
            't' => self.literal("true").map(|()| JsonValue::Bool(true)),
            'f' => self.literal("false").map(|()| JsonValue::Bool(false)),
            'n' => self.literal("null").map(|()| JsonValue::Null),
            _ => {
                let start = self.index;
                while matches!(
                    self.chars.get(self.index),
                    Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')
                ) {
                    self.index += 1;
                }
                self.chars[start..self.index]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .ok()
                    .map(JsonValue::Num)
            }
        }
    }

    fn literal(&mut self, literal: &str) -> Option<()> {
        let end = self.index + literal.len();
        if self.chars.get(self.index..end) == Some(literal.chars().collect::<Vec<_>>().as_slice()) {
            self.index = end;
            Some(())
        } else {
            None
        }
    }

    fn string(&mut self) -> Option<String> {
        self.eat('"')?;
        let mut string = String::new();
        loop {
            match self.chars.get(self.index)? {
                '"' => {
                    self.index += 1;
                    return Some(string);
                }
                '\\' => {
                    self.index += 1;
                    let escaped = *self.chars.get(self.index)?;
                    self.index += 1;
                    match escaped {
                        '"' => string.push('"'),
                        '\\' => string.push('\\'),
                        '/' => string.push('/'),
                        'b' => string.push('\u{8}'),
                        'f' => string.push('\u{c}'),
                        'n' => string.push('\n'),
                        'r' => string.push('\r'),
                        't' => string.push('\t'),
                        'u' => {
                            let digits: String =
                                self.chars.get(self.index..self.index + 4)?.iter().collect();
                            self.index += 4;
                            let code = u32::from_str_radix(&digits, 16).ok()?;
                            string.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                c if *c < ' ' => return None,
                c => {
                    string.push(*c);
                    self.index += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AutomaticDownloadSource::*;

    const DAY: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
    // Date.parse('2026-08-14T12:00:00Z')
    const NOW: f64 = 1786708800000.0;

    fn video() -> AutomaticDownloadVideo {
        AutomaticDownloadVideo {
            video_id: Some("abcdefghijk".to_string()),
            title: Some("Weekly Open Source Roundup".to_string()),
            published: Some(NOW - DAY),
            length_seconds: LengthSeconds::Num(600.0),
            is_new_in_subscription_feed: true,
            ..AutomaticDownloadVideo::default()
        }
    }

    fn raw(rule: RawAutomaticDownloadRule) -> RawAutomaticDownloadRule {
        rule
    }

    #[test]
    fn parses_and_normalizes_automatic_download_rules() {
        assert!(parse_automatic_download_rules("").is_empty());
        assert!(parse_automatic_download_rules("[]").is_empty());
        assert_eq!(
            normalize_automatic_download_rule(&raw(RawAutomaticDownloadRule {
                include_videos: Some(false),
                include_shorts: Some(true),
                min_duration_seconds: Some(NumberLike::Str("30".to_string())),
                max_file_size_mb: Some(NumberLike::Num(0.0)),
                title_includes: None,
                ..RawAutomaticDownloadRule::default()
            })),
            AutomaticDownloadRule {
                include_videos: false,
                include_shorts: true,
                min_duration_seconds: Some(30.0),
                max_file_size_mb: None,
                title_includes: String::new(),
                ..default_automatic_download_rule()
            }
        );
    }

    #[test]
    fn only_admits_entries_announced_after_the_rule_was_enabled() {
        let rule = raw(RawAutomaticDownloadRule {
            enabled_at: Some(NumberLike::Num(NOW - 2.0 * DAY)),
            ..RawAutomaticDownloadRule::default()
        });
        let matches = |video: &AutomaticDownloadVideo| {
            matches_automatic_download_rule(video, Videos, &rule, NOW, MatchOptions::default())
        };
        assert!(matches(&video()));
        assert!(!matches(&AutomaticDownloadVideo {
            published: Some(NOW - 3.0 * DAY),
            ..video()
        }));
        assert!(!matches(&AutomaticDownloadVideo {
            is_new_in_subscription_feed: false,
            ..video()
        }));
        assert!(!matches(&AutomaticDownloadVideo {
            published: None,
            ..video()
        }));
    }

    #[test]
    fn applies_content_type_duration_age_and_title_filters() {
        let rule = raw(RawAutomaticDownloadRule {
            enabled_at: Some(NumberLike::Num(NOW - 10.0 * DAY)),
            include_videos: Some(true),
            include_shorts: Some(false),
            include_livestreams: Some(false),
            min_duration_seconds: Some(NumberLike::Num(300.0)),
            max_duration_seconds: Some(NumberLike::Num(900.0)),
            max_age_days: Some(NumberLike::Num(2.0)),
            title_includes: Some("linux, open source".to_string()),
            title_excludes: Some("sponsored, trailer".to_string()),
            ..RawAutomaticDownloadRule::default()
        });
        let matches = |video: &AutomaticDownloadVideo, source, options| {
            matches_automatic_download_rule(video, source, &rule, NOW, options)
        };
        let default = MatchOptions::default();
        assert!(matches(&video(), Videos, default));
        assert!(!matches(
            &AutomaticDownloadVideo {
                length_seconds: LengthSeconds::Str("2:00".to_string()),
                ..video()
            },
            Videos,
            default
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                length_seconds: LengthSeconds::Num(1200.0),
                ..video()
            },
            Videos,
            default
        ));
        let unknown_duration = AutomaticDownloadVideo {
            length_seconds: LengthSeconds::Str("0:00".to_string()),
            ..video()
        };
        assert!(matches(&unknown_duration, Videos, default));
        // Only yt-dlp checks unknown durations again, so thumbnails skip them.
        assert!(!matches(
            &unknown_duration,
            Videos,
            MatchOptions {
                require_known_duration: true,
                ..MatchOptions::default()
            }
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                published: Some(NOW - 3.0 * DAY),
                ..video()
            },
            Videos,
            default
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                title: Some("A sponsored open source roundup".to_string()),
                ..video()
            },
            Videos,
            default
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                title: Some("Unrelated update".to_string()),
                ..video()
            },
            Videos,
            default
        ));
        assert!(!matches(&video(), Shorts, default));
        assert!(!matches(
            &AutomaticDownloadVideo {
                live_now: true,
                ..video()
            },
            Videos,
            default
        ));
    }

    #[test]
    fn allows_opted_in_shorts_and_started_livestreams_but_not_upcoming_streams() {
        let rule = raw(RawAutomaticDownloadRule {
            enabled_at: Some(NumberLike::Num(NOW - 2.0 * DAY)),
            include_videos: Some(false),
            include_shorts: Some(true),
            include_livestreams: Some(true),
            ..RawAutomaticDownloadRule::default()
        });
        let matches = |video: &AutomaticDownloadVideo, source| {
            matches_automatic_download_rule(video, source, &rule, NOW, MatchOptions::default())
        };
        assert!(matches(&video(), Shorts));
        assert!(matches(
            &AutomaticDownloadVideo {
                live_now: true,
                ..video()
            },
            Live
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                is_upcoming: true,
                ..video()
            },
            Live
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                premiere: true,
                ..video()
            },
            Videos
        ));
    }

    #[test]
    fn closed_app_refreshes_save_thumbnails_of_uploads_since_saving_was_turned_on() {
        let rule = get_automatic_thumbnail_rule(&raw(RawAutomaticDownloadRule {
            enabled_at: Some(NumberLike::Num(NOW - 10.0 * DAY)),
            save_thumbnail: Some(true),
            save_thumbnail_enabled_at: Some(NumberLike::Num(NOW - 2.0 * DAY)),
            include_livestreams: Some(true),
            ..RawAutomaticDownloadRule::default()
        }));
        let matches = |video: &AutomaticDownloadVideo, now| {
            matches_closed_app_thumbnail_rule(video, Videos, &rule, now)
        };
        // They can't tell which uploads are new in the feed.
        assert!(matches(
            &AutomaticDownloadVideo {
                is_new_in_subscription_feed: false,
                ..video()
            },
            NOW
        ));
        assert!(!matches(
            &AutomaticDownloadVideo {
                published: Some(NOW - 3.0 * DAY),
                ..video()
            },
            NOW
        ));
        assert!(matches(
            &AutomaticDownloadVideo {
                is_upcoming: true,
                published: Some(NOW + DAY),
                ..video()
            },
            NOW
        ));
        // Upcoming streams whose date didn't parse are newer than any
        // rule, even after the clock moved back.
        let undated = AutomaticDownloadVideo {
            is_upcoming: true,
            published: None,
            ..video()
        };
        assert!(matches(&undated, NOW));
        assert!(matches(&undated, NOW - 3.0 * DAY));
        assert!(!matches(
            &AutomaticDownloadVideo {
                published: None,
                ..video()
            },
            NOW
        ));
        assert!(!matches_closed_app_thumbnail_rule(
            &video(),
            Videos,
            &get_automatic_thumbnail_rule(&raw(RawAutomaticDownloadRule {
                save_thumbnail: Some(true),
                ..RawAutomaticDownloadRule::default()
            })),
            NOW
        ));
        // Rules saved before the thumbnail time existed start with the rule.
        assert_eq!(
            get_automatic_thumbnail_rule(&raw(RawAutomaticDownloadRule {
                enabled_at: Some(NumberLike::Num(NOW - 10.0 * DAY)),
                save_thumbnail: Some(true),
                ..RawAutomaticDownloadRule::default()
            }))
            .enabled_at,
            Some(NOW - 10.0 * DAY)
        );
    }
}
