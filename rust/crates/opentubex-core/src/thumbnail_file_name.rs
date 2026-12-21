//! Thumbnail file names, ported from
//! `src/renderer/helpers/thumbnailFileName.js`. The unit tests mirror the
//! file-name cases in `tests/unit/thumbnail-saving.test.mjs` (its fixture
//! `tests/unit/fixtures/thumbnail-file-names.json`); the saving and record
//! tests there belong to other modules.
//!
//! JavaScript's `Date` becomes the broken-down [`ThumbnailDate`] the
//! pattern reads, `t` stays a closure translating the error keys, and the
//! thrown `Error` becomes the `Err` string.

pub const DEFAULT_THUMBNAIL_FILENAME_PATTERN: &str = "%c - %v [%i]";

/// File systems allow 255 bytes per name; this leaves room for a duplicate
/// suffix and the extension.
const MAX_FILENAME_STEM_BYTES: usize = 200;

/// The local date and time a thumbnail's file name shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbnailDate {
    pub year: i64,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The video a thumbnail belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailVideo<'a> {
    pub date: ThumbnailDate,
    pub video_id: &'a str,
    pub title: Option<&'a str>,
    pub channel_name: Option<&'a str>,
}

// Characters that no common file system allows, replaced with their
// full-width forms.
fn forbidden_replacement(character: char) -> Option<char> {
    Some(match character {
        '<' => '＜',
        '>' => '＞',
        ':' => '：',
        '"' => '＂',
        '/' => '／',
        '\\' => '＼',
        '|' => '｜',
        '?' => '？',
        '*' => '＊',
        _ => return None,
    })
}

fn sanitize_filename_value(value: Option<&str>) -> String {
    let replaced: String = value
        .unwrap_or("")
        .chars()
        .filter(|character| !matches!(character, '\u{0}'..='\u{1f}' | '\u{7f}'))
        .map(|character| forbidden_replacement(character).unwrap_or(character))
        .collect();
    // JavaScript's trim also removes U+FEFF, which Rust does not count as
    // whitespace.
    replaced
        .trim_matches(|character: char| character.is_whitespace() || character == '\u{feff}')
        .to_string()
}

fn truncate_filename_stem(stem: &str, limit: usize) -> String {
    if stem.len() <= limit {
        return stem.to_string();
    }
    let mut truncated = String::new();
    for character in stem.chars() {
        if truncated.len() + character.len_utf8() > limit {
            break;
        }
        truncated.push(character);
    }
    truncated
}

/// The length of the Windows reserved device name the stem starts with
/// (`con`, `com1`, also before an extension such as `CON.jpg`), if any.
fn windows_reserved_name_len(stem: &str) -> Option<usize> {
    let lower: Vec<char> = stem
        .chars()
        .take(4)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let name_len = if lower.len() >= 3
        && matches!(
            lower[..3],
            ['c', 'o', 'n'] | ['p', 'r', 'n'] | ['a', 'u', 'x'] | ['n', 'u', 'l']
        ) {
        3
    } else if lower.len() == 4
        && matches!(lower[..3], ['c', 'o', 'm'] | ['l', 'p', 't'])
        && (lower[3].is_ascii_digit() || matches!(lower[3], '¹' | '²' | '³'))
    {
        4
    } else {
        return None;
    };
    let rest: String = stem.chars().skip(name_len).collect();
    let rest = rest.trim_start_matches(' ');
    (rest.is_empty() || rest.starts_with('.'))
        .then(|| stem.chars().take(name_len).map(char::len_utf8).sum())
}

/// Builds a thumbnail's file name, without its extension, from a pattern.
/// `t` translates the error messages.
pub fn parse_thumbnail_file_name(
    pattern: &str,
    video: &ThumbnailVideo,
    t: impl Fn(&str) -> String,
) -> Result<String, String> {
    let date = video.date;
    let keyword = |piece: &str| -> String {
        match piece {
            "%Y" => date.year.to_string(),
            "%M" => format!("{:02}", date.month),
            "%D" => format!("{:02}", date.day),
            "%H" => format!("{:02}", date.hour),
            "%N" => format!("{:02}", date.minute),
            "%S" => format!("{:02}", date.second),
            "%i" => video.video_id.to_string(),
            "%c" => sanitize_filename_value(video.channel_name),
            "%v" => sanitize_filename_value(video.title),
            _ => unreachable!(),
        }
    };
    // Split keeping the keywords, like pattern.split(/(%[YMDHNSicv])/):
    // walk the pattern once, cutting at every keyword.
    let mut pieces: Vec<&str> = Vec::new();
    let mut start = 0;
    let bytes = pattern.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b'%' && b"YMDHNSicv".contains(&bytes[index + 1]) {
            pieces.push(&pattern[start..index]);
            pieces.push(&pattern[index..index + 2]);
            index += 2;
            start = index;
        } else {
            index += 1;
        }
    }
    pieces.push(&pattern[start..]);

    if pieces.iter().enumerate().any(|(index, piece)| {
        index % 2 == 0 && piece.chars().any(|c| forbidden_replacement(c).is_some())
    }) {
        return Err(t(
            "Settings.Player Settings.Screenshot.Error.Forbidden Characters",
        ));
    }

    // Windows drops trailing dots and spaces.
    let trim = |stem: &str| stem.trim_end_matches(['.', ' ']).to_string();
    let joined: String = pieces
        .iter()
        .enumerate()
        .map(|(index, piece)| {
            if index % 2 == 1 {
                keyword(piece)
            } else {
                piece.to_string()
            }
        })
        .collect();
    let mut file_name = trim(&truncate_filename_stem(&joined, MAX_FILENAME_STEM_BYTES));
    // Checked on the final name, and with room for the underscore.
    if windows_reserved_name_len(&file_name).is_some() {
        file_name = trim(&truncate_filename_stem(
            &file_name,
            MAX_FILENAME_STEM_BYTES - 1,
        ));
        if let Some(name_len) = windows_reserved_name_len(&file_name) {
            file_name.insert(name_len, '_');
        }
    }
    if file_name.is_empty() {
        return Err(t(
            "Settings.Player Settings.Screenshot.Error.Empty File Name",
        ));
    }
    Ok(file_name)
}

/// The extension for each thumbnail image type.
pub const THUMBNAIL_IMAGE_EXTENSIONS: [(&str, &str); 5] = [
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
    ("image/png", "png"),
    ("image/avif", "avif"),
    ("image/gif", "gif"),
];

/// YouTube answers a missing thumbnail size with an image of this size:
/// `(width, height)`.
pub const MISSING_THUMBNAIL_SIZE: (u32, u32) = (120, 90);

/// The sizes of a video's thumbnail to try in order, largest first.
/// `base_url` is `https://i.ytimg.com` or the Invidious instance.
pub fn get_thumbnail_urls(base_url: &str, video_id: &str) -> Vec<String> {
    ["maxresdefault", "sddefault", "hqdefault", "mqdefault"]
        .iter()
        .map(|name| format!("{base_url}/vi/{video_id}/{name}.jpg"))
        .collect()
}

pub fn get_thumbnail_extension(mime_type: &str, url: &str) -> String {
    if let Some((_, extension)) = THUMBNAIL_IMAGE_EXTENSIONS
        .iter()
        .find(|(mime, _)| *mime == mime_type)
    {
        return extension.to_string();
    }
    // The URL's pathname: past scheme and authority, before ? or #.
    let path = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split_once('/')
        .map_or("", |(_, path)| path);
    let path = path.split(['?', '#']).next().unwrap_or("");
    match path.rsplit_once('.') {
        Some((_, extension))
            if (3..=4).contains(&extension.len())
                && extension.chars().all(|c| c.is_alphanumeric() || c == '_') =>
        {
            extension.to_string()
        }
        _ => "jpg".to_string(),
    }
}

/// The date a thumbnail's file name shows, in milliseconds: the upload date
/// when it is known, otherwise the time it was saved.
pub fn get_thumbnail_file_date(published: f64, now: f64) -> f64 {
    if published.is_finite() && published > 0.0 && published <= now {
        published
    } else {
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(
        pattern: &str,
        date: ThumbnailDate,
        video_id: &str,
        title: &str,
        channel: &str,
    ) -> Result<String, String> {
        // The fixture's t keeps only the last dotted segment.
        let t = |key: &str| key.rsplit('.').next().unwrap().to_string();
        parse_thumbnail_file_name(
            pattern,
            &ThumbnailVideo {
                date,
                video_id,
                title: Some(title),
                channel_name: Some(channel),
            },
            t,
        )
    }

    #[test]
    fn thumbnail_file_names_keep_titles_and_channels_inside_the_folder() {
        let jan = ThumbnailDate {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };
        let dec = ThumbnailDate {
            year: 2026,
            month: 12,
            day: 31,
            hour: 23,
            minute: 59,
            second: 58,
        };
        #[allow(clippy::type_complexity)]
        let cases: Vec<(
            String,
            ThumbnailDate,
            &str,
            String,
            String,
            Result<String, String>,
        )> = vec![
            (
                "%c - %v [%i] %Y%M%D-%H%N%S".to_string(),
                jan,
                "abcdefghijk",
                "../../Part 1/2: \"Intro\"\u{0}".into(),
                "Some\\Channel".into(),
                Ok(
                    "Some＼Channel - ..／..／Part 1／2： ＂Intro＂ [abcdefghijk] 20260102-030405"
                        .into(),
                ),
            ),
            (
                "%c - %v [%i]".to_string(),
                dec,
                "a-b_c-d_e-f",
                "\u{a0}\u{3000}Spaced title\u{feff} ".into(),
                "\tTabbed<channel>|".into(),
                Ok("Tabbed＜channel＞｜ - Spaced title [a-b_c-d_e-f]".into()),
            ),
            (
                "%v".to_string(),
                jan,
                "abcdefghijk",
                "Ends with dots and spaces. . .".into(),
                "".into(),
                Ok("Ends with dots and spaces".into()),
            ),
            (
                "%v".to_string(),
                jan,
                "abcdefghijk",
                "con".into(),
                "".into(),
                Ok("con_".into()),
            ),
            (
                "%v.part %i".to_string(),
                jan,
                "abcdefghijk",
                "Lpt1 ".into(),
                "".into(),
                Ok("Lpt1_.part abcdefghijk".into()),
            ),
            (
                "%v".to_string(),
                jan,
                "abcdefghijk",
                format!("con.{}", "a".repeat(196)),
                "".into(),
                Ok(format!("con_.{}", "a".repeat(195))),
            ),
            (
                format!("CON{} X%v", " ".repeat(196)),
                jan,
                "abcdefghijk",
                "".into(),
                "".into(),
                Ok("CON_".into()),
            ),
            (
                "%v".to_string(),
                jan,
                "abcdefghijk",
                "Concert at COM1".into(),
                "".into(),
                Ok("Concert at COM1".into()),
            ),
            (
                "%v".to_string(),
                jan,
                "abcdefghijk",
                "動画".repeat(100),
                "".into(),
                Ok("動画".repeat(33)),
            ),
            (
                "%v %i".to_string(),
                jan,
                "abcdefghijk",
                "🎬".repeat(60),
                "".into(),
                Ok("🎬".repeat(50)),
            ),
            (
                "100%% %v".to_string(),
                jan,
                "abcdefghijk",
                "Line\nbreak\u{7f}".into(),
                "".into(),
                Ok("100%% Linebreak".into()),
            ),
            (
                "%v".to_string(),
                jan,
                "abcdefghijk",
                "..".into(),
                "".into(),
                Err("Empty File Name".into()),
            ),
            (
                "%c".to_string(),
                jan,
                "abcdefghijk",
                "Title".into(),
                "".into(),
                Err("Empty File Name".into()),
            ),
            (
                "folder/%i".to_string(),
                jan,
                "abcdefghijk",
                "Title".into(),
                "".into(),
                Err("Forbidden Characters".into()),
            ),
            (
                "%i?".to_string(),
                jan,
                "abcdefghijk",
                "Title".into(),
                "".into(),
                Err("Forbidden Characters".into()),
            ),
        ];
        for (pattern, date, video_id, title, channel, expected) in &cases {
            let result = name(pattern, *date, video_id, title, channel);
            assert_eq!(&result, expected, "{pattern}");
            if let Ok(expected) = expected {
                // Names stay within the 255 bytes file systems allow, even
                // for multibyte titles.
                assert!(expected.len() <= 200);
            }
        }
    }
}
