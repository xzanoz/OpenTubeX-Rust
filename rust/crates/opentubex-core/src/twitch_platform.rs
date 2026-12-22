//! Port of `src/platforms/twitch.js`.
//!
//! Caller boundary: GraphQL fetching, response parsing (`parseChannel`,
//! `parseTwitchVideo`, and friends), the TV client id, and the imported
//! `TWITCH_ID_PATTERN` / `TWITCH_CATEGORY_PATTERN` checks stay with the
//! caller, which passes their boolean results and parsed fields in. This
//! module holds the page sizes, field selections, filter tables, query
//! shaping, and validation rules.

pub const PAGE_SIZE: usize = 20;
pub const CHANNEL_PAGE_SIZE: usize = 30;
pub const CATEGORY_ITEMS: usize = 30;
/// Lists, clips in particular, now and then fail with a service error that
/// the next request does not have.
pub const LIST_ATTEMPTS: usize = 2;
pub const BROWSE_CATEGORIES: usize = 100;
pub const BROWSE_STREAMS: usize = 30;
pub const MAX_TAG_LENGTH: usize = 25;
pub const TAG_SUGGESTIONS: usize = 10;
pub const MAX_SEARCH_QUERY_LENGTH: usize = 200;
pub const MAX_CURSOR_LENGTH: usize = 300;

pub const PAGE_FIELDS: &str = "pageInfo { hasNextPage } edges { cursor node";
pub const CHANNEL_FIELDS: &str = "id login displayName profileImageURL(width: 300) bannerImageURL description followers { totalCount }";
pub const CLIP_FIELDS: &str = "slug title createdAt durationSeconds viewCount thumbnailURL(width: 480, height: 272) game { displayName }";
pub const CATEGORY_FIELDS: &str =
    "slug displayName viewersCount boxArtURL(width: 285, height: 380)";
pub const BROADCASTER_FIELDS: &str = "id login displayName profileImageURL(width: 70)";

/// `VIDEO_FIELDS`, with the imported `VIDEO_DETAIL_FIELDS` supplied.
pub fn video_fields(video_detail_fields: &str) -> String {
    format!(
        "id title publishedAt createdAt lengthSeconds viewCount previewThumbnailURL(width: 640, height: 360) game {{ displayName }} {video_detail_fields}"
    )
}

pub fn category_page_fields() -> String {
    format!(
        "{CATEGORY_FIELDS} description followersCount tags(tagType: CONTENT) {{ localizedName }}"
    )
}

pub fn stream_node_fields() -> String {
    format!(
        "id title createdAt viewersCount previewImageURL(width: 640, height: 360) game {{ displayName slug }} archiveVideo {{ id }} broadcaster {{ {BROADCASTER_FIELDS} }}"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterOptions {
    pub sorts: &'static [&'static str],
    pub default_sort: &'static str,
    pub types: Option<&'static [&'static str]>,
    pub tags: bool,
}

pub const STREAM_FILTERS: FilterOptions = FilterOptions {
    sorts: &["viewers", "viewers_ascending", "started", "relevance"],
    default_sort: "viewers",
    types: None,
    tags: true,
};

/// `CATEGORY_TABS`: live reuses the stream filters.
pub fn category_tab_options(tab: &str) -> Option<FilterOptions> {
    match tab {
        "live" => Some(STREAM_FILTERS),
        "videos" => Some(FilterOptions {
            sorts: &["published", "views"],
            default_sort: "views",
            types: Some(&["archive", "highlight", "upload"]),
            tags: false,
        }),
        "clips" => Some(FilterOptions {
            sorts: &["top_day", "top_week", "top_month", "top_all"],
            default_sort: "top_week",
            types: None,
            tags: false,
        }),
        _ => None,
    }
}

/// Twitch's stream and video orders, and the periods of its top clips.
pub fn twitch_sort_name(sort: &str) -> Option<&'static str> {
    Some(match sort {
        "viewers" => "VIEWER_COUNT",
        "viewers_ascending" => "VIEWER_COUNT_ASC",
        "started" => "RECENT",
        "relevance" => "RELEVANCE",
        "published" => "TIME",
        "views" => "VIEWS",
        "top_day" => "LAST_DAY",
        "top_week" => "LAST_WEEK",
        "top_month" => "LAST_MONTH",
        "top_all" => "ALL_TIME",
        _ => return None,
    })
}

/// An unknown or missing sort falls back to the tab's default.
pub fn twitch_sort(options: FilterOptions, sort: Option<&str>) -> &'static str {
    let chosen = sort
        .filter(|sort| options.sorts.contains(sort))
        .unwrap_or(options.default_sort);
    twitch_sort_name(chosen).unwrap_or("VIEWER_COUNT")
}

pub const FILTER_LANGUAGES: &[&str] = &[
    "en", "id", "ca", "da", "de", "es", "fr", "it", "hu", "nl", "no", "pl", "pt", "ro", "sk", "fi",
    "sv", "tl", "vi", "tr", "cs", "el", "bg", "ru", "uk", "ar", "ms", "hi", "th", "zh", "ja",
    "yue", "ko", "ase", "other",
];

/// Twitch's names for the languages it knows; unknown codes are dropped.
pub fn twitch_languages(languages: &[&str]) -> Vec<String> {
    languages
        .iter()
        .filter(|language| FILTER_LANGUAGES.contains(language))
        .map(|language| match *language {
            "yue" => "ZH_HK".to_string(),
            "ase" => "ASL".to_string(),
            other => other.to_uppercase(),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamOptions {
    pub sort: &'static str,
    pub broadcaster_languages: Vec<String>,
    pub freeform_tags: Vec<String>,
}

/// Stream options for the filters, leaving out what Twitch does not know.
/// Tag length is measured in UTF-16 code units, like the original's
/// `String.length`.
pub fn stream_options(sort: Option<&str>, languages: &[&str], tags: &[&str]) -> StreamOptions {
    StreamOptions {
        sort: twitch_sort(STREAM_FILTERS, sort),
        broadcaster_languages: twitch_languages(languages),
        freeform_tags: tags
            .iter()
            .map(|tag| tag.trim())
            .filter(|tag| !tag.is_empty() && tag.encode_utf16().count() <= MAX_TAG_LENGTH)
            .map(str::to_string)
            .collect(),
    }
}

/// The `videos` tab variables: type only when known, languages lowercase
/// with a hyphen, empty language list as `None` (the original's `null`).
pub fn category_video_variables(
    sort: Option<&str>,
    filter_type: Option<&str>,
    languages: &[&str],
) -> (&'static str, Option<Vec<String>>, Option<Vec<String>>) {
    let options = category_tab_options("videos").expect("videos tab exists");
    let types = filter_type
        .filter(|kind| options.types.is_some_and(|types| types.contains(kind)))
        .map(|kind| vec![kind.to_uppercase()]);
    let languages = twitch_languages(languages);
    let languages = (!languages.is_empty()).then(|| {
        languages
            .iter()
            .map(|language| language.to_lowercase().replace('_', "-"))
            .collect()
    });
    (twitch_sort(options, sort), types, languages)
}

/// The `clips` tab criteria period and languages.
pub fn category_clip_criteria(
    sort: Option<&str>,
    languages: &[&str],
) -> (&'static str, &'static str, Vec<String>) {
    let options = category_tab_options("clips").expect("clips tab exists");
    (
        twitch_sort(options, sort),
        "VIEWS_DESC",
        twitch_languages(languages),
    )
}

/// `CURSOR_PATTERN`: 1 to 300 word characters or `|:=+/.-`.
pub fn is_valid_cursor(cursor: &str) -> bool {
    !cursor.is_empty()
        && cursor.chars().count() <= MAX_CURSOR_LENGTH
        && cursor
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || "|:=+/.-".contains(c))
}

/// The cursor of the page after a list's, or `None` after its last page.
pub fn next_cursor(has_next_page: bool, last_edge_cursor: Option<&str>) -> Option<&str> {
    if !has_next_page {
        return None;
    }
    last_edge_cursor.filter(|cursor| is_valid_cursor(cursor))
}

/// Clip and video pages name their channel, but are not its pages:
/// `CONTENT_PAGE_PATTERN`, case-insensitive.
pub fn is_content_page_url(url: &str) -> bool {
    let lower = url.to_lowercase();
    let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return false;
    };
    let mut segments = rest.split('/');
    let Some(host) = segments
        .next()
        .filter(|host| !host.is_empty() && !host.contains(['?', '#']))
    else {
        return false;
    };
    let _ = host;
    let Some(channel) = segments
        .next()
        .filter(|part| !part.is_empty() && !part.contains(['?', '#']))
    else {
        return false;
    };
    let _ = channel;
    let Some(kind) = segments.next() else {
        return false;
    };
    let kind = kind.split(['?', '#']).next().unwrap_or(kind);
    // The pattern needs `(?:[/?#]|$)` right after the kind word, which the
    // split above already enforces by ending the segment there.
    matches!(kind, "clip" | "v" | "video")
        && !rest.split('/').nth(2).is_some_and(|segment| {
            segment.len() > kind.len() && !segment[kind.len()..].starts_with(['?', '#'])
        })
}

/// Only addresses identify the platform here; an all-digit login gets an
/// `@` so it stays apart from user IDs. `login` and `login_is_id` come
/// from the caller's `parseTwitchChannelLogin` and `TWITCH_ID_PATTERN`.
pub fn parse_channel_url(url: &str, login: Option<&str>, login_is_id: bool) -> Option<String> {
    let lower = url.to_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || is_content_page_url(url)
    {
        return None;
    }
    login.map(|login| {
        if login_is_id {
            format!("@{login}")
        } else {
            login.to_string()
        }
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UserVariables {
    Id(String),
    Login(String),
}

/// Selects a user by ID, or by login for `@login` and logins with letters.
/// `id_matches_pattern` and `login` come from the caller's pattern and
/// login parser.
pub fn user_variables(
    id: &str,
    id_matches_pattern: bool,
    login: Option<&str>,
) -> Option<UserVariables> {
    if !id.starts_with('@') && id_matches_pattern {
        return Some(UserVariables::Id(id.to_string()));
    }
    login.map(|login| UserVariables::Login(login.to_string()))
}

pub fn user_query(fields: &str, declarations: &str) -> String {
    format!("query($id: ID, $login: String{declarations}) {{ user(id: $id, login: $login) {{ {CHANNEL_FIELDS} {fields} }} }}")
}

/// The fields of a channel tab list. A later page leaves out the live
/// stream the first one has but still learns its recording.
/// `stream_fields` is the imported `STREAM_FIELDS`.
pub fn tab_fields(
    tab: &str,
    cursor: Option<&str>,
    stream_fields: &str,
    video_detail_fields: &str,
) -> String {
    if tab == "clips" {
        format!(
            "clips(first: {CHANNEL_PAGE_SIZE}, after: $cursor, criteria: {{ period: ALL_TIME, sort: VIEWS_DESC }}) {{ {PAGE_FIELDS} {{ {CLIP_FIELDS} }} }} }}"
        )
    } else {
        let stream = if cursor.is_none() {
            stream_fields
        } else {
            "stream { archiveVideo { id } }"
        };
        format!(
            "{stream} videos(first: {CHANNEL_PAGE_SIZE}, after: $cursor, sort: TIME) {{ {PAGE_FIELDS} {{ {} }} }} }}",
            video_fields(video_detail_fields)
        )
    }
}

/// A search runs only for a non-blank query within the length cap and a
/// valid continuation cursor.
pub fn is_searchable(query: &str, continuation: Option<&str>) -> bool {
    !query.trim().is_empty()
        && query.encode_utf16().count() <= MAX_SEARCH_QUERY_LENGTH
        && continuation.is_none_or(is_valid_cursor)
}

/// Search index, section, and fields per type; anything else is videos.
pub fn search_target(
    search_type: &str,
    video_detail_fields: &str,
) -> (&'static str, &'static str, String) {
    match search_type {
        "channels" => ("CHANNEL", "channels", CHANNEL_FIELDS.to_string()),
        "categories" => ("GAME", "games", CATEGORY_FIELDS.to_string()),
        _ => (
            "VOD",
            "videos",
            format!(
                "{} owner {{ id login displayName profileImageURL(width: 70) }}",
                video_fields(video_detail_fields)
            ),
        ),
    }
}

/// The search cursor keeps coming at the end, so a short page is the last.
pub fn search_continuation(cursor: Option<&str>, item_count: usize) -> Option<&str> {
    cursor.filter(|_| item_count >= PAGE_SIZE)
}

pub fn category_url(slug: &str) -> String {
    format!("https://www.twitch.tv/directory/category/{slug}")
}

/// A category's display name, falling back to its slug.
pub fn category_name(display_name: Option<&str>, slug: &str) -> String {
    display_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(slug)
        .to_string()
}

/// Counts are kept only when finite (and non-negative where the original
/// checks that too).
pub fn kept_count(count: Option<f64>, require_non_negative: bool) -> Option<f64> {
    count.filter(|count| count.is_finite() && (!require_non_negative || *count >= 0.0))
}

/// Trimmed text, kept only when something remains.
pub fn kept_text(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// A category page's tags: trimmed localized names, empties dropped.
pub fn category_tags(tags: &[Option<&str>]) -> Vec<String> {
    tags.iter().filter_map(|tag| kept_text(*tag)).collect()
}

/// Tag suggestions run only for a non-blank query within the tag length.
pub fn tag_query(query: &str) -> Option<&str> {
    let query = query.trim();
    (!query.is_empty() && query.encode_utf16().count() <= MAX_TAG_LENGTH).then_some(query)
}

pub const SEARCH_TYPES: &[&str] = &["videos", "channels", "categories"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_fall_back_to_tab_defaults() {
        assert_eq!(twitch_sort(STREAM_FILTERS, Some("started")), "RECENT");
        assert_eq!(twitch_sort(STREAM_FILTERS, Some("views")), "VIEWER_COUNT");
        assert_eq!(twitch_sort(STREAM_FILTERS, None), "VIEWER_COUNT");
        let clips = category_tab_options("clips").unwrap();
        assert_eq!(twitch_sort(clips, Some("top_day")), "LAST_DAY");
        assert_eq!(twitch_sort(clips, None), "LAST_WEEK");
        assert!(category_tab_options("about").is_none());
    }

    #[test]
    fn languages_are_filtered_and_renamed() {
        assert_eq!(
            twitch_languages(&["en", "yue", "ase", "xx", "ja"]),
            ["EN", "ZH_HK", "ASL", "JA"]
        );
        let (_, types, languages) =
            category_video_variables(Some("published"), Some("highlight"), &["yue", "en"]);
        assert_eq!(types, Some(vec!["HIGHLIGHT".to_string()]));
        assert_eq!(languages, Some(vec!["zh-hk".to_string(), "en".to_string()]));
        let (_, types, languages) = category_video_variables(None, Some("clip"), &[]);
        assert_eq!(types, None);
        assert_eq!(languages, None);
    }

    #[test]
    fn stream_options_drop_unknown_tags() {
        let options = stream_options(
            Some("relevance"),
            &["ko", "zz"],
            &["  speedrun ", "", "x".repeat(26).as_str()],
        );
        assert_eq!(options.sort, "RELEVANCE");
        assert_eq!(options.broadcaster_languages, ["KO"]);
        assert_eq!(options.freeform_tags, ["speedrun"]);
    }

    #[test]
    fn cursors_must_match_the_pattern() {
        assert!(is_valid_cursor("abc|:=+/.-_123"));
        assert!(!is_valid_cursor(""));
        assert!(!is_valid_cursor("has space"));
        assert!(!is_valid_cursor(&"a".repeat(301)));
        assert_eq!(next_cursor(true, Some("abc")), Some("abc"));
        assert_eq!(next_cursor(false, Some("abc")), None);
        assert_eq!(next_cursor(true, Some("bad cursor")), None);
        assert_eq!(search_continuation(Some("c"), PAGE_SIZE), Some("c"));
        assert_eq!(search_continuation(Some("c"), PAGE_SIZE - 1), None);
    }

    #[test]
    fn content_pages_are_not_channel_pages() {
        assert!(is_content_page_url(
            "https://www.twitch.tv/someone/clip/abc"
        ));
        assert!(is_content_page_url("https://www.twitch.tv/someone/video/1"));
        assert!(is_content_page_url("http://twitch.tv/someone/v"));
        assert!(!is_content_page_url("https://www.twitch.tv/someone"));
        assert!(!is_content_page_url("https://www.twitch.tv/someone/videos"));
        assert_eq!(
            parse_channel_url("https://www.twitch.tv/12345", Some("12345"), true),
            Some("@12345".to_string())
        );
        assert_eq!(
            parse_channel_url(
                "https://www.twitch.tv/someone/clip/x",
                Some("someone"),
                false
            ),
            None
        );
        assert_eq!(parse_channel_url("someone", Some("someone"), false), None);
    }

    #[test]
    fn user_selection_prefers_ids() {
        assert_eq!(
            user_variables("12345", true, Some("12345")),
            Some(UserVariables::Id("12345".to_string()))
        );
        assert_eq!(
            user_variables("@12345", true, Some("12345")),
            Some(UserVariables::Login("12345".to_string()))
        );
        assert_eq!(user_variables("nope", false, None), None);
    }

    #[test]
    fn search_and_tag_queries_are_capped() {
        assert!(is_searchable("zelda", None));
        assert!(!is_searchable("   ", None));
        assert!(!is_searchable(&"a".repeat(201), None));
        assert!(!is_searchable("zelda", Some("bad cursor")));
        assert_eq!(tag_query("  speedrun "), Some("speedrun"));
        assert_eq!(tag_query(""), None);
        assert_eq!(tag_query(&"a".repeat(26)), None);
    }

    #[test]
    fn category_text_and_counts_are_kept_selectively() {
        assert_eq!(category_name(Some("  Chess "), "chess"), "Chess");
        assert_eq!(category_name(Some(" "), "chess"), "chess");
        assert_eq!(kept_count(Some(12.0), true), Some(12.0));
        assert_eq!(kept_count(Some(-1.0), true), None);
        assert_eq!(kept_count(Some(-1.0), false), Some(-1.0));
        assert_eq!(kept_count(Some(f64::NAN), false), None);
        assert_eq!(
            category_tags(&[Some(" English "), None, Some(" ")]),
            ["English"]
        );
        assert_eq!(
            category_url("chess"),
            "https://www.twitch.tv/directory/category/chess"
        );
    }
}
