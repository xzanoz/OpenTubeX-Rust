//! Google Takeout's YouTube data, ported from
//! `src/renderer/helpers/import/takeout.js`, which YouTube's own exports
//! share: the subscriptions, and the watch and search history of
//! My Activity.
//!
//! Caller boundary: reading the files stays with the caller. It parses the
//! JSON, the subscriptions CSV (`parseCsvRecords`), and the OPML feeds
//! (with each feed's channel ID), parses each entry's time the way
//! `Date.parse` does (`None` for a time that does not parse), and
//! normalizes search settings; this module decides what the parsed
//! entries mean. The unit tests mirror the Takeout cases in
//! `tests/unit/import-preview.test.mjs` and
//! `tests/unit/subscription-groups.test.mjs`; the search history has no
//! JavaScript test and follows the branches of the source.

/// What a converter returns: the records, how many entries were left out
/// because they lack data, and the keys of the file the import ignored.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportResult<T> {
    pub records: Vec<T>,
    pub skipped: usize,
    pub unknown_keys: Vec<String>,
}

/// One My Activity entry, as far as the history converters read it. A
/// missing or wrongly typed field is `None`; `has_details` is the
/// source's `details != null`, which marks ads and the like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeoutEntry {
    pub products: Option<Vec<String>>,
    pub title: Option<String>,
    pub title_url: Option<String>,
    /// `Date.parse` of the entry's time, `None` when it does not parse.
    pub time_ms: Option<i64>,
    pub has_details: bool,
    pub subtitles: Option<Vec<TakeoutSubtitle>>,
    /// Every key the entry arrived with, for the unknown-keys report.
    pub keys: Vec<String>,
}

/// The channel a watch entry names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeoutSubtitle {
    pub name: Option<String>,
    pub url: Option<String>,
}

/// A watch history record. Takeout saves less than OpenTubeX, so the
/// fields it lacks get the defaults of the source's `historyRecord`: a
/// watched video with no description or length.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeoutHistoryRecord {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub published: i64,
    pub time_watched: i64,
    pub description: String,
    pub length_seconds: Option<i64>,
    pub watch_progress: i64,
    pub is_watched: bool,
    pub is_live: bool,
}

/// Takeout's text before watched titles in languages whose text is known.
/// Titles that share more words, such as a series, keep them.
const KNOWN_WATCHED_PREFIXES: [&str; 1] = ["Watched "];

struct WatchTitleTemplate {
    prefix: String,
    suffix: String,
}

/// Find the localized text around watched titles, such as "Watched " in
/// English. Removed videos are titled with their URL, which shows the
/// template exactly; otherwise use the known text, or the start all titles
/// share. Ads are not imported, but share the template.
fn find_watch_title_template(titled: &[(&str, &str)]) -> WatchTitleTemplate {
    let mut templates: Vec<(String, String, usize)> = Vec::new();
    for &(title, title_url) in titled {
        let Some(index) = title.find(title_url) else {
            continue;
        };
        let prefix = &title[..index];
        let suffix = &title[index + title_url.len()..];
        match templates
            .iter_mut()
            .find(|(known_prefix, known_suffix, _)| {
                known_prefix == prefix && known_suffix == suffix
            }) {
            Some((_, _, count)) => *count += 1,
            None => templates.push((prefix.to_string(), suffix.to_string(), 1)),
        }
    }
    if !templates.is_empty() {
        // The first template with the highest count, as the source's
        // `reduce` keeps the earlier one on a tie.
        let mut best = &templates[0];
        for template in &templates[1..] {
            if template.2 > best.2 {
                best = template;
            }
        }
        return WatchTitleTemplate {
            prefix: best.0.clone(),
            suffix: best.1.clone(),
        };
    }
    if let Some(prefix) = KNOWN_WATCHED_PREFIXES.iter().find(|prefix| {
        !titled.is_empty() && titled.iter().all(|(title, _)| title.starts_with(**prefix))
    }) {
        return WatchTitleTemplate {
            prefix: prefix.to_string(),
            suffix: String::new(),
        };
    }
    let mut distinct: Vec<&str> = Vec::new();
    for &(title, _) in titled {
        if !distinct.contains(&title) {
            distinct.push(title);
        }
    }
    if distinct.len() < 2 {
        return WatchTitleTemplate {
            prefix: String::new(),
            suffix: String::new(),
        };
    }
    // Without a template, a shared ending may be part of every title, so
    // keep it. The source compares UTF-16 units; comparing characters
    // agrees except inside a surrogate pair, which titles do not share
    // half of.
    let first = titled[0].0;
    let mut prefix_length = first.len();
    for &(title, _) in &titled[1..] {
        let mut index = 0;
        for (first_char, title_char) in first.char_indices().zip(title.chars()) {
            if index >= prefix_length || first_char.1 != title_char {
                break;
            }
            index = first_char.0 + first_char.1.len_utf8();
        }
        prefix_length = index.min(prefix_length);
        // The shared part can end inside a character of the first title
        // only when the titles differ there, which the loop already stops
        // before; keep the boundary exact.
        while prefix_length > 0 && !first.is_char_boundary(prefix_length) {
            prefix_length -= 1;
        }
    }
    let prefix = &first[..prefix_length];
    // Titles can share their first letters. Keep whole words in templates
    // that separate them with spaces.
    // The source removes the trailing run of non-space, but only when it
    // reaches the end of the shared prefix.
    let prefix = if prefix.chars().any(char::is_whitespace)
        && prefix.chars().last().is_some_and(|ch| !ch.is_whitespace())
    {
        prefix.trim_end_matches(|ch: char| !ch.is_whitespace())
    } else {
        prefix
    };
    WatchTitleTemplate {
        prefix: prefix.to_string(),
        suffix: String::new(),
    }
}

fn is_watch_url(url: Option<&str>) -> bool {
    url.is_some_and(|url| url.contains("www.youtube.com/watch?"))
}

fn is_youtube(entry: &TakeoutEntry) -> bool {
    entry
        .products
        .as_ref()
        .is_some_and(|products| products.iter().any(|product| product == "YouTube"))
}

/// The ID of a YouTube watch URL's `v` parameter, when it is a video ID:
/// eleven word characters or hyphens, as the source's `isVideoId` checks.
/// The full URL reading of `parseYouTubeVideoId` is the caller's for other
/// shapes; watch history only carries watch URLs.
fn parse_watch_video_id(title_url: &str) -> Option<String> {
    let query = title_url.split_once('?')?.1;
    let video_id = query.split('&').find_map(|pair| pair.strip_prefix("v="))?;
    let video_id = video_id.split('#').next().unwrap_or(video_id);
    let valid = video_id.len() == 11
        && video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    valid.then(|| video_id.to_string())
}

/// Removes every `https://www.youtube.com/channel/` from a channel URL,
/// whatever its case, as the source's global replace does.
fn channel_id_from_url(url: &str) -> String {
    const NEEDLE: &str = "https://www.youtube.com/channel/";
    let lower = url.to_ascii_lowercase();
    let mut result = String::new();
    let mut rest = url;
    let mut rest_lower = lower.as_str();
    while let Some(index) = rest_lower.find(NEEDLE) {
        result.push_str(&rest[..index]);
        rest = &rest[index + NEEDLE.len()..];
        rest_lower = &rest_lower[index + NEEDLE.len()..];
    }
    result.push_str(rest);
    result
}

/// Takeout's and YouTube's own watch history export. The preview and the
/// import read the same records.
pub fn parse_takeout_watch_history(
    history: &[Option<TakeoutEntry>],
) -> ImportResult<TakeoutHistoryRecord> {
    let mut skipped = 0;
    let entries: Vec<&TakeoutEntry> = history.iter().flatten().collect();
    let titled: Vec<(&str, &str)> = entries
        .iter()
        .filter(|entry| is_youtube(entry) && is_watch_url(entry.title_url.as_deref()))
        .filter_map(|entry| match (&entry.title, &entry.title_url) {
            (Some(title), Some(title_url)) => Some((title.as_str(), title_url.as_str())),
            _ => None,
        })
        .collect();
    let records: Vec<&TakeoutEntry> = entries
        .iter()
        .copied()
        .filter(|entry| {
            if !is_youtube(entry) || !is_watch_url(entry.title_url.as_deref()) || entry.has_details
            {
                return false;
            }
            let usable = entry.title.is_some()
                && entry.time_ms.is_some()
                && entry
                    .title_url
                    .as_deref()
                    .is_some_and(|url| parse_watch_video_id(url).is_some());
            if !usable {
                skipped += 1;
            }
            usable
        })
        .collect();
    let template = find_watch_title_template(&titled);
    let get_title = |title: &str| -> String {
        if title.len() >= template.prefix.len() + template.suffix.len()
            && title.starts_with(&template.prefix)
            && title.ends_with(&template.suffix)
        {
            title[template.prefix.len()..title.len() - template.suffix.len()].to_string()
        } else {
            title.to_string()
        }
    };
    const KNOWN_KEYS: [&str; 9] = [
        "header",
        "description",
        "products",
        "details",
        "activityControls",
        "title",
        "titleUrl",
        "time",
        "subtitles",
    ];
    let mut unknown_keys: Vec<String> = Vec::new();
    let records = records
        .into_iter()
        .map(|record| {
            for key in &record.keys {
                if !KNOWN_KEYS.contains(&key.as_str()) && !unknown_keys.contains(key) {
                    unknown_keys.push(key.clone());
                }
            }
            let author = record
                .subtitles
                .as_ref()
                .and_then(|subtitles| subtitles.first());
            let time_watched = record.time_ms.unwrap_or_default();
            TakeoutHistoryRecord {
                video_id: parse_watch_video_id(record.title_url.as_deref().unwrap_or_default())
                    .unwrap_or_default(),
                title: get_title(record.title.as_deref().unwrap_or_default()),
                author: author
                    .and_then(|author| author.name.clone())
                    .unwrap_or_default(),
                author_id: author
                    .and_then(|author| author.url.as_deref())
                    .map(channel_id_from_url)
                    .unwrap_or_default(),
                published: time_watched,
                time_watched,
                description: String::new(),
                length_seconds: None,
                watch_progress: 1,
                is_watched: true,
                is_live: false,
            }
        })
        .collect();
    ImportResult {
        records,
        skipped,
        unknown_keys,
    }
}

/// One search history entry. `search_settings` is the caller's normalized
/// settings when the entry carried an object, `None` when it carried none
/// or something else, in which case the default the caller passes applies.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeoutSearchEntry<S> {
    pub entry: TakeoutEntry,
    pub search_settings: Option<S>,
}

/// A search history record: the query is its own ID.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeoutSearchRecord<S> {
    pub id: String,
    pub query: String,
    pub last_updated_at: i64,
    pub search_settings: S,
}

/// Decodes one `application/x-www-form-urlencoded` value, as
/// `URLSearchParams` does: `+` is a space and `%XX` is a byte. Invalid
/// sequences stay as they are, which is close enough for a query the
/// source would keep with replacement characters.
fn decode_form_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 2;
                    }
                    Err(_) => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The `search_query` of a results URL, or `None` when the URL does not
/// parse or has no such parameter.
fn search_query_of(title_url: &str) -> Option<String> {
    // `new URL` needs a scheme; without one it throws and the entry is
    // skipped.
    let (scheme, rest) = title_url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let query = rest.split_once('?')?.1.split('#').next().unwrap_or("");
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode_form_value(name) == "search_query").then(|| decode_form_value(value))
    })
}

/// Takeout's and YouTube's own search history export.
pub fn parse_takeout_search_history<S: Clone>(
    history: &[Option<TakeoutSearchEntry<S>>],
    default_search_settings: &S,
) -> ImportResult<TakeoutSearchRecord<S>> {
    let mut entries = Vec::new();
    let mut skipped = 0;
    for item in history {
        let Some(item) = item else { continue };
        let entry = &item.entry;
        let is_search = entry
            .title_url
            .as_deref()
            .is_some_and(|url| url.contains("youtube.com/results?search_query"));
        if !is_youtube(entry) || !is_search || entry.has_details {
            continue;
        }
        let query = entry.title_url.as_deref().and_then(search_query_of);
        match (query, entry.time_ms) {
            (Some(query), Some(last_updated_at)) if !query.is_empty() => {
                entries.push(TakeoutSearchRecord {
                    id: query.clone(),
                    query,
                    last_updated_at,
                    search_settings: item
                        .search_settings
                        .clone()
                        .unwrap_or_else(|| default_search_settings.clone()),
                });
            }
            _ => skipped += 1,
        }
    }
    ImportResult {
        records: entries,
        skipped,
        unknown_keys: Vec::new(),
    }
}

/// A subscribed channel from a Takeout subscriptions file. The name is
/// `None` only from a JSON entry whose snippet had no title, and the
/// thumbnail only ever comes from JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeoutSubscription {
    pub id: String,
    pub name: Option<String>,
    pub thumbnail: Option<String>,
    pub groups: Vec<String>,
}

/// The parsed content of a subscriptions file, in the shape its extension
/// promises. The caller parses; a `None` CSV is the source's failed
/// `parseCsvRecords`.
#[derive(Clone, Debug, PartialEq)]
pub enum TakeoutSubscriptionsContent {
    Csv(Option<Vec<Vec<String>>>),
    Opml(Vec<TakeoutOpmlFeed>),
    Json(Vec<TakeoutJsonChannel>),
}

/// One OPML feed, with the channel ID the caller read from its `xmlUrl`.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeoutOpmlFeed {
    pub title: String,
    pub channel_id: Option<String>,
    pub folders: Vec<String>,
}

/// One channel of the JSON subscriptions export.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeoutJsonChannel {
    pub channel_id: Option<String>,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
}

/// The group names a CSV row's extra columns carry: split on `;`, trimmed,
/// empties dropped, each name once. Columns after the channel title can
/// name groups for the channel.
fn parse_imported_group_names(cells: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for cell in cells {
        for name in cell.split(';') {
            let name = name.trim();
            if !name.is_empty() && !names.iter().any(|known| known == name) {
                names.push(name.to_string());
            }
        }
    }
    names
}

/// The subscriptions of a Takeout file, by its path's extension. `Err`
/// carries the source's thrown message. The content must be the shape the
/// extension names; anything else is the caller's mismatch and also
/// errors.
pub fn parse_takeout_subscriptions(
    path: &str,
    content: &TakeoutSubscriptionsContent,
) -> Result<Vec<TakeoutSubscription>, &'static str> {
    let lower_path = path.to_lowercase();
    if lower_path.ends_with(".csv") {
        let TakeoutSubscriptionsContent::Csv(rows) = content else {
            return Err("Invalid subscriptions CSV");
        };
        let rows = rows.as_ref().ok_or("Invalid subscriptions CSV")?;
        return rows
            .iter()
            .skip(1)
            .filter(|row| row.iter().any(|value| !value.trim().is_empty()))
            .map(|fields| {
                if fields.len() < 3 || fields[0].trim().is_empty() {
                    return Err("Invalid subscription record");
                }
                Ok(TakeoutSubscription {
                    id: fields[0].clone(),
                    name: Some(fields[2].clone()),
                    thumbnail: None,
                    groups: parse_imported_group_names(&fields[3..]),
                })
            })
            .collect();
    }
    if lower_path.ends_with(".opml") {
        let TakeoutSubscriptionsContent::Opml(feeds) = content else {
            return Err("Invalid subscriptions file");
        };
        if feeds.is_empty() {
            return Err("Invalid subscriptions file");
        }
        return feeds
            .iter()
            .map(|feed| {
                let id = feed
                    .channel_id
                    .clone()
                    .filter(|id| !id.is_empty())
                    .ok_or("Invalid subscription feed")?;
                Ok(TakeoutSubscription {
                    id,
                    name: Some(feed.title.clone()),
                    thumbnail: None,
                    groups: feed.folders.clone(),
                })
            })
            .collect();
    }
    let TakeoutSubscriptionsContent::Json(channels) = content else {
        return Err("Invalid subscription record");
    };
    channels
        .iter()
        .map(|channel| {
            let id = channel
                .channel_id
                .clone()
                .filter(|id| !id.is_empty())
                .ok_or("Invalid subscription record")?;
            Ok(TakeoutSubscription {
                id,
                name: channel.title.clone(),
                thumbnail: channel.thumbnail.clone(),
                groups: Vec::new(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, video_id: &str) -> Option<TakeoutEntry> {
        Some(TakeoutEntry {
            products: Some(vec!["YouTube".to_string()]),
            title: Some(title.to_string()),
            title_url: Some(format!("https://www.youtube.com/watch?v={video_id}")),
            // Date.parse('2025-01-01T00:00:00Z')
            time_ms: Some(1_735_689_600_000),
            keys: vec![
                "products".to_string(),
                "title".to_string(),
                "titleUrl".to_string(),
                "time".to_string(),
            ],
            ..TakeoutEntry::default()
        })
    }

    fn titles(history: &[Option<TakeoutEntry>]) -> Vec<String> {
        parse_takeout_watch_history(history)
            .records
            .into_iter()
            .map(|record| record.title)
            .collect()
    }

    #[test]
    fn watch_history_with_empty_subtitles_imports_the_record() {
        let mut record = entry("Watched Example", "abcdefghijk").unwrap();
        record.subtitles = Some(Vec::new());
        let result = parse_takeout_watch_history(&[Some(record)]);
        assert_eq!(result.records.len(), 1);
        assert!(result.records[0].is_watched);
        assert_eq!(result.records[0].author, "");
        assert_eq!(result.records[0].watch_progress, 1);
    }

    #[test]
    fn watch_history_excludes_malformed_records_and_preserves_usable() {
        let valid = entry("Watched Example", "abcdefghijk").unwrap();
        let mut no_title = valid.clone();
        no_title.title = None;
        let mut bad_time = valid.clone();
        bad_time.time_ms = None;
        let mut ad = valid.clone();
        ad.has_details = true;
        let result = parse_takeout_watch_history(&[
            Some(valid),
            Some(no_title),
            Some(bad_time),
            Some(ad),
            None,
        ]);
        assert_eq!(result.records.len(), 1);
        assert_eq!(result.records[0].video_id, "abcdefghijk");
        assert_eq!(result.skipped, 2);
    }

    #[test]
    fn watch_history_removes_localized_title_text() {
        let removed_url = "https://www.youtube.com/watch?v=removedvide";
        // A removed video's URL title shows the exact template, even when
        // every remaining title shares more text.
        assert_eq!(
            titles(&[
                entry("「Song (Live)」を視聴しました", "abcdefghijk"),
                entry("「Talk (Live)」を視聴しました", "abcdefghijk"),
                entry(&format!("「{removed_url}」を視聴しました"), "removedvide"),
            ]),
            vec!["Song (Live)", "Talk (Live)", removed_url]
        );
        assert_eq!(
            titles(&[
                entry("Bekeken: Eerste video", "abcdefghijk"),
                entry("Bekeken: Tweede", "abcdefghijk"),
                entry("Bekeken: Derde video", "abcdefghijk"),
            ]),
            vec!["Eerste video", "Tweede", "Derde video"]
        );
        assert_eq!(
            titles(&[
                entry("Watched Introduction to Python", "abcdefghijk"),
                entry("Watched Advanced Python", "abcdefghijk"),
            ]),
            vec!["Introduction to Python", "Advanced Python"]
        );
        assert_eq!(
            titles(&[
                entry("Erstes Video angesehen", "abcdefghijk"),
                entry("Erstes Video angesehen", "abcdefghijk"),
            ]),
            vec!["Erstes Video angesehen", "Erstes Video angesehen"]
        );
    }

    #[test]
    fn watch_history_keeps_title_text_every_video_shares() {
        // Ads are not imported, but they show the same localized text.
        let mut ad = entry("Watched Some ad", "abcdefghijk").unwrap();
        ad.has_details = true;
        assert_eq!(
            titles(&[
                entry("Watched Episode 1", "abcdefghijk"),
                entry("Watched Episode 2", "abcdefghijk"),
                Some(ad),
            ]),
            vec!["Episode 1", "Episode 2"]
        );
        // Titles that share more than the verb, or a single title, lose
        // only the verb
        assert_eq!(
            titles(&[
                entry("Watched Lecture 1", "abcdefghijk"),
                entry("Watched Lecture 2", "abcdefghijk"),
            ]),
            vec!["Lecture 1", "Lecture 2"]
        );
        assert_eq!(
            titles(&[entry("Watched Lecture 1", "abcdefghijk")]),
            vec!["Lecture 1"]
        );
        // Other activity without a video URL does not share the template.
        let visited = TakeoutEntry {
            products: Some(vec!["YouTube".to_string()]),
            title: Some("Visited YouTube Music".to_string()),
            time_ms: Some(1_735_689_600_000),
            ..TakeoutEntry::default()
        };
        let result = parse_takeout_watch_history(&[
            Some(visited),
            entry("Watched Apple pie", "abcdefghijk"),
            entry("Watched Banana bread", "abcdefghijk"),
        ]);
        let result_titles: Vec<&str> = result
            .records
            .iter()
            .map(|record| record.title.as_str())
            .collect();
        assert_eq!(result_titles, vec!["Apple pie", "Banana bread"]);
        assert_eq!(result.skipped, 0);
    }

    #[test]
    fn watch_history_reads_the_video_id_from_the_query() {
        let record = |title_url: &str| {
            let mut entry = entry("Watched Example", "abcdefghijk").unwrap();
            entry.title_url = Some(title_url.to_string());
            Some(entry)
        };
        let result = parse_takeout_watch_history(&[
            record("https://www.youtube.com/watch?v=abcdefghijk&t=40"),
            record("https://www.youtube.com/watch?t=40&v=bcdefghijkl"),
            record("https://www.youtube.com/watch?v=not a video id"),
        ]);
        let video_ids: Vec<&str> = result
            .records
            .iter()
            .map(|record| record.video_id.as_str())
            .collect();
        assert_eq!(video_ids, vec!["abcdefghijk", "bcdefghijkl"]);
        assert_eq!(result.skipped, 1);
    }

    #[test]
    fn subscription_csvs_import_only_the_listed_channels() {
        let id = format!("UC{}", "a".repeat(22));
        // The caller parsed the CSV, Windows line endings and the blank
        // trailing row included.
        let rows = vec![
            vec![
                "Channel Id".to_string(),
                "Channel Url".to_string(),
                "Channel Title".to_string(),
            ],
            vec![
                id.clone(),
                format!("https://www.youtube.com/channel/{id}"),
                "Plain".to_string(),
            ],
            vec![String::new()],
        ];
        assert_eq!(
            parse_takeout_subscriptions(
                "subscriptions.csv",
                &TakeoutSubscriptionsContent::Csv(Some(rows)),
            ),
            Ok(vec![TakeoutSubscription {
                id,
                name: Some("Plain".to_string()),
                thumbnail: None,
                groups: Vec::new(),
            }])
        );
    }

    #[test]
    fn imported_csv_group_columns_name_the_groups() {
        let rows = vec![
            vec![
                "Channel Id".to_string(),
                "Channel Url".to_string(),
                "Channel Title".to_string(),
                "Groups".to_string(),
            ],
            vec![
                "UCa".to_string(),
                "https://www.youtube.com/channel/UCa".to_string(),
                "Channel, A".to_string(),
                "tech; Web Design ;".to_string(),
            ],
            vec![
                "UCb".to_string(),
                "https://www.youtube.com/channel/UCb".to_string(),
                "Channel B".to_string(),
                String::new(),
            ],
            vec![
                "UCc".to_string(),
                "https://www.youtube.com/channel/UCc".to_string(),
                "Channel C".to_string(),
                "Tech".to_string(),
            ],
        ];
        let channels = parse_takeout_subscriptions(
            "subscriptions.csv",
            &TakeoutSubscriptionsContent::Csv(Some(rows)),
        )
        .unwrap();
        let summary: Vec<(Option<&str>, &[String])> = channels
            .iter()
            .map(|channel| (channel.name.as_deref(), channel.groups.as_slice()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    Some("Channel, A"),
                    ["tech".to_string(), "Web Design".to_string()].as_slice()
                ),
                (Some("Channel B"), [].as_slice()),
                (Some("Channel C"), ["Tech".to_string()].as_slice()),
            ]
        );
    }

    #[test]
    fn subscriptions_from_opml_and_json_and_their_errors() {
        assert_eq!(
            parse_takeout_subscriptions(
                "subscriptions.opml",
                &TakeoutSubscriptionsContent::Opml(vec![TakeoutOpmlFeed {
                    title: "Plain".to_string(),
                    channel_id: Some("UCa".to_string()),
                    folders: vec!["Tech".to_string()],
                }]),
            ),
            Ok(vec![TakeoutSubscription {
                id: "UCa".to_string(),
                name: Some("Plain".to_string()),
                thumbnail: None,
                groups: vec!["Tech".to_string()],
            }])
        );
        assert_eq!(
            parse_takeout_subscriptions(
                "subscriptions.opml",
                &TakeoutSubscriptionsContent::Opml(Vec::new()),
            ),
            Err("Invalid subscriptions file")
        );
        assert_eq!(
            parse_takeout_subscriptions(
                "subscriptions.json",
                &TakeoutSubscriptionsContent::Json(vec![TakeoutJsonChannel {
                    channel_id: Some("UCa".to_string()),
                    title: Some("Plain".to_string()),
                    thumbnail: Some("https://example.com/a.jpg".to_string()),
                }]),
            ),
            Ok(vec![TakeoutSubscription {
                id: "UCa".to_string(),
                name: Some("Plain".to_string()),
                thumbnail: Some("https://example.com/a.jpg".to_string()),
                groups: Vec::new(),
            }])
        );
        assert_eq!(
            parse_takeout_subscriptions(
                "subscriptions.json",
                &TakeoutSubscriptionsContent::Json(vec![TakeoutJsonChannel::default()]),
            ),
            Err("Invalid subscription record")
        );
        assert_eq!(
            parse_takeout_subscriptions(
                "subscriptions.csv",
                &TakeoutSubscriptionsContent::Csv(None),
            ),
            Err("Invalid subscriptions CSV")
        );
    }

    #[test]
    fn search_history_keeps_queries_and_skips_the_rest() {
        let search = |title_url: &str, time_ms: Option<i64>, settings: Option<&str>| {
            Some(TakeoutSearchEntry {
                entry: TakeoutEntry {
                    products: Some(vec!["YouTube".to_string()]),
                    title_url: Some(title_url.to_string()),
                    time_ms,
                    ..TakeoutEntry::default()
                },
                search_settings: settings.map(str::to_string),
            })
        };
        let result = parse_takeout_search_history(
            &[
                search(
                    "https://www.youtube.com/results?search_query=lofi+beats",
                    Some(1000),
                    None,
                ),
                search(
                    "https://www.youtube.com/results?search_query=rust%20lang",
                    Some(2000),
                    Some("custom"),
                ),
                // No query value, and a time that does not parse, are skipped.
                search(
                    "https://www.youtube.com/results?search_query=",
                    Some(3000),
                    None,
                ),
                search(
                    "https://www.youtube.com/results?search_query=never",
                    None,
                    None,
                ),
                // Other activity is not search history at all.
                search(
                    "https://www.youtube.com/watch?v=abcdefghijk",
                    Some(4000),
                    None,
                ),
                None,
            ],
            &"default".to_string(),
        );
        assert_eq!(result.skipped, 2);
        assert_eq!(
            result.records,
            vec![
                TakeoutSearchRecord {
                    id: "lofi beats".to_string(),
                    query: "lofi beats".to_string(),
                    last_updated_at: 1000,
                    search_settings: "default".to_string(),
                },
                TakeoutSearchRecord {
                    id: "rust lang".to_string(),
                    query: "rust lang".to_string(),
                    last_updated_at: 2000,
                    search_settings: "custom".to_string(),
                },
            ]
        );
    }
}
