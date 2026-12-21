//! Podcast search results, chapters, and media-file metadata, ported from
//! `src/renderer/helpers/podcasts.js`. Fetching (Apple search, chapter
//! files, the size-limited response reader) and JSON parsing stay with the
//! caller: it passes the already-parsed values in the input structs below,
//! where `None` marks a missing or wrongly-typed JSON field, and applies
//! the returned chapters/metadata itself. The tests below mirror
//! `tests/unit/podcasts.test.mjs`.

use std::collections::HashSet;

/// Chapter files list a few kilobytes of text, so anything this large is
/// not one; the caller enforces it while reading the response.
pub const MAX_PODCAST_CHAPTERS_BYTES: usize = 1_000_000;
pub const MAX_PODCAST_CHAPTERS: usize = 500;
const MAX_CHAPTER_TITLE_LENGTH: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct PodcastSearchResult {
    pub feed_url: String,
    pub title: String,
    pub author: String,
    pub artwork: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PodcastChapter {
    pub start_seconds: f64,
    pub end_seconds: Option<f64>,
    pub title: String,
    pub image: Option<String>,
}

fn is_timestamp_part(part: &str, allow_fraction: bool) -> bool {
    match part.split_once('.') {
        Some((whole, fraction)) => {
            allow_fraction
                && !whole.is_empty()
                && whole.bytes().all(|b| b.is_ascii_digit())
                && !fraction.is_empty()
                && fraction.bytes().all(|b| b.is_ascii_digit())
        }
        None => !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()),
    }
}

fn timestamp_seconds(text: &str, fraction_only_last: bool) -> Option<f64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() > 3
        || !parts.iter().enumerate().all(|(index, part)| {
            is_timestamp_part(part, !fraction_only_last || index == parts.len() - 1)
        })
    {
        return None;
    }
    let seconds = parts.iter().fold(0.0, |total, part| {
        total * 60.0 + part.parse::<f64>().unwrap_or(0.0)
    });
    seconds.is_finite().then_some(seconds)
}

/// The length of a podcast episode from its `itunes:duration`, which is
/// either seconds or a `[[HH:]MM:]SS` timestamp. Whole seconds.
pub fn parse_podcast_duration(text: &str) -> Option<f64> {
    let seconds = timestamp_seconds(text, false)?.round();
    (seconds > 0.0).then_some(seconds)
}

/// A Normal Play Time, such as `01:02:03.500`, `2:03` or `123.5`, which
/// Podlove Simple Chapters start at. Seconds.
pub fn parse_normal_play_time(text: &str) -> Option<f64> {
    timestamp_seconds(text, true)
}

pub fn normalize_plain_text(text: &str) -> String {
    // Control characters other than tabs and line breaks, and invisible
    // zero-width ones.
    let cleaned: String = text
        .chars()
        .filter(|c| {
            !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}' | '\u{200b}' | '\u{feff}')
        })
        .collect();
    let lines: Vec<String> = cleaned
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut out = String::new();
    let mut blank_run = 0;
    for line in lines {
        if line.is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
        } else {
            blank_run = 0;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    out.trim().to_string()
}

/// Cuts long text after the last whole word that fits. Lengths count
/// characters here; the original counts UTF-16 code units.
pub fn truncate_plain_text(text: &str, length: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= length {
        return text.to_string();
    }
    let cut: String = chars[..length.saturating_sub(1)].iter().collect();
    // Start of the trailing whitespace-plus-word, like /\s+\S*$/.
    let word_end = {
        let mut end = cut.len();
        while end > 0 {
            let prev = cut[..end].chars().next_back().unwrap();
            if prev.is_whitespace() {
                break;
            }
            end -= prev.len_utf8();
        }
        let mut start = end;
        while start > 0 {
            let prev = cut[..start].chars().next_back().unwrap();
            if !prev.is_whitespace() {
                break;
            }
            start -= prev.len_utf8();
        }
        (start < end || end < cut.len()).then_some(start)
    };
    let kept = match word_end {
        Some(word_end) if word_end > length / 2 => &cut[..word_end],
        _ => &cut,
    };
    format!("{}…", kept.trim_end())
}

/// Sorts chapters by their start and drops repeated starts.
pub fn order_chapters<T: Clone>(chapters: &[T], start_seconds: impl Fn(&T) -> f64) -> Vec<T> {
    let mut ordered = chapters.to_vec();
    ordered.sort_by(|a, b| {
        start_seconds(a)
            .partial_cmp(&start_seconds(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut seen: Vec<f64> = Vec::new();
    ordered
        .into_iter()
        .filter(|chapter| {
            let start = start_seconds(chapter);
            if seen.last() == Some(&start) {
                false
            } else {
                seen.push(start);
                true
            }
        })
        .take(MAX_PODCAST_CHAPTERS)
        .collect()
}

pub fn chapter_title(title: Option<&str>, index: usize) -> String {
    let normalized = normalize_plain_text(title.unwrap_or("")).replace('\n', " ");
    let truncated = truncate_plain_text(&normalized, MAX_CHAPTER_TITLE_LENGTH);
    if truncated.is_empty() {
        (index + 1).to_string()
    } else {
        truncated
    }
}

/// One entry of a Podcasting 2.0 chapters file, as the caller read it.
#[derive(Debug, Default, Clone)]
pub struct ChapterInput {
    /// The entry is an object at all.
    pub is_object: bool,
    /// `toc: false`: only meant for artwork or links, not the contents.
    pub toc_false: bool,
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    pub title: Option<String>,
    pub img: Option<String>,
}

/// Reads a Podcasting 2.0 JSON chapters file. `None` is a document whose
/// `chapters` is not an array, which the original throws on.
pub fn parse_podcast_chapters(chapters: Option<&[ChapterInput]>) -> Option<Vec<PodcastChapter>> {
    let chapters = chapters?;
    // The response's size limit bounds the entries, and the cap applies to
    // the listed ones, so artwork-only entries don't push them out.
    let listed: Vec<PodcastChapter> = chapters
        .iter()
        .enumerate()
        .filter_map(|(index, chapter)| {
            if !chapter.is_object || chapter.toc_false {
                return None;
            }
            let start = chapter.start_time.filter(|s| s.is_finite() && *s >= 0.0)?;
            let end = chapter
                .end_time
                .filter(|end| end.is_finite() && *end > start);
            Some(PodcastChapter {
                start_seconds: start,
                end_seconds: end,
                title: chapter_title(chapter.title.as_deref(), index),
                image: chapter.img.as_deref().and_then(web_url),
            })
        })
        .collect();
    Some(order_chapters(&listed, |chapter| chapter.start_seconds))
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaChapter {
    pub start_seconds: f64,
    pub end_seconds: Option<f64>,
    pub title: String,
}

/// The chapters of the media page, which end where the next one starts.
pub fn to_media_chapters(chapters: &[PodcastChapter], duration: Option<f64>) -> Vec<MediaChapter> {
    let length = duration.filter(|duration| *duration > 0.0);
    chapters
        .iter()
        .enumerate()
        .filter_map(|(index, chapter)| {
            if length.is_some_and(|length| chapter.start_seconds >= length) {
                return None;
            }
            let next = chapters.get(index + 1).map(|next| next.start_seconds);
            let end = [chapter.end_seconds.or(next).or(length), next, length]
                .into_iter()
                .flatten()
                .fold(f64::INFINITY, f64::min);
            let end = (end.is_finite() && end > chapter.start_seconds).then_some(end);
            Some(MediaChapter {
                start_seconds: chapter.start_seconds,
                end_seconds: end,
                title: chapter.title.clone(),
            })
        })
        .collect()
}

/// An http(s) URL without credentials, or `None`. The original returns
/// the normalized `URL.href`; valid inputs here pass through unchanged.
pub fn web_url(value: &str) -> Option<String> {
    let (scheme, rest) = value.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || value.contains(char::is_whitespace) {
        return None;
    }
    Some(value.to_string())
}

/// One result of an Apple Podcasts search, as the caller read it.
#[derive(Debug, Default, Clone)]
pub struct SearchResultInput {
    pub feed_url: Option<String>,
    pub collection_name: Option<String>,
    pub artist_name: Option<String>,
    pub artwork_url_100: Option<String>,
    pub artwork_url_60: Option<String>,
}

/// Reads the podcasts of an Apple Podcasts search response. Podcasts
/// without a public feed can't be followed, so they are left out. `None`
/// is a response whose `results` is not an array, which throws originally.
pub fn parse_apple_podcast_search(
    results: Option<&[SearchResultInput]>,
) -> Option<Vec<PodcastSearchResult>> {
    let results = results?;
    let mut feed_urls = HashSet::new();
    Some(
        results
            .iter()
            .filter_map(|result| {
                let feed_url = result.feed_url.as_deref().and_then(web_url)?;
                let title = result.collection_name.as_deref().unwrap_or("").trim();
                if title.is_empty() || !feed_urls.insert(feed_url.clone()) {
                    return None;
                }
                Some(PodcastSearchResult {
                    feed_url,
                    title: title.to_string(),
                    author: result
                        .artist_name
                        .as_deref()
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    artwork: result
                        .artwork_url_100
                        .as_deref()
                        .and_then(web_url)
                        .or_else(|| result.artwork_url_60.as_deref().and_then(web_url)),
                })
            })
            .collect(),
    )
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// yt-dlp names direct media files, such as podcast episodes, after their
/// file, since they carry no title of their own. Live streams also get
/// the time they started, such as `playlist 2026-01-01 12:00`.
pub fn is_media_file_title(title: Option<&str>, url: &str) -> bool {
    let Some(title) = title.filter(|title| !title.is_empty()) else {
        return true;
    };
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let Some((_, path)) = path.split_once('/') else {
        return false;
    };
    let name = match percent_decode(path.rsplit('/').next().unwrap_or("")) {
        Some(name) => name,
        None => return false,
    };
    // Strip a trailing " YYYY-MM-DD HH:MM".
    let file_title = match title.len().checked_sub(17) {
        Some(at)
            if title[at..].starts_with(' ')
                && title[at + 1..].chars().enumerate().all(|(i, c)| match i {
                    4 | 7 => c == '-',
                    10 => c == ' ',
                    13 => c == ':',
                    _ => c.is_ascii_digit(),
                }) =>
        {
            &title[..at]
        }
        _ => title,
    };
    let stem = match name.rfind('.') {
        Some(dot) => &name[..dot],
        None => &name,
    };
    [title, file_title]
        .iter()
        .any(|candidate| *candidate == name || *candidate == stem)
}

/// The yt-dlp playback info fields the metadata replacement touches.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaFileInfo {
    pub title: String,
    pub channel: Option<String>,
    pub channel_url: Option<String>,
    pub channel_thumbnail: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub description: Option<String>,
    pub external_timestamp: Option<i64>,
    pub external_chapters: Vec<MediaChapter>,
}

/// What a feed or an earlier visit knew about the media file.
/// `published` is in milliseconds.
#[derive(Debug, Clone, Default)]
pub struct MediaFileMetadata {
    pub title: String,
    pub creator: String,
    pub creator_avatar: Option<String>,
    pub thumbnail: String,
    pub published: Option<i64>,
    pub duration: Option<f64>,
    pub description: Option<String>,
    pub chapters: Vec<PodcastChapter>,
}

/// Replaces the metadata yt-dlp found for a media file with what its feed
/// or an earlier visit knew about it. The feed's description and chapters
/// only fill in what the media file lacks.
pub fn with_media_file_metadata(
    info: &MediaFileInfo,
    metadata: &MediaFileMetadata,
) -> MediaFileInfo {
    let duration = info.duration.or(metadata.duration);
    let pick = |preferred: &str, fallback: &Option<String>| {
        if preferred.is_empty() {
            fallback.clone()
        } else {
            Some(preferred.to_string())
        }
    };
    MediaFileInfo {
        title: if metadata.title.is_empty() {
            info.title.clone()
        } else {
            metadata.title.clone()
        },
        channel: pick(&metadata.creator, &info.channel),
        // The file's host is not the creator's page.
        channel_url: if metadata.creator.is_empty() {
            info.channel_url.clone()
        } else {
            None
        },
        channel_thumbnail: metadata
            .creator_avatar
            .clone()
            .filter(|avatar| !avatar.is_empty())
            .or_else(|| info.channel_thumbnail.clone()),
        thumbnail: pick(&metadata.thumbnail, &info.thumbnail),
        duration,
        description: info
            .description
            .clone()
            .filter(|description| !description.is_empty())
            .or_else(|| metadata.description.clone()),
        // Chapters that the file has embedded describe it best.
        external_chapters: if info.external_chapters.is_empty() {
            to_media_chapters(&metadata.chapters, duration)
        } else {
            info.external_chapters.clone()
        },
        // For a media file, yt-dlp only knows when the server last modified it.
        external_timestamp: match metadata.published.filter(|published| *published != 0) {
            Some(published) => Some(published.div_euclid(1000)),
            None => info.external_timestamp,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_episode_durations_in_seconds_and_as_timestamps() {
        assert_eq!(parse_podcast_duration("3600"), Some(3600.0));
        assert_eq!(parse_podcast_duration(" 1:02:03 "), Some(3723.0));
        assert_eq!(parse_podcast_duration("45:30.6"), Some(2731.0));
        for invalid in ["", "0", "one hour", "1:2:3:4", "-5"] {
            assert_eq!(parse_podcast_duration(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn reads_the_podcasts_of_an_apple_search_that_can_be_followed() {
        let show = SearchResultInput {
            feed_url: Some("https://podcast.example.test/rss".to_string()),
            collection_name: Some(" Show ".to_string()),
            artist_name: Some("Host".to_string()),
            artwork_url_100: Some("https://images.example.test/100.jpg".to_string()),
            artwork_url_60: None,
        };
        let results = vec![
            show.clone(),
            SearchResultInput {
                collection_name: Some("Show again".to_string()),
                ..show.clone()
            },
            SearchResultInput {
                collection_name: Some("Private show".to_string()),
                artist_name: Some("Host".to_string()),
                ..Default::default()
            },
            SearchResultInput {
                collection_name: Some("Unsafe feed".to_string()),
                feed_url: Some("javascript:alert(1)".to_string()),
                ..Default::default()
            },
            SearchResultInput {
                collection_name: Some("Other show".to_string()),
                feed_url: Some("http://other.example.test/feed".to_string()),
                artwork_url_100: Some("file:///etc/passwd".to_string()),
                ..Default::default()
            },
        ];
        assert_eq!(
            parse_apple_podcast_search(Some(&results)),
            Some(vec![
                PodcastSearchResult {
                    feed_url: "https://podcast.example.test/rss".to_string(),
                    title: "Show".to_string(),
                    author: "Host".to_string(),
                    artwork: Some("https://images.example.test/100.jpg".to_string()),
                },
                PodcastSearchResult {
                    feed_url: "http://other.example.test/feed".to_string(),
                    title: "Other show".to_string(),
                    author: String::new(),
                    artwork: None,
                },
            ])
        );
        assert_eq!(parse_apple_podcast_search(None), None);
    }

    #[test]
    fn replaces_what_yt_dlp_knows_with_the_feed_metadata() {
        let url = "https://cdn.example.test/shows/Episode%2012.mp3?token=secret";
        assert!(is_media_file_title(Some("Episode 12"), url));
        assert!(is_media_file_title(Some("Episode 12.mp3"), url));
        assert!(is_media_file_title(None, url));
        assert!(!is_media_file_title(Some("A real title"), url));
        assert!(is_media_file_title(
            Some("playlist 2026-01-01 12:00"),
            "https://cdn.example.test/live/playlist.m3u8"
        ));

        let info = MediaFileInfo {
            title: "Episode 12".to_string(),
            channel: None,
            channel_url: None,
            channel_thumbnail: None,
            thumbnail: None,
            duration: Some(3600.0),
            description: None,
            external_timestamp: Some(1_800_000_000),
            external_chapters: Vec::new(),
        };
        let metadata = MediaFileMetadata {
            title: "Episode 12: A title".to_string(),
            creator: "Example Podcast".to_string(),
            creator_avatar: Some("https://images.example.test/cover.jpg".to_string()),
            thumbnail: "https://images.example.test/episode.jpg".to_string(),
            published: Some(1_700_000_000_500),
            duration: Some(3500.0),
            description: None,
            chapters: Vec::new(),
        };
        assert_eq!(
            with_media_file_metadata(&info, &metadata),
            MediaFileInfo {
                title: "Episode 12: A title".to_string(),
                channel: Some("Example Podcast".to_string()),
                channel_url: None,
                channel_thumbnail: Some("https://images.example.test/cover.jpg".to_string()),
                thumbnail: Some("https://images.example.test/episode.jpg".to_string()),
                // The file's own length wins over the feed's.
                duration: Some(3600.0),
                description: None,
                external_timestamp: Some(1_700_000_000),
                external_chapters: Vec::new(),
            }
        );

        // The feed's show notes and chapters fill in what the file lacks.
        let feed_metadata = MediaFileMetadata {
            title: "Episode 12".to_string(),
            description: Some("Show notes".to_string()),
            chapters: vec![
                PodcastChapter {
                    start_seconds: 0.0,
                    end_seconds: None,
                    title: "Intro".to_string(),
                    image: None,
                },
                PodcastChapter {
                    start_seconds: 600.0,
                    end_seconds: None,
                    title: "Topic".to_string(),
                    image: None,
                },
            ],
            ..Default::default()
        };
        let filled = with_media_file_metadata(&info, &feed_metadata);
        assert_eq!(filled.description.as_deref(), Some("Show notes"));
        assert_eq!(
            filled.external_chapters,
            vec![
                MediaChapter {
                    start_seconds: 0.0,
                    end_seconds: Some(600.0),
                    title: "Intro".to_string(),
                },
                MediaChapter {
                    start_seconds: 600.0,
                    end_seconds: Some(3600.0),
                    title: "Topic".to_string(),
                },
            ]
        );
        let file_chapters = vec![MediaChapter {
            start_seconds: 0.0,
            end_seconds: Some(3600.0),
            title: "Embedded".to_string(),
        }];
        let embedded = with_media_file_metadata(
            &MediaFileInfo {
                description: Some("File notes".to_string()),
                external_timestamp: None,
                external_chapters: file_chapters.clone(),
                ..info.clone()
            },
            &feed_metadata,
        );
        assert_eq!(embedded.description.as_deref(), Some("File notes"));
        assert_eq!(embedded.external_chapters, file_chapters);
    }

    #[test]
    fn reads_the_start_times_of_podlove_simple_chapters() {
        assert_eq!(parse_normal_play_time("01:02:03.500"), Some(3723.5));
        assert_eq!(parse_normal_play_time(" 2:03 "), Some(123.0));
        assert_eq!(parse_normal_play_time("12.25"), Some(12.25));
        for invalid in ["", "1:2:3:4", "-5", "1.5:00", "soon", "1e3"] {
            assert_eq!(parse_normal_play_time(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn reads_podcasting_2_chapter_files_whatever_they_contain() {
        let entry = |start: Option<f64>, title: Option<&str>| ChapterInput {
            is_object: true,
            start_time: start,
            title: title.map(str::to_string),
            ..Default::default()
        };
        let chapters = vec![
            ChapterInput {
                end_time: Some(200.0),
                img: Some("https://images.example.test/second.jpg".to_string()),
                ..entry(Some(300.0), Some("Second"))
            },
            ChapterInput {
                end_time: Some(100.0),
                img: Some("file:///etc/passwd".to_string()),
                ..entry(Some(0.0), Some(" Intro "))
            },
            ChapterInput {
                toc_false: true,
                ..entry(Some(120.0), Some("Sponsor artwork"))
            },
            entry(Some(-1.0), Some("Before the start")),
            entry(None, Some("Not a number")),
            entry(Some(500.0), None),
            ChapterInput::default(),
            ChapterInput::default(),
        ];
        assert_eq!(
            parse_podcast_chapters(Some(&chapters)),
            Some(vec![
                PodcastChapter {
                    start_seconds: 0.0,
                    end_seconds: Some(100.0),
                    title: "Intro".to_string(),
                    image: None,
                },
                // An end before the start is ignored.
                PodcastChapter {
                    start_seconds: 300.0,
                    end_seconds: None,
                    title: "Second".to_string(),
                    image: Some("https://images.example.test/second.jpg".to_string()),
                },
                PodcastChapter {
                    start_seconds: 500.0,
                    end_seconds: None,
                    title: "6".to_string(),
                    image: None,
                },
            ])
        );
        assert_eq!(parse_podcast_chapters(None), None);

        // Large files are cut to the most chapters a player lists.
        let many: Vec<ChapterInput> = (0..5000)
            .map(|index| entry(Some(index as f64), Some("Chapter")))
            .collect();
        assert_eq!(parse_podcast_chapters(Some(&many)).unwrap().len(), 500);
        // Chapters that only change the artwork don't push the listed ones out.
        let mut artwork: Vec<ChapterInput> = (0..1000)
            .map(|index| ChapterInput {
                toc_false: true,
                ..entry(Some(index as f64), None)
            })
            .collect();
        artwork.push(entry(Some(5.0), Some("Listed")));
        let titles: Vec<String> = parse_podcast_chapters(Some(&artwork))
            .unwrap()
            .into_iter()
            .map(|chapter| chapter.title)
            .collect();
        assert_eq!(titles, vec!["Listed".to_string()]);
    }

    #[test]
    fn ends_each_chapter_where_the_next_one_starts_or_the_media_ends() {
        let chapter = |start: f64, end: Option<f64>, title: &str| PodcastChapter {
            start_seconds: start,
            end_seconds: end,
            title: title.to_string(),
            image: None,
        };
        assert_eq!(
            to_media_chapters(
                &[
                    chapter(0.0, Some(50.0), "Gap after"),
                    chapter(100.0, Some(500.0), "Overlaps the next"),
                    chapter(200.0, None, "Last"),
                    chapter(4000.0, None, "After the end"),
                ],
                Some(3600.0),
            ),
            vec![
                MediaChapter {
                    start_seconds: 0.0,
                    end_seconds: Some(50.0),
                    title: "Gap after".to_string(),
                },
                MediaChapter {
                    start_seconds: 100.0,
                    end_seconds: Some(200.0),
                    title: "Overlaps the next".to_string(),
                },
                MediaChapter {
                    start_seconds: 200.0,
                    end_seconds: Some(3600.0),
                    title: "Last".to_string(),
                },
            ]
        );
        // Without a length, the last chapter has no end.
        assert_eq!(
            to_media_chapters(&[chapter(10.0, None, "Only")], None),
            vec![MediaChapter {
                start_seconds: 10.0,
                end_seconds: None,
                title: "Only".to_string(),
            }]
        );
    }
}
