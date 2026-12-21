//! Port of `src/renderer/helpers/timestampNotes.js`. The unit tests below
//! mirror `tests/unit/timestamp-notes.test.mjs`.
//!
//! Storage, the local search of `localSearch.js`, the per-site timestamp
//! link format of `share.js`, UUIDs and the clock stay with the caller:
//! grouping takes a matcher for a query against field texts, the Markdown
//! formatters take the link appender, and creating a note takes its ID and
//! time. Title ordering is a plain lowercase comparison where the JS uses
//! `localeCompare`.

/// Longest note text, which the note prompt also enforces.
pub const TIMESTAMP_NOTE_MAX_LENGTH: usize = 5000;

#[derive(Clone, Debug, PartialEq)]
pub struct TimestampNote {
    pub id: String,
    pub video_id: String,
    /// The media URL of a video of another platform, empty for YouTube.
    pub external_url: String,
    pub title: String,
    pub channel_name: String,
    /// The thumbnail of a video of another platform, empty for YouTube.
    pub thumbnail: String,
    /// The video time of the note.
    pub seconds: f64,
    pub text: String,
    pub created_at: f64,
    pub updated_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimestampNoteGroup {
    pub key: String,
    pub video_id: String,
    pub external_url: String,
    pub title: String,
    pub channel_name: String,
    pub thumbnail: String,
    /// Ordered by their time in the video.
    pub notes: Vec<TimestampNote>,
    /// When a note of the video was last added or edited.
    pub updated_at: f64,
    /// When the first note of the video was added.
    pub first_created_at: f64,
    /// When the latest note of the video was added.
    pub last_created_at: f64,
}

/// A synced entry as the caller read it: a field the JSON lacks or
/// mistypes is `None`, as the JS type checks observe. Extra fields a
/// newer app version wrote are the caller's to keep; they are not carried
/// here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawTimestampNote {
    pub id: Option<String>,
    pub video_id: Option<String>,
    pub external_url: Option<String>,
    pub title: Option<String>,
    pub channel_name: Option<String>,
    pub thumbnail: Option<String>,
    pub seconds: Option<f64>,
    pub text: Option<String>,
    pub created_at: Option<f64>,
    pub updated_at: Option<f64>,
}

fn is_time(value: Option<f64>) -> bool {
    value.is_some_and(|value| value.is_finite() && value >= 0.0)
}

/// Drops entries that aren't notes, such as ones a newer app version or a
/// damaged backup synced, so the Notes page can trust every field. `None`
/// is a synced value that is not a list.
pub fn normalize_timestamp_notes(value: Option<Vec<RawTimestampNote>>) -> Vec<TimestampNote> {
    let Some(value) = value else {
        return Vec::new();
    };
    let mut ids: Vec<String> = Vec::new();
    value
        .into_iter()
        .filter_map(|note| {
            let id = note.id.filter(|id| !id.is_empty() && !ids.contains(id))?;
            let video_id = note.video_id?;
            let text = note.text?;
            if !is_time(note.seconds) || !is_time(note.created_at) || !is_time(note.updated_at) {
                return None;
            }
            ids.push(id.clone());
            Some(TimestampNote {
                id,
                video_id,
                external_url: note.external_url.unwrap_or_default(),
                title: note.title.unwrap_or_default(),
                channel_name: note.channel_name.unwrap_or_default(),
                thumbnail: note.thumbnail.unwrap_or_default(),
                seconds: note.seconds.unwrap(),
                text,
                created_at: note.created_at.unwrap(),
                updated_at: note.updated_at.unwrap(),
            })
        })
        .collect()
}

/// The video a note is taken on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimestampNoteVideo {
    pub video_id: String,
    pub external_url: Option<String>,
    pub title: Option<String>,
    pub channel_name: Option<String>,
    pub thumbnail: Option<String>,
}

/// Creates a note with the caller's UUID and clock (`Date.now()`).
pub fn create_timestamp_note(
    id: String,
    video: &TimestampNoteVideo,
    seconds: f64,
    text: &str,
    now: f64,
) -> TimestampNote {
    let external_url = video.external_url.clone().unwrap_or_default();
    let thumbnail = video.thumbnail.clone().unwrap_or_default();
    TimestampNote {
        id,
        video_id: video.video_id.clone(),
        title: video.title.clone().unwrap_or_default(),
        channel_name: video.channel_name.clone().unwrap_or_default(),
        // YouTube thumbnails follow the backend and thumbnail settings when
        // shown, and blob and data URLs of local files don't last.
        thumbnail: if !external_url.is_empty() && has_http_scheme(&thumbnail) {
            thumbnail
        } else {
            String::new()
        },
        external_url,
        seconds: seconds.floor().max(0.0),
        text: text.trim().to_string(),
        created_at: now,
        updated_at: now,
    }
}

/// `/^https?:\/\//i`
fn has_http_scheme(value: &str) -> bool {
    let lower = value.to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// The video and moment a marker or note names.
#[derive(Clone, Debug, PartialEq)]
pub struct TimestampMarker {
    pub video_id: String,
    pub external_url: String,
    pub seconds: f64,
}

impl From<&TimestampNote> for TimestampMarker {
    fn from(note: &TimestampNote) -> Self {
        TimestampMarker {
            video_id: note.video_id.clone(),
            external_url: note.external_url.clone(),
            seconds: note.seconds,
        }
    }
}

/// A marker or note of the same video close to a new marker's moment,
/// which a repeated press would otherwise duplicate.
pub fn find_nearby_timestamp_note<'a>(
    notes: &'a [TimestampNote],
    marker: &TimestampMarker,
    tolerance_seconds: f64,
) -> Option<&'a TimestampNote> {
    let key = group_key(&marker.video_id, &marker.external_url);
    notes.iter().find(|note| {
        group_key(&note.video_id, &note.external_url) == key
            && (note.seconds - marker.seconds).abs() <= tolerance_seconds
    })
}

/// Notes of the same video share a group, also across platforms that reuse IDs.
pub fn get_timestamp_note_group_key(note: &TimestampNote) -> String {
    group_key(&note.video_id, &note.external_url)
}

fn group_key(video_id: &str, external_url: &str) -> String {
    if external_url.is_empty() {
        format!("youtube:{video_id}")
    } else {
        format!("external:{external_url}")
    }
}

/// The link to the moment of a note, which other apps open too.
/// `append_timestamp` is `share.js`'s, which names the moment the way
/// the video's site does.
pub fn get_timestamp_note_url(
    note: &TimestampNote,
    append_timestamp: &impl Fn(&str, f64) -> String,
) -> String {
    let url = if note.external_url.is_empty() {
        format!("https://youtu.be/{}", note.video_id)
    } else {
        note.external_url.clone()
    };
    append_timestamp(&url, note.seconds)
}

/// The route that opens the video of a note at its moment.
#[derive(Clone, Debug, PartialEq)]
pub struct TimestampNoteRoute {
    pub path: String,
    /// The query parameters, in order.
    pub query: Vec<(String, String)>,
}

pub fn get_timestamp_note_route(note: &TimestampNote) -> TimestampNoteRoute {
    let timestamp = format_seconds(note.seconds);
    if note.external_url.is_empty() {
        TimestampNoteRoute {
            path: format!("/watch/{}", note.video_id),
            query: vec![("timestamp".to_string(), timestamp)],
        }
    } else {
        TimestampNoteRoute {
            path: "/external-media".to_string(),
            query: vec![
                ("url".to_string(), note.external_url.clone()),
                ("timestamp".to_string(), timestamp),
            ],
        }
    }
}

/// JS `String(seconds)` for the whole seconds notes hold.
fn format_seconds(seconds: f64) -> String {
    if seconds.fract() == 0.0 && seconds.abs() < 1e21 {
        format!("{}", seconds as i64)
    } else {
        format!("{seconds}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimestampNoteType {
    #[default]
    All,
    Notes,
    Markers,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimestampNoteSort {
    /// By when the notes of a video were added, latest first.
    #[default]
    Newest,
    Oldest,
    Title,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupTimestampNotesOptions {
    pub query: String,
    pub note_type: TimestampNoteType,
    pub sort: TimestampNoteSort,
    /// Orders titles; only the caller's matcher reads it here.
    pub locale: Option<String>,
}

/// Groups notes by video, keeping only notes of the given type whose video
/// title and channel, or whose text, match the query. Markers are notes
/// without text. `matches` is the local search: whether the query matches
/// any of the field texts, called only for a non-empty query.
pub fn group_timestamp_notes(
    notes: &[TimestampNote],
    options: &GroupTimestampNotesOptions,
    matches: &impl Fn(&str, &[&str]) -> bool,
) -> Vec<TimestampNoteGroup> {
    let mut groups: Vec<TimestampNoteGroup> = Vec::new();
    // When the notes that gave a group its title, channel and thumbnail were taken.
    let mut metadata_taken_at: Vec<[f64; 3]> = Vec::new();
    for note in notes {
        if (options.note_type == TimestampNoteType::Notes && note.text.is_empty())
            || (options.note_type == TimestampNoteType::Markers && !note.text.is_empty())
        {
            continue;
        }
        let key = group_key(&note.video_id, &note.external_url);
        let at = match groups.iter().position(|group| group.key == key) {
            Some(at) => at,
            None => {
                groups.push(TimestampNoteGroup {
                    key,
                    video_id: note.video_id.clone(),
                    external_url: note.external_url.clone(),
                    title: String::new(),
                    channel_name: String::new(),
                    thumbnail: String::new(),
                    notes: Vec::new(),
                    updated_at: 0.0,
                    first_created_at: f64::INFINITY,
                    last_created_at: 0.0,
                });
                metadata_taken_at.push([-1.0; 3]);
                groups.len() - 1
            }
        };
        // The note taken last with a title has the video's current one, also
        // when a newer marker lacks it. Editing a note keeps the title it
        // was taken with.
        let fields = [&note.title, &note.channel_name, &note.thumbnail];
        for (slot, value) in fields.iter().enumerate() {
            if !value.is_empty() && note.created_at >= metadata_taken_at[at][slot] {
                match slot {
                    0 => groups[at].title = (*value).clone(),
                    1 => groups[at].channel_name = (*value).clone(),
                    _ => groups[at].thumbnail = (*value).clone(),
                }
                metadata_taken_at[at][slot] = note.created_at;
            }
        }
        let group = &mut groups[at];
        group.updated_at = group.updated_at.max(note.updated_at);
        group.first_created_at = group.first_created_at.min(note.created_at);
        group.last_created_at = group.last_created_at.max(note.created_at);
        group.notes.push(note.clone());
    }

    let mut result = Vec::new();
    for mut group in groups {
        if !options.query.is_empty()
            && !matches(&options.query, &[&group.title, &group.channel_name])
        {
            group
                .notes
                .retain(|note| matches(&options.query, &[&note.text]));
            if group.notes.is_empty() {
                continue;
            }
        }
        group.notes.sort_by(|a, b| {
            a.seconds
                .partial_cmp(&b.seconds)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.created_at
                        .partial_cmp(&b.created_at)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        result.push(group);
    }
    // JS sorts are stable, and so is `sort_by`.
    match options.sort {
        TimestampNoteSort::Title => result.sort_by(|a, b| {
            let title_of = |group: &TimestampNoteGroup| {
                if group.title.is_empty() {
                    group.video_id.to_lowercase()
                } else {
                    group.title.to_lowercase()
                }
            };
            title_of(a)
                .cmp(&title_of(b))
                .then_with(|| b.last_created_at.partial_cmp(&a.last_created_at).unwrap())
        }),
        TimestampNoteSort::Oldest => {
            result.sort_by(|a, b| a.first_created_at.partial_cmp(&b.first_created_at).unwrap())
        }
        TimestampNoteSort::Newest => {
            result.sort_by(|a, b| b.last_created_at.partial_cmp(&a.last_created_at).unwrap())
        }
    }
    result
}

/// A Markdown list item that links to a moment of a video, followed by the
/// note. Lines after the first are indented to stay in the list item.
/// `timestamp` is the displayed time, such as `1:02:03`.
pub fn format_timestamp_note(url: &str, timestamp: &str, note: &str) -> String {
    // Parentheses and spaces would end the link target.
    let target = escape_link_target(url);
    let text = note.trim().replace("\r\n", "\n").replace('\n', "\n  ");
    if text.is_empty() {
        format!("- [{timestamp}]({target})")
    } else {
        format!("- [{timestamp}]({target}) {text}")
    }
}

/// Percent-encodes what would end a Markdown link target or escape its
/// end, such as parentheses, backslashes and line breaks.
fn escape_link_target(url: &str) -> String {
    let mut out = String::new();
    for character in url.chars() {
        match character {
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            // `encodeURIComponent` of the rest the JS regex matches:
            // whitespace, angle brackets and backslash.
            character if character.is_whitespace() || matches!(character, '<' | '>' | '\\') => {
                let mut buffer = [0u8; 4];
                for byte in character.encode_utf8(&mut buffer).bytes() {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
            character => out.push(character),
        }
    }
    out
}

/// The notes of one video as Markdown list items.
pub fn format_timestamp_note_list(
    notes: &[TimestampNote],
    format_time: &impl Fn(f64) -> String,
    append_timestamp: &impl Fn(&str, f64) -> String,
) -> String {
    notes
        .iter()
        .map(|note| {
            format_timestamp_note(
                &get_timestamp_note_url(note, append_timestamp),
                &format_time(note.seconds),
                &note.text,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Notes of several videos as Markdown, with a heading that links to each video.
pub fn format_timestamp_note_groups(
    groups: &[TimestampNoteGroup],
    format_time: &impl Fn(f64) -> String,
    append_timestamp: &impl Fn(&str, f64) -> String,
) -> String {
    groups
        .iter()
        .map(|group| {
            let url = if group.external_url.is_empty() {
                format!("https://youtu.be/{}", group.video_id)
            } else {
                group.external_url.clone()
            };
            // Brackets would end the link text, and a backslash would escape the last one.
            let title = if group.title.is_empty() {
                group.video_id.clone()
            } else {
                group.title.clone()
            };
            let mut escaped = String::new();
            for character in title.chars() {
                if matches!(character, '[' | ']' | '\\') {
                    escaped.push('\\');
                }
                escaped.push(character);
            }
            let title = collapse_whitespace(&escaped);
            format!(
                "## [{}]({})\n\n{}\n",
                title,
                escape_link_target(&url),
                format_timestamp_note_list(&group.notes, format_time, append_timestamp)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `/\s+/g` replaced with one space.
fn collapse_whitespace(value: &str) -> String {
    let mut out = String::new();
    let mut in_space = false;
    for character in value.chars() {
        if character.is_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(character);
            in_space = false;
        }
    }
    out
}

/// The name of the Obsidian note collecting the notes of a video, which
/// the video's ID keeps apart from videos with the same title. It takes
/// the title of the video's first note, so later exports append to the
/// same note after the video is renamed. Obsidian rejects some characters
/// in note names, and names starting with a dot are hidden. `notes` is
/// all saved notes.
pub fn get_obsidian_note_name(
    video_id: &str,
    external_url: &str,
    notes: &[TimestampNote],
) -> String {
    let key = group_key(video_id, external_url);
    let mut first: Option<&TimestampNote> = None;
    for note in notes {
        if !note.title.is_empty()
            && group_key(&note.video_id, &note.external_url) == key
            && first.is_none_or(|first| note.created_at < first.created_at)
        {
            first = Some(note);
        }
    }
    let id = if external_url.is_empty() {
        video_id.to_string()
    } else {
        hash_text(external_url)
    };
    let cleaned: String = first
        .map(|note| note.title.as_str())
        .unwrap_or("")
        .chars()
        .map(|character| {
            if matches!(
                character,
                '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' | '^' | '[' | ']'
            ) {
                ' '
            } else {
                character
            }
        })
        .collect();
    // The JS cuts at 200 UTF-16 code units; here at 200 characters.
    let name: String = collapse_whitespace(&cleaned)
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(200)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        id
    } else {
        format!("{name} ({id})")
    }
}

/// A short stable ID for a text, such as a URL that is too long for a name
/// (32-bit FNV-1a over UTF-16 code units, as the JS reads them).
fn hash_text(text: &str) -> String {
    let mut hash: u32 = 0x811C_9DC5;
    for unit in text.encode_utf16() {
        hash = (hash ^ unit as u32).wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn format_time(seconds: f64) -> String {
        format!(
            "{}:{:02}",
            (seconds / 60.0).floor() as i64,
            seconds as i64 % 60
        )
    }

    /// The local search, reduced to the case-insensitive substring match
    /// these cases use.
    fn matches(query: &str, fields: &[&str]) -> bool {
        let query = query.to_lowercase();
        fields
            .iter()
            .any(|field| field.to_lowercase().contains(&query))
    }

    /// `share.js`'s `appendTimestamp` for the generic `t` parameter:
    /// replaces the time the URL already has, keeping the fragment last.
    fn append_timestamp(url: &str, timestamp: f64) -> String {
        let (base, fragment) = match url.split_once('#') {
            Some((base, fragment)) => (base, Some(fragment)),
            None => (url, None),
        };
        let (path, query) = match base.split_once('?') {
            Some((path, query)) => (path, query),
            None => (base, ""),
        };
        let mut parts: Vec<String> = query
            .split('&')
            .filter(|part| !part.is_empty() && *part != "t" && !part.starts_with("t="))
            .map(str::to_string)
            .collect();
        parts.push(format!("t={}", format_seconds(timestamp)));
        match fragment {
            Some(fragment) => format!("{path}?{}#{fragment}", parts.join("&")),
            None => format!("{path}?{}", parts.join("&")),
        }
    }

    fn video(video_id: &str, title: &str) -> TimestampNoteVideo {
        TimestampNoteVideo {
            video_id: video_id.to_string(),
            title: (!title.is_empty()).then(|| title.to_string()),
            ..TimestampNoteVideo::default()
        }
    }

    // Each created note gets its own ID, as `crypto.randomUUID` would.
    fn create(video: &TimestampNoteVideo, seconds: f64, text: &str, now: f64) -> TimestampNote {
        thread_local! {
            static NEXT: Cell<u64> = const { Cell::new(0) };
        }
        let id = NEXT.with(|next| {
            next.set(next.get() + 1);
            format!("note-{}", next.get())
        });
        create_timestamp_note(id, video, seconds, text, now)
    }

    fn raw(note: &TimestampNote) -> RawTimestampNote {
        RawTimestampNote {
            id: Some(note.id.clone()),
            video_id: Some(note.video_id.clone()),
            external_url: Some(note.external_url.clone()),
            title: Some(note.title.clone()),
            channel_name: Some(note.channel_name.clone()),
            thumbnail: Some(note.thumbnail.clone()),
            seconds: Some(note.seconds),
            text: Some(note.text.clone()),
            created_at: Some(note.created_at),
            updated_at: Some(note.updated_at),
        }
    }

    #[test]
    fn drops_synced_entries_that_are_not_notes() {
        let valid = create(
            &TimestampNoteVideo {
                channel_name: None,
                ..video("abc", "Video")
            },
            61.8,
            " text ",
            5.0,
        );
        assert_eq!(valid.seconds, 61.0);
        assert_eq!(valid.text, "text");
        let notes = normalize_timestamp_notes(Some(vec![
            raw(&valid),
            raw(&valid),
            RawTimestampNote::default(),
            RawTimestampNote {
                id: Some("x".to_string()),
                video_id: Some("abc".to_string()),
                text: None, // the JS entry's text is a number
                seconds: Some(1.0),
                created_at: Some(1.0),
                updated_at: Some(1.0),
                ..RawTimestampNote::default()
            },
        ]));
        assert_eq!(notes, vec![valid]);
        assert_eq!(normalize_timestamp_notes(None), Vec::new());
    }

    #[test]
    fn keeps_the_thumbnails_of_other_platforms_only_when_they_can_be_loaded_later() {
        let youtube = TimestampNoteVideo {
            thumbnail: Some("https://i.ytimg.com/x.jpg".to_string()),
            ..video("abc", "")
        };
        assert_eq!(create(&youtube, 1.0, "", 0.0).thumbnail, "");
        let external = TimestampNoteVideo {
            external_url: Some("https://example.com/v".to_string()),
            ..video("x", "")
        };
        let with_thumbnail = TimestampNoteVideo {
            thumbnail: Some("https://example.com/t.jpg".to_string()),
            ..external.clone()
        };
        assert_eq!(
            create(&with_thumbnail, 1.0, "", 0.0).thumbnail,
            "https://example.com/t.jpg"
        );
        let blob = TimestampNoteVideo {
            thumbnail: Some("blob:file".to_string()),
            ..external
        };
        assert_eq!(create(&blob, 1.0, "", 0.0).thumbnail, "");
    }

    #[test]
    fn groups_notes_by_video_ordered_by_time_and_searches_titles_channels_and_text() {
        let youtube = TimestampNoteVideo {
            channel_name: Some("Chef".to_string()),
            ..video("abc", "Cooking")
        };
        let external = TimestampNoteVideo {
            external_url: Some("https://example.com/v".to_string()),
            ..video("abc", "Hiking")
        };
        let notes = vec![
            create(&youtube, 90.0, "salt", 1.0),
            create(&external, 5.0, "trail start", 2.0),
            create(&youtube, 10.0, "pan", 3.0),
        ];
        let groups =
            group_timestamp_notes(&notes, &GroupTimestampNotesOptions::default(), &matches);
        assert_eq!(
            groups
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Cooking", "Hiking"],
            "The same ID on another platform is another video"
        );
        assert_eq!(
            groups[0]
                .notes
                .iter()
                .map(|note| note.text.as_str())
                .collect::<Vec<_>>(),
            vec!["pan", "salt"]
        );

        let by_query = |query: &str| GroupTimestampNotesOptions {
            query: query.to_string(),
            ..GroupTimestampNotesOptions::default()
        };
        // A matching video shows all its notes.
        assert_eq!(
            group_timestamp_notes(&notes, &by_query("chef"), &matches)[0]
                .notes
                .len(),
            2
        );
        assert_eq!(
            group_timestamp_notes(&notes, &by_query("SALT"), &matches)
                .iter()
                .map(|group| group
                    .notes
                    .iter()
                    .map(|note| note.text.as_str())
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            vec![vec!["salt"]]
        );
        assert!(group_timestamp_notes(&notes, &by_query("nothing"), &matches).is_empty());
        for sort in [TimestampNoteSort::Oldest, TimestampNoteSort::Newest] {
            let options = GroupTimestampNotesOptions {
                sort,
                ..GroupTimestampNotesOptions::default()
            };
            assert_eq!(
                group_timestamp_notes(&notes, &options, &matches)
                    .iter()
                    .map(|group| group.title.as_str())
                    .collect::<Vec<_>>(),
                vec!["Cooking", "Hiking"]
            );
        }
        let newest = GroupTimestampNotesOptions {
            sort: TimestampNoteSort::Newest,
            ..GroupTimestampNotesOptions::default()
        };
        assert_eq!(
            group_timestamp_notes(&notes[..2], &newest, &matches)
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Hiking", "Cooking"]
        );
        let by_title = GroupTimestampNotesOptions {
            sort: TimestampNoteSort::Title,
            locale: Some("en".to_string()),
            ..GroupTimestampNotesOptions::default()
        };
        assert_eq!(
            group_timestamp_notes(&notes, &by_title, &matches)
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Cooking", "Hiking"]
        );

        // The newest note with a title names the video, whatever the order.
        let renamed = create(&video("abc", "Baking"), 20.0, "", 4.0);
        let untitled = create(&video("abc", ""), 30.0, "", 5.0);
        for order in [
            vec![notes[0].clone(), renamed.clone(), untitled.clone()],
            vec![untitled, renamed, notes[0].clone()],
        ] {
            let groups =
                group_timestamp_notes(&order, &GroupTimestampNotesOptions::default(), &matches);
            assert_eq!(
                groups
                    .iter()
                    .map(|group| (group.title.as_str(), group.channel_name.as_str()))
                    .collect::<Vec<_>>(),
                vec![("Baking", "Chef")]
            );
        }
    }

    #[test]
    fn tells_markers_apart_from_notes_and_keeps_repeated_markers_out() {
        let video = video("abc", "Podcast");
        let marker = create(&video, 300.0, "", 1.0);
        let note = create(&video, 20.0, "quote", 2.0);
        let of_type = |note_type| GroupTimestampNotesOptions {
            note_type,
            ..GroupTimestampNotesOptions::default()
        };
        assert_eq!(
            group_timestamp_notes(
                &[marker.clone(), note.clone()],
                &of_type(TimestampNoteType::Markers),
                &matches
            )[0]
            .notes,
            vec![marker.clone()]
        );
        assert_eq!(
            group_timestamp_notes(
                &[marker.clone(), note.clone()],
                &of_type(TimestampNoteType::Notes),
                &matches
            )[0]
            .notes,
            vec![note.clone()]
        );

        let nearby = create(&video, 302.0, "", 0.0);
        assert_eq!(
            find_nearby_timestamp_note(
                &[marker.clone(), note.clone()],
                &TimestampMarker::from(&nearby),
                2.0
            ),
            Some(&marker)
        );
        let farther = create(&video, 303.0, "", 0.0);
        assert_eq!(
            find_nearby_timestamp_note(
                &[marker.clone(), note],
                &TimestampMarker::from(&farther),
                2.0
            ),
            None
        );
        // Another platform reusing the ID is another video.
        let external = create(
            &TimestampNoteVideo {
                external_url: Some("https://example.com/v".to_string()),
                ..video.clone()
            },
            300.0,
            "",
            0.0,
        );
        assert_eq!(
            find_nearby_timestamp_note(&[marker], &TimestampMarker::from(&external), 2.0),
            None
        );
    }

    #[test]
    fn links_notes_to_their_moment_in_the_app_and_in_markdown() {
        let note = create(&video("abc", "A [b] (c)"), 75.0, "first\nsecond", 2.0);
        assert_eq!(
            get_timestamp_note_route(&note),
            TimestampNoteRoute {
                path: "/watch/abc".to_string(),
                query: vec![("timestamp".to_string(), "75".to_string())],
            }
        );
        let external = create(
            &TimestampNoteVideo {
                external_url: Some("https://example.com/v?id=1".to_string()),
                ..video("x", "")
            },
            3.0,
            "",
            1.0,
        );
        assert_eq!(
            get_timestamp_note_route(&external),
            TimestampNoteRoute {
                path: "/external-media".to_string(),
                query: vec![
                    ("url".to_string(), "https://example.com/v?id=1".to_string()),
                    ("timestamp".to_string(), "3".to_string()),
                ],
            }
        );

        let groups = group_timestamp_notes(
            &[note, external],
            &GroupTimestampNotesOptions::default(),
            &matches,
        );
        assert_eq!(
            format_timestamp_note_groups(&groups, &format_time, &append_timestamp),
            "## [A \\[b\\] (c)](https://youtu.be/abc)\n\n- [1:15](https://youtu.be/abc?t=75) first\n  second\n\n## [x](https://example.com/v?id=1)\n\n- [0:03](https://example.com/v?id=1&t=3)\n"
        );
        // The link names only the note's moment.
        let timed = create(
            &TimestampNoteVideo {
                external_url: Some("https://example.com/v?t=15&id=2#x".to_string()),
                ..video("z", "")
            },
            42.0,
            "",
            1.0,
        );
        let groups =
            group_timestamp_notes(&[timed], &GroupTimestampNotesOptions::default(), &matches);
        assert!(
            format_timestamp_note_groups(&groups, &format_time, &append_timestamp)
                .contains("(https://example.com/v?id=2&t=42#x)")
        );

        // Nothing in a title or URL can end its link early.
        let crafted = create(
            &TimestampNoteVideo {
                external_url: Some("https://example.com/a\\b)\n# c".to_string()),
                ..video("y", "end\\")
            },
            1.0,
            "",
            1.0,
        );
        let groups =
            group_timestamp_notes(&[crafted], &GroupTimestampNotesOptions::default(), &matches);
        assert_eq!(
            format_timestamp_note_groups(&groups, &format_time, &append_timestamp),
            "## [end\\\\](https://example.com/a%5Cb%29%0A#%20c)\n\n- [0:01](https://example.com/a%5Cb%29%0A?t=1#%20c)\n"
        );
    }

    #[test]
    fn names_exported_notes_after_the_video_apart_from_other_videos_with_the_same_title() {
        let first = create(&video("abc", "A: b/c"), 1.0, "", 1.0);
        let renamed = create(&video("abc", "New title"), 2.0, "", 2.0);
        let other = create(&video("def", "Older"), 1.0, "", 0.0);
        // Renaming the video keeps the note it exports to.
        assert_eq!(
            get_obsidian_note_name(
                &renamed.video_id,
                &renamed.external_url,
                &[renamed.clone(), other, first.clone()]
            ),
            "A b c (abc)"
        );
        // A name starting with a dot would hide the file.
        assert_eq!(
            get_obsidian_note_name(
                &first.video_id,
                &first.external_url,
                &[create(&video("abc", "..."), 1.0, "", 1.0)]
            ),
            "abc"
        );
        let external = create(
            &TimestampNoteVideo {
                external_url: Some("https://example.com/1".to_string()),
                ..video("https://example.com/1", "A")
            },
            1.0,
            "",
            1.0,
        );
        let same_title = TimestampNote {
            external_url: "https://example.com/2".to_string(),
            ..external.clone()
        };
        let name = get_obsidian_note_name(
            &external.video_id,
            &external.external_url,
            &[external.clone(), same_title.clone()],
        );
        assert!(
            name.len() == 12
                && name.starts_with("A (")
                && name.ends_with(')')
                && name[3..11].chars().all(|c| c.is_ascii_hexdigit()),
            "{name}"
        );
        assert_ne!(
            name,
            get_obsidian_note_name(
                &same_title.video_id,
                &same_title.external_url,
                &[external.clone(), same_title.clone()]
            )
        );
    }
}
