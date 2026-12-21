//! Port of `src/renderer/helpers/api/missing-video-metadata.js`, reduced
//! to the fields it reads; the fetchers are synchronous closures and the
//! `youtube-text.js` helpers shrink to native-digit view counts plus the
//! ISO/English/numeric date shapes watch pages serve (UTC midnight where
//! JS used local time). Results keep entry order where the JS `Map` kept
//! completion order. The unit tests below mirror
//! `tests/unit/missing-video-metadata.test.mjs`.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub is_video: bool,
    pub video_id: Option<String>,
    pub is_station: bool,
    pub live_now: bool,
    pub is_upcoming: bool,
    pub is_short: bool,
    pub has_collaborators: bool,
    pub collaborators_len: usize,
    pub published: Option<f64>,
    pub view_count: Option<f64>,
    pub view_count_text: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub published: Option<i64>,
    pub view_count: Option<i64>,
    pub author: Option<String>,
    pub author_id: Option<String>,
}

/// `player.videoDetails` + `microformat.playerMicroformatRenderer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerMetadata {
    pub video_id: Option<String>,
    pub publish_date: Option<String>,
    pub view_count_text: Option<String>,
    pub author: Option<String>,
    pub channel_id: Option<String>,
}

/// The watch-next primary/secondary info the parser reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WatchNextMetadata {
    pub video_id: Option<String>,
    pub date_text: Option<String>,
    pub view_count_text: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingField {
    Published,
    ViewCount,
    Author,
}

/// Lists the metadata a video result lacks. YouTube omits publication
/// dates from some search results, such as auto-generated Topic videos,
/// and yt-dlp's cookie search drops views and channels from result
/// layouts it can't parse.
pub fn get_missing_fields(entry: &Entry) -> Vec<MissingField> {
    if !entry.is_video || entry.is_station {
        return Vec::new();
    }
    let mut missing = Vec::new();
    if !entry.published.is_some_and(f64::is_finite)
        && !entry.live_now
        && !entry.is_upcoming
        && !entry.is_short
    {
        missing.push(MissingField::Published);
    }
    if entry.view_count.is_none()
        && entry.view_count_text.is_none()
        && !entry.live_now
        && !entry.is_upcoming
    {
        missing.push(MissingField::ViewCount);
    }
    // Collaborations have no single author ID; the cards resolve their
    // channels separately.
    if entry.author_id.as_deref().is_none_or(str::is_empty)
        && !entry.has_collaborators
        && entry.collaborators_len == 0
    {
        missing.push(MissingField::Author);
    }
    missing
}

fn native_digit(c: char) -> Option<u32> {
    const ZEROES: [u32; 36] = [
        0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66,
        0x0CE6, 0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946,
        0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0,
        0xA9F0, 0xAA50, 0xABF0,
    ];
    let code = c as u32;
    if (0xFF10..=0xFF19).contains(&code) {
        return Some(code - 0xFF10);
    }
    ZEROES
        .iter()
        .find(|zero| (0..10).contains(&(code.wrapping_sub(**zero))))
        .map(|zero| code - zero)
}

/// e.g. "2,139,102 views", Arabic-Indic digits, or "No views".
pub fn parse_view_count_text(text: Option<&str>) -> Option<i64> {
    let text = text?;
    let trimmed = text.trim().to_lowercase();
    if trimmed == "no view" || trimmed == "no views" {
        return Some(0);
    }
    // Watch pages in the content language can use native digits.
    let digits: String = text
        .chars()
        .filter_map(native_digit)
        .map(|digit| char::from_digit(digit, 10).unwrap())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year = (153 * if month > 2 { month - 3 } else { month + 9 } + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn valid_date(year: i64, month: i64, day: i64) -> bool {
    (1..=12).contains(&month) && (1..=31).contains(&day) && year > 0
}

/// `Date.parse` for ISO publish dates, plus the text dates watch pages
/// serve ("Sep 23, 2019", "23.09.2019" in `language` order).
pub fn parse_date_text(text: Option<&str>, language: &str) -> Option<i64> {
    let text = text?.trim();
    if text.is_empty() {
        return None;
    }
    // ISO: 2020-01-01, optionally with a time and offset.
    if text.len() >= 10 && text.as_bytes().get(4) == Some(&b'-') {
        let (year, month, day) = (
            text.get(0..4)?.parse::<i64>().ok()?,
            text.get(5..7)?.parse::<i64>().ok()?,
            text.get(8..10)?.parse::<i64>().ok()?,
        );
        if !valid_date(year, month, day) {
            return None;
        }
        let mut ms = days_from_civil(year, month, day) * 86_400_000;
        if let Some(time) = text.get(11..) {
            let mut parts = time.splitn(2, ['+', '-']);
            let clock = parts.next().unwrap_or("");
            let mut fields = clock.trim_end_matches('Z').split(':');
            let hour: i64 = fields.next()?.parse().ok()?;
            let minute: i64 = fields.next().unwrap_or("0").parse().ok()?;
            let second: f64 = fields.next().unwrap_or("0").parse().ok()?;
            ms += hour * 3_600_000 + minute * 60_000 + (second * 1000.0) as i64;
            if let Some(offset) = parts.next() {
                let sign = if time.contains('+') { 1 } else { -1 };
                let mut offset_fields = offset.split(':');
                let offset_hour: i64 = offset_fields.next()?.parse().ok()?;
                let offset_minute: i64 = offset_fields.next().unwrap_or("0").parse().ok()?;
                ms -= sign * (offset_hour * 3_600_000 + offset_minute * 60_000);
            }
        }
        return Some(ms);
    }
    // English month names: "Sep 23, 2019" / "23 Sep 2019".
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let lower = text.to_lowercase();
    if let Some(month) = MONTHS.iter().position(|name| lower.contains(name)) {
        let numbers: Vec<i64> = lower
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse().ok())
            .collect();
        let (day, year) = match numbers.as_slice() {
            [day, year] => (*day, *year),
            _ => return None,
        };
        return valid_date(year, month as i64 + 1, day)
            .then(|| days_from_civil(year, month as i64 + 1, day) * 86_400_000);
    }
    // Numeric: day/month/year except English month/day/year.
    let numbers: Vec<i64> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    let (first, second, year) = match numbers.as_slice() {
        [first, second, year] => (*first, *second, *year),
        _ => return None,
    };
    let (day, month) = if language == "en" {
        (second, first)
    } else {
        (first, second)
    };
    valid_date(year, month, day).then(|| days_from_civil(year, month, day) * 86_400_000)
}

fn is_channel_id(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Keeps the valid values of the missing fields.
fn pick_missing(metadata: &Metadata, missing: &[MissingField]) -> Metadata {
    let mut picked = Metadata::default();
    if missing.contains(&MissingField::Published) {
        picked.published = metadata.published;
    }
    if missing.contains(&MissingField::ViewCount) {
        picked.view_count = metadata.view_count;
    }
    if missing.contains(&MissingField::Author)
        && metadata.author_id.as_deref().is_some_and(is_channel_id)
    {
        picked.author_id = metadata.author_id.clone();
        if metadata
            .author
            .as_deref()
            .is_some_and(|author| !author.is_empty())
        {
            picked.author = metadata.author.clone();
        }
    }
    picked
}

fn parse_player_metadata(player: &PlayerMetadata, video_id: &str) -> Metadata {
    if player.video_id.as_deref() != Some(video_id) {
        return Metadata::default();
    }
    Metadata {
        published: parse_date_text(player.publish_date.as_deref(), "en"),
        view_count: parse_view_count_text(player.view_count_text.as_deref()),
        author: player.author.clone(),
        author_id: player.channel_id.clone(),
    }
}

fn parse_watch_next_metadata(next: &WatchNextMetadata, video_id: &str, language: &str) -> Metadata {
    if next.video_id.as_deref() != Some(video_id) {
        return Metadata::default();
    }
    Metadata {
        // Text date such as "Sep 23, 2019" or "23.09.2019", less accurate
        // than the player's timestamp.
        published: parse_date_text(next.date_text.as_deref(), language),
        view_count: parse_view_count_text(next.view_count_text.as_deref()),
        author: next.author.clone(),
        author_id: next.author_id.clone(),
    }
}

/// The found values of the missing fields by video ID. A fetcher error
/// (the JS `console.warn` path) yields no metadata from that source.
pub fn fetch_missing_video_metadata<E>(
    entries: &[Entry],
    mut fetch_player: impl FnMut(&str) -> Result<PlayerMetadata, E>,
    mut fetch_watch_next: impl FnMut(&str) -> Result<WatchNextMetadata, E>,
    language: &str,
) -> Vec<(String, Metadata)> {
    let mut metadata_by_video = Vec::new();
    for entry in entries {
        let missing = get_missing_fields(entry);
        if missing.is_empty() {
            continue;
        }
        let Some(video_id) = entry.video_id.as_deref() else {
            continue;
        };
        let player = fetch_player(video_id)
            .map(|player| parse_player_metadata(&player, video_id))
            .unwrap_or_default();
        let mut metadata = pick_missing(&player, &missing);
        let still_missing: Vec<MissingField> = missing
            .iter()
            .copied()
            .filter(|field| match field {
                MissingField::Published => metadata.published.is_none(),
                MissingField::ViewCount => metadata.view_count.is_none(),
                MissingField::Author => metadata.author_id.is_none(),
            })
            .collect();
        if !still_missing.is_empty() {
            // Bot checks, e.g. on VPNs, strip the player metadata but
            // still serve the watch page.
            let next = fetch_watch_next(video_id)
                .map(|next| parse_watch_next_metadata(&next, video_id, language))
                .unwrap_or_default();
            let from_next = pick_missing(&next, &still_missing);
            metadata = Metadata {
                published: metadata.published.or(from_next.published),
                view_count: metadata.view_count.or(from_next.view_count),
                author: metadata.author.or(from_next.author),
                author_id: metadata.author_id.or(from_next.author_id),
            };
        }
        if metadata != Metadata::default() {
            metadata_by_video.push((video_id.to_string(), metadata));
        }
    }
    metadata_by_video
}

pub fn apply_video_metadata(
    entries: &[Entry],
    metadata_by_video: &[(String, Metadata)],
) -> Vec<Entry> {
    entries
        .iter()
        .map(|entry| {
            let metadata = entry
                .video_id
                .as_ref()
                .and_then(|id| metadata_by_video.iter().find(|(key, _)| key == id))
                .map(|(_, metadata)| metadata);
            let Some(metadata) = metadata.filter(|_| entry.is_video) else {
                return entry.clone();
            };
            let mut applied = pick_missing(metadata, &get_missing_fields(entry));
            // Keep the name the result already shows.
            if entry
                .author
                .as_deref()
                .is_some_and(|author| !author.is_empty())
            {
                applied.author = None;
            }
            let mut result = entry.clone();
            if applied.published.is_some() {
                result.published = applied.published.map(|value| value as f64);
            }
            if applied.view_count.is_some() {
                result.view_count = applied.view_count.map(|value| value as f64);
            }
            if applied.author.is_some() {
                result.author = applied.author;
            }
            if applied.author_id.is_some() {
                result.author_id = applied.author_id;
            }
            result
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel_id(letter: char) -> String {
        format!("UC{}", letter.to_string().repeat(22))
    }

    fn video(video_id: &str) -> Entry {
        Entry {
            is_video: true,
            video_id: Some(video_id.into()),
            ..Entry::default()
        }
    }

    fn complete(entry: &mut Entry) {
        entry.view_count = Some(1.0);
        entry.author_id = Some(channel_id('y'));
    }

    fn player(video_id: &str, publish_date: Option<&str>) -> PlayerMetadata {
        PlayerMetadata {
            video_id: Some(video_id.into()),
            publish_date: publish_date.map(str::to_string),
            view_count_text: Some("42".into()),
            author: Some("Creator".into()),
            channel_id: Some(channel_id('x')),
        }
    }

    fn watch_next(video_id: &str, date_text: Option<&str>) -> WatchNextMetadata {
        WatchNextMetadata {
            video_id: Some(video_id.into()),
            date_text: date_text.map(str::to_string),
            view_count_text: Some("2,139,102 views".into()),
            author: Some("Creator".into()),
            author_id: Some(channel_id('x')),
        }
    }

    fn unexpected_watch_next(video_id: &str) -> Result<WatchNextMetadata, String> {
        panic!("unexpected watch page request for {video_id}")
    }

    #[test]
    fn fetches_metadata_only_for_videos_that_lack_some() {
        let mut entries = Vec::new();
        for (id, adjust) in [
            ("topic", (|_: &mut Entry| {}) as fn(&mut Entry)),
            ("dated", |entry: &mut Entry| entry.published = Some(1.0)),
            ("live", |entry: &mut Entry| entry.live_now = true),
            ("upcoming", |entry: &mut Entry| entry.is_upcoming = true),
            ("short", |entry: &mut Entry| entry.is_short = true),
            ("collab", |entry: &mut Entry| {
                entry.published = Some(1.0);
                entry.view_count = Some(1.0);
                entry.has_collaborators = true;
            }),
        ] {
            let mut entry = video(id);
            complete(&mut entry);
            if id == "collab" {
                entry.author_id = None;
            }
            adjust(&mut entry);
            entries.push(entry);
        }
        entries.push(Entry::default()); // a channel

        let mut requested = Vec::new();
        let metadata = fetch_missing_video_metadata(
            &entries,
            |video_id| {
                requested.push(video_id.to_string());
                Ok::<_, String>(player(video_id, Some("2020-01-01T00:00:00Z")))
            },
            unexpected_watch_next,
            "en",
        );

        assert_eq!(requested, ["topic"]);
        assert_eq!(
            metadata,
            [(
                "topic".to_string(),
                Metadata {
                    published: Some(1_577_836_800_000),
                    ..Metadata::default()
                }
            )]
        );
    }

    #[test]
    fn fills_views_and_channel_of_unparsed_cookie_search_results() {
        let mut entry = video("restricted");
        entry.author = Some(String::new());
        entry.author_id = Some(String::new());
        let entries = vec![entry];
        let metadata = fetch_missing_video_metadata(
            &entries,
            |video_id| {
                let mut player = player(video_id, Some("2019-04-12T09:12:04-07:00"));
                player.view_count_text = Some("2139100".into());
                player.author = Some("Original Creator".into());
                Ok::<_, String>(player)
            },
            unexpected_watch_next,
            "en",
        );

        let applied = apply_video_metadata(&entries, &metadata);
        assert_eq!(applied[0].author.as_deref(), Some("Original Creator"));
        assert_eq!(applied[0].author_id, Some(channel_id('x')));
        assert_eq!(applied[0].view_count, Some(2_139_100.0));
        assert_eq!(applied[0].published, Some(1_555_085_524_000.0));
    }

    #[test]
    fn falls_back_to_the_watch_page_when_the_player_is_bot_checked() {
        let metadata = fetch_missing_video_metadata(
            &[video("topic")],
            |_| Ok::<_, String>(PlayerMetadata::default()),
            |video_id| Ok::<_, String>(watch_next(video_id, Some("Sep 23, 2019"))),
            "en",
        );
        assert_eq!(
            metadata,
            [(
                "topic".to_string(),
                Metadata {
                    published: Some(1_569_196_800_000),
                    view_count: Some(2_139_102),
                    author: Some("Creator".into()),
                    author_id: Some(channel_id('x')),
                }
            )]
        );
    }

    #[test]
    fn reads_the_watch_page_in_the_language_it_was_requested_in() {
        let metadata = fetch_missing_video_metadata(
            &[video("topic")],
            |_| Ok::<_, String>(PlayerMetadata::default()),
            |video_id| {
                let mut next = watch_next(video_id, Some("03.06.2008"));
                next.view_count_text = Some("2.139.102 Aufrufe".into());
                Ok::<_, String>(next)
            },
            "de",
        );
        assert_eq!(
            metadata,
            [(
                "topic".to_string(),
                Metadata {
                    published: Some(1_212_451_200_000),
                    view_count: Some(2_139_102),
                    author: Some("Creator".into()),
                    author_id: Some(channel_id('x')),
                }
            )]
        );
    }

    #[test]
    fn reads_watch_page_view_counts_in_native_digits() {
        let mut entry = video("arabic");
        entry.published = Some(1.0);
        entry.author_id = Some(channel_id('x'));
        let metadata = fetch_missing_video_metadata(
            &[entry],
            |_| Ok::<_, String>(PlayerMetadata::default()),
            |video_id| {
                let mut next = watch_next(video_id, None);
                next.view_count_text = Some("١٬٢٣٤ مشاهدة".into());
                Ok::<_, String>(next)
            },
            "ar",
        );
        assert_eq!(
            metadata,
            [(
                "arabic".to_string(),
                Metadata {
                    view_count: Some(1234),
                    ..Metadata::default()
                }
            )]
        );
    }

    #[test]
    fn requests_the_watch_page_only_for_fields_the_player_lacks() {
        let mut entry = video("undated");
        entry.author_id = Some(channel_id('y'));
        let metadata = fetch_missing_video_metadata(
            &[entry],
            |video_id| Ok::<_, String>(player(video_id, None)),
            |video_id| {
                let mut next = watch_next(video_id, Some("Jan 1, 2020"));
                next.view_count_text = Some("7 views".into());
                Ok::<_, String>(next)
            },
            "en",
        );
        assert_eq!(
            metadata,
            [(
                "undated".to_string(),
                Metadata {
                    published: Some(1_577_836_800_000),
                    view_count: Some(42),
                    ..Metadata::default()
                }
            )]
        );
    }

    #[test]
    fn skips_videos_whose_metadata_fails_mismatches_or_is_invalid() {
        let entries: Vec<Entry> = ["error", "mismatch", "invalid", "ok"]
            .iter()
            .map(|id| video(id))
            .collect();
        let mut requested = Vec::new();
        let metadata = fetch_missing_video_metadata(
            &entries,
            |video_id| match video_id {
                "error" => Err("network".to_string()),
                "mismatch" => Ok(player("other", Some("2020-01-01"))),
                "invalid" => {
                    let mut player = player(video_id, None);
                    player.view_count_text = None;
                    player.channel_id = Some("not a channel".into());
                    Ok(player)
                }
                _ => Ok(player(video_id, Some("2020-01-01"))),
            },
            |video_id| {
                requested.push(video_id.to_string());
                match video_id {
                    "error" => Err("network".to_string()),
                    "mismatch" => Ok(watch_next("other", Some("Jan 1, 2020"))),
                    _ => {
                        let mut next = watch_next(video_id, None);
                        next.view_count_text = None;
                        next.author_id = None;
                        Ok(next)
                    }
                }
            },
            "en",
        );
        assert_eq!(requested, ["error", "mismatch", "invalid"]);
        assert_eq!(
            metadata
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["ok"]
        );
    }

    #[test]
    fn keeps_the_values_a_result_already_has() {
        let mut named = video("named");
        named.author = Some("Translated name".into());
        named.view_count = Some(5.0);
        let mut channel = Entry {
            video_id: Some("named".into()),
            ..Entry::default()
        };
        channel.is_video = false;
        let metadata = [(
            "named".to_string(),
            Metadata {
                view_count: Some(9),
                author: Some("Original name".into()),
                author_id: Some(channel_id('x')),
                ..Metadata::default()
            },
        )];
        let applied = apply_video_metadata(&[named, channel.clone()], &metadata);
        assert_eq!(applied[0].author.as_deref(), Some("Translated name"));
        assert_eq!(applied[0].author_id, Some(channel_id('x')));
        assert_eq!(applied[0].view_count, Some(5.0));
        assert_eq!(applied[1], channel);
    }
}
